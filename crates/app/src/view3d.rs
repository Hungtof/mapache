use std::collections::BTreeMap;
use std::time::Instant;

use eframe::egui::{self, pos2, Color32, Pos2, Sense, Vec2};
use mapache_core::geodesy::Flat;
use mapache_core::space::{cross, dot, normal, sub, unit};
use mapache_core::{BBox, LatLon, Prim};
use mapache_editor::module::{Area3d, Edge3d, Face3d, Layer3d, Mesh3d, Tri3d};
use mapache_editor::{ActionCall, Editor};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::{json, Value};

use crate::i18n::{tr, trf};
use crate::view3d_gpu::{rgba, TileId, Vert};

const TILE: f64 = 200.0;
pub const REACHES: [u32; 4] = [500, 1000, 2000, 3000];
pub const REACH: u32 = 1000;
const NEAR: f64 = 450.0;
const DISTANT: f64 = 1500.0;
const SMALL: &[&str] = &["trees", "barriers", "places"];
const DISTANT_OUT: &[&str] = &["railways"];

fn detail(d: f64) -> u8 {
    if d <= NEAR {
        0
    } else if d <= DISTANT {
        1
    } else {
        2
    }
}
const IN_FLIGHT: usize = 6;
const COPY_BUDGET_MS: f64 = 6.0;
const KEEP: usize = 200;
const KEPT_CLOSED: std::time::Duration = std::time::Duration::from_secs(60);
const ORIGIN_REACH: f32 = 20_000.0;
const LABELS: usize = 50;
const LABEL_REACH: f32 = 350.0;
const EYE: f32 = 1.7;
const WALK_SPEED: f32 = 6.0;

const ORDER: &[&str] = &["ground", "water", "roads", "railways", "barriers", "buildings", "trees", "places"];

const SELECTED: Color32 = Color32::from_rgb(0xff, 0xdc, 0x00);

const HOVER: Color32 = Color32::from_rgb(0x4f, 0xd8, 0xff);

const GUESS: Color32 = Color32::from_rgb(0xff, 0x7a, 0x2e);

#[derive(Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Mode {
    #[default]
    Shaded,
    Color,
    Wireframe,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::Shaded => "shaded",
            Mode::Color => "color",
            Mode::Wireframe => "wireframe",
        }
    }
    fn parse(s: &str) -> Option<Mode> {
        Some(match s {
            "shaded" => Mode::Shaded,
            "color" => Mode::Color,
            "wireframe" => Mode::Wireframe,
            _ => return None,
        })
    }
}

type GroundPiece = (egui::TextureId, [f32; 4], [[f32; 2]; 2]);

type Geometry = (Vec<Vert>, Vec<(i32, Vec<Vert>)>, Vec<Vert>, Vec<Vert>, Vec<Vert>);

struct Tile {
    meshes: Vec<Mesh3d>,
    level: u8,
    stale: bool,
    prims: FxHashSet<Prim>,
    lo: [f32; 3],
    hi: [f32; 3],
    blocks: Vec<([f32; 3], [f32; 3])>,
    version: u64,
    grounded: bool,
}

impl Tile {
    fn new(mut meshes: Vec<Mesh3d>, level: u8, stale: bool, version: u64, grounded: bool) -> Tile {
        if level >= 2 {
            meshes.iter_mut().for_each(|m| m.edges.clear());
        }
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        let mut prims = FxHashSet::default();
        let mut blocks: FxHashMap<Prim, ([f32; 3], [f32; 3])> = FxHashMap::default();
        for m in meshes.iter().filter(|m| m.layer == "buildings" && !m.flat) {
            for t in m.tris.iter().filter(|t| !t.under) {
                let b = blocks.entry(t.prim).or_insert(([f32::MAX; 3], [f32::MIN; 3]));
                for p in t.p {
                    b.0 = [0, 1, 2].map(|i| b.0[i].min(p[i]));
                    b.1 = [0, 1, 2].map(|i| b.1[i].max(p[i]));
                }
            }
        }
        for m in &meshes {
            for t in &m.tris {
                prims.insert(t.prim);
                for p in t.p {
                    for i in 0..3 {
                        lo[i] = lo[i].min(p[i]);
                        hi[i] = hi[i].max(p[i]);
                    }
                }
            }
        }
        Tile { meshes, level, stale, prims, lo, hi, blocks: blocks.into_values().collect(), version, grounded }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lit {
    No,
    Selected,
    Hovered,
}

struct Framing {
    lo: [f32; 2],
    hi: [f32; 2],
    sel: FxHashSet<Prim>,
    set: Option<([f32; 3], f32)>,
    tiles: u64,
    since: Instant,
}

impl Framing {
    fn heights<'a>(&self, tiles: impl Iterator<Item = &'a Tile>) -> Option<(f32, f32)> {
        let inside = |p: [f32; 3]| (self.lo[0]..=self.hi[0]).contains(&p[0]) && (self.lo[1]..=self.hi[1]).contains(&p[1]);
        let mut z: Option<(f32, f32)> = None;
        let mut add = |a: f32, b: f32| z = Some(z.map_or((a, b), |(lo, hi)| (lo.min(a), hi.max(b))));
        for t in tiles {
            let apart = t.hi[0] < self.lo[0] || t.lo[0] > self.hi[0] || t.hi[1] < self.lo[1] || t.lo[1] > self.hi[1];
            let holds = || if self.sel.len() < t.prims.len() { self.sel.iter().any(|p| t.prims.contains(p)) } else { t.prims.iter().any(|p| self.sel.contains(p)) };
            if apart && !holds() {
                continue;
            }
            for (lo, hi) in &t.blocks {
                let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, 0.0];
                if inside(mid) {
                    add(lo[2], hi[2]);
                }
            }
            for tri in t.meshes.iter().flat_map(|m| &m.tris).filter(|tri| !tri.under && self.sel.contains(&tri.prim)) {
                for p in tri.p {
                    add(p[2], p[2]);
                }
            }
        }
        z
    }
}

struct TileJob {
    id: TileId,
    level: u8,
    grounded: bool,
    outdated: bool,
    rx: std::sync::mpsc::Receiver<Vec<Mesh3d>>,
}

pub struct View3d {
    pub open: bool,
    mode: Mode,
    origin: Option<LatLon>,
    tiles: FxHashMap<TileId, Tile>,
    jobs: Vec<TileJob>,
    data: Option<(u64, u64, usize)>,
    settings: u64,
    shown: Vec<TileId>,
    since: Option<Instant>,
    versions: u64,
    yaw: f32,
    pitch: f32,
    dist: f32,
    target: [f32; 3],
    ground_h: f32,
    opened: LatLon,
    walk: bool,
    walk_hovered: bool,
    eye: [f32; 3],
    look: f32,
    gpu: Option<crate::view3d_gpu::Gpu>,
    gpu_tiles: FxHashMap<TileId, u64>,
    back_key: Option<u64>,
    framing: Option<Framing>,
    hover: FxHashSet<Prim>,
    hover_from: (Vec<Prim>, u64),
    part_of: FxHashMap<Prim, Prim>,
    parts_version: u64,
    selected: (Option<u64>, FxHashSet<Prim>, u64),
    tile_lit: std::cell::RefCell<FxHashMap<TileId, ((u64, u64, u64), u64)>>,
    pointed: Option<Prim>,
    below: bool,
    layers: BTreeMap<String, bool>,
    follow: bool,
    followed: Option<(LatLon, [f32; 2])>,
    pub map_to: Option<LatLon>,
    guessed: bool,
    pub reach: u32,
    was_open: bool,
    closed_since: Option<Instant>,
    pub separate: bool,
    pub maximized: bool,
    pub room: egui::Rect,
    pub window_rect: Option<[f32; 4]>,
    window_start: Option<Option<[f32; 4]>>,
    embed_only: bool,
    select: bool,
    imagery: bool,
    imagery_laid: bool,
    ground_key: Option<u64>,
    relief: bool,
    terrain_source: crate::terrain::Source,
    terrain: Option<crate::terrain::Terrain>,
    datum: Option<f32>,
    terrain_seen: u64,
    earth: bool,
}

impl Default for View3d {
    fn default() -> Self {
        View3d {
            open: false,
            mode: std::env::var("MAPACHE_3D_MODE").ok().and_then(|m| Mode::parse(&m)).unwrap_or_default(),
            origin: None,
            tiles: Default::default(),
            jobs: Vec::new(),
            data: None,
            settings: 0,
            shown: Vec::new(),
            since: None,
            versions: 0,
            yaw: 0.6,
            pitch: 0.55,
            dist: 350.0,
            target: [0.0; 3],
            ground_h: 0.0,
            opened: LatLon::default(),
            walk: false,
            walk_hovered: false,
            eye: [0.0, 0.0, EYE],
            look: 0.0,
            gpu: None,
            gpu_tiles: Default::default(),
            back_key: None,
            framing: None,
            hover: Default::default(),
            hover_from: (Vec::new(), 0),
            part_of: Default::default(),
            parts_version: 0,
            selected: (None, Default::default(), 0),
            tile_lit: Default::default(),
            pointed: None,
            below: std::env::var("MAPACHE_3D_BELOW").is_ok_and(|v| !v.is_empty()),
            layers: std::env::var("MAPACHE_3D_LAYERS").map(|v| ORDER.iter().map(|&id| (id.to_string(), v.split(',').any(|x| x.trim() == id))).collect()).unwrap_or_default(),
            follow: std::env::var("MAPACHE_3D_FOLLOW").is_ok_and(|v| !v.is_empty()),
            followed: None,
            map_to: None,
            guessed: std::env::var("MAPACHE_3D_GUESSED").is_ok_and(|v| !v.is_empty()),
            reach: REACH,
            imagery: std::env::var("MAPACHE_3D_IMAGERY").is_ok_and(|v| !v.is_empty()),
            imagery_laid: false,
            ground_key: None,
            was_open: false,
            closed_since: None,
            separate: false,
            maximized: false,
            room: egui::Rect::NOTHING,
            window_rect: None,
            window_start: None,
            embed_only: std::env::var_os("MAPACHE_SCREENSHOT").is_some(),
            select: true,
            relief: std::env::var("MAPACHE_3D_TERRAIN").is_ok_and(|v| !v.is_empty()),
            terrain_source: std::env::var("MAPACHE_3D_TERRAIN_SOURCE").ok().and_then(|v| crate::terrain::Source::parse(&v)).unwrap_or_default(),
            terrain: None,
            datum: None,
            terrain_seen: 0,
            earth: true,
        }
    }
}

fn listed(mut layers: Vec<Layer3d>) -> Vec<Layer3d> {
    layers.sort_by_key(|l| ORDER.iter().position(|&o| o == l.id).unwrap_or(ORDER.len()));
    layers
}

fn local(o: LatLon, p: LatLon) -> [f32; 2] {
    Flat::new(o).to_xy(p).map(|v| v as f32)
}

fn place(o: LatLon, m: [f32; 2]) -> LatLon {
    Flat::new(o).to_map(m.map(f64::from))
}

const LIGHT: [f32; 3] = [-0.45, -0.6, 0.65];

fn tile_of(p: [f64; 2]) -> TileId {
    ((p[0] / TILE).floor() as i32, (p[1] / TILE).floor() as i32)
}
fn square(id: TileId) -> ([f64; 2], [f64; 2]) {
    let min = [id.0 as f64 * TILE, id.1 as f64 * TILE];
    (min, [min[0] + TILE, min[1] + TILE])
}

fn tile_distance(id: TileId, f: [f32; 2]) -> f64 {
    let (min, _) = square(id);
    (min[0] + TILE / 2.0 - f[0] as f64).hypot(min[1] + TILE / 2.0 - f[1] as f64)
}

impl View3d {
    pub fn show_at(&mut self, at: LatLon) {
        self.open = true;
        self.place_origin(at);
        let o = self.origin.expect("an origin");
        let t = local(o, at);
        self.opened = at;
        self.place_target(t, 0.0);
        self.eye = [t[0], t[1], self.ground_h + EYE];
        (self.yaw, self.pitch, self.dist) = (0.6, 0.55, 350.0);
        if let Ok(v) = std::env::var("MAPACHE_3D_CAMERA")
            && let Some([yaw, pitch, dist]) = crate::debug::numbers::<f32, 3>(&v)
        {
            (self.yaw, self.pitch, self.dist) = (yaw, pitch, dist);
        }
    }

    fn place_origin(&mut self, at: LatLon) {
        let near = self.origin.is_some_and(|o| {
            let d = local(o, at);
            d[0].hypot(d[1]) < ORIGIN_REACH
        });
        if !near {
            self.origin = Some(at);
            self.forget();
        }
    }

    fn forget(&mut self) {
        self.datum = None;
        self.tiles.clear();
        self.part_of.clear();
        self.parts_version += 1;
        self.tile_lit.get_mut().clear();
        self.selected = (None, Default::default(), self.selected.2 + 1);
        self.hover = Default::default();
        self.hover_from = (Vec::new(), self.parts_version);
        self.jobs.clear();
        self.gpu_tiles.clear();
        if let Some(g) = self.gpu.as_mut() {
            g.tiles_clear();
        }
    }

    fn closed(&mut self, now: Instant) -> Option<std::time::Duration> {
        let since = *self.closed_since.get_or_insert(now);
        let left = KEPT_CLOSED.saturating_sub(now - since);
        if !left.is_zero() {
            return Some(left);
        }
        if !self.tiles.is_empty() || !self.jobs.is_empty() || !self.selected.1.is_empty() || !self.hover.is_empty() {
            self.forget();
        }
        if let Some(t) = self.terrain.as_mut() {
            t.release();
        }
        None
    }

    fn layer_on(&self, id: &str) -> bool {
        self.layers.get(id).copied().unwrap_or(true)
    }

    fn drawn(&self, id: &str) -> bool {
        self.layer_on(id) && id != "terrain" && !(self.imagery_laid && matches!(id, "ground" | "water"))
    }

    pub fn set_layer(&mut self, id: &str, on: bool) {
        self.layers.insert(id.to_string(), on);
    }

    fn focus(&self) -> [f32; 2] {
        if self.walk { [self.eye[0], self.eye[1]] } else { [self.target[0], self.target[1]] }
    }

    fn set_focus(&mut self, p: [f32; 2]) {
        if self.walk {
            (self.eye[0], self.eye[1]) = (p[0], p[1]);
        } else {
            (self.target[0], self.target[1]) = (p[0], p[1]);
        }
    }

    fn set_walk(&mut self, on: bool) {
        if on == self.walk {
            return;
        }
        if on {
            self.eye = [self.target[0], self.target[1], self.ground_at([self.target[0], self.target[1]]) + EYE];
            self.look = 0.0;
        } else {
            let (s, c) = self.yaw.sin_cos();
            self.place_target([self.eye[0] - s * 25.0, self.eye[1] + c * 25.0], 0.0);
            (self.pitch, self.dist) = (0.5, 80.0);
        }
        self.walk = on;
    }

    pub fn apply(&mut self, action: &str, v: &Value, here: LatLon) {
        match action {
            "view3d.open" => {
                let at = v["at"].as_array().and_then(|a| LatLon::checked(a.first()?.as_f64()?, a.get(1)?.as_f64()?)).unwrap_or(here);
                self.show_at(at);
            }
            "view3d.camera" => {
                let f = |k: &str| v[k].as_f64().map(|x| x as f32);
                self.yaw = f("yaw").unwrap_or(self.yaw);
                self.pitch = f("pitch").unwrap_or(self.pitch);
                self.dist = f("dist").unwrap_or(self.dist);
                if let Some((t, o)) = v["target"].as_array().filter(|t| t.len() == 3).zip(self.origin) {
                    let t = [0, 1, 2].map(|i| t[i].as_f64().unwrap_or(0.0) as f32);
                    let at = local(o, self.opened);
                    self.target = [at[0] + t[0], at[1] + t[1], t[2]];
                    self.ground_h = self.ground_at([self.target[0], self.target[1]]);
                }
            }
            "view3d.layers" => {
                for (k, on) in v.as_object().into_iter().flatten() {
                    self.set_layer(k, on.as_bool().unwrap_or(true));
                }
            }
            "view3d.mode" => {
                if let Some(m) = v["mode"].as_str().and_then(Mode::parse) {
                    self.mode = m;
                }
            }
            "view3d.options" => {
                let set = |k: &str, to: &mut bool| {
                    if let Some(b) = v[k].as_bool() {
                        *to = b;
                    }
                };
                set("below", &mut self.below);
                set("follow", &mut self.follow);
                set("guessed", &mut self.guessed);
                if let Some(w) = v["walk"].as_bool() {
                    self.set_walk(w);
                }
                if let Some(r) = v["reach"].as_u64() {
                    self.reach = r as u32;
                }
                if let Some(b) = v["imagery"].as_bool() {
                    self.imagery = b;
                }
                if let Some(b) = v["terrain"].as_bool() {
                    self.relief = b;
                }
                if let Some(b) = v["select"].as_bool() {
                    self.select = b;
                }
                if let Some(b) = v["maximized"].as_bool() {
                    self.maximized = b;
                }
                if let Some(s) = v["terrain_source"].as_str().and_then(crate::terrain::Source::parse) {
                    self.terrain_source = s;
                }
            }
            _ => {}
        }
    }

    pub fn look_at(&mut self, b: &BBox, sel: &[Prim]) {
        if !self.open {
            return;
        }
        self.place_origin(b.center());
        let o = self.origin.expect("an origin");
        let (lo, hi) = (local(o, b.min), local(o, b.max));
        if self.walk {
            self.set_walk(false);
        }
        let mut f = Framing { lo: [lo[0], lo[1]], hi: [hi[0], hi[1]], sel: sel.iter().copied().collect(), set: None, tiles: 0, since: Instant::now() };
        self.frame(&mut f);
        self.framing = Some(f);
    }

    fn frame(&mut self, f: &mut Framing) {
        f.tiles = self.shown_key();
        let (z0, z1) = f.heights(self.shown.iter().filter_map(|id| self.tiles.get(id))).unwrap_or((0.0, 10.0));
        let size = (f.hi[0] - f.lo[0]).hypot(f.hi[1] - f.lo[1]).hypot(z1 - z0);
        self.target = [(f.lo[0] + f.hi[0]) / 2.0, (f.lo[1] + f.hi[1]) / 2.0, (z0 + z1) / 2.0];
        self.ground_h = self.ground_at([self.target[0], self.target[1]]);
        self.dist = (size * 2.2).clamp(30.0, 2000.0);
        f.set = Some((self.target, self.dist));
    }

    fn reframe(&mut self) {
        let Some(mut f) = self.framing.take() else { return };
        if f.set != Some((self.target, self.dist)) || f.since.elapsed().as_secs() > 10 || self.walk {
            return;
        }
        if f.tiles != self.shown_key() {
            self.frame(&mut f);
        }
        self.framing = Some(f);
    }

    fn shown_key(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = rustc_hash::FxHasher::default();
        for id in &self.shown {
            id.hash(&mut h);
            self.tiles.get(id).map(|t| t.version).hash(&mut h);
        }
        h.finish()
    }

    pub fn state(&self) -> Option<crate::session::View3dState> {
        let o = self.origin.filter(|_| self.open)?;
        let at = place(o, self.focus());
        let target = [0.0, 0.0, self.target[2]];
        let lift = Some(self.target[2] - self.ground_h);
        Some(crate::session::View3dState { lift, center: (at.lat(), at.lon()), yaw: self.yaw, pitch: self.pitch, dist: self.dist, target, mode: self.mode.name().into(), below: self.below, layers: self.layers.clone(), follow: self.follow, guessed: self.guessed, walk: self.walk, look: self.look, imagery: self.imagery, terrain: self.relief, terrain_source: self.terrain_source.name().into(), no_select: !self.select })
    }

    pub fn restore(&mut self, s: &crate::session::View3dState) {
        self.show_at(LatLon::from_degrees(s.center.0, s.center.1));
        (self.yaw, self.pitch, self.dist) = (s.yaw, s.pitch, s.dist);
        let lift = s.lift.unwrap_or(if s.terrain { 0.0 } else { s.target[2] });
        self.target[2] = self.ground_h + lift;
        self.mode = Mode::parse(&s.mode).unwrap_or_default();
        self.below = s.below;
        self.layers = s.layers.clone();
        (self.follow, self.guessed) = (s.follow, s.guessed);
        self.set_walk(s.walk);
        self.look = s.look;
        self.imagery = s.imagery;
        self.relief = s.terrain;
        self.select = !s.no_select;
        self.terrain_source = crate::terrain::Source::parse(&s.terrain_source).unwrap_or_default();
    }

    pub fn busy(&self) -> bool {
        self.open && (!self.jobs.is_empty() || self.since.is_some() || (self.relief_on() && self.terrain.as_ref().is_some_and(|t| t.busy())))
    }

    fn relief_on(&self) -> bool {
        self.relief && self.earth
    }

    fn ground(&self) -> Option<crate::terrain::Ground> {
        let (t, o, datum) = (self.terrain.as_ref().filter(|_| self.relief_on())?, self.origin?, self.datum?);
        Some(crate::terrain::Ground { sampler: t.sampler(), origin: o, datum })
    }

    fn follow_terrain(&mut self, ctx: &egui::Context) {
        if !self.relief_on() {
            self.settle(0.0);
            return;
        }
        let Some(o) = self.origin else { return };
        let f = self.focus();
        let r = self.reach as f32 + 1.25 * TILE as f32 + 30.0;
        let b = BBox::around([place(o, [f[0] - r, f[1] - r]), place(o, [f[0] + r, f[1] + r])]);
        let t = self.terrain.get_or_insert_with(|| crate::terrain::Terrain::new(ctx.clone()));
        if t.source != self.terrain_source {
            t.set_source(self.terrain_source);
            self.datum = None;
        }
        let boxes = [b, BBox::point(o)];
        t.want(&boxes[..if self.datum.is_none() { 2 } else { 1 }]);
        t.receive();
        let (s, version, late) = (t.sampler(), t.version, std::mem::take(&mut t.late));
        if self.datum.is_none()
            && let Some(e) = s.elevation(o)
        {
            self.datum = Some(e);
            self.all_stale();
        }
        if version != self.terrain_seen {
            self.terrain_seen = version;
            self.reground(o, &s, &late);
        }
        if let Some(g) = self.ground() {
            self.settle(g.height(f[0], f[1]));
        }
    }

    fn settle(&mut self, h: f32) {
        if self.walk {
            self.eye[2] = h + EYE;
        } else if h != self.ground_h {
            let was = (self.target, self.dist);
            self.target[2] += h - self.ground_h;
            if let Some(f) = self.framing.as_mut().filter(|f| f.set == Some(was)) {
                f.set = Some((self.target, self.dist));
            }
        }
        self.ground_h = h;
    }

    fn ground_at(&self, p: [f32; 2]) -> f32 {
        self.ground().map_or(0.0, |g| g.height(p[0], p[1]))
    }

    fn place_target(&mut self, p: [f32; 2], lift: f32) {
        self.ground_h = self.ground_at(p);
        self.target = [p[0], p[1], self.ground_h + lift];
    }

    fn learn_parts(&mut self, ds: &mapache_core::DataSet, prims: &FxHashSet<Prim>) {
        use mapache_mod_buildings::{building_of, kind, Kind};
        let mut changed = false;
        for &p in prims {
            let owner = match p {
                Prim::Way(w) if ds.is_live(p) && kind(ds, p) == Some(Kind::Part) => building_of(ds, w).filter(|&b| kind(ds, b) == Some(Kind::Building)),
                _ => None,
            };
            let was = match owner {
                Some(b) => self.part_of.insert(p, b),
                None => self.part_of.remove(&p),
            };
            changed |= was != owner;
        }
        if changed {
            self.parts_version += 1;
        }
    }

    fn lit_of(&self, selection: &FxHashSet<Prim>, p: Prim) -> Lit {
        if self.hover.contains(&p) {
            Lit::Hovered
        } else if self.lit_by(selection, p) {
            Lit::Selected
        } else {
            Lit::No
        }
    }

    fn lit_by(&self, set: &FxHashSet<Prim>, p: Prim) -> bool {
        set.contains(&p) || self.part_of.get(&p).is_some_and(|b| set.contains(b))
    }

    fn selected_in(&self, id: TileId, t: &Tile, selection: &FxHashSet<Prim>) -> u64 {
        let key = (t.version, self.selected.2, self.parts_version);
        if let Some(&(k, sum)) = self.tile_lit.borrow().get(&id)
            && k == key
        {
            return sum;
        }
        let sum = t.prims.iter().filter(|&&p| self.lit_by(selection, p)).fold(0u64, |a, p| a.wrapping_add(crate::cache::hash_of(p)));
        self.tile_lit.borrow_mut().insert(id, (key, sum));
        sum
    }

    fn shown_meshes(&self) -> impl Iterator<Item = &Mesh3d> {
        self.shown.iter().filter_map(|id| self.tiles.get(id)).flat_map(|t| &t.meshes).filter(|m| self.layer_on(m.layer))
    }

    fn export_params(&self, layers: &[Layer3d], path: &str) -> Value {
        let at = self.origin.map(|o| place(o, self.focus()));
        let mut ids: Vec<&str> = layers.iter().filter(|l| self.layer_on(l.id)).map(|l| l.id).collect();
        let terrain = self.relief_on().then(|| self.terrain_source.name());
        if terrain.is_some() {
            ids.push("terrain");
        }
        let mut p = json!({ "path": path, "reach": self.reach, "layers": ids, "below": self.below });
        if let Some(at) = at {
            p["at"] = json!([at.lat(), at.lon()]);
        }
        if let Some(t) = terrain {
            p["terrain"] = json!(t);
        }
        p
    }

    fn follow_map(&mut self, map: LatLon) {
        if !self.follow || !self.open {
            self.followed = None;
            return;
        }
        const STILL: f32 = 0.05;
        let apart = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) > STILL;
        let o = self.origin;
        let map_moved = match (self.followed, o) {
            (Some((m, _)), Some(o)) => apart(local(o, m), local(o, map)),
            _ => true,
        };
        let at = match (self.followed, o) {
            (Some((_, f)), Some(o)) if !map_moved && apart(f, self.focus()) => {
                let at = place(o, self.focus());
                self.map_to = Some(at);
                at
            }
            _ if map_moved => map,
            _ => return,
        };
        self.place_origin(at);
        let o = self.origin.expect("an origin");
        self.set_focus(local(o, at));
        self.followed = Some((at, self.focus()));
    }

    fn follow_data(&mut self, l: &mapache_editor::Layer) {
        let now = (l.uid, l.ds.generation(), l.history.len_done());
        let Some(was) = self.data.replace(now) else { return };
        if was == now {
            return;
        }
        if was.0 != now.0 {
            self.forget();
            return;
        }
        let steps = now.2 as i64 - was.2 as i64;
        let (prims, places) = match steps {
            0 => {
                self.all_stale();
                return;
            }
            k if k > 0 => l.history.recent_changes(k as usize, true),
            k => l.history.recent_changes((-k) as usize, false),
        };
        let Some(o) = self.origin else { return };
        let ds = &l.ds;
        let mut b = BBox::EMPTY;
        let add = |p: Prim, b: &mut BBox| b.union(&ds.bbox_of_any(&[p]));
        let mut dirty: Vec<BBox> = Vec::new();
        for &p in &prims {
            let mut one = BBox::EMPTY;
            add(p, &mut one);
            let mut holders = vec![p];
            if let Prim::Node(n) = p {
                for w in ds.ways_of(n) {
                    add(Prim::Way(w), &mut one);
                    holders.push(Prim::Way(w));
                }
            }
            for h in holders {
                for &r in ds.relations_of(h).iter().filter(|&&r| shapes(ds, r)) {
                    for m in &ds.relation(r).members {
                        add(m.prim, &mut one);
                    }
                }
            }
            if let Prim::Relation(r) = p {
                for m in &ds.relation(r).members {
                    add(m.prim, &mut one);
                }
            }
            if !one.is_empty() {
                dirty.push(one);
            }
        }
        for &c in &places {
            b.extend(c);
        }
        if !b.is_empty() {
            dirty.push(b);
        }
        let margin = 30.0;
        let mut ids: FxHashSet<TileId> = FxHashSet::default();
        for bb in dirty {
            let (lo, hi) = (local(o, bb.min), local(o, bb.max));
            let (a, z) = (tile_of([(lo[0] - margin) as f64, (lo[1] - margin) as f64]), tile_of([(hi[0] + margin) as f64, (hi[1] + margin) as f64]));
            if (z.0 - a.0 + 1) as i64 * (z.1 - a.1 + 1) as i64 > 2000 {
                self.all_stale();
                return;
            }
            for i in a.0..=z.0 {
                for j in a.1..=z.1 {
                    ids.insert((i, j));
                }
            }
        }
        for id in ids {
            if let Some(t) = self.tiles.get_mut(&id) {
                t.stale = true;
            }
            for j in self.jobs.iter_mut().filter(|j| j.id == id) {
                j.outdated = true;
            }
        }
    }

    fn reground(&mut self, o: LatLon, s: &crate::terrain::Sampler, late: &[BBox]) {
        let changed = |id: TileId, grounded: bool| {
            let (min, max) = square(id);
            let b = Area3d { origin: o, min, max, below: false, far: false, relief: false }.bbox(30.0);
            (!grounded && s.covers(&b)) || late.iter().any(|l| l.intersects(&b))
        };
        for (id, tile) in self.tiles.iter_mut() {
            if changed(*id, tile.grounded) {
                tile.stale = true;
            }
        }
        for j in self.jobs.iter_mut() {
            if changed(j.id, j.grounded) {
                j.outdated = true;
            }
        }
    }

    fn all_stale(&mut self) {
        self.tiles.values_mut().for_each(|t| t.stale = true);
        self.jobs.iter_mut().for_each(|j| j.outdated = true);
    }

    fn make_tiles(&mut self, ctx: &egui::Context, editor: &Editor) {
        let mut i = 0;
        while i < self.jobs.len() {
            match self.jobs[i].rx.try_recv() {
                Ok(meshes) => {
                    let j = self.jobs.swap_remove(i);
                    self.versions += 1;
                    let tile = Tile::new(meshes, j.level, j.outdated, self.versions, j.grounded);
                    if let Some(l) = editor.layer() {
                        self.learn_parts(&l.ds, &tile.prims);
                    }
                    self.tiles.insert(j.id, tile);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    let j = self.jobs.swap_remove(i);
                    self.versions += 1;
                    self.tiles.insert(j.id, Tile::new(Vec::new(), j.level, false, self.versions, j.grounded));
                }
                Err(_) => i += 1,
            }
        }
        let Some(o) = self.origin else { return };
        let f = self.focus();
        let reach = self.reach as f64 + TILE * 0.75;
        let (a, z) = (tile_of([(f[0] as f64) - reach, (f[1] as f64) - reach]), tile_of([(f[0] as f64) + reach, (f[1] as f64) + reach]));
        let mut wanted: Vec<(f64, TileId, u8)> = Vec::new();
        for x in a.0..=z.0 {
            for y in a.1..=z.1 {
                let d = tile_distance((x, y), f);
                if d <= reach {
                    wanted.push((d, (x, y), detail(d)));
                }
            }
        }
        wanted.sort_by(|p, q| p.0.total_cmp(&q.0));
        self.shown = wanted.iter().map(|w| w.1).filter(|id| self.tiles.contains_key(id)).collect();
        let need: Vec<(TileId, u8)> = wanted
            .iter()
            .filter(|(_, id, level)| !self.jobs.iter().any(|j| j.id == *id) && self.tiles.get(id).is_none_or(|t| t.stale || t.level > *level))
            .map(|(_, id, level)| (*id, *level))
            .collect();
        self.since = if need.is_empty() && self.jobs.is_empty() { None } else { self.since.or(Some(Instant::now())) };
        let t0 = Instant::now();
        for (id, level) in need {
            if self.jobs.len() >= IN_FLIGHT || t0.elapsed().as_secs_f64() * 1000.0 > COPY_BUDGET_MS {
                break;
            }
            let (min, max) = square(id);
            let ground = self.ground();
            let area = Area3d { origin: o, min, max, below: self.below, far: level > 0, relief: ground.is_some() };
            let left_out = |l: &str| (level > 0 && SMALL.contains(&l)) || (level > 1 && DISTANT_OUT.contains(&l));
            let jobs = editor.mesh_jobs(&area, |l| self.layer_on(l) && !left_out(l));
            let grounded = ground.as_ref().is_some_and(|g| g.sampler.covers(&area.bbox(30.0)));
            let step = crate::terrain::step_for(level);
            let (tx, rx) = std::sync::mpsc::channel();
            let ctx2 = ctx.clone();
            std::thread::spawn(move || {
                let meshes: Vec<Mesh3d> = std::thread::scope(|s| {
                    let handles: Vec<_> = jobs.into_iter().map(|j| s.spawn(j)).collect();
                    handles.into_iter().filter_map(|h| h.join().ok()).flatten().collect()
                });
                let mut meshes = meshes;
                if let Some(g) = ground {
                    crate::terrain::apply(&mut meshes, &g, step);
                    meshes.push(crate::terrain::surface(&area, &g, step));
                }
                if tx.send(meshes).is_ok() {
                    ctx2.request_repaint();
                }
            });
            self.jobs.push(TileJob { id, level, grounded, outdated: false, rx });
        }
        let keep = self.shown.len().max(wanted.len()) + KEEP;
        if self.tiles.len() > keep {
            let mut far: Vec<(f64, TileId)> = self.tiles.keys().filter(|id| !self.shown.contains(id)).map(|&id| (tile_distance(id, f), id)).collect();
            far.sort_by(|p, q| q.0.total_cmp(&p.0));
            for (_, id) in far.into_iter().take(self.tiles.len() - keep) {
                self.tiles.remove(&id);
                self.gpu_tiles.remove(&id);
                self.tile_lit.get_mut().remove(&id);
                if let Some(g) = self.gpu.as_mut() {
                    g.drop_tile(id);
                }
            }
        }
        if !self.jobs.is_empty() || self.since.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn ui(&mut self, ctx: &egui::Context, editor: &Editor, rs: Option<&egui_wgpu::RenderState>, hover: &[Prim], map: LatLon, imagery: &mut crate::imagery::Imagery) -> Vec<ActionCall> {
        let mut out = Vec::new();
        self.earth = editor.on_earth();
        if self.open {
            self.reframe();
        }
        if !self.open {
            if let (Some(gpu), Some(rs)) = (self.gpu.as_mut(), rs) {
                gpu.release(rs);
                self.gpu_tiles.clear();
                self.back_key = None;
                self.ground_key = None;
            }
            self.was_open = false;
            if let Some(left) = self.closed(Instant::now()) {
                ctx.request_repaint_after(left);
            }
            return out;
        }
        self.closed_since = None;
        thread_local! {
            static BLANK: &'static mapache_editor::Layer = Box::leak(Box::new(mapache_editor::Layer::new("", mapache_core::DataSet::new(), None)));
        }
        let l = editor.layer().unwrap_or_else(|| BLANK.with(|b| *b));
        if !std::mem::replace(&mut self.was_open, true) {
            if self.data.is_some_and(|d| d.0 == l.uid && d.1 != l.ds.generation()) {
                self.all_stale();
            }
            if self.data.is_some_and(|d| d.0 == l.uid) {
                self.data = Some((l.uid, l.ds.generation(), l.history.len_done()));
            }
        }
        self.follow_map(map);
        self.follow_data(l);
        self.follow_terrain(ctx);
        let layers = listed(editor.layers_3d());
        let settings = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for x in &layers {
                (x.id, x.fallback, self.layer_on(x.id)).hash(&mut h);
            }
            self.below.hash(&mut h);
            self.relief_on().hash(&mut h);
            self.terrain_source.hash(&mut h);
            h.finish()
        };
        if settings != self.settings {
            self.settings = settings;
            self.all_stale();
        }
        self.make_tiles(ctx, editor);
        let same = self.hover_from.1 == self.parts_version && self.hover_from.0.len() == hover.len() + usize::from(self.pointed.is_some()) && self.hover_from.0.iter().copied().eq(hover.iter().copied().chain(self.pointed));
        if !same {
            let from: Vec<Prim> = hover.iter().copied().chain(self.pointed).collect();
            let mut lit: FxHashSet<Prim> = from.iter().copied().collect();
            if !lit.is_empty() {
                let parts: Vec<Prim> = self.part_of.iter().filter(|(_, b)| lit.contains(*b)).map(|(&p, _)| p).collect();
                lit.extend(parts);
            }
            self.hover_from = (from, self.parts_version);
            self.hover = lit;
        }
        if self.separate && !self.embed_only && !ctx.embed_viewports() {
            let start = *self.window_start.get_or_insert(self.window_rect);
            let builder = egui::ViewportBuilder::default().with_title(tr("3D view")).with_min_inner_size([480.0, 320.0]);
            let builder = match start {
                Some(r) => builder.with_position([r[0], r[1]]).with_inner_size([r[2], r[3]]),
                None => builder.with_inner_size([1000.0, 700.0]),
            };
            ctx.show_viewport_immediate(egui::ViewportId::from_hash_of("view3d"), builder, |ui, _| {
                egui::CentralPanel::default().show(ui, |ui| self.contents(ui, &layers, l, rs, imagery, &mut out));
                let (close, whole, outer, inner) = ui.input(|i| {
                    let v = i.viewport();
                    (v.close_requested(), v.fullscreen == Some(true) || v.maximized == Some(true), v.outer_rect, v.inner_rect)
                });
                if close {
                    self.open = false;
                }
                if let (false, Some(o), Some(i)) = (whole, outer, inner) {
                    self.window_rect = Some([o.min.x, o.min.y, i.width(), i.height()]);
                }
            });
        } else {
            self.window_start = None;
            let mut open = true;
            let mut maximized = self.maximized;
            let id = egui::Id::unique("view3d");
            crate::ui::maximizable_window(ctx, id, tr("3D view"), &crate::icons::with("box", tr("3D view")), self.room, [1000.0, 640.0], &mut maximized, &mut open, true, |ui| {
                self.contents(ui, &layers, l, rs, imagery, &mut out);
            });
            self.maximized = maximized;
            if !open {
                self.open = false;
            }
        }
        if !self.open {
            self.window_start = None;
        }
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn contents(&mut self, ui: &mut egui::Ui, layers: &[Layer3d], l: &mapache_editor::Layer, rs: Option<&egui_wgpu::RenderState>, imagery: &mut crate::imagery::Imagery, out: &mut Vec<ActionCall>) {
        let right_w = ui.data(|d| d.get_temp::<f32>(egui::Id::unique("view3d_bar_right"))).unwrap_or(240.0);
        let mut wrapped = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = crate::theme::space::M;
            crate::ui::segments(ui, |s| {
                for (m, icon, name) in [(Mode::Shaded, "box", tr("Shaded")), (Mode::Color, "palette", tr("Color")), (Mode::Wireframe, "scan", tr("Wireframe"))] {
                    if s.add(self.mode == m, crate::icons::with(icon, name)).clicked() {
                        self.mode = m;
                    }
                }
            });
            ui.separator();
            let shown = crate::icons::with("layers", tr("Layers"));
            let width = crate::ui::select_width(ui, [shown.as_str()]);
            egui::ComboBox::from_id_salt("view3d_layers").selected_text(shown).width(width).height(f32::INFINITY).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
                for x in layers {
                    let mut on = self.layer_on(x.id);
                    if ui.checkbox(&mut on, tr(x.name)).changed() {
                        self.set_layer(x.id, on);
                    }
                }
                ui.separator();
                ui.checkbox(&mut self.below, tr("Below ground")).on_hover_text(tr("Levels below ground, parts underground and tunnels, under the ground"));
                ui.add_enabled_ui(imagery.has_visible(), |ui| {
                    ui.checkbox(&mut self.imagery, tr("Imagery on the ground")).on_hover_text(tr("The map's top imagery under the 3D view, in place of the Ground and Water layers")).on_disabled_hover_text(tr("Show an imagery layer on the map first"));
                });
                ui.add_enabled_ui(self.earth, |ui| {
                    ui.checkbox(&mut self.relief, tr("Terrain")).on_hover_text(tr("The ground's elevation, downloaded while on")).on_disabled_hover_text(tr("Elevation is only for real places. This map has none, so its ground is flat"));
                });
                ui.add_enabled_ui(self.relief_on(), |ui| {
                    ui.indent("terrain_source", |ui| {
                        use crate::terrain::Source;
                        ui.radio_value(&mut self.terrain_source, Source::Tiles, tr("Worldwide: Terrain Tiles")).on_hover_text(tr("Terrain Tiles from AWS, about 30 m apart, and in towns partly the tops of buildings and trees"));
                        ui.radio_value(&mut self.terrain_source, Source::Ign, tr("Spain: IGN MDT")).on_hover_text(tr("The IGN's bare-earth model, 5 m apart (LiDAR); Terrain Tiles outside Spain and at sea"));
                    });
                });
                ui.checkbox(&mut self.guessed, tr("Show untagged")).on_hover_text(tr("Tint in orange what is drawn with a usual value because it isn't tagged, such as a building's height, a road's width, a tree's height or a bridge's layer"));
            });
            let km = |r: u32| if r < 1000 { format!("{r} m") } else { format!("{} km", r / 1000) };
            let reaches: Vec<String> = REACHES.iter().map(|&r| crate::icons::with("radius", &km(r))).collect();
            let width = crate::ui::select_width(ui, reaches.iter().map(String::as_str));
            egui::ComboBox::from_id_salt("view3d_reach")
                .selected_text(crate::icons::with("radius", &km(self.reach)))
                .width(width)
                .height(f32::INFINITY)
                .show_ui(ui, |ui| {
                    for r in REACHES {
                        ui.selectable_value(&mut self.reach, r, km(r));
                    }
                })
                .response
                .on_hover_text(tr("How far the view reaches"));
            ui.separator();
            ui.checkbox(&mut self.select, tr("Select")).on_hover_text(tr("Point at things to light and name them, click to select them; off, the pointer only moves the view"));
            ui.checkbox(&mut self.follow, tr("Follow the map")).on_hover_text(tr("The view and the 2D map move together, each going where the other goes"));
            let mut walk = self.walk;
            if ui.checkbox(&mut walk, tr("Walk")).on_hover_text(crate::i18n::trf("Walk at eye height. Drag to look around, W A S D to move ({shift} faster)", &[("shift", &crate::icons::shortcut("Shift"))])).changed() {
                self.set_walk(walk);
            }
            if self.since.is_some_and(|s| s.elapsed().as_millis() > 150) {
                ui.spinner();
            }
            if ui.available_width() >= right_w + crate::theme::space::L {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| self.bar_right(ui, layers, out));
            } else {
                wrapped = true;
            }
        });
        if wrapped {
            let h = ui.spacing().interact_size.y;
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), h), egui::Layout::right_to_left(egui::Align::Center), |ui| self.bar_right(ui, layers, out));
        }
        if layers.is_empty() {
            ui.add_space(crate::theme::space::L);
            ui.label(crate::theme::hint(tr("Nothing to draw. Turn on the 3D view or Buildings module in Settings → Modules")));
        }
        let line = ui.text_style_height(&egui::TextStyle::Body) + ui.spacing().item_spacing.y;
        let size = (ui.available_size() - Vec2::new(0.0, line)).max(Vec2::new(200.0, 160.0));
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        self.camera(ui, &resp);
        if self.selected.0 != Some(l.selection_version()) {
            self.selected = (Some(l.selection_version()), l.selection().iter().copied().collect(), self.selected.2 + 1);
        }
        let selection = std::mem::take(&mut self.selected.1);
        let picked = self.paint(ui, rect, &selection, resp.hover_pos().filter(|_| self.select), rs, &l.ds, imagery);
        self.selected.1 = selection;
        if picked != self.pointed {
            self.pointed = picked;
            ui.ctx().request_repaint();
        }
        let what = picked.map(|p| {
            let name = pointed_name(&l.ds, p);
            let top = self.shown_meshes().filter(|m| !m.flat).flat_map(|m| &m.tris).filter(|t| t.prim == p).flat_map(|t| t.p).map(|q| q[2]).fold(0.0f32, f32::max);
            if top > 0.5 { trf("{name} · {h} m", &[("name", &name), ("h", &format!("{top:.0}"))]) } else { name }
        });
        let n: usize = self.shown_meshes().map(|m| m.objects).sum();
        let count = crate::i18n::trnf("{n} object within {r} m", "{n} objects within {r} m", n, &[("n", &n), ("r", &self.reach)]);
        let note = self.relief_on().then(|| match self.terrain.as_ref().and_then(|t| t.last_error.clone()).filter(|_| self.datum.is_none()) {
            Some(e) => e,
            None if self.terrain_source == crate::terrain::Source::Ign => tr(crate::terrain::IGN_CREDIT).to_string(),
            None => tr(crate::terrain::CREDIT).to_string(),
        });
        let (row, _) = ui.allocate_exact_size(Vec2::new(rect.width(), ui.text_style_height(&egui::TextStyle::Body)), Sense::hover());
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(row).layout(egui::Layout::right_to_left(egui::Align::Center)));
        ui.label(crate::theme::hint(count));
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            if let Some(note) = &note {
                ui.add(egui::Label::new(crate::theme::hint(note)).truncate()).on_hover_text(crate::terrain::CREDITS);
            }
            if let Some(what) = what {
                if note.is_some() {
                    ui.label(crate::theme::hint("·"));
                }
                ui.add(egui::Label::new(crate::theme::hint(what)).truncate());
            }
        });
        if let Some(p) = picked
            && resp.clicked()
        {
            out.push(ActionCall::new("selection.set", json!({ "ids": [l.ds.osm_id(p).to_string()] })));
        }
    }

    fn bar_right(&mut self, ui: &mut egui::Ui, layers: &[Layer3d], out: &mut Vec<ActionCall>) {
        ui.spacing_mut().item_spacing.x = crate::theme::space::M;
        let named = |name: &str, what: &str| format!("{name}\n{what}");
        if !self.embed_only && !ui.ctx().embed_viewports() {
            if self.separate {
                let full = ui.input(|i| i.viewport().fullscreen == Some(true));
                if crate::ui::square_icon_button(ui, "fullscreen", full).on_hover_text(named(tr("Full screen"), tr("The 3D view's window over the whole screen; again to leave it"))).clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
                }
                if crate::ui::square_icon_button(ui, "picture-in-picture", false).on_hover_text(named(tr("Into the main window"), tr("Show the 3D view inside Mapache's window again"))).clicked() {
                    self.separate = false;
                }
            } else if crate::ui::square_icon_button(ui, "external-link", false).on_hover_text(named(tr("Own window"), tr("Show the 3D view in a window of its own, to move it to another screen or desktop or make it full screen"))).clicked() {
                self.separate = true;
            }
        }
        if crate::ui::square_icon_button(ui, "download", false).on_hover_text(named(tr("Export…"), tr("Write what the view shows as glTF (.glb) or OBJ, around where it looks and as far as it reaches, with its layers and terrain"))).clicked()
            && let Some(path) = crate::file_dialog::FileDialog::new().set_file_name("3d-view.glb").add_filter("glTF", &["glb"]).add_filter("OBJ", &["obj"]).save_file()
        {
            out.push(ActionCall::new("view3d.export", self.export_params(layers, &path.to_string_lossy())));
        }
        let w = ui.min_rect().width();
        ui.data_mut(|d| d.insert_temp(egui::Id::unique("view3d_bar_right"), w));
    }

    pub fn takes_key(&self, k: &egui::KeyboardShortcut) -> bool {
        self.open && self.walk && self.walk_hovered && matches!(k.logical_key, egui::Key::W | egui::Key::A | egui::Key::S | egui::Key::D) && !k.modifiers.command && !k.modifiers.alt
    }

    fn camera(&mut self, ui: &egui::Ui, resp: &egui::Response) {
        let d = resp.drag_delta();
        self.walk_hovered = self.walk && resp.hovered();
        if self.walk {
            if resp.dragged() {
                self.yaw -= d.x * 0.004;
                self.look = (self.look + d.y * 0.004).clamp(-1.3, 1.3);
            }
            if resp.hovered() && !ui.ctx().egui_wants_keyboard_input() {
                let (dt, fast, keys) = ui.input(|i| {
                    let k = |key| i.key_down(key);
                    (i.stable_dt.min(0.1), i.modifiers.shift, [k(egui::Key::W), k(egui::Key::S), k(egui::Key::A), k(egui::Key::D)])
                });
                let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                let ahead = (keys[0] as i32 - keys[1] as i32) as f32 + scroll * 0.02 / (WALK_SPEED * dt.max(1e-3));
                let side = (keys[3] as i32 - keys[2] as i32) as f32;
                if ahead != 0.0 || side != 0.0 {
                    let step = WALK_SPEED * if fast { 4.0 } else { 1.0 } * dt;
                    let (s, c) = self.yaw.sin_cos();
                    self.eye[0] += (-s * ahead + c * side) * step;
                    self.eye[1] += (c * ahead + s * side) * step;
                    ui.ctx().request_repaint();
                }
            }
            return;
        }
        let moving = resp.dragged_by(egui::PointerButton::Secondary) || (resp.dragged_by(egui::PointerButton::Primary) && ui.input(|i| i.modifiers.shift));
        if moving {
            let k = self.dist / 400.0;
            let (s, c) = self.yaw.sin_cos();
            self.target[0] -= (d.x * c + d.y * s) * k;
            self.target[1] += (-d.x * s + d.y * c) * k;
        } else if resp.dragged_by(egui::PointerButton::Primary) {
            self.yaw -= d.x * 0.008;
            self.pitch = (self.pitch + d.y * 0.006).clamp(0.05, 1.5);
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.dist = (self.dist * (1.0 - scroll * 0.0015)).clamp(10.0, 3000.0);
            }
            let pinch = ui.input(|i| i.zoom_delta());
            if (pinch - 1.0).abs() > 1e-4 {
                self.dist = (self.dist / pinch).clamp(10.0, 3000.0);
            }
        }
        if resp.double_clicked() && self.pointed.is_none() {
            (self.yaw, self.pitch, self.dist) = (0.6, 0.55, 350.0);
        }
    }

    fn cam(&self, rect: egui::Rect) -> Cam {
        let (sy, cy) = self.yaw.sin_cos();
        let (eye, f) = if self.walk {
            let (sp, cp) = self.look.sin_cos();
            (self.eye, [-cp * sy, cp * cy, -sp])
        } else {
            let (sp, cp) = self.pitch.sin_cos();
            let t = self.target;
            let eye = [t[0] + self.dist * cp * sy, t[1] - self.dist * cp * cy, t[2] + self.dist * sp];
            (eye, norm(sub(t, eye)))
        };
        let right = norm(cross(f, [0.0, 0.0, 1.0]));
        let up = cross(right, f);
        Cam { eye, f, right, up, focal: rect.height().min(rect.width()) * 0.9, rect }
    }

    fn color(&self, t: &Tri3d, layer: &str, selection: &FxHashSet<Prim>, accent: Color32) -> Color32 {
        self.color_lit(t, layer, self.lit_of(selection, t.prim), accent, norm(normal(&t.p)))
    }

    fn color_lit(&self, t: &Tri3d, layer: &str, lit: Lit, accent: Color32, n: [f32; 3]) -> Color32 {
        let light = norm(LIGHT);
        let base = match self.mode {
            Mode::Shaded => shade(layer, t.face, t.color),
            _ => Color32::from_rgb(t.color[0], t.color[1], t.color[2]),
        };
        let col = scale(base, 0.55 + 0.45 * dot(n, light).abs());
        let col = if self.guessed && t.guessed { col.lerp_to_gamma(GUESS, 0.55) } else { col };
        let col = match lit {
            Lit::Hovered => col.lerp_to_gamma(HOVER, 0.55),
            Lit::Selected => col.lerp_to_gamma(accent, 0.45),
            Lit::No => col,
        };
        if t.under { col.lerp_to_gamma(Color32::from_rgb(0x40, 0x46, 0x50), 0.6) } else { col }
    }

    fn edge_color(&self, e: &Edge3d, selection: &FxHashSet<Prim>, ink: Color32, floor_ink: Color32) -> Color32 {
        if e.floor {
            floor_ink
        } else if self.mode == Mode::Wireframe && self.hover.contains(&e.prim) {
            HOVER
        } else if self.mode == Mode::Wireframe && self.lit_by(selection, e.prim) {
            SELECTED
        } else {
            ink
        }
    }

    fn tile_geometry(&self, t: &Tile, selection: &FxHashSet<Prim>, ink: Color32, floor_ink: Color32, ground_colour: Color32) -> Geometry {
        let v = Vert::new;
        let light = norm(LIGHT);
        let ground: Vec<Vert> = t
            .meshes
            .iter()
            .filter(|m| m.layer == "terrain")
            .flat_map(|m| m.tris.iter().enumerate().map(move |(k, tr)| (m, k, tr)))
            .flat_map(|(m, k, tr)| {
                let face = norm(normal(&tr.p));
                let ns = m.normals.get(k).copied().unwrap_or([face; 3]);
                [0, 1, 2].map(|i| v(tr.p[i], scale(ground_colour, 0.45 + 0.75 * dot(ns[i], light).max(0.0))))
            })
            .collect();
        let mut flat: Vec<(i32, Vec<Vert>)> = Vec::new();
        let mut tris = Vec::new();
        let mut lines = Vec::new();
        let mut lit = Vec::new();
        for m in t.meshes.iter().filter(|m| self.drawn(m.layer)) {
            if self.mode != Mode::Wireframe {
                let out: &mut Vec<Vert> = if m.flat {
                    let k = match flat.iter().position(|f| f.0 == m.order) {
                        Some(k) => k,
                        None => {
                            flat.push((m.order, Vec::new()));
                            flat.len() - 1
                        }
                    };
                    &mut flat[k].1
                } else {
                    &mut tris
                };
                for (k, tr) in m.tris.iter().enumerate() {
                    let l = self.lit_of(selection, tr.prim);
                    let vs = match m.normals.get(k) {
                        Some(ns) => [0, 1, 2].map(|i| v(tr.p[i], self.color_lit(tr, m.layer, l, SELECTED, ns[i]))),
                        None => {
                            let c = self.color_lit(tr, m.layer, l, SELECTED, norm(normal(&tr.p)));
                            tr.p.map(|p| v(p, c))
                        }
                    };
                    out.extend_from_slice(&vs);
                    if !m.flat && l != Lit::No {
                        lit.extend_from_slice(&vs);
                    }
                }
            }
            lines.extend(m.edges.iter().flat_map(|e| {
                let c = self.edge_color(e, selection, ink, floor_ink);
                [v(e.a, c), v(e.b, c)]
            }));
        }
        (ground, flat, tris, lines, lit)
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(&mut self, ui: &egui::Ui, rect: egui::Rect, selection: &FxHashSet<Prim>, pointer: Option<Pos2>, rs: Option<&egui_wgpu::RenderState>, ds: &mapache_core::DataSet, imagery: &mut crate::imagery::Imagery) -> Option<Prim> {
        self.imagery_laid = self.imagery && imagery.has_visible() && rs.is_some();
        let painter = ui.painter_at(rect);
        let dark = ui.visuals().dark_mode;
        let sky = if dark { Color32::from_rgb(0x1c, 0x20, 0x26) } else { Color32::from_rgb(0xdc, 0xe6, 0xf0) };
        let grey = self.mode != Mode::Color;
        let wire_dark = dark && self.mode == Mode::Wireframe;
        let ground = match (dark, grey) {
            _ if wire_dark => Color32::from_rgb(0x26, 0x2a, 0x31),
            (_, true) => Color32::from_gray(0xb0),
            (true, false) => Color32::from_rgb(0x2c, 0x31, 0x2b),
            (false, false) => Color32::from_rgb(0xd6, 0xd8, 0xcc),
        };
        let grid = match (dark, grey) {
            _ if wire_dark => Color32::from_rgb(0x33, 0x38, 0x41),
            (_, true) => Color32::from_gray(0xa2),
            (true, false) => Color32::from_rgb(0x3a, 0x40, 0x39),
            (false, false) => Color32::from_rgb(0xc4, 0xc6, 0xba),
        };
        let cam = self.cam(rect);
        let relief = self.ground().is_some();
        let terrain_colour = match (dark, grey) {
            _ if wire_dark => Color32::from_rgb(0x30, 0x35, 0x3d),
            (_, true) => Color32::from_gray(0xb8),
            (true, false) => Color32::from_rgb(0x62, 0x6b, 0x5a),
            (false, false) => Color32::from_rgb(0xd8, 0xdb, 0xcc),
        };
        let ink = self.edge_ink(dark);
        let floor_ink = if self.mode == Mode::Wireframe { ink.lerp_to_gamma(ground, 0.6) } else { Color32::from_rgb(0x8a, 0x88, 0x82) };
        let f = self.focus();
        let g = (self.reach as f64 + TILE) as f32;
        let (cx, cy) = ((f[0] / 50.0).round() * 50.0, (f[1] / 50.0).round() * 50.0);
        match rs {
            Some(rs) => {
                let gpu = self.gpu.get_or_insert_with(|| crate::view3d_gpu::Gpu::new(&rs.device));
                let back_key = crate::cache::hash_of(&(ground, grid, cx.to_bits(), cy.to_bits(), g.to_bits()));
                if self.back_key != Some(back_key) {
                    let v = Vert::new;
                    let back = [[-g, -g], [g, -g], [g, g], [-g, -g], [g, g], [-g, g]].map(|p| v([cx + p[0], cy + p[1], 0.0], ground));
                    let n = (2.0 * g / 50.0) as i32;
                    let mut lines = Vec::new();
                    for i in 0..=n {
                        let k = -g + 50.0 * i as f32;
                        lines.extend([v([cx + k, cy - g, 0.0], grid), v([cx + k, cy + g, 0.0], grid), v([cx - g, cy + k, 0.0], grid), v([cx + g, cy + k, 0.0], grid)]);
                    }
                    gpu.set_back(&rs.device, &back, &lines);
                    self.back_key = Some(back_key);
                }
                let look = crate::cache::hash_of(&(dark, self.mode, self.guessed, self.imagery_laid, &self.layers));
                let mut updates = Vec::new();
                for id in &self.shown {
                    let Some(t) = self.tiles.get(id) else { continue };
                    let key = {
                        use std::hash::{Hash, Hasher};
                        let mut h = std::collections::hash_map::DefaultHasher::new();
                        (t.version, look, self.selected_in(*id, t, selection)).hash(&mut h);
                        let sum = |a: u64, p: &Prim| a.wrapping_add(crate::cache::hash_of(p));
                        let lit = if self.hover.len() <= t.prims.len() { self.hover.iter().filter(|p| t.prims.contains(*p)).fold(0, sum) } else { t.prims.iter().filter(|p| self.hover.contains(*p)).fold(0, sum) };
                        lit.hash(&mut h);
                        h.finish()
                    };
                    if self.gpu_tiles.get(id) != Some(&key) {
                        updates.push((*id, key, self.tile_geometry(t, selection, ink, floor_ink, terrain_colour)));
                    }
                }
                let pieces = if self.imagery_laid { self.ground_pieces(imagery) } else { Vec::new() };
                let key = self.imagery_key(&pieces, relief);
                let new_ground = (self.ground_key != Some(key)).then(|| self.ground_verts(&pieces));
                let gpu = self.gpu.as_mut().expect("a GPU");
                for (id, key, (surface, flat, tris, lines, lit)) in updates {
                    gpu.set_tile(&rs.device, id, &surface, &flat, &tris, &lines, &lit);
                    self.gpu_tiles.insert(id, key);
                }
                let ppp = ui.ctx().pixels_per_point();
                let size = [(rect.width() * ppp).round().max(1.0) as u32, (rect.height() * ppp).round().max(1.0) as u32];
                if let Some(quads) = new_ground {
                    if gpu.set_ground(rs, &quads) {
                        self.ground_key = Some(key);
                    } else {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    }
                }
                let id = gpu.render(rs, size, cam.mvp(), rgba(sky), &self.shown, relief);
                painter.image(id, rect, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
            }
            None => {
                self.paint_cpu(&painter, &cam, selection, sky, ground, grid, [cx, cy], g);
                for e in self.shown_meshes().flat_map(|m| &m.edges) {
                    if let (Some(a), Some(b)) = (cam.project(e.a), cam.project(e.b)) {
                        painter.line_segment([a.0, b.0], egui::Stroke::new(1.0, self.edge_color(e, selection, ink, ink.lerp_to_gamma(sky, 0.6))));
                    }
                }
            }
        }
        self.labels(&painter, &cam, ds);
        let t = f;
        if let (Some(a), Some(b)) = (cam.project([t[0], t[1], 0.0]), cam.project([t[0], t[1] + 20.0, 0.0])) {
            let dir = (b.0 - a.0).normalized();
            if dir.x.is_finite() {
                let at = rect.right_top() + Vec2::new(-26.0, 26.0);
                let n_at = at + dir * 18.0;
                painter.circle_filled(at, 14.0, Color32::from_black_alpha(120));
                painter.arrow(at - dir * 9.0, dir * 18.0, egui::Stroke::new(2.0, Color32::WHITE));
                painter.circle_filled(n_at, 7.0, crate::ui::diagram::overlay_pill_bg());
                painter.text(n_at, egui::Align2::CENTER_CENTER, "N", egui::FontId::proportional(crate::theme::size::SMALL), crate::ui::diagram::overlay_pill_ink());
            }
        }
        let p = pointer.filter(|p| rect.contains(*p))?;
        let c = rect.center();
        let ray = norm([0, 1, 2].map(|i| cam.f[i] + cam.right[i] * (p.x - c.x) / cam.focal - cam.up[i] * (p.y - c.y) / cam.focal));
        let mut best: Option<(bool, f32, Prim)> = None;
        for t in self.shown.iter().filter_map(|id| self.tiles.get(id)).filter(|t| meets_box(cam.eye, ray, t.lo, t.hi)) {
            for m in t.meshes.iter().filter(|m| self.drawn(m.layer)) {
                for tr in &m.tris {
                    if tr.under && !self.below {
                        continue;
                    }
                    if let Some(d) = hit(cam.eye, ray, &tr.p) {
                        let better = match best {
                            None => true,
                            Some((flat, bd, _)) => match (flat, m.flat) {
                                (true, false) => true,
                                (false, true) => false,
                                (false, false) => d < bd,
                                (true, true) => true,
                            },
                        };
                        if better {
                            best = Some((m.flat, d, tr.prim));
                        }
                    }
                }
            }
        }
        best.map(|(_, _, prim)| prim)
    }

    fn ground_pieces(&self, imagery: &mut crate::imagery::Imagery) -> Vec<GroundPiece> {
        let Some(o) = self.origin else { return Vec::new() };
        let f = self.focus();
        let east = mapache_core::geodesy::mercator_scales(o.lat()).0.max(0.01);
        let mut out = Vec::new();
        let far = self.reach as f32 + TILE as f32;
        for (half, mpp) in [(far, (2.0 * far as f64) / (8.0 * 256.0)), (300.0, 0.3)] {
            let tl = place(o, [f[0] - half, f[1] + half]).project();
            let br = place(o, [f[0] + half, f[1] - half]).project();
            let Some((tiles, off)) = imagery.ground(tl, br, mpp / east) else { continue };
            let off = [off[0] as f32, off[1] as f32];
            for t in tiles {
                let sw = local(o, LatLon::from_en(t.world[0]));
                let ne = local(o, LatLon::from_en(t.world[1]));
                out.push((t.texture, [sw[0] + off[0], sw[1] + off[1], ne[0] + off[0], ne[1] + off[1]], t.uv));
            }
        }
        out
    }

    fn imagery_key(&self, pieces: &[GroundPiece], relief: bool) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        for (id, r, uv) in pieces {
            id.hash(&mut h);
            bytemuck::cast_slice::<f32, u8>(r).hash(&mut h);
            bytemuck::cast_slice::<[f32; 2], u8>(uv).hash(&mut h);
        }
        (self.datum.map(f32::to_bits), relief).hash(&mut h);
        if relief {
            self.terrain_seen.hash(&mut h);
            for [x0, y0, x1, y1] in pieces.iter().map(|p| p.1) {
                let (a, b) = (tile_of([x0 as f64, y0 as f64]), tile_of([x1 as f64, y1 as f64]));
                for i in a.0.min(b.0)..=a.0.max(b.0) {
                    for j in a.1.min(b.1)..=a.1.max(b.1) {
                        self.tiles.get(&(i, j)).map(|t| t.level).hash(&mut h);
                    }
                }
            }
        }
        h.finish()
    }

    fn ground_verts(&self, pieces: &[GroundPiece]) -> Vec<(egui::TextureId, Vec<crate::view3d_gpu::TexVert>)> {
        use crate::view3d_gpu::TexVert;
        let ground = self.ground();
        let f = self.focus();
        let mut lattices: Vec<(f64, crate::terrain::Lattice)> = Vec::new();
        let mut out = Vec::with_capacity(pieces.len());
        for (tex, [x0, y0, x1, y1], [[u0, v0], [u1, v1]]) in pieces.iter().copied() {
            let uv = |x: f64, y: f64| {
                let (a, b) = (((x as f32 - x0) / (x1 - x0)).clamp(0.0, 1.0), ((y as f32 - y0) / (y1 - y0)).clamp(0.0, 1.0));
                [u0 + (u1 - u0) * a, v1 + (v0 - v1) * b]
            };
            let Some(g) = ground.as_ref() else {
                let v = |x: f32, y: f32| TexVert { pos: [x, y, 0.0], uv: uv(x as f64, y as f64) };
                out.push((tex, vec![v(x0, y0), v(x1, y0), v(x1, y1), v(x0, y0), v(x1, y1), v(x0, y1)]));
                continue;
            };
            let rect = vec![[x0 as f64, y0 as f64], [x1 as f64, y0 as f64], [x1 as f64, y1 as f64], [x0 as f64, y1 as f64]];
            let mut verts = Vec::new();
            for part in crate::terrain::cut(rect, TILE, false) {
                let c = part.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0] / part.len() as f64, s[1] + p[1] / part.len() as f64]);
                let id = tile_of(c);
                let level = self.tiles.get(&id).map_or_else(|| detail((c[0] - f[0] as f64).hypot(c[1] - f[1] as f64)), |t| t.level);
                let step = crate::terrain::step_for(level);
                let i = match lattices.iter().position(|l| l.0 == step) {
                    Some(i) => i,
                    None => {
                        lattices.push((step, crate::terrain::Lattice::new(g, step)));
                        lattices.len() - 1
                    }
                };
                for piece in crate::terrain::cut(part, step, true) {
                    let lat = &mut lattices[i].1;
                    let v: Vec<TexVert> = piece.iter().map(|q| TexVert { pos: [q[0] as f32, q[1] as f32, lat.height(q[0], q[1]) + crate::terrain::LIFT * 0.5], uv: uv(q[0], q[1]) }).collect();
                    for k in 1..v.len() - 1 {
                        verts.extend([v[0], v[k], v[k + 1]]);
                    }
                }
            }
            out.push((tex, verts));
        }
        out
    }

    fn hidden(&self, eye: [f32; 3], at: [f32; 3], ground: Option<&crate::terrain::Ground>) -> bool {
        let d = sub(at, eye);
        let dist = dot(d, d).sqrt();
        let dir = norm(d);
        if ground.is_some_and(|g| g.blocks(eye, at)) {
            return true;
        }
        let before = |t: Option<f32>| t.is_some_and(|t| t < dist - 1.0);
        self.shown
            .iter()
            .filter_map(|id| self.tiles.get(id))
            .filter(|t| before(box_hit(eye, dir, t.lo, t.hi)))
            .any(|t| t.blocks.iter().any(|b| before(box_hit(eye, dir, b.0, b.1))))
    }

    fn labels(&self, painter: &egui::Painter, cam: &Cam, ds: &mapache_core::DataSet) {
        let ground = self.ground();
        let mut near: Vec<(f32, Pos2, &str, [f32; 3])> = self
            .shown_meshes()
            .flat_map(|m| &m.labels)
            .filter_map(|l| {
                let d = sub(l.at, cam.eye);
                let dist = dot(d, d).sqrt();
                if dist > LABEL_REACH {
                    return None;
                }
                let (at, _) = cam.project(l.at)?;
                cam.rect.contains(at).then_some((dist, at, ds.tag(l.prim, "name")?, l.at))
            })
            .collect();
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        let font = egui::FontId::proportional(crate::theme::size::SMALL);
        let mut taken: Vec<egui::Rect> = Vec::new();
        for (_, at, name, spot) in near.into_iter().take(LABELS * 2) {
            if taken.len() >= LABELS || self.hidden(cam.eye, spot, ground.as_ref()) {
                continue;
            }
            let galley = painter.layout_no_wrap(name.to_string(), font.clone(), Color32::WHITE);
            let r = egui::Rect::from_center_size(at - Vec2::new(0.0, galley.size().y), galley.size() + Vec2::new(8.0, 4.0));
            if taken.iter().any(|t| t.intersects(r)) {
                continue;
            }
            painter.rect_filled(r, 3.0, Color32::from_black_alpha(150));
            painter.galley(r.min + Vec2::new(4.0, 2.0), galley, Color32::WHITE);
            taken.push(r);
        }
    }

    fn edge_ink(&self, dark: bool) -> Color32 {
        match (self.mode, dark) {
            (Mode::Wireframe, true) => Color32::from_rgb(0xc8, 0xcc, 0xd2),
            (Mode::Wireframe, false) => Color32::from_rgb(0x3a, 0x3e, 0x44),
            (Mode::Color, _) => Color32::from_rgb(0x48, 0x4a, 0x4e),
            _ => Color32::from_rgb(0x30, 0x32, 0x36),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn paint_cpu(&self, painter: &egui::Painter, cam: &Cam, selection: &FxHashSet<Prim>, sky: Color32, ground: Color32, grid: Color32, at: [f32; 2], g: f32) {
        painter.rect_filled(cam.rect, 4.0, sky);
        let n = 16;
        let step = 2.0 * g / n as f32;
        for i in 0..n {
            for j in 0..n {
                let (x0, y0) = (at[0] - g + i as f32 * step, at[1] - g + j as f32 * step);
                let quad = [[x0, y0, 0.0], [x0 + step, y0, 0.0], [x0 + step, y0 + step, 0.0], [x0, y0 + step, 0.0]];
                if let Some(pts) = quad.iter().map(|&p| cam.project(p).map(|q| q.0)).collect::<Option<Vec<_>>>() {
                    painter.add(egui::Shape::convex_polygon(pts, ground, egui::Stroke::new(0.5, grid)));
                }
            }
        }
        if self.mode == Mode::Wireframe {
            return;
        }
        let mut flat: Vec<(i32, [Pos2; 3], Color32)> = Vec::new();
        let mut tris: Vec<(f32, [Pos2; 3], Color32)> = Vec::new();
        for m in self.shown_meshes() {
            for tr in &m.tris {
                let (Some(a), Some(b), Some(c)) = (cam.project(tr.p[0]), cam.project(tr.p[1]), cam.project(tr.p[2])) else { continue };
                let col = self.color(tr, m.layer, selection, SELECTED);
                if m.flat {
                    flat.push((m.order, [a.0, b.0, c.0], col));
                    continue;
                }
                let n = normal(&tr.p);
                if dot(n, sub(cam.eye, tr.p[0])) <= 0.0 {
                    continue;
                }
                tris.push(((a.1 + b.1 + c.1) / 3.0, [a.0, b.0, c.0], col));
            }
        }
        flat.sort_by_key(|f| f.0);
        tris.sort_by(|x, y| y.0.total_cmp(&x.0));
        let mut mesh = egui::Mesh::default();
        for (p, col) in flat.iter().map(|f| (f.1, f.2)).chain(tris.iter().map(|t| (t.1, t.2))) {
            let i = mesh.vertices.len() as u32;
            for q in p {
                mesh.colored_vertex(q, col);
            }
            mesh.add_triangle(i, i + 1, i + 2);
        }
        painter.add(egui::Shape::mesh(mesh));
    }
}

struct Cam {
    eye: [f32; 3],
    f: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    focal: f32,
    rect: egui::Rect,
}

impl Cam {
    fn project(&self, p: [f32; 3]) -> Option<(Pos2, f32)> {
        let v = sub(p, self.eye);
        let z = dot(v, self.f);
        let c = self.rect.center();
        (z > 0.5).then(|| (pos2(c.x + self.focal * dot(v, self.right) / z, c.y - self.focal * dot(v, self.up) / z), z))
    }

    fn mvp(&self) -> [[f32; 4]; 4] {
        let (s, u, f, e) = (self.right, self.up, self.f, self.eye);
        let view = [[s[0], u[0], -f[0], 0.0], [s[1], u[1], -f[1], 0.0], [s[2], u[2], -f[2], 0.0], [-dot(s, e), -dot(u, e), dot(f, e), 1.0]];
        let near = 0.5f32;
        let sx = self.focal / (self.rect.width() / 2.0);
        let sy = self.focal / (self.rect.height() / 2.0);
        let proj = [[sx, 0.0, 0.0, 0.0], [0.0, sy, 0.0, 0.0], [0.0, 0.0, 0.0, -1.0], [0.0, 0.0, near, 0.0]];
        let mut m = [[0.0f32; 4]; 4];
        for (c, col) in m.iter_mut().enumerate() {
            for (r, cell) in col.iter_mut().enumerate() {
                *cell = (0..4).map(|k| proj[k][r] * view[c][k]).sum();
            }
        }
        m
    }
}

fn norm(a: [f32; 3]) -> [f32; 3] {
    unit(a).unwrap_or_default()
}
fn scale(c: Color32, k: f32) -> Color32 {
    let f = |v: u8| (v as f32 * k).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

fn shade(layer: &str, face: Face3d, own: [u8; 3]) -> Color32 {
    let grey = |v: f32| {
        let v = v.clamp(0.0, 255.0) as u8;
        Color32::from_rgb(v, v, v)
    };
    match face {
        Face3d::Wall => grey(220.0),
        Face3d::Roof => grey(194.0),
        Face3d::Plain => {
            let base = match layer {
                "ground" => 208.0,
                "water" => 96.0,
                "roads" => 148.0,
                "railways" => 128.0,
                "barriers" => 176.0,
                "trees" => 150.0,
                "places" => 108.0,
                "buildings" => 200.0,
                _ => 184.0,
            };
            let lum = 0.2126 * own[0] as f32 + 0.7152 * own[1] as f32 + 0.0722 * own[2] as f32;
            grey(base + (lum - 200.0) * 0.25)
        }
    }
}

fn meets_box(o: [f32; 3], d: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> bool {
    box_hit(o, d, lo, hi).is_some()
}

fn box_hit(o: [f32; 3], d: [f32; 3], lo: [f32; 3], hi: [f32; 3]) -> Option<f32> {
    let (mut t0, mut t1) = (0.0f32, f32::MAX);
    for i in 0..3 {
        if d[i].abs() < 1e-9 {
            if o[i] < lo[i] || o[i] > hi[i] {
                return None;
            }
            continue;
        }
        let (a, b) = ((lo[i] - o[i]) / d[i], (hi[i] - o[i]) / d[i]);
        t0 = t0.max(a.min(b));
        t1 = t1.min(a.max(b));
        if t0 > t1 {
            return None;
        }
    }
    Some(t0)
}

fn hit(o: [f32; 3], d: [f32; 3], t: &[[f32; 3]; 3]) -> Option<f32> {
    let (e1, e2) = (sub(t[1], t[0]), sub(t[2], t[0]));
    let p = cross(d, e2);
    let det = dot(e1, p);
    if det.abs() < 1e-9 {
        return None;
    }
    let inv = 1.0 / det;
    let s = sub(o, t[0]);
    let u = dot(s, p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = cross(s, e1);
    let v = dot(d, q) * inv;
    if v < 0.0 || u + v > 1.0 {
        return None;
    }
    let dist = dot(e2, q) * inv;
    (dist > 0.5).then_some(dist)
}

pub(crate) fn pointed_name(ds: &mapache_core::DataSet, p: Prim) -> String {
    let building = match p {
        Prim::Way(w) if mapache_mod_buildings::kind(ds, p) == Some(mapache_mod_buildings::Kind::Part) => mapache_mod_buildings::building_of(ds, w),
        _ => None,
    };
    building.and_then(|b| ds.tag(b, "name")).map_or_else(|| ds.label(p), str::to_string)
}

fn shapes(ds: &mapache_core::DataSet, r: mapache_core::RelIdx) -> bool {
    mapache_core::multipolygon::is_multipolygon(ds, r) || ds.tag(Prim::Relation(r), "type") == Some("building")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imagery_is_laid_again_only_when_the_ground_under_it_changes() {
        let mut v = View3d::default();
        let tile = |level: u8, version: u64| Tile::new(Vec::new(), level, false, version, true);
        v.tiles.insert((0, 0), tile(0, 1));
        v.tiles.insert((5, 5), tile(0, 2));
        let pieces: Vec<GroundPiece> = vec![(egui::TextureId::Managed(7), [10.0, 10.0, 150.0, 150.0], [[0.0, 0.0], [1.0, 1.0]])];
        let key = v.imagery_key(&pieces, true);
        v.tiles.insert((0, 0), tile(0, 3));
        v.tiles.insert((5, 5), tile(2, 4));
        assert_eq!(v.imagery_key(&pieces, true), key);
        v.tiles.insert((0, 0), tile(1, 5));
        assert_ne!(v.imagery_key(&pieces, true), key);
        let key = v.imagery_key(&pieces, true);
        v.terrain_seen += 1;
        assert_ne!(v.imagery_key(&pieces, true), key);
    }

    #[test]
    fn what_the_imagery_lies_in_place_of_is_neither_drawn_nor_pointed_at() {
        let mut v = View3d::default();
        assert!(v.drawn("ground") && v.drawn("water") && v.drawn("roads") && !v.drawn("terrain"));
        v.imagery = true;
        assert!(v.drawn("ground") && v.drawn("water"));
        v.imagery_laid = true;
        assert!(!v.drawn("ground") && !v.drawn("water") && v.drawn("roads"));
        v.set_layer("roads", false);
        assert!(!v.drawn("roads"));
    }

    #[test]
    fn the_camera_s_target_is_measured_from_where_it_opened_after_the_origin_moved() {
        let mut v = View3d::default();
        let at = LatLon::from_degrees(40.0, -3.0);
        v.show_at(at);
        v.place_origin(LatLon::from_degrees(40.3, -3.0));
        let o = v.origin.unwrap();
        assert_ne!(o, at);
        v.apply("view3d.camera", &json!({ "target": [10.0, 20.0, 5.0] }), at);
        let want = local(o, at);
        assert!((v.target[0] - (want[0] + 10.0)).abs() < 0.01 && (v.target[1] - (want[1] + 20.0)).abs() < 0.01, "{:?} {want:?}", v.target);
        assert_eq!(v.target[2], 5.0);
    }

    #[test]
    fn walking_takes_w_a_s_d_from_the_app_s_shortcuts() {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let mut v = View3d::default();
        v.show_at(LatLon::from_degrees(40.0, -3.0));
        let (d, shift_d, cmd_s, f) = (KeyboardShortcut::new(Modifiers::NONE, Key::D), KeyboardShortcut::new(Modifiers::SHIFT, Key::D), KeyboardShortcut::new(Modifiers::COMMAND, Key::S), KeyboardShortcut::new(Modifiers::NONE, Key::F));
        v.walk_hovered = true;
        assert!(!v.takes_key(&d));
        v.set_walk(true);
        assert!(v.takes_key(&d) && v.takes_key(&shift_d));
        assert!(!v.takes_key(&cmd_s) && !v.takes_key(&f));
        v.walk_hovered = false;
        assert!(!v.takes_key(&d));
        v.walk_hovered = true;
        v.open = false;
        assert!(!v.takes_key(&d));
    }

    #[test]
    fn the_camera_keeps_its_height_above_the_ground() {
        let mut v = View3d::default();
        v.show_at(LatLon::from_degrees(40.0, -3.0));
        v.target[2] = 75.0;
        v.framing = Some(Framing { lo: [0.0; 2], hi: [1.0; 2], sel: Default::default(), set: Some((v.target, v.dist)), tiles: 0, since: Instant::now() });
        v.settle(600.0);
        assert_eq!(v.target[2], 675.0);
        assert!(v.framing.as_ref().is_some_and(|f| f.set == Some((v.target, v.dist))), "the framing kept");
        v.settle(600.0);
        assert_eq!(v.target[2], 675.0, "not raised again");
        v.settle(0.0);
        assert_eq!(v.target[2], 75.0);
        v.set_walk(true);
        v.settle(600.0);
        assert_eq!(v.eye[2], 600.0 + EYE);
        v.settle(0.0);
        assert_eq!(v.eye[2], EYE);
    }

    #[test]
    fn a_session_kept_with_elevation_before_lift_looks_from_the_ground() {
        let mut v = View3d::default();
        v.show_at(LatLon::from_degrees(40.0, -3.0));
        let mut s = v.state().unwrap();
        (s.lift, s.terrain, s.target) = (None, true, [0.0, 0.0, 660.0]);
        v.restore(&s);
        assert_eq!(v.target[2], 0.0);
        (s.terrain, s.target) = (false, [0.0, 0.0, 30.0]);
        v.restore(&s);
        assert_eq!(v.target[2], 30.0);
        s.lift = Some(12.0);
        v.restore(&s);
        assert_eq!(v.target[2], 12.0);
    }

    #[test]
    fn a_vertex_is_its_place_and_its_colour_s_bytes() {
        assert_eq!(std::mem::size_of::<Vert>(), 16);
        assert_eq!(Vert::new([1.0, 2.0, 3.0], Color32::from_rgb(10, 200, 255)).color, [10, 200, 255, 255]);
    }

    #[test]
    fn a_closed_view_lets_its_tiles_go_after_a_while() {
        let mut v = View3d::default();
        v.tiles.insert((0, 0), Tile::new(Vec::new(), 0, false, 1, false));
        v.jobs = vec![TileJob { id: (1, 0), level: 0, grounded: false, outdated: false, rx: std::sync::mpsc::channel().1 }];
        let t0 = Instant::now();
        assert_eq!(v.closed(t0), Some(KEPT_CLOSED));
        assert_eq!(v.closed(t0 + KEPT_CLOSED / 2), Some(KEPT_CLOSED / 2));
        assert_eq!((v.tiles.len(), v.jobs.len()), (1, 1));
        assert_eq!(v.closed(t0 + KEPT_CLOSED), None);
        assert!(v.tiles.is_empty() && v.jobs.is_empty());
    }

    #[test]
    fn heights_coming_while_a_tile_is_made_make_it_again() {
        let mut v = View3d::default();
        let o = LatLon::from_degrees(40.0, -3.0);
        let job = |id: TileId| TileJob { id, level: 0, grounded: true, outdated: false, rx: std::sync::mpsc::channel().1 };
        v.jobs = vec![job((0, 0)), job((40, 40))];
        let late = BBox::around([place(o, [10.0, 10.0]), place(o, [20.0, 20.0])]);
        v.reground(o, &crate::terrain::Sampler::default(), &[late]);
        assert!(v.jobs[0].outdated, "the tile being made where heights came");
        assert!(!v.jobs[1].outdated, "a tile far from them");
    }

    #[test]
    fn following_the_map_looks_at_its_middle() {
        let mut v = View3d::default();
        let o = LatLon::from_degrees(40.0, -3.0);
        v.show_at(o);
        v.follow = true;
        v.follow_map(place(o, [0.0, 300.0]));
        assert!((v.target[1] - 300.0).abs() < 0.5 && v.origin == Some(o));
        v.set_walk(true);
        v.follow_map(place(o, [0.0, 500.0]));
        assert!((v.eye[1] - 500.0).abs() < 0.5 && v.eye[2] == EYE);
        v.follow = false;
        v.follow_map(LatLon::from_degrees(41.0, -3.0));
        assert!((v.eye[1] - 500.0).abs() < 0.5);
        v.follow = true;
        v.follow_map(LatLon::from_degrees(41.0, -3.0));
        assert_eq!(v.origin, Some(LatLon::from_degrees(41.0, -3.0)));
    }

    #[test]
    fn following_the_map_takes_it_where_the_view_goes() {
        let mut v = View3d::default();
        let o = LatLon::from_degrees(40.0, -3.0);
        v.show_at(o);
        v.follow = true;
        v.set_walk(true);
        v.follow_map(o);
        v.eye[1] += 20.0;
        v.follow_map(o);
        assert!((v.eye[1] - 20.0).abs() < 0.01, "the walk isn't undone");
        let to = v.map_to.take().expect("the map follows");
        assert!((local(o, to)[1] - 20.0).abs() < 0.01);
        v.follow_map(LatLon::from_en(to.project()));
        assert!(v.map_to.is_none() && (v.eye[1] - 20.0).abs() < 0.01);
        v.follow_map(place(o, [0.0, 100.0]));
        assert!((v.eye[1] - 100.0).abs() < 0.5 && v.map_to.is_none());
    }

    #[test]
    fn view3d_paths_share_one_frame() {
        use mapache_core::{DataSet, Meta};
        let o = LatLon::from_degrees(45.0, 7.0);
        let area = Area3d::around(o, 200.0, false);
        let mut ds = DataSet::new();
        let corners = [[20.0, 30.0], [60.0, 30.0], [60.0, 70.0], [20.0, 70.0]];
        let mut nodes: Vec<_> = corners
            .iter()
            .enumerate()
            .map(|(i, &m)| {
                let p = mapache_core::geodesy::direct(mapache_core::geodesy::direct(o, 0.0, m[1]), 90.0, m[0]);
                ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Default::default(), p)
            })
            .collect();
        nodes.push(nodes[0]);
        let tags = ds.make_tags([("building", "yes")]);
        ds.load_way(Meta { id: 1, version: 1, ..Default::default() }, tags, nodes.clone());
        ds.finish_load();
        let boxes = mapache_mod_view3d::build(&ds, &area, &["buildings"]);
        let solids = mapache_mod_buildings::model::snapshot_in(&ds, &area.bbox(50.0)).mesh(&area, 100);
        let has = |tris: &[Tri3d], m: [f32; 2]| tris.iter().flat_map(|t| t.p).any(|q| (q[0] - m[0]).abs() < 1e-3 && (q[1] - m[1]).abs() < 1e-3);
        for (&n, c) in nodes.iter().zip(corners) {
            let m = local(o, ds.coord(n));
            assert!((m[0] - c[0] as f32).abs() < 0.02 && (m[1] - c[1] as f32).abs() < 0.02, "{m:?}");
            assert!(has(&boxes[0].tris, m) && has(&solids.tris, m), "{m:?}");
        }
    }

    #[test]
    fn an_edit_makes_again_only_the_tiles_it_touched() {
        use mapache_core::{Command, DataSet, Edit, Meta};
        let o = LatLon::from_degrees(40.0, -3.0);
        let mut ds = DataSet::new();
        let near = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), place(o, [50.0, 50.0]));
        let _far = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), place(o, [650.0, 50.0]));
        ds.finish_load();
        let mut l = mapache_editor::Layer::new("t", ds, None);
        let mut v = View3d::default();
        v.show_at(o);
        v.follow_data(&l);
        for id in [(0, 0), (3, 0), (-3, -3)] {
            v.tiles.insert(id, Tile::new(Vec::new(), 0, false, 0, false));
        }
        let stale = |v: &View3d| -> Vec<TileId> {
            let mut s: Vec<TileId> = v.tiles.iter().filter(|t| t.1.stale).map(|t| *t.0).collect();
            s.sort();
            s
        };
        let mut c = Command::new("Move");
        c.push(Edit::Coord { node: near, coord: place(o, [80.0, 60.0]) });
        l.history.commit(&mut l.ds, c);
        v.follow_data(&l);
        assert_eq!(stale(&v), [(0, 0)]);
        v.tiles.values_mut().for_each(|t| t.stale = false);
        l.history.undo(&mut l.ds);
        v.follow_data(&l);
        assert_eq!(stale(&v), [(0, 0)]);
    }

    #[test]
    fn an_edit_makes_again_far_tiles_only_through_relations_shapes_come_from() {
        use mapache_core::{Command, DataSet, Edit, Member, Meta};
        let o = LatLon::from_degrees(40.0, -3.0);
        let stale_after_edit = |kind: &str, retag: bool| -> Vec<TileId> {
            let mut ds = DataSet::new();
            let m = |id| Meta { id, version: 1, ..Default::default() };
            let pts = [[50.0, 50.0], [60.0, 50.0], [650.0, 50.0], [660.0, 50.0]];
            let n: Vec<_> = pts.iter().enumerate().map(|(i, p)| ds.load_node(m(i as i64 + 1), Default::default(), place(o, *p))).collect();
            let near = ds.load_way(m(10), Default::default(), vec![n[0], n[1]]);
            let far = ds.load_way(m(11), Default::default(), vec![n[2], n[3]]);
            let role = ds.intern("outer");
            let t = ds.make_tags([("type", kind)]);
            ds.load_relation(m(20), t, vec![Member { prim: Prim::Way(near), role }, Member { prim: Prim::Way(far), role }]);
            ds.finish_load();
            let mut l = mapache_editor::Layer::new("t", ds, None);
            let mut v = View3d::default();
            v.show_at(o);
            v.follow_data(&l);
            for id in [(0, 0), (3, 0)] {
                v.tiles.insert(id, Tile::new(Vec::new(), 0, false, 0, false));
            }
            let mut c = Command::new("Edit");
            if retag {
                let tags = l.ds.make_tags([("highway", "residential")]);
                c.push(Edit::Tags { prim: Prim::Way(near), tags });
            } else {
                c.push(Edit::Coord { node: n[0], coord: place(o, [55.0, 60.0]) });
            }
            l.history.commit(&mut l.ds, c);
            v.follow_data(&l);
            let mut s: Vec<TileId> = v.tiles.iter().filter(|t| t.1.stale).map(|t| *t.0).collect();
            s.sort();
            s
        };
        for retag in [true, false] {
            assert_eq!(stale_after_edit("route", retag), [(0, 0)], "{retag}");
            assert_eq!(stale_after_edit("multipolygon", retag), [(0, 0), (3, 0)], "{retag}");
            assert_eq!(stale_after_edit("building", retag), [(0, 0), (3, 0)], "{retag}");
        }
    }

    #[test]
    fn selecting_can_be_turned_off_and_is_kept() {
        let mut v = View3d::default();
        assert!(v.select);
        v.show_at(LatLon::from_degrees(40.0, -3.0));
        v.apply("view3d.options", &json!({ "select": false }), LatLon::from_degrees(40.0, -3.0));
        assert!(!v.select);
        let kept = v.state().unwrap();
        let mut w = View3d::default();
        w.restore(&kept);
        assert!(!w.select);
    }

    #[test]
    fn exporting_takes_what_the_view_shows() {
        let mut v = View3d::default();
        v.show_at(LatLon::from_degrees(40.0, -3.0));
        v.set_layer("trees", false);
        v.relief = true;
        v.terrain_source = crate::terrain::Source::Ign;
        let layers = vec![Layer3d { id: "buildings", name: "Buildings", fallback: false }, Layer3d { id: "trees", name: "Trees", fallback: false }];
        let p = v.export_params(&layers, "/tmp/a.glb");
        assert_eq!(p["layers"], json!(["buildings", "terrain"]));
        assert_eq!((p["terrain"].as_str(), p["reach"].as_u64()), (Some("ign"), Some(REACH as u64)));
        assert!((p["at"][0].as_f64().unwrap() - 40.0).abs() < 1e-6);
    }

    #[test]
    fn tiles_split_the_plane_once() {
        assert_eq!(tile_of([0.0, 0.0]), (0, 0));
        assert_eq!(tile_of([-0.01, 199.99]), (-1, 0));
        assert_eq!(tile_of([200.0, -200.0]), (1, -1));
        let (min, max) = square((-1, 2));
        assert_eq!((min, max), ([-200.0, 400.0], [0.0, 600.0]));
    }

    #[test]
    fn framing_a_tower_takes_in_its_height() {
        let mut v = View3d::default();
        let o = LatLon::from_degrees(40.0, -3.0);
        v.show_at(o);
        let tower = Prim::Way(mapache_core::WayIdx(1));
        let part = Prim::Way(mapache_core::WayIdx(2));
        let wall = |x: f32, top: f32, prim| Tri3d { p: [[x, -5.0, 0.0], [x, 5.0, 0.0], [x, 0.0, top]], color: [0; 3], prim, face: Face3d::Wall, under: false, guessed: false };
        let m = Mesh3d { layer: "buildings", tris: vec![wall(-5.0, 40.0, tower), wall(0.0, 150.0, part)], ..Default::default() };
        v.tiles.insert((0, 0), Tile::new(vec![m], 0, false, 1, false));
        v.shown = vec![(0, 0)];
        let b = BBox { min: place(o, [-5.0, -5.0]), max: place(o, [5.0, 5.0]) };
        v.look_at(&b, &[tower]);
        assert!((v.target[2] - 75.0).abs() < 1.0, "{:?}", v.target);
        assert!(v.dist > 150.0 * 2.0, "{}", v.dist);
        let short = v.dist;
        v.tiles.insert((0, 0), Tile::new(vec![Mesh3d { layer: "buildings", tris: vec![wall(0.0, 300.0, part)], ..Default::default() }], 0, false, 2, false));
        v.reframe();
        assert!(v.dist > short);
        v.dist += 1.0;
        let moved = v.dist;
        v.tiles.insert((0, 0), Tile::new(Vec::new(), 0, false, 3, false));
        v.reframe();
        assert_eq!(v.dist, moved);
    }

    #[test]
    fn a_name_behind_a_building_is_hidden() {
        let mut v = View3d::default();
        let wall = |x: f32| Tri3d { p: [[x, -5.0, 0.0], [x, 5.0, 0.0], [x, 0.0, 20.0]], color: [0; 3], prim: Prim::Way(mapache_core::WayIdx(1)), face: Face3d::Wall, under: false, guessed: false };
        let m = Mesh3d { layer: "buildings", tris: vec![wall(10.0), wall(14.0)], ..Default::default() };
        v.tiles.insert((0, 0), Tile::new(vec![m], 0, false, 1, false));
        v.shown = vec![(0, 0)];
        let eye = [0.0, 0.0, 5.0];
        assert!(v.hidden(eye, [30.0, 0.0, 5.0], None));
        assert!(!v.hidden(eye, [30.0, 0.0, 60.0], None));
        assert!(!v.hidden(eye, [5.0, 0.0, 5.0], None));
    }

    #[test]
    fn shaded_is_grey_with_kinds_apart() {
        let is_grey = |c: Color32| c.r() == c.g() && c.g() == c.b();
        let water = shade("water", Face3d::Plain, [0xaa, 0xd3, 0xdf]);
        let park = shade("ground", Face3d::Plain, [0xc8, 0xfa, 0xcc]);
        let main = shade("roads", Face3d::Plain, [0x5f, 0x62, 0x69]);
        let path = shade("roads", Face3d::Plain, [0xc4, 0xb8, 0x9e]);
        for c in [water, park, main, path, shade("buildings", Face3d::Wall, [0xb8, 0x3a, 0x2e])] {
            assert!(is_grey(c));
        }
        assert!(water.r() < 0xb0 && water.r() < park.r() && main.r() < path.r());
        assert!(main.r().abs_diff(water.r()) >= 16);
    }

    #[test]
    fn a_ray_meets_a_box() {
        assert!(meets_box([0.0, 0.0, 10.0], [0.0, 0.0, -1.0], [-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]));
        assert!(!meets_box([5.0, 0.0, 10.0], [0.0, 0.0, -1.0], [-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]));
        assert!(!meets_box([0.0, 0.0, 10.0], [0.0, 0.0, 1.0], [-1.0, -1.0, 0.0], [1.0, 1.0, 1.0]));
    }

    #[test]
    fn a_part_is_named_by_its_building() {
        use mapache_core::{DataSet, Meta};
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut square = |ds: &mut DataSet, wid: i64, a: f64, b: f64, tags: &[(&str, &str)]| {
            let ns: Vec<_> = [(a, a), (a, b), (b, b), (b, a)]
                .iter()
                .map(|&(lat, lon)| {
                    id += 1;
                    ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
                })
                .collect();
            let t = ds.make_tags(tags.iter().copied());
            ds.load_way(Meta { id: wid, version: 1, ..Default::default() }, t, vec![ns[0], ns[1], ns[2], ns[3], ns[0]])
        };
        let b = square(&mut ds, 10, 0.0, 0.001, &[("building", "church"), ("name", "El Pilar")]);
        let part = square(&mut ds, 11, 0.0002, 0.0004, &[("building:part", "yes"), ("name", "Torre")]);
        let lone = square(&mut ds, 12, 0.002, 0.003, &[("building", "yes")]);
        ds.finish_load();
        assert_eq!(pointed_name(&ds, Prim::Way(part)), "El Pilar");
        assert_eq!(pointed_name(&ds, Prim::Way(b)), "El Pilar");
        assert_eq!(pointed_name(&ds, Prim::Way(lone)), "w12");
        let mut v = View3d::default();
        let (b, part, lone) = (Prim::Way(b), Prim::Way(part), Prim::Way(lone));
        v.learn_parts(&ds, &[b, part, lone].into_iter().collect());
        let set = |ps: &[Prim]| -> FxHashSet<Prim> { ps.iter().copied().collect() };
        assert!(v.lit_by(&set(&[b]), part) && v.lit_by(&set(&[b]), b));
        assert!(!v.lit_by(&set(&[lone]), part) && !v.lit_by(&set(&[part]), b), "a part selected lights only itself");
        let known = v.parts_version;
        v.learn_parts(&ds, &[part].into_iter().collect());
        assert_eq!(v.parts_version, known, "the same again: nothing changed");
        let tile = Tile::new(Vec::new(), 0, false, 1, false);
        let mut t = tile;
        t.prims = [b, part, lone].into_iter().collect();
        let none = v.selected_in((0, 0), &t, &set(&[]));
        v.selected.2 += 1;
        assert_ne!(v.selected_in((0, 0), &t, &set(&[b])), none);
    }
}
