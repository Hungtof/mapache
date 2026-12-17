use crate::{DataSet, Member, NodeIdx, Prim};

pub const TRANSIT_ROUTES: &[&str] = &["bus", "minibus", "trolleybus", "tram", "train", "subway", "light_rail", "monorail", "ferry", "share_taxi", "coach", "funicular", "aerialway"];

pub fn stop_or_platform(role: &str) -> bool {
    role.starts_with("stop") || role.starts_with("platform")
}

#[derive(Clone, Debug, PartialEq)]
pub struct StopGroup {
    pub items: Vec<usize>,
    pub name: Option<String>,
    pub at: Option<crate::LatLon>,
}

pub fn stop_groups(ds: &DataSet, list: &[(Prim, bool)]) -> Vec<StopGroup> {
    let mut out: Vec<StopGroup> = Vec::new();
    let mut kinds: Vec<Vec<bool>> = Vec::new();
    for (k, &(p, stop)) in list.iter().enumerate() {
        let at = known_place(ds, p);
        let name = ds.tag(p, "name").map(str::to_string);
        if let (Some(g), Some(have), Some(here)) = (out.last_mut(), kinds.last_mut(), at)
            && let Some(there) = g.at
        {
            let free = !have.contains(&stop);
            let near = crate::geodesy::distance(there, here) < 80.0;
            let same_name = name.is_some() && name == g.name;
            if free && (near || same_name) {
                g.items.push(k);
                have.push(stop);
                if g.name.is_none() || !stop && name.is_some() {
                    g.name = name.or(g.name.take());
                }
                if stop {
                    g.at = Some(here);
                }
                continue;
            }
        }
        out.push(StopGroup { items: vec![k], name, at });
        kinds.push(vec![stop]);
    }
    out
}

fn known_place(ds: &DataSet, p: Prim) -> Option<crate::LatLon> {
    match p {
        _ if !ds.is_live(p) => None,
        Prim::Relation(_) => None,
        Prim::Way(w) if !ds.way(w).is_closed() => ds.way(w).nodes.get(ds.way(w).nodes.len() / 2).filter(|&&n| ds.is_placed(n)).map(|&n| ds.coord(n)),
        _ => ds.point_of(p),
    }
}

const PLACE_ROLES: [&str; 22] = [
    "parking", "station", "substation", "sub_station", "plant", "guidepost", "route_marker", "marker", "milestone", "information", "trailhead", "attraction", "viewpoint", "poi", "peak", "shelter", "rest_area", "building", "facility",
    "entrance", "exit", "checkpoint",
];

pub fn place(role: &str) -> bool {
    stop_or_platform(role) || PLACE_ROLES.contains(&role)
}

pub fn place_members(ds: &DataSet, members: &[Member]) -> Vec<usize> {
    (0..members.len()).filter(|&i| !matches!(members[i].prim, Prim::Node(_)) && place(ds.str(members[i].role))).collect()
}

pub const SIDE_ROLES: [&str; 4] = ["alternative", "excursion", "approach", "connection"];

pub fn side(role: &str) -> bool {
    SIDE_ROLES.contains(&role)
}

pub fn section(role: &str) -> bool {
    role == "main" || side(role)
}

pub fn side_members(ds: &DataSet, members: &[Member]) -> Vec<usize> {
    let along = |m: &Member| !matches!(m.prim, Prim::Node(_));
    let main = members.iter().any(|m| along(m) && !side(ds.str(m.role)) && !place(ds.str(m.role)));
    if !main {
        return Vec::new();
    }
    (0..members.len()).filter(|&i| along(&members[i]) && side(ds.str(members[i].role))).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RoleWay {
    pub start: NodeIdx,
    pub end: NodeIdx,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Out,
    Back,
    Against,
    Gap(Vec<NodeIdx>),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Walk {
    pub steps: Vec<Step>,
    pub splits: Vec<std::ops::Range<usize>>,
    pub tips: Vec<NodeIdx>,
    pub open: Option<Open>,
    pub passed: Vec<NodeIdx>,
    pub left: Option<Left>,
    pub carried: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Left {
    pub first: usize,
    home: Vec<NodeIdx>,
    out: Option<(NodeIdx, NodeIdx)>,
    back: Option<(NodeIdx, NodeIdx)>,
    passed: Vec<NodeIdx>,
}

impl Left {
    pub fn at(&self) -> Option<NodeIdx> {
        self.out.map(|(_, t)| t)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Open {
    pub on: NodeIdx,
    pub home: Vec<NodeIdx>,
    pub back_from: Option<NodeIdx>,
    pub passed: Vec<NodeIdx>,
}

pub fn walk(ways: &[RoleWay], from: &[NodeIdx], next: &[NodeIdx]) -> Walk {
    let start = Left { first: 0, home: from.to_vec(), out: None, back: None, passed: Vec::new() };
    read(ways, start, false, next)
}

pub fn walk_on(ways: &[RoleWay], left: &Left, next: &[NodeIdx]) -> Walk {
    read(ways, Left { first: 0, ..left.clone() }, true, next)
}

fn read(ways: &[RoleWay], start: Left, mut carried: bool, next: &[NodeIdx]) -> Walk {
    let mut walk = Walk { steps: Vec::with_capacity(ways.len()), ..Default::default() };
    let Left { mut first, mut home, mut out, mut back, mut passed } = start;
    let after = |k: usize| match ways.get(k + 1) {
        Some(w) => vec![w.start, w.end],
        None => next.to_vec(),
    };
    for (k, w) in ways.iter().enumerate() {
        let (s, e) = (w.start, w.end);
        let at_home = |x: NodeIdx| home.contains(&x) || out.is_some_and(|(o, _)| o == x);
        let tip = out.map(|(_, t)| t);
        let back_from_here = || {
            let mut to = e;
            for (m, o) in ways.iter().enumerate().skip(k + 1) {
                if o.start != to {
                    return false;
                }
                to = o.end;
                if at_home(to) {
                    return after(m).contains(&s);
                }
            }
            false
        };
        let step = if out.is_none() && (home.contains(&s) || (back.is_none() && home.is_empty())) {
            Step::Out
        } else if back.is_some_and(|(bs, _)| e == bs) {
            let cont = after(k);
            if tip == Some(s) && (cont.is_empty() || (cont.contains(&e) && !cont.contains(&s))) { Step::Out } else { Step::Back }
        } else if tip == Some(s) && !at_home(e) && !next.contains(&s) {
            if back.is_none() && back_from_here() { Step::Back } else { Step::Out }
        } else if back.is_some_and(|(_, be)| s == be && !at_home(be)) {
            Step::Back
        } else if back.is_none() && (at_home(e) || (out.is_some() && next.contains(&s) && tip != Some(e))) {
            Step::Back
        } else if tip == Some(e) && !at_home(e) && after(k).contains(&s) {
            Step::Against
        } else if let (None, Some((bs, _))) = (out, back)
            && s == bs
        {
            close(&mut walk, first, k, out, back);
            (first, home, back) = (k, vec![s], None);
            Step::Out
        } else {
            let stop = match (tip, back) {
                (Some(t), _) => vec![t],
                (None, Some((bs, _))) => vec![bs],
                (None, None) => home.clone(),
            };
            Step::Gap(stop)
        };
        match &step {
            Step::Out | Step::Against => {
                let (a, b) = if step == Step::Out { (s, e) } else { (e, s) };
                if out.is_none() {
                    passed = vec![a];
                }
                passed.push(b);
                out = Some((out.map_or(a, |(o, _)| o), b));
            }
            Step::Back => {
                back = Some(match back {
                    Some((bs, be)) if e == bs => (s, be),
                    Some((bs, _)) => (bs, e),
                    None => (s, e),
                })
            }
            Step::Gap(_) => {
                walk.carried |= close(&mut walk, first, k, out, back) && carried;
                carried = false;
                (first, home, out, back) = (k, Vec::new(), Some((s, e)), None);
                passed = vec![s, e];
            }
        }
        walk.steps.push(step);
        if let (Some((o, t)), Some((bs, be))) = (out, back)
            && bs == t
            && (home.contains(&be) || o == be)
        {
            let cont = after(k);
            let nothing = k + 1 == ways.len() && next.is_empty();
            let split = cont.contains(&t) || (!cont.contains(&be) && !nothing);
            if split {
                walk.splits.push(first..k + 1);
                walk.carried |= carried;
            }
            carried = false;
            let (on, other) = if split { (t, be) } else { (be, t) };
            walk.tips = vec![on, other];
            (first, home, out, back) = (k + 1, vec![on], None, None);
        }
    }
    if first < ways.len() {
        walk.left = Some(Left { first, home: home.clone(), out, back, passed: passed.clone() });
        walk.carried |= close(&mut walk, first, ways.len(), out, back) && carried;
        walk.tips = match (out, back) {
            (Some((_, t)), _) => vec![t],
            (None, Some((bs, _))) => vec![bs],
            (None, None) => Vec::new(),
        };
        let left_from = |o: NodeIdx| if home.is_empty() { vec![o] } else { home.clone() };
        walk.open = match (out, back) {
            (Some((o, t)), None) => Some(Open { on: t, home: left_from(o), back_from: None, passed: passed.clone() }),
            (Some((o, t)), Some((bs, be))) if bs != t && (home.contains(&be) || o == be) => Some(Open { on: t, home: vec![bs], back_from: None, passed: passed.clone() }),
            (Some((o, t)), Some((bs, be))) if bs == t => Some(Open { on: t, home: left_from(o), back_from: Some(be), passed: passed.clone() }),
            (None, Some((bs, be))) if home.contains(&be) => Some(Open { on: be, home: vec![bs], back_from: None, passed: vec![be] }),
            _ => None,
        };
    }
    walk.passed = passed;
    walk
}

fn close(walk: &mut Walk, first: usize, end: usize, out: Option<(NodeIdx, NodeIdx)>, back: Option<(NodeIdx, NodeIdx)>) -> bool {
    let split = out.is_some() && back.is_some() && first < end;
    if split {
        walk.splits.push(first..end);
    }
    split
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    fn n(i: u32) -> NodeIdx {
        NodeIdx(i)
    }

    fn ways(pairs: &[(u32, u32)]) -> Vec<RoleWay> {
        pairs.iter().map(|&(s, e)| RoleWay { start: n(s), end: n(e) }).collect()
    }

    use Step::{Back, Out};

    #[test]
    fn stops_and_their_platforms_are_one_stop() {
        let mut b = crate::testkit::Builder::new();
        let s1 = Prim::Node(b.node(19.0, -99.0, &[]));
        let p1 = Prim::Node(b.node(19.0002, -99.0, &[]));
        let p2 = Prim::Node(b.node(19.0, -98.996, &[("name", "Dos")]));
        let s2 = Prim::Node(b.node(19.0, -98.9962, &[("name", "Dos")]));
        let p3 = Prim::Node(b.node(19.0, -98.9, &[("name", "Dos")]));
        let s3 = Prim::Node(b.node(19.0, -98.8, &[]));
        let s4 = Prim::Node(b.node(19.0, -98.8001, &[]));
        let ds = b.done();
        let groups = stop_groups(&ds, &[(s1, true), (p1, false), (p2, false), (s2, true), (p3, false), (s3, true), (s4, true)]);
        let items: Vec<Vec<usize>> = groups.iter().map(|g| g.items.clone()).collect();
        assert_eq!(items, [vec![0, 1], vec![2, 3], vec![4], vec![5], vec![6]], "a platform of its own, one of each kind");
        assert_eq!((groups[1].name.as_deref(), groups[1].at), (Some("Dos"), ds.point_of(s2)), "where the vehicle stops");
        let mut b = crate::testkit::Builder::new();
        let s5 = Prim::Node(b.node(19.0, -99.0, &[("name", "Tres")]));
        let p5 = Prim::Node(b.node(19.0, -98.997, &[("name", "Tres")]));
        let s6 = Prim::Node(b.node(19.0, -98.99, &[]));
        let (g1, g2) = (Prim::Node(b.ds.load_node_ref(9001)), Prim::Node(b.ds.load_node_ref(9002)));
        let ds = b.done();
        assert!(crate::geodesy::distance(ds.point_of(s5).unwrap(), ds.point_of(p5).unwrap()) > 80.0);
        let groups = stop_groups(&ds, &[(s5, true), (p5, false), (s6, true), (g1, true), (g2, false)]);
        let items: Vec<Vec<usize>> = groups.iter().map(|g| g.items.clone()).collect();
        assert_eq!(items, [vec![0, 1], vec![2], vec![3], vec![4]]);
        assert_eq!((groups[2].at, groups[3].at), (None, None));
    }

    #[test]
    fn a_split_and_where_the_route_goes_on() {
        let w = walk(&ways(&[(1, 2), (2, 1)]), &[n(1)], &[n(2), n(4)]);
        assert_eq!((w.steps, w.splits, w.tips[0]), (vec![Out, Back], vec![0..2], n(2)));
        let w = walk(&ways(&[(2, 1), (1, 2)]), &[n(1)], &[n(2), n(4)]);
        assert_eq!((w.steps, w.splits, w.tips[0]), (vec![Back, Out], vec![0..2], n(2)));
        let w = walk(&ways(&[(1, 2)]), &[n(1)], &[]);
        assert_eq!((w.tips, w.open), (vec![n(2)], Some(Open { on: n(2), home: vec![n(1)], back_from: None, passed: vec![n(1), n(2)] })));
        let w = walk(&ways(&[(1, 2), (2, 5)]), &[n(1)], &[n(2), n(7)]);
        assert_eq!(w.open, Some(Open { on: n(2), home: vec![n(1)], back_from: Some(n(5)), passed: vec![n(1), n(2)] }));
    }

    #[test]
    fn lanes_back_of_several_ways_listed_either_way() {
        for (pairs, steps) in [
            (vec![(1, 2), (6, 1), (2, 6), (2, 3), (3, 2)], vec![Out, Back, Back, Out, Back]),
            (vec![(1, 2), (2, 6), (6, 1), (2, 3), (3, 2)], vec![Out, Back, Back, Out, Back]),
        ] {
            let w = walk(&ways(&pairs), &[n(1)], &[n(3), n(4)]);
            assert_eq!((w.steps, w.splits, w.tips[0]), (steps, vec![0..3, 3..5], n(3)));
        }
    }

    #[test]
    fn loops_out_and_back_home() {
        let w = walk(&ways(&[(1, 2), (2, 3), (3, 1)]), &[n(1)], &[n(1), n(4)]);
        assert_eq!((w.splits.len(), w.tips[0]), (0, n(1)));
        let w = walk(&ways(&[(1, 2), (2, 3), (3, 1)]), &[n(1)], &[]);
        assert_eq!((w.splits.len(), w.tips.clone()), (0, vec![n(1), n(3)]), "nothing after: a loop");
        let w = walk(&ways(&[(1, 2), (2, 3), (3, 1)]), &[n(1)], &[n(3), n(4)]);
        assert_eq!((w.splits, w.tips[0]), (vec![0..3], n(3)));
    }

    #[test]
    fn against_its_role_only_when_what_follows_says_so() {
        let w = walk(&ways(&[(1, 2), (3, 2)]), &[n(1)], &[n(3), n(4)]);
        assert_eq!((w.steps, w.tips[0]), (vec![Out, Step::Against], n(3)));
        let w = walk(&ways(&[(1, 2), (3, 2)]), &[n(1)], &[n(7), n(8)]);
        assert_eq!(w.steps[1], Step::Gap(vec![n(2)]));
    }
}
