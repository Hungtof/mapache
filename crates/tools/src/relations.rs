use mapache_core::multipolygon::{ends_pair_up, join, ring_inside, rings_only};
use mapache_core::{Command, DataSet, Edit, Member, NodeIdx, Prim, RelIdx, Sym, WayIdx};
use serde_json::Value;

use mapache_core::route_roles::{walk, walk_on, Open, RoleWay, Walk};
use crate::{Category, Output, Tool, ToolInfo};

const KEEP_ON_WAY: &[&str] = mapache_core::edit::EDIT_NOTE_KEYS;

pub(crate) fn nested_roles(ds: &DataSet, ways: &[WayIdx]) -> Vec<(WayIdx, bool)> {
    let (rings, _) = join(ds, ways);
    let depth: Vec<usize> = rings.iter().map(|r| rings.iter().filter(|o| !std::ptr::eq(*o, r) && ring_inside(ds, r, o)).count()).collect();
    ways.iter()
        .map(|&w| {
            let nodes = &ds.way(w).nodes;
            let ring = rings.iter().position(|r| nodes.windows(2).all(|s| r.windows(2).any(|t| (t[0] == s[0] && t[1] == s[1]) || (t[0] == s[1] && t[1] == s[0]))));
            (w, ring.is_some_and(|i| depth[i] % 2 == 1))
        })
        .collect()
}

pub struct CreateMultipolygon;

impl Tool for CreateMultipolygon {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "create_multipolygon",
            icon: "square-square",
            name: "Create multipolygon",
            description: "An area with holes or several parts from the selected ways. Rings inside others become inner, and the area's tags move to the relation",
            category: Category::Relations,
            shortcut: Some("Shift+M"),
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let ways: Vec<WayIdx> = sel.iter().filter_map(|p| p.way()).collect();
        if ways.is_empty() || ways.len() != sel.len() {
            return Err("Select the ways that outline the area (outer and inner rings)".into());
        }
        if !ends_pair_up(ds, &ways) {
            return Err("The selected ways don't form closed rings".into());
        }
        if let Some(any) = rings_only(ds, &ways) {
            return if any { Ok(()) } else { Err("No closed ring in the selection".into()) };
        }
        let (rings, unclosed) = join(ds, &ways);
        if !unclosed.is_empty() {
            return Err("The selected ways don't form closed rings".into());
        }
        if rings.is_empty() {
            return Err("No closed ring in the selection".into());
        }
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        self.check(ds, sel)?;
        let ways: Vec<WayIdx> = sel.iter().filter_map(|p| p.way()).collect();
        let (outer, inner) = (ds.intern("outer"), ds.intern("inner"));
        let members: Vec<Member> = nested_roles(ds, &ways).into_iter().map(|(w, is_inner)| Member { prim: Prim::Way(w), role: if is_inner { inner } else { outer } }).collect();
        let outer_ways: Vec<WayIdx> = members.iter().filter(|m| m.role == outer).filter_map(|m| if let Prim::Way(w) = m.prim { Some(w) } else { None }).collect();
        let first = outer_ways.first().map(|&w| way_tags(ds, w).0).unwrap_or_default();
        let shared = !first.is_empty() && outer_ways.iter().all(|&w| way_tags(ds, w).0 == first);
        let mut cmd = Command::new("Create multipolygon");
        let r = cmd.add_relation(ds, members);
        let mut tags: Vec<(String, String)> = vec![("type".into(), "multipolygon".into())];
        if shared {
            tags.extend(first.clone());
            for &w in &outer_ways {
                let t = ds.make_tags(way_tags(ds, w).1.iter());
                cmd.push(Edit::Tags { prim: Prim::Way(w), tags: t });
            }
        }
        let t = ds.make_tags(tags.iter());
        cmd.push(Edit::Tags { prim: Prim::Relation(r), tags: t });
        Ok(Output { command: cmd, select: Some(vec![Prim::Relation(r)]) })
    }
}

pub struct UpdateMultipolygon;

impl UpdateMultipolygon {
    fn plan(ds: &DataSet, sel: &[Prim]) -> Result<(mapache_core::RelIdx, Vec<WayIdx>, Vec<WayIdx>), String> {
        let rels: Vec<mapache_core::RelIdx> = sel.iter().filter_map(|p| p.relation()).collect();
        let [r] = rels[..] else { return Err("Select one multipolygon, and the ways to add to it".into()) };
        if !mapache_core::multipolygon::is_multipolygon(ds, r) {
            return Err("The relation isn't a multipolygon".into());
        }
        if sel.iter().any(|p| matches!(p, Prim::Node(_))) {
            return Err("Select one multipolygon, and the ways to add to it".into());
        }
        let current: Vec<WayIdx> = ds.relation(r).members.iter().filter_map(|m| if let Prim::Way(w) = m.prim { ds.is_live(m.prim).then_some(w) } else { None }).collect();
        let members: rustc_hash::FxHashSet<WayIdx> = current.iter().copied().collect();
        let added: Vec<WayIdx> = sel.iter().filter_map(|p| p.way()).filter(|w| !members.contains(w)).collect();
        let mut all = current.clone();
        all.extend(&added);
        let open = || Err(if added.is_empty() { "Its ways don't all close into rings" } else { "The ways don't close into rings with the multipolygon's" }.into());
        if !ends_pair_up(ds, &all) {
            return open();
        }
        let any = match rings_only(ds, &all) {
            Some(any) => any,
            None => {
                let (rings, unclosed) = join(ds, &all);
                if !unclosed.is_empty() {
                    return open();
                }
                !rings.is_empty()
            }
        };
        if !any {
            return Err("No closed ring in the multipolygon".into());
        }
        Ok((r, current, added))
    }
}

impl Tool for UpdateMultipolygon {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "update_multipolygon",
            icon: "square-plus",
            name: "Update multipolygon",
            description: "Add the selected ways to the selected multipolygon and give every ring its role by nesting (outer, inner); with only the multipolygon, fix its roles",
            category: Category::Relations,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let (r, current, added) = Self::plan(ds, sel)?;
        if added.is_empty() {
            let roles = nested_roles(ds, &current);
            let off = ds.relation(r).members.iter().filter_map(|m| if let Prim::Way(w) = m.prim { Some((w, ds.str(m.role))) } else { None }).any(|(w, role)| {
                let inner = roles.iter().any(|&(x, i)| x == w && i);
                role != if inner { "inner" } else { "outer" }
            });
            if !off {
                return Err("Its roles already fit; select ways to add to it".into());
            }
        }
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        self.check(ds, sel)?;
        let (r, current, added) = Self::plan(ds, sel)?;
        let mut all = current;
        all.extend(&added);
        let roles = nested_roles(ds, &all);
        let (outer, inner) = (ds.intern("outer"), ds.intern("inner"));
        let role_of = |w: WayIdx| if roles.iter().any(|&(x, i)| x == w && i) { inner } else { outer };
        let mut members: Vec<Member> = ds
            .relation(r)
            .members
            .iter()
            .map(|m| match m.prim {
                Prim::Way(w) if ds.is_live(m.prim) => Member { prim: m.prim, role: role_of(w) },
                _ => *m,
            })
            .collect();
        members.extend(added.iter().map(|&w| Member { prim: Prim::Way(w), role: role_of(w) }));
        let mut cmd = Command::new(if added.is_empty() { "Fix multipolygon roles".to_string() } else { mapache_core::text::trn("Add {n} way to the multipolygon", "Add {n} ways to the multipolygon", added.len()) });
        cmd.push(Edit::Members { rel: r, members });
        let area: Vec<(String, String)> = ds.tag_pairs(Prim::Relation(r)).filter(|(k, _)| *k != "type").map(|(k, v)| (k.to_string(), v.to_string())).collect();
        for &w in &added {
            let (own, keep) = way_tags(ds, w);
            if !own.is_empty() && own.iter().all(|t| area.contains(t)) {
                let t = ds.make_tags(keep.iter());
                cmd.push(Edit::Tags { prim: Prim::Way(w), tags: t });
            }
        }
        Ok(Output { command: cmd, select: Some(vec![Prim::Relation(r)]) })
    }
}

fn way_tags(ds: &DataSet, w: WayIdx) -> (Vec<(String, String)>, Vec<(String, String)>) {
    ds.tag_vec(Prim::Way(w)).into_iter().partition(|(k, _)| !KEEP_ON_WAY.contains(&k.as_str()))
}

pub struct SortMembers;

pub(crate) use mapache_core::route_roles::stop_or_platform;

impl SortMembers {
    pub fn sorted(ds: &DataSet, r: mapache_core::RelIdx, from: usize) -> Vec<Member> {
        let all = &ds.relation(r).members;
        let from = from.min(all.len());
        let area = mapache_core::multipolygon::is_multipolygon(ds, r);
        let sides = if area { Vec::new() } else { mapache_core::route_roles::side_members(ds, all) };
        let mut places = if area { Vec::new() } else { mapache_core::route_roles::place_members(ds, all) };
        places.retain(|&i| !stop_or_platform(ds.str(all[i].role)));
        let split = |r: std::ops::Range<usize>| -> (Vec<Member>, Vec<Member>) {
            let at = |v: &[usize]| -> Vec<Member> { v.iter().filter(|i| r.contains(i)).map(|&i| all[i]).collect() };
            let main = r.clone().filter(|i| sides.binary_search(i).is_err() && places.binary_search(i).is_err()).map(|i| all[i]).collect();
            (main, [at(&sides), at(&places)].concat())
        };
        let (mut above, _) = split(0..from);
        above.retain(|m| area || !stop_or_platform(ds.str(m.role)));
        let (below, beside) = split(from..all.len());
        let above = &above[..];
        let ring = above.iter().rev().find_map(|m| piece(ds, m, area)).and_then(|p| p.ring);
        let up = match role_end(ds, above, area) {
            RoleEnd::Tail(tip, open) => Above { tip, by_roles: true, open, pending: None, ring },
            end => Above { tip: plain_tip(ds, above, area), by_roles: false, open: None, pending: if let RoleEnd::Pending(o) = end { Some(o) } else { None }, ring },
        };
        let mut out: Vec<Member> = all[..from].to_vec();
        let points = crate::route_points::ordered(ds, r);
        let stop = |m: &&Member| stop_or_platform(ds.str(m.role)) && !(points && matches!(m.prim, Prim::Node(_)));
        out.extend(below.iter().filter(stop));
        let members: Vec<Member> = below.iter().filter(|m| !stop(m)).copied().collect();
        out.extend(members.iter().filter(|m| matches!(m.prim, Prim::Node(_))));
        let chained = |m: &Member| matches!(m.prim, Prim::Way(_)) || (!area && matches!(m.prim, Prim::Relation(_)));
        let ways: Vec<Member> = members.iter().filter(|m| chained(m)).copied().collect();
        let groups: Vec<Vec<Member>> = if area {
            let (inner, outer): (Vec<Member>, Vec<Member>) = ways.into_iter().partition(|m| ds.str(m.role) == "inner");
            vec![outer, inner]
        } else {
            vec![ways]
        };
        let chain_at = out.len();
        let mut as_listed = true;
        for g in groups {
            let chain = chain_members(ds, g.clone(), &up, area);
            as_listed &= chain == g;
            out.extend(chain);
        }
        let chain_at = chain_at..out.len();
        out.extend(beside);
        out.extend(members.iter().filter(|m| !chained(m) && matches!(m.prim, Prim::Relation(_))).copied());
        if points {
            let above: Vec<Member> = above.iter().filter(|m| chained(m)).copied().collect();
            let along_ways = says_which_way(ds, &[&above, &out[chain_at.clone()]].concat());
            let turned = if along_ways && !as_listed && above.is_empty() { turned_round(ds, &out[chain_at.clone()]) } else { None };
            let turned = turned.map(|chain| {
                let mut out = out.clone();
                out[chain_at].copy_from_slice(&chain);
                out
            });
            let moved = crate::route_points::sort(ds, &mut out, from, along_ways);
            if let Some(mut turned) = turned
                && crate::route_points::sort(ds, &mut turned, from, along_ways) < moved
            {
                return turned;
            }
        }
        out
    }

    fn relation(sel: &[Prim]) -> Result<mapache_core::RelIdx, String> {
        match sel {
            [Prim::Relation(r)] => Ok(*r),
            _ => Err("Select one relation".into()),
        }
    }
}

struct Piece<'a> {
    m: Member,
    a: NodeIdx,
    b: NodeIdx,
    ring: Option<&'a [NodeIdx]>,
    dir: Option<i8>,
}

impl Piece<'_> {
    fn touches(&self, n: NodeIdx) -> bool {
        self.a == n || self.b == n || self.ring.is_some_and(|r| r.contains(&n))
    }

    fn start(&self) -> NodeIdx {
        if self.dir == Some(-1) { self.b } else { self.a }
    }

    fn end(&self) -> NodeIdx {
        if self.dir == Some(-1) { self.a } else { self.b }
    }

    fn enters(&self, n: NodeIdx) -> bool {
        match self.dir {
            Some(_) => self.start() == n,
            None => self.touches(n),
        }
    }
}

fn piece<'a>(ds: &'a DataSet, m: &Member, area: bool) -> Option<Piece<'a>> {
    let w = match m.prim {
        Prim::Way(w) => w,
        Prim::Relation(r) if !area && ds.is_live(m.prim) => {
            let s = mapache_core::continuity::route_span(ds, r)?;
            return Some(Piece { m: *m, a: s.start, b: s.end, ring: None, dir: None });
        }
        _ => return None,
    };
    let n = &ds.way(w).nodes;
    if !ds.is_live(m.prim) || n.len() < 2 {
        return None;
    }
    let (a, b) = (n[0], n[n.len() - 1]);
    let dir = match ds.str(m.role) {
        "forward" if a != b && !area => Some(1),
        "backward" if a != b && !area => Some(-1),
        _ => None,
    };
    Some(Piece { m: *m, a, b, ring: (a == b && !area).then_some(&n[..]), dir })
}

fn exit(rest: &[Piece], p: &Piece, at: NodeIdx) -> NodeIdx {
    match p.ring {
        Some(r) => rest.iter().find_map(|o| r.iter().copied().find(|&x| x != at && o.enters(x))).unwrap_or(at),
        None if p.a == at => p.b,
        None => p.a,
    }
}

fn says_which_way(ds: &DataSet, chain: &[Member]) -> bool {
    let pieces: Vec<Piece> = chain.iter().filter_map(|m| piece(ds, m, false)).collect();
    let ends_in_ring = [pieces.first(), pieces.last()].into_iter().flatten().any(|p| p.ring.is_some());
    !ends_in_ring && (pieces.iter().any(|p| p.dir.is_some()) || pieces.windows(2).any(|w| w[1].touches(w[0].a) != w[1].touches(w[0].b)))
}

fn turned_round(ds: &DataSet, chain: &[Member]) -> Option<Vec<Member>> {
    if !chain.iter().all(|m| piece(ds, m, false).is_some_and(|p| p.dir.is_none())) {
        return None;
    }
    let turned: Vec<Member> = chain.iter().rev().copied().collect();
    (chain_members(ds, turned.clone(), &Above::default(), false) == turned).then_some(turned)
}

enum RoleEnd {
    None,
    Tail(Vec<NodeIdx>, Option<Open>),
    Pending(Open),
}

fn role_end(ds: &DataSet, members: &[Member], area: bool) -> RoleEnd {
    let pieces: Vec<Piece> = members.iter().filter_map(|m| piece(ds, m, area)).collect();
    let Some((read, end)) = read_runs(&pieces) else { return RoleEnd::None };
    if end < pieces.len() {
        return match read.open.filter(|o| o.back_from.is_none()) {
            Some(open) if end_of(&pieces[end..], open.on).is_some() => RoleEnd::Pending(open),
            _ => RoleEnd::None,
        };
    }
    let mut tips = read.tips;
    for &n in read.passed.iter().rev() {
        if !tips.contains(&n) {
            tips.push(n);
        }
    }
    RoleEnd::Tail(tips, read.open)
}

fn read_runs(pieces: &[Piece]) -> Option<(Walk, usize)> {
    let mut last: Option<(Walk, usize)> = None;
    let mut k = 0;
    while k < pieces.len() {
        if pieces[k].dir.is_none() {
            k += 1;
            continue;
        }
        let end = k + pieces[k..].iter().take_while(|p| p.dir.is_some()).count();
        let next: Vec<NodeIdx> = pieces.get(end).map(|p| vec![p.a, p.b]).unwrap_or_default();
        let run = role_ways(&pieces[k..end]);
        let left = last.and_then(|(read, e)| {
            let l = read.left?;
            let at = l.at()?;
            (e < k && end_of(&pieces[e..k], at)? == at).then_some(l)
        });
        let read = match &left {
            Some(l) => walk_on(&run, l, &next),
            None => walk(&run, &run_from(pieces, k), &next),
        };
        last = Some((read, end));
        k = end;
    }
    last
}

fn end_of(ways: &[Piece], at: NodeIdx) -> Option<NodeIdx> {
    ways.iter().try_fold(at, |t, p| match p.ring {
        None if p.a == t => Some(p.b),
        None if p.b == t => Some(p.a),
        _ => None,
    })
}

fn role_ways(pieces: &[Piece]) -> Vec<RoleWay> {
    pieces.iter().map(|p| RoleWay { start: p.start(), end: p.end() }).collect()
}

fn run_from(pieces: &[Piece], k: usize) -> Vec<NodeIdx> {
    let first = &pieces[k];
    match k.checked_sub(1).map(|k| &pieces[k]) {
        Some(Piece { ring: Some(r), .. }) => r.to_vec(),
        Some(p) => [p.a, p.b].into_iter().filter(|&x| x == first.start() || x == first.end()).collect(),
        None => Vec::new(),
    }
}

fn chain_tip(ds: &DataSet, members: &[Member], area: bool) -> Vec<NodeIdx> {
    match role_end(ds, members, area) {
        RoleEnd::Tail(tips, _) => tips,
        _ => plain_tip(ds, members, area),
    }
}

fn plain_tip(ds: &DataSet, members: &[Member], area: bool) -> Vec<NodeIdx> {
    let mut ways = members.iter().rev().filter_map(|m| piece(ds, m, area));
    let Some(last) = ways.next() else { return Vec::new() };
    let before = ways.next();
    if let Some(p) = before.as_ref().filter(|p| p.m.prim == last.m.prim && last.ring.is_none()) {
        return match ways.next() {
            Some(c) if c.touches(p.a) && !c.touches(p.b) => vec![p.a],
            Some(c) if c.touches(p.b) && !c.touches(p.a) => vec![p.b],
            _ => vec![p.a, p.b],
        };
    }
    if let Some(r) = last.ring {
        let out: Vec<NodeIdx> = r.iter().copied().filter(|&x| !before.as_ref().is_some_and(|p| p.touches(x))).collect();
        return if out.is_empty() { r.to_vec() } else { out };
    }
    match before {
        Some(p) if p.touches(last.a) => vec![last.b],
        Some(p) if p.touches(last.b) => vec![last.a],
        _ => vec![last.a, last.b],
    }
}

#[derive(Default)]
struct Above<'a> {
    tip: Vec<NodeIdx>,
    by_roles: bool,
    open: Option<Open>,
    pending: Option<Open>,
    ring: Option<&'a [NodeIdx]>,
}

fn chain_members<'a>(ds: &'a DataSet, ways: Vec<Member>, above: &Above<'a>, area: bool) -> Vec<Member> {
    let mut rest: Vec<Piece> = ways.iter().filter_map(|m| piece(ds, m, area)).collect();
    let usable: Vec<Member> = rest.iter().map(|p| p.m).collect();
    let mut out = Vec::with_capacity(ways.len());
    let mut go_on = None;
    let mut home: Option<Vec<NodeIdx>> = None;
    let mut wait: Option<(Vec<NodeIdx>, usize)> = None;
    let mut last_ring: Option<&[NodeIdx]> = None;
    let mut passed: Vec<NodeIdx> = Vec::new();
    let mut pending = above.pending.clone();
    let enters = |rest: &[Piece], n: NodeIdx| rest.iter().position(|o| o.enters(n)).map(|i| (i, n));
    let first_on = |rest: &[Piece]| match above.by_roles {
        true => above.tip.iter().find_map(|&n| enters(rest, n)),
        false => rest.iter().position(|o| above.tip.iter().any(|&n| o.enters(n))).map(|i| (i, *above.tip.iter().find(|&&n| rest[i].enters(n)).expect("enters at one"))),
    };
    let resume = above.open.clone().or_else(|| pending.take_if(|o| above.tip.first() == Some(&o.on)));
    if let Some(o) = &resume {
        go_on = Some(o.on);
        match o.back_from {
            Some(b) => {
                if let Some(path) = back_path(&rest, b, &o.home) {
                    place(&mut rest, &mut out, &path, false);
                }
            }
            None => home = Some(o.home.clone()),
        }
        passed.clone_from(&o.passed);
    } else if let Some((i, at)) = first_on(&rest) {
        let first = rest.remove(i);
        go_on = Some(exit(&rest, &first, at));
        if first.dir.is_some() {
            home = Some(above.ring.map_or_else(|| vec![at], <[NodeIdx]>::to_vec));
            passed = vec![at, first.end()];
        }
        last_ring = first.ring;
        out.push(first.m);
    }
    while !rest.is_empty() || go_on.is_some() {
        let mut tip = match go_on.take() {
            Some(t) => t,
            None => {
                let free_end = |p: &Piece| {
                    let touched = |n| rest.iter().any(|o| o.m.prim != p.m.prim && o.touches(n));
                    p.ring.is_none() && (!touched(p.a) || !touched(p.b))
                };
                let start = rest.iter().position(free_end).unwrap_or(0);
                let first = rest.remove(start);
                let touched = |n| rest.iter().any(|o| o.touches(n));
                let next_listed = || rest[start..].iter().chain(&rest[..start]).find(|o| o.enters(first.a) || o.enters(first.b));
                let tip = match first.ring {
                    Some(_) => exit(&rest, &first, first.a),
                    _ if first.dir.is_some() => first.end(),
                    None if touched(first.a) && !touched(first.b) => first.a,
                    None if touched(first.a) && next_listed().is_some_and(|o| !o.enters(first.b)) => first.a,
                    None => first.b,
                };
                if first.dir.is_some() {
                    home = Some(vec![first.start()]);
                    passed = vec![first.start(), first.end()];
                }
                last_ring = first.ring;
                out.push(first.m);
                tip
            }
        };
        if home.is_none()
            && let Some(o) = pending.take_if(|o| o.on == tip)
        {
            home = Some(o.home);
            passed = o.passed;
        }
        let pick = |rest: &[Piece], tip: NodeIdx, homes: &[&Vec<NodeIdx>]| rest.iter().position(|o| o.enters(tip) && !(o.dir.is_some() && homes.iter().any(|h| h.contains(&o.end()))));
        loop {
            if let Some(h) = home.clone()
                && let Some(path) = back_path(&rest, tip, &h)
            {
                let other = rest.iter().enumerate().any(|(i, o)| !path.contains(&i) && o.enters(tip));
                let later = wait.is_none() && h.len() == 1 && rest.iter().enumerate().any(|(i, o)| !path.contains(&i) && o.touches(h[0]));
                if !other {
                    let end = rest[*path.last().expect("a way back")].end();
                    let inner: Vec<NodeIdx> = path[..path.len() - 1].iter().map(|&i| rest[i].end()).collect();
                    let left: Vec<&Piece> = rest.iter().enumerate().filter(|(i, _)| !path.contains(i)).map(|(_, o)| o).collect();
                    if (left.is_empty() || left.iter().any(|o| o.touches(end))) && !left.iter().any(|o| inner.iter().any(|&x| o.touches(x))) {
                        home = None;
                        tip = place(&mut rest, &mut out, &path, false);
                        continue;
                    }
                } else if !later {
                    home = None;
                    place(&mut rest, &mut out, &path, true);
                    continue;
                } else {
                    home = None;
                    wait = Some((h, out.len()));
                }
            }
            let waiting: Vec<&Vec<NodeIdx>> = wait.iter().map(|(h, _)| h).collect();
            let homes: Vec<&Vec<NodeIdx>> = home.iter().chain(waiting.iter().copied()).collect();
            let mut i = pick(&rest, tip, &homes);
            if let Some(h) = home.clone()
                && !i.is_some_and(|i| rest[i].dir.is_some())
            {
                let mut stop = vec![tip];
                if let Some(r) = i.and_then(|i| rest[i].ring) {
                    stop.extend_from_slice(r);
                }
                lane_back(&mut rest, &mut out, &h, &stop);
                home = None;
                i = pick(&rest, tip, &waiting);
                if i.is_none()
                    && let Some(&n) = passed.iter().rev().find(|&&n| n != tip && rest.iter().any(|o| o.enters(n)))
                {
                    tip = n;
                    i = pick(&rest, tip, &waiting);
                }
            }
            if i.is_none()
                && let Some((h, at)) = wait.clone()
            {
                wait = None;
                match back_path(&rest, tip, &h) {
                    Some(path) => tip = place(&mut rest, &mut out, &path, false),
                    None => {
                        let mut lane = Vec::new();
                        lane_back(&mut rest, &mut lane, &h, &[]);
                        out.splice(at..at, lane);
                    }
                }
                i = pick(&rest, tip, &[]);
            }
            let Some(i) = i else { break };
            let next = rest.remove(i);
            if next.dir.is_some() && home.is_none() {
                home = Some(match last_ring {
                    Some(r) => r.to_vec(),
                    None => vec![tip],
                });
                passed = vec![tip];
            }
            tip = exit(&rest, &next, tip);
            passed.push(tip);
            last_ring = next.ring;
            out.push(next.m);
        }
    }
    out.extend(ways.into_iter().filter(|m| !usable.contains(m)));
    out
}

fn lane_back(rest: &mut Vec<Piece>, out: &mut Vec<Member>, home: &[NodeIdx], stop: &[NodeIdx]) {
    let mut to: Option<NodeIdx> = None;
    while !to.is_some_and(|t| stop.contains(&t))
        && let Some(i) = rest.iter().position(|o| o.dir.is_some() && to.map_or(home.contains(&o.end()), |t| o.end() == t))
    {
        let p = rest.remove(i);
        to = Some(p.start());
        out.push(p.m);
    }
}

fn back_path(rest: &[Piece], from: NodeIdx, home: &[NodeIdx]) -> Option<Vec<usize>> {
    if !rest.iter().any(|o| o.dir.is_some() && home.contains(&o.end())) {
        return None;
    }
    let mut by_start: rustc_hash::FxHashMap<NodeIdx, Vec<usize>> = Default::default();
    for (i, o) in rest.iter().enumerate().filter(|(_, o)| o.dir.is_some()) {
        by_start.entry(o.start()).or_default().push(i);
    }
    let mut came: rustc_hash::FxHashMap<NodeIdx, (NodeIdx, usize)> = Default::default();
    let mut queue = std::collections::VecDeque::from([from]);
    while let Some(at) = queue.pop_front() {
        for &i in by_start.get(&at).into_iter().flatten() {
            let end = rest[i].end();
            if home.contains(&end) {
                let mut path = vec![i];
                let mut n = at;
                while n != from {
                    let (before, k) = came[&n];
                    path.push(k);
                    n = before;
                }
                path.reverse();
                return Some(path);
            }
            if end != from && !came.contains_key(&end) {
                came.insert(end, (at, i));
                queue.push_back(end);
            }
        }
    }
    None
}

fn place(rest: &mut Vec<Piece>, out: &mut Vec<Member>, path: &[usize], from_home: bool) -> NodeIdx {
    let pieces: Vec<(Member, NodeIdx)> = path.iter().map(|&i| (rest[i].m, rest[i].end())).collect();
    let mut gone: Vec<usize> = path.to_vec();
    gone.sort_unstable_by(|a, b| b.cmp(a));
    for i in gone {
        rest.remove(i);
    }
    let end = pieces.last().expect("a way back").1;
    if from_home {
        out.extend(pieces.iter().rev().map(|p| p.0));
    } else {
        out.extend(pieces.iter().map(|p| p.0));
    }
    end
}

impl Tool for SortMembers {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "sort_members",
            icon: "arrow-down-wide-narrow",
            name: "Sort members",
            description: "Order the selected relation's members with points first, then the ways chained end to end (a multipolygon's outer rings before its inner ones), then a route's alternatives, excursions, approaches and connections as they were, then relations",
            category: Category::Relations,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let r = Self::relation(sel)?;
        if ds.relation(r).members.len() < 2 {
            return Err("The relation has fewer than two members".into());
        }
        if Self::sorted(ds, r, 0) == ds.relation(r).members {
            return Err("Its members are already in order".into());
        }
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let r = Self::relation(sel)?;
        let from = if params.get("from").is_some() { crate::u64_param(params, "from")? as usize } else { 0 };
        if from >= ds.relation(r).members.len().max(1) {
            return Err("The relation has no member there (they count from 0)".into());
        }
        let members = Self::sorted(ds, r, from);
        if members == ds.relation(r).members {
            return Err("Its members are already in order".into());
        }
        let mut cmd = Command::new("Sort relation members");
        cmd.push(Edit::Members { rel: r, members });
        Ok(Output { command: cmd, select: Some(vec![Prim::Relation(r)]) })
    }
}

pub fn ways_in_order(ds: &DataSet, r: RelIdx) -> bool {
    matches!(ds.tag(Prim::Relation(r), "type"), Some("route" | "superroute" | "waterway" | "multilinestring"))
}

pub fn connect_at(ds: &DataSet, r: RelIdx, new: &[Prim]) -> (Option<usize>, Vec<Prim>) {
    let given = (None, new.to_vec());
    if !ways_in_order(ds, r) || new.is_empty() {
        return given;
    }
    let members: Vec<Member> = new.iter().map(|&prim| Member { prim, role: Sym::EMPTY }).collect();
    if !members.iter().all(|m| piece(ds, m, false).is_some_and(|p| p.ring.is_none())) {
        return given;
    }
    let chained = chain_members(ds, members, &Above::default(), false);
    let ps: Vec<Piece> = chained.iter().filter_map(|m| piece(ds, m, false)).collect();
    let (first, mut last) = match ps.get(1) {
        Some(next) if next.touches(ps[0].b) => (ps[0].a, ps[0].b),
        Some(next) if next.touches(ps[0].a) => (ps[0].b, ps[0].a),
        Some(_) => return given,
        None => (ps[0].a, ps[0].b),
    };
    for p in &ps[1..] {
        last = match last {
            x if x == p.a => p.b,
            x if x == p.b => p.a,
            _ => return given,
        };
    }
    let order: Vec<Prim> = chained.iter().map(|m| m.prim).collect();
    let all = &ds.relation(r).members;
    let ways: Vec<(usize, Piece)> = all.iter().enumerate().filter_map(|(i, m)| piece(ds, m, false).map(|p| (i, p))).collect();
    let Some(&(last_i, _)) = ways.last() else { return (None, order) };
    let mut fits: Vec<(usize, bool)> = Vec::new();
    let tip = chain_tip(ds, all, false);
    let tip: &[NodeIdx] = if tip.len() == 1 || ways.len() == 1 { &tip } else { &[] };
    if tip.contains(&first) {
        fits.push((last_i + 1, false));
    } else if tip.contains(&last) {
        fits.push((last_i + 1, true));
    }
    if ways.len() >= 2 {
        let head = chain_tip(ds, &[ways[1].1.m, ways[0].1.m], false);
        let head: &[NodeIdx] = if head.len() == 1 { &head } else { &[] };
        if head.contains(&last) {
            fits.push((ways[0].0, false));
        } else if head.contains(&first) {
            fits.push((ways[0].0, true));
        }
    }
    let joined = |p: &Piece, q: &Piece| q.touches(p.a) || q.touches(p.b) || p.touches(q.a) || p.touches(q.b);
    for k in 1..ways.len() {
        let ((i, prev), (_, next)) = (&ways[k - 1], &ways[k]);
        if joined(prev, next) {
            continue;
        }
        if prev.touches(first) && next.touches(last) {
            fits.push((i + 1, false));
        } else if prev.touches(last) && next.touches(first) {
            fits.push((i + 1, true));
        }
    }
    match fits[..] {
        [(at, back)] => (Some(at), if back { order.into_iter().rev().collect() } else { order }),
        _ => (None, order),
    }
}

pub struct CreateRelation;

impl Tool for CreateRelation {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "create_relation",
            icon: "network",
            name: "Create relation",
            description: "A new relation with the selection as members (then pick its type, e.g. a route)",
            category: Category::Relations,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if sel.iter().any(|&p| ds.is_live(p)) {
            Ok(())
        } else {
            Err("Select the members first".into())
        }
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        self.check(ds, sel)?;
        let mut cmd = Command::new("Create relation");
        let members = sel.iter().filter(|&&p| ds.is_live(p)).map(|&prim| Member { prim, role: Sym::EMPTY }).collect();
        let r = cmd.add_relation(ds, members);
        Ok(Output { command: cmd, select: Some(vec![Prim::Relation(r)]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{w, B};

    #[test]
    fn update_multipolygon_adds_rings_and_fixes_roles() {
        let mut b = B::new();
        let sq = |b: &mut B, lo: f64, hi: f64, tags: &[(&str, &str)]| {
            let c: Vec<_> = [(lo, lo), (lo, hi), (hi, hi), (hi, lo)].iter().map(|&(a, c)| b.point(a, c)).collect();
            b.way(&[c[0], c[1], c[2], c[3], c[0]], tags)
        };
        let outer = sq(&mut b, 0.0, 1.0, &[]);
        let hole = sq(&mut b, 0.4, 0.6, &[("landuse", "forest")]);
        let island = sq(&mut b, 0.45, 0.55, &[("natural", "water")]);
        let r = b.rel(&[(w(outer), "inner")], &[("type", "multipolygon"), ("landuse", "forest")]);
        let mut ds = b.done();
        let only = [Prim::Relation(r)];
        UpdateMultipolygon.check(&ds, &only).unwrap();
        let out = UpdateMultipolygon.run(&mut ds, &only, &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.str(ds.relation(r).members[0].role), "outer");
        assert!(UpdateMultipolygon.check(&ds, &only).unwrap_err().contains("already fit"));
        let sel = [Prim::Relation(r), w(hole), w(island)];
        let out = UpdateMultipolygon.run(&mut ds, &sel, &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        let roles: Vec<&str> = ds.relation(r).members.iter().map(|m| ds.str(m.role)).collect();
        assert_eq!(roles, ["outer", "inner", "outer"]);
        assert_eq!(ds.tag(w(hole), "landuse"), None, "the hole gave up the multipolygon's tags");
        assert_eq!(ds.tag(w(island), "natural"), Some("water"));
    }

    #[test]
    fn members_sort_into_chains() {
        let mut b = B::new();
        let n: Vec<_> = (0..5).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let post = b.point(0.001, 0.0);
        let w1 = b.way(&[n[0], n[1]], &[]);
        let w2 = b.way(&[n[1], n[2]], &[]);
        let w3 = b.way(&[n[3], n[2]], &[]);
        let w4 = b.way(&[n[3], n[4]], &[]);
        let r = b.rel(&[(w(w3), ""), (w(w1), ""), (w(w4), ""), (Prim::Node(post), "guidepost"), (w(w2), "")], &[("type", "route"), ("route", "hiking")]);
        let mut ds = b.done();
        let out = SortMembers.run(&mut ds, &[Prim::Relation(r)], &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        let order: Vec<Prim> = ds.relation(r).members.iter().map(|m| m.prim).collect();
        assert_eq!(order[0], Prim::Node(post), "points first");
        let ways = &order[1..];
        let fwd = [w(w1), w(w2), w(w3), w(w4)];
        let back = [w(w4), w(w3), w(w2), w(w1)];
        assert!(ways == fwd || ways == back, "{ways:?}");
        assert!(SortMembers.check(&ds, &[Prim::Relation(r)]).unwrap_err().contains("already"));
    }

    #[test]
    fn new_ways_go_where_they_join_the_route() {
        let mut b = B::new();
        let n: Vec<_> = (0..8).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let away = [b.point(0.01, 0.0), b.point(0.01, 0.001)];
        let post = b.point(0.001, 0.0);
        let way = |b: &mut B, i: usize, j: usize| w(b.way(&[n[i], n[j]], &[]));
        let [w12, w23, w45] = [(1, 2), (2, 3), (4, 5)].map(|(i, j)| way(&mut b, i, j));
        let gap = way(&mut b, 4, 3);
        let [after, after2] = [way(&mut b, 6, 5), way(&mut b, 6, 7)];
        let before = way(&mut b, 0, 1);
        let nowhere = w(b.way(&away, &[]));
        let with_gap = b.rel(&[(Prim::Node(post), "stop"), (w12, ""), (w23, ""), (w45, "")], &[("type", "route"), ("route", "bus")]);
        let route = b.rel(&[(Prim::Node(post), "stop"), (w12, ""), (w23, ""), (gap, ""), (w45, "")], &[("type", "route"), ("route", "bus")]);
        let area = b.rel(&[(w12, "outer")], &[("type", "multipolygon")]);
        let ds = b.done();
        assert_eq!(connect_at(&ds, with_gap, &[gap]), (Some(3), vec![gap]), "closes the gap");
        assert_eq!(connect_at(&ds, with_gap, &[after]).0, None);
        assert_eq!(connect_at(&ds, route, &[after2, after]), (Some(5), vec![after, after2]), "after the last way, chained from it");
        assert_eq!(connect_at(&ds, route, &[before]), (Some(1), vec![before]), "before the first way, after the stop");
        assert_eq!(connect_at(&ds, route, &[nowhere]), (None, vec![nowhere]));
        assert_eq!(connect_at(&ds, route, &[before, after]).0, None);
        assert_eq!(connect_at(&ds, area, &[w23]), (None, vec![w23]));
    }

    #[test]
    fn members_sort_through_a_roundabout() {
        let mut b = B::new();
        let [s, p, q, c, t] = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.0015), (0.0, 0.002), (0.0, 0.003)].map(|(lat, lon)| b.point(lat, lon));
        let k = b.point(-0.001, 0.0015);
        let into = w(b.way(&[s, p], &[]));
        let ring = w(b.way(&[k, p, q, c, k], &[("highway", "primary"), ("junction", "roundabout")]));
        let out = w(b.way(&[c, t], &[]));
        let r = b.rel(&[(out, ""), (into, ""), (ring, "")], &[("type", "route"), ("route", "hiking")]);
        let r2 = b.rel(&[(into, ""), (ring, ""), (out, "")], &[("type", "route"), ("route", "hiking")]);
        let mut ds = b.done();
        let run = SortMembers.run(&mut ds, &[Prim::Relation(r)], &Value::Null).unwrap();
        ds.apply_all(run.command.edits);
        let order: Vec<Prim> = ds.relation(r).members.iter().map(|m| m.prim).collect();
        assert!(order == [into, ring, out] || order == [out, ring, into], "{order:?}");
        assert!(SortMembers.check(&ds, &[Prim::Relation(r2)]).unwrap_err().contains("already"));
        assert!(SortMembers.run(&mut ds, &[Prim::Relation(r2)], &serde_json::json!({ "from": 2 })).err().is_some_and(|e| e.contains("already")));
    }

    #[test]
    fn a_superroutes_routes_sort_by_their_ends() {
        let mut b = B::new();
        let p: Vec<NodeIdx> = (0..6).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let route = |b: &mut B, ways: &[(usize, usize)]| {
            let ws: Vec<(Prim, &str)> = ways.iter().map(|&(x, y)| (w(b.way(&[p[x], p[y]], &[])), "")).collect();
            Prim::Relation(b.rel(&ws, &[("type", "route"), ("route", "hiking")]))
        };
        let a = route(&mut b, &[(0, 1), (1, 2)]);
        let bb = route(&mut b, &[(4, 3), (3, 2)]);
        let c = route(&mut b, &[(4, 5)]);
        let site = Prim::Relation(b.rel(&[(c, "")], &[("type", "site")]));
        let sup = [("type", "superroute"), ("route", "hiking")];
        let r = b.rel(&[(c, ""), (site, ""), (a, ""), (bb, "")], &sup);
        let r2 = b.rel(&[(a, ""), (c, ""), (bb, "")], &sup);
        let mut ds = b.done();
        let run = SortMembers.run(&mut ds, &[Prim::Relation(r)], &Value::Null).unwrap();
        ds.apply_all(run.command.edits);
        let order: Vec<Prim> = ds.relation(r).members.iter().map(|m| m.prim).collect();
        assert!(order == [a, bb, c, site] || order == [c, bb, a, site], "{order:?}");
        let run = SortMembers.run(&mut ds, &[Prim::Relation(r2)], &serde_json::json!({ "from": 1 })).unwrap();
        ds.apply_all(run.command.edits);
        assert_eq!(ds.relation(r2).members.iter().map(|m| m.prim).collect::<Vec<_>>(), [a, bb, c]);
    }

    #[test]
    fn a_routes_side_pieces_sort_after_its_main_line() {
        let mut b = B::new();
        let p: Vec<NodeIdx> = (0..8).map(|i| b.point(f64::from(i / 4) * 0.001, f64::from(i % 4) * 0.001)).collect();
        let wy = |b: &mut B, nodes: &[usize]| w(b.way(&nodes.iter().map(|&i| p[i]).collect::<Vec<_>>(), &[]));
        let [m1, m2, m3] = [[0, 1], [1, 2], [2, 3]].map(|n| wy(&mut b, &n));
        let alt = wy(&mut b, &[1, 5, 6, 2]);
        let approach = wy(&mut b, &[4, 0]);
        let tags = [("type", "route"), ("route", "hiking")];
        let sorted = [(m1, ""), (m2, ""), (m3, "main"), (approach, "approach"), (alt, "alternative")];
        let r = b.rel(&sorted, &tags);
        let mixed = b.rel(&[(approach, "approach"), (m1, ""), (alt, "alternative"), (m2, ""), (m3, "main")], &tags);
        let from = b.rel(&[(m1, ""), (alt, "alternative"), (m3, "main"), (approach, "approach"), (m2, "")], &tags);
        let ds = b.done();
        let order = |r, from| SortMembers::sorted(&ds, r, from).iter().map(|m| m.prim).collect::<Vec<_>>();
        assert!(SortMembers.check(&ds, &[Prim::Relation(r)]).unwrap_err().contains("already"));
        assert_eq!(order(mixed, 0), [m1, m2, m3, approach, alt]);
        assert_eq!(order(from, 2), [m1, alt, m2, m3, approach]);
    }

    #[test]
    fn places_by_a_route_sort_after_it_and_say_nothing_of_its_line() {
        let mut b = B::new();
        let p: Vec<NodeIdx> = (0..8).map(|i| b.point(f64::from(i / 4) * 0.001, f64::from(i % 4) * 0.001)).collect();
        let wy = |b: &mut B, nodes: &[usize]| w(b.way(&nodes.iter().map(|&i| p[i]).collect::<Vec<_>>(), &[]));
        let [m1, m2, m3] = [[0, 1], [1, 2], [2, 3]].map(|n| wy(&mut b, &n));
        let parking = wy(&mut b, &[1, 5, 6, 1]);
        let platform = wy(&mut b, &[3, 7]);
        let alt = wy(&mut b, &[1, 4, 2]);
        let tags = [("type", "route"), ("route", "hiking")];
        let mixed = b.rel(&[(parking, "parking"), (m1, ""), (alt, "alternative"), (m3, ""), (platform, "platform"), (m2, "")], &tags);
        let from = b.rel(&[(platform, "platform"), (m1, ""), (m3, ""), (m2, "")], &tags);
        let ds = b.done();
        let order = |r, from| SortMembers::sorted(&ds, r, from).iter().map(|m| m.prim).collect::<Vec<_>>();
        assert_eq!(order(mixed, 0), [platform, m1, m2, m3, alt, parking]);
        assert_eq!(order(from, 1), [platform, m1, m2, m3]);
    }

    #[test]
    fn members_sort_keeps_split_sections() {
        let mut b = B::new();
        let [s0, n, r1, r2, r3, r4, sn, e] = [(0.004, 0.0), (0.003, 0.0), (0.002, 0.0), (0.002, 0.0005), (0.001, 0.0), (0.0015, -0.0005), (0.0, 0.0), (-0.001, 0.0)].map(|(lat, lon)| b.point(lat, lon));
        let a = w(b.way(&[s0, n], &[]));
        let down = w(b.way(&[n, r1], &[]));
        let up = w(b.way(&[r2, n], &[]));
        let ring = w(b.way(&[r1, r2, r3, r4, r1], &[("junction", "roundabout")]));
        let to_s = w(b.way(&[r3, sn], &[]));
        let from_s = w(b.way(&[sn, r4], &[]));
        let on = w(b.way(&[sn, e], &[]));
        let mapped = [(a, ""), (down, "forward"), (up, "forward"), (ring, ""), (to_s, "forward"), (from_s, "forward"), (on, "")];
        let shuffled = [mapped[6], mapped[2], mapped[5], mapped[0], mapped[3], mapped[4], mapped[1]];
        let r = b.rel(&shuffled, &[("type", "route"), ("route", "hiking")]);
        let r2 = b.rel(&mapped, &[("type", "route"), ("route", "hiking")]);
        let mut ds = b.done();
        let run = SortMembers.run(&mut ds, &[Prim::Relation(r)], &Value::Null).unwrap();
        ds.apply_all(run.command.edits);
        let order: Vec<Prim> = ds.relation(r).members.iter().map(|m| m.prim).collect();
        let reversed = [on, from_s, to_s, ring, up, down, a];
        assert!(order == mapped.map(|(p, _)| p) || order == reversed, "{order:?}");
        assert!(SortMembers.check(&ds, &[Prim::Relation(r2)]).unwrap_err().contains("already"));
        let mut b = B::new();
        let [p0, p1, p2, p3, p4] = [(0.0, 0.0), (0.0, 0.001), (0.0, 0.002), (0.0005, 0.0015), (0.0, 0.003)].map(|(lat, lon)| b.point(lat, lon));
        let a = w(b.way(&[p0, p1], &[]));
        let out = w(b.way(&[p2, p1], &[]));
        let back = w(b.way(&[p1, p3, p2], &[]));
        let on = w(b.way(&[p2, p4], &[]));
        let r = b.rel(&[(on, ""), (back, "backward"), (a, ""), (out, "backward")], &[("type", "route"), ("route", "bicycle")]);
        let ds = b.done();
        let order: Vec<Prim> = SortMembers::sorted(&ds, r, 0).iter().map(|m| m.prim).collect();
        assert!(order == [a, out, back, on] || order == [on, back, out, a], "{order:?}");
    }

    #[test]
    fn members_sort_splits_in_order_already_as_they_are() {
        let mut b = B::new();
        let p: Vec<NodeIdx> = (0..10).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let wy = |b: &mut B, nodes: &[usize]| w(b.way(&nodes.iter().map(|&i| p[i]).collect::<Vec<_>>(), &[]));
        let a = wy(&mut b, &[0, 1]);
        let down = wy(&mut b, &[1, 2]);
        let up = wy(&mut b, &[3, 1]);
        let ring = wy(&mut b, &[2, 3, 4, 5, 2]);
        let to_s = wy(&mut b, &[4, 6]);
        let from_s = wy(&mut b, &[6, 5]);
        let on = wy(&mut b, &[7, 6]);
        let issue = b.rel(&[(a, ""), (down, "forward"), (up, "forward"), (ring, ""), (to_s, "forward"), (from_s, "forward"), (on, "")], &[("type", "route")]);
        let w0 = wy(&mut b, &[0, 1]);
        let f = wy(&mut b, &[1, 2]);
        let w2 = wy(&mut b, &[2, 3]);
        let f_back = wy(&mut b, &[2, 8, 1]);
        let out_and_back = b.rel(&[(w0, ""), (f, "forward"), (w2, ""), (w2, ""), (f_back, "forward"), (w0, "")], &[("type", "route")]);
        let o1 = wy(&mut b, &[1, 2]);
        let b1 = wy(&mut b, &[2, 8, 1]);
        let o2 = wy(&mut b, &[2, 3]);
        let b2 = wy(&mut b, &[3, 9, 2]);
        let on3 = wy(&mut b, &[3, 4]);
        let two = b.rel(&[(a, ""), (o1, "forward"), (b1, "forward"), (o2, "forward"), (b2, "forward"), (on3, "")], &[("type", "route")]);
        let c = wy(&mut b, &[4, 6]);
        let on2 = wy(&mut b, &[2, 4]);
        let late = b.rel(&[(a, ""), (o1, "forward"), (b1, "forward"), (c, ""), (on2, "")], &[("type", "route")]);
        let ds = b.done();
        for r in [issue, out_and_back, two] {
            let members = &ds.relation(r).members;
            for from in 0..members.len() {
                assert_eq!(&SortMembers::sorted(&ds, r, from), members, "relation {r:?}, sorted from {from}");
            }
        }
        let order: Vec<Prim> = SortMembers::sorted(&ds, late, 3).iter().map(|m| m.prim).collect();
        assert_eq!(order, [a, o1, b1, on2, c]);
    }

    #[test]
    fn a_loop_keeps_the_way_round_it_is_listed() {
        let mut b = B::new();
        let [p, q, s, t] = [(0.0, 0.0), (0.0, 0.002), (0.002, 0.002), (0.002, 0.0)].map(|(lat, lon)| b.point(lat, lon));
        let e = [b.way(&[p, q], &[]), b.way(&[q, s], &[]), b.way(&[s, t], &[]), b.way(&[t, p], &[])].map(w);
        let route = |list: &[Prim]| list.iter().map(|&x| (x, "")).collect::<Vec<_>>();
        let tags = [("type", "route"), ("route", "fitness_trail")];
        let clockwise = b.rel(&route(&[e[0], e[3], e[2], e[1]]), &tags);
        let anticlockwise = b.rel(&route(&[e[0], e[1], e[2], e[3]]), &tags);
        let st: Vec<Prim> = [(0.001, 0.002), (0.002, 0.001), (0.001, 0.0)].iter().map(|&(lat, lon)| Prim::Node(b.point(lat, lon))).collect();
        let mut m: Vec<(Prim, &str)> = st.iter().map(|&x| (x, "station")).collect();
        m.extend(route(&[e[0], e[3], e[2], e[1]]));
        let stations = b.rel(&m, &tags);
        let ds = b.done();
        let order = |r| SortMembers::sorted(&ds, r, 0).iter().map(|m| m.prim).collect::<Vec<Prim>>();
        assert_eq!(order(clockwise), [e[0], e[3], e[2], e[1]]);
        assert_eq!(order(anticlockwise), [e[0], e[1], e[2], e[3]]);
        assert_eq!(order(stations)[..3], [st[2], st[1], st[0]]);
    }

    #[test]
    fn a_loop_with_roles_goes_the_way_they_say() {
        let mut b = B::new();
        let [p, q, s, t] = [(0.0, 0.0), (0.0, 0.002), (0.002, 0.002), (0.002, 0.0)].map(|(lat, lon)| b.point(lat, lon));
        let e = [b.way(&[p, q], &[]), b.way(&[q, s], &[]), b.way(&[s, t], &[]), b.way(&[t, p], &[])].map(w);
        let r = b.rel(&[(e[0], ""), (e[3], "forward"), (e[2], "forward"), (e[1], "forward")], &[("type", "route"), ("route", "bicycle")]);
        let ds = b.done();
        assert_eq!(SortMembers::sorted(&ds, r, 0).iter().map(|m| m.prim).collect::<Vec<_>>(), e);
    }

    #[test]
    fn members_sort_from_one_on() {
        let mut b = B::new();
        let [s, x, a, bb, c, d] = [(0.0, -0.002), (0.0, 0.0), (0.001, 0.001), (0.001, 0.002), (-0.001, 0.001), (-0.001, 0.002)].map(|(lat, lon)| b.point(lat, lon));
        let e0 = w(b.way(&[s, x], &[]));
        let e1 = w(b.way(&[x, a], &[]));
        let e2 = w(b.way(&[a, bb], &[]));
        let e3 = w(b.way(&[bb, x], &[]));
        let e4 = w(b.way(&[x, c], &[]));
        let e5 = w(b.way(&[c, d], &[]));
        let e6 = w(b.way(&[d, x], &[]));
        let order = |ds: &DataSet, r| ds.relation(r).members.iter().map(|m| m.prim).collect::<Vec<Prim>>();
        let sort = |ds: &mut DataSet, r, from: usize| {
            let out = SortMembers.run(ds, &[Prim::Relation(r)], &serde_json::json!({ "from": from }))?;
            ds.apply_all(out.command.edits);
            Ok::<(), String>(())
        };
        let route = |list: &[Prim]| list.iter().map(|&p| (p, "")).collect::<Vec<_>>();
        let r1 = b.rel(&route(&[e0, e1, e4, e5, e6, e2, e3]), &[("type", "route"), ("route", "hiking")]);
        let r2 = b.rel(&route(&[e3, e2, e6, e0, e1, e4, e5]), &[("type", "route"), ("route", "hiking")]);
        let mut ds = b.done();
        sort(&mut ds, r1, 2).unwrap();
        assert_eq!(order(&ds, r1), [e0, e1, e2, e3, e4, e5, e6]);
        sort(&mut ds, r2, 2).unwrap();
        assert_eq!(order(&ds, r2), [e3, e2, e1, e6, e5, e4, e0]);
        assert!(sort(&mut ds, r2, 2).unwrap_err().contains("already"));
        assert!(sort(&mut ds, r2, 7).is_err(), "past the last member");
    }

    #[test]
    fn route_stops_and_platforms_stay_in_front() {
        let mut b = B::new();
        let n: Vec<_> = (0..4).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let p: Vec<_> = (0..4).map(|i| b.point(0.0002, i as f64 * 0.001)).collect();
        let w1 = b.way(&[n[0], n[1]], &[("highway", "residential")]);
        let w2 = b.way(&[n[1], n[2]], &[("highway", "residential")]);
        let w3 = b.way(&[n[2], n[3]], &[("highway", "residential")]);
        let plat1 = b.way(&[n[1], p[1]], &[("public_transport", "platform")]);
        let plat2 = b.way(&[n[2], p[2]], &[("public_transport", "platform")]);
        let stop = Prim::Node(n[0]);
        let r = b.rel(
            &[(stop, "stop"), (w(plat1), "platform"), (w(w2), ""), (Prim::Node(n[3]), "stop_exit_only"), (w(plat2), "platform_exit_only"), (w(w1), ""), (w(w3), "")],
            &[("type", "route"), ("route", "bus")],
        );
        let mut ds = b.done();
        let out = SortMembers.run(&mut ds, &[Prim::Relation(r)], &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        let order: Vec<Prim> = ds.relation(r).members.iter().map(|m| m.prim).collect();
        assert_eq!(order[..4], [stop, w(plat1), Prim::Node(n[3]), w(plat2)], "stops and platforms first, in their order");
        let ways = &order[4..];
        assert!(ways == [w(w1), w(w2), w(w3)] || ways == [w(w3), w(w2), w(w1)], "{ways:?}");
    }

    #[test]
    fn multipolygon_roles_and_tags() {
        let mut b = B::new();
        let o: Vec<_> = [(0.0, 0.0), (0.0, 1.0), (1.0, 1.0), (1.0, 0.0)].iter().map(|&(a, c)| b.point(a, c)).collect();
        let i: Vec<_> = [(0.4, 0.4), (0.4, 0.6), (0.6, 0.6), (0.6, 0.4)].iter().map(|&(a, c)| b.point(a, c)).collect();
        let outer = b.way(&[o[0], o[1], o[2], o[3], o[0]], &[("landuse", "forest"), ("source", "survey")]);
        let inner = b.way(&[i[0], i[1], i[2], i[3], i[0]], &[]);
        let mut ds = b.done();
        let sel = [w(inner), w(outer)];
        CreateMultipolygon.check(&ds, &sel).unwrap();
        let out = CreateMultipolygon.run(&mut ds, &sel, &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        let Some(&[Prim::Relation(r)]) = out.select.as_deref() else { panic!() };
        let rp = Prim::Relation(r);
        assert_eq!(ds.tag(rp, "type"), Some("multipolygon"));
        assert_eq!(ds.tag(rp, "landuse"), Some("forest"));
        assert_eq!(ds.tag(w(outer), "landuse"), None, "area tags moved");
        assert_eq!(ds.tag(w(outer), "source"), Some("survey"));
        let roles: Vec<(Prim, &str)> = ds.relation(r).members.iter().map(|m| (m.prim, ds.str(m.role))).collect();
        assert!(roles.contains(&(w(outer), "outer")) && roles.contains(&(w(inner), "inner")));
    }

    #[test]
    fn open_ways_must_close() {
        let mut b = B::new();
        let (a, c) = (b.point(0.0, 0.0), b.point(0.0, 1.0));
        let x = b.way(&[a, c], &[]);
        let ds = b.done();
        assert!(CreateMultipolygon.check(&ds, &[w(x)]).is_err());
    }
}
