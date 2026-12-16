use super::*;
pub fn query(name: &str, user: &str, args: &Value) -> Result<String> {
    if matches!(name, "calendar.list" | "task.lists" | "addressbook.list") {
        return Ok(r#"<d:propfind xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:displayname/><d:resourcetype/><c:supported-calendar-component-set/></d:prop></d:propfind>"#.into());
    }
    if matches!(name, "event.list" | "task.list") {
        let kind = if name == "task.list" {
            "VTODO"
        } else {
            "VEVENT"
        };
        let range = match (args["start"].as_str(), args["end"].as_str()) {
            (None, None) => String::new(),
            (Some(a), Some(b)) if timestamp(a) && timestamp(b) && a < b => {
                format!(r#"<c:time-range start="{a}" end="{b}"/>"#)
            }
            _ => {
                return Err(invalid(
                    "Use ordered UTC start and end like 20270101T000000Z",
                ));
            }
        };
        return Ok(format!(
            r#"<c:calendar-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:caldav"><d:prop><d:getetag/><c:calendar-data/></d:prop><c:filter><c:comp-filter name="VCALENDAR"><c:comp-filter name="{kind}">{range}</c:comp-filter></c:comp-filter></c:filter></c:calendar-query>"#
        ));
    }
    if name.starts_with("contact.") {
        let filters=args["search"].as_str().map(|term|["FN","EMAIL"].iter().map(|field|format!(r#"<c:prop-filter name="{field}"><c:text-match match-type="contains">{}</c:text-match></c:prop-filter>"#,escape(term))).collect::<String>()).unwrap_or_default();
        return Ok(format!(
            r#"<c:addressbook-query xmlns:d="DAV:" xmlns:c="urn:ietf:params:xml:ns:carddav"><d:prop><d:getetag/><c:address-data/></d:prop><c:filter test="anyof">{filters}</c:filter></c:addressbook-query>"#
        ));
    }
    let props = "<d:prop><d:displayname/><d:getetag/><d:getcontenttype/><d:getcontentlength/><d:getlastmodified/><d:resourcetype/><d:quota-used-bytes/><d:quota-available-bytes/><oc:fileid/></d:prop>";
    let ns = r#"xmlns:d="DAV:" xmlns:oc="http://owncloud.org/ns""#;
    if name == "file.search" {
        let term = args["search"]
            .as_str()
            .unwrap_or_default()
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        return Ok(format!(
            r#"<d:searchrequest {ns}><d:basicsearch><d:select>{props}</d:select><d:from><d:scope><d:href>/files/{user}/</d:href><d:depth>infinity</d:depth></d:scope></d:from><d:where><d:like><d:prop><d:displayname/></d:prop><d:literal>%{term}%</d:literal></d:like></d:where></d:basicsearch></d:searchrequest>"#
        ));
    }
    Ok(format!("<d:propfind {ns}>{props}</d:propfind>"))
}
pub fn parse(bytes: &[u8]) -> Result<Value> {
    let err = || failed("Invalid DAV multistatus");
    let doc = roxmltree::Document::parse(std::str::from_utf8(bytes).map_err(|_| err())?)
        .map_err(|_| err())?;
    if !doc.root_element().has_tag_name(("DAV:", "multistatus")) {
        return Err(err());
    }
    let mut entries = vec![];
    for response in doc
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("response"))
    {
        let mut item = json!({});
        for n in response.children().filter(|n| n.is_element()) {
            match n.tag_name().name() {
                "href" | "status" => item[n.tag_name().name()] = json!(n.text()),
                "propstat"
                    if n.children().any(|s| {
                        s.has_tag_name("status") && s.text().unwrap_or_default().contains(" 200")
                    }) =>
                {
                    for p in n
                        .children()
                        .filter(|p| p.has_tag_name("prop"))
                        .flat_map(|p| p.children())
                        .filter(|p| p.is_element())
                    {
                        item[p.tag_name().name()] =
                            if p.has_tag_name("supported-calendar-component-set") {
                                json!(
                                    p.children()
                                        .filter_map(|n| n.attribute("name"))
                                        .collect::<Vec<_>>()
                                )
                            } else if p.has_tag_name("resourcetype") {
                                json!(
                                    p.children()
                                        .filter(|c| c.is_element())
                                        .map(|c| c.tag_name().name())
                                        .collect::<Vec<_>>()
                                )
                            } else {
                                json!(p.text())
                            };
                    }
                }
                _ => (),
            }
        }
        entries.push(item);
    }
    Ok(Value::Array(entries))
}
fn timestamp(s: &str) -> bool {
    s.len() == 16
        && s.bytes().enumerate().all(|(i, c)| match i {
            8 => c == b'T',
            15 => c == b'Z',
            _ => c.is_ascii_digit(),
        })
}
fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
pub fn complete(mut req: HttpRequest, res: HttpResponse) -> Result<HttpRequest> {
    let etag = res
        .headers
        .into_iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("etag"))
        .ok_or_else(|| failed("Missing task ETag"))?
        .1;
    let content = std::str::from_utf8(&res.body).map_err(|_| failed("Invalid task data"))?;
    let mut lines = vec![];
    let mut depth = 0;
    let mut count = 0;
    for line in content.lines() {
        if line == "BEGIN:VTODO" {
            count += 1;
            depth = 1
        } else if depth > 0 && line.starts_with("BEGIN:") {
            depth += 1
        } else if depth > 0 && line.starts_with("END:") {
            depth -= 1;
            if depth == 0 && line == "END:VTODO" {
                lines.extend(["STATUS:COMPLETED", "PERCENT-COMPLETE:100"])
            }
        } else if depth == 1
            && matches!(
                line.split([':', ';']).next(),
                Some("STATUS" | "PERCENT-COMPLETE")
            )
        {
            continue;
        }
        lines.push(line);
    }
    if count != 1 || depth != 0 || !lines.contains(&"END:VTODO") {
        return Err(failed("Expected a single VTODO"));
    }
    req.method = "PUT".into();
    req.headers = vec![
        ("Content-Type".into(), "text/calendar".into()),
        ("If-Match".into(), etag),
    ];
    req.body = Some(format!("{}\r\n", lines.join("\r\n")).into_bytes());
    Ok(req)
}
