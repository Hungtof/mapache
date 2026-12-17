use mapache_core::{DataSet, LatLon, NodeIdx, Prim, RelIdx, WayIdx};
use mapache_editor::module::{Button, Item, List, Mark, Status};
use rustc_hash::FxHashSet;
use serde_json::json;

use crate::route::{self, Analysis, Role};

pub struct StopGroup {
    pub members: Vec<(usize, Prim, Role)>,
    pub name: Option<String>,
    pub at: LatLon,
}

pub fn stop_groups(ds: &DataSet, a: &Analysis) -> Vec<StopGroup> {
    let placed: Vec<(usize, Prim, Role)> = a.stops.iter().copied().filter(|&(_, p, _)| route::place(ds, p).is_some()).collect();
    let list: Vec<(Prim, bool)> = placed.iter().map(|&(_, p, role)| (p, role == Role::Stop)).collect();
    mapache_core::route_roles::stop_groups(ds, &list)
        .into_iter()
        .filter_map(|g| Some(StopGroup { members: g.items.iter().map(|&k| placed[k]).collect(), name: g.name, at: g.at? }))
        .collect()
}

fn ll(p: LatLon) -> [f64; 2] {
    [p.lat(), p.lon()]
}

fn remove_button(rid: &str, indices: Vec<usize>, label: &str) -> Button {
    Button { label: label.into(), icon: "x", action: "relation.remove_members".into(), params: json!({ "relation": rid, "indices": indices }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false }
}

pub fn stop_list(ds: &DataSet, r: RelIdx, a: &Analysis) -> List {
    let rid = ds.osm_id(Prim::Relation(r)).to_string();
    let groups = stop_groups(ds, a);
    let out_of_order: FxHashSet<Prim> = a.out_of_order.iter().copied().collect();
    let off: FxHashSet<Prim> = a.stops_off_route.iter().copied().collect();
    let wrong: FxHashSet<Prim> = a.wrong_roles.iter().map(|x| x.1).collect();
    let n = groups.len();
    let makeup = |s: &StopGroup| (s.members.iter().any(|m| m.2 == Role::Stop), s.members.iter().any(|m| m.2 == Role::Platform));
    let uniform = groups.windows(2).all(|w| makeup(&w[0]) == makeup(&w[1]));
    let items = groups
        .iter()
        .enumerate()
        .map(|(g, s)| {
            let idx: Vec<usize> = s.members.iter().map(|m| m.0).collect();
            let has = |k: Role| s.members.iter().any(|m| m.2 == k);
            let mut parts: Vec<&str> = Vec::new();
            if !uniform {
                parts.push(match (has(Role::Stop), has(Role::Platform)) {
                    (true, true) => "stop position and platform",
                    (true, false) => "stop position, no platform",
                    _ => "platform, no stop position",
                });
            }
            let roles: Vec<&str> = s.members.iter().map(|m| ds.str(ds.relation(r).members[m.0].role)).collect();
            if roles.iter().all(|r| r.ends_with("_entry_only")) {
                parts.push("boarding only");
            } else if roles.iter().all(|r| r.ends_with("_exit_only")) {
                parts.push("alighting only");
            }
            let mut status = Status::Info;
            for (set, text) in [(&out_of_order, "out of order"), (&off, "stop position off the route"), (&wrong, "wrong role")] {
                if s.members.iter().any(|m| set.contains(&m.1)) {
                    parts.push(text);
                    status = Status::Warning;
                }
            }
            let up = (g > 0).then(|| groups[g - 1].members[0].0);
            let down = (g + 1 < n).then(|| groups[g + 1].members.last().unwrap().0 + 1 - idx.len());
            let mv = |label: &str, icon, to: Option<usize>| Button {
                label: label.into(),
                icon,
                action: "relation.move_members".into(),
                params: json!({ "relation": rid, "indices": idx, "to": to.unwrap_or(0) }),
                enabled: to.is_some(),
                hint: String::new(),
                new_row: false,
                marks: Vec::new(),
                preview: false,
            };
            let mut buttons = vec![mv("Move up", "chevron-up", up), mv("Move down", "chevron-down", down)];
            buttons.push(remove_button(&rid, idx.clone(), "Remove from the route"));
            Item {
                icon: if g == 0 { "circle-play" } else if g + 1 == n { "circle-stop" } else { "map-pin" },
                badge: (g + 1).to_string(),
                text: s.name.clone().unwrap_or_else(|| "Unnamed stop".into()),
                detail: parts.join(" · "),
                status,
                prims: s.members.iter().map(|m| m.1).collect(),
                buttons,
            }
        })
        .collect();
    List { id: "pt.stops", title: "Stops".into(), count: n, items, opens: false }
}

pub fn stretches(ds: &DataSet, a: &Analysis) -> Vec<(Vec<usize>, bool)> {
    let key = |w: WayIdx| ds.name_or_ref(Prim::Way(w)).map(str::to_string);
    let mut out: Vec<(Vec<usize>, bool)> = Vec::new();
    for (k, &(_, w, _)) in a.ways.iter().enumerate() {
        let after_gap = a.gap_before.contains(&k);
        match out.last_mut() {
            Some((ks, _)) if !after_gap && key(a.ways[ks[0]].1) == key(w) => ks.push(k),
            _ => out.push((vec![k], after_gap)),
        }
    }
    out
}

pub fn way_list(ds: &DataSet, r: RelIdx, a: &Analysis) -> List {
    let rid = ds.osm_id(Prim::Relation(r)).to_string();
    let against: FxHashSet<WayIdx> = a.against_oneway.iter().copied().collect();
    let unusable: FxHashSet<WayIdx> = a.not_for_mode.iter().copied().collect();
    let mut items = Vec::new();
    let mut gap_no = 0;
    for (ks, after_gap) in stretches(ds, a) {
        let ways: Vec<WayIdx> = ks.iter().map(|&k| a.ways[k].1).collect();
        if after_gap {
            let prev = a.ways[ks[0] - 1].1;
            let ends: Vec<[f64; 2]> = a.breaks.get(gap_no).filter(|&&b| b > 0 && b < a.chain.len()).map(|&b| vec![ll(ds.coord(a.chain[b - 1])), ll(ds.coord(a.chain[b]))]).unwrap_or_default();
            let mut buttons = Vec::new();
            if !ends.is_empty() {
                buttons.push(Button { label: "Zoom to this gap".into(), icon: "scan-search", action: "view.fit".into(), params: json!({ "points": ends }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
            }
            buttons.push(Button {
                label: "Fill this gap (shortest path)".into(),
                icon: "wand-sparkles",
                action: "tool.pt_fill_gaps".into(),
                params: json!({ "gaps": [gap_no] }),
                enabled: !a.incomplete,
                hint: String::new(),
                new_row: false,
                marks: Vec::new(),
                preview: false,
            });
            items.push(Item {
                icon: "unlink",
                badge: String::new(),
                text: "Gap".into(),
                detail: "the next way doesn't start where this one ends".into(),
                status: Status::Error,
                prims: vec![Prim::Way(prev), Prim::Way(ways[0])],
                buttons,
            });
            gap_no += 1;
        }
        let first = Prim::Way(ways[0]);
        let text = match ds.name_or_ref(first) {
            Some(n) => n.to_string(),
            None => "Unnamed road".to_string(),
        };
        let (m, partial) = ways.iter().map(|&w| route::way_length(ds, w)).fold((0.0, false), |(m, p), (x, q)| (m + x, p || q));
        let len = mapache_core::measure::format_length(m);
        let len = if partial { ["≥ ", &len].concat() } else { len };
        let mut parts = vec![mapache_editor::trnf("{n} way, {len}", "{n} ways, {len}", ways.len(), &[("len", &len)])];
        let mut status = Status::Info;
        let bad = ways.iter().filter(|w| against.contains(w)).count();
        if bad > 0 {
            parts.push("against a one-way street".into());
            status = Status::Warning;
        }
        if ways.iter().any(|w| unusable.contains(w)) {
            parts.push("buses can't use it".into());
            status = Status::Warning;
        }
        items.push(Item {
            icon: "route",
            badge: String::new(),
            text,
            detail: parts.join(" · "),
            status,
            prims: ways.iter().map(|&w| Prim::Way(w)).collect(),
            buttons: vec![remove_button(&rid, ks.iter().map(|&k| a.ways[k].0).collect(), "Remove from the route")],
        });
    }
    List { id: "pt.ways", title: "Ways".into(), count: a.ways.len(), items, opens: false }
}

pub fn marks(ds: &DataSet, a: &Analysis, stops: &List) -> Vec<Mark> {
    let mut marks = Vec::new();
    let draw_gaps = a.breaks.len() <= 30;
    let pt = |n: NodeIdx| ll(ds.coord(n));
    let mut start = 0;
    for &b in a.breaks.iter().chain(std::iter::once(&a.chain.len())) {
        if b > start + 1 {
            marks.push(Mark::Path { points: a.chain[start..b].iter().map(|&n| pt(n)).collect() });
        }
        if draw_gaps && b < a.chain.len() && b > 0 {
            marks.push(Mark::Gap { from: pt(a.chain[b - 1]), to: pt(a.chain[b]) });
        }
        start = b;
    }
    for (g, s) in stop_groups(ds, a).iter().enumerate() {
        let status = stops.items.get(g).map_or(Status::Info, |i| i.status);
        marks.push(Mark::Spot { at: ll(s.at), label: (g + 1).to_string(), status });
    }
    marks
}
