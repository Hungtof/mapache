use mapache_core::continuity::Look;
use mapache_core::history::Originals;
use mapache_core::restriction::is_restriction;
use mapache_core::{DataSet, Member, NodeIdx, Prim, RelIdx, WayIdx};
use rustc_hash::FxHashSet;

use crate::{delete_fix, issue, Issue, Severity};

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Incomplete,
    Via,
    Apart(&'static str),
    Through(&'static str),
    Past(&'static str),
    Several,
}

struct Fault {
    kind: Kind,
    detail: String,
    prims: Vec<Prim>,
}

pub fn check(ds: &DataSet, r: RelIdx, before: Option<&Originals>, issues: &mut Vec<Issue>) {
    let members = &ds.relation(r).members;
    if !is_restriction(ds, r) || members.is_empty() || members.iter().any(|m| !ds.is_live(m.prim)) || !ds.missing_members(r).is_empty() {
        return;
    }
    let p = Prim::Relation(r);
    let value = ds.tag(p, "restriction");
    let now = faults(ds, members, &Look::live(ds), value);
    if now.is_empty() {
        return;
    }
    let new = ds.meta(p).is_new();
    let then = before.filter(|_| !new).map(|b| faults(ds, b.members.get(&r).copied().unwrap_or(members), &crate::as_it_was(ds, b), value));
    for f in now {
        let edits = then.as_ref().is_some_and(|t| !t.iter().any(|w| w.kind == f.kind || matches!(w.kind, Kind::Incomplete | Kind::Via)));
        let severity = if new && f.kind != Kind::Several { Severity::Error } else { Severity::Warning };
        let fix = if f.kind == Kind::Incomplete { delete_fix() } else { None };
        let mut prims = vec![p];
        prims.extend(f.prims);
        issues.push(if edits {
            issue(severity, "turn_broken", "Turn restriction broken by your edits", f.detail, prims, fix)
        } else if f.kind == Kind::Incomplete {
            issue(severity, "turn_broken", "Turn restriction is incomplete", f.detail, prims, fix)
        } else {
            issue(severity, "turn_broken", "Turn restriction is broken", f.detail, prims, fix)
        });
    }
}

fn faults(ds: &DataSet, members: &[Member], look: &Look, value: Option<&str>) -> Vec<Fault> {
    let with = |role: &str| members.iter().filter(|m| ds.str(m.role) == role).map(|m| m.prim).collect::<Vec<Prim>>();
    let roads = |role: &str| with(role).into_iter().filter_map(|p| p.way()).filter_map(|w| Some((w, (look.way)(w)?))).collect::<Vec<(WayIdx, &[NodeIdx])>>();
    let (from, vias, to) = (roads("from"), with("via"), roads("to"));
    let missing: Vec<&str> = [("from", from.is_empty()), ("via", vias.is_empty()), ("to", to.is_empty())].into_iter().filter(|(_, none)| *none).map(|(role, _)| role).collect();
    if !missing.is_empty() {
        return vec![Fault { kind: Kind::Incomplete, detail: format!("missing {}", missing.join(", ")), prims: Vec::new() }];
    }
    let mut out = Vec::new();
    if from.len() > 1 && value.is_some_and(|v| v != "no_entry") || to.len() > 1 && value.is_some_and(|v| v != "no_exit") {
        out.push(Fault { kind: Kind::Several, detail: "more than one from or to road".into(), prims: Vec::new() });
    }
    let lines = roads("via");
    let ends = match &vias[..] {
        [Prim::Node(n)] => vec![*n],
        _ if lines.len() == vias.len() => match line_ends(&lines) {
            Some(ends) => ends,
            None => {
                out.push(Fault { kind: Kind::Via, detail: "its via roads don't follow one another".into(), prims: lines.iter().map(|&(w, _)| Prim::Way(w)).collect() });
                return out;
            }
        },
        _ => return out,
    };
    let at_node = lines.is_empty();
    let on_via: FxHashSet<NodeIdx> = lines.iter().flat_map(|(_, ns)| ns.iter().copied()).chain(ends.iter().copied()).collect();
    for (role, list) in [("from", &from), ("to", &to)] {
        for &(w, ns) in list {
            let (closed, way) = (is_closed(ns), Prim::Way(w));
            if [ns.first(), ns.last()].into_iter().flatten().any(|n| ends.contains(n)) {
                continue;
            }
            let through = ns.iter().find(|n| ends.contains(n));
            let met = ns.iter().find(|n| on_via.contains(n));
            out.push(match (through, met) {
                (Some(_), _) if closed => continue,
                (Some(&n), _) if at_node => Fault { kind: Kind::Through(role), detail: format!("its {role} road runs through the junction, so split it there"), prims: vec![way, Prim::Node(n)] },
                (Some(&n), _) => Fault { kind: Kind::Through(role), detail: format!("its {role} road runs past the end of its via road, so split it there"), prims: vec![way, Prim::Node(n)] },
                (None, Some(_)) if ends.is_empty() => continue,
                (None, Some(&n)) => Fault { kind: Kind::Past(role), detail: format!("its via road runs past its {role} road, so split it there"), prims: vec![way, Prim::Node(n)] },
                (None, None) if at_node => Fault { kind: Kind::Apart(role), detail: format!("its {role} road doesn't reach the junction"), prims: vec![way] },
                (None, None) => Fault { kind: Kind::Apart(role), detail: format!("its {role} road doesn't reach its via road"), prims: vec![way] },
            });
        }
    }
    out
}

fn is_closed(nodes: &[NodeIdx]) -> bool {
    nodes.len() > 2 && nodes.first() == nodes.last()
}

fn line_ends(ways: &[(WayIdx, &[NodeIdx])]) -> Option<Vec<NodeIdx>> {
    if ways.iter().any(|(_, ns)| is_closed(ns)) {
        return Some(Vec::new());
    }
    let mut left: Vec<(NodeIdx, NodeIdx)> = ways.iter().filter_map(|(_, ns)| Some((*ns.first()?, *ns.last()?))).collect();
    let (mut a, mut b) = left.pop()?;
    while let Some(i) = left.iter().position(|&(x, y)| [a, b].contains(&x) || [a, b].contains(&y)) {
        let (x, y) = left.swap_remove(i);
        match () {
            _ if x == b => b = y,
            _ if y == b => b = x,
            _ if x == a => a = y,
            _ => a = x,
        }
    }
    match left.is_empty() {
        true if a == b => Some(Vec::new()),
        true => Some(vec![a, b]),
        false => None,
    }
}

#[cfg(test)]
mod tests {
    use mapache_core::testkit::Builder as B;
    use mapache_core::{flags, Command, Edit, History, Meta, Tags};

    use super::*;
    use crate::{validate, validate_since, Scope};

    const ROAD: &[(&str, &str)] = &[("highway", "residential")];
    const NO_LEFT: &[(&str, &str)] = &[("type", "restriction"), ("restriction", "no_left_turn")];

    fn way(w: WayIdx) -> Prim {
        Prim::Way(w)
    }

    fn said(ds: &DataSet, r: RelIdx) -> Vec<(Severity, String, String)> {
        let mut out = Vec::new();
        check(ds, r, None, &mut out);
        out.into_iter().map(|i| (i.severity, i.message, i.detail)).collect()
    }

    fn details(ds: &DataSet, r: RelIdx) -> Vec<String> {
        said(ds, r).into_iter().map(|(_, _, d)| d).collect()
    }

    fn junction() -> (DataSet, [NodeIdx; 5], [WayIdx; 2], RelIdx) {
        let mut b = B::new();
        let n: [NodeIdx; 5] = std::array::from_fn(|i| b.point(0.0, i as f64 * 0.001));
        let (from, to) = (b.way(&[n[0], n[1]], ROAD), b.way(&[n[1], n[2]], ROAD));
        let r = b.rel(&[(way(from), "from"), (Prim::Node(n[1]), "via"), (way(to), "to")], NO_LEFT);
        b.ds.finish_load();
        (b.ds, n, [from, to], r)
    }

    fn broken(ds: &DataSet, h: &History) -> Vec<Issue> {
        validate_since(ds, Scope::Changes, Some(h)).into_iter().filter(|i| i.code == "turn_broken").collect()
    }

    #[test]
    fn a_road_detached_from_its_junction() {
        let (mut ds, n, [_, to], r) = junction();
        let mut h = History::default();
        assert!(said(&ds, r).is_empty());
        let mut cmd = Command::new("Detach");
        cmd.push(Edit::WayNodes { way: to, nodes: vec![n[3], n[2]] });
        h.commit(&mut ds, cmd);
        let found = broken(&ds, &h);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].severity, found[0].message.as_str()), (Severity::Warning, "Turn restriction broken by your edits"));
        assert_eq!(found[0].detail, "its to road doesn't reach the junction");
        assert_eq!(found[0].prims, [Prim::Relation(r), way(to)]);
        h.undo(&mut ds);
        assert!(broken(&ds, &h).is_empty());
    }

    #[test]
    fn a_road_deleted_or_joined_to_the_next_one() {
        let (mut ds, n, [from, to], r) = junction();
        let mut h = History::default();
        let mut cmd = Command::new("Delete");
        let kept = ds.relation(r).members.iter().copied().filter(|m| m.prim != way(to)).collect();
        cmd.push(Edit::Members { rel: r, members: kept });
        cmd.push(ds.delete_edit(way(to)));
        h.commit(&mut ds, cmd);
        let found = broken(&ds, &h);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].message.as_str(), found[0].detail.as_str()), ("Turn restriction broken by your edits", "missing to"));
        assert_eq!(found[0].fix.as_ref().map(|f| f.action.as_str()), Some("tool.delete"));
        assert_eq!(found[0].prims, [Prim::Relation(r)]);
        h.undo(&mut ds);
        let mut cmd = Command::new("Extend");
        cmd.push(Edit::WayNodes { way: from, nodes: vec![n[0], n[1], n[4]] });
        h.commit(&mut ds, cmd);
        let found = broken(&ds, &h);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].detail, "its from road runs through the junction, so split it there");
    }

    #[test]
    fn broken_already_isnt_the_edits() {
        let mut b = B::new();
        let n: [NodeIdx; 4] = std::array::from_fn(|i| b.point(0.0, i as f64 * 0.001));
        let (from, to) = (b.way(&[n[0], n[1]], ROAD), b.way(&[n[2], n[3]], ROAD));
        let r = b.rel(&[(way(from), "from"), (Prim::Node(n[1]), "via"), (way(to), "to")], NO_LEFT);
        b.ds.finish_load();
        let (mut ds, mut h) = (b.ds, History::default());
        let mut cmd = Command::new("Turn around");
        cmd.push(Edit::WayNodes { way: from, nodes: vec![n[1], n[0]] });
        h.commit(&mut ds, cmd);
        let found = broken(&ds, &h);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].severity, found[0].message.as_str()), (Severity::Warning, "Turn restriction is broken"));
        assert_eq!(found[0].prims[0], Prim::Relation(r));
    }

    #[test]
    fn one_made_broken_is_an_error() {
        let (mut ds, n, [from, _], _) = junction();
        let tags = ds.make_tags(NO_LEFT.iter().copied());
        let role = |ds: &mut DataSet, prim, role: &str| Member { prim, role: ds.intern(role) };
        let members = vec![role(&mut ds, way(from), "from"), role(&mut ds, Prim::Node(n[1]), "via")];
        let mut cmd = Command::new("Restrict");
        let r = cmd.add_relation_tagged(&mut ds, tags, members);
        History::default().commit(&mut ds, cmd);
        assert_eq!(said(&ds, r), [(Severity::Error, "Turn restriction is incomplete".to_string(), "missing to".to_string())]);
    }

    #[test]
    fn roads_as_via() {
        let mut b = B::new();
        let n: [NodeIdx; 7] = std::array::from_fn(|i| b.point(0.0, i as f64 * 0.001));
        let from = b.way(&[n[0], n[1]], ROAD);
        let (via1, via2) = (b.way(&[n[1], n[2]], ROAD), b.way(&[n[3], n[2]], ROAD));
        let to = b.way(&[n[3], n[4]], ROAD);
        let far = b.way(&[n[5], n[6]], ROAD);
        let long = b.way(&[n[1], n[3], n[5]], ROAD);
        let past = b.way(&[n[0], n[3], n[6]], ROAD);
        let turn = |b: &mut B, via: &[WayIdx], to: WayIdx| {
            let members: Vec<(Prim, &str)> = [(way(from), "from")].into_iter().chain(via.iter().map(|&v| (way(v), "via"))).chain([(way(to), "to")]).collect();
            b.rel(&members, NO_LEFT)
        };
        let (good, shuffled) = (turn(&mut b, &[via1, via2], to), turn(&mut b, &[via2, via1], to));
        let (apart, away) = (turn(&mut b, &[via1, far], to), turn(&mut b, &[via1, via2], far));
        let (runs_past, through) = (turn(&mut b, &[long], to), turn(&mut b, &[via1, via2], past));
        b.ds.finish_load();
        let ds = b.ds;
        assert!(details(&ds, good).is_empty() && details(&ds, shuffled).is_empty());
        assert_eq!(details(&ds, apart), ["its via roads don't follow one another"]);
        assert_eq!(details(&ds, away), ["its to road doesn't reach its via road"]);
        assert_eq!(details(&ds, runs_past), ["its via road runs past its to road, so split it there"]);
        assert_eq!(details(&ds, through), ["its to road runs past the end of its via road, so split it there"]);
    }

    #[test]
    fn rings_several_roads_and_members_not_downloaded() {
        let mut b = B::new();
        let n: [NodeIdx; 7] = std::array::from_fn(|i| b.point(0.001 * (i % 2) as f64, i as f64 * 0.001));
        let ring = b.way(&[n[0], n[1], n[2], n[3], n[0]], ROAD);
        let (one, two) = (b.way(&[n[1], n[4]], ROAD), b.way(&[n[5], n[2]], ROAD));
        let three = b.way(&[n[6], n[1]], ROAD);
        let no_entry = &[("type", "restriction"), ("restriction", "no_entry")];
        let round = b.rel(&[(way(one), "from"), (way(ring), "via"), (way(two), "to")], NO_LEFT);
        let into = b.rel(&[(way(one), "from"), (Prim::Node(n[1]), "via"), (way(ring), "to")], NO_LEFT);
        let many = [(way(one), "from"), (way(three), "from"), (Prim::Node(n[1]), "via"), (way(ring), "to")];
        let (entry, several) = (b.rel(&many, no_entry), b.rel(&many, NO_LEFT));
        b.ds.finish_load();
        let ds = b.ds;
        for r in [round, into, entry] {
            assert!(said(&ds, r).is_empty(), "{:?}", said(&ds, r));
        }
        assert_eq!(details(&ds, several), ["more than one from or to road"]);
        assert!(validate(&ds, Scope::All).iter().any(|i| i.code == "turn_broken"));
        let mut b = B::new();
        let (at, off, end) = (b.point(0.0, 0.0), b.point(0.0, 0.001), b.point(0.0, 0.002));
        let from = b.way(&[off, end], ROAD);
        let to = b.ds.load_way(Meta { id: 999, flags: flags::INCOMPLETE, ..Default::default() }, Tags::default(), Vec::new());
        let r = b.rel(&[(way(from), "from"), (Prim::Node(at), "via"), (way(to), "to")], NO_LEFT);
        let ds = b.done();
        assert!(said(&ds, r).is_empty());
    }
}
