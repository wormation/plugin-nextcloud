mod api;
mod catalog;
mod changes;
mod dav;
mod files;
mod pickers;
mod read;
#[cfg(test)]
mod tests;

use serde_json::{Value, json};
use wormation_plugin_sdk::guest_v3::{
    self, BatchWindow, Capability, Context, Descriptor, ItemError, NodeResult, Outcome, OutputItem,
    Source,
    exports::wormation::node::node::Guest,
    host::{self, HttpRequest, HttpResponse},
};

const MAX_REQUESTS: usize = 16;
const MAX_ITEMS: usize = 100_000;
const MAX_BYTES: usize = 16 * 1024 * 1024;
const BODY_LIMIT: u32 = 2 * 1024 * 1024;

// Only an independent item failure may be collected. A denied request, lost
// write acknowledgement or exhausted budget must stop subsequent dispatch.
#[derive(Debug)]
enum NodeError {
    Config(String),
    Execution(String),
    Fatal(String),
}
impl NodeError {
    fn for_operation(mut self, name: &str) -> Self {
        let message = match &mut self {
            Self::Execution(s) | Self::Fatal(s) | Self::Config(s) => s,
        };
        if !message.starts_with(name) {
            *message = format!("{name}: {message}");
        }
        self
    }
}
type Result<T> = std::result::Result<T, NodeError>;
fn invalid(msg: &str) -> NodeError {
    NodeError::Config(msg.into())
}
fn failed(msg: &str) -> NodeError {
    NodeError::Execution(msg.into())
}
fn fatal(msg: &str) -> NodeError {
    NodeError::Fatal(msg.into())
}
impl From<NodeError> for guest_v3::NodeError {
    fn from(error: NodeError) -> Self {
        match error {
            NodeError::Config(s) => Self::Config(s),
            NodeError::Execution(s) | NodeError::Fatal(s) => Self::Execution(s),
        }
    }
}

trait Runtime {
    fn render(&mut self, field: &str, source: &Source) -> Result<Value>;
    fn fetch(&mut self, request: &HttpRequest) -> Result<HttpResponse>;
    fn download(&mut self, request: &HttpRequest) -> Result<Value>;
}

struct Nextcloud;
impl Runtime for Nextcloud {
    fn render(&mut self, field: &str, source: &Source) -> Result<Value> {
        host::render(field, source)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .ok_or_else(|| invalid(&format!("Check the expression for {field}")))
    }
    fn fetch(&mut self, request: &HttpRequest) -> Result<HttpResponse> {
        host::http_fetch(request).map_err(|_| {
            if request.method == "GET" && request.url.contains("/remote.php/dav/files/") {
                fatal("Nextcloud transport failed; use Nextcloud Download for binary files or files over 2 MiB. Check the URL and network access")
            } else {
                fatal("Nextcloud transport failed; check the URL, TLS, network access and 2 MiB response limit")
            }
        })
    }
    fn download(&mut self, request: &HttpRequest) -> Result<Value> {
        let reply = host::download(request).map_err(|e| {
            if let Some(status) = e
                .strip_prefix("file download failed with status ")
                .and_then(|s| s.split_whitespace().next()?.parse::<u16>().ok())
            {
                return api::status_error("file.download", status);
            }
            fatal("file.download: check the grant, destination and 64 MiB total limit")
        })?;
        serde_json::from_str(&reply).map_err(|_| fatal("Invalid download envelope"))
    }
}

fn descriptor(
    kind: &str,
    name: &str,
    description: &str,
    config_schema: String,
    requires: Vec<Capability>,
) -> Descriptor {
    Descriptor {
        kind: kind.into(),
        display_name: name.into(),
        description: description.into(),
        category: "Integrations".into(),
        icon: "plugin:nextcloud".into(),
        inputs: vec!["main".into()],
        outputs: vec!["main".into()],
        dynamic_outputs: false,
        automatic_retry: false,
        config_schema,
        requires,
    }
}
impl Guest for Nextcloud {
    fn descriptors() -> Vec<Descriptor> {
        use Capability::*;
        vec![
            descriptor(
                "nextcloud.api",
                "Nextcloud",
                "Run Nextcloud actions or keep complete snapshots for polling.",
                catalog::schema(),
                vec![Http, Expressions],
            ),
            changes::descriptor(),
            descriptor(
                "nextcloud.read",
                "Nextcloud Read",
                "List files, check paths, find destinations by name or page through users and groups.",
                read::schema(),
                vec![Http, Expressions, Batch],
            ),
            descriptor(
                "nextcloud.download",
                "Nextcloud Download",
                "Download files as binary references for use in this run.",
                files::schema(),
                vec![BinaryDownload, Expressions],
            ),
        ]
    }
    fn output_ports(_: String, _: String) -> Vec<String> {
        vec!["main".into()]
    }
    fn execute(kind: String, ctx: Context) -> std::result::Result<NodeResult, guest_v3::NodeError> {
        let config =
            serde_json::from_str(&ctx.config).map_err(|_| invalid("Expected config object"))?;
        let items = ctx
            .inputs
            .iter()
            .find(|p| p.port == "main")
            .map_or("[]", |p| &p.items);
        let rows = serde_json::from_str(items).map_err(|_| failed("Expected main array"))?;
        let result = execute(
            &kind,
            &config,
            rows,
            ctx.batch,
            ctx.collect_item_errors,
            &mut Nextcloud,
        )?;
        Ok(NodeResult::Output(result))
    }
}
guest_v3::export_v3!(Nextcloud with_types_in guest_v3);

struct Connection<'a> {
    base: &'a str,
    user: String,
}
impl<'a> Connection<'a> {
    fn new(config: &'a Value) -> Result<Self> {
        let conn = &config["credential"];
        let base = conn["url"]
            .as_str()
            .or(conn["origin"].as_str())
            .map(|s| s.trim_end_matches('/'))
            .filter(|s| {
                s.strip_prefix("https://")
                    .is_some_and(|rest| !rest.is_empty() && !rest.starts_with('/'))
                    && !s.contains(['?', '#'])
            })
            .ok_or_else(|| invalid("Select a Nextcloud credential"))?;
        Ok(Self {
            base,
            user: api::segment(conn["fields"]["username"].as_str().unwrap_or_default())?,
        })
    }
}

fn source(index: u32) -> Source {
    Source {
        port: "main".into(),
        index,
    }
}

struct Output {
    outcomes: Vec<Outcome>,
    bytes: usize,
    collect: bool,
}
impl Output {
    fn push(&mut self, index: u32, value: Value) -> Result<()> {
        let item = if value.is_object() {
            value.to_string()
        } else {
            json!({"value":value}).to_string()
        };
        self.bytes += item.len() + usize::from(!self.outcomes.is_empty());
        if self.bytes > MAX_BYTES {
            return Err(fatal("Nextcloud output exceeds 16 MiB"));
        }
        if self.outcomes.len() >= MAX_ITEMS {
            return Err(fatal("Nextcloud output exceeds 100000 items"));
        }
        self.outcomes.push(Outcome::Item(OutputItem {
            port: "main".into(),
            item,
            origin: Some(source(index)),
        }));
        Ok(())
    }
    fn append(&mut self, index: u32, result: Result<Value>) -> Result<()> {
        match result {
            Ok(Value::Array(rows)) => rows.into_iter().try_for_each(|row| self.push(index, row)),
            Ok(Value::Null) => self.push(index, json!({})),
            Ok(value) => self.push(index, value),
            Err(NodeError::Execution(message)) if self.collect => {
                self.outcomes.push(Outcome::Failure(ItemError {
                    origin: source(index),
                    message,
                }));
                Ok(())
            }
            Err(error) => Err(error),
        }
    }
}

fn execute(
    kind: &str,
    cfg: &Value,
    rows: Vec<Value>,
    batch: Option<BatchWindow>,
    collect: bool,
    runtime: &mut impl Runtime,
) -> Result<Vec<Outcome>> {
    if !cfg.is_object() {
        return Err(invalid("Expected config object"));
    }
    if rows.iter().any(|row| !row.is_object()) {
        return Err(failed("Expected object items"));
    }
    let mut out = Output {
        outcomes: Vec::new(),
        bytes: 2,
        collect,
    };
    match kind {
        "nextcloud.changes" => changes::run(cfg, rows, &mut out)?,
        "nextcloud.api" => run_api(cfg, rows, runtime, &mut out)?,
        "nextcloud.read" => read::run(cfg, rows.len(), batch, runtime, &mut out)?,
        "nextcloud.download" => files::download(cfg, rows.len(), runtime, &mut out)?,
        _ => return Err(invalid("Unknown Nextcloud node")),
    }
    Ok(out.outcomes)
}

fn run_api(
    cfg: &Value,
    rows: Vec<Value>,
    runtime: &mut impl Runtime,
    out: &mut Output,
) -> Result<()> {
    let op = catalog::lookup(cfg)?;
    let keep = catalog::flag(cfg, "keepInputAndSnapshot")?;
    let conn = Connection::new(cfg)?;
    let mut requests = Vec::new();
    let mut remaining = MAX_REQUESTS;
    for i in 0..rows.len() {
        let args = catalog::arguments(op, cfg, &source(i as u32), runtime)?;
        let plan = api::plan(op, conn.base, &conn.user, &args)?;
        remaining = remaining
            .checked_sub(plan.len() + usize::from(op.0 == "task.complete"))
            .ok_or_else(|| invalid("Split batch: maximum 16 requests"))?;
        requests.push(plan);
    }
    for (i, (mut row, plan)) in rows.into_iter().zip(requests).enumerate() {
        let result = api::dispatch(op.0, plan, runtime).map(|data| {
            if keep {
                row["nextcloud"] = data;
                row
            } else {
                data
            }
        });
        out.append(i as u32, result.map_err(|e| e.for_operation(op.0)))?;
    }
    Ok(())
}
