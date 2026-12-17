use mapache_core::{DataSet, LatLon, Member, NodeIdx, Prim, RelIdx, WayIdx};
use rustc_hash::FxHashSet;

pub use mapache_core::route_roles::TRANSIT_ROUTES as ROUTE_TYPES;

pub const ROAD_MODES: &[&str] = &["bus", "minibus", "trolleybus", "coach", "share_taxi"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Stop,
    Platform,
    Way,
    Other,
}

pub fn role_of(role: &str, p: Prim) -> Role {
    match role {
        "stop" | "stop_entry_only" | "stop_exit_only" | "forward_stop" | "backward_stop" => Role::Stop,
        "platform" | "platform_entry_only" | "platform_exit_only" | "forward_platform" | "backward_platform" => Role::Platform,
        "" | "forward" | "backward" if matches!(p, Prim::Way(_)) => Role::Way,
        _ => Role::Other,
    }
}

pub fn is_route(ds: &DataSet, r: RelIdx) -> bool {
    let p = Prim::Relation(r);
    ds.tag(p, "type") == Some("route") && ds.tag(p, "route").is_some_and(|t| ROUTE_TYPES.contains(&t))
}

pub fn is_route_master(ds: &DataSet, r: RelIdx) -> bool {
    ds.tag(Prim::Relation(r), "type") == Some("route_master")
}

pub fn is_stop_area(ds: &DataSet, r: RelIdx) -> bool {
    ds.tag(Prim::Relation(r), "public_transport") == Some("stop_area")
}

pub fn is_stop_area_group(ds: &DataSet, r: RelIdx) -> bool {
    ds.tag(Prim::Relation(r), "public_transport") == Some("stop_area_group")
}

pub fn stop_area_wrong_roles(ds: &DataSet, r: RelIdx) -> Vec<(usize, Prim, &'static str)> {
    let mut out = Vec::new();
    for (i, m) in ds.relation(r).members.iter().enumerate() {
        if !ds.is_live(m.prim) {
            continue;
        }
        let role = ds.str(m.role);
        let want = match guess_role(ds, m.prim) {
            Some("stop") => "stop",
            Some("platform") => "platform",
            _ => "",
        };
        let fits = role == want || (!want.is_empty() && role.starts_with(want) && (role.ends_with("_entry_only") || role.ends_with("_exit_only")));
        if !fits {
            out.push((i, m.prim, want));
        }
    }
    out
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Duplicates {
    pub extra: Vec<usize>,
    pub conflicting: Vec<Prim>,
}

impl Duplicates {
    pub fn removable(&self, ds: &DataSet, r: RelIdx) -> Vec<Prim> {
        let members = &ds.relation(r).members;
        let mut out: Vec<Prim> = Vec::new();
        for &i in &self.extra {
            if ds.is_live(members[i].prim) && !out.contains(&members[i].prim) {
                out.push(members[i].prim);
            }
        }
        out
    }
}

pub fn duplicate_members(ds: &DataSet, r: RelIdx) -> Duplicates {
    let members = &ds.relation(r).members;
    let mut order: Vec<Prim> = Vec::new();
    let mut at: rustc_hash::FxHashMap<Prim, Vec<usize>> = Default::default();
    for (i, m) in members.iter().enumerate() {
        at.entry(m.prim).or_insert_with(|| {
            order.push(m.prim);
            Vec::new()
        }).push(i);
    }
    let mut out = Duplicates::default();
    for p in order {
        let copies = &at[&p];
        if copies.len() < 2 {
            continue;
        }
        let mut roles: Vec<&str> = copies.iter().map(|&i| ds.str(members[i].role)).filter(|r| !r.is_empty()).collect();
        roles.sort_unstable();
        roles.dedup();
        if roles.len() > 1 {
            out.conflicting.push(p);
            continue;
        }
        let want = roles.first().copied().unwrap_or("");
        let keep = copies.iter().copied().find(|&i| ds.str(members[i].role) == want).unwrap_or(copies[0]);
        out.extra.extend(copies.iter().copied().filter(|&i| i != keep));
    }
    out.extra.sort_unstable();
    out
}

pub fn routes_at(ds: &DataSet, p: Prim) -> Vec<RelIdx> {
    let objects: Vec<Prim> = match p {
        Prim::Relation(r) => ds.relation(r).members.iter().map(|m| m.prim).collect(),
        other => vec![other],
    };
    let mut out: Vec<RelIdx> = Vec::new();
    for o in objects {
        for &r in ds.relations_of(o) {
            if is_route(ds, r) && !out.contains(&r) {
                out.push(r);
            }
        }
    }
    out
}

pub fn is_ptv1(ds: &DataSet, r: RelIdx) -> bool {
    ds.tag(Prim::Relation(r), "public_transport:version") == Some("1")
}

pub fn selected_route(ds: &DataSet, sel: &[Prim]) -> Option<RelIdx> {
    sel.iter().find_map(|&p| match p {
        Prim::Relation(r) if ds.is_live(p) && is_route(ds, r) => Some(r),
        _ => None,
    })
}

pub fn guess_role(ds: &DataSet, p: Prim) -> Option<&'static str> {
    let t = |k| ds.tag(p, k);
    if t("public_transport") == Some("stop_position") || (matches!(p, Prim::Node(_)) && matches!(t("railway"), Some("stop" | "halt" | "tram_stop"))) {
        Some("stop")
    } else if t("public_transport") == Some("platform") || t("highway") == Some("bus_stop") || matches!(t("railway"), Some("platform")) {
        Some("platform")
    } else if matches!(p, Prim::Way(_)) && (t("highway").is_some() || t("railway").is_some() || t("route") == Some("ferry")) {
        Some("")
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Forward,
    Backward,
    Around,
    Unknown,
}

#[derive(Clone, Debug, Default)]
pub struct Analysis {
    pub stops: Vec<(usize, Prim, Role)>,
    pub ways: Vec<(usize, WayIdx, Dir)>,
    pub chain: Vec<NodeIdx>,
    pub spans: Vec<(usize, usize)>,
    pub breaks: Vec<usize>,
    pub gap_before: Vec<usize>,
    pub gaps: Vec<(WayIdx, WayIdx)>,
    pub against_oneway: Vec<WayIdx>,
    pub not_for_mode: Vec<WayIdx>,
    pub stops_off_route: Vec<Prim>,
    pub stops_after_ways: bool,
    pub out_of_order: Vec<Prim>,
    pub wrong_roles: Vec<(usize, Prim, &'static str)>,
    pub incomplete: bool,
    pub length_m: f64,
    pub length_partial: bool,
    pub missing_tags: Vec<&'static str>,
}

pub fn dist_m(p: LatLon, q: LatLon) -> f64 {
    mapache_core::geodesy::distance(p, q)
}

use mapache_core::measure::path_length_partial as nodes_length;

pub fn way_length(ds: &DataSet, w: WayIdx) -> (f64, bool) {
    nodes_length(ds, &ds.way(w).nodes)
}

pub fn km(m: f64, partial: bool) -> String {
    format!("{}{:.1}", if partial { "≥ " } else { "" }, m / 1000.0)
}

pub fn place(ds: &DataSet, p: Prim) -> Option<LatLon> {
    ds.point_of(p).filter(|_| !matches!(p, Prim::Relation(_)))
}

fn oneway(ds: &DataSet, w: WayIdx) -> Option<bool> {
    match mapache_core::highway::oneway(ds, w) {
        1 => Some(true),
        -1 => Some(false),
        _ => None,
    }
}

fn contraflow(ds: &DataSet, w: WayIdx, mode: &str, sense: &str) -> bool {
    if !ROAD_MODES.contains(&mode) {
        return false;
    }
    let t = |k: &str| ds.tag(Prim::Way(w), k);
    let yes = |v: Option<&str>| matches!(v, Some("yes" | "designated" | "permissive"));
    let lanes = |v: Option<&str>| v.is_some_and(|v| v.split('|').any(|l| matches!(l, "yes" | "designated" | "permissive")));
    let count = |v: Option<&str>| v.and_then(|v| v.parse::<u32>().ok()).is_some_and(|n| n > 0);
    let opposite = |v: Option<&str>| matches!(v, Some("opposite_lane" | "opposite_track" | "opposite"));
    [mode, "bus", "psv"].iter().any(|v| {
        t(&format!("oneway:{v}")) == Some("no")
            || yes(t(&format!("{v}:{sense}")))
            || lanes(t(&format!("{v}:lanes:{sense}")))
            || count(t(&format!("lanes:{v}:{sense}")))
    }) || opposite(t("busway"))
        || opposite(t("busway:left"))
        || opposite(t("busway:right"))
        || opposite(t("busway:both"))
}

pub fn can_drive(ds: &DataSet, w: WayIdx, mode: &str, forward: bool) -> bool {
    let t = |k| ds.tag(Prim::Way(w), k);
    let fits = if ROAD_MODES.contains(&mode) {
        t("highway").is_some() && usable(ds, w, mode)
    } else {
        match mode {
            "tram" => t("railway") == Some("tram"),
            "train" | "light_rail" | "subway" | "monorail" | "funicular" => matches!(t("railway"), Some("rail" | "light_rail" | "subway" | "narrow_gauge" | "monorail" | "funicular")),
            "ferry" => t("route") == Some("ferry"),
            _ => false,
        }
    };
    if !fits {
        return false;
    }
    let one = oneway(ds, w);
    match (one, forward) {
        (Some(true), false) => contraflow(ds, w, mode, "backward"),
        (Some(false), true) => contraflow(ds, w, mode, "forward"),
        _ => true,
    }
}

fn usable(ds: &DataSet, w: WayIdx, mode: &str) -> bool {
    if !ROAD_MODES.contains(&mode) {
        return true;
    }
    let t = |k| ds.tag(Prim::Way(w), k);
    let allowed = matches!(t("bus"), Some("yes" | "designated")) || matches!(t("psv"), Some("yes" | "designated")) || matches!(t(mode), Some("yes" | "designated"));
    match t("highway") {
        None => false,
        Some(h) if !mapache_core::highway::is_way_value(h) || matches!(h, "footway" | "path" | "cycleway" | "steps" | "pedestrian" | "bridleway") => allowed,
        Some(_) => !matches!(t("access"), Some("no" | "private")) || allowed,
    }
}

fn arc(nodes: &[NodeIdx], a: NodeIdx, b: NodeIdx) -> Vec<NodeIdx> {
    let ring = &nodes[..nodes.len() - 1];
    let Some(i) = ring.iter().position(|&n| n == a) else { return nodes.to_vec() };
    let mut out = vec![a];
    for k in 1..=ring.len() {
        let n = ring[(i + k) % ring.len()];
        out.push(n);
        if n == b {
            break;
        }
    }
    out
}

pub fn analyze(ds: &DataSet, r: RelIdx) -> Analysis {
    analyze_members(ds, r, &ds.relation(r).members)
}

pub fn analyze_members(ds: &DataSet, r: RelIdx, members: &[Member]) -> Analysis {
    let rp = Prim::Relation(r);
    let mode = ds.tag(rp, "route").unwrap_or("bus");
    let mut a = Analysis::default();
    let mut seen_way = false;
    for (i, m) in members.iter().enumerate() {
        if !ds.is_live(m.prim) {
            a.incomplete = true;
            continue;
        }
        let role = ds.str(m.role);
        let guess = guess_role(ds, m.prim);
        match role_of(role, m.prim) {
            kind @ (Role::Stop | Role::Platform) => {
                if seen_way {
                    a.stops_after_ways = true;
                }
                let want = match (kind, guess) {
                    (Role::Stop, Some("platform")) => Some(role.replacen("stop", "platform", 1)),
                    (Role::Platform, Some("stop")) => Some(role.replacen("platform", "stop", 1)),
                    _ if role.starts_with("forward_") || role.starts_with("backward_") => Some(role.split_once('_').map(|x| x.1).unwrap_or(role).to_string()),
                    _ => None,
                };
                let kind = match want.as_deref() {
                    Some(w) if w.starts_with("platform") => Role::Platform,
                    Some(w) if w.starts_with("stop") => Role::Stop,
                    _ => kind,
                };
                if let Some(want) = want {
                    a.wrong_roles.push((i, m.prim, leak(&want)));
                }
                a.stops.push((i, m.prim, kind));
            }
            Role::Way => {
                if guess == Some("platform") {
                    a.wrong_roles.push((i, m.prim, "platform"));
                    a.stops.push((i, m.prim, Role::Platform));
                    continue;
                }
                if !role.is_empty() {
                    a.wrong_roles.push((i, m.prim, ""));
                }
                seen_way = true;
                if let Prim::Way(w) = m.prim
                    && ds.way(w).nodes.len() >= 2
                {
                    a.ways.push((i, w, Dir::Unknown));
                }
            }
            Role::Other => {
                if let Some(g @ ("stop" | "platform")) = guess {
                    a.wrong_roles.push((i, m.prim, g));
                    a.stops.push((i, m.prim, if g == "stop" { Role::Stop } else { Role::Platform }));
                    if seen_way {
                        a.stops_after_ways = true;
                    }
                }
            }
        }
    }
    walk(ds, mode, &mut a);
    let route_nodes: FxHashSet<NodeIdx> = a.chain.iter().copied().collect();
    for &(_, p, role) in &a.stops {
        if let (Role::Stop, Prim::Node(n)) = (role, p)
            && !a.ways.is_empty() && !route_nodes.contains(&n)
        {
            a.stops_off_route.push(p);
        }
    }
    if !a.ways.is_empty() && a.gaps.is_empty() {
        let stops: Vec<Prim> = a.stops.iter().map(|s| s.1).collect();
        a.out_of_order = out_of_order(ds, &a.chain, &stops);
    }
    for k in ["ref", "name", "from", "to"] {
        if ds.tag(rp, k).is_none() && !(k == "name" && ds.tag(rp, "ref").is_some()) {
            a.missing_tags.push(k);
        }
    }
    a
}

fn leak(s: &str) -> &'static str {
    match s {
        "stop" => "stop",
        "platform" => "platform",
        "stop_entry_only" => "stop_entry_only",
        "stop_exit_only" => "stop_exit_only",
        "platform_entry_only" => "platform_entry_only",
        "platform_exit_only" => "platform_exit_only",
        _ => "",
    }
}

fn walk(ds: &DataSet, mode: &str, a: &mut Analysis) {
    let mut cur: Option<NodeIdx> = None;
    for k in 0..a.ways.len() {
        let w = a.ways[k].1;
        let nodes = ds.way(w).nodes.clone();
        let (first, last) = (nodes[0], *nodes.last().unwrap());
        let closed = ds.way(w).is_closed();
        let next = a.ways.get(k + 1).map(|x| x.1);
        let touches_next = |n: NodeIdx| next.is_some_and(|nw| ds.way(nw).nodes.contains(&n));
        let mut seg: Vec<NodeIdx>;
        let dir = match cur {
            Some(c) if closed && nodes.contains(&c) => {
                let exit = nodes.iter().copied().find(|&n| n != c && touches_next(n)).unwrap_or(c);
                seg = arc(&nodes, c, exit);
                cur = Some(exit);
                Dir::Around
            }
            Some(c) if c == first => {
                seg = nodes.clone();
                cur = Some(last);
                Dir::Forward
            }
            Some(c) if c == last => {
                seg = nodes.iter().rev().copied().collect();
                cur = Some(first);
                Dir::Backward
            }
            _ => {
                if cur.is_some() {
                    a.gaps.push((a.ways[k - 1].1, w));
                    a.gap_before.push(k);
                    a.breaks.push(a.chain.len());
                }
                if closed {
                    let exit = nodes.iter().copied().find(|&n| touches_next(n)).unwrap_or(first);
                    seg = arc(&nodes, first, exit);
                    cur = Some(exit);
                    Dir::Around
                } else if touches_next(last) {
                    seg = nodes.clone();
                    cur = Some(last);
                    Dir::Forward
                } else if touches_next(first) {
                    seg = nodes.iter().rev().copied().collect();
                    cur = Some(first);
                    Dir::Backward
                } else {
                    seg = nodes.clone();
                    cur = Some(last);
                    Dir::Unknown
                }
            }
        };
        a.ways[k].2 = dir;
        match (dir, oneway(ds, w).filter(|_| !ds.way(w).is_closed())) {
            (Dir::Backward, Some(true)) if !contraflow(ds, w, mode, "backward") => a.against_oneway.push(w),
            (Dir::Forward, Some(false)) if !contraflow(ds, w, mode, "forward") => a.against_oneway.push(w),
            _ => {}
        }
        if !usable(ds, w, mode) {
            a.not_for_mode.push(w);
        }
        let (m, partial) = nodes_length(ds, &seg);
        a.length_m += m;
        a.length_partial |= partial;
        let start = if a.chain.last() == seg.first() {
            seg.remove(0);
            a.chain.len() - 1
        } else {
            a.chain.len()
        };
        a.chain.extend(seg);
        a.spans.push((start, a.chain.len().saturating_sub(1).max(start)));
    }
}

pub fn out_of_order(ds: &DataSet, chain: &[NodeIdx], stops: &[Prim]) -> Vec<Prim> {
    if chain.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut from = 0;
    for &s in stops {
        let Some(at) = place(ds, s) else { continue };
        let (_, best) = nearest_node(ds, chain, 0, at).unwrap();
        match nearest_node(ds, chain, from, at) {
            Some((i, d)) if d <= (best * 2.0).max(best + 30.0) => from = i,
            _ => out.push(s),
        }
    }
    out
}

pub fn nearest_node(ds: &DataSet, chain: &[NodeIdx], from: usize, at: LatLon) -> Option<(usize, f64)> {
    (from..chain.len()).map(|i| (i, dist_m(ds.coord(chain[i]), at))).min_by(|a, b| a.1.total_cmp(&b.1))
}

pub fn position_along(ds: &DataSet, chain: &[NodeIdx], p: Prim) -> usize {
    place(ds, p).and_then(|at| nearest_node(ds, chain, 0, at)).map_or(usize::MAX, |(i, _)| i)
}

fn chain_ways(ds: &DataSet, ways: &[WayIdx], first_stop: Option<LatLon>) -> (Vec<usize>, Vec<NodeIdx>) {
    if ways.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let ends = |w: WayIdx| {
        let ns = &ds.way(w).nodes;
        (ns[0], *ns.last().unwrap())
    };
    let on_other = |n: NodeIdx, me: usize| ways.iter().enumerate().any(|(j, &o)| j != me && ds.way(o).nodes.contains(&n));
    let mut loose: Vec<(usize, NodeIdx)> = Vec::new();
    for (i, &w) in ways.iter().enumerate() {
        if ds.way(w).is_closed() {
            continue;
        }
        let (a, b) = ends(w);
        for n in [a, b] {
            if !on_other(n, i) {
                loose.push((i, n));
            }
        }
    }
    let near = |n: NodeIdx| first_stop.map_or(0.0, |s| dist_m(ds.coord(n), s));
    let (start, start_node) = match loose.iter().min_by(|a, b| near(a.1).total_cmp(&near(b.1))) {
        Some(&(i, n)) => (i, n),
        None => (0, ends(ways[0]).0),
    };
    let mut used = vec![false; ways.len()];
    let mut order = Vec::new();
    let mut chain: Vec<NodeIdx> = Vec::new();
    let mut cur = start_node;
    let mut next = Some(start);
    while let Some(i) = next {
        used[i] = true;
        order.push(i);
        let w = ways[i];
        let ns = ds.way(w).nodes.clone();
        let rest_touch = |n: NodeIdx, used: &[bool]| ways.iter().enumerate().any(|(j, &o)| !used[j] && ds.way(o).nodes.contains(&n));
        let seg: Vec<NodeIdx> = if ds.way(w).is_closed() {
            let entry = if ns.contains(&cur) { cur } else { ns[0] };
            let exit = ns.iter().copied().find(|&n| n != entry && rest_touch(n, &used)).unwrap_or(entry);
            arc(&ns, entry, exit)
        } else if ns[0] == cur || (*ns.last().unwrap() != cur && dist_m(ds.coord(ns[0]), ds.coord(cur)) <= dist_m(ds.coord(*ns.last().unwrap()), ds.coord(cur))) {
            ns
        } else {
            ns.into_iter().rev().collect()
        };
        cur = *seg.last().unwrap();
        chain.extend(seg);
        next = ways
            .iter()
            .enumerate()
            .filter(|(j, _)| !used[*j])
            .find(|&(_, &o)| {
                let (a, b) = ends(o);
                a == cur || b == cur || (ds.way(o).is_closed() && ds.way(o).nodes.contains(&cur))
            })
            .map(|(j, _)| j)
            .or_else(|| {
                let d = |o: WayIdx| {
                    let (a, b) = ends(o);
                    dist_m(ds.coord(a), ds.coord(cur)).min(dist_m(ds.coord(b), ds.coord(cur)))
                };
                ways.iter().enumerate().filter(|(j, _)| !used[*j]).min_by(|a, b| d(*a.1).total_cmp(&d(*b.1))).map(|(j, _)| j)
            });
    }
    (order, chain)
}

pub fn sorted_members(ds: &DataSet, r: RelIdx) -> Vec<Member> {
    let members = ds.relation(r).members.clone();
    let a = analyze_members(ds, r, &members);
    let stop_at: FxHashSet<usize> = a.stops.iter().map(|s| s.0).collect();
    let way_at: FxHashSet<usize> = a.ways.iter().map(|w| w.0).collect();
    let mut stops: Vec<Member> = members.iter().enumerate().filter(|(i, _)| stop_at.contains(i)).map(|(_, m)| *m).collect();
    let other: Vec<Member> = members.iter().enumerate().filter(|(i, _)| !stop_at.contains(i) && !way_at.contains(i)).map(|(_, m)| *m).collect();
    let (ways, chain): (Vec<Member>, Vec<NodeIdx>) = if a.gaps.is_empty() {
        (a.ways.iter().map(|w| members[w.0]).collect(), a.chain.clone())
    } else {
        let ws: Vec<WayIdx> = a.ways.iter().map(|w| w.1).collect();
        let first_stop = a.stops.first().and_then(|s| place(ds, s.1));
        let (order, chain) = chain_ways(ds, &ws, first_stop);
        let forward: Vec<Member> = order.iter().map(|&i| members[a.ways[i].0]).collect();
        let backward: Vec<Member> = forward.iter().rev().copied().collect();
        let wrong = |ways: &[Member]| analyze_members(ds, r, ways).against_oneway.len();
        if wrong(&backward) < wrong(&forward) {
            (backward, chain.into_iter().rev().collect())
        } else {
            (forward, chain)
        }
    };
    let prims: Vec<Prim> = stops.iter().map(|m| m.prim).collect();
    if !out_of_order(ds, &chain, &prims).is_empty() {
        stops.sort_by_key(|m| (position_along(ds, &chain, m.prim), (role_of(ds.str(m.role), m.prim) == Role::Platform) as u8));
    }
    stops.into_iter().chain(ways).chain(other).collect()
}
