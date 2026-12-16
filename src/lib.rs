mod api;
mod catalog;
mod changes;
mod dav;
#[cfg(test)]
mod tests;
use guest::exports::wormation::node::node::Guest;
use guest::wormation::node::host::{self, HttpRequest, HttpResponse};
use serde_json::{Value, json};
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
        let mut rows: Vec<Value> =
            serde_json::from_str(items).map_err(|_| failed("Expected main array"))?;
        match kind.as_str() {
            "nextcloud.changes" => rows = changes::diff(&config, rows)?,
            "nextcloud.api" => run(&config, &mut rows, |req| {
                host::http_fetch(req).map_err(|_| {
                    failed("Nextcloud transport failed; check destination and host limits")
                })
            })?,
            _ => return Err(invalid("Unknown Nextcloud node")),
        }
        Ok(NodeResult::Output(vec![PortItems {
            port: "main".into(),
            items: Value::Array(rows).to_string(),
        }]))
    }
}
guest::export!(Nextcloud with_types_in guest);

fn run(
    config: &Value,
    rows: &mut [Value],
    mut send: impl FnMut(&HttpRequest) -> Result<HttpResponse>,
) -> Result<()> {
    let op = catalog::lookup(config)?;
    let conn = &config["credential"];
    let base = conn["url"]
        .as_str()
        .or(conn["origin"].as_str())
        .filter(|s| s.starts_with("https://"))
        .ok_or_else(|| invalid("Select a Nextcloud credential"))?
        .trim_end_matches('/');
    let user = api::segment(conn["fields"]["username"].as_str().unwrap_or_default())?;
    let mut requests = Vec::new();
    for row in rows.iter() {
        if !row.is_object() {
            return Err(failed("Expected object items"));
        }
        let args = catalog::arguments(op, config, row)?;
        requests.push(api::plan(op, base, &user, &args)?);
    }
    let extra = if op.0 == "task.complete" {
        rows.len()
    } else {
        0
    };
    if requests.iter().map(Vec::len).sum::<usize>() + extra > 16 {
        return Err(invalid("Split batch: maximum 16 requests"));
    }
    for (row, plan) in rows.iter_mut().zip(requests) {
        for req in plan {
            let mut response = send(&req)?;
            if req.method == "MKCOL" && op.0 == "file.upload" && response.status == 405 {
                continue;
            }
            if op.0 == "task.complete" && response.status == 200 {
                response = send(&dav::complete(req, response)?)?;
            }
            row["nextcloud"] = api::parse(op.0, response)?;
        }
    }
    Ok(())
}
