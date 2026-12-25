use super::*;

pub(super) struct Piece {
    pub(super) pts: Vec<P>,
    pub(super) s: Vec<f64>,
    pub(super) cut_start: bool,
    pub(super) cut_end: bool,
    pub(super) start_dir: Option<P>,
    pub(super) end_dir: Option<P>,
    pub(super) total: f64,
    pub(super) trans: Option<([f64; 2], [f64; 2], [f64; 2])>,
}

impl Piece {
    pub(super) fn plain(pts: Vec<P>, s: Vec<f64>) -> Piece {
        let total = s.last().copied().unwrap_or(0.0);
        Piece { pts, s, cut_start: false, cut_end: false, start_dir: None, end_dir: None, total, trans: None }
    }

    pub(super) fn len(&self) -> f64 {
        self.s.last().unwrap_or(&0.0) - self.s.first().unwrap_or(&0.0)
    }

    pub(super) fn warp(&self, s: f64, x: f64) -> f64 {
        let Some((orig, start_lr, end_lr)) = self.trans else {
            return x;
        };
        let span = (orig[1] - orig[0]).max(1e-6);
        let frac = (x - orig[0]) / span;
        let t = if self.total > 1e-6 { (s / self.total).clamp(0.0, 1.0) } else { 0.5 };
        let cur_l = start_lr[0] + (end_lr[0] - start_lr[0]) * t;
        let cur_r = start_lr[1] + (end_lr[1] - start_lr[1]) * t;
        cur_l + (cur_r - cur_l) * frac
    }

    pub(super) fn line(&self, x: f64, shift: f64) -> Vec<P> {
        let n = self.pts.len();
        let mut out: Vec<P> = (0..n)
            .map(|k| {
                let xk = self.warp(self.s[k], x) + shift;
                let prev = heading(&self.pts, k, -1).map(|d| mul(d, -1.0));
                let next = heading(&self.pts, k, 1);
                let r = match (prev, next) {
                    (None, Some(b)) => match self.start_dir {
                        Some(d) => mul(right_of(d), 1.0 / dot(d, b).max(0.4)),
                        None => right_of(b),
                    },
                    (Some(a), None) => match self.end_dir {
                        Some(d) => mul(right_of(d), 1.0 / dot(d, a).max(0.4)),
                        None => right_of(a),
                    },
                    (Some(a), Some(b)) => {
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

    pub(super) fn without(&self, gaps: &[(f64, f64)]) -> Vec<Piece> {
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
                    trans: self.trans,
                })
            })
            .collect()
    }

    pub(super) fn at(&self, s: f64) -> P {
        self.at_dir(s).0
    }

    pub(super) fn at_dir(&self, s: f64) -> (P, P) {
        plane::at_distance(&self.pts, &self.s, s)
    }

    pub(super) fn densified(mut self, step: f64) -> Piece {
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
pub(super) struct EndFlare {
    pub(super) at_end: bool,
    pub(super) side: usize,
    pub(super) delta: f64,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn strip(m: &mut LaneMesh, p: &Piece, x0: f64, x1: f64, shift: f64, color: [u8; 4], dash: [f32; 2], soft: bool) {
    let a: Vec<[f32; 2]> = p.line(x0, shift).into_iter().map(f32p).collect();
    let b: Vec<[f32; 2]> = p.line(x1, shift).into_iter().map(f32p).collect();
    let s: Vec<f32> = p.s.iter().map(|&v| v as f32).collect();
    m.strip(&a, &b, &s, color, dash, soft);
}

pub(super) fn edge(m: &mut LaneMesh, p: &Piece, x0: f64, x1: f64, shift: f64, color: [u8; 4]) {
    let a: Vec<[f32; 2]> = p.line(x0, shift).into_iter().map(f32p).collect();
    let b: Vec<[f32; 2]> = p.line(x1, shift).into_iter().map(f32p).collect();
    m.strip_keeping(&a, &b, &vec![0.0; a.len()], color, [0.0; 2], true, EDGE_KEEP_PX);
}

pub(super) fn line(m: &mut LaneMesh, p: &Piece, x: f64, shift: f64, w: f64, color: [u8; 4], dash: [f32; 2]) {
    strip(m, p, x - w / 2.0, x + w / 2.0, shift, color, dash, true);
}

pub(super) fn bbox(pts: &[P]) -> [f64; 4] {
    pts.iter().fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |b, p| [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])])
}

pub(super) fn overlaps(a: [f64; 4], b: [f64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

pub(super) fn edge_dist(p: P, poly: &[P]) -> f64 {
    let n = poly.len();
    (0..n).map(|i| plane::segment_distance(p, poly[i], poly[(i + 1) % n])).fold(f64::MAX, f64::min)
}

#[cfg(test)]
pub(super) fn outside(line: &[P], polys: &[&[P]]) -> Vec<Vec<P>> {
    outside_by(line, polys, &|_| false)
}

pub(super) fn outside_by(line: &[P], polys: &[&[P]], covered: &dyn Fn(P) -> bool) -> Vec<Vec<P>> {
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
