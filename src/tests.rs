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
    let checked =
        wormation_plugin_sdk::forms::schema(serde_json::from_str(&schema).unwrap()).unwrap();
    let field = checked["fields"].as_array().unwrap().last().unwrap();
    assert_eq!(field["name"], "keepInputAndSnapshot");
    assert_eq!(field["label"], "Keep input and snapshot");
    assert_eq!(field["type"], "boolean");
    assert_eq!(field["widget"], "checkbox");
    assert_eq!(field["default"], false);
    assert_eq!(field["runtimeExpression"], false);
}
#[test]
fn request_budget_is_checked_before_network() {
    let c = config(json!({"operation":"task.complete","collection":"personal","filename":"x.ics"}));
    assert!(run(&c, vec![json!({}); 9], |_| panic!()).is_err());
    let c = config(json!({"operation":"file.upload","parents":true,"path":"a/b/c","content":"x"}));
    assert!(run(&c, vec![json!({}); 6], |_| panic!()).is_err());
    let c = config(json!({"operation":"file.upload","parents":true,
                          "path":format!("{}file", "dir/".repeat(16)), "content":"x"}));
    assert!(matches!(
        run(&c, vec![json!({})], |_| panic!()),
        Err(NodeError::Config(_))
    ));
    let mut calls = 0;
    let c = config(json!({}));
    run(&c, vec![json!({}); 16], |_| {
        calls += 1;
        Ok(response(200, b"[]"))
    })
    .unwrap();
    assert_eq!(calls, 16);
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
    run(&c, vec![json!({})], |req| {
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
    let output = run(&c, vec![json!({})], |req| {
        methods.push(req.method.clone());
        if req.method == "GET" {
            let mut r = response(200, b"BEGIN:VCALENDAR\nBEGIN:VTODO\nSTATUS:NEEDS-ACTION\nBEGIN:VALARM\nACTION:DISPLAY\nEND:VALARM\nEND:VTODO\nEND:VCALENDAR");
            r.headers.push(("ETag".into(), "\"a\"".into()));
            return Ok(r);
        }
        assert!(req.headers.contains(&("If-Match".into(),"\"a\"".into())));
        let s = std::str::from_utf8(req.body.as_ref().unwrap()).unwrap();
        assert!(s.contains("END:VALARM\r\nSTATUS:COMPLETED"));
        assert!(!s.contains("NEEDS-ACTION"));
        Ok(response(204,b""))
    }).unwrap();
    assert_eq!(methods, ["GET", "PUT"]);
    assert_eq!(output, json!([{"status":204,"etag":null}]).to_string());
}

#[test]
fn task_conflict_stops_without_retrying() {
    let c = config(json!({"operation":"task.complete","collection":"personal","filename":"x.ics"}));
    let mut calls = vec![];
    let result = run(&c, vec![json!({}); 2], |req| {
        calls.push(req.method.clone());
        if req.method == "GET" {
            let mut r = response(200, b"BEGIN:VTODO\nEND:VTODO");
            r.headers.push(("ETag".into(), "\"a\"".into()));
            return Ok(r);
        }
        Ok(response(412, b"conflict"))
    });
    assert!(matches!(result, Err(NodeError::Execution(e)) if e.contains("412")));
    assert_eq!(calls, ["GET", "PUT"]);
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
    run(&c, vec![json!({})], |req| {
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
    run(&c, vec![json!({})], |req| {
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
    run(&c, vec![json!({})], |req| {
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
        json!({"operation":"file.upload","path":"{{file}}","content":"{{data}}","base64":true,"parents":true,"keepInputAndSnapshot":true}),
    );
    let rows = vec![
        json!({"file":"A b/c","data":"AP8="}),
        json!({"file":"x","data":"AP8="}),
    ];
    let mut calls = vec![];
    let output = run(&c, rows, |req| {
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
        output,
        json!([{"file":"A b/c","data":"AP8=","nextcloud":{"status":201,"etag":null}},
               {"file":"x","data":"AP8=","nextcloud":{"status":201,"etag":null}}])
        .to_string()
    );
}
#[test]
fn preflight_before_delete() {
    let c = config(json!({"operation":"file.delete","path":"{{p}}"}));
    assert!(
        run(
            &c,
            vec![json!({"p":"ok"}), json!({"p":"../bad"})],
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
    let output = run(&c, vec![json!({})], |req| {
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
    assert_eq!(output, json!([{"id":7}]).to_string());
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

#[test]
fn direct_status_and_custom_response_contract() {
    let c = config(json!({}));
    let result = run(&c, vec![json!({"input":"ignored"})], |req| {
        assert_eq!(req.url, "https://cloud.example/nc/status.php");
        Ok(response(200, br#"{"installed":true}"#))
    })
    .unwrap();
    assert_eq!(result, r#"[{"installed":true}]"#);

    for (body, expected) in [
        (
            json!({"id":7,"body":"note","headers":[],"status":"open"}),
            json!([{"id":7,"body":"note","headers":[],"status":"open"}]),
        ),
        (
            json!({"items":[1,2],"next":"p"}),
            json!([{"items":[1,2],"next":"p"}]),
        ),
        (
            json!([{"id":1},2,null,[3],2]),
            json!([{"id":1},{"value":2},{"value":null},{"value":[3]},{"value":2}]),
        ),
        (json!([]), json!([])),
        (json!(null), json!([{}])),
        (json!(false), json!([{"value":false}])),
        (json!("ok"), json!([{"value":"ok"}])),
        (json!(""), json!([{"value":""}])),
    ] {
        let mut cfg = config(json!({"operation":"system.request","endpoint":"custom"}));
        for keep in [None, Some(false), Some(true)] {
            if let Some(flag) = keep {
                cfg["keepInputAndSnapshot"] = json!(flag);
            }
            let mut calls = 0;
            let actual = run(&cfg, vec![json!({"source":1,"nextcloud":"old"})], |req| {
                calls += 1;
                assert_eq!(req.url, "https://cloud.example/nc/custom");
                Ok(response(200, body.to_string().as_bytes()))
            })
            .unwrap();
            assert_eq!(calls, 1);
            if keep == Some(true) {
                assert_eq!(actual, json!([{"source":1,"nextcloud":body}]).to_string());
            } else {
                assert_eq!(actual, expected.to_string());
            }
        }
    }
}

#[test]
fn preserve_input_and_result_order_across_empty_lists() {
    let c = config(json!({"operation":"system.request","endpoint":"{{key}}"}));
    for first in [json!([]), json!([{"id":"a"}])] {
        let mut calls = vec![];
        let items = run(
            &c,
            vec![json!({"key":"first"}), json!({"key":"second"})],
            |req| {
                calls.push(req.url.clone());
                if calls.len() == 1 {
                    Ok(response(200, first.to_string().as_bytes()))
                } else {
                    Ok(response(200, br#"[{"id":"b"},{"id":"b"}]"#))
                }
            },
        )
        .unwrap();
        assert_eq!(
            calls,
            [
                "https://cloud.example/nc/first",
                "https://cloud.example/nc/second"
            ]
        );
        let mut expected = first;
        expected
            .as_array_mut()
            .unwrap()
            .extend(vec![json!({"id":"b"}); 2]);
        assert_eq!(items, expected.to_string());
    }
}

#[test]
fn snapshot_flag_validates_before_dispatch() {
    for bad in [json!(null), json!("false"), json!(1), json!({})] {
        let c = config(json!({"keepInputAndSnapshot":bad}));
        assert!(matches!(
            run(&c, vec![json!({})], |_| panic!()),
            Err(NodeError::Config(_))
        ));
    }
}

#[test]
fn invalid_replies_stop_before_next_input() {
    for keep in [true, false] {
        let c = config(json!({"operation":"share.list","keepInputAndSnapshot":keep}));
        for bad in [
            response(403, b"private"),
            response(200, b"invalid json"),
            response(200, br#"{"ocs":{"meta":{"status":"failure"},"data":[]}}"#),
            response(200, br#"{"ocs":{"meta":{"status":"ok"}}}"#),
        ] {
            let mut reply = Some(bad);
            let result = run(&c, vec![json!({}); 2], |_| Ok(reply.take().unwrap()));
            assert!(matches!(result, Err(NodeError::Execution(_))));
            assert!(reply.is_none());
        }
    }
}

#[test]
fn dav_and_empty_talk_snapshots_reach_changes() {
    let mut c = config(json!({"operation":"file.list","path":"/"}));
    let input = json!({"previous":[{"href":"/x"}],"source":1});
    let xml = br#"<multistatus xmlns="DAV:"><response><href>/x</href></response><response><href>/y</href></response></multistatus>"#;
    let list = |cfg: &Value| run(cfg, vec![input.clone()], |_| Ok(response(207, xml))).unwrap();
    assert_eq!(list(&c), json!([{"href":"/x"},{"href":"/y"}]).to_string());
    c["keepInputAndSnapshot"] = json!(true);
    let full = serde_json::from_str(&list(&c)).unwrap();
    assert_eq!(
        changes::diff(&json!({}), full).unwrap(),
        vec![json!({"source":1,"change":"created","nextcloud":{"href":"/y"}})]
    );

    let mut c = config(json!({"operation":"talk.messages","token":"room"}));
    let talk = |cfg: &Value| {
        run(cfg, vec![json!({"previous":[{"id":7}]})], |_| {
            Ok(response(304, b""))
        })
        .unwrap()
    };
    assert_eq!(talk(&c), "[]");
    c["keepInputAndSnapshot"] = json!(true);
    let empty = talk(&c);
    assert_eq!(
        empty,
        json!([{"previous":[{"id":7}],"nextcloud":[]}]).to_string()
    );
    assert_eq!(
        changes::diff(&json!({"key":"id"}), serde_json::from_str(&empty).unwrap()).unwrap(),
        vec![json!({"change":"deleted","nextcloud":{"id":7}})]
    );
    let duplicate = json!({"previous":[{"id":1},{"id":1}],"nextcloud":[]});
    assert!(changes::diff(&json!({"key":"id"}), vec![duplicate]).is_err());
}

#[test]
fn file_and_calendar_results_preserve_service_fields() {
    let c = config(json!({"operation":"file.exists","path":"missing"}));
    assert_eq!(
        run(&c, vec![json!({})], |_| Ok(response(404, b""))).unwrap(),
        r#"[{"exists":false}]"#
    );
    for (cfg, bytes, expected) in [
        (
            json!({"operation":"file.download","path":"demo"}),
            &[0, 255][..],
            json!([{"etag":"v2","base64":"AP8="}]),
        ),
        (
            json!({"operation":"task.get","collection":"personal","filename":"x.ics"}),
            b"VTODO",
            json!([{"etag":"v2","content":"VTODO"}]),
        ),
    ] {
        let items = run(&config(cfg), vec![json!({})], |_| {
            let mut reply = response(200, bytes);
            reply.headers.push(("ETag".into(), "v2".into()));
            Ok(reply)
        })
        .unwrap();
        assert_eq!(items, expected.to_string());
    }
}

#[test]
fn successful_parent_creation_only_returns_final_receipt() {
    let c = config(json!({"operation":"file.upload","parents":true,"path":"a/b/c","content":"x"}));
    let mut calls = vec![];
    let items = run(&c, vec![json!({})], |req| {
        calls.push(req.method.clone());
        Ok(response(if req.method == "MKCOL" { 201 } else { 204 }, b""))
    })
    .unwrap();
    assert_eq!(calls, ["MKCOL", "MKCOL", "PUT"]);
    assert_eq!(items, json!([{"status":204,"etag":null}]).to_string());
}

#[test]
fn output_ceilings_include_preceding_inputs_and_json_framing() {
    let c = config(json!({"operation":"system.request","endpoint":"test"}));
    let many = serde_json::to_vec(&vec![0; MAX_ITEMS]).unwrap();
    let mut calls = 0;
    let result = run(&c, vec![json!({}); 3], |_| {
        calls += 1;
        Ok(response(200, if calls == 1 { &many } else { b"[1]" }))
    });
    assert!(matches!(result, Err(NodeError::Execution(e)) if e.contains("100000")));
    assert_eq!(calls, 2);

    // Eight equal strings: the opening bracket takes the place of the first comma.
    let size = MAX_BYTES / 8 - r#"{"value":""},"#.len();
    let reply = serde_json::to_vec(&"x".repeat(size)).unwrap();
    let shorter = serde_json::to_vec(&"x".repeat(size - 1)).unwrap();
    let mut calls = 0;
    let at_limit = run(&c, vec![json!({}); 8], |_| {
        calls += 1;
        Ok(response(200, if calls == 8 { &shorter } else { &reply }))
    })
    .unwrap();
    assert_eq!(at_limit.len(), MAX_BYTES);
    let result = run(&c, vec![json!({}); 8], |_| Ok(response(200, &reply)));
    assert!(matches!(result, Err(NodeError::Execution(e)) if e.contains("16 MiB")));
}
