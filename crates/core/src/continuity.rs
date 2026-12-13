use crate::{DataSet, Member, NodeIdx, Prim, RelIdx, WayIdx};

#[derive(Clone, Debug, Default, PartialEq)]
pub enum Break {
    #[default]
    None,
    Gap { from: NodeIdx, to: NodeIdx, meters: f64 },
    Fork { at: NodeIdx },
    Midway { at: NodeIdx, way: usize },
    UTurn { at: NodeIdx },
    AgainstRole { at: NodeIdx },
    Loose { from: NodeIdx, to: NodeIdx, meters: f64 },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Fix {
    Remove(Vec<usize>),
    MoveHere(usize),
    Split { way: usize, at: NodeIdx },
    SetRole { member: usize, role: &'static str },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Lane {
    #[default]
    None,
    Out,
    Back,
}

#[derive(Clone, Debug, Default)]
pub struct Link {
    pub way: bool,
    pub up: bool,
    pub down: bool,
    pub dir: i8,
    pub closed: bool,
    pub brk: Break,
    pub branch: bool,
    pub pass: bool,
    pub pass_right: bool,
    pub side: bool,
    pub apart: bool,
    pub joins: Vec<NodeIdx>,
    pub branch_out: Option<NodeIdx>,
    pub dead_end: bool,
    pub fix: Option<Fix>,
    pub lane: Lane,
    pub parts: bool,
    pub meets: bool,
    pub inner: usize,
    pub ring: Option<RingPart>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RingPart {
    First,
    Middle,
    Last,
}

impl Link {
    pub(crate) fn joined_above(&self) -> bool {
        (self.up && !self.side && !self.branch) || self.pass
    }

    pub fn marked(&self) -> bool {
        self.brk != Break::None || self.branch_out.is_some()
    }

    pub fn broken(&self) -> bool {
        self.branch_out.is_some() || !matches!(self.brk, Break::None | Break::UTurn { .. } | Break::Loose { .. })
    }
}

pub fn continuity(ds: &DataSet, members: &[Member]) -> Vec<Link> {
    continuity_as(ds, members, &Look::live(ds))
}

pub struct Look<'a> {
    pub way: Box<dyn Fn(WayIdx) -> Option<&'a [NodeIdx]> + 'a>,
    pub relation: Box<dyn Fn(RelIdx) -> Option<&'a [Member]> + 'a>,
}

impl<'a> Look<'a> {
    pub fn live(ds: &'a DataSet) -> Look<'a> {
        Look { way: Box::new(|w| ds.is_live(Prim::Way(w)).then(|| ds.way(w).nodes.as_slice())), relation: Box::new(|r| ds.is_live(Prim::Relation(r)).then(|| ds.relation(r).members.as_slice())) }
    }
}

pub fn continuity_as(ds: &DataSet, members: &[Member], look: &Look) -> Vec<Link> {
    continuity_of(ds, members, false, look, &mut Routes::default(), &[]).0
}

pub fn rings(ds: &DataSet, members: &[Member]) -> Vec<Link> {
    let mut links = continuity_of(ds, members, true, &Look::live(ds), &mut Routes::default(), &[]).0;
    for l in &mut links {
        *l = Link { way: l.way, up: l.up, down: l.down, dir: l.dir, closed: l.closed, ring: l.ring, ..Default::default() };
    }
    links
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Span {
    pub start: NodeIdx,
    pub end: NodeIdx,
    pub breaks: usize,
    pub closes: bool,
}

pub fn route_span(ds: &DataSet, r: RelIdx) -> Option<Span> {
    route_ends(ds, r, &Look::live(ds), &mut Routes::default(), &[])
}

pub fn route_line(ds: &DataSet, members: &[Member]) -> Option<Vec<NodeIdx>> {
    let links = continuity(ds, members);
    let mut rows: Vec<(&[NodeIdx], i8)> = Vec::new();
    for (m, l) in members.iter().zip(&links) {
        if l.side || crate::route_roles::place(ds.str(m.role)) || matches!(m.prim, Prim::Node(_)) {
            continue;
        }
        let Prim::Way(w) = m.prim else { return None };
        if !l.way || l.broken() {
            return None;
        }
        if l.lane != Lane::Back {
            rows.push((&ds.way(w).nodes, l.dir));
        }
    }
    let mut line: Vec<NodeIdx> = Vec::new();
    for (k, &(n, dir)) in rows.iter().enumerate() {
        let next = rows.get(k + 1).map(|r| r.0);
        let ring = n[0] == n[n.len() - 1];
        let mut piece: Vec<NodeIdx> = if ring {
            let on = |x: &NodeIdx| next.is_some_and(|o| o[0] == *x || o[o.len() - 1] == *x || (o[0] == o[o.len() - 1] && o.contains(x)));
            let round = &n[1..];
            let out = round.iter().position(on);
            let into = match line.last() {
                Some(t) => round.iter().position(|x| x == t)?,
                None => out.unwrap_or(round.len() - 1),
            };
            let mut arc = vec![round[into]];
            for s in 1..=round.len() {
                let x = round[(into + s) % round.len()];
                arc.push(x);
                if on(&x) {
                    break;
                }
            }
            arc
        } else {
            n.to_vec()
        };
        if !ring && (dir == -1 || (dir == 0 && line.last() == piece.last())) {
            piece.reverse();
        }
        match line.last() {
            Some(t) if *t != piece[0] => return None,
            Some(_) => line.extend(&piece[1..]),
            None => line = piece,
        }
    }
    (line.len() >= 2).then_some(line)
}

#[derive(Default)]
pub(crate) struct Routes {
    read: rustc_hash::FxHashMap<(RelIdx, Vec<NodeIdx>), Option<Span>>,
    reading: Vec<RelIdx>,
}

pub(crate) fn route_ends(ds: &DataSet, r: RelIdx, look: &Look, routes: &mut Routes, after: &[NodeIdx]) -> Option<Span> {
    let key = (r, after.to_vec());
    if let Some(&read) = routes.read.get(&key) {
        return read;
    }
    if routes.reading.contains(&r) || !matches!(ds.tag(Prim::Relation(r), "type"), Some("route" | "superroute")) {
        return None;
    }
    let members = (look.relation)(r)?;
    let superroute = ds.tag(Prim::Relation(r), "type") == Some("superroute");
    let place = |m: &Member| crate::route_roles::place(ds.str(m.role));
    if members.iter().filter(|m| !place(m)).any(|m| match m.prim {
        Prim::Way(w) => (look.way)(w).is_none(),
        Prim::Relation(q) => (superroute || crate::route_roles::section(ds.str(m.role))) && (look.relation)(q).is_none(),
        Prim::Node(_) => false,
    }) {
        routes.read.insert(key, None);
        return None;
    }
    routes.reading.push(r);
    let (links, ends, tip) = continuity_of(ds, members, false, look, routes, after);
    routes.reading.pop();
    let unread = |i: usize| ends[i].is_none() && !links[i].side && !place(&members[i]) && matches!(members[i].prim, Prim::Relation(q) if matches!(ds.tag(Prim::Relation(q), "type"), Some("route" | "superroute")));
    let main: Vec<usize> = (0..links.len()).filter(|&i| ends[i].is_some() && links[i].lane != Lane::Back && !links[i].branch && !links[i].side).collect();
    let read = match (main.first(), main.last()) {
        _ if (0..members.len()).any(unread) => None,
        (Some(&f), Some(&l)) => {
            let ((fa, fb), (la, lb)) = (ends[f].expect("a row"), ends[l].expect("a row"));
            let start = if links[f].dir == -1 { fb } else { fa };
            let end = tip.unwrap_or(if links[l].dir == -1 { la } else { lb });
            let (start, end) = if f == l && links[f].lane == Lane::None { (fa, fb) } else { (start, end) };
            let on_ring = |i: usize, x: NodeIdx| links[i].closed && matches!(members[i].prim, Prim::Way(w) if (look.way)(w).is_some_and(|n| n.contains(&x)));
            let closes = start == end || on_ring(f, end) || on_ring(l, start);
            Some(Span { start, end, breaks: links.iter().map(|l| usize::from(l.broken()) + l.inner).sum(), closes })
        }
        _ => None,
    };
    routes.read.insert(key, read);
    read
}

fn continuity_of(ds: &DataSet, members: &[Member], rings: bool, look: &Look, routes: &mut Routes, after: &[NodeIdx]) -> Column {
    if rings {
        return chain_of(ds, members, true, look, routes, after);
    }
    let by: Vec<usize> = (0..members.len()).filter(|&i| matches!(members[i].prim, Prim::Node(_)) || crate::route_roles::place(ds.str(members[i].role))).collect();
    if !by.is_empty() {
        let mut column = crate::route_sides::without(members, &by, |rest| continuity_of(ds, rest, false, look, routes, after));
        go_by(&mut column.0, &by);
        return column;
    }
    let sides = crate::route_roles::side_members(ds, members);
    if !sides.is_empty() {
        return crate::route_sides::with_sides(ds, members, &sides, look, routes, |main, routes| chain_of(ds, main, false, look, routes, after));
    }
    chain_of(ds, members, false, look, routes, after)
}

pub(crate) type Column = (Vec<Link>, Vec<Option<(NodeIdx, NodeIdx)>>, Option<NodeIdx>);

fn chain_of(ds: &DataSet, members: &[Member], rings: bool, look: &Look, routes: &mut Routes, after: &[NodeIdx]) -> Column {
    let mut inner = vec![0; members.len()];
    let mut route_nodes: Vec<Option<[NodeIdx; 2]>> = vec![None; members.len()];
    let mut next: Vec<NodeIdx> = after.to_vec();
    for (i, m) in members.iter().enumerate().rev() {
        next = match m.prim {
            Prim::Node(_) => continue,
            Prim::Relation(r) if !rings => {
                route_nodes[i] = route_ends(ds, r, look, routes, &next).map(|s| {
                    inner[i] = s.breaks;
                    [s.start, s.end]
                });
                route_nodes[i].map(|n| n.to_vec()).unwrap_or_default()
            }
            Prim::Relation(_) => Vec::new(),
            Prim::Way(w) => match (look.way)(w).filter(|n| n.len() >= 2) {
                Some(n) if n[0] == n[n.len() - 1] => n.to_vec(),
                Some(n) => vec![n[0], n[n.len() - 1]],
                None => Vec::new(),
            },
        };
    }
    let nodes_at = |i: usize| -> &[NodeIdx] {
        match members[i].prim {
            Prim::Way(w) => (look.way)(w).unwrap_or(&[]),
            _ => route_nodes[i].as_ref().map_or(&[], |n| n.as_slice()),
        }
    };
    let ends: Vec<Option<(NodeIdx, NodeIdx)>> = (0..members.len()).map(|i| Some(nodes_at(i)).filter(|n| n.len() >= 2).map(|n| (n[0], n[n.len() - 1]))).collect();
    let is_way = |i: usize| matches!(members[i].prim, Prim::Way(_));
    let fixed = |k: usize| if rings || !is_way(k) { None } else { role_dir(ds, &members[k], ends[k]) };
    let mut links: Vec<Link> = ends.iter().zip(&inner).map(|(e, &inner)| Link { way: e.is_some(), closed: e.is_some_and(|(a, b)| a == b), inner, ..Default::default() }).collect();
    let mut tip: Option<NodeIdx> = None;
    let mut chain: Chain = Vec::new();
    let mut left: Option<Left> = None;
    let mut side_until = 0;
    for i in 0..members.len() {
        if i < side_until {
            continue;
        }
        let Some((a, b)) = ends[i] else {
            tip = None;
            chain.clear();
            continue;
        };
        if fixed(i).is_some() {
            let j = (i + 1..members.len()).find(|&k| fixed(k).is_none()).unwrap_or(members.len());
            let nodes_of = |k: usize| match ends[k] {
                Some((p, q)) if p == q => nodes_at(k).to_vec(),
                Some((p, q)) => vec![p, q],
                None => Vec::new(),
            };
            let before = i.checked_sub(1);
            let from = match (tip, before) {
                (Some(t), _) => vec![t],
                (None, Some(k)) if links[k].dir == 1 => ends[k].map(|(_, q)| vec![q]).unwrap_or_default(),
                (None, Some(k)) if links[k].dir == -1 => ends[k].map(|(p, _)| vec![p]).unwrap_or_default(),
                (None, Some(k)) => nodes_of(k),
                (None, None) => Vec::new(),
            };
            let meet = if j < members.len() { nodes_of(j) } else { after.to_vec() };
            tip = section(ds, &ends, &mut links, &mut chain, &mut left, i..j, &from, &meet, &fixed);
            side_until = j;
            continue;
        }
        let ring: &[NodeIdx] = if links[i].closed && !rings { nodes_at(i) } else { &[] };
        let is_end = |x: NodeIdx| x == a || x == b || ring.contains(&x);
        let mut entry: Option<NodeIdx> = None;
        let apart = rings && (links[i].closed || (i > 0 && links[i - 1].closed));
        if let Some(prev) = if i > 0 && !apart { ends[i - 1] } else { None } {
            if let Some(t) = tip.filter(|&t| is_end(t)) {
                join(&mut links, i);
                entry = Some(t);
                if members[i - 1].prim == members[i].prim {
                    links[i].brk = Break::UTurn { at: t };
                }
            } else if links[i - 1].closed && nodes_at(i - 1).iter().any(|&x| is_end(x)) {
                join(&mut links, i);
                entry = nodes_at(i - 1).iter().copied().find(|&x| is_end(x));
            } else if tip.is_none() && (is_end(prev.0) || is_end(prev.1)) {
                join(&mut links, i);
                entry = [prev.0, prev.1].into_iter().find(|&x| is_end(x));
            } else if let Some(pos) = chain.iter().rposition(|&(_, e)| e.is_some_and(is_end)) {
                let (k, at) = chain[pos];
                let at_node = at.expect("an entry");
                let side = |links: &mut Vec<Link>| -> Option<usize> {
                    if links[i].closed {
                        return None;
                    }
                    let mut t = if at_node == a { b } else { a };
                    let mut n = 1;
                    while let Some((x, y)) = ends.get(i + n).copied().flatten() {
                        if x == y || (x != t && y != t) {
                            break;
                        }
                        t = if x == t { y } else { x };
                        n += 1;
                    }
                    if i - k <= n {
                        return None;
                    }
                    let mut t = at_node;
                    for j in i..i + n {
                        let (x, y) = ends[j].expect("a way");
                        links[j].branch = true;
                        links[j].dir = if x == t { 1 } else { -1 };
                        t = if x == t { y } else { x };
                    }
                    links[i].branch_out = at;
                    links[i].fix = Some(Fix::Remove((i..i + n).collect()));
                    links[i + n - 1].dead_end = true;
                    Some(i + n)
                };
                if let Some(until) = side(&mut links) {
                    side_until = until;
                    continue;
                }
                for l in &mut links[k..i] {
                    l.branch = true;
                    l.pass = pos > 0;
                    if matches!(l.brk, Break::AgainstRole { .. }) {
                        l.brk = Break::None;
                    }
                    (l.lane, l.parts, l.meets) = (Lane::None, false, false);
                }
                links[k].branch_out = at;
                links[k].fix = Some(Fix::Remove((k..i).collect()));
                links[i - 1].dead_end = true;
                links[i - 1].down = false;
                links[i].up = pos > 0;
                entry = at;
                chain.truncate(pos);
            } else if let Some((k, at)) = chain.iter().find_map(|&(k, _)| nodes_at(k).iter().copied().find(|&x| is_end(x)).map(|x| (k, x))) {
                join(&mut links, i);
                entry = Some(at);
                if !(links[k].closed && !rings) {
                    links[i].brk = Break::Fork { at };
                    links[i].fix = is_way(k).then_some(Fix::Split { way: k, at });
                }
            } else {
                let from: Vec<NodeIdx> = match tip {
                    Some(t) => vec![t],
                    None => vec![prev.0, prev.1],
                };
                let inside = |x: NodeIdx| (0..members.len()).find(|&j| is_way(j) && ends[j].is_some_and(|(p, q)| p != q && p != x && q != x) && nodes_at(j).contains(&x));
                let midway = from.iter().copied().chain([a, b]).find_map(|x| inside(x).map(|j| (j, x)));
                if let Some((j, at)) = midway {
                    links[i].brk = Break::Midway { at, way: j };
                    links[i].fix = Some(Fix::Split { way: j, at });
                    chain.clear();
                } else {
                    (links[i].brk, links[i].fix) = gap(ds, &ends, &from, i, (a, b));
                    chain.clear();
                }
            }
        }
        if links[i].closed {
            tip = None;
            chain.push((i, entry.or(Some(a))));
            continue;
        }
        let dir = match entry {
            Some(e) if e == a => 1,
            Some(e) if e == b => -1,
            _ => {
                let next = |x: NodeIdx| match ends.get(i + 1).copied().flatten() {
                    Some(n) if n.0 == n.1 && !rings => nodes_at(i + 1).contains(&x),
                    Some(n) => n.0 == x || n.1 == x,
                    None => false,
                };
                if next(b) {
                    1
                } else if next(a) {
                    -1
                } else {
                    0
                }
            }
        };
        links[i].dir = dir;
        let (start, end) = match dir {
            1 => (Some(a), Some(b)),
            -1 => (Some(b), Some(a)),
            _ => (None, None),
        };
        tip = end;
        chain.push((i, entry.or(start)));
    }
    mark_rings(&mut links, &ends);
    (links, ends, tip)
}

fn mark_rings(links: &mut [Link], ends: &[Option<(NodeIdx, NodeIdx)>]) {
    let rows: Vec<usize> = (0..links.len()).filter(|&k| links[k].way).collect();
    let walk = |links: &[Link], k: usize| -> Option<(NodeIdx, NodeIdx)> {
        let (a, b) = ends[k]?;
        match links[k].dir {
            1 => Some((a, b)),
            -1 => Some((b, a)),
            _ => None,
        }
    };
    let mut s = 0;
    while s < rows.len() {
        let mut e = s;
        while e + 1 < rows.len() && links[rows[e + 1]].up && links[rows[e + 1]].brk == Break::None {
            e += 1;
        }
        let run = &rows[s..=e];
        let simple = run.len() >= 2 && run.iter().all(|&k| !links[k].closed && !links[k].branch && links[k].lane == Lane::None && walk(links, k).is_some());
        if simple && walk(links, run[0]).map(|w| w.0) == walk(links, run[run.len() - 1]).map(|w| w.1) {
            let (first, last) = (run[0], run[run.len() - 1]);
            for (k, l) in links.iter_mut().enumerate().take(last + 1).skip(first) {
                l.ring = Some(match k {
                    k if k == first => RingPart::First,
                    k if k == last => RingPart::Last,
                    _ => RingPart::Middle,
                });
            }
        }
        s = e + 1;
    }
}

fn go_by(links: &mut [Link], by: &[usize]) {
    let rows: Vec<usize> = (0..links.len()).filter(|&k| links[k].way).collect();
    for w in rows.windows(2) {
        let (a, b) = (&links[w[0]], &links[w[1]]);
        let ring = matches!(a.ring, Some(RingPart::First | RingPart::Middle)) && matches!(b.ring, Some(RingPart::Middle | RingPart::Last));
        let side = a.side && b.side && b.up;
        let branch = a.branch && !a.dead_end && b.branch;
        let lanes = a.lane != Lane::None && b.lane != Lane::None && !a.meets && !b.parts;
        let main = b.joined_above();
        let from = by.partition_point(|&p| p < w[0]);
        for &p in by[from..].iter().take_while(|&&p| p < w[1]) {
            links[p].ring = ring.then_some(RingPart::Middle);
            links[p].pass = main;
            links[p].pass_right = side || branch || lanes;
        }
    }
}

type Chain = Vec<(usize, Option<NodeIdx>)>;

type Left = (crate::route_roles::Left, Vec<(usize, Lane)>);

fn join(links: &mut [Link], i: usize) {
    links[i].up = true;
    let mut m = i - 1;
    while m > 0 && (links[m].branch || !links[m].way) {
        links[m].pass = links[m].branch;
        m -= 1;
    }
    links[m].down = true;
}

fn gap(ds: &DataSet, ends: &[Option<(NodeIdx, NodeIdx)>], from: &[NodeIdx], i: usize, (a, b): (NodeIdx, NodeIdx)) -> (Break, Option<Fix>) {
    let (f, to, meters) = from
        .iter()
        .flat_map(|&f| [a, b].map(|t| (f, t, crate::measure::distance(ds.coord(f), ds.coord(t)))))
        .min_by(|x, y| x.2.total_cmp(&y.2))
        .expect("two ends");
    let fix = (i + 1..ends.len()).find(|&m| ends[m].is_some_and(|(x, y)| from.contains(&x) || from.contains(&y))).map(Fix::MoveHere);
    (Break::Gap { from: f, to, meters }, fix)
}

fn role_dir(ds: &DataSet, m: &Member, ends: Option<(NodeIdx, NodeIdx)>) -> Option<i8> {
    match (ends, ds.str(m.role)) {
        (Some((a, b)), "forward") if a != b => Some(1),
        (Some((a, b)), "backward") if a != b => Some(-1),
        _ => None,
    }
}

fn other_role(dir: i8) -> &'static str {
    if dir == 1 { "backward" } else { "forward" }
}

#[allow(clippy::too_many_arguments)]
fn section(ds: &DataSet, ends: &[Option<(NodeIdx, NodeIdx)>], links: &mut [Link], chain: &mut Chain, left: &mut Option<Left>, run: std::ops::Range<usize>, from: &[NodeIdx], meet: &[NodeIdx], fixed: &dyn Fn(usize) -> Option<i8>) -> Option<NodeIdx> {
    use crate::route_roles::{walk, walk_on, RoleWay, Step};
    let rows: Vec<usize> = run.filter(|&k| fixed(k).is_some()).collect();
    let ways: Vec<RoleWay> = rows
        .iter()
        .map(|&k| {
            let (a, b) = ends[k].expect("a way");
            if fixed(k) == Some(1) { RoleWay { start: a, end: b } } else { RoleWay { start: b, end: a } }
        })
        .collect();
    let before = left.take().filter(|(l, _)| l.at().is_some_and(|t| from == [t]));
    let read = match &before {
        Some((l, _)) => walk_on(&ways, l, meet),
        None => walk(&ways, from, meet),
    };
    for (n, (&k, step)) in rows.iter().zip(&read.steps).enumerate() {
        let (s, e) = (ways[n].start, ways[n].end);
        let dir = fixed(k).expect("a role that sets it");
        links[k].dir = dir;
        match step {
            Step::Out => chain.push((k, Some(s))),
            Step::Back => {}
            Step::Against => {
                links[k].dir = -dir;
                links[k].brk = Break::AgainstRole { at: e };
                links[k].fix = Some(Fix::SetRole { member: k, role: other_role(dir) });
                chain.push((k, Some(e)));
            }
            Step::Gap(stop) => {
                (links[k].brk, links[k].fix) = gap(ds, ends, stop, k, ends[k].expect("a way"));
                chain.clear();
                chain.push((k, Some(s)));
                continue;
            }
        }
        match rows.get(n.wrapping_sub(1)) {
            Some(&above) => {
                links[k].up = true;
                links[above].down = true;
            }
            None if !from.is_empty() => join(links, k),
            None => {}
        }
    }
    for split in &read.splits {
        for n in split.clone() {
            links[rows[n]].lane = if read.steps[n] == Step::Back { Lane::Back } else { Lane::Out };
        }
        links[rows[split.start]].parts = true;
        links[rows[split.end - 1]].meets = true;
    }
    if read.carried
        && let Some((_, lanes)) = &before
    {
        links[rows[0]].parts = false;
        for (n, &(k, lane)) in lanes.iter().enumerate() {
            links[k].lane = lane;
            links[k].parts = n == 0;
        }
        if let Some(&(last, _)) = lanes.last() {
            for l in links[last + 1..rows[0]].iter_mut().filter(|l| l.way) {
                l.lane = Lane::Out;
            }
        }
    }
    *left = read.left.map(|l| {
        let lanes = (l.first..rows.len()).map(|n| (rows[n], if read.steps[n] == Step::Back { Lane::Back } else { Lane::Out })).collect();
        (l, lanes)
    });
    read.tips.first().copied()
}

pub fn wide(links: &[Link]) -> bool {
    links.iter().any(|l| l.branch || l.side || l.lane != Lane::None || l.ring.is_some())
}

pub fn about(members: &[Member], l: &Link) -> Vec<Prim> {
    let mut prims: Vec<Prim> = match l.brk {
        Break::Gap { from, to, .. } | Break::Loose { from, to, .. } => vec![Prim::Node(from), Prim::Node(to)],
        Break::Fork { at } | Break::UTurn { at } => vec![Prim::Node(at)],
        Break::AgainstRole { at } => match l.fix {
            Some(Fix::SetRole { member, .. }) => vec![Prim::Node(at), members[member].prim],
            _ => vec![Prim::Node(at)],
        },
        Break::Midway { at, way } => vec![Prim::Node(at), members[way].prim],
        Break::None => Vec::new(),
    };
    if let Some(at) = l.branch_out {
        prims.push(Prim::Node(at));
        if let Some(Fix::Remove(ix)) = &l.fix {
            prims.extend(ix.iter().map(|&j| members[j].prim));
        }
    }
    prims
}

pub fn about_row(members: &[Member], links: &[Link], i: usize) -> Vec<Prim> {
    if links[i].marked() { about(members, &links[i]) } else { vec![members[i].prim] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LatLon, Meta, Sym, Tags};

    fn data(n: usize) -> (DataSet, Vec<NodeIdx>) {
        let mut ds = DataSet::new();
        let nodes = (0..n).map(|i| ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, i as f64 * 0.001))).collect();
        (ds, nodes)
    }

    fn way(ds: &mut DataSet, n: &[NodeIdx], id: i64, nodes: &[usize]) -> Member {
        let w = ds.load_way(Meta { id, version: 1, ..Default::default() }, Tags::default(), nodes.iter().map(|&i| n[i]).collect());
        Member { prim: Prim::Way(w), role: Sym::EMPTY }
    }

    #[test]
    fn joins_directions_rings_and_gaps() {
        let (mut ds, n) = data(8);
        let w1 = way(&mut ds, &n, 10, &[0, 1]);
        let w2 = way(&mut ds, &n, 11, &[2, 1]);
        let w3 = way(&mut ds, &n, 12, &[4, 5]);
        let ring = way(&mut ds, &n, 13, &[5, 6, 7, 5]);
        ds.finish_load();
        let point = Member { prim: Prim::Node(n[3]), role: Sym::EMPTY };
        let l = continuity(&ds, &[w1, w2, point, w3, ring]);
        assert!(l[0].down && l[1].up && !l[1].down, "w1 and w2 join");
        assert_eq!((l[0].dir, l[1].dir), (1, -1));
        assert!(!l[2].way && matches!(l[3].brk, Break::Gap { from, to, .. } if from == n[2] && to == n[4]), "the gap past the point: {:?}", l[3].brk);
        assert!(!l[2].pass && continuity(&ds, &[w1, point, w2])[1].pass, "a line goes by a point only where it goes on");
        assert!(l[3].down && l[4].up && l[4].closed);
        let gap = continuity(&ds, &[w1, w3]);
        assert!(matches!(gap[1].brk, Break::Gap { meters, .. } if (meters - 333.6).abs() < 1.0), "{:?}", gap[1].brk);
        assert!(!gap[0].down);
    }

    #[test]
    fn ways_that_close_into_a_ring() {
        use RingPart::*;
        let (mut ds, n) = data(5);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let b = way(&mut ds, &n, 11, &[2, 1]);
        let c = way(&mut ds, &n, 12, &[2, 0]);
        let on = way(&mut ds, &n, 13, &[0, 3]);
        ds.finish_load();
        let ring = |l: Vec<Link>| l.iter().map(|k| k.ring).collect::<Vec<_>>();
        assert_eq!(ring(continuity(&ds, &[a, b, c])), [Some(First), Some(Middle), Some(Last)]);
        assert_eq!(ring(continuity(&ds, &[a, b])), [None, None], "open");
        assert_eq!(ring(continuity(&ds, &[a, b, c, on])), [None; 4], "the chain goes on past where it started");
        assert!(wide(&continuity(&ds, &[a, b, c])));
        let stop = Member { prim: Prim::Node(n[4]), role: Sym::EMPTY };
        let (a, b, c) = (role(&mut ds, a, "forward"), role(&mut ds, b, "backward"), role(&mut ds, c, "forward"));
        assert_eq!(ring(continuity(&ds, &[a, stop, b, c])), [Some(First), Some(Middle), Some(Middle), Some(Last)]);
    }

    #[test]
    fn a_branch_that_leads_nowhere() {
        let (mut ds, n) = data(5);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let spur = way(&mut ds, &n, 11, &[1, 2]);
        let b = way(&mut ds, &n, 12, &[1, 3]);
        let c = way(&mut ds, &n, 13, &[3, 4]);
        ds.finish_load();
        let l = continuity(&ds, &[a, spur, b, c]);
        assert!(l[1].branch && l[1].pass && l[1].dead_end && l[1].branch_out == Some(n[1]));
        assert_eq!(l[1].fix, Some(Fix::Remove(vec![1])));
        assert!(!l[0].branch && !l[2].branch && l[2].up && l[2].brk == Break::None);
        assert_eq!((l[2].dir, l[3].dir), (1, 1));
    }

    #[test]
    fn a_lane_left_over_at_the_end_is_the_branch() {
        let (mut ds, n) = data(6);
        let w: Vec<Member> = (0..4).map(|k| way(&mut ds, &n, 10 + k as i64, &[k, k + 1])).collect();
        let lane = way(&mut ds, &n, 20, &[1, 5]);
        ds.finish_load();
        let l = continuity(&ds, &[w[0], w[1], w[2], w[3], lane]);
        assert!(l[..4].iter().all(|k| !k.branch), "the route stays the route");
        assert!(l[4].branch && l[4].dead_end && l[4].branch_out == Some(n[1]));
        assert_eq!(l[4].fix, Some(Fix::Remove(vec![4])));
        assert!(!l[3].down);
        let l = continuity(&ds, &[w[0], w[1], w[2], lane, w[3]]);
        assert!(l[3].branch && l[3].pass && l[2].down && l[4].up && l[4].brk == Break::None);
    }

    #[test]
    fn forks_turns_back_and_the_member_that_goes_on() {
        let (mut ds, n) = data(6);
        let long = way(&mut ds, &n, 10, &[0, 1, 2]);
        let off_middle = way(&mut ds, &n, 11, &[1, 3]);
        ds.finish_load();
        let l = continuity(&ds, &[long, off_middle]);
        assert_eq!(l[1].brk, Break::Fork { at: n[1] });
        assert_eq!(l[1].fix, Some(Fix::Split { way: 0, at: n[1] }));

        let (mut ds, n) = data(6);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let b = way(&mut ds, &n, 11, &[1, 2]);
        let far = way(&mut ds, &n, 12, &[4, 5]);
        ds.finish_load();
        let l = continuity(&ds, &[a, b, b]);
        assert_eq!((l[2].brk.clone(), l[2].dir), (Break::UTurn { at: n[2] }, -1));
        let l = continuity(&ds, &[a, far, b]);
        assert!(matches!(l[1].brk, Break::Gap { .. }));
        assert_eq!(l[1].fix, Some(Fix::MoveHere(2)));
    }

    #[test]
    fn an_areas_rings_stand_alone() {
        let (mut ds, n) = data(8);
        let outer = way(&mut ds, &n, 10, &[0, 1, 2, 0]);
        let inner = way(&mut ds, &n, 11, &[4, 5, 6, 4]);
        let half = way(&mut ds, &n, 12, &[3, 7]);
        let other = way(&mut ds, &n, 13, &[7, 3]);
        ds.finish_load();
        let l = rings(&ds, &[outer, inner, half, other]);
        assert!(l.iter().all(|k| k.brk == Break::None), "{:?}", l.iter().map(|k| k.brk.clone()).collect::<Vec<_>>());
        assert!(l[3].up && l[2].down, "open ways still chain");
        assert_eq!(l.iter().map(|k| k.ring).collect::<Vec<_>>(), [None, None, Some(RingPart::First), Some(RingPart::Last)], "they close into a ring; a closed way is one alone");
        assert!(matches!(continuity(&ds, &[outer, inner])[1].brk, Break::Gap { .. }));
    }

    #[test]
    fn out_of_a_roundabout_anywhere() {
        let (mut ds, n) = data(6);
        let into = way(&mut ds, &n, 10, &[0, 1]);
        let ring = way(&mut ds, &n, 11, &[1, 2, 3, 1]);
        let out = way(&mut ds, &n, 12, &[3, 4]);
        ds.finish_load();
        let l = continuity(&ds, &[into, ring, out]);
        assert!(l[2].up && l[2].brk == Break::None && l[2].dir == 1);
        let (mut ds, n) = data(6);
        let into = way(&mut ds, &n, 10, &[0, 2]);
        let ring = way(&mut ds, &n, 11, &[1, 2, 3, 1]);
        let out = way(&mut ds, &n, 12, &[3, 4]);
        ds.finish_load();
        let l = continuity(&ds, &[into, ring, out]);
        assert!(l[1].up && l[1].brk == Break::None, "{:?}", l[1].brk);
        assert_eq!(l[0].dir, 1, "towards the ring");
        assert!(l[2].up && l[2].brk == Break::None);
        assert!(!rings(&ds, &[into, ring])[1].up);
        let back = way(&mut ds, &n, 13, &[5, 2]);
        let l = continuity(&ds, &[ring, out, back]);
        assert_eq!(l[2].brk, Break::None);
    }

    fn role(ds: &mut DataSet, m: Member, role: &str) -> Member {
        Member { role: ds.intern(role), ..m }
    }

    fn clean(l: &[Link]) -> bool {
        l.iter().all(|k| !k.marked() && !k.branch)
    }

    #[test]
    fn a_split_section_is_two_lanes_not_a_branch() {
        let (mut ds, n) = data(6);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let out = way(&mut ds, &n, 11, &[1, 2]);
        let back = way(&mut ds, &n, 12, &[2, 5, 1]);
        let on = way(&mut ds, &n, 13, &[2, 4]);
        let (out, back) = (role(&mut ds, out, "forward"), role(&mut ds, back, "forward"));
        ds.finish_load();
        let l = continuity(&ds, &[a, out, back, on]);
        assert!(clean(&l), "{l:?}");
        assert_eq!(l.iter().map(|k| k.lane).collect::<Vec<_>>(), [Lane::None, Lane::Out, Lane::Back, Lane::None]);
        assert!(l[1].parts && l[2].meets && !l[1].meets);
        assert_eq!(l.iter().map(|k| k.dir).collect::<Vec<_>>(), [1, 1, 1, 1]);
        assert!(l[0].down && l[1].up && l[3].up);
        assert!(wide(&l));
        let l = continuity(&ds, &[a, back, out, on]);
        assert!(clean(&l), "{l:?}");
        assert_eq!((l[1].lane, l[2].lane), (Lane::Back, Lane::Out));
    }

    #[test]
    fn split_on_both_sides_of_a_roundabout() {
        let (mut ds, n) = data(8);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let down = way(&mut ds, &n, 11, &[1, 2]);
        let up = way(&mut ds, &n, 12, &[3, 1]);
        let ring = way(&mut ds, &n, 13, &[2, 3, 4, 5, 2]);
        let to_s = way(&mut ds, &n, 14, &[4, 6]);
        let from_s = way(&mut ds, &n, 15, &[6, 5]);
        let on = way(&mut ds, &n, 16, &[7, 6]);
        let [down, up, to_s, from_s] = [down, up, to_s, from_s].map(|m| role(&mut ds, m, "forward"));
        ds.finish_load();
        let l = continuity(&ds, &[a, down, up, ring, to_s, from_s, on]);
        assert!(clean(&l), "{l:?}");
        assert_eq!(l.iter().map(|k| k.lane).collect::<Vec<_>>(), [Lane::None, Lane::Out, Lane::Back, Lane::None, Lane::Out, Lane::Back, Lane::None]);
        assert_eq!(l[2].dir, 1, "walked as its role says, not against it");
        assert_eq!(l[6].dir, -1);
        assert!(l[3].up && l[4].up && l[6].up);
    }

    #[test]
    fn backward_roles_and_longer_lanes() {
        let (mut ds, n) = data(8);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let out1 = way(&mut ds, &n, 11, &[2, 1]);
        let out2 = way(&mut ds, &n, 12, &[3, 2]);
        let back1 = way(&mut ds, &n, 13, &[1, 5]);
        let back2 = way(&mut ds, &n, 14, &[5, 3]);
        let on = way(&mut ds, &n, 15, &[3, 4]);
        let [out1, out2, back1, back2] = [out1, out2, back1, back2].map(|m| role(&mut ds, m, "backward"));
        ds.finish_load();
        for members in [[a, out1, out2, back2, back1, on], [a, out1, out2, back1, back2, on]] {
            let l = continuity(&ds, &members);
            assert!(clean(&l), "{l:?}");
            assert_eq!(l[1..5].iter().map(|k| (k.lane, k.dir)).collect::<Vec<_>>(), [(Lane::Out, -1), (Lane::Out, -1), (Lane::Back, -1), (Lane::Back, -1)]);
            assert!(l[5].up && l[5].dir == 1);
        }
    }

    #[test]
    fn a_role_that_says_the_other_way() {
        let (mut ds, n) = data(6);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let w = way(&mut ds, &n, 11, &[1, 2]);
        let on = way(&mut ds, &n, 12, &[2, 3]);
        let w = role(&mut ds, w, "backward");
        let out = way(&mut ds, &n, 13, &[1, 2]);
        let w2 = way(&mut ds, &n, 14, &[3, 2]);
        let on2 = way(&mut ds, &n, 15, &[3, 4]);
        let [out, w2] = [out, w2].map(|m| role(&mut ds, m, "forward"));
        ds.finish_load();
        let l = continuity(&ds, &[a, w, on]);
        assert!(clean(&l), "{l:?}");
        assert_eq!(l[1].dir, -1);
        assert!(l[1].up && l[2].up && l[2].dir == 1);
        assert!(l.iter().all(|k| k.lane == Lane::None), "not a split");
        let l = continuity(&ds, &[a, out, w2, on2]);
        assert_eq!((l[2].brk.clone(), l[2].dir), (Break::AgainstRole { at: n[2] }, -1), "{l:?}");
        assert_eq!(l[2].fix, Some(Fix::SetRole { member: 2, role: "backward" }));
        assert!(l[3].up && l[3].brk == Break::None);
        assert!(l.iter().all(|k| k.lane == Lane::None && !k.branch));
    }

    #[test]
    fn loops_and_several_splits_in_a_row() {
        let (mut ds, n) = data(10);
        let mk = |ds: &mut DataSet, id: i64, nodes: &[usize], r: &str| {
            let m = way(ds, &n, id, nodes);
            role(ds, m, r)
        };
        let a = mk(&mut ds, 10, &[0, 1], "");
        let l1 = mk(&mut ds, 11, &[1, 2], "forward");
        let l2 = mk(&mut ds, 12, &[2, 3], "forward");
        let l3 = mk(&mut ds, 13, &[3, 1], "forward");
        let on = mk(&mut ds, 14, &[1, 4], "");
        let on2 = mk(&mut ds, 15, &[4, 5], "");
        let b1 = mk(&mut ds, 16, &[2, 1], "backward");
        let b2 = mk(&mut ds, 17, &[3, 2], "backward");
        let b3 = mk(&mut ds, 18, &[1, 3], "backward");
        let down = mk(&mut ds, 19, &[1, 2], "forward");
        let up = mk(&mut ds, 20, &[2, 8, 1], "forward");
        let s23 = mk(&mut ds, 21, &[2, 3], "forward");
        let to_s = mk(&mut ds, 22, &[3, 6], "forward");
        let from_s = mk(&mut ds, 23, &[6, 5], "forward");
        let s52 = mk(&mut ds, 24, &[5, 2], "forward");
        let past = mk(&mut ds, 25, &[6, 7], "");
        let spur = mk(&mut ds, 26, &[2, 9], "forward");
        let after = mk(&mut ds, 27, &[2, 4], "");
        ds.finish_load();
        for members in [vec![a, l1, l2, l3, on], vec![a, l1, l2, l3, on, on2], vec![a, b1, b2, b3, on]] {
            let l = continuity(&ds, &members);
            assert!(clean(&l), "a loop: {l:?}");
            assert!(l.iter().all(|k| k.lane == Lane::None), "one lane");
        }
        let l = continuity(&ds, &[l1, l2, l3]);
        assert!(clean(&l) && l.iter().all(|k| k.lane == Lane::None), "{l:?}");
        let l = continuity(&ds, &[a, down, up, s23, to_s, from_s, s52, past]);
        assert!(clean(&l), "{l:?}");
        assert_eq!(l[1..7].iter().map(|k| k.lane).collect::<Vec<_>>(), [Lane::Out, Lane::Back, Lane::Out, Lane::Out, Lane::Back, Lane::Back]);
        assert!(l[1].parts && l[2].meets && l[3].parts && l[6].meets);
        let l = continuity(&ds, &[a, down, up, spur, after]);
        assert!(l[3].branch && l[3].branch_out == Some(n[2]) && l[4].brk == Break::None, "{l:?}");
        let l = continuity(&ds, &[up, down, after]);
        assert!(clean(&l), "{l:?}");
    }

    #[test]
    fn ways_out_of_order_are_not_marked_against_their_roles() {
        let (mut ds, n) = data(8);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let down = way(&mut ds, &n, 11, &[1, 2]);
        let up = way(&mut ds, &n, 12, &[3, 1]);
        let ring = way(&mut ds, &n, 13, &[2, 3, 4, 5, 2]);
        let to_s = way(&mut ds, &n, 14, &[4, 6]);
        let [down, up, to_s] = [down, up, to_s].map(|m| role(&mut ds, m, "forward"));
        ds.finish_load();
        let l = continuity(&ds, &[a, up, ring, down, to_s]);
        assert!(l.iter().all(|k| !matches!(k.fix, Some(Fix::SetRole { .. }))), "{l:?}");
    }

    #[test]
    fn what_is_wrong_in_or_after_a_split_stays_marked() {
        let (mut ds, n) = data(10);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let out = way(&mut ds, &n, 11, &[1, 2]);
        let back = way(&mut ds, &n, 12, &[2, 5, 1]);
        let stray = way(&mut ds, &n, 13, &[7, 8]);
        let spur = way(&mut ds, &n, 14, &[2, 9]);
        let on = way(&mut ds, &n, 15, &[2, 4]);
        let [out, back, stray] = [out, back, stray].map(|m| role(&mut ds, m, "forward"));
        ds.finish_load();
        let l = continuity(&ds, &[a, out, back, stray, on]);
        assert!(matches!(l[3].brk, Break::Gap { from, .. } if from == n[2]), "{:?}", l[3].brk);
        let l = continuity(&ds, &[a, out, back, spur, on]);
        assert!(l[3].branch && l[3].branch_out == Some(n[2]), "{l:?}");
        assert!(!l[1].branch && !l[2].branch);
    }

    #[test]
    fn a_split_goes_on_after_an_out_and_back() {
        let (mut ds, n) = data(10);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let out = way(&mut ds, &n, 11, &[1, 2]);
        let spur = way(&mut ds, &n, 12, &[2, 3]);
        let back = way(&mut ds, &n, 13, &[2, 5, 1]);
        let on = way(&mut ds, &n, 14, &[2, 4]);
        let [out, back] = [out, back].map(|m| role(&mut ds, m, "forward"));
        ds.finish_load();
        let l = continuity(&ds, &[a, out, spur, spur, back, on]);
        let marks: Vec<usize> = (0..l.len()).filter(|&i| (l[i].marked() && !matches!(l[i].brk, Break::UTurn { .. })) || l[i].branch).collect();
        assert!(marks.is_empty(), "{l:?}");
        assert_eq!((l[1].lane, l[1].parts, l[4].lane, l[4].parts, l[4].meets), (Lane::Out, true, Lane::Back, false, true));
        assert_eq!(l[5].dir, 1);
        assert_eq!((l[2].lane, l[3].lane), (Lane::Out, Lane::Out));
        let stop = Member { prim: Prim::Node(n[6]), role: Sym::EMPTY };
        let l = continuity(&ds, &[a, stop, out, spur, spur, back, on]);
        assert!(l[0].down && !l[1].down && l[2].up, "{l:?}");
    }

    #[test]
    fn ways_back_then_on_from_them_with_roles() {
        let (mut ds, n) = data(6);
        let a = way(&mut ds, &n, 10, &[0, 2]);
        let back = way(&mut ds, &n, 11, &[3, 2]);
        let on = way(&mut ds, &n, 12, &[3, 4]);
        let (b1, b2) = (way(&mut ds, &n, 13, &[5, 2]), way(&mut ds, &n, 14, &[3, 5]));
        let [back, on, b1, b2] = [back, on, b1, b2].map(|m| role(&mut ds, m, "forward"));
        ds.finish_load();
        for list in [vec![a, back, on], vec![a, b1, b2, on]] {
            let l = continuity(&ds, &list);
            assert!(clean(&l), "{l:?}");
            assert!(l.last().is_some_and(|l| l.up && l.dir == 1), "{l:?}");
        }
    }

    #[test]
    fn a_way_to_split_where_the_route_goes_on() {
        let (mut ds, n) = data(6);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let other = way(&mut ds, &n, 11, &[3, 4]);
        let through = way(&mut ds, &n, 12, &[5, 1, 2]);
        ds.finish_load();
        let l = continuity(&ds, &[a, other, through]);
        assert_eq!(l[1].brk, Break::Midway { at: n[1], way: 2 });
        assert_eq!(l[1].fix, Some(Fix::Split { way: 2, at: n[1] }));
        let x = way(&mut ds, &n, 13, &[2, 3, 5]);
        let l = continuity(&ds, &[a, other, x]);
        assert_eq!(l[1].brk, Break::Midway { at: n[3], way: 2 });
    }

    fn route(ds: &mut DataSet, id: i64, kind: &str, members: Vec<Member>) -> Member {
        let tags: Tags = Box::new([(ds.intern("type"), ds.intern(kind))]);
        let r = ds.load_relation(Meta { id, version: 1, ..Default::default() }, tags, members);
        Member { prim: Prim::Relation(r), role: Sym::EMPTY }
    }

    #[test]
    fn a_superroute_s_routes_chain_by_their_ends() {
        let (mut ds, n) = data(9);
        let a1 = way(&mut ds, &n, 10, &[0, 1]);
        let a2 = way(&mut ds, &n, 11, &[1, 2]);
        let b1 = way(&mut ds, &n, 12, &[4, 3]);
        let b2 = way(&mut ds, &n, 13, &[3, 2]);
        let c1 = way(&mut ds, &n, 14, &[5, 6]);
        let c2 = way(&mut ds, &n, 15, &[7, 8]);
        let a = route(&mut ds, 20, "route", vec![a1, a2]);
        let b = route(&mut ds, 21, "route", vec![b1, b2]);
        let c = route(&mut ds, 22, "route", vec![c1, c2]);
        ds.finish_load();
        let l = continuity(&ds, &[a, b, c]);
        assert!(l.iter().all(|l| l.way), "routes are rows of the chain");
        assert!(l[0].down && l[1].up && l[1].brk == Break::None, "A and B meet at node 2");
        assert_eq!((l[0].dir, l[1].dir), (1, -1));
        assert!(matches!(l[2].brk, Break::Gap { from, to, .. } if from == n[4] && to == n[5]), "{:?}", l[2].brk);
        assert_eq!(l.iter().map(|l| l.inner).collect::<Vec<_>>(), vec![0, 0, 1], "C's own gap");
        let top = route(&mut ds, 23, "superroute", vec![a, b, c]);
        let l = continuity(&ds, &[top]);
        assert_eq!(l[0].inner, 2);
    }

    #[test]
    fn a_relation_that_holds_itself_or_a_route_not_all_there() {
        let (mut ds, n) = data(3);
        let w = way(&mut ds, &n, 10, &[0, 1]);
        let r = ds.load_relation_ref(20);
        let missing = ds.load_way_ref(99);
        let part = route(&mut ds, 21, "route", vec![Member { prim: Prim::Way(missing), role: Sym::EMPTY }]);
        let tags: Tags = Box::new([(ds.intern("type"), ds.intern("superroute"))]);
        let me = Member { prim: Prim::Relation(r), role: Sym::EMPTY };
        ds.load_relation(Meta { id: 20, version: 1, ..Default::default() }, tags, vec![w, me, part]);
        ds.finish_load();
        let l = continuity(&ds, &ds.relation(r).members.clone());
        assert_eq!(l.iter().map(|l| l.way).collect::<Vec<_>>(), vec![true, false, false]);
    }

    #[test]
    fn a_route_ending_in_a_split_or_not_all_there() {
        let (mut ds, n) = data(6);
        let a = way(&mut ds, &n, 10, &[0, 1]);
        let out = way(&mut ds, &n, 11, &[1, 2]);
        let back = way(&mut ds, &n, 12, &[2, 5, 1]);
        let on = way(&mut ds, &n, 13, &[2, 4]);
        let [out, back] = [out, back].map(|m| role(&mut ds, m, "forward"));
        let ra = route(&mut ds, 20, "route", vec![a, out, back]);
        let rb = route(&mut ds, 21, "route", vec![on]);
        let missing = Member { prim: Prim::Relation(ds.load_relation_ref(99)), role: Sym::EMPTY };
        let part = route(&mut ds, 22, "superroute", vec![ra, rb, missing]);
        ds.finish_load();
        let l = continuity(&ds, &[ra, rb]);
        assert!(l[1].up && l[1].brk == Break::None, "{l:?}");
        assert!(!continuity(&ds, &[part])[0].way);
        let with = |ds: &mut DataSet, id: i64, r: &str| {
            let m = role(ds, missing, r);
            let whole = route(ds, id, "route", vec![ra, rb, m]);
            continuity(ds, &[whole])[0].way
        };
        assert!(with(&mut ds, 30, "") && with(&mut ds, 31, "platform"));
        assert!(!with(&mut ds, 32, "main") && !with(&mut ds, 33, "alternative"));
        let (_, ends, _) = continuity_of(&ds, &[ra, missing, rb], false, &Look::live(&ds), &mut Routes::default(), &[]);
        assert_eq!(ends[0], Some((n[0], n[1])));
    }
}
