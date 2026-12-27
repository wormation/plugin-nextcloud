use super::*;
use std::collections::BTreeSet;

// Each action is bound to a single reviewed API route. The runtime cannot
// select a custom method or mix GET paging with DAV in the same execution.
const ACTIONS: &[(&str, &str, &str)] = &[
    ("file.list", "List files only", "file.list"),
    ("file.info", "Get file or folder info", "file.info"),
    ("file.exists", "Check existence", "file.exists"),
    ("talk.findRoom", "Find room by name", "talk.rooms"),
    ("deck.findBoard", "Find board by title", "deck.boards"),
    ("deck.findStack", "Find stack by title", "deck.stacks"),
    ("user.list", "List users", "user.list"),
    ("group.list", "List groups", "group.list"),
];

pub fn schema() -> String {
    let mut fields = catalog::selectors(
        ACTIONS
            .iter()
            .map(|(id, label, _)| (*id, label.to_string())),
        false,
    );
    let paged = json!({"operation":["user.list","group.list"]});
    fields.extend([
        json!({"name":"path","type":"string","label":"Path","required":true,"expression":true,
               "description":"Decoded file or folder path. Use / for the root. List returns immediate files only.",
               "placeholder":"/Invoices","showIf":{"resource":["file"]}}),
        json!({"name":"board","type":"string","label":"Board ID","required":true,"expression":true,
               "description":"Choose a Deck board or map its numeric id from Find board by title.",
               "showIf":{"operation":["deck.findStack"]}}),
        json!({"name":"name","type":"string","label":"Exact name or title","required":true,
               "description":"Case-sensitive. Exactly one visible room, board or stack must match.",
               "expression":true,"showIf":{"resource":["talk","deck"]}}),
        json!({"name":"search","type":"string","label":"Search","expression":true,"showIf":paged,
               "description":"Optional filter for the user or group directory."}),
        json!({"name":"offset","type":"number","label":"Starting offset","default":0,
               "description":"Number of matching records to skip. Start at 0 for the first page.",
               "expression":true,"showIf":paged}),
        json!({"name":"limit","type":"number","label":"Page size (1–100)","default":50,
               "description":"Maximum number of records to request per page.",
               "expression":true,"showIf":paged}),
        json!({"name":"allPages","type":"boolean","label":"All pages (up to 10)","default":false,
               "description":"Stop on a short page. A full tenth page fails the input; use single pages with offsets for longer lists.",
               "runtimeExpression":false,"showIf":paged}),
    ]);
    json!({"fields":fields,"pagedReads":true,"lookups":pickers::read()}).to_string()
}

pub fn run(
    cfg: &Value,
    count: usize,
    batch: Option<BatchWindow>,
    runtime: &mut impl Runtime,
    out: &mut Output,
) -> Result<()> {
    let selection = catalog::selection(cfg, false)?;
    let (_, _, route) = ACTIONS
        .iter()
        .find(|a| a.0 == selection)
        .ok_or_else(|| invalid("Unknown read operation"))?;
    let op = catalog::route(route)?;
    let paging = matches!(*route, "user.list" | "group.list");
    let all = paging && catalog::flag(cfg, "allPages")?;
    let batch = batch.ok_or_else(|| invalid("Read requires batch support"))?;
    let requests_per_input = if all { 10 } else { 1 };
    if batch.total > 1024 / requests_per_input
        || count > 15
        || batch.offset as usize + count > batch.total as usize
    {
        return Err(invalid(
            "Split batch: maximum 1024 requests, including up to ten per all-pages input",
        ));
    }
    let conn = Connection::new(cfg)?;
    for i in 0..count {
        let origin = source(batch.offset + i as u32);
        let result = if paging {
            provision(op, cfg, &conn, &origin, all, runtime)
        } else {
            single(op, &conn, &origin, runtime)
        };
        out.append(origin.index, result.map_err(|e| e.for_operation(selection)))?;
    }
    Ok(())
}

fn single(
    op: catalog::Op,
    conn: &Connection,
    origin: &Source,
    runtime: &mut impl Runtime,
) -> Result<Value> {
    let file = op.0.starts_with("file.");
    let mut args = json!({});
    if file {
        let path = runtime.render("path", origin)?;
        let path = path
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("Expected path"))?;
        args["path"] = json!(format!("/{}", path.trim_matches('/')));
    } else {
        args["name"] = runtime.render("name", origin)?;
        if args["name"].as_str().is_none_or(|s| s.trim().is_empty()) {
            return Err(invalid("Enter the exact name or title"));
        }
        if op.0 == "deck.stacks" {
            let id = runtime.render("board", origin)?;
            let id = id
                .as_u64()
                .or_else(|| id.as_str()?.parse().ok())
                .filter(|n| *n > 0)
                .ok_or_else(|| invalid("Expected a positive board ID"))?;
            args["board"] = json!(id.to_string());
        }
    }
    let request = api::plan(op, conn.base, &conn.user, &args)?.pop().unwrap();
    let res = runtime.fetch(&request)?;
    if file {
        let path = args["path"].as_str().unwrap();
        if op.0 == "file.exists" && res.status == 404 {
            return Ok(json!({"path":path,"exists":false}));
        }
        if res.status != 207 {
            return Err(api::status_error(op.0, res.status));
        }
        let data = files::metadata(conn, path, op.0 == "file.list", &res.body)?;
        return if op.0 == "file.exists" {
            Ok(json!({"path":path,"exists":true}))
        } else {
            Ok(data)
        };
    }
    let data = api::parse(op.0, res)?;
    let talk = op.0 == "talk.rooms";
    let field = if talk { "displayName" } else { "title" };
    let mut matches = data
        .as_array()
        .ok_or_else(|| failed("Expected destination list"))?
        .iter()
        .filter(|item| item[field] == args["name"]);
    let item = matches
        .next()
        .ok_or_else(|| failed("No exact match; check name and account access"))?;
    if matches.next().is_some() {
        return Err(failed("Multiple exact matches; use a manual ID"));
    }
    if talk {
        api::segment(item["token"].as_str().unwrap_or_default())
            .map_err(|_| failed("Invalid room token"))?;
        return Ok(json!({"displayName":item[field],"token":item["token"]}));
    }
    let id = item["id"]
        .as_u64()
        .filter(|n| *n > 0)
        .ok_or_else(|| failed("Invalid Deck ID"))?;
    let mut result = json!({"title":item[field],"id":id});
    if op.0 == "deck.stacks" {
        let board = args["board"].as_str().unwrap().parse::<u64>().unwrap();
        if item.get("boardId").is_some_and(|v| v != board) {
            return Err(failed("Unexpected stack board"));
        }
        result["board"] = json!(board);
    }
    Ok(result)
}

fn provision(
    op: catalog::Op,
    cfg: &Value,
    conn: &Connection,
    origin: &Source,
    all: bool,
    runtime: &mut impl Runtime,
) -> Result<Value> {
    let mut number = |name: &str, default| {
        if cfg.get(name).is_none() {
            return Ok(default);
        }
        let v = runtime.render(name, origin)?;
        v.as_u64()
            .or_else(|| v.as_str()?.parse().ok())
            .and_then(|n| u32::try_from(n).ok())
            .ok_or_else(|| invalid(&format!("Expected nonnegative integer {name}")))
    };
    let limit = number("limit", 50)?;
    if !(1..=100).contains(&limit) {
        return Err(invalid("Expected limit between 1 and 100"));
    }
    let mut offset = number("offset", 0)?;
    let mut params = json!({"limit":limit});
    if cfg.get("search").is_some() {
        let term = runtime.render("search", origin)?;
        if !term.is_string() {
            return Err(invalid("Expected search text"));
        }
        params["search"] = term;
    }
    let (list, key) = if op.0 == "user.list" {
        ("users", "userid")
    } else {
        ("groups", "groupid")
    };
    let mut seen = BTreeSet::new();
    let mut items = vec![];
    for _ in 0..10 {
        params["offset"] = json!(offset);
        let req = api::plan(op, conn.base, &conn.user, &json!({"options":params}))?
            .pop()
            .unwrap();
        let data = api::parse(op.0, runtime.fetch(&req)?)?;
        let page = data[list]
            .as_array()
            .filter(|a| a.len() <= limit as usize)
            .ok_or_else(|| failed("Invalid provisioning page"))?;
        for id in page {
            let text = id
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or_else(|| failed("Invalid provisioning ID"))?;
            if !seen.insert(text.to_string()) {
                return Err(failed("Repeated provisioning ID; check pagination"));
            }
            items.push(json!({(key):text}));
        }
        if !all || page.len() < limit as usize {
            return Ok(Value::Array(items));
        }
        offset = offset
            .checked_add(limit)
            .ok_or_else(|| invalid("Offset overflow"))?;
    }
    Err(failed(&format!(
        "{}: incomplete after ten pages; next offset {offset}. Use single pages to retrieve all records.",
        op.0
    )))
}
