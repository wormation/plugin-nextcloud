use super::*;
use std::collections::BTreeMap;
pub const METHODS: &[&str] = &["GET", "POST", "PUT", "PATCH", "DELETE"];

// Operation, method, relative route, arguments (? marks optional).
pub type Op = (&'static str, &'static str, &'static str, &'static str);
pub const OPS: &[Op] = &[
    (
        "webhook.list",
        "GET",
        "ocs/v2.php/apps/webhook_listeners/api/v1/webhooks",
        "",
    ),
    (
        "webhook.create",
        "POST",
        "ocs/v2.php/apps/webhook_listeners/api/v1/webhooks",
        "event uri options?",
    ),
    (
        "webhook.update",
        "POST",
        "ocs/v2.php/apps/webhook_listeners/api/v1/webhooks/:id",
        "id event uri options?",
    ),
    (
        "webhook.delete",
        "DELETE",
        "ocs/v2.php/apps/webhook_listeners/api/v1/webhooks/:id",
        "id",
    ),
    (
        "deck.boards",
        "GET",
        "index.php/apps/deck/api/v1.0/boards",
        "options?",
    ),
    (
        "deck.stacks",
        "GET",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks",
        "board",
    ),
    (
        "deck.cards",
        "GET",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks/:stack",
        "board stack",
    ),
    (
        "deck.get",
        "GET",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks/:stack/cards/:card",
        "board stack card",
    ),
    (
        "deck.create",
        "POST",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks/:stack/cards",
        "board stack title options?",
    ),
    (
        "deck.update",
        "PUT",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks/:stack/cards/:card",
        "board stack card options",
    ),
    (
        "deck.move",
        "PUT",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks/:stack/cards/:card/reorder",
        "board stack card stackId order",
    ),
    (
        "deck.assign",
        "PUT",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks/:stack/cards/:card/assignUser",
        "board stack card userId",
    ),
    (
        "deck.archive",
        "PUT",
        "index.php/apps/deck/api/v1.0/boards/:board/stacks/:stack/cards/:card/archive",
        "board stack card",
    ),
    (
        "calendar.list",
        "PROPFIND",
        "remote.php/dav/calendars/:me/",
        "",
    ),
    (
        "event.list",
        "REPORT",
        "remote.php/dav/calendars/:me/:collection/",
        "collection start? end?",
    ),
    (
        "event.get",
        "GET",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename",
    ),
    (
        "event.create",
        "PUT",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename content",
    ),
    (
        "event.update",
        "PUT",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename content etag?",
    ),
    (
        "event.delete",
        "DELETE",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename etag?",
    ),
    (
        "task.lists",
        "PROPFIND",
        "remote.php/dav/calendars/:me/",
        "",
    ),
    (
        "task.list",
        "REPORT",
        "remote.php/dav/calendars/:me/:collection/",
        "collection",
    ),
    (
        "task.get",
        "GET",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename",
    ),
    (
        "task.create",
        "PUT",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename content",
    ),
    (
        "task.update",
        "PUT",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename content etag?",
    ),
    (
        "task.complete",
        "GET",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename",
    ),
    (
        "task.delete",
        "DELETE",
        "remote.php/dav/calendars/:me/:collection/:filename",
        "collection filename etag?",
    ),
    (
        "addressbook.list",
        "PROPFIND",
        "remote.php/dav/addressbooks/users/:me/",
        "",
    ),
    (
        "contact.list",
        "REPORT",
        "remote.php/dav/addressbooks/users/:me/:collection/",
        "collection",
    ),
    (
        "contact.search",
        "REPORT",
        "remote.php/dav/addressbooks/users/:me/:collection/",
        "collection search",
    ),
    (
        "contact.get",
        "GET",
        "remote.php/dav/addressbooks/users/:me/:collection/:filename",
        "collection filename",
    ),
    (
        "contact.create",
        "PUT",
        "remote.php/dav/addressbooks/users/:me/:collection/:filename",
        "collection filename content",
    ),
    (
        "contact.update",
        "PUT",
        "remote.php/dav/addressbooks/users/:me/:collection/:filename",
        "collection filename content etag?",
    ),
    (
        "contact.delete",
        "DELETE",
        "remote.php/dav/addressbooks/users/:me/:collection/:filename",
        "collection filename etag?",
    ),
    ("user.current", "GET", "ocs/v2.php/cloud/user", ""),
    ("user.list", "GET", "ocs/v2.php/cloud/users", "options?"),
    (
        "user.get",
        "GET",
        "ocs/v2.php/cloud/users/:userid",
        "userid",
    ),
    (
        "user.create",
        "POST",
        "ocs/v2.php/cloud/users",
        "userid options",
    ),
    (
        "user.update",
        "PUT",
        "ocs/v2.php/cloud/users/:userid",
        "userid key value",
    ),
    (
        "user.enable",
        "PUT",
        "ocs/v2.php/cloud/users/:userid/enable",
        "userid",
    ),
    (
        "user.disable",
        "PUT",
        "ocs/v2.php/cloud/users/:userid/disable",
        "userid",
    ),
    (
        "user.delete",
        "DELETE",
        "ocs/v2.php/cloud/users/:userid",
        "userid",
    ),
    ("group.list", "GET", "ocs/v2.php/cloud/groups", "options?"),
    (
        "group.create",
        "POST",
        "ocs/v2.php/cloud/groups",
        "groupid options?",
    ),
    (
        "group.add",
        "POST",
        "ocs/v2.php/cloud/users/:userid/groups",
        "userid groupid",
    ),
    (
        "group.remove",
        "DELETE",
        "ocs/v2.php/cloud/users/:userid/groups",
        "userid groupid",
    ),
    (
        "talk.send",
        "POST",
        "ocs/v2.php/apps/spreed/api/v1/chat/:token",
        "token message options?",
    ),
    (
        "talk.messages",
        "GET",
        "ocs/v2.php/apps/spreed/api/v1/chat/:token",
        "token options?",
    ),
    (
        "talk.rooms",
        "GET",
        "ocs/v2.php/apps/spreed/api/v4/room",
        "options?",
    ),
    (
        "talk.create",
        "POST",
        "ocs/v2.php/apps/spreed/api/v4/room",
        "roomType options?",
    ),
    (
        "talk.participants",
        "GET",
        "ocs/v2.php/apps/spreed/api/v4/room/:token/participants",
        "token",
    ),
    (
        "talk.add",
        "POST",
        "ocs/v2.php/apps/spreed/api/v4/room/:token/participants",
        "token newParticipant options?",
    ),
    (
        "talk.remove",
        "DELETE",
        "ocs/v2.php/apps/spreed/api/v4/room/:token/attendees",
        "token attendeeId",
    ),
    (
        "talk.file",
        "POST",
        "ocs/v2.php/apps/files_sharing/api/v1/shares",
        "path shareWith options?",
    ),
    (
        "notification.list",
        "GET",
        "ocs/v2.php/apps/notifications/api/v2/notifications",
        "",
    ),
    (
        "notification.dismiss",
        "DELETE",
        "ocs/v2.php/apps/notifications/api/v2/notifications/:id",
        "id",
    ),
    (
        "system.request",
        "GET",
        ":endpoint",
        "endpoint method options?",
    ),
    ("system.status", "GET", "status.php", ""),
    (
        "system.capabilities",
        "GET",
        "ocs/v2.php/cloud/capabilities",
        "",
    ),
    (
        "file.list",
        "PROPFIND",
        "remote.php/dav/files/:me/:path",
        "path",
    ),
    (
        "file.info",
        "PROPFIND",
        "remote.php/dav/files/:me/:path",
        "path",
    ),
    (
        "file.exists",
        "PROPFIND",
        "remote.php/dav/files/:me/:path",
        "path",
    ),
    ("file.quota", "PROPFIND", "remote.php/dav/files/:me/", ""),
    ("file.search", "SEARCH", "remote.php/dav/", "search"),
    (
        "file.download",
        "GET",
        "remote.php/dav/files/:me/:path",
        "path",
    ),
    (
        "file.upload",
        "PUT",
        "remote.php/dav/files/:me/:path",
        "path content base64? overwrite? parents?",
    ),
    (
        "file.mkdir",
        "MKCOL",
        "remote.php/dav/files/:me/:path",
        "path",
    ),
    (
        "file.move",
        "MOVE",
        "remote.php/dav/files/:me/:path",
        "path destination overwrite?",
    ),
    (
        "file.copy",
        "COPY",
        "remote.php/dav/files/:me/:path",
        "path destination overwrite?",
    ),
    (
        "file.delete",
        "DELETE",
        "remote.php/dav/files/:me/:path",
        "path",
    ),
    (
        "share.public",
        "POST",
        "ocs/v2.php/apps/files_sharing/api/v1/shares",
        "path options?",
    ),
    (
        "share.user",
        "POST",
        "ocs/v2.php/apps/files_sharing/api/v1/shares",
        "path shareWith options?",
    ),
    (
        "share.group",
        "POST",
        "ocs/v2.php/apps/files_sharing/api/v1/shares",
        "path shareWith options?",
    ),
    (
        "share.email",
        "POST",
        "ocs/v2.php/apps/files_sharing/api/v1/shares",
        "path shareWith options?",
    ),
    (
        "share.list",
        "GET",
        "ocs/v2.php/apps/files_sharing/api/v1/shares",
        "options?",
    ),
    (
        "share.get",
        "GET",
        "ocs/v2.php/apps/files_sharing/api/v1/shares/:id",
        "id",
    ),
    (
        "share.update",
        "PUT",
        "ocs/v2.php/apps/files_sharing/api/v1/shares/:id",
        "id options",
    ),
    (
        "share.delete",
        "DELETE",
        "ocs/v2.php/apps/files_sharing/api/v1/shares/:id",
        "id",
    ),
];
pub fn lookup(config: &Value) -> Result<Op> {
    if !config.is_object() {
        return Err(invalid("Expected config object"));
    }
    let name = config
        .get("operation")
        .map_or(Some("system.status"), Value::as_str);
    OPS.iter()
        .copied()
        .find(|op| Some(op.0) == name)
        .ok_or_else(|| invalid("Unknown operation"))
}
fn boolean(key: &str) -> bool {
    matches!(key, "base64" | "overwrite" | "parents")
}
pub fn schema() -> String {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut options = vec![];
    let mut ops = OPS.to_vec();
    ops.sort_by_key(|op| op.0);
    for (name, _, _, args) in ops {
        let (resource, action) = name.split_once('.').unwrap();
        let title = |s: &str| format!("{}{}", s[..1].to_uppercase(), &s[1..]);
        options
            .push(json!({"value":name,"label":format!("{} · {}",title(resource),title(action))}));
        for key in args.split_whitespace() {
            groups
                .entry(key.trim_end_matches('?'))
                .or_default()
                .push(name);
        }
    }
    let mut fields = vec![
        json!({"name":"operation","label":"Operation","type":"select","default":"system.status","options":options}),
    ];
    for (key, names) in groups {
        let label = match key {
            "options" => "Additional API parameters (JSON object)",
            "parents" => "Create missing directories",
            "base64" => "Decode Base64 input",
            "content" => "Content or {{itemField}}",
            "stackId" => "Destination stack ID",
            "token" => "Room token",
            "etag" => "ETag (optional)",
            "shareWith" => "Recipient or room token",
            "uri" => "Webhook callback URL",
            "endpoint" => "Relative API path",
            "start" => "Start (UTC, YYYYMMDDTHHMMSSZ)",
            "end" => "End (UTC, YYYYMMDDTHHMMSSZ)",
            _ => key,
        };
        let mut field =
            json!({"name":key,"type":"string","label":label,"showIf":{"operation":names}});
        if key == "method" {
            field["type"] = json!("select");
            field["default"] = json!("GET");
            field["options"] = json!(
                METHODS
                    .iter()
                    .map(|m| json!({"label":m,"value":m}))
                    .collect::<Vec<_>>()
            );
        } else if boolean(key) {
            field["type"] = json!("boolean");
            field["default"] = json!(false)
        } else if matches!(key, "options" | "content") {
            field["type"] = json!("text")
        }
        fields.push(field)
    }
    fields.push(
        json!({"name":"keepInputAndSnapshot","label":"Keep input and snapshot",
               "type":"boolean","widget":"checkbox","default":false,"runtimeExpression":false,
               "description":"Keep each input with the complete result in nextcloud, including empty lists. Enable for Nextcloud Changes."}),
    );
    json!({"fields":fields}).to_string()
}
pub fn arguments(op: Op, cfg: &Value, row: &Value) -> Result<Value> {
    let mut out = json!({});
    for token in op.3.split_whitespace() {
        let key = token.trim_end_matches('?');
        let mut val = cfg[key].clone();
        if key == "method" && val.is_null() {
            val = json!("GET")
        }
        if let Some(field) = val
            .as_str()
            .and_then(|s| s.strip_prefix("{{"))
            .and_then(|s| s.strip_suffix("}}"))
        {
            val = row
                .get(field.trim())
                .ok_or_else(|| invalid(&format!("Missing item field for {key}")))?
                .clone();
        }
        if val.is_null() || val == "" {
            if token.ends_with('?') {
                continue;
            }
            return Err(invalid(&format!("Missing {key}")));
        }
        if key == "options" {
            if let Some(s) = val.as_str() {
                val = serde_json::from_str(s).map_err(|_| invalid("Invalid options JSON"))?
            }
            if !val.is_object() {
                return Err(invalid("Expected options object"));
            }
        } else if boolean(key) {
            if !val.is_boolean() {
                return Err(invalid("Expected boolean"));
            }
        } else if val.is_number() {
            val = json!(val.to_string())
        } else if !val.is_string() {
            return Err(invalid(&format!("Expected text for {key}")));
        }
        out[key] = val;
    }
    Ok(out)
}
