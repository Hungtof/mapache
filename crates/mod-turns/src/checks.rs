use mapache_core::restriction::is_restriction;
use mapache_core::{DataSet, NodeIdx, Prim, RelIdx};
use mapache_validator::{Issue, Severity};

use crate::junction::{self, Rule};

const KNOWN: &[&str] = &[
    "no_left_turn", "no_right_turn", "no_straight_on", "no_u_turn", "no_entry", "no_exit", "only_left_turn", "only_right_turn", "only_straight_on", "only_u_turn",
];

pub fn check(ds: &DataSet, p: Prim, out: &mut Vec<Issue>) {
    if let Prim::Relation(r) = p
        && is_restriction(ds, r)
    {
        module_issues(ds, r, out);
    }
}

fn issue(severity: Severity, code: &'static str, message: &str, detail: String, prims: Vec<Prim>) -> Issue {
    mapache_validator::issue(severity, code, message, detail, prims, None)
}

pub fn restriction_issues(ds: &DataSet, r: RelIdx, out: &mut Vec<Issue>) {
    mapache_validator::restrictions::check(ds, r, None, out);
    module_issues(ds, r, out);
}

fn module_issues(ds: &DataSet, r: RelIdx, out: &mut Vec<Issue>) {
    let rp = Prim::Relation(r);
    let with = |role: &str| ds.relation(r).members.iter().filter(|m| ds.str(m.role) == role).map(|m| m.prim).collect::<Vec<Prim>>();
    let vias = with("via");
    if !ds.missing_members(r).is_empty() || vias.is_empty() || with("from").is_empty() || with("to").is_empty() {
        return;
    }
    let partial = ds.tag_pairs(rp).any(|(k, _)| k.starts_with("restriction:"));
    match ds.tag(rp, "restriction") {
        Some(v) if !KNOWN.contains(&v) => out.push(issue(Severity::Warning, "turn_value", "Unknown kind of turn restriction", format!("restriction={v}"), vec![rp]).on_key("restriction")),
        None if !partial => out.push(issue(Severity::Warning, "turn_value", "Unknown kind of turn restriction", "no restriction tag".into(), vec![rp]).on_key("restriction")),
        _ => {}
    }
    if let [Prim::Node(n)] = vias[..] {
        pointless_or_conflicting(ds, r, n, out);
    }
}

fn pointless_or_conflicting(ds: &DataSet, r: RelIdx, n: NodeIdx, out: &mut Vec<Issue>) {
    let a = junction::analyze(ds, n);
    let Some(me) = a.restrictions.iter().find(|x| x.rel == r) else { return };
    if me.value.is_none() || me.detail.is_some() {
        return;
    }
    let rp = Prim::Relation(r);
    if me.rule == Rule::No {
        let possible = a.arms.iter().filter(|f| me.from.contains(&f.way) && f.enter).any(|_| a.arms.iter().any(|t| me.to.contains(&t.way) && t.exit));
        if !possible {
            out.push(issue(Severity::Warning, "turn_pointless", "Restriction on a turn one-way streets rule out", me.value.clone().unwrap_or_default(), vec![rp]));
        }
    }
    if me.rule == Rule::Only {
        let others: Vec<Prim> = a
            .restrictions
            .iter()
            .filter(|x| x.rel != r && x.value.is_some() && x.detail.is_none() && x.rule != Rule::Other && x.from.iter().any(|w| me.from.contains(w)))
            .map(|x| Prim::Relation(x.rel))
            .collect();
        if !others.is_empty() {
            let mut prims = vec![rp];
            prims.extend(others);
            out.push(issue(Severity::Warning, "turn_conflict", "Contradicting turn restrictions", "an only_* restriction with others from the same road".into(), prims));
        }
    }
}
