use super::*;

pub(super) fn draw_junction(net: &Network, meshes: &mut Meshes, at: usize) {
    let j = &net.shapes[at];
    let Some((level, fade)) = net.drawn(j).filter(|_| net.mine(j.node)) else { return };
    asphalt(net, meshes, j, level, fade);
    kerbs(net, meshes, at, level, fade);
    across_lanes(net, meshes, j, level, fade);
}

pub(super) fn draw_hole(net: &Network, meshes: &mut Meshes, at: usize) {
    let h = &net.holes[at];
    if !net.mine(h.node) {
        return;
    }
    let level = h.arms.iter().map(|a| net.roads[a.r].level).max().unwrap_or(0);
    let fade = h.arms.iter().filter_map(|a| net.roads[a.r].lanes.map(|l| l.2)).fold(0.0f32, f32::max);
    if fade <= 0.0 {
        return;
    }
    let pts: Vec<[f32; 2]> = h.outline.iter().map(|&p| f32p(p)).collect();
    let ground = if meshes.paths { on_asphalt(net.input.look.bike, 0.85) } else { lanes_ui::ASPHALT };
    meshes.at(level, INNER).triangles(&pts, &plane::triangulate(&[&h.outline]), rgba(ground, fade));
}

fn asphalt(net: &Network, meshes: &mut Meshes, j: &Junction, level: i32, fade: f32) {
    let (arms, shape) = (&j.arms, &j.shape);
    let pts: Vec<[f32; 2]> = shape.outline.iter().map(|&p| f32p(p)).collect();
    let tris = plane::triangulate(&[&shape.outline]);
    let ground = if meshes.paths { on_asphalt(net.input.look.bike, 0.85) } else { lanes_ui::ASPHALT };
    meshes.at(level, INNER).triangles(&pts, &tris, rgba(ground, fade));
    for patch in &shape.patches {
        let pts: Vec<[f32; 2]> = patch.iter().map(|&p| f32p(p)).collect();
        meshes.at(level, INNER).triangles(&pts, &plane::triangulate(&[patch]), rgba(ground, fade));
    }
    for (j, &a) in arms.iter().enumerate() {
        let c = shape.cuts[j];
        if !c.is_finite() || c < 0.0 {
            continue;
        }
        let line = net.arm_line(a);
        let am = net.arm(a);
        let end = |s: f64| {
            let (p, d) = junction::along(line, s);
            [f32p(add(p, mul(right_of(d), -am.left))), f32p(add(p, mul(right_of(d), am.right)))]
        };
        let ([l0, r0], [l1, r1]) = (end(c), end(c + 0.06));
        meshes.at(level, ASPHALT).fan(&[l0, r0, r1, l1], rgba(lanes_ui::ASPHALT, fade));
    }
}

fn kerbs(net: &Network, meshes: &mut Meshes, at: usize, level: i32, fade: f32) {
    let j = &net.shapes[at];
    let rims: Vec<Vec<P>> = j.shape.rims.iter().flat_map(|r| net.kerb_shown(r, Some(at))).collect();
    let untagged_rays: Vec<(P, P, f64)> = net.at[&j.node]
        .iter()
        .copied()
        .filter(|a| net.roads[a.r].lanes.is_none())
        .filter_map(|ua| {
            let ur = &net.roads[ua.r];
            let p0 = ur.pts[ua.k];
            Some((p0, heading(&ur.pts, ua.k, ua.dir)?, net.untagged_half_width(ur.way)))
        })
        .collect();
    let rim_white = rgba(Color32::from_gray(235), fade);
    let rim_dashed = rgba(Color32::from_gray(235), fade * 0.85);
    for rim in rims.iter().filter(|r| r.len() >= 2) {
        if untagged_rays.is_empty() {
            kerb(meshes.at(level, RIM), rim, rim_white);
        } else {
            let s_rim = plane::cumulative(rim);
            let total_rim = s_rim.last().copied().unwrap_or(0.0);
            let mut open_gaps: Vec<(f64, f64)> = Vec::new();
            for &(p0, du, hw) in &untagged_rays {
                let right_u = right_of(du);
                let mut lo = f64::INFINITY;
                let mut hi = f64::NEG_INFINITY;
                let steps = (total_rim / 0.25).ceil().max(1.0) as usize;
                for si in 0..=steps {
                    let sd = total_rim * si as f64 / steps as f64;
                    let p = plane::at_distance(rim, &s_rim, sd).0;
                    let v = sub(p, p0);
                    if dot(v, du) > -1.0 && dot(v, right_u).abs() <= hw {
                        lo = lo.min(sd);
                        hi = hi.max(sd);
                    }
                }
                if hi > lo + 0.2 {
                    open_gaps.push((lo, hi));
                }
            }
            let rim_piece = Piece::plain(rim.clone(), s_rim);
            for q in rim_piece.without(&open_gaps) {
                kerb(meshes.at(level, RIM), &q.pts, rim_white);
            }
            for &(o0, o1) in &open_gaps {
                for q in rim_piece.without(&[(f64::MIN, o0), (o1, f64::MAX)]) {
                    line(meshes.at(level, RIM), &q, EDGE_M * 0.5, 0.0, EDGE_M * 1.4, rim_dashed, [0.55, 0.45]);
                }
            }
        }
    }
}

fn across_lanes(net: &Network, meshes: &mut Meshes, j: &Junction, level: i32, fade: f32) {
    let (n, arms) = (j.node, &j.arms);
    let mut paired: FxHashSet<ArmRef> = FxHashSet::default();
    let thr = &net.through_at[&n];
    let pair: Vec<ArmRef> = arms.iter().copied().filter(|a| net.roads[a.r].nodes[a.k] == n && thr.contains(&net.roads[a.r].way)).collect();
    if let [a, b] = pair[..] {
        go_on(net, meshes, a, b, level, fade);
        lane_lines(net, meshes, j, a, b, level, fade);
        paired.insert(a);
        paired.insert(b);
    }
    let dir_of = |a: ArmRef| {
        let l = net.arm_line(a);
        junction::along(l, junction::length(l).min(5.0)).1
    };
    let side: Vec<ArmRef> = arms.iter().copied().filter(|a| net.roads[a.r].nodes[a.k] == n && !pair.contains(a) && !net.kinds(a.r).is_empty()).collect();
    for &a in &side {
        if paired.contains(&a) {
            continue;
        }
        let best = side.iter().copied().filter(|b| *b != a && !paired.contains(b)).map(|b| (b, dot(dir_of(a), dir_of(b)))).filter(|x| x.1 < -0.7).min_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((b, _)) = best {
            go_on(net, meshes, a, b, level, fade);
            paired.insert(a);
            paired.insert(b);
        }
    }
}

fn go_on(net: &Network, meshes: &mut Meshes, a: ArmRef, b: ArmRef, level: i32, fade: f32) {
    let colour = |kind: u8| if kind == 0 { rgba(on_asphalt(net.input.look.bus, 0.75), fade) } else { rgba(on_asphalt(net.input.look.bike, 0.85), fade) };
    let (ca, cb) = (net.cuts[&a], net.cuts[&b]);
    let same = a.dir == -b.dir;
    let (sa, sb) = (net.roads[a.r].shift, net.roads[b.r].shift);
    for kind in [0u8, 1] {
        let xa: Vec<(f64, f64, i8)> = net.kinds(a.r).into_iter().filter(|x| x.2 == kind).map(|x| (x.0, x.1, x.3)).collect();
        let xb: Vec<((f64, f64), i8, (f64, f64))> = net.kinds(b.r)
            .into_iter()
            .filter(|x| x.2 == kind)
            .map(|x| if same { ((x.0 + sb, x.1 + sb), x.3, (x.0, x.1)) } else { ((-x.1 - sb, -x.0 - sb), -x.3, (x.0, x.1)) })
            .collect();
        let pairs = pair_across(&xa, &xb, sa);
        let pass = if kind == 0 { BUS_ACROSS } else { COLOUR };
        let way_dir = |arm: ArmRef| {
            let pts = &net.roads[arm.r].pts;
            heading(pts, arm.k, arm.dir).map_or([1.0, 0.0], |d| mul(d, arm.dir as f64))
        };
        let node = net.roads[a.r].pts[a.k];
        let (da, db) = (way_dir(a), way_dir(b));
        let world = |d: P, x: f64, shift: f64| add(node, mul(right_of(d), x + shift));
        let local = |d: P, p: P, shift: f64| dot(sub(p, node), right_of(d)) - shift;
        for ((xa0, xa1), (xb0, xb1)) in pairs {
            let (b0, b1) = if same { (xb0, xb1) } else { (xb1, xb0) };
            let m0 = mul(add(world(da, xa0, sa), world(db, b0, sb)), 0.5);
            let m1 = mul(add(world(da, xa1, sa), world(db, b1, sb)), 0.5);
            let mid_a = (local(da, m0, sa), local(da, m1, sa));
            let mid_b = if same { (local(db, m0, sb), local(db, m1, sb)) } else { (local(db, m1, sb), local(db, m0, sb)) };
            let (a0, a1) = (world(da, mid_a.0, sa), world(da, mid_a.1, sa));
            let (b0, b1) = if same { (world(db, mid_b.0, sb), world(db, mid_b.1, sb)) } else { (world(db, mid_b.1, sb), world(db, mid_b.0, sb)) };
            meshes.at(level, pass).fan(&[f32p(a0), f32p(a1), f32p(b1), f32p(b0)], colour(kind));
            for (arm, c, (x0, x1), (n0, n1)) in [(a, ca, (xa0, xa1), mid_a), (b, cb, (xb0, xb1), mid_b)] {
                let road = &net.roads[arm.r];
                let s = road.s[arm.k];
                let (lo, hi) = if arm.dir > 0 { (s - 0.3, s + c) } else { (s - c, s + 0.3) };
                let whole = Piece::plain(road.pts.clone(), road.s.clone());
                for q in whole.without(&[(f64::MIN, lo), (hi, f64::MAX)]) {
                    let t: Vec<f64> = q.s.iter().map(|&v| ((v - s).abs() / c.max(1e-6)).clamp(0.0, 1.0)).collect();
                    let edge = |near: f64, far: f64| -> Vec<[f32; 2]> {
                        let (a, b) = (q.line(near, road.shift), q.line(far, road.shift));
                        a.iter().zip(&b).zip(&t).map(|((p, r), &t)| f32p(add(mul(*p, 1.0 - t), mul(*r, t)))).collect()
                    };
                    let (e0, e1) = (edge(n0, x0), edge(n1, x1));
                    let along: Vec<f32> = vec![0.0; e0.len()];
                    meshes.at(level, pass).strip(&e0, &e1, &along, colour(kind), [0.0; 2], false);
                }
            }
        }
    }
}

fn lane_lines(net: &Network, meshes: &mut Meshes, j: &Junction, a: ArmRef, b: ArmRef, level: i32, fade: f32) {
    let (arms, dash) = (&j.arms, dash_of(meshes.paths));
    let (ca, cb) = (net.cuts[&a], net.cuts[&b]);
    let same = a.dir == -b.dir;
    let ring = |r: usize| mapache_mod_lanes::is_ring(net.ds, net.roads[r].way);
    let all_oneway = arms.iter().all(|x| net.roads[x.r].lanes.is_some_and(|l| l.0.oneway != 0));
    if let (true, Some((sa, ea)), Some((sb, eb))) = ((ring(a.r) && ring(b.r)) || (arms.len() == 3 && all_oneway), &net.layouts[a.r], &net.layouts[b.r]) {
        let la = net.arm_line(a);
        let lb = net.arm_line(b);
        let ua = mul(junction::along(la, ca).1, -1.0);
        let ub = mul(junction::along(lb, cb).1, -1.0);
        let divs = |strips: &[Strip], edges: &[f64]| -> Vec<f64> {
            (1..strips.len())
                .filter(|&i| matches!((&strips[i - 1], &strips[i]), (Strip::Lane(d0, _), Strip::Lane(d1, _)) if d0 == d1))
                .map(|i| edges[i])
                .collect()
        };
        let da = divs(sa, ea);
        let db_raw = divs(sb, eb);
        let db: Vec<f64> = if same { db_raw } else { db_raw.into_iter().rev().collect() };
        if da.len() == db.len() {
            for (&xa, &xb) in da.iter().zip(&db) {
                let (pa, pb) = (net.end_at(a, ca, xa), net.end_at(b, cb, xb));
                across(meshes.at(level, MARK), pa, ua, pb, ub, LINE_M, rgba(Color32::from_gray(235), fade), dash);
            }
        } else {
            let pa_pts: Vec<P> = da.iter().map(|&xa| net.end_at(a, ca, xa)).collect();
            let pb_pts: Vec<P> = db.iter().map(|&xb| net.end_at(b, cb, xb)).collect();
            let mut cands: Vec<(f64, usize, usize)> = Vec::new();
            for (i, &pa) in pa_pts.iter().enumerate() {
                for (j, &pb) in pb_pts.iter().enumerate() {
                    let chord = sub(pb, pa);
                    if dot(ua, chord) <= 0.0 {
                        continue;
                    }
                    let err = 0.5 * (dot(right_of(ua), chord).abs() + dot(right_of(ub), chord).abs());
                    if err <= 2.2 {
                        cands.push((err, i, j));
                    }
                }
            }
            cands.sort_by(|p, q| p.0.total_cmp(&q.0));
            let mut chosen: Vec<(usize, usize)> = Vec::new();
            for (_, i, j) in cands {
                let conflict = chosen.iter().any(|&(pi, pj)| pi == i || pj == j || (i < pi) != (j < pj));
                if !conflict {
                    chosen.push((i, j));
                }
            }
            for (i, j) in chosen {
                across(meshes.at(level, MARK), pa_pts[i], ua, pb_pts[j], ub, LINE_M, rgba(Color32::from_gray(235), fade), dash);
            }
        }
    }
}

pub(super) fn draw_connections(net: &Network, meshes: &mut Meshes) {
    for (n, c) in &net.connections {
        let lane_arm = |at_node: NodeIdx, way: WayIdx, incoming: bool| {
            net.at[&at_node].iter().copied().find(|a| net.roads[a.r].way == way && net.cuts.contains_key(a) && net.layouts[a.r].as_ref().is_some_and(|l| !lanes_at(l, *a, incoming).is_empty() || both_ways_middle(l).is_some()))
        };
        let (Some(a), Some(b)) = (lane_arm(*n, c.from, true), lane_arm(c.end, c.to, false)) else { continue };
        let (Some(la), Some(lb)) = (&net.layouts[a.r], &net.layouts[b.r]) else { continue };
        let level = net.roads[a.r].level.max(net.roads[b.r].level);
        let fade = [a, b].iter().filter_map(|x| net.roads[x.r].lanes.map(|l| l.2)).fold(0.0f32, f32::max);
        if fade <= 0.0 {
            continue;
        }
        let conn_col = rgba(Color32::from_rgb(0x4a, 0x90, 0xd9), fade * 0.85);
        let (ca, cb) = (net.cuts[&a], net.cuts[&b]);
        let ua = mul(junction::along(net.arm_line(a), ca).1, -1.0);
        let ub = mul(junction::along(net.arm_line(b), cb).1, -1.0);
        for (xa, xb, which) in connected(&c.value, (la, a), (lb, b)) {
            let (w, dash) = match which {
                Across::Connection => (0.07, [0.7, 0.55]),
                Across::ByChanging => (0.055, [0.28, 0.5]),
            };
            across(meshes.at(level, MARK), net.end_at(a, ca, xa), ua, net.end_at(b, cb, xb), ub, w, conn_col, dash);
        }
    }
}

pub(super) fn draw_tapers(net: &Network, meshes: &mut Meshes, r: usize, fade: f32) {
    for (t, from) in net.tapers.iter().filter(|(a, _)| a.r == r).map(|x| x.1) {
        let level = net.roads[from.r].level;
        let pts: Vec<[f32; 2]> = t.patch.iter().map(|&p| f32p(p)).collect();
        meshes.at(level, INNER).triangles(&pts, &plane::triangulate(&[&t.patch]), rgba(lanes_ui::ASPHALT, fade));
        for q in net.kerb_shown(&t.rim, None) {
            kerb(meshes.at(level, RIM), &q, rgba(Color32::from_gray(235), fade));
        }
    }
}

pub(super) type LaneAt = (&'static str, usize, f64, f64);

pub(super) fn lanes_at(layout: &(Vec<Strip>, Vec<f64>), a: ArmRef, incoming: bool) -> Vec<LaneAt> {
    let d = if (a.dir < 0) == incoming { "forward" } else { "backward" };
    let (strips, edges) = layout;
    let mut v: Vec<LaneAt> = strips
        .iter()
        .enumerate()
        .filter_map(|(k, s)| match *s {
            Strip::Lane(dd, i) if dd == d => Some(if d == "forward" { (d, i, edges[k], edges[k + 1]) } else { (d, i, edges[k + 1], edges[k]) }),
            _ => None,
        })
        .collect();
    v.sort_by_key(|x| x.1);
    v
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Across {
    Connection,
    ByChanging,
}

pub(super) fn connected(value: &str, (la, a): (&(Vec<Strip>, Vec<f64>), ArmRef), (lb, b): (&(Vec<Strip>, Vec<f64>), ArmRef)) -> Vec<(f64, f64, Across)> {
    use mapache_mod_lanes::connectivity::{self, LaneId};
    let place = |layout: &(Vec<Strip>, Vec<f64>), lanes: &[LaneAt], id: LaneId| match id {
        LaneId::N(k) => lanes.get(k as usize - 1).map(|x| (x.2 + x.3) / 2.0),
        LaneId::Bw => both_ways_middle(layout),
    };
    let (ins, outs) = (lanes_at(la, a, true), lanes_at(lb, b, false));
    let mut lines = Vec::new();
    for (f, tos) in connectivity::parse(value).unwrap_or_default() {
        let Some(xf) = place(la, &ins, f) else { continue };
        for (t, maybe) in tos {
            if let Some(xt) = place(lb, &outs, t) {
                lines.push((xf, xt, if maybe { Across::ByChanging } else { Across::Connection }));
            }
        }
    }
    lines
}

pub(super) fn both_ways_middle((strips, edges): &(Vec<Strip>, Vec<f64>)) -> Option<f64> {
    strips.iter().position(|s| matches!(s, Strip::Lane("both_ways", _))).map(|k| (edges[k] + edges[k + 1]) / 2.0)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn across(m: &mut LaneMesh, pa: P, ua: P, pb: P, ub: P, width: f64, color: [u8; 4], dash: [f32; 2]) {
    let w = sub(pb, pa);
    let den = ua[0] * ub[1] - ua[1] * ub[0];
    let t = if den.abs() > 1e-6 { (w[0] * ub[1] - w[1] * ub[0]) / den } else { -1.0 };
    let ctrl = if t > 0.0 && t < norm(w) { add(pa, mul(ua, t)) } else { mul(add(pa, pb), 0.5) };
    let pts: Vec<P> = (0..=16).map(|k| plane::bezier2(pa, ctrl, pb, k as f64 / 16.0)).collect();
    let curve = Piece::plain(pts.clone(), plane::cumulative(&pts));
    line(m, &curve, 0.0, 0.0, width, color, dash);
}

pub(super) fn pair_across(xa: &[(f64, f64, i8)], xb: &[((f64, f64), i8, (f64, f64))], sa: f64) -> Vec<((f64, f64), (f64, f64))> {
    let mut out = Vec::new();
    let close = |p: (f64, f64), q: (f64, f64)| -> bool {
        let overlap = q.1.min(p.1 + sa) - q.0.max(p.0 + sa);
        let mid_diff = (((p.0 + p.1) * 0.5 + sa) - ((q.0 + q.1) * 0.5)).abs();
        overlap > 0.0 || mid_diff <= 2.2
    };
    for dir in [-1i8, 1] {
        let mut a: Vec<(f64, f64)> = xa.iter().filter(|x| x.2 == dir).map(|x| (x.0, x.1)).collect();
        let mut b: Vec<((f64, f64), (f64, f64))> = xb.iter().filter(|x| x.1 == dir).map(|x| (x.0, x.2)).collect();
        a.sort_by(|p, q| p.0.total_cmp(&q.0));
        b.sort_by(|p, q| p.0 .0.total_cmp(&q.0 .0));
        if a.len() == b.len() && a.iter().zip(&b).all(|(&p, q)| close(p, q.0)) {
            out.extend(a.iter().zip(&b).map(|(p, q)| (*p, q.1)));
        } else {
            out.extend(a.iter().flat_map(|&(a0, a1)| {
                b.iter()
                    .filter(move |q| q.0 .1.min(a1 + sa) - q.0 .0.max(a0 + sa) > 0.5 * (a1 - a0))
                    .map(move |q| ((a0, a1), q.1))
            }));
        }
    }
    out
}
