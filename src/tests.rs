use super::*;

struct Mock<'a, F> {
    cfg: &'a Value,
    rows: &'a [Value],
    send: F,
}
impl<F: FnMut(&HttpRequest) -> Result<HttpResponse>> Runtime for Mock<'_, F> {
    fn render(&mut self, field: &str, origin: &Source) -> Result<Value> {
        let value = &self.cfg[field];
        if let Some(key) = value
            .as_str()
            .and_then(|s| s.strip_prefix("{{ $json."))
            .and_then(|s| s.strip_suffix(" }}"))
        {
            return Ok(self.rows[origin.index as usize][key].clone());
        }
        Ok(value.clone())
    }
    fn fetch(&mut self, req: &HttpRequest) -> Result<HttpResponse> {
        (self.send)(req)
    }
    fn download(&mut self, req: &HttpRequest) -> Result<Value> {
        let res = self.fetch(req)?;
        Ok(serde_json::from_slice(&res.body).unwrap())
    }
}
fn run(
    cfg: &Value,
    rows: Vec<Value>,
    send: impl FnMut(&HttpRequest) -> Result<HttpResponse>,
) -> Result<String> {
    let mut mock = Mock {
        cfg,
        rows: &rows,
        send,
    };
    let outcomes = execute("nextcloud.api", cfg, rows.clone(), None, false, &mut mock)?;
    let items = outcomes
        .into_iter()
        .map(|o| match o {
            Outcome::Item(i) => i.item,
            _ => panic!(),
        })
        .collect::<Vec<_>>();
    Ok(format!("[{}]", items.join(",")))
}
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
        let mut mock = Mock {
            cfg: &cfg,
            rows: &[],
            send: |_: &HttpRequest| panic!(),
        };
        let args = catalog::arguments(op, &cfg, &source(0), &mut mock).unwrap();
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
fn diff(cfg: &Value, rows: Vec<Value>) -> Result<Vec<Value>> {
    let mut out = Output {
        outcomes: vec![],
        bytes: 2,
        collect: false,
    };
    changes::run(cfg, rows, &mut out)?;
    Ok(out
        .outcomes
        .into_iter()
        .map(|row| match row {
            Outcome::Item(i) => serde_json::from_str(&i.item).unwrap(),
            _ => panic!(),
        })
        .collect())
}
#[test]
fn changes_skip_unchanged() {
    let rows = vec![
        json!({"previous":[{"href":"a"},{"href":"b"},{"href":"c"}],"nextcloud":[{"href":"a"},{"href":"b","getetag":"2"},{"href":"d"}]}),
    ];
    let updates = diff(&json!({}), rows).unwrap();
    assert_eq!(updates,json!([{"change":"updated","nextcloud":{"href":"b","getetag":"2"}},{"change":"created","nextcloud":{"href":"d"}},{"change":"deleted","nextcloud":{"href":"c"}}]).as_array().unwrap().clone());
    assert!(
        diff(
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
    let c =
        config(json!({"operation":"group.remove","userid":"a+b","groupid":"team","confirm":true}));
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
    if let Some((resource, _)) = c["operation"].as_str().and_then(|s| s.split_once('.')) {
        c["resource"] = json!(resource);
    }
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
        json!({"operation":"file.upload","path":"{{ $json.file }}","content":"{{ $json.data }}","base64":true,"parents":true,"keepInputAndSnapshot":true}),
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
    let c = config(json!({"operation":"file.delete","path":"{{ $json.p }}","confirm":true}));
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
    let c = config(json!({"operation":"system.request","endpoint":"{{ $json.key }}"}));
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
            assert!(matches!(
                result,
                Err(NodeError::Execution(_) | NodeError::Fatal(_))
            ));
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
        diff(&json!({}), full).unwrap(),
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
        diff(&json!({"key":"id"}), serde_json::from_str(&empty).unwrap()).unwrap(),
        vec![json!({"change":"deleted","nextcloud":{"id":7}})]
    );
    let duplicate = json!({"previous":[{"id":1},{"id":1}],"nextcloud":[]});
    assert!(diff(&json!({"key":"id"}), vec![duplicate]).is_err());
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
    assert!(matches!(result, Err(NodeError::Fatal(e)) if e.contains("100000")));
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
    assert!(matches!(result, Err(NodeError::Fatal(e)) if e.contains("16 MiB")));
}

#[test]
fn published_forms_and_capabilities() {
    let descriptors = Nextcloud::descriptors();
    assert_eq!(descriptors.len(), 4);
    for d in descriptors {
        assert!(!d.automatic_retry);
        assert!(d.config_schema.len() < 32768);
        let schema =
            wormation_plugin_sdk::forms::schema(serde_json::from_str(&d.config_schema).unwrap())
                .unwrap();
        let fields = schema["fields"].as_array().unwrap();
        assert!(fields.iter().all(|f| f["name"] != "credential"));
        for field in fields {
            assert!(
                field["description"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty()),
                "{}",
                field["name"]
            );
        }
        match d.kind.as_str() {
            "nextcloud.read" | "nextcloud.api" => {
                assert_eq!(fields[0]["name"], "resource");
                assert_eq!(fields[1]["dependsOn"], "resource");
                for field in &fields[..2] {
                    assert_eq!(field["searchable"], true);
                    assert_eq!(field["runtimeExpression"], false);
                }
                if d.kind == "nextcloud.api" {
                    assert_eq!(fields[0]["options"].as_array().unwrap().len(), 14);
                    assert_eq!(fields[1]["options"].as_array().unwrap().len(), 77);
                    assert_eq!(fields[1]["default"], "system.status");
                } else {
                    assert!(fields[1].get("default").is_none());
                    assert_eq!(schema["pagedReads"], true);
                }
            }
            "nextcloud.download" => assert_eq!(schema["downloadEnvelope"], true),
            "nextcloud.changes" => assert!(d.requires.is_empty()),
            _ => panic!(),
        }
    }
}

#[test]
fn picker_routes_follow_the_operation_and_connection() {
    for (routes, total) in [(pickers::api(), 14), (pickers::read(), 4)] {
        let routes = routes.as_object().unwrap();
        assert_eq!(routes.len(), total);
        for d in routes.values() {
            let path = d["path"].as_str().unwrap();
            if path.starts_with("/ocs/v2.php/") {
                assert_eq!(d["connection"], "token");
                assert_eq!(d["query"]["format"]["value"], "json");
            } else {
                assert!(path.starts_with("/index.php/apps/deck/api/v1.0/boards"));
                assert_eq!(d["connection"], "account");
            }
            assert!(!path.contains("/webhooks") && !path.contains("/shares"));
            for action in d["when"]["operation"].as_array().unwrap() {
                assert_ne!(action, "user.create");
                assert_ne!(action, "group.create");
            }
        }
    }
    let routes = pickers::api();
    assert_eq!(routes["card"]["items"], "/cards");
    assert_eq!(routes["card"]["value"], "/id");
    assert_eq!(
        routes["roomRecipient"]["when"]["operation"],
        json!(["talk.file"])
    );
    assert_eq!(routes["roomRecipient"]["value"], "/token");
}

#[test]
fn errors_explain_recovery_without_returning_server_text() {
    for (status, hint) in [
        (401, "app password"),
        (403, "confirmation"),
        (404, "installed app"),
        (429, "rate limited"),
        (503, "verify any write"),
    ] {
        for (code, body) in [
            (status, "private response".to_owned()),
            (200, json!({"ocs":{"meta":{"status":"failure","statuscode":status,"message":"private response"}}}).to_string())
        ] {
            let err = api::parse("user.create",response(code,body.as_bytes())).unwrap_err();
            assert_eq!(matches!(err, NodeError::Fatal(_)),matches!(status,401|403));
            let text = format!("{err:?}");
            assert!(text.contains(hint) && text.contains(&status.to_string()) && !text.contains("private response"));
        }
    }
}

#[test]
fn reject_incompatible_actions_and_unconfirmed_writes_before_network() {
    for cfg in [
        json!({"operation":"file.delete","path":"one"}),
        json!({"operation":"user.disable","userid":"one","confirm":"true"}),
        json!({"operation":"group.remove","groupid":"g","userid":"u","confirmDelete":true}),
        json!({"operation":"system.request","method":"DELETE","endpoint":"a","confirm":true}),
        json!({"operation":"system.request","method":"POST","endpoint":"a","$expressions":{"method":"DELETE"}}),
        json!({"operation":"file.move","path":"ok","destination":"../bad"}),
    ] {
        assert!(matches!(
            run(&config(cfg), vec![json!({})], |_| panic!()),
            Err(NodeError::Config(_))
        ));
    }
    assert!(catalog::lookup(&json!({"resource":"talk","operation":"file.info"})).is_err());
    assert!(
        catalog::lookup(
            &json!({"resource":"system","operation":"system.status","confirm":"stale"})
        )
        .is_ok()
    );
}

fn read_window(
    cfg: Value,
    offset: u32,
    total: u32,
    count: usize,
    send: impl FnMut(&HttpRequest) -> Result<HttpResponse>,
) -> Result<Vec<Outcome>> {
    let cfg = config(cfg);
    let mut mock = Mock {
        cfg: &cfg,
        rows: &[],
        send,
    };
    execute(
        "nextcloud.read",
        &cfg,
        vec![json!({}); count],
        Some(BatchWindow { offset, total }),
        true,
        &mut mock,
    )
}

#[test]
fn read_preserves_global_indices_and_fails_closed_on_denial() {
    let cfg = json!({"operation":"file.exists","path":"a","allPages":"stale"});
    let mut codes = [404, 500, 404].into_iter();
    let items = read_window(cfg.clone(), 15, 18, 3, |r| {
        assert_eq!(r.method, "PROPFIND");
        Ok(response(codes.next().unwrap(), b"private"))
    })
    .unwrap();
    assert!(
        matches!(&items[0],Outcome::Item(row) if row.origin.as_ref().unwrap().index==15 && row.item.contains("false"))
    );
    assert!(
        matches!(&items[1],Outcome::Failure(err) if err.origin.index==16 && !err.message.contains("private"))
    );
    assert!(matches!(&items[2],Outcome::Item(row) if row.origin.as_ref().unwrap().index==17));
    assert!(matches!(
        read_window(cfg.clone(), 0, 1, 1, |_| Ok(response(403, b""))),
        Err(NodeError::Fatal(_))
    ));
    assert!(
        read_window(cfg.clone(), 0, 0, 0, |_| panic!())
            .unwrap()
            .is_empty()
    );
    assert!(read_window(cfg, 0, 1025, 1, |_| panic!()).is_err());
    assert!(
        read_window(
            json!({"operation":"file.delete","confirm":true}),
            0,
            1,
            1,
            |_| panic!()
        )
        .is_err()
    );
}

#[test]
fn provisioning_bounds_and_atomic_page_results() {
    let mut cfg =
        json!({"operation":"user.list","offset":3,"limit":2,"allPages":true,"search":"a b"});
    let mut calls = 0;
    let items = read_window(cfg.clone(), 0, 1, 1, |r| {
        assert!(
            r.url
                .ends_with(&format!("?limit=2&offset={}&search=a%20b", 3 + 2 * calls))
        );
        calls += 1;
        Ok(response(
            200,
            if calls == 1 {
                br#"{"ocs":{"meta":{"status":"ok"},"data":{"users":["a","b"]}}}"#
            } else {
                br#"{"ocs":{"meta":{"status":"ok"},"data":{"users":["c"]}}}"#
            },
        ))
    })
    .unwrap();
    assert_eq!(items.len(), 3);
    assert!(matches!(&items[2],Outcome::Item(row) if row.item==r#"{"userid":"c"}"#));
    assert!(read_window(cfg.clone(), 0, 103, 1, |_| panic!()).is_err());
    cfg["limit"] = json!(1);
    for repeat in [true, false] {
        let mut n = 0;
        let result = read_window(cfg.clone(), 0, 1, 1, |_| {
            n += 1;
            let id = if repeat { 1 } else { n };
            Ok(response(
                200,
                json!({"ocs":{"meta":{"status":"ok"},"data":{"users":[id.to_string()]}}})
                    .to_string()
                    .as_bytes(),
            ))
        })
        .unwrap();
        assert_eq!(n, if repeat { 2 } else { 10 });
        assert!(
            matches!(result.as_slice(),[Outcome::Failure(e)] if e.message.contains(if repeat {"Repeated"}else{"offset 13"}))
        );
    }
    cfg["limit"] = json!(101);
    assert!(read_window(cfg, 0, 1, 1, |_| panic!()).is_err());
}

#[test]
fn exact_destination_lookup_rejects_ambiguity() {
    let mut replies = [
        r#"[{"title":"Test","id":9,"boardId":2,"other":"secret"}]"#,
        r#"[{"title":"Test"},{"title":"Test"}]"#,
        r#"[{"title":"test"}]"#,
    ]
    .into_iter();
    let result = read_window(
        json!({"operation":"deck.findStack","board":"2","name":"Test"}),
        0,
        3,
        3,
        |req| {
            assert!(req.url.ends_with("/boards/2/stacks"));
            assert!(
                req.headers
                    .contains(&("OCS-APIRequest".into(), "true".into()))
            );
            Ok(response(200, replies.next().unwrap().as_bytes()))
        },
    )
    .unwrap();
    assert!(
        matches!(&result[0],Outcome::Item(row) if serde_json::from_str::<Value>(&row.item).unwrap()==json!({"title":"Test","id":9,"board":2}))
    );
    assert!(matches!(&result[1],Outcome::Failure(e) if e.message.contains("Multiple")));
    assert!(matches!(&result[2],Outcome::Failure(e) if e.message.contains("No exact")));
}

#[test]
fn dav_validates_origin_and_decodes_each_segment_once() {
    let cfg = config(json!({}));
    let conn = Connection::new(&cfg).unwrap();
    let base = "/nc/remote.php/dav/files/a%40b/Invoices";
    let response = |path: &str, typ: &str| {
        format!(
            r#"<response><href>{path}</href><propstat><prop><resourcetype>{typ}</resourcetype><getcontentlength>42</getcontentlength></prop><status>HTTP/1.1 200 OK</status></propstat></response>"#
        )
    };
    let parse = |rows: String| {
        files::metadata(
            &conn,
            "/Invoices",
            true,
            format!(
                r#"<multistatus xmlns="DAV:">{}{rows}</multistatus>"#,
                response(base, "<collection/>")
            )
            .as_bytes(),
        )
    };
    let file = response(
        &format!("https://cloud.example{base}/%C3%A9%20%2520%23.pdf"),
        "",
    );
    let folder = response(&format!("{base}/archive/"), "<collection/>");
    assert_eq!(parse(folder.clone()).unwrap(), json!([]));
    assert_eq!(
        parse(format!("{folder}{file}")).unwrap(),
        json!([{"path":"/Invoices/é %20#.pdf","filename":"é %20#.pdf","etag":null,"size":42,"contentType":null}])
    );
    assert!(parse(format!("{file}{file}")).is_err());
    for malformed in [
        file.replace("</href>", "<extra/></href>"),
        file.replace("HTTP/1.1", "invalid"),
        file.replace("42", "negative"),
        file.replace("<resourcetype>", "<resourcetype/><resourcetype>"),
        file.replace("<propstat>", "<status>HTTP/1.1 200 OK</status><propstat>"),
    ] {
        assert!(parse(malformed).is_err());
    }
    assert!(matches!(
        parse(file.replace("200 OK", "403 Forbidden")),
        Err(NodeError::Fatal(_))
    ));
    for bad in [
        "%2fother", "..", "%2E%2e", "%5C", "%fe", "%1", "a/b", "a?b", "a#b", "%00",
    ] {
        assert!(
            parse(response(&format!("{base}/{bad}"), "")).is_err(),
            "{bad}"
        );
    }
    for bad in [
        format!("https://other.example{base}/file"),
        format!("{base}2/file"),
        base.replace("a%40b", "bob"),
        base.replace("/nc/", "/"),
    ] {
        assert!(parse(response(&bad, "")).is_err());
    }
}

#[test]
fn snapshots_and_api_lists_preserve_item_origins_around_errors() {
    let rows = vec![
        json!({"previous":[],"nextcloud":[{"href":"a"},{"href":"b"}]}),
        json!({"previous":[],"nextcloud":[{}]}),
        json!({"previous":[{"href":"z"}],"nextcloud":[]}),
    ];
    let cfg = config(json!({"operation":"share.list"}));
    let mut replies = [
        response(200, br#"[{"id":1},{"id":2}]"#),
        response(404, b"private"),
        response(200, br#"[{"id":3}]"#),
    ]
    .into_iter();
    let mut mock = Mock {
        cfg: &cfg,
        rows: &rows,
        send: |_: &HttpRequest| Ok(replies.next().unwrap()),
    };
    for kind in ["nextcloud.changes", "nextcloud.api"] {
        let results = execute(kind, &cfg, rows.clone(), None, true, &mut mock).unwrap();
        let origins: Vec<_> = results
            .iter()
            .map(|result| match result {
                Outcome::Item(row) => (row.origin.as_ref().unwrap().index, true),
                Outcome::Failure(error) => (error.origin.index, false),
            })
            .collect();
        assert_eq!(origins, [(0, true), (0, true), (1, false), (2, true)]);
    }
}

#[test]
fn no_more_dispatch_after_lost_write_or_preflight_failure() {
    let cfg = config(json!({"operation":"talk.send","token":"t","message":"hi"}));
    let mut n = 0;
    let mut mock = Mock {
        cfg: &cfg,
        rows: &[],
        send: |_: &HttpRequest| {
            n += 1;
            Err(failed("private"))
        },
    };
    let result = execute(
        "nextcloud.api",
        &cfg,
        vec![json!({}); 2],
        None,
        true,
        &mut mock,
    );
    assert!(
        matches!(result,Err(NodeError::Fatal(s)) if s.contains("outcome unknown") && !s.contains("private"))
    );
    assert_eq!(n, 1);
    let cfg = config(json!({"path":"{{ $json.path }}"}));
    let rows = vec![json!({"path":"ok"}), json!({"path":"a/../b"})];
    let mut mock = Mock {
        cfg: &cfg,
        rows: &rows,
        send: |_: &HttpRequest| panic!(),
    };
    for input in [rows.clone(), vec![json!({}); 17]] {
        assert!(matches!(
            execute("nextcloud.download", &cfg, input, None, true, &mut mock),
            Err(NodeError::Config(_))
        ));
    }
}
