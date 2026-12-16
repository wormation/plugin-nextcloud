use super::*;
pub fn query(name: &str, user: &str, args: &Value) -> Result<String> {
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
                        item[p.tag_name().name()] = if p.has_tag_name("resourcetype") {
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
