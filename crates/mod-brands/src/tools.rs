use mapache_core::{Command, DataSet, Edit, Prim};
use mapache_tools::{Category, Output, Tool, ToolInfo};
use serde_json::Value;

pub struct SetBrand;

impl Tool for SetBrand {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "brand_set",
            icon: "badge-check",
            name: "Set a brand's tags",
            description: "Set the tags of a brand, operator or network of the Name Suggestion Index on the selected places (params: id: the entry's id; only_missing: true adds only the keys a place lacks; remove: true takes off the tags of the entry's kind instead, as brand and brand:*)",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, _ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if sel.is_empty() { Err("Select a place".into()) } else { Ok(()) }
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let id = mapache_tools::str_param(params, "id")?;
        let only_missing = params.get("only_missing").and_then(Value::as_bool).unwrap_or(false);
        let index = crate::index().ok_or("The brand index isn't loaded yet")?;
        let item = index.item(id).ok_or_else(|| format!("No brand with the id {id}"))?;
        if params.get("remove").and_then(Value::as_bool).unwrap_or(false) {
            return Ok(Output { command: remove(ds, sel, item), select: None });
        }
        let mut cmd = Command::new(format!("Set the tags of {}", item.name));
        for &p in sel {
            let changes: Vec<(String, String)> = item.changes(ds, p).into_iter().filter(|(_, have, _)| !only_missing || have.is_none()).map(|(k, _, v)| (k, v)).collect();
            let gone = if only_missing { Vec::new() } else { left_over(&index, ds, p, item) };
            if changes.is_empty() && gone.is_empty() {
                continue;
            }
            let set: Vec<(&str, Option<&str>)> = changes.iter().map(|(k, v)| (k.as_str(), Some(v.as_str()))).chain(gone.iter().map(|k| (k.as_str(), None))).collect();
            let tags = ds.tags_with(p, &set);
            cmd.push(Edit::Tags { prim: p, tags });
        }
        Ok(Output { command: cmd, select: None })
    }
}

fn remove(ds: &mut DataSet, sel: &[Prim], item: &crate::index::Item) -> Command {
    let label = item.kind.label();
    let mut cmd = Command::new(format!("Remove {}", item.name));
    for &p in sel {
        let keys: Vec<String> = ds.tags(p).iter().map(|(k, _)| ds.str(*k)).filter(|k| of_kind(label, k)).map(str::to_string).collect();
        if keys.is_empty() {
            continue;
        }
        let set: Vec<(&str, Option<&str>)> = keys.iter().map(|k| (k.as_str(), None)).collect();
        let tags = ds.tags_with(p, &set);
        cmd.push(Edit::Tags { prim: p, tags });
    }
    cmd
}

fn of_kind(label: &str, key: &str) -> bool {
    key.strip_prefix(label).is_some_and(|r| r.is_empty() || r.starts_with(':'))
}

fn left_over(index: &crate::index::Index, ds: &DataSet, p: Prim, new: &crate::index::Item) -> Vec<String> {
    let label = new.kind.label();
    let stays = |k: &str| new.tags.iter().any(|(nk, _)| nk == k) || new.preserves(k);
    let mut gone: Vec<String> = Vec::new();
    for old in index.matches(ds, p).into_iter().filter(|o| o.kind == new.kind && o.id != new.id) {
        for (k, v) in &old.tags {
            if ds.tag(p, k) == Some(v.as_str()) && !stays(k) && !gone.contains(k) {
                gone.push(k.clone());
            }
        }
    }
    let was = new.tags.iter().find(|(k, _)| k == label).map(|(_, v)| v.as_str());
    if was.is_some() && ds.tag(p, label) != was {
        for (k, _) in ds.tags(p) {
            let k = ds.str(*k);
            if of_kind(label, k) && !stays(k) && !gone.iter().any(|g| g == k) {
                gone.push(k.to_string());
            }
        }
    }
    gone
}
