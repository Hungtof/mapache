use mapache_core::{Command, DataSet, Edit, LatLon, NodeIdx, Prim, WayIdx};
use mapache_tools::{Category, Output, Tool, ToolInfo};
use rustc_hash::FxHashSet;
use serde_json::Value;

use crate::crossings::{self, local, meters, offset, road_width};
use crate::draw::{self, Pending};
use crate::tags::{self, Presence};

pub fn generates(ds: &DataSet, w: WayIdx) -> bool {
    crate::is_street(ds, w) && !matches!(ds.tag(Prim::Way(w), "highway"), Some("service" | "living_street" | "busway"))
}

pub struct Generate;

impl Tool for Generate {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "sidewalks_generate",
            icon: "footprints",
            name: "Generate sidewalks",
            description: "For the selected streets (or \"ways\"), add crossings over the roads at their junctions (kind left to review) and sidewalks drawn apart on each side not tagged \"no\", each block not beside one already drawn, joined at the corners (params: ways, unknown: draw or skip, crossings: true or false, beyond_kerb: meters from each street's curb to its sidewalks' axis, default 1.5; building_clearance: meters kept from buildings, default 0.5; crossing_setback: meters from the crossed street's curb to the crossing, default 2; min_stretch: no crossing over a stretch of street shorter than this many meters between junctions, default 0; min_dead_end: dead-end streets shorter than this many meters get none, default 0)",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, _: &DataSet, _: &[Prim]) -> Result<(), String> {
        Ok(())
    }

    fn mechanical(&self) -> bool {
        true
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let mut streets: Vec<WayIdx> = match params.get("ways").and_then(Value::as_array) {
            Some(ids) => ids
                .iter()
                .filter_map(Value::as_str)
                .filter_map(|s| s.trim_start_matches('w').parse::<i64>().ok())
                .filter_map(|id| ds.find_way(id))
                .filter(|&w| ds.is_live(Prim::Way(w)))
                .collect(),
            None => sel.iter().filter_map(|p| p.way()).collect(),
        };
        streets.retain(|&w| generates(ds, w) && ds.way(w).nodes.len() >= 2 && !ds.way(w).is_closed());
        let num = |k: &str, d: f64, max: f64| params.get(k).and_then(Value::as_f64).map_or(d, |v| v.clamp(0.0, max));
        let shape = draw::Shape::from_params(params);
        let setback = num("crossing_setback", crossings::SETBACK, 20.0);
        let min_stretch = num("min_stretch", 0.0, 200.0);
        if shape.dead_end > 0.0 {
            streets.retain(|&w| !short_dead_end(ds, w, shape.dead_end));
        }
        streets.sort_unstable();
        streets.dedup();
        if streets.is_empty() {
            return Err("Select the streets to give sidewalks".into());
        }
        let draw_unknown = params.get("unknown").and_then(Value::as_str) != Some("skip");
        let with_crossings = params.get("crossings").and_then(Value::as_bool).unwrap_or(true);
        let already: Vec<[Vec<(f64, f64)>; 2]> = streets
            .iter()
            .map(|&w| {
                let (mut s, m) = (crate::separate_spans(ds, w), crate::street_alongside_spans(ds, w));
                for (i, m) in m.into_iter().enumerate() {
                    s[i].extend(m);
                }
                s
            })
            .collect();
        let mut all = Command::new("Generate sidewalks");
        let mut steps: Vec<Vec<Edit>> = Vec::new();
        let trial = ds.trial_start();
        let set: FxHashSet<WayIdx> = streets.iter().copied().collect();
        let junctions: Vec<NodeIdx> = {
            let mut j: Vec<NodeIdx> = streets.iter().flat_map(|&w| ds.way(w).nodes.clone()).filter(|&n| mapache_mod_turns::junction::arms(ds, n).iter().filter(|a| generates(ds, a.way) && shape.cuts(ds, a.way)).count() >= 3).collect();
            j.sort_unstable();
            j.dedup();
            j
        };
        if with_crossings {
            let mut offs: rustc_hash::FxHashMap<(WayIdx, usize), Vec<f64>> = Default::default();
            let mut todo: Vec<(NodeIdx, WayIdx, f64, ([Option<f64>; 2], [Option<f64>; 2]))> = Vec::new();
            for &j in &junctions {
                let arms = mapache_mod_turns::junction::arms(ds, j);
                for a in arms.iter().filter(|a| set.contains(&a.way)) {
                    if crossings::find(ds, j, a).is_some() || (min_stretch > 0.0 && crossings::stretch(ds, j, a) < min_stretch) {
                        continue;
                    }
                    let ends = if params.get("crossing_setback").is_some() { ([None, None], [None, None]) } else { crossing_ends(ds, j, &arms, a, &shape, draw_unknown, &set, &mut offs) };
                    todo.push((j, a.way, a.bearing, ends));
                }
            }
            for (j, way, bearing, (ends, across)) in todo {
                let arms = mapache_mod_turns::junction::arms(ds, j);
                let Some(a) = arms.iter().find(|a| a.way == way && (a.bearing - bearing).abs() < 1.0) else { continue };
                let mut cmd = Command::new("");
                crossings::draw_unreviewed_between(ds, &mut cmd, j, &arms, a, setback, &shape, ends, across);
                apply(ds, &mut all, &mut steps, cmd);
            }
        }
        let mut made: Vec<WayIdx> = Vec::new();
        for (si, &w) in streets.iter().enumerate() {
            let near = &already[si];
            let mut sides = tags::read(ds, w);
            let mut cmd = Command::new("");
            let mut pending = Pending::default();
            let mut changed = false;
            for i in 0..2 {
                let p = sides[i].presence;
                let go = match p {
                    Presence::Yes => true,
                    Presence::Unknown => draw_unknown,
                    _ => false,
                };
                if !go {
                    continue;
                }
                match draw::draw_side_except(ds, &mut cmd, &mut pending, w, i, &sides[i], None, &shape, &near[i]) {
                    Ok(ways) if ways.is_empty() => continue,
                    Ok(ways) => made.extend(ways),
                    Err(e) => {
                        rollback(ds, steps, trial);
                        return Err(e);
                    }
                }
                sides[i] = tags::Side { presence: Presence::Separate, ..Default::default() };
                changed = true;
            }
            pending.finish(&mut cmd);
            if changed {
                let ch = tags::write(ds, w, &sides);
                let t = ds.tags_with(Prim::Way(w), ch.iter());
                cmd.push(Edit::Tags { prim: Prim::Way(w), tags: t });
            }
            apply(ds, &mut all, &mut steps, cmd);
        }
        let corners: Vec<NodeIdx> = {
            let mut c: Vec<NodeIdx> = streets
                .iter()
                .flat_map(|&w| ds.way(w).nodes.clone())
                .filter(|&n| mapache_mod_turns::junction::arms(ds, n).iter().filter(|a| generates(ds, a.way) && shape.cuts(ds, a.way)).count() >= 2 && ds.parent_ways(n).into_iter().filter(|&o| shape.cuts(ds, o)).count() >= 2)
                .collect();
            c.sort_unstable();
            c.dedup();
            c
        };
        for &j in &corners {
            let mut cmd = Command::new("");
            made.extend(join_corners(ds, &mut cmd, j, &shape));
            apply(ds, &mut all, &mut steps, cmd);
        }
        join_pedestrian(ds, &mut all, &mut steps, &streets, &made);
        for inv in steps.into_iter().rev() {
            ds.apply_all(inv);
        }
        ds.trial_end(trial);
        all.name = "Generate sidewalks".into();
        Ok(Output { command: all, select: Some(made.into_iter().map(Prim::Way).collect()) })
    }
}

#[allow(clippy::too_many_arguments)]
fn crossing_ends(ds: &DataSet, j: NodeIdx, arms: &[mapache_mod_turns::junction::Arm], a: &mapache_mod_turns::junction::Arm, shape: &draw::Shape, draw_unknown: bool, set: &FxHashSet<WayIdx>, offs: &mut rustc_hash::FxHashMap<(WayIdx, usize), Vec<f64>>) -> ([Option<f64>; 2], [Option<f64>; 2]) {
    let dir = |bearing: f64| {
        let r = bearing.to_radians();
        (r.sin(), r.cos())
    };
    let mut facing = |b: &mapache_mod_turns::junction::Arm, toward: (f64, f64)| -> Option<f64> {
        if !set.contains(&b.way) {
            return None;
        }
        let ns = &ds.way(b.way).nodes;
        let i = ns.iter().position(|&n| n == j)?;
        let (seg, forward) = if ns.get(i + 1) == Some(&b.next) {
            (i, true)
        } else if i > 0 && ns[i - 1] == b.next {
            (i - 1, false)
        } else {
            return None;
        };
        let vb = dir(b.bearing);
        let d = if forward { vb } else { (-vb.0, -vb.1) };
        let side = if d.0 * toward.1 - d.1 * toward.0 > 0.0 { tags::LEFT } else { tags::RIGHT };
        let go = match tags::read(ds, b.way)[side].presence {
            Presence::Yes => true,
            Presence::Unknown => draw_unknown,
            _ => false,
        };
        if !go {
            return None;
        }
        offs.entry((b.way, side)).or_insert_with(|| draw::side_offsets(ds, b.way, side, None, shape)).get(seg).copied()
    };
    let va = dir(a.bearing);
    let streets: Vec<&mapache_mod_turns::junction::Arm> = arms.iter().filter(|b| b.way != a.way || b.next != a.next).filter(|b| shape.cuts(ds, b.way)).collect();
    let turn = |b: &&mapache_mod_turns::junction::Arm| (b.bearing - a.bearing).rem_euclid(360.0);
    let right = streets.iter().filter(|b| turn(b) > 1.0).min_by(|x, y| turn(x).total_cmp(&turn(y)));
    let left = streets.iter().filter(|b| turn(b) < 359.0).max_by(|x, y| turn(x).total_cmp(&turn(y)));
    let along = [left.and_then(|b| facing(b, va)), right.and_then(|b| facing(b, va))];
    let across = [facing(a, (-va.1, va.0)), facing(a, (va.1, -va.0))];
    (along, across)
}

pub(crate) fn rollback(ds: &mut DataSet, steps: Vec<Vec<Edit>>, trial: mapache_core::Trial) {
    for inv in steps.into_iter().rev() {
        ds.apply_all(inv);
    }
    ds.trial_end(trial);
}

pub(crate) fn short_dead_end(ds: &DataSet, w: WayIdx, min: f64) -> bool {
    let ns = &ds.way(w).nodes;
    let (Some(&a), Some(&b)) = (ns.first(), ns.last()) else { return false };
    let open = |n: NodeIdx| !ds.parent_ways(n).into_iter().any(|o| o != w && crate::cuts(ds, o));
    if !(open(a) || open(b)) {
        return false;
    }
    mapache_core::measure::path_length(ds, ns) < min
}

pub(crate) fn join_pedestrian(ds: &mut DataSet, all: &mut Command, steps: &mut Vec<Vec<Edit>>, streets: &[WayIdx], made: &[WayIdx]) {
    let mut b = mapache_core::BBox::EMPTY;
    for &w in streets {
        if let Some(x) = ds.way_bbox(w) {
            b.extend(x.min);
            b.extend(x.max);
        }
    }
    let mut pedestrian: Vec<Prim> = made.iter().copied().map(Prim::Way).collect();
    pedestrian.extend(
        ds.ways_in(&b)
            .into_iter()
            .filter(|&w| !made.contains(&w) && ds.is_live(Prim::Way(w)) && matches!(ds.tag(Prim::Way(w), "footway"), Some("crossing" | "sidewalk")))
            .map(Prim::Way),
    );
    let Some(join) = mapache_tools::builtin().into_iter().find(|t| t.info().id == "join_crossings") else { return };
    if pedestrian.len() > 1
        && let Ok(out) = join.run(ds, &pedestrian, &Value::Null)
    {
        apply(ds, all, steps, out.command);
    }
    let past: Vec<WayIdx> = ds
        .ways_in(&b)
        .into_iter()
        .filter(|&o| {
            let op = Prim::Way(o);
            ds.is_live(op)
                && ds.tag(op, "highway").is_some()
                && !crate::cuts(ds, o)
                && !matches!(ds.tag(op, "footway"), Some("crossing" | "sidewalk"))
                && ds.tag(op, "area") != Some("yes")
                && !mapache_core::filter::is_bridge(ds, op)
                && !mapache_core::filter::is_tunnel(ds, op)
        })
        .collect();
    for &m in made {
        let Some(mb) = ds.way_bbox(m).filter(|_| ds.is_live(Prim::Way(m))) else { continue };
        for &o in &past {
            if ds.way_bbox(o).is_some_and(|ob| ob.intersects(&mb))
                && let Ok(out) = join.run(ds, &[Prim::Way(m), Prim::Way(o)], &Value::Null)
            {
                apply(ds, all, steps, out.command);
            }
        }
    }
}

pub(crate) fn apply(ds: &mut DataSet, all: &mut Command, steps: &mut Vec<Vec<Edit>>, cmd: Command) {
    steps.push(ds.apply_all(cmd.edits.clone()));
    all.edits.extend(cmd.edits);
}

pub(crate) fn join_corners(ds: &mut DataSet, cmd: &mut Command, j: NodeIdx, shape: &draw::Shape) -> Vec<WayIdx> {
    let jc = ds.coord(j);
    let streets: Vec<mapache_mod_turns::junction::Arm> = mapache_mod_turns::junction::arms(ds, j).into_iter().filter(|a| shape.cuts(ds, a.way)).collect();
    let arms: Vec<f64> = streets.iter().map(|a| a.bearing).collect();
    if arms.len() < 2 {
        return Vec::new();
    }
    let mut reach = streets.iter().map(|a| road_width(ds, a.way)).fold(0.0f64, f64::max) + 10.0;
    for a in &streets {
        let own = road_width(ds, a.way) / 2.0 + shape.beyond;
        for left in [true, false] {
            let Some((angle, x)) = crossings::beside(ds, j, a.bearing, a.way, left, shape) else { continue };
            if let Some(along) = crossings::corner_along(angle, own, road_width(ds, x) / 2.0 + shape.beyond) {
                let past = crossings::SETBACK / angle.to_radians().sin().max(0.17);
                reach = reach.max((along + past).hypot(own) + 2.0);
            }
        }
    }
    let reach = reach.min(80.0);
    let b = mapache_core::geodesy::Flat::bbox_around(jc, reach);
    let mut ends: Vec<(f64, NodeIdx, WayIdx, (f64, f64), bool, NodeIdx)> = Vec::new();
    for w in ds.ways_in(&b) {
        let wp = Prim::Way(w);
        let crossing = ds.tag(wp, "footway") == Some("crossing");
        if !ds.is_live(wp) || !(crossing || ds.tag(wp, "footway") == Some("sidewalk")) {
            continue;
        }
        let ns = ds.way(w).nodes.clone();
        if ns.len() < 2 {
            continue;
        }
        for (e, prev) in [(ns[0], ns[1]), (*ns.last().unwrap(), ns[ns.len() - 2])] {
            let other_sidewalk = ds.ways_of(e).any(|o| o != w && ds.is_live(Prim::Way(o)) && ds.tag(Prim::Way(o), "footway") == Some("sidewalk"));
            if meters(jc, ds.coord(e)) > reach || other_sidewalk {
                continue;
            }
            let bearing = crate::crossings::bearing(jc, ds.coord(e));
            let (tx, ty) = local(ds.coord(prev), ds.coord(e));
            if crossing && ds.ways_of(e).any(|o| o != w) {
                continue;
            }
            ends.push((bearing, e, w, (tx, ty), crossing, prev));
        }
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut made = Vec::new();
    let mut used: FxHashSet<NodeIdx> = FxHashSet::default();
    let mut sorted = arms.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let sector = |bearing: f64| sorted.iter().filter(|&&a| a <= bearing).count() % sorted.len();
    for i in 0..ends.len() {
        let k = (i + 1) % ends.len();
        if i == k {
            break;
        }
        let (a, b) = (&ends[i], &ends[k]);
        if used.contains(&a.1) || used.contains(&b.1) || a.2 == b.2 || sector(a.0) != sector(b.0) || (a.4 && b.4 && meters(ds.coord(a.1), ds.coord(b.1)) > 3.0) {
            continue;
        }
        used.insert(a.1);
        used.insert(b.1);
        let (pa, pb) = (ds.coord(a.1), ds.coord(b.1));
        let overshoot = [(a, b), (b, a)].into_iter().find(|(x, y)| {
            !x.4 && ds.osm_id(Prim::Way(x.2)).id < 0
                && ds.ways_of(x.1).count() == 1
                && meters(ds.coord(x.1), ds.coord(y.1)) < 3.0
                && meters(ds.coord(x.5), ds.coord(y.1)) > 0.5
                && off_segment(ds.coord(y.1), ds.coord(x.5), ds.coord(x.1)) < 0.3
        });
        if let Some((x, y)) = overshoot {
            let mut nodes: Vec<NodeIdx> = ds.way(x.2).nodes.iter().map(|&n| if n == x.1 { y.1 } else { n }).collect();
            nodes.dedup();
            cmd.push(Edit::WayNodes { way: x.2, nodes });
            if ds.ways_of(x.1).count() == 1 && ds.node(x.1).tags.is_empty() {
                cmd.push(ds.delete_edit(Prim::Node(x.1)));
            }
            continue;
        }
        if meters(pa, pb) < 0.5 {
            let nodes: Vec<NodeIdx> = ds.way(b.2).nodes.iter().map(|&x| if x == b.1 { a.1 } else { x }).collect();
            cmd.push(Edit::WayNodes { way: b.2, nodes });
            if ds.ways_of(b.1).count() == 1 {
                cmd.push(ds.delete_edit(Prim::Node(b.1)));
            }
            continue;
        }
        let pts = if a.4 || b.4 { Vec::new() } else { corner_curve(pa, a.3, pb, b.3) };
        let mut path = vec![pa];
        path.extend(pts.iter().copied());
        path.push(pb);
        if crossings::crosses_a_street(ds, &path, None) {
            used.remove(&a.1);
            used.remove(&b.1);
            continue;
        }
        let mut nodes = vec![a.1];
        for p in pts {
            let n = cmd.add_node(ds, p);
            nodes.push(n);
        }
        nodes.push(b.1);
        let w = cmd.add_way(ds, nodes);
        let surface = ds.tag(Prim::Way(a.2), "surface").filter(|s| ds.tag(Prim::Way(b.2), "surface") == Some(*s)).map(str::to_string);
        let t = ds.tags_with(Prim::Way(w), [("highway", Some("footway")), ("footway", Some("sidewalk")), ("surface", surface.as_deref())]);
        cmd.push(Edit::Tags { prim: Prim::Way(w), tags: t });
        made.push(w);
    }
    made
}

fn off_segment(p: LatLon, a: LatLon, b: LatLon) -> f64 {
    mapache_core::geodesy::segment_distance(p, a, b)
}

fn corner_curve(a: LatLon, ta: (f64, f64), b: LatLon, tb: (f64, f64)) -> Vec<LatLon> {
    let (bx, by) = local(a, b);
    let la = (ta.0 * ta.0 + ta.1 * ta.1).sqrt().max(1e-9);
    let lb = (tb.0 * tb.0 + tb.1 * tb.1).sqrt().max(1e-9);
    let (da, db) = ((ta.0 / la, ta.1 / la), (-tb.0 / lb, -tb.1 / lb));
    let den = da.0 * db.1 - da.1 * db.0;
    if den.abs() < 0.05 {
        return Vec::new();
    }
    let s = (bx * db.1 - by * db.0) / den;
    if s <= 0.0 || s > 40.0 {
        return Vec::new();
    }
    let len = (bx * bx + by * by).sqrt();
    let inner = ((len / 2.0) as usize).min(3);
    if len < 3.0 || inner == 0 {
        return Vec::new();
    }
    let mut na = (-da.1, da.0);
    if na.0 * bx + na.1 * by < 0.0 {
        na = (-na.0, -na.1);
    }
    let mut nb = (-db.1, db.0);
    if nb.0 * -bx + nb.1 * -by < 0.0 {
        nb = (-nb.0, -nb.1);
    }
    let det = -na.0 * nb.1 + na.1 * nb.0;
    if det.abs() > 1e-6 {
        let sa = (-bx * nb.1 + by * nb.0) / det;
        let sb = (na.0 * by - na.1 * bx) / det;
        if sa > 0.0 && sb > 0.0 && (sa - sb).abs() < 0.25 * sa.max(sb) {
            let r = (sa + sb) / 2.0;
            let o = (na.0 * sa, na.1 * sa);
            let ta = (-o.1).atan2(-o.0);
            let tb = (by - o.1).atan2(bx - o.0);
            let mut sweep = tb - ta;
            while sweep > std::f64::consts::PI {
                sweep -= std::f64::consts::TAU;
            }
            while sweep < -std::f64::consts::PI {
                sweep += std::f64::consts::TAU;
            }
            let inner = ((r * sweep.abs() / 2.0) as usize).clamp(1, 3);
            let parts = inner + 1;
            return (1..parts)
                .map(|k| {
                    let t = ta + sweep * k as f64 / parts as f64;
                    offset(a, o.0 + r * t.cos(), o.1 + r * t.sin())
                })
                .collect();
        }
    }
    let c = (da.0 * s, da.1 * s);
    let parts = inner + 1;
    (1..parts)
        .map(|k| {
            let t = k as f64 / parts as f64;
            let x = 2.0 * (1.0 - t) * t * c.0 + t * t * bx;
            let y = 2.0 * (1.0 - t) * t * c.1 + t * t * by;
            offset(a, x, y)
        })
        .collect()
}
