use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use urlencoding::encode;
pub fn segment(s: &str) -> Result<String> {
    if matches!(s, "" | "." | "..") || s.contains(['/', '\\']) || s.contains(char::is_control) {
        return Err(invalid("Invalid path segment"));
    }
    Ok(encode(s).into_owned())
}
fn path(s: &str) -> Result<String> {
    s.trim_matches('/')
        .split('/')
        .map(segment)
        .collect::<Result<Vec<_>>>()
        .map(|v| v.join("/"))
}
fn header(req: &mut HttpRequest, key: &str, value: &str) {
    req.headers.push((key.into(), value.into()))
}
pub fn plan(
    (name, method, route, keys): catalog::Op,
    base: &str,
    user: &str,
    args: &Value,
) -> Result<Vec<HttpRequest>> {
    let text = |k: &str| args[k].as_str().unwrap_or_default();
    let method = if name == "system.request" {
        let m = text("method");
        if !catalog::METHODS.contains(&m) {
            return Err(invalid("Unsupported method"));
        }
        m
    } else {
        method
    };
    let mut parts = vec![];
    for part in route.split('/') {
        parts.push(match part {
            ":me" => user.into(),
            ":endpoint" => path(text("endpoint"))?,
            ":path" if text("path") == "/" && method == "PROPFIND" => String::new(),
            ":path" => path(text("path"))?,
            _ if part.starts_with(':') => segment(text(&part[1..]))?,
            _ => part.into(),
        });
    }
    let mut req = HttpRequest {
        max_response_bytes: BODY_LIMIT,
        timeout_ms: 10_000,
        url: format!("{base}/{}", parts.join("/")),
        method: method.into(),
        headers: vec![],
        body: None,
    };
    let mut plan = vec![];
    if route.starts_with("remote.php/") {
        if matches!(method, "PUT" | "DELETE") && !name.starts_with("file.") {
            if name.ends_with(".create") {
                header(&mut req, "If-None-Match", "*")
            } else {
                header(&mut req, "If-Match", args["etag"].as_str().unwrap_or("*"))
            }
        }
        match method {
            "PROPFIND" | "SEARCH" | "REPORT" => {
                header(
                    &mut req,
                    "Depth",
                    if name == "file.list" || !name.starts_with("file.") {
                        "1"
                    } else {
                        "0"
                    },
                );
                header(&mut req, "Content-Type", "application/xml; charset=utf-8");
                req.body = Some(dav::query(name, user, args)?.into_bytes());
            }
            "MOVE" | "COPY" => {
                header(
                    &mut req,
                    "Destination",
                    &format!(
                        "{base}/remote.php/dav/files/{user}/{}",
                        path(text("destination"))?
                    ),
                );
                header(
                    &mut req,
                    "Overwrite",
                    if args["overwrite"] == true { "T" } else { "F" },
                );
            }
            "PUT" if name != "file.upload" => {
                let contact = name.starts_with("contact.");
                let kind = if contact {
                    "BEGIN:VCARD"
                } else if name.starts_with("task.") {
                    "BEGIN:VTODO"
                } else {
                    "BEGIN:VEVENT"
                };
                let content = text("content");
                if !content.lines().any(|line| line == kind) {
                    return Err(invalid("Expected matching vCard or iCalendar content"));
                }
                header(
                    &mut req,
                    "Content-Type",
                    if contact {
                        "text/vcard; charset=utf-8"
                    } else {
                        "text/calendar; charset=utf-8"
                    },
                );
                req.body = Some(
                    format!("{}\r\n", content.lines().collect::<Vec<_>>().join("\r\n"))
                        .into_bytes(),
                );
            }
            "PUT" => {
                if args["parents"] == true {
                    let mut url = format!("{base}/remote.php/dav/files/{user}");
                    if let Some((parent, _)) = path(text("path"))?.rsplit_once('/') {
                        for dir in parent.split('/') {
                            if plan.len() >= MAX_REQUESTS - 1 {
                                return Err(invalid("Split batch: maximum 16 requests"));
                            }
                            url.push('/');
                            url.push_str(dir);
                            plan.push(HttpRequest {
                                max_response_bytes: BODY_LIMIT,
                                timeout_ms: 10_000,
                                url: url.clone(),
                                method: "MKCOL".into(),
                                headers: vec![],
                                body: None,
                            });
                        }
                    }
                }
                if args["overwrite"] != true {
                    header(&mut req, "If-None-Match", "*")
                }
                header(&mut req, "Content-Type", "application/octet-stream");
                req.body = Some(if args["base64"] == true {
                    STANDARD
                        .decode(text("content"))
                        .map_err(|_| invalid("Invalid Base64"))?
                } else {
                    text("content").as_bytes().to_vec()
                });
            }
            _ => (),
        }
    } else {
        header(&mut req, "OCS-APIRequest", "true");
        header(&mut req, "Accept", "application/json");
        let mut params = args["options"].as_object().cloned().unwrap_or_default();
        for token in keys.split_whitespace() {
            let key = token.trim_end_matches('?');
            if !matches!(key, "options" | "method")
                && !route.split('/').any(|p| p.strip_prefix(':') == Some(key))
                && !args[key].is_null()
            {
                params.insert(key.into(), args[key].clone());
            }
        }
        if name == "talk.messages" {
            params.entry("lookIntoFuture").or_insert(json!(0));
        }
        if (name.starts_with("share.") || name == "talk.file") && method == "POST" {
            params.insert(
                "shareType".into(),
                json!(match name {
                    "share.user" => 0,
                    "share.group" => 1,
                    "share.email" => 4,
                    "talk.file" => 10,
                    _ => 3,
                }),
            );
        }
        if name.starts_with("webhook.") && method == "POST" {
            if !text("uri").starts_with("https://") {
                return Err(invalid("Expected HTTPS callback URL"));
            }
            params.entry("httpMethod").or_insert(json!("POST"));
        }
        if name == "deck.create" {
            params.entry("type").or_insert(json!("plain"));
            params.entry("order").or_insert(json!(0));
        }
        if name == "deck.move" {
            for key in ["stackId", "order"] {
                params.insert(
                    key.into(),
                    json!(
                        text(key)
                            .parse::<u32>()
                            .map_err(|_| invalid("Expected numeric stackId and order"))?
                    ),
                );
            }
        }
        if name.starts_with("deck.") || (method != "GET" && !params.is_empty()) {
            header(&mut req, "Content-Type", "application/json");
        }
        if method == "GET" {
            let query = params
                .iter()
                .map(|(k, v)| format!("{}={}", encode(k), encode(&scalar(v))))
                .collect::<Vec<_>>()
                .join("&");
            if !query.is_empty() {
                req.url.push('?');
                req.url.push_str(&query)
            }
        } else if !params.is_empty() {
            req.body = Some(Value::Object(params).to_string().into_bytes());
        }
    }
    if req
        .body
        .as_ref()
        .is_some_and(|body| body.len() > BODY_LIMIT as usize)
    {
        return Err(invalid("Request exceeds 2 MiB"));
    }
    if req
        .headers
        .iter()
        .any(|(_, v)| v.contains(char::is_control))
    {
        return Err(invalid("Invalid header value"));
    }
    plan.push(req);
    Ok(plan)
}
fn scalar(v: &Value) -> String {
    v.as_str()
        .map(str::to_owned)
        .unwrap_or_else(|| v.to_string())
}
pub fn dispatch(
    name: &str,
    mut plan: Vec<HttpRequest>,
    runtime: &mut impl Runtime,
) -> Result<Value> {
    let mut send = |req: &HttpRequest| {
        runtime.fetch(req).map_err(|err| match req.method.as_str() {
            "GET" | "PROPFIND" | "SEARCH" | "REPORT" => err,
            _ => fatal(&format!(
                "{name}: write outcome unknown; check Nextcloud before retrying"
            )),
        })
    };
    let req = plan
        .pop()
        .ok_or_else(|| fatal("Missing Nextcloud request"))?;
    for parent in plan {
        let response = send(&parent)?;
        if response.status != 405 {
            parse(name, response)?;
        }
    }
    let mut response = send(&req)?;
    if name == "task.complete" && response.status == 200 {
        response = send(&dav::complete(req, response)?)?;
    }
    parse(name, response)
}

pub fn status_error(name: &str, status: u16) -> NodeError {
    service_error(name, "HTTP", status)
}

fn service_error(name: &str, source: &str, status: u16) -> NodeError {
    let hint = match status {
        401 => "check the user ID and generate a new app password in Personal settings → Security",
        403 if name == "user.create" => {
            "check admin rights; if password confirmation is required, create the user in Nextcloud"
        }
        403 => "check account permissions and access to the app",
        404 => "check the path, ID and installed app",
        412 if name == "file.upload" => {
            "check whether the file already exists before enabling overwrite"
        }
        409 | 412 => "refresh metadata and check the ETag before retrying",
        429 => "rate limited; wait before retrying and reduce request volume",
        500..=599 => {
            "service unavailable; check Nextcloud and the proxy, then verify any write before retrying"
        }
        206 => "partial downloads are unsupported",
        _ => "check the operation and Nextcloud status",
    };
    let message = format!("{name}: {source} {status}; {hint}");
    if matches!(status, 401 | 403) {
        fatal(&message)
    } else {
        failed(&message)
    }
}

pub fn parse(name: &str, res: HttpResponse) -> Result<Value> {
    let status = res.status;
    if name == "talk.messages" && status == 304 {
        return Ok(json!([]));
    }
    if name == "file.exists" && status == 404 {
        return Ok(json!({"exists":false}));
    }
    if !(200..300).contains(&status) {
        return Err(status_error(name, status));
    }
    if name == "file.exists" {
        return Ok(json!({"exists":true}));
    }
    let etag = res
        .headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("etag"))
        .map(|(_, v)| v);
    if name == "file.download" {
        return Ok(json!({"base64":STANDARD.encode(res.body),"etag":etag}));
    }
    if status == 207 {
        let mut data = dav::parse(&res.body)?;
        if name == "task.lists"
            && let Some(items) = data.as_array_mut()
        {
            items.retain(|i| {
                i["supported-calendar-component-set"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|c| c == "VTODO"))
            })
        }
        return Ok(data);
    }
    if matches!(name, "event.get" | "task.get" | "contact.get") {
        return Ok(
            json!({"content":std::str::from_utf8(&res.body).map_err(|_|failed("Invalid UTF-8"))?,"etag":etag}),
        );
    }
    if res.body.is_empty() {
        return Ok(json!({"status":status,"etag":etag}));
    }
    let mut data: Value =
        serde_json::from_slice(&res.body).map_err(|_| failed("Invalid Nextcloud JSON"))?;
    if name == "deck.cards" {
        return data
            .get_mut("cards")
            .filter(|a| a.is_array())
            .map(Value::take)
            .ok_or_else(|| failed("Missing cards in stack"));
    }
    if let Some(ocs) = data.get_mut("ocs") {
        if ocs["meta"]["status"] != "ok" {
            if let Some(code) = ocs["meta"]["statuscode"]
                .as_u64()
                .and_then(|n| u16::try_from(n).ok())
            {
                return Err(service_error(name, "OCS", code));
            }
            return Err(failed(&format!("{name}: Nextcloud OCS operation failed")));
        }
        return ocs
            .get_mut("data")
            .map(Value::take)
            .ok_or_else(|| failed("Missing Nextcloud OCS data"));
    }
    Ok(data)
}
