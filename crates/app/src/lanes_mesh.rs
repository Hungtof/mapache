use eframe::egui::Color32;
use mapache_core::{geo, plane, DataSet, EastNorth, NodeIdx, Prim, WayIdx};
use mapache_mod_lanes::junction::{self, Arm, P};
use mapache_mod_lanes::tags::Lanes;
use mapache_render::LaneMesh;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::lanes_marks;
use crate::lanes_ui::{self, Mark, Strip};

const LINE_M: f64 = 0.15;
const EDGE_M: f64 = 0.08;
const EDGE_KEEP_PX: f32 = 0.75;
const BIKE_KERB_M: f64 = 0.25;
const DASH_M: [f32; 2] = [3.0, 5.0];
const PATH_DASH_M: [f32; 2] = [1.0, 2.0];
const PATH_MARK_M: f64 = 1.6;
const STOP_BACK_M: f64 = 1.0;
pub const ARROW_EVERY_M: u16 = 50;
const SIGN_NEAR_M: f64 = 25.0;
const SIGN_JUNCTION_M: f64 = 30.0;

const PASSES: u8 = 9;
const SHADOW: u8 = PASSES;
const ASPHALT: u8 = PASSES + 1;
const EDGE: u8 = PASSES + 2;
const INNER: u8 = PASSES + 3;
const COLOUR: u8 = PASSES + 4;
const BUS_ACROSS: u8 = PASSES + 5;
const MARK: u8 = PASSES + 6;
const RIM: u8 = PASSES + 7;
const TOP: u8 = PASSES + 8;

pub struct RoadIn {
    pub way: WayIdx,
    pub lanes: Option<(Lanes, f32, f32)>,
}

pub struct Input<'a> {
    pub ds: &'a DataSet,
    pub origin: EastNorth,
    pub roads: Vec<RoadIn>,
    pub picked: Option<(WayIdx, String, usize)>,
    pub zebras: bool,
    pub look: Look,
    pub own: Option<(FxHashSet<WayIdx>, [f64; 4])>,
    pub memo: &'a std::cell::RefCell<Memo>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub struct Look {
    pub bus: Color32,
    pub bike: Color32,
    pub repeat_arrows: bool,
    pub arrow_every: u16,
    pub sign_lines: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { bus: lanes_ui::BUS_RED, bike: lanes_ui::BIKE_GREEN, repeat_arrows: true, arrow_every: ARROW_EVERY_M, sign_lines: true }
    }
}

#[derive(Default)]
pub struct Memo {
    through: FxHashMap<NodeIdx, Vec<WayIdx>>,
}

pub struct Icon {
    pub at: P,
    pub up: P,
    pub what: &'static str,
    pub size: f64,
    pub max_pt: f32,
    pub color: Color32,
}

pub struct Built {
    pub mesh: LaneMesh,
    pub icons: Vec<Icon>,
}

use mapache_core::plane::{add, dot, len as norm, mul, right_of, sub};

fn unit(a: P) -> P {
    plane::unit(a).unwrap_or([1.0, 0.0])
}
pub(crate) fn f32p(p: P) -> [f32; 2] {
    [p[0] as f32, p[1] as f32]
}

fn on_asphalt(c: Color32, alpha: f32) -> Color32 {
    let (a, b) = (lanes_ui::ASPHALT.to_srgba_unmultiplied(), c.to_srgba_unmultiplied());
    let mix = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * alpha).round() as u8;
    Color32::from_rgb(mix(0), mix(1), mix(2))
}

fn rgba(c: Color32, fade: f32) -> [u8; 4] {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    [r, g, b, (a as f32 * fade).round() as u8]
}

fn kerb(mesh: &mut LaneMesh, rim: &[P], colour: [u8; 4]) {
    let inner = junction::offset(rim, EDGE_M);
    let a: Vec<[f32; 2]> = rim.iter().map(|&p| f32p(p)).collect();
    let b: Vec<[f32; 2]> = inner.iter().map(|&p| f32p(p)).collect();
    mesh.strip_keeping(&a, &b, &vec![0.0; a.len()], colour, [0.0, 0.0], true, EDGE_KEEP_PX);
}

#[derive(Default)]
struct Meshes {
    of: std::collections::BTreeMap<(i32, u8), LaneMesh>,
    paths: bool,
}

impl Meshes {
    fn at(&mut self, level: i32, pass: u8) -> &mut LaneMesh {
        self.of.entry((level, if self.paths { pass - PASSES } else { pass })).or_default()
    }
    fn join(self) -> LaneMesh {
        let mut out = LaneMesh::default();
        for ((level, pass), m) in self.of {
            if m.idx.is_empty() {
                continue;
            }
            let base = out.verts.len() as u32;
            out.groups.push((level, pass, out.idx.len() as u32, m.idx.len() as u32));
            out.verts.extend(m.verts);
            out.idx.extend(m.idx.into_iter().map(|i| i + base));
        }
        out
    }
}

/// How a road's cross-section changes along it: each strip edge goes from
/// where `start` has it at the way's first node to where `end` has it at
/// its last; `orig` is where the layout puts it.
struct Trans {
    orig: Vec<f64>,
    start: Vec<f64>,
    end: Vec<f64>,
}

impl Trans {
    fn edge(&self, i: usize, t: f64) -> f64 {
        self.start[i] + (self.end[i] - self.start[i]) * t
    }
}

struct Piece {
    pts: Vec<P>,
    s: Vec<f64>,
    cut_start: bool,
    cut_end: bool,
    start_dir: Option<P>,
    end_dir: Option<P>,
    total: f64,
    trans: Option<std::rc::Rc<Trans>>,
}

impl Piece {
    fn plain(pts: Vec<P>, s: Vec<f64>) -> Piece {
        let total = s.last().copied().unwrap_or(0.0);
        Piece { pts, s, cut_start: false, cut_end: false, start_dir: None, end_dir: None, total, trans: None }
    }

    fn len(&self) -> f64 {
        self.s.last().unwrap_or(&0.0) - self.s.first().unwrap_or(&0.0)
    }

    fn warp(&self, s: f64, x: f64) -> f64 {
        let Some(tr) = &self.trans else {
            return x;
        };
        let t = if self.total > 1e-6 { (s / self.total).clamp(0.0, 1.0) } else { 0.5 };
        let o = &tr.orig;
        let i = o.windows(2).position(|w| x <= w[1]).unwrap_or(o.len().saturating_sub(2)).min(o.len().saturating_sub(2));
        let span = (o[i + 1] - o[i]).max(1e-6);
        let frac = (x - o[i]) / span;
        let (a, b) = (tr.edge(i, t), tr.edge(i + 1, t));
        a + (b - a) * frac
    }

    fn line(&self, x: f64, shift: f64) -> Vec<P> {
        let n = self.pts.len();
        let mut out: Vec<P> = (0..n)
            .map(|k| {
                let xk = self.warp(self.s[k], x) + shift;
                let prev = (k > 0).then(|| unit(sub(self.pts[k], self.pts[k - 1])));
                let next = (k + 1 < n).then(|| unit(sub(self.pts[k + 1], self.pts[k])));
                let r = match (k, prev, next) {
                    (0, _, Some(b)) => match self.start_dir {
                        Some(d) => mul(right_of(d), 1.0 / dot(d, b).max(0.4)),
                        None => right_of(b),
                    },
                    (_, Some(a), None) => match self.end_dir {
                        Some(d) => mul(right_of(d), 1.0 / dot(d, a).max(0.4)),
                        None => right_of(a),
                    },
                    (_, Some(a), Some(b)) => {
                        let m = unit(add(right_of(a), right_of(b)));
                        mul(m, 1.0 / dot(m, right_of(a)).max(0.45))
                    }
                    _ => [0.0, 0.0],
                };
                add(self.pts[k], mul(r, xk))
            })
            .collect();
        if n >= 3 {
            for _ in 0..3 {
                let mut folded = false;
                for k in 0..n - 1 {
                    let base = sub(self.pts[k + 1], self.pts[k]);
                    let seg = sub(out[k + 1], out[k]);
                    if norm(base) > 1e-6 && dot(seg, base) < -1e-6 {
                        folded = true;
                        let fix = if k > 0 && k + 2 < n {
                            plane::line_crossing(out[k - 1], out[k], out[k + 1], out[k + 2])
                                .map(|(t, _)| add(out[k - 1], mul(sub(out[k], out[k - 1]), t)))
                                .unwrap_or_else(|| mul(add(out[k], out[k + 1]), 0.5))
                        } else {
                            mul(add(out[k], out[k + 1]), 0.5)
                        };
                        out[k] = fix;
                        out[k + 1] = fix;
                    }
                }
                if !folded {
                    break;
                }
            }
        }
        let cut = |out: &mut [P], d: P, node: P, order: &mut dyn Iterator<Item = usize>| {
            let ahead = |q: P| dot(sub(q, node), d);
            let mut prev: Option<usize> = None;
            let mut behind = Vec::new();
            for k in order {
                if ahead(out[k]) >= 0.0 {
                    if let Some(j) = prev.filter(|_| !behind.is_empty()) {
                        let (a, b) = (out[j], out[k]);
                        let t = (ahead(a) / (ahead(a) - ahead(b))).clamp(0.0, 1.0);
                        let at = add(a, mul(sub(b, a), t));
                        for &i in &behind {
                            out[i] = at;
                        }
                    }
                    return;
                }
                behind.push(k);
                prev = Some(k);
            }
        };
        if let (Some(d), true) = (self.start_dir, n > 2) {
            cut(&mut out, d, self.pts[0], &mut (1..n - 1));
        }
        if let (Some(d), true) = (self.end_dir, n > 2) {
            cut(&mut out, mul(d, -1.0), self.pts[n - 1], &mut (1..n - 1).rev());
        }
        out
    }

    fn without(&self, gaps: &[(f64, f64)]) -> Vec<Piece> {
        let (a0, b0) = (self.s[0], *self.s.last().unwrap());
        let mut keep = vec![(a0, b0)];
        for &(g0, g1) in gaps {
            keep = keep.into_iter().flat_map(|(a, b)| [(a, b.min(g0)), (a.max(g1), b)]).filter(|(a, b)| b - a > 0.05).collect();
        }
        keep.into_iter()
            .filter_map(|(a, b)| {
                let mut pts = vec![self.at(a)];
                let mut s = vec![a];
                for k in 0..self.pts.len() {
                    if self.s[k] > a + 1e-6 && self.s[k] < b - 1e-6 {
                        pts.push(self.pts[k]);
                        s.push(self.s[k]);
                    }
                }
                pts.push(self.at(b));
                s.push(b);
                (pts.len() >= 2).then_some(Piece {
                    pts,
                    s,
                    cut_start: if a > a0 + 1e-6 { false } else { self.cut_start },
                    cut_end: if b < b0 - 1e-6 { false } else { self.cut_end },
                    start_dir: if a > a0 + 1e-6 { None } else { self.start_dir },
                    end_dir: if b < b0 - 1e-6 { None } else { self.end_dir },
                    total: self.total,
                    trans: self.trans.clone(),
                })
            })
            .collect()
    }

    fn at(&self, s: f64) -> P {
        self.at_dir(s).0
    }

    fn at_dir(&self, s: f64) -> (P, P) {
        plane::at_distance(&self.pts, &self.s, s)
    }

    fn densified(mut self, step: f64) -> Piece {
        if self.trans.is_none() {
            return self;
        }
        let mut pts = vec![self.pts[0]];
        let mut s = vec![self.s[0]];
        for k in 0..self.pts.len() - 1 {
            let (s0, s1) = (self.s[k], self.s[k + 1]);
            let m = ((s1 - s0) / step).ceil().max(1.0) as usize;
            for i in 1..m {
                let t = i as f64 / m as f64;
                pts.push(add(self.pts[k], mul(sub(self.pts[k + 1], self.pts[k]), t)));
                s.push(s0 + (s1 - s0) * t);
            }
            pts.push(self.pts[k + 1]);
            s.push(s1);
        }
        self.pts = pts;
        self.s = s;
        self
    }
}

#[derive(Clone, Copy)]
struct EndFlare {
    at_end: bool,
    side: usize,
    delta: f64,
}

#[allow(clippy::too_many_arguments)]
fn draw_end_flare(
    meshes: &mut Meshes,
    level: i32,
    p: &Piece,
    s_lo: f64,
    s_hi: f64,
    at_end: bool,
    side: usize,
    delta: f64,
    x_in: f64,
    sh: f64,
    fade: f32,
    white: [u8; 4],
    draw_opening_dash: bool,
) {
    let fl_len = (s_hi - s_lo).max(1e-6);
    let steps = 16usize;
    let mut stations: Vec<f64> = (0..=steps).map(|i| s_lo + fl_len * (i as f64 / steps as f64)).collect();
    for &sv in &p.s {
        if sv > s_lo + 1e-4 && sv < s_hi - 1e-4 {
            stations.push(sv);
        }
    }
    stations.sort_by(|a, b| a.total_cmp(b));
    stations.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    if stations.len() < 2 {
        return;
    }
    let last_idx = stations.len() - 1;
    let mut outer_pts: Vec<P> = Vec::with_capacity(stations.len());
    let mut ov_pts: Vec<[f32; 2]> = Vec::with_capacity(stations.len());
    let x_ov = if side == 0 { x_in + 0.05 } else { x_in - 0.05 };
    for (idx, &si) in stations.iter().enumerate() {
        let u = if at_end { ((si - s_lo) / fl_len).clamp(0.0, 1.0) } else { ((s_hi - si) / fl_len).clamp(0.0, 1.0) };
        let ease = u * u * (3.0 - 2.0 * u);
        let (at, t) = p.at_dir(si);
        let r = if at_end && idx == last_idx {
            p.end_dir.map_or_else(|| right_of(t), |d| mul(right_of(d), 1.0 / dot(d, t).max(0.4)))
        } else if !at_end && idx == 0 {
            p.start_dir.map_or_else(|| right_of(t), |d| mul(right_of(d), 1.0 / dot(d, t).max(0.4)))
        } else {
            right_of(t)
        };
        let x_out = if side == 0 { x_in - delta * ease } else { x_in + delta * ease };
        outer_pts.push(add(at, mul(r, x_out + sh)));
        ov_pts.push(f32p(add(at, mul(r, x_ov + sh))));
    }
    let curb_inner = junction::offset(&outer_pts, if side == 0 { -EDGE_M } else { EDGE_M });
    let out_f: Vec<[f32; 2]> = outer_pts.iter().map(|&q| f32p(q)).collect();
    let in_f: Vec<[f32; 2]> = curb_inner.iter().map(|&q| f32p(q)).collect();
    let zeros = vec![0.0f32; out_f.len()];
    let asphalt = rgba(lanes_ui::ASPHALT, fade);
    if side == 0 {
        meshes.at(level, ASPHALT).strip(&out_f, &ov_pts, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, INNER).strip(&in_f, &ov_pts, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, EDGE).strip_keeping(&out_f, &in_f, &zeros, white, [0.0; 2], true, EDGE_KEEP_PX);
    } else {
        meshes.at(level, ASPHALT).strip(&ov_pts, &out_f, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, INNER).strip(&ov_pts, &in_f, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, EDGE).strip_keeping(&in_f, &out_f, &zeros, white, [0.0; 2], true, EDGE_KEEP_PX);
    }
    if draw_opening_dash {
        let (d_lo, d_hi) = if at_end { (s_lo + 0.25 * fl_len, s_hi) } else { (s_lo, s_hi - 0.25 * fl_len) };
        if d_hi > d_lo + 0.3 {
            for q in p.without(&[(f64::MIN, d_lo), (d_hi, f64::MAX)]) {
                line(meshes.at(level, MARK), &q, x_in, sh, LINE_M, white, [1.5, 1.5]);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn strip(m: &mut LaneMesh, p: &Piece, x0: f64, x1: f64, shift: f64, color: [u8; 4], dash: [f32; 2], soft: bool) {
    let a: Vec<[f32; 2]> = p.line(x0, shift).into_iter().map(f32p).collect();
    let b: Vec<[f32; 2]> = p.line(x1, shift).into_iter().map(f32p).collect();
    let s: Vec<f32> = p.s.iter().map(|&v| v as f32).collect();
    m.strip(&a, &b, &s, color, dash, soft);
}

fn edge(m: &mut LaneMesh, p: &Piece, x0: f64, x1: f64, shift: f64, color: [u8; 4]) {
    let a: Vec<[f32; 2]> = p.line(x0, shift).into_iter().map(f32p).collect();
    let b: Vec<[f32; 2]> = p.line(x1, shift).into_iter().map(f32p).collect();
    m.strip_keeping(&a, &b, &vec![0.0; a.len()], color, [0.0; 2], true, EDGE_KEEP_PX);
}

fn line(m: &mut LaneMesh, p: &Piece, x: f64, shift: f64, w: f64, color: [u8; 4], dash: [f32; 2]) {
    strip(m, p, x - w / 2.0, x + w / 2.0, shift, color, dash, true);
}

fn bbox(pts: &[P]) -> [f64; 4] {
    pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

fn edge_dist(p: P, poly: &[P]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| plane::segment_distance(p, poly[i], poly[(i + 1) % n])).fold(f64::MAX, f64::min)
}

#[cfg(test)]
fn outside(line: &[P], polys: &[&[P]]) -> Vec<Vec<P>> {
    outside_by(line, polys, &|_| false)
}

fn outside_by(line: &[P], polys: &[&[P]], covered: &dyn Fn(P) -> bool) -> Vec<Vec<P>> {
    let b = bbox(line);
    let polys: Vec<&[P]> = polys.iter().copied().filter(|p| overlaps(bbox(p), b)).collect();
    let mut out: Vec<Vec<P>> = vec![Vec::new()];
    for (k, w) in line.windows(2).enumerate() {
        let n = (norm(sub(w[1], w[0])) / 0.25).ceil().max(1.0) as usize;
        for i in (if k == 0 { 0 } else { 1 })..=n {
            let p = add(w[0], mul(sub(w[1], w[0]), i as f64 / n as f64));
            if polys.iter().any(|poly| plane::ring_contains(poly, p) && edge_dist(p, poly) > 0.05) || covered(p) {
                if !out.last().unwrap().is_empty() {
                    out.push(Vec::new());
                }
                continue;
            }
            let cur = out.last_mut().unwrap();
            if i > 1 && cur.len() >= 2 {
                cur.pop();
            }
            cur.push(p);
        }
    }
    out.into_iter().filter(|r| r.len() >= 2).collect()
}

type LaneAt = (&'static str, usize, f64, f64);

fn lanes_at(layout: &(Vec<Strip>, Vec<f64>), a: ArmRef, incoming: bool) -> Vec<LaneAt> {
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

type Guides = Vec<(ArmRef, f64, ArmRef, f64, Vec<(f64, f64, Across)>)>;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Across {
    Connection,
    ByChanging,
}

fn movements(ds: &DataSet, roads: &[Road], layouts: &[Option<(Vec<Strip>, Vec<f64>)>], nodes: &[NodeIdx], arms: &[ArmRef], cuts: &FxHashMap<ArmRef, f64>) -> Guides {
    use mapache_mod_lanes::connectivity::{self, LaneId};
    let mut out = Vec::new();
    let cut = |a: &ArmRef| cuts.get(a).copied().filter(|c| c.is_finite());
    let bw_mid = |layout: &(Vec<Strip>, Vec<f64>)| -> Option<f64> {
        let (strips, edges) = layout;
        strips.iter().enumerate().find_map(|(k, s)| matches!(*s, Strip::Lane("both_ways", _)).then(|| (edges[k] + edges[k + 1]) / 2.0))
    };
    let mid = |x: &LaneAt| (x.2 + x.3) / 2.0;
    let at_arm = |a: ArmRef| -> Option<(Vec<Strip>, Vec<f64>)> {
        let (strips, edges) = layouts[a.r].as_ref()?;
        Some((strips.clone(), roads[a.r].edges_at(edges, roads[a.r].s[a.k])))
    };
    let explicit = connectivity::at_cluster(ds, nodes);
    if explicit.is_empty() {
        return out;
    }
    for (from_way, to_way, value) in explicit {
        let Ok(links) = connectivity::parse(&value) else { continue };
        let Some(&a) = arms.iter().find(|a| {
            roads[a.r].way == from_way
                && at_arm(**a).is_some_and(|la| !lanes_at(&la, **a, true).is_empty() || bw_mid(&la).is_some())
        }) else {
            continue;
        };
        let Some(&b) = arms.iter().find(|b| {
            roads[b.r].way == to_way
                && at_arm(**b).is_some_and(|lb| !lanes_at(&lb, **b, false).is_empty() || bw_mid(&lb).is_some())
        }) else {
            continue;
        };
        let (Some(la), Some(lb), Some(ca), Some(cb)) = (at_arm(a), at_arm(b), cut(&a), cut(&b)) else { continue };
        let (la, lb) = (&la, &lb);
        let ins = lanes_at(la, a, true);
        let outs = lanes_at(lb, b, false);
        let mut lines = Vec::new();
        for (f, tos) in links {
            let Some(xf) = (match f {
                LaneId::N(k) => ins.get(k as usize - 1).map(mid),
                LaneId::Bw => bw_mid(la),
            }) else {
                continue;
            };
            for (t, maybe) in tos {
                let Some(xt) = (match t {
                    LaneId::N(k) => outs.get(k as usize - 1).map(mid),
                    LaneId::Bw => bw_mid(lb),
                }) else {
                    continue;
                };
                lines.push((xf, xt, if maybe { Across::ByChanging } else { Across::Connection }));
            }
        }
        if !lines.is_empty() {
            out.push((a, ca, b, cb, lines));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn across(m: &mut LaneMesh, pa: P, ua: P, pb: P, ub: P, width: f64, color: [u8; 4], dash: [f32; 2]) {
    let w = sub(pb, pa);
    let den = ua[0] * ub[1] - ua[1] * ub[0];
    let t = if den.abs() > 1e-6 { (w[0] * ub[1] - w[1] * ub[0]) / den } else { -1.0 };
    let ctrl = if t > 0.0 && t < norm(w) { add(pa, mul(ua, t)) } else { mul(add(pa, pb), 0.5) };
    let pts: Vec<P> = (0..=16).map(|k| plane::bezier2(pa, ctrl, pb, k as f64 / 16.0)).collect();
    let curve = Piece::plain(pts.clone(), plane::cumulative(&pts));
    line(m, &curve, 0.0, 0.0, width, color, dash);
}

struct Road<'a> {
    way: WayIdx,
    nodes: &'a [NodeIdx],
    pts: Vec<P>,
    s: Vec<f64>,
    lanes: Option<&'a (Lanes, f32, f32)>,
    x_left: f64,
    x_right: f64,
    cw_left: f64,
    cw_right: f64,
    shift: f64,
    level: i32,
    ends: Option<std::rc::Rc<Trans>>,
}

impl Road<'_> {
    fn t_at(&self, s: f64) -> f64 {
        let total = self.s.last().copied().unwrap_or(0.0);
        if total > 1e-6 { (s / total).clamp(0.0, 1.0) } else { 0.5 }
    }

    /// Its outer edges at `s` along it: `width:start` and `width:end` make them move.
    fn lr_at(&self, s: f64) -> (f64, f64) {
        match &self.ends {
            Some(tr) => {
                let t = self.t_at(s);
                (tr.edge(0, t), tr.edge(tr.orig.len() - 1, t))
            }
            None => (self.x_left, self.x_right),
        }
    }

    /// Its strip edges at `s` along it, from the layout's `edges`.
    fn edges_at(&self, edges: &[f64], s: f64) -> Vec<f64> {
        match &self.ends {
            Some(tr) if tr.orig.len() == edges.len() => {
                let t = self.t_at(s);
                (0..edges.len()).map(|i| tr.edge(i, t)).collect()
            }
            _ => edges.to_vec(),
        }
    }

    /// How far it reaches from its line, at its widest.
    fn reach(&self) -> f64 {
        let (l0, r0) = self.lr_at(0.0);
        let (l1, r1) = self.lr_at(f64::MAX);
        (-l0).max(r0).max(-l1).max(r1).max(-self.x_left).max(self.x_right) + self.shift.abs()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct ArmRef {
    r: usize,
    k: usize,
    dir: i8,
}

type ArmPath = (Vec<P>, NodeIdx, Vec<(usize, f64, f64)>);

fn pair_across(xa: &[(f64, f64, i8)], xb: &[((f64, f64), i8, (f64, f64))], sa: f64) -> Vec<((f64, f64), (f64, f64))> {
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

pub fn build(input: &Input) -> Built {
    let mut meshes = Meshes::default();
    let mut icons = Vec::new();
    let (paths, roads): (Vec<&RoadIn>, Vec<&RoadIn>) = input.roads.iter().partition(|r| mapache_mod_lanes::is_cycle_path(input.ds, r.way));
    meshes.paths = true;
    build_ways(input, &paths, &mut meshes, &mut icons);
    meshes.paths = false;
    build_ways(input, &roads, &mut meshes, &mut icons);
    Built { mesh: meshes.join(), icons }
}

/// The strip edges at a way's two ends when `width:start` or `width:end`
/// gives one of them a width of its own, in the frame of the layout at the
/// way's usual width (`default_m`) and its centre shift.
fn width_ends(ds: &DataSet, w: WayIdx, l: &Lanes, default_m: f32, k: f64) -> Option<std::rc::Rc<Trans>> {
    let at = [0, 1].map(|end| mapache_mod_lanes::lane_width_at_end(ds, w, l, end));
    if at.iter().all(Option::is_none) {
        return None;
    }
    let shift0 = lanes_ui::centre_shift(l, default_m);
    let edges_with = |m: f32| -> Vec<f64> {
        let moved = lanes_ui::centre_shift(l, m) - shift0;
        lanes_ui::laid(l, m).1.iter().map(|&x| (x + moved) as f64 * k).collect()
    };
    let orig = edges_with(default_m);
    if orig.len() < 2 {
        return None;
    }
    let [start, end] = at.map(|m| m.map_or_else(|| orig.clone(), &edges_with));
    let differs = |e: &[f64]| e.iter().zip(&orig).any(|(a, b)| (a - b).abs() > 1e-3 * k);
    (differs(&start) || differs(&end)).then(|| std::rc::Rc::new(Trans { orig, start, end }))
}

fn build_ways(input: &Input, ways: &[&RoadIn], meshes: &mut Meshes, icons: &mut Vec<Icon>) {
    let ds = input.ds;
    let dash = dash_of(meshes.paths);
    let Some(first) = ways.iter().find_map(|r| ds.way(r.way).nodes.first().copied()) else { return };
    let k = 1.0 / geo::ground_scale(ds.coord(first).lat());
    let local = |n: NodeIdx| {
        let e = ds.coord(n).project();
        [e.x - input.origin.x, e.y - input.origin.y]
    };
    let roads: Vec<Road> = ways
        .iter()
        .map(|ri| {
            let w = ri.way;
            let nodes = &ds.way(w).nodes[..];
            let pts: Vec<P> = nodes.iter().map(|&n| local(n)).collect();
            let s = plane::cumulative(&pts);
            let (x_left, x_right, cw_left, cw_right) = match &ri.lanes {
                Some((l, dm, _)) => {
                    let (strips, edges) = lanes_ui::laid(l, *dm);
                    let xl = edges.first().copied().unwrap_or(0.0) as f64 * k;
                    let xr = edges.last().copied().unwrap_or(0.0) as f64 * k;
                    let mut cl = f64::INFINITY;
                    let mut cr = f64::NEG_INFINITY;
                    for (idx, strip_item) in strips.iter().enumerate() {
                        let (e0, e1) = (edges[idx] as f64 * k, edges[idx + 1] as f64 * k);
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
                    let half = mapache_mod_lanes::lane_width(ds, w, 2) as f64 * k;
                    (-half, half, -half, half)
                }
            };
            let shift = ri.lanes.as_ref().map_or(0.0, |(l, dm, _)| lanes_ui::centre_shift(l, *dm) as f64 * k);
            let ends = ri.lanes.as_ref().and_then(|(l, dm, _)| width_ends(ds, w, l, *dm, k));
            Road { way: w, nodes, pts, s, lanes: ri.lanes.as_ref(), x_left, x_right, cw_left, cw_right, shift, level: crate::map::level(ds, w), ends }
        })
        .collect();

    let layouts: Vec<Option<(Vec<Strip>, Vec<f64>)>> = roads
        .iter()
        .map(|road| {
            let (l, default_m, _) = road.lanes?;
            let (strips, edges) = lanes_ui::laid(l, *default_m);
            Some((strips, edges.iter().map(|&e| e as f64 * k).collect()))
        })
        .collect();
    let edges_at_join = |mine: ArmRef, other: ArmRef| -> (f64, f64) {
        let (road, o) = (&roads[mine.r], &roads[other.r]);
        let (rl, rr) = road.lr_at(road.s[mine.k]);
        let (oxl, oxr) = o.lr_at(o.s[other.k]);
        let (ol, or) = if other.dir == -mine.dir {
            (oxl + o.shift, oxr + o.shift)
        } else {
            (-(oxr + o.shift), -(oxl + o.shift))
        };
        (rl + road.shift - ol, or - (rr + road.shift))
    };
    let lane_slack = 0.35 * k;
    let lanes_line_up = |mine: ArmRef, other: ArmRef| -> bool {
        let transition = |r: usize| roads[r].lanes.is_some_and(|(l, ..)| l.placement_transition);
        if transition(mine.r) || transition(other.r) {
            return false;
        }
        let bounds = |a: ArmRef, sign: f64| -> Vec<f64> {
            let r = a.r;
            let Some((strips, edges)) = &layouts[r] else { return Vec::new() };
            let edges = roads[r].edges_at(edges, roads[r].s[a.k]);
            let mut out: Vec<f64> = Vec::new();
            for (j, st) in strips.iter().enumerate() {
                if matches!(st, Strip::Lane(..)) {
                    out.push(sign * (edges[j] + roads[r].shift));
                    out.push(sign * (edges[j + 1] + roads[r].shift));
                }
            }
            out
        };
        let mine_b = bounds(mine, 1.0);
        let other_b = bounds(other, if other.dir == -mine.dir { 1.0 } else { -1.0 });
        !mine_b.is_empty() && mine_b.iter().all(|&x| other_b.iter().any(|&y| (x - y).abs() <= lane_slack))
    };
    let kinds = |a: ArmRef| -> Vec<(f64, f64, u8, i8)> {
        let r = a.r;
        let (Some((strips, edges)), Some((l, ..))) = (&layouts[r], roads[r].lanes) else { return Vec::new() };
        let edges = roads[r].edges_at(edges, roads[r].s[a.k]);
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
    };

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
    let halves = |a: ArmRef, from_node: f64| -> (f64, f64) {
        let road = &roads[a.r];
        let (xl, xr) = road.lr_at(road.s[a.k] + a.dir as f64 * from_node);
        let (l, r) = (-xl - road.shift, xr + road.shift);
        let (left, right) = if a.dir > 0 { (l, r) } else { (r, l) };
        (left.max(0.1), right.max(0.1))
    };
    let class_radius = |w: WayIdx| -> f64 {
        match ds.tag(Prim::Way(w), "highway") {
            Some("motorway" | "motorway_link" | "trunk" | "trunk_link") => 3.0,
            Some("primary" | "primary_link" | "secondary" | "secondary_link") => 2.2,
            Some("tertiary" | "tertiary_link") => 1.8,
            _ => 1.2,
        }
    };

    let mut tapers: FxHashMap<ArmRef, (junction::Taper, ArmRef)> = FxHashMap::default();
    for (&n, arms) in &at {
        let laned: Vec<ArmRef> = arms.iter().copied().filter(|a| roads[a.r].lanes.is_some()).collect();
        if laned.len() < 3 {
            continue;
        }
        let geo: Vec<Arm> = laned
            .iter()
            .map(|&a| {
                let road = &roads[a.r];
                let mut line = vec![road.pts[a.k]];
                let mut j = a.k as isize + a.dir as isize;
                while j >= 0 && (j as usize) < road.pts.len() {
                    line.push(road.pts[j as usize]);
                    if (road.s[j as usize] - road.s[a.k]).abs() > 150.0 {
                        break;
                    }
                    j += a.dir as isize;
                }
                let (left, right) = halves(a, 0.0);
                Arm { line, left, right }
            })
            .collect();
        let radius = laned.iter().map(|a| class_radius(roads[a.r].way)).fold(1.0f64, f64::max) * k;
        let found: Vec<(ArmRef, junction::Taper)> = laned.iter().zip(junction::tapers(&geo, radius, EDGE_M + 0.05)).filter_map(|(&a, t)| Some((a, t?))).collect();
        let rest: Vec<ArmRef> = laned.iter().copied().filter(|a| !found.iter().any(|(t, _)| t == a)).collect();
        let meet = |mine: ArmRef, other: ArmRef| {
            let (dl, dr) = edges_at_join(mine, other);
            (dl.abs() <= lane_slack && dr.abs() <= lane_slack) || (lanes_line_up(mine, other) && dl >= -lane_slack && dr >= -lane_slack)
        };
        if found.is_empty() || (rest.len() < 3 && !(rest.len() == 2 && (meet(rest[0], rest[1]) || meet(rest[1], rest[0])))) {
            continue;
        }
        for (a, t) in found {
            if std::env::var_os("MAPACHE_JUNCTION_DUMP").is_some_and(|v| !v.is_empty()) {
                eprintln!("taper at {:?}: way {:?} cut {:.1}", ds.osm_id(Prim::Node(n)), ds.osm_id(Prim::Way(roads[a.r].way)), t.cut);
            }
            let from = laned[t.from];
            tapers.insert(a, (t, from));
        }
    }
    let in_junction = |a: &ArmRef| roads[a.r].lanes.is_some() && !tapers.contains_key(a);
    let laned_count = |arms: &[ArmRef]| arms.iter().filter(|a| in_junction(a)).count();
    let junctions: FxHashSet<NodeIdx> = at
        .iter()
        .filter(|(_, a)| laned_count(a) >= 3)
        .map(|(&n, _)| n)
        .collect();

    let mut untagged_openings: Vec<Vec<(f64, f64, usize)>> = vec![Vec::new(); roads.len()];
    let untagged_half_width = |w: WayIdx| -> f64 {
        match ds.tag(Prim::Way(w), "highway") {
            Some("cycleway") => 1.0 * k,
            Some("service" | "track") => 2.0 * k,
            Some("living_street" | "residential" | "unclassified") => 3.0 * k,
            Some("tertiary" | "tertiary_link" | "secondary" | "secondary_link" | "primary" | "primary_link" | "trunk" | "motorway") => 4.0 * k,
            _ => 2.5 * k,
        }
    };
    for (&n, arms) in &at {
        if junctions.contains(&n) {
            continue;
        }
        let laned_arms: Vec<ArmRef> = arms.iter().copied().filter(|a| roads[a.r].lanes.is_some()).collect();
        let untagged_arms: Vec<ArmRef> = arms.iter().copied().filter(|a| roads[a.r].lanes.is_none()).collect();
        if laned_arms.is_empty() || untagged_arms.is_empty() {
            continue;
        }
        let mut seen_road: FxHashSet<(usize, usize)> = FxHashSet::default();
        for la in laned_arms {
            if !seen_road.insert((la.r, la.k)) {
                continue;
            }
            let road = &roads[la.r];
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
                let uroad = &roads[ua.r];
                let du = unit(sub(uroad.pts[(ua.k as isize + ua.dir as isize) as usize], uroad.pts[ua.k]));
                let lat = dot(right_vec, du);
                if lat.abs() < 0.25 {
                    continue;
                }
                let side = if lat > 0.0 { 1 } else { 0 };
                let hw = untagged_half_width(uroad.way) / lat.abs().clamp(0.55, 1.0);
                untagged_openings[la.r].push((s_here - hw, s_here + hw, side));
            }
        }
    }

    let goes_on = |n: NodeIdx, back: ArmRef| -> Option<ArmRef> {
        let v = at.get(&n)?;
        let laned: Vec<ArmRef> = v.iter().copied().filter(in_junction).collect();
        match laned[..] {
            [a, b] if a == back => Some(b),
            [a, b] if b == back => Some(a),
            _ => None,
        }
    };
    let walk = |a: ArmRef| -> ArmPath {
        let mut segs: Vec<(usize, f64, f64)> = Vec::new();
        let mut cur = a;
        let mut line = vec![roads[a.r].pts[a.k]];
        let mut end = roads[a.r].nodes[a.k];
        let mut run = 0.0;
        for _ in 0..64 {
            let road = &roads[cur.r];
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
                if junctions.contains(&end) || run > 120.0 {
                    return (line, end, segs);
                }
            }
            let k_idx = j.clamp(0, road.pts.len() as isize - 1) as usize;
            let back = ArmRef { r: cur.r, k: k_idx, dir: -cur.dir };
            let Some(next) = goes_on(road.nodes[k_idx], back) else { break };
            if next == a {
                break;
            }
            cur = next;
        }
        (line, end, segs)
    };
    let mut paths: FxHashMap<ArmRef, ArmPath> = FxHashMap::default();
    let relevant: FxHashSet<NodeIdx> = match &input.own {
        None => junctions.clone(),
        Some((own, area)) => {
            let inside = |n: NodeIdx| {
                let e = ds.coord(n).project();
                e.x >= area[0] && e.y >= area[1] && e.x < area[2] && e.y < area[3]
            };
            junctions.iter().copied().filter(|&n| inside(n) || at[&n].iter().any(|a| own.contains(&roads[a.r].way))).collect()
        }
    };
    for &n in &relevant {
        for &a in at[&n].iter().filter(|a| in_junction(a)) {
            paths.entry(a).or_insert_with(|| walk(a));
        }
    }
    let arm_path = |a: ArmRef| &paths[&a];
    let arm_line = |a: ArmRef| -> (&[P], NodeIdx) {
        let p = &paths[&a];
        (&p.0, p.1)
    };
    let arm = |a: ArmRef, from_node: f64| -> Arm {
        let (left, right) = halves(a, from_node);
        Arm { line: arm_line(a).0.to_vec(), left, right }
    };

    let groups: Vec<Vec<NodeIdx>> = relevant.iter().map(|&n| vec![n]).collect();
    let mut cuts: FxHashMap<ArmRef, f64> = FxHashMap::default();
    let mut through_at: FxHashMap<NodeIdx, Vec<WayIdx>> = FxHashMap::default();
    let mut shapes: Vec<(&Vec<NodeIdx>, Vec<ArmRef>, junction::Shape)> = Vec::new();
    for nodes in &groups {
        let arms: Vec<ArmRef> = nodes.iter().flat_map(|n| at[n].iter().copied().filter(|a| in_junction(a))).collect();
        let radius = arms.iter().map(|a| class_radius(roads[a.r].way)).fold(1.0f64, f64::max) * k;
        let mut shape = junction::shape_with_radius(&arms.iter().map(|&a| arm(a, 0.0)).collect::<Vec<_>>(), radius);
        if arms.iter().any(|a| roads[a.r].ends.is_some()) && shape.cuts.len() == arms.len() {
            let at_cuts: Vec<Arm> = arms.iter().zip(&shape.cuts).map(|(&a, &c)| arm(a, if c.is_finite() { c.max(0.0) } else { 0.0 })).collect();
            shape = junction::shape_with_radius(&at_cuts, radius);
        }
        if std::env::var_os("MAPACHE_JUNCTION_DUMP").is_some_and(|v| !v.is_empty()) {
            let ids: Vec<String> = nodes.iter().map(|&n| format!("{:?}", ds.osm_id(mapache_core::Prim::Node(n)))).collect();
            eprintln!("junction {ids:?}");
            for &a in &arms {
                eprintln!("  arm {:?} dir {} {:?}", ds.osm_id(mapache_core::Prim::Way(roads[a.r].way)), a.dir, arm(a, 0.0));
            }
            eprintln!("  shape {shape:?}");
        }
        if shape.outline.len() >= 3 {
            for (j, &a) in arms.iter().enumerate() {
                cuts.insert(a, shape.cuts[j]);
            }
        }
        shapes.push((nodes, arms, shape));
    }
    let mut gaps_of: Vec<Vec<(f64, f64)>> = vec![Vec::new(); roads.len()];
    for (&a, &c) in &cuts {
        let (_, _, segs) = arm_path(a);
        let mut left = c;
        for (i, &(r, s0, s1)) in segs.iter().enumerate() {
            if left <= 0.0 {
                break;
            }
            let d = (s1 - s0).abs().min(left);
            let to = if s1 >= s0 { s0 + d } else { s0 - d };
            gaps_of[r].push((s0.min(to), s0.max(to)));
            left -= d;
            if left <= 1e-6
                && (to - s1).abs() <= 1e-6
                && let Some(&(r2, t0, _)) = segs.get(i + 1)
                && (r2 != r || (t0 - s1).abs() > 1e-6)
            {
                gaps_of[r2].push((t0, t0));
            }
        }
    }

    for (a, (t, _)) in &tapers {
        let s = roads[a.r].s[a.k];
        gaps_of[a.r].push(if a.dir > 0 { (s, s + t.cut) } else { (s - t.cut, s) });
    }

    let road_boxes: Vec<[f64; 4]> = roads
        .iter()
        .map(|r| {
            let b = bbox(&r.pts);
            let m = r.reach();
            [b[0] - m, b[1] - m, b[2] + m, b[3] + m]
        })
        .collect();
    let near_runs = |b: [f64; 4]| -> Vec<(usize, Vec<P>, f64)> {
        let mut out = Vec::new();
        for (r, road) in roads.iter().enumerate() {
            if road.lanes.is_none() || !overlaps(road_boxes[r], b) {
                continue;
            }
            let m = road.reach();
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
    };
    let on_road = |p: P, near: &[(usize, Vec<P>, f64)]| {
        near.iter().any(|(r, pts, s0)| {
            let road = &roads[*r];
            let sl = junction::project(pts, p);
            let (q, d) = junction::along(pts, sl);
            let s = s0 + sl;
            let x = right_of(d)[0] * (p[0] - q[0]) + right_of(d)[1] * (p[1] - q[1]) - road.shift;
            let (xl, xr) = road.lr_at(s);
            x > xl + 0.3 && x < xr - 0.3 && s > 0.0 && s < *road.s.last().unwrap() && !gaps_of[*r].iter().any(|g| s > g.0 - 0.05 && s < g.1 + 0.05)
        })
    };
    let through_of = |n: NodeIdx| input.memo.borrow_mut().through.entry(n).or_insert_with(|| mapache_mod_lanes::connectivity::through(ds, n)).clone();
    let end_at = |a: ArmRef, c: f64, x: f64| -> P {
        let (line, _) = arm_line(a);
        let (p, d_out) = junction::along(line, c);
        let d_way = mul(d_out, a.dir as f64);
        add(p, mul(right_of(d_way), x + roads[a.r].shift))
    };
    let boxes: Vec<[f64; 4]> = shapes.iter().map(|(.., sh)| bbox(&sh.outline)).collect();
    for (gi, (nodes, arms, shape)) in shapes.iter().enumerate() {
        let (nodes, arms) = (*nodes, arms.clone());
        let mine = input.own.as_ref().is_none_or(|(_, area)| {
            let e = ds.coord(*nodes.iter().min().unwrap()).project();
            e.x >= area[0] && e.y >= area[1] && e.x < area[2] && e.y < area[3]
        });
        if !mine {
            for &n in nodes {
                through_at.insert(n, through_of(n));
            }
            continue;
        }
        if shape.outline.len() < 3 {
            continue;
        }
        let level = arms.iter().map(|a| roads[a.r].level).max().unwrap_or(0);
        let fade = arms.iter().filter_map(|a| roads[a.r].lanes.map(|l| l.2)).fold(0.0f32, f32::max);
        if fade <= 0.0 {
            continue;
        }
        let pts: Vec<[f32; 2]> = shape.outline.iter().map(|&p| f32p(p)).collect();
        let tris = mapache_core::plane::triangulate(&[&shape.outline]);
        let ground = if meshes.paths { on_asphalt(input.look.bike, 0.85) } else { lanes_ui::ASPHALT };
        meshes.at(level, INNER).triangles(&pts, &tris, rgba(ground, fade));
        for patch in &shape.patches {
            let pts: Vec<[f32; 2]> = patch.iter().map(|&p| f32p(p)).collect();
            meshes.at(level, INNER).fan(&pts, rgba(ground, fade));
        }
        for (j, &a) in arms.iter().enumerate() {
            let c = shape.cuts[j];
            if !c.is_finite() || c < 0.0 {
                continue;
            }
            let (line, _) = arm_line(a);
            let am = arm(a, c);
            let end = |s: f64| {
                let (p, d) = junction::along(line, s);
                [f32p(add(p, mul(right_of(d), -am.left))), f32p(add(p, mul(right_of(d), am.right)))]
            };
            let ([l0, r0], [l1, r1]) = (end(c), end(c + 0.06));
            meshes.at(level, ASPHALT).fan(&[l0, r0, r1, l1], rgba(lanes_ui::ASPHALT, fade));
        }
        let others: Vec<&[P]> = (0..shapes.len()).filter(|&o| o != gi && overlaps(boxes[o], boxes[gi]) && shapes[o].2.outline.len() >= 3).map(|o| &shapes[o].2.outline[..]).collect();
        let rims: Vec<Vec<P>> = shape
            .rims
            .iter()
            .flat_map(|r| {
                let b = bbox(r);
                let near = near_runs(b);
                outside_by(r, &others, &|p| on_road(p, &near))
            })
            .collect();
        let untagged_rays: Vec<(P, P, f64)> = nodes
            .iter()
            .flat_map(|n| at[n].iter().copied().filter(|a| roads[a.r].lanes.is_none()))
            .map(|ua| {
                let ur = &roads[ua.r];
                let p0 = ur.pts[ua.k];
                let du = unit(sub(ur.pts[(ua.k as isize + ua.dir as isize) as usize], p0));
                (p0, du, untagged_half_width(ur.way))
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
        let colour = |kind: u8| if kind == 0 { rgba(on_asphalt(input.look.bus, 0.75), fade) } else { rgba(on_asphalt(input.look.bike, 0.85), fade) };
        let go_on = |meshes: &mut Meshes, a: ArmRef, b: ArmRef| {
            let (ca, cb) = (cuts[&a], cuts[&b]);
            let same = a.dir == -b.dir;
            let (sa, sb) = (roads[a.r].shift, roads[b.r].shift);
            for kind in [0u8, 1] {
                let xa: Vec<(f64, f64, i8)> = kinds(a).into_iter().filter(|x| x.2 == kind).map(|x| (x.0, x.1, x.3)).collect();
                let xb: Vec<((f64, f64), i8, (f64, f64))> = kinds(b)
                    .into_iter()
                    .filter(|x| x.2 == kind)
                    .map(|x| if same { ((x.0 + sb, x.1 + sb), x.3, (x.0, x.1)) } else { ((-x.1 - sb, -x.0 - sb), -x.3, (x.0, x.1)) })
                    .collect();
                let pairs = pair_across(&xa, &xb, sa);
                let pass = if kind == 0 { BUS_ACROSS } else { COLOUR };
                let way_dir = |arm: ArmRef| {
                    let pts = &roads[arm.r].pts;
                    let kk = arm.k;
                    if arm.dir > 0 { unit(sub(pts[kk + 1], pts[kk])) } else { unit(sub(pts[kk], pts[kk - 1])) }
                };
                let node = roads[a.r].pts[a.k];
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
                        let road = &roads[arm.r];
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
        };
        let mut paired: FxHashSet<ArmRef> = FxHashSet::default();
        for &n in nodes {
            let thr = through_of(n);
            let pair: Vec<ArmRef> = arms.iter().copied().filter(|a| roads[a.r].nodes[a.k] == n && thr.contains(&roads[a.r].way)).collect();
            if let [a, b] = pair[..] {
                go_on(meshes, a, b);
                let (ca, cb) = (cuts[&a], cuts[&b]);
                let same = a.dir == -b.dir;
                let ring = |r: usize| mapache_mod_lanes::is_ring(ds, roads[r].way);
                let all_oneway = arms.iter().all(|x| roads[x.r].lanes.is_some_and(|l| l.0.oneway != 0));
                if let (true, Some((sa, ea)), Some((sb, eb))) = ((ring(a.r) && ring(b.r)) || (arms.len() == 3 && all_oneway), &layouts[a.r], &layouts[b.r]) {
                    let (la, _) = arm_line(a);
                    let (lb, _) = arm_line(b);
                    let ua = mul(junction::along(la, ca).1, -1.0);
                    let ub = mul(junction::along(lb, cb).1, -1.0);
                    let divs = |strips: &[Strip], edges: &[f64]| -> Vec<f64> {
                        (1..strips.len())
                            .filter(|&i| matches!((&strips[i - 1], &strips[i]), (Strip::Lane(d0, _), Strip::Lane(d1, _)) if d0 == d1))
                            .map(|i| edges[i])
                            .collect()
                    };
                    let ea = roads[a.r].edges_at(ea, roads[a.r].s[a.k]);
                    let eb = roads[b.r].edges_at(eb, roads[b.r].s[b.k]);
                    let da = divs(sa, &ea);
                    let db_raw = divs(sb, &eb);
                    let db: Vec<f64> = if same { db_raw } else { db_raw.into_iter().rev().collect() };
                    if da.len() == db.len() {
                        for (&xa, &xb) in da.iter().zip(&db) {
                            let (pa, pb) = (end_at(a, ca, xa), end_at(b, cb, xb));
                            across(meshes.at(level, MARK), pa, ua, pb, ub, LINE_M, rgba(Color32::from_gray(235), fade), dash);
                        }
                    } else {
                        let pa_pts: Vec<P> = da.iter().map(|&xa| end_at(a, ca, xa)).collect();
                        let pb_pts: Vec<P> = db.iter().map(|&xb| end_at(b, cb, xb)).collect();
                        let mut cands: Vec<(f64, usize, usize)> = Vec::new();
                        for (i, &pa) in pa_pts.iter().enumerate() {
                            for (j, &pb) in pb_pts.iter().enumerate() {
                                let chord = sub(pb, pa);
                                if dot(ua, chord) <= 0.0 {
                                    continue;
                                }
                                let err = 0.5 * (dot(right_of(ua), chord).abs() + dot(right_of(ub), chord).abs());
                                if err <= 2.2 * k {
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
                paired.insert(a);
                paired.insert(b);
            }
            let dir_of = |a: ArmRef| {
                let (l, _) = arm_line(a);
                junction::along(l, junction::length(l).min(5.0)).1
            };
            let side: Vec<ArmRef> = arms.iter().copied().filter(|a| roads[a.r].nodes[a.k] == n && !pair.contains(a) && !kinds(*a).is_empty()).collect();
            for &a in &side {
                if paired.contains(&a) {
                    continue;
                }
                let best = side.iter().copied().filter(|b| *b != a && !paired.contains(b)).map(|b| (b, dot(dir_of(a), dir_of(b)))).filter(|x| x.1 < -0.7).min_by(|x, y| x.1.total_cmp(&y.1));
                if let Some((b, _)) = best {
                    go_on(meshes, a, b);
                    paired.insert(a);
                    paired.insert(b);
                }
            }
            through_at.insert(n, thr);
        }
    }

    let mut visited_cluster: FxHashSet<NodeIdx> = FxHashSet::default();
    let cluster_dist = 30.0 * k;
    let mut cluster_nodes_list: Vec<Vec<NodeIdx>> = Vec::new();
    for &start_n in &relevant {
        if !visited_cluster.insert(start_n) {
            continue;
        }
        let mut queue = std::collections::VecDeque::from([start_n]);
        let mut group = vec![start_n];
        while let Some(cur_n) = queue.pop_front() {
            for &a in at[&cur_n].iter().filter(|a| roads[a.r].lanes.is_some()) {
                if !paths.contains_key(&a) {
                    continue;
                }
                let (line, end_n) = arm_line(a);
                if relevant.contains(&end_n) && junction::length(line) <= cluster_dist && visited_cluster.insert(end_n) {
                    group.push(end_n);
                    queue.push_back(end_n);
                }
            }
        }
        cluster_nodes_list.push(group);
    }
    for cluster_nodes in &cluster_nodes_list {
        let mine = input.own.as_ref().is_none_or(|(_, area)| {
            let e = ds.coord(*cluster_nodes.iter().min().unwrap()).project();
            e.x >= area[0] && e.y >= area[1] && e.x < area[2] && e.y < area[3]
        });
        if !mine {
            continue;
        }
        let cluster_arms: Vec<ArmRef> = cluster_nodes
            .iter()
            .flat_map(|n| at[n].iter().copied().filter(|a| cuts.contains_key(a)))
            .collect();
        if cluster_arms.is_empty() {
            continue;
        }
        let level = cluster_arms.iter().map(|a| roads[a.r].level).max().unwrap_or(0);
        let fade = cluster_arms.iter().filter_map(|a| roads[a.r].lanes.map(|l| l.2)).fold(0.0f32, f32::max);
        if fade <= 0.0 {
            continue;
        }
        let conn_col = rgba(Color32::from_rgb(0x4a, 0x90, 0xd9), fade * 0.85);
        for (a, ca, b, cb, pairs) in movements(ds, &roads, &layouts, cluster_nodes, &cluster_arms, &cuts) {
            let ua = mul(junction::along(arm_line(a).0, ca).1, -1.0);
            let ub = mul(junction::along(arm_line(b).0, cb).1, -1.0);
            for (xa, xb, which) in pairs {
                let (w, dash) = match which {
                    Across::Connection => (0.07, [0.7, 0.55]),
                    Across::ByChanging => (0.055, [0.28, 0.5]),
                };
                across(meshes.at(level, MARK), end_at(a, ca, xa), ua, end_at(b, cb, xb), ub, w, conn_col, dash);
            }
        }
    }

    for (r, road) in roads.iter().enumerate() {
        let Some((l, default_m, fade)) = road.lanes else { continue };
        if input.own.as_ref().is_some_and(|(roads, _)| !roads.contains(&road.way)) {
            continue;
        }
        if road.pts.len() < 2 {
            continue;
        }
        let total = *road.s.last().unwrap();
        let gaps = &gaps_of[r];
        for (t, from) in tapers.iter().filter(|(a, _)| a.r == r).map(|x| x.1) {
            let level = roads[from.r].level;
            let pts: Vec<[f32; 2]> = t.patch.iter().map(|&p| f32p(p)).collect();
            meshes.at(level, INNER).triangles(&pts, &plane::triangulate(&[&t.patch]), rgba(lanes_ui::ASPHALT, *fade));
            let b = bbox(&t.rim);
            let near = near_runs(b);
            let others: Vec<&[P]> = (0..shapes.len()).filter(|&o| overlaps(boxes[o], b) && shapes[o].2.outline.len() >= 3).map(|o| &shapes[o].2.outline[..]).collect();
            for q in outside_by(&t.rim, &others, &|p| on_road(p, &near)) {
                kerb(meshes.at(level, RIM), &q, rgba(Color32::from_gray(235), *fade));
            }
        }
        let ends = [0usize, road.nodes.len() - 1];
        let joint = |i: usize| -> Option<(ArmRef, ArmRef)> {
            let n = road.nodes[ends[i]];
            if junctions.contains(&n) {
                return None;
            }
            let mine = *at.get(&n)?.iter().find(|a| a.r == r && a.k == ends[i])?;
            Some((mine, goes_on(n, mine)?))
        };
        let dirs: [Option<P>; 2] = [0, 1].map(|i| {
            let (mine, other) = joint(i)?;
            let o = &roads[other.r];
            let beyond = o.pts[(other.k as isize + other.dir as isize) as usize];
            let c = road.pts[mine.k];
            let away = unit(sub(beyond, c));
            let me = if i == 0 { unit(sub(road.pts[1], c)) } else { unit(sub(c, road.pts[road.pts.len() - 2])) };
            let d = if i == 0 { sub(me, away) } else { add(me, away) };
            (norm(d) > 1e-6).then(|| unit(d))
        });
        let Some((strips, edges)) = &layouts[r] else { continue };
        let trans = if l.placement_transition {
            let orig = [road.x_left, road.x_right];
            let neighbor_lr = |i: usize| -> [f64; 2] {
                let Some((mine, other)) = joint(i) else { return orig };
                let o = &roads[other.r];
                if o.lanes.is_none() {
                    return orig;
                }
                let same = other.dir == -mine.dir;
                let (oxl, oxr) = o.lr_at(o.s[other.k]);
                let (ol, or) = if same {
                    (oxl + o.shift, oxr + o.shift)
                } else {
                    (-(oxr + o.shift), -(oxl + o.shift))
                };
                [ol - road.shift, or - road.shift]
            };
            let start_lr = neighbor_lr(0);
            let end_lr = neighbor_lr(1);
            if (start_lr[0] - orig[0]).abs() > 1e-3 || (start_lr[1] - orig[1]).abs() > 1e-3 || (end_lr[0] - orig[0]).abs() > 1e-3 || (end_lr[1] - orig[1]).abs() > 1e-3 {
                Some(std::rc::Rc::new(Trans { orig: orig.to_vec(), start: start_lr.to_vec(), end: end_lr.to_vec() }))
            } else {
                None
            }
        } else {
            None
        };
        let trans = trans.or_else(|| road.ends.clone());
        let mut end_flares: Vec<EndFlare> = Vec::new();
        for i in [0usize, 1] {
            let Some((mine, other)) = joint(i) else { continue };
            if !lanes_line_up(mine, other) {
                continue;
            }
            let (dl, dr) = edges_at_join(mine, other);
            let min_step = 0.4 * k;
            if dl > min_step && (dr.abs() <= lane_slack || dr > min_step) {
                end_flares.push(EndFlare { at_end: i == 1, side: 0, delta: dl });
            }
            if dr > min_step && (dl.abs() <= lane_slack || dl > min_step) {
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
            continue;
        }
        draw_road(meshes, icons, input, road, l, *default_m as f64 * k, *fade, &pieces, strips, edges, &through_at, &untagged_openings[r], &end_flares, k);
    }
}

fn dash_of(paths: bool) -> [f32; 2] {
    if paths { PATH_DASH_M } else { DASH_M }
}

#[allow(clippy::too_many_arguments)]
fn stop_line(mesh: &mut LaneMesh, p: &Piece, s: f64, x0: f64, x1: f64, sh: f64, _lw: f64, white: [u8; 4], gives_way: bool) {
    let (at, t) = p.at_dir(s);
    let right = right_of(t);
    let p0 = add(at, mul(right, p.warp(s, x0) + sh));
    let p1 = add(at, mul(right, p.warp(s, x1) + sh));
    let half_w = 0.18;
    let lft0 = f32p(sub(p0, mul(t, half_w)));
    let rgt0 = f32p(add(p0, mul(t, half_w)));
    let lft1 = f32p(sub(p1, mul(t, half_w)));
    let rgt1 = f32p(add(p1, mul(t, half_w)));
    let across = norm(sub(p1, p0)) as f32;
    if across < 0.1 {
        return;
    }
    let dash = if gives_way { [0.5f32, 0.4] } else { [0.0, 0.0] };
    mesh.strip(&[lft0, lft1], &[rgt0, rgt1], &[0.0, across], white, dash, true);
}

#[allow(clippy::too_many_arguments)]
fn draw_hatch(mesh: &mut LaneMesh, p: &Piece, x0: f64, x1: f64, sh: f64, step: f64, width: f64, color: [u8; 4]) {
    let w = (x1 - x0).abs();
    if w < 0.3 {
        return;
    }
    let slant = w.min(2.2) * 0.7;
    let end = *p.s.last().unwrap();
    let mut a = p.s[0] + step * 0.5;
    while a < end - 0.4 {
        let b = (a + slant).min(end);
        let (at_a, t_a) = p.at_dir(a);
        let (at_b, t_b) = p.at_dir(b);
        let pa = add(at_a, mul(right_of(t_a), p.warp(a, x0) + sh));
        let pb = add(at_b, mul(right_of(t_b), p.warp(b, x1) + sh));
        let len = norm(sub(pb, pa));
        if len > 0.2 {
            let seg = Piece::plain(vec![pa, pb], vec![0.0, len]);
            strip(mesh, &seg, -width * 0.5, width * 0.5, 0.0, color, [0.0; 2], true);
        }
        a += step;
    }
}

fn road_arms(ds: &DataSet, n: NodeIdx) -> usize {
    ds.parent_ways(n)
        .into_iter()
        .filter(|&w| mapache_core::highway::is_car_road(ds, w))
        .map(|w| {
            let nodes = &ds.way(w).nodes;
            let closed = nodes.len() > 2 && nodes.first() == nodes.last();
            let ends_here = !closed && (nodes.first() == Some(&n) || nodes.last() == Some(&n));
            if ends_here { 1 } else { 2 }
        })
        .sum()
}

fn stop_ways(said: Option<&str>, bearing: Option<f64>, oneway: i8, toward: Option<i8>) -> Vec<i8> {
    let Some(v) = said.map(str::trim).filter(|v| !v.is_empty()) else {
        return if oneway != 0 { vec![oneway] } else { toward.into_iter().collect() };
    };
    let apart = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    let mut out = Vec::new();
    for part in v.split(';').map(|x| x.trim().to_ascii_lowercase()) {
        let ways: &[i8] = match part.as_str() {
            "forward" => &[1],
            "backward" => &[-1],
            "both" | "all" => &[1, -1],
            _ => match (mapache_core::facing::bearing(&part), bearing) {
                (Some(f), Some(w)) if apart(f + 180.0, w) <= 60.0 => &[1],
                (Some(f), Some(w)) if apart(f, w) <= 60.0 => &[-1],
                _ => &[],
            },
        };
        for &w in ways {
            if !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_road(
    meshes: &mut Meshes,
    icons: &mut Vec<Icon>,
    input: &Input,
    road: &Road,
    l: &Lanes,
    lane_m: f64,
    fade: f32,
    pieces: &[Piece],
    strips: &[Strip],
    edges: &[f64],
    through_at: &FxHashMap<NodeIdx, Vec<WayIdx>>,
    openings: &[(f64, f64, usize)],
    end_flares: &[EndFlare],
    k: f64,
) {
    let ds = input.ds;
    let level = road.level;
    let sh = road.shift;
    let x_left = edges.first().copied().unwrap_or(0.0);
    let x_right = edges.last().copied().unwrap_or(0.0);
    let cw_left = road.cw_left;
    let cw_right = road.cw_right;
    let max_half = (-x_left).max(x_right);
    let known = l.tagged;
    let white = rgba(Color32::from_gray(235), fade);
    let yellow = rgba(Color32::from_rgb(0xf0, 0xc8, 0x30), fade);
    let centre_col = if l.yellow_centre { yellow } else { white };
    let lw = LINE_M;
    let lane = |s: Strip| match s {
        Strip::Lane(d, i) if d != "both_ways" => l.dir(d).get(i),
        _ => None,
    };
    let for_bikes = |s: Strip| lane(s).map_or(l.cycle_path && matches!(s, Strip::Lane(..)), |x| x.cycle);
    let others = |n: NodeIdx| l.cycle_path && road_arms(ds, n) > 0;

    let mut zebras: Vec<(f64, crate::map::CrossingPaint, Option<P>, f64)> = Vec::new();
    if input.zebras {
        for (kk, &n) in road.nodes.iter().enumerate().filter(|(_, n)| !others(**n)) {
            if let Some(lines) = crate::map::marked_crossing(ds, n) {
                let crossing_ways = mapache_mod_lanes::tools::crossings_at(ds, n, Some(road.way));
                let dir = crossing_ways.iter().copied().find_map(|c| {
                    let cn = &ds.way(c).nodes;
                    let i = cn.iter().position(|&x| x == n)?;
                    let (a, b) = (cn[i.saturating_sub(1)], cn[(i + 1).min(cn.len() - 1)]);
                    let (pa, pb) = (ds.coord(a).project(), ds.coord(b).project());
                    let d = [pb.x - pa.x, pb.y - pa.y];
                    (norm(d) > 1e-9).then(|| unit(d))
                });
                let explicit_w = ds
                    .tag(Prim::Node(n), "width")
                    .and_then(|v| mapache_core::measure::metres(&v.replace(',', ".")))
                    .or_else(|| crossing_ways.iter().find_map(|&c| ds.tag(Prim::Way(c), "width").and_then(|v| mapache_core::measure::metres(&v.replace(',', ".")))))
                    .map(|m| m.clamp(2.0, 10.0) * k)
                    .unwrap_or(lanes_ui::ZEBRA_M as f64 * k);
                zebras.push((road.s[kk], lines, dir, explicit_w));
            }
        }
    }
    let reach = |z: &(f64, crate::map::CrossingPaint, Option<P>, f64), t: P| -> f64 {
        let right = right_of(t);
        let mut c = z.2.filter(|d| dot(*d, right).abs() >= 0.35).unwrap_or(right);
        if dot(c, right) < 0.0 {
            c = mul(c, -1.0);
        }
        let kk = dot(c, right);
        z.3 / kk / 2.0 + max_half * (dot(c, t) / kk).abs()
    };
    let back = |p: &Piece, at_end: bool| -> f64 {
        let e = if at_end { *p.s.last().unwrap() } else { p.s[0] };
        let mut b = 2.0 * lw;
        for z in &zebras {
            let d = if at_end { e - z.0 } else { z.0 - e };
            if (-2.0..lanes_ui::ZEBRA_NEAR_M as f64).contains(&d) {
                let (_, t) = p.at_dir(z.0);
                b = b.max(d + reach(z, t) + STOP_BACK_M);
            }
        }
        b
    };
    let zebra_gaps = |p: &Piece| -> Vec<(f64, f64)> {
        zebras
            .iter()
            .map(|z| {
                let (_, t) = p.at_dir(z.0);
                let r = reach(z, t) + 0.5;
                (z.0 - r, z.0 + r)
            })
            .collect()
    };

    let mut signs: Vec<(f64, i8, bool)> = Vec::new();
    if known && input.look.sign_lines {
        let junctions: Vec<f64> = road.nodes.iter().enumerate().filter(|(_, n)| through_at.contains_key(n)).map(|(i, _)| road.s[i]).collect();
        for (kk, &n) in road.nodes.iter().enumerate() {
            let node = Prim::Node(n);
            let Some(hw @ ("traffic_signals" | "stop" | "give_way")) = ds.tag(node, "highway") else { continue };
            if through_at.contains_key(&n) || road_arms(ds, n) >= 3 || others(n) {
                continue;
            }
            let at = road.s[kk];
            let near = |ahead: bool| junctions.iter().any(|&j| (0.5 * k..=SIGN_JUNCTION_M * k).contains(&(if ahead { j - at } else { at - j })));
            let toward = match (near(true), near(false)) {
                (true, false) => Some(1),
                (false, true) => Some(-1),
                _ => None,
            };
            let (a, b) = (road.pts[kk.saturating_sub(1)], road.pts[(kk + 1).min(road.pts.len() - 1)]);
            let bearing = (norm(sub(b, a)) > 1e-9).then(|| (b[0] - a[0]).atan2(b[1] - a[1]).to_degrees().rem_euclid(360.0));
            let said = if hw == "traffic_signals" { ds.tag(node, "traffic_signals:direction").or(ds.tag(node, "direction")) } else { ds.tag(node, "direction") };
            for way in stop_ways(said, bearing, l.oneway, toward) {
                signs.push((at, way, hw == "give_way"));
            }
        }
    }

    let lane_indices: Vec<usize> = strips.iter().enumerate().filter(|(_, s)| matches!(s, Strip::Lane(..))).map(|(i, _)| i).collect();
    let guessed_strip = if l.split_guessed && !lane_indices.is_empty() {
        Some(lane_indices[lane_indices.len() / 2])
    } else {
        None
    };

    for p in pieces {
        if level > 0 {
            let end_m = 2.5;
            let sub_pieces = p.without(&[(f64::MIN, end_m), (p.total - end_m, f64::MAX)]);
            for q in sub_pieces {
                for (shift, alpha) in [(1.2, 50u8), (0.7, 70)] {
                    let moved = Piece {
                        pts: q.pts.iter().map(|&v| add(v, [0.6 * shift, -0.8 * shift])).collect(),
                        s: q.s.clone(),
                        cut_start: false,
                        cut_end: false,
                        start_dir: q.start_dir,
                        end_dir: q.end_dir,
                        total: q.total,
                        trans: q.trans.clone(),
                    };
                    strip(meshes.at(level, SHADOW), &moved, x_left, x_right, sh, rgba(Color32::from_black_alpha(alpha), fade), [0.0; 2], false);
                }
            }
        }
        if known {
            strip(meshes.at(level, ASPHALT), p, x_left, x_right, sh, rgba(lanes_ui::ASPHALT, fade), [0.0; 2], false);
            strip(meshes.at(level, INNER), p, x_left + EDGE_M, x_right - EDGE_M, sh, rgba(lanes_ui::ASPHALT, fade), [0.0; 2], false);
        }
        let p_start = p.s[0];
        let p_end = *p.s.last().unwrap();
        let has_start_flare = end_flares.iter().any(|f| !f.at_end && !p.cut_start && p_start <= 1e-6);
        let has_end_flare = end_flares.iter().any(|f| f.at_end && !p.cut_end && (p.total - p_end) <= 1e-6);
        let max_frac = if has_start_flare && has_end_flare { 0.40 } else { 0.45 };
        let mut flare_gaps: [Vec<(f64, f64)>; 2] = [Vec::new(), Vec::new()];
        if known {
            for fl in end_flares {
                let touches = if fl.at_end { !p.cut_end && (p.total - p_end) <= 1e-6 } else { !p.cut_start && p_start <= 1e-6 };
                if !touches {
                    continue;
                }
                let ideal = (fl.delta * 3.5).clamp(5.0 * k, 16.0 * k);
                let mut max_len = p.len() * max_frac;
                for z in &zebras {
                    if fl.at_end && z.0 < p_end - 0.5 && z.0 > p_start {
                        max_len = max_len.min((p_end - z.0 - 2.0 * k).max(0.0));
                    } else if !fl.at_end && z.0 > p_start + 0.5 && z.0 < p_end {
                        max_len = max_len.min((z.0 - p_start - 2.0 * k).max(0.0));
                    }
                }
                let fl_len = ideal.min(max_len);
                if fl_len < 1.5 * k {
                    continue;
                }
                let (s_lo, s_hi) = if fl.at_end { (p_end - fl_len, p_end) } else { (p_start, p_start + fl_len) };
                flare_gaps[fl.side].push((s_lo, s_hi));
                let outer_strip = if fl.side == 0 { strips.first().copied() } else { strips.last().copied() };
                let x_in = if fl.side == 0 { x_left } else { x_right };
                let open_dash = matches!(outer_strip, Some(Strip::Lane(..))) && fl.delta >= 2.0 * k;
                draw_end_flare(meshes, level, p, s_lo, s_hi, fl.at_end, fl.side, fl.delta, x_in, sh, fade, white, open_dash);
            }
        }
        for (side, x0, x1) in [(0usize, x_left, x_left + EDGE_M), (1, x_right - EDGE_M, x_right)] {
            let (a, b) = if side == 0 { (None, strips.first().copied()) } else { (strips.last().copied(), None) };
            if matches!(lanes_ui::mark(a, b), Mark::None) || (!known && !matches!(b.or(a), Some(Strip::Bike(..) | Strip::Park(..)))) {
                continue;
            }
            let side_open: Vec<(f64, f64)> = openings.iter().filter(|o| o.2 == side).map(|o| (o.0, o.1)).collect();
            let mut skip_curb = side_open.clone();
            skip_curb.extend_from_slice(&flare_gaps[side]);
            if skip_curb.is_empty() {
                edge(meshes.at(level, EDGE), p, x0, x1, sh, white);
            } else {
                for q in p.without(&skip_curb) {
                    edge(meshes.at(level, EDGE), &q, x0, x1, sh, white);
                }
                let x_mid = (x0 + x1) * 0.5;
                let dashed_col = rgba(Color32::from_gray(235), fade * 0.85);
                for &(o0, o1) in &side_open {
                    for q in p.without(&[(f64::MIN, o0), (o1, f64::MAX)]) {
                        line(meshes.at(level, RIM), &q, x_mid, sh, EDGE_M * 1.4, dashed_col, [0.55, 0.45]);
                    }
                }
            }
        }

        let mut park_edge_x: [Option<f64>; 2] = [None, None];
        for (i, s) in strips.iter().enumerate() {
            let (x0, x1) = (edges[i].max(x_left + EDGE_M), edges[i + 1].min(x_right - EDGE_M));
            match *s {
                Strip::Shoulder(_) => {
                    strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(Color32::from_rgb(68, 70, 76), fade), [0.0; 2], false);
                }
                Strip::Park(side, place, how) => {
                    park_edge_x[side] = Some(if side == 0 { x0 + lw * 2.0 } else { x1 - lw * 2.0 });
                    let ground = if place == 3 { Color32::from_rgb(78, 76, 72) } else { Color32::from_rgb(58, 60, 65) };
                    let (step, slant) = match how {
                        2 => (2.6, 0.0),
                        1 => (3.2, 0.6),
                        _ => (6.0, 0.0),
                    };
                    for q in p.without(&zebra_gaps(p)) {
                        strip(meshes.at(level, COLOUR), &q, x0, x1, sh, rgba(ground, fade), [0.0; 2], false);
                        let mut a = q.s[0] + step;
                        let end = *q.s.last().unwrap();
                        while a < end - 0.5 {
                            let (at, t) = q.at_dir(a);
                            let right = right_of(t);
                            let pa = add(at, mul(right, q.warp(a, x0) + sh));
                            let pb = add(add(at, mul(right, q.warp(a, x1) + sh)), mul(t, slant * (x1 - x0)));
                            let seg = Piece::plain(vec![pa, pb], vec![0.0, norm(sub(pb, pa))]);
                            strip(meshes.at(level, MARK), &seg, -0.06, 0.06, 0.0, rgba(Color32::from_gray(235), fade * 0.7), [0.0; 2], true);
                            a += step;
                        }
                    }
                    if let Some(rule @ ("loading_only" | "charging_only")) = l.parking[side].restriction.as_deref()
                        && norm(sub(*p.pts.last().unwrap(), p.pts[0])) > 6.0
                    {
                        let (at, t) = p.at_dir((p.s[0] + p.s.last().unwrap()) / 2.0);
                        icons.push(Icon {
                            at: add(at, mul(right_of(t), (x0 + x1) / 2.0 + sh)),
                            up: t,
                            what: if rule == "loading_only" { "truck" } else { "plug-zap" },
                            size: (x1 - x0).min(lane_m) * 0.8,
                            max_pt: 26.0,
                            color: Color32::from_gray(235).gamma_multiply(fade),
                        });
                    }
                }
                Strip::Bike(side, track) => {
                    let kerb = if track { BIKE_KERB_M } else { 0.0 };
                    strip(meshes.at(level, COLOUR), p, x0 + kerb, x1 - kerb, sh, rgba(on_asphalt(input.look.bike, 0.85), fade), [0.0; 2], false);
                    if track {
                        let x = if side == 0 { x1 - kerb / 2.0 } else { x0 + kerb / 2.0 };
                        edge(meshes.at(level, MARK), p, x - LINE_M / 2.0, x + LINE_M / 2.0, sh, white);
                    }
                }
                Strip::Lane(..) => {
                    if l.cycle_path && for_bikes(*s) {
                        strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bike, 0.85), fade), [0.0; 2], false);
                    } else if let Some(ln) = lane(*s) {
                        if ln.closed_gore {
                            draw_hatch(meshes.at(level, MARK), p, x0 + 0.1, x1 - 0.1, sh, 2.5, 0.16, rgba(Color32::from_gray(235), fade * 0.8));
                        } else if ln.cycle {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bike, 0.85), fade), [0.0; 2], false);
                        } else if ln.is_bus() {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bus, 0.75), fade), [0.0; 2], false);
                        } else if ln.bus_conditional {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bus, 0.25), fade), [0.0; 2], false);
                            let band = (x1 - x0).min(1.0) * 0.26;
                            let border = rgba(on_asphalt(input.look.bus, 0.85), fade);
                            strip(meshes.at(level, COLOUR), p, x0, x0 + band, sh, border, [0.0; 2], false);
                            strip(meshes.at(level, COLOUR), p, x1 - band, x1, sh, border, [0.0; 2], false);
                        } else if ln.hov {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(53, 92, 133), 0.72), fade), [0.0; 2], false);
                        } else if ln.taxi {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(160, 128, 42), 0.65), fade), [0.0; 2], false);
                        } else if ln.motorcycle {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(58, 118, 128), 0.65), fade), [0.0; 2], false);
                        } else if ln.hgv_designated {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(108, 112, 86), 0.60), fade), [0.0; 2], false);
                        }
                    }
                    if guessed_strip == Some(i) {
                        draw_hatch(meshes.at(level, COLOUR), p, x0 + 0.15, x1 - 0.15, sh, 3.2, 0.12, rgba(Color32::from_rgb(0xe8, 0xc2, 0x52), fade * 0.30));
                    }
                }
            }
        }

        for side in 0..2 {
            let Some(rule) = l.parking[side].restriction.as_deref() else { continue };
            let x = park_edge_x[side].unwrap_or(if side == 0 { cw_left + lw * 2.2 } else { cw_right - lw * 2.2 });
            match rule {
                "no_stopping" => {
                    for q in p.without(&zebra_gaps(p)) {
                        line(meshes.at(level, MARK), &q, x, sh, lw * 1.4, yellow, [0.0; 2]);
                    }
                }
                "no_parking" | "no_standing" => {
                    for q in p.without(&zebra_gaps(p)) {
                        line(meshes.at(level, MARK), &q, x, sh, lw * 1.4, yellow, [1.5, 1.0]);
                    }
                }
                _ => {}
            }
        }

        if known && l.embedded_rails {
            let rail_col = rgba(Color32::from_rgb(172, 178, 188), fade * 0.85);
            let half_gauge = 0.7175 * k;
            let rail_centres: Vec<f64> = if l.oneway != 0 {
                vec![(cw_left + cw_right) * 0.5]
            } else {
                let mut cs = Vec::new();
                if let Some(fi) = strips.iter().position(|s| matches!(s, Strip::Lane("forward", 0))) {
                    cs.push((edges[fi] + edges[fi + 1]) * 0.5);
                }
                if let Some(bi) = strips.iter().position(|s| matches!(s, Strip::Lane("backward", 0))) {
                    cs.push((edges[bi] + edges[bi + 1]) * 0.5);
                }
                if cs.is_empty() {
                    cs.push((cw_left + cw_right) * 0.5);
                }
                cs
            };
            for rc in rail_centres {
                line(meshes.at(level, MARK), p, rc - half_gauge, sh, 0.08 * k, rail_col, [0.0; 2]);
                line(meshes.at(level, MARK), p, rc + half_gauge, sh, 0.08 * k, rail_col, [0.0; 2]);
            }
        }

        for kk in 1..strips.len() {
            let (a, b) = (strips[kk - 1], strips[kk]);
            if !known && !matches!(a, Strip::Bike(..) | Strip::Park(..)) && !matches!(b, Strip::Bike(..) | Strip::Park(..)) {
                continue;
            }
            let kind = lanes_ui::mark(Some(a), Some(b));
            let x = edges[kk];
            let mut gaps: Vec<(f64, f64)> = Vec::new();
            if p.cut_end {
                let e = *p.s.last().unwrap();
                gaps.push((e - back(p, true) - lw, f64::MAX));
            }
            if p.cut_start {
                gaps.push((f64::MIN, p.s[0] + back(p, false) + lw));
            }
            if matches!(a, Strip::Park(..)) || matches!(b, Strip::Park(..)) {
                gaps.extend(zebra_gaps(p));
            }
            let qs = p.without(&gaps);
            let advisory_bike = match (a, b) {
                (Strip::Bike(side, false), Strip::Lane(..)) | (Strip::Lane(..), Strip::Bike(side, false)) => l.cycle_advisory[side],
                _ => false,
            };
            if kind == Mark::Yellow && l.split_guessed && l.markings != Some(false) {
                let uncertain_col = rgba(Color32::from_rgb(0xe8, 0xc2, 0x52), fade * 0.7);
                for q in &qs {
                    line(meshes.at(level, MARK), q, x, sh, lw * 1.15, uncertain_col, [1.0, 1.2]);
                }
                continue;
            }
            if matches!(kind, Mark::Dashed | Mark::Yellow) && l.reversible && l.markings != Some(false) {
                for q in &qs {
                    line(meshes.at(level, MARK), q, x - lw * 1.1, sh, lw, centre_col, [2.0, 2.0]);
                    line(meshes.at(level, MARK), q, x + lw * 1.1, sh, lw, centre_col, [2.0, 2.0]);
                }
                continue;
            }
            let left_of_centre = matches!(b, Strip::Lane("both_ways", _));
            let shifts: Vec<(f64, bool)> = match kind {
                Mark::Dashed | Mark::Yellow if l.markings == Some(false) => vec![],
                Mark::Dashed => lanes_ui::change_lines(Some(a), Some(b), |d, i| l.dir(d).get(i).map(|x| x.change.as_str()), |d, i| !l.cycle_path && l.dir(d).get(i).is_some_and(|x| x.cycle)).into_iter().map(|(x, d)| (x as f64 * lw * 1.3, d)).collect(),
                Mark::Yellow if l.cycle_path && l.divider.is_none() => vec![(0.0, true)],
                Mark::Yellow => lanes_ui::divider_lines(l.divider.as_deref(), l.both_ways > 0, left_of_centre).into_iter().map(|(x, d)| (x as f64 * lw * 1.3, d)).collect(),
                Mark::White if advisory_bike => vec![(0.0, true)],
                Mark::White => vec![(0.0, false)],
                Mark::None => vec![],
            };
            for q in &qs {
                for &(dx, dashed) in &shifts {
                    let dash = if advisory_bike {
                        [1.0, 1.0]
                    } else if dashed {
                        dash_of(l.cycle_path)
                    } else {
                        [0.0, 0.0]
                    };
                    match kind {
                        Mark::Yellow => line(meshes.at(level, MARK), q, x + dx, sh, lw * 1.3, centre_col, dash),
                        Mark::Dashed | Mark::White if dashed => line(meshes.at(level, MARK), q, x + dx, sh, lw, white, dash),
                        _ => line(meshes.at(level, MARK), q, x + dx, sh, lw, white, [0.0; 2]),
                    }
                }
            }
        }

        if known {
            let span = |dir: &str| {
                let way = if dir == "forward" { 1 } else { -1 };
                let xs: Vec<(f64, f64)> = strips
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| match s {
                        Strip::Lane(d, _) => *d == dir,
                        Strip::Bike(side, _) => {
                            let ridden = l.cycle_oneway[*side].unwrap_or_else(|| lanes_ui::usual_cycle_dir(l.oneway, l.left_hand, *side));
                            ridden == way || ridden == 0
                        }
                        Strip::Park(..) | Strip::Shoulder(_) => false,
                    })
                    .map(|(kk, _)| (edges[kk], edges[kk + 1]))
                    .collect();
                (!xs.is_empty()).then(|| (xs.iter().map(|x| x.0).fold(f64::MAX, f64::min), xs.iter().map(|x| x.1).fold(f64::MIN, f64::max)))
            };
            let link = p.cut_start && p.cut_end && p.len() < 20.0;
            let is_ring_way = mapache_mod_lanes::is_ring(ds, road.way);
            let is_link_way = ds.tag(Prim::Way(road.way), "highway").is_some_and(|h| h.ends_with("_link"));
            let self_priority = matches!(ds.tag(Prim::Way(road.way), "priority_road"), Some("designated" | "yes" | "yes_unposted"));
            for (at_end, dir) in [(true, "forward"), (false, "backward")] {
                if link || (at_end && !p.cut_end) || (!at_end && !p.cut_start) {
                    continue;
                }
                let e = if at_end { *p.s.last().unwrap() } else { p.s[0] };
                let way = if at_end { 1 } else { -1 };
                if signs.iter().any(|&(at, w, _)| w == way && (if at_end { e - at } else { at - e }) >= 0.0 && (if at_end { e - at } else { at - e }) <= SIGN_NEAR_M * k) {
                    continue;
                }
                let Some(node) = road
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| through_at.contains_key(n))
                    .min_by(|a, b| (road.s[a.0] - e).abs().total_cmp(&(road.s[b.0] - e).abs()))
                    .map(|(_, &n)| n)
                else {
                    continue;
                };
                if others(node) {
                    continue;
                }
                let is_through = through_at[&node].contains(&road.way);
                let node_hw = ds.tag(Prim::Node(node), "highway");
                let enters_ring = !is_ring_way && through_at[&node].iter().any(|&m| mapache_mod_lanes::is_ring(ds, m));
                let joins_mainline = is_link_way
                    && ds.tag(Prim::Way(road.way), "highway") != Some("motorway_link")
                    && through_at[&node].iter().any(|&m| ds.tag(Prim::Way(m), "highway").is_some_and(|h| !h.ends_with("_link")));
                let main_priority = !is_through && !self_priority && through_at[&node].iter().any(|&m| matches!(ds.tag(Prim::Way(m), "priority_road"), Some("designated" | "yes" | "yes_unposted")));
                let control = match node_hw {
                    Some("traffic_signals") => Some(false),
                    Some("stop") if !is_through || matches!(ds.tag(Prim::Node(node), "stop"), Some("all" | "all_way")) => Some(false),
                    Some("give_way") if !is_through => Some(true),
                    _ if enters_ring || joins_mainline || main_priority => Some(true),
                    _ => None,
                };
                let Some(gives_way) = control else { continue };
                let Some((x0, x1)) = span(dir) else { continue };
                let b = back(p, at_end);
                let s = if at_end { e - b } else { e + b };
                stop_line(meshes.at(level, TOP), p, s, x0, x1, sh, lw, white, gives_way);
            }
            for &(at, way, gives_way) in &signs {
                if at < p.s[0] || at > *p.s.last().unwrap() {
                    continue;
                }
                let Some((x0, x1)) = span(if way > 0 { "forward" } else { "backward" }) else { continue };
                let mut s = at;
                for z in &zebras {
                    let d = (z.0 - at) * way as f64;
                    if (-2.0..lanes_ui::ZEBRA_NEAR_M as f64).contains(&d) {
                        let (_, t) = p.at_dir(z.0);
                        let before = z.0 - (reach(z, t) + STOP_BACK_M) * way as f64;
                        s = if way > 0 { s.min(before) } else { s.max(before) };
                    }
                }
                stop_line(meshes.at(level, TOP), p, s, x0, x1, sh, lw, white, gives_way);
            }
        }
        if let Some((w, d, i)) = &input.picked
            && *w == road.way
            && let Some(kk) = strips.iter().position(|s| matches!(*s, Strip::Lane(sd, si) if sd == d && si == *i))
        {
            let c = rgba(Color32::from_rgb(0xff, 0xd0, 0x40), 1.0);
            for x in [edges[kk] + lw, edges[kk + 1] - lw] {
                line(meshes.at(level, TOP), p, x, sh, lw * 1.5, c, [0.0; 2]);
            }
        }
    }

    let whole = Piece::plain(road.pts.clone(), road.s.clone());
    let paint = rgba(Color32::from_gray(235), fade * 0.9);
    for z in &zebras {
        let active = pieces.iter().find(|p| z.0 >= p.s[0] - 0.5 && z.0 <= *p.s.last().unwrap() + 0.5).unwrap_or(&whole);
        let (at, t) = active.at_dir(z.0);
        let right = right_of(t);
        let mut c = z.2.filter(|d| dot(*d, right).abs() >= 0.35).unwrap_or(right);
        if dot(c, right) < 0.0 {
            c = mul(c, -1.0);
        }
        let kk = dot(c, right);
        let on = |x: f64| {
            let wx = active.warp(z.0, x);
            add(add(at, mul(right, wx + sh)), mul(t, wx * dot(c, t) / kk))
        };
        let zebra_m = z.3;
        let lz = zebra_m / kk / 2.0;
        use crate::map::CrossingPaint as Cp;
        let rails = |meshes: &mut Meshes, dash: Option<(f64, f64)>, w: f64| {
            let side = mul([-c[1], c[0]], zebra_m / 2.0);
            for sgn in [-1.0, 1.0] {
                let (p0, p1) = (add(on(x_left), mul(side, sgn)), add(on(x_right), mul(side, sgn)));
                let len = norm(sub(p1, p0));
                let u = mul(sub(p1, p0), 1.0 / len.max(1e-9));
                let runs: Vec<(f64, f64)> = match dash {
                    None => vec![(0.0, len)],
                    Some((d, g)) => (0..).map(|kk| kk as f64 * (d + g)).take_while(|&a| a < len).map(|a| (a, (a + d).min(len))).collect(),
                };
                for (a, b) in runs {
                    let (q0, q1) = (add(p0, mul(u, a)), add(p0, mul(u, b)));
                    let seg = Piece::plain(vec![q0, q1], vec![0.0, b - a]);
                    strip(meshes.at(level, TOP), &seg, -w / 2.0, w / 2.0, 0.0, paint, [0.0; 2], true);
                }
            }
        };
        let band = |meshes: &mut Meshes, colour: [u8; 4]| {
            let (p0, p1) = (on(x_left), on(x_right));
            let quad = [f32p(sub(p0, mul(t, lz))), f32p(add(p0, mul(t, lz))), f32p(add(p1, mul(t, lz))), f32p(sub(p1, mul(t, lz)))];
            meshes.at(level, TOP).fan(&quad, colour);
        };
        let stripes = |meshes: &mut Meshes, inset: f64| {
            let l_len = lz - inset / kk;
            let mut x = x_left + 0.25;
            while x + 0.5 <= x_right {
                let (p0, p1) = (on(x), on(x + 0.5));
                let quad = [f32p(sub(p0, mul(t, l_len))), f32p(add(p0, mul(t, l_len))), f32p(add(p1, mul(t, l_len))), f32p(sub(p1, mul(t, l_len)))];
                meshes.at(level, TOP).fan(&quad, paint);
                x += 1.0;
            }
        };
        match z.1 {
            Cp::Zebra => stripes(meshes, 0.0),
            Cp::Ladder => {
                rails(meshes, None, 0.3);
                stripes(meshes, 0.3);
            }
            Cp::Lines => rails(meshes, None, 0.3),
            Cp::Dashes => rails(meshes, Some((0.6, 0.5)), 0.3),
            Cp::Dots => rails(meshes, Some((0.3, 0.35)), 0.3),
            Cp::Surface => band(meshes, rgba(Color32::from_rgb(0xb8, 0x4a, 0x3a), fade * 0.85)),
            Cp::Other => band(meshes, rgba(Color32::from_gray(235), fade * 0.35)),
        }
    }

    let total = *road.s.last().unwrap();
    for p in pieces {
        let ends = [
            (!p.cut_start && p.start_dir.is_none() && p.s[0] <= 1e-6, 0usize, p.s[0], 1.0),
            (!p.cut_end && p.end_dir.is_none() && (total - p.s.last().unwrap()) <= 1e-6, road.nodes.len() - 1, *p.s.last().unwrap(), -1.0),
        ];
        for (dead, kk, at_s, inward) in ends {
            if !dead {
                continue;
            }
            let n = road.nodes[kk];
            let path_on = ds.ways_of(n).any(|c| c != road.way && ds.is_live(Prim::Way(c)) && matches!(ds.tag(Prim::Way(c), "highway"), Some("footway" | "path" | "pedestrian" | "steps" | "cycleway" | "bridleway")));
            let barrier = ds.tag(Prim::Node(n), "barrier");
            if (!path_on || l.cycle_path) && barrier.is_none() {
                continue;
            }
            let (at, t) = p.at_dir(at_s);
            let right = right_of(t);
            let across = |x: f64, back_m: f64| add(add(at, mul(right, p.warp(at_s, x) + sh)), mul(t, back_m * inward));
            let bar = |meshes: &mut Meshes, back_m: f64, w: f64, colour: [u8; 4], dash: Option<(f64, f64)>| {
                let (p0, p1) = (across(x_left, back_m), across(x_right, back_m));
                let len = norm(sub(p1, p0));
                let u = mul(sub(p1, p0), 1.0 / len.max(1e-9));
                let runs: Vec<(f64, f64)> = match dash {
                    None => vec![(0.0, len)],
                    Some((d, g)) => (0..).map(|i| i as f64 * (d + g)).take_while(|&a| a < len).map(|a| (a, (a + d).min(len))).collect(),
                };
                for (a, b) in runs {
                    let (q0, q1) = (add(p0, mul(u, a)), add(p0, mul(u, b)));
                    let seg = Piece::plain(vec![q0, q1], vec![0.0, b - a]);
                    strip(meshes.at(level, TOP), &seg, -w / 2.0, w / 2.0, 0.0, colour, [0.0; 2], true);
                }
            };
            if path_on && !l.cycle_path {
                bar(meshes, EDGE_M, 2.0 * EDGE_M, white, None);
            }
            match barrier {
                None => {}
                Some("bollard" | "block" | "post" | "planter" | "jersey_barrier" | "kerb" | "rock") => {
                    let r = 0.2;
                    let span_w = (x_right - x_left - 0.8).max(0.1);
                    let gaps = (span_w / 1.3).floor().max(1.0);
                    let step = span_w / gaps;
                    let mut x = x_left + 0.4;
                    while x <= x_right - 0.4 + 1e-6 {
                        let c = across(x, 0.45);
                        let ring: Vec<[f32; 2]> = (0..10)
                            .map(|i| {
                                let a = i as f64 * std::f64::consts::TAU / 10.0;
                                f32p(add(c, [r * a.cos(), r * a.sin()]))
                            })
                            .collect();
                        meshes.at(level, TOP).fan(&ring, rgba(Color32::from_gray(225), fade));
                        x += step;
                    }
                }
                Some(_) => bar(meshes, 0.45, 0.18, rgba(Color32::from_rgb(0xe0, 0x50, 0x40), fade), Some((0.5, 0.3))),
            }
        }
    }

    let under: Vec<(f64, f64)> = if l.cycle_path {
        road.nodes
            .iter()
            .zip(&road.s)
            .filter_map(|(&n, &s)| {
                let half = ds.ways_of(n).filter(|&w| mapache_core::highway::is_car_road(ds, w)).map(|w| mapache_core::highway::tagged_width(ds, w).unwrap_or(6.0) * k / 2.0 + 0.5).reduce(f64::max)?;
                Some((s - half, s + half))
            })
            .collect()
    } else {
        Vec::new()
    };
    let clear: Vec<Piece> = if under.is_empty() { Vec::new() } else { pieces.iter().flat_map(|p| p.without(&under)).collect() };
    let pieces = if under.is_empty() { pieces } else { &clear };
    let Some(longest) = pieces.iter().max_by(|a, b| a.len().total_cmp(&b.len())) else { return };
    let paint = rgba(Color32::from_gray(235), fade);
    let chevron_col = rgba(Color32::from_gray(235), fade * 0.22);
    let first_lane_idx = strips.iter().position(|s| matches!(s, Strip::Lane(..)));
    let last_lane_idx = strips.iter().rposition(|s| matches!(s, Strip::Lane(..)));

    for (i, s) in strips.iter().enumerate() {
        let centre = (edges[i] + edges[i + 1]) / 2.0;
        let w = edges[i + 1] - edges[i];
        let ridden = match *s {
            Strip::Bike(side, _) => Some(l.cycle_oneway[side].unwrap_or_else(|| lanes_ui::usual_cycle_dir(l.oneway, l.left_hand, side))),
            Strip::Lane(d, _) if for_bikes(*s) && lane(*s).is_none_or(|x| x.turns.is_empty()) => Some(match d {
                "backward" => -1,
                "forward" => 1,
                _ => 0,
            }),
            _ => None,
        };
        if let Some(dir) = ridden {
            let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
            let (at, d) = longest.at_dir(mid);
            let travel = if dir < 0 { mul(d, -1.0) } else { d };
            let c = add(at, mul(right_of(d), longest.warp(mid, centre) + sh));
            let size = if l.cycle_path { (w * 0.95).min(PATH_MARK_M * k) } else { w * 0.95 };
            if longest.len() < size * 4.0 {
                continue;
            }
            let marks = meshes.at(level, MARK);
            lanes_marks::bike(marks, &lanes_marks::Frame { at: c, up: travel }, size, paint);
            let f = lanes_marks::Frame { at: add(c, mul(travel, size * 1.6)), up: travel };
            if dir == 0 {
                lanes_marks::both_ways(marks, &f, size * 1.4, w, paint);
            } else {
                lanes_marks::turn_arrow(marks, &f, &["through"], size * 1.4, w, paint);
            }
            continue;
        }
        let Strip::Lane(dir, _) = *s else { continue };
        if !known {
            continue;
        }
        let backward = dir == "backward";
        let travel_of = |d: P| if backward { mul(d, -1.0) } else { d };
        let ln_opt = lane(*s);
        let turns: Vec<&str> = ln_opt.map(|x| x.turns.iter().map(|t| t.as_str()).collect()).unwrap_or_default();
        let has_turns = turns.iter().any(|t| !matches!(*t, "" | "none"));

        let shared_left = first_lane_idx == Some(i) && matches!(l.cycle[0].as_deref(), Some("shared_lane" | "share_busway"));
        let shared_right = last_lane_idx == Some(i) && matches!(l.cycle[1].as_deref(), Some("shared_lane" | "share_busway"));
        if (shared_left || shared_right) && longest.len() > 8.0 {
            let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
            let (at, d) = longest.at_dir(mid);
            let f = lanes_marks::Frame { at: add(at, mul(right_of(d), longest.warp(mid, centre) + sh)), up: travel_of(d) };
            lanes_marks::sharrow(meshes.at(level, MARK), &f, w, paint);
        }

        if dir != "both_ways" && !has_turns && !l.reversible && !l.split_guessed && !ln_opt.is_some_and(|x| x.closed_gore) && longest.len() > 8.0 {
            let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
            let (at, d) = longest.at_dir(mid);
            let f = lanes_marks::Frame { at: add(at, mul(right_of(d), longest.warp(mid, centre) + sh)), up: travel_of(d) };
            lanes_marks::direction_chevron(meshes.at(level, COLOUR), &f, w, chevron_col);
        }

        if l.reversible && !has_turns && longest.len() > 8.0 {
            let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
            let (at, d) = longest.at_dir(mid);
            let len = (lane_m * 1.4).min(longest.len() / 3.0);
            let f = lanes_marks::Frame { at: add(at, mul(right_of(d), longest.warp(mid, centre) + sh)), up: d };
            lanes_marks::both_ways(meshes.at(level, MARK), &f, len, w, paint);
        }

        let turning = input.look.repeat_arrows && (dir == "both_ways" || turns.iter().any(|t| !matches!(*t, "" | "none" | "through")));
        let last = if backward { 0 } else { pieces.len() - 1 };
        let marks = meshes.at(level, MARK);
        for (pi, p) in pieces.iter().enumerate() {
            if pi != last && !turning {
                continue;
            }
            let cut_here = if backward { p.cut_start } else { p.cut_end };
            let len = (lane_m * 1.5).min(p.len() / 3.0);
            if len < lane_m * 0.5 {
                continue;
            }
            let way_dir: i8 = if backward { -1 } else { 1 };
            let sign_stop = signs
                .iter()
                .filter(|&&(at_s, w, _)| w == way_dir && at_s >= p.s[0] && at_s <= *p.s.last().unwrap())
                .map(|&(at_s, _, _)| if backward { at_s - p.s[0] } else { *p.s.last().unwrap() - at_s })
                .filter(|&d| d <= SIGN_NEAR_M * k)
                .fold(0.0f64, f64::max);
            let stop_at = (if cut_here { back(p, !backward) } else { 0.0 }).max(sign_stop);
            let off = (stop_at + 1.5 + len / 2.0).max(len.min(p.len() / 3.0));
            let sa = if backward { p.s[0] + off } else { p.s.last().unwrap() - off };
            if sa < p.s[0] + 0.5 || sa > *p.s.last().unwrap() - 0.5 {
                continue;
            }
            if pi == last
                && let Some(ln) = ln_opt
            {
                let tall = w * 0.62;
                let gap = len / 2.0 + 2.0 + tall / 2.0;
                let sb = if backward { sa + gap } else { sa - gap };
                if sb > p.s[0] && sb < *p.s.last().unwrap() {
                    let (bat, bd) = p.at_dir(sb);
                    let f = lanes_marks::Frame { at: add(bat, mul(right_of(bd), p.warp(sb, centre) + sh)), up: travel_of(bd) };
                    if ln.is_bus() || ln.bus_conditional {
                        lanes_marks::word(marks, &f, "BUS", w * 0.6, tall, paint);
                    } else if l.cycle_path && ln.cycle {
                        lanes_marks::bike(marks, &f, (w * 0.95).min(PATH_MARK_M * k), paint);
                    } else if ln.hov {
                        lanes_marks::hov_diamond(marks, &f, w, paint);
                    } else if ln.taxi {
                        lanes_marks::word(marks, &f, "TAXI", w * 0.62, w * 0.52, paint);
                    } else if ln.motorcycle {
                        lanes_marks::word(marks, &f, "MOTO", w * 0.62, w * 0.52, paint);
                    } else if ln.hgv_designated {
                        lanes_marks::word(marks, &f, "HGV", w * 0.60, w * 0.52, paint);
                    }
                }
            }
            let places = if turning {
                let cut_from = if backward { p.cut_end } else { p.cut_start };
                let from_off = if cut_from { back(p, backward) } else { 0.0 } + 1.5 + len / 2.0;
                let from = if backward { p.s.last().unwrap() - from_off } else { p.s[0] + from_off };
                let mut gaps: Vec<(f64, f64)> = zebra_gaps(p).into_iter().map(|(a, b)| (a - len / 2.0 - 1.5, b + len / 2.0 + 1.5)).collect();
                gaps.extend(signs.iter().map(|&(at, _, _)| (at - len / 2.0 - 2.0, at + len / 2.0 + 2.0)));
                if (from - sa) * (if backward { 1.0 } else { -1.0 }) > 0.0 {
                    arrow_places(sa, from, f64::from(input.look.arrow_every.max(1)) * k, &gaps)
                } else {
                    vec![sa]
                }
            } else {
                vec![sa]
            };
            for sa in places {
                let (at, d) = p.at_dir(sa);
                let f = lanes_marks::Frame { at: add(at, mul(right_of(d), p.warp(sa, centre) + sh)), up: travel_of(d) };
                match ln_opt {
                    _ if dir == "both_ways" => {
                        if l.centre_turns.is_some() {
                            lanes_marks::center_turn_arrows(marks, &f, len, w, paint, l.left_hand);
                        } else {
                            lanes_marks::both_ways(marks, &f, len, w, paint);
                        }
                    }
                    Some(_) => lanes_marks::turn_arrow_handed(marks, &f, &turns, len, w, paint, l.left_hand),
                    None => {}
                }
            }
        }
    }
}

fn arrow_places(end: f64, from: f64, every: f64, gaps: &[(f64, f64)]) -> Vec<f64> {
    let span = from - end;
    let n = (span.abs() / every).round() as usize;
    if n == 0 || span.abs() < every / 2.0 {
        return vec![end];
    }
    let step = span / n as f64;
    (0..=n).map(|i| end + step * i as f64).enumerate().filter(|&(i, s)| i == 0 || !gaps.iter().any(|&(a, b)| (a..=b).contains(&s))).map(|(_, s)| s).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bike_paint_across(main_eastward: bool) -> bool {
        use mapache_core::{LatLon, Meta};
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
        let (w, n, e, north) = (node(&mut ds, 1, 0.0, -0.001), node(&mut ds, 2, 0.0, 0.0), node(&mut ds, 3, 0.0, 0.001), node(&mut ds, 4, 0.0008, 0.0));
        let t = ds.make_tags([("highway", "secondary"), ("oneway", "yes"), ("lanes", "2"), ("cycleway:right", "track")]);
        let main = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, if main_eastward { vec![w, n, e] } else { vec![e, n, w] });
        let t = ds.make_tags([("highway", "residential"), ("oneway", "yes"), ("lanes", "1"), ("cycleway:right", "lane")]);
        let side = ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, t, vec![north, n]);
        ds.finish_load();
        let road = |w: WayIdx| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width(&ds, w, l.total());
            RoadIn { way: w, lanes: Some((l, m, 1.0)) }
        };
        let memo = std::cell::RefCell::new(Memo::default());
        let built = build(&Input { ds: &ds, origin: ds.coord(n).project(), roads: vec![road(main), road(side)], picked: None, zebras: false, look: Look::default(), own: None, memo: &memo });
        let at = [-1.55f32, -1.0];
        let inside = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
            let side = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]) * (at[1] - p[1]) - (q[1] - p[1]) * (at[0] - p[0]);
            let (x, y, z) = (side(a, b), side(b, c), side(c, a));
            (x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)
        };
        let m = &built.mesh;
        m.groups.iter().filter(|g| g.1 == COLOUR).any(|&(_, _, start, count)| {
            m.idx[start as usize..(start + count) as usize].chunks(3).any(|t| inside(m.verts[t[0] as usize].p, m.verts[t[1] as usize].p, m.verts[t[2] as usize].p))
        })
    }

    #[test]
    fn a_side_roads_bike_lane_does_not_speculatively_cross_main_road() {
        assert!(!bike_paint_across(true));
        assert!(!bike_paint_across(false));
    }

    #[test]
    fn bus_lanes_go_on_only_as_driven_the_same_way() {
        let north = [(4.5, 7.5, 1i8)];
        let south_as_north = [((-10.0, -7.0), -1i8, (-10.0, -7.0))];
        assert!(pair_across(&north, &south_as_north, 0.0).is_empty(), "not one lane crossing the road");
        let south_as_north = [((4.5, 7.5), 1i8, (4.5, 7.5))];
        assert_eq!(pair_across(&north, &south_as_north, 0.0), vec![((4.5, 7.5), (4.5, 7.5))]);
        let turned = [((4.5, 7.5), 1i8, (-7.5, -4.5))];
        assert_eq!(pair_across(&north, &turned, 0.0), vec![((4.5, 7.5), (-7.5, -4.5))]);
        let bikes = [(-8.0, -6.5, -1i8), (6.5, 8.0, 1)];
        let next = [((-8.5, -7.0), -1i8, (-8.5, -7.0)), ((7.0, 8.5), 1, (7.0, 8.5))];
        assert_eq!(pair_across(&bikes, &next, 0.0).len(), 2);
        assert!(pair_across(&bikes[1..], &next[..1], 0.0).is_empty());
    }

    #[test]
    fn lanes_into_a_junction_as_driven() {
        let strips = vec![Strip::Lane("backward", 1), Strip::Lane("backward", 0), Strip::Lane("forward", 0), Strip::Lane("forward", 1)];
        let layout = (strips, vec![-6.0, -3.0, 0.0, 3.0, 6.0]);
        let ins = lanes_at(&layout, ArmRef { r: 0, k: 5, dir: -1 }, true);
        assert_eq!(ins, vec![("forward", 0, 0.0, 3.0), ("forward", 1, 3.0, 6.0)]);
        let ins = lanes_at(&layout, ArmRef { r: 0, k: 0, dir: 1 }, true);
        assert_eq!(ins, vec![("backward", 0, 0.0, -3.0), ("backward", 1, -3.0, -6.0)]);
    }

    #[test]
    fn a_turning_lanes_arrows_along_it() {
        assert_eq!(arrow_places(200.0, 10.0, 50.0, &[]), vec![200.0, 152.5, 105.0, 57.5, 10.0]);
        assert_eq!(arrow_places(10.0, 200.0, 50.0, &[]), vec![10.0, 57.5, 105.0, 152.5, 200.0]);
        assert_eq!(arrow_places(100.0, 80.0, 50.0, &[]), vec![100.0]);
        assert_eq!(arrow_places(200.0, 10.0, 50.0, &[(100.0, 110.0), (195.0, 205.0)]), vec![200.0, 152.5, 57.5, 10.0]);
    }

    fn one_way_road(more: &[(&str, &str)], look: Look) -> (LaneMesh, f32) {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, deg(-100.0)));
        let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, deg(100.0)));
        let mut tags = vec![("highway", "secondary"), ("oneway", "yes"), ("lanes", "2")];
        tags.extend_from_slice(more);
        let t = ds.make_tags(tags);
        let w = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
        ds.finish_load();
        let l = mapache_mod_lanes::tags::read(&ds, w);
        let m = mapache_mod_lanes::lane_width(&ds, w, l.total());
        let memo = std::cell::RefCell::new(Memo::default());
        let built = build(&Input { ds: &ds, origin: ds.coord(a).project(), roads: vec![RoadIn { way: w, lanes: Some((l, m, 1.0)) }], picked: None, zebras: false, look, own: None, memo: &memo });
        (built.mesh, m)
    }

    #[test]
    fn bus_and_bike_lanes_in_the_colours_set() {
        let has = |mesh: &LaneMesh, c: Color32| mesh.verts.iter().any(|v| v.color == rgba(c, 1.0));
        let blue = Color32::from_rgb(30, 90, 200);
        let tags = [("bus:lanes", "|designated"), ("cycleway:right", "lane")];
        let (usual, _) = one_way_road(&tags, Look::default());
        assert!(has(&usual, on_asphalt(lanes_ui::BUS_RED, 0.75)) && has(&usual, on_asphalt(lanes_ui::BIKE_GREEN, 0.85)));
        let (set, _) = one_way_road(&tags, Look { bus: blue, bike: Color32::from_rgb(200, 40, 30), ..Look::default() });
        assert!(has(&set, on_asphalt(blue, 0.75)) && has(&set, on_asphalt(Color32::from_rgb(200, 40, 30), 0.85)));
        assert!(!has(&set, on_asphalt(lanes_ui::BUS_RED, 0.75)), "not the usual red too");
    }

    fn path_across_a_road(path: &[(&str, &str)], which: &[i64]) -> LaneMesh {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let mut ds = DataSet::new();
        let signals = ds.make_tags([("highway", "crossing"), ("crossing", "traffic_signals"), ("crossing:markings", "dots")]);
        let mut node = |id: i64, x: f64, y: f64| {
            let t = if id == 3 { signals.clone() } else { Default::default() };
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(deg(y), deg(x)))
        };
        let (a, b, j, s, n) = (node(1, -60.0, 0.0), node(2, 60.0, 0.0), node(3, 0.0, 0.0), node(4, 0.0, -40.0), node(5, 0.0, 40.0));
        let road = ds.make_tags([("highway", "secondary"), ("lanes", "2")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, road, vec![a, j, b]);
        for (id, nodes) in [(101, vec![s, j]), (102, vec![j, n])] {
            let t = ds.make_tags(path.iter().copied().chain([("highway", "cycleway")]));
            ds.load_way(Meta { id, version: 1, ..Default::default() }, t, nodes);
        }
        ds.finish_load();
        let roads = which
            .iter()
            .map(|&id| ds.find_way(id).unwrap())
            .filter(|&w| mapache_mod_lanes::is_drawn(&ds, w))
            .map(|w| {
                let l = mapache_mod_lanes::tags::read(&ds, w);
                let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
                RoadIn { way: w, lanes: Some((l, m, 1.0)) }
            })
            .collect();
        let memo = std::cell::RefCell::new(Memo::default());
        build(&Input { ds: &ds, origin: ds.coord(ds.find_node(3).unwrap()).project(), roads, picked: None, zebras: true, look: Look::default(), own: None, memo: &memo }).mesh
    }

    fn drawn_in(mesh: &LaneMesh, passes: std::ops::Range<u8>) -> Vec<([f32; 2], [u8; 4])> {
        mesh.groups.iter().filter(|g| passes.contains(&g.1)).flat_map(|&(_, _, start, count)| mesh.idx[start as usize..(start + count) as usize].iter().map(|&i| (mesh.verts[i as usize].p, mesh.verts[i as usize].color))).collect()
    }

    #[test]
    fn a_cycle_paths_lanes_go_under_the_road_they_cross() {
        let both = path_across_a_road(&[("lanes", "2")], &[100, 101, 102]);
        let (path, road) = (drawn_in(&both, 0..PASSES), drawn_in(&both, PASSES..2 * PASSES));
        let half = path.iter().map(|v| v.0[0].abs()).fold(0.0, f32::max);
        assert!((half - 1.5).abs() < 0.05, "{half}");
        assert!(path.iter().any(|v| v.1 == rgba(on_asphalt(lanes_ui::BIKE_GREEN, 0.85), 1.0)));
        assert!(!both.groups.iter().any(|g| g.1 == TOP - PASSES));
        assert_eq!(road, drawn_in(&path_across_a_road(&[("lanes", "2")], &[100]), PASSES..2 * PASSES));
        assert!(!road.is_empty());
        assert!(drawn_in(&path_across_a_road(&[], &[100, 101, 102]), 0..PASSES).is_empty());
    }

    #[test]
    fn a_cycle_paths_middle_is_dashed_unless_it_says() {
        let covers = |tags: &[(&str, &str)]| drawn_in(&path_across_a_road(tags, &[101]), MARK - PASSES..MARK - PASSES + 1).iter().any(|v| v.0[0].abs() < 0.2 && !(-32.0..-12.0).contains(&v.0[1]));
        assert!(covers(&[("lanes", "2")]));
        assert!(!covers(&[("lanes", "2"), ("lane_markings", "no")]) && !covers(&[("lanes", "2"), ("divider", "no")]));
        let marks = drawn_in(&path_across_a_road(&[("lanes", "2"), ("lane_markings", "no")], &[101]), MARK - PASSES..MARK - PASSES + 1);
        assert!(!marks.is_empty() && marks.iter().all(|v| v.0[1] < -3.5));
        let one = path_across_a_road(&[("lanes", "1"), ("oneway", "no")], &[101]);
        assert!(drawn_in(&one, COLOUR - PASSES..COLOUR - PASSES + 1).iter().any(|v| v.1 == rgba(on_asphalt(lanes_ui::BIKE_GREEN, 0.85), 1.0)));
    }

    fn arrows_in_lanes(turns: Option<&str>, look: Look) -> [usize; 2] {
        let (mesh, m) = one_way_road(&turns.map(|t| vec![("turn:lanes", t)]).unwrap_or_default(), look);
        let half = m;
        [half / 2.0, -half / 2.0].map(|y| {
            let mut xs: Vec<f32> = mesh
                .groups
                .iter()
                .filter(|g| g.1 == MARK)
                .flat_map(|&(_, _, start, count)| mesh.idx[start as usize..(start + count) as usize].chunks(3).map(|t| t.iter().map(|&i| mesh.verts[i as usize].p).fold([0.0, 0.0], |c, p| [c[0] + p[0] / 3.0, c[1] + p[1] / 3.0])).collect::<Vec<_>>())
                .filter(|c| (c[1] - y).abs() < 0.5)
                .map(|c| c[0])
                .collect();
            xs.sort_by(f32::total_cmp);
            xs.windows(2).filter(|p| p[1] - p[0] > 3.0).count() + usize::from(!xs.is_empty())
        })
    }

    #[test]
    fn only_a_lane_that_turns_repeats_its_arrow() {
        let usual = Look::default();
        assert_eq!(arrows_in_lanes(Some("left|through"), usual), [5, 1]);
        assert_eq!(arrows_in_lanes(Some("through|through;right"), usual), [1, 5]);
        assert_eq!(arrows_in_lanes(None, usual), [0, 0]);
        assert_eq!(arrows_in_lanes(Some("left|through"), Look { repeat_arrows: false, ..usual }), [1, 1]);
        assert_eq!(arrows_in_lanes(Some("left|through"), Look { arrow_every: 100, ..usual }), [3, 1]);
    }

    fn stop_lines_with(sign: &[(&str, &str)], junction_tags: &[(&str, &str)], look: Look) -> impl Fn(f32, f32) -> bool {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64, tags: &[(&str, &str)]| {
            id += 1;
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(deg(y), deg(x)))
        };
        let a = node(&mut ds, -60.0, 0.0, &[]);
        let at = node(&mut ds, -15.0, 0.0, sign);
        let j = node(&mut ds, 0.0, 0.0, junction_tags);
        let (n, s) = (node(&mut ds, 0.0, 50.0, &[]), node(&mut ds, 0.0, -50.0, &[]));
        let t = ds.make_tags([("highway", "residential"), ("lanes", "2")]);
        let street = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, at, j]);
        let t = ds.make_tags([("highway", "secondary"), ("lanes", "2")]);
        let cross = ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![n, j, s]);
        ds.finish_load();
        let road = |w: WayIdx| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
            RoadIn { way: w, lanes: Some((l, m, 1.0)) }
        };
        let memo = std::cell::RefCell::new(Memo::default());
        let built = build(&Input { ds: &ds, origin: ds.coord(j).project(), roads: vec![road(street), road(cross)], picked: None, zebras: false, look, own: None, memo: &memo });
        let m = built.mesh;
        move |x: f32, y: f32| {
            let inside = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
                let side = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
                let (u, v, w) = (side(a, b), side(b, c), side(c, a));
                (u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0)
            };
            m.groups.iter().filter(|g| g.1 == TOP).any(|&(_, _, start, count)| m.idx[start as usize..(start + count) as usize].chunks(3).any(|t| inside(m.verts[t[0] as usize].p, m.verts[t[1] as usize].p, m.verts[t[2] as usize].p)))
        }
    }

    #[test]
    fn a_stop_line_at_a_sign_along_the_road() {
        let near_junction = |covers: &dyn Fn(f32, f32) -> bool| (-240..=-40).any(|i| covers(i as f32 * 0.05, -1.5));
        let uncontrolled = stop_lines_with(&[], &[], Look::default());
        assert!(!near_junction(&uncontrolled), "no line at the junction without a tag for it");
        assert!(!uncontrolled(-15.0, -1.5));
        let j_stop = &[("highway", "stop")];
        let covers = stop_lines_with(&[], j_stop, Look::default());
        assert!(near_junction(&covers), "a line at a junction with a stop tagged");
        assert!(!covers(-15.0, -1.5));
        let covers = stop_lines_with(&[("highway", "stop"), ("direction", "forward")], j_stop, Look::default());
        assert!(covers(-15.0, -1.5) && !covers(-15.0, 1.5));
        assert!(!near_junction(&covers), "no second line at the junction");
        let covers = stop_lines_with(&[("highway", "traffic_signals")], j_stop, Look::default());
        assert!(covers(-15.0, -1.5) && !covers(-15.0, 1.5));
        assert!(!near_junction(&covers));
        let covers = stop_lines_with(&[("highway", "give_way"), ("direction", "backward")], j_stop, Look::default());
        assert!(covers(-15.0, 1.5) && !covers(-15.0, -1.5));
        assert!(near_junction(&covers));
        let covers = stop_lines_with(&[("highway", "stop"), ("direction", "forward")], j_stop, Look { sign_lines: false, ..Look::default() });
        assert!(!covers(-15.0, -1.5) && near_junction(&covers));
    }

    #[test]
    fn a_signal_at_a_junction_with_a_street_without_lanes_draws_no_line() {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64, tags: &[(&str, &str)]| {
            id += 1;
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(deg(y), deg(x)))
        };
        let (w, e) = (node(&mut ds, -60.0, 0.0, &[]), node(&mut ds, 60.0, 0.0, &[]));
        let j = node(&mut ds, 0.0, 0.0, &[("highway", "traffic_signals")]);
        let (s, n) = (node(&mut ds, 0.0, -50.0, &[]), node(&mut ds, 0.0, 50.0, &[]));
        let t = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
        let avenue = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![w, j, e]);
        let t = ds.make_tags([("highway", "residential"), ("oneway", "yes")]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![s, j, n]);
        ds.finish_load();
        assert_eq!(road_arms(&ds, j), 4);
        let l = mapache_mod_lanes::tags::read(&ds, avenue);
        let m = mapache_mod_lanes::lane_width(&ds, avenue, l.total());
        let memo = std::cell::RefCell::new(Memo::default());
        let built = build(&Input { ds: &ds, origin: ds.coord(j).project(), roads: vec![RoadIn { way: avenue, lanes: Some((l, m, 1.0)) }], picked: None, zebras: false, look: Look::default(), own: None, memo: &memo });
        assert!(!built.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "no stop line");
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, tags: &[(&str, &str)]| {
            id += 1;
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(0.0, deg(x)))
        };
        let (w, at, e) = (node(&mut ds, -60.0, &[]), node(&mut ds, 0.0, &[("highway", "traffic_signals")]), node(&mut ds, 60.0, &[]));
        let t = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![w, at]);
        let t = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![at, e]);
        ds.finish_load();
        assert_eq!(road_arms(&ds, at), 2);
    }

    #[test]
    fn which_way_a_sign_is_for() {
        assert_eq!(stop_ways(Some("forward"), Some(90.0), 0, None), [1]);
        assert_eq!(stop_ways(Some("backward"), Some(90.0), 0, None), [-1]);
        assert_eq!(stop_ways(Some("both"), Some(90.0), 0, None), [1, -1]);
        assert_eq!(stop_ways(Some("270"), Some(90.0), 0, None), [1]);
        assert_eq!(stop_ways(Some("W"), Some(90.0), 0, None), [1]);
        assert_eq!(stop_ways(Some("90"), Some(90.0), 0, None), [-1]);
        assert!(stop_ways(Some("0"), Some(90.0), 0, None).is_empty());
        assert_eq!(stop_ways(None, Some(90.0), -1, None), [-1]);
        assert_eq!(stop_ways(None, Some(90.0), 0, Some(1)), [1]);
        assert!(stop_ways(None, Some(90.0), 0, None).is_empty());
        assert!(stop_ways(Some("clockwise"), Some(90.0), 1, Some(1)).is_empty());
    }

    #[test]
    fn a_kerb_stops_inside_another_junction() {
        let square: Vec<P> = vec![[4.0, 0.0], [6.0, 0.0], [6.0, 2.0], [4.0, 2.0]];
        let runs = outside(&[[0.0, 1.0], [10.0, 1.0]], &[&square]);
        assert_eq!(runs.len(), 2, "{runs:?}");
        assert_eq!(runs[0].len(), 2);
        assert!((runs[0][1][0] - 4.0).abs() < 0.2 && (runs[1][0][0] - 6.0).abs() < 0.2, "{runs:?}");
        assert!(runs[1][1] == [10.0, 1.0]);
        assert_eq!(outside(&[[0.0, 0.0], [10.0, 0.0]], &[&square]).len(), 1);
    }

    #[test]
    fn synthetic_osm_benchmark_preserves_cartographic_invariants() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../mod-lanes/tests/data/lanes_synthetic.osm");
        let (ds, _) = mapache_io::read_file(&path).expect("read the synthetic lanes file");
        let find_way = |name: &str| -> WayIdx {
            ds.way_indices()
                .find(|&w| ds.tag(Prim::Way(w), "name") == Some(name))
                .unwrap_or_else(|| panic!("way missing in the synthetic benchmark: {name}"))
        };
        let build_ways = |ways: &[WayIdx]| -> Built {
            let origin = ds.coord(ds.way(ways[0]).nodes[0]).project();
            let roads: Vec<RoadIn> = ways
                .iter()
                .map(|&w| {
                    let l = mapache_mod_lanes::tags::read(&ds, w);
                    let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
                    let show = l.tagged
                        || l.cycle_beside().iter().any(Option::is_some)
                        || l.cycle.iter().any(|c| matches!(c.as_deref(), Some("shared_lane" | "share_busway")))
                        || l.parking.iter().any(|p| p.kind.is_some() || p.restriction.is_some())
                        || l.shoulder.iter().any(|&s| s);
                    RoadIn { way: w, lanes: show.then_some((l, m, 1.0)) }
                })
                .collect();
            let memo = std::cell::RefCell::new(Memo::default());
            let built = build(&Input { ds: &ds, origin, roads, picked: None, zebras: true, look: Look::default(), own: None, memo: &memo });
            for v in &built.mesh.verts {
                assert!(v.p[0].is_finite() && v.p[1].is_finite(), "vertice no finito: {:?}", v.p);
            }
            built
        };

        let w01 = find_way("S01 Presupuesto anchura");
        let l01 = mapache_mod_lanes::tags::read(&ds, w01);
        assert!((mapache_mod_lanes::tools::road_width(&ds, w01, &l01) - 11.0).abs() < 0.05);
        assert!(build_ways(&[w01]).mesh.verts.len() > 20);

        let w02 = find_way("S02 Protegida unilateral");
        let l02 = mapache_mod_lanes::tags::read(&ds, w02);
        assert!(l02.cycle_protected_by_parking[1]);
        let (strips02, edges02) = lanes_ui::laid(&l02, mapache_mod_lanes::lane_width_for(&ds, w02, &l02));
        let park_pos = strips02.iter().position(|s| matches!(s, Strip::Park(1, ..))).unwrap();
        let bike_pos = strips02.iter().position(|s| matches!(s, Strip::Bike(1, true))).unwrap();
        assert!(park_pos < bike_pos, "parking goes between the carriageway and the cycle track");
        let first_lane = strips02.iter().position(|s| matches!(s, Strip::Lane(..))).unwrap();
        let last_lane = strips02.iter().rposition(|s| matches!(s, Strip::Lane(..))).unwrap();
        assert!((edges02[first_lane] + edges02[last_lane + 1]).abs() < 1e-3, "carriageway centred on the axis");

        let w03 = find_way("S03 Prohibido parar sin parking");
        let b03 = build_ways(&[w03]);
        let yellow_col = rgba(Color32::from_rgb(0xf0, 0xc8, 0x30), 1.0);
        assert!(b03.mesh.verts.iter().any(|v| v.color == yellow_col), "kerb restrictions shown with parking=no");

        let w04a = find_way("S04 Sin placement 2");
        let w04b = find_way("S04 Sin placement 3");
        let b04 = build_ways(&[w04a, w04b]);
        assert!(!b04.mesh.verts.is_empty());
        let w05a = find_way("S05 Antes transicion");
        let w05t = find_way("S05 Transicion explicita");
        let w05b = find_way("S05 Despues transicion");
        assert!(mapache_mod_lanes::tags::read(&ds, w05t).placement_transition);
        let b05 = build_ways(&[w05a, w05t, w05b]);
        assert!(!b05.mesh.verts.is_empty());

        let w06a = find_way("S06 Tres carriles ambiguo");
        let w06b = find_way("S06 Reversible");
        assert!(mapache_mod_lanes::tags::read(&ds, w06a).split_guessed);
        assert!(mapache_mod_lanes::tags::read(&ds, w06b).reversible);
        let _ = build_ways(&[w06a, w06b]);

        let s07_ways: Vec<WayIdx> = ds.way_indices().filter(|&w| ds.tag(Prim::Way(w), "name").is_some_and(|n| n.starts_with("S07 "))).collect();
        let b07 = build_ways(&s07_ways);
        let conn_col = rgba(Color32::from_rgb(0x4a, 0x90, 0xd9), 0.85);
        assert!(b07.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "signals in S07 draw stop lines");
        assert!(b07.mesh.verts.iter().any(|v| v.color == conn_col), "connectivity relation through an inner way in blue");

        let s08_ways: Vec<WayIdx> = ds.way_indices().filter(|&w| ds.tag(Prim::Way(w), "name").is_some_and(|n| n.starts_with("S08 "))).collect();
        let b08 = build_ways(&s08_ways);
        assert!(!b08.mesh.verts.is_empty());
        let shoulder_col = rgba(Color32::from_rgb(68, 70, 76), 1.0);
        assert!(b08.mesh.verts.iter().any(|v| v.color == shoulder_col), "right shoulder drawn");

        let s09_ways: Vec<WayIdx> = ds.way_indices().filter(|&w| ds.tag(Prim::Way(w), "name").is_some_and(|n| n.starts_with("S09 "))).collect();
        let b09 = build_ways(&s09_ways);
        assert!(b09.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "roundabout entries draw give-way lines");

        let w10 = find_way("S10 Especializados y condicionales");
        let l10 = mapache_mod_lanes::tags::read(&ds, w10);
        assert!(l10.embedded_rails && l10.forward[0].hov && l10.forward[1].taxi && l10.forward[3].bus_conditional);
        let _ = build_ways(&[w10]);

        let w11_av = find_way("S11 Avenida con acera");
        let w11_res = find_way("S11 Calle sin lanes");
        let w11_srv = find_way("S11 Acceso sin lanes");
        let b11_open = build_ways(&[w11_av, w11_res, w11_srv]);
        assert!(b11_open.mesh.groups.iter().any(|g| g.1 == RIM && g.3 > 0), "dashed openings in the kerb");
        let w11_ew = find_way("S11 Residencial EW");
        let w11_ns = find_way("S11 Residencial NS");
        let b11_cross = build_ways(&[w11_ew, w11_ns]);
        assert!(!b11_cross.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "an uncontrolled junction without a sign makes up no stop");

        let w12 = find_way("S12 Avenida America TWLTL");
        let w13 = find_way("S13 Avenida Reino Unido LHT");
        assert!(mapache_mod_lanes::tags::read(&ds, w12).yellow_centre);
        assert!(!mapache_mod_lanes::tags::read(&ds, w01).yellow_centre);
        assert!(!mapache_mod_lanes::tags::read(&ds, w13).yellow_centre);
        assert!(mapache_mod_lanes::tags::read(&ds, w13).left_hand);
        let _ = build_ways(&[w12]);
        let _ = build_ways(&[w13]);
    }

    #[test]
    fn fork_with_untagged_side_street_stays_fork_with_curb_opening() {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
        };
        let s0 = node(&mut ds, 0.0, -50.0);
        let j = node(&mut ds, 0.0, 0.0);
        let r1 = node(&mut ds, -4.0, 15.0);
        let r2 = node(&mut ds, -4.0, 60.0);
        let m1 = node(&mut ds, 3.0, 15.0);
        let m2 = node(&mut ds, 3.0, 60.0);
        let side = node(&mut ds, 40.0, 0.0);
        let t3 = ds.make_tags([("highway", "secondary"), ("oneway", "yes"), ("lanes", "3")]);
        let trunk = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t3, vec![s0, j]);
        let t1 = ds.make_tags([("highway", "motorway_link"), ("oneway", "yes"), ("lanes", "1")]);
        let ramp = ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t1, vec![j, r1, r2]);
        let t2 = ds.make_tags([("highway", "secondary"), ("oneway", "yes"), ("lanes", "2")]);
        let main = ds.load_way(Meta { id: 102, version: 1, ..Default::default() }, t2, vec![j, m1, m2]);
        let tu = ds.make_tags([("highway", "residential")]);
        let untagged = ds.load_way(Meta { id: 103, version: 1, ..Default::default() }, tu, vec![j, side]);
        ds.finish_load();
        let road = |w: WayIdx, has_lanes: bool| {
            let lanes = has_lanes.then(|| {
                let l = mapache_mod_lanes::tags::read(&ds, w);
                let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
                (l, m, 1.0)
            });
            RoadIn { way: w, lanes }
        };
        let memo = std::cell::RefCell::new(Memo::default());
        let built = build(&Input {
            ds: &ds,
            origin: ds.coord(j).project(),
            roads: vec![road(trunk, true), road(ramp, true), road(main, true), road(untagged, false)],
            picked: None,
            zebras: false,
            look: Look::default(),
            own: None,
            memo: &memo,
        });
        assert!(built.mesh.groups.iter().any(|g| g.1 == RIM && g.3 > 0), "a dashed opening in the kerb for the street without lanes");
        assert!(!built.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "no stop line made up at a fork");
    }

    #[test]
    fn split_way_near_junction_keeps_miter_without_gap() {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
        };
        let j = node(&mut ds, 0.0, 0.0);
        let n_north = node(&mut ds, 0.0, 30.0);
        let n_south = node(&mut ds, 0.0, -30.0);
        let n_split = node(&mut ds, 12.0, -6.0);
        let n_far = node(&mut ds, 60.0, -15.0);
        let t2 = ds.make_tags([("highway", "tertiary"), ("oneway", "yes"), ("lanes", "2")]);
        let w_ns = ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t2.clone(), vec![n_north, j, n_south]);
        let w_short = ds.load_way(Meta { id: 201, version: 1, ..Default::default() }, t2.clone(), vec![n_split, j]);
        let w_long = ds.load_way(Meta { id: 202, version: 1, ..Default::default() }, t2, vec![n_far, n_split]);
        ds.finish_load();
        let road = |w: WayIdx| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
            RoadIn { way: w, lanes: Some((l, m, 1.0)) }
        };
        let memo = std::cell::RefCell::new(Memo::default());
        let mut own = FxHashSet::default();
        own.insert(w_long);
        let built = build(&Input {
            ds: &ds,
            origin: ds.coord(n_split).project(),
            roads: vec![road(w_ns), road(w_short), road(w_long)],
            picked: None,
            zebras: false,
            look: Look::default(),
            own: Some((own, [-100.0, -100.0, 100.0, 100.0])),
            memo: &memo,
        });
        let mut min_x_near_split = f32::INFINITY;
        for g in built.mesh.groups.iter().filter(|g| g.1 == ASPHALT) {
            let base = g.2 as usize;
            let count = g.3 as usize;
            for &idx in &built.mesh.idx[base..base + count] {
                let p = built.mesh.verts[idx as usize].p;
                if p[0] < 3.0 && p[1] < -2.0 {
                    min_x_near_split = min_x_near_split.min(p[0]);
                }
            }
        }
        assert!(min_x_near_split < -0.75, "the shared end keeps its mitre, no gap: min_x={min_x_near_split}");
    }

    #[test]
    fn aligned_placement_widening_draws_s_curve_flare_only_when_placement_tagged() {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let run_case = |with_placement: bool| -> f32 {
            let mut ds = DataSet::new();
            let mut id = 0;
            let mut node = |ds: &mut DataSet, x: f64, y: f64| {
                id += 1;
                ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
            };
            let n0 = node(&mut ds, 0.0, 0.0);
            let n1 = node(&mut ds, 0.0, 80.0);
            let n2 = node(&mut ds, 0.0, 140.0);
            let mut tags3 = vec![("highway", "primary"), ("oneway", "yes"), ("lanes", "3")];
            let mut tags4 = vec![("highway", "primary"), ("oneway", "yes"), ("lanes", "4")];
            if with_placement {
                tags3.push(("placement", "middle_of:2"));
                tags4.push(("placement", "middle_of:2"));
            }
            let t3 = ds.make_tags(tags3);
            let t4 = ds.make_tags(tags4);
            let w3 = ds.load_way(Meta { id: 300, version: 1, ..Default::default() }, t3, vec![n0, n1]);
            let w4 = ds.load_way(Meta { id: 301, version: 1, ..Default::default() }, t4, vec![n1, n2]);
            ds.finish_load();
            let road = |w: WayIdx| {
                let l = mapache_mod_lanes::tags::read(&ds, w);
                let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
                RoadIn { way: w, lanes: Some((l, m, 1.0)) }
            };
            let memo = std::cell::RefCell::new(Memo::default());
            let mut own = FxHashSet::default();
            own.insert(w3);
            let built = build(&Input {
                ds: &ds,
                origin: ds.coord(n1).project(),
                roads: vec![road(w3), road(w4)],
                picked: None,
                zebras: false,
                look: Look::default(),
                own: Some((own, [-100.0, -100.0, 100.0, 100.0])),
                memo: &memo,
            });
            let mut max_right_x = f32::NEG_INFINITY;
            for g in built.mesh.groups.iter().filter(|g| g.1 == ASPHALT) {
                let base = g.2 as usize;
                let count = g.3 as usize;
                for &idx in &built.mesh.idx[base..base + count] {
                    let p = built.mesh.verts[idx as usize].p;
                    if p[1] > -15.0 && p[1] <= 0.1 {
                        max_right_x = max_right_x.max(p[0]);
                    }
                }
            }
            max_right_x
        };
        let with_pl = run_case(true);
        let without_pl = run_case(false);
        assert!(with_pl > 7.5, "with placement lined up, the narrow way opens in an S to the width of 4 lanes: max_x={with_pl}");
        assert!(without_pl < 6.0, "3->4 without placement, not lined up, keeps its step and doesn't widen: max_x={without_pl}");
    }

    fn asphalt_before_widening(ramp: bool) -> (f32, f32) {
        use mapache_core::{LatLon, Meta};
        let deg = |m: f64| m / 111_319.49;
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
        };
        let n0 = node(&mut ds, 0.0, 0.0);
        let n1 = node(&mut ds, 0.0, 80.0);
        let n2 = node(&mut ds, 0.0, 230.0);
        let t3 = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
        let t5 = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "5")]);
        let w3 = ds.load_way(Meta { id: 310, version: 1, ..Default::default() }, t3, vec![n0, n1]);
        let w5 = ds.load_way(Meta { id: 311, version: 1, ..Default::default() }, t5, vec![n1, n2]);
        let mut roads = vec![w3, w5];
        if ramp {
            let n3 = node(&mut ds, 15.0, 230.0);
            let t1 = ds.make_tags([("highway", "motorway_link"), ("oneway", "yes"), ("lanes", "1")]);
            roads.push(ds.load_way(Meta { id: 312, version: 1, ..Default::default() }, t1, vec![n1, n3]));
        }
        ds.finish_load();
        let road = |w: WayIdx| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
            RoadIn { way: w, lanes: Some((l, m, 1.0)) }
        };
        let memo = std::cell::RefCell::new(Memo::default());
        let mut own = FxHashSet::default();
        own.insert(w3);
        let built = build(&Input {
            ds: &ds,
            origin: ds.coord(n1).project(),
            roads: roads.into_iter().map(road).collect(),
            picked: None,
            zebras: false,
            look: Look::default(),
            own: Some((own, [-100.0, -100.0, 100.0, 100.0])),
            memo: &memo,
        });
        let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
        for g in built.mesh.groups.iter().filter(|g| g.1 == ASPHALT) {
            let base = g.2 as usize;
            let count = g.3 as usize;
            for &idx in &built.mesh.idx[base..base + count] {
                let p = built.mesh.verts[idx as usize].p;
                if p[1] > -15.0 && p[1] <= 0.1 {
                    min_x = min_x.min(p[0]);
                    max_x = max_x.max(p[0]);
                }
            }
        }
        (min_x, max_x)
    }

    #[test]
    fn symmetric_center_aligned_widening_flares_both_sides() {
        let (min_x, max_x) = asphalt_before_widening(false);
        assert!(min_x < -7.5 && max_x > 7.5, "3->5 on the same centre opens in an S on both sides: [{min_x}, {max_x}]");
    }

    #[test]
    fn a_ramp_from_inside_the_wide_way_leaves_the_widening_as_it_was() {
        let (min_x, max_x) = asphalt_before_widening(true);
        assert!(min_x < -7.5 && max_x > 7.5, "3->5 opens in an S with the ramp too: [{min_x}, {max_x}]");
    }

    #[test]
    fn each_lane_widens_from_its_start_width_to_its_end_width() {
        let trans = std::rc::Rc::new(Trans { orig: vec![-3.0, 0.0, 3.0], start: vec![-2.5, 0.0, 2.5], end: vec![-4.0, 0.0, 4.0] });
        let p = Piece { trans: Some(trans), ..Piece::plain(vec![[0.0, 0.0], [100.0, 0.0]], vec![0.0, 100.0]) };
        let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
        assert!(near(p.warp(0.0, 3.0), 2.5) && near(p.warp(100.0, 3.0), 4.0) && near(p.warp(50.0, 3.0), 3.25));
        assert!(near(p.warp(50.0, 0.0), 0.0), "the centre line stays");
        assert!(near(p.warp(100.0, -1.5), -2.0), "inside a lane, its share of it");
        assert!(near(p.warp(100.0, 3.5), 14.0 / 3.0), "past the edge, stretched as the last lane");
    }
}
