use std::collections::BTreeSet;

use mapache_core::continuity::{route_span, Span};
use mapache_core::route_roles::{place, side};
use mapache_core::{DataSet, NodeIdx, Prim, RelIdx, WayIdx};
use rustc_hash::FxHashMap;

use crate::{issue, Issue, Severity};

pub(crate) fn check(ds: &DataSet, r: RelIdx, issues: &mut Vec<Issue>) {
    let p = Prim::Relation(r);
    if ds.tag(p, "type") != Some("route") || ds.tag(p, "network:type") != Some("node_network") {
        return;
    }
    if matches!(ds.tag(p, "state"), Some("connection" | "proposed")) {
        return;
    }
    let Some(network) = ds.tag(p, "network").map(str::trim).filter(|n| mode(n).is_some()) else { return };
    if !matches!(route_span(ds, r), Some(Span { breaks: 0, .. })) {
        return;
    }
    let ways: BTreeSet<WayIdx> = ds.relation(r).members.iter().filter(|m| !place(ds.str(m.role)) && !side(ds.str(m.role))).filter_map(|m| m.prim.way()).filter(|&w| ds.way(w).nodes.len() >= 2).collect();
    let mut on: FxHashMap<NodeIdx, usize> = FxHashMap::default();
    for &w in &ways {
        for n in ds.way(w).nodes.iter().copied().collect::<BTreeSet<_>>() {
            *on.entry(n).or_default() += 1;
        }
    }
    if !on.keys().all(|&n| ds.is_placed(n)) {
        return;
    }
    let ends: BTreeSet<NodeIdx> = ways.iter().map(|&w| &ds.way(w).nodes).filter(|n| n[0] != n[n.len() - 1]).flat_map(|n| [n[0], n[n.len() - 1]]).filter(|n| on[n] == 1).collect();
    let bare: Vec<Prim> = ends.iter().filter(|&&n| !is_node(ds, n, network)).map(|&n| Prim::Node(n)).collect();
    if !bare.is_empty() {
        issues.push(issue(Severity::Warning, "node_network_end", "Node network route that doesn't end at a node", format!("no {network}_ref or {network}_name where it ends"), [vec![p], bare].concat(), None).on_key("network:type"));
    } else if ends.is_empty() && !on.keys().any(|&n| is_node(ds, n, network)) {
        issues.push(issue(Severity::Warning, "node_network_end", "Node network route that doesn't end at a node", format!("no {network}_ref or {network}_name on any of its nodes"), vec![p], None).on_key("network:type"));
    }
    let mut named: Vec<(&str, NodeIdx)> = on.keys().filter_map(|&n| Some((label(ds, n, network)?, n))).collect();
    named.sort_unstable();
    let mut names: Vec<&str> = named.iter().map(|x| x.0).collect();
    names.dedup();
    if names.len() > 2 {
        let at_ends: BTreeSet<&str> = named.iter().filter(|(_, n)| ends.contains(n)).map(|x| x.0).collect();
        let between = named.iter().filter(|(l, _)| !at_ends.contains(l)).map(|&(_, n)| Prim::Node(n));
        let list = names.join(", ");
        issues.push(issue(Severity::Warning, "node_network_through", "Node network route through more than two nodes", format!("it goes by {list}"), std::iter::once(p).chain(between).collect(), None).on_key("network:type"));
    }
}

fn mode(network: &str) -> Option<u8> {
    match network.as_bytes() {
        [b'l' | b'r' | b'n' | b'i', m @ b'a'..=b'z', b'n'] => Some(*m),
        _ => None,
    }
}

fn network_of(key: &str) -> Option<&str> {
    let network = ["_ref", "_name", ":ref", ":name"].iter().find_map(|end| key.strip_suffix(end))?;
    mode(network).map(|_| network)
}

fn is_node(ds: &DataSet, n: NodeIdx, network: &str) -> bool {
    let p = Prim::Node(n);
    let tags = ds.tags(p);
    let mut of = tags.iter().filter_map(|&(k, _)| network_of(ds.str(k))).peekable();
    match of.peek() {
        Some(_) => of.any(|x| mode(x) == mode(network)),
        None => ds.tag(p, "network:type") == Some("node_network"),
    }
}

fn label<'a>(ds: &'a DataSet, n: NodeIdx, network: &str) -> Option<&'a str> {
    ["_ref", ":ref", "_name", ":name"].iter().find_map(|end| ds.tag(Prim::Node(n), &format!("{network}{end}"))).filter(|l| !matches!(*l, "*" | "o"))
}

#[cfg(test)]
mod tests {
    use mapache_core::testkit::Builder;

    use super::*;

    fn found(ds: &DataSet, r: RelIdx) -> Vec<(&'static str, Vec<Prim>, String)> {
        let mut out = Vec::new();
        check(ds, r, &mut out);
        out.into_iter().map(|i| (i.code, i.prims[1..].to_vec(), i.detail)).collect()
    }

    #[test]
    fn a_route_goes_from_a_node_to_the_next() {
        let mut b = Builder::new();
        let at = |i: u32| (0.0, f64::from(i) * 0.001);
        let node = |b: &mut Builder, i: u32, tags: &[(&str, &str)]| b.node(at(i).0, at(i).1, tags);
        let twelve = node(&mut b, 0, &[("rwn_ref", "12"), ("network:type", "node_network")]);
        let bend = node(&mut b, 1, &[]);
        let thirty = node(&mut b, 2, &[("rwn_ref", "30")]);
        let thirty_too = node(&mut b, 3, &[("rwn_ref", "30")]);
        let cycling = node(&mut b, 4, &[("rcn_ref", "7"), ("network:type", "node_network")]);
        let local = node(&mut b, 5, &[("lwn_name", "L'Escandille")]);
        let forty = node(&mut b, 6, &[("rwn_ref", "40")]);
        let parts = node(&mut b, 7, &[("rwn_ref", "*")]);
        let plain = node(&mut b, 8, &[]);
        let way = |b: &mut Builder, n: &[NodeIdx]| Prim::Way(b.way(n, &[("highway", "path")]));
        let a = way(&mut b, &[twelve, bend]);
        let on = way(&mut b, &[bend, thirty]);
        let split = way(&mut b, &[thirty, thirty_too]);
        let past = way(&mut b, &[thirty, plain]);
        let further = way(&mut b, &[thirty, forty]);
        let to_cycling = way(&mut b, &[bend, cycling]);
        let to_local = way(&mut b, &[bend, local]);
        let to_parts = way(&mut b, &[thirty, parts]);
        let back = way(&mut b, &[bend, plain, twelve]);
        let lone = way(&mut b, &[bend, plain]);
        let lone_back = way(&mut b, &[plain, cycling, bend]);
        let away = way(&mut b, &[plain, cycling]);
        let route = |b: &mut Builder, ways: &[Prim], more: &[(&str, &str)]| {
            let members: Vec<(Prim, &str)> = ways.iter().map(|&w| (w, "")).collect();
            b.rel(&members, &[&[("type", "route"), ("route", "foot"), ("network", "rwn"), ("network:type", "node_network")], more].concat())
        };
        let good = [route(&mut b, &[a, on], &[]), route(&mut b, &[a, on, split], &[]), route(&mut b, &[a, to_local], &[]), route(&mut b, &[a, on, to_parts], &[]), route(&mut b, &[a, back], &[])];
        let skipped = [route(&mut b, &[a], &[("state", "connection")]), route(&mut b, &[a, away], &[])];
        let short = route(&mut b, &[a], &[]);
        let long = route(&mut b, &[a, on, past], &[]);
        let wrong = route(&mut b, &[a, to_cycling], &[]);
        let none = route(&mut b, &[lone, lone_back], &[]);
        let third = route(&mut b, &[a, on, further], &[]);
        let (empty, dot) = (way(&mut b, &[]), way(&mut b, &[bend]));
        let with_empty = [route(&mut b, &[a, on, empty], &[]), route(&mut b, &[empty, a, dot, on], &[]), route(&mut b, &[empty], &[])];
        let short_with_dot = route(&mut b, &[a, dot], &[]);
        let stub = b.ds.load_node_ref(9999);
        let to_stub = way(&mut b, &[bend, stub]);
        let unknown = route(&mut b, &[a, to_stub], &[]);
        let ds = b.done();
        for r in good.into_iter().chain(skipped).chain(with_empty).chain([unknown]) {
            assert_eq!(found(&ds, r), [], "{:?}", ds.relation(r).members);
        }
        let end = |n: NodeIdx| vec![("node_network_end", vec![Prim::Node(n)], "no rwn_ref or rwn_name where it ends".to_string())];
        assert_eq!(found(&ds, short), end(bend));
        assert_eq!(found(&ds, short_with_dot), end(bend));
        assert_eq!(found(&ds, long), end(plain));
        assert_eq!(found(&ds, wrong), end(cycling));
        assert_eq!(found(&ds, none), [("node_network_end", vec![], "no rwn_ref or rwn_name on any of its nodes".to_string())]);
        assert_eq!(found(&ds, third), [("node_network_through", vec![Prim::Node(thirty)], "it goes by 12, 30, 40".to_string())]);
    }
}
