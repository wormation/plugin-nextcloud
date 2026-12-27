use super::*;
use std::collections::BTreeMap;
use wormation_plugin_sdk::forms::{Field, dependent_option, option};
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
pub fn route(name: &str) -> Result<Op> {
    OPS.iter()
        .copied()
        .find(|op| op.0 == name)
        .ok_or_else(|| invalid("Unknown operation"))
}
pub fn literal(cfg: &Value, key: &str) -> Result<()> {
    if cfg["$expressions"].get(key).is_some() {
        return Err(invalid(&format!("Expected literal {key}")));
    }
    Ok(())
}
pub fn flag(cfg: &Value, key: &str) -> Result<bool> {
    literal(cfg, key)?;
    cfg.get(key)
        .map_or(Some(false), Value::as_bool)
        .ok_or_else(|| invalid(&format!("Expected boolean {key}")))
}
pub fn selection(cfg: &Value, api: bool) -> Result<&str> {
    literal(cfg, "resource")?;
    literal(cfg, "operation")?;
    let name = cfg
        .get("operation")
        .map_or(api.then_some("system.status"), Value::as_str)
        .ok_or_else(|| invalid("Choose an operation"))?;
    let (resource, _) = name
        .split_once('.')
        .ok_or_else(|| invalid("Unknown operation"))?;
    if cfg
        .get("resource")
        .map_or(api.then_some("system"), Value::as_str)
        != Some(resource)
    {
        return Err(invalid("Choose a valid operation for this resource"));
    }
    Ok(name)
}
fn destructive(op: Op) -> bool {
    op.1 == "DELETE" || op.0 == "user.disable"
}
pub fn lookup(cfg: &Value) -> Result<Op> {
    let op = route(selection(cfg, true)?)?;
    if destructive(op) && !flag(cfg, "confirm")? {
        return Err(invalid(&format!("Confirm {} for all input items", op.0)));
    }
    if op.0 == "system.request" {
        literal(cfg, "method")?;
        if cfg["method"] == "DELETE" && !flag(cfg, "confirmDelete")? {
            return Err(invalid("Confirm the custom DELETE request"));
        }
    }
    Ok(op)
}

fn title(s: &str) -> String {
    format!("{}{}", s[..1].to_uppercase(), &s[1..])
}
pub fn selectors(actions: impl Iterator<Item = (&'static str, String)>, api: bool) -> Vec<Value> {
    let mut groups = BTreeMap::new();
    let mut choices = Vec::new();
    for (name, label) in actions {
        let (prefix, _) = name.split_once('.').unwrap();
        groups
            .entry(prefix)
            .or_insert_with(|| option(prefix, &title(prefix)));
        choices.push(dependent_option(name, &label, &[prefix], &[]));
    }
    let mut resource = Field::resource(groups.into_values().collect())
        .description("Choose an area of Nextcloud to filter the operations below.")
        .required(true)
        .searchable();
    let mut operation = Field::operation(choices)
        .description(if api {
            "Runs once per input. Use Nextcloud Download for binary files. Deck pickers use Basic; Talk and directory pickers use Bearer."
        } else {
            "Read once per input. Use Basic for Deck pickers or Bearer for Talk pickers."
        })
        .required(true)
        .depends_on("resource")
        .searchable();
    if api {
        resource = resource.default_value("system");
        operation = operation.default_value("system.status");
    }
    vec![resource.render(), operation.render()]
}
fn boolean(key: &str) -> bool {
    matches!(key, "base64" | "overwrite" | "parents")
}
pub fn schema() -> String {
    let mut groups = BTreeMap::<_, Vec<_>>::new();
    let mut ops = OPS.to_vec();
    ops.sort_by_key(|op| op.0);
    let mut fields = selectors(
        ops.iter()
            .map(|op| (op.0, title(op.0.split_once('.').unwrap().1))),
        true,
    );
    for (name, _, _, args) in ops {
        for key in args.split_whitespace() {
            groups
                .entry(key.trim_end_matches('?'))
                .or_default()
                .push(name);
        }
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(key, _)| match *key {
        "method" | "board" | "path" | "collection" | "token" => 0,
        "stack" | "filename" | "userid" => 1,
        "base64" | "parents" | "overwrite" | "etag" | "start" | "end" => 3,
        "options" => 4,
        _ => 2,
    });
    for (key, names) in groups {
        let (label, help) = match key {
            "options" => (
                "Additional API parameters (JSON object)",
                "GET query or write body. Required for user creation, share and card updates. Example: {\"permissions\":1}. Never include secrets.",
            ),
            "parents" => (
                "Create missing directories",
                "Each parent folder costs one extra request in the 16-request budget.",
            ),
            "base64" => (
                "Decode Base64 input",
                "Enable for encoded content. Leave off for plain text.",
            ),
            "overwrite" => (
                "Overwrite existing file",
                "Allow replacement at the destination for every input.",
            ),
            "content" => (
                "Content",
                "File data or a complete iCalendar (.ics) or vCard (.vcf) document. Updates replace the entire document.",
            ),
            "board" => (
                "Board ID",
                "Choose a Deck board or map its numeric id from List boards.",
            ),
            "stack" => (
                "Stack ID",
                "Choose the current stack on the selected board.",
            ),
            "stackId" => (
                "Destination stack ID",
                "Choose the target stack on the same board.",
            ),
            "card" => (
                "Card ID",
                "Choose a card from the current stack or map its id.",
            ),
            "order" => (
                "Card position",
                "Zero-based position in the destination stack. Use 0 for first.",
            ),
            "title" => ("Card title", "Enter the name to display on the new card."),
            "token" => (
                "Room token",
                "Choose a Talk room or map token from Talk → Rooms.",
            ),
            "roomType" => (
                "Room type",
                "1 for direct chat, 2 for a group or 3 for public. Set invite or roomName in the JSON options.",
            ),
            "message" => (
                "Message",
                "Text sent to the selected Talk room for each input.",
            ),
            "attendeeId" => (
                "Attendee ID",
                "Choose a participant in this room. Use attendeeId from Talk → Participants.",
            ),
            "newParticipant" => (
                "New participant",
                "Choose a Nextcloud user ID. For other sources set source in the JSON options.",
            ),
            "userid" => (
                "User ID",
                "Use the login ID. For Create enter a new ID and provide email in options. Some servers require interactive confirmation.",
            ),
            "userId" => (
                "Assignee ID",
                "Enter the Nextcloud user ID of a board member. Directory search requires a Bearer account with access.",
            ),
            "groupid" => (
                "Group ID",
                "Use the group identifier. Enter a new one for Create.",
            ),
            "key" => (
                "Account property",
                "One editable property, such as displayname or email.",
            ),
            "value" => (
                "New value",
                "Replacement for the selected property. Do not enter a password.",
            ),
            "id" => (
                "Record ID",
                "Use id from Share or Webhook → List, or notification_id from Notification → List.",
            ),
            "etag" => (
                "ETag (optional)",
                "Map the quoted ETag from a read to prevent changing a newer revision.",
            ),
            "shareWith" => (
                "Recipient or room token",
                "Use a user ID, group ID or email for sharing. For Talk use the room token.",
            ),
            "uri" => (
                "Webhook callback URL",
                "HTTPS URL of the receiving webhook. Avoid secrets in the URL.",
            ),
            "event" => (
                "Event class",
                "Fully qualified Nextcloud event, e.g. OCP\\Files\\Events\\Node\\NodeCreatedEvent.",
            ),
            "endpoint" => (
                "Relative API path",
                "Decoded path under the connection URL, e.g. ocs/v2.php/cloud/users. Put query parameters in options.",
            ),
            "method" => (
                "HTTP method",
                "GET reads data. Other methods may change data for every input.",
            ),
            "path" => (
                "Path",
                "Decoded path from Files, e.g. /Invoices/report.pdf. Use / to list the root.",
            ),
            "destination" => (
                "Destination path",
                "Full decoded target path including the new name, e.g. /Archive/report.pdf.",
            ),
            "collection" => (
                "Collection slug",
                "Use the decoded last segment of href from Calendar → List, Task → Lists or Addressbook → List, e.g. personal.",
            ),
            "filename" => (
                "File name",
                "One decoded name from the collection, including .ics or .vcf. Use a new name for Create.",
            ),
            "search" => (
                "Search text",
                "Enter part of a file name, contact name or email address.",
            ),
            "start" => (
                "Start (UTC)",
                "Optional range start, e.g. 20270101T000000Z.",
            ),
            "end" => ("End (UTC)", "Optional range end, e.g. 20270201T000000Z."),
            _ => unreachable!("missing field help for {key}"),
        };
        let mut field = json!({"name":key,"type":"string","label":label,"description":help,"showIf":{"operation":names}});
        // Options are mandatory only for some actions. Validate those in arguments().
        if !matches!(key, "options" | "etag" | "start" | "end") && !boolean(key) {
            field["required"] = json!(true);
        }
        if key == "method" {
            // Leaving the custom operation resets DELETE to GET. Selecting
            // DELETE again also clears its method-specific confirmation.
            field["confirmationFor"] = json!("operation");
            field["runtimeExpression"] = json!(false);
            field["type"] = json!("select");
            field["default"] = json!("GET");
            field["options"] = json!(
                METHODS
                    .iter()
                    .map(|m| json!({"label":m,"value":m}))
                    .collect::<Vec<_>>()
            );
        } else if boolean(key) {
            field["runtimeExpression"] = json!(false);
            field["type"] = json!("boolean");
            field["default"] = json!(false)
        } else {
            field["expression"] = json!(true);
            if key == "options" {
                field["type"] = json!("code");
                field["jsonTemplate"] = json!(true);
            } else if key == "content" {
                field["type"] = json!("text");
            }
        }
        fields.push(field)
    }
    let destructive: Vec<_> = OPS
        .iter()
        .filter(|op| destructive(**op))
        .map(|op| op.0)
        .collect();
    fields.push(
        json!({"name":"confirm","label":"Confirm this action for every input item",
        "description":"Review the selected targets before enabling. Earlier changes cannot be rolled back.",
        "type":"boolean","runtimeExpression":false,"default":false,"confirmationFor":"operation",
        "showIf":{"operation":destructive}}),
    );
    fields.push(
        json!({"name":"confirmDelete","label":"Confirm DELETE for every input item",
        "description":"Check the path and all mapped values before enabling deletion.",
        "type":"boolean","runtimeExpression":false,"default":false,"confirmationFor":"method",
        "showIf":{"operation":["system.request"],"method":["DELETE"]}}),
    );
    fields.push(
        json!({"name":"keepInputAndSnapshot","label":"Keep input and snapshot",
               "type":"boolean","widget":"checkbox","default":false,"runtimeExpression":false,
               "description":"Keep each input with the complete result in nextcloud, including empty lists. Enable for Nextcloud Changes."}),
    );
    json!({"fields":fields,"lookups":pickers::api()}).to_string()
}
pub fn arguments(
    op: Op,
    cfg: &Value,
    source: &Source,
    runtime: &mut impl Runtime,
) -> Result<Value> {
    let mut out = json!({});
    for token in op.3.split_whitespace() {
        let key = token.trim_end_matches('?');
        if boolean(key) {
            out[key] = json!(flag(cfg, key)?);
            continue;
        }
        let mut val = if key == "method" {
            cfg.get(key).cloned().unwrap_or(json!("GET"))
        } else if cfg[key].is_null() || cfg[key] == "" {
            Value::Null
        } else {
            runtime.render(key, source)?
        };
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
        } else if val.is_number() {
            val = json!(val.to_string())
        } else if !val.is_string() {
            return Err(invalid(&format!("Expected text for {key}")));
        }
        out[key] = val;
    }
    Ok(out)
}
