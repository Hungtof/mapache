pub mod checks;
pub mod junction;
pub mod tools;

use mapache_core::{DataSet, NodeIdx, Prim};
use mapache_editor::module::{self, Button, Inspector, Item, List, Module, ModuleInfo, Row, Status, TurnState};
use serde_json::json;

use crate::junction::Analysis;

pub struct Turns;

impl Module for Turns {
    fn info(&self) -> ModuleInfo {
        ModuleInfo { id: "turns", name: "Turn restrictions", description: "A junction's turns as a diagram to allow or forbid them, and checks for pointless or contradicting restrictions", opt_in: true, early: false }
    }

    fn tools(&self) -> Vec<Box<dyn mapache_tools::Tool>> {
        vec![Box::new(tools::SetTurn)]
    }

    fn checks(&self) -> Vec<mapache_validator::Check> {
        vec![checks::check]
    }

    fn check_catalog(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("turn_value", "Unknown kind of turn restriction"),
            ("turn_pointless", "Restriction on a turn one-way streets rule out"),
            ("turn_conflict", "Contradicting turn restrictions"),
        ]
    }

    fn inspect(&self, ds: &DataSet, sel: &[Prim]) -> Option<Inspector> {
        if sel.len() != 1 {
            return None;
        }
        let n = match sel[0] {
            Prim::Node(n) if ds.is_live(sel[0]) && junction::is_junction(ds, n) => n,
            Prim::Relation(r) if ds.is_live(sel[0]) && mapache_core::restriction::is_restriction(ds, r) => ds.relation(r).members.iter().find_map(|m| match m.prim {
                Prim::Node(n) if ds.str(m.role) == "via" => Some(n),
                _ => None,
            })?,
            _ => return None,
        };
        Some(inspect(ds, n))
    }
}

pub fn value_label(v: &str) -> String {
    match v {
        "no_left_turn" => "No left turn",
        "no_right_turn" => "No right turn",
        "no_straight_on" => "No straight on",
        "no_u_turn" => "No U-turn",
        "no_entry" => "No entry",
        "no_exit" => "No exit",
        "only_left_turn" => "Only left turn",
        "only_right_turn" => "Only right turn",
        "only_straight_on" => "Only straight on",
        "only_u_turn" => "Only U-turn",
        other => return other.to_string(),
    }
    .to_string()
}

fn next_button(ds: &DataSet, a: &Analysis, t: &junction::TurnInfo) -> Option<Button> {
    let (state, label, icon) = match t.state {
        TurnState::Allowed => ("no", "Forbid this turn", "ban"),
        TurnState::No => ("only", "Make it the only turn", "circle-arrow-up"),
        TurnState::Only | TurnState::NotOnly => ("allowed", "Allow this turn", "check"),
        TurnState::Impossible => return None,
    };
    Some(Button {
        label: label.into(),
        icon,
        action: "tool.turn_set".into(),
        params: json!({ "node": ds.osm_id(Prim::Node(a.node)).to_string(), "from": a.arms[t.from].id(ds), "to": a.arms[t.to].id(ds), "state": state }),
        enabled: true,
        hint: String::new(),
        new_row: false,
        marks: Vec::new(),
        preview: false,
    })
}

pub fn inspect(ds: &DataSet, n: NodeIdx) -> Inspector {
    let a = junction::analyze(ds, n);
    let roads = {
        let mut w: Vec<_> = a.arms.iter().map(|x| x.way).collect();
        w.sort_unstable();
        w.dedup();
        w.len()
    };
    let summary = format!("{arms} arms · {roads} roads · {n} restrictions", arms = a.arms.len(), n = a.restrictions.len());
    let mut rows = Vec::new();
    let mut issues = Vec::new();
    for x in &a.restrictions {
        checks::restriction_issues(ds, x.rel, &mut issues);
    }
    for i in &issues {
        let status = match i.severity {
            mapache_validator::Severity::Error => Status::Error,
            mapache_validator::Severity::Warning => Status::Warning,
            _ => Status::Info,
        };
        rows.push(Row { icon: "triangle-alert", text: i.message.clone(), detail: i.detail.clone(), status, prims: i.prims.clone(), indent: false });
    }
    if a.arms.iter().all(|x| !x.enter) {
        rows.push(Row::new("info", "No road leads into this junction", Status::Info, vec![]));
    }
    let arms: Vec<module::Arm> = a
        .arms
        .iter()
        .map(|x| module::Arm { id: x.id(ds), label: junction::label(ds, x.way), bearing: x.bearing as f32, enter: x.enter, exit: x.exit, prims: vec![Prim::Way(x.way)] })
        .collect();
    let turns: Vec<module::Turn> = a
        .turns
        .iter()
        .map(|t| module::Turn {
            from: t.from,
            to: t.to,
            kind: t.kind,
            state: t.state,
            detail: t.partial.join("; "),
            next: next_button(ds, &a, t),
            prims: vec![Prim::Way(a.arms[t.from].way), Prim::Way(a.arms[t.to].way)],
        })
        .collect();
    let items: Vec<Item> = a
        .restrictions
        .iter()
        .map(|x| {
            let rp = Prim::Relation(x.rel);
            let names = |ws: &[mapache_core::WayIdx]| ws.iter().map(|&w| junction::label(ds, w)).collect::<Vec<_>>().join(", ");
            let what = x.value.as_deref().map(value_label).or_else(|| x.detail.clone()).unwrap_or_else(|| "restriction".into());
            Item {
                icon: if x.rule == junction::Rule::Only { "circle-arrow-up" } else { "ban" },
                badge: String::new(),
                text: what,
                detail: format!("{from} → {to}", from = names(&x.from), to = names(&x.to)),
                status: Status::Info,
                prims: vec![rp],
                buttons: vec![],
            }
        })
        .collect();
    let lists = if items.is_empty() { vec![] } else { vec![List { id: "turns.restrictions", title: "Restrictions".into(), count: items.len(), items, opens: false }] };
    Inspector {
        title: "Turns".into(),
        summary,
        rows,
        lists,
        junction: Some(module::Junction { arms, turns }),
        ..Default::default()
    }
}

#[cfg(test)]
mod tests;
