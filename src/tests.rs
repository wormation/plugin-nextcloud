use super::*;
#[test]
fn all_operations_build_on_selected_origin() {
    let mut names = std::collections::BTreeSet::new();
    for &op in catalog::OPS {
        assert!(names.insert(op.0));
        let mut cfg = config(json!({"operation":op.0}));
        for token in op.3.split_whitespace().filter(|s| !s.ends_with('?')) {
            cfg[token] = match token {
                "options" => json!({"title":"Sample"}),
                "uri" => json!("https://example.org/hook"),
                "method" => json!("POST"),
                "content" if op.0.starts_with("contact.") => json!("BEGIN:VCARD\nEND:VCARD"),
                "content" if op.0.starts_with("task.") => json!("BEGIN:VTODO\nEND:VTODO"),
                "content" => json!("BEGIN:VEVENT\nEND:VEVENT"),
                _ => json!("1"),
            };
        }
        let args = catalog::arguments(op, &cfg, &json!({})).unwrap();
        let requests = api::plan(op, "https://cloud.example/nc", "user", &args).unwrap();
        for r in requests {
            assert!(r.url.starts_with("https://cloud.example/nc/"));
            assert!(!r.url.contains("/:"));
            assert!(
                !r.headers
                    .iter()
                    .any(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            );
            if matches!(r.method.as_str(), "PROPFIND" | "REPORT" | "SEARCH") {
                roxmltree::Document::parse(std::str::from_utf8(&r.body.unwrap()).unwrap()).unwrap();
            }
        }
    }
    let schema = catalog::schema();
    println!(
        "{} operations, {} bytes in API schema",
        names.len(),
        schema.len()
    );
    assert!(schema.len() < 32768);
}
#[test]
fn request_budget_is_checked_before_network() {
    let c = config(json!({"operation":"task.complete","collection":"personal","filename":"x.ics"}));
    assert!(run(&c, &mut vec![json!({}); 9], |_| panic!()).is_err());
}
#[test]
fn not_found_and_forbidden_are_distinct() {
    assert_eq!(
        api::parse("file.exists", response(404, b"")).unwrap(),
        json!({"exists":false})
    );
    assert!(api::parse("file.exists", response(403, b"")).is_err());
    assert_eq!(
        api::parse("file.download", response(200, &[0, 255])).unwrap()["base64"],
        "AP8="
    );
}
#[test]
fn changes_skip_unchanged() {
    let rows = vec![
        json!({"previous":[{"href":"a"},{"href":"b"},{"href":"c"}],"nextcloud":[{"href":"a"},{"href":"b","getetag":"2"},{"href":"d"}]}),
    ];
    let updates = changes::diff(&json!({}), rows).unwrap();
    assert_eq!(updates,json!([{"change":"updated","nextcloud":{"href":"b","getetag":"2"}},{"change":"created","nextcloud":{"href":"d"}},{"change":"deleted","nextcloud":{"href":"c"}}]).as_array().unwrap().clone());
    assert!(
        changes::diff(
            &json!({}),
            vec![json!({"previous":[],"nextcloud":[{"href":"a"},{"href":"a"}]})]
        )
        .is_err()
    );
}
#[test]
fn move_card() {
    let c =
        config(json!({"operation":"deck.move","board":1,"stack":2,"card":3,"stackId":4,"order":0}));
    run(&c, &mut [json!({})], |req| {
        assert!(req.url.ends_with("/boards/1/stacks/2/cards/3/reorder"));
        assert_eq!(
            serde_json::from_slice::<Value>(req.body.as_ref().unwrap()).unwrap(),
            json!({"stackId":4,"order":0})
        );
        Ok(response(204, b""))
    })
    .unwrap();
}
#[test]
fn complete_preserves_alarm_and_checks_version() {
    let c = config(json!({"operation":"task.complete","collection":"personal","filename":"x.ics"}));
    let mut methods = vec![];
    run(&c,&mut [json!({})],|req|{
methods.push(req.method.clone());
if req.method=="GET"{
let mut r=response(200,b"BEGIN:VCALENDAR\nBEGIN:VTODO\nSTATUS:NEEDS-ACTION\nBEGIN:VALARM\nACTION:DISPLAY\nEND:VALARM\nEND:VTODO\nEND:VCALENDAR");
r.headers.push(("ETag".into(),"\"a\"".into()));
return Ok(r)
}
assert!(req.headers.contains(&("If-Match".into(),"\"a\"".into())));
let s=std::str::from_utf8(req.body.as_ref().unwrap()).unwrap();
assert!(s.contains("END:VALARM\r\nSTATUS:COMPLETED"));
assert!(!s.contains("NEEDS-ACTION"));
Ok(response(204,b""))
}).unwrap();
    assert_eq!(methods, ["GET", "PUT"]);
}
#[test]
fn reports() {
    for (name, args, tag) in [
        (
            "event.list",
            json!({"start":"20270101T000000Z","end":"20270201T000000Z"}),
            "time-range",
        ),
        ("contact.search", json!({"search":"A&B<"}), "text-match"),
    ] {
        let xml = dav::query(name, "u", &args).unwrap();
        let doc = roxmltree::Document::parse(&xml).unwrap();
        assert!(doc.descendants().any(|n| n.has_tag_name(tag)));
    }
}
#[test]
fn group_membership() {
    let c = config(json!({"operation":"group.remove","userid":"a+b","groupid":"team"}));
    run(&c, &mut [json!({})], |req| {
        assert_eq!(req.method, "DELETE");
        assert!(req.url.ends_with("/cloud/users/a%2Bb/groups"));
        assert_eq!(
            req.body.as_deref(),
            Some(br#"{"groupid":"team"}"#.as_slice())
        );
        Ok(response(204, b""))
    })
    .unwrap();
}
#[test]
fn custom_request_is_relative() {
    let c = config(
        json!({"operation":"system.request","endpoint":"ocs/v2.php/cloud/users","options":{"search":"a & b"}}),
    );
    run(&c, &mut [json!({})], |req| {
        assert_eq!(
            req.url,
            "https://cloud.example/nc/ocs/v2.php/cloud/users?search=a%20%26%20b"
        );
        Ok(response(204, b""))
    })
    .unwrap();
}
#[test]
fn talk_file_share() {
    let c = config(json!({"operation":"talk.file","path":"/a","shareWith":"room"}));
    run(&c, &mut [json!({})], |req| {
        assert_eq!(
            serde_json::from_slice::<Value>(req.body.as_ref().unwrap()).unwrap()["shareType"],
            10
        );
        Ok(response(201, b""))
    })
    .unwrap();
}
fn config(mut c: Value) -> Value {
    c["credential"] = json!({"url":"https://cloud.example/nc/","fields":{"username":"a@b"}});
    c
}
fn response(status: u16, body: &[u8]) -> HttpResponse {
    HttpResponse {
        status,
        body: body.into(),
        headers: vec![],
    }
}
#[test]
fn upload_batch() {
    let c = config(
        json!({"operation":"file.upload","path":"{{file}}","content":"{{data}}","base64":true,"parents":true}),
    );
    let mut rows = [
        json!({"file":"A b/c","data":"AP8="}),
        json!({"file":"x","data":"AP8="}),
    ];
    let mut calls = vec![];
    run(&c, &mut rows, |req| {
        calls.push(req.url.clone());
        if req.method == "MKCOL" {
            return Ok(response(405, b""));
        }
        assert_eq!(req.body.as_deref(), Some(&[0, 255][..]));
        assert!(req.headers.contains(&("If-None-Match".into(), "*".into())));
        Ok(response(201, b""))
    })
    .unwrap();
    assert_eq!(calls.len(), 3);
    assert_eq!(
        calls[1],
        "https://cloud.example/nc/remote.php/dav/files/a%40b/A%20b/c"
    );
    assert_eq!(
        rows[1],
        json!({"file":"x","data":"AP8=","nextcloud":{"status":201,"etag":null}})
    );
}
#[test]
fn preflight_before_delete() {
    let c = config(json!({"operation":"file.delete","path":"{{p}}"}));
    assert!(
        run(
            &c,
            &mut [json!({"p":"ok"}), json!({"p":"../bad"})],
            |_| panic!()
        )
        .is_err()
    );
}
#[test]
fn sharing() {
    let c = config(
        json!({"operation":"share.public","path":"/a","options":{"permissions":4},"shareWith":"stale"}),
    );
    let mut rows = [json!({})];
    run(&c, &mut rows, |req| {
        assert_eq!(
            serde_json::from_slice::<Value>(req.body.as_ref().unwrap()).unwrap(),
            json!({"path":"/a","permissions":4,"shareType":3})
        );
        Ok(response(
            200,
            br#"{"ocs":{"meta":{"status":"ok"},"data":{"id":7}}}"#,
        ))
    })
    .unwrap();
    assert_eq!(rows[0]["nextcloud"]["id"], 7);
    assert!(
        api::parse(
            "share.get",
            response(200, br#"{"ocs":{"meta":{"status":"failure"}}}"#)
        )
        .is_err()
    );
}
#[test]
fn dav_multistatus() {
    let xml=br#"<multistatus xmlns="DAV:"><response><href>/x</href><propstat><prop><displayname>A &amp; B</displayname></prop><status>HTTP/1.1 200 OK</status></propstat><propstat><prop><displayname/></prop><status>HTTP/1.1 404 Not Found</status></propstat></response></multistatus>"#;
    assert_eq!(
        dav::parse(xml).unwrap(),
        json!([{"href":"/x","displayname":"A & B"}])
    );
}
