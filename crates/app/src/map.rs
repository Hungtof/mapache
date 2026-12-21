use eframe::egui::{self, Color32, CursorIcon, Key, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use mapache_core::geo::ring_contains;
use mapache_core::{flags, BBox, Command, DataSet, EastNorth, Edit, LatLon, NodeIdx, Prim, WayIdx};
use mapache_io::vector::Geometry;
use mapache_editor::{ActionCall, Editor};
use mapache_render::egui_wgpu;
use mapache_render::style::Rgba;
use mapache_render::{LayerDraw, MapPaint, Scene, UpdateQueue, ViewUniform};
use rustc_hash::{FxHashMap, FxHashSet};
use serde_json::{json, Value};

const FEW_NODES: usize = 20_000;
const FEW_POINTS: usize = 2_000;
const MAX_POI_ICONS: usize = 4000;
const POI_ZOOM: u8 = 17;
const VERTEX_SCALE: f64 = 1.2;
const PICK_PX: f32 = 7.0;
pub const FAR_DRAG_M: f64 = 100.0;
const LANES_SCALE: f64 = 1.0;

pub fn lanes_scale(zoom: &str) -> f64 {
    match zoom {
        "closer" => LANES_SCALE / 2.0,
        "farther" => LANES_SCALE * 2.0,
        _ => LANES_SCALE,
    }
}
const MAX_OUTLINED: usize = 4000;

struct LanesCache {
    key: u64,
    origin: EastNorth,
    tiles: rustc_hash::FxHashMap<(i64, i64), LaneTile>,
    owners: rustc_hash::FxHashMap<WayIdx, (i64, i64)>,
    generation: u64,
    memo_key: u64,
    lanes: rustc_hash::FxHashMap<WayIdx, Option<(mapache_mod_lanes::tags::Lanes, f32, f32)>>,
    memo: std::cell::RefCell<crate::lanes_mesh::Memo>,
}

fn way_box(ds: &DataSet, w: WayIdx) -> [f64; 4] {
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for &n in &ds.way(w).nodes {
        let e = ds.coord(n).project();
        r = [r[0].min(e.x), r[1].min(e.y), r[2].max(e.x), r[3].max(e.y)];
    }
    r
}

fn owner_tile(r: [f64; 4]) -> (i64, i64) {
    ((((r[0] + r[2]) / 2.0) / LANE_TILE_M).floor() as i64, (((r[1] + r[3]) / 2.0) / LANE_TILE_M).floor() as i64)
}

struct LaneTile {
    key: u64,
    icons: Vec<crate::lanes_mesh::Icon>,
}

const LANE_TILE_M: f64 = 200.0;
const LANE_BUDGET_MS: f64 = 6.0;
const LANE_TILES_KEPT: usize = 300;

fn tile_id(t: (i64, i64)) -> u64 {
    ((t.0 as i32 as u32 as u64) << 32) | (t.1 as i32 as u32 as u64)
}

fn facing_wedge(shapes: &mut Vec<Shape>, q: Pos2, from: f32, to: f32, r: f32, color: Color32) {
    let span = (to - from).rem_euclid(360.0);
    let span = if span == 0.0 && from != to { 360.0 } else { span };
    let at = |d: f32| q + Vec2::new(d.to_radians().sin(), -d.to_radians().cos()) * r;
    let pieces = (span / 90.0).ceil().max(1.0) as usize;
    for k in 0..pieces {
        let (a, b) = (from + span * k as f32 / pieces as f32, from + span * (k + 1) as f32 / pieces as f32);
        let steps = ((b - a) / 10.0).ceil().max(1.0) as usize;
        let mut pts = vec![q];
        pts.extend((0..=steps).map(|i| at(a + (b - a) * i as f32 / steps as f32)));
        shapes.push(Shape::convex_polygon(pts, color, Stroke::NONE));
    }
}

fn c32(c: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(c[0], c[1], c[2], c[3])
}

#[derive(Clone, Copy, Debug)]
enum RectSnap {
    Node(NodeIdx),
    Wall(WayIdx, usize, EastNorth),
}

impl RectSnap {
    fn at(self, ds: &DataSet) -> EastNorth {
        match self {
            RectSnap::Node(n) => ds.coord(n).project(),
            RectSnap::Wall(_, _, p) => p,
        }
    }
}

enum QuickEdit {
    Remove { way: WayIdx, node: NodeIdx, result: Result<(Vec<NodeIdx>, bool), &'static str> },
    Add { way: WayIdx, index: usize, at: EastNorth },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Node(NodeIdx),
    Way(WayIdx, usize, EastNorth),
}

impl Hit {
    pub fn prim(self) -> Prim {
        match self {
            Hit::Node(n) => Prim::Node(n),
            Hit::Way(w, ..) => Prim::Way(w),
        }
    }
}

#[derive(Clone, Debug)]
enum DrawNode {
    Existing(NodeIdx),
    New(EastNorth),
    OnWay(WayIdx, NodeIdx, NodeIdx, EastNorth),
}

struct Drawing {
    extend: Option<(WayIdx, bool)>,
    nodes: Vec<DrawNode>,
    length: String,
}

const MIDPOINT_REACH: f32 = 7.0;

const CORNER_HANDLE: f32 = 24.0;

const CORNER_NEAR: f32 = 40.0;

struct CornerHandle {
    way: WayIdx,
    node: NodeIdx,
    at: Pos2,
    arc: Vec<Pos2>,
}

struct Corner {
    rect: Rect,
    credits: Option<(Pos2, std::sync::Arc<egui::Galley>)>,
    info: Option<(Rect, std::sync::Arc<egui::Galley>)>,
}

struct ScaleBar {
    rect: Rect,
    px: f32,
    label: std::sync::Arc<egui::Galley>,
    left: f32,
    base: f32,
}

enum Gesture {
    Idle,
    Box(Pos2),
    Lasso(Vec<Pos2>),
    Insert { way: WayIdx, index: usize, at: EastNorth },
    Move { nodes: Vec<NodeIdx>, moving: FxHashSet<NodeIdx>, from: EastNorth, delta: EastNorth, snap: Option<Hit>, slide: Option<(EastNorth, EastNorth)>, partners: Vec<(NodeIdx, EastNorth)> },
    AreaEdit { handle: AreaHandle, orig: (EastNorth, EastNorth), from: EastNorth },
    Round { way: WayIdx, node: NodeIdx, radius: Option<f64>, largest: bool },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AreaHandle {
    Move,
    N,
    S,
    E,
    W,
    NE,
    NW,
    SE,
    SW,
}

impl AreaHandle {
    fn cursor(self) -> CursorIcon {
        match self {
            AreaHandle::Move => CursorIcon::Default,
            AreaHandle::N | AreaHandle::S => CursorIcon::ResizeVertical,
            AreaHandle::E | AreaHandle::W => CursorIcon::ResizeHorizontal,
            AreaHandle::NE | AreaHandle::SW => CursorIcon::ResizeNeSw,
            AreaHandle::NW | AreaHandle::SE => CursorIcon::ResizeNwSe,
        }
    }

    fn apply(self, (mut a, mut b): (EastNorth, EastNorth), dx: f64, dy: f64) -> (EastNorth, EastNorth) {
        use AreaHandle::*;
        match self {
            Move => {
                a = EastNorth::new(a.x + dx, a.y + dy);
                b = EastNorth::new(b.x + dx, b.y + dy);
            }
            _ => {
                if matches!(self, N | NE | NW) {
                    b.y += dy;
                }
                if matches!(self, S | SE | SW) {
                    a.y += dy;
                }
                if matches!(self, E | NE | SE) {
                    b.x += dx;
                }
                if matches!(self, W | NW | SW) {
                    a.x += dx;
                }
            }
        }
        (EastNorth::new(a.x.min(b.x), a.y.min(b.y)), EastNorth::new(a.x.max(b.x), a.y.max(b.y)))
    }
}

pub struct MapView {
    pub wireframe: bool,
    pub covered: Vec<Rect>,
    pub round_nodes: Option<u32>,
    corner_rect: Rect,
    pub bottom_bars: f32,
    pub scale_rect: Rect,
    pub help_rect: Rect,
    credits_open: bool,
    credits_seen: String,
    prefer: FxHashSet<Prim>,
    prefer_key: Option<u64>,
    pub center: EastNorth,
    pub scale: f64,
    scenes: FxHashMap<u64, Scene>,
    gpu_queue: UpdateQueue,
    lanes_queue: mapache_render::LanesQueue,
    lanes_cache: Option<LanesCache>,
    lanes_filters: Option<(std::sync::Arc<mapache_core::filter::FilterSet>, u64)>,
    pub lanes_left: usize,
    pub preparing: usize,
    pub loading: bool,
    pub picking_area: bool,
    pub zooming_area: bool,
    pub show_bounds: bool,
    pub veil_osm_maps: bool,
    pub veil_strength: f32,
    pub show_direction: bool,
    pub show_right_angles: bool,
    pub show_oneway: bool,
    pub color_sidewalks: bool,
    pub rating: Option<(String, String)>,
    rating_cache: Option<((u64, usize, String, String), rustc_hash::FxHashMap<Prim, Option<(u8, bool)>>)>,
    pub grid: Option<std::sync::Arc<mapache_mod_analysis::grid::Grid>>,
    pub gaps: Option<(std::sync::Arc<Vec<BBox>>, usize)>,
    pub show_lanes: bool,
    pub show_zebras: bool,
    pub lanes_scale: f64,
    pub lanes_look: crate::lanes_mesh::Look,
    pub lanes_opacity: f32,
    pub grid_opacity: f32,
    pub pending_area: Option<(EastNorth, EastNorth)>,
    button_pan: bool,
    pub drag_pans: bool,
    pub pad_pans: bool,
    pub scroll_reversed: bool,
    pub far_drag: Option<f64>,
    scroll_from_pad: bool,
    scroll_at: f64,
    pub pad_zoomed: bool,
    gesture: Gesture,
    drawing: Option<Drawing>,
    pub rect_mode: Option<Vec<EastNorth>>,
    pub keys_elsewhere: bool,
    pub arrows_taken: [bool; 2],
    rect_nodes: Vec<Option<RectSnap>>,
    pub hover: Option<Hit>,
    quick: Option<QuickEdit>,
    pub hover_ll: Option<LatLon>,
    pub rect: Rect,
    pub frame_ms: f32,
    detail: FxHashMap<u64, mapache_render::Detail>,
    pub radial_at: Option<Pos2>,
    pub photos: Vec<(LatLon, Option<f32>, Color32, bool)>,
    pub photo_clicked: Option<usize>,
    pub notes: Vec<(i64, LatLon, bool)>,
    pub note_lit: Option<i64>,
    pub note_clicked: Option<i64>,
    pub new_note_at: Option<LatLon>,
    pub placing_note: bool,
    pub note_placed: Option<LatLon>,
    pub placing_shape: bool,
    pub shape_placed: Option<LatLon>,
    pub shape_preview: Vec<Vec<LatLon>>,
    pub look: mapache_render::Look,
    pub change_overlay: Option<mapache_core::Changes>,
    deleted: Option<(u64, u64, mapache_core::Changes)>,
    pub marks: Vec<mapache_editor::module::Mark>,
    pub highlight: Vec<Prim>,
    pub picked: Vec<Prim>,
    pub before_after: Option<BeforeAfter>,
    pub click_action: Option<(String, String, bool, Value)>,
    pub mode_help: Option<String>,
    pub click_used: bool,
    draw_finished_at: Option<Pos2>,
    pub click_preview: Option<ActionCall>,
    pub poi: crate::poi::PoiView,
    poi_cache: std::cell::RefCell<crate::poi::PoiCache>,
    poi_style_cache: StyleCache<NodeIdx, Option<mapache_render::mapcss::IconLook>>,
    label_cache: StyleCache<Prim, Option<mapache_render::mapcss::Label>>,
    repeat_cache: StyleCache<WayIdx, Option<mapache_render::mapcss::RepeatLook>>,
    oneway_cache: StyleCache<WayIdx, Option<(i8, f32)>>,
    view_ways: std::cell::RefCell<Option<((u64, u64, BBox), std::sync::Arc<[WayIdx]>)>>,
    data_extent: std::cell::RefCell<Option<((u64, u64), BBox)>>,
    style_textures: std::cell::RefCell<(Option<StyleImages>, [FxHashMap<String, Option<egui::TextureHandle>>; 2])>,
    remote_images: std::sync::Arc<std::sync::Mutex<FxHashMap<String, Option<Vec<u8>>>>>,
    fill_image_cache: StyleCache<WayIdx, Option<((String, f32), Vec<u32>)>>,
}

type StyleCache<K, V> = std::cell::RefCell<((u64, u64, usize, usize), FxHashMap<K, V>)>;

type StyleImages = std::sync::Arc<FxHashMap<String, Vec<u8>>>;

impl Default for MapView {
    fn default() -> Self {
        MapView {
            wireframe: false,
            covered: Vec::new(),
            round_nodes: None,
            corner_rect: Rect::NOTHING,
            bottom_bars: 0.0,
            scale_rect: Rect::NOTHING,
            help_rect: Rect::NOTHING,
            credits_open: false,
            credits_seen: String::new(),
            prefer: FxHashSet::default(),
            prefer_key: None,
            center: EastNorth::default(),
            scale: 2000.0,
            scenes: FxHashMap::default(),
            gpu_queue: UpdateQueue::default(),
            lanes_queue: Default::default(),
            lanes_cache: None,
            lanes_filters: None,
            lanes_left: 0,
            preparing: 0,
            loading: false,
            picking_area: false,
            zooming_area: false,
            show_bounds: true,
            veil_osm_maps: true,
            veil_strength: f32::from(mapache_editor::config::OSM_MAP_VEIL) / 100.0,
            show_direction: true,
            show_right_angles: true,
            show_oneway: true,
            color_sidewalks: false,
            rating: None,
            rating_cache: None,
            grid: None,
            gaps: None,
            show_lanes: true,
            show_zebras: true,
            lanes_scale: LANES_SCALE,
            lanes_look: Default::default(),
            lanes_opacity: 1.0,
            grid_opacity: f32::from(crate::analysis_ui::HEATMAP_OPACITY) / 100.0,
            pending_area: None,
            button_pan: false,
            drag_pans: false,
            pad_pans: false,
            scroll_reversed: false,
            far_drag: Some(FAR_DRAG_M),
            scroll_from_pad: false,
            scroll_at: f64::NEG_INFINITY,
            pad_zoomed: false,
            gesture: Gesture::Idle,
            drawing: None,
            rect_mode: None,
            keys_elsewhere: false,
            arrows_taken: [false; 2],
            rect_nodes: Vec::new(),
            hover: None,
            quick: None,
            hover_ll: None,
            rect: Rect::NOTHING,
            frame_ms: 0.0,
            detail: FxHashMap::default(),
            radial_at: None,
            change_overlay: None,
            deleted: None,
            marks: Vec::new(),
            highlight: Vec::new(),
            picked: Vec::new(),
            before_after: None,
            click_action: None,
            mode_help: None,
            click_used: false,
            draw_finished_at: None,
            click_preview: None,
            poi: crate::poi::PoiView { on: true, ..Default::default() },
            poi_cache: Default::default(),
            poi_style_cache: Default::default(),
            label_cache: Default::default(),
            repeat_cache: Default::default(),
            oneway_cache: Default::default(),
            view_ways: Default::default(),
            data_extent: Default::default(),
            style_textures: Default::default(),
            remote_images: Default::default(),
            fill_image_cache: Default::default(),
            look: mapache_render::Look::default(),
            photos: Vec::new(),
            photo_clicked: None,
            notes: Vec::new(),
            note_lit: None,
            note_clicked: None,
            new_note_at: None,
            placing_note: false,
            note_placed: None,
            placing_shape: false,
            shape_placed: None,
            shape_preview: Vec::new(),
        }
    }
}

impl MapView {
    pub fn to_screen(&self, en: EastNorth) -> Pos2 {
        let c = self.rect.center();
        Pos2::new(
            c.x + ((en.x - self.center.x) / self.scale) as f32,
            c.y - ((en.y - self.center.y) / self.scale) as f32,
        )
    }

    pub fn to_world(&self, p: Pos2) -> EastNorth {
        let c = self.rect.center();
        EastNorth::new(
            self.center.x + (p.x - c.x) as f64 * self.scale,
            self.center.y - (p.y - c.y) as f64 * self.scale,
        )
    }

    fn screen(&self, ds: &DataSet, n: NodeIdx) -> Pos2 {
        self.to_screen(ds.coord(n).project())
    }

    fn shown_at(&self, ds: &DataSet, n: NodeIdx) -> Pos2 {
        if let Gesture::Move { moving, delta, partners, .. } = &self.gesture {
            if let Some((_, at)) = partners.iter().find(|p| p.0 == n) {
                return self.to_screen(*at);
            }
            if moving.contains(&n) {
                let p = ds.coord(n).project();
                return self.to_screen(EastNorth::new(p.x + delta.x, p.y + delta.y));
            }
        }
        self.screen(ds, n)
    }

    pub fn zoom_to(&mut self, b: BBox) {
        if b.is_empty() || self.rect.width() < 1.0 {
            return;
        }
        let (a, c) = (b.min.project(), b.max.project());
        self.center = EastNorth::new((a.x + c.x) / 2.0, (a.y + c.y) / 2.0);
        let sx = (c.x - a.x) / self.rect.width() as f64;
        let sy = (c.y - a.y) / self.rect.height() as f64;
        self.scale = (sx.max(sy) * 1.15).clamp(0.05, 50_000.0);
        const EDGE: f64 = mapache_core::geo::WORLD / 2.0;
        let half_h = self.rect.height() as f64 * self.scale / 2.0;
        if half_h < EDGE {
            self.center.y = self.center.y.clamp(-EDGE + half_h, EDGE - half_h);
        }
    }

    pub fn show(&mut self, b: BBox) {
        if b.is_empty() || self.rect.width() < 1.0 {
            return;
        }
        let view = self.view_bbox();
        if view.contains(b.min) && view.contains(b.max) {
            return;
        }
        let (a, c) = (b.min.project(), b.max.project());
        let fits = (c.x - a.x) / self.scale < self.rect.width() as f64 * 0.8 && (c.y - a.y) / self.scale < self.rect.height() as f64 * 0.8;
        if fits {
            self.center = EastNorth::new((a.x + c.x) / 2.0, (a.y + c.y) / 2.0);
        } else {
            self.zoom_to(b);
        }
    }

    pub fn show_world(&mut self) {
        const SIDE: f64 = mapache_core::geo::WORLD;
        let (w, h) = (self.rect.width() as f64, self.rect.height() as f64);
        if w < 1.0 || h < 1.0 {
            return;
        }
        self.scale = (SIDE / w).min(SIDE / h).clamp(0.05, 50_000.0);
        self.center = LatLon::from_degrees(0.0, 0.0).project();
    }

    pub fn zoom_by(&mut self, factor: f64) {
        self.zoom_at(self.rect.center(), factor);
    }

    fn zoom_at(&mut self, p: Pos2, factor: f64) {
        let before = self.to_world(p);
        self.scale = (self.scale / factor).clamp(0.02, 50_000.0);
        let after = self.to_world(p);
        self.center.x += before.x - after.x;
        self.center.y += before.y - after.y;
    }

    pub fn stop_zooming_area(&mut self) -> bool {
        if !std::mem::take(&mut self.zooming_area) {
            return false;
        }
        self.gesture = Gesture::Idle;
        true
    }

    pub fn take_back_drawn(&mut self) -> bool {
        if let Some(pts) = &mut self.rect_mode {
            pts.pop();
            self.rect_nodes.truncate(pts.len());
            return true;
        }
        let Some(d) = &mut self.drawing else { return false };
        d.length.clear();
        d.nodes.pop();
        if d.nodes.is_empty() && d.extend.is_none() {
            self.drawing = None;
        }
        true
    }

    pub fn takes_back_drawn(&self) -> bool {
        self.drawing.is_some() || self.rect_mode.as_ref().is_some_and(|p| !p.is_empty())
    }

    pub fn is_drawing(&self) -> bool {
        self.drawing.is_some() || self.rect_mode.is_some() || self.placing_note || self.placing_shape
    }

    fn move_imagery(&mut self, ui: &egui::Ui, response: &egui::Response, l: &mut crate::imagery::ImageryLayer) {
        (self.hover, self.quick) = (None, None);
        self.hover_ll = response.hover_pos().map(|p| LatLon::from_en(self.to_world(p)));
        let dragging = response.dragged_by(egui::PointerButton::Primary);
        if response.hovered() || dragging {
            ui.ctx().set_cursor_icon(if dragging { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        if dragging {
            let d = match (response.drag_started(), press_pos(ui, response), response.interact_pointer_pos()) {
                (true, Some(from), Some(to)) => to - from,
                _ => response.drag_delta(),
            };
            l.shift(ground_shift(d, self.scale, LatLon::from_en(self.center).lat()));
        }
        if response.drag_stopped() {
            l.settle();
        }
    }

    fn place_note(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        if !self.placing_note {
            return false;
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.placing_note = false;
            return true;
        }
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            self.note_placed = Some(LatLon::from_en(self.to_world(p)));
            self.placing_note = false;
            return true;
        }
        false
    }

    fn place_shape(&mut self, ui: &egui::Ui, response: &egui::Response) -> bool {
        if !self.placing_shape {
            return false;
        }
        if response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        }
        if ui.input(|i| i.key_pressed(Key::Escape)) {
            self.placing_shape = false;
            return true;
        }
        if response.clicked()
            && let Some(p) = response.interact_pointer_pos()
        {
            self.shape_placed = Some(LatLon::from_en(self.to_world(p)));
            self.placing_shape = false;
            return true;
        }
        false
    }

    fn rect_corners(a: EastNorth, b: EastNorth, c: EastNorth) -> [EastNorth; 4] {
        let (ux, uy) = (b.x - a.x, b.y - a.y);
        let len = (ux * ux + uy * uy).sqrt().max(1e-9);
        let (nx, ny) = (-uy / len, ux / len);
        let w = (c.x - a.x) * nx + (c.y - a.y) * ny;
        [a, b, EastNorth::new(b.x + nx * w, b.y + ny * w), EastNorth::new(a.x + nx * w, a.y + ny * w)]
    }

    fn midpoints(&self, ds: &DataSet, selection: &[Prim]) -> Vec<(WayIdx, usize, Pos2)> {
        let mut out = Vec::new();
        if !self.shows_vertices() || selection.len() > 4 {
            return out;
        }
        for &p in selection {
            let Prim::Way(w) = p else { continue };
            if !ds.is_live(p) {
                continue;
            }
            let nodes = &ds.way(w).nodes;
            for i in 0..nodes.len().saturating_sub(1) {
                let (a, b) = (self.screen(ds, nodes[i]), self.screen(ds, nodes[i + 1]));
                if a.distance(b) >= 40.0 && (self.rect.contains(a) || self.rect.contains(b)) {
                    out.push((w, i + 1, a + (b - a) / 2.0));
                }
            }
        }
        out
    }

    fn corner_handle(&self, ds: &DataSet, selection: &[Prim], near: Option<Pos2>) -> Option<CornerHandle> {
        let near = near?;
        let mut best: Option<(f32, CornerHandle)> = None;
        if !self.shows_vertices() || selection.len() > 4 {
            return None;
        }
        for &p in selection {
            let Prim::Way(w) = p else { continue };
            if !ds.is_live(p) {
                continue;
            }
            let ring = ds.way(w).ring();
            let k = ring.len();
            for i in 0..k {
                let b = self.screen(ds, ring[i]);
                let d = b.distance(near);
                if d > CORNER_NEAR || best.as_ref().is_some_and(|(e, _)| *e <= d) {
                    continue;
                }
                let (a, c) = (self.screen(ds, ring[(i + k - 1) % k]), self.screen(ds, ring[(i + 1) % k]));
                if let Some((at, arc)) = handle_in_corner(a, b, c)
                    && mapache_tools::RoundCorners::corner_at(ds, w, i)
                {
                    best = Some((d, CornerHandle { way: w, node: ring[i], at, arc }));
                }
            }
        }
        best.map(|(_, h)| h)
    }

    fn quick_edit(&self, ds: &DataSet, p: Pos2, keys: egui::Modifiers) -> Option<QuickEdit> {
        if keys.shift || keys.alt == keys.command {
            return None;
        }
        let selected = |w: WayIdx| self.prefer.contains(&Prim::Way(w)) && ds.is_live(Prim::Way(w));
        match self.pick_data(ds, p, &FxHashSet::default())? {
            Hit::Node(n) if keys.alt => {
                let way = ds.ways_of(n).find(|&w| selected(w))?;
                Some(QuickEdit::Remove { way, node: n, result: mapache_core::edit::node_removal(ds, way, n) })
            }
            Hit::Way(way, i, at) if keys.command && selected(way) => Some(QuickEdit::Add { way, index: i + 1, at }),
            _ => None,
        }
    }

    fn draw_quick(&self, shapes: &mut Vec<Shape>, painter: &egui::Painter, ds: &DataSet, q: &QuickEdit) {
        let cyan = Color32::from_rgb(90, 220, 255);
        let (at, text) = match q {
            QuickEdit::Remove { way, node, result } => {
                let at = self.screen(ds, *node);
                match result {
                    Ok((_, goes)) => {
                        let nodes = &ds.way(*way).nodes;
                        let closed = ds.way(*way).is_closed();
                        for (i, _) in nodes.iter().enumerate().filter(|(_, x)| **x == *node) {
                            let prev = if i > 0 { Some(nodes[i - 1]) } else if closed { nodes.get(nodes.len().wrapping_sub(2)).copied() } else { None };
                            let next = if i + 1 < nodes.len() { Some(nodes[i + 1]) } else if closed { nodes.get(1).copied() } else { None };
                            if let (Some(a), Some(b)) = (prev, next) {
                                shapes.extend(Shape::dashed_line(&[self.screen(ds, a), self.screen(ds, b)], Stroke::new(1.5, cyan), 6.0, 4.0));
                            }
                        }
                        shapes.push(Shape::circle_stroke(at, 8.0, Stroke::new(2.0, crate::theme::ERROR)));
                        (at, if *goes { crate::i18n::tr("Remove node") } else { crate::i18n::tr("Take out of this way (the other ways keep the node)") }.to_string())
                    }
                    Err(why) => {
                        shapes.push(Shape::circle_stroke(at, 8.0, Stroke::new(2.0, Color32::from_gray(160))));
                        (at, crate::i18n::trf("Can't remove it: {why}", &[("why", &crate::i18n::tr_msg(why))]))
                    }
                }
            }
            QuickEdit::Add { way, index, at } => {
                let nodes = &ds.way(*way).nodes;
                let p = self.to_screen(*at);
                let (a, b) = (self.screen(ds, nodes[index - 1]), self.screen(ds, nodes[*index]));
                shapes.extend(Shape::dashed_line(&[a, p, b], Stroke::new(1.5, cyan), 6.0, 4.0));
                shapes.push(Shape::circle_filled(p, 4.0, cyan));
                (p, crate::i18n::tr("Add node").to_string())
            }
        };
        shapes.extend(map_tag(painter, text, None, |size| at + Vec2::new(12.0, -size.y - 8.0)));
    }

    pub fn shows_vertices(&self) -> bool {
        self.scale < VERTEX_SCALE
    }

    pub fn view_bbox(&self) -> BBox {
        self.screen_bbox(self.rect.left_top(), self.rect.right_bottom())
    }

    fn middle_first<T>(&self, items: &mut [T], cap: usize, at: impl Fn(&T) -> Option<EastNorth>) {
        if items.len() <= cap {
            return;
        }
        let mid = self.center;
        items.sort_by_cached_key(|t| at(t).map_or(u64::MAX, |p| ((p.x - mid.x).powi(2) + (p.y - mid.y).powi(2)).to_bits()));
    }

    fn ways_to_draw(&self, ds: &DataSet, ways: &[WayIdx], cap: usize, keep: impl Fn(WayIdx) -> bool) -> Vec<WayIdx> {
        let mut ways: Vec<WayIdx> = ways.iter().copied().filter(|&w| keep(w)).collect();
        self.middle_first(&mut ways, cap, |&w| ds.way_bbox(w).map(|b| b.center().project()));
        ways.truncate(cap);
        ways
    }

    fn nodes_to_draw(&self, ds: &DataSet, nodes: Vec<NodeIdx>, cap: usize, keep: impl Fn(NodeIdx) -> bool) -> Vec<NodeIdx> {
        let mut nodes: Vec<NodeIdx> = nodes.into_iter().filter(|&n| keep(n)).collect();
        self.middle_first(&mut nodes, cap, |&n| Some(ds.coord(n).project()));
        nodes.truncate(cap);
        nodes
    }

    fn claim(&self, foot: Vec<Rect>, taken: &mut Room) -> bool {
        if foot.iter().any(|f| !self.rect.contains_rect(*f) || taken.meets(*f)) {
            return false;
        }
        taken.extend(foot);
        true
    }

    pub fn bbox_rect(&self, b: &BBox) -> Rect {
        Rect::from_two_pos(self.to_screen(b.min.project()), self.to_screen(b.max.project()))
    }

    pub fn screen_bbox(&self, a: Pos2, b: Pos2) -> BBox {
        BBox::around([a, b].map(|p| self.place_at(p)))
    }

    fn place_at(&self, p: Pos2) -> LatLon {
        let (lat, lon) = mapache_core::geo::unproject(self.to_world(p));
        LatLon::from_degrees(lat, lon.clamp(-180.0, 180.0))
    }

    fn sync_scenes(&mut self, editor: &mut Editor) {
        let budget = std::time::Duration::from_millis(12);
        let t = std::time::Instant::now();
        let live: Vec<u64> = editor.layers().iter().map(|l| l.uid).collect();
        self.scenes.retain(|uid, _| live.contains(uid));
        let mut pending = 0;
        let mut queued = Vec::new();
        for l in editor.layers_mut() {
            let look = &self.look;
            let scene = self.scenes.entry(l.uid).or_insert_with(|| Scene::new(&l.ds, look.clone()));
            scene.set_look(&l.ds, look);
            scene.follow_view(&l.ds, self.center, self.scale);
            let changes = l.ds.take_changes();
            if !changes.is_empty() {
                scene.note_changes(&l.ds, changes);
            }
            let left = budget.saturating_sub(t.elapsed());
            let u = scene.build_updates(&l.ds, left);
            pending += scene.pending();
            if !u.is_empty() {
                queued.push((l.uid, u));
            }
        }
        self.preparing = pending;
        for (uid, u) in queued {
            self.queue(uid, u);
        }
    }

    pub fn adopt_scene(&mut self, uid: u64, scene: Scene, updates: mapache_render::Updates) {
        self.scenes.insert(uid, scene);
        self.queue(uid, updates);
    }

    fn queue(&self, uid: u64, u: mapache_render::Updates) {
        let mut q = self.gpu_queue.lock().unwrap();
        match q.iter_mut().find(|(id, _)| *id == uid) {
            Some((_, prev)) => prev.merge(u),
            None => q.push((uid, u)),
        }
    }

    pub fn pick(&self, ds: &DataSet, p: Pos2, skip: &FxHashSet<NodeIdx>) -> Option<Hit> {
        let w = self.to_world(p);
        let r = PICK_PX as f64 * self.scale;
        let b = BBox::around([EastNorth::new(w.x - r, w.y - r), EastNorth::new(w.x + r, w.y + r)].map(LatLon::from_en));
        let vertices = self.shows_vertices();
        let filters = &self.look.filters;
        let preferred_node = |n: NodeIdx| self.prefer.contains(&Prim::Node(n)) || ds.ways_of(n).any(|w| self.prefer.contains(&Prim::Way(w)));
        let (mut best_node, mut pref_node): (Option<(f32, NodeIdx)>, Option<(f32, NodeIdx)>) = (None, None);
        for n in ds.nodes_in(&b) {
            if skip.contains(&n) {
                continue;
            }
            let visible = vertices || ds.is_standalone(n) || !ds.node(n).tags.is_empty();
            if !visible || !filters.pickable(ds, Prim::Node(n)) {
                continue;
            }
            let d = self.screen(ds, n).distance(p);
            if d > PICK_PX {
                continue;
            }
            let slot = if !self.prefer.is_empty() && preferred_node(n) { &mut pref_node } else { &mut best_node };
            if slot.is_none_or(|(bd, _)| d < bd) {
                *slot = Some((d, n));
            }
        }
        if let Some((_, n)) = pref_node {
            return Some(Hit::Node(n));
        }
        let (mut best_way, mut pref_way): (Option<(f32, Hit)>, Option<(f32, Hit)>) = (None, None);
        for wi in ds.ways_in(&b) {
            if !filters.pickable(ds, Prim::Way(wi)) {
                continue;
            }
            let preferred = self.prefer.contains(&Prim::Way(wi));
            let nodes = &ds.way(wi).nodes;
            for (i, s) in nodes.windows(2).enumerate() {
                if skip.contains(&s[0]) || skip.contains(&s[1]) {
                    continue;
                }
                let (a, c) = (self.screen(ds, s[0]), self.screen(ds, s[1]));
                let (d, t) = seg_dist(p, a, c);
                let slot = if preferred { &mut pref_way } else { &mut best_way };
                if d <= PICK_PX && slot.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    let (ea, ec) = (ds.coord(s[0]).project(), ds.coord(s[1]).project());
                    let q = EastNorth::new(ea.x + (ec.x - ea.x) * t as f64, ea.y + (ec.y - ea.y) * t as f64);
                    *slot = Some((d, Hit::Way(wi, i, q)));
                }
            }
        }
        if let Some((_, h)) = pref_way {
            return Some(h);
        }
        if let Some((_, n)) = best_node {
            return Some(Hit::Node(n));
        }
        best_way.map(|(_, h)| h)
    }

    fn area_at(&self, ds: &DataSet, p: Pos2) -> Option<Prim> {
        let ll = LatLon::from_en(self.to_world(p));
        let filters = &self.look.filters;
        let mut best: Option<(f64, Prim)> = None;
        let mut seen = FxHashSet::default();
        for w in ds.ways_in(&BBox::point(ll)) {
            if !ds.way(w).is_closed() {
                continue;
            }
            let rels = ds.relations_of(Prim::Way(w)).iter().filter(|&&r| ds.tag(Prim::Relation(r), "type") == Some("multipolygon")).map(|&r| Prim::Relation(r));
            for a in std::iter::once(Prim::Way(w)).chain(rels) {
                if !seen.insert(a) || !ds.is_live(a) || !filters.pickable(ds, a) {
                    continue;
                }
                if a.way().is_some() && mapache_presets::geometry_of(ds, a) != mapache_presets::Geometry::Area {
                    continue;
                }
                if !mapache_core::multipolygon::area_contains(ds, a, ll) {
                    continue;
                }
                let size: f64 = mapache_core::multipolygon::area_polygons(ds, a).iter().map(|(outer, _)| mapache_core::measure::ring_area(ds, outer).abs()).sum();
                if best.is_none_or(|(b, _)| size < b) {
                    best = Some((size, a));
                }
            }
        }
        best.map(|(_, a)| a)
    }

    pub fn ui(
        &mut self,
        ui: &mut egui::Ui,
        editor: &mut Editor,
        format: Option<egui_wgpu::wgpu::TextureFormat>,
        preview: Option<&Command>,
        imagery: &mut crate::imagery::Imagery,
    ) -> Vec<ActionCall> {
        let t0 = std::time::Instant::now();
        self.sync_scenes(editor);
        if let Some(l) = editor.layer() {
            self.drop_stale_drawing(&l.ds);
        } else {
            self.drawing = None;
        }
        if self.preparing > 0 {
            ui.ctx().request_repaint();
        }
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let first_frame = self.rect == Rect::NOTHING;
        self.rect = response.rect;
        if first_frame
            && let Some(l) = editor.layer()
        {
            self.zoom_to(l.ds.focus_bbox());
        }
        painter.rect_filled(self.rect, 0.0, c32(self.look.style.palette.background));
        let ppp = ui.ctx().pixels_per_point();
        let veil = std::cell::OnceCell::new();
        let veil_color = c32(self.look.style.palette.background).gamma_multiply(self.veil_strength);
        imagery.paint_all(&painter, self.rect, self.scale, ppp, |p| self.to_world(p), |e| self.to_screen(e), |painter, source| {
            if self.veil_osm_maps && source.category == "osmbasedmap" {
                let veil = veil.get_or_init(|| editor.layer().filter(|l| l.visible).map(|l| self.veil_cells(l)).unwrap_or_default());
                for r in veil {
                    painter.rect_filled(*r, 0.0, veil_color);
                }
            }
        });
        let credits = imagery.credits();
        if credits != self.credits_seen {
            self.credits_open = !credits.is_empty();
            self.credits_seen = credits.clone();
        }
        let over_corner = ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| self.corner_rect.contains(p));
        let scale_bar = self.scale_bar(&painter);
        let scale_rect = scale_bar.as_ref().map_or(Rect::NOTHING, |s| s.rect);
        let corner = self.corner(&painter, &credits, self.credits_open || over_corner, scale_bar.as_ref().map_or(self.rect.left(), |s| s.rect.right() + crate::theme::space::S));
        let row_top = self.rect.bottom() - 8.0 - Self::info_icon(&painter).size().y - 5.0;
        self.bottom_bars = scale_bar.as_ref().map_or(row_top, |s| row_top.min(s.rect.top())) - crate::theme::space::M;

        let mut out = Vec::new();
        match editor.layer() {
            Some(l) => self.sync_prefer(l.selection(), l.selection_version()),
            None => self.sync_prefer(&[], 0),
        };
        self.handle_input(ui, &response, editor, imagery, &mut out);
        let used = response.drag_started() || response.clicked() || response.secondary_clicked() || (response.hovered() && ui.input(|i| i.smooth_scroll_delta != Vec2::ZERO || i.zoom_delta() != 1.0));
        if used && !over_corner {
            self.credits_open = false;
        }
        if let Some(l) = editor.layer().filter(|l| l.visible) {
            self.draw_bounds(&painter, &l.ds);
        }
        if self.grid.is_some() {
            self.draw_grid(&painter, ui.ctx());
        }
        if self.gaps.is_some() {
            self.draw_gaps(&painter);
        }

        if let Some(l) = editor.layer().filter(|l| l.visible) {
            if self.lanes_drawn(editor)
                && let Some(format) = format
            {
                self.draw_lanes_gpu(&painter, l.uid, &l.ds, l.selection(), format);
            }
            if editor.modules().any(|(m, on)| on && m.id == "sidewalks") {
                self.draw_sidewalk_tags(&painter, &l.ds);
            }
            if self.rating.is_some() && editor.modules().any(|(m, on)| on && m.id == "ontology") {
                self.draw_ratings(&painter, &l.ds);
            }
        }

        if let Some(format) = format {
            let ppp = ui.ctx().pixels_per_point();
            let active = editor.active_index();
            let mut order: Vec<usize> = (0..editor.layers().len()).filter(|&i| editor.layers()[i].visible).collect();
            order.sort_by_key(|&i| Some(i) == active);
            let view = self.view_bbox();
            let half = (self.rect.width() as f64 * self.scale / 2.0, self.rect.height() as f64 * self.scale / 2.0);
            let en_box = [self.center.x - half.0, self.center.y - half.1, self.center.x + half.0, self.center.y + half.1];
            let mut details = FxHashMap::default();
            let draws = order
                .into_iter()
                .filter_map(|i| {
                    let l = &editor.layers()[i];
                    let scene = self.scenes.get(&l.uid)?;
                    let in_focus = editor.view.filters.focus_size(&l.ds);
                    let focus = (1..=FEW_NODES).contains(&in_focus);
                    let few = focus || l.ds.node_count() <= FEW_NODES;
                    let shown = self.detail.get(&l.uid).copied().unwrap_or_default();
                    let detail = scene.detail(en_box, self.scale, shown);
                    details.insert(l.uid, detail);
                    let few_points = few || l.ds.nodes_near_count(&view) <= FEW_POINTS;
                    Some(LayerDraw {
                        uid: l.uid,
                        view: ViewUniform {
                            center: scene.to_local(self.center),
                            mpp: (self.scale / ppp as f64) as f32,
                            ppp,
                            viewport: [self.rect.width() * ppp, self.rect.height() * ppp],
                            show_vertices: if self.shows_vertices() && Some(i) == active { 1.0 } else { 0.0 },
                            point_scale: match self.scale {
                                _ if (1..=FEW_POINTS).contains(&in_focus) => 1.0,
                                s if s < 1.0 => 1.0,
                                s if s < 3.0 => 0.75,
                                s if s < 8.0 => 0.5,
                                s if s < 25.0 => 0.35,
                                _ if few_points => 0.35,
                                _ => 0.0,
                            },
                            alpha: if Some(i) == active { 1.0 } else { 0.4 },
                            layers: detail.shown,
                            _pad: [0.0; 2],
                        },
                    })
                })
                .collect();
            self.detail = details;
            let live = editor.layers().iter().map(|l| l.uid).collect();
            let cb = MapPaint { draws, live, updates: self.gpu_queue.clone(), format };
            painter.add(egui_wgpu::Callback::new_paint_callback(self.rect, cb));
        }

        self.draw_references(&painter, editor);
        self.draw_pending_area(&painter);
        self.draw_shape_preview(&painter);
        if let Some(l) = editor.layer().filter(|l| l.visible) {
            if let Some(c) = &self.change_overlay {
                self.draw_changes(&painter, &l.ds, c);
            } else if self.look.filters.shows_edits() {
                let key = (l.uid, l.ds.generation());
                if self.deleted.as_ref().is_none_or(|d| (d.0, d.1) != key) {
                    let deleted = l.ds.changes().deleted;
                    self.deleted = Some((key.0, key.1, mapache_core::Changes { deleted, ..Default::default() }));
                }
                if let Some((_, _, c)) = &self.deleted {
                    self.draw_changes(&painter, &l.ds, c);
                }
            }
            self.draw_fill_images(&painter, l);
            self.draw_repeat_images(&painter, l);
            if self.show_oneway {
                self.draw_oneway(&painter, l);
            }
            let (pois, icons) = self.poi_shapes(&painter, editor, l, &[corner.rect, scale_rect]);
            let mut taken = Room::new(self.rect);
            taken.extend(icons);
            taken.extend([corner.rect, scale_rect]);
            taken.extend(self.covered.iter().copied());
            self.draw_labels(&painter, l, taken);
            painter.extend(pois);
            if editor.modules().any(|(m, on)| on && m.id == "turns") {
                self.draw_turn_signs(&painter, &l.ds);
            }
            self.draw_lod_hint(&painter, l.uid);
            self.draw_overlays(&painter, &l.ds, l.selection(), preview);
            self.draw_marks(&painter, &l.ds);
        }
        self.draw_markers(&painter);
        self.help_rect = self.draw_mode_help(&painter);
        if self.placing_note
            && let Some(p) = response.hover_pos()
        {
            self.draw_note_cursor(&painter, p);
        }
        let mut lit = false;
        if let Some((r, _)) = &corner.info {
            let i = ui.interact(r.expand(4.0), egui::Id::unique("map_credits"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if i.clicked() {
                self.credits_open = !self.credits_open;
            }
            lit = i.hovered();
        }
        self.corner_rect = corner.rect;
        self.draw_corner(&painter, corner, lit);
        self.scale_rect = scale_rect;
        if let Some(s) = scale_bar.filter(|s| !s.rect.intersects(self.corner_rect)) {
            self.draw_scale_bar(&painter, s);
        }
        self.frame_ms = t0.elapsed().as_secs_f32() * 1000.0;
        out
    }

    fn handle_input(&mut self, ui: &egui::Ui, response: &egui::Response, editor: &Editor, imagery: &mut crate::imagery::Imagery, out: &mut Vec<ActionCall>) {
        let space = (response.hovered() || self.button_pan) && !ui.ctx().egui_wants_keyboard_input() && !self.keys_elsewhere && ui.input(|i| i.key_down(Key::Space));
        if response.drag_started_by(egui::PointerButton::Secondary) || response.drag_started_by(egui::PointerButton::Middle) || (space && response.drag_started_by(egui::PointerButton::Primary)) {
            self.button_pan = true;
        }
        if space && !self.button_pan {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
            self.zoom_and_keys(ui, response);
            self.hover_ll = response.hover_pos().map(|p| LatLon::from_en(self.to_world(p)));
            return;
        }
        if self.button_pan {
            if response.dragged() {
                let d = response.drag_delta();
                self.center.x -= d.x as f64 * self.scale;
                self.center.y += d.y as f64 * self.scale;
            }
            let left = ui.input(|i| i.pointer.primary_down());
            ui.ctx().set_cursor_icon(if space || left { CursorIcon::Grabbing } else { CursorIcon::Default });
            if response.drag_stopped() || !ui.input(|i| i.pointer.any_down()) {
                self.button_pan = false;
            }
            self.hover_ll = response.hover_pos().map(|p| LatLon::from_en(self.to_world(p)));
            return;
        }
        self.zoom_and_keys(ui, response);
        if self.zooming_area {
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::ZoomIn);
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.gesture = Gesture::Box(press_pos(ui, response).unwrap_or_default());
            }
            if response.drag_stopped() {
                if let (Gesture::Box(start), Some(end)) = (std::mem::replace(&mut self.gesture, Gesture::Idle), response.interact_pointer_pos())
                    && start.distance(end) > 4.0
                {
                    self.zoom_to(self.screen_bbox(start, end));
                }
                self.zooming_area = false;
            }
            return;
        }
        if self.picking_area {
            if response.hovered() {
                ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
            }
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.gesture = Gesture::Box(press_pos(ui, response).unwrap_or_default());
            }
            if response.drag_stopped() {
                if let (Gesture::Box(start), Some(end)) = (std::mem::replace(&mut self.gesture, Gesture::Idle), response.interact_pointer_pos()) {
                    let (a, b) = (self.to_world(start), self.to_world(end));
                    if start.distance(end) > 4.0 {
                        self.pending_area = Some((EastNorth::new(a.x.min(b.x), a.y.min(b.y)), EastNorth::new(a.x.max(b.x), a.y.max(b.y))));
                    }
                }
                self.picking_area = false;
            }
            return;
        }
        if self.pending_area.is_some() {
            if response.drag_started_by(egui::PointerButton::Primary)
                && let Some(press) = press_pos(ui, response)
                && let (Some(h), Some(orig)) = (self.area_handle(press), self.pending_area)
            {
                self.gesture = Gesture::AreaEdit { handle: h, orig, from: self.to_world(press) };
            }
            if let Gesture::AreaEdit { handle, orig, from } = self.gesture {
                ui.ctx().set_cursor_icon(handle.cursor());
                if let Some(p) = response.interact_pointer_pos().filter(|_| response.dragged()) {
                    let w = self.to_world(p);
                    self.pending_area = Some(handle.apply(orig, w.x - from.x, w.y - from.y));
                }
                if response.drag_stopped() {
                    self.gesture = Gesture::Idle;
                }
                return;
            }
            if let Some(h) = response.hover_pos().and_then(|p| self.area_handle(p)) {
                ui.ctx().set_cursor_icon(h.cursor());
            }
        }
        if self.place_shape(ui, response) {
            return;
        }
        if self.place_note(ui, response) {
            return;
        }
        if !self.is_drawing()
            && let Some(l) = imagery.moving()
        {
            self.move_imagery(ui, response, l);
            return;
        }
        let Some(l) = editor.layer().filter(|l| l.visible) else {
            if response.drag_started_by(egui::PointerButton::Primary) {
                self.start_pan(ui, response);
            }
            if let (true, Some(p)) = (response.clicked(), response.interact_pointer_pos())
                && !self.marker_click(p)
            {
                out.push(self.reference_click(editor, p));
            }
            self.hover_ll = response.hover_pos().map(|p| LatLon::from_en(self.to_world(p)));
            return;
        };
        let ds = &l.ds;
        let pointer = response.hover_pos().or_else(|| pointer_hook().map(|ll| self.to_screen(ll.project())));
        let shift = ui.input(|i| i.modifiers.shift);

        let skip: FxHashSet<NodeIdx> = match &self.gesture {
            Gesture::Move { moving, .. } => moving.clone(),
            _ => FxHashSet::default(),
        };
        self.hover = pointer.and_then(|p| self.pick_data(ds, p, &skip));
        let keys = ui.input(|i| i.modifiers) | modifiers_hook();
        self.quick = match (&self.gesture, pointer) {
            (Gesture::Idle, Some(p)) if self.drawing.is_none() && self.rect_mode.is_none() => self.quick_edit(ds, p, keys),
            _ => None,
        };
        self.hover_ll = pointer.map(|p| LatLon::from_en(self.to_world(p)));

        let on_midpoint = pointer.is_some_and(|p| self.midpoints(ds, l.selection()).iter().any(|m| m.2.distance(p) <= MIDPOINT_REACH) || self.corner_handle(ds, l.selection(), Some(p)).is_some_and(|h| h.at.distance(p) <= MIDPOINT_REACH));
        let cursor = match (&self.gesture, &self.drawing, self.hover) {
            (Gesture::Move { .. } | Gesture::Insert { .. } | Gesture::Round { .. }, ..) => CursorIcon::Default,
            (_, None, _) if on_midpoint => CursorIcon::Default,
            (_, Some(_), _) => CursorIcon::Crosshair,
            _ if self.rect_mode.is_some() => CursorIcon::Crosshair,
            (_, None, Some(_)) => CursorIcon::Default,
            _ => CursorIcon::Default,
        };
        if response.hovered() {
            ui.ctx().set_cursor_icon(cursor);
        }

        if let Some(pts) = &mut self.rect_mode {
            let (esc, back) = ui.input(|i| (i.key_pressed(Key::Escape), i.key_pressed(Key::Backspace)));
            if esc {
                self.rect_mode = None;
                self.rect_nodes.clear();
            } else if back {
                pts.pop();
                self.rect_nodes.truncate(pts.len());
            }
        }
        if self.drawing.is_some() && !ui.ctx().egui_wants_keyboard_input() {
            let (enter, esc, back, typed) = ui.input(|i| {
                let typed: String = i
                    .events
                    .iter()
                    .filter_map(|e| if let egui::Event::Text(t) = e { Some(t.as_str()) } else { None })
                    .flat_map(|t| t.chars())
                    .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
                    .map(|c| if c == ',' { '.' } else { c })
                    .collect();
                (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape), i.key_pressed(Key::Backspace), typed)
            });
            if ui.input(|i| i.key_pressed(Key::F) && i.modifiers.is_none()) {
                self.follow_line(ds);
            }
            let has_length = self.drawing.as_ref().is_some_and(|d| !d.length.is_empty());
            if let Some(d) = &mut self.drawing {
                d.length.push_str(&typed);
            }
            if esc {
                self.finish_drawing(ds, out);
            } else if enter && has_length {
                let toward = pointer.unwrap_or(self.rect.center());
                if let Some(at) = self.draw_target(ds, toward, shift).filter(|(_, h)| h.is_none()).map(|(p, _)| p) {
                    self.on_draw_click_at(ds, toward, Some(at), out);
                }
            } else if enter {
                self.finish_drawing(ds, out);
            } else if back
                && let Some(d) = &mut self.drawing
                && d.length.pop().is_none()
            {
                d.nodes.pop();
            }
        }

        if response.secondary_clicked() {
            if let Some(h) = self.hover
                && !self.prefer.contains(&h.prim())
            {
                out.push(select(ds, &[h.prim()]));
            }
            self.radial_at = pointer.or(response.interact_pointer_pos());
        }

        if response.drag_started_by(egui::PointerButton::Primary) && self.drawing.is_some() && self.drag_pans {
            self.start_pan(ui, response);
            return;
        }
        if response.drag_started_by(egui::PointerButton::Primary) && self.drawing.is_none() {
            let press = press_pos(ui, response).unwrap_or_default();
            let hit = self.pick_data(ds, press, &FxHashSet::default());
            let alt = ui.input(|i| i.modifiers.alt);
            if self.grid_cell_at(press).is_some() {
                self.start_pan(ui, response);
                return;
            }
            let midpoint = self.midpoints(ds, l.selection()).into_iter().find(|m| m.2.distance(press) <= MIDPOINT_REACH);
            let corner = if midpoint.is_none() { self.corner_handle(ds, l.selection(), Some(press)).filter(|h| h.at.distance(press) <= MIDPOINT_REACH) } else { None };
            self.gesture = match (drag_start(self.drag_pans, hit.is_some(), midpoint.is_some() || corner.is_some(), shift, alt), hit, midpoint) {
                (DragStart::Handle, _, Some((way, index, _))) => Gesture::Insert { way, index, at: self.to_world(press) },
                (DragStart::Handle, _, None) => match corner {
                    Some(h) => Gesture::Round { way: h.way, node: h.node, radius: None, largest: false },
                    None => Gesture::Idle,
                },
                (DragStart::Lasso, ..) => Gesture::Lasso(vec![press]),
                (DragStart::Box, ..) => Gesture::Box(press),
                (DragStart::Move, Some(h), _) => {
                    let p = h.prim();
                    let selected = self.prefer.contains(&p);
                    let targets: Vec<Prim> = if selected { l.selection().to_vec() } else { vec![p] };
                    if !selected {
                        out.push(select(ds, &[p]));
                    }
                    let nodes = mapache_tools::collect_nodes(ds, &targets);
                    Gesture::Move { moving: nodes.iter().copied().collect(), nodes, from: self.to_world(press), delta: EastNorth::default(), snap: None, slide: None, partners: Vec::new() }
                }
                (DragStart::Pan, ..) => {
                    self.start_pan(ui, response);
                    return;
                }
                _ => Gesture::Idle,
            };
        }
        if response.dragged()
            && let Gesture::Round { way, node, .. } = self.gesture
            && let Some(p) = response.interact_pointer_pos()
        {
            let (r, at_most) = round_radius(ds, way, node, self.place_at(p), shift);
            if let Gesture::Round { radius, largest, .. } = &mut self.gesture {
                (*radius, *largest) = (r, at_most);
            }
        }
        if response.dragged() {
            let world = response.interact_pointer_pos().map(|p| self.to_world(p));
            let target = self.hover;
            let free = ui.input(|i| i.modifiers.alt);
            let along = ui.input(|i| i.modifiers.shift);
            match &mut self.gesture {
                Gesture::Insert { at, .. } => {
                    if let Some(w) = world {
                        *at = w;
                    }
                }
                Gesture::Lasso(pts) => {
                    if let Some(p) = response.interact_pointer_pos()
                        && pts.last().is_none_or(|q| q.distance(p) > 3.0)
                    {
                        pts.push(p);
                    }
                }
                Gesture::Move { nodes, moving, from, delta, snap, slide, partners } => {
                    if let Some(w) = world {
                        *delta = EastNorth::new(w.x - from.x, w.y - from.y);
                    }
                    *snap = None;
                    let mut sliding = false;
                    for (o, _) in partners.drain(..) {
                        moving.remove(&o);
                    }
                    let carried = match (nodes.as_slice(), along, world) {
                        ([n], true, Some(w)) => mapache_mod_lanes::tools::kerb_drag(ds, *n, w)
                            .map(|(at, other)| (at, other.into_iter().collect::<Vec<_>>()))
                            .or_else(|| mapache_mod_lanes::tools::crossing_drag(ds, *n, w)),
                        _ => None,
                    };
                    if let (Some((at, others)), [n]) = (carried, nodes.as_slice()) {
                        let p0 = ds.coord(*n).project();
                        *delta = EastNorth::new(at.x - p0.x, at.y - p0.y);
                        for (o, to) in others {
                            moving.insert(o);
                            partners.push((o, to));
                        }
                        sliding = true;
                    } else if let ([n], true, Some(w)) = (nodes.as_slice(), along, world) {
                        if slide.is_none() {
                            *slide = slide_line(ds, *n, *delta);
                        }
                        if let Some((a, b)) = *slide {
                            let (dx, dy) = (b.x - a.x, b.y - a.y);
                            let t = (((w.x - a.x) * dx + (w.y - a.y) * dy) / (dx * dx + dy * dy).max(1e-12)).clamp(0.02, 0.98);
                            let p0 = ds.coord(*n).project();
                            *delta = EastNorth::new(a.x + dx * t - p0.x, a.y + dy * t - p0.y);
                            sliding = true;
                        }
                    }
                    if let ([n], false, false, Some(h)) = (nodes.as_slice(), free, sliding, target) {
                        let at = match h {
                            Hit::Node(t) => Some(ds.coord(t).project()),
                            Hit::Way(w, _, q) => (!ds.way(w).nodes.contains(n)).then_some(q),
                        };
                        if let Some(at) = at {
                            let p0 = ds.coord(*n).project();
                            *delta = EastNorth::new(at.x - p0.x, at.y - p0.y);
                            *snap = Some(h);
                        }
                    }
                }
                _ => {}
            }
        }
        if response.drag_stopped() {
            match std::mem::replace(&mut self.gesture, Gesture::Idle) {
                Gesture::Move { nodes, snap: Some(h), .. } if nodes.len() == 1 => {
                    let id = |n: NodeIdx| ds.osm_id(Prim::Node(n)).to_string();
                    let to = match h {
                        Hit::Node(t) => ds.coord(t),
                        Hit::Way(_, _, q) => LatLon::from_en(q),
                    };
                    let far = mapache_core::measure::distance(ds.coord(nodes[0]), to);
                    out.push(ask_if_far(far, self.far_drag, match h {
                        Hit::Node(t) => ActionCall::new("edit.connect_node", json!({ "node": id(nodes[0]), "to": id(t) })),
                        Hit::Way(w, i, q) => {
                            let ll = LatLon::from_en(q);
                            let wn = &ds.way(w).nodes;
                            ActionCall::new(
                                "edit.connect_node",
                                json!({ "node": id(nodes[0]), "to": ds.osm_id(Prim::Way(w)).to_string(), "between": [id(wn[i]), id(wn[i + 1])], "lat": ll.lat(), "lon": ll.lon() }),
                            )
                        }
                    }));
                }
                Gesture::Move { nodes, from, delta, partners, .. } if delta.x != 0.0 || delta.y != 0.0 => {
                    let far = mapache_core::measure::distance(LatLon::from_en(from), LatLon::from_en(EastNorth::new(from.x + delta.x, from.y + delta.y)));
                    let mut coords = serde_json::Map::new();
                    for n in nodes {
                        let p = ds.coord(n).project();
                        let ll = LatLon::from_en(EastNorth::new(p.x + delta.x, p.y + delta.y));
                        coords.insert(ds.osm_id(Prim::Node(n)).to_string(), json!([ll.lat(), ll.lon()]));
                    }
                    for (o, at) in partners {
                        let ll = LatLon::from_en(at);
                        coords.insert(ds.osm_id(Prim::Node(o)).to_string(), json!([ll.lat(), ll.lon()]));
                    }
                    out.push(ask_if_far(far, self.far_drag, ActionCall::new("edit.set_coords", json!({ "coords": coords }))));
                }
                Gesture::Round { node, radius: Some(r), .. } => {
                    out.push(ActionCall::new("tool.round_corners", json!({ "radius": r, "corner": ds.osm_id(Prim::Node(node)).to_string(), "nodes": self.round_nodes })));
                }
                Gesture::Insert { way, index, at } => {
                    let ll = LatLon::from_en(at);
                    let id = ds.osm_id(Prim::Way(way)).to_string();
                    out.push(ActionCall::new("edit.insert_node", json!({ "way": id, "index": index, "lat": ll.lat(), "lon": ll.lon() })));
                    out.push(ActionCall::new("selection.set", json!({ "ids": [id] })));
                }
                Gesture::Lasso(pts) if pts.len() >= 3 => {
                    let ring: Vec<Value> = pts
                        .iter()
                        .map(|&p| {
                            let ll = self.place_at(p);
                            json!([ll.lat(), ll.lon()])
                        })
                        .collect();
                    out.push(ActionCall::new("selection.polygon", json!({ "polygon": ring, "add": shift })));
                }
                Gesture::Box(start) => {
                    if let Some(end) = response.interact_pointer_pos() {
                        out.push(ActionCall::new("selection.box", json!({ "bbox": self.screen_bbox(start, end).swne(), "add": shift })));
                    }
                }
                _ => {}
            }
        }

        let click_pos = response.interact_pointer_pos();
        self.click_preview = None;
        if let Some((action, _, anywhere, own)) = &self.click_action {
            let call = |p: Value| {
                let mut p = p;
                if let (Some(o), Some(m)) = (p.as_object_mut(), own.as_object()) {
                    o.extend(m.iter().map(|(k, v)| (k.clone(), v.clone())));
                }
                ActionCall::new(action, p)
            };
            if response.hovered() {
                ui.ctx().set_cursor_icon(if self.hover.is_some() { CursorIcon::Default } else { CursorIcon::Crosshair });
            }
            let shift = *anywhere && ui.input(|i| i.modifiers.shift);
            let q = |d: f64| if *anywhere { (d * 2e5).round() / 2e5 } else { d };
            if let (true, Some(p)) = (*anywhere, response.hover_pos()) {
                let at = LatLon::from_en(self.to_world(p));
                self.click_preview = Some(call(json!({ "at": [q(at.lat()), q(at.lon())], "shift": shift })));
            }
            if let (true, Some(p)) = (response.clicked(), click_pos) {
                let at = LatLon::from_en(self.to_world(p));
                let at = LatLon::from_degrees(q(at.lat()), q(at.lon()));
                let n = out.len();
                match self.pick(ds, p, &FxHashSet::default()) {
                    Some(h) if *anywhere => out.push(call(json!({ "target": ds.osm_id(h.prim()).to_string(), "at": [at.lat(), at.lon()], "shift": shift }))),
                    Some(h) => out.push(call(json!({ "target": ds.osm_id(h.prim()).to_string(), "at": [at.lat(), at.lon()] }))),
                    None if *anywhere => out.push(call(json!({ "at": [at.lat(), at.lon()], "shift": shift }))),
                    None => {}
                }
                self.click_used = out.len() > n;
            }
            return;
        }
        let finished_at = if response.clicked() || response.double_clicked() { self.draw_finished_at.take() } else { self.draw_finished_at };
        if response.double_clicked() {
            if let Some(p) = click_pos
                && !finished_at.is_some_and(|f| f.distance(p) < PICK_PX)
            {
                self.on_double_click(ds, p, out);
            }
        } else if response.clicked() && self.rect_mode.is_some() {
            let world = click_pos.map(|p| self.to_world(p));
            let snap = self.rect_mode.as_ref().filter(|p| p.len() < 2).and_then(|_| self.rect_snap(ds));
            let extend = self.rect_extends(ds, l.selection(), ui.input(|i| i.modifiers.alt));
            if let (Some(wp), Some(pts)) = (world, &mut self.rect_mode) {
                pts.push(snap.map_or(wp, |s| s.at(ds)));
                self.rect_nodes.push(snap);
                if pts.len() == 3 {
                    let ll = |e: EastNorth| {
                        let l = LatLon::from_en(e);
                        json!([l.lat(), l.lon()])
                    };
                    let mut p = json!({ "a": ll(pts[0]), "b": ll(pts[1]), "c": ll(pts[2]) });
                    for (k, s) in ["a", "b"].iter().zip(&self.rect_nodes) {
                        match s {
                            Some(RectSnap::Node(n)) => p[format!("{k}_node")] = json!(ds.osm_id(Prim::Node(*n)).to_string()),
                            Some(RectSnap::Wall(w, i, _)) => p[format!("{k}_on")] = json!({ "way": ds.osm_id(Prim::Way(*w)).to_string(), "index": i + 1 }),
                            None => {}
                        }
                    }
                    if let Some(w) = extend {
                        p["extend"] = json!(ds.osm_id(Prim::Way(w)).to_string());
                    }
                    out.push(ActionCall::new("draw.rectangle", p));
                    pts.clear();
                    self.rect_nodes.clear();
                }
            }
        } else if response.clicked()
            && let Some(p) = click_pos
        {
            if self.drawing.is_some() {
                let forced = self.draw_target(ds, p, shift).filter(|(_, h)| h.is_none() && (shift || self.drawing.as_ref().is_some_and(|d| !d.length.is_empty()))).map(|(q, _)| q);
                self.on_draw_click_at(ds, p, forced, out);
            } else {
                if !shift && self.marker_click(p) {
                    return;
                }
                if let Some(q) = &self.quick {
                    match q {
                        QuickEdit::Remove { way, node, result: Ok(_) } => {
                            let (wid, nid) = (ds.osm_id(Prim::Way(*way)).to_string(), ds.osm_id(Prim::Node(*node)).to_string());
                            out.push(ActionCall::new("edit.remove_node", json!({ "way": wid, "node": nid })));
                        }
                        QuickEdit::Remove { .. } => {}
                        QuickEdit::Add { way, index, at } => {
                            let (wid, ll) = (ds.osm_id(Prim::Way(*way)).to_string(), LatLon::from_en(*at));
                            out.push(ActionCall::new("edit.insert_node", json!({ "way": wid, "index": index, "lat": ll.lat(), "lon": ll.lon() })));
                            out.push(ActionCall::new("selection.set", json!({ "ids": [wid] })));
                        }
                    }
                    return;
                }
                if let Some(c) = self.grid_cell_at(p) {
                    if shift {
                        let new: Vec<Prim> = c.behind.iter().copied().filter(|p| !self.prefer.contains(p)).collect();
                        if !new.is_empty() {
                            out.push(select_more(ds, &new));
                        }
                    } else {
                        out.push(if c.behind.is_empty() { ActionCall::new("selection.clear", Value::Null) } else { select(ds, &c.behind) });
                    }
                    return;
                }
                let data_hit = self.pick(ds, p, &FxHashSet::default()).map(Hit::prim).or_else(|| match self.pick_reference(editor, p) {
                    Some(_) => None,
                    None => self.area_at(ds, p),
                });
                match data_hit {
                    Some(h) if shift => out.push(ActionCall::new("selection.toggle", json!({ "ids": [ds.osm_id(h).to_string()] }))),
                    Some(h) => out.push(select(ds, &[h])),
                    None if shift => {}
                    None => {
                        if !l.selection().is_empty() {
                            out.push(ActionCall::new("selection.clear", Value::Null));
                        }
                        out.push(self.reference_click(editor, p));
                    }
                }
            }
        }
    }

    fn start_pan(&mut self, ui: &egui::Ui, response: &egui::Response) {
        self.button_pan = true;
        self.gesture = Gesture::Idle;
        if let (Some(from), Some(now)) = (press_pos(ui, response), response.interact_pointer_pos()) {
            let d = now - from;
            self.center.x -= d.x as f64 * self.scale;
            self.center.y += d.y as f64 * self.scale;
        }
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }

    fn zoom_and_keys(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let (now, wheel) = ui.input(|i| {
            let wheel: Vec<_> = i
                .raw
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, source, .. } => Some((*unit, *delta, *source)),
                    _ => None,
                })
                .collect();
            (i.time, wheel)
        });
        for (unit, delta, source) in wheel {
            let going_on = (now - self.scroll_at < SCROLL_GAP).then_some(self.scroll_from_pad);
            self.scroll_from_pad = scroll_from_pad(unit, delta, source, going_on);
            self.scroll_at = now;
        }
        if let Some(p) = response.hover_pos() {
            let (mut scroll, mut pinch, cmd) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta(), i.modifiers.command || i.modifiers.ctrl));
            if self.scroll_reversed {
                scroll = -scroll;
                if cmd && pinch > 0.0 {
                    pinch = 1.0 / pinch;
                }
            }
            if self.pad_pans && self.scroll_from_pad && scroll != Vec2::ZERO {
                self.center.x -= scroll.x as f64 * self.scale;
                self.center.y += scroll.y as f64 * self.scale;
                if (pinch - 1.0).abs() > 1e-6 {
                    self.zoom_at(p, pinch as f64);
                }
            } else {
                if self.scroll_from_pad && scroll != Vec2::ZERO {
                    self.pad_zoomed = true;
                }
                let factor = pinch as f64 * (scroll.y as f64 / 180.0).exp();
                if (factor - 1.0).abs() > 1e-6 {
                    self.zoom_at(p, factor);
                }
            }
        }
        if !ui.ctx().egui_wants_keyboard_input() && !self.keys_elsewhere {
            let mut vertical = self.arrows_taken[0];
            if let Gesture::Round { .. } = &self.gesture {
                vertical = true;
                let (down, up) = ui.input_mut(|i| (i.consume_key(egui::Modifiers::NONE, Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, Key::ArrowUp)));
                if down != up {
                    let info = mapache_tools::Tool::info(&mapache_tools::RoundCorners);
                    if let Some(spec) = info.params.iter().find(|p| p.name == "nodes") {
                        self.round_nodes = mapache_tools::step_count(&spec.kind, self.round_nodes, up);
                        ui.ctx().request_repaint();
                    }
                }
            }
            let (l, r, u, d, dt) = ui.input(|i| {
                (
                    i.key_down(Key::ArrowLeft),
                    i.key_down(Key::ArrowRight),
                    i.key_down(Key::ArrowUp),
                    i.key_down(Key::ArrowDown),
                    i.stable_dt.min(0.1) as f64,
                )
            });
            let step = 700.0 * dt * self.scale;
            let (l, r) = (l && !self.arrows_taken[1], r && !self.arrows_taken[1]);
            let (u, d) = (u && !vertical, d && !vertical);
            let (dx, dy) = ((r as i32 - l as i32) as f64, (u as i32 - d as i32) as f64);
            if dx != 0.0 || dy != 0.0 {
                self.center.x += dx * step;
                self.center.y += dy * step;
                ui.ctx().request_repaint();
            }
        }
    }

    pub fn pending_bbox(&self) -> Option<BBox> {
        let (a, b) = self.pending_area?;
        Some(BBox::around([a, b].map(LatLon::from_en)))
    }

    fn pending_rect(&self) -> Option<Rect> {
        let (a, b) = self.pending_area?;
        Some(Rect::from_two_pos(self.to_screen(a), self.to_screen(b)))
    }

    fn area_handle(&self, p: Pos2) -> Option<AreaHandle> {
        let r = self.pending_rect()?;
        const G: f32 = 8.0;
        let near = |a: f32, b: f32| (a - b).abs() <= G;
        let (in_x, in_y) = (p.x >= r.left() - G && p.x <= r.right() + G, p.y >= r.top() - G && p.y <= r.bottom() + G);
        let (n, s, w, e) = (near(p.y, r.top()), near(p.y, r.bottom()), near(p.x, r.left()), near(p.x, r.right()));
        Some(match (n, s, w, e) {
            (true, _, true, _) => AreaHandle::NW,
            (true, _, _, true) => AreaHandle::NE,
            (_, true, true, _) => AreaHandle::SW,
            (_, true, _, true) => AreaHandle::SE,
            (true, ..) if in_x => AreaHandle::N,
            (_, true, ..) if in_x => AreaHandle::S,
            (_, _, true, _) if in_y => AreaHandle::W,
            (_, _, _, true) if in_y => AreaHandle::E,
            _ if r.contains(p) => AreaHandle::Move,
            _ => return None,
        })
    }

    fn draw_shape_preview(&self, painter: &egui::Painter) {
        let stroke = Stroke::new(2.0, Color32::from_rgb(90, 220, 255));
        for ring in &self.shape_preview {
            let mut pts: Vec<Pos2> = ring.iter().map(|p| self.to_screen(p.project())).collect();
            if let Some(&first) = pts.first() {
                pts.push(first);
                painter.extend(Shape::dashed_line(&pts, stroke, 6.0, 4.0));
            }
        }
    }

    fn draw_pending_area(&self, painter: &egui::Painter) {
        let blue = Color32::from_rgb(110, 170, 255);
        if let (true, Gesture::Box(start), Some(p)) = (self.zooming_area, &self.gesture, painter.ctx().pointer_latest_pos()) {
            let r = Rect::from_two_pos(*start, p);
            painter.rect_filled(r, 0.0, Color32::from_white_alpha(18));
            painter.rect_stroke(r, 0.0, Stroke::new(1.5, Color32::from_white_alpha(200)), egui::StrokeKind::Middle);
            return;
        }
        if let (true, Gesture::Box(start), Some(p)) = (self.picking_area, &self.gesture, painter.ctx().pointer_latest_pos()) {
            let r = Rect::from_two_pos(*start, p);
            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(110, 170, 255, 28));
            painter.rect_stroke(r, 0.0, Stroke::new(2.0, blue), egui::StrokeKind::Middle);
            let bb = self.screen_bbox(r.left_top(), r.right_bottom());
            painter.extend(map_tag(painter, mapache_core::measure::format_box(&bb), None, |size| r.center_top() - Vec2::new(size.x / 2.0, size.y + 8.0)));
            return;
        }
        let Some(r) = self.pending_rect() else { return };
        painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(110, 170, 255, 28));
        painter.rect_stroke(r, 0.0, Stroke::new(2.0, blue), egui::StrokeKind::Middle);
        let handles = [
            r.left_top(), r.center_top(), r.right_top(), r.right_center(),
            r.right_bottom(), r.center_bottom(), r.left_bottom(), r.left_center(),
        ];
        for h in handles {
            painter.rect_filled(Rect::from_center_size(h, Vec2::splat(9.0)), 2.0, Color32::WHITE);
            painter.rect_stroke(Rect::from_center_size(h, Vec2::splat(9.0)), 2.0, Stroke::new(1.5, blue), egui::StrokeKind::Middle);
        }
    }

    fn reference_click(&self, editor: &Editor, p: Pos2) -> ActionCall {
        match self.pick_reference(editor, p) {
            Some((l, f)) => ActionCall::new("reference.select", json!({ "layer": l, "feature": f })),
            None => ActionCall::new("reference.clear", Value::Null),
        }
    }

    pub fn pick_reference(&self, editor: &Editor, p: Pos2) -> Option<(usize, usize)> {
        let ll = LatLon::from_en(self.to_world(p));
        let tol = PICK_PX;
        for (li, layer) in editor.references().iter().enumerate().rev() {
            if !layer.visible {
                continue;
            }
            for (fi, f) in layer.data.features.iter().enumerate().rev() {
                let b = f.bbox();
                if !self.bbox_rect(&b).expand(tol).contains(p) {
                    continue;
                }
                for g in &f.parts {
                    let hit = match g {
                        Geometry::Point(q) => self.to_screen(q.project()).distance(p) <= tol,
                        Geometry::Line(l) => l.windows(2).any(|s| seg_dist(p, self.to_screen(s[0].project()), self.to_screen(s[1].project())).0 <= tol),
                        Geometry::Polygon(rings) => rings.first().is_some_and(|r| ring_contains(r, ll)) && !rings[1..].iter().any(|h| ring_contains(h, ll)),
                    };
                    if hit {
                        return Some((li, fi));
                    }
                }
            }
        }
        None
    }

    fn decimated(&self, pts: &[LatLon]) -> Vec<Pos2> {
        let mut out: Vec<Pos2> = Vec::with_capacity(pts.len().min(4096));
        for q in pts {
            let s = self.to_screen(q.project());
            if out.last().is_none_or(|l| l.distance(s) >= 1.0) {
                out.push(s);
            }
        }
        out
    }

    fn draw_references(&self, painter: &egui::Painter, editor: &Editor) {
        let view = self.view_bbox();
        let sel = editor.reference_selection();
        let line = Color32::from_rgb(232, 96, 232);
        let mut shapes = Vec::new();
        for (li, layer) in editor.references().iter().enumerate() {
            if !layer.visible {
                continue;
            }
            let dots = layer.data.features.len() > 500;
            for (fi, f) in layer.data.features.iter().enumerate() {
                if !f.bbox().intersects(&view) {
                    continue;
                }
                let selected = sel == Some((li, fi));
                let stroke = Stroke::new(if selected { 3.0 } else { 1.5 }, if selected { line } else { line.gamma_multiply(0.75) });
                for g in &f.parts {
                    match g {
                        Geometry::Point(q) if dots && !selected => shapes.push(Shape::circle_filled(self.to_screen(q.project()), 1.6, stroke.color)),
                        Geometry::Point(q) => shapes.push(Shape::circle_stroke(self.to_screen(q.project()), 5.0, stroke)),
                        Geometry::Line(l) => shapes.push(Shape::line(self.decimated(l), stroke)),
                        Geometry::Polygon(rings) => {
                            if selected
                                && let Some(mesh) = self.fill_mesh(rings, Color32::from_rgba_unmultiplied(232, 96, 232, 40))
                            {
                                shapes.push(Shape::mesh(mesh));
                            }
                            for r in rings {
                                shapes.push(Shape::closed_line(self.decimated(r), stroke));
                            }
                        }
                    }
                }
            }
        }
        painter.extend(shapes);
    }

    fn fill_mesh(&self, rings: &[Vec<LatLon>], color: Color32) -> Option<egui::Mesh> {
        let rings: Vec<Vec<Pos2>> = rings.iter().map(|r| self.decimated(r)).collect();
        let tris = mapache_core::plane::triangulate(&rings.iter().map(|r| r.iter().map(|p| [p.x as f64, p.y as f64]).collect::<Vec<_>>()).collect::<Vec<_>>());
        if tris.is_empty() {
            return None;
        }
        let mut mesh = egui::Mesh::default();
        for &v in rings.iter().flatten() {
            mesh.colored_vertex(v, color);
        }
        mesh.indices = tris;
        Some(mesh)
    }

    fn area_cells(&self, ds: &DataSet, inside: bool) -> Vec<Rect> {
        self.cells_of(&ds.bounds, inside)
    }

    fn veil_cells(&self, l: &mapache_editor::Layer) -> Vec<Rect> {
        if !l.ds.bounds.is_empty() {
            return self.area_cells(&l.ds, true);
        }
        let key = (l.uid, l.ds.generation());
        let mut memo = self.data_extent.borrow_mut();
        let extent = match &*memo {
            Some((k, b)) if *k == key => *b,
            _ => {
                let b = l.ds.data_bbox();
                *memo = Some((key, b));
                b
            }
        };
        if extent.is_empty() { Vec::new() } else { self.cells_of(&[extent], true) }
    }

    fn cells_of(&self, bounds: &[BBox], inside: bool) -> Vec<Rect> {
        if bounds.is_empty() {
            return Vec::new();
        }
        let view = self.rect;
        let mut areas: Vec<Rect> = bounds
            .iter()
            .map(|b| self.bbox_rect(b))
            .filter(|r| r.intersects(view))
            .map(|r| Rect::from_min_max(r.min.round(), r.max.round()).intersect(view))
            .filter(|r| r.width() > 0.0 && r.height() > 0.0)
            .collect();
        areas.sort_by(|a, b| a.left().total_cmp(&b.left()));
        let mut xs: Vec<f32> = areas.iter().flat_map(|r| [r.left(), r.right()]).chain([view.left(), view.right()]).collect();
        xs.sort_by(f32::total_cmp);
        xs.dedup();
        let mut cells: Vec<Rect> = Vec::new();
        let mut flush = |runs: &[(f32, f32)], left: f32, right: f32| {
            cells.extend(runs.iter().map(|&(top, bottom)| Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom))));
        };
        let (mut next, mut over) = (0, Vec::<Rect>::new());
        let (mut runs, mut since) = (Vec::<(f32, f32)>::new(), view.left());
        for cx in xs.windows(2) {
            let x = cx[0];
            while next < areas.len() && areas[next].left() <= x {
                over.push(areas[next]);
                next += 1;
            }
            over.retain(|a| a.right() > x);
            let mut spans: Vec<(f32, f32)> = over.iter().map(|a| (a.top(), a.bottom())).collect();
            spans.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut covered: Vec<(f32, f32)> = Vec::new();
            for (top, bottom) in spans {
                match covered.last_mut() {
                    Some(last) if top <= last.1 => last.1 = last.1.max(bottom),
                    _ => covered.push((top, bottom)),
                }
            }
            let column = if inside {
                covered
            } else {
                let mut gaps = Vec::new();
                let mut y = view.top();
                for (top, bottom) in covered {
                    if top > y {
                        gaps.push((y, top));
                    }
                    y = y.max(bottom);
                }
                if y < view.bottom() {
                    gaps.push((y, view.bottom()));
                }
                gaps
            };
            if column != runs {
                flush(&runs, since, x);
                (runs, since) = (column, x);
            }
        }
        flush(&runs, since, view.right());
        cells
    }

    fn draw_bounds(&self, painter: &egui::Painter, ds: &DataSet) {
        if !self.show_bounds {
            return;
        }
        let cells = self.area_cells(ds, false);
        let light = self.look.style.palette.light;
        let shade = Color32::from_black_alpha(if light { 20 } else { 50 });
        const GAP: f32 = 12.0;
        let stroke = Stroke::new(1.0, if light { Color32::from_black_alpha(40) } else { Color32::from_white_alpha(34) });
        for r in cells {
            painter.rect_filled(r, 0.0, shade);
            let p = painter.with_clip_rect(r);
            let (from, to) = (((r.left() + r.top()) / GAP).floor() as i32, ((r.right() + r.bottom()) / GAP).ceil() as i32);
            for k in from..=to {
                let c = k as f32 * GAP;
                p.line_segment([egui::pos2(c - r.top(), r.top()), egui::pos2(c - r.bottom(), r.bottom())], stroke);
            }
        }
    }

    fn draw_changes(&self, painter: &egui::Painter, ds: &DataSet, c: &mapache_core::Changes) {
        use crate::review::{CREATED, DELETED, MODIFIED};
        let view = self.view_bbox();
        let mut shapes = Vec::new();
        let mut budget = 50_000usize;
        for (list, color, dashed) in [(&c.deleted, DELETED, true), (&c.modified, MODIFIED, false), (&c.created, CREATED, false)] {
            for &p in list.iter() {
                if budget == 0 {
                    break;
                }
                match p {
                    Prim::Way(w) => {
                        let nodes = &ds.way(w).nodes;
                        if !nodes.iter().any(|&n| view.contains(ds.coord(n))) {
                            continue;
                        }
                        budget = budget.saturating_sub(nodes.len());
                        let pts: Vec<Pos2> = nodes.iter().map(|&n| self.to_screen(ds.coord(n).project())).collect();
                        if dashed {
                            shapes.extend(Shape::dashed_line(&pts, Stroke::new(3.0, color), 7.0, 5.0));
                        } else {
                            shapes.push(Shape::line(pts, Stroke::new(5.0, color.gamma_multiply(0.55))));
                        }
                    }
                    Prim::Node(n) => {
                        let at = ds.coord(n);
                        if !view.contains(at) {
                            continue;
                        }
                        budget -= 1;
                        let q = self.to_screen(at.project());
                        let vertex = ds.tags(p).is_empty() && !ds.parent_ways(n).is_empty();
                        let r = if vertex { 3.5 } else { 6.0 };
                        shapes.push(Shape::circle_stroke(q, r, Stroke::new(2.0, color)));
                    }
                    Prim::Relation(_) => {}
                }
            }
        }
        painter.extend(shapes);
    }

    fn marker_at(&self, p: Pos2) -> Option<Result<usize, usize>> {
        let closest = |pts: &mut dyn Iterator<Item = Pos2>, max: f32| pts.enumerate().map(|(i, q)| (i, q.distance(p))).filter(|(_, d)| *d <= max).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i);
        if let Some(i) = closest(&mut self.notes.iter().map(|(_, at, _)| self.to_screen(at.project()) - Vec2::new(0.0, 14.0)), 10.0) {
            return Some(Ok(i));
        }
        closest(&mut self.photos.iter().map(|(at, ..)| self.to_screen(at.project())), 8.0).map(Err)
    }

    fn marker_click(&mut self, p: Pos2) -> bool {
        match self.marker_at(p) {
            Some(Ok(i)) => self.note_clicked = self.notes.get(i).map(|n| n.0),
            Some(Err(i)) => self.photo_clicked = Some(i),
            None => return false,
        }
        true
    }

    fn draw_markers(&self, painter: &egui::Painter) {
        let mut shapes = Vec::new();
        let busy = self.is_drawing() || self.picking_area || self.zooming_area || self.placing_note || self.placing_shape;
        let hovered = painter.ctx().pointer_hover_pos().filter(|p| self.rect.contains(*p) && !busy).and_then(|p| self.marker_at(p));
        let on_map = painter.ctx().pointer_hover_pos().and_then(|p| painter.ctx().layer_id_at(p)).is_some_and(|l| l.order == egui::Order::Background);
        if hovered.is_some() && on_map {
            painter.ctx().set_cursor_icon(CursorIcon::Default);
        }
        if !self.photos.is_empty() {
            let view = self.view_bbox();
            let mut taken = FxHashSet::default();
            for (i, &(at, az, color, cached)) in self.photos.iter().enumerate() {
                let (at, az, cached) = (&at, &az, &cached);
                if !view.contains(*at) {
                    continue;
                }
                let q = self.to_screen(at.project());
                let hot = hovered == Some(Err(i));
                if !hot && !taken.insert(((q.x / 7.0) as i32, (q.y / 7.0) as i32)) {
                    continue;
                }
                if let &Some(a) = az {
                    facing_wedge(&mut shapes, q, a - 26.0, a + 26.0, 13.0, color.gamma_multiply(0.55));
                }
                let r = if hot { 6.5 } else { 4.5 };
                shapes.push(Shape::circle_filled(q, r, color));
                let rim = if hot {
                    Stroke::new(2.0, Color32::WHITE)
                } else if *cached {
                    Stroke::new(1.5, Color32::from_white_alpha(235))
                } else {
                    Stroke::new(1.0, Color32::from_black_alpha(160))
                };
                shapes.push(Shape::circle_stroke(q, r, rim));
                if *cached {
                    shapes.push(Shape::circle_filled(q, 2.6, Color32::WHITE));
                }
            }
        }
        let pins = self.notes.iter().map(|&(id, at, open)| (Some(id), at, if open { Color32::from_rgb(0xe0, 0x45, 0x45) } else { Color32::from_rgb(0x4c, 0xb8, 0x5e) }));
        for (i, (id, at, color)) in pins.chain(self.new_note_at.map(|a| (None, a, Color32::from_rgb(0x47, 0x72, 0xb3)))).enumerate() {
            let q = self.to_screen(at.project());
            let hot = hovered == Some(Ok(i)) || (id.is_some() && self.note_lit == id);
            let (r, lift) = if hot { (9.0, 17.0) } else { (7.0, 14.0) };
            let head = q - Vec2::new(0.0, lift);
            shapes.push(Shape::convex_polygon(vec![q, head + Vec2::new(-r * 0.7, 3.0), head + Vec2::new(r * 0.7, 3.0)], color, Stroke::NONE));
            shapes.push(Shape::circle_filled(head, r, color));
            shapes.push(Shape::circle_stroke(head, r, if hot { Stroke::new(2.0, Color32::WHITE) } else { Stroke::new(1.0, Color32::from_black_alpha(150)) }));
            shapes.push(Shape::circle_filled(head, if hot { 2.8 } else { 2.2 }, Color32::WHITE));
        }
        painter.extend(shapes);
    }

    fn draw_note_cursor(&self, painter: &egui::Painter, at: Pos2) {
        let color = Color32::from_rgb(0x47, 0x72, 0xb3);
        let (r, lift) = (12.0, 22.0);
        let head = at - Vec2::new(0.0, lift);
        painter.add(Shape::convex_polygon(vec![at, head + Vec2::new(-r * 0.7, 4.0), head + Vec2::new(r * 0.7, 4.0)], color, Stroke::NONE));
        painter.circle(head, r, color, Stroke::new(1.5, Color32::WHITE));
        let icon = painter.layout_no_wrap(crate::icons::icon("message-square-plus"), egui::FontId::proportional(13.0), Color32::WHITE);
        painter.galley(head - icon.size() / 2.0, icon, Color32::WHITE);
    }

    fn on_double_click(&mut self, ds: &DataSet, p: Pos2, out: &mut Vec<ActionCall>) {
        if self.drawing.is_some() {
            self.finish_drawing(ds, out);
            return;
        }
        if self.grid_cell_at(p).is_some() {
            return;
        }
        match self.pick(ds, p, &FxHashSet::default()) {
            None => {
                self.drawing = Some(Drawing { extend: None, nodes: vec![DrawNode::New(self.to_world(p))], length: String::new() });
                out.push(ActionCall::new("selection.clear", Value::Null));
            }
            Some(Hit::Node(n)) => {
                let ways = ds.parent_ways(n);
                let extend = match ways.as_slice() {
                    [w] if !ds.way(*w).is_closed() => {
                        let nodes = &ds.way(*w).nodes;
                        if nodes.last() == Some(&n) {
                            Some((*w, false))
                        } else if nodes.first() == Some(&n) {
                            Some((*w, true))
                        } else {
                            None
                        }
                    }
                    _ => None,
                };
                let nodes = if extend.is_some() { vec![] } else { vec![DrawNode::Existing(n)] };
                self.drawing = Some(Drawing { extend, nodes, length: String::new() });
            }
            Some(Hit::Way(w, i, q)) => {
                let ll = LatLon::from_en(q);
                out.push(ActionCall::new(
                    "edit.insert_node",
                    json!({ "way": ds.osm_id(Prim::Way(w)).to_string(), "index": i + 1, "lat": ll.lat(), "lon": ll.lon() }),
                ));
            }
        }
    }

    fn draw_target(&self, ds: &DataSet, cursor: Pos2, shift: bool) -> Option<(EastNorth, Option<Hit>)> {
        let d = self.drawing.as_ref()?;
        let length: Option<f64> = d.length.parse().ok().filter(|m: &f64| *m > 0.0);
        if !shift && length.is_none()
            && let Some(h) = self.hover
        {
            return Some((
                match h {
                    Hit::Node(n) => ds.coord(n).project(),
                    Hit::Way(_, _, q) => q,
                },
                Some(h),
            ));
        }
        let p = self.to_world(cursor);
        let pts = self.drawn_points(ds);
        let Some(&last) = pts.last() else { return Some((p, None)) };
        let (dx, dy) = (p.x - last.x, p.y - last.y);
        let mut angle = dy.atan2(dx);
        let mut dist = dx.hypot(dy);
        if shift {
            let base = match pts.len() {
                n if n >= 2 => (last.y - pts[n - 2].y).atan2(last.x - pts[n - 2].x),
                _ => 0.0,
            };
            let step = 15f64.to_radians();
            let snapped = base + ((angle - base) / step).round() * step;
            dist *= (angle - snapped).cos().max(0.0);
            angle = snapped;
        }
        if let Some(m) = length {
            let (lat, lon) = mapache_core::geo::unproject(last);
            let plane = mapache_core::geodesy::Plane::at(lat, lon);
            let [x, y] = plane.to_plane_en(EastNorth::new(last.x + angle.cos(), last.y + angle.sin()));
            let k = m / x.hypot(y).max(1e-12);
            return Some((plane.to_en([x * k, y * k]), None));
        }
        Some((EastNorth::new(last.x + dist * angle.cos(), last.y + dist * angle.sin()), None))
    }

    fn drop_stale_drawing(&mut self, ds: &DataSet) {
        let Some(d) = &self.drawing else { return };
        let way_ok = d.extend.is_none_or(|(w, _)| ds.is_live(Prim::Way(w)) && ds.way(w).nodes.len() >= 2);
        let nodes_ok = d.nodes.iter().all(|dn| match dn {
            DrawNode::Existing(n) => ds.is_live(Prim::Node(*n)),
            DrawNode::OnWay(w, a, b, _) => ds.is_live(Prim::Way(*w)) && ds.is_live(Prim::Node(*a)) && ds.is_live(Prim::Node(*b)),
            DrawNode::New(_) => true,
        });
        if !(way_ok && nodes_ok) {
            self.drawing = None;
        }
    }

    fn drawn_points(&self, ds: &DataSet) -> Vec<EastNorth> {
        let Some(d) = &self.drawing else { return Vec::new() };
        let mut pts = Vec::new();
        if let Some((w, at_start)) = d.extend {
            let nodes = &ds.way(w).nodes;
            let ns = if at_start { [nodes.get(1), nodes.first()] } else { [nodes.len().checked_sub(2).and_then(|i| nodes.get(i)), nodes.last()] };
            pts.extend(ns.into_iter().flatten().map(|&n| ds.coord(n).project()));
        }
        for dn in &d.nodes {
            pts.push(match dn {
                DrawNode::Existing(n) => ds.coord(*n).project(),
                DrawNode::New(p) | DrawNode::OnWay(_, _, _, p) => *p,
            });
        }
        pts
    }

    fn on_draw_click_at(&mut self, ds: &DataSet, p: Pos2, forced: Option<EastNorth>, out: &mut Vec<ActionCall>) {
        let hit = if forced.is_some() { None } else { self.pick(ds, p, &FxHashSet::default()) };
        let first_new_screen = match self.drawing.as_ref().and_then(|d| d.nodes.first()) {
            Some(DrawNode::New(f)) => Some(self.to_screen(*f)),
            _ => None,
        };
        let last_new_screen = match self.drawing.as_ref().and_then(|d| d.nodes.last()) {
            Some(DrawNode::New(q) | DrawNode::OnWay(_, _, _, q)) => Some(self.to_screen(*q)),
            _ => None,
        };
        let world = forced.unwrap_or_else(|| self.to_world(p));
        let Some(d) = &mut self.drawing else { return };
        d.length.clear();
        if forced.is_none() && last_new_screen.is_some_and(|q| q.distance(p) < PICK_PX) {
            self.finish_drawing(ds, out);
            self.draw_finished_at = Some(p);
            return;
        }
        let first_existing = match (d.extend, d.nodes.first()) {
            (Some((w, at_start)), _) => {
                let nodes = &ds.way(w).nodes;
                Some(if at_start { *nodes.last().unwrap() } else { nodes[0] })
            }
            (None, Some(DrawNode::Existing(n))) => Some(*n),
            _ => None,
        };
        let last_existing = match d.nodes.last() {
            Some(DrawNode::Existing(n)) => Some(*n),
            None => d.extend.map(|(w, at_start)| {
                let nodes = &ds.way(w).nodes;
                if at_start { nodes[0] } else { *nodes.last().unwrap() }
            }),
            _ => None,
        };
        match hit {
            Some(Hit::Node(n)) if Some(n) == last_existing && !d.nodes.is_empty() => {
                self.finish_drawing(ds, out);
                self.draw_finished_at = Some(p);
            }
            Some(Hit::Node(n)) if Some(n) == first_existing && d.nodes.len() >= 2 => {
                d.nodes.push(DrawNode::Existing(n));
                self.finish_drawing(ds, out);
                self.draw_finished_at = Some(p);
            }
            Some(Hit::Node(n)) => d.nodes.push(DrawNode::Existing(n)),
            Some(Hit::Way(w, i, q)) => {
                let nodes = &ds.way(w).nodes;
                d.nodes.push(DrawNode::OnWay(w, nodes[i], nodes[i + 1], q));
            }
            None => {
                if d.nodes.len() >= 3 && first_new_screen.is_some_and(|f| f.distance(p) < PICK_PX) {
                    self.finish_drawing_closed(ds, out);
                    self.draw_finished_at = Some(p);
                    return;
                }
                d.nodes.push(DrawNode::New(world));
            }
        }
    }

    fn follow_line(&mut self, ds: &DataSet) -> bool {
        let Some(d) = &mut self.drawing else { return false };
        let mut tail: Vec<NodeIdx> = match d.extend {
            Some((w, at_start)) => {
                let n = &ds.way(w).nodes;
                if at_start { vec![n[1], n[0]] } else { vec![n[n.len() - 2], n[n.len() - 1]] }
            }
            None => Vec::new(),
        };
        for dn in &d.nodes {
            match dn {
                DrawNode::Existing(n) => tail.push(*n),
                _ => tail.clear(),
            }
        }
        let [.., a, b] = tail[..] else { return false };
        let next = follow_next(ds, a, b);
        match next {
            Some(n) => {
                d.nodes.push(DrawNode::Existing(n));
                true
            }
            None => false,
        }
    }

    fn finish_drawing_closed(&mut self, ds: &DataSet, out: &mut Vec<ActionCall>) {
        self.finish(ds, out, true);
    }

    fn finish_drawing(&mut self, ds: &DataSet, out: &mut Vec<ActionCall>) {
        self.finish(ds, out, false);
    }

    fn finish(&mut self, ds: &DataSet, out: &mut Vec<ActionCall>, closed: bool) {
        let Some(d) = self.drawing.take() else { return };
        let id = |n: NodeIdx| ds.osm_id(Prim::Node(n)).to_string();
        let specs: Vec<Value> = d
            .nodes
            .iter()
            .map(|dn| match dn {
                DrawNode::Existing(n) => json!(id(*n)),
                DrawNode::New(p) => {
                    let ll = LatLon::from_en(*p);
                    json!([ll.lat(), ll.lon()])
                }
                DrawNode::OnWay(w, a, b, p) => {
                    let ll = LatLon::from_en(*p);
                    json!({ "way": ds.osm_id(Prim::Way(*w)).to_string(), "between": [id(*a), id(*b)], "lat": ll.lat(), "lon": ll.lon() })
                }
            })
            .collect();
        match d.extend {
            Some((w, at_start)) if !specs.is_empty() => out.push(ActionCall::new(
                "edit.extend_way",
                json!({ "way": ds.osm_id(Prim::Way(w)).to_string(), "nodes": specs, "at_start": at_start }),
            )),
            None if specs.len() >= 2 => out.push(ActionCall::new("draw.way", json!({ "nodes": specs, "closed": closed }))),
            None if specs.len() == 1 && matches!(d.nodes[0], DrawNode::New(_)) => {
                let Value::Array(ll) = &specs[0] else { return };
                out.push(ActionCall::new("draw.node", json!({ "lat": ll[0], "lon": ll[1] })));
            }
            _ => {}
        }
    }

    fn rect_snap(&self, ds: &DataSet) -> Option<RectSnap> {
        let building = |w: WayIdx| ds.tag(Prim::Way(w), "building").is_some_and(|v| v != "no") || ds.tag(Prim::Way(w), "building:part").is_some();
        match self.hover? {
            Hit::Node(n) => ds.parent_ways(n).into_iter().any(building).then_some(RectSnap::Node(n)),
            Hit::Way(w, i, p) => building(w).then_some(RectSnap::Wall(w, i, p)),
        }
    }

    fn rect_extends(&self, ds: &DataSet, selection: &[Prim], alt: bool) -> Option<WayIdx> {
        if !alt || self.rect_nodes.len() < 2 {
            return None;
        }
        let building = |w: WayIdx| {
            let p = Prim::Way(w);
            ds.is_live(p) && ds.way(w).is_ring() && (ds.tag(p, "building").is_some_and(|v| v != "no") || ds.tag(p, "building:part").is_some())
        };
        let on = |s: &Option<RectSnap>| -> Vec<WayIdx> {
            match s {
                Some(RectSnap::Node(n)) => ds.parent_ways(*n).into_iter().filter(|&w| building(w)).collect(),
                Some(RectSnap::Wall(w, ..)) if building(*w) => vec![*w],
                _ => Vec::new(),
            }
        };
        let (a, b) = (on(&self.rect_nodes[0]), on(&self.rect_nodes[1]));
        let both: Vec<WayIdx> = a.into_iter().filter(|w| b.contains(w)).collect();
        match (selection, &both[..]) {
            ([Prim::Way(w)], _) if both.contains(w) => Some(*w),
            (_, [w]) => Some(*w),
            _ => None,
        }
    }

    pub fn cancel_drawing(&mut self) -> bool {
        self.rect_nodes.clear();
        let building = self.rect_mode.take().is_some();
        self.drawing.take().is_some() || building
    }

    pub fn layers_changed(&mut self) {
        self.cancel_drawing();
        self.hover = None;
    }

    fn way_points(&self, ds: &DataSet, w: WayIdx) -> Vec<Pos2> {
        ds.way(w).nodes.iter().filter(|&&n| ds.node(n).meta.is_live()).map(|&n| self.screen(ds, n)).collect()
    }

    fn outline(&self, shapes: &mut Vec<Shape>, ds: &DataSet, p: Prim, color: Color32, width: f32) {
        match p {
            Prim::Node(n) => {
                let c = self.screen(ds, n);
                shapes.push(Shape::rect_stroke(Rect::from_center_size(c, Vec2::splat(9.0)), 1.0, Stroke::new(2.0, color), egui::StrokeKind::Middle));
            }
            Prim::Way(w) => {
                let pts = self.way_points(ds, w);
                shapes.push(Shape::line(pts.clone(), Stroke::new(width, color)));
                if self.shows_vertices() {
                    let vertex = c32(self.look.style.palette.vertex);
                    for &q in &pts {
                        let r = Rect::from_center_size(q, Vec2::splat(5.0));
                        shapes.push(Shape::rect_filled(r, 0.0, vertex));
                        shapes.push(Shape::rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_black_alpha(200)), egui::StrokeKind::Outside));
                    }
                }
            }
            Prim::Relation(r) => {
                let view = self.view_bbox();
                let (color, width) = (color.gamma_multiply(0.8), width - 0.5);
                for m in ds.members_deep(r).into_iter().filter(|&m| ds.is_live(m)) {
                    match m {
                        Prim::Relation(_) => {}
                        Prim::Way(w) if !ds.way_bbox(w).is_some_and(|b| b.intersects(&view)) => {}
                        Prim::Way(w) if !self.shows_vertices() => shapes.push(Shape::line(thinned(self.way_points(ds, w)), Stroke::new(width, color))),
                        _ => self.outline(shapes, ds, m, color, width),
                    }
                }
            }
        }
    }

    fn scale_bar(&self, painter: &egui::Painter) -> Option<ScaleBar> {
        let lat = LatLon::from_en(self.center).lat().to_radians();
        let ground = self.scale * lat.cos();
        if !(ground.is_finite() && ground > 0.0) {
            return None;
        }
        let want = ground * 100.0;
        let exp = 10f64.powf(want.log10().floor());
        let nice = [1.0, 2.0, 5.0, 10.0].into_iter().map(|m| m * exp).rfind(|&m| m <= want * 1.4).unwrap_or(exp);
        let text = if nice >= 1000.0 {
            format!("{} km", nice / 1000.0)
        } else if nice >= 1.0 {
            format!("{nice} m")
        } else {
            format!("{} cm", (nice * 100.0).round())
        };
        let label = painter.layout_no_wrap(text, egui::FontId::proportional(crate::theme::size::SMALL), Color32::from_gray(235));
        let px = (nice / ground) as f32;
        let left = self.rect.left() + crate::theme::MARGIN + 8.0;
        let base = self.rect.bottom() - 8.0;
        let top = base - 6.0 - label.size().y;
        let rect = Rect::from_min_max(egui::pos2(left, top), egui::pos2(left + px.max(label.size().x), base)).expand2(Vec2::new(8.0, 5.0));
        Some(ScaleBar { rect, px, label, left, base })
    }

    fn draw_scale_bar(&self, painter: &egui::Painter, s: ScaleBar) {
        let ink = Color32::from_gray(235);
        painter.rect_filled(s.rect, 6.0, Color32::from_black_alpha(200));
        let right = s.left + s.px;
        let bar = [egui::pos2(s.left, s.base - 5.0), egui::pos2(s.left, s.base), egui::pos2(right, s.base), egui::pos2(right, s.base - 5.0)];
        painter.add(Shape::line(bar.to_vec(), Stroke::new(1.5, ink)));
        painter.galley(egui::pos2(s.left, s.base - 6.0 - s.label.size().y), s.label, ink);
    }

    fn corner(&self, painter: &egui::Painter, credits: &str, expanded: bool, left: f32) -> Corner {
        if credits.is_empty() {
            return Corner { rect: Rect::NOTHING, credits: None, info: None };
        }
        let edge = self.rect.right() - 10.0;
        let bottom = self.rect.bottom() - 8.0;
        let g = Self::info_icon(painter);
        let icon = Rect::from_min_max(egui::pos2(edge - g.size().x, bottom - g.size().y), egui::pos2(edge, bottom));
        let credits = expanded.then(|| {
            let g = painter.layout(credits.to_string(), egui::FontId::proportional(10.5), Color32::from_white_alpha(210), (icon.left() - 6.0 - 8.0 - left).max(120.0));
            (egui::pos2(icon.left() - 6.0 - g.size().x, (icon.center().y - g.size().y / 2.0).min(icon.bottom() - g.size().y)), g)
        });
        let mut rect = icon;
        if let Some((at, g)) = &credits {
            rect = rect.union(Rect::from_min_size(*at, g.size()));
        }
        Corner { rect: rect.expand2(Vec2::new(8.0, 5.0)), credits, info: Some((icon, g)) }
    }

    fn info_icon(painter: &egui::Painter) -> std::sync::Arc<egui::Galley> {
        painter.layout_no_wrap(crate::icons::icon("info"), egui::FontId::proportional(crate::theme::size::ICON), Color32::from_gray(235))
    }

    fn draw_corner(&self, painter: &egui::Painter, c: Corner, lit: bool) {
        if !c.rect.is_positive() {
            return;
        }
        painter.rect_filled(c.rect, 6.0, Color32::from_black_alpha(if c.credits.is_some() { 200 } else { 140 }));
        if let Some((at, g)) = c.credits {
            painter.galley(at, g, Color32::from_white_alpha(210));
        }
        if let Some((r, g)) = c.info {
            painter.galley(r.min, g, if lit { Color32::WHITE } else { Color32::from_white_alpha(170) });
        }
    }

    fn filter_fade(&self, ds: &DataSet, p: Prim) -> Option<f32> {
        let f = &self.look.filters;
        match f.is_active().then(|| f.visibility(ds, p)) {
            Some(mapache_core::filter::Visibility::Hidden) => None,
            Some(mapache_core::filter::Visibility::Dimmed) => Some(0.3),
            _ => Some(1.0),
        }
    }

    fn pick_data(&self, ds: &DataSet, p: Pos2, skip: &FxHashSet<NodeIdx>) -> Option<Hit> {
        if self.grid_cell_at(p).is_some() {
            return None;
        }
        self.pick(ds, p, skip)
    }

    fn grid_cell_at(&self, p: Pos2) -> Option<mapache_mod_analysis::grid::Cell> {
        let g = self.grid.as_ref()?;
        g.at(mapache_core::LatLon::from_en(self.to_world(p))).cloned()
    }

    fn draw_grid(&self, painter: &egui::Painter, ctx: &egui::Context) {
        let Some(g) = &self.grid else { return };
        let view = self.view_bbox();
        let rect_of = |b: &mapache_core::BBox| self.bbox_rect(b);
        let mut shapes = Vec::new();
        for c in g.cells.iter().filter(|c| c.bbox.intersects(&view)) {
            let [r, gg, b] = crate::analysis_ui::STEPS[c.step.min(4) as usize];
            shapes.push(Shape::rect_filled(rect_of(&c.bbox), 0.0, Color32::from_rgba_unmultiplied(r, gg, b, (self.grid_opacity * 255.0) as u8)));
        }
        painter.extend(shapes);
        let Some(pos) = ctx.pointer_hover_pos().filter(|p| painter.clip_rect().contains(*p)) else { return };
        let Some(c) = self.grid_cell_at(pos) else { return };
        let top = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("analysis_grid_value"))).with_clip_rect(painter.clip_rect());
        let rect = rect_of(&c.bbox);
        top.rect_stroke(rect, 0.0, Stroke::new(3.5, Color32::from_white_alpha(200)), egui::StrokeKind::Inside);
        top.rect_stroke(rect, 0.0, Stroke::new(1.5, Color32::from_black_alpha(230)), egui::StrokeKind::Inside);
        let text = crate::analysis_ui::cell_tag(&c, &g.measure);
        let tag = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("analysis_grid_tag")));
        let map = painter.clip_rect();
        tag.extend(map_tag(&tag, text, None, |size| {
            let mut at = pos + egui::vec2(14.0, 14.0);
            if at.x + size.x > map.right() {
                at.x = (pos.x - 14.0 - size.x).max(map.left());
            }
            if at.y + size.y > map.bottom() {
                at.y = (pos.y - 14.0 - size.y).max(map.top());
            }
            at
        }));
    }

    fn draw_gaps(&self, painter: &egui::Painter) {
        let Some((places, at)) = &self.gaps else { return };
        let view = self.view_bbox();
        let colour = Color32::from_rgb(0xe8, 0x8a, 0x1a);
        let mut shapes = Vec::new();
        for (i, b) in places.iter().enumerate().filter(|(_, b)| b.intersects(&view)) {
            let rect = self.bbox_rect(b);
            let width = if i == *at { 3.0 } else { 1.5 };
            if rect.width().max(rect.height()) < 16.0 {
                shapes.push(Shape::circle_stroke(rect.center(), 10.0, Stroke::new(width, colour)));
            } else {
                shapes.push(Shape::rect_stroke(rect.expand(4.0), 4.0, Stroke::new(width, colour), egui::StrokeKind::Outside));
            }
        }
        painter.extend(shapes);
    }

    fn draw_ratings(&mut self, painter: &egui::Painter, ds: &DataSet) {
        if self.scale > 3.0 {
            return;
        }
        let Some((pk, pr)) = self.rating.clone() else { return };
        let packs = mapache_mod_ontology::enabled();
        let Some(c) = packs.iter().find(|c| c.id() == pk) else { return };
        let Some(a) = c.assessment.as_ref() else { return };
        let Some(profile) = a.profiles.iter().position(|p| p.id == pr) else { return };
        let key = (ds.generation(), std::sync::Arc::as_ptr(&packs) as usize, pk, pr);
        if self.rating_cache.as_ref().is_none_or(|(k, _)| *k != key) {
            self.rating_cache = Some((key, Default::default()));
        }
        let view = self.view_bbox();
        let ways = self.ways_to_draw(ds, &ds.ways_in(&view), 6000, |w| ds.is_live(Prim::Way(w)) && !ds.tags(Prim::Way(w)).is_empty());
        let nodes = self.nodes_to_draw(ds, ds.points_in(&view), 4000, |n| !ds.tags(Prim::Node(n)).is_empty());
        let mut shapes = Vec::new();
        let mut rate = |p: Prim| -> Option<(u8, bool)> {
            let cache = &mut self.rating_cache.as_mut().expect("set above").1;
            *cache.entry(p).or_insert_with(|| mapache_mod_ontology::assess::level(c, ds, p, profile))
        };
        let colour = |l: u8| a.level(l).map(|x| crate::ontology_ui::colour(&x.colour)).unwrap_or(Color32::GRAY);
        let mut lines = Vec::new();
        for w in ways {
            let p = Prim::Way(w);
            if let Some((l, impassable)) = rate(p).filter(|(l, _)| *l > 0) {
                lines.push((w, l, impassable));
            }
        }
        let mut dots = Vec::new();
        for n in nodes {
            if let Some((l, impassable)) = rate(Prim::Node(n)).filter(|(l, _)| *l > 0) {
                dots.push((n, l, impassable));
            }
        }
        for (w, l, impassable) in lines {
            let Some(fade) = self.filter_fade(ds, Prim::Way(w)) else { continue };
            let pts = self.way_points(ds, w);
            shapes.push(Shape::line(pts.clone(), Stroke::new(9.0, Color32::from_black_alpha(150).gamma_multiply(fade))));
            shapes.push(Shape::line(pts.clone(), Stroke::new(7.0, colour(l).gamma_multiply(fade))));
            if impassable {
                shapes.extend(Shape::dashed_line(&pts, Stroke::new(2.0, Color32::BLACK.gamma_multiply(fade)), 6.0, 5.0));
            }
        }
        for (n, l, impassable) in dots {
            let Some(fade) = self.filter_fade(ds, Prim::Node(n)) else { continue };
            let at = self.screen(ds, n);
            let ring = if impassable { Color32::BLACK } else { Color32::from_black_alpha(150) };
            shapes.push(Shape::circle_filled(at, 7.0, colour(l).gamma_multiply(fade)));
            shapes.push(Shape::circle_stroke(at, 7.0, Stroke::new(if impassable { 2.5 } else { 1.5 }, ring.gamma_multiply(fade))));
        }
        painter.extend(shapes);
    }

    fn draw_sidewalk_tags(&self, painter: &egui::Painter, ds: &DataSet) {
        use mapache_mod_sidewalks::tags::{self, Presence};
        if self.scale > 3.0 {
            return;
        }
        let mut shapes = Vec::new();
        if self.color_sidewalks {
            let footways = self.ways_to_draw(ds, &ds.ways_in(&self.view_bbox()), 6000, |w| ds.is_live(Prim::Way(w)) && matches!(ds.tag(Prim::Way(w), "footway"), Some("sidewalk" | "crossing")));
            for w in footways {
                let p = Prim::Way(w);
                let Some(fade) = self.filter_fade(ds, p) else { continue };
                let pts = self.way_points(ds, w);
                let c = match ds.tag(p, "surface") {
                    Some(s) => mapache_mod_sidewalks::surface_color(Some(s)),
                    None => [0xd0, 0x40, 0xc8],
                };
                let width = self.look.new_halo(ds, w).map_or(4.0, |h| h + 4.0);
                shapes.push(Shape::line(pts.clone(), Stroke::new(width + 2.0, Color32::from_black_alpha(140).gamma_multiply(fade))));
                shapes.push(Shape::line(pts, Stroke::new(width, crate::theme::rgb(c).gamma_multiply(fade))));
            }
        }
        let streets = self.ways_to_draw(ds, &ds.ways_in(&self.view_bbox()), 4000, |w| mapache_mod_sidewalks::is_street(ds, w) && ds.tag_pairs(Prim::Way(w)).any(|(k, _)| k.starts_with("sidewalk")));
        for w in streets {
            let p = Prim::Way(w);
            let Some(fade) = self.filter_fade(ds, p) else { continue };
            let sides = tags::read(ds, w);
            let pts = self.way_points(ds, w);
            if pts.len() < 2 {
                continue;
            }
            let lane_edges = if self.show_lanes && self.scale <= self.lanes_scale {
                self.lanes_of(ds, w).map(|(l, dm, _, _)| {
                    let (_, edges) = crate::lanes_ui::laid(&l, dm);
                    let shift = crate::lanes_ui::centre_shift(&l, dm);
                    let lat = ds.way(w).nodes.first().map_or(0.0, |&n| ds.coord(n).lat());
                    let k = 1.0 / (self.scale * mapache_core::geo::ground_scale(lat));
                    let left_m = (-(edges.first().copied().unwrap_or(0.0) + shift) as f64).max(0.0) + 1.0;
                    let right_m = ((edges.last().copied().unwrap_or(0.0) + shift) as f64).max(0.0) + 1.0;
                    [(left_m * k) as f32, (right_m * k) as f32]
                })
            } else {
                None
            };
            for (i, s) in sides.iter().enumerate() {
                if s.presence != Presence::Yes {
                    continue;
                }
                let sign = if i == 0 { 1.0 } else { -1.0 };
                let off = lane_edges.map_or(7.0, |e| e[i].max(7.0)) * sign;
                let line: Vec<Pos2> = (0..pts.len())
                    .map(|k| {
                        let a = pts[k.saturating_sub(1)];
                        let b = pts[(k + 1).min(pts.len() - 1)];
                        let d = (b - a).normalized();
                        let n = Vec2::new(d.y, -d.x);
                        pts[k] + if n.x.is_finite() { n * off } else { Vec2::ZERO }
                    })
                    .collect();
                let c = mapache_mod_sidewalks::surface_color(s.surface.as_deref());
                shapes.push(Shape::line(line.clone(), Stroke::new(3.5, Color32::from_black_alpha(120).gamma_multiply(fade))));
                shapes.push(Shape::line(line, Stroke::new(2.0, crate::theme::rgb(c).gamma_multiply(fade))));
            }
        }
        painter.extend(shapes);
    }

    pub fn lanes_read_again(&mut self) {
        self.lanes_cache = None;
    }

    fn draw_lanes_gpu(&mut self, painter: &egui::Painter, uid: u64, ds: &DataSet, selection: &[Prim], format: egui_wgpu::wgpu::TextureFormat) {
        if self.scale > self.lanes_scale {
            return;
        }
        let picked = match selection {
            [Prim::Way(w)] => crate::lanes_ui::picked(painter.ctx(), &ds.osm_id(Prim::Way(*w)).to_string()).map(|(d, i)| (*w, d, i)),
            _ => None,
        };
        let filters = match &self.lanes_filters {
            Some((f, n)) if std::sync::Arc::ptr_eq(f, &self.look.filters) => *n,
            last => {
                let n = last.as_ref().map_or(0, |(_, n)| n + 1);
                self.lanes_filters = Some((self.look.filters.clone(), n));
                n
            }
        };
        let key = crate::cache::hash_of(&(ds.generation(), uid, &picked, self.show_zebras, self.lanes_look, filters));
        let (a, b) = (self.to_world(self.rect.left_top()), self.to_world(self.rect.right_bottom()));
        let view = [a.x.min(b.x), a.y.min(b.y), a.x.max(b.x), a.y.max(b.y)];
        let far = self.lanes_cache.as_ref().is_none_or(|c| (c.origin.x - self.center.x).abs().max((c.origin.y - self.center.y).abs()) > 50_000.0);
        if far {
            self.lanes_queue.lock().unwrap().push(mapache_render::LanesChange::Clear);
            self.lanes_cache = Some(LanesCache { key, origin: EastNorth::new(self.center.x.round(), self.center.y.round()), tiles: Default::default(), owners: Default::default(), generation: ds.generation(), memo_key: 0, lanes: Default::default(), memo: Default::default() });
        }
        let cell = |x: f64| (x / LANE_TILE_M).floor() as i64;
        let (tx0, ty0, tx1, ty1) = (cell(view[0]), cell(view[1]), cell(view[2]), cell(view[3]));
        let mid = ((tx0 + tx1) as f64 / 2.0, (ty0 + ty1) as f64 / 2.0);
        let dist = |t: &(i64, i64)| (t.0 as f64 - mid.0).powi(2) + (t.1 as f64 - mid.1).powi(2);
        let ring = |r: i64| -> Vec<(i64, i64)> {
            let mut v: Vec<(i64, i64)> = (tx0 - r..=tx1 + r).flat_map(|x| (ty0 - r..=ty1 + r).map(move |y| (x, y))).collect();
            v.sort_by(|a, b| dist(a).total_cmp(&dist(b)));
            v
        };
        let in_view = ring(0);
        let mut cache = self.lanes_cache.take().unwrap();
        cache.key = key;
        if cache.generation != ds.generation() {
            cache.owners.clear();
            cache.generation = ds.generation();
        }
        let memo_key = crate::cache::hash_of(&(ds.generation(), uid, filters));
        if cache.memo_key != memo_key {
            cache.memo_key = memo_key;
            cache.lanes.clear();
            *cache.memo.borrow_mut() = Default::default();
        }
        let bbox_of = |r: [f64; 4]| BBox::around([LatLon::from_en(EastNorth::new(r[0], r[1])), LatLon::from_en(EastNorth::new(r[2], r[3]))]);
        let mut needed: Vec<(i64, i64)> = in_view.clone();
        for w in ds.ways_in(&bbox_of(view)) {
            if !mapache_mod_lanes::is_drawn(ds, w) {
                continue;
            }
            let t = *cache.owners.entry(w).or_insert_with(|| owner_tile(way_box(ds, w)));
            if !needed.contains(&t) {
                needed.push(t);
            }
        }
        let stale = |c: &LanesCache, t: &(i64, i64)| c.tiles.get(t).is_none_or(|x| x.key != key);
        let todo: Vec<(i64, i64)> = needed.iter().chain(ring(1).iter().filter(|t| !needed.contains(t))).filter(|t| stale(&cache, t)).copied().collect();
        let t0 = std::time::Instant::now();
        let mut built_n = 0;
        let mut left = 0;
        for t in &todo {
            if built_n > 0 && t0.elapsed().as_secs_f64() * 1000.0 > LANE_BUDGET_MS {
                left += usize::from(needed.contains(t));
                continue;
            }
            let area = [t.0 as f64 * LANE_TILE_M, t.1 as f64 * LANE_TILE_M, (t.0 + 1) as f64 * LANE_TILE_M, (t.1 + 1) as f64 * LANE_TILE_M];
            let mut reach = area;
            let mut own = rustc_hash::FxHashSet::default();
            for w in ds.ways_in(&bbox_of(area)) {
                if !mapache_mod_lanes::is_drawn(ds, w) {
                    continue;
                }
                let r = way_box(ds, w);
                if owner_tile(r) == *t {
                    own.insert(w);
                    reach = [reach[0].min(r[0]), reach[1].min(r[1]), reach[2].max(r[2]), reach[3].max(r[3])];
                }
            }
            let m = 150.0;
            let mut ways = ds.ways_in(&bbox_of([reach[0] - m, reach[1] - m, reach[2] + m, reach[3] + m]));
            ways.retain(|&w| mapache_mod_lanes::is_drawn(ds, w));
            ways.truncate(8000);
            let roads = ways.into_iter().map(|w| crate::lanes_mesh::RoadIn { way: w, lanes: cache.lanes.entry(w).or_insert_with(|| self.lanes_of(ds, w).map(|(l, dm, _, fade)| (l, dm, fade))).clone() }).collect();
            let built = crate::lanes_mesh::build(&crate::lanes_mesh::Input { ds, origin: cache.origin, roads, picked: picked.clone(), zebras: self.show_zebras, look: self.lanes_look, own: Some((own, area)), memo: &cache.memo });
            self.lanes_queue.lock().unwrap().push(mapache_render::LanesChange::Put(tile_id(*t), std::sync::Arc::new(built.mesh)));
            cache.tiles.insert(*t, LaneTile { key, icons: built.icons });
            built_n += 1;
        }
        if left > 0 {
            painter.ctx().request_repaint();
        }
        self.lanes_left = left;
        if cache.tiles.len() > LANE_TILES_KEPT + needed.len() {
            let mut all: Vec<(i64, i64)> = cache.tiles.keys().copied().filter(|t| !needed.contains(t)).collect();
            all.sort_by(|a, b| dist(b).total_cmp(&dist(a)));
            let extra = cache.tiles.len() - LANE_TILES_KEPT - needed.len();
            for t in all.into_iter().take(extra) {
                cache.tiles.remove(&t);
                self.lanes_queue.lock().unwrap().push(mapache_render::LanesChange::Drop(tile_id(t)));
            }
        }
        if built_n > 0 && std::env::var_os("MAPACHE_TIMING").is_some() {
            eprintln!("  lanes tiles {built_n} in {:?} ({left} in view left)", t0.elapsed());
        }
        self.lanes_cache = Some(cache);
        let Some(cache) = &self.lanes_cache else { return };
        let ppp = painter.ctx().pixels_per_point();
        let view = mapache_render::LanesView {
            center: [(self.center.x - cache.origin.x) as f32, (self.center.y - cache.origin.y) as f32],
            mpp: (self.scale / ppp as f64) as f32,
            ppp,
            viewport: [self.rect.width() * ppp, self.rect.height() * ppp],
            alpha: self.lanes_opacity,
            _pad: 0.0,
        };
        painter.add(egui_wgpu::Callback::new_paint_callback(self.rect, mapache_render::LanesPaint { view, queue: self.lanes_queue.clone(), format }));
        for i in cache.tiles.values().flat_map(|t| &t.icons) {
            let size = (i.size / self.scale) as f32;
            if size < 7.0 {
                continue;
            }
            let at = self.to_screen(EastNorth::new(cache.origin.x + i.at[0], cache.origin.y + i.at[1]));
            if !self.rect.expand(40.0).contains(at) {
                continue;
            }
            let up = Vec2::new(i.up[0] as f32, -i.up[1] as f32);
            painter.add(crate::lanes_ui::turned(painter, crate::icons::icon(i.what), at, up, size.min(i.max_pt), i.color.gamma_multiply(self.lanes_opacity)));
        }
    }

    fn lanes_drawn(&self, editor: &Editor) -> bool {
        self.show_lanes && editor.modules().any(|(m, on)| on && m.id == "lanes")
    }

    fn lanes_of(&self, ds: &DataSet, w: WayIdx) -> Option<(mapache_mod_lanes::tags::Lanes, f32, f32, f32)> {
        let p = Prim::Way(w);
        if !mapache_mod_lanes::is_drawn(ds, w)
            || !ds.tag_pairs(p).any(|(k, _)| k.contains("lanes") || k.starts_with("cycleway") || k.starts_with("parking:") || k.starts_with("shoulder"))
        {
            return None;
        }
        let fade = self.filter_fade(ds, p)?;
        let l = mapache_mod_lanes::tags::read(ds, w);
        let has_side_feat = l.cycle.iter().any(|c| matches!(c.as_deref(), Some("lane" | "track" | "shared_lane" | "share_busway")))
            || l.parking.iter().any(|p| p.parks() || p.restriction.is_some())
            || l.shoulder.iter().any(|&s| s);
        if !l.tagged && (l.cycle_path || !has_side_feat) {
            return None;
        }
        let default_m = mapache_mod_lanes::lane_width_for(ds, w, &l);
        Some((l, default_m, default_m / self.scale as f32, fade))
    }

    fn draw_lod_hint(&self, painter: &egui::Painter, uid: u64) {
        use mapache_render::style::layer;
        let out = self.detail.get(&uid).map_or(0, |d| d.hidden);
        let hidden: Vec<&str> = [
            (layer::BUILDING, "buildings"),
            (layer::PATH, "footpaths and cycleways"),
            (layer::STREAM, "streams"),
            (layer::MINOR, "minor streets"),
            (layer::LANDUSE, "land use"),
            (layer::RAIL, "railways"),
            (layer::SECONDARY, "secondary roads"),
        ]
        .into_iter()
        .filter(|(l, _)| out & (1 << l) != 0)
        .map(|(_, what)| crate::i18n::tr(what))
        .collect();
        if hidden.is_empty() {
            return;
        }
        let text = crate::i18n::trf("Zoom in to see {what}", &[("what", &hidden.join(", "))]);
        painter.extend(map_tag(painter, text, Some(self.rect.width() * 0.6), |size| egui::pos2(self.rect.left() + crate::theme::MARGIN + 6.0, self.bottom_bars - size.y)));
    }

    fn draw_turn_signs(&self, painter: &egui::Painter, ds: &DataSet) {
        if self.scale > 1.5 {
            return;
        }
        let font = egui::FontId::proportional(11.0);
        let mut drawn = 0;
        for n in ds.nodes_in(&self.view_bbox()) {
            if drawn > 600 {
                break;
            }
            let q = self.shown_at(ds, n);
            let mut per_road: Vec<(mapache_core::WayIdx, usize)> = Vec::new();
            for &r in ds.relations_of(Prim::Node(n)) {
                let rp = Prim::Relation(r);
                if !ds.is_live(rp) || !mapache_core::restriction::is_restriction(ds, r) {
                    continue;
                }
                let Some(fade) = self.filter_fade(ds, rp) else { continue };
                let rel = ds.relation(r);
                if !rel.members.iter().any(|m| m.prim == Prim::Node(n) && ds.str(m.role) == "via") {
                    continue;
                }
                let Some(from) = rel.members.iter().find_map(|m| match m.prim {
                    Prim::Way(w) if ds.str(m.role) == "from" && ds.is_live(m.prim) => Some(w),
                    _ => None,
                }) else {
                    continue;
                };
                let ns = &ds.way(from).nodes;
                let Some(i) = ns.iter().position(|&x| x == n) else { continue };
                let next = if i + 1 < ns.len() { ns[i + 1] } else if i > 0 { ns[i - 1] } else { continue };
                let d = (self.screen(ds, next) - q).normalized();
                if !d.x.is_finite() {
                    continue;
                }
                let k = match per_road.iter_mut().find(|x| x.0 == from) {
                    Some(x) => {
                        x.1 += 1;
                        x.1
                    }
                    None => {
                        per_road.push((from, 0));
                        0
                    }
                };
                let side = Vec2::new(d.y, -d.x);
                let at = q + d * (22.0 + 20.0 * k as f32) + side * 14.0;
                let value = ds.tag(rp, "restriction").or_else(|| ds.tag_pairs(rp).find(|(k, _)| k.starts_with("restriction:")).map(|(_, v)| v)).unwrap_or("");
                let partial = ds.tag(rp, "restriction").is_none() || ds.tag(rp, "except").is_some();
                let glyph = crate::junction_ui::turn_icon(value);
                let only = value.starts_with("only_");
                let (fill, ring, ink) = if only {
                    (Color32::from_rgb(0x2f, 0x6f, 0xc0), Color32::WHITE, Color32::WHITE)
                } else {
                    (Color32::WHITE, if partial { Color32::from_rgb(0xe8, 0xa0, 0x30) } else { Color32::from_rgb(0xd0, 0x30, 0x30) }, Color32::from_rgb(0x20, 0x20, 0x20))
                };
                painter.circle(at, 8.5, fill.gamma_multiply(fade), egui::Stroke::new(2.0, ring.gamma_multiply(fade)));
                painter.text(at, egui::Align2::CENTER_CENTER, crate::icons::icon(glyph), font.clone(), ink.gamma_multiply(fade));
                drawn += 1;
            }
        }
    }

    fn poi_shapes(&self, painter: &egui::Painter, editor: &Editor, l: &mapache_editor::Layer, avoid: &[Rect]) -> (Vec<Shape>, Vec<Rect>) {
        let avoid: Vec<Rect> = avoid.iter().map(|r| r.expand(9.0)).collect();
        let mut rects = Vec::new();
        let focus = &editor.view.filters.only;
        let far = mapache_render::mapcss::zoom_of(self.scale) < POI_ZOOM;
        let ds = &l.ds;
        if !self.poi.on || self.wireframe || (far && !few_in_focus(&editor.view.filters, ds)) {
            return (Vec::new(), rects);
        }
        let atlas = crate::poi::atlas(painter.ctx());
        let mut cache = self.poi_cache.borrow_mut();
        let key = (l.uid, ds.generation(), self.poi.version.wrapping_mul(31) ^ editor.presets.lang.len() as u64);
        let hidden: Vec<u8> = crate::poi::GROUPS.iter().enumerate().filter(|(_, g)| self.poi.hidden.iter().any(|h| h == g.0)).map(|(i, _)| i as u8).collect();
        let style_icons = self.look.style.has_icons();
        let (_, mut from_style) = self.style_cache(&self.poi_style_cache, l);
        let vertices = self.scale < 1.2;
        let light_map = {
            let b = self.look.style.palette.background;
            (b[0] as f32 + b[1] as f32 + b[2] as f32) / 3.0 > 128.0
        };
        let (disc, ink, rim) = if light_map {
            (Color32::from_rgb(0x2b, 0x2b, 0x2e), Color32::WHITE, Color32::from_white_alpha(200))
        } else {
            (Color32::from_rgb(0xe9, 0xe9, 0xec), Color32::from_rgb(0x1d, 0x1d, 0x20), Color32::from_black_alpha(160))
        };
        let mut shapes = Vec::new();
        let mut drawn = 0;
        let facing = |shapes: &mut Vec<Shape>, n: NodeIdx, q: Pos2, alpha: f32| {
            for f in mapache_core::facing::of_node(ds, n) {
                let (a, b) = (f.from as f32, f.to as f32);
                let (a, b) = if a == b { (a - 30.0, a + 30.0) } else { (a, b) };
                facing_wedge(shapes, q, a, b, 26.0, disc.gamma_multiply(0.7 * alpha));
            }
        };
        let view = self.view_bbox();
        let mut nodes: Vec<NodeIdx> = if far { focus_points(ds, focus, &view) } else { ds.points_in(&view) };
        nodes.retain(|&n| ds.node(n).meta.is_live() && !ds.tags(Prim::Node(n)).is_empty());
        if far && nodes.len() > MAX_POI_ICONS {
            return (Vec::new(), rects);
        }
        self.middle_first(&mut nodes, MAX_POI_ICONS, |&n| Some(ds.coord(n).project()));
        for n in nodes {
            let p = Prim::Node(n);
            if drawn > MAX_POI_ICONS {
                break;
            }
            let standalone = ds.is_standalone(n);
            if !standalone && !vertices {
                continue;
            }
            if avoid.iter().any(|r| r.contains(self.shown_at(ds, n))) {
                continue;
            }
            let ((icon, ruled), group) = cache.get(key, n, || (crate::poi::icon_for(ds, p, &self.poi, &editor.presets, atlas), crate::poi::group_of(ds, p)));
            if hidden.contains(&group) {
                continue;
            }
            let Some(fade) = self.filter_fade(ds, p) else { continue };
            let style_icon = if style_icons && !ruled { from_style.entry(n).or_insert_with(|| self.look.style.icon(ds, p, self.look.zoom)).as_ref() } else { None };
            if let Some(look) = style_icon {
                let name = &look.name;
                let opacity = look.opacity * fade;
                let tint = Color32::WHITE.gamma_multiply(opacity);
                if let Some(i) = atlas.find(name) {
                    let q = self.shown_at(ds, n);
                    facing(&mut shapes, n, q, opacity);
                    shapes.push(Shape::circle_filled(q, 9.0, disc.gamma_multiply(opacity)));
                    shapes.push(Shape::image(atlas.tex.id(), Rect::from_center_size(q, Vec2::splat(12.0)), atlas.uv(i), ink.gamma_multiply(opacity)));
                    rects.push(Rect::from_center_size(q, Vec2::splat(14.0)));
                    drawn += 1;
                    continue;
                }
                if let Some(tex) = self.style_image(painter.ctx(), name) {
                    let q = self.shown_at(ds, n);
                    facing(&mut shapes, n, q, opacity);
                    let own = tex.size_vec2();
                    let size = match (look.width, look.height) {
                        (Some(w), Some(h)) => Vec2::new(w, h),
                        (Some(w), None) => Vec2::new(w, w * own.y / own.x.max(1.0)),
                        (None, Some(h)) => Vec2::new(h * own.x / own.y.max(1.0), h),
                        (None, None) => own * (18.0 / own.x.max(own.y)).min(1.0),
                    }
                    .clamp(Vec2::splat(2.0), Vec2::splat(64.0));
                    shapes.push(Shape::image(tex.id(), Rect::from_center_size(q, size), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint));
                    rects.push(Rect::from_center_size(q, (size - Vec2::splat(4.0)).max(Vec2::splat(2.0))));
                    drawn += 1;
                    continue;
                }
            }
            let Some(icon) = icon else { continue };
            drawn += 1;
            let q = self.shown_at(ds, n);
            facing(&mut shapes, n, q, fade);
            let (r, side) = (9.0, 12.0);
            shapes.push(Shape::circle_filled(q, r, disc.gamma_multiply(fade)));
            shapes.push(Shape::circle_stroke(q, r, Stroke::new(1.0, rim.gamma_multiply(fade))));
            let rect = Rect::from_center_size(q, Vec2::splat(side));
            shapes.push(Shape::image(atlas.tex.id(), rect, atlas.uv(icon), ink.gamma_multiply(fade)));
            rects.push(Rect::from_center_size(q, Vec2::splat(2.0 * r - 4.0)));
        }
        (shapes, rects)
    }

    fn style_image(&self, ctx: &egui::Context, path: &str) -> Option<egui::TextureHandle> {
        self.style_texture(ctx, path, false)
    }

    fn style_texture(&self, ctx: &egui::Context, path: &str, pattern: bool) -> Option<egui::TextureHandle> {
        let mut cache = self.style_textures.borrow_mut();
        let images = &self.look.style.images;
        if !cache.0.as_ref().is_some_and(|i| std::sync::Arc::ptr_eq(i, images)) {
            *cache = (Some(images.clone()), Default::default());
            if let Ok(mut m) = self.remote_images.lock() {
                m.clear();
            }
        }
        let cache = &mut cache.1[usize::from(pattern)];
        if let Some(t) = cache.get(path) {
            return t.clone();
        }
        let key = path.trim_start_matches("./");
        let bytes = match self.look.style.images.get(key) {
            Some(b) => b.clone(),
            None if key.starts_with("http://") || key.starts_with("https://") => self.remote_image(ctx, key)?,
            None => Vec::new(),
        };
        let image = if key.to_ascii_lowercase().ends_with(".svg") { render_svg(&bytes, 36) } else { crate::pictures::texture_image(&bytes, crate::pictures::max_side(ctx)).ok() };
        let options = if pattern { egui::TextureOptions { wrap_mode: egui::TextureWrapMode::Repeat, ..egui::TextureOptions::LINEAR } } else { egui::TextureOptions::LINEAR };
        let tex = image.map(|img| ctx.load_texture(format!("style:{}:{path}", pattern as u8), img, options));
        cache.insert(path.to_string(), tex.clone());
        tex
    }

    fn remote_image(&self, ctx: &egui::Context, url: &str) -> Option<Vec<u8>> {
        let mut map = self.remote_images.lock().ok()?;
        match map.get(url) {
            Some(b) => return b.clone(),
            None => {
                map.insert(url.to_string(), None);
            }
        }
        let (store, url, ctx) = (self.remote_images.clone(), url.to_string(), ctx.clone());
        std::thread::spawn(move || {
            let bytes = mapache_io::http::brief_agent()
                .get(&url)
                .call()
                .ok()
                .and_then(|r| r.into_body().with_config().limit(4 << 20).read_to_vec().ok())
                .unwrap_or_default();
            if let Ok(mut m) = store.lock() {
                m.insert(url, Some(bytes));
            }
            ctx.request_repaint();
        });
        None
    }

    fn ways_in_view(&self, l: &mapache_editor::Layer) -> std::sync::Arc<[WayIdx]> {
        let view = self.view_bbox();
        let key = (l.uid, l.ds.generation(), view);
        let mut c = self.view_ways.borrow_mut();
        match &*c {
            Some((k, ways)) if *k == key => ways.clone(),
            _ => {
                let ways: std::sync::Arc<[WayIdx]> = l.ds.ways_in(&view).into();
                *c = Some((key, ways.clone()));
                ways
            }
        }
    }

    fn style_cache<'a, K, V>(&self, cache: &'a StyleCache<K, V>, l: &mapache_editor::Layer) -> (Option<u8>, std::cell::RefMut<'a, FxHashMap<K, V>>) {
        let zoom = self.look.zoom.or_else(|| Some(mapache_render::mapcss::zoom_of(self.scale)));
        let key = (l.uid, l.ds.generation(), std::sync::Arc::as_ptr(&self.look.style) as usize, self.look.style.zoom_band(zoom));
        let mut c = cache.borrow_mut();
        if c.0 != key {
            *c = (key, FxHashMap::default());
        }
        (zoom, std::cell::RefMut::map(c, |c| &mut c.1))
    }

    fn draw_fill_images(&self, painter: &egui::Painter, l: &mapache_editor::Layer) {
        let style = &self.look.style;
        if !style.has_fill_images() || self.scale > 20.0 {
            return;
        }
        let ds = &l.ds;
        let (zoom, mut cache) = self.style_cache(&self.fill_image_cache, l);
        let mut shapes = Vec::new();
        let areas = self.ways_to_draw(ds, &self.ways_in_view(l), 3000, |w| {
            let way = ds.way(w);
            way.meta.is_live() && way.is_closed() && way.nodes.len() >= 4
        });
        for w in areas {
            let way = ds.way(w);
            let p = Prim::Way(w);
            let entry = cache.entry(w).or_insert_with(|| {
                let look = style.fill_image(ds, p, zoom)?;
                let ring: Vec<[f64; 2]> = way.ring().iter().map(|&n| ds.coord(n).project().xy()).collect();
                let tris = mapache_core::plane::triangulate(&[ring]);
                (!tris.is_empty()).then_some((look, tris))
            });
            let Some(((image, opacity), tris)) = entry.clone() else { continue };
            let Some(fade) = self.filter_fade(ds, p) else { continue };
            let Some(tex) = self.style_texture(painter.ctx(), &image, true) else { continue };
            let size = tex.size_vec2().max(Vec2::splat(1.0));
            let period = (size.x as f64 * self.scale, size.y as f64 * self.scale);
            let anchor = EastNorth::new((self.center.x / period.0).floor() * period.0, (self.center.y / period.1).floor() * period.1);
            let origin = self.to_screen(anchor);
            let tint = Color32::WHITE.gamma_multiply(opacity * fade);
            let mut mesh = egui::Mesh::with_texture(tex.id());
            for &n in way.ring() {
                let q = self.screen(ds, n);
                let uv = egui::pos2((q.x - origin.x) / size.x, (q.y - origin.y) / size.y);
                mesh.vertices.push(egui::epaint::Vertex { pos: q, uv, color: tint });
            }
            mesh.indices = tris;
            shapes.push(Shape::mesh(mesh));
        }
        painter.extend(shapes);
    }

    fn draw_oneway(&self, painter: &egui::Painter, l: &mapache_editor::Layer) {
        if self.scale > 3.0 {
            return;
        }
        let style = &self.look.style;
        let ds = &l.ds;
        let (zoom, mut cache) = self.style_cache(&self.oneway_cache, l);
        let mut shapes = Vec::new();
        let roads = self.ways_to_draw(ds, &self.ways_in_view(l), 6000, |w| ds.way(w).meta.is_live() && ds.tag(Prim::Way(w), "highway").is_some());
        for w in roads {
            let p = Prim::Way(w);
            let found = *cache.entry(w).or_insert_with(|| {
                let flow = mapache_core::highway::oneway(ds, w);
                if flow == 0 {
                    return None;
                }
                let look = style.way_at(ds, p, zoom)?;
                Some((flow, look.width))
            });
            let Some((flow, width)) = found else { continue };
            if self.shows_way_direction(p) {
                continue;
            }
            self.oneway_arrows(&mut shapes, ds, w, flow, width, 0.5);
        }
        painter.extend(shapes);
    }

    fn shows_way_direction(&self, p: Prim) -> bool {
        self.show_direction && self.prefer.len() <= MAX_OUTLINED && self.prefer.contains(&p)
    }

    fn oneway_arrows(&self, shapes: &mut Vec<Shape>, ds: &DataSet, w: mapache_core::WayIdx, flow: i8, width: f32, phase: f64) {
        let Some(fade) = self.filter_fade(ds, Prim::Way(w)) else { return };
        let (len, half) = ((width * 1.0).clamp(6.0, 11.0) + 3.0, (width * 0.7).clamp(3.5, 6.5) + 1.5);
        for (c, dir) in self.marks_along(ds, w, 110.0, phase) {
            let dir = if flow < 0 { -dir } else { dir };
            let n = Vec2::new(-dir.y, dir.x);
            let tip = c + dir * (len / 2.0);
            let tri = vec![tip, c - dir * (len / 2.0) + n * half, c - dir * (len / 2.0) - n * half];
            shapes.push(Shape::convex_polygon(tri, Color32::WHITE.gamma_multiply(fade), Stroke::new(1.0, Color32::BLACK.gamma_multiply(fade))));
        }
    }

    fn draw_repeat_images(&self, painter: &egui::Painter, l: &mapache_editor::Layer) {
        let style = &self.look.style;
        if !style.has_repeat_images() || self.scale > 8.0 {
            return;
        }
        let ds = &l.ds;
        let (zoom, mut cache) = self.style_cache(&self.repeat_cache, l);
        let mut shapes = Vec::new();
        let tagged = self.ways_to_draw(ds, &self.ways_in_view(l), 4000, |w| !ds.tags(Prim::Way(w)).is_empty() && ds.way(w).meta.is_live());
        for w in tagged {
            let p = Prim::Way(w);
            let Some(look) = cache.entry(w).or_insert_with(|| style.repeat_image(ds, p, zoom)).clone() else { continue };
            let Some(fade) = self.filter_fade(ds, p) else { continue };
            let Some(tex) = self.style_image(painter.ctx(), &look.image) else { continue };
            let own = tex.size_vec2();
            let (iw, ih) = match (look.width, look.height) {
                (Some(w), Some(h)) => (w, h),
                (Some(w), None) => (w, w * own.y / own.x.max(1.0)),
                (None, Some(h)) => (h * own.x / own.y.max(1.0), h),
                (None, None) => (own.x / 2.0, own.y / 2.0),
            };
            if iw < 1.0 || ih < 1.0 {
                continue;
            }
            let step = iw + look.spacing;
            let tint = Color32::WHITE.gamma_multiply(look.opacity * fade);
            let (near, far) = match look.align.as_str() {
                "top" => (0.0, ih),
                "bottom" => (-ih, 0.0),
                _ => (-ih / 2.0, ih / 2.0),
            };
            let mut mesh = egui::Mesh::with_texture(tex.id());
            let pts = self.way_points(ds, w);
            let mut next = look.phase.rem_euclid(step);
            let mut walked = 0.0f32;
            for s in pts.windows(2) {
                let (a, b) = (s[0], s[1]);
                let len = a.distance(b);
                if len < 0.01 {
                    continue;
                }
                let dir = (b - a) / len;
                let left = Vec2::new(dir.y, -dir.x);
                while next + iw <= walked + len + 0.01 {
                    let t = next - walked;
                    if t >= 0.0 {
                        let start = a + dir * t + left * look.offset;
                        let quad = [start - left * near, start + dir * iw - left * near, start + dir * iw - left * far, start - left * far];
                        if quad.iter().any(|q| self.rect.contains(*q)) {
                            let i = mesh.vertices.len() as u32;
                            for (q, uv) in quad.into_iter().zip([egui::pos2(0.0, 0.0), egui::pos2(1.0, 0.0), egui::pos2(1.0, 1.0), egui::pos2(0.0, 1.0)]) {
                                mesh.vertices.push(egui::epaint::Vertex { pos: q, uv, color: tint });
                            }
                            mesh.indices.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
                        }
                    }
                    next += step;
                }
                walked += len;
                next = next.max(walked);
            }
            if !mesh.is_empty() {
                shapes.push(Shape::mesh(mesh));
            }
        }
        painter.extend(shapes);
    }

    fn sync_prefer(&mut self, selection: &[Prim], version: u64) -> bool {
        if self.prefer_key == Some(version) {
            return false;
        }
        self.prefer_key = Some(version);
        self.prefer = selection.iter().copied().collect();
        true
    }

    fn draw_labels(&self, painter: &egui::Painter, l: &mapache_editor::Layer, mut taken: Room) {
        let style = &self.look.style;
        if !style.has_labels() || self.scale > 8.0 {
            return;
        }
        let ds = &l.ds;
        let (zoom, mut cache) = self.style_cache(&self.label_cache, l);
        let view = self.view_bbox();
        let mut shapes = Vec::new();
        let place = |shapes: &mut Vec<Shape>, label: &mapache_render::mapcss::Label, at: Pos2, angle: f32, taken: &mut Room| -> bool {
            let font = label_font(label);
            let at = at + Vec2::from(label.offset);
            let galley = painter.layout_no_wrap(label.text.clone(), font.clone(), c32(label.color));
            let size = galley.size();
            let (s, c) = angle.sin_cos();
            let foot: Vec<Rect> = if angle.abs() < 0.05 {
                vec![Rect::from_center_size(at, size + Vec2::splat(4.0))]
            } else {
                let side = size.y + 2.0;
                let n = (size.x / side).ceil().max(1.0) as usize;
                (0..n)
                    .map(|i| {
                        let t = (i as f32 + 0.5) * size.x / n as f32 - size.x / 2.0;
                        Rect::from_center_size(at + Vec2::new(t * c, t * s), Vec2::splat(side))
                    })
                    .collect()
            };
            if !self.claim(foot, taken) {
                return false;
            }
            let origin = crate::theme::turned_origin(at, size, angle);
            halo_text(painter, shapes, label, &label.text, &font, origin, angle);
            shapes.push(Shape::Text(egui::epaint::TextShape::new(origin, galley, c32(label.color)).with_angle(angle)));
            true
        };
        let road_rank = |v: &str| match v {
            "motorway" | "trunk" => 0,
            "primary" => 1,
            "secondary" => 2,
            "tertiary" => 3,
            "unclassified" | "residential" | "living_street" => 4,
            "pedestrian" => 5,
            "service" => 6,
            _ => 7,
        };
        let selected = &self.prefer;
        let mut order: Vec<(u8, u8, Prim)> = Vec::new();
        for n in self.nodes_to_draw(ds, ds.points_in(&view), 2500, |n| !ds.tags(Prim::Node(n)).is_empty() && ds.node(n).meta.is_live()) {
            let p = Prim::Node(n);
            order.push(if selected.contains(&p) { (0, 0, p) } else { (3, 0, p) });
        }
        for w in self.ways_to_draw(ds, &self.ways_in_view(l), 4000, |w| !ds.tags(Prim::Way(w)).is_empty() && ds.way(w).meta.is_live()) {
            let p = Prim::Way(w);
            let road = ds.tag(p, "highway").filter(|_| ds.tag(p, "area") != Some("yes"));
            order.push(match (selected.contains(&p), road, ds.way(w).is_closed()) {
                (true, ..) => (0, 0, p),
                (false, Some(v), _) => (1, road_rank(v), p),
                (false, None, false) => (2, 0, p),
                (false, None, true) => (4, 0, p),
            });
        }
        let mut order: Vec<(bool, u8, u8, Prim, f32)> = order.into_iter().filter_map(|(rank, sub, p)| self.filter_fade(ds, p).map(|fade| (fade < 1.0, rank, sub, p, fade))).collect();
        order.sort_by_key(|&(dim, rank, sub, ..)| (dim, rank, sub));
        for (.., p, fade) in order {
            let label = cache.entry(p).or_insert_with(|| style.label(ds, p, zoom)).clone();
            let Some(mut label) = label else { continue };
            if fade < 1.0 {
                let faded = |a: u8| (f32::from(a) * fade).round() as u8;
                label.color[3] = faded(label.color[3]);
                if let Some((halo, _)) = &mut label.halo {
                    halo[3] = faded(halo[3]);
                }
            }
            let w = match p {
                Prim::Node(n) => {
                    let q = self.shown_at(ds, n) + Vec2::new(0.0, 9.0 + label.size * 0.7);
                    let _ = place(&mut shapes, &label, q, 0.0, &mut taken);
                    continue;
                }
                Prim::Way(w) => w,
                Prim::Relation(_) => continue,
            };
            let pts = self.way_points(ds, w);
            if pts.len() < 2 {
                continue;
            }
            let inside = match label.position.as_str() {
                "center" => true,
                "line" => false,
                _ => ds.way(w).is_closed() && ds.tag(p, "highway").is_none(),
            };
            if inside {
                let mid = pts.iter().fold(Vec2::ZERO, |a, p| a + p.to_vec2()) / pts.len() as f32;
                let _ = place(&mut shapes, &label, mid.to_pos2(), 0.0, &mut taken);
            } else {
                let width = label.text.chars().count() as f32 * label.size * 0.55;
                let mut segs: Vec<(Pos2, Pos2)> = pts.windows(2).map(|s| (s[0], s[1])).filter(|(a, b)| a.distance(*b) >= width + 8.0).collect();
                segs.sort_by(|x, y| y.0.distance(y.1).total_cmp(&x.0.distance(x.1)));
                let mut placed = false;
                for (a, b) in segs.into_iter().take(6) {
                    let mut angle = (b.y - a.y).atan2(b.x - a.x);
                    if angle.abs() > std::f32::consts::FRAC_PI_2 {
                        angle += std::f32::consts::PI;
                    }
                    if place(&mut shapes, &label, Pos2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0), angle, &mut taken) {
                        placed = true;
                        break;
                    }
                }
                if !placed {
                    let _ = self.place_along(painter, &mut shapes, &label, &pts, &mut taken);
                }
            }
        }
        painter.extend(shapes);
    }

    fn place_along(&self, painter: &egui::Painter, shapes: &mut Vec<Shape>, label: &mapache_render::mapcss::Label, pts: &[Pos2], taken: &mut Room) -> bool {
        let font = label_font(label);
        let glyphs: Vec<std::sync::Arc<egui::Galley>> = label.text.chars().map(|c| painter.layout_no_wrap(c.to_string(), font.clone(), c32(label.color))).collect();
        let width: f32 = glyphs.iter().map(|g| g.size().x).sum();
        let height = glyphs.iter().map(|g| g.size().y).fold(0.0, f32::max);
        let line: Vec<[f64; 2]> = pts.iter().map(|p| [p.x as f64, p.y as f64]).collect();
        let cum = mapache_core::plane::cumulative(&line);
        let total = cum.last().copied().unwrap_or(0.0) as f32;
        if total < width + 8.0 {
            return false;
        }
        let flip = pts.last().unwrap().x < pts[0].x;
        let at = |d: f32| -> (Pos2, f32) {
            let d = if flip { total - d } else { d };
            let (p, dir) = mapache_core::plane::at_distance(&line, &cum, d.clamp(0.0, total) as f64);
            let mut ang = dir[1].atan2(dir[0]) as f32;
            if flip {
                ang += std::f32::consts::PI;
            }
            (egui::pos2(p[0] as f32, p[1] as f32), ang)
        };
        for shift in [0.0, -0.25, 0.25] {
            let start = ((total - width) / 2.0 + shift * (total - width)).clamp(0.0, total - width);
            let mut places = Vec::with_capacity(glyphs.len());
            let mut d = start;
            let mut ok = true;
            let mut last: Option<f32> = None;
            for g in &glyphs {
                let w = g.size().x;
                let (p, ang) = at(d + w / 2.0);
                if let Some(prev) = last {
                    let mut turn = (ang - prev).abs() % std::f32::consts::TAU;
                    if turn > std::f32::consts::PI {
                        turn = std::f32::consts::TAU - turn;
                    }
                    if turn > 0.6 {
                        ok = false;
                        break;
                    }
                }
                last = Some(ang);
                places.push((p, ang, w));
                d += w;
            }
            if !ok {
                continue;
            }
            let foot: Vec<Rect> = places.iter().map(|&(p, _, w)| Rect::from_center_size(p, Vec2::splat(w.max(height * 0.6) + 2.0))).collect();
            if !self.claim(foot, taken) {
                continue;
            }
            for (g, &(p, ang, w)) in glyphs.iter().zip(&places) {
                let origin = crate::theme::turned_origin(p, Vec2::new(w, height), ang) + Vec2::from(label.offset);
                halo_text(painter, shapes, label, &g.job.text, &font, origin, ang);
                shapes.push(Shape::Text(egui::epaint::TextShape::new(origin, g.clone(), c32(label.color)).with_angle(ang)));
            }
            return true;
        }
        false
    }

    fn draw_mode_help(&self, painter: &egui::Painter) -> Rect {
        let Some(help) = &self.mode_help else { return Rect::NOTHING };
        let pad = 10.0;
        let left = self.rect.left() + 12.0 + pad;
        let right = self.rect.right() - 12.0 - pad;
        let font = egui::FontId::proportional(crate::theme::size::SMALL);
        let galley = painter.layout(help.clone(), font, Color32::WHITE, (right - left).max(120.0));
        let x = (self.rect.center().x - galley.size().x / 2.0).max(left).min((right - galley.size().x).max(left));
        let at = egui::pos2(x, self.rect.top() + 14.0);
        let tag = Rect::from_min_size(at, galley.size()).expand2(Vec2::new(10.0, 5.0));
        painter.rect_filled(tag, 6.0, Color32::from_rgba_unmultiplied(0x2f, 0x6f, 0xd0, 230));
        painter.galley(at, galley, Color32::WHITE);
        tag
    }

    pub fn top_right_pos(&self, width: Option<f32>) -> egui::Pos2 {
        let right = self.rect.right() - 12.0;
        let top = self.rect.top() + 12.0;
        let help = self.help_rect;
        let under_help = help.is_positive() && help.right() + crate::theme::space::S > right - width.unwrap_or(0.0);
        egui::pos2(right, if under_help { top.max(help.bottom() + crate::theme::space::S) } else { top })
    }

    pub fn top_bar_pos(&self, top: f32, width: Option<f32>) -> egui::Pos2 {
        let top = if self.help_rect.is_positive() { top.max(self.help_rect.bottom() + crate::theme::space::S) } else { top };
        let left = self.rect.left() + 12.0;
        let right = self.rect.right() - 12.0;
        let half = width.unwrap_or(0.0) / 2.0;
        egui::pos2(self.rect.center().x.max(left + half).min((right - half).max(left + half)), top)
    }

    fn draw_marks(&self, painter: &egui::Painter, ds: &DataSet) {
        use mapache_editor::module::{Mark, Status};
        if self.marks.is_empty() && self.highlight.is_empty() && self.picked.is_empty() {
            return;
        }
        let mut shapes = Vec::new();
        let at = |p: [f64; 2]| self.to_screen(LatLon::from_degrees(p[0], p[1]).project());
        let path_color = Color32::from_rgba_unmultiplied(0x5a, 0xa8, 0xff, 150);
        let gap_color = Color32::from_rgb(0xe8, 0x50, 0x40);
        for m in &self.marks {
            match m {
                Mark::Path { points } => {
                    let pts: Vec<Pos2> = points.iter().map(|&p| at(p)).collect();
                    shapes.push(Shape::line(pts.clone(), Stroke::new(7.0, path_color)));
                    let mut since = 45.0f32;
                    for s in pts.windows(2) {
                        let (a, b) = (s[0], s[1]);
                        let len = a.distance(b);
                        if len < 0.5 {
                            continue;
                        }
                        let dir = (b - a) / len;
                        let mut t = 90.0 - since;
                        while t <= len {
                            let c = a + dir * t;
                            if self.rect.contains(c) {
                                shapes.push(chevron(c + dir * 5.0, dir, 9.0, 5.0, Stroke::new(2.0, Color32::WHITE)));
                            }
                            t += 90.0;
                        }
                        since = (since + len) % 90.0;
                    }
                }
                Mark::Gap { from, to } => {
                    let (a, b) = (at(*from), at(*to));
                    shapes.extend(Shape::dashed_line(&[a, b], Stroke::new(3.0, gap_color), 6.0, 4.0));
                    for q in [a, b] {
                        shapes.push(Shape::circle_filled(q, 6.0, gap_color));
                        shapes.push(Shape::circle_stroke(q, 6.0, Stroke::new(1.5, Color32::WHITE)));
                    }
                }
                Mark::Cut { at: p, along, to } => {
                    if let Some(t) = to {
                        shapes.extend(Shape::dashed_line(&[at(*p), at(*t)], Stroke::new(1.5, gap_color), 5.0, 4.0));
                    }
                    let (e, n) = (along[0] as f32, along[1] as f32);
                    let l = e.hypot(n).max(1e-6);
                    let across = Vec2::new(n / l, e / l);
                    let q = at(*p);
                    let (a, b) = (q - across * 9.0, q + across * 9.0);
                    shapes.push(Shape::line_segment([a, b], Stroke::new(5.0, Color32::WHITE)));
                    shapes.push(Shape::line_segment([a, b], Stroke::new(2.5, gap_color)));
                }
                Mark::Spot { .. } | Mark::Join { .. } => {}
            }
        }
        let amber = Color32::from_rgb(0xff, 0xb0, 0x20);
        for &p in self.picked.iter().take(MAX_OUTLINED) {
            if ds.is_live(p) {
                self.outline(&mut shapes, ds, p, amber, 4.0);
                if let Prim::Node(n) = p {
                    shapes.push(Shape::circle_stroke(self.shown_at(ds, n), 11.0, Stroke::new(2.5, amber)));
                }
            }
        }
        let hl = Color32::from_rgb(0x4f, 0xd8, 0xff);
        for &p in self.highlight.iter().take(MAX_OUTLINED) {
            if ds.is_live(p) {
                self.outline(&mut shapes, ds, p, hl, 5.0);
                if let Prim::Node(n) = p {
                    shapes.push(Shape::circle_stroke(self.shown_at(ds, n), 13.0, Stroke::new(3.0, hl)));
                }
            }
        }
        for m in &self.marks {
            if let Mark::Join { at: p } = m {
                shapes.push(Shape::circle_filled(at(*p), 5.0, Color32::WHITE));
                shapes.push(Shape::circle_stroke(at(*p), 5.0, Stroke::new(2.0, Color32::from_rgb(0x10, 0x50, 0x90))));
            }
        }
        let numbered = self.scale < 6.0;
        let room = if numbered { 19.0 } else { 9.0 };
        let mut taken: Vec<Pos2> = Vec::new();
        let font = egui::FontId::proportional(10.5);
        for m in &self.marks {
            let Mark::Spot { at: p, label, status } = m else { continue };
            let q = at(*p);
            if !self.rect.expand(12.0).contains(q) || taken.iter().any(|t| t.distance(q) < room) {
                continue;
            }
            taken.push(q);
            let fill = match status {
                Status::Warning => Color32::from_rgb(0xd8, 0x98, 0x20),
                Status::Error => gap_color,
                _ => Color32::from_rgb(0x2f, 0x6f, 0xd0),
            };
            if !numbered {
                shapes.push(Shape::circle_filled(q, 4.5, fill));
                shapes.push(Shape::circle_stroke(q, 4.5, Stroke::new(1.25, Color32::WHITE)));
                continue;
            }
            let galley = painter.layout_no_wrap(label.clone(), font.clone(), Color32::WHITE);
            let r = (galley.size().x / 2.0 + 4.0).max(8.0);
            shapes.push(Shape::circle_filled(q, r, fill));
            shapes.push(Shape::circle_stroke(q, r, Stroke::new(1.25, Color32::WHITE)));
            shapes.push(Shape::galley(q - galley.size() / 2.0, galley, Color32::WHITE));
        }
        painter.extend(shapes);
    }

    fn marks_along(&self, ds: &DataSet, w: mapache_core::WayIdx, every: f32, phase: f64) -> Vec<(Pos2, Vec2)> {
        let step = 2f64.powf((every as f64 * self.scale).max(1e-6).log2().round());
        let pts: Vec<EastNorth> = ds.way(w).nodes.iter().map(|&n| ds.coord(n).project()).collect();
        let mut out = Vec::new();
        let mut s0 = 0.0;
        for seg in pts.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            let len = ((b.x - a.x).powi(2) + (b.y - a.y).powi(2)).sqrt();
            if len < 1e-9 {
                continue;
            }
            let mut k = ((s0 / step) - phase).ceil().max(0.0);
            loop {
                let at = (k + phase) * step - s0;
                if at > len {
                    break;
                }
                let t = at / len;
                let c = self.to_screen(EastNorth::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t));
                if self.rect.contains(c) {
                    let (sa, sb) = (self.to_screen(a), self.to_screen(b));
                    let d = sb - sa;
                    if d.length() > 1e-3 {
                        out.push((c, d / d.length()));
                    }
                }
                k += 1.0;
            }
            s0 += len;
        }
        out
    }

    fn right_angle_marks(&self, shapes: &mut Vec<Shape>, ds: &DataSet, w: WayIdx) {
        let (color, edge) = (Color32::from_gray(215), Color32::from_black_alpha(170));
        let ring = ds.way(w).ring();
        let n = ring.len();
        for i in square_corners(ds, w) {
            let v = self.screen(ds, ring[i]);
            let (a, b) = (self.screen(ds, ring[(i + n - 1) % n]) - v, self.screen(ds, ring[(i + 1) % n]) - v);
            let side = RIGHT_ANGLE_MARK.min(a.length() / 3.0).min(b.length() / 3.0);
            if side < 4.0 {
                continue;
            }
            let (a, b) = (a.normalized() * side, b.normalized() * side);
            shapes.push(Shape::convex_polygon(vec![v, v + a, v + a + b, v + b], color.gamma_multiply(0.35), Stroke::NONE));
            let corner = vec![v + a, v + a + b, v + b];
            shapes.push(Shape::line(corner.clone(), Stroke::new(3.5, edge)));
            shapes.push(Shape::line(corner, Stroke::new(1.5, color)));
        }
    }

    fn direction_arrows(&self, shapes: &mut Vec<Shape>, ds: &DataSet, w: mapache_core::WayIdx) {
        let ink = c32(self.look.style.palette.selected);
        for (c, dir) in self.marks_along(ds, w, 80.0, 0.5) {
            shapes.push(chevron(c + dir * 5.0, dir, 8.0, 5.5, Stroke::new(2.0, ink)));
        }
    }

    fn draw_overlays(&self, painter: &egui::Painter, ds: &DataSet, selection: &[Prim], preview: Option<&Command>) {
        let mut shapes = Vec::new();
        let view = self.view_bbox();
        if self.shows_vertices() {
            let mut seen = FxHashSet::default();
            let color = c32(self.look.style.palette.vertex);
            let filters = &self.look.filters;
            'ways: for w in ds.ways_in(&view) {
                if filters.is_active() && !filters.pickable(ds, Prim::Way(w)) {
                    continue;
                }
                for &n in &ds.way(w).nodes {
                    if seen.len() > 60_000 {
                        break 'ways;
                    }
                    if ds.node(n).meta.is_live() && ds.node(n).tags.is_empty() && seen.insert(n) && view.contains(ds.coord(n)) {
                        shapes.push(Shape::rect_filled(Rect::from_center_size(self.screen(ds, n), Vec2::splat(3.0)), 0.0, color));
                    }
                }
            }
        }
        let visible = |p: Prim| match p {
            Prim::Node(n) => view.contains(ds.coord(n)),
            Prim::Way(w) => ds.way_bbox(w).is_some_and(|b| b.intersects(&view)),
            Prim::Relation(_) => true,
        };
        if self.show_direction && selection.len() <= MAX_OUTLINED {
            for &p in selection.iter().filter(|&&p| visible(p)) {
                if let Prim::Way(w) = p {
                    self.direction_arrows(&mut shapes, ds, w);
                }
            }
        }
        if selection.len() <= MAX_OUTLINED {
            for &p in selection.iter().filter(|&&p| visible(p)) {
                self.outline(&mut shapes, ds, p, c32(self.look.style.palette.selected), 3.0);
            }
        }
        if self.show_right_angles
            && let [p @ Prim::Way(w)] = selection
            && visible(*p)
        {
            self.right_angle_marks(&mut shapes, ds, *w);
        }
        if self.show_oneway && self.scale <= 3.0 && self.show_direction && selection.len() <= MAX_OUTLINED {
            let zoom = self.look.zoom.or_else(|| Some(mapache_render::mapcss::zoom_of(self.scale)));
            for &p in selection.iter().filter(|&&p| visible(p)) {
                let Prim::Way(w) = p else { continue };
                let flow = mapache_core::highway::oneway(ds, w);
                if flow < 0
                    && ds.tag(p, "highway").is_some()
                    && let Some(look) = self.look.style.way_at(ds, p, zoom)
                {
                    self.oneway_arrows(&mut shapes, ds, w, flow, look.width, 1.0);
                }
            }
        }
        let sel_color = c32(self.look.style.palette.selected);
        match &self.gesture {
            Gesture::Insert { way, index, at } => {
                let nodes = &ds.way(*way).nodes;
                let p = self.to_screen(*at);
                let (a, b) = (self.screen(ds, nodes[index - 1]), self.screen(ds, nodes[*index]));
                shapes.push(Shape::line(vec![a, p, b], Stroke::new(2.0, sel_color)));
                shapes.push(Shape::circle_filled(p, 4.0, sel_color));
            }
            Gesture::Round { way, node, radius, largest } => {
                let pointer = painter.ctx().pointer_hover_pos().unwrap_or_else(|| self.screen(ds, *node));
                if let Some(r) = radius {
                    let line: Vec<Pos2> = round_preview(ds, *way, *node, *r, self.round_nodes).into_iter().map(|ll| self.to_screen(ll.project())).collect();
                    shapes.push(Shape::line(line, Stroke::new(2.0, Color32::from_rgb(90, 220, 255))));
                    let mut text = crate::i18n::trf("Radius {r} m", &[("r", &format!("{r:.1}"))]);
                    if *largest {
                        text = crate::i18n::trf("{radius} (the largest that fits)", &[("radius", &text)]);
                    }
                    shapes.extend(map_tag(painter, text, None, |_| pointer + Vec2::new(14.0, 10.0)));
                }
            }
            _ => {
                let pointer = painter.ctx().pointer_hover_pos().filter(|p| self.rect.contains(*p));
                if let Some(h) = self.corner_handle(ds, selection, pointer) {
                    let lit = pointer.is_some_and(|p| p.distance(h.at) <= MIDPOINT_REACH);
                    shapes.push(Shape::line(h.arc, Stroke::new(1.5, sel_color.gamma_multiply(if lit { 1.0 } else { 0.6 }))));
                    shapes.push(Shape::circle_filled(h.at, 3.5, if lit { Color32::WHITE } else { Color32::from_black_alpha(160) }));
                    shapes.push(Shape::circle_stroke(h.at, 3.5, Stroke::new(1.5, sel_color)));
                }
                for (_, _, m) in self.midpoints(ds, selection) {
                    if pointer.is_some_and(|p| p.distance(m) <= MIDPOINT_REACH) {
                        shapes.push(Shape::circle_filled(m, 3.5, Color32::WHITE));
                        shapes.push(Shape::circle_stroke(m, 3.5, Stroke::new(1.5, sel_color)));
                    } else {
                        shapes.push(Shape::circle_filled(m, 3.5, Color32::from_black_alpha(160)));
                        shapes.push(Shape::circle_stroke(m, 3.5, Stroke::new(1.5, sel_color)));
                    }
                }
            }
        }
        if let Some(h) = self.hover
            && !self.prefer.contains(&h.prim()) && matches!(self.gesture, Gesture::Idle)
        {
            self.outline(&mut shapes, ds, h.prim(), c32(self.look.style.palette.hover), 2.0);
        }
        if let Some(q) = &self.quick {
            self.draw_quick(&mut shapes, painter, ds, q);
        }
        if let Gesture::Move { nodes, delta, partners, .. } = &self.gesture {
            let moved: FxHashMap<NodeIdx, EastNorth> = nodes
                .iter()
                .map(|&n| {
                    let p = ds.coord(n).project();
                    (n, EastNorth::new(p.x + delta.x, p.y + delta.y))
                })
                .chain(partners.iter().copied())
                .collect();
            self.ghost(&mut shapes, ds, &moved, &FxHashMap::default(), Color32::from_rgb(90, 220, 255));
        }
        if let Gesture::Move { slide: Some((a, b)), .. } = &self.gesture
            && painter.ctx().input(|i| i.modifiers.shift)
        {
            let (pa, pb) = (self.to_screen(*a), self.to_screen(*b));
            shapes.extend(Shape::dashed_line(&[pa, pb], Stroke::new(1.5, Color32::from_rgb(90, 220, 255)), 6.0, 4.0));
        }
        if let Gesture::Move { snap: Some(h), .. } = &self.gesture {
            let green = Color32::from_rgb(120, 230, 140);
            let (at, label) = match *h {
                Hit::Node(t) => (self.screen(ds, t), "Merge"),
                Hit::Way(w, _, q) => {
                    self.outline(&mut shapes, ds, Prim::Way(w), green.gamma_multiply(0.7), 3.0);
                    (self.to_screen(q), "Join")
                }
            };
            shapes.push(Shape::circle_stroke(at, 8.0, Stroke::new(2.0, green)));
            shapes.extend(map_tag(painter, crate::i18n::trf("{label} · {alt} to place freely", &[("label", &crate::i18n::tr(label)), ("alt", &crate::icons::shortcut("Alt"))]), None, |size| at + Vec2::new(12.0, -size.y - 8.0)));
        }
        if let Some(cmd) = preview {
            self.preview(&mut shapes, ds, cmd);
        }
        if let Some(ba) = &self.before_after {
            self.draw_before_after(&mut shapes, ba);
        }
        if let (Gesture::Box(start), Some(p), false) = (&self.gesture, painter.ctx().pointer_latest_pos(), self.picking_area) {
            let r = Rect::from_two_pos(*start, p);
            shapes.push(Shape::rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(120, 170, 255, 30)));
            shapes.push(Shape::rect_stroke(r, 0.0, Stroke::new(1.0, Color32::from_rgb(120, 170, 255)), egui::StrokeKind::Inside));
        }
        if let Gesture::Lasso(pts) = &self.gesture
            && pts.len() >= 2
        {
            let mut ring = pts.clone();
            ring.push(pts[0]);
            shapes.push(Shape::line(ring, Stroke::new(1.5, Color32::from_rgb(120, 170, 255))));
        }
        if let (Some((action, ..)), Some(cur)) = (&self.click_action, painter.ctx().pointer_latest_pos().filter(|p| self.rect.contains(*p)))
            && action == "tool.aim_direction"
        {
            let cyan = Color32::from_rgb(90, 220, 255);
            let snap = painter.ctx().input(|i| i.modifiers.shift);
            for n in selection.iter().filter_map(|p| p.node()) {
                let q = self.screen(ds, n);
                let v = cur - q;
                if v.length() < 2.0 {
                    continue;
                }
                let d = v.x.atan2(-v.y).to_degrees();
                let d = if snap { (d / 45.0).round() * 45.0 } else { d };
                facing_wedge(&mut shapes, q, d - 30.0, d + 30.0, 26.0, cyan.gamma_multiply(0.45));
                shapes.extend(Shape::dashed_line(&[q, cur], Stroke::new(1.5, cyan), 6.0, 4.0));
            }
        }
        if let Some(pts) = &self.rect_mode {
            let cyan = Color32::from_rgb(90, 220, 255);
            let snap = (pts.len() < 2).then(|| self.rect_snap(ds)).flatten();
            let cur = painter.ctx().pointer_latest_pos().filter(|p| self.rect.contains(*p)).map(|p| snap.map_or_else(|| self.to_world(p), |s| s.at(ds)));
            if let Some(s) = snap {
                shapes.push(Shape::circle_stroke(self.to_screen(s.at(ds)), 7.0, Stroke::new(2.0, cyan)));
            }
            let mut ps: Vec<EastNorth> = pts.clone();
            ps.extend(cur);
            match ps.len() {
                2 => shapes.push(Shape::line_segment([self.to_screen(ps[0]), self.to_screen(ps[1])], Stroke::new(1.5, cyan))),
                3 => {
                    let c = Self::rect_corners(ps[0], ps[1], ps[2]);
                    let mut q: Vec<Pos2> = c.iter().map(|&e| self.to_screen(e)).collect();
                    if self.rect_extends(ds, selection, painter.ctx().input(|i| i.modifiers.alt)).is_some() {
                        q.rotate_left(1);
                    } else {
                        q.push(q[0]);
                    }
                    shapes.push(Shape::line(q, Stroke::new(1.5, cyan)));
                }
                _ => {}
            }
            for &p in pts {
                shapes.push(Shape::circle_filled(self.to_screen(p), 3.5, cyan));
            }
        }
        if let Some(d) = &self.drawing {
            let mut pts: Vec<Pos2> = Vec::new();
            if let Some((w, at_start)) = d.extend {
                let nodes = &ds.way(w).nodes;
                let end = if at_start { nodes[0] } else { *nodes.last().unwrap() };
                pts.push(self.screen(ds, end));
            }
            for dn in &d.nodes {
                pts.push(match dn {
                    DrawNode::Existing(n) => self.screen(ds, *n),
                    DrawNode::New(p) | DrawNode::OnWay(_, _, _, p) => self.to_screen(*p),
                });
            }
            if let Some(cur) = painter.ctx().pointer_latest_pos() {
                let shift = painter.ctx().input(|i| i.modifiers.shift);
                let target = self.draw_target(ds, cur, shift);
                let snap = target.map(|(q, _)| self.to_screen(q)).unwrap_or(cur);
                if let Some(&last) = pts.last() {
                    shapes.extend(Shape::dashed_line(&[last, snap], Stroke::new(1.5, Color32::from_rgb(90, 220, 255)), 6.0, 4.0));
                }
                shapes.push(Shape::circle_stroke(snap, 5.0, Stroke::new(1.5, Color32::from_rgb(90, 220, 255))));
                let world = self.drawn_points(ds);
                if let (Some(&last), Some((q, _))) = (world.last(), target) {
                    let meters = mapache_core::geodesy::distance_deg(mapache_core::geo::unproject(last), mapache_core::geo::unproject(q));
                    let heading = (q.y - last.y).atan2(q.x - last.x);
                    let angle = match world.len() {
                        n if n >= 2 => {
                            let prev = (last.y - world[n - 2].y).atan2(last.x - world[n - 2].x);
                            let turn = (heading - prev).to_degrees().rem_euclid(360.0);
                            format!("{:.0}°", if turn > 180.0 { turn - 360.0 } else { turn })
                        }
                        _ => format!("{:.0}° N", (90.0 - heading.to_degrees()).rem_euclid(360.0)),
                    };
                    let typed = &d.length;
                    let mut text = if typed.is_empty() { format!("{meters:.1} m · {angle}") } else { format!("{typed} m ⏎ · {angle}") };
                    if shift {
                        text.push_str(&format!(" · {} 15°", crate::icons::shortcut("Shift")));
                    }
                    shapes.extend(map_tag(painter, text, None, |_| cur + Vec2::new(14.0, 10.0)));
                }
            }
            for &q in &pts {
                shapes.push(Shape::circle_filled(q, 3.5, Color32::from_rgb(90, 220, 255)));
            }
            shapes.push(Shape::line(pts, Stroke::new(2.5, Color32::from_rgb(90, 220, 255))));
        }
        painter.extend(shapes);
    }

    fn ghost(
        &self,
        shapes: &mut Vec<Shape>,
        ds: &DataSet,
        coords: &FxHashMap<NodeIdx, EastNorth>,
        lists: &FxHashMap<WayIdx, Vec<NodeIdx>>,
        color: Color32,
    ) {
        let pos = |n: NodeIdx| self.to_screen(coords.get(&n).copied().unwrap_or_else(|| ds.coord(n).project()));
        let mut ways: FxHashSet<WayIdx> = lists.keys().copied().collect();
        for &n in coords.keys() {
            ways.extend(ds.ways_of(n));
        }
        if ways.len() + coords.len() > 20_000 {
            return;
        }
        for w in ways {
            let nodes = lists.get(&w).unwrap_or(&ds.way(w).nodes);
            let pts: Vec<Pos2> = nodes.iter().map(|&n| pos(n)).collect();
            shapes.push(Shape::line(pts, Stroke::new(2.0, color)));
        }
        if coords.len() < 3000 {
            for &n in coords.keys() {
                shapes.push(Shape::circle_filled(pos(n), 2.5, color));
            }
        }
    }

    fn draw_before_after(&self, shapes: &mut Vec<Shape>, ba: &BeforeAfter) {
        let at = |p: LatLon| self.to_screen(p.project());
        let cyan = Color32::from_rgb(90, 220, 255);
        let (green, red, orange) = (crate::review::CREATED, crate::review::DELETED, crate::review::MODIFIED);
        let dark = Color32::from_black_alpha(200);
        if ba.before.len() >= 2 {
            let pts: Vec<Pos2> = ba.before.iter().map(|&p| at(p)).collect();
            shapes.extend(Shape::dashed_line(&pts, Stroke::new(2.5, cyan), 6.0, 4.0));
            for &p in &pts {
                shapes.push(Shape::circle_stroke(p, 3.0, Stroke::new(1.5, cyan)));
            }
        }
        for &(from, to) in &ba.moved {
            let (a, b) = (at(from), at(to));
            shapes.push(Shape::line_segment([a, b], Stroke::new(1.5, orange)));
            shapes.push(Shape::circle_stroke(a, 4.0, Stroke::new(1.5, orange)));
            shapes.push(Shape::circle_filled(b, 4.5, dark));
            shapes.push(Shape::circle_filled(b, 3.5, orange));
        }
        for &p in &ba.added {
            let c = at(p);
            shapes.push(Shape::circle_filled(c, 5.5, dark));
            shapes.push(Shape::circle_filled(c, 4.5, green));
        }
        for &p in &ba.removed {
            let c = at(p);
            let s = Stroke::new(2.5, red);
            shapes.push(Shape::line_segment([c - Vec2::splat(5.0), c + Vec2::splat(5.0)], s));
            shapes.push(Shape::line_segment([c + Vec2::new(-5.0, 5.0), c + Vec2::new(5.0, -5.0)], s));
        }
    }

    fn preview(&self, shapes: &mut Vec<Shape>, ds: &DataSet, cmd: &Command) {
        let mut coords = FxHashMap::default();
        let mut lists = FxHashMap::default();
        let mut deleted = Vec::new();
        let mut made = FxHashSet::default();
        for e in &cmd.edits {
            match e {
                Edit::Coord { node, coord } => {
                    coords.insert(*node, coord.project());
                }
                Edit::WayNodes { way, nodes } => {
                    lists.insert(*way, nodes.clone());
                }
                Edit::Flags { prim, flags: f } if f & flags::DELETED != 0 => {
                    if !made.remove(prim) {
                        deleted.push(*prim);
                    }
                }
                Edit::Flags { prim, .. } => {
                    deleted.retain(|p| p != prim);
                    made.insert(*prim);
                }
                _ => {}
            }
        }
        let cyan = Color32::from_rgb(90, 220, 255);
        for &p in &deleted {
            match p {
                Prim::Way(w) => {
                    let pts = self.way_points(ds, w);
                    shapes.extend(Shape::dashed_line(&pts, Stroke::new(2.0, Color32::from_rgb(255, 90, 90)), 5.0, 4.0));
                    lists.remove(&w);
                }
                Prim::Node(n) => {
                    let c = self.screen(ds, n);
                    let s = Stroke::new(2.0, Color32::from_rgb(255, 90, 90));
                    shapes.push(Shape::line_segment([c - Vec2::splat(4.0), c + Vec2::splat(4.0)], s));
                    shapes.push(Shape::line_segment([c + Vec2::new(-4.0, 4.0), c + Vec2::new(4.0, -4.0)], s));
                }
                Prim::Relation(_) => {}
            }
        }
        self.ghost(shapes, ds, &coords, &lists, cyan);
    }
}

fn slide_line(ds: &DataSet, n: NodeIdx, toward: EastNorth) -> Option<(EastNorth, EastNorth)> {
    let mut chords: Vec<(NodeIdx, NodeIdx)> = Vec::new();
    let mut neighbors: Vec<NodeIdx> = Vec::new();
    for w in ds.parent_ways(n) {
        let ns = &ds.way(w).nodes;
        let closed = ds.way(w).is_closed();
        let len = if closed { ns.len() - 1 } else { ns.len() };
        for i in (0..len).filter(|&i| ns[i] == n) {
            let prev = if i > 0 { Some(ns[i - 1]) } else if closed { Some(ns[len - 1]) } else { None };
            let next = if i + 1 < len { Some(ns[i + 1]) } else if closed { Some(ns[0]) } else { None };
            neighbors.extend(prev.into_iter().chain(next).filter(|&m| m != n));
            if let (Some(p), Some(q)) = (prev, next)
                && p != q
            {
                chords.push((p, q));
            }
        }
    }
    neighbors.sort_unstable();
    neighbors.dedup();
    if chords.is_empty() && neighbors.len() == 2 {
        chords.push((neighbors[0], neighbors[1]));
    }
    let len = (toward.x * toward.x + toward.y * toward.y).sqrt();
    let fit = |&(p, q): &(NodeIdx, NodeIdx)| {
        let (a, b) = (ds.coord(p).project(), ds.coord(q).project());
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let l = (dx * dx + dy * dy).sqrt() * len;
        if l < 1e-12 {
            0.0
        } else {
            ((dx * toward.x + dy * toward.y) / l).abs()
        }
    };
    let &(p, q) = chords.iter().max_by(|x, y| fit(x).total_cmp(&fit(y)))?;
    Some((ds.coord(p).project(), ds.coord(q).project()))
}

fn ground_shift(d: Vec2, scale: f64, lat: f64) -> [f64; 2] {
    let (east, north) = mapache_core::geodesy::mercator_scales(lat);
    [f64::from(d.x) * scale * east, -f64::from(d.y) * scale * north]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DragStart {
    Handle,
    Lasso,
    Box,
    Move,
    Pan,
}

fn drag_start(drag_pans: bool, on_object: bool, on_handle: bool, shift: bool, alt: bool) -> DragStart {
    match (on_handle, on_object) {
        (true, _) => DragStart::Handle,
        (false, true) => DragStart::Move,
        (false, false) if alt => DragStart::Lasso,
        (false, false) if shift || !drag_pans => DragStart::Box,
        (false, false) => DragStart::Pan,
    }
}

fn handle_in_corner(a: Pos2, b: Pos2, c: Pos2) -> Option<(Pos2, Vec<Pos2>)> {
    use mapache_core::plane;
    let p = |q: Pos2| [q.x as f64, q.y as f64];
    let r = plane::fillet_radius(p(a), p(b), p(c), CORNER_HANDLE as f64)?;
    if plane::fillet_reach(p(a), p(b), p(c), r)? > a.distance(b).min(c.distance(b)) as f64 {
        return None;
    }
    let arc: Vec<Pos2> = plane::fillet(p(a), p(b), p(c), r, 0.3)?.into_iter().map(|[x, y]| Pos2::new(x as f32, y as f32)).collect();
    Some((arc[arc.len() / 2], arc))
}

fn corner_frame(ds: &DataSet, w: WayIdx, n: NodeIdx) -> Option<(mapache_core::geodesy::Plane, [f64; 2], [f64; 2])> {
    let ring = ds.way(w).ring();
    let k = ring.len();
    let i = ring.iter().position(|&x| x == n)?;
    let plane = mapache_core::geodesy::Plane::new(ds.coord(n));
    let m = |x: NodeIdx| plane.en(ds.coord(x)).xy();
    Some((plane, m(ring[(i + k - 1) % k]), m(ring[(i + 1) % k])))
}

fn round_radius(ds: &DataSet, w: WayIdx, n: NodeIdx, at: LatLon, snap: bool) -> (Option<f64>, bool) {
    use mapache_core::plane;
    let Some((ground, a, c)) = corner_frame(ds, w, n) else { return (None, false) };
    let (Some(u), Some(v)) = (plane::unit(a), plane::unit(c)) else { return (None, false) };
    let Some(bisector) = plane::unit(plane::add(u, v)) else { return (None, false) };
    let d = plane::dot(ground.en(at).xy(), bisector);
    let (Some(mut r), Some(reach)) = (plane::fillet_radius(a, [0.0, 0.0], c, d.max(0.0)), plane::fillet_reach(a, [0.0, 0.0], c, 1.0)) else { return (None, false) };
    let per = if snap { 2.0 } else { 10.0 };
    r = (r * per).round() / per;
    let most = ((plane::len(a).min(plane::len(c)) / reach * 0.999).min(500.0) * 10.0).floor() / 10.0;
    let largest = r >= most;
    let r = r.min(most);
    ((r >= 0.5).then_some(r), largest)
}

fn round_preview(ds: &DataSet, w: WayIdx, n: NodeIdx, r: f64, nodes: Option<u32>) -> Vec<LatLon> {
    use mapache_core::plane;
    let Some((ground, a, c)) = corner_frame(ds, w, n) else { return Vec::new() };
    let arc = match nodes {
        Some(k) => plane::fillet_steps(a, [0.0, 0.0], c, r, k as usize + 1),
        None => plane::fillet(a, [0.0, 0.0], c, r, 0.1),
    };
    let Some(arc) = arc else { return Vec::new() };
    std::iter::once(a).chain(arc).chain(std::iter::once(c)).map(|[x, y]| ground.ll(EastNorth::new(x, y))).collect()
}

fn press_pos(ui: &egui::Ui, response: &egui::Response) -> Option<Pos2> {
    ui.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos())
}

struct Room {
    view: Rect,
    columns: usize,
    rects: Vec<Rect>,
    cells: Vec<Vec<u32>>,
}

impl Room {
    const CELL: f32 = 64.0;

    fn new(view: Rect) -> Self {
        let columns = (view.width() / Self::CELL).ceil().max(1.0) as usize;
        let rows = (view.height() / Self::CELL).ceil().max(1.0) as usize;
        Room { view, columns, rects: Vec::new(), cells: vec![Vec::new(); columns * rows] }
    }

    fn cells_of(&self, r: Rect) -> impl Iterator<Item = usize> + use<> {
        let r = r.intersect(self.view);
        let rows = self.cells.len() / self.columns;
        let at = |v: f32, from: f32, n: usize| (((v - from) / Self::CELL).floor().max(0.0) as usize).min(n - 1);
        let (columns, ok) = (self.columns, r.width() >= 0.0 && r.height() >= 0.0);
        let (x0, x1) = (at(r.left(), self.view.left(), columns), at(r.right(), self.view.left(), columns));
        let (y0, y1) = (at(r.top(), self.view.top(), rows), at(r.bottom(), self.view.top(), rows));
        (y0..=y1).filter(move |_| ok).flat_map(move |y| (x0..=x1).map(move |x| y * columns + x))
    }

    fn push(&mut self, r: Rect) {
        let i = self.rects.len() as u32;
        self.rects.push(r);
        for c in self.cells_of(r) {
            self.cells[c].push(i);
        }
    }

    fn meets(&self, r: Rect) -> bool {
        self.cells_of(r).any(|c| self.cells[c].iter().any(|&i| self.rects[i as usize].intersects(r)))
    }
}

impl Extend<Rect> for Room {
    fn extend<I: IntoIterator<Item = Rect>>(&mut self, rects: I) {
        for r in rects {
            self.push(r);
        }
    }
}

fn label_font(label: &mapache_render::mapcss::Label) -> egui::FontId {
    let family = if label.bold { egui::FontFamily::Name(crate::theme::SEMIBOLD.into()) } else { egui::FontFamily::Proportional };
    egui::FontId::new(label.size, family)
}

pub(crate) fn map_tag(painter: &egui::Painter, text: String, wrap: Option<f32>, at: impl FnOnce(Vec2) -> Pos2) -> [Shape; 2] {
    let font = egui::FontId::proportional(crate::theme::size::SMALL);
    let ink = Color32::from_gray(235);
    let galley = match wrap {
        Some(w) => painter.layout(text, font, ink, w),
        None => painter.layout_no_wrap(text, font, ink),
    };
    let pos = at(galley.size());
    [Shape::rect_filled(Rect::from_min_size(pos, galley.size()).expand2(Vec2::new(6.0, 3.0)), 4.0, Color32::from_black_alpha(180)), Shape::galley(pos, galley, ink)]
}

pub(crate) fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let l2 = ab.length_sq();
    if l2 == 0.0 {
        return (p.distance(a), 0.0);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (p.distance(a + ab * t), t)
}

fn follow_next(ds: &DataSet, a: NodeIdx, b: NodeIdx) -> Option<NodeIdx> {
    ds.parent_ways(b).into_iter().find_map(|w| {
        let closed = ds.way(w).is_closed();
        let ring = ds.way(w).ring();
        let len = ring.len();
        let ib = ring.iter().position(|&n| n == b)?;
        let step = |i: usize, fwd: bool| -> Option<usize> {
            match (fwd, closed) {
                (true, true) => Some((i + 1) % len),
                (false, true) => Some((i + len - 1) % len),
                (true, false) => (i + 1 < len).then_some(i + 1),
                (false, false) => i.checked_sub(1),
            }
        };
        let fwd = if step(ib, false).is_some_and(|i| ring[i] == a) {
            true
        } else if step(ib, true).is_some_and(|i| ring[i] == a) {
            false
        } else {
            return None;
        };
        step(ib, fwd).map(|i| ring[i]).filter(|&n| n != a)
    })
}

pub(crate) fn level(ds: &DataSet, w: WayIdx) -> i32 {
    mapache_core::filter::level(ds, Prim::Way(w))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CrossingPaint {
    Zebra,
    Ladder,
    Lines,
    Dashes,
    Dots,
    Surface,
    Other,
}

pub(crate) fn crossing_paint(crossing: Option<&str>, markings: Option<&str>) -> Option<CrossingPaint> {
    use CrossingPaint::*;
    if matches!(crossing, Some("unmarked" | "no" | "informal")) || markings == Some("no") {
        return None;
    }
    let kind = markings.map(|m| m.split(':').next().unwrap_or(m));
    Some(match kind {
        Some("zebra") => Zebra,
        Some("ladder") => Ladder,
        Some("lines") => Lines,
        Some("dashes") => Dashes,
        Some("dots") => Dots,
        Some("surface") => Surface,
        Some(_) => Other,
        None if crossing == Some("zebra") => Zebra,
        None => Other,
    })
}

pub(crate) fn marked_crossing(ds: &DataSet, n: NodeIdx) -> Option<CrossingPaint> {
    let p = Prim::Node(n);
    let (kind, crossing, markings) = (ds.tag(p, "highway"), mapache_core::highway::crossing_kind(ds, p), ds.tag(p, "crossing:markings"));
    if kind != Some("crossing") && crossing.is_none() && markings.is_none() {
        return None;
    }
    crossing_paint(crossing, markings)
}

pub fn select(ds: &DataSet, prims: &[Prim]) -> ActionCall {
    let ids: Vec<String> = ds.id_strings(prims.iter().copied());
    ActionCall::new("selection.set", json!({ "ids": ids }))
}

fn select_more(ds: &DataSet, prims: &[Prim]) -> ActionCall {
    let ids: Vec<String> = ds.id_strings(prims.iter().copied());
    ActionCall::new("selection.add", json!({ "ids": ids }))
}

fn ask_if_far(meters: f64, limit: Option<f64>, mut call: ActionCall) -> ActionCall {
    if limit.is_some_and(|l| meters > l) {
        call.params["ask_far"] = json!(meters);
    }
    call
}

fn halo_text(painter: &egui::Painter, shapes: &mut Vec<Shape>, label: &mapache_render::mapcss::Label, text: &str, font: &egui::FontId, origin: Pos2, angle: f32) {
    let Some((hc, r)) = label.halo else { return };
    let r = r.clamp(0.5, 3.0);
    let g = painter.layout_no_wrap(text.to_string(), font.clone(), c32(hc));
    for d in [Vec2::new(r, 0.0), Vec2::new(-r, 0.0), Vec2::new(0.0, r), Vec2::new(0.0, -r)] {
        shapes.push(Shape::Text(egui::epaint::TextShape::new(origin + d, g.clone(), c32(hc)).with_angle(angle)));
    }
}

fn chevron(tip: Pos2, dir: Vec2, length: f32, half: f32, stroke: Stroke) -> Shape {
    let (back, n) = (tip - dir * length, Vec2::new(-dir.y, dir.x));
    Shape::line(vec![back + n * half, tip, back - n * half], stroke)
}

fn thinned(mut line: Vec<Pos2>) -> Vec<Pos2> {
    let Some(&end) = line.last() else { return line };
    let mut last: Option<Pos2> = None;
    line.retain(|&p| {
        let keep = last.is_none_or(|l| l.distance_sq(p) >= 1.0);
        if keep {
            last = Some(p);
        }
        keep
    });
    if last != Some(end) {
        line.push(end);
    }
    line
}

fn few_in_focus(filters: &mapache_core::filter::FilterSet, ds: &DataSet) -> bool {
    (1..=FEW_NODES).contains(&filters.focus_size(ds))
}

fn focus_points(ds: &DataSet, only: &[mapache_core::OsmId], view: &mapache_core::BBox) -> Vec<NodeIdx> {
    let mut out = Vec::new();
    let mut add = |n: NodeIdx| {
        if view.contains(ds.coord(n)) {
            out.push(n);
        }
    };
    for &id in only {
        match ds.find(id) {
            Some(Prim::Node(n)) => add(n),
            Some(Prim::Relation(r)) => {
                ds.members_deep(r).into_iter().filter_map(Prim::node).for_each(&mut add);
            }
            _ => {}
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn render_svg(bytes: &[u8], px: u32) -> Option<egui::ColorImage> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let k = px as f32 / size.width().max(size.height()).max(1.0);
    let (w, h) = (((size.width() * k).ceil() as u32).max(1), ((size.height() * k).ceil() as u32).max(1));
    let mut pixmap = tiny_skia::Pixmap::new(w, h)?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(k, k), &mut pixmap.as_mut());
    Some(egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pixmap.data()))
}

const RIGHT_ANGLE_MARK: f32 = 14.0;

const STORED_SLACK_M: f64 = 0.016;

pub fn square_corners(ds: &DataSet, w: WayIdx) -> Vec<usize> {
    let way = ds.way(w);
    let ring = way.ring();
    if !way.is_closed() || ring.len() < 3 {
        return Vec::new();
    }
    let plane = mapache_core::geodesy::Plane::new(BBox::around(ds.placed(ring)).center());
    let ps: Vec<EastNorth> = ring.iter().map(|&n| plane.en(ds.coord(n))).collect();
    let n = ps.len();
    (0..n)
        .filter(|&i| {
            let (v, a, b) = (ps[i], ps[(i + n - 1) % n], ps[(i + 1) % n]);
            let (ax, ay, bx, by) = (a.x - v.x, a.y - v.y, b.x - v.x, b.y - v.y);
            let (la, lb) = (ax.hypot(ay), bx.hypot(by));
            if la == 0.0 || lb == 0.0 {
                return false;
            }
            let off = ((ax * bx + ay * by) / (la * lb)).clamp(-1.0, 1.0).asin().abs();
            off <= STORED_SLACK_M / la + STORED_SLACK_M / lb
        })
        .collect()
}

const SCROLL_GAP: f64 = 0.3;

fn scroll_from_pad(unit: egui::MouseWheelUnit, delta: Vec2, source: egui::MouseWheelSource, going_on: Option<bool>) -> bool {
    match source {
        egui::MouseWheelSource::Trackpad | egui::MouseWheelSource::Momentum => true,
        egui::MouseWheelSource::Wheel => false,
        egui::MouseWheelSource::Unknown => match unit {
            egui::MouseWheelUnit::Point => true,
            egui::MouseWheelUnit::Line | egui::MouseWheelUnit::Page => delta.x != 0.0 || delta.y.fract() != 0.0 || going_on.unwrap_or(false),
        },
    }
}

#[cfg(test)]
mod scroll_tests {
    use super::*;
    use egui::{MouseWheelSource as S, MouseWheelUnit as U};

    #[test]
    fn windows_touchpad_and_wheel_told_apart() {
        assert!(!scroll_from_pad(U::Line, Vec2::new(0.0, 1.0), S::Unknown, None));
        assert!(!scroll_from_pad(U::Line, Vec2::new(0.0, -2.0), S::Unknown, Some(false)));
        assert!(scroll_from_pad(U::Line, Vec2::new(0.0, 0.083), S::Unknown, None));
        assert!(scroll_from_pad(U::Line, Vec2::new(-0.25, 0.0), S::Unknown, None));
        assert!(scroll_from_pad(U::Line, Vec2::new(0.0, 1.0), S::Unknown, Some(true)));
        assert!(scroll_from_pad(U::Point, Vec2::new(0.0, 3.0), S::Unknown, None));
        assert!(!scroll_from_pad(U::Line, Vec2::new(0.0, 0.5), S::Wheel, Some(true)));
        assert!(scroll_from_pad(U::Line, Vec2::new(0.0, 1.0), S::Momentum, None));
    }
}

#[cfg(test)]
mod right_angle_tests {
    use super::*;
    use mapache_core::Meta;

    fn ring(at: LatLon, corners: &[(f64, f64)]) -> (DataSet, WayIdx) {
        let mut ds = DataSet::new();
        let plane = mapache_core::geodesy::Plane::new(at);
        let mut nodes: Vec<NodeIdx> = corners
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| ds.load_node(Meta { id: i as i64 + 1, ..Default::default() }, Default::default(), plane.ll(EastNorth { x, y })))
            .collect();
        nodes.push(nodes[0]);
        let t = ds.make_tags([("building", "yes")]);
        let w = ds.load_way(Meta { id: 1, ..Default::default() }, t, nodes);
        ds.finish_load();
        (ds, w)
    }

    #[test]
    fn square_corners_are_those_of_90_degrees() {
        let at = LatLon::from_degrees(60.17, 24.94);
        let (ds, w) = ring(at, &[(0.0, 0.0), (7.3, 1.1), (6.2, 8.4), (-1.1, 7.3)]);
        assert_eq!(square_corners(&ds, w), [0, 1, 2, 3]);
        let (ds, w) = ring(at, &[(0.0, 0.0), (7.3, 1.1), (6.3, 8.4), (-1.1, 7.3)]);
        assert_eq!(square_corners(&ds, w), [0, 3]);
        let (ds, w) = ring(at, &[(0.0, 0.0), (7.3, 1.1), (6.2, 8.4), (-1.1, 7.4)]);
        assert_eq!(square_corners(&ds, w), [0, 1]);
        let a = 0.5f64.to_radians();
        let (ds, w) = ring(at, &[(0.0, 0.0), (8.0, 0.0), (8.0 + 6.0 * a.sin(), 6.0 * a.cos()), (0.0, 6.0)]);
        assert!(!square_corners(&ds, w).contains(&1));
        let (ds, w) = ring(at, &[(0.0, 0.0), (10.0, 0.0), (5.0, 8.0)]);
        assert!(square_corners(&ds, w).is_empty());
    }
}

#[cfg(test)]
mod slide_tests {
    use super::*;
    use mapache_core::Meta;

    fn data() -> (DataSet, [NodeIdx; 4]) {
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
        let a = node(&mut ds, 1, 0.0, 0.0);
        let n = node(&mut ds, 2, 0.0, 0.001);
        let b = node(&mut ds, 3, 0.0, 0.002);
        let c = node(&mut ds, 4, 0.001, 0.001);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t.clone(), vec![a, n, b]);
        ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, t, vec![n, c]);
        ds.finish_load();
        (ds, [a, n, b, c])
    }

    #[test]
    fn a_junction_node_is_picked() {
        let (ds, [_, n, _, _]) = data();
        let mut m = MapView { rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)), center: ds.coord(n).project(), ..Default::default() };
        for scale in [0.2, 0.5, 1.0, 1.19] {
            m.scale = scale;
            let at = m.screen(&ds, n);
            for d in [Vec2::ZERO, Vec2::new(3.0, 2.0)] {
                assert!(matches!(m.pick(&ds, at + d, &FxHashSet::default()), Some(Hit::Node(x)) if x == n), "scale {scale}, off {d:?}");
            }
            m.prefer = [Prim::Way(ds.find_way(10).unwrap())].into_iter().collect();
            assert!(matches!(m.pick(&ds, at, &FxHashSet::default()), Some(Hit::Node(x)) if x == n), "scale {scale}, way selected");
            m.prefer.clear();
        }
    }

    #[test]
    fn a_click_on_a_fill_takes_the_smallest_area() {
        let mut b = mapache_core::testkit::Builder::new();
        let ring = |b: &mut mapache_core::testkit::Builder, r: f64| {
            let ns: Vec<NodeIdx> = [(-r, -r), (-r, r), (r, r), (r, -r)].iter().map(|&(la, lo)| b.point(la, lo)).collect();
            [ns.clone(), vec![ns[0]]].concat()
        };
        let park = ring(&mut b, 0.004);
        let park = b.way(&park, &[("leisure", "park")]);
        let house = ring(&mut b, 0.0005);
        let house = b.way(&house, &[("building", "yes")]);
        let shift = |b: &mut mapache_core::testkit::Builder, r: f64| {
            let ns: Vec<NodeIdx> = [(-r, -r), (-r, r), (r, r), (r, -r)].iter().map(|&(la, lo)| b.point(la, 0.01 + lo)).collect();
            [ns.clone(), vec![ns[0]]].concat()
        };
        let (outer, inner) = (shift(&mut b, 0.004), shift(&mut b, 0.001));
        let (outer, inner) = (b.way(&outer, &[]), b.way(&inner, &[]));
        let mp = b.rel(&[(Prim::Way(outer), "outer"), (Prim::Way(inner), "inner")], &[("type", "multipolygon"), ("landuse", "grass")]);
        let ds = b.done();
        let m = MapView { rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)), center: LatLon::from_degrees(0.0, 0.005).project(), scale: 2.0, ..Default::default() };
        let at = |lat: f64, lon: f64| m.to_screen(LatLon::from_degrees(lat, lon).project());
        assert_eq!(m.area_at(&ds, at(0.0, 0.0)), Some(Prim::Way(house)));
        assert_eq!(m.area_at(&ds, at(0.002, 0.002)), Some(Prim::Way(park)));
        assert_eq!(m.area_at(&ds, at(0.0025, 0.0125)), Some(Prim::Relation(mp)));
        assert_eq!(m.area_at(&ds, at(0.0, 0.01)), None, "the hole, an untagged ring");
        assert_eq!(m.area_at(&ds, at(0.0, 0.005)), None);
    }

    #[test]
    fn a_far_drag_is_asked_about_before_it_is_applied() {
        let call = ActionCall::new("edit.set_coords", json!({ "coords": {} }));
        let limit = Some(FAR_DRAG_M);
        assert!(ask_if_far(FAR_DRAG_M - 1.0, limit, call.clone()).params.get("ask_far").is_none());
        assert_eq!(ask_if_far(250.0, limit, call.clone()).params["ask_far"], json!(250.0));
        assert!(ask_if_far(250.0, None, call).params.get("ask_far").is_none(), "turned off");
    }

    #[test]
    fn a_thinned_line_keeps_its_ends() {
        let p = |x: f32| egui::pos2(x, 0.0);
        assert_eq!(thinned([0.0, 0.3, 0.9, 1.2, 5.0, 5.4].map(p).to_vec()), [0.0, 1.2, 5.0, 5.4].map(p));
        assert_eq!(thinned([0.0, 0.2].map(p).to_vec()), [0.0, 0.2].map(p));
        assert_eq!(thinned(Vec::new()), []);
    }

    #[test]
    fn the_selection_set_is_built_only_when_the_selection_changes() {
        let mut m = MapView::default();
        let sel: Vec<Prim> = (0..1000).map(|i| Prim::Node(NodeIdx(i))).collect();
        assert!(m.sync_prefer(&sel, 1));
        assert!(!m.sync_prefer(&sel, 1));
        assert_eq!(m.prefer.len(), 1000);
        let mut other = sel.clone();
        other[500] = Prim::Way(WayIdx(3));
        assert!(m.sync_prefer(&other, 2));
        assert!(m.prefer.contains(&Prim::Way(WayIdx(3))) && !m.prefer.contains(&Prim::Node(NodeIdx(500))));
        assert!(m.sync_prefer(&[], 3) && m.prefer.is_empty());
    }

    #[test]
    fn a_box_past_the_world_ends_at_its_edges() {
        let mut m = MapView { rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 800.0)), scale: 200_000.0, ..Default::default() };
        m.center = EastNorth::default();
        let b = m.screen_bbox(Pos2::ZERO, Pos2::new(1000.0, 800.0));
        let swne = b.swne();
        assert_eq!((swne[1], swne[3]), (-180.0, 180.0));
        assert!(swne[0] >= -90.0 && swne[2] <= 90.0, "{swne:?}");
        assert!(mapache_tools::bbox(&json!(swne)).is_ok());
    }

    #[test]
    fn imagery_dragged_goes_with_the_pointer() {
        for lat in [0.0, 40.0, -65.0] {
            let [east, north] = ground_shift(Vec2::new(100.0, 50.0), 2.0, lat);
            let (e, n) = mapache_core::geodesy::mercator_scales(lat);
            assert!((east / e - 200.0).abs() < 1e-9 && (north / n + 100.0).abs() < 1e-9, "{lat}: {east} {north}");
        }
        assert!((ground_shift(Vec2::new(100.0, 0.0), 1.0, 60.0)[0] - 50.0).abs() < 0.5);
    }

    #[test]
    fn what_a_left_drag_does() {
        use DragStart::*;
        for pans in [false, true] {
            assert_eq!(drag_start(pans, false, false, true, false), Box, "shift, pans {pans}");
            assert_eq!(drag_start(pans, false, false, false, true), Lasso, "alt, pans {pans}");
            for (shift, alt) in [(false, false), (true, false), (false, true)] {
                assert_eq!(drag_start(pans, true, false, shift, alt), Move, "object, pans {pans}");
            }
            assert_eq!(drag_start(pans, true, true, false, false), Handle);
            assert_eq!(drag_start(pans, false, true, false, true), Handle);
        }
        assert_eq!(drag_start(false, false, false, false, false), Box);
        assert_eq!(drag_start(true, false, false, false, false), Pan);
    }

    #[test]
    fn a_corner_handle_sits_inside_it_with_room_for_its_arc() {
        let (a, b, c) = (Pos2::new(0.0, -100.0), Pos2::new(0.0, 0.0), Pos2::new(100.0, 0.0));
        let (at, arc) = handle_in_corner(a, b, c).unwrap();
        assert!((at.distance(b) - CORNER_HANDLE).abs() < 1e-3 && (at.x - -at.y).abs() < 1e-3, "{at:?}");
        assert!(arc[0].x.abs() < 1e-3 && arc[arc.len() - 1].y.abs() < 1e-3);
        assert!(handle_in_corner(Pos2::new(0.0, -40.0), b, Pos2::new(40.0, 0.0)).is_none());
        assert!(handle_in_corner(Pos2::new(-100.0, 1.0), b, c).is_none());
    }

    #[test]
    fn a_dragged_corner_handle_asks_for_the_radius_of_its_arc() {
        let mut b = mapache_core::testkit::Builder::new();
        let (dlat, dlon) = (20.0 / 110_574.0, 20.0 / 111_319.5);
        let (a, k, c) = (b.point(dlat, 0.0), b.point(0.0, 0.0), b.point(0.0, dlon));
        let w = b.way(&[a, k, c], &[]);
        let ds = b.done();
        let ground = mapache_core::geodesy::Plane::new(ds.coord(k));
        let at = |d: f64| ground.ll(EastNorth::new(d / 2f64.sqrt(), d / 2f64.sqrt()));
        let (r, largest) = round_radius(&ds, w, k, at(2.0), false);
        assert!(r == Some(4.8) && !largest, "{r:?}");
        assert_eq!(round_radius(&ds, w, k, at(2.0), true).0, Some(5.0));
        let (r, largest) = round_radius(&ds, w, k, at(50.0), false);
        assert!(largest && r == Some(19.9), "{r:?}");
        assert_eq!(round_radius(&ds, w, k, at(-3.0), false), (None, false));
        let line = round_preview(&ds, w, k, 5.0, None);
        assert!(line.len() > 4 && line[0] == ds.coord(a));
        assert_eq!(round_preview(&ds, w, k, 5.0, Some(3)).len(), 7);
    }

    #[test]
    fn crossings_painted_by_their_markings() {
        use CrossingPaint::*;
        let paint = |c: Option<&str>, m: Option<&str>| crossing_paint(c, m);
        assert_eq!(paint(Some("marked"), Some("zebra")), Some(Zebra));
        assert_eq!(paint(Some("marked"), Some("zebra:double")), Some(Zebra));
        assert_eq!(paint(Some("marked"), Some("ladder")), Some(Ladder));
        assert_eq!(paint(Some("marked"), Some("ladder:skewed")), Some(Ladder));
        assert_eq!(paint(None, Some("lines")), Some(Lines));
        assert_eq!(paint(None, Some("dashes")), Some(Dashes));
        assert_eq!(paint(None, Some("dots")), Some(Dots));
        assert_eq!(paint(None, Some("surface")), Some(Surface));
        assert_eq!(paint(Some("marked"), Some("yes")), Some(Other));
        assert_eq!(paint(Some("marked"), None), Some(Other));
        assert_eq!(paint(Some("zebra"), None), Some(Zebra));
        assert_eq!(paint(Some("unmarked"), None), None);
        assert_eq!(paint(Some("marked"), Some("no")), None);
    }

    #[test]
    fn drawing_stops_when_the_extended_way_is_undone() {
        let (mut ds, [_, n, _, _]) = data();
        let w = ds.find_way(11).unwrap();
        let mut m = MapView { drawing: Some(Drawing { extend: Some((w, false)), nodes: vec![DrawNode::New(EastNorth::new(0.0, 0.0))], length: String::new() }), ..Default::default() };
        m.drop_stale_drawing(&ds);
        assert!(m.drawing.is_some());
        ds.apply_all(vec![Edit::WayNodes { way: w, nodes: vec![] }]);
        m.drop_stale_drawing(&ds);
        assert!(m.drawing.is_none());
        m.drawing = Some(Drawing { extend: None, nodes: vec![DrawNode::Existing(n)], length: String::new() });
        ds.apply_all(vec![ds.delete_edit(Prim::Node(n))]);
        m.drop_stale_drawing(&ds);
        assert!(m.drawing.is_none());
    }

    #[test]
    fn slides_between_its_neighbors_on_the_way_it_is_inside() {
        let (ds, [a, n, b, _]) = data();
        let (p, q) = slide_line(&ds, n, EastNorth::new(0.1, 1.0)).unwrap();
        let ends = [ds.coord(a).project(), ds.coord(b).project()];
        assert!(ends.contains(&p) && ends.contains(&q));
    }

    #[test]
    fn two_ways_end_to_end_slide_between_both_neighbors() {
        let (ds, [_, _, _, c]) = data();
        let mut ds = ds;
        assert!(slide_line(&ds, c, EastNorth::new(1.0, 0.0)).is_none());
        let d = ds.load_node(Meta { id: 5, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.002, 0.001));
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 12, version: 1, ..Default::default() }, t, vec![c, d]);
        ds.finish_load();
        assert!(slide_line(&ds, c, EastNorth::new(0.0, 1.0)).is_some());
    }
}

#[cfg(test)]
mod follow_tests {
    use super::*;
    use mapache_core::Meta;

    #[test]
    fn follow_line_goes_on_along_the_way() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let n: Vec<NodeIdx> = (0..5).map(|i| ds.load_node(m(i + 1), Default::default(), LatLon::from_degrees(0.0, i as f64 * 0.001))).collect();
        ds.load_way(m(10), Default::default(), vec![n[0], n[1], n[2], n[3]]);
        let r: Vec<NodeIdx> = (0..3).map(|i| ds.load_node(m(i + 20), Default::default(), LatLon::from_degrees(0.001 * (i + 1) as f64, 0.003))).collect();
        ds.load_way(m(11), Default::default(), vec![n[3], r[0], r[1], r[2], n[3]]);
        ds.finish_load();
        assert_eq!(follow_next(&ds, n[0], n[1]), Some(n[2]));
        assert_eq!(follow_next(&ds, n[2], n[1]), Some(n[0]), "backwards too");
        assert_eq!(follow_next(&ds, n[2], n[3]), None, "the open way ends there");
        assert_eq!(follow_next(&ds, r[1], r[2]), Some(n[3]), "around the ring");
        assert_eq!(follow_next(&ds, r[2], n[3]), Some(r[0]));
        assert_eq!(follow_next(&ds, n[0], n[2]), None, "not consecutive");
    }
}

pub fn photo_color(source: &str) -> Color32 {
    match source {
        "Mapillary" => Color32::from_rgb(0x05, 0xcb, 0x63),
        "Local" => Color32::from_rgb(0xb0, 0x6b, 0xff),
        _ => Color32::from_rgb(0xff, 0x8a, 0x1f),
    }
}

fn modifiers_hook() -> egui::Modifiers {
    static KEYS: std::sync::OnceLock<egui::Modifiers> = std::sync::OnceLock::new();
    *KEYS.get_or_init(|| match std::env::var("MAPACHE_MODIFIERS").as_deref() {
        Ok("alt") => egui::Modifiers::ALT,
        Ok("command") => egui::Modifiers::COMMAND,
        _ => egui::Modifiers::NONE,
    })
}

fn pointer_hook() -> Option<LatLon> {
    static AT: std::sync::OnceLock<Option<LatLon>> = std::sync::OnceLock::new();
    *AT.get_or_init(|| {
        let [lat, lon] = crate::debug::numbers(&std::env::var("MAPACHE_POINTER").ok()?)?;
        Some(LatLon::from_degrees(lat, lon))
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeforeAfter {
    pub before: Vec<LatLon>,
    pub added: Vec<LatLon>,
    pub removed: Vec<LatLon>,
    pub moved: Vec<(LatLon, LatLon)>,
}

#[cfg(test)]
mod lanes_zoom_tests {
    use super::*;

    #[test]
    fn lanes_drawn_from_as_set() {
        assert_eq!(lanes_scale(""), LANES_SCALE);
        assert_eq!(lanes_scale("closer"), 0.5);
        assert_eq!(lanes_scale("farther"), 2.0);
        assert_eq!(lanes_scale("nearest"), LANES_SCALE);
    }
}

#[cfg(test)]
mod area_cells_tests {
    use super::*;

    #[test]
    fn cells_cover_what_the_areas_do() {
        let mut ds = DataSet::new();
        for i in 0..30 {
            for j in 0..30 {
                let (lat, lon) = (j as f64 * 0.001, i as f64 * 0.001);
                ds.bounds.push(BBox::around([LatLon::from_degrees(lat, lon), LatLon::from_degrees(lat + 0.0007, lon + 0.0006)]));
            }
        }
        ds.bounds.push(BBox::around([LatLon::from_degrees(0.004, -0.01), LatLon::from_degrees(0.0055, 0.05)]));
        ds.bounds.push(BBox::around([LatLon::from_degrees(0.0101, 0.0101), LatLon::from_degrees(0.02, 0.02)]));
        assert!(ds.bounds.len() > 500, "more than the old limit");
        let m = MapView { rect: Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(400.0, 300.0)), center: LatLon::from_degrees(0.008, 0.011).project(), scale: 6.0, ..Default::default() };
        let areas: Vec<Rect> = ds.bounds.iter().map(|b| m.bbox_rect(b)).map(|r| Rect::from_min_max(r.min.round(), r.max.round())).collect();
        let n = areas.iter().filter(|r| r.intersects(m.rect)).count(); assert!(n > 100, "many in view: {n}");
        let (inside, outside) = (m.area_cells(&ds, true), m.area_cells(&ds, false));
        assert!(!inside.is_empty() && !outside.is_empty());
        let mut y = m.rect.top() + 0.5;
        while y < m.rect.bottom() {
            let mut x = m.rect.left() + 0.5;
            while x < m.rect.right() {
                let p = Pos2::new(x, y);
                let want = areas.iter().any(|r| r.contains(p));
                let (i, o) = (inside.iter().filter(|r| r.contains(p)).count(), outside.iter().filter(|r| r.contains(p)).count());
                assert_eq!((i, o), if want { (1, 0) } else { (0, 1) }, "at {p:?}");
                x += 3.0;
            }
            y += 3.0;
        }
    }
}

#[cfg(test)]
mod veil_tests {
    use super::*;
    use mapache_core::{Meta, Tags};

    #[test]
    fn data_without_areas_is_veiled_where_it_is() {
        let mut ds = DataSet::new();
        for (i, (lat, lon)) in [(0.001, 0.001), (0.003, 0.004)].into_iter().enumerate() {
            ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(lat, lon));
        }
        let m = MapView { rect: Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(400.0, 300.0)), center: LatLon::from_degrees(0.002, 0.0025).project(), scale: 6.0, ..Default::default() };
        let l = mapache_editor::Layer::new("file", ds, None);
        assert!(l.ds.bounds.is_empty() && m.area_cells(&l.ds, true).is_empty(), "no areas: nothing downloaded");
        let want = m.bbox_rect(&l.ds.data_bbox());
        let veil = m.veil_cells(&l);
        assert_eq!(veil.len(), 1);
        assert!((veil[0].center() - want.center()).length() < 1.0 && (veil[0].size() - want.size()).length() < 2.0, "{veil:?} vs {want:?}");
        let mut l = l;
        l.ds.bounds.push(BBox::around([LatLon::from_degrees(0.0, 0.0), LatLon::from_degrees(0.0005, 0.0005)]));
        assert_eq!(m.veil_cells(&l), m.area_cells(&l.ds, true), "with areas, only the areas");
    }
}

#[cfg(test)]
mod style_texture_tests {
    use super::*;

    fn style(fill: &str) -> std::sync::Arc<mapache_render::mapcss::Style> {
        let svg = format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="{fill}"/></svg>"#);
        let images = [("icons/x.svg".to_string(), svg.into_bytes())].into_iter().collect();
        std::sync::Arc::new(mapache_render::mapcss::Style::parse("node { icon-image: \"icons/x.svg\"; }").unwrap().with_images(images))
    }

    #[test]
    fn a_points_style_icon_follows_rules_and_styles() {
        use mapache_core::Meta;
        let ctx = egui::Context::default();
        let mut ds = DataSet::new();
        let shop = ds.make_tags([("shop", "bakery")]);
        ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, shop, LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let l = mapache_editor::Layer::new("data", ds, None);
        let editor = Editor::new();
        let mut m = MapView { rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)), center: LatLon::from_degrees(0.0, 0.0).project(), scale: 1.0, ..Default::default() };
        m.poi.on = true;
        let painter = egui::Painter::new(ctx.clone(), egui::LayerId::background(), m.rect);
        let shown = |m: &MapView| {
            m.poi_shapes(&painter, &editor, &l, &[]).0.iter().find_map(|s| match s {
                Shape::Mesh(mesh) => Some(mesh.texture_id),
                _ => None,
            })
        };
        m.look.style = style("red");
        let red = m.style_image(&ctx, "icons/x.svg").map(|t| t.id());
        assert!(red.is_some());
        assert_eq!(shown(&m), red);
        assert_eq!(shown(&m), red, "the same next frame");
        m.look.style = style("blue");
        let blue = m.style_image(&ctx, "icons/x.svg").map(|t| t.id());
        assert_eq!(shown(&m), blue, "another style: its own");
        m.poi.rules = vec![(mapache_core::query::Query::parse("shop").unwrap(), String::new())];
        m.poi.version += 1;
        assert_eq!(shown(&m), None, "the rule decides");
        m.poi.rules.clear();
        m.poi.version += 1;
        assert_eq!(shown(&m), blue);
    }

    #[test]
    fn an_icon_is_the_style_in_use() {
        let ctx = egui::Context::default();
        let mut m = MapView::default();
        let id = |m: &MapView| m.style_image(&ctx, "icons/x.svg").map(|t| t.id());
        m.look.style = style("red");
        let red = id(&m);
        assert!(red.is_some());
        assert_eq!(id(&m), red, "made once");
        m.look.style = style("blue");
        let blue = id(&m);
        assert!(blue.is_some() && blue != red, "not the other style's");
        let mut again = (*m.look.style).clone();
        again.title = "renamed".into();
        m.look.style = std::sync::Arc::new(again);
        assert_eq!(id(&m), blue);
    }
}

#[cfg(test)]
mod room_tests {
    use super::*;

    #[test]
    fn the_grid_meets_what_every_box_meets() {
        let view = Rect::from_min_size(egui::pos2(10.0, 20.0), Vec2::new(1000.0, 700.0));
        let mut seed = 7u64;
        let mut rnd = |n: f32| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f32 / (1u64 << 31) as f32 * n
        };
        let (mut room, mut all) = (Room::new(view), Vec::new());
        room.extend([Rect::NOTHING]);
        for i in 0..3000 {
            let size = if i % 50 == 0 { rnd(400.0) } else { rnd(30.0) };
            let r = Rect::from_min_size(egui::pos2(rnd(1300.0) - 150.0, rnd(1000.0) - 150.0), Vec2::new(size, rnd(20.0)));
            if view.contains_rect(r) {
                assert_eq!(room.meets(r), all.iter().any(|a: &Rect| a.intersects(r)), "{r:?}");
            }
            if i % 3 == 0 {
                room.push(r);
                all.push(r);
            }
        }
        let mut room = Room::new(view);
        room.push(Rect::from_min_max(egui::pos2(50.0, 50.0), egui::pos2(74.0, 60.0)));
        assert!(room.meets(Rect::from_min_max(egui::pos2(74.0, 55.0), egui::pos2(90.0, 58.0))));
        assert!(!room.meets(Rect::from_min_max(egui::pos2(74.5, 55.0), egui::pos2(90.0, 58.0))));
    }
}

#[cfg(test)]
mod cap_tests {
    use super::*;
    use mapache_core::Meta;

    #[test]
    fn a_cap_keeps_the_middle() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let nodes: Vec<NodeIdx> = (0..10).rev().map(|i| ds.load_node(m(i + 1), Default::default(), LatLon::from_degrees(0.0, i as f64 * 0.001))).collect();
        ds.finish_load();
        let view = MapView { rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)), center: LatLon::from_degrees(0.0, 0.0).project(), scale: 1.0, ..Default::default() };
        let kept = view.nodes_to_draw(&ds, nodes.clone(), 3, |n| ds.node(n).meta.id % 2 == 1);
        let ids: Vec<i64> = kept.iter().map(|&n| ds.node(n).meta.id).collect();
        assert_eq!(ids, vec![1, 3, 5], "the three nearest of those wanted");
        assert_eq!(view.nodes_to_draw(&ds, nodes, 20, |_| true).len(), 10, "under the cap: all, as they came");
    }

    #[test]
    fn the_ways_in_view_follow_edits_and_the_view() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let a = ds.load_node(m(1), Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Default::default(), LatLon::from_degrees(0.0, 0.001));
        let w = ds.load_way(m(3), Default::default(), vec![a, b]);
        ds.finish_load();
        let mut l = mapache_editor::Layer::new("data", ds, None);
        let mut view = MapView { rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)), center: LatLon::from_degrees(0.0, 0.0).project(), scale: 1.0, ..Default::default() };
        let first = view.ways_in_view(&l);
        assert_eq!(&*first, [w]);
        assert!(std::sync::Arc::ptr_eq(&first, &view.ways_in_view(&l)), "once while nothing changes");
        let back = l.ds.apply_all(vec![l.ds.delete_edit(Prim::Way(w))]);
        assert!(view.ways_in_view(&l).is_empty(), "an edit looks again");
        l.ds.apply_all(back);
        assert_eq!(&*view.ways_in_view(&l), [w]);
        view.center = LatLon::from_degrees(10.0, 10.0).project();
        assert!(view.ways_in_view(&l).is_empty(), "so does moving the map");
    }
}
