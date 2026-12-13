use mapache_core::{Command, DataSet, Edit, Member, NodeIdx, Prim, RelIdx, WayIdx};
use rustc_hash::{FxHashMap, FxHashSet};

pub fn is_restriction(ds: &DataSet, r: RelIdx) -> bool {
    ds.tag(Prim::Relation(r), "type").is_some_and(|t| t == "restriction" || t.starts_with("restriction:"))
}

pub fn is_from_via_to(ds: &DataSet, r: RelIdx) -> bool {
    is_restriction(ds, r) || ds.tag(Prim::Relation(r), "type") == Some("connectivity")
}

pub fn via_nodes(ds: &DataSet, r: RelIdx) -> FxHashSet<NodeIdx> {
    let mut out = FxHashSet::default();
    for m in &ds.relation(r).members {
        if ds.str(m.role) != "via" {
            continue;
        }
        match m.prim {
            Prim::Node(n) => {
                out.insert(n);
            }
            Prim::Way(w) => out.extend(ds.way(w).nodes.iter().copied()),
            Prim::Relation(_) => {}
        }
    }
    out
}

pub fn cut(ds: &mut DataSet, cmd: &mut Command, w: WayIdx, at: &FxHashSet<NodeIdx>) -> Vec<(WayIdx, Vec<NodeIdx>)> {
    let ns = ds.way(w).nodes.clone();
    let cuts: Vec<usize> = (1..ns.len().saturating_sub(1)).filter(|&i| at.contains(&ns[i])).collect();
    if cuts.is_empty() || ds.way(w).is_closed() {
        return vec![(w, ns)];
    }
    let mut bounds = vec![0];
    bounds.extend(&cuts);
    bounds.push(ns.len() - 1);
    let tags = mapache_core::Tags::from(ds.tags(Prim::Way(w)));
    let mut pieces = Vec::new();
    for (k, b) in bounds.windows(2).enumerate() {
        let nodes = ns[b[0]..=b[1]].to_vec();
        let id = if k == 0 {
            cmd.push(Edit::WayNodes { way: w, nodes: nodes.clone() });
            w
        } else {
            let nw = cmd.add_way(ds, nodes.clone());
            cmd.push(Edit::Tags { prim: Prim::Way(nw), tags: tags.clone() });
            nw
        };
        pieces.push((id, nodes));
    }
    pieces
}

#[derive(Default)]
pub struct Splitter {
    members: FxHashMap<RelIdx, Vec<Member>>,
    pieces: FxHashMap<WayIdx, Vec<(WayIdx, Vec<NodeIdx>)>>,
}

impl Splitter {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn pieces(&self, w: WayIdx) -> Option<&Vec<(WayIdx, Vec<NodeIdx>)>> {
        self.pieces.get(&w)
    }

    pub fn split(&mut self, ds: &mut DataSet, cmd: &mut Command, w: WayIdx, at: &FxHashSet<NodeIdx>) -> Vec<(WayIdx, Vec<NodeIdx>)> {
        if let Some(p) = self.pieces.get(&w) {
            return p.clone();
        }
        let pieces = cut(ds, cmd, w, at);
        if pieces.len() < 2 {
            return pieces;
        }
        for &r in ds.relations_of(Prim::Way(w)).to_vec().iter() {
            self.place(ds, r, w, &pieces);
        }
        self.pieces.insert(w, pieces.clone());
        pieces
    }

    pub fn place(&mut self, ds: &DataSet, r: RelIdx, w: WayIdx, pieces: &[(WayIdx, Vec<NodeIdx>)]) {
        let from_via_to = is_from_via_to(ds, r);
        let via = if from_via_to { via_nodes(ds, r) } else { FxHashSet::default() };
        let route = ds.tag(Prim::Relation(r), "type") == Some("route");
        let ends = |nodes: &[NodeIdx]| (nodes.first().copied(), nodes.last().copied());
        let (first, last) = (pieces.first().and_then(|p| p.1.first().copied()), pieces.last().and_then(|p| p.1.last().copied()));
        let list = self.members.entry(r).or_insert_with(|| ds.relation(r).members.clone()).clone();
        let way_ends = |m: &Member| -> Option<(Option<NodeIdx>, Option<NodeIdx>)> {
            let Prim::Way(x) = m.prim else { return None };
            if mapache_core::route_roles::place(ds.str(m.role)) {
                return None;
            }
            let split = self.pieces.values().flatten().find(|p| p.0 == x).map(|p| p.1.as_slice());
            Some(ends(split.unwrap_or(&ds.way(x).nodes)))
        };
        let backwards = |i: usize| -> bool {
            let touches = |e: (Option<NodeIdx>, Option<NodeIdx>), n: Option<NodeIdx>| n.is_some() && (e.0 == n || e.1 == n);
            if let Some(prev) = list[..i].iter().rev().find_map(way_ends) {
                if touches(prev, first) {
                    return false;
                }
                if touches(prev, last) {
                    return true;
                }
            }
            if let Some(next) = list[i + 1..].iter().find_map(way_ends) {
                return touches(next, first) && !touches(next, last);
            }
            false
        };
        let mut out = Vec::with_capacity(list.len() + pieces.len());
        for (i, m) in list.iter().enumerate() {
            if m.prim != Prim::Way(w) {
                out.push(*m);
                continue;
            }
            let role = ds.str(m.role);
            if from_via_to && (role == "from" || role == "to") {
                let keep = pieces.iter().find(|p| p.1.first().is_some_and(|n| via.contains(n)) || p.1.last().is_some_and(|n| via.contains(n))).map_or(w, |p| p.0);
                out.push(Member { prim: Prim::Way(keep), role: m.role });
            } else if route && backwards(i) {
                out.extend(pieces.iter().rev().map(|p| Member { prim: Prim::Way(p.0), role: m.role }));
            } else {
                out.extend(pieces.iter().map(|p| Member { prim: Prim::Way(p.0), role: m.role }));
            }
        }
        self.members.insert(r, out);
    }

    pub fn members_mut(&mut self, ds: &DataSet, r: RelIdx) -> &mut Vec<Member> {
        self.members.entry(r).or_insert_with(|| ds.relation(r).members.clone())
    }

    pub fn finish(self, ds: &DataSet, cmd: &mut Command) {
        let mut rels: Vec<_> = self.members.into_iter().collect();
        rels.sort_unstable_by_key(|x| x.0);
        for (r, members) in rels {
            if members != ds.relation(r).members {
                cmd.push(Edit::Members { rel: r, members });
            }
        }
    }
}
