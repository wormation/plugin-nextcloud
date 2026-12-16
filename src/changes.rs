use super::*;
use std::collections::BTreeMap;

pub fn descriptor() -> Descriptor {
    Descriptor {
        kind: "nextcloud.changes".into(),
        display_name: "Nextcloud Changes".into(),
        category: "Integrations".into(),
        description: "Compare previous and nextcloud snapshots from a scheduled workflow.".into(),
        icon: "plugin:nextcloud".into(),
        inputs: vec!["main".into()],
        outputs: vec!["main".into()],
        dynamic_outputs: false,
        config_schema: json!({"fields":[
            {"name":"key","type":"string","label":"Identity field","default":"href"},
            {"name":"change","type":"select","label":"Emit","default":"all","options":[
                {"value":"all","label":"All changes"},{"value":"created","label":"Created"},
                {"value":"updated","label":"Updated"},{"value":"deleted","label":"Deleted"}]}
        ]})
        .to_string(),
    }
}
fn index(snapshot: Value, key: &str) -> Result<BTreeMap<String, Value>> {
    let Value::Array(values) = snapshot else {
        return Err(failed("Expected previous and nextcloud arrays"));
    };
    let mut result = BTreeMap::new();
    for v in values {
        if !v[key].is_number() && !v[key].is_string() {
            return Err(failed("Missing snapshot identity"));
        }
        if result.insert(v[key].to_string(), v).is_some() {
            return Err(failed("Duplicate snapshot identity"));
        }
    }
    Ok(result)
}
pub fn diff(cfg: &Value, rows: Vec<Value>) -> Result<Vec<Value>> {
    let key = cfg
        .get("key")
        .map_or(Some("href"), Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| invalid("Invalid key"))?;
    let filter = cfg
        .get("change")
        .map_or(Some("all"), Value::as_str)
        .filter(|s| matches!(*s, "created" | "updated" | "deleted" | "all"))
        .ok_or_else(|| invalid("Invalid change filter"))?;
    let mut output = vec![];
    for mut row in rows {
        let fields = row
            .as_object_mut()
            .ok_or_else(|| failed("Expected object item"))?;
        let mut old = index(fields.remove("previous").unwrap_or(Value::Null), key)?;
        let current = index(fields.remove("nextcloud").unwrap_or(Value::Null), key)?;
        let mut emit = |change: &str, record: Value| {
            if filter == "all" || filter == change {
                let mut event = row.clone();
                event["change"] = json!(change);
                event["nextcloud"] = record;
                output.push(event)
            }
        };
        for (id, value) in current {
            match old.remove(&id) {
                None => emit("created", value),
                Some(prev) if prev != value => emit("updated", value),
                _ => (),
            }
        }
        for value in old.into_values() {
            emit("deleted", value)
        }
    }
    Ok(output)
}
