use std::cmp::Reverse;
use std::collections::BinaryHeap;

use mapache_core::{Command, DataSet, Edit, LatLon, Member, NodeIdx, Prim, RelIdx, WayIdx};
use rustc_hash::{FxHashMap, FxHashSet};

use crate::route::{self, Dir};

#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    pub way: WayIdx,
    pub nodes: Vec<NodeIdx>,
}

pub fn shortest(ds: &DataSet, mode: &str, start: NodeIdx, goal: &dyn Fn(NodeIdx) -> bool, max_m: f64) -> Option<Vec<Stretch>> {
    shortest_from(ds, mode, &[(start, 0.0)], goal, max_m)
}

pub fn shortest_from(ds: &DataSet, mode: &str, starts: &[(NodeIdx, f64)], goal: &dyn Fn(NodeIdx) -> bool, max_m: f64) -> Option<Vec<Stretch>> {
    search(ds, mode, starts, goal, &|_| false, max_m, false)
}

pub fn shortest_avoiding(ds: &DataSet, mode: &str, starts: &[(NodeIdx, f64)], goal: &dyn Fn(NodeIdx) -> bool, avoid: &dyn Fn(NodeIdx) -> bool, max_m: f64) -> Option<Vec<Stretch>> {
    search(ds, mode, starts, goal, avoid, max_m, false)
}

pub fn shortest_to(ds: &DataSet, mode: &str, ends: &[(NodeIdx, f64)], goal: &dyn Fn(NodeIdx) -> bool, avoid: &dyn Fn(NodeIdx) -> bool, max_m: f64) -> Option<Vec<Stretch>> {
    let mut path = search(ds, mode, ends, goal, avoid, max_m, true)?;
    path.reverse();
    for s in &mut path {
        s.nodes.reverse();
    }
    Some(path)
}

fn search(ds: &DataSet, mode: &str, starts: &[(NodeIdx, f64)], goal: &dyn Fn(NodeIdx) -> bool, avoid: &dyn Fn(NodeIdx) -> bool, max_m: f64, back: bool) -> Option<Vec<Stretch>> {
    let mut dist: FxHashMap<NodeIdx, f64> = FxHashMap::default();
    let mut prev: FxHashMap<NodeIdx, (NodeIdx, WayIdx)> = FxHashMap::default();
    let mut heap = BinaryHeap::new();
    let mut drivable: FxHashMap<(WayIdx, bool), bool> = FxHashMap::default();
    for &(n, cost) in starts {
        if cost < dist.get(&n).copied().unwrap_or(f64::INFINITY) {
            dist.insert(n, cost);
            heap.push(Reverse(((cost * 1000.0) as u64, n)));
        }
    }
    let mut found = None;
    let mut explored = 0usize;
    while let Some(Reverse((mm, n))) = heap.pop() {
        let d = mm as f64 / 1000.0;
        if d > dist.get(&n).copied().unwrap_or(f64::INFINITY) + 1e-6 {
            continue;
        }
        if goal(n) {
            found = Some(n);
            break;
        }
        explored += 1;
        if explored > 400_000 || d > max_m {
            break;
        }
        for w in ds.parent_ways(n) {
            if !ds.is_live(Prim::Way(w)) {
                continue;
            }
            let ns = &ds.way(w).nodes;
            for i in (0..ns.len()).filter(|&i| ns[i] == n) {
                for (j, fwd) in [(i + 1, true), (i.wrapping_sub(1), false)] {
                    let Some(&m) = ns.get(j) else { continue };
                    let sense = fwd != back;
                    if m == n || (avoid(m) && !goal(m)) || !*drivable.entry((w, sense)).or_insert_with(|| route::can_drive(ds, w, mode, sense)) {
                        continue;
                    }
                    let nd = d + route::dist_m(ds.coord(n), ds.coord(m));
                    if nd < dist.get(&m).copied().unwrap_or(f64::INFINITY) {
                        dist.insert(m, nd);
                        prev.insert(m, (n, w));
                        heap.push(Reverse(((nd * 1000.0) as u64, m)));
                    }
                }
            }
        }
    }
    let end = found?;
    let mut steps: Vec<(NodeIdx, NodeIdx, WayIdx)> = Vec::new();
    let mut cur = end;
    while let Some(&(p, w)) = prev.get(&cur) {
        steps.push((p, cur, w));
        cur = p;
    }
    steps.reverse();
    let mut out: Vec<Stretch> = Vec::new();
    for (a, b, w) in steps {
        match out.last_mut() {
            Some(s) if s.way == w && s.nodes.last() == Some(&a) && !(ds.way(w).is_closed() && s.nodes.len() >= ds.way(w).nodes.len()) => s.nodes.push(b),
            _ => out.push(Stretch { way: w, nodes: vec![a, b] }),
        }
    }
    Some(out)
}

pub struct Planner<'a> {
    ds: &'a mut DataSet,
    pub cmd: Command,
    members: FxHashMap<RelIdx, Vec<(Member, Option<usize>)>>,
    split: FxHashMap<WayIdx, Vec<(WayIdx, Vec<NodeIdx>)>>,
}

impl<'a> Planner<'a> {
    pub fn new(ds: &'a mut DataSet, name: &str) -> Self {
        Planner { ds, cmd: Command::new(name), members: FxHashMap::default(), split: FxHashMap::default() }
    }

    pub fn ds(&self) -> &DataSet {
        self.ds
    }

    fn members_mut(&mut self, r: RelIdx) -> &mut Vec<(Member, Option<usize>)> {
        let ds = &*self.ds;
        self.members.entry(r).or_insert_with(|| ds.relation(r).members.iter().enumerate().map(|(i, m)| (*m, Some(i))).collect())
    }

    fn split_way(&mut self, w: WayIdx, at: &FxHashSet<NodeIdx>) -> Result<Vec<(WayIdx, Vec<NodeIdx>)>, String> {
        if self.split.contains_key(&w) {
            return Err("a way would be split twice; fill the gaps one at a time".into());
        }
        let pieces = mapache_tools::topology::split::cut(self.ds, &mut self.cmd, w, at);
        if pieces.len() < 2 {
            return Ok(pieces);
        }
        let rels: Vec<RelIdx> = self.ds.relations_of(Prim::Way(w)).to_vec();
        for r in rels {
            let backwards: FxHashSet<usize> = if route::is_route(self.ds, r) {
                route::analyze(self.ds, r).ways.iter().filter(|x| x.1 == w && x.2 == Dir::Backward).map(|x| x.0).collect()
            } else {
                FxHashSet::default()
            };
            let from_via_to = mapache_core::restriction::is_from_via_to(self.ds, r);
            let via = if from_via_to { mapache_core::restriction::via_nodes(self.ds, r) } else { FxHashSet::default() };
            let at_via = pieces.iter().find(|p| p.1.first().is_some_and(|n| via.contains(n)) || p.1.last().is_some_and(|n| via.contains(n))).map_or(w, |p| p.0);
            let roles: Vec<mapache_core::Sym> = self.members_mut(r).iter().map(|(m, _)| m.role).collect();
            let roles: Vec<bool> = roles.into_iter().map(|role| from_via_to && matches!(self.ds.str(role), "from" | "to")).collect();
            let list = self.members_mut(r);
            let mut out = Vec::with_capacity(list.len() + pieces.len());
            for (i, &(m, orig)) in list.iter().enumerate() {
                if m.prim != Prim::Way(w) {
                    out.push((m, orig));
                    continue;
                }
                if roles[i] {
                    out.push((Member { prim: Prim::Way(at_via), role: m.role }, orig));
                    continue;
                }
                let mut ps: Vec<WayIdx> = pieces.iter().map(|p| p.0).collect();
                if orig.is_some_and(|i| backwards.contains(&i)) {
                    ps.reverse();
                }
                out.extend(ps.into_iter().map(|p| (Member { prim: Prim::Way(p), role: m.role }, orig)));
            }
            *list = out;
        }
        self.split.insert(w, pieces.clone());
        Ok(pieces)
    }

    pub fn take(&mut self, s: &Stretch) -> Result<Vec<WayIdx>, String> {
        let w = s.way;
        if self.ds.way(w).is_closed() {
            return Ok(vec![w]);
        }
        let (a, b) = (s.nodes[0], *s.nodes.last().unwrap());
        let at: FxHashSet<NodeIdx> = [a, b].into_iter().collect();
        let pieces = match self.split.get(&w) {
            Some(p) => p.clone(),
            None => self.split_way(w, &at)?,
        };
        let pos = |n: NodeIdx| pieces.iter().position(|p| p.1[0] == n).or_else(|| pieces.iter().position(|p| *p.1.last().unwrap() == n).map(|i| i + 1));
        let (Some(pa), Some(pb)) = (pos(a), pos(b)) else {
            return Err("a way would be split twice; fill the gaps one at a time".into());
        };
        let (lo, hi, back) = if pa <= pb { (pa, pb, false) } else { (pb, pa, true) };
        let mut ids: Vec<WayIdx> = pieces[lo..hi].iter().map(|p| p.0).collect();
        if back {
            ids.reverse();
        }
        Ok(ids)
    }

    pub fn insert(&mut self, r: RelIdx, after: Option<usize>, ways: &[WayIdx]) {
        let role = self.ds.intern("");
        let new: Vec<(Member, Option<usize>)> = ways.iter().map(|&w| (Member { prim: Prim::Way(w), role }, None)).collect();
        let list = self.members_mut(r);
        let at = match after {
            Some(k) => list.iter().rposition(|x| x.1 == Some(k)).map_or(list.len(), |i| i + 1),
            None => list.len(),
        };
        list.splice(at..at, new);
    }

    pub fn keep_piece(&mut self, r: RelIdx, orig: usize, keep: WayIdx) {
        self.members_mut(r).retain(|x| x.1 != Some(orig) || x.0.prim == Prim::Way(keep));
    }

    pub fn insert_member(&mut self, r: RelIdx, before: usize, m: Member) {
        let list = self.members_mut(r);
        let at = list.iter().position(|x| x.1.is_some_and(|i| i >= before)).unwrap_or(list.len());
        list.insert(at, (m, None));
    }

    pub fn finish(mut self) -> Command {
        let mut rels: Vec<RelIdx> = self.members.keys().copied().collect();
        rels.sort_unstable();
        for r in rels {
            let members: Vec<Member> = self.members[&r].iter().map(|x| x.0).collect();
            if members != self.ds.relation(r).members {
                self.cmd.push(Edit::Members { rel: r, members });
            }
        }
        self.cmd
    }

    pub fn split_pieces(&self, w: WayIdx) -> Option<&Vec<(WayIdx, Vec<NodeIdx>)>> {
        self.split.get(&w)
    }

    pub fn split_now(&mut self, w: WayIdx, at: NodeIdx) -> Result<Vec<(WayIdx, Vec<NodeIdx>)>, String> {
        self.split_way(w, &[at].into_iter().collect())
    }

    pub fn split_at(&mut self, w: WayIdx, at: &[NodeIdx]) -> Result<Vec<(WayIdx, Vec<NodeIdx>)>, String> {
        self.split_way(w, &at.iter().copied().collect())
    }

    pub fn retain(&mut self, r: RelIdx, keep: impl Fn(&Member) -> bool) {
        self.members_mut(r).retain(|x| keep(&x.0));
    }

    pub fn insert_by(&mut self, r: RelIdx, anchor: WayIdx, after: bool, ways: &[WayIdx]) {
        let role = self.ds.intern("");
        let new: Vec<(Member, Option<usize>)> = ways.iter().map(|&w| (Member { prim: Prim::Way(w), role }, None)).collect();
        let list = self.members_mut(r);
        let at = list.iter().position(|x| x.0.prim == Prim::Way(anchor)).map_or(list.len(), |i| i + after as usize);
        list.splice(at..at, new);
    }
}

pub fn reach(a: LatLon, b: LatLon) -> f64 {
    (route::dist_m(a, b) * 4.0).max(1000.0)
}
