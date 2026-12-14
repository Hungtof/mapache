use mapache_core::{Command, DataSet, LatLon, Member, NodeIdx, Prim, RelIdx, WayIdx};

use crate::route::{self, Analysis, Role};
use crate::routing::{self, Planner, Stretch};

#[derive(Clone, Copy, Debug)]
pub struct Gap {
    pub before: (usize, WayIdx, NodeIdx),
    pub after: (usize, WayIdx, NodeIdx),
    pub k: usize,
}

pub fn gaps(a: &Analysis) -> Vec<Gap> {
    a.gap_before
        .iter()
        .zip(&a.breaks)
        .map(|(&k, &b)| {
            let (pm, pw, _) = a.ways[k - 1];
            let (nm, nw, _) = a.ways[k];
            Gap { before: (pm, pw, a.chain[b - 1]), after: (nm, nw, a.chain[b]), k }
        })
        .collect()
}

fn mode(ds: &DataSet, r: RelIdx) -> String {
    ds.tag(Prim::Relation(r), "route").unwrap_or("bus").to_string()
}

fn inner(ds: &DataSet, w: WayIdx, n: NodeIdx) -> bool {
    let ns = &ds.way(w).nodes;
    !ds.way(w).is_closed() && ns.len() > 2 && ns[1..ns.len() - 1].contains(&n)
}

fn ends(ds: &DataSet, w: WayIdx) -> (NodeIdx, NodeIdx) {
    let ns = &ds.way(w).nodes;
    (ns[0], *ns.last().unwrap())
}

fn fill_one(p: &mut Planner, r: RelIdx, a: &Analysis, g: Gap) -> Result<(), String> {
    let mode = mode(p.ds(), r);
    let (bm, bw, exit) = g.before;
    let (am, aw, entry) = g.after;
    if inner(p.ds(), aw, exit) {
        let pieces = p.split_now(aw, exit)?;
        let following = a.ways.get(g.k + 1).map(|x| x.1);
        let touches = |n: NodeIdx| following.is_some_and(|f| p.ds().way(f).nodes.contains(&n));
        let keep = if touches(pieces[0].1[0]) && !touches(*pieces[1].1.last().unwrap()) { pieces[0].0 } else { pieces[1].0 };
        p.keep_piece(r, am, keep);
        return Ok(());
    }
    let (e0, e1) = ends(p.ds(), aw);
    if let Some(turn) = [entry, e0, e1].into_iter().find(|&n| inner(p.ds(), bw, n)) {
        let pieces = p.split_now(bw, turn)?;
        let keep = if pieces[0].1.contains(&exit) { pieces[1].0 } else { pieces[0].0 };
        p.keep_piece(r, bm, keep);
        return Ok(());
    }
    let other = if entry == e0 { e1 } else { e0 };
    let max = routing::reach(p.ds().coord(exit), p.ds().coord(entry));
    let path = routing::shortest(p.ds(), &mode, exit, &|n| n == entry, max)
        .or_else(|| routing::shortest(p.ds(), &mode, exit, &|n| n == other, max))
        .ok_or("no path over the downloaded streets")?;
    let mut ways = Vec::new();
    for s in &path {
        if s.way == bw || s.way == aw {
            continue;
        }
        ways.extend(p.take(s)?);
    }
    p.insert(r, Some(bm), &ways);
    Ok(())
}

pub fn fill_gaps(ds: &mut DataSet, r: RelIdx, which: Option<&[usize]>) -> Result<(Command, usize), String> {
    let a = route::analyze(ds, r);
    let all = gaps(&a);
    if all.is_empty() {
        return Err("The route has no gaps".into());
    }
    let chosen: Vec<Gap> = match which {
        Some(ix) => ix.iter().filter_map(|&i| all.get(i).copied()).collect(),
        None => all,
    };
    let mut p = Planner::new(ds, "Fill route gaps");
    let mut filled = 0;
    let mut last_err = String::new();
    for g in chosen {
        match fill_one(&mut p, r, &a, g) {
            Ok(()) => filled += 1,
            Err(e) => last_err = e,
        }
    }
    if filled == 0 {
        return Err(if last_err == "no path over the downloaded streets" {
            "No path over the downloaded streets. Download the area around the gap".into()
        } else {
            last_err
        });
    }
    let mut cmd = p.finish();
    cmd.name = mapache_editor::trn("Fill a route gap", "Fill {n} route gaps", filled);
    Ok((cmd, filled))
}

pub fn extend(ds: &mut DataSet, r: RelIdx, target: Prim, at: LatLon) -> Result<Command, String> {
    if !ds.is_live(target) {
        return Err("Click a way, a stop or a platform".into());
    }
    if ds.relation(r).members.iter().any(|m| m.prim == target) {
        return Err("Already in the route".into());
    }
    let old = ds.relation(r).members.clone();
    let mut cmd = extend_members(ds, r, target, at)?;
    let new = cmd.edits.iter().rev().find_map(|e| match e {
        mapache_core::Edit::Members { rel, members } if *rel == r => Some(members.clone()),
        _ => None,
    });
    if let Some(tags) = new.and_then(|new| named(ds, r, &old, &new)) {
        cmd.push(mapache_core::Edit::Tags { prim: Prim::Relation(r), tags });
    }
    Ok(cmd)
}

fn extend_members(ds: &mut DataSet, r: RelIdx, target: Prim, at: LatLon) -> Result<Command, String> {
    let a = route::analyze(ds, r);
    let mode = mode(ds, r);
    let starts: Vec<(NodeIdx, f64)> = match (a.chain.last(), a.stops.last().and_then(|s| route::place(ds, s.1))) {
        (Some(&end), _) => vec![(end, 0.0)],
        (None, Some(prev)) => near_nodes(ds, &mode, prev).into_iter().map(|(n, d)| (n, d * 3.0)).collect(),
        (None, None) => Vec::new(),
    };
    let max = |ds: &DataSet, to: LatLon| starts.first().map_or(0.0, |s| routing::reach(ds.coord(s.0), to) + 500.0);
    if let Some(role @ ("stop" | "platform")) = route::guess_role(ds, target) {
        let place = route::place(ds, target).ok_or("Click a way, a stop or a platform")?;
        let near = near_nodes(ds, &mode, place);
        let along = !a.chain.is_empty() && along_route(ds, &a.chain, place, &near);
        if along || starts.is_empty() || near.is_empty() {
            return Ok(add_stop(ds, r, &a, target, role));
        }
        let goals: rustc_hash::FxHashSet<NodeIdx> = near.iter().map(|x| x.0).collect();
        let Some(mut path) = routing::shortest_from(ds, &mode, &starts, &|n| goals.contains(&n), max(ds, place)) else {
            return Ok(add_stop(ds, r, &a, target, role));
        };
        go_closer(ds, &mode, &mut path, place);
        let members = &ds.relation(r).members;
        let first_way = a.ways.first().map_or(members.len(), |w| w.0);
        let last_way = a.ways.last().map(|w| w.0);
        let m = Member { prim: target, role: ds.intern(role) };
        let mut p = Planner::new(ds, if role == "stop" { "Add stop to route" } else { "Add platform to route" });
        let mut ways = Vec::new();
        for s in &path {
            if s.nodes.len() >= 2 {
                ways.extend(p.take(s)?);
            }
        }
        p.insert_member(r, first_way, m);
        p.insert(r, last_way, &ways);
        return Ok(p.finish());
    }
    let Prim::Way(w) = target else { return Err("Click a way, a stop or a platform".into()) };
    if !route::can_drive(ds, w, &mode, true) && !route::can_drive(ds, w, &mode, false) {
        return Err("The route's vehicles can't use this way".into());
    }
    if let Some(done) = detour(ds, r, &a, &mode, w, at) {
        return done;
    }
    let last = a.ways.last().map(|w| w.0);
    let mut p = Planner::new(ds, "Extend route");
    if starts.is_empty() {
        p.insert(r, None, &[w]);
        return Ok(p.finish());
    }
    let reach = max(p.ds(), at);
    let path = routing::shortest_from(p.ds(), &mode, &starts, &|n| p.ds().way(w).nodes.contains(&n), reach.max(20_000.0)).ok_or("No path to there over the downloaded streets")?;
    let reached = match path.last() {
        Some(s) => *s.nodes.last().unwrap(),
        None => starts.iter().map(|s| s.0).find(|n| p.ds().way(w).nodes.contains(n)).ok_or("No path to there over the downloaded streets")?,
    };
    let ns = p.ds().way(w).nodes.clone();
    let iy = ns.iter().position(|&n| n == reached).unwrap_or(0);
    let ic = (0..ns.len()).min_by(|&i, &j| route::dist_m(p.ds().coord(ns[i]), at).total_cmp(&route::dist_m(p.ds().coord(ns[j]), at))).unwrap_or(0);
    let forward = if ic == iy { iy + 1 < ns.len() } else { ic > iy };
    if !p.ds().way(w).is_closed() && !route::can_drive(p.ds(), w, &mode, forward) {
        return Err("The route's vehicles can't go along that street that way".into());
    }
    let nodes: Vec<NodeIdx> = if p.ds().way(w).is_closed() {
        ns.clone()
    } else if forward {
        ns[iy..].to_vec()
    } else {
        ns[..=iy].iter().rev().copied().collect()
    };
    let mut ways = Vec::new();
    for s in path.iter().chain(std::iter::once(&Stretch { way: w, nodes })) {
        if s.nodes.len() >= 2 {
            ways.extend(p.take(s)?);
        }
    }
    p.insert(r, last, &ways);
    Ok(p.finish())
}

fn detour(ds: &mut DataSet, r: RelIdx, a: &Analysis, mode: &str, w: WayIdx, at: LatLon) -> Option<Result<Command, String>> {
    if a.ways.is_empty() || !a.gaps.is_empty() || ds.way(w).is_closed() {
        return None;
    }
    let chain = &a.chain;
    let near = |n: NodeIdx| route::dist_m(ds.coord(n), at);
    let pc = (0..chain.len()).min_by(|&p, &q| near(chain[p]).total_cmp(&near(chain[q])))?;
    let stops: Vec<usize> = a.stops.iter().map(|s| route::position_along(ds, chain, s.1)).filter(|&p| p < chain.len()).collect();
    let last = chain.len() - 1;
    let next = match stops.iter().copied().filter(|&p| p > pc).min() {
        Some(p) => p,
        None if pc == last && stops.contains(&last) && !ahead(ds, chain, at) => last,
        None => return None,
    };
    let prev = stops.iter().copied().filter(|&p| p <= pc).max().unwrap_or(0);
    Some(detour_between(ds, r, a, mode, w, at, (prev, pc, next)))
}

fn ahead(ds: &DataSet, chain: &[NodeIdx], at: LatLon) -> bool {
    let end = ds.coord(*chain.last().unwrap()).project();
    let mut back = end;
    let mut m = 0.0;
    for w in chain.windows(2).rev() {
        m += route::dist_m(ds.coord(w[0]), ds.coord(w[1]));
        back = ds.coord(w[0]).project();
        if m >= 50.0 {
            break;
        }
    }
    let c = at.project();
    (c.x - end.x) * (end.x - back.x) + (c.y - end.y) * (end.y - back.y) > 0.0
}

fn detour_between(ds: &mut DataSet, r: RelIdx, a: &Analysis, mode: &str, w: WayIdx, at: LatLon, (prev, pc, next): (usize, usize, usize)) -> Result<Command, String> {
    let chain = &a.chain;
    let ok = vec![true; chain.len()];
    let ns = ds.way(w).nodes.clone();
    let seg = |k: usize| mapache_core::plane::segment_distance(at.project().xy(), ds.coord(ns[k]).project().xy(), ds.coord(ns[k + 1]).project().xy());
    let k = (0..ns.len().saturating_sub(1)).min_by(|&p, &q| seg(p).total_cmp(&seg(q))).ok_or("Click a street")?;
    let len = |ds: &DataSet, path: &[Stretch]| path.iter().map(|s| mapache_core::measure::path_length(ds, &s.nodes)).sum::<f64>();
    let from_click = |ds: &DataSet, idx: Vec<usize>| -> Vec<(usize, f64)> {
        let mut m = route::dist_m(ds.coord(ns[idx[0]]), at);
        idx.iter().enumerate().map(|(k, &x)| {
            if k > 0 {
                m += route::dist_m(ds.coord(ns[idx[k - 1]]), ds.coord(ns[x]));
            }
            (x, m)
        }).collect()
    };
    let on_route: rustc_hash::FxHashSet<NodeIdx> = chain.iter().copied().collect();
    let leave: rustc_hash::FxHashSet<NodeIdx> = (prev..=pc).filter(|&x| ok[x]).map(|x| chain[x]).collect();
    let mut best: Option<(f64, Vec<Stretch>, usize, Vec<NodeIdx>, Vec<Stretch>, usize)> = None;
    for forward in [true, false] {
        if !route::can_drive(ds, w, mode, forward) {
            continue;
        }
        let (before, after) = if forward { ((0..=k).rev().collect(), (k + 1..ns.len()).collect()) } else { ((k + 1..ns.len()).collect(), (0..=k).rev().collect()) };
        let (before, after) = (from_click(ds, before), from_click(ds, after));
        let ends: Vec<(NodeIdx, f64)> = before.iter().map(|&(x, m)| (ns[x], m)).collect();
        let Some(mut path_in) = routing::shortest_to(ds, mode, &ends, &|n| leave.contains(&n), &|n| on_route.contains(&n), 5_000.0) else { continue };
        while path_in.last().is_some_and(|s| s.way == w) {
            path_in.pop();
        }
        let (left, e_in) = match (path_in.first(), path_in.last()) {
            (Some(f), Some(l)) => (f.nodes[0], *l.nodes.last().unwrap()),
            _ => match before.iter().map(|&(x, _)| ns[x]).find(|n| leave.contains(n)) {
                Some(n) => (n, n),
                None => continue,
            },
        };
        let Some(i) = (prev..=pc).find(|&x| ok[x] && chain[x] == left) else { continue };
        let Some(&(ie, in_m)) = before.iter().find(|&&(x, _)| ns[x] == e_in) else { continue };
        let lo = pc.max(i + 1);
        if lo > next {
            continue;
        }
        let exits: Vec<(NodeIdx, f64)> = after.iter().map(|&(x, m)| (ns[x], m)).collect();
        let back_to: rustc_hash::FxHashSet<NodeIdx> = (lo..=next).filter(|&x| ok[x]).map(|x| chain[x]).collect();
        let Some(mut path_out) = routing::shortest_avoiding(ds, mode, &exits, &|n| back_to.contains(&n), &|n| on_route.contains(&n), 5_000.0) else { continue };
        while path_out.first().is_some_and(|s| s.way == w) {
            path_out.remove(0);
        }
        let (x_node, back) = match (path_out.first(), path_out.last()) {
            (Some(f), Some(l)) => (f.nodes[0], *l.nodes.last().unwrap()),
            _ => match exits.iter().map(|e| e.0).find(|n| back_to.contains(n)) {
                Some(n) => (n, n),
                None => continue,
            },
        };
        let Some(j) = (lo..=next).find(|&x| ok[x] && chain[x] == back) else { continue };
        let Some(&(ix, out_m)) = after.iter().find(|&&(x, _)| ns[x] == x_node) else { continue };
        let along: Vec<NodeIdx> = if forward { ns[ie..=ix].to_vec() } else { ns[ix..=ie].iter().rev().copied().collect() };
        let cost = len(ds, &path_in) + in_m + out_m + len(ds, &path_out);
        if best.as_ref().is_none_or(|b| cost < b.0) {
            best = Some((cost, path_in, i, along, path_out, j));
        }
    }
    let (_, path_in, i, along, path_out, j) = best.ok_or("No path through that street and back to the route before the next stop")?;
    let mut p = Planner::new(ds, "Reroute between stops");
    let mut ways = Vec::new();
    for s in path_in.iter().chain(std::iter::once(&Stretch { way: w, nodes: along })).chain(path_out.iter()) {
        if s.nodes.len() >= 2 {
            ways.extend(p.take(s)?);
        }
    }
    let (ci, cj) = (chain[i], chain[j]);
    let mut drop: rustc_hash::FxHashSet<WayIdx> = rustc_hash::FxHashSet::default();
    let (mut after, mut before): (Option<WayIdx>, Option<WayIdx>) = (None, None);
    for (k, &(_, wk, _)) in a.ways.iter().enumerate() {
        let (s, e) = a.spans[k];
        if e <= i || s >= j {
            if e == i {
                after = Some(wk);
            }
            if s == j && before.is_none() {
                before = Some(wk);
            }
            continue;
        }
        if s >= i && e <= j {
            drop.insert(wk);
            continue;
        }
        if p.ds().way(wk).is_closed() {
            if s < i && i < e {
                after = Some(wk);
            }
            if s < j && j < e && before.is_none() {
                before = Some(wk);
            }
            continue;
        }
        let cuts: Vec<NodeIdx> = [(i, ci), (j, cj)].into_iter().filter(|&(x, _)| s < x && x < e).map(|x| x.1).collect();
        for (pw, pn) in p.split_at(wk, &cuts)? {
            let pos = |n: NodeIdx| (s..=e).find(|&x| chain[x] == n);
            let (Some(pa), Some(pb)) = (pos(pn[0]), pos(*pn.last().unwrap())) else { continue };
            let (lo, hi) = (pa.min(pb), pa.max(pb));
            if lo >= i && hi <= j {
                drop.insert(pw);
            } else if hi == i {
                after = Some(pw);
            } else if lo == j && before.is_none() {
                before = Some(pw);
            }
        }
    }
    p.retain(r, |m| !matches!(m.prim, Prim::Way(x) if drop.contains(&x)));
    match (after, before) {
        (Some(x), _) => p.insert_by(r, x, true, &ways),
        (None, Some(x)) => p.insert_by(r, x, false, &ways),
        (None, None) => return Err("Couldn't find where the route goes on".into()),
    }
    Ok(p.finish())
}

pub fn near_nodes(ds: &DataSet, mode: &str, at: LatLon) -> Vec<(NodeIdx, f64)> {
    for radius in [60.0, 250.0] {
        let b = mapache_core::geodesy::Flat::bbox_around(at, radius);
        let mut v: Vec<(NodeIdx, f64)> = Vec::new();
        for w in ds.ways_in(&b) {
            if !route::can_drive(ds, w, mode, true) && !route::can_drive(ds, w, mode, false) {
                continue;
            }
            v.extend(ds.way(w).nodes.iter().map(|&n| (n, route::dist_m(ds.coord(n), at))).filter(|x| x.1 <= radius));
        }
        v.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
        v.dedup_by_key(|x| x.0);
        if let Some(&(_, nearest)) = v.first() {
            v.retain(|x| x.1 <= nearest + 20.0);
            return v;
        }
    }
    Vec::new()
}

fn along_route(ds: &DataSet, chain: &[NodeIdx], at: LatLon, near: &[(NodeIdx, f64)]) -> bool {
    let Some((i, dc)) = route::nearest_node(ds, chain, 0, at) else {
        return false;
    };
    let dn = near.first().map_or(f64::INFINITY, |x| x.1);
    if i + 1 < chain.len() {
        dc <= dn + 5.0
    } else {
        dc <= dn + 0.5
    }
}

fn go_closer(ds: &DataSet, mode: &str, path: &mut Vec<Stretch>, at: LatLon) {
    let Some(mut cur) = path.last().and_then(|s| s.nodes.last().copied()) else { return };
    let dist = |n: NodeIdx| route::dist_m(ds.coord(n), at);
    let mut d = dist(cur);
    loop {
        let mut best: Option<(WayIdx, NodeIdx, f64)> = None;
        for w in ds.parent_ways(cur) {
            if !ds.is_live(Prim::Way(w)) {
                continue;
            }
            let ns = &ds.way(w).nodes;
            for i in (0..ns.len()).filter(|&i| ns[i] == cur) {
                for (j, fwd) in [(i + 1, true), (i.wrapping_sub(1), false)] {
                    let Some(&m) = ns.get(j) else { continue };
                    let dm = dist(m);
                    if m != cur && dm < best.map_or(d - 0.01, |b| b.2) && route::can_drive(ds, w, mode, fwd) {
                        best = Some((w, m, dm));
                    }
                }
            }
        }
        let Some((w, m, dm)) = best else { return };
        match path.last_mut() {
            Some(s) if s.way == w && s.nodes.last() == Some(&cur) && !ds.way(w).is_closed() => s.nodes.push(m),
            _ => path.push(Stretch { way: w, nodes: vec![cur, m] }),
        }
        cur = m;
        d = dm;
    }
}

fn end_names(ds: &DataSet, members: &[Member]) -> (Option<String>, Option<String>) {
    let mut names: Vec<&str> = Vec::new();
    for m in members {
        if !ds.is_live(m.prim) || !matches!(route::role_of(ds.str(m.role), m.prim), Role::Stop | Role::Platform) {
            continue;
        }
        if let Some(n) = ds.tag(m.prim, "name").filter(|n| !n.trim().is_empty())
            && names.last() != Some(&n)
        {
            names.push(n);
        }
    }
    let from = names.first().map(|s| s.to_string());
    let to = (names.len() > 1).then(|| names.last().unwrap().to_string());
    (from, to)
}

const ARROWS: [&str; 5] = [" → ", " -> ", " => ", " ⇒ ", " ↔ "];

fn renamed(name: &str, from: &str, to: &str, new_from: &str, new_to: &str) -> Option<String> {
    ARROWS.iter().find_map(|arrow| Some(format!("{}{new_from}{arrow}{new_to}", name.strip_suffix(&format!("{from}{arrow}{to}"))?)))
}

pub fn named(ds: &mut DataSet, r: RelIdx, old: &[Member], new: &[Member]) -> Option<mapache_core::Tags> {
    let rp = Prim::Relation(r);
    let (old_from, old_to) = end_names(ds, old);
    let (new_from, new_to) = end_names(ds, new);
    let tag = |k: &str| ds.tag(rp, k).map(str::to_string).filter(|v| !v.is_empty());
    let (from, to, name) = (tag("from"), tag("to"), tag("name"));
    let follow = |cur: &Option<String>, old: &Option<String>, new: &Option<String>| if cur.is_none() || cur == old { new.clone() } else { cur.clone() };
    let from2 = follow(&from, &old_from, &new_from);
    let to2 = follow(&to, &old_to, &new_to);
    let follows = || renamed(name.as_deref()?, from.as_deref()?, to.as_deref()?, from2.as_deref()?, to2.as_deref()?);
    let name2 = follows().or_else(|| name.clone());
    if (&from2, &to2, &name2) == (&from, &to, &name) {
        return None;
    }
    Some(ds.tags_with(rp, [("from", from2.as_deref()), ("to", to2.as_deref()), ("name", name2.as_deref())]))
}

fn add_stop(ds: &mut DataSet, r: RelIdx, a: &Analysis, p: Prim, role: &str) -> Command {
    let members = ds.relation(r).members.clone();
    let first_way = a.ways.first().map(|w| w.0);
    let pos = |q: Prim| route::position_along(ds, &a.chain, q);
    let mine = pos(p);
    let before = if a.chain.is_empty() {
        None
    } else {
        a.stops.iter().find(|s| pos(s.1) > mine || pos(s.1) == mine && role == "stop" && s.2 == Role::Platform).map(|s| s.0)
    };
    let at = before.or(first_way).unwrap_or(members.len());
    let m = Member { prim: p, role: ds.intern(role) };
    let mut planner = Planner::new(ds, if role == "stop" { "Add stop to route" } else { "Add platform to route" });
    planner.insert_member(r, at, m);
    planner.finish()
}

pub fn reverse(ds: &mut DataSet, r: RelIdx) -> Result<Command, String> {
    let (members, tags) = reversed(ds, r)?;
    let mut cmd = Command::new("Reverse route");
    cmd.push(mapache_core::Edit::Members { rel: r, members });
    let t = ds.make_tags(tags.iter());
    cmd.push(mapache_core::Edit::Tags { prim: Prim::Relation(r), tags: t });
    Ok(cmd)
}

pub fn reversed(ds: &mut DataSet, r: RelIdx) -> Result<(Vec<Member>, Vec<(String, String)>), String> {
    let a = route::analyze(ds, r);
    if a.ways.is_empty() && a.stops.is_empty() {
        return Err("The route has no stops or ways".into());
    }
    let members = ds.relation(r).members.clone();
    let groups = crate::panel::stop_groups(ds, &a);
    let mut out: Vec<Member> = Vec::with_capacity(members.len());
    for g in groups.iter().rev() {
        for &(i, _, _) in &g.members {
            let role = ds.str(members[i].role).to_string();
            let swapped = if role.ends_with("_entry_only") {
                role.replace("_entry_only", "_exit_only")
            } else if role.ends_with("_exit_only") {
                role.replace("_exit_only", "_entry_only")
            } else {
                role
            };
            out.push(Member { prim: members[i].prim, role: ds.intern(&swapped) });
        }
    }
    let in_groups: rustc_hash::FxHashSet<usize> = groups.iter().flat_map(|g| g.members.iter().map(|m| m.0)).collect();
    out.extend(a.ways.iter().rev().map(|w| members[w.0]));
    let ways: rustc_hash::FxHashSet<usize> = a.ways.iter().map(|w| w.0).collect();
    out.extend(members.iter().enumerate().filter(|(i, _)| !in_groups.contains(i) && !ways.contains(i)).map(|(_, m)| *m));
    let rp = Prim::Relation(r);
    let (from, to) = (ds.tag(rp, "from").map(str::to_string), ds.tag(rp, "to").map(str::to_string));
    let mut tags: Vec<(String, String)> = ds.tag_vec(rp);
    for (k, v) in tags.iter_mut() {
        match k.as_str() {
            "from" => *v = to.clone().unwrap_or_default(),
            "to" => *v = from.clone().unwrap_or_default(),
            "name" => *v = swap_name(v, from.as_deref(), to.as_deref()),
            _ => {}
        }
    }
    tags.retain(|(_, v)| !v.is_empty());
    Ok((out, tags))
}

pub fn swap_name(name: &str, from: Option<&str>, to: Option<&str>) -> String {
    if let (Some(f), Some(t)) = (from, to)
        && let Some(i) = name.find(f)
        && let Some(j) = name[i + f.len()..].find(t).map(|j| j + i + f.len())
    {
        return format!("{}{}{}{}{}", &name[..i], t, &name[i + f.len()..j], f, &name[j + t.len()..]);
    }
    for arrow in ARROWS {
        let Some(at) = name.find(arrow) else { continue };
        let (left, right) = (&name[..at], &name[at + arrow.len()..]);
        let end = right.find([')', ']']).unwrap_or(right.len());
        let (dest, tail) = (&right[..end], &right[end..]);
        let start = match left.rfind(['(', ':', '[']) {
            Some(i) => {
                let after = &left[i + 1..];
                i + 1 + (after.len() - after.trim_start().len())
            }
            None => {
                let words = dest.split_whitespace().count().max(1);
                let mut idx = left.len();
                for _ in 0..words {
                    idx = left[..idx].trim_end().rfind(' ').map(|i| i + 1).unwrap_or(0);
                }
                idx
            }
        };
        let (head, origin) = (&left[..start], &left[start..]);
        return format!("{head}{dest}{arrow}{origin}{tail}");
    }
    name.to_string()
}
