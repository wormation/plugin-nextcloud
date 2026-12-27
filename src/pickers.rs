use serde_json::{Value, json};

// Worker lookups send one GET without guest headers. Deck accepts Basic;
// OCS requires Bearer when OCS-APIRequest is absent. Never list public
// share URLs or webhook configurations to populate a picker.
fn deck(path: &str, items: &str, value: &str) -> Value {
    json!({"connection":"account","path":format!("/index.php/apps/deck/api/v1.0/boards{path}"),
           "items":items,"label":["/title"],"value":value,"detail":"/id"})
}

fn ocs(path: &str, items: &str, label: &str, value: &str) -> Value {
    json!({"connection":"token","path":format!("/ocs/v2.php/{path}"),
           "query":{"format":{"value":"json"}},"items":format!("/ocs/data{items}"),
           "label":[label,value],"value":value})
}

fn directory(list: &str) -> Value {
    let mut route = ocs(&format!("cloud/{list}"), &format!("/{list}"), "", "");
    route["label"] = json!([""]);
    route["search"] = json!("search");
    route["query"]["limit"] = json!({"value":"100"});
    route
}

fn for_actions(mut route: Value, target: &str, actions: &[&str]) -> Value {
    route["target"] = json!(target);
    route["when"] = json!({"operation":actions});
    route
}

pub fn api() -> Value {
    let mut routes = json!({});
    let room = ocs("apps/spreed/api/v4/room", "", "/displayName", "/token");
    let stack = deck("/{board}/stacks", "", "/id");
    // Use the operation inventory to restrict each picker to existing records.
    for (field, route) in [
        ("board", deck("", "", "/id")),
        ("stack", stack.clone()),
        ("stackId", stack),
        ("card", deck("/{board}/stacks/{stack}", "/cards", "/id")),
        ("token", room.clone()),
        (
            "attendeeId",
            ocs(
                "apps/spreed/api/v4/room/{token}/participants",
                "",
                "/displayName",
                "/attendeeId",
            ),
        ),
        ("userid", directory("users")),
        ("userId", directory("users")),
        ("newParticipant", directory("users")),
        ("groupid", directory("groups")),
    ] {
        let actions = super::catalog::OPS
            .iter()
            .filter(|op| {
                !matches!(op.0, "user.create" | "group.create")
                    && op.3.split_whitespace().any(|arg| arg == field)
            })
            .map(|op| op.0)
            .collect::<Vec<_>>();
        routes[field] = for_actions(route, field, &actions);
    }
    routes["roomRecipient"] = for_actions(room, "shareWith", &["talk.file"]);
    routes["userRecipient"] = for_actions(directory("users"), "shareWith", &["share.user"]);
    routes["groupRecipient"] = for_actions(directory("groups"), "shareWith", &["share.group"]);
    routes["notification"] = for_actions(
        ocs(
            "apps/notifications/api/v2/notifications",
            "",
            "/subject",
            "/notification_id",
        ),
        "id",
        &["notification.dismiss"],
    );
    routes
}

pub fn read() -> Value {
    json!({
        "board":for_actions(deck("", "", "/id"), "board", &["deck.findStack"]),
        "boardName":for_actions(deck("", "", "/title"), "name", &["deck.findBoard"]),
        "stackName":for_actions(deck("/{board}/stacks", "", "/title"), "name", &["deck.findStack"]),
        "roomName":for_actions(ocs("apps/spreed/api/v4/room", "", "/displayName", "/displayName"), "name", &["talk.findRoom"])
    })
}
