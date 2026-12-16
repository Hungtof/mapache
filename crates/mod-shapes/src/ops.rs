use crate::{Design, Ring, Shape, Vertex};

pub fn rectangle(w: f64, h: f64) -> Ring {
    Ring::new(vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])
}

pub fn regular(n: usize, side: f64) -> Ring {
    let n = n.max(3);
    let r = side / (2.0 * (std::f64::consts::PI / n as f64).sin());
    let start = -std::f64::consts::FRAC_PI_2 - std::f64::consts::PI / n as f64;
    let pts = (0..n)
        .map(|k| {
            let a = start + 2.0 * std::f64::consts::PI * k as f64 / n as f64;
            [r * a.cos(), r * a.sin()]
        })
        .collect();
    Ring::new(pts)
}

use mapache_core::plane::{len, sub};

pub fn side(ring: &Ring, i: usize) -> f64 {
    let n = ring.pts.len();
    if n < 2 {
        return 0.0;
    }
    len(sub(ring.pts[(i + 1) % n], ring.pts[i % n]))
}

pub fn set_side(ring: &mut Ring, i: usize, length: f64) {
    let n = ring.pts.len();
    if n < 2 || !length.is_finite() || length <= 0.0 {
        return;
    }
    let (a, j) = (ring.pts[i % n], (i + 1) % n);
    let d = sub(ring.pts[j], a);
    let u = mapache_core::plane::unit(d).unwrap_or([1.0, 0.0]);
    ring.pts[j] = [a[0] + u[0] * length, a[1] + u[1] * length];
}

pub fn angle(ring: &Ring, i: usize) -> f64 {
    let n = ring.pts.len();
    if n < 3 {
        return 0.0;
    }
    let (p, c, q) = (ring.pts[(i + n - 1) % n], ring.pts[i % n], ring.pts[(i + 1) % n]);
    let (a, b) = (sub(p, c), sub(q, c));
    let turn = (a[0] * b[1] - a[1] * b[0]).atan2(a[0] * b[0] + a[1] * b[1]).to_degrees();
    let inside = if signed_area(ring) >= 0.0 { -turn } else { turn };
    inside.rem_euclid(360.0)
}

pub fn set_angle(ring: &mut Ring, i: usize, degrees: f64) {
    let n = ring.pts.len();
    if n < 3 || !degrees.is_finite() {
        return;
    }
    let now = angle(ring, i);
    let (c, j) = (ring.pts[i % n], (i + 1) % n);
    let ccw = signed_area(ring) >= 0.0;
    let delta = (degrees - now).to_radians() * if ccw { -1.0 } else { 1.0 };
    ring.pts[j] = mapache_core::plane::rotate(ring.pts[j], c, delta);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

pub fn align(design: &mut Design, verts: &[Vertex], axis: Axis, to: Option<Vertex>) {
    let k = if axis == Axis::Horizontal { 1 } else { 0 };
    let vals: Vec<f64> = verts.iter().filter_map(|&v| design.point(v)).map(|p| p[k]).collect();
    if vals.is_empty() {
        return;
    }
    let at = to.and_then(|v| design.point(v)).map(|p| p[k]).unwrap_or(vals.iter().sum::<f64>() / vals.len() as f64);
    for &v in verts {
        if let Some(p) = design.point_mut(v) {
            p[k] = at;
        }
    }
}

pub fn distribute(design: &mut Design, verts: &[Vertex], axis: Axis) {
    let k = if axis == Axis::Horizontal { 0 } else { 1 };
    let mut at: Vec<(f64, Vertex)> = verts.iter().filter_map(|&v| design.point(v).map(|p| (p[k], v))).collect();
    if at.len() < 3 {
        return;
    }
    at.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (lo, hi) = (at[0].0, at[at.len() - 1].0);
    let step = (hi - lo) / (at.len() - 1) as f64;
    for (n, (_, v)) in at.into_iter().enumerate() {
        if let Some(p) = design.point_mut(v) {
            p[k] = lo + step * n as f64;
        }
    }
}

pub fn mirrored(shape: &Shape, axis: Axis, at: f64) -> Shape {
    let flip = |p: [f64; 2]| if axis == Axis::Vertical { [2.0 * at - p[0], p[1]] } else { [p[0], 2.0 * at - p[1]] };
    Shape { rings: shape.rings.iter().map(|r| Ring::new(r.pts.iter().rev().map(|&p| flip(p)).collect())).collect(), source: None }
}

pub fn reflect(p: [f64; 2], axis: Axis, at: f64) -> [f64; 2] {
    if axis == Axis::Vertical { [2.0 * at - p[0], p[1]] } else { [p[0], 2.0 * at - p[1]] }
}

pub const PAIR_M: f64 = 0.02;

pub fn partner(design: &Design, v: Vertex, axis: Axis, at: f64) -> Option<Vertex> {
    let m = reflect(design.point(v)?, axis, at);
    design
        .vertices()
        .into_iter()
        .map(|u| (u, design.point(u).map_or(f64::MAX, |q| (q[0] - m[0]).hypot(q[1] - m[1]))))
        .filter(|x| x.1 <= PAIR_M)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|x| x.0)
}

pub fn follow(design: &mut Design, pairs: &[(Vertex, Vertex)], axis: Axis, at: f64) {
    let moved: Vec<Vertex> = pairs.iter().map(|p| p.0).collect();
    for &(v, u) in pairs {
        let Some(p) = design.point(v) else { continue };
        if u == v {
            let k = if axis == Axis::Vertical { 0 } else { 1 };
            if let Some(q) = design.point_mut(v) {
                q[k] = at;
            }
        } else if !moved.contains(&u)
            && let Some(q) = design.point_mut(u)
        {
            *q = reflect(p, axis, at);
        }
    }
}

pub fn flip(shape: &mut Shape, axis: Axis, at: f64) {
    for r in &mut shape.rings {
        r.pts.iter_mut().for_each(|p| *p = reflect(*p, axis, at));
        r.reverse();
    }
}

pub fn ring_contains(ring: &Ring, p: [f64; 2]) -> bool {
    mapache_core::plane::ring_contains(&ring.pts, p)
}

pub fn shape_contains(shape: &Shape, p: [f64; 2]) -> bool {
    let mut rings = shape.rings.iter();
    rings.next().is_some_and(|outer| ring_contains(outer, p)) && !rings.any(|h| ring_contains(h, p))
}

pub fn shape_at(design: &Design, p: [f64; 2], keep: impl Fn(usize) -> bool) -> Option<usize> {
    design.shapes.iter().enumerate().rev().find(|(i, s)| keep(*i) && shape_contains(s, p)).map(|x| x.0)
}

pub fn insert_symmetric(design: &mut Design, v: Vertex, p: [f64; 2], mirror: Option<(Axis, f64)>) -> Vec<Vertex> {
    let Some(ring) = design.shapes.get(v.shape).and_then(|s| s.rings.get(v.ring)) else { return Vec::new() };
    let n = ring.pts.len();
    let next = Vertex { i: (v.i + 1) % n, ..v };
    let mut adds: Vec<(usize, usize, usize, [f64; 2])> = vec![(v.shape, v.ring, v.i + 1, p)];
    if let Some((axis, at)) = mirror {
        let m = reflect(p, axis, at);
        let (pa, pb) = (partner(design, v, axis, at), partner(design, next, axis, at));
        if pa == Some(next) && pb == Some(v) {
            let a = design.point(v).unwrap_or(p);
            let d = |q: [f64; 2]| (q[0] - a[0]).hypot(q[1] - a[1]);
            if (m[0] - p[0]).hypot(m[1] - p[1]) > PAIR_M {
                let (first, second) = if d(p) <= d(m) { (p, m) } else { (m, p) };
                adds = vec![(v.shape, v.ring, v.i + 1, second), (v.shape, v.ring, v.i + 1, first)];
            }
        } else if let (Some(a), Some(b)) = (pa, pb)
            && a.shape == b.shape && a.ring == b.ring
        {
            let len = design.shapes[a.shape].rings[a.ring].pts.len();
            let at_i = if b.i == (a.i + 1) % len { Some(a.i + 1) } else if a.i == (b.i + 1) % len { Some(b.i + 1) } else { None };
            if let Some(i) = at_i {
                adds.push((a.shape, a.ring, i, m));
            }
        }
    }
    adds.sort_by_key(|x| std::cmp::Reverse((x.0, x.1, x.2)));
    let mut out = Vec::new();
    for (s, r, i, q) in &adds {
        design.shapes[*s].rings[*r].insert(*i, *q);
    }
    for (k, (s, r, i, _)) in adds.iter().enumerate() {
        let shift = adds[k + 1..].iter().filter(|o| o.0 == *s && o.1 == *r && o.2 <= *i).count();
        out.push(Vertex { shape: *s, ring: *r, i: i + shift });
    }
    out
}

pub fn snap(v: f64, grid: f64) -> f64 {
    if grid > 0.0 { (v / grid).round() * grid } else { v }
}

pub fn signed_area(ring: &Ring) -> f64 {
    mapache_core::plane::signed_area(&ring.pts)
}

pub fn area(shape: &Shape) -> f64 {
    let mut rings = shape.rings.iter().map(|r| signed_area(r).abs());
    let outer = rings.next().unwrap_or(0.0);
    (outer - rings.sum::<f64>()).max(0.0)
}

pub fn perimeter(shape: &Shape) -> f64 {
    shape.rings.first().map_or(0.0, |r| (0..r.pts.len()).map(|i| side(r, i)).sum())
}

fn each(shape: &mut Shape, f: impl Fn([f64; 2]) -> [f64; 2]) {
    for r in &mut shape.rings {
        r.pts.iter_mut().for_each(|p| *p = f(*p));
    }
}

pub fn translate(shape: &mut Shape, d: [f64; 2]) {
    each(shape, |p| [p[0] + d[0], p[1] + d[1]]);
}

pub fn scale(shape: &mut Shape, about: [f64; 2], sx: f64, sy: f64) {
    if !(sx.is_finite() && sy.is_finite()) || sx == 0.0 || sy == 0.0 {
        return;
    }
    each(shape, |p| [about[0] + (p[0] - about[0]) * sx, about[1] + (p[1] - about[1]) * sy]);
    if sx * sy < 0.0 {
        shape.rings.iter_mut().for_each(|r| r.reverse());
    }
}

pub fn rotate(shape: &mut Shape, about: [f64; 2], degrees: f64) {
    each(shape, |p| mapache_core::plane::rotate(p, about, degrees.to_radians()));
}

pub fn shear(shape: &mut Shape, about: [f64; 2], from: f64, to: f64) {
    let k = to.to_radians().tan() - from.to_radians().tan();
    if !k.is_finite() {
        return;
    }
    each(shape, |p| [p[0] + k * (p[1] - about[1]), p[1]]);
}

pub fn shape_bounds(shape: &Shape) -> Option<[f64; 4]> {
    bounds(&Design { shapes: vec![shape.clone()] })
}

pub fn bounds(design: &Design) -> Option<[f64; 4]> {
    let mut b: Option<[f64; 4]> = None;
    for s in &design.shapes {
        for r in &s.rings {
            for p in &r.pts {
                b = Some(match b {
                    None => [p[0], p[1], p[0], p[1]],
                    Some(b) => [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])],
                });
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn templates_have_their_measures() {
        let r = rectangle(10.0, 4.0);
        let s = Shape { rings: vec![r.clone()], source: None };
        assert!(close(area(&s), 40.0) && close(perimeter(&s), 28.0));
        assert!(signed_area(&r) > 0.0, "counter-clockwise");
        let h = regular(6, 2.0);
        assert!((0..6).all(|i| close(side(&h, i), 2.0)));
        assert!(close(h.pts[0][1], h.pts[1][1]));
        assert!((0..6).all(|i| (angle(&h, i) - 120.0).abs() < 1e-9));
    }

    #[test]
    fn a_side_set_and_an_angle_set() {
        let mut r = rectangle(10.0, 4.0);
        set_side(&mut r, 0, 12.5);
        assert!(close(side(&r, 0), 12.5) && close(r.pts[1][1], 0.0));
        assert!(close(angle(&r, 0), 90.0));
        let mut r = rectangle(10.0, 4.0);
        set_angle(&mut r, 1, 135.0);
        assert!((angle(&r, 1) - 135.0).abs() < 1e-9, "{}", angle(&r, 1));
        assert!(close(side(&r, 1), 4.0), "the side keeps its length");
    }

    #[test]
    fn vertices_lined_up_and_spread() {
        let mut d = Design { shapes: vec![Shape { rings: vec![Ring::new(vec![[0.0, 0.0], [3.0, 0.4], [7.0, -0.2], [10.0, 0.1]])], source: None }] };
        let v = |i| Vertex { shape: 0, ring: 0, i };
        align(&mut d, &[v(0), v(1), v(2), v(3)], Axis::Horizontal, Some(v(0)));
        assert!(d.shapes[0].rings[0].pts.iter().all(|p| close(p[1], 0.0)));
        distribute(&mut d, &[v(0), v(1), v(2), v(3)], Axis::Horizontal);
        let xs: Vec<f64> = d.shapes[0].rings[0].pts.iter().map(|p| p[0]).collect();
        assert!(xs.iter().zip([0.0, 10.0 / 3.0, 20.0 / 3.0, 10.0]).all(|(a, b)| close(*a, b)), "{xs:?}");
    }

    #[test]
    fn a_mirror_keeps_its_size_and_turn() {
        let s = Shape { rings: vec![Ring::new(vec![[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 3.0]])], source: None };
        let m = mirrored(&s, Axis::Vertical, 5.0);
        assert!(close(area(&m), area(&s)));
        assert!(signed_area(&m.rings[0]) > 0.0);
        assert!(m.rings[0].pts.contains(&[10.0, 0.0]) && m.rings[0].pts.contains(&[9.0, 3.0]));
    }

    #[test]
    fn a_shape_moved_stretched_turned_and_slanted() {
        let mut s = Shape { rings: vec![rectangle(10.0, 4.0)], source: None };
        translate(&mut s, [1.0, 2.0]);
        assert_eq!(shape_bounds(&s), Some([1.0, 2.0, 11.0, 6.0]));
        scale(&mut s, [1.0, 2.0], 2.0, 1.0);
        assert_eq!(shape_bounds(&s), Some([1.0, 2.0, 21.0, 6.0]));
        assert!(close(area(&s), 80.0));
        scale(&mut s, [11.0, 4.0], -1.0, 1.0);
        assert!(close(area(&s), 80.0) && signed_area(&s.rings[0]) > 0.0);
        let mut r = Shape { rings: vec![rectangle(10.0, 4.0)], source: None };
        rotate(&mut r, [0.0, 0.0], 90.0);
        let b = shape_bounds(&r).unwrap();
        assert!(close(b[0], -4.0) && close(b[3], 10.0), "{b:?}");
        let mut k = Shape { rings: vec![rectangle(10.0, 4.0)], source: None };
        shear(&mut k, [0.0, 0.0], 0.0, 45.0);
        assert!(close(k.rings[0].pts[2][0], 14.0) && close(area(&k), 40.0), "a slant keeps the area");
    }

    #[test]
    fn a_vertex_and_its_mirror_move_together() {
        let mut d = Design { shapes: vec![Shape { rings: vec![Ring::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [5.0, 7.0], [0.0, 4.0]])], source: None }] };
        let v = |i| Vertex { shape: 0, ring: 0, i };
        assert_eq!(partner(&d, v(2), Axis::Vertical, 5.0), Some(v(4)));
        assert_eq!(partner(&d, v(3), Axis::Vertical, 5.0), Some(v(3)), "on the axis: itself");
        let pairs = [(v(2), v(4)), (v(3), v(3))];
        if let Some(p) = d.point_mut(v(2)) {
            *p = [11.0, 5.0];
        }
        if let Some(p) = d.point_mut(v(3)) {
            *p = [5.6, 8.0];
        }
        follow(&mut d, &pairs, Axis::Vertical, 5.0);
        assert_eq!(d.point(v(4)), Some([-1.0, 5.0]));
        assert_eq!(d.point(v(3)), Some([5.0, 8.0]), "kept on the axis");
        assert_eq!(partner(&d, v(0), Axis::Horizontal, 0.0), Some(v(0)));
        assert_eq!(partner(&d, v(2), Axis::Horizontal, 0.0), None);
    }

    #[test]
    fn a_shape_flipped_in_place_keeps_its_nodes() {
        let mut s = Shape { rings: vec![Ring { pts: vec![[0.0, 0.0], [4.0, 0.0], [1.0, 3.0]], ids: vec![Some("n1".into()), Some("n2".into()), Some("n3".into())], way: Some("w9".into()) }], source: Some("w9".into()) };
        flip(&mut s, Axis::Vertical, 2.0);
        let r = &s.rings[0];
        assert!(signed_area(r) > 0.0, "still counter-clockwise");
        let at = |id: &str| r.ids.iter().position(|x| x.as_deref() == Some(id)).map(|i| r.pts[i]);
        assert_eq!(at("n3"), Some([3.0, 3.0]));
        assert_eq!(at("n2"), Some([0.0, 0.0]));
        assert_eq!(s.source.as_deref(), Some("w9"));
    }

    #[test]
    fn a_point_added_and_its_mirror() {
        let base = || Design { shapes: vec![Shape { rings: vec![rectangle(10.0, 4.0)], source: None }] };
        let v = |i| Vertex { shape: 0, ring: 0, i };
        let mut d = base();
        let added = insert_symmetric(&mut d, v(1), [10.0, 1.0], Some((Axis::Vertical, 5.0)));
        let pts = &d.shapes[0].rings[0].pts;
        assert_eq!(pts.len(), 6);
        assert!(pts.contains(&[10.0, 1.0]) && pts.contains(&[0.0, 1.0]));
        assert!(added.iter().all(|&a| d.point(a).is_some_and(|p| p[1] == 1.0)), "{added:?}");
        assert_eq!(pts[5], [0.0, 1.0]);
        let mut d = base();
        insert_symmetric(&mut d, v(0), [2.0, 0.0], Some((Axis::Vertical, 5.0)));
        assert_eq!(&d.shapes[0].rings[0].pts[..4], &[[0.0, 0.0], [2.0, 0.0], [8.0, 0.0], [10.0, 0.0]]);
        let mut d = base();
        insert_symmetric(&mut d, v(0), [5.0, 0.0], Some((Axis::Vertical, 5.0)));
        assert_eq!(d.shapes[0].rings[0].pts.len(), 5);
        let mut d = base();
        insert_symmetric(&mut d, v(1), [10.0, 1.0], None);
        assert_eq!(d.shapes[0].rings[0].pts.len(), 5);
    }

    #[test]
    fn a_point_in_a_shape_not_in_its_hole() {
        let s = Shape { rings: vec![rectangle(10.0, 10.0), Ring::new(vec![[2.0, 2.0], [2.0, 4.0], [4.0, 4.0], [4.0, 2.0]])], source: None };
        assert!(shape_contains(&s, [6.0, 6.0]));
        assert!(!shape_contains(&s, [3.0, 3.0]), "in the hole");
        assert!(!shape_contains(&s, [11.0, 5.0]), "outside");
        let d = Design { shapes: vec![s.clone(), Shape { rings: vec![rectangle(3.0, 3.0)], source: None }] };
        assert_eq!(shape_at(&d, [1.0, 1.0], |_| true), Some(1), "the last drawn on top");
        assert_eq!(shape_at(&d, [6.0, 6.0], |_| true), Some(0));
        assert_eq!(shape_at(&d, [3.0, 3.0], |_| true), None);
        assert_eq!(shape_at(&d, [1.0, 1.0], |s| s != 1), Some(0), "one hidden: the one under it");
    }

    #[test]
    fn holes_come_off_the_area() {
        let s = Shape { rings: vec![rectangle(10.0, 10.0), Ring::new(vec![[2.0, 2.0], [2.0, 4.0], [4.0, 4.0], [4.0, 2.0]])], source: None };
        assert!(close(area(&s), 96.0));
        assert!(close(snap(1.26, 0.5), 1.5) && close(snap(1.26, 0.0), 1.26));
    }
}
