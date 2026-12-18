use rustc_hash::FxHashSet;

use crate::dataset::{DataSet, NodeIdx, WayIdx};

#[derive(Debug, Default, PartialEq)]
pub struct Pieces {
    pub added: Vec<WayIdx>,
    pub forks: Vec<NodeIdx>,
}

pub fn connected(ds: &DataSet, from: &[WayIdx], same: impl Fn(WayIdx, WayIdx) -> bool) -> Pieces {
    let mut out = Pieces::default();
    let mut taken: FxHashSet<WayIdx> = from.iter().copied().filter(|&w| ds.is_live(crate::Prim::Way(w))).collect();
    let mut todo: Vec<(WayIdx, NodeIdx)> = Vec::new();
    for &w in &taken {
        let nodes = &ds.way(w).nodes;
        if let (Some(&a), Some(&b)) = (nodes.first(), nodes.last())
            && a != b
        {
            todo.extend([(w, a), (w, b)]);
        }
    }
    todo.sort_unstable();
    todo.reverse();
    let mut forks: FxHashSet<NodeIdx> = FxHashSet::default();
    while let Some((w, at)) = todo.pop() {
        let others: Vec<WayIdx> = ds.parent_ways(at).into_iter().filter(|&o| o != w && same(w, o)).collect();
        let joined = |o: WayIdx| {
            let nodes = &ds.way(o).nodes;
            nodes.first() == Some(&at) || nodes.last() == Some(&at)
        };
        if others.iter().any(|&o| taken.contains(&o) && joined(o)) {
            continue;
        }
        match others[..] {
            [o] if !taken.contains(&o) => {
                let nodes = &ds.way(o).nodes;
                let (first, last) = (nodes[0], nodes[nodes.len() - 1]);
                if (first == at || last == at) && first != last {
                    taken.insert(o);
                    out.added.push(o);
                    todo.push((o, if first == at { last } else { first }));
                }
            }
            [_, _, ..] if forks.insert(at) => out.forks.push(at),
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::Builder;

    fn stream(ds: &DataSet) -> impl Fn(WayIdx, WayIdx) -> bool + '_ {
        |a, b| {
            let (a, b) = (crate::Prim::Way(a), crate::Prim::Way(b));
            ds.tag(a, "waterway") == ds.tag(b, "waterway") && ds.tag(a, "name") == ds.tag(b, "name")
        }
    }

    #[test]
    fn a_line_in_pieces_is_followed_both_ways_whichever_way_drawn() {
        let mut b = Builder::new();
        let n: Vec<NodeIdx> = (0..6).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let s = [("waterway", "stream"), ("name", "Arroyo")];
        let w0 = b.way(&[n[0], n[1]], &s);
        let w1 = b.way(&[n[2], n[1]], &s);
        let w2 = b.way(&[n[2], n[3]], &s);
        let w3 = b.way(&[n[3], n[4], n[5]], &s);
        let far = b.point(1.0, 1.0);
        let other = b.way(&[n[5], far], &[("waterway", "stream"), ("name", "Otro")]);
        let ds = b.done();
        let p = connected(&ds, &[w1], stream(&ds));
        let mut got = p.added.clone();
        got.sort();
        assert_eq!(got, [w0, w2, w3]);
        assert!(p.forks.is_empty());
        assert!(!p.added.contains(&other));
    }

    #[test]
    fn it_stops_where_the_line_forks() {
        let mut b = Builder::new();
        let n: Vec<NodeIdx> = (0..4).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let s = [("waterway", "stream")];
        let w0 = b.way(&[n[0], n[1]], &s);
        let w1 = b.way(&[n[1], n[2]], &s);
        let w2 = b.way(&[n[2], n[3]], &s);
        let far = b.point(1.0, 0.0);
        let trib = b.way(&[n[2], far], &s);
        let ds = b.done();
        let p = connected(&ds, &[w0], stream(&ds));
        assert_eq!(p.added, [w1]);
        assert_eq!(p.forks, [n[2]]);
        assert!(!p.added.contains(&w2) && !p.added.contains(&trib));
        let p = connected(&ds, &[w1, w2], stream(&ds));
        assert_eq!(p.added, [w0]);
        assert!(p.forks.is_empty(), "the fork is resolved: {p:?}");
    }

    fn path(ds: &DataSet) -> impl Fn(WayIdx, WayIdx) -> bool + '_ {
        |a, b| ds.tag(crate::Prim::Way(a), "highway") == ds.tag(crate::Prim::Way(b), "highway")
    }

    #[test]
    fn a_way_passing_through_counts_for_a_fork_and_a_ring_ends() {
        let mut b = Builder::new();
        let n: Vec<NodeIdx> = (0..5).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let s = [("highway", "path")];
        let w0 = b.way(&[n[0], n[1]], &s);
        b.way(&[n[2], n[1], n[3]], &s);
        let ds = b.done();
        let p = connected(&ds, &[w0], path(&ds));
        assert!(p.added.is_empty() && p.forks.is_empty(), "{p:?}");
        let mut b = Builder::new();
        let n: Vec<NodeIdx> = (0..5).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let w0 = b.way(&[n[0], n[1]], &s);
        b.way(&[n[2], n[1], n[3]], &s);
        b.way(&[n[1], n[4]], &s);
        let ds = b.done();
        let p = connected(&ds, &[w0], path(&ds));
        assert!(p.added.is_empty(), "{p:?}");
        assert_eq!(p.forks, [n[1]]);
        let mut b = Builder::new();
        let n: Vec<NodeIdx> = (0..3).map(|i| b.point(i as f64 * 0.001, (i % 2) as f64 * 0.001)).collect();
        let r0 = b.way(&[n[0], n[1]], &s);
        let r1 = b.way(&[n[1], n[2]], &s);
        let r2 = b.way(&[n[2], n[0]], &s);
        let ds = b.done();
        let mut got = connected(&ds, &[r0], path(&ds)).added;
        got.sort();
        assert_eq!(got, [r1, r2]);
    }
}
