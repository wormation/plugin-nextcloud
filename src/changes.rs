use super::*;
use std::collections::BTreeMap;

pub fn descriptor() -> Descriptor {
    Descriptor {
        automatic_retry: false,
        requires: vec![],
        kind: "nextcloud.changes".into(),
        display_name: "Nextcloud Changes".into(),
        category: "Integrations".into(),
        description: "Compare previous and nextcloud snapshots from a scheduled workflow.".into(),
        icon: "plugin:nextcloud".into(),
        inputs: vec!["main".into()],
        outputs: vec!["main".into()],
        dynamic_outputs: false,
        config_schema: json!({"fields":[
            {"name":"key","type":"string","label":"Identity field","default":"href",
             "description":"Unique field in both previous and nextcloud arrays. Use href for DAV or id for shares."},
            {"name":"change","type":"select","label":"Emit","default":"all","options":[
                {"value":"all","label":"All changes"},{"value":"created","label":"Created"},
                {"value":"updated","label":"Updated"},{"value":"deleted","label":"Deleted"}],
             "description":"Compare complete snapshots. A missing page can be mistaken for deletions."}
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
pub fn run(cfg: &Value, rows: Vec<Value>, out: &mut Output) -> Result<()> {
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
    for (i, mut row) in rows.into_iter().enumerate() {
        let fields = row
            .as_object_mut()
            .ok_or_else(|| failed("Expected object item"))?;
        let snapshots =
            index(fields.remove("previous").unwrap_or(Value::Null), key).and_then(|old| {
                index(fields.remove("nextcloud").unwrap_or(Value::Null), key).map(|new| (old, new))
            });
        let (mut old, current) = match snapshots {
            Ok(pair) => pair,
            Err(error) => {
                out.append(i as u32, Err(error))?;
                continue;
            }
        };
        let mut emit = |change: &str, record: Value| -> Result<()> {
            if filter == "all" || filter == change {
                let mut event = row.clone();
                event["change"] = json!(change);
                event["nextcloud"] = record;
                out.push(i as u32, event)?;
            }
            Ok(())
        };
        for (id, value) in current {
            match old.remove(&id) {
                None => emit("created", value)?,
                Some(prev) if prev != value => emit("updated", value)?,
                _ => (),
            }
        }
        for value in old.into_values() {
            emit("deleted", value)?;
        }
    }
    Ok(())
}
