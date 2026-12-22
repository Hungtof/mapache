pub type P = [f64; 2];

#[derive(Clone, Debug, PartialEq)]
pub struct Arm {
    pub line: Vec<P>,
    pub left: f64,
    pub right: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub order: Vec<usize>,
    pub cuts: Vec<f64>,
    pub outline: Vec<P>,
    pub rims: Vec<Vec<P>>,
    pub patches: Vec<Vec<P>>,
}

use mapache_core::plane::{add, cross, dot, left_of, len, mul, sub};

pub use mapache_core::plane::length;

pub fn along(line: &[P], s: f64) -> (P, P) {
    mapache_core::plane::at_distance(line, &mapache_core::plane::cumulative(line), s)
}

pub fn project(line: &[P], p: P) -> f64 {
    mapache_core::plane::nearest_on_line(line, p).map_or(0.0, |o| o.along)
}

pub fn offset(line: &[P], d: f64) -> Vec<P> {
    mapache_core::plane::offset(line, d, false, 4.0)
}

fn first_cross(a: &[P], b: &[P]) -> Option<(f64, f64, P)> {
    let mut best: Option<(f64, f64, P)> = None;
    let mut sa = 0.0;
    for wa in a.windows(2) {
        let va = sub(wa[1], wa[0]);
        let la = len(va);
        let mut sb = 0.0;
        for wb in b.windows(2) {
            let lb = len(sub(wb[1], wb[0]));
            if let Some((t, u)) = mapache_core::plane::line_crossing(wa[0], wa[1], wb[0], wb[1])
                && (-1e-9..=1.0 + 1e-9).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&u)
            {
                let at = sa + t * la;
                if best.is_none_or(|x| at < x.0) {
                    best = Some((at, sb + u * lb, add(wa[0], mul(va, t))));
                }
            }
            sb += lb;
        }
        sa += la;
    }
    best
}

fn self_crossing(pts: &[P]) -> bool {
    let n = pts.len();
    for i in 0..n {
        let (a0, a1) = (pts[i], pts[(i + 1) % n]);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if mapache_core::plane::segments_cross(a0, a1, pts[j], pts[(j + 1) % n]) {
                return true;
            }
        }
    }
    false
}

fn loops(pts: Vec<P>) -> Vec<Vec<P>> {
    let mut out: Vec<(f64, Vec<P>)> = Vec::new();
    let mut todo = vec![pts];
    while let Some(ring) = todo.pop() {
        let n = ring.len();
        let touching = (0..n).flat_map(|i| (0..n).map(move |j| (i, j))).find(|&(i, j)| i != j && i != (j + 1) % n && mapache_core::plane::segment_distance(ring[i], ring[j], ring[(j + 1) % n]) < 1e-6);
        if let Some((i, j)) = touching {
            let (one, other) = if i < j { (ring[i..=j].to_vec(), [&ring[..=i], &ring[j + 1..]].concat()) } else { (ring[j + 1..=i].to_vec(), [&ring[..=j], &ring[i..]].concat()) };
            todo.extend([one, other]);
            continue;
        }
        let crossing = (0..n).flat_map(|i| (i + 2..n).map(move |j| (i, j))).find_map(|(i, j)| {
            let (a, b, c, d) = (ring[i], ring[i + 1], ring[j], ring[(j + 1) % n]);
            if (i == 0 && j == n - 1) || !mapache_core::plane::segments_cross(a, b, c, d) {
                return None;
            }
            mapache_core::plane::line_crossing(a, b, c, d).map(|(t, _)| (i, j, add(a, mul(sub(b, a), t))))
        });
        match crossing {
            Some((i, j, at)) => {
                let mut one = vec![at];
                one.extend_from_slice(&ring[i + 1..=j]);
                let mut other = ring[..=i].to_vec();
                other.push(at);
                other.extend_from_slice(&ring[j + 1..]);
                todo.extend([one, other]);
            }
            None => out.push((mapache_core::plane::signed_area(&ring), ring)),
        }
    }
    out.retain(|l| l.0 > 0.01);
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|l| l.1).collect()
}

fn on_a_road(arms: &[Arm], cuts: &[f64], p: P) -> bool {
    arms.iter().zip(cuts).any(|(a, &c)| {
        let s = project(&a.line, p);
        if s <= c + 0.1 || s >= length(&a.line) {
            return false;
        }
        let (q, d) = along(&a.line, s);
        let x = cross(d, sub(p, q));
        x < a.left - 0.3 && x > -a.right + 0.3
    })
}

fn asphalt_to(a: &Arm, cut: f64) -> Vec<P> {
    let mut line = Vec::new();
    let mut s = 0.0;
    for (i, &p) in a.line.iter().enumerate() {
        s += if i > 0 { len(sub(p, a.line[i - 1])) } else { 0.0 };
        if s >= cut {
            break;
        }
        line.push(p);
    }
    line.push(along(&a.line, cut).0);
    if cut < 0.05 {
        return Vec::new();
    }
    let mut ring = offset(&line, -a.right);
    ring.extend(offset(&line, a.left).into_iter().rev());
    ring
}

fn off_asphalt(rim: &[P], arms: &[Arm], outline: &[P]) -> Vec<Vec<P>> {
    let whole = vec![0.0; arms.len()];
    let over = |p: P| {
        let edge = |i: usize| mapache_core::plane::segment_distance(p, outline[i], outline[(i + 1) % outline.len()]);
        on_a_road(arms, &whole, p) || (mapache_core::plane::ring_contains(outline, p) && (0..outline.len()).all(|i| edge(i) > 0.05))
    };
    let mut out: Vec<Vec<P>> = vec![Vec::new()];
    for (k, w) in rim.windows(2).enumerate() {
        let n = (len(sub(w[1], w[0])) / 0.25).ceil().max(1.0) as usize;
        for i in usize::from(k > 0)..=n {
            let p = mapache_core::plane::along(w[0], w[1], i as f64 / n as f64);
            let run = out.last_mut().unwrap();
            if !over(p) {
                run.push(p);
            } else if !run.is_empty() {
                out.push(Vec::new());
            }
        }
    }
    out.retain(|r| r.len() >= 2);
    out
}

struct Corner {
    at: P,
    a: (P, f64),
    b: (P, f64),
}

fn cubic_bezier(p0: P, p1: P, p2: P, p3: P, t: f64) -> P {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let a = uu * u;
    let b = 3.0 * uu * t;
    let c = 3.0 * u * tt;
    let d = tt * t;
    [
        a * p0[0] + b * p1[0] + c * p2[0] + d * p3[0],
        a * p0[1] + b * p1[1] + c * p2[1] + d * p3[1],
    ]
}

fn parallel_flare(a: &Arm, b: &Arm, max_cut: f64, la: f64, lb: f64) -> Option<(f64, f64)> {
    if len(sub(a.line[0], b.line[0])) > 0.5 || la < 1.5 || lb < 1.5 {
        return None;
    }
    let da0 = along(&a.line, 0.5_f64.min(la)).1;
    let db0 = along(&b.line, 0.5_f64.min(lb)).1;
    let init_rate = cross(da0, db0);
    if dot(da0, db0) <= 0.3 || init_rate <= 0.03 {
        return None;
    }
    let need = a.left + b.right;
    let limit = max_cut.min(la).min(lb);
    if limit < 1.5 {
        return None;
    }
    let step = 0.5;
    let mut prev_sep = 0.0;
    let mut s = step;
    while s <= limit + 1e-6 {
        let sc = s.min(limit);
        let (pa, ua) = along(&a.line, sc);
        let (pb, ub) = along(&b.line, sc);
        let sep = len(sub(pb, pa));
        let rate = (sep - prev_sep) / step;
        if sc >= 2.0 && sep >= 0.45 * need && dot(ua, ub) > 0.985 && rate < 0.06 && rate < 0.35 * init_rate {
            let sa = project(&a.line, pb).max(sc).min(max_cut).min(la);
            let sb = project(&b.line, pa).max(sc).min(max_cut).min(lb);
            return Some((sa, sb));
        }
        prev_sep = sep;
        s += step;
    }
    None
}

pub fn shape_with_radius(arms: &[Arm], kerb_radius: f64) -> Shape {
    let n = arms.len();
    let mut out = Shape { order: (0..n).collect(), cuts: vec![0.0; n], ..Default::default() };
    if n < 3 {
        return out;
    }
    let lens: Vec<f64> = arms.iter().map(|a| length(&a.line)).collect();
    let reach = lens.iter().copied().fold(f64::MAX, f64::min).clamp(0.5, 15.0);
    let mid = mul(arms.iter().fold([0.0, 0.0], |s, a| add(s, a.line[0])), 1.0 / n as f64);
    let angle = |i: usize| {
        let (p, _) = along(&arms[i].line, reach);
        let v = sub(p, mid);
        v[1].atan2(v[0])
    };
    out.order.sort_by(|&i, &j| angle(i).total_cmp(&angle(j)));
    let widest = arms.iter().map(|a| a.left + a.right).fold(0.0, f64::max);
    let max_cut = (3.5 * widest + 8.0).min(45.0);
    let edges: Vec<(Vec<P>, Vec<P>)> = arms.iter().map(|a| (offset(&a.line, a.left), offset(&a.line, -a.right))).collect();
    let m = n;
    let arm_at = |k: usize| out.order[k];
    let corners: Vec<Option<Corner>> = (0..m)
        .map(|k| {
            let (a, b) = (arm_at(k), arm_at((k + 1) % m));
            let (sa, sb, at) = first_cross(&edges[a].0, &edges[b].1)?;
            if sa > max_cut || sb > max_cut {
                return None;
            }
            let (_, ua) = along(&edges[a].0, sa);
            let (_, ub) = along(&edges[b].1, sb);
            let phi = dot(ua, ub).clamp(-1.0, 1.0).acos();
            let t = (kerb_radius / (phi / 2.0).tan().max(1e-6)).min(2.0 * kerb_radius);
            Some(Corner { at, a: (along(&edges[a].0, sa + t).0, sa + t), b: (along(&edges[b].1, sb + t).0, sb + t) })
        })
        .collect();
    let flares: Vec<Option<(f64, f64)>> = (0..m)
        .map(|k| {
            if corners[k].is_some() {
                return None;
            }
            let (a, b) = (arm_at(k), arm_at((k + 1) % m));
            parallel_flare(&arms[a], &arms[b], max_cut, lens[a], lens[b])
        })
        .collect();
    for k in 0..m {
        let mut c: f64 = 0.0;
        let i = arm_at(k);
        if let Some(x) = &corners[k] {
            c = c.max(project(&arms[i].line, x.a.0));
        } else if let Some((sa, _)) = flares[k] {
            c = c.max(sa);
        }
        let prev = (k + m - 1) % m;
        if let Some(x) = &corners[prev] {
            c = c.max(project(&arms[i].line, x.b.0));
        } else if let Some((_, sb)) = flares[prev] {
            c = c.max(sb);
        }
        out.cuts[i] = c.min(max_cut).min(lens[i]);
    }
    let square = out.cuts.clone();
    let end_corner = |i: usize, side: f64| {
        let (p, d) = along(&arms[i].line, square[i]);
        (add(p, mul(left_of(d), side)), d)
    };
    for k in (0..m).filter(|&k| corners[k].is_none() && flares[k].is_none()) {
        let (a, b) = (arm_at(k), arm_at((k + 1) % m));
        let ((la, da), (rb, db)) = (end_corner(a, arms[a].left), end_corner(b, -arms[b].right));
        if dot(da, db) < 0.0 {
            for (i, other) in [(a, rb), (b, la)] {
                out.cuts[i] = out.cuts[i].max(project(&arms[i].line, other)).min(max_cut).min(lens[i]);
            }
        }
    }
    if out.cuts.iter().all(|&c| c < 0.05) {
        return out;
    }
    let ends = |i: usize| {
        let (p, d) = along(&arms[i].line, out.cuts[i]);
        (add(p, mul(left_of(d), -arms[i].right)), add(p, mul(left_of(d), arms[i].left)))
    };
    let dir_at_cut = |i: usize| along(&arms[i].line, out.cuts[i]).1;
    let mut merged_flare = vec![false; m];
    for (k, c) in corners.iter().enumerate() {
        let (a, b) = (arm_at(k), arm_at((k + 1) % m));
        let (ra, la) = ends(a);
        let (rb, lb) = ends(b);
        let rim = match c {
            None if flares[k].is_some() => {
                let va = sub(la, ra);
                let vb = sub(lb, rb);
                if dot(sub(rb, la), va) < 0.0 && dot(sub(rb, la), vb) < 0.0 {
                    merged_flare[k] = true;
                }
                vec![]
            }
            None if on_a_road(arms, &out.cuts, mul(add(la, rb), 0.5)) => vec![],
            None => {
                let chord = sub(rb, la);
                let dist = len(chord);
                let ta = mul(dir_at_cut(a), -1.0);
                let tb = mul(dir_at_cut(b), -1.0);
                let den = cross(ta, tb);
                let ray_corner = if den.abs() > 0.05 && dist > 0.2 {
                    let t_a = cross(chord, tb) / den;
                    let t_b = cross(chord, ta) / den;
                    (t_a > 0.05 && t_b > 0.05 && t_a <= dist * 1.5 && t_b <= dist * 1.5)
                        .then(|| (add(la, mul(ta, t_a)), t_a, t_b))
                } else {
                    None
                };
                if let Some((at, t_a, t_b)) = ray_corner {
                    let phi = dot(ta, tb).clamp(-1.0, 1.0).acos();
                    let tf = (kerb_radius / (phi / 2.0).tan().max(1e-6)).min(2.0 * kerb_radius).min(t_a).min(t_b);
                    let pa = sub(at, mul(ta, tf));
                    let pb = sub(at, mul(tb, tf));
                    let mut rim = vec![la];
                    if t_a > tf + 0.01 {
                        rim.push(pa);
                    }
                    for i in 1..8 {
                        let t = i as f64 / 8.0;
                        rim.push(mapache_core::plane::bezier2(pa, at, pb, t));
                    }
                    if t_b > tf + 0.01 {
                        rim.push(pb);
                    }
                    rim.push(rb);
                    rim
                } else {
                    let u = if dist > 1e-6 { mul(chord, 1.0 / dist) } else { [1.0, 0.0] };
                    let collinear = cross(ta, u).abs() < 1e-2 && cross(tb, mul(u, -1.0)).abs() < 1e-2;
                    if !collinear && dist > 0.5 && dot(ta, chord) > 0.0 && dot(tb, mul(chord, -1.0)) > 0.0 {
                        let h = (dist * 0.35).min(8.0);
                        let c1 = add(la, mul(ta, h));
                        let c2 = add(rb, mul(tb, h));
                        (0..=8).map(|i| cubic_bezier(la, c1, c2, rb, i as f64 / 8.0)).collect()
                    } else {
                        vec![la, rb]
                    }
                }
            }
            Some(c) => {
                let mut rim = vec![la];
                if out.cuts[a] > project(&arms[a].line, c.a.0) + 0.01 {
                    rim.push(c.a.0);
                }
                for i in 1..8 {
                    let t = i as f64 / 8.0;
                    let p = mapache_core::plane::bezier2(c.a.0, c.at, c.b.0, t);
                    rim.push(p);
                }
                if out.cuts[b] > project(&arms[b].line, c.b.0) + 0.01 {
                    rim.push(c.b.0);
                }
                rim.push(rb);
                rim
            }
        };
        out.rims.push(rim);
    }
    let mut outline: Vec<P> = Vec::new();
    for (k, rim) in out.rims.iter().enumerate() {
        let prev = (k + m - 1) % m;
        if !merged_flare[prev] {
            outline.push(ends(arm_at(k)).0);
        }
        if merged_flare[k] {
            let la = ends(arm_at(k)).1;
            let rb = ends(arm_at((k + 1) % m)).0;
            outline.push(mul(add(la, rb), 0.5));
        } else {
            outline.push(ends(arm_at(k)).1);
            if rim.len() > 2 {
                outline.extend_from_slice(&rim[1..rim.len() - 1]);
            }
        }
    }
    outline.dedup_by(|a, b| len(sub(*a, *b)) < 1e-6);
    if outline.len() >= 3 && self_crossing(&outline) {
        let mut whole = loops(outline).into_iter();
        outline = whole.next().unwrap_or_default();
        out.patches = whole.chain(arms.iter().zip(&out.cuts).flat_map(|(a, &c)| loops(asphalt_to(a, c)))).collect();
        out.rims = out.rims.iter().flat_map(|r| off_asphalt(r, arms, &outline)).collect();
    }
    out.outline = outline;
    out
}

pub const MINOR_WIDTH: f64 = 0.45;
pub const MINOR_ANGLE: f64 = 0.7;

#[derive(Clone, Debug, PartialEq)]
pub struct Taper {
    pub from: usize,
    pub cut: f64,
    pub patch: Vec<P>,
    pub rim: Vec<P>,
}

pub fn tapers(arms: &[Arm], kerb_radius: f64, inset: f64) -> Vec<Option<Taper>> {
    let width = |a: &Arm| a.left + a.right;
    let dir = |a: &Arm| unit_or_x(sub(along(&a.line, length(&a.line).min(8.0)).0, a.line[0]));
    let found: Vec<Option<Taper>> = (0..arms.len())
        .map(|m| {
            let (am, dm) = (&arms[m], dir(&arms[m]));
            let from = (0..arms.len())
                .filter(|&h| h != m && len(sub(arms[h].line[0], am.line[0])) < 0.5 && width(am) <= MINOR_WIDTH * width(&arms[h]))
                .map(|h| (h, dot(dm, dir(&arms[h])).clamp(-1.0, 1.0).acos()))
                .filter(|x| x.1 <= MINOR_ANGLE)
                .min_by(|x, y| x.1.total_cmp(&y.1))?
                .0;
            taper(&arms[from], am, from, inset)
        })
        .collect();
    if found.iter().all(Option::is_none) {
        return found;
    }
    let shape = shape_with_radius(arms, kerb_radius);
    let solved = shape.outline.len() >= 3;
    found.into_iter().enumerate().map(|(m, t)| t.filter(|t| !solved || shape.cuts[m] + 0.5 < t.cut)).collect()
}

fn unit_or_x(v: P) -> P {
    let l = len(v);
    if l > 1e-9 { mul(v, 1.0 / l) } else { [1.0, 0.0] }
}

fn taper(h: &Arm, m: &Arm, from: usize, inset: f64) -> Option<Taper> {
    let dh = unit_or_x(sub(along(&h.line, length(&h.line).min(8.0)).0, h.line[0]));
    let dm = unit_or_x(sub(along(&m.line, length(&m.line).min(8.0)).0, m.line[0]));
    let side = if cross(dh, dm) > 0.0 { 1.0 } else { -1.0 };
    let h_half = if side > 0.0 { h.left } else { h.right };
    let (near, far) = if side > 0.0 { (m.right, m.left) } else { (m.left, m.right) };
    let h_edge = offset(&h.line, side * h_half);
    let (_, _, nose) = first_cross(&offset(&m.line, -side * near), &h_edge)?;
    let cut = project(&m.line, nose);
    if cut < 1.0 || cut > length(&m.line) - 0.5 {
        return None;
    }
    let (_, _, out) = first_cross(&offset(&m.line, side * far), &h_edge)?;
    let start = project(&m.line, out);
    if cut - start < 0.2 {
        return None;
    }
    let beside = |line: &[P], s: f64, d: f64| {
        let (p, u) = along(line, s);
        add(p, mul(left_of(u), d))
    };
    let steps = |l: f64| (l.abs().ceil() as usize).max(1);
    let end = (cut + 0.05).min(length(&m.line));
    let n = steps(end - start);
    let outer: Vec<P> = (0..=n).map(|i| beside(&m.line, start + (end - start) * i as f64 / n as f64, side * far)).collect();
    let mouth = beside(&m.line, end, -side * near);
    let (h0, h1) = (project(&h.line, outer[0]), project(&h.line, mouth));
    let nh = steps(h1 - h0);
    let mut patch = outer.clone();
    patch.push(mouth);
    let inside = (h_half - inset).max(0.0);
    patch.extend((0..=nh).map(|i| beside(&h.line, h1 + (h0 - h1) * i as f64 / nh as f64, side * inside)));
    patch.dedup_by(|a, b| len(sub(*a, *b)) < 1e-3);
    if patch.len() >= 2 && len(sub(patch[0], patch[patch.len() - 1])) < 1e-3 {
        patch.pop();
    }
    if patch.len() < 3 || self_crossing(&patch) {
        return None;
    }
    let rim = if side > 0.0 { outer.into_iter().rev().collect() } else { outer };
    Some(Taper { from, cut, patch, rim })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KERB_RADIUS: f64 = 1.0;

    fn shape(arms: &[Arm]) -> Shape {
        shape_with_radius(arms, KERB_RADIUS)
    }

    fn arm(angle_deg: f64, length: f64, half: f64) -> Arm {
        let a = angle_deg.to_radians();
        Arm { line: vec![[0.0, 0.0], [a.cos() * length, a.sin() * length]], left: half, right: half }
    }

    fn check(arms: &[Arm], s: &Shape) {
        assert!(!self_crossing(&s.outline), "outline crosses itself: {:?}", s.outline);
        let area: f64 = (0..s.outline.len()).map(|i| cross(s.outline[i], s.outline[(i + 1) % s.outline.len()])).sum::<f64>() / 2.0;
        assert!(area > 0.0, "outline not counter-clockwise ({area})");
        for (i, a) in arms.iter().enumerate() {
            let (p, d) = along(&a.line, s.cuts[i]);
            for q in [add(p, mul(left_of(d), a.left)), add(p, mul(left_of(d), -a.right))] {
                assert!(s.outline.iter().any(|o| len(sub(*o, q)) < 1e-6), "arm {i}'s end {q:?} not in the outline");
            }
        }
    }

    #[test]
    fn a_point_on_a_road_past_its_cut() {
        let arms = [arm(0.0, 50.0, 4.0)];
        assert!(on_a_road(&arms, &[5.0], [10.0, 2.0]));
        assert!(!on_a_road(&arms, &[5.0], [3.0, 2.0]));
        assert!(!on_a_road(&arms, &[5.0], [10.0, 5.0]));
        assert!(!on_a_road(&arms, &[5.0], [10.0, -3.9]));
    }

    #[test]
    fn along_a_vertex_goes_on_the_next_way() {
        let line = [[0.0, 0.0], [3.0, 0.0], [3.0, 4.0]];
        let (p, d) = along(&line, 3.0);
        assert!(len(sub(p, [3.0, 0.0])) < 1e-9 && len(sub(d, [0.0, 1.0])) < 1e-9, "{p:?} {d:?}");
        let (_, d) = along(&line, 2.5);
        assert!(len(sub(d, [1.0, 0.0])) < 1e-9);
        let (p, _) = along(&line, 9.0);
        assert!(len(sub(p, [3.0, 6.0])) < 1e-9);
    }

    #[test]
    fn a_cross_of_equal_roads() {
        let arms: Vec<Arm> = [0.0, 90.0, 180.0, 270.0].iter().map(|&a| arm(a, 50.0, 3.0)).collect();
        let s = shape(&arms);
        check(&arms, &s);
        for c in &s.cuts {
            assert!((c - (3.0 + KERB_RADIUS)).abs() < 1e-6, "{c}");
        }
        assert_eq!(s.rims.iter().filter(|r| r.len() > 2).count(), 4);
    }

    #[test]
    fn a_tee_cuts_the_road_going_on_too() {
        let arms = vec![arm(0.0, 50.0, 4.0), arm(180.0, 50.0, 4.0), arm(90.0, 50.0, 3.0)];
        let s = shape(&arms);
        check(&arms, &s);
        assert!((s.cuts[0] - (3.0 + KERB_RADIUS)).abs() < 1e-6);
        assert!((s.cuts[2] - (4.0 + KERB_RADIUS)).abs() < 1e-6);
        let k = s.order.iter().position(|&i| i == 1).unwrap();
        assert_eq!(s.rims[k].len(), 2);
    }

    #[test]
    fn the_order_holds_by_a_kink_at_the_node() {
        let mut arms: Vec<Arm> = [0.0, 90.0, 180.0, 270.0].iter().map(|&a| arm(a, 50.0, 3.0)).collect();
        let before = shape(&arms).order;
        arms[1].line.insert(1, [0.3, 0.1]);
        assert_eq!(shape(&arms).order, before);
    }

    #[test]
    fn a_slanted_meet_stays_small() {
        let arms = vec![arm(0.0, 60.0, 3.5), arm(180.0, 60.0, 3.5), arm(40.0, 60.0, 3.0)];
        let s = shape(&arms);
        check(&arms, &s);
        assert!(s.cuts.iter().all(|&c| c <= (3.5 * 7.0 + 8.0_f64).min(45.0) + 1e-9));
    }

    #[test]
    fn a_three_way_fork_gets_a_clean_gore_junction() {
        let arms = vec![arm(180.0, 60.0, 4.8), arm(7.5, 60.0, 3.2), arm(-7.5, 60.0, 1.6)];
        let s = shape(&arms);
        assert!(s.cuts[1] > 10.0 && s.cuts[2] > 10.0, "both branches are cut back to the fork's nose: {:?}", s.cuts);
        assert!(!s.outline.is_empty() && !self_crossing(&s.outline));
    }

    #[test]
    fn roundabout_acute_entry_keeps_corner_automatically() {
        let ring_in = Arm { line: vec![[0.0, 0.0], [-4.0, 4.0], [-8.0, 11.0], [-11.0, 20.0]], left: 3.7, right: 0.1 };
        let ring_out = Arm { line: vec![[0.0, 0.0], [6.0, -4.5], [14.0, -8.0], [24.0, -10.0]], left: 3.7, right: 3.7 };
        let entry = Arm { line: vec![[0.0, 0.0], [-17.0, 12.0], [-36.0, 19.0]], left: 3.7, right: 3.7 };
        let s = shape_with_radius(&[ring_in, ring_out, entry], 2.2);
        assert!(s.cuts[0] > 5.0 && s.cuts[2] > 5.0, "both arms coming in are cut before they overlap: {:?}", s.cuts);
        assert!(!s.outline.is_empty() && !self_crossing(&s.outline));
    }

    #[test]
    fn parallel_flare_merge_builds_smooth_transition() {
        let main_in = Arm { line: vec![[0.0, 0.0], [1.24, 14.04], [26.32, 131.37]], left: 3.25, right: 3.25 };
        let ramp_in = Arm { line: vec![[0.0, 0.0], [5.72, 14.20], [18.99, 73.60]], left: 1.75, right: 1.75 };
        let main_out = Arm { line: vec![[0.0, 0.0], [-6.81, -32.27], [-30.50, -144.50]], left: 4.875, right: 4.875 };
        let s = shape(&[main_in, ramp_in, main_out]);
        assert!(s.cuts[0] > 12.0 && s.cuts[1] > 12.0, "both parallel arms are cut at the knee: {:?}", s.cuts);
        assert!(!s.outline.is_empty() && !self_crossing(&s.outline));
        assert_eq!(s.rims.iter().filter(|r| !r.is_empty()).count(), 2, "only the two outer kerbs are drawn");
    }

    #[test]
    fn a_fork_at_a_four_arm_junction_resolves_its_gore() {
        let arms = vec![arm(270.0, 60.0, 4.8), arm(97.5, 60.0, 3.2), arm(82.5, 60.0, 1.6), arm(0.0, 60.0, 3.0)];
        let s = shape(&arms);
        assert!(s.cuts[1] > 10.0 && s.cuts[2] > 10.0, "both sharp branches are cut back to their nose: {:?}", s.cuts);
        assert_eq!(s.rims.len(), 4);
        assert!(!self_crossing(&s.outline));
    }

    #[test]
    fn scissor_junction_with_asymmetric_widths_keeps_outer_curb_outside() {
        let sw = Arm { line: vec![[0.0, 0.0], [-102.5, -55.7]], left: 5.0, right: 3.4 };
        let ene = Arm { line: vec![[0.0, 0.0], [48.5, 11.4]], left: 3.4, right: 5.0 };
        let ese = Arm { line: vec![[0.0, 0.0], [49.1, -9.6]], left: 3.4, right: 3.4 };
        let wnw = Arm { line: vec![[0.0, 0.0], [-32.3, 6.5]], left: 3.4, right: 3.4 };
        let s = shape(&[sw, ene, ese, wnw]);
        assert!(s.cuts[1] > 12.0 && s.cuts[2] > 12.0, "the two sharp branches to the east are cut back to where they part: {:?}", s.cuts);
        assert_eq!(s.rims.len(), 4);
        assert!(!self_crossing(&s.outline));
        assert!(s.rims[0].iter().all(|p| p[1] < -3.0), "the south kerb doesn't bow inwards: {:?}", s.rims[0]);
    }

    #[test]
    fn a_short_road_between_two_close_junctions_is_cut_away_whole() {
        let arms = vec![arm(0.0, 4.0, 3.0), arm(90.0, 50.0, 3.0), arm(180.0, 50.0, 3.0), arm(270.0, 50.0, 3.0)];
        let s = shape(&arms);
        assert!((s.cuts[0] - 4.0).abs() < 1e-6, "cut away whole: {}", s.cuts[0]);
        assert!(s.cuts[1] < 49.0);
    }

    #[test]
    fn arms_need_not_start_together() {
        let at = |x: f64, a: f64| {
            let r = a.to_radians();
            Arm { line: vec![[x, 0.0], [x + r.cos() * 50.0, r.sin() * 50.0]], left: 3.0, right: 3.0 }
        };
        let arms = vec![at(0.0, 180.0), at(0.0, 90.0), at(0.0, 270.0), at(10.0, 0.0), at(10.0, 90.0), at(10.0, 270.0)];
        let s = shape(&arms);
        check(&arms, &s);
    }

    #[test]
    fn offsets_and_projections() {
        let l = vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]];
        let o = offset(&l, 1.0);
        assert!((o[1][0] - 9.0).abs() < 1e-9 && (o[1][1] - 1.0).abs() < 1e-9);
        assert!((project(&l, [10.5, 4.0]) - 14.0).abs() < 1e-9);
        assert!((along(&l, 15.0).0[1] - 5.0).abs() < 1e-9);
    }

    fn nose(wide: f64, near: f64, deg: f64) -> f64 {
        let a = deg.to_radians();
        (wide + near * a.cos()) / a.sin()
    }

    fn beside(a: &Arm, p: P) -> f64 {
        let (q, u) = along(&a.line, project(&a.line, p));
        dot(sub(p, q), left_of(u))
    }

    #[test]
    fn a_ramp_from_inside_a_wide_road_tapers_out_of_its_edge() {
        let arms = [arm(114.0, 120.0, 5.57), arm(-66.0, 120.0, 9.28), arm(-76.0, 120.0, 1.86)];
        let t = tapers(&arms, 3.0, 0.0);
        assert!(t[0].is_none() && t[1].is_none(), "the road going through has no taper");
        let r = t[2].as_ref().expect("the ramp tapers");
        assert_eq!(r.from, 1);
        assert!((r.cut - nose(9.28, 1.86, 10.0)).abs() < 0.1, "cut at the nose: {}", r.cut);
        let ends = [r.rim[0], *r.rim.last().unwrap()];
        assert!(ends.iter().any(|&p| (beside(&arms[1], p) + 9.28).abs() < 0.1), "the kerb starts on the edge: {ends:?}");
        assert!(ends.iter().any(|&p| (project(&arms[2].line, p) - r.cut).abs() < 0.1), "the kerb ends at the cut: {ends:?}");
        for &p in &r.patch {
            let on_ramp = beside(&arms[2], p).abs() <= 1.86 + 0.05;
            let off_edge = beside(&arms[1], p) <= -9.28 + 0.05;
            assert!(on_ramp && off_edge, "{p:?} outside the taper");
        }
        let area: f64 = (0..r.patch.len()).map(|i| cross(r.patch[i], r.patch[(i + 1) % r.patch.len()])).sum::<f64>() / 2.0;
        assert!(area.abs() > 10.0 && !self_crossing(&r.patch), "a taper of asphalt: {area}");
        let (a, b) = (r.rim[0], r.rim[1]);
        let inside = r.patch.iter().fold([0.0, 0.0], |s, &p| add(s, p));
        let inside = mul(inside, 1.0 / r.patch.len() as f64);
        assert!(cross(sub(b, a), sub(inside, a)) > 0.0, "asphalt left of the kerb");
    }

    #[test]
    fn a_ramp_to_the_left_tapers_too() {
        let arms = [arm(180.0, 120.0, 5.57), arm(0.0, 120.0, 5.57), arm(9.0, 120.0, 1.86)];
        let r = tapers(&arms, 3.0, 0.0)[2].clone().expect("the ramp tapers");
        assert_eq!(r.from, 1);
        assert!((r.cut - nose(5.57, 1.86, 9.0)).abs() < 0.1, "{}", r.cut);
        let inside = mul(r.patch.iter().fold([0.0, 0.0], |s, &p| add(s, p)), 1.0 / r.patch.len() as f64);
        assert!(cross(sub(r.rim[1], r.rim[0]), sub(inside, r.rim[0])) > 0.0, "asphalt left of the kerb");
    }

    #[test]
    fn a_ramp_off_the_narrow_side_of_a_wide_road_does_not_taper() {
        let wide = |deg: f64| {
            let mut a = arm(deg, 120.0, 0.1);
            a.left = 9.2;
            a
        };
        let arms = [wide(180.0), wide(0.0), arm(-10.0, 120.0, 1.86)];
        assert!(tapers(&arms, 3.0, 0.0).iter().all(Option::is_none));
    }

    #[test]
    fn the_taper_reaches_into_the_wide_road_by_the_inset() {
        let arms = [arm(114.0, 120.0, 5.57), arm(-66.0, 120.0, 9.28), arm(-76.0, 120.0, 1.86)];
        let r = tapers(&arms, 3.0, 0.13)[2].clone().expect("the ramp tapers");
        let deepest = r.patch.iter().map(|&p| beside(&arms[1], p)).fold(f64::MIN, f64::max);
        assert!((deepest + 9.28 - 0.13).abs() < 0.01, "over the kerb by the inset: {deepest}");
        assert!(!self_crossing(&r.patch));
        let far = r.patch.iter().map(|&p| project(&arms[2].line, p)).fold(f64::MIN, f64::max);
        assert!(far > r.cut && far < r.cut + 0.1, "{far} past {}", r.cut);
    }

    #[test]
    fn slip_roads_wide_arms_and_side_streets_stay_arms_of_the_junction() {
        assert!(tapers(&[arm(180.0, 60.0, 5.57), arm(0.0, 60.0, 5.57), arm(-45.0, 60.0, 1.86)], 1.0, 0.0).iter().all(Option::is_none));
        assert!(tapers(&[arm(180.0, 120.0, 7.4), arm(0.0, 120.0, 7.4), arm(-10.0, 120.0, 3.7)], 1.0, 0.0).iter().all(Option::is_none));
        assert!(tapers(&[arm(180.0, 60.0, 9.28), arm(0.0, 60.0, 9.28), arm(-5.0, 60.0, 1.86)], 1.0, 0.0).iter().all(Option::is_none));
    }

    #[test]
    fn a_busway_the_junction_takes_out_of_the_avenue_stays_its_arm() {
        let arms = [arm(180.0, 80.0, 8.5), arm(0.0, 80.0, 8.5), arm(90.0, 60.0, 3.4), arm(-35.0, 60.0, 3.4)];
        assert!(tapers(&arms, 2.2, 0.0).iter().all(Option::is_none));
        let s = shape_with_radius(&arms, 2.2);
        assert!(s.cuts[3] >= nose(8.5, 3.4, 35.0), "{:?}", s.cuts);
    }

    fn sampled(mut each: impl FnMut(P)) {
        for x in -110..=110 {
            for y in -110..=110 {
                each([x as f64 * 0.41 + 0.013, y as f64 * 0.41 + 0.017]);
            }
        }
    }

    #[test]
    fn a_tangled_outline_leaves_no_asphalt_past_the_kerbs() {
        let tangled: [(&[(f64, f64)], f64); 2] = [
            (&[(33.0, 4.0), (120.0, 4.0), (183.0, 3.0), (104.0, 4.0), (274.0, 1.0)], 3.0),
            (&[(228.0, 4.0), (15.0, 1.0), (53.0, 2.0), (212.0, 4.0)], 11.0),
        ];
        for (roads, most) in tangled {
            let arms: Vec<Arm> = roads.iter().map(|&(a, lanes)| arm(a, 90.0, lanes * 1.6)).collect();
            let s = shape_with_radius(&arms, 1.8);
            assert!(!s.patches.is_empty(), "{roads:?}: tangled");
            for ring in std::iter::once(&s.outline).chain(&s.patches) {
                assert!(ring.len() >= 3 && !self_crossing(ring) && mapache_core::plane::signed_area(ring) > 0.0, "{roads:?}: {ring:?}");
            }
            let within = |a: &Arm, p: P, more: f64| {
                let o = mapache_core::plane::nearest_on_line(&a.line, p).unwrap();
                !o.past_end && o.dist < a.left + more
            };
            let mut off = 0.0;
            sampled(|p| {
                let inside = std::iter::once(&s.outline).chain(&s.patches).any(|r| mapache_core::plane::ring_contains(r, p));
                let on = arms.iter().any(|a| within(a, p, -0.05));
                let past = arms.iter().zip(&s.cuts).any(|(a, &c)| within(a, p, 0.0) && project(&a.line, p) >= c);
                assert!(inside || past || !on, "{roads:?}: a hole at {p:?}");
                if inside && arms.iter().all(|a| mapache_core::plane::nearest_on_line(&a.line, p).unwrap().dist > a.left + 0.05) {
                    off += 0.41 * 0.41;
                }
            });
            assert!(off < most, "{roads:?}: {off} m² of asphalt off the roads");
            for p in s.rims.iter().flatten() {
                assert!(!arms.iter().any(|a| within(a, *p, -0.35) && project(&a.line, *p) > 0.2), "{roads:?}: a kerb over a road at {p:?}");
            }
        }
    }

    #[test]
    fn a_crossing_polygon_in_loops() {
        let bow = loops(vec![[0.0, 0.0], [2.0, 2.0], [2.0, 0.0], [0.0, 2.0]]);
        assert_eq!(bow.len(), 1, "{bow:?}");
        assert!((mapache_core::plane::signed_area(&bow[0]) - 1.0).abs() < 1e-9);
        let two = loops(vec![[0.0, 0.0], [10.0, 2.0], [20.0, 0.0], [20.0, 1.0], [10.0, 0.0], [0.0, 1.0]]);
        assert_eq!(two.len(), 2, "{two:?}");
        let square = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert_eq!(loops(square.clone()), [square]);
        let corner = loops(vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [2.0, 1.0], [2.0, 2.0], [1.0, 2.0], [1.0, 1.0], [0.0, 1.0]]);
        assert_eq!(corner.len(), 2, "{corner:?}");
        let side = loops(vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [2.0, 0.0], [0.0, 4.0]]);
        assert_eq!(side.len(), 2, "{side:?}");
        assert!(side.iter().all(|l| (mapache_core::plane::signed_area(l) - 4.0).abs() < 1e-9));
    }

    #[test]
    fn every_road_ends_on_the_junctions_asphalt() {
        let lanes = [1.0, 2.0, 3.0, 5.0];
        let mut tried = 0;
        for b in (30..=180).step_by(15) {
            for c in (b + 30..=330).step_by(15) {
                if c - b > 180 || c < 180 {
                    continue;
                }
                for i in 0..64 {
                    let roads = [(0.0, lanes[i / 16]), (b as f64, lanes[i / 4 % 4]), (c as f64, lanes[i % 4])];
                    let arms = roads.map(|(a, l)| arm(a, 120.0, l * 1.6));
                    let s = shape_with_radius(&arms, 1.8);
                    tried += 1;
                    assert!(s.outline.len() >= 3 && !self_crossing(&s.outline), "{roads:?}: {:?}", s.outline);
                    for (i, a) in arms.iter().enumerate() {
                        let (p, d) = along(&a.line, s.cuts[i] - 0.1);
                        let mut x = 0.3 - a.right;
                        while x < a.left - 0.3 {
                            let q = add(p, mul(left_of(d), x));
                            let on = std::iter::once(&s.outline).chain(&s.patches).any(|r| mapache_core::plane::ring_contains(r, q))
                                || arms.iter().zip(&s.cuts).enumerate().any(|(k, (o, &c))| k != i && project(&o.line, q) >= c && mapache_core::plane::nearest_on_line(&o.line, q).unwrap().dist < o.left);
                            assert!(on, "{roads:?}: bare ground before road {i}'s end at {q:?}");
                            x += 0.3;
                        }
                    }
                }
            }
        }
        assert!(tried > 3000, "{tried}");
    }
}
