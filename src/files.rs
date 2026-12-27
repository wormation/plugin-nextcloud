use super::*;
use roxmltree::Node;
use std::collections::BTreeSet;

pub fn schema() -> String {
    json!({"downloadEnvelope":true,"fields":[
        {"name":"path","label":"File path","type":"string","expression":true,"required":true,
         "description":"Decoded path from Nextcloud Read. Download up to 16 files and 64 MiB total per execution.",
         "default":"{{ $json.path }}","placeholder":"/Invoices/report.pdf"},
        {"name":"etag","label":"ETag (optional)","type":"string","expression":true,
         "description":"Download only the listed revision. A stale ETag returns HTTP 412."}
    ]})
    .to_string()
}

pub fn download(
    cfg: &Value,
    count: usize,
    runtime: &mut impl Runtime,
    out: &mut Output,
) -> Result<()> {
    if count > MAX_REQUESTS {
        return Err(invalid("Split downloads into at most 16 files"));
    }
    let conn = Connection::new(cfg)?;
    let mut plans = Vec::new();
    for i in 0..count {
        let origin = source(i as u32);
        let path = runtime.render("path", &origin)?;
        let text = path
            .as_str()
            .filter(|s| !s.ends_with('/'))
            .ok_or_else(|| invalid("Expected file path"))?;
        let mut req = api::plan(
            catalog::route("file.download")?,
            conn.base,
            &conn.user,
            &json!({"path":text}),
        )?
        .pop()
        .unwrap();
        req.max_response_bytes = 64 * 1024 * 1024;
        req.timeout_ms = 30_000;
        if !cfg["etag"].is_null() && cfg["etag"] != "" {
            let tag = runtime.render("etag", &origin)?;
            if !tag.is_null() && tag != "" {
                let value = tag
                    .as_str()
                    .filter(|v| !v.contains(char::is_control))
                    .ok_or_else(|| invalid("Invalid ETag"))?;
                req.headers.push(("If-Match".into(), value.into()));
            }
        }
        plans.push((format!("/{}", text.trim_start_matches('/')), req));
    }
    for (i, (path, req)) in plans.into_iter().enumerate() {
        let result = runtime.download(&req).and_then(|reply| {
            if reply["status"] != 200
                || reply["binary"]["id"].as_str().is_none_or(str::is_empty)
                || !reply["binary"]["size"].is_u64()
            {
                return Err(fatal("Expected a complete download and binary reference"));
            }
            Ok(json!({"path":path,"filename":path.rsplit('/').next(),
                "etag":reply["headers"]["etag"],"contentType":reply["headers"]["content-type"],
                "binary":{"id":reply["binary"]["id"],"size":reply["binary"]["size"]}}))
        });
        out.append(i as u32, result)?;
    }
    Ok(())
}

fn invalid_dav() -> NodeError {
    failed("Invalid or ambiguous DAV entry; check the account and directory")
}

// Inspect the raw segments before any URL normalization can hide dot segments.
fn decoded(path: &str) -> Result<Vec<String>> {
    let path = path.strip_prefix('/').ok_or_else(invalid_dav)?;
    let path = path.strip_suffix('/').unwrap_or(path);
    path.split('/')
        .map(|s| {
            if s.contains(['?', '#'])
                || s.split('%').skip(1).any(|p| {
                    !p.as_bytes()
                        .get(..2)
                        .is_some_and(|pair| pair.iter().all(u8::is_ascii_hexdigit))
                })
            {
                return Err(invalid_dav());
            }
            let value = urlencoding::decode(s).map_err(|_| invalid_dav())?;
            api::segment(&value).map_err(|_| invalid_dav())?;
            Ok(value.into_owned())
        })
        .collect()
}

fn child<'a, 'b>(node: Node<'a, 'b>, name: &str) -> Result<Node<'a, 'b>> {
    let mut matches = node.children().filter(|n| n.has_tag_name(("DAV:", name)));
    let one = matches.next().ok_or_else(invalid_dav)?;
    if matches.next().is_some() {
        return Err(invalid_dav());
    }
    Ok(one)
}

fn text<'a>(node: Node<'a, '_>) -> Result<&'a str> {
    if node.children().count() != 1 {
        return Err(invalid_dav());
    }
    node.text().ok_or_else(invalid_dav)
}

fn status(node: Node<'_, '_>) -> Result<u16> {
    let mut parts = text(child(node, "status")?)?.split_whitespace();
    if !parts.next().is_some_and(|s| s.starts_with("HTTP/")) {
        return Err(invalid_dav());
    }
    parts
        .next()
        .and_then(|s| s.parse().ok())
        .ok_or_else(invalid_dav)
}

pub fn metadata(conn: &Connection, path: &str, list: bool, body: &[u8]) -> Result<Value> {
    let url = format!("{}/remote.php/dav/files/{}", conn.base, conn.user);
    let (authority, base) = url[8..].split_once('/').ok_or_else(invalid_dav)?;
    let origin = format!("https://{authority}/");
    let root = decoded(&format!("/{base}"))?;
    let requested = path.trim_matches('/');
    let mut parent = root.clone();
    if !requested.is_empty() {
        parent.extend(requested.split('/').map(str::to_owned));
    }
    let doc = roxmltree::Document::parse(std::str::from_utf8(body).map_err(|_| invalid_dav())?)
        .map_err(|_| invalid_dav())?;
    let multi = doc.root_element();
    if !multi.has_tag_name(("DAV:", "multistatus")) {
        return Err(invalid_dav());
    }
    let mut seen = BTreeSet::new();
    let mut files = vec![];
    let mut found = false;
    for response in multi.children().filter(|n| n.is_element()) {
        if !response.has_tag_name(("DAV:", "response")) {
            return Err(invalid_dav());
        }
        let href = text(child(response, "href")?)?;
        let raw = if href.starts_with(&origin) {
            &href[origin.len() - 1..]
        } else {
            href
        };
        let segments = decoded(raw)?;
        let at_root = segments == parent;
        if !at_root
            && (!list || !segments.starts_with(&parent) || segments.len() != parent.len() + 1)
        {
            return Err(invalid_dav());
        }
        let path = format!("/{}", segments[root.len()..].join("/"));
        if !seen.insert(path.clone()) {
            return Err(invalid_dav());
        }
        let mut props = std::collections::BTreeMap::new();
        let action = if list { "file.list" } else { "file.info" };
        for node in response.children().filter(|n| n.is_element()) {
            if node.has_tag_name(("DAV:", "status")) {
                let code = status(response)?;
                // DAV responses contain either a status or property statuses.
                return Err(if code == 200 {
                    invalid_dav()
                } else {
                    api::status_error(action, code)
                });
            }
            if !node.has_tag_name(("DAV:", "propstat")) {
                continue;
            }
            match status(node)? {
                200 => (),
                404 => continue, // optional properties may be absent
                code => return Err(api::status_error(action, code)),
            }
            for p in child(node, "prop")?
                .children()
                .filter(|n| n.tag_name().namespace() == Some("DAV:"))
            {
                if props.insert(p.tag_name().name(), p).is_some() {
                    return Err(invalid_dav());
                }
            }
        }
        let resource = props.get("resourcetype").ok_or_else(invalid_dav)?;
        let folder = resource
            .children()
            .any(|n| n.has_tag_name(("DAV:", "collection")));
        if !folder && (raw.ends_with('/') || resource.children().any(|n| n.is_element())) {
            return Err(invalid_dav());
        }
        found |= at_root;
        if list && at_root && !folder {
            return Err(failed("Expected a directory"));
        }
        if list && folder {
            continue;
        }
        let prop = |name: &str| {
            props
                .get(name)
                .filter(|n| n.has_children())
                .copied()
                .map(text)
                .transpose()
        };
        let size = prop("getcontentlength")?
            .map(str::parse::<u64>)
            .transpose()
            .map_err(|_| invalid_dav())?;
        let mut item = json!({"path":path,"filename":segments[root.len()..].last(),
            "etag":prop("getetag")?,"contentType":prop("getcontenttype")?,"size":size});
        if !list {
            item["directory"] = json!(folder);
        }
        files.push(item);
    }
    if !found {
        return Err(invalid_dav());
    }
    Ok(Value::Array(files))
}
