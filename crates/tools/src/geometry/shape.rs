use mapache_core::{plane, Command, DataSet, EastNorth, Edit, NodeIdx, Prim, WayIdx};
use serde_json::Value;

use crate::util::{centroid, collect_nodes, dist, is_important, move_edits, new_node, nodes, prim_param, signed_area, ways, xy, Local};
use crate::{param_count, param_f64, Category, Output, ParamKind, ParamSpec, Tool, ToolInfo};

pub struct Orthogonalize;

const MAX_DEVIATION_DEG: f64 = 20.0;

fn orthogonalize(ps: &[EastNorth], closed: bool) -> Result<Vec<EastNorth>, String> {
    let n = ps.len();
    let edges = if closed { n } else { n - 1 };
    if edges < 2 {
        return Err("Too few nodes".into());
    }
    let e = |i: usize| (ps[i], ps[(i + 1) % n]);
    let (mut sc, mut ss) = (0.0, 0.0);
    for i in 0..edges {
        let (a, b) = e(i);
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let len = dx.hypot(dy);
        let t = 4.0 * dy.atan2(dx);
        sc += len * t.cos();
        ss += len * t.sin();
    }
    let rot = ss.atan2(sc) / 4.0;
    let c = centroid(ps);
    let (cr, sr) = (rot.cos(), rot.sin());
    let local: Vec<(f64, f64)> = ps
        .iter()
        .map(|p| {
            let (x, y) = (p.x - c.x, p.y - c.y);
            (x * cr + y * sr, -x * sr + y * cr)
        })
        .collect();
    let horizontal: Vec<bool> = (0..edges)
        .map(|i| {
            let (a, b) = (local[i], local[(i + 1) % n]);
            (b.0 - a.0).abs() >= (b.1 - a.1).abs()
        })
        .collect();
    for i in 0..edges {
        let (a, b) = (local[i], local[(i + 1) % n]);
        let (dx, dy) = ((b.0 - a.0).abs(), (b.1 - a.1).abs());
        let off_axis = dy.min(dx).atan2(dy.max(dx)).to_degrees();
        if off_axis > MAX_DEVIATION_DEG {
            return Err(format!("A side deviates {off_axis:.0}° from straight; this does not look like an orthogonal shape"));
        }
    }
    if horizontal.iter().all(|&h| h) || horizontal.iter().all(|&h| !h) {
        return Err("The shape has no corners to square".into());
    }
    let mut run_of = vec![0usize; edges];
    let start = if closed {
        (0..edges).find(|&i| horizontal[i] != horizontal[(i + edges - 1) % edges]).unwrap_or(0)
    } else {
        0
    };
    let mut runs: Vec<(bool, Vec<usize>)> = Vec::new();
    for k in 0..edges {
        let i = (start + k) % edges;
        if runs.last().is_none_or(|(h, _)| *h != horizontal[i]) {
            runs.push((horizontal[i], Vec::new()));
        }
        let r = runs.len() - 1;
        runs[r].1.push(i);
        run_of[i] = r;
    }
    let value: Vec<f64> = runs
        .iter()
        .map(|(h, es)| {
            let mut verts: Vec<usize> = es.iter().flat_map(|&i| [i, (i + 1) % n]).collect();
            verts.sort_unstable();
            verts.dedup();
            let s: f64 = verts.iter().map(|&v| if *h { local[v].1 } else { local[v].0 }).sum();
            s / verts.len() as f64
        })
        .collect();
    let mut out = Vec::with_capacity(n);
    for (v, &p) in local.iter().enumerate() {
        let (mut x, mut y) = p;
        let incoming = if closed { Some((v + edges - 1) % edges) } else { v.checked_sub(1) };
        let outgoing = (v < edges).then_some(v);
        for ei in [incoming, outgoing].into_iter().flatten() {
            let r = run_of[ei];
            if runs[r].0 {
                y = value[r];
            } else {
                x = value[r];
            }
        }
        out.push(EastNorth::new(c.x + x * cr - y * sr, c.y + x * sr + y * cr));
    }
    Ok(out)
}

fn node_paths(ds: &DataSet, sel: &[NodeIdx]) -> Option<Vec<(Vec<NodeIdx>, bool)>> {
    let chosen: rustc_hash::FxHashSet<NodeIdx> = sel.iter().copied().collect();
    let mut parents: Vec<WayIdx> = sel.iter().flat_map(|&n| ds.ways_of(n)).collect();
    parents.sort_unstable();
    parents.dedup();
    let mut runs: Vec<(Vec<NodeIdx>, bool)> = Vec::new();
    for w in parents {
        let way = ds.way(w);
        let (ring, closed) = (way.ring(), way.is_closed());
        if closed && ring.iter().all(|n| chosen.contains(n)) {
            runs.push((ring.to_vec(), true));
            continue;
        }
        let start = if closed { ring.iter().position(|n| !chosen.contains(n)).map_or(0, |i| i + 1) } else { 0 };
        let mut run = Vec::new();
        for k in 0..ring.len() {
            let n = ring[(start + k) % ring.len()];
            if chosen.contains(&n) {
                run.push(n);
            } else if !run.is_empty() {
                runs.push((std::mem::take(&mut run), false));
            }
        }
        if !run.is_empty() {
            runs.push((run, false));
        }
    }
    runs.sort_by_key(|(r, _)| std::cmp::Reverse(r.len()));
    let mut taken = rustc_hash::FxHashSet::default();
    let mut paths = Vec::new();
    for (r, closed) in runs {
        if r.len() >= 2 && r.iter().all(|n| !taken.contains(n)) {
            taken.extend(r.iter().copied());
            paths.push((r, closed));
        }
    }
    (taken.len() == chosen.len()).then_some(paths)
}

impl Tool for Orthogonalize {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "orthogonalize",
            icon: "square-dashed",
            name: "Orthogonalize",
            description: "Square corners to 90°, of ways or along the selected nodes",
            category: Category::Geometry,
            shortcut: Some("Q"),
            params: vec![],
        }
    }
    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let ws = ways(sel);
        if ws.is_empty() {
            let ns = nodes(sel);
            if ns.len() < 3 || node_paths(ds, &ns).is_none_or(|ps| ps.iter().any(|(p, _)| p.len() < 3)) {
                return Err("Select ways, or 3 nodes or more in a row".into());
            }
            Ok(())
        } else if ws.iter().any(|&w| ds.way(w).nodes.len() < 3) {
            Err("Select ways with at least 3 nodes".into())
        } else {
            Ok(())
        }
    }
    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        self.check(ds, sel)?;
        let ws = ways(sel);
        if ws.is_empty() {
            return square_nodes(ds, &nodes(sel));
        }
        let l = Local::around(ds, &collect_nodes(ds, sel));
        let mut moves = Vec::new();
        let (mut done, mut skipped, mut last_err) = (0, 0, String::new());
        for &w in &ws {
            let (nodes, closed) = (ds.way(w).ring().to_vec(), ds.way(w).is_closed());
            let ps: Vec<EastNorth> = nodes.iter().map(|&n| l.en(ds, n)).collect();
            match orthogonalize(&ps, closed) {
                Ok(out) => {
                    moves.extend(nodes.into_iter().zip(out));
                    done += 1;
                }
                Err(e) => {
                    skipped += 1;
                    last_err = e;
                }
            }
        }
        if done == 0 {
            return Err(last_err);
        }
        let name = if skipped > 0 {
            let skipped = mapache_core::text::trn("{n} skipped as not orthogonal", "{n} skipped as not orthogonal", skipped);
            mapache_core::text::trnf("Orthogonalize {n} way ({skipped})", "Orthogonalize {n} ways ({skipped})", done, &[("skipped", &skipped)])
        } else {
            mapache_core::text::trn("Orthogonalize {n} way", "Orthogonalize {n} ways", done)
        };
        let mut cmd = Command::new(name);
        cmd.edits = move_edits(ds, &l, &moves);
        Ok(Output::new(cmd))
    }
}

fn square_nodes(ds: &DataSet, sel: &[NodeIdx]) -> Result<Output, String> {
    let l = Local::around(ds, sel);
    let mut moves = Vec::new();
    for (path, closed) in node_paths(ds, sel).unwrap_or_default() {
        let ps: Vec<EastNorth> = path.iter().map(|&n| l.en(ds, n)).collect();
        moves.extend(path.into_iter().zip(orthogonalize(&ps, closed)?));
    }
    let mut cmd = Command::new(mapache_core::text::trn("Orthogonalize {n} node", "Orthogonalize {n} nodes", moves.len()));
    cmd.edits = move_edits(ds, &l, &moves);
    Ok(Output::new(cmd))
}

pub struct Simplify;

impl Tool for Simplify {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "simplify_way",
            icon: "spline",
            name: "Simplify way",
            description: "Remove redundant nodes while keeping the shape within a tolerance",
            category: Category::Geometry,
            shortcut: Some("Shift+Y"),
            params: vec![ParamSpec {
                name: "tolerance",
                label: "Tolerance",
                kind: ParamKind::Number { default: 3.0, min: 0.1, max: 100.0, unit: "m" },
            }],
        }
    }
    fn check(&self, _: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if ways(sel).is_empty() {
            Err("Select at least one way".into())
        } else {
            Ok(())
        }
    }
    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let tol_m = param_f64(&self.info(), params, "tolerance");
        let mut cmd = Command::new("Simplify way");
        let mut removed_total = 0;
        for w in ways(sel) {
            let nodes = ds.way(w).nodes.clone();
            if nodes.len() < 3 {
                continue;
            }
            let l = Local::around(ds, &nodes);
            let ps: Vec<[f64; 2]> = nodes.iter().map(|&n| xy(l.en(ds, n))).collect();
            let mut keep: Vec<bool> = nodes.iter().map(|&n| is_important(ds, n, w)).collect();
            plane::simplify(&ps, tol_m, &mut keep);
            let closed = ds.way(w).is_closed();
            if closed && keep.iter().filter(|&&k| k).count() < 4 {
                continue;
            }
            let new_nodes: Vec<NodeIdx> = nodes.iter().zip(&keep).filter(|(_, k)| **k).map(|(n, _)| *n).collect();
            if new_nodes.len() == nodes.len() {
                continue;
            }
            let mut removed: Vec<NodeIdx> = nodes.iter().zip(&keep).filter(|(_, k)| !**k).map(|(n, _)| *n).collect();
            removed.sort_unstable();
            removed.dedup();
            removed_total += removed.len();
            cmd.push(Edit::WayNodes { way: w, nodes: new_nodes });
            for n in removed {
                cmd.push(ds.delete_edit(Prim::Node(n)));
            }
        }
        cmd.name = mapache_core::text::trn("Simplify way: {n} node removed", "Simplify way: {n} nodes removed", removed_total);
        Ok(Output::new(cmd))
    }
}

pub struct CreateCircle;

impl CreateCircle {
    fn center_radius(ps: &[EastNorth]) -> Option<(EastNorth, f64)> {
        match ps {
            [a, b] => {
                let c = EastNorth::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
                Some((c, dist(*a, c)))
            }
            [a, b, c] => {
                let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
                let side = [(a, b), (b, c), (c, a)].iter().map(|(p, q)| dist(**p, **q)).fold(0.0, f64::max);
                if d.abs() < 2.0 * 1e-3 * side {
                    return None;
                }
                let (a2, b2, c2) = (a.x * a.x + a.y * a.y, b.x * b.x + b.y * b.y, c.x * c.x + c.y * c.y);
                let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
                let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
                let o = EastNorth::new(ux, uy);
                Some((o, dist(*a, o)))
            }
            _ => None,
        }
    }

    fn points(sel: &[Prim]) -> Result<Vec<NodeIdx>, String> {
        let ns: Vec<NodeIdx> = sel.iter().filter_map(|p| p.node()).collect();
        if ns.len() != sel.len() || !(2..=3).contains(&ns.len()) {
            return Err("Select two points (across the circle) or three (on it)".into());
        }
        Ok(ns)
    }
}

impl Tool for CreateCircle {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "create_circle",
            icon: "circle-plus",
            name: "Create circle",
            description: "A round area through the selected points (two across it, or three on it); they stay where they are",
            category: Category::Geometry,
            shortcut: None,
            params: vec![ParamSpec { name: "nodes", label: "Nodes", kind: ParamKind::Number { default: 16.0, min: 6.0, max: 100.0, unit: "" } }],
        }
    }
    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let ns = Self::points(sel)?;
        let l = Local::around(ds, &ns);
        let ps: Vec<EastNorth> = ns.iter().map(|&n| l.en(ds, n)).collect();
        match Self::center_radius(&ps) {
            Some((_, r)) if r > 0.0 => Ok(()),
            _ => Err("No circle goes through the points, as they are in a line (or one spot)".into()),
        }
    }
    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        self.check(ds, sel)?;
        let ns = Self::points(sel)?;
        let l = Local::around(ds, &ns);
        let ps: Vec<EastNorth> = ns.iter().map(|&n| l.en(ds, n)).collect();
        let (c, r) = Self::center_radius(&ps).expect("checked");
        let count = (param_f64(&self.info(), params, "nodes").round() as usize).max(ns.len() * 2);
        let angle = |p: EastNorth| (p.y - c.y).atan2(p.x - c.x);
        let step = std::f64::consts::TAU / count as f64;
        let base = angle(ps[0]);
        let mut slots: Vec<Option<NodeIdx>> = vec![None; count];
        for (&n, &p) in ns.iter().zip(&ps) {
            let k = (((angle(p) - base) / step).round() as i64).rem_euclid(count as i64) as usize;
            let mut k = k;
            while slots[k].is_some() {
                k = (k + 1) % count;
            }
            slots[k] = Some(n);
        }
        let mut cmd = Command::new("Create circle");
        let mut ring = Vec::with_capacity(count + 1);
        for (k, slot) in slots.into_iter().enumerate() {
            let n = match slot {
                Some(n) => n,
                None => {
                    let a = base + step * k as f64;

                    cmd.add_node(ds, l.ll(EastNorth::new(c.x + r * a.cos(), c.y + r * a.sin())))
                }
            };
            ring.push(n);
        }
        ring.push(ring[0]);
        let w = cmd.add_way(ds, ring);
        Ok(Output { command: cmd, select: Some(vec![Prim::Way(w)]) })
    }
}

pub struct Extrude;

impl Extrude {
    fn segment(ds: &DataSet, sel: &[Prim]) -> Result<(mapache_core::WayIdx, usize, usize), String> {
        let ns: Vec<NodeIdx> = sel.iter().filter_map(|p| p.node()).collect();
        let [a, b] = ns[..] else { return Err("Select two nodes in a row of a way (a wall to pull out)".into()) };
        let ws = ways(sel);
        let candidates: Vec<mapache_core::WayIdx> = if ws.is_empty() { ds.parent_ways(a).into_iter().filter(|w| ds.way(*w).nodes.contains(&b)).collect() } else { ws };
        for w in candidates {
            if let Some(i) = ds.way(w).nodes.windows(2).position(|s| s == [a, b] || s == [b, a]) {
                return Ok((w, i, i + 1));
            }
        }
        Err("The two nodes aren't next to each other on a way".into())
    }
}

impl Tool for Extrude {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "extrude",
            icon: "move-diagonal",
            name: "Extrude",
            description: "Pull out the segment between two selected nodes of a way, square to it. An area grows outward (a negative distance pulls it in)",
            category: Category::Geometry,
            shortcut: None,
            params: vec![ParamSpec { name: "distance", label: "Distance", kind: ParamKind::Number { default: 5.0, min: -500.0, max: 500.0, unit: "m" } }],
        }
    }
    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        Self::segment(ds, sel).map(|_| ())
    }
    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let (w, i, j) = Self::segment(ds, sel)?;
        let nodes = ds.way(w).nodes.clone();
        let (a, b) = (nodes[i], nodes[j]);
        let l = Local::around(ds, &nodes);
        let (pa, pb) = (l.en(ds, a), l.en(ds, b));
        let Some(u) = mapache_core::plane::unit(mapache_core::plane::sub(pb.xy(), pa.xy())) else {
            return Err("The two nodes are on the same spot".into());
        };
        let d = param_f64(&self.info(), params, "distance");
        let [mut nx, mut ny] = mapache_core::plane::left_of(u);
        if ds.way(w).is_closed() {
            let ring: Vec<EastNorth> = ds.way(w).ring().iter().map(|&n| l.en(ds, n)).collect();
            if signed_area(&ring) > 0.0 {
                (nx, ny) = (-nx, -ny);
            }
        }
        let mut cmd = Command::new("Extrude");
        let a2 = cmd.add_node(ds, l.ll(EastNorth::new(pa.x + nx * d, pa.y + ny * d)));
        let b2 = cmd.add_node(ds, l.ll(EastNorth::new(pb.x + nx * d, pb.y + ny * d)));
        let mut out = nodes[..=i].to_vec();
        out.extend([a2, b2]);
        out.extend(&nodes[j..]);
        cmd.push(Edit::WayNodes { way: w, nodes: out });
        Ok(Output { command: cmd, select: Some(vec![Prim::Node(a2), Prim::Node(b2)]) })
    }
}

pub struct RoundCorners;

const ARC_SAG: f64 = 0.1;

const MIN_ARC_RADIUS: f64 = 0.1;

const SAME_PLACE: f64 = 0.01;

impl RoundCorners {
    pub fn corner_at(ds: &DataSet, w: WayIdx, i: usize) -> bool {
        let way = ds.way(w);
        let ring = way.ring();
        let passes = 1 + usize::from(way.is_closed() && i == 0);
        ring.len() >= 3
            && (way.is_closed() || (i > 0 && i + 1 < ring.len()))
            && ds.ways_of(ring[i]).filter(|&x| x == w).count() == passes
            && !is_important(ds, ring[i], w)
    }

    fn corners<'a>(ds: &'a DataSet, sel: &[Prim]) -> Box<dyn Iterator<Item = (WayIdx, usize)> + 'a> {
        let ns = nodes(sel);
        let candidates: Box<dyn Iterator<Item = (WayIdx, usize)>> = if ns.is_empty() {
            Box::new(ways(sel).into_iter().flat_map(move |w| (0..ds.way(w).ring().len()).map(move |i| (w, i))))
        } else {
            Box::new(ns.into_iter().filter_map(move |n| match ds.parent_ways(n)[..] {
                [w] => ds.way(w).ring().iter().position(|&x| x == n).map(|i| (w, i)),
                _ => None,
            }))
        };
        Box::new(candidates.filter(move |&(w, i)| Self::corner_at(ds, w, i)))
    }

    fn picked(&self, ds: &DataSet, sel: &[Prim], params: &Value) -> Result<std::collections::BTreeMap<WayIdx, Vec<usize>>, String> {
        let only = match prim_param(ds, params, "corner")? {
            Some(p @ Prim::Node(_)) => Some([p]),
            Some(_) => return Err("\"corner\" takes a node id like \"n12\"".into()),
            None => None,
        };
        let sel = only.as_ref().map_or(sel, |p| p.as_slice());
        self.check(ds, sel)?;
        let mut by_way: std::collections::BTreeMap<WayIdx, Vec<usize>> = Default::default();
        for (w, i) in Self::corners(ds, sel) {
            by_way.entry(w).or_default().push(i);
        }
        for picked in by_way.values_mut() {
            picked.sort_unstable();
            picked.dedup();
        }
        Ok(by_way)
    }

    fn largest(ps: &[EastNorth], picked: &[usize], i: usize) -> Option<f64> {
        let k = ps.len();
        let (h, j) = ((i + k - 1) % k, (i + 1) % k);
        let (a, b, c) = (ps[h].xy(), ps[i].xy(), ps[j].xy());
        let per_metre = plane::fillet_reach(a, b, c, 1.0)?;
        let room = |o: usize, p: [f64; 2]| plane::len(plane::sub(p, b)) / if picked.contains(&o) { 2.0 } else { 1.0 };
        Some(room(h, a).min(room(j, c)) / per_metre)
    }
}

impl Tool for RoundCorners {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "round_corners",
            icon: "square-round-corner",
            name: "Round corners",
            description: "Round the selected corners, or every corner of the selected ways, into arcs of a radius. Corners with tags, in relations or shared with another way stay sharp",
            category: Category::Geometry,
            shortcut: None,
            params: vec![
                ParamSpec { name: "radius", label: "Radius", kind: ParamKind::Number { default: 5.0, min: 0.5, max: 500.0, unit: "m" } },
                ParamSpec { name: "nodes", label: "Nodes", kind: ParamKind::Count { min: 1, max: 99, step: 2 } },
            ],
        }
    }
    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if Self::corners(ds, sel).next().is_none() {
            Err("Select corners of a way, or ways. A corner with tags, in a relation or shared with another way stays sharp".into())
        } else {
            Ok(())
        }
    }
    fn limits(&self, ds: &DataSet, sel: &[Prim], params: &Value) -> Vec<(&'static str, f64)> {
        let Ok(by_way) = self.picked(ds, sel, params) else { return Vec::new() };
        let around: Vec<NodeIdx> = by_way.keys().flat_map(|&w| ds.way(w).ring().to_vec()).collect();
        let l = Local::around(ds, &around);
        let most = by_way
            .iter()
            .flat_map(|(&w, picked)| {
                let ps: Vec<EastNorth> = ds.way(w).ring().iter().map(|&n| l.en(ds, n)).collect();
                picked.iter().filter_map(move |&i| Self::largest(&ps, picked, i)).collect::<Vec<_>>()
            })
            .fold(f64::NAN, f64::max);
        if most.is_nan() { Vec::new() } else { vec![("radius", most)] }
    }
    fn arrow_params(&self) -> [Option<&'static str>; 2] {
        [Some("nodes"), Some("radius")]
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let by_way = self.picked(ds, sel, params)?;
        let r = param_f64(&self.info(), params, "radius");
        let nodes = param_count(params, "nodes");
        let around: Vec<NodeIdx> = by_way.keys().flat_map(|&w| ds.way(w).ring().to_vec()).collect();
        let l = Local::around(ds, &around);
        let mut cmd = Command::new("Round corners");
        let mut moves = Vec::new();
        let (mut done, mut smaller) = (0, 0);
        for (w, picked) in by_way {
            let ring = ds.way(w).ring().to_vec();
            let k = ring.len();
            let ps: Vec<EastNorth> = ring.iter().map(|&n| l.en(ds, n)).collect();
            let mut arcs: Vec<Option<Vec<EastNorth>>> = vec![None; k];
            for &i in &picked {
                let (h, j) = ((i + k - 1) % k, (i + 1) % k);
                let (a, b, c) = (ps[h].xy(), ps[i].xy(), ps[j].xy());
                let Some(largest) = Self::largest(&ps, &picked, i) else { continue };
                let ri = r.min(largest);
                if ri < MIN_ARC_RADIUS {
                    continue;
                }
                smaller += usize::from(largest < r);
                let arc = match nodes {
                    Some(n) => plane::fillet_steps(a, b, c, ri, n as usize + 1),
                    None => plane::fillet(a, b, c, ri, ARC_SAG),
                };
                arcs[i] = arc.map(|arc| arc.into_iter().map(|[x, y]| EastNorth::new(x, y)).collect());
            }
            if arcs.iter().all(Option::is_none) {
                continue;
            }
            let mut seq: Vec<(Option<NodeIdx>, EastNorth)> = Vec::new();
            for (i, arc) in arcs.iter().enumerate() {
                let Some(arc) = arc else {
                    seq.push((Some(ring[i]), ps[i]));
                    continue;
                };
                done += 1;
                let mid = arc.len() / 2;
                moves.push((ring[i], arc[mid]));
                seq.extend(arc.iter().enumerate().map(|(m, &p)| ((m == mid).then_some(ring[i]), p)));
            }
            let mut merged: Vec<(Option<NodeIdx>, EastNorth)> = Vec::with_capacity(seq.len());
            for (n, p) in seq {
                match merged.last_mut() {
                    Some(last) if dist(last.1, p) < SAME_PLACE && (last.0.is_none() || n.is_none()) => {
                        if last.0.is_none() {
                            *last = (n, p);
                        }
                    }
                    _ => merged.push((n, p)),
                }
            }
            let closed = ds.way(w).is_closed();
            if closed && merged.len() > 1 && dist(merged[0].1, merged[merged.len() - 1].1) < SAME_PLACE && (merged[0].0.is_none() || merged[merged.len() - 1].0.is_none()) {
                let last = merged.pop().expect("more than one");
                if merged[0].0.is_none() {
                    merged[0] = last;
                }
            }
            let mut out = Vec::with_capacity(merged.len() + 1);
            for (n, p) in merged {
                out.push(match n {
                    Some(n) => n,
                    None => new_node(ds, &mut cmd, l.ll(p), None),
                });
            }
            if closed {
                out.push(out[0]);
            }
            cmd.push(Edit::WayNodes { way: w, nodes: out });
        }
        if done == 0 {
            return Err("Nothing to round, the way runs straight there or its sides are too short".into());
        }
        cmd.edits.extend(move_edits(ds, &l, &moves));
        cmd.name = if smaller > 0 {
            let smaller = mapache_core::text::trn("{n} at the largest radius that fits", "{n} at the largest radius that fits", smaller);
            mapache_core::text::trnf("Round {n} corner ({smaller})", "Round {n} corners ({smaller})", done, &[("smaller", &smaller)])
        } else {
            mapache_core::text::trn("Round {n} corner", "Round {n} corners", done)
        };
        Ok(Output::new(cmd))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::ground as en;
    use crate::testutil::*;
    use crate::transform::Move;
    use std::f64::consts::TAU;

    fn apply(ds: &mut DataSet, tool: &dyn Tool, sel: &[Prim]) {
        let out = tool.run(ds, sel, &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
    }

    fn square(ds: &DataSet, a: (NodeIdx, NodeIdx), b: (NodeIdx, NodeIdx)) -> f64 {
        let (p, q, r, t) = (en(ds, a.0), en(ds, a.1), en(ds, b.0), en(ds, b.1));
        let (u, v) = ((q.x - p.x, q.y - p.y), (t.x - r.x, t.y - r.y));
        (u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1))
    }

    #[test]
    fn sizes_and_angles_are_true_on_the_ground() {
        for lat in [0.0, 19.4326, 60.17] {
            let mut b = B::new();
            let p = b.point(lat, 10.0);
            let q: Vec<_> = [(0.0, 0.0), (0.0002, 0.00021), (0.0, 0.0004), (-0.00019, 0.0002)].iter().map(|&(y, x)| b.point(lat + 0.001 + y, 10.0 + x)).collect();
            let house = b.way(&[q[0], q[1], q[2], q[3], q[0]], &[("building", "yes")]);
            let mut ds = b.done();
            let before = ds.coord(p);
            let out = Move.run(&mut ds, &[n(p)], &serde_json::json!({"north": 10.0})).unwrap();
            ds.apply_all(out.command.edits);
            let d = mapache_core::geodesy::distance(before, ds.coord(p));
            assert!((d - 10.0).abs() < 0.01, "{lat}: north {d}");
            let before = ds.coord(p);
            let out = Move.run(&mut ds, &[n(p)], &serde_json::json!({"east": 10.0})).unwrap();
            ds.apply_all(out.command.edits);
            let d = mapache_core::geodesy::distance(before, ds.coord(p));
            assert!((d - 10.0).abs() < 0.01, "{lat}: east {d}");
            apply(&mut ds, &Orthogonalize, &[w(house)]);
            for k in 0..4 {
                let (a, m, c) = (q[(k + 3) % 4], q[k], q[(k + 1) % 4]);
                let cos = square(&ds, (m, a), (m, c));
                assert!(cos.abs() < 1e-3, "{lat}: corner {k} cos {cos}");
            }
        }
    }

    #[test]
    fn orthogonalize_squares_a_skewed_box() {
        let mut b = B::new();
        let a = b.point(0.0, 0.0);
        let c = b.point(0.00002, 0.001);
        let d = b.point(0.001, 0.00098);
        let e = b.point(0.00099, -0.00001);
        let w1 = b.way(&[a, c, d, e, a], &[("building", "yes")]);
        let mut ds = b.done();
        apply(&mut ds, &Orthogonalize, &[w(w1)]);
        let ps: Vec<EastNorth> = [a, c, d, e].iter().map(|&n| en(&ds, n)).collect();
        for i in 0..4 {
            let (p, q, r) = (ps[i], ps[(i + 1) % 4], ps[(i + 2) % 4]);
            let dot = (q.x - p.x) * (r.x - q.x) + (q.y - p.y) * (r.y - q.y);
            let l = (q.x - p.x).hypot(q.y - p.y) * (r.x - q.x).hypot(r.y - q.y);
            assert!((dot / l).abs() < 1e-3, "corner {i} not square: {}", dot / l);
        }
    }

    fn corner(ds: &DataSet, a: NodeIdx, m: NodeIdx, c: NodeIdx) -> f64 {
        let (a, m, c) = (en(ds, a), en(ds, m), en(ds, c));
        let (u, v) = ((a.x - m.x, a.y - m.y), (c.x - m.x, c.y - m.y));
        (u.0 * v.0 + u.1 * v.1) / (u.0.hypot(u.1) * v.0.hypot(v.1))
    }

    #[test]
    fn orthogonalize_nodes_along_a_way() {
        let mut b = B::new();
        let far = b.point(-0.002, 0.0005);
        let a = b.point(0.0, 0.0);
        let m = b.point(0.00003, 0.001);
        let c = b.point(0.001, 0.00095);
        let far2 = b.point(0.0015, 0.003);
        b.way(&[far, a, m, c, far2, far], &[("landuse", "grass")]);
        let mut ds = b.done();
        let (before_far, before_far2) = (en(&ds, far), en(&ds, far2));
        assert!(corner(&ds, a, m, c).abs() > 0.01);
        apply(&mut ds, &Orthogonalize, &[n(c), n(a), n(m)]);
        assert!(corner(&ds, a, m, c).abs() < 1e-3, "{}", corner(&ds, a, m, c));
        assert_eq!((en(&ds, far), en(&ds, far2)), (before_far, before_far2));
        assert_eq!(node_paths(&ds, &[far2, far, a]), Some(vec![(vec![far2, far, a], false)]));
    }

    #[test]
    fn orthogonalize_nodes_only_in_a_row() {
        let mut b = B::new();
        let a = b.point(0.0, 0.0);
        let x = b.point(0.0, 0.0005);
        let m = b.point(0.00003, 0.001);
        let c = b.point(0.001, 0.00095);
        b.way(&[a, x, m, c], &[]);
        let ds = b.done();
        assert_eq!(node_paths(&ds, &[a, m, c]), None);
        assert!(Orthogonalize.check(&ds, &[n(a), n(m), n(c)]).is_err());
        assert!(Orthogonalize.check(&ds, &[n(a), n(x), n(c)]).is_err());
        assert!(Orthogonalize.check(&ds, &[n(a), n(x)]).is_err());
        assert!(Orthogonalize.check(&ds, &[n(x), n(m), n(c)]).is_ok());
    }

    #[test]
    fn orthogonalize_refuses_round_shapes() {
        let mut b = B::new();
        let ns: Vec<NodeIdx> = (0..8)
            .map(|i| {
                let a = i as f64 * TAU / 8.0;
                b.point(0.001 * a.sin(), 0.001 * a.cos())
            })
            .collect();
        let mut ring = ns.clone();
        ring.push(ns[0]);
        let w1 = b.way(&ring, &[]);
        let mut ds = b.done();
        assert!(Orthogonalize.run(&mut ds, &[w(w1)], &Value::Null).is_err());
    }

    #[test]
    fn simplify_drops_collinear_nodes() {
        let mut b = B::new();
        let ns: Vec<NodeIdx> = (0..5).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let w1 = b.way(&ns, &[]);
        let mut ds = b.done();
        apply(&mut ds, &Simplify, &[w(w1)]);
        assert_eq!(ds.way(w1).nodes, vec![ns[0], ns[4]]);
        assert!(!ds.is_live(n(ns[2])));
    }

    #[test]
    fn circles_through_two_or_three_points() {
        let mut b = B::new();
        let (p, q) = (b.point(0.0, 0.0), b.point(0.0, 0.002));
        let r = b.point(0.001, 0.001);
        let line = [b.point(0.01, 0.0), b.point(0.01, 0.001), b.point(0.01, 0.002)];
        let mut ds = b.done();
        let out = CreateCircle.run(&mut ds, &[n(p), n(q)], &serde_json::json!({"nodes": 12})).unwrap();
        let Prim::Way(c) = out.select.clone().unwrap()[0] else { panic!() };
        ds.apply_all(out.command.edits);
        let ring = &ds.way(c).nodes;
        assert_eq!(ring.len(), 13);
        assert!(ring.contains(&p) && ring.contains(&q), "the points stay on it");
        let mid = crate::util::Local::around(&ds, &[mapache_core::NodeIdx(0)]).en(&ds, p);
        let mid = EastNorth::new((mid.x + en(&ds, q).x) / 2.0, (mid.y + en(&ds, q).y) / 2.0);
        let rad: Vec<f64> = ring.iter().map(|&x| { let e = en(&ds, x); ((e.x - mid.x).powi(2) + (e.y - mid.y).powi(2)).sqrt() }).collect();
        assert!(rad.iter().all(|d| (d - rad[0]).abs() < 0.05), "{rad:?}");
        assert!(CreateCircle.check(&ds, &[n(p), n(q), n(r)]).is_ok());
        assert!(CreateCircle.check(&ds, &line.map(n)).unwrap_err().contains("in a line"));
    }

    #[test]
    fn extrude_grows_an_area_outward() {
        let mut b = B::new();
        let c: Vec<NodeIdx> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001), (0.001, 0.0)].iter().map(|&(la, lo)| b.point(la, lo)).collect();
        let house = b.way(&[c[0], c[1], c[2], c[3], c[0]], &[("building", "yes")]);
        let mut ds = b.done();
        let out = Extrude.run(&mut ds, &[n(c[1]), n(c[2])], &serde_json::json!({"distance": 10.0})).unwrap();
        ds.apply_all(out.command.edits);
        let nodes = &ds.way(house).nodes;
        assert_eq!(nodes.len(), 7);
        let new_e: Vec<f64> = nodes[2..4].iter().map(|&x| ds.coord(x).lon()).collect();
        assert!(new_e.iter().all(|&lon| lon > 0.001), "outward is east: {new_e:?}");
        assert!(Extrude.check(&ds, &[n(c[0]), n(c[2])]).is_err(), "not in a row");
    }
    #[test]
    fn round_corners_puts_an_arc_of_the_radius_on_the_ground() {
        let mut b = B::new();
        let (a, k, c) = (b.point(40.00018, 10.0), b.point(40.0, 10.0), b.point(40.0, 10.000235));
        let way = b.way(&[a, k, c], &[("barrier", "kerb")]);
        let mut ds = b.done();
        let corner = en(&ds, k);
        let out = RoundCorners.run(&mut ds, &[n(k)], &serde_json::json!({"radius": 5.0})).unwrap();
        assert_eq!(out.command.name, "Round 1 corner");
        ds.apply_all(out.command.edits);
        let nodes = ds.way(way).nodes.clone();
        assert!(nodes.len() >= 7 && nodes[0] == a && nodes[nodes.len() - 1] == c, "{nodes:?}");
        assert_eq!(nodes[nodes.len() / 2], k, "the corner's node in the middle");
        let centre = EastNorth::new(corner.x + 5.0, corner.y + 5.0);
        for &x in &nodes[1..nodes.len() - 1] {
            let p = en(&ds, x);
            assert!(((p.x - centre.x).hypot(p.y - centre.y) - 5.0).abs() < 0.02, "{x:?} off the circle");
            assert!(ds.tags(Prim::Node(x)).is_empty());
        }
    }

    #[test]
    fn round_corners_keeps_corners_that_matter_and_fits_the_radius() {
        let mut b = B::new();
        let (dlat, dlon) = (10.0 / 110_574.0, 10.0 / 111_319.5);
        let q = [b.node(0.0, 0.0, &[("barrier", "gate")]), b.point(0.0, dlon), b.point(dlat, dlon), b.point(dlat, 0.0)];
        let square = b.way(&[q[0], q[1], q[2], q[3], q[0]], &[("leisure", "pitch")]);
        let mut ds = b.done();
        let before = ds.coord(q[0]);
        let out = RoundCorners.run(&mut ds, &[w(square)], &serde_json::json!({"radius": 6.0})).unwrap();
        assert_eq!(out.command.name, "Round 3 corners (3 at the largest radius that fits)");
        let out = RoundCorners.run(&mut ds, &[w(square)], &serde_json::json!({"radius": 3.0})).unwrap();
        assert_eq!(out.command.name, "Round 3 corners");
        ds.apply_all(out.command.edits);
        assert_eq!(ds.coord(q[0]), before);
        assert!(ds.way(square).is_closed() && ds.way(square).nodes.contains(&q[0]));
        let mut b = B::new();
        let line: Vec<NodeIdx> = (0..3).map(|i| b.point(0.0, i as f64 * 0.001)).collect();
        let (top, side) = (b.point(0.001, 0.0), b.point(0.001, 0.001));
        b.way(&line, &[]);
        b.way(&[top, line[0], side], &[]);
        let mut ds = b.done();
        assert!(RoundCorners.check(&ds, &[n(line[2])]).is_err(), "an end");
        assert!(RoundCorners.check(&ds, &[n(line[0])]).is_err(), "shared");
        let err = RoundCorners.run(&mut ds, &[n(line[1])], &serde_json::json!({"radius": 5.0})).err().unwrap();
        assert!(err.contains("straight"), "{err}");
    }

    #[test]
    fn round_corners_meeting_mid_side_share_one_node() {
        let mut b = B::new();
        let (dlat, dlon) = (10.0 / 110_574.0, 10.0 / 111_319.5);
        let q = [b.point(0.0, 0.0), b.point(0.0, dlon), b.point(dlat, dlon), b.point(dlat, 0.0)];
        let square = b.way(&[q[0], q[1], q[2], q[3], q[0]], &[("building", "yes")]);
        let mut ds = b.done();
        let side = (0..4).map(|i| { let (p, r) = (en(&ds, q[i]), en(&ds, q[(i + 1) % 4])); (p.x - r.x).hypot(p.y - r.y) }).fold(f64::INFINITY, f64::min);
        let out = RoundCorners.run(&mut ds, &[w(square)], &serde_json::json!({"radius": side / 2.0 - 0.003})).unwrap();
        ds.apply_all(out.command.edits);
        let ring = ds.way(square).ring().to_vec();
        assert_eq!(ring.len(), 16, "four arcs of five points, joined: {ring:?}");
        for i in 0..ring.len() {
            let (p, r) = (en(&ds, ring[i]), en(&ds, ring[(i + 1) % ring.len()]));
            assert!((p.x - r.x).hypot(p.y - r.y) > 0.5, "nodes {i} and the next on one spot");
        }
        assert!(q.iter().all(|c| ring.contains(c)), "the corners stay, on the arcs");
    }
    #[test]
    fn round_corners_with_as_many_nodes_as_asked() {
        let ring = |nodes: serde_json::Value| {
            let mut b = B::new();
            let (dlat, dlon) = (10.0 / 110_574.0, 10.0 / 111_319.5);
            let q = [b.point(0.0, 0.0), b.point(0.0, dlon), b.point(dlat, dlon), b.point(dlat, 0.0)];
            let square = b.way(&[q[0], q[1], q[2], q[3], q[0]], &[("leisure", "pitch")]);
            let mut ds = b.done();
            let id = ds.osm_id(n(q[2])).to_string();
            let out = RoundCorners.run(&mut ds, &[w(square)], &serde_json::json!({"radius": 2.0, "corner": id, "nodes": nodes})).unwrap();
            ds.apply_all(out.command.edits);
            (q, ds.way(square).ring().to_vec())
        };
        let (q, five) = ring(serde_json::json!(5));
        assert_eq!(five.len(), 4 + 2 + 4);
        let at = five.iter().position(|&k| k == q[2]).unwrap();
        assert!(five[at - 4] == q[1] && five[at + 4] == q[3], "{five:?}");
        assert_eq!(ring(serde_json::Value::Null).1.len(), 4 + 2 + 2);
        let info = RoundCorners.info();
        assert!(crate::check_params(&info, &serde_json::json!({"nodes": 4})).is_err());
        assert!(crate::check_params(&info, &serde_json::json!({"nodes": 101})).is_err());
        assert!(crate::check_params(&info, &serde_json::json!({"nodes": 99})).is_ok());
        let kind = &info.params[1].kind;
        let step = |now, up| crate::step_count(kind, now, up);
        assert_eq!((step(None, true), step(Some(1), false), step(Some(3), false)), (Some(1), None, Some(1)));
        assert_eq!((step(Some(99), true), step(None, false)), (Some(99), None));
    }

    #[test]
    fn round_corners_of_one_named_corner() {
        let mut b = B::new();
        let (dlat, dlon) = (10.0 / 110_574.0, 10.0 / 111_319.5);
        let q = [b.point(0.0, 0.0), b.point(0.0, dlon), b.point(dlat, dlon), b.point(dlat, 0.0)];
        let square = b.way(&[q[0], q[1], q[2], q[3], q[0]], &[("leisure", "pitch")]);
        let mut ds = b.done();
        let id = ds.osm_id(n(q[2])).to_string();
        let out = RoundCorners.run(&mut ds, &[w(square)], &serde_json::json!({"radius": 2.0, "corner": id})).unwrap();
        assert_eq!(out.command.name, "Round 1 corner");
        let id = ds.osm_id(w(square)).to_string();
        assert!(RoundCorners.run(&mut ds, &[w(square)], &serde_json::json!({"radius": 2.0, "corner": id})).is_err());
        let id = ds.osm_id(n(q[2])).to_string();
        let most = |p: serde_json::Value| RoundCorners.limits(&ds, &[w(square)], &p)[0].1;
        assert!((most(serde_json::json!({"corner": id})) - 10.0).abs() < 0.01);
        assert!((most(serde_json::json!({})) - 5.0).abs() < 0.01);
        let out = RoundCorners.run(&mut ds, &[w(square)], &serde_json::json!({"radius": 50.0, "corner": id})).unwrap();
        assert_eq!(out.command.name, "Round 1 corner (1 at the largest radius that fits)");
        let (p1, p3) = (ds.coord(q[1]), ds.coord(q[3]));
        ds.apply_all(out.command.edits);
        let ring = ds.way(square).ring().to_vec();
        assert!(q.iter().all(|c| ring.contains(c)) && ds.coord(q[1]) == p1 && ds.coord(q[3]) == p3, "{ring:?}");
        for i in 0..ring.len() {
            let (p, r) = (en(&ds, ring[i]), en(&ds, ring[(i + 1) % ring.len()]));
            assert!((p.x - r.x).hypot(p.y - r.y) > 0.5, "nodes {i} and the next on one spot");
        }
    }
}
