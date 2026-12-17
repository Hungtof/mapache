use mapache_core::{route_roles, DataSet, Member, Prim};

pub fn shifted(n: usize, sel: &[usize], up: bool) -> Option<Vec<usize>> {
    let mut picked = vec![false; n];
    for &i in sel.iter().filter(|&&i| i < n) {
        picked[i] = true;
    }
    let end = if up { 0 } else { n.checked_sub(1)? };
    if !picked.contains(&true) || picked[end] {
        return None;
    }
    let mut order: Vec<usize> = (0..n).collect();
    let steps: Box<dyn Iterator<Item = usize>> = if up { Box::new(1..n) } else { Box::new((0..n - 1).rev()) };
    for i in steps {
        let j = if up { i - 1 } else { i + 1 };
        if picked[i] && !picked[j] {
            order.swap(i, j);
            picked.swap(i, j);
        }
    }
    Some(order)
}

pub fn reversed(ds: &DataSet, members: &[Member], sel: &[usize]) -> Vec<usize> {
    let n = members.len();
    let slots: Vec<usize> = if sel.is_empty() {
        (0..n).collect()
    } else {
        let mut s: Vec<usize> = sel.iter().copied().filter(|&i| i < n).collect();
        s.sort_unstable();
        s.dedup();
        s
    };
    let mut order: Vec<usize> = (0..n).collect();
    for stops in [true, false] {
        let mine: Vec<usize> = slots.iter().copied().filter(|&i| crate::relations::stop_or_platform(ds.str(members[i].role)) == stops).collect();
        let mut groups: Vec<Vec<usize>> = if stops {
            let list: Vec<(Prim, bool)> = mine.iter().map(|&i| (members[i].prim, ds.str(members[i].role).starts_with("stop"))).collect();
            route_roles::stop_groups(ds, &list).into_iter().map(|g| g.items.iter().map(|&k| mine[k]).collect()).collect()
        } else {
            Vec::new()
        };
        if !stops || (groups.len() == 1 && mine.len() == slots.len()) {
            groups = mine.iter().map(|&i| vec![i]).collect();
        }
        for (&slot, i) in mine.iter().zip(groups.iter().rev().flatten()) {
            order[slot] = *i;
        }
    }
    order
}

pub fn to_end(n: usize, sel: &[usize], top: bool) -> Vec<usize> {
    let mut picked = vec![false; n];
    for &i in sel.iter().filter(|&&i| i < n) {
        picked[i] = true;
    }
    let (chosen, rest): (Vec<usize>, Vec<usize>) = (0..n).partition(|&i| picked[i]);
    if top { [chosen, rest].concat() } else { [rest, chosen].concat() }
}

pub fn moved_to(n: usize, sel: &[usize], to: usize) -> Vec<usize> {
    let mut picked = vec![false; n];
    for &i in sel.iter().filter(|&&i| i < n) {
        picked[i] = true;
    }
    let (chosen, mut rest): (Vec<usize>, Vec<usize>) = (0..n).partition(|&i| picked[i]);
    let to = to.min(rest.len());
    rest.splice(to..to, chosen);
    rest
}

pub fn apply(members: &[Member], order: &[usize]) -> Vec<Member> {
    order.iter().map(|&i| members[i]).collect()
}

pub fn positions(order: &[usize]) -> Vec<usize> {
    let mut at = vec![0; order.len()];
    for (new, &old) in order.iter().enumerate() {
        at[old] = new;
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::Prim;

    #[test]
    fn moved_together_to_a_place_of_the_rest() {
        assert_eq!(moved_to(5, &[3, 1], 2), [0, 2, 1, 3, 4]);
        assert_eq!(moved_to(3, &[0], 9), [1, 2, 0]);
        assert_eq!(moved_to(3, &[1], 1), [0, 1, 2], "where it was");
    }

    #[test]
    fn blocks_move_one_place_keeping_the_room_between() {
        assert_eq!(shifted(6, &[1, 3, 4], true), Some(vec![1, 0, 3, 4, 2, 5]));
        assert_eq!(shifted(6, &[1, 3, 4], false), Some(vec![0, 2, 1, 5, 3, 4]));
        assert_eq!(shifted(6, &[0, 3], true), None, "a block at the top already");
        assert_eq!(shifted(6, &[5], false), None);
        assert_eq!(shifted(6, &[], true), None);
        let at = positions(&shifted(6, &[1, 3, 4], true).unwrap());
        assert_eq!([at[1], at[3], at[4]], [0, 2, 3], "the selection follows");
    }

    #[test]
    fn to_the_top_or_the_bottom_in_order() {
        assert_eq!(to_end(5, &[3, 1], true), [1, 3, 0, 2, 4]);
        assert_eq!(to_end(5, &[3, 1], false), [0, 2, 4, 1, 3]);
    }

    #[test]
    fn reversed_in_their_slots_stops_apart() {
        let mut b = mapache_core::testkit::Builder::new();
        let n: Vec<_> = (0..5).map(|i| b.node(0.0, i as f64 * 0.001, &[])).collect();
        let ways: Vec<Prim> = (0..4).map(|i| Prim::Way(b.way(&[n[i], n[i + 1]], &[]))).collect();
        let (s1, s2) = (Prim::Node(n[0]), Prim::Node(n[4]));
        let route = b.rel(&[(s1, "stop"), (s2, "platform_entry_only"), (ways[0], ""), (ways[1], ""), (ways[2], "forward"), (ways[3], "")], &[("type", "route")]);
        let ds = b.done();
        let members = &ds.relation(route).members;
        let all = reversed(&ds, members, &[]);
        assert_eq!(all, [1, 0, 5, 4, 3, 2], "stops first still, roles kept with their members");
        assert_eq!(ds.str(apply(members, &all)[3].role), "forward");
        assert_eq!(reversed(&ds, members, &[2, 5]), [0, 1, 5, 3, 4, 2]);
    }

    #[test]
    fn a_route_reversed_keeps_each_stop_with_its_platform() {
        let mut b = mapache_core::testkit::Builder::new();
        let n: Vec<_> = (0..3).map(|i| b.node(0.0, i as f64 * 0.004, &[])).collect();
        let ways: Vec<Prim> = (0..2).map(|i| Prim::Way(b.way(&[n[i], n[i + 1]], &[]))).collect();
        let p: Vec<Prim> = (0..2).map(|i| Prim::Node(b.node(0.0002, i as f64 * 0.004, &[]))).collect();
        let (s0, s1, s2) = (Prim::Node(n[0]), Prim::Node(n[1]), Prim::Node(n[2]));
        let route = b.rel(&[(s0, "stop_exit_only"), (p[0], "platform"), (p[1], "platform"), (s1, "stop"), (s2, "stop_entry_only"), (ways[0], ""), (ways[1], "")], &[("type", "route")]);
        let ds = b.done();
        let members = &ds.relation(route).members;
        assert_eq!(reversed(&ds, members, &[]), [4, 2, 3, 0, 1, 6, 5], "each pair in its own order");
        assert_eq!(reversed(&ds, members, &[0, 1, 2, 3]), [2, 3, 0, 1, 4, 5, 6]);
        assert_eq!(reversed(&ds, members, &[0, 1]), [1, 0, 2, 3, 4, 5, 6]);
        let mut b = mapache_core::testkit::Builder::new();
        let n: Vec<_> = (0..3).map(|i| b.node(0.0, i as f64 * 0.004, &[])).collect();
        let ways: Vec<Prim> = (0..2).map(|i| Prim::Way(b.way(&[n[i], n[i + 1]], &[]))).collect();
        let platform = Prim::Node(b.node(0.0002, 0.0, &[]));
        let route = b.rel(&[(Prim::Node(n[0]), "stop"), (platform, "platform"), (ways[0], ""), (ways[1], "")], &[("type", "route")]);
        let ds = b.done();
        assert_eq!(reversed(&ds, &ds.relation(route).members, &[]), [0, 1, 3, 2]);
    }
}
