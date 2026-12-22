use super::*;

const LANE_SLACK_M: f64 = 0.35;
const MEDIAN_MAX_M: f64 = 15.0;
const ALONG_COS: f64 = 0.7;
const FACING_STEP_M: f64 = 1.0;
const ALONGSIDE_COS: f64 = 0.95;

pub(super) struct Road<'a> {
    pub(super) way: WayIdx,
    pub(super) nodes: &'a [NodeIdx],
    pub(super) pts: Vec<P>,
    pub(super) s: Vec<f64>,
    pub(super) lanes: Option<&'a (Lanes, f32, f32)>,
    pub(super) x_left: f64,
    pub(super) x_right: f64,
    pub(super) cw_left: f64,
    pub(super) cw_right: f64,
    pub(super) shift: f64,
    pub(super) level: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct ArmRef {
    pub(super) r: usize,
    pub(super) k: usize,
    pub(super) dir: i8,
}

pub(super) type ArmPath = (Vec<P>, NodeIdx, Vec<(usize, f64, f64)>);

pub(super) struct Hole {
    pub(super) node: NodeIdx,
    pub(super) arms: Vec<ArmRef>,
    pub(super) outline: Vec<P>,
    pub(super) bounds: [f64; 4],
}

pub(super) struct Junction {
    pub(super) node: NodeIdx,
    pub(super) arms: Vec<ArmRef>,
    pub(super) shape: junction::Shape,
    pub(super) bounds: [f64; 4],
}

pub(super) struct Network<'a> {
    pub(super) input: &'a Input<'a>,
    pub(super) ds: &'a DataSet,
    pub(super) roads: Vec<Road<'a>>,
    pub(super) layouts: Vec<Option<(Vec<Strip>, Vec<f64>)>>,
    pub(super) at: FxHashMap<NodeIdx, Vec<ArmRef>>,
    pub(super) tapers: FxHashMap<ArmRef, (junction::Taper, ArmRef)>,
    pub(super) junctions: FxHashSet<NodeIdx>,
    pub(super) openings: Vec<Vec<(f64, f64, usize)>>,
    pub(super) connections: Vec<(NodeIdx, mapache_mod_lanes::connectivity::Across)>,
    paths: FxHashMap<ArmRef, ArmPath>,
    pub(super) cuts: FxHashMap<ArmRef, f64>,
    pub(super) shapes: Vec<Junction>,
    pub(super) gaps: Vec<Vec<(f64, f64)>>,
    pub(super) holes: Vec<Hole>,
    pub(super) through_at: FxHashMap<NodeIdx, Vec<WayIdx>>,
    pub(super) facing: Vec<[Vec<(f64, f64)>; 2]>,
    road_boxes: Vec<[f64; 4]>,
}

impl<'a> Network<'a> {
    pub(super) fn new(input: &'a Input<'a>, frame: Frame, ways: &[&'a RoadIn]) -> Network<'a> {
        let ds = input.ds;
        let roads: Vec<Road> = ways
            .iter()
            .map(|ri| {
                let w = ri.way;
                let nodes = &ds.way(w).nodes[..];
                let pts: Vec<P> = nodes.iter().map(|&n| frame.local(ds, n)).collect();
                let s = plane::cumulative(&pts);
                let (x_left, x_right, cw_left, cw_right) = match &ri.lanes {
                    Some((l, dm, _)) => {
                        let (strips, edges) = lanes_ui::laid(l, *dm);
                        let xl = edges.first().copied().unwrap_or(0.0) as f64;
                        let xr = edges.last().copied().unwrap_or(0.0) as f64;
                        let mut cl = f64::INFINITY;
                        let mut cr = f64::NEG_INFINITY;
                        for (idx, strip_item) in strips.iter().enumerate() {
                            let (e0, e1) = (edges[idx] as f64, edges[idx + 1] as f64);
                            match *strip_item {
                                Strip::Lane(..) | Strip::Bike(_, false) | Strip::Park(_, 0, _) => {
                                    cl = cl.min(e0);
                                    cr = cr.max(e1);
                                }
                                Strip::Park(side, 1, _) => {
                                    let mid = (e0 + e1) * 0.5;
                                    if side == 0 {
                                        cl = cl.min(mid);
                                        cr = cr.max(e1);
                                    } else {
                                        cl = cl.min(e0);
                                        cr = cr.max(mid);
                                    }
                                }
                                _ => {}
                            }
                        }
                        if !cl.is_finite() || !cr.is_finite() {
                            (xl, xr, xl, xr)
                        } else {
                            (xl, xr, cl, cr)
                        }
                    }
                    None => {
                        let half = mapache_mod_lanes::lane_width(ds, w, 2) as f64;
                        (-half, half, -half, half)
                    }
                };
                let shift = ri.lanes.as_ref().map_or(0.0, |(l, dm, _)| lanes_ui::centre_shift(l, *dm) as f64);
                Road { way: w, nodes, pts, s, lanes: ri.lanes.as_ref(), x_left, x_right, cw_left, cw_right, shift, level: crate::map::level(ds, w) }
            })
            .collect();
        let layouts: Vec<Option<(Vec<Strip>, Vec<f64>)>> = roads
            .iter()
            .map(|road| {
                let (l, default_m, _) = road.lanes?;
                let (strips, edges) = lanes_ui::laid(l, *default_m);
                Some((strips, edges.iter().map(|&e| e as f64).collect()))
            })
            .collect();
        let mut at: FxHashMap<NodeIdx, Vec<ArmRef>> = FxHashMap::default();
        for (r, road) in roads.iter().enumerate() {
            for (k, &n) in road.nodes.iter().enumerate() {
                if k > 0 {
                    at.entry(n).or_default().push(ArmRef { r, k, dir: -1 });
                }
                if k + 1 < road.nodes.len() {
                    at.entry(n).or_default().push(ArmRef { r, k, dir: 1 });
                }
            }
        }
        let none = roads.len();
        let mut net = Network {
            input,
            ds,
            roads,
            layouts,
            at,
            tapers: Default::default(),
            junctions: Default::default(),
            openings: Vec::new(),
            connections: Vec::new(),
            paths: Default::default(),
            cuts: Default::default(),
            shapes: Vec::new(),
            holes: Vec::new(),
            gaps: vec![Vec::new(); none],
            through_at: Default::default(),
            facing: Vec::new(),
            road_boxes: Vec::new(),
        };
        let dump = std::env::var_os("MAPACHE_JUNCTION_DUMP").is_some_and(|v| !v.is_empty());
        net.tapers = net.find_tapers(dump);
        net.junctions = net.at.iter().filter(|(_, arms)| arms.iter().filter(|a| net.in_junction(a)).count() >= 3).map(|(&n, _)| n).collect();
        net.openings = net.find_openings();
        net.connections = net
            .junctions
            .iter()
            .filter(|&&n| net.mine(n))
            .flat_map(|&n| mapache_mod_lanes::connectivity::setting_out(ds, n).into_iter().map(move |a| (n, a)))
            .filter(|(_, a)| net.junctions.contains(&a.end))
            .collect();
        net.solve(dump);
        net.holes = net.find_holes(dump);
        net.gaps = net.find_gaps();
        net.road_boxes = net.boxes();
        net.facing = net.find_facing();
        net.through_at = net.shapes.iter().filter(|j| !net.mine(j.node) || net.drawn(j).is_some()).map(|j| (j.node, net.through_of(j.node))).collect();
        net
    }

    pub(super) fn mine(&self, n: NodeIdx) -> bool {
        self.input.own.as_ref().is_none_or(|(_, area)| in_area(self.ds, n, *area))
    }

    pub(super) fn drawn(&self, j: &Junction) -> Option<(i32, f32)> {
        let level = j.arms.iter().map(|a| self.roads[a.r].level).max().unwrap_or(0);
        let fade = j.arms.iter().filter_map(|a| self.roads[a.r].lanes.map(|l| l.2)).fold(0.0f32, f32::max);
        (j.shape.outline.len() >= 3 && fade > 0.0).then_some((level, fade))
    }

    fn edges_at_join(&self, mine: ArmRef, other: ArmRef) -> (f64, f64) {
        let (road, o) = (&self.roads[mine.r], &self.roads[other.r]);
        let (ol, or) = if other.dir == -mine.dir {
            (o.x_left + o.shift, o.x_right + o.shift)
        } else {
            (-(o.x_right + o.shift), -(o.x_left + o.shift))
        };
        (road.x_left + road.shift - ol, or - (road.x_right + road.shift))
    }

    fn lanes_line_up(&self, mine: ArmRef, other: ArmRef) -> bool {
        let transition = |r: usize| self.roads[r].lanes.is_some_and(|(l, ..)| l.placement_transition);
        if transition(mine.r) || transition(other.r) {
            return false;
        }
        let bounds = |r: usize, sign: f64| -> Vec<f64> {
            let Some((strips, edges)) = &self.layouts[r] else { return Vec::new() };
            let mut out: Vec<f64> = Vec::new();
            for (j, st) in strips.iter().enumerate() {
                if matches!(st, Strip::Lane(..)) {
                    out.push(sign * (edges[j] + self.roads[r].shift));
                    out.push(sign * (edges[j + 1] + self.roads[r].shift));
                }
            }
            out
        };
        let mine_b = bounds(mine.r, 1.0);
        let other_b = bounds(other.r, if other.dir == -mine.dir { 1.0 } else { -1.0 });
        !mine_b.is_empty() && mine_b.iter().all(|&x| other_b.iter().any(|&y| (x - y).abs() <= LANE_SLACK_M))
    }

    pub(super) fn kinds(&self, r: usize) -> Vec<(f64, f64, u8, i8)> {
        let (Some((strips, edges)), Some((l, ..))) = (&self.layouts[r], self.roads[r].lanes) else { return Vec::new() };
        let x_left = edges[0];
        let x_right = *edges.last().unwrap();
        let mut v: Vec<(f64, f64, u8, i8)> = Vec::new();
        for (i, s) in strips.iter().enumerate() {
            let (x0, x1) = (edges[i].max(x_left + EDGE_M), edges[i + 1].min(x_right - EDGE_M));
            match *s {
                Strip::Bike(side, track) => {
                    let kerb = if track { BIKE_KERB_M } else { 0.0 };
                    v.push((x0 + kerb, x1 - kerb, 1, if side == 1 { 1 } else { -1 }))
                }
                Strip::Lane(d, j) if d != "both_ways" && l.dir(d).get(j).is_some_and(|x| x.is_bus() || x.cycle) => {
                    let kind = u8::from(l.dir(d)[j].cycle);
                    v.push((x0, x1, kind, if d == "backward" { -1 } else { 1 }))
                }
                _ => {}
            }
        }
        v.sort_by_key(|x| x.2);
        v
    }

    fn halves(&self, a: ArmRef) -> (f64, f64) {
        let road = &self.roads[a.r];
        let (l, r) = (-road.x_left - road.shift, road.x_right + road.shift);
        let (left, right) = if a.dir > 0 { (l, r) } else { (r, l) };
        (left.max(0.1), right.max(0.1))
    }

    fn class_radius(&self, w: WayIdx) -> f64 {
        match self.ds.tag(Prim::Way(w), "highway") {
            Some("motorway" | "motorway_link" | "trunk" | "trunk_link") => 3.0,
            Some("primary" | "primary_link" | "secondary" | "secondary_link") => 2.2,
            Some("tertiary" | "tertiary_link") => 1.8,
            _ => 1.2,
        }
    }

    fn find_tapers(&self, dump: bool) -> FxHashMap<ArmRef, (junction::Taper, ArmRef)> {
        let mut tapers: FxHashMap<ArmRef, (junction::Taper, ArmRef)> = FxHashMap::default();
        for (&n, arms) in &self.at {
            let laned: Vec<ArmRef> = arms.iter().copied().filter(|a| self.roads[a.r].lanes.is_some()).collect();
            if laned.len() < 3 {
                continue;
            }
            let geo: Vec<Arm> = laned
                .iter()
                .map(|&a| {
                    let road = &self.roads[a.r];
                    let mut line = vec![road.pts[a.k]];
                    let mut j = a.k as isize + a.dir as isize;
                    while j >= 0 && (j as usize) < road.pts.len() {
                        line.push(road.pts[j as usize]);
                        if (road.s[j as usize] - road.s[a.k]).abs() > 150.0 {
                            break;
                        }
                        j += a.dir as isize;
                    }
                    let (left, right) = self.halves(a);
                    Arm { line, left, right }
                })
                .collect();
            let radius = laned.iter().map(|a| self.class_radius(self.roads[a.r].way)).fold(1.0f64, f64::max);
            let found: Vec<(ArmRef, junction::Taper)> = laned.iter().zip(junction::tapers(&geo, radius, EDGE_M + 0.05)).filter_map(|(&a, t)| Some((a, t?))).collect();
            let rest: Vec<ArmRef> = laned.iter().copied().filter(|a| !found.iter().any(|(t, _)| t == a)).collect();
            let meet = |mine: ArmRef, other: ArmRef| {
                let (dl, dr) = self.edges_at_join(mine, other);
                (dl.abs() <= LANE_SLACK_M && dr.abs() <= LANE_SLACK_M) || (self.lanes_line_up(mine, other) && dl >= -LANE_SLACK_M && dr >= -LANE_SLACK_M)
            };
            if found.is_empty() || (rest.len() < 3 && !(rest.len() == 2 && (meet(rest[0], rest[1]) || meet(rest[1], rest[0])))) {
                continue;
            }
            for (a, t) in found {
                if dump {
                    eprintln!("taper at {:?}: way {:?} cut {:.1}", self.ds.osm_id(Prim::Node(n)), self.ds.osm_id(Prim::Way(self.roads[a.r].way)), t.cut);
                }
                let from = laned[t.from];
                tapers.insert(a, (t, from));
            }
        }
        tapers
    }

    fn in_junction(&self, a: &ArmRef) -> bool {
        self.roads[a.r].lanes.is_some() && !self.tapers.contains_key(a)
    }

    pub(super) fn untagged_half_width(&self, w: WayIdx) -> f64 {
        match self.ds.tag(Prim::Way(w), "highway") {
            Some("cycleway") => 1.0,
            Some("service" | "track") => 2.0,
            Some("living_street" | "residential" | "unclassified") => 3.0,
            Some("tertiary" | "tertiary_link" | "secondary" | "secondary_link" | "primary" | "primary_link" | "trunk" | "motorway") => 4.0,
            _ => 2.5,
        }
    }

    fn find_openings(&self) -> Vec<Vec<(f64, f64, usize)>> {
        let mut openings: Vec<Vec<(f64, f64, usize)>> = vec![Vec::new(); self.roads.len()];
        for (&n, arms) in &self.at {
            if self.junctions.contains(&n) {
                continue;
            }
            let laned_arms: Vec<ArmRef> = arms.iter().copied().filter(|a| self.roads[a.r].lanes.is_some()).collect();
            let untagged_arms: Vec<ArmRef> = arms.iter().copied().filter(|a| self.roads[a.r].lanes.is_none()).collect();
            if laned_arms.is_empty() || untagged_arms.is_empty() {
                continue;
            }
            let mut seen_road: FxHashSet<(usize, usize)> = FxHashSet::default();
            for la in laned_arms {
                if !seen_road.insert((la.r, la.k)) {
                    continue;
                }
                let road = &self.roads[la.r];
                let tangent = if la.k + 1 < road.pts.len() && la.k > 0 {
                    unit(sub(road.pts[la.k + 1], road.pts[la.k - 1]))
                } else if la.k + 1 < road.pts.len() {
                    unit(sub(road.pts[la.k + 1], road.pts[la.k]))
                } else if la.k > 0 {
                    unit(sub(road.pts[la.k], road.pts[la.k - 1]))
                } else {
                    continue;
                };
                let right_vec = right_of(tangent);
                let s_here = road.s[la.k];
                for &ua in &untagged_arms {
                    let uroad = &self.roads[ua.r];
                    let Some(du) = heading(&uroad.pts, ua.k, ua.dir) else { continue };
                    let lat = dot(right_vec, du);
                    if lat.abs() < 0.25 {
                        continue;
                    }
                    let side = if lat > 0.0 { 1 } else { 0 };
                    let hw = self.untagged_half_width(uroad.way) / lat.abs().clamp(0.55, 1.0);
                    openings[la.r].push((s_here - hw, s_here + hw, side));
                }
            }
        }

        openings
    }

    fn goes_on(&self, n: NodeIdx, back: ArmRef) -> Option<ArmRef> {
        let v = self.at.get(&n)?;
        let laned: Vec<ArmRef> = v.iter().copied().filter(|a| self.in_junction(a)).collect();
        match laned[..] {
            [a, b] if a == back => Some(b),
            [a, b] if b == back => Some(a),
            _ => None,
        }
    }

    fn walk(&self, a: ArmRef) -> ArmPath {
        let mut segs: Vec<(usize, f64, f64)> = Vec::new();
        let mut cur = a;
        let mut line = vec![self.roads[a.r].pts[a.k]];
        let mut end = self.roads[a.r].nodes[a.k];
        let mut run = 0.0;
        for _ in 0..64 {
            let road = &self.roads[cur.r];
            let mut j = cur.k as isize;
            loop {
                j += cur.dir as isize;
                if j < 0 || j as usize >= road.pts.len() {
                    break;
                }
                let p = road.pts[j as usize];
                run += norm(sub(p, *line.last().unwrap()));
                line.push(p);
                segs.push((cur.r, road.s[(j - cur.dir as isize) as usize], road.s[j as usize]));
                end = road.nodes[j as usize];
                if self.junctions.contains(&end) || run > 120.0 {
                    return (line, end, segs);
                }
            }
            let k_idx = j.clamp(0, road.pts.len() as isize - 1) as usize;
            let back = ArmRef { r: cur.r, k: k_idx, dir: -cur.dir };
            let Some(next) = self.goes_on(road.nodes[k_idx], back) else { break };
            if next == a {
                break;
            }
            cur = next;
        }
        (line, end, segs)
    }

    fn travel(&self, a: ArmRef) -> Option<(P, bool)> {
        let road = &self.roads[a.r];
        let oneway = road.lanes?.0.oneway;
        if oneway == 0 {
            return None;
        }
        let sign = a.dir * oneway;
        Some((mul(heading(&road.pts, a.k, a.dir)?, f64::from(sign)), sign < 0))
    }

    fn carriageways(&self, n: NodeIdx, skip: &dyn Fn(&ArmRef) -> bool) -> Vec<(P, f64)> {
        let arms: Vec<(ArmRef, P, bool)> = self.at[&n]
            .iter()
            .filter(|c| self.in_junction(c) && !skip(c))
            .filter_map(|&c| self.travel(c).map(|(t, arrives)| (c, t, arrives)))
            .collect();
        let half = |c: ArmRef| (self.roads[c.r].x_right - self.roads[c.r].x_left) / 2.0;
        let mut out = Vec::new();
        for &(i, ti, _) in arms.iter().filter(|x| x.2) {
            for &(o, to, _) in arms.iter().filter(|x| !x.2) {
                if dot(ti, to) > ALONG_COS {
                    out.push((unit(add(ti, to)), half(i).max(half(o))));
                }
            }
        }
        out
    }

    fn crosses_median(&self, a: ArmRef) -> Option<NodeIdx> {
        let from = self.roads[a.r].nodes[a.k];
        let (line, to, segs) = self.walk(a);
        if to == from || !self.junctions.contains(&to) {
            return None;
        }
        let &(r, s0, s1) = segs.last()?;
        let back = |c: &ArmRef| c.r == r && self.roads[r].s[c.k] == s1 && (c.dir > 0) == (s1 < s0);
        let near = self.carriageways(from, &|c| *c == a);
        let far = self.carriageways(to, &back);
        let length = plane::length(&line);
        near.iter()
            .any(|&(t, h)| far.iter().any(|&(u, g)| dot(t, u) < -ALONG_COS && length - h - g <= MEDIAN_MAX_M))
            .then_some(to)
    }

    pub(super) fn groups(&self) -> Vec<Vec<NodeIdx>> {
        let mut joined: FxHashMap<NodeIdx, Vec<NodeIdx>> = FxHashMap::default();
        for &n in &self.junctions {
            for &a in self.at[&n].iter().filter(|a| self.in_junction(a)) {
                if let Some(m) = self.crosses_median(a) {
                    joined.entry(n).or_default().push(m);
                    joined.entry(m).or_default().push(n);
                }
            }
        }
        let mut seen: FxHashSet<NodeIdx> = FxHashSet::default();
        let mut groups: Vec<Vec<NodeIdx>> = Vec::new();
        let mut starts: Vec<NodeIdx> = joined.keys().copied().collect();
        starts.sort();
        for start in starts {
            if !seen.insert(start) {
                continue;
            }
            let mut group = vec![start];
            let mut next = vec![start];
            while let Some(n) = next.pop() {
                for &m in &joined[&n] {
                    if seen.insert(m) {
                        group.push(m);
                        next.push(m);
                    }
                }
            }
            group.sort();
            groups.push(group);
        }
        groups
    }

    fn find_holes(&self, dump: bool) -> Vec<Hole> {
        let mut holes = Vec::new();
        for g in self.groups().into_iter().filter(|g| g.len() >= 4) {
            let lines: FxHashMap<ArmRef, (NodeIdx, Vec<P>)> = g
                .iter()
                .flat_map(|n| self.at[n].iter().copied())
                .filter(|a| self.in_junction(a))
                .map(|a| {
                    let (line, to, _) = self.walk(a);
                    (a, (to, line))
                })
                .filter(|(a, (to, _))| *to != self.roads[a.r].nodes[a.k] && g.contains(to))
                .collect();
            let mut out: FxHashMap<NodeIdx, Vec<(f64, ArmRef)>> = FxHashMap::default();
            for (&a, (_, line)) in &lines {
                let d = heading(line, 0, 1).unwrap_or([1.0, 0.0]);
                out.entry(self.roads[a.r].nodes[a.k]).or_default().push((d[1].atan2(d[0]), a));
            }
            let mut starts: Vec<ArmRef> = lines.keys().copied().collect();
            starts.sort_by_key(|a| (self.roads[a.r].nodes[a.k], a.r, a.k, a.dir));
            let mut used: FxHashSet<ArmRef> = FxHashSet::default();
            for start in starts {
                let (mut arm, mut outline, mut arms) = (start, Vec::new(), Vec::new());
                let closed = loop {
                    if !used.insert(arm) {
                        break false;
                    }
                    let (to, line) = &lines[&arm];
                    outline.extend_from_slice(&line[..line.len() - 1]);
                    arms.push(arm);
                    let Some(back) = heading(line, line.len() - 1, -1) else { break false };
                    let back = back[1].atan2(back[0]);
                    let turn = |angle: f64| {
                        let t = (back - angle).rem_euclid(std::f64::consts::TAU);
                        if t < 1e-6 { std::f64::consts::TAU } else { t }
                    };
                    let Some(&(_, next)) = out.get(to).and_then(|v| v.iter().min_by(|x, y| turn(x.0).total_cmp(&turn(y.0)))) else { break false };
                    if next == start {
                        break true;
                    }
                    arm = next;
                };
                if closed && arms.len() >= 4 && plane::signed_area(&outline) > 1.0 {
                    let node = arms.iter().map(|a| self.roads[a.r].nodes[a.k]).min().unwrap();
                    if dump {
                        eprintln!("hole at {:?}: {} arms", self.ds.osm_id(Prim::Node(node)), arms.len());
                    }
                    holes.push(Hole { node, arms, bounds: bbox(&outline), outline });
                }
            }
        }
        holes
    }

    pub(super) fn arm_line(&self, a: ArmRef) -> &[P] {
        &self.paths[&a].0
    }

    pub(super) fn arm(&self, a: ArmRef) -> Arm {
        let (left, right) = self.halves(a);
        Arm { line: self.arm_line(a).to_vec(), left, right }
    }

    fn solve(&mut self, dump: bool) {
        let relevant: FxHashSet<NodeIdx> = match &self.input.own {
            None => self.junctions.clone(),
            Some((own, _)) => self
                .junctions
                .iter()
                .copied()
                .filter(|&n| self.mine(n) || self.at[&n].iter().any(|a| own.contains(&self.roads[a.r].way)))
                .chain(self.connections.iter().map(|(_, a)| a.end))
                .collect(),
        };
        for n in &relevant {
            for a in self.at[n].clone() {
                if self.in_junction(&a) && !self.paths.contains_key(&a) {
                    let path = self.walk(a);
                    self.paths.insert(a, path);
                }
            }
        }
        for node in relevant {
            let arms: Vec<ArmRef> = self.at[&node].iter().copied().filter(|a| self.in_junction(a)).collect();
            let radius = arms.iter().map(|a| self.class_radius(self.roads[a.r].way)).fold(1.0f64, f64::max);
            let shape = junction::shape_with_radius(&arms.iter().map(|&a| self.arm(a)).collect::<Vec<_>>(), radius);
            if dump {
                eprintln!("junction {:?}", self.ds.osm_id(Prim::Node(node)));
                for &a in &arms {
                    eprintln!("  arm {:?} dir {} {:?}", self.ds.osm_id(Prim::Way(self.roads[a.r].way)), a.dir, self.arm(a));
                }
                eprintln!("  shape {shape:?}");
            }
            if shape.outline.len() >= 3 {
                for (j, &a) in arms.iter().enumerate() {
                    self.cuts.insert(a, shape.cuts[j]);
                }
            }
            let bounds = bbox(&shape.outline);
            self.shapes.push(Junction { node, arms, shape, bounds });
        }
    }

    fn find_gaps(&self) -> Vec<Vec<(f64, f64)>> {
        let mut gaps: Vec<Vec<(f64, f64)>> = vec![Vec::new(); self.roads.len()];
        for (&a, &c) in &self.cuts {
            let (_, _, segs) = &self.paths[&a];
            let mut left = c;
            for (i, &(r, s0, s1)) in segs.iter().enumerate() {
                if left <= 0.0 {
                    break;
                }
                let d = (s1 - s0).abs().min(left);
                let to = if s1 >= s0 { s0 + d } else { s0 - d };
                gaps[r].push((s0.min(to), s0.max(to)));
                left -= d;
                if left <= 1e-6
                    && (to - s1).abs() <= 1e-6
                    && let Some(&(r2, t0, _)) = segs.get(i + 1)
                    && (r2 != r || (t0 - s1).abs() > 1e-6)
                {
                    gaps[r2].push((t0, t0));
                }
            }
        }

        for (a, (t, _)) in &self.tapers {
            let s = self.roads[a.r].s[a.k];
            gaps[a.r].push(if a.dir > 0 { (s, s + t.cut) } else { (s - t.cut, s) });
        }
        gaps
    }

    fn boxes(&self) -> Vec<[f64; 4]> {
        self.roads
            .iter()
            .map(|r| {
                let b = bbox(&r.pts);
                let m = (-r.x_left).max(r.x_right) + r.shift.abs();
                [b[0] - m, b[1] - m, b[2] + m, b[3] + m]
            })
            .collect()
    }

    pub(super) fn near_runs(&self, b: [f64; 4]) -> Vec<(usize, Vec<P>, f64)> {
        let mut out = Vec::new();
        for (r, road) in self.roads.iter().enumerate() {
            if road.lanes.is_none() || !overlaps(self.road_boxes[r], b) {
                continue;
            }
            let m = (-road.x_left).max(road.x_right) + road.shift.abs();
            let mut run: Option<(Vec<P>, f64)> = None;
            for kk in 0..road.pts.len().saturating_sub(1) {
                let sb = bbox(&road.pts[kk..kk + 2]);
                if overlaps([sb[0] - m, sb[1] - m, sb[2] + m, sb[3] + m], b) {
                    match &mut run {
                        Some((pts, _)) => pts.push(road.pts[kk + 1]),
                        None => run = Some((vec![road.pts[kk], road.pts[kk + 1]], road.s[kk])),
                    }
                } else if let Some((pts, s0)) = run.take() {
                    out.push((r, pts, s0));
                }
            }
            if let Some((pts, s0)) = run {
                out.push((r, pts, s0));
            }
        }
        out
    }

    fn find_facing(&self) -> Vec<[Vec<(f64, f64)>; 2]> {
        let travel = |r: usize| self.roads[r].lanes.filter(|l| l.0.tagged && l.0.oneway != 0).map(|l| f64::from(l.0.oneway));
        let segments: Vec<Vec<([P; 2], [f64; 4], P, f64)>> = (0..self.roads.len())
            .map(|r| {
                let Some(way) = travel(r) else { return Vec::new() };
                let road = &self.roads[r];
                let m = (-road.x_left).max(road.x_right) + road.shift.abs();
                road.pts
                    .windows(2)
                    .map(|w| {
                        let b = bbox(w);
                        ([w[0], w[1]], [b[0] - m, b[1] - m, b[2] + m, b[3] + m], mul(unit(sub(w[1], w[0])), way), m)
                    })
                    .collect()
            })
            .collect();
        let apart = |[p, q]: [P; 2], [u, v]: [P; 2]| {
            if plane::segments_cross(p, q, u, v) {
                return 0.0;
            }
            [plane::segment_distance(p, u, v), plane::segment_distance(q, u, v), plane::segment_distance(u, p, q), plane::segment_distance(v, p, q)].into_iter().fold(f64::INFINITY, f64::min)
        };
        let one_ways: Vec<usize> = (0..self.roads.len()).filter(|&r| travel(r).is_some()).collect();
        let mut facing: Vec<[Vec<(f64, f64)>; 2]> = vec![[Vec::new(), Vec::new()]; self.roads.len()];
        for &a in &one_ways {
            let (road, way) = (&self.roads[a], travel(a).unwrap_or(1.0));
            let others: Vec<(usize, Vec<(f64, f64)>)> = one_ways
                .iter()
                .copied()
                .filter(|&b| b != a && self.roads[b].level == road.level && overlaps(self.road_boxes[a], self.road_boxes[b]))
                .filter_map(|b| {
                    let near: Vec<(f64, f64)> = segments[a]
                        .iter()
                        .enumerate()
                        .filter(|(_, sa)| segments[b].iter().any(|sb| dot(sa.2, sb.2) < -ALONG_COS && overlaps(sa.1, sb.1) && apart(sa.0, sb.0) < sa.3 + sb.3))
                        .map(|(k, _)| (road.s[k], road.s[k + 1]))
                        .collect();
                    (!near.is_empty()).then_some((b, near))
                })
                .collect();
            if others.is_empty() {
                continue;
            }
            for (b, near) in others {
                let [left, right] = self.facing_against(a, way, b, &near);
                facing[a][0].extend(left);
                facing[a][1].extend(right);
            }
            for runs in &mut facing[a] {
                runs.sort_by(|p, q| p.0.total_cmp(&q.0));
                let mut merged: Vec<(f64, f64)> = Vec::new();
                for &run in runs.iter() {
                    match merged.last_mut() {
                        Some(last) if last.1 >= run.0 - 1e-6 => last.1 = last.1.max(run.1),
                        _ => merged.push(run),
                    }
                }
                *runs = merged;
            }
        }
        facing
    }

    fn facing_against(&self, a: usize, way: f64, b: usize, near: &[(f64, f64)]) -> [Vec<(f64, f64)>; 2] {
        let road = &self.roads[a];
        let length = *road.s.last().unwrap();
        let steps = (length / FACING_STEP_M).ceil().max(1.0) as usize;
        let step = length / steps as f64;
        let meet: Vec<f64> = road.nodes.iter().zip(&road.s).filter(|(n, _)| self.roads[b].nodes.contains(n)).map(|(_, &s)| s).collect();
        let wide = (road.x_right - road.x_left + self.roads[b].x_right - self.roads[b].x_left) / 2.0;
        let [x0, y0, x1, y1] = self.road_boxes[b];
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for &(r0, r1) in near {
            let span = (((r0 / step).floor() as usize).saturating_sub(1), (((r1 / step).ceil() as usize) + 1).min(steps));
            match spans.last_mut() {
                Some(last) if last.1 + 1 >= span.0 => last.1 = last.1.max(span.1),
                _ => spans.push(span),
            }
        }
        let mut facing = [Vec::new(), Vec::new()];
        for (i0, i1) in spans {
            let at: Vec<(P, P)> = (i0..=i1).map(|i| plane::at_distance(&road.pts, &road.s, i as f64 * step)).collect();
            for (side, x) in [(0, road.x_left), (1, road.x_right)] {
                let over: Vec<Option<bool>> = at
                    .iter()
                    .map(|&(c, d)| {
                        let e = add(c, mul(right_of(d), x + road.shift));
                        let inside = e[0] >= x0 && e[0] <= x1 && e[1] >= y0 && e[1] <= y1;
                        if inside { self.alongside_against(b, c, e, mul(d, way)) } else { None }
                    })
                    .collect();
                let mut i = 0;
                while i < over.len() {
                    if over[i].is_none() {
                        i += 1;
                        continue;
                    }
                    let first = i;
                    while i < over.len() && over[i].is_some() {
                        i += 1;
                    }
                    let (s0, s1) = ((i0 + first) as f64 * step, (i0 + i - 1) as f64 * step);
                    if s1 - s0 < wide || meet.iter().any(|&m| m > s0 - wide && m < s1 + wide) {
                        continue;
                    }
                    for k in (first..i).filter(|&k| over[k] == Some(true)).map(|k| (i0 + k) as f64) {
                        facing[side].push((((k - 0.5) * step).max(0.0), ((k + 0.5) * step).min(length)));
                    }
                }
            }
        }
        facing
    }

    fn alongside_against(&self, b: usize, c: P, e: P, way: P) -> Option<bool> {
        let road = &self.roads[b];
        let on = plane::nearest_on_line(&road.pts, e).filter(|on| !on.past_end)?;
        let (q, d) = plane::at_distance(&road.pts, &road.s, on.along);
        let oneway = road.lanes.map_or(0.0, |l| f64::from(l.0.oneway));
        let x = dot(right_of(d), sub(e, q)) - road.shift;
        let against = dot(way, mul(d, oneway));
        let over = against < -ALONG_COS && dot(sub(q, c), sub(e, c)) > 0.0 && x > road.x_left + EDGE_M && x < road.x_right - EDGE_M;
        over.then(|| against < -ALONGSIDE_COS && !self.gaps[b].iter().any(|g| on.along > g.0 && on.along < g.1))
    }

    pub(super) fn on_road(&self, p: P, near: &[(usize, Vec<P>, f64)]) -> bool {
        near.iter().any(|(r, pts, s0)| {
            let road = &self.roads[*r];
            let sl = junction::project(pts, p);
            let (q, d) = junction::along(pts, sl);
            let s = s0 + sl;
            let x = right_of(d)[0] * (p[0] - q[0]) + right_of(d)[1] * (p[1] - q[1]) - road.shift;
            x > road.x_left + 0.3 && x < road.x_right - 0.3 && s > 0.0 && s < *road.s.last().unwrap() && !self.gaps[*r].iter().any(|g| s > g.0 - 0.05 && s < g.1 + 0.05)
        })
    }

    pub(super) fn kerb_shown(&self, rim: &[P], but: Option<usize>) -> Vec<Vec<P>> {
        let b = bbox(rim);
        let near = self.near_runs(b);
        let with = but.map_or(b, |j| self.shapes[j].bounds);
        let others: Vec<&[P]> = self
            .shapes
            .iter()
            .enumerate()
            .filter(|(o, j)| Some(*o) != but && overlaps(j.bounds, with) && j.shape.outline.len() >= 3)
            .map(|(_, j)| &j.shape.outline[..])
            .chain(self.holes.iter().filter(|h| overlaps(h.bounds, with)).map(|h| &h.outline[..]))
            .collect();
        outside_by(rim, &others, &|p| self.on_road(p, &near))
    }

    fn through_of(&self, n: NodeIdx) -> Vec<WayIdx> {
        self.input.memo.borrow_mut().through.entry(n).or_insert_with(|| mapache_mod_lanes::connectivity::through(self.ds, n)).clone()
    }

    pub(super) fn end_at(&self, a: ArmRef, c: f64, x: f64) -> P {
        let line = self.arm_line(a);
        let (p, d_out) = junction::along(line, c);
        let d_way = mul(d_out, a.dir as f64);
        add(p, mul(right_of(d_way), x + self.roads[a.r].shift))
    }

    pub(super) fn stretches(&self, r: usize) -> Option<(Vec<Piece>, Vec<EndFlare>)> {
        let road = &self.roads[r];
        let l = &road.lanes?.0;
        let total = *road.s.last().unwrap();
        let gaps = &self.gaps[r];
        let ends = [0usize, road.nodes.len() - 1];
        let joint = |i: usize| -> Option<(ArmRef, ArmRef)> {
            let n = road.nodes[ends[i]];
            if self.junctions.contains(&n) {
                return None;
            }
            let mine = *self.at.get(&n)?.iter().find(|a| a.r == r && a.k == ends[i])?;
            Some((mine, self.goes_on(n, mine)?))
        };
        let dirs: [Option<P>; 2] = [0, 1].map(|i| {
            let (mine, other) = joint(i)?;
            let o = &self.roads[other.r];
            let away = heading(&o.pts, other.k, other.dir)?;
            let inward = heading(&road.pts, mine.k, mine.dir)?;
            let d = if i == 0 { sub(inward, away) } else { sub(away, inward) };
            (norm(d) > 1e-6).then(|| unit(d))
        });
        self.layouts[r].as_ref()?;
        let trans = if l.placement_transition {
            let orig = [road.x_left, road.x_right];
            let neighbor_lr = |i: usize| -> [f64; 2] {
                let Some((mine, other)) = joint(i) else { return orig };
                let o = &self.roads[other.r];
                if o.lanes.is_none() {
                    return orig;
                }
                let same = other.dir == -mine.dir;
                let (ol, or) = if same {
                    (o.x_left + o.shift, o.x_right + o.shift)
                } else {
                    (-(o.x_right + o.shift), -(o.x_left + o.shift))
                };
                [ol - road.shift, or - road.shift]
            };
            let start_lr = neighbor_lr(0);
            let end_lr = neighbor_lr(1);
            if (start_lr[0] - orig[0]).abs() > 1e-3 || (start_lr[1] - orig[1]).abs() > 1e-3 || (end_lr[0] - orig[0]).abs() > 1e-3 || (end_lr[1] - orig[1]).abs() > 1e-3 {
                Some((orig, start_lr, end_lr))
            } else {
                None
            }
        } else {
            None
        };
        let mut end_flares: Vec<EndFlare> = Vec::new();
        for i in [0usize, 1] {
            let Some((mine, other)) = joint(i) else { continue };
            if !self.lanes_line_up(mine, other) {
                continue;
            }
            let (dl, dr) = self.edges_at_join(mine, other);
            let min_step = 0.4;
            if dl > min_step && (dr.abs() <= LANE_SLACK_M || dr > min_step) {
                end_flares.push(EndFlare { at_end: i == 1, side: 0, delta: dl });
            }
            if dr > min_step && (dl.abs() <= LANE_SLACK_M || dl > min_step) {
                end_flares.push(EndFlare { at_end: i == 1, side: 1, delta: dr });
            }
        }
        let whole = Piece {
            pts: road.pts.clone(),
            s: road.s.clone(),
            cut_start: false,
            cut_end: false,
            start_dir: dirs[0],
            end_dir: dirs[1],
            total,
            trans,
        };
        let pieces: Vec<Piece> = whole
            .without(gaps)
            .into_iter()
            .map(|mut p| {
                let (a, b) = (p.s[0], *p.s.last().unwrap());
                p.cut_start = gaps.iter().any(|g| (g.1 - a).abs() < 1e-6);
                p.cut_end = gaps.iter().any(|g| (g.0 - b).abs() < 1e-6);
                if p.cut_start {
                    p.start_dir = None;
                }
                if p.cut_end {
                    p.end_dir = None;
                }
                p.densified(1.0)
            })
            .collect();
        if pieces.is_empty() {
            return None;
        }
        Some((pieces, end_flares))
    }
}
