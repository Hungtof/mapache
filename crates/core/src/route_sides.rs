use rustc_hash::{FxHashMap, FxHashSet};

use crate::continuity::{route_ends, Break, Column, Fix, Link, Look, Routes};
use crate::{DataSet, Member, NodeIdx, Prim, RelIdx, Sym};

struct Piece {
    role: Sym,
    rows: Vec<usize>,
    start: Option<NodeIdx>,
    tip: Vec<NodeIdx>,
    ring: bool,
    nodes: FxHashSet<NodeIdx>,
}

impl Piece {
    fn ends(&self) -> Vec<NodeIdx> {
        let ends: Vec<NodeIdx> = self.start.into_iter().chain(self.tip.iter().copied().filter(|_| !self.ring)).collect();
        if ends.len() == 2 && ends[0] == ends[1] { Vec::new() } else { ends }
    }
}

pub(crate) fn with_sides(ds: &DataSet, members: &[Member], sides: &[usize], look: &Look, routes: &mut Routes, read: impl FnOnce(&[Member], &mut Routes) -> Column) -> Column {
    let (mut links, mut ends, tip) = without(members, sides, |main| read(main, routes));
    let pieces = pieces(ds, members, sides, look, routes, &mut links, &mut ends);
    let mut main_nodes = FxHashSet::default();
    let there = (0..members.len()).filter(|i| sides.binary_search(i).is_err()).all(|i| nodes_of(ds, members[i].prim, look, &mut main_nodes, &mut Vec::new()));
    if there && sides.iter().all(|&i| ends[i].is_some()) && !main_nodes.is_empty() {
        mark(ds, &main_nodes, &pieces, &mut links);
        joins(ds, members, sides, look, &main_nodes, &pieces, &mut links);
    }
    (links, ends, tip)
}

pub(crate) fn without(members: &[Member], out: &[usize], read: impl FnOnce(&[Member]) -> Column) -> Column {
    let main: Vec<usize> = (0..members.len()).filter(|i| out.binary_search(i).is_err()).collect();
    let main_members: Vec<Member> = main.iter().map(|&i| members[i]).collect();
    let (main_links, main_ends, tip) = read(&main_members);
    let mut links = vec![Link::default(); members.len()];
    let mut ends = vec![None; members.len()];
    for ((&i, mut l), e) in main.iter().zip(main_links).zip(main_ends) {
        at_members(&mut l, &main);
        (links[i], ends[i]) = (l, e);
    }
    let mut above = None;
    for &i in &main {
        if !links[i].way {
            continue;
        }
        if let Some(a) = above
            && links[i].joined_above()
        {
            for &s in out.iter().filter(|&&s| a < s && s < i) {
                links[s].pass = true;
            }
        }
        above = Some(i);
    }
    (links, ends, tip)
}

fn at_members(l: &mut Link, main: &[usize]) {
    if let Break::Midway { way, .. } = &mut l.brk {
        *way = main[*way];
    }
    match &mut l.fix {
        Some(Fix::Remove(ix)) => ix.iter_mut().for_each(|i| *i = main[*i]),
        Some(Fix::MoveHere(i) | Fix::Split { way: i, .. } | Fix::SetRole { member: i, .. }) => *i = main[*i],
        None => {}
    }
}

fn pieces(ds: &DataSet, members: &[Member], sides: &[usize], look: &Look, routes: &mut Routes, links: &mut [Link], ends: &mut [Option<(NodeIdx, NodeIdx)>]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    let mut last: Option<usize> = None;
    for &i in sides {
        let m = members[i];
        links[i].side = true;
        let (at, ring): (Vec<NodeIdx>, bool) = match m.prim {
            Prim::Way(w) => match (look.way)(w).filter(|n| n.len() >= 2) {
                Some(n) if n[0] == n[n.len() - 1] => (n.to_vec(), true),
                Some(n) => (vec![n[0], n[n.len() - 1]], false),
                None => continue,
            },
            Prim::Relation(r) => match route_ends(ds, r, look, routes, &[]) {
                Some(s) => {
                    links[i].inner = s.breaks;
                    (vec![s.start, s.end], s.start == s.end)
                }
                None => continue,
            },
            Prim::Node(_) => continue,
        };
        let (a, b) = (at[0], at[at.len() - 1]);
        ends[i] = Some((a, b));
        (links[i].way, links[i].closed) = (true, ring);
        let mut nodes = FxHashSet::default();
        nodes_of(ds, m.prim, look, &mut nodes, &mut Vec::new());
        let next_to = last.replace(i).is_some_and(|l| l + 1 == i);
        let joined = out.last_mut().filter(|p| next_to && p.role == m.role).and_then(|p| p.tip.iter().rev().copied().find(|t| at.contains(t)).map(|t| (p, t)));
        let Some((p, t)) = joined else {
            out.push(Piece { role: m.role, rows: vec![i], start: None, tip: at, ring, nodes });
            continue;
        };
        let before = *p.rows.last().expect("a row");
        if p.rows.len() == 1 && !p.ring {
            let (x, y) = ends[before].expect("read");
            links[before].dir = if t == y { 1 } else { -1 };
            p.start = Some(if t == y { x } else { y });
        }
        (links[before].down, links[i].up) = (true, true);
        if !ring {
            links[i].dir = if t == a { 1 } else { -1 };
        }
        p.tip = match ring {
            true => at,
            false => vec![if t == a { b } else { a }],
        };
        p.ring = ring;
        p.rows.push(i);
        p.nodes.extend(nodes);
    }
    out
}

fn nodes_of(ds: &DataSet, p: Prim, look: &Look, out: &mut FxHashSet<NodeIdx>, seen: &mut Vec<RelIdx>) -> bool {
    each_way(ds, p, look, seen, &mut |n| out.extend(n))
}

fn each_way(ds: &DataSet, p: Prim, look: &Look, seen: &mut Vec<RelIdx>, f: &mut dyn FnMut(&[NodeIdx])) -> bool {
    match p {
        Prim::Node(_) => true,
        Prim::Way(w) => match (look.way)(w) {
            Some(n) => {
                f(n);
                true
            }
            None => false,
        },
        Prim::Relation(r) => {
            let Some(members) = (look.relation)(r) else { return false };
            if seen.contains(&r) || !matches!(ds.tag(p, "type"), Some("route" | "superroute")) {
                return true;
            }
            seen.push(r);
            members.iter().filter(|m| !crate::route_roles::place(ds.str(m.role))).all(|m| each_way(ds, m.prim, look, seen, f))
        }
    }
}

fn joins(ds: &DataSet, members: &[Member], sides: &[usize], look: &Look, main: &FxHashSet<NodeIdx>, pieces: &[Piece], links: &mut [Link]) {
    let parts = parts(main, pieces);
    let shared = |n: &NodeIdx| parts[n] > 1;
    let steps = |rows: &mut dyn Iterator<Item = usize>| {
        let mut out: FxHashSet<(NodeIdx, NodeIdx)> = FxHashSet::default();
        for i in rows {
            each_way(ds, members[i].prim, look, &mut Vec::new(), &mut |n| {
                out.extend(n.windows(2).filter(|s| shared(&s[0]) || shared(&s[1])).map(|s| (s[0].min(s[1]), s[0].max(s[1]))));
            });
        }
        out
    };
    let of_main = steps(&mut (0..members.len()).filter(|i| sides.binary_search(i).is_err() && !crate::route_roles::place(ds.str(members[*i].role))));
    let of_pieces: Vec<_> = pieces.iter().map(|p| steps(&mut p.rows.iter().copied())).collect();
    let mut taken: FxHashMap<(NodeIdx, NodeIdx), usize> = FxHashMap::default();
    for s in of_pieces.iter().chain([&of_main]).flatten() {
        *taken.entry(*s).or_default() += 1;
    }
    for (p, own) in pieces.iter().zip(&of_pieces) {
        let mut at: Vec<NodeIdx> = own.iter().filter(|s| taken[s] == 1).flat_map(|s| [s.0, s.1]).filter(shared).collect();
        at.sort_unstable();
        at.dedup();
        for &i in &p.rows {
            links[i].joins.clone_from(&at);
        }
    }
}

fn parts(main: &FxHashSet<NodeIdx>, pieces: &[Piece]) -> FxHashMap<NodeIdx, usize> {
    let mut parts: FxHashMap<NodeIdx, usize> = main.iter().map(|&n| (n, 1)).collect();
    for n in pieces.iter().flat_map(|p| &p.nodes) {
        *parts.entry(*n).or_default() += 1;
    }
    parts
}

fn mark(ds: &DataSet, main: &FxHashSet<NodeIdx>, pieces: &[Piece], links: &mut [Link]) {
    let parts = parts(main, pieces);
    let mut reached = main.clone();
    let mut left: Vec<&Piece> = pieces.iter().collect();
    let spread = |reached: &mut FxHashSet<NodeIdx>, left: &mut Vec<&Piece>| loop {
        let before = left.len();
        left.retain(|p| {
            let on = p.nodes.iter().any(|n| reached.contains(n));
            if on {
                reached.extend(&p.nodes);
            }
            !on
        });
        if left.len() == before {
            break;
        }
    };
    spread(&mut reached, &mut left);
    let joined = reached;
    while !left.is_empty() {
        let mut together = left.clone();
        let mut reached = left.remove(0).nodes.clone();
        spread(&mut reached, &mut left);
        together.retain(|p| !left.iter().any(|q| std::ptr::eq(*p, *q)));
        let gap = |p: &&Piece| {
            let ends = if p.ends().is_empty() { p.nodes.iter().copied().collect() } else { p.ends() };
            nearest(ds, &ends, joined.iter().copied()).map(|g| (p.rows[0], g))
        };
        if let Some((row, (from, to, meters))) = together.iter().filter_map(gap).min_by(|a, b| a.1.2.total_cmp(&b.1.2)) {
            links[row].brk = Break::Gap { from, to, meters };
        }
        for &i in together.iter().flat_map(|p| &p.rows) {
            links[i].apart = true;
        }
    }
    for p in pieces.iter().filter(|p| ds.str(p.role) == "alternative") {
        if links[p.rows[0]].apart {
            continue;
        }
        let loose: Vec<NodeIdx> = p.ends().into_iter().filter(|n| parts[n] < 2).collect();
        let others = joined.iter().copied().filter(|n| !p.nodes.contains(n) || parts[n] > 1);
        if let Some((from, to, meters)) = nearest(ds, &loose, others) {
            links[p.rows[0]].brk = Break::Loose { from, to, meters };
        }
    }
}

fn nearest(ds: &DataSet, ends: &[NodeIdx], to: impl Iterator<Item = NodeIdx> + Clone) -> Option<(NodeIdx, NodeIdx, f64)> {
    let placed = |n: &NodeIdx| ds.is_placed(*n);
    let pair = |&e: &NodeIdx| {
        let flat = crate::geodesy::Flat::new(ds.coord(e));
        let off = |n: NodeIdx| {
            let [x, y] = flat.to_xy(ds.coord(n));
            x * x + y * y
        };
        let n = to.clone().filter(placed).map(|n| (off(n), n)).min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))?.1;
        Some((n, e, crate::measure::distance(ds.coord(n), ds.coord(e))))
    };
    ends.iter().filter(|&n| placed(n)).filter_map(pair).min_by(|a, b| a.2.total_cmp(&b.2).then(a.1.cmp(&b.1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::continuity::{continuity, route_span};
    use crate::testkit::Builder;

    fn points(b: &mut Builder) -> Vec<NodeIdx> {
        (0..20).map(|i| b.point(f64::from(i / 10) * 0.001, f64::from(i % 10) * 0.001)).collect()
    }

    fn way(b: &mut Builder, p: &[NodeIdx], nodes: &[usize]) -> Prim {
        Prim::Way(b.way(&nodes.iter().map(|&i| p[i]).collect::<Vec<_>>(), &[]))
    }

    const ROUTE: [(&str, &str); 2] = [("type", "route"), ("route", "hiking")];

    #[test]
    fn side_pieces_join_anywhere_and_leave_the_main_line_whole() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let m1 = way(&mut b, &p, &[0, 1, 2]);
        let m2 = way(&mut b, &p, &[2, 3, 4]);
        let a1 = way(&mut b, &p, &[1, 11]);
        let a2 = way(&mut b, &p, &[12, 11]);
        let c = way(&mut b, &p, &[14, 4]);
        let x = way(&mut b, &p, &[3, 13]);
        let on = way(&mut b, &p, &[12, 18]);
        let r = b.rel(&[(m1, ""), (x, "excursion"), (x, "excursion"), (m2, "main"), (a1, "approach"), (a2, "approach"), (c, "connection"), (on, "approach")], &ROUTE);
        let ds = b.done();
        let l = continuity(&ds, &ds.relation(r).members);
        assert!(l.iter().all(|l| l.way && !l.marked()), "{l:?}");
        assert_eq!(l.iter().map(|l| l.side).collect::<Vec<_>>(), [false, true, true, false, true, true, true, true]);
        assert!(l[0].down && l[3].up && l[1].pass && l[2].pass && !l[4].pass);
        assert!(!l[4].up && l[4].down && l[5].up && !l[5].down && !l[6].up);
        assert_eq!([l[4].dir, l[5].dir, l[6].dir], [1, -1, 0]);
        let joins = |i: usize| l[i].joins.clone();
        assert!(joins(0).is_empty() && joins(3).is_empty());
        assert_eq!([joins(1), joins(2)], [[p[3]], [p[3]]]);
        assert_eq!([joins(4), joins(5)], [[p[1], p[12]], [p[1], p[12]]]);
        assert_eq!([joins(6), joins(7)], [[p[4]], [p[12]]]);
        let s = route_span(&ds, r).expect("all there");
        assert_eq!((s.start, s.end, s.breaks), (p[0], p[4], 0));
    }

    #[test]
    fn a_piece_along_the_main_line_joins_where_they_part() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let m = [way(&mut b, &p, &[0, 1, 2]), way(&mut b, &p, &[2, 3, 4, 5])];
        let along = way(&mut b, &p, &[1, 2, 3]);
        let off = way(&mut b, &p, &[3, 13, 14, 5]);
        let short = way(&mut b, &p, &[0, 4]);
        let same = way(&mut b, &p, &[4, 5]);
        let r = b.rel(&[(m[0], ""), (m[1], ""), (along, "alternative"), (off, "alternative"), (short, "excursion"), (same, "connection")], &ROUTE);
        let ds = b.done();
        let l = continuity(&ds, &ds.relation(r).members);
        assert_eq!([&l[2].joins, &l[3].joins, &l[4].joins], [&[p[3], p[5]], &[p[3], p[5]], &[p[0], p[4]]]);
        assert!(l[5].joins.is_empty());
    }

    #[test]
    fn a_side_piece_apart_is_a_gap_from_the_nearest_node_of_the_route() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let m1 = way(&mut b, &p, &[0, 1, 2]);
        let m2 = way(&mut b, &p, &[2, 3, 4]);
        let apart = way(&mut b, &p, &[18, 15, 11]);
        let on = way(&mut b, &p, &[18, 19]);
        let r = b.rel(&[(m1, ""), (m2, ""), (apart, "approach"), (on, "connection")], &ROUTE);
        let ds = b.done();
        let l = continuity(&ds, &ds.relation(r).members);
        assert!(matches!(l[2].brk, Break::Gap { from, to, meters } if from == p[1] && to == p[11] && (meters - 110.6).abs() < 0.5), "{:?}", l[2].brk);
        assert!(l[2].broken() && l[2].fix.is_none() && !l[3].marked());
        assert_eq!(route_span(&ds, r).expect("all there").breaks, 1);
    }

    #[test]
    fn pieces_apart_together_are_one_gap_from_the_nearest_of_them() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let main = way(&mut b, &p, &[0, 1, 2]);
        let far = way(&mut b, &p, &[17, 19]);
        let near = way(&mut b, &p, &[17, 12]);
        let r = b.rel(&[(main, ""), (far, "approach"), (near, "connection")], &ROUTE);
        let ds = b.done();
        let l = continuity(&ds, &ds.relation(r).members);
        assert!(!l[1].marked(), "{:?}", l[1].brk);
        assert!(matches!(l[2].brk, Break::Gap { from, to, .. } if from == p[2] && to == p[12]), "{:?}", l[2].brk);
    }

    #[test]
    fn an_alternative_loose_at_one_end_is_no_break() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let main = way(&mut b, &p, &[0, 1, 2, 3, 4]);
        let whole = way(&mut b, &p, &[1, 11, 12, 2]);
        let loose = way(&mut b, &p, &[3, 13, 15]);
        let approach = way(&mut b, &p, &[0, 10]);
        let r = b.rel(&[(main, ""), (whole, "alternative"), (loose, "alternative"), (approach, "approach")], &ROUTE);
        let ds = b.done();
        let l = continuity(&ds, &ds.relation(r).members);
        assert!(!l[1].marked() && !l[3].marked());
        assert!(matches!(l[2].brk, Break::Loose { from, to, .. } if from == p[4] && to == p[15]), "{:?}", l[2].brk);
        assert!(!l[2].broken());
        assert_eq!(route_span(&ds, r).expect("all there").breaks, 0);
    }

    #[test]
    fn the_main_line_keeps_its_gaps_and_fixes() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let a = way(&mut b, &p, &[0, 1]);
        let alt = way(&mut b, &p, &[0, 10, 1]);
        let late = way(&mut b, &p, &[3, 4]);
        let between = way(&mut b, &p, &[1, 2, 3]);
        let r = b.rel(&[(a, ""), (alt, "alternative"), (late, ""), (between, "")], &ROUTE);
        let dead = way(&mut b, &p, &[1, 11]);
        let r2 = b.rel(&[(a, ""), (alt, "approach"), (dead, ""), (between, "")], &ROUTE);
        let r3 = b.rel(&[(a, "approach"), (late, "approach")], &ROUTE);
        let ds = b.done();
        let l = continuity(&ds, &ds.relation(r).members);
        assert!(matches!(l[2].brk, Break::Gap { from, to, .. } if from == p[1] && to == p[3]), "{:?}", l[2].brk);
        assert_eq!(l[2].fix, Some(Fix::MoveHere(3)));
        assert!(!l[1].pass && !l[1].marked());
        let l = continuity(&ds, &ds.relation(r2).members);
        assert_eq!(l[2].fix, Some(Fix::Remove(vec![2])));
        let l = continuity(&ds, &ds.relation(r3).members);
        assert!(!l[1].side && matches!(l[1].brk, Break::Gap { .. }));
    }

    #[test]
    fn places_by_a_route_are_not_in_its_line() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let m1 = way(&mut b, &p, &[0, 1, 2]);
        let m2 = way(&mut b, &p, &[2, 3, 4]);
        let parking = way(&mut b, &p, &[15, 16, 17, 15]);
        let platform = way(&mut b, &p, &[11, 12]);
        let touching = way(&mut b, &p, &[13, 3]);
        let alt = way(&mut b, &p, &[1, 12, 3]);
        let missing = Prim::Way(b.ds.load_way_ref(9999));
        let r = b.rel(&[(platform, "platform_entry_only"), (m1, ""), (parking, "station"), (m2, ""), (parking, "parking"), (touching, "trailhead"), (alt, "alternative"), (missing, "parking")], &ROUTE);
        let late = way(&mut b, &p, &[4, 5]);
        let r2 = b.rel(&[(parking, "parking"), (m1, ""), (parking, "parking"), (late, ""), (m2, "")], &ROUTE);
        let r3 = b.rel(&[(m1, "north"), (late, "north")], &ROUTE);
        let ds = b.done();
        let l = continuity(&ds, &ds.relation(r).members);
        assert!(l.iter().all(|l| !l.marked()), "{l:?}");
        assert_eq!(l.iter().map(|l| l.way).collect::<Vec<_>>(), [false, true, false, true, false, false, true, false]);
        assert!(l[1].down && l[3].up && l[2].pass && !l[0].pass && !l[4].pass && l[6].side);
        let s = route_span(&ds, r).expect("its line is all there");
        assert_eq!((s.start, s.end, s.breaks), (p[0], p[4], 0));
        let l = continuity(&ds, &ds.relation(r2).members);
        assert!(matches!(l[3].brk, Break::Gap { from, to, .. } if from == p[2] && to == p[4]), "{:?}", l[3].brk);
        assert_eq!(l[3].fix, Some(Fix::MoveHere(4)));
        assert!(matches!(continuity(&ds, &ds.relation(r3).members)[1].brk, Break::Gap { .. }));
    }

    #[test]
    fn the_lines_on_the_right_go_by_places_among_their_rows() {
        use crate::continuity::{Lane, RingPart::{First, Last, Middle}};
        let mut b = Builder::new();
        let p = points(&mut b);
        let parking = way(&mut b, &p, &[18, 19, 8, 18]);
        let spot = (parking, "parking");
        let [w01, w12, w23, w20, w11, w12b] = [&[0, 1][..], &[1, 2], &[2, 3], &[2, 0], &[1, 11], &[11, 12]].map(|n| way(&mut b, &p, n));
        let ring = b.rel(&[(w01, ""), spot, (w12, ""), (w20, ""), spot], &ROUTE);
        let side = b.rel(&[(w01, ""), (w12, ""), (w11, "approach"), spot, (w12b, "approach"), spot, (w23, "approach")], &ROUTE);
        let branch = b.rel(&[(w01, ""), (w11, ""), spot, (w12b, ""), (w12, ""), (w23, "")], &ROUTE);
        let back = way(&mut b, &p, &[2, 12, 1]);
        let lanes = b.rel(&[(w01, ""), spot, (w12, "forward"), spot, (back, "forward"), spot, (w23, "")], &ROUTE);
        let stop = (Prim::Node(p[9]), "stop");
        let side_stops = b.rel(&[(w01, ""), (w12, ""), (w11, "approach"), stop, (w12b, "approach"), (w23, "")], &ROUTE);
        let branch_stops = b.rel(&[(w01, ""), (w11, ""), stop, (w12b, ""), (w12, ""), stop, (w23, "")], &ROUTE);
        let lane_stops = b.rel(&[(w01, ""), (w12, "forward"), stop, (back, "forward"), stop, (w23, "")], &ROUTE);
        let ring_stops = b.rel(&[(w01, "forward"), stop, (w12, "forward"), (w20, "forward")], &ROUTE);
        let gap_stop = b.rel(&[(w01, "forward"), stop, (w23, "forward")], &ROUTE);
        let ds = b.done();
        let read = |r: RelIdx| continuity(&ds, &ds.relation(r).members);
        let right = |l: &[Link]| l.iter().map(|l| l.pass_right).collect::<Vec<_>>();
        let l = read(ring);
        assert_eq!(l.iter().map(|l| l.ring).collect::<Vec<_>>(), [Some(First), Some(Middle), Some(Middle), Some(Last), None]);
        assert_eq!((right(&l), l[1].pass), (vec![false; 5], true));
        let l = read(side);
        assert!(l[4].up && !l[6].up);
        assert_eq!(right(&l), [false, false, false, true, false, false, false]);
        assert!(!l[3].pass && !l[5].pass && l.iter().all(|l| l.ring.is_none()));
        let l = read(branch);
        assert!(l[1].branch && l[3].branch && l[2].pass, "{l:?}");
        assert_eq!(right(&l), [false, false, true, false, false, false]);
        let l = read(lanes);
        assert_eq!([l[2].lane, l[4].lane], [Lane::Out, Lane::Back]);
        assert_eq!(right(&l), [false, false, false, true, false, false, false]);
        assert!(l[1].pass && l[3].pass && l[5].pass);
        for (r, right_at, pass_at) in [(side_stops, vec![3], vec![3]), (branch_stops, vec![2], vec![2, 5]), (lane_stops, vec![2], vec![2, 4]), (ring_stops, vec![], vec![1])] {
            let l = read(r);
            let at = |on: &dyn Fn(&Link) -> bool| (0..l.len()).filter(|&i| !l[i].way && on(&l[i])).collect::<Vec<_>>();
            assert_eq!((at(&|l| l.pass_right), at(&|l| l.pass)), (right_at, pass_at), "{l:?}");
        }
        assert_eq!(read(ring_stops)[1].ring, Some(Middle));
        assert!(read(gap_stop).iter().all(|l| !l.pass && !l.pass_right));
    }

    #[test]
    fn nothing_is_said_of_side_pieces_while_members_are_missing() {
        let mut b = Builder::new();
        let p = points(&mut b);
        let main = way(&mut b, &p, &[0, 1]);
        let apart = way(&mut b, &p, &[15, 16]);
        let missing = Prim::Way(b.ds.load_way_ref(9999));
        let r = b.rel(&[(main, ""), (missing, ""), (apart, "approach")], &ROUTE);
        let part = b.rel(&[(missing, "")], &ROUTE);
        let top = b.rel(&[(main, ""), (Prim::Relation(part), ""), (apart, "approach")], &[("type", "superroute")]);
        let ds = b.done();
        for r in [r, top] {
            let l = continuity(&ds, &ds.relation(r).members);
            assert!(l[2].side && !l[2].marked(), "{:?}", l[2]);
        }
    }
}
