mod api;
mod catalog;
mod changes;
mod dav;
#[cfg(test)]
mod tests;
use guest::exports::wormation::node::node::Guest;
use guest::wormation::node::host::{self, HttpRequest, HttpResponse};
use serde_json::{Value, json};
use std::fmt::{self, Write};
use wormation_plugin_sdk::guest::{self, Context, Descriptor, NodeError, NodeResult, PortItems};
type Result<T> = std::result::Result<T, NodeError>;
fn invalid(msg: &str) -> NodeError {
    NodeError::Config(msg.into())
}
fn failed(msg: &str) -> NodeError {
    NodeError::Execution(msg.into())
}

struct Nextcloud;
impl Guest for Nextcloud {
    fn descriptors() -> Vec<Descriptor> {
        vec![
            Descriptor {
                kind: "nextcloud.api".into(),
                display_name: "Nextcloud".into(),
                category: "Integrations".into(),
                description: "Access Nextcloud with a saved app password.".into(),
                icon: "plugin:nextcloud".into(),
                inputs: vec!["main".into()],
                outputs: vec!["main".into()],
                dynamic_outputs: false,
                config_schema: catalog::schema(),
            },
            changes::descriptor(),
        ]
    }
    fn output_ports(_: String, _: String) -> Vec<String> {
        vec!["main".into()]
    }
    fn execute(kind: String, ctx: Context) -> Result<NodeResult> {
        let config = guest::parse_config(&ctx)?;
        let items = ctx
            .inputs
            .iter()
            .find(|p| p.port == "main")
            .map_or("[]", |p| &p.items);
        let rows: Vec<Value> =
            serde_json::from_str(items).map_err(|_| failed("Expected main array"))?;
        let items = match kind.as_str() {
            "nextcloud.changes" => Value::Array(changes::diff(&config, rows)?).to_string(),
            "nextcloud.api" => run(&config, rows, |req| {
                host::http_fetch(req).map_err(|_| {
                    failed("Nextcloud transport failed; check destination and host limits")
                })
            })?,
            _ => return Err(invalid("Unknown Nextcloud node")),
        };
        Ok(NodeResult::Output(vec![PortItems {
            port: "main".into(),
            items,
        }]))
    }
}
guest::export!(Nextcloud with_types_in guest);

const MAX_REQUESTS: usize = 16;
const MAX_ITEMS: usize = 100_000;
const MAX_BYTES: usize = 16 * 1024 * 1024;

// Encode the main array incrementally so only one response needs expanding at a time.
struct Output {
    items: String,
    count: usize,
}

impl Write for Output {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        // Reserve one byte for the closing bracket.
        if self.items.len() + text.len() >= MAX_BYTES {
            return Err(fmt::Error);
        }
        self.items.push_str(text);
        Ok(())
    }
}

impl Output {
    fn append(&mut self, data: Value) -> Result<()> {
        let count = data.as_array().map_or(1, Vec::len);
        if count > MAX_ITEMS - self.count {
            return Err(failed("Nextcloud output exceeds 100000 items"));
        }
        match data {
            Value::Array(values) => {
                for value in values {
                    self.push(value)?;
                }
                Ok(())
            }
            Value::Null => self.push(json!({})),
            value => self.push(value),
        }
    }

    fn push(&mut self, value: Value) -> Result<()> {
        let separator = if self.count == 0 { "" } else { "," };
        if value.is_object() {
            write!(self, "{separator}{value}")
        } else {
            write!(self, r#"{separator}{{"value":{value}}}"#)
        }
        .map_err(|_| failed("Nextcloud output exceeds 16 MiB"))?;
        self.count += 1;
        Ok(())
    }
}

fn run(
    config: &Value,
    rows: Vec<Value>,
    mut send: impl FnMut(&HttpRequest) -> Result<HttpResponse>,
) -> Result<String> {
    let op = catalog::lookup(config)?;
    let keep = config
        .get("keepInputAndSnapshot")
        .map_or(Some(false), Value::as_bool)
        .ok_or_else(|| invalid("Expected boolean keepInputAndSnapshot"))?;
    let conn = &config["credential"];
    let base = conn["url"]
        .as_str()
        .or(conn["origin"].as_str())
        .filter(|s| s.starts_with("https://"))
        .ok_or_else(|| invalid("Select a Nextcloud credential"))?
        .trim_end_matches('/');
    let user = api::segment(conn["fields"]["username"].as_str().unwrap_or_default())?;
    let mut requests = Vec::new();
    let mut remaining = MAX_REQUESTS;
    for row in &rows {
        if !row.is_object() {
            return Err(failed("Expected object items"));
        }
        let args = catalog::arguments(op, config, row)?;
        let plan = api::plan(op, base, &user, &args)?;
        remaining = remaining
            .checked_sub(plan.len() + usize::from(op.0 == "task.complete"))
            .ok_or_else(|| invalid("Split batch: maximum 16 requests"))?;
        requests.push(plan);
    }
    let mut output = Output {
        items: String::from("["),
        count: 0,
    };
    for (mut row, mut plan) in rows.into_iter().zip(requests) {
        let req = plan
            .pop()
            .ok_or_else(|| failed("Missing Nextcloud request"))?;
        // Only file.upload has preliminary MKCOL requests (405: already exists).
        for parent in plan {
            let response = send(&parent)?;
            if response.status != 405 {
                api::parse(op.0, response)?;
            }
        }
        let mut response = send(&req)?;
        if op.0 == "task.complete" && response.status == 200 {
            response = send(&dav::complete(req, response)?)?;
        }
        let data = api::parse(op.0, response)?;
        if keep {
            row["nextcloud"] = data;
            output.append(row)?;
        } else {
            output.append(data)?;
        }
    }
    output.items.push(']');
    Ok(output.items)
}
