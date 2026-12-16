use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use mapache_core::{DataSet, EastNorth, NodeIdx, Prim, RelIdx, WayIdx};
use rustc_hash::{FxHashMap, FxHashSet};

use mapache_core::filter::Visibility;
use mapache_core::multipolygon;

use crate::detail::Detail;
use crate::style::{self, Look, LAYERS};

pub const WAY_CHUNK: usize = 16_384;

pub(crate) struct Layout {
    laid: usize,
    chunk_of: Vec<u32>,
    ways: Vec<Vec<u32>>,
}

fn spread(v: u32) -> u64 {
    let mut x = v as u64 & 0xffff;
    x = (x | (x << 8)) & 0x00ff_00ff;
    x = (x | (x << 4)) & 0x0f0f_0f0f;
    x = (x | (x << 2)) & 0x3333_3333;
    x = (x | (x << 1)) & 0x5555_5555;
    x
}

impl Layout {
    pub(crate) fn new(ds: &DataSet) -> Self {
        let laid = ds.way_count();
        let mut keys: Vec<(u64, u32)> = (0..laid as u32)
            .map(|i| {
                let key = match ds.way_bbox(WayIdx(i)) {
                    Some(b) => {
                        let (lat, lon) = ((b.min.lat as i64 + b.max.lat as i64) / 2, (b.min.lon as i64 + b.max.lon as i64) / 2);
                        let y = ((lat + 900_000_000).clamp(0, 1_800_000_000) * 0xffff / 1_800_000_000) as u32;
                        let x = ((lon + 1_800_000_000).clamp(0, 3_600_000_000) * 0xffff / 3_600_000_000) as u32;
                        let huge = (b.max.lat as i64 - b.min.lat as i64).max(b.max.lon as i64 - b.min.lon as i64) > 5_000_000;
                        (huge as u64) << 32 | spread(x) | spread(y) << 1
                    }
                    None => u64::MAX,
                };
                (key, i)
            })
            .collect();
        keys.sort_unstable();
        let mut chunk_of = vec![0u32; laid];
        let mut ways: Vec<Vec<u32>> = keys
            .chunks(WAY_CHUNK)
            .enumerate()
            .map(|(c, part)| {
                part.iter().map(|&(_, w)| {
                    chunk_of[w as usize] = c as u32;
                    w
                }).collect()
            })
            .collect();
        ways.iter_mut().for_each(|v| v.sort_unstable());
        Layout { laid, chunk_of, ways }
    }

    #[cfg(test)]
    pub(crate) fn by_index(ds: &DataSet) -> Self {
        let laid = ds.way_count();
        let ways: Vec<Vec<u32>> = (0..laid as u32).collect::<Vec<_>>().chunks(WAY_CHUNK).map(|c| c.to_vec()).collect();
        Layout { laid, chunk_of: (0..laid).map(|i| (i / WAY_CHUNK) as u32).collect(), ways }
    }

    pub(crate) fn chunk_of(&self, w: WayIdx) -> usize {
        let i = w.0 as usize;
        match self.chunk_of.get(i) {
            Some(&c) => c as usize,
            None => self.ways.len() + (i - self.laid) / WAY_CHUNK,
        }
    }

    fn chunks(&self, ds: &DataSet) -> usize {
        self.ways.len() + ds.way_count().saturating_sub(self.laid).div_ceil(WAY_CHUNK)
    }

    fn ways_of(&self, c: usize, ds: &DataSet) -> std::borrow::Cow<'_, [u32]> {
        match self.ways.get(c) {
            Some(v) => std::borrow::Cow::Borrowed(v),
            None => {
                let start = self.laid + (c - self.ways.len()) * WAY_CHUNK;
                let end = (start + WAY_CHUNK).min(ds.way_count());
                std::borrow::Cow::Owned((start as u32..end.max(start) as u32).collect())
            }
        }
    }

    fn stale(&self, ds: &DataSet) -> bool {
        ds.way_count().saturating_sub(self.laid) > self.laid / 4 + WAY_CHUNK
    }
}
pub const NODE_CHUNK: usize = 65_536;

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Seg {
    pub ab: [f32; 4],
    pub color: [u8; 4],
    pub width: f32,
    pub dash: [f32; 4],
    pub start: f32,
    pub offset: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct Pt {
    pub p: [f32; 2],
    pub color: [u8; 4],
    pub size: f32,
    pub stroke: [u8; 4],
    pub stroke_w: f32,
    pub shape: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct FillVert {
    pub p: [f32; 2],
    pub color: [u8; 4],
}

pub struct SegChunk {
    pub segs: Vec<Seg>,
    pub layers: [(u32, u32); LAYERS],
    pub fill_verts: Vec<FillVert>,
    pub fill_idx: Vec<u32>,
    pub fill_layers: [(u32, u32); LAYERS],
    pub bbox: [f32; 4],
    pub filled: Vec<RelIdx>,
    pub origin: [f64; 2],
}

pub struct PtChunk {
    pub pts: Vec<Pt>,
    pub n_points: u32,
    pub bbox: [f32; 4],
    pub origin: [f64; 2],
}

#[derive(Clone, Copy)]
struct LocalBox([f32; 4]);

impl LocalBox {
    const EMPTY: LocalBox = LocalBox([f32::MAX, f32::MAX, f32::MIN, f32::MIN]);
    fn add(&mut self, p: [f32; 2]) {
        let b = &mut self.0;
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
}

#[derive(Default)]
pub struct Updates {
    pub reset: bool,
    pub segs: Vec<(usize, Arc<SegChunk>)>,
    pub pts: Vec<(usize, Arc<PtChunk>)>,
    pub origin: Option<[f64; 2]>,
}

impl Updates {
    pub fn merge(&mut self, later: Updates) {
        let origin = later.origin.or(self.origin);
        if later.reset {
            *self = later;
        } else {
            self.segs.extend(later.segs);
            self.pts.extend(later.pts);
        }
        self.origin = origin;
    }

    pub fn is_empty(&self) -> bool {
        !self.reset && self.segs.is_empty() && self.pts.is_empty() && self.origin.is_none()
    }
}

#[derive(Clone, Copy)]
struct Built {
    origin: EastNorth,
    bbox: [f64; 4],
    drawn: [u32; LAYERS],
}

impl Built {
    fn of_ways(c: &SegChunk) -> Option<Built> {
        let drawn = std::array::from_fn(|l| c.layers[l].1 - c.layers[l].0 + (c.fill_layers[l].1 - c.fill_layers[l].0) / 3);
        Built::of(c.origin, c.bbox).map(|b| Built { drawn, ..b })
    }

    fn of(origin: [f64; 2], b: [f32; 4]) -> Option<Built> {
        (b[0] <= b[2]).then(|| Built {
            origin: EastNorth::new(origin[0], origin[1]),
            bbox: [b[0] as f64 + origin[0], b[1] as f64 + origin[1], b[2] as f64 + origin[0], b[3] as f64 + origin[1]],
            drawn: [0; LAYERS],
        })
    }
}

fn note_built(v: &mut Vec<Option<Built>>, c: usize, b: Option<Built>) {
    if v.len() <= c {
        v.resize(c + 1, None);
    }
    v[c] = b;
}

pub struct Scene {
    pub origin: EastNorth,
    look: Look,
    layout: Layout,
    dirty_ways: FxHashSet<usize>,
    dirty_nodes: FxHashSet<usize>,
    reset: bool,
    fill_chunk: FxHashMap<RelIdx, usize>,
    built_segs: Vec<Option<Built>>,
    built_pts: Vec<Option<Built>>,
    sent_origin: Option<EastNorth>,
}

impl Scene {
    pub fn new(ds: &DataSet, look: Look) -> Self {
        let b = ds.data_bbox();
        let origin = if b.is_empty() {
            EastNorth::default()
        } else {
            let (a, c) = (b.min.project(), b.max.project());
            EastNorth::new(((a.x + c.x) / 2.0).round(), ((a.y + c.y) / 2.0).round())
        };
        let mut s = Scene {
            origin,
            look,
            layout: Layout::new(ds),
            dirty_ways: FxHashSet::default(),
            dirty_nodes: FxHashSet::default(),
            reset: true,
            fill_chunk: FxHashMap::default(),
            built_segs: Vec::new(),
            built_pts: Vec::new(),
            sent_origin: None,
        };
        s.invalidate_all(ds);
        s
    }

    pub fn follow_view(&mut self, _ds: &DataSet, center: EastNorth, meters_per_point: f64) -> bool {
        const FAR: f64 = 20_000.0;
        if meters_per_point > 20.0 {
            return false;
        }
        let far = |o: EastNorth| (center.x - o.x).hypot(center.y - o.y) >= FAR;
        let moved = far(self.origin);
        if moved {
            self.origin = EastNorth::new(center.x.round(), center.y.round());
        }
        let near = |b: &[f64; 4]| b[0] <= center.x + FAR && b[2] >= center.x - FAR && b[1] <= center.y + FAR && b[3] >= center.y - FAR;
        let stale = |b: &Option<Built>| b.is_some_and(|b| far(b.origin) && near(&b.bbox));
        self.dirty_ways.extend(self.built_segs.iter().enumerate().filter(|(_, b)| stale(b)).map(|(c, _)| c));
        self.dirty_nodes.extend(self.built_pts.iter().enumerate().filter(|(_, b)| stale(b)).map(|(c, _)| c));
        moved
    }

    pub fn detail(&self, view: [f64; 4], meters_per_point: f64, before: Detail) -> Detail {
        Detail::of(self.built_segs.iter().flatten().map(|b| (b.bbox, b.drawn)), view, meters_per_point, before)
    }

    pub fn set_look(&mut self, ds: &DataSet, look: &Look) {
        if !self.look.same(look) {
            let only_zoom = Arc::ptr_eq(&self.look.style, &look.style)
                && Arc::ptr_eq(&self.look.filters, &look.filters)
                && self.look.highlight_new == look.highlight_new
                && look.style.same_drawing(self.look.zoom, look.zoom);
            self.look = look.clone();
            if !only_zoom {
                self.invalidate_all(ds);
            }
        }
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    pub fn invalidate_all(&mut self, ds: &DataSet) {
        if self.layout.stale(ds) {
            self.layout = Layout::new(ds);
            self.reset = true;
            self.fill_chunk.clear();
        }
        self.dirty_ways.extend(0..self.layout.chunks(ds));
        self.dirty_nodes.extend(0..ds.node_count().div_ceil(NODE_CHUNK));
    }

    pub fn note_changes(&mut self, ds: &DataSet, changes: impl IntoIterator<Item = Prim>) {
        let mut ways = Vec::new();
        let mut members: Option<bool> = None;
        for p in changes {
            match p {
                Prim::Way(w) => ways.push(w),
                Prim::Node(n) => {
                    self.dirty_nodes.insert(n.0 as usize / NODE_CHUNK);
                    ways.extend(ds.ways_of(n));
                }
                Prim::Relation(r) => {
                    self.dirty_fill(ds, r);
                    if *members.get_or_insert_with(|| self.look.style.styles_members()) {
                        for m in &ds.relation(r).members {
                            match m.prim {
                                Prim::Way(w) => {
                                    self.dirty_ways.insert(self.layout.chunk_of(w));
                                }
                                Prim::Node(n) => {
                                    self.dirty_nodes.insert(n.0 as usize / NODE_CHUNK);
                                }
                                Prim::Relation(_) => {}
                            }
                        }
                    }
                }
            }
        }
        for w in ways {
            self.dirty_ways.insert(self.layout.chunk_of(w));
            for &r in ds.relations_of(Prim::Way(w)) {
                self.dirty_fill(ds, r);
            }
        }
    }

    fn dirty_fill(&mut self, ds: &DataSet, r: RelIdx) {
        if let Some(a) = mp_anchor(ds, r) {
            self.dirty_ways.insert(self.layout.chunk_of(a));
        }
        if let Some(&c) = self.fill_chunk.get(&r) {
            self.dirty_ways.insert(c);
        }
    }

    fn note_built(&mut self, c: usize, chunk: &SegChunk) {
        self.fill_chunk.retain(|_, at| *at != c);
        for &r in &chunk.filled {
            self.fill_chunk.insert(r, c);
        }
    }

    pub fn build_updates(&mut self, ds: &DataSet, budget: std::time::Duration) -> Updates {
        let t = std::time::Instant::now();
        let mut u = Updates { reset: std::mem::take(&mut self.reset), origin: self.origin_news(), ..Default::default() };
        let mut ways: Vec<usize> = self.dirty_ways.drain().collect();
        ways.sort_unstable();
        while let Some(c) = ways.pop() {
            let chunk = Arc::new(build_segs(ds, &self.look, self.origin, &self.layout.ways_of(c, ds)));
            self.note_built(c, &chunk);
            note_built(&mut self.built_segs, c, Built::of_ways(&chunk));
            u.segs.push((c, chunk));
            if t.elapsed() > budget {
                break;
            }
        }
        self.dirty_ways.extend(ways);
        let mut nodes: Vec<usize> = self.dirty_nodes.drain().collect();
        nodes.sort_unstable();
        while let Some(c) = nodes.pop() {
            if t.elapsed() > budget {
                nodes.push(c);
                break;
            }
            let chunk = Arc::new(build_pts(ds, &self.look, self.origin, c));
            note_built(&mut self.built_pts, c, Built::of(chunk.origin, chunk.bbox));
            u.pts.push((c, chunk));
        }
        self.dirty_nodes.extend(nodes);
        u
    }

    pub fn pending(&self) -> usize {
        self.dirty_ways.len() + self.dirty_nodes.len()
    }

    pub fn build_all_parallel(&mut self, ds: &DataSet) -> Updates {
        use rayon::prelude::*;
        let ways: Vec<usize> = self.dirty_ways.drain().collect();
        let nodes: Vec<usize> = self.dirty_nodes.drain().collect();
        let sent = self.origin_news();
        let (origin, look, layout) = (self.origin, &self.look, &self.layout);
        let u = Updates {
            reset: std::mem::take(&mut self.reset),
            origin: sent,
            segs: ways.par_iter().map(|&c| (c, Arc::new(build_segs(ds, look, origin, &layout.ways_of(c, ds))))).collect(),
            pts: nodes.par_iter().map(|&c| (c, Arc::new(build_pts(ds, look, origin, c)))).collect(),
        };
        for (c, chunk) in &u.pts {
            note_built(&mut self.built_pts, *c, Built::of(chunk.origin, chunk.bbox));
        }
        for (c, chunk) in &u.segs {
            note_built(&mut self.built_segs, *c, Built::of_ways(chunk));
            self.note_built(*c, chunk);
        }
        u
    }

    fn origin_news(&mut self) -> Option<[f64; 2]> {
        (self.sent_origin != Some(self.origin)).then(|| {
            self.sent_origin = Some(self.origin);
            [self.origin.x, self.origin.y]
        })
    }

    pub fn to_local(&self, p: EastNorth) -> [f32; 2] {
        [(p.x - self.origin.x) as f32, (p.y - self.origin.y) as f32]
    }
}

fn mp_anchor(ds: &DataSet, r: RelIdx) -> Option<WayIdx> {
    if !ds.is_live(Prim::Relation(r)) || ds.tag(Prim::Relation(r), "type") != Some("multipolygon") {
        return None;
    }
    ds.relation(r).members.iter().find_map(|m| match m.prim {
        Prim::Way(w) if ds.is_live(m.prim) => Some(w),
        _ => None,
    })
}

fn fill_multipolygon(ds: &DataSet, r: mapache_core::RelIdx, color: [u8; 4], local: &impl Fn(NodeIdx) -> [f32; 2], verts: &mut Vec<FillVert>, idx: &mut Vec<u32>, bbox: &mut LocalBox) {
    for (outer, inners) in multipolygon::polygons(ds, &multipolygon::rings(ds, r)) {
        let rings: Vec<&[NodeIdx]> = std::iter::once(&outer).chain(&inners).map(|r| &r[..r.len() - 1]).collect();
        let at = |n: NodeIdx| local(n).map(f64::from);
        let tris = mapache_core::plane::triangulate(&rings.iter().map(|r| r.iter().map(|&n| at(n)).collect::<Vec<_>>()).collect::<Vec<_>>());
        if tris.is_empty() {
            continue;
        }
        let base = verts.len() as u32;
        for &n in rings.iter().flat_map(|r| r.iter()) {
            let p = local(n);
            bbox.add(p);
            verts.push(FillVert { p, color });
        }
        idx.extend(tris.iter().map(|&t| base + t));
    }
}

struct WayPrep {
    vis: Visibility,
    fills: Vec<(RelIdx, style::Rgba, usize)>,
    look: Option<crate::mapcss::WayLook>,
}

fn prep_way(ds: &DataSet, look: &Look, filtering: bool, i: u32) -> Option<WayPrep> {
    if i as usize >= ds.way_count() {
        return None;
    }
    let w = WayIdx(i);
    let way = ds.way(w);
    if !way.meta.is_live() || way.nodes.len() < 2 {
        return None;
    }
    let vis = if filtering { look.filters.visibility(ds, Prim::Way(w)) } else { Visibility::Normal };
    if vis == Visibility::Hidden {
        return None;
    }
    let mut fills = Vec::new();
    for &r in ds.relations_of(Prim::Way(w)) {
        if mp_anchor(ds, r) != Some(w) {
            continue;
        }
        let rp = Prim::Relation(r);
        let rv = if filtering { look.filters.visibility(ds, rp) } else { Visibility::Normal };
        if rv == Visibility::Hidden {
            continue;
        }
        if let Some(mut fill) = look.style.multipolygon_fill_at(ds, rp, look.zoom).filter(|f| f[3] > 0) {
            if rv == Visibility::Dimmed {
                fill = style::dim(fill);
            }
            let layer = look.style.way_at(ds, rp, look.zoom).map(|s| s.layer).unwrap_or(style::layer::LANDUSE) as usize;
            fills.push((r, fill, layer.min(LAYERS - 1)));
        }
    }
    Some(WayPrep { vis, fills, look: look.style.way_at(ds, Prim::Way(w), look.zoom) })
}

fn build_segs(ds: &DataSet, look: &Look, origin: EastNorth, ways: &[u32]) -> SegChunk {
    use rayon::prelude::*;
    let filtering = look.filters.is_active();
    let preps: Vec<Option<WayPrep>> = ways.par_iter().map(|&i| prep_way(ds, look, filtering, i)).collect();
    let mut per_layer: [Vec<Seg>; LAYERS] = Default::default();
    let mut casings: [Vec<Seg>; LAYERS] = Default::default();
    let mut line_order: [Vec<f32>; LAYERS] = Default::default();
    let mut casing_order: [Vec<f32>; LAYERS] = Default::default();
    let mut ordered = false;
    let mut fills: [(Vec<FillVert>, Vec<u32>); LAYERS] = Default::default();
    let local = |n: NodeIdx| {
        let p = ds.coord(n).project();
        [(p.x - origin.x) as f32, (p.y - origin.y) as f32]
    };
    let mut ring: Vec<[f64; 2]> = Vec::new();
    let mut bbox = LocalBox::EMPTY;
    let mut filled = Vec::new();
    for (&i, prep) in ways.iter().zip(preps) {
        let Some(WayPrep { vis, fills: mps, look: st }) = prep else { continue };
        let way = ds.way(WayIdx(i));
        for (r, fill, layer) in mps {
            let (verts, idx) = &mut fills[layer];
            fill_multipolygon(ds, r, fill, &local, verts, idx, &mut bbox);
            filled.push(r);
        }
        let Some(st) = st else { continue };
        let mut color = st.color;
        let new_halo = (look.highlight_new && way.meta.is_new()).then(|| {
            let c = look.style.palette.new;
            ([c[0], c[1], c[2], 150], style::halo_width(st.width))
        });
        let mut fill_color = st.fill;
        if vis == Visibility::Dimmed {
            color = style::dim(color);
            fill_color = fill_color.map(style::dim);
        }
        let dash = st.dashes.unwrap_or([0.0; 4]);
        let casing = st.casing.map(|(c, w)| (if vis == Visibility::Dimmed { style::dim(c) } else { c }, st.width + 2.0 * w));
        let casing_dash = st.casing_dashes.unwrap_or([0.0; 4]);
        let mut prev: Option<[f32; 2]> = None;
        let mut along = 0.0f32;
        for &n in &way.nodes {
            if !ds.node(n).meta.is_live() {
                prev = None;
                continue;
            }
            let p = local(n);
            bbox.add(p);
            if let Some(a) = prev {
                let ab = [a[0], a[1], p[0], p[1]];
                if let Some((hc, hw)) = new_halo {
                    casings[st.layer as usize].push(Seg { ab, color: hc, width: hw, dash: [0.0; 4], start: 0.0, offset: 0.0 });
                }
                if let Some((cc, cw)) = casing {
                    casings[st.layer as usize].push(Seg { ab, color: cc, width: cw, dash: casing_dash, start: along, offset: 0.0 });
                }
                for x in st.extra.iter().filter(|x| x.below) {
                    let c = if vis == Visibility::Dimmed { style::dim(x.color) } else { x.color };
                    casings[st.layer as usize].push(Seg { ab, color: c, width: x.width, dash: x.dashes.unwrap_or([0.0; 4]), start: along, offset: x.offset });
                }
                per_layer[st.layer as usize].push(Seg { ab, color, width: st.width, dash, start: along, offset: 0.0 });
                for x in st.extra.iter().filter(|x| !x.below) {
                    let c = if vis == Visibility::Dimmed { style::dim(x.color) } else { x.color };
                    per_layer[st.layer as usize].push(Seg { ab, color: c, width: x.width, dash: x.dashes.unwrap_or([0.0; 4]), start: along, offset: x.offset });
                }
                along += ((p[0] - a[0]).powi(2) + (p[1] - a[1]).powi(2)).sqrt();
            }
            prev = Some(p);
        }
        let l = st.layer as usize;
        ordered |= st.order != 0.0;
        line_order[l].resize(per_layer[l].len(), st.order);
        casing_order[l].resize(casings[l].len(), st.order);
        if way.is_ring()
            && let Some(fill) = fill_color
        {
            let nodes = way.ring();
            if nodes.iter().all(|&n| ds.node(n).meta.is_live()) {
                ring.clear();
                ring.extend(nodes.iter().map(|&n| local(n).map(f64::from)));
                let tris = mapache_core::plane::triangulate(&[&ring]);
                if !tris.is_empty() {
                    let (verts, idx) = &mut fills[st.layer as usize];
                    let base = verts.len() as u32;
                    for &n in nodes {
                        verts.push(FillVert { p: local(n), color: fill });
                    }
                    idx.extend(tris.iter().map(|&t| base + t));
                }
            }
        }
    }
    if ordered {
        let sort = |v: &mut Vec<Seg>, o: &[f32]| {
            let mut idx: Vec<usize> = (0..v.len()).collect();
            idx.sort_by(|&a, &b| o[a].total_cmp(&o[b]));
            *v = idx.into_iter().map(|i| v[i]).collect();
        };
        for l in 0..LAYERS {
            sort(&mut per_layer[l], &line_order[l]);
            sort(&mut casings[l], &casing_order[l]);
        }
    }
    let mut segs = Vec::with_capacity(per_layer.iter().chain(casings.iter()).map(Vec::len).sum());
    let mut layers = [(0u32, 0u32); LAYERS];
    for (l, (v, c)) in per_layer.into_iter().zip(casings).enumerate() {
        let s = segs.len() as u32;
        segs.extend(c);
        segs.extend(v);
        layers[l] = (s, segs.len() as u32);
    }
    let mut fill_verts = Vec::new();
    let mut fill_idx = Vec::new();
    let mut fill_layers = [(0u32, 0u32); LAYERS];
    for (l, (verts, idx)) in fills.into_iter().enumerate() {
        let base = fill_verts.len() as u32;
        let s = fill_idx.len() as u32;
        fill_verts.extend(verts);
        fill_idx.extend(idx.into_iter().map(|i| i + base));
        fill_layers[l] = (s, fill_idx.len() as u32);
    }
    SegChunk { segs, layers, fill_verts, fill_idx, fill_layers, bbox: bbox.0, filled, origin: [origin.x, origin.y] }
}

fn build_pts(ds: &DataSet, look: &Look, origin: EastNorth, chunk: usize) -> PtChunk {
    let filtering = look.filters.is_active();
    let start = chunk * NODE_CHUNK;
    let end = (start + NODE_CHUNK).min(ds.node_count());
    let mut points = Vec::new();
    let mut vertices = Vec::new();
    let mut bbox = LocalBox::EMPTY;
    for i in start..end {
        let n = NodeIdx(i as u32);
        let node = ds.node(n);
        if !node.meta.is_live() {
            continue;
        }
        let tagged = !node.tags.is_empty();
        let standalone = ds.is_standalone(n);
        if !standalone && !tagged {
            continue;
        }
        let p = node.coord.project();
        let p = [(p.x - origin.x) as f32, (p.y - origin.y) as f32];
        bbox.add(p);
        let vis = if filtering { look.filters.visibility(ds, Prim::Node(n)) } else { Visibility::Normal };
        if vis == Visibility::Hidden {
            continue;
        }
        let Some(nl) = look.style.node_at(ds, Prim::Node(n), look.zoom) else { continue };
        let dim = |c| if vis == Visibility::Dimmed { style::dim(c) } else { c };
        let (stroke, stroke_w) = nl.stroke.map_or(([0; 4], 0.0), |(c, w)| (dim(c), w));
        let pt = Pt { p, color: dim(nl.color), size: nl.size, stroke, stroke_w, shape: nl.shape as f32 };
        if standalone {
            points.push(pt);
        } else {
            vertices.push(Pt { size: nl.size.min(4.5), stroke_w: stroke_w.min(1.5), ..pt });
        }
    }
    let n_points = points.len() as u32;
    points.extend(vertices);
    PtChunk { pts: points, n_points, bbox: bbox.0, origin: [origin.x, origin.y] }
}

#[cfg(test)]
mod origin_tests {
    use super::*;
    use mapache_core::{LatLon, Meta};

    #[test]
    fn origin_follows_a_far_view() {
        let mut ds = DataSet::new();
        for (i, (lat, lon)) in [(19.43, -99.13), (-25.48, -49.25)].into_iter().enumerate() {
            ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
        }
        ds.finish_load();
        let mut s = Scene::new(&ds, Look::default());
        let curitiba = LatLon::from_degrees(-25.48, -49.25).project();
        assert!(!s.follow_view(&ds, curitiba, 500.0), "zoomed out: no need");
        assert!(s.follow_view(&ds, curitiba, 0.1));
        let p = s.to_local(curitiba);
        assert!(p[0].abs() < 1.0 && p[1].abs() < 1.0, "{p:?}");
        assert!(!s.follow_view(&ds, curitiba, 0.1), "already there");
    }

    #[test]
    fn moving_the_origin_rebuilds_only_what_is_around() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let mut id = 0;
        for i in 0..4 * WAY_CHUNK {
            let (lat, lon) = if i % 2 == 0 { (40.4, -3.7) } else { (-12.0, -77.0) };
            let d = (i / 2 % 300) as f64 * 1e-4;
            let mut nodes = Vec::new();
            for k in 0..2 {
                id += 1;
                nodes.push(ds.load_node(m(id), Default::default(), LatLon::from_degrees(lat + d, lon + (i / 600) as f64 * 1e-4 + k as f64 * 5e-5)));
            }
            ds.load_way(m(i as i64 + 1), Default::default(), nodes);
        }
        ds.finish_load();
        let mut s = Scene::new(&ds, Look::default());
        let u = s.build_all_parallel(&ds);
        assert!(u.reset && u.origin.is_some());
        let madrid = LatLon::from_degrees(40.41, -3.69).project();
        assert!(s.follow_view(&ds, madrid, 0.5));
        assert_eq!(s.dirty_ways.len(), 2, "Madrid's two chunks, not Lima's");
        let u = s.build_updates(&ds, std::time::Duration::from_secs(60));
        assert!(!u.reset, "nothing dropped");
        assert_eq!(u.origin, Some([s.origin.x, s.origin.y]));
        assert!(u.segs.iter().all(|(_, c)| c.origin == [s.origin.x, s.origin.y]));
        let near = EastNorth::new(madrid.x + 5_000.0, madrid.y);
        assert!(!s.follow_view(&ds, near, 0.5));
        assert_eq!(s.pending(), 0);
        assert!(s.build_updates(&ds, std::time::Duration::from_secs(60)).is_empty());
    }
}

#[cfg(test)]
mod fill_tests {
    use super::*;
    use mapache_core::{LatLon, Member, Meta, Tags};

    fn look(css: &str) -> Look {
        Look { style: Arc::new(crate::mapcss::Style::parse(css).unwrap()), ..Look::default() }
    }

    pub(crate) fn lake(ds: &mut DataSet) -> (mapache_core::RelIdx, WayIdx, WayIdx) {
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let c: Vec<NodeIdx> = [(0.0, 0.0), (0.0, 0.1), (0.1, 0.1), (0.1, 0.0)]
            .iter()
            .enumerate()
            .map(|(i, &(la, lo))| ds.load_node(m(i as i64 + 1), Tags::default(), LatLon::from_degrees(la, lo)))
            .collect();
        let west = ds.load_way(m(10), Tags::default(), vec![c[3], c[0]]);
        for i in 1..WAY_CHUNK as i64 {
            ds.load_way(m(1000 + i), Tags::default(), Vec::new());
        }
        let east = ds.load_way(m(100_000), Tags::default(), vec![c[0], c[1], c[2], c[3]]);
        let outer = ds.intern("outer");
        let t = ds.make_tags([("type", "multipolygon"), ("natural", "water")]);
        let r = ds.load_relation(m(20), t, vec![Member { prim: Prim::Way(west), role: outer }, Member { prim: Prim::Way(east), role: outer }]);
        (r, west, east)
    }

    #[test]
    fn a_multipolygon_fill_is_in_its_chunk_box() {
        let mut ds = DataSet::new();
        let (_, west, _) = lake(&mut ds);
        ds.finish_load();
        let lk = look("area[natural=water] { fill-color: #0000ff; }");
        let origin = EastNorth::default();
        let c = build_segs(&ds, &lk, origin, &[west.0]);
        assert!(!c.fill_verts.is_empty());
        for v in &c.fill_verts {
            let [x, y] = v.p;
            assert!(x >= c.bbox[0] && x <= c.bbox[2] && y >= c.bbox[1] && y <= c.bbox[3], "{:?} outside {:?}", v.p, c.bbox);
        }
    }
}

#[cfg(test)]
mod change_tests {
    use super::*;
    use mapache_core::{Edit, Member};

    fn look(css: &str) -> Look {
        Look { style: Arc::new(crate::mapcss::Style::parse(css).unwrap()), ..Look::default() }
    }

    fn built(ds: &mut DataSet, css: &str) -> Scene {
        ds.finish_load();
        let mut s = Scene::new(ds, look(css));
        s.layout = Layout::by_index(ds);
        s.build_all_parallel(ds);
        s
    }

    fn dirty_after(s: &mut Scene, ds: &mut DataSet, edits: Vec<Edit>) -> Vec<usize> {
        ds.apply_all(edits);
        let ch = ds.take_changes();
        s.note_changes(ds, ch);
        let mut d: Vec<usize> = s.dirty_ways.iter().copied().collect();
        d.sort_unstable();
        s.build_updates(ds, std::time::Duration::from_secs(60));
        d
    }

    const WATER: &str = "area[natural=water] { fill-color: #0000ff; }";

    #[test]
    fn a_deleted_or_retagged_multipolygon_loses_its_fill() {
        let mut ds = DataSet::new();
        let (r, west, _) = super::fill_tests::lake(&mut ds);
        let mut s = built(&mut ds, WATER);
        let drawn = west.0 as usize / WAY_CHUNK;
        assert_eq!(s.fill_chunk.get(&r), Some(&drawn));
        let e = ds.delete_edit(Prim::Relation(r));
        assert!(dirty_after(&mut s, &mut ds, vec![e]).contains(&drawn), "deleted");
        assert_eq!(s.fill_chunk.get(&r), None, "not drawn any more");
        let e = Edit::Flags { prim: Prim::Relation(r), flags: 0 };
        assert!(dirty_after(&mut s, &mut ds, vec![e]).contains(&drawn));
        let t = ds.make_tags([("type", "site"), ("natural", "water")]);
        assert!(dirty_after(&mut s, &mut ds, vec![Edit::Tags { prim: Prim::Relation(r), tags: t }]).contains(&drawn), "retagged");
    }

    #[test]
    fn a_new_first_member_moves_the_fill() {
        let mut ds = DataSet::new();
        let (r, west, east) = super::fill_tests::lake(&mut ds);
        let mut s = built(&mut ds, WATER);
        let (cw, ce) = (west.0 as usize / WAY_CHUNK, east.0 as usize / WAY_CHUNK);
        assert_ne!(cw, ce);
        let mut members = ds.relation(r).members.clone();
        members.reverse();
        let d = dirty_after(&mut s, &mut ds, vec![Edit::Members { rel: r, members }]);
        assert!(d.contains(&cw) && d.contains(&ce), "the old anchor's chunk and the new: {d:?}");
        assert_eq!(s.fill_chunk.get(&r), Some(&ce));
    }

    #[test]
    fn members_styled_by_their_relation_follow_it() {
        let mut ds = DataSet::new();
        let (_, west, east) = super::fill_tests::lake(&mut ds);
        let role = ds.intern("");
        let t = ds.make_tags([("type", "route"), ("route", "bus")]);
        let route = ds.load_relation(mapache_core::Meta { id: 30, version: 1, ..Default::default() }, t, vec![Member { prim: Prim::Way(west), role }, Member { prim: Prim::Way(east), role }]);
        let mut s = built(&mut ds, "relation[route=bus] > way { color: #ff0000; width: 3; }");
        let (cw, ce) = (west.0 as usize / WAY_CHUNK, east.0 as usize / WAY_CHUNK);
        let t = ds.make_tags([("type", "route"), ("route", "tram")]);
        let d = dirty_after(&mut s, &mut ds, vec![Edit::Tags { prim: Prim::Relation(route), tags: t }]);
        assert!(d.contains(&cw) && d.contains(&ce), "{d:?}");
        let members = vec![Member { prim: Prim::Way(west), role }];
        let d = dirty_after(&mut s, &mut ds, vec![Edit::Members { rel: route, members }]);
        assert!(d.contains(&ce), "{d:?}");
    }
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    use mapache_core::{Edit, LatLon, Meta, Tags};

    fn two_cities(n: usize) -> DataSet {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let mut id = 0;
        for i in 0..n {
            let (lat, lon) = if i % 2 == 0 { (40.4, -3.7) } else { (-12.0, -77.0) };
            let (dlat, dlon) = ((i / 2 % 300) as f64 * 1e-4, (i / 600) as f64 * 1e-4);
            let mut nodes = Vec::new();
            for k in 0..2 {
                id += 1;
                nodes.push(ds.load_node(m(id), Tags::default(), LatLon::from_degrees(lat + dlat, lon + dlon + k as f64 * 5e-5)));
            }
            ds.load_way(m(i as i64 + 1), Tags::default(), nodes);
        }
        ds.finish_load();
        ds
    }

    fn look() -> Look {
        Look { style: Arc::new(crate::mapcss::Style::parse("way { color: #ffffff; width: 1; }").unwrap()), ..Look::default() }
    }

    fn chunks(s: &mut Scene, ds: &DataSet) -> (f32, usize) {
        let u = s.build_all_parallel(ds);
        let wide = u.segs.iter().filter(|(_, c)| !c.segs.is_empty()).map(|(_, c)| (c.bbox[2] - c.bbox[0]).max(c.bbox[3] - c.bbox[1])).fold(0.0, f32::max);
        (wide, u.segs.iter().map(|(_, c)| c.segs.len()).sum())
    }

    #[test]
    fn ways_are_chunked_by_place() {
        let ds = two_cities(4 * WAY_CHUNK);
        let mut s = Scene::new(&ds, look());
        let (wide, segs) = chunks(&mut s, &ds);
        assert_eq!(segs, 4 * WAY_CHUNK, "every way drawn once");
        assert!(wide < 50_000.0, "chunks cover one city: {wide} m");
        s.layout = Layout::by_index(&ds);
        s.invalidate_all(&ds);
        let (wide, _) = chunks(&mut s, &ds);
        assert!(wide > 5_000_000.0, "{wide}");
    }

    #[test]
    fn ways_made_after_the_layout_have_chunks_too() {
        let mut ds = two_cities(100);
        let mut s = Scene::new(&ds, look());
        s.build_all_parallel(&ds);
        let (a, b) = (ds.alloc_node(LatLon::from_degrees(1.0, 1.0)), ds.alloc_node(LatLon::from_degrees(1.0, 1.001)));
        let w = ds.alloc_way();
        let edits = vec![ds.create_edit(Prim::Node(a)), ds.create_edit(Prim::Node(b)), ds.create_edit(Prim::Way(w)), Edit::WayNodes { way: w, nodes: vec![a, b] }];
        ds.apply_all(edits);
        let ch = ds.take_changes();
        s.note_changes(&ds, ch);
        let c = s.layout.chunk_of(w);
        assert_eq!(c, 1, "past the one chunk laid out");
        assert!(s.dirty_ways.contains(&c));
        let u = s.build_updates(&ds, std::time::Duration::from_secs(60));
        let (_, chunk) = u.segs.iter().find(|(i, _)| *i == c).unwrap();
        assert!(!chunk.segs.is_empty(), "the new way is drawn");
    }
}

#[cfg(test)]
mod zoom_tests {
    use super::*;
    use mapache_core::{LatLon, Meta, Tags};

    #[test]
    fn zooming_rebuilds_only_where_the_style_changes() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let (a, b) = (ds.load_node(m(1), Tags::default(), LatLon::from_degrees(0.0, 0.0)), ds.load_node(m(2), Tags::default(), LatLon::from_degrees(0.0, 0.001)));
        ds.load_way(m(10), Tags::default(), vec![a, b]);
        ds.finish_load();
        let style = Arc::new(crate::mapcss::Style::parse("way|z15-17 { color: #ff0000; width: 3; } way { color: #ffffff; width: 1; }").unwrap());
        let base = Look { style, ..Look::default() };
        let at = |z| Look { zoom: Some(z), ..base.clone() };
        let mut s = Scene::new(&ds, at(12));
        s.build_all_parallel(&ds);
        s.set_look(&ds, &at(13));
        s.set_look(&ds, &at(14));
        assert_eq!(s.pending(), 0, "the same drawing from 12 to 14");
        assert_eq!(s.look().zoom, Some(14));
        s.set_look(&ds, &at(15));
        assert!(s.pending() > 0, "red from 15");
    }
}
