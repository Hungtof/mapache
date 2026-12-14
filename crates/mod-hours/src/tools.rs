use mapache_core::{Command, DataSet, Edit, Prim};
use mapache_editor::module::DayHours;
use mapache_tools::{Category, Output, Tool, ToolInfo};
use serde_json::Value;

use crate::{has_hours, is_hours_key, syntax};

pub struct SetHours;

pub(crate) const MAX_LEN: usize = 255;

impl Tool for SetHours {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "hours_set",
            icon: "clock",
            name: "Set opening hours",
            description: "Set opening hours on the selected places (params: key: opening_hours or opening_hours:*; week: 8 days, Monday to Sunday then public holidays, each with a state (unset, closed or open) and its spans (from and to, in minutes; to 65535 for an open end); seasons: a list, each with months (Jun-Sep, or dates Dec 24, weeks week 01-10, SH) and a week whose unset days follow the first; or value: the text, null removes)",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if sel.iter().any(|&p| has_hours(ds, p)) { Ok(()) } else { Err("Select a shop, a restaurant or another place that opens".into()) }
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let key = mapache_tools::str_param(params, "key")?;
        if !is_hours_key(key) {
            return Err(format!("not an opening hours key: {key}"));
        }
        let value: Option<String> = match (params.get("week"), params.get("value")) {
            (Some(w), _) if !w.is_null() => {
                let base = week_of(w, "week")?;
                let mut seasons = Vec::new();
                for (i, s) in params.get("seasons").and_then(Value::as_array).into_iter().flatten().enumerate() {
                    let text = s.get("months").and_then(Value::as_str).unwrap_or("");
                    let months = syntax::parse_period(text).ok_or_else(|| format!("seasons[{i}].months: a period such as Jun-Sep, Dec 24, week 01-10 or SH, not \"{text}\""))?;
                    let week = week_of(&s["week"], &format!("seasons[{i}].week"))?;
                    if months == syntax::Period::Sh && week[syntax::PH] != DayHours::Unset {
                        return Err(format!("seasons[{i}].week: public holidays can't have hours of their own in school holidays (SH)"));
                    }
                    seasons.push((months, week));
                }
                Some(syntax::format_all(&syntax::Hours { base, seasons }))
            }
            (_, Some(Value::String(v))) => Some(v.trim().to_string()),
            (_, Some(Value::Null) | None) => None,
            (_, Some(other)) => return Err(format!("value: a string, not {other}")),
        };
        let value = value.filter(|v| !v.is_empty());
        if value.as_ref().is_some_and(|v| v.chars().count() > MAX_LEN) {
            return Err(format!("{key} is longer than OSM's {MAX_LEN} characters"));
        }
        let targets: Vec<Prim> = sel.iter().copied().filter(|&p| has_hours(ds, p)).collect();
        if targets.is_empty() {
            return Err("Select a shop, a restaurant or another place that opens".into());
        }
        let mut cmd = Command::new("Set opening hours");
        for p in targets {
            if ds.tag(p, key) == value.as_deref() {
                continue;
            }
            let tags = ds.tags_with(p, [(key, value.as_deref())]);
            cmd.push(Edit::Tags { prim: p, tags });
        }
        Ok(Output { command: cmd, select: None })
    }
}

fn week_of(w: &Value, what: &str) -> Result<syntax::Week, String> {
    let days: Vec<DayHours> = serde_json::from_value(w.clone()).map_err(|e| format!("{what}: {e}"))?;
    let week: syntax::Week = days.try_into().map_err(|d: Vec<DayHours>| format!("{what}: 8 days (Monday to Sunday, then public holidays), not {}", d.len()))?;
    if let Some(bad) = week.iter().find_map(|d| match d {
        DayHours::Open { spans, .. } => spans.iter().find(|s| !syntax::valid_span(**s)),
        _ => None,
    }) {
        return Err(format!("{what}: a span from {} to {} minutes", bad[0], bad[1]));
    }
    if week.iter().filter_map(DayHours::comment).any(|c| c.contains('\u{22}') || c.trim().is_empty()) {
        return Err(format!("In {what}, a comment can't be empty or hold a \""));
    }
    Ok(week)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::node;
    use serde_json::json;

    fn run(ds: &mut DataSet, sel: &[Prim], params: Value) -> Result<(), String> {
        let out = SetHours.run(ds, sel, &params)?;
        ds.apply_all(out.command.edits);
        Ok(())
    }

    #[test]
    fn writes_a_week_tidy_and_text_as_given() {
        let mut ds = DataSet::new();
        let a = node(&mut ds, &[("shop", "bakery")]);
        let b = node(&mut ds, &[("amenity", "bench")]);
        let open = json!({"state": "open", "spans": [[600, 840], [540, 600]]});
        let closed = json!({"state": "closed"});
        let unset = json!({"state": "unset"});
        let week = json!([open, open, open, open, open, unset, closed, closed]);
        run(&mut ds, &[a, b], json!({"key": "opening_hours", "week": week})).unwrap();
        assert_eq!(ds.tag(a, "opening_hours"), Some("Mo-Fr 09:00-14:00; Su,PH off"));
        assert_eq!(ds.tag(b, "opening_hours"), None);
        run(&mut ds, &[a], json!({"key": "opening_hours:kitchen", "value": " Mo-Fr 12:00-15:00 || \"ask\" "})).unwrap();
        assert_eq!(ds.tag(a, "opening_hours:kitchen"), Some("Mo-Fr 12:00-15:00 || \"ask\""));
        let empty = json!([unset, unset, unset, unset, unset, unset, unset, unset]);
        run(&mut ds, &[a], json!({"key": "opening_hours", "week": empty})).unwrap();
        assert_eq!(ds.tag(a, "opening_hours"), None);
    }

    #[test]
    fn writes_seasons_and_open_ends() {
        let mut ds = DataSet::new();
        let a = node(&mut ds, &[("amenity", "bar")]);
        let unset = json!({"state": "unset"});
        let late = json!({"state": "open", "spans": [[1080, 65535]]});
        let base = json!([unset, unset, unset, unset, late, late, unset, unset]);
        let noon = json!({"state": "open", "spans": [[720, 1440]]});
        let summer = json!([noon, noon, noon, noon, noon, noon, noon, unset]);
        run(&mut ds, &[a], json!({"key": "opening_hours", "week": base, "seasons": [{"months": "Jul-Aug", "week": summer}]})).unwrap();
        assert_eq!(ds.tag(a, "opening_hours"), Some("Fr,Sa 18:00+; Jul,Aug Mo-Su 12:00-24:00"));
        let f = crate::inspect(&ds, &[a]).unwrap().hours.unwrap();
        assert_eq!(f.fields[0].seasons[0].months, "Jul,Aug");
        assert!(run(&mut ds, &[a], json!({"key": "opening_hours", "week": base, "seasons": [{"months": "Summer", "week": summer}]})).unwrap_err().contains("months"));
        let closed = json!({"state": "closed"});
        let ph = json!([unset, unset, unset, unset, unset, unset, unset, closed]);
        assert!(run(&mut ds, &[a], json!({"key": "opening_hours", "week": base, "seasons": [{"months": "SH", "week": ph}]})).unwrap_err().contains("school holidays"));
        assert!(run(&mut ds, &[a], json!({"key": "opening_hours", "week": base, "seasons": [{"months": "Jul", "week": ph}]})).is_ok());
    }

    #[test]
    fn refuses_what_is_not_hours() {
        let mut ds = DataSet::new();
        let a = node(&mut ds, &[("shop", "bakery")]);
        assert!(run(&mut ds, &[a], json!({"key": "name", "value": "x"})).is_err());
        assert!(run(&mut ds, &[a], json!({"key": "opening_hours:signed", "value": "no"})).is_err());
        assert!(run(&mut ds, &[a], json!({"key": "opening_hours", "week": [{"state": "closed"}]})).is_err());
        let bad = json!({"state": "open", "spans": [[600, 500]]});
        let u = json!({"state": "unset"});
        assert!(run(&mut ds, &[a], json!({"key": "opening_hours", "week": [bad, u, u, u, u, u, u, u]})).is_err());
        assert!(run(&mut ds, &[a], json!({"key": "opening_hours", "value": "x".repeat(256)})).is_err());
    }
}
