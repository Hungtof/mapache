use std::collections::BTreeSet;

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use mapache_core::LatLon;
use mapache_editor::ActionCall;
use mapache_mod_shapes::ops::{self, Axis};
use mapache_mod_shapes::{Design, Ring, Shape, Vertex};
use serde_json::json;

use crate::i18n::{tr, trf};
use crate::icons;
use crate::theme::{size, space};

struct Photo {
    name: String,
    texture: egui::TextureHandle,
    aspect: f64,
    center: [f64; 2],
    width: f64,
    turn: f64,
    opacity: f32,
}

impl Photo {
    fn calibrate(&mut self, a: [f64; 2], b: [f64; 2], metres: f64, level: bool) {
        let now = (b[0] - a[0]).hypot(b[1] - a[1]);
        if now < 1e-9 || !metres.is_finite() || metres <= 0.0 {
            return;
        }
        let k = metres / now;
        self.width *= k;
        self.center = [a[0] + (self.center[0] - a[0]) * k, a[1] + (self.center[1] - a[1]) * k];
        if level {
            let t = -(b[1] - a[1]).atan2(b[0] - a[0]);
            let (s, c) = t.sin_cos();
            let (x, y) = (self.center[0] - a[0], self.center[1] - a[1]);
            self.center = [a[0] + x * c - y * s, a[1] + x * s + y * c];
            self.turn += t.to_degrees();
        }
    }
}

#[derive(Clone)]
struct Snapshot {
    design: Design,
    hidden: Vec<bool>,
    frame: Option<(LatLon, f64)>,
    rotation: f64,
}

fn tool_tip(ui: &mut egui::Ui, name: &str, what: &str) {
    ui.set_max_width(crate::ui::width::INPUT_MD);
    ui.label(RichText::new(name).strong());
    ui.label(what);
}

const PANEL_GAP: f32 = space::S;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Panel {
    NewShape,
    Shapes,
    Shape,
    Vertices,
    Axes,
    Grid,
    Background,
    Place,
}

impl Panel {
    const ALL: [Panel; 8] = [Panel::NewShape, Panel::Shapes, Panel::Shape, Panel::Vertices, Panel::Axes, Panel::Grid, Panel::Background, Panel::Place];
    const PREF: &str = "shapes_panels";

    fn id(self) -> &'static str {
        match self {
            Panel::NewShape => "new_shape",
            Panel::Shapes => "shapes",
            Panel::Shape => "shape",
            Panel::Vertices => "vertices",
            Panel::Axes => "axes",
            Panel::Grid => "grid",
            Panel::Background => "background",
            Panel::Place => "place",
        }
    }

    fn order() -> Vec<Panel> {
        let saved: Vec<String> = crate::ui::state::pref(Self::PREF).unwrap_or_default();
        let mut order: Vec<Panel> = saved.iter().filter_map(|id| Self::ALL.into_iter().find(|p| p.id() == id)).collect();
        order.dedup();
        order.extend(Self::ALL.into_iter().filter(|p| !saved.iter().any(|id| id == p.id())));
        order
    }

    fn reorder(mut order: Vec<Panel>, moved: Panel, before: Option<Panel>) -> Vec<Panel> {
        order.retain(|&p| p != moved);
        let at = before.and_then(|b| order.iter().position(|&p| p == b)).unwrap_or(order.len());
        order.insert(at, moved);
        order
    }
}

struct NumberPairs {
    name_w: f32,
    field: f32,
}

impl NumberPairs {
    fn new(ui: &egui::Ui, names: &[&str], values: &[String], reserve: f32) -> Self {
        let sp = ui.spacing().item_spacing.x;
        let name_w = names.iter().map(|t| egui::WidgetText::from(*t).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x).fold(0.0, f32::max);
        let needs = values.iter().map(|t| crate::theme::Number::<f64>::width_for(ui, t)).fold(0.0, f32::max);
        let field = ((ui.available_width() - 2.0 * (name_w + sp) - space::L - reserve) / 2.0).max(needs);
        NumberPairs { name_w, field }
    }

    fn name(&self, ui: &mut egui::Ui, t: &str) -> egui::Response {
        ui.allocate_ui_with_layout(Vec2::new(self.name_w, crate::theme::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_width(self.name_w);
            ui.label(t)
        })
        .inner
    }

    fn gap(ui: &mut egui::Ui) {
        ui.add_space(space::L - ui.spacing().item_spacing.x);
    }
}

fn on_map(design: &Design, at: LatLon, rotation: f64) -> Vec<Vec<LatLon>> {
    design.shapes.iter().flat_map(|s| &s.rings).map(|r| r.pts.iter().map(|&p| mapache_mod_shapes::place::to_map(at, rotation, p)).collect()).collect()
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum EditTool {
    Level,
    Plumb,
    SpreadAcross,
    SpreadUp,
    MirrorLeftRight,
    MirrorTopBottom,
    Delete,
}

impl EditTool {
    const GROUPS: [&'static [EditTool]; 3] = [
        &[EditTool::Level, EditTool::Plumb, EditTool::SpreadAcross, EditTool::SpreadUp],
        &[EditTool::MirrorLeftRight, EditTool::MirrorTopBottom],
        &[EditTool::Delete],
    ];

    fn icon(self) -> &'static str {
        match self {
            EditTool::Level => "align-center-horizontal",
            EditTool::Plumb => "align-center-vertical",
            EditTool::SpreadAcross => "move-horizontal",
            EditTool::SpreadUp => "move-vertical",
            EditTool::MirrorLeftRight => "flip-vertical-2",
            EditTool::MirrorTopBottom => "flip-horizontal-2",
            EditTool::Delete => "trash-2",
        }
    }

    fn name(self) -> &'static str {
        match self {
            EditTool::Level => tr("Level"),
            EditTool::Plumb => tr("Plumb"),
            EditTool::SpreadAcross => tr("Spread across"),
            EditTool::SpreadUp => tr("Spread up"),
            EditTool::MirrorLeftRight => tr("Mirror left–right"),
            EditTool::MirrorTopBottom => tr("Mirror top–bottom"),
            EditTool::Delete => tr("Delete vertices"),
        }
    }

    fn what(self) -> &'static str {
        match self {
            EditTool::Level => tr("Line the selected vertices up level (the same y)"),
            EditTool::Plumb => tr("Line the selected vertices up plumb (the same x)"),
            EditTool::SpreadAcross => tr("Spread the selected vertices evenly left to right"),
            EditTool::SpreadUp => tr("Spread the selected vertices evenly bottom to top"),
            EditTool::MirrorLeftRight => tr("Flip the shape picked left–right, in place, over the plumb line through its anchor (the point picked beside X and Y)"),
            EditTool::MirrorTopBottom => tr("Flip the shape picked top–bottom, in place, over the level line through its anchor (the point picked beside X and Y)"),
            EditTool::Delete => tr("A ring keeps three at least"),
        }
    }
}

type Pairs = (Vec<(Vertex, Vertex)>, Axis, f64);

const GRID_STEPS: std::ops::RangeInclusive<f64> = 0.1..=5.0;
const UNDO: usize = 200;
const GRID_MIN_PT: f64 = 6.0;
const NEAR_PT: f32 = 11.0;
const SIDE_W: f32 = 330.0;

pub struct ShapesWindow {
    pub open: bool,
    design: Design,
    sel: BTreeSet<Vertex>,
    drawing: Option<(usize, usize)>,
    active: usize,
    grid: f64,
    snap: bool,
    center: [f64; 2],
    zoom: f64,
    fit: bool,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    drag: Option<(Vec<(Vertex, [f64; 2])>, Vertex, Option<Pairs>, bool)>,
    symmetry: Option<Axis>,
    dims: bool,
    tweaking: Option<egui::Id>,
    rect: [f64; 2],
    poly: (usize, f64),
    rotation: f64,
    anchor: (u8, u8),
    lock: bool,
    turned: f64,
    slant: f64,
    shown_for: Option<usize>,
    pivot: Option<[f64; 2]>,
    frame: Option<(LatLon, f64)>,
    pub want_click: bool,
    pub map_preview: Vec<Vec<LatLon>>,
    shown_at: Option<Rect>,
    maximized: bool,
    pub room: Rect,
    bg_imagery: bool,
    bg_opacity: f32,
    bg_frame: Option<(LatLon, f64)>,
    photo: Option<Photo>,
    photo_error: Option<String>,
    hidden: Vec<bool>,
    strip_hover: Option<EditTool>,
    anchor_hover: bool,
    moving: Option<Panel>,
    calib: Option<(Option<[f64; 2]>, Option<[f64; 2]>)>,
    calib_m: f64,
    calib_level: bool,
    scroll_top: bool,
    side_w: f32,
}

impl Default for ShapesWindow {
    fn default() -> Self {
        ShapesWindow {
            open: false,
            design: Design::default(),
            sel: BTreeSet::new(),
            drawing: None,
            active: 0,
            grid: 1.0,
            snap: true,
            center: [0.0, 0.0],
            zoom: 20.0,
            fit: true,
            undo: Vec::new(),
            redo: Vec::new(),
            drag: None,
            symmetry: None,
            dims: true,
            tweaking: None,
            rect: [10.0, 6.0],
            poly: (6, 4.0),
            rotation: 0.0,
            anchor: (0, 2),
            lock: false,
            turned: 0.0,
            slant: 0.0,
            shown_for: None,
            pivot: None,
            frame: None,
            want_click: false,
            map_preview: Vec::new(),
            shown_at: None,
            maximized: false,
            room: Rect::NOTHING,
            bg_imagery: std::env::var_os("MAPACHE_SHAPES_IMAGERY").is_some(),
            bg_opacity: 0.8,
            bg_frame: None,
            photo: None,
            photo_error: None,
            hidden: Vec::new(),
            strip_hover: None,
            moving: None,
            anchor_hover: false,
            calib: None,
            calib_m: 10.0,
            calib_level: false,
            scroll_top: false,
            side_w: SIDE_W,
        }
    }
}

impl ShapesWindow {
    pub fn show_design(&mut self, design: Option<Design>, frame: Option<(LatLon, f64)>) {
        let same = |d: &Design| frame.is_some() && d.shapes.iter().map(|s| s.source.clone()).collect::<Option<Vec<_>>>().is_some_and(|s| s == self.sources());
        if !self.open || design.as_ref().is_some_and(|d| !same(d)) {
            self.start_fresh();
        }
        self.open = true;
        if design.is_some() || frame.is_some() {
            self.undo.clear();
            self.redo.clear();
            self.frame = frame;
        }
        if let Some(d) = design {
            self.design = d;
            self.hidden.clear();
            self.sel.clear();
            self.drawing = None;
            self.active = 0;
            self.fit = true;
        }
    }

    fn start_fresh(&mut self) {
        let old = std::mem::take(self);
        *self = ShapesWindow {
            grid: old.grid,
            snap: old.snap,
            dims: old.dims,
            rect: old.rect,
            poly: old.poly,
            anchor: old.anchor,
            lock: old.lock,
            shown_at: old.shown_at,
            maximized: old.maximized,
            room: old.room,
            bg_imagery: old.bg_imagery,
            bg_opacity: old.bg_opacity,
            scroll_top: true,
            ..Default::default()
        };
    }

    fn centred(&self) -> Design {
        let mut d = self.design.clone();
        if let Some(b) = ops::bounds(&d) {
            let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
            for s in &mut d.shapes {
                for r in &mut s.rings {
                    r.pts.iter_mut().for_each(|p| *p = [p[0] - cx, p[1] - cy]);
                }
            }
        }
        d
    }

    pub fn place_call(&self, at: LatLon) -> ActionCall {
        ActionCall::new("tool.shape_place", json!({ "design": self.centred(), "at": [at.lat(), at.lon()], "rotation": self.rotation }))
    }

    pub fn centred_on_map(&self, at: LatLon) -> Vec<Vec<LatLon>> {
        on_map(&self.centred(), at, self.rotation)
    }

    fn change(&mut self, f: impl FnOnce(&mut Self)) {
        self.undo.push(self.snapshot());
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
        self.redo.clear();
        f(self);
        self.active = self.active.min(self.design.shapes.len().saturating_sub(1));
    }

    fn grid_shown(&self) -> f64 {
        let mut step = self.grid;
        while step * self.zoom < GRID_MIN_PT {
            step *= 5.0;
        }
        (step * 1000.0).round() / 1000.0
    }

    fn snapped(&self, p: [f64; 2]) -> [f64; 2] {
        let g = self.grid_shown();
        if self.snap { [ops::snap(p[0], g), ops::snap(p[1], g)] } else { p }
    }

    fn beside(&self) -> [f64; 2] {
        match ops::bounds(&self.design) {
            Some(b) => [ops::snap(b[2] + 2.0, self.grid.max(1.0)), ops::snap(b[1], self.grid.max(1.0))],
            None => [0.0, 0.0],
        }
    }

    fn add_shape(&mut self, ring: Ring) {
        let at = self.beside();
        let (mx, my) = ring.pts.iter().fold((f64::MAX, f64::MAX), |(x, y), p| (x.min(p[0]), y.min(p[1])));
        let ring = Ring::new(ring.pts.iter().map(|p| [p[0] - mx + at[0], p[1] - my + at[1]]).collect());
        self.change(|w| {
            w.design.shapes.push(Shape { rings: vec![ring], source: None });
            w.active = w.design.shapes.len() - 1;
            w.sel.clear();
            w.drawing = None;
        });
        self.fit = true;
    }

    fn finish(&mut self) {
        if let Some((s, r)) = self.drawing.take()
            && self.design.shapes.get(s).and_then(|sh| sh.rings.get(r)).is_some_and(|ring| ring.pts.len() < 3)
        {
            if r == 0 {
                self.design.shapes.remove(s);
                if s < self.hidden.len() {
                    self.hidden.remove(s);
                }
            } else {
                self.design.shapes[s].rings.remove(r);
            }
            self.sel.clear();
            self.active = self.active.min(self.design.shapes.len().saturating_sub(1));
        }
    }

    fn delete_selected(&mut self) {
        self.apply(EditTool::Delete);
    }

    fn can(&self, t: EditTool) -> bool {
        match t {
            EditTool::Level | EditTool::Plumb => self.sel.len() >= 2,
            EditTool::SpreadAcross | EditTool::SpreadUp => self.sel.len() >= 3,
            EditTool::MirrorLeftRight | EditTool::MirrorTopBottom => self.design.shapes.get(self.active).and_then(ops::shape_bounds).is_some(),
            EditTool::Delete => !self.sel.is_empty(),
        }
    }

    fn edited(&self, t: EditTool) -> Option<Design> {
        if !self.can(t) {
            return None;
        }
        let sel: Vec<Vertex> = self.sel.iter().copied().collect();
        let mut d = self.design.clone();
        match t {
            EditTool::Level => ops::align(&mut d, &sel, Axis::Horizontal, None),
            EditTool::Plumb => ops::align(&mut d, &sel, Axis::Vertical, None),
            EditTool::SpreadAcross => ops::distribute(&mut d, &sel, Axis::Horizontal),
            EditTool::SpreadUp => ops::distribute(&mut d, &sel, Axis::Vertical),
            EditTool::MirrorLeftRight | EditTool::MirrorTopBottom => {
                let axis = if t == EditTool::MirrorLeftRight { Axis::Vertical } else { Axis::Horizontal };
                let b = d.shapes.get(self.active).and_then(ops::shape_bounds)?;
                let a = self.anchor_in(b);
                ops::flip(&mut d.shapes[self.active], axis, if axis == Axis::Vertical { a[0] } else { a[1] });
            }
            EditTool::Delete => {
                let mut all = self.sel.clone();
                if let Some((pairs, ..)) = self.pairs(&sel) {
                    all.extend(pairs.into_iter().map(|p| p.1));
                }
                for v in all.iter().rev() {
                    if let Some(ring) = d.shapes.get_mut(v.shape).and_then(|s| s.rings.get_mut(v.ring))
                        && ring.pts.len() > 3 && v.i < ring.pts.len()
                    {
                        ring.remove(v.i);
                    }
                }
            }
        }
        Some(d)
    }

    fn apply(&mut self, t: EditTool) {
        let Some(d) = self.edited(t) else { return };
        let clear = matches!(t, EditTool::MirrorLeftRight | EditTool::MirrorTopBottom | EditTool::Delete);
        self.change(|w| {
            w.design = d;
            if clear {
                w.sel.clear();
            }
        });
    }

    fn edit_strip(&mut self, ui: &mut egui::Ui, canvas: Rect) {
        let at = canvas.min + Vec2::splat(space::S);
        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(at, canvas.max)).layout(egui::Layout::top_down(egui::Align::Min)));
        let (mut hovered, mut clicked) = (None, None);
        crate::theme::bar_frame(strip.style()).show(&mut strip, |ui| {
            for (g, group) in EditTool::GROUPS.iter().enumerate() {
                if g > 0 {
                    crate::theme::strip_line(ui);
                }
                for &t in *group {
                    let tip = |ui: &mut egui::Ui| tool_tip(ui, t.name(), t.what());
                    let on = self.can(t);
                    let r = ui.add_enabled(on, crate::theme::toolbar_button(t.icon())).on_hover_ui(tip).on_disabled_hover_ui(tip);
                    if on && r.hovered() {
                        hovered = Some(t);
                    }
                    if r.clicked() {
                        clicked = Some(t);
                    }
                }
            }
        });
        let mut view = ui.new_child(egui::UiBuilder::new().max_rect(canvas.shrink(space::S)).layout(egui::Layout::top_down(egui::Align::Max)));
        crate::theme::bar_frame(view.style()).show(&mut view, |ui| {
            let r = ui.add(crate::theme::toolbar_button("scan")).on_hover_ui(|ui| tool_tip(ui, tr("Fit"), tr("Show the whole design")));
            if r.clicked() {
                self.fit = true;
            }
        });
        if self.strip_hover != hovered {
            self.strip_hover = hovered;
            ui.ctx().request_repaint();
        }
        if let Some(t) = clicked {
            self.apply(t);
        }
    }

    fn snapshot(&self) -> Snapshot {
        Snapshot { design: self.design.clone(), hidden: self.hidden.clone(), frame: self.frame, rotation: self.rotation }
    }

    fn restore(&mut self, s: Snapshot) {
        self.design = s.design;
        self.hidden = s.hidden;
        self.frame = s.frame;
        self.rotation = s.rotation;
    }

    fn turn_plane(&mut self, degrees: f64) {
        if !degrees.is_finite() || degrees == 0.0 {
            return;
        }
        self.change(|w| {
            for s in &mut w.design.shapes {
                ops::rotate(s, [0.0, 0.0], degrees);
            }
            match &mut w.frame {
                Some((_, r)) => *r += degrees,
                None => w.rotation += degrees,
            }
            if let Some((_, r)) = &mut w.bg_frame {
                *r += degrees;
            }
        });
        self.fit = true;
    }

    fn axis(&self) -> Option<(Axis, f64)> {
        let a = self.symmetry?;
        let b = ops::bounds(&self.design)?;
        Some((a, if a == Axis::Vertical { (b[0] + b[2]) / 2.0 } else { (b[1] + b[3]) / 2.0 }))
    }

    fn pairs(&self, vs: &[Vertex]) -> Option<Pairs> {
        let (axis, at) = self.axis()?;
        Some((vs.iter().filter_map(|&v| ops::partner(&self.design, v, axis, at).map(|u| (v, u))).collect(), axis, at))
    }

    fn follow(&mut self, pairs: Option<Pairs>) {
        if let Some((pairs, axis, at)) = pairs {
            ops::follow(&mut self.design, &pairs, axis, at);
        }
    }

    fn step_back(&mut self) {
        if let Some(d) = self.undo.pop() {
            let now = self.snapshot();
            self.restore(d);
            self.redo.push(now);
            self.sel.clear();
            self.drawing = None;
            self.active = self.active.min(self.design.shapes.len().saturating_sub(1));
        }
    }

    fn step_forward(&mut self) {
        if let Some(d) = self.redo.pop() {
            let now = self.snapshot();
            self.restore(d);
            self.undo.push(now);
            self.sel.clear();
            self.drawing = None;
            self.active = self.active.min(self.design.shapes.len().saturating_sub(1));
        }
    }

    pub fn axes(&self) -> Option<(LatLon, f64)> {
        self.frame
    }

    pub fn sources(&self) -> Vec<String> {
        if self.frame.is_none() {
            return Vec::new();
        }
        self.design.shapes.iter().filter_map(|s| s.source.clone()).collect()
    }

    pub fn close(&mut self) {
        self.finish();
        self.open = false;
    }

    pub fn hovered(&self, ctx: &egui::Context) -> bool {
        self.open && self.shown_at.zip(ctx.pointer_hover_pos()).is_some_and(|(r, p)| r.contains(p))
    }

    pub fn keys(&mut self, ctx: &egui::Context) -> bool {
        use egui::{Key, Modifiers};
        let (redo, undo, delete, enter, esc) = ctx.input_mut(|i| {
            let redo = i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z);
            let undo = !redo && i.consume_key(Modifiers::COMMAND, Key::Z);
            let delete = i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace);
            (redo, undo, delete, i.consume_key(Modifiers::NONE, Key::Enter), i.consume_key(Modifiers::NONE, Key::Escape))
        });
        if redo {
            self.step_forward();
        }
        if undo {
            self.step_back();
        }
        if delete && !self.sel.is_empty() {
            self.delete_selected();
        }
        if enter || esc {
            if self.drawing.is_some() {
                self.finish();
            } else if esc {
                self.sel.clear();
            }
        }
        redo || undo || delete || enter || esc
    }

    pub fn ui(&mut self, ctx: &egui::Context, map_middle: LatLon, imagery: &mut crate::imagery::Imagery) -> Vec<ActionCall> {
        let mut out = Vec::new();
        self.map_preview.clear();
        if !self.open {
            return out;
        }
        let mut open = true;
        let id = egui::Id::unique("shapes_window");
        let was = self.maximized;
        let mut maximized = self.maximized;
        let top = std::mem::take(&mut self.scroll_top);
        let shown = crate::ui::maximizable_window(ctx, id, tr("Precision shapes"), &icons::with("drafting-compass", tr("Precision shapes")), self.room, [980.0, 640.0], &mut maximized, &mut open, false, |ui| {
            self.toolbar(ui);
            ui.separator();
            ui.horizontal_top(|ui| {
                let side_w = self.side_w;
                let w = (ui.available_width() - side_w - space::M).max(240.0);
                let h = ui.available_height().max(320.0);
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());
                self.canvas(ui, rect, &resp, imagery);
                self.edit_strip(ui, rect);
                ui.vertical(|ui| {
                    ui.set_width(side_w);
                    let o = crate::ui::Scroll::vertical().id_salt("shapes_side").auto_shrink([false, false]).back_to_top(top).show(ui, |ui| self.side(ui, map_middle, &mut out));
                    self.side_w = (side_w + (o.content_size.x - o.inner_rect.width()).max(0.0)).max(SIDE_W);
                });
            });
        });
        self.maximized = maximized;
        self.shown_at = shown.map(|s| s.response.rect);
        if self.maximized != was {
            self.fit = true;
        }
        if !open {
            self.finish();
            self.open = false;
        }
        out
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let snap = ui.add(crate::theme::toolbar_toggle("magnet", self.snap)).on_hover_ui(|ui| tool_tip(ui, tr("Snap"), &trf("Vertices go to the grid, every {g} m", &[("g", &self.grid_shown())])));
            if snap.clicked() {
                self.snap = !self.snap;
            }
            let dims = ui.add(crate::theme::toolbar_toggle("ruler", self.dims)).on_hover_ui(|ui| tool_tip(ui, tr("Dimensions"), tr("Sides' lengths, angles and the shape's width and height")));
            if dims.clicked() {
                self.dims = !self.dims;
            }
            crate::theme::bar_line(ui);
            let undo = crate::i18n::trf("Undo in this window ({keys} with the pointer here)", &[("keys", &icons::shortcut("Cmd+Z"))]);
            if ui.add_enabled(!self.undo.is_empty(), crate::theme::toolbar_button("undo-2")).on_hover_ui(|ui| tool_tip(ui, tr("Undo"), &undo)).on_disabled_hover_ui(|ui| tool_tip(ui, tr("Undo"), &undo)).clicked() {
                self.step_back();
            }
            let redo = crate::i18n::trf("Redo in this window ({keys} with the pointer here)", &[("keys", &icons::shortcut("Cmd+Shift+Z"))]);
            if ui.add_enabled(!self.redo.is_empty(), crate::theme::toolbar_button("redo-2")).on_hover_ui(|ui| tool_tip(ui, tr("Redo"), &redo)).on_disabled_hover_ui(|ui| tool_tip(ui, tr("Redo"), &redo)).clicked() {
                self.step_forward();
            }
        });
    }

    fn grid_and_symmetry(&mut self, ui: &mut egui::Ui) {
        crate::theme::block(ui, |ui| {
            self.panel_head(ui, Panel::Grid, icons::with("grid-3x3", tr("Grid and symmetry")), None, tr("Grid: how far apart the lines are; with Snap on (the magnet above the drawing) vertices go to them. Symmetry: a vertex moved, its mirror across the design's middle moves too, and one on the axis stays on it"));
            crate::ui::FormGrid::new("shapes_grid").tight().show(ui, |ui| {
                ui.label(crate::ui::field_label(tr("Grid")));
                let r = ui.add(crate::theme::Number::new(&mut self.grid).step(0.1).range(GRID_STEPS).speed(0.05).fixed_decimals(1).suffix(" m"));
                if r.changed() {
                    self.grid = ((self.grid * 10.0).round() / 10.0).clamp(*GRID_STEPS.start(), *GRID_STEPS.end());
                }
                ui.end_row();
                ui.label(crate::ui::field_label(tr("Symmetry"))).on_hover_text(tr("A vertex moved, its mirror across the design's middle follows; one on the axis stays on it"));
                if let Some(a) = crate::ui::segmented_pick(ui, self.symmetry, &[(None, tr("None")), (Some(Axis::Vertical), tr("Left–right")), (Some(Axis::Horizontal), tr("Top–bottom"))]) {
                    self.symmetry = a;
                }
                ui.end_row();
            });
        });
        ui.add_space(PANEL_GAP);
    }

    fn canvas(&mut self, ui: &mut egui::Ui, rect: Rect, resp: &egui::Response, imagery: &mut crate::imagery::Imagery) {
        let painter = ui.painter_at(rect);
        if std::mem::take(&mut self.fit) {
            match ops::bounds(&self.design) {
                Some(b) => {
                    self.center = [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
                    let (bw, bh) = ((b[2] - b[0]).max(1.0), (b[3] - b[1]).max(1.0));
                    self.zoom = (rect.width() as f64 / (bw * 1.4)).min(rect.height() as f64 / (bh * 1.4)).clamp(0.5, 400.0);
                }
                None => {
                    self.center = [0.0, 0.0];
                    self.zoom = 20.0;
                }
            }
        }
        let (c, z, mid) = (self.center, self.zoom, rect.center());
        let to_screen = move |p: [f64; 2]| Pos2::new(mid.x + ((p[0] - c[0]) * z) as f32, mid.y - ((p[1] - c[1]) * z) as f32);
        let to_plane = move |s: Pos2| [c[0] + (s.x - mid.x) as f64 / z, c[1] - (s.y - mid.y) as f64 / z];
        let pointer = resp.hover_pos().or(resp.interact_pointer_pos());

        if let Some(p) = resp.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let before = to_plane(p);
                self.zoom = (self.zoom * (scroll as f64 * 0.003).exp()).clamp(0.5, 400.0);
                let after = [self.center[0] + (p.x - mid.x) as f64 / self.zoom, self.center[1] - (p.y - mid.y) as f64 / self.zoom];
                self.center = [self.center[0] + before[0] - after[0], self.center[1] + before[1] - after[1]];
            }
        }
        if resp.dragged_by(egui::PointerButton::Secondary) || resp.dragged_by(egui::PointerButton::Middle) {
            let d = resp.drag_delta();
            self.center = [self.center[0] - d.x as f64 / self.zoom, self.center[1] + d.y as f64 / self.zoom];
        }

        let hidden = self.hidden.clone();
        let shown = |s: usize| !hidden.get(s).copied().unwrap_or(false);
        let near_vertex = |p: Pos2, d: &Design| d.vertices().into_iter().filter(|v| shown(v.shape)).map(|v| (v, to_screen(d.point(v).unwrap()).distance(p))).filter(|x| x.1 <= NEAR_PT).min_by(|a, b| a.1.total_cmp(&b.1)).map(|x| x.0);
        let near_side = |p: Pos2, d: &Design| -> Option<(Vertex, [f64; 2])> {
            let mut best: Option<(f32, Vertex, [f64; 2])> = None;
            for v in d.vertices().into_iter().filter(|v| shown(v.shape)) {
                let ring = &d.shapes[v.shape].rings[v.ring].pts;
                let (a, b) = (ring[v.i], ring[(v.i + 1) % ring.len()]);
                let (sa, sb) = (to_screen(a), to_screen(b));
                let (dist, t) = crate::map::seg_dist(p, sa, sb);
                if dist <= NEAR_PT && best.as_ref().is_none_or(|x| dist < x.0) {
                    best = Some((dist, v, [a[0] + (b[0] - a[0]) * t as f64, a[1] + (b[1] - a[1]) * t as f64]));
                }
            }
            best.map(|x| (x.1, x.2))
        };
        let hover_v = pointer.and_then(|p| near_vertex(p, &self.design));
        if self.drawing.is_none() && (self.drag.as_ref().is_some_and(|d| d.3) || (hover_v.is_none() && resp.hovered() && pointer.is_some_and(|p| ops::shape_at(&self.design, to_plane(p), shown).is_some()))) {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
        }
        let shift = ui.input(|i| i.modifiers.shift);

        if let Some((a, b)) = &mut self.calib {
            if resp.clicked() && let Some(p) = pointer {
                let q = to_plane(p);
                if a.is_none() || b.is_some() {
                    (*a, *b) = (Some(q), None);
                } else {
                    *b = Some(q);
                }
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            }
        }
        if resp.drag_started_by(egui::PointerButton::Primary) && self.drawing.is_none() && self.calib.is_none() {
            let pressed = ui.input(|i| i.pointer.press_origin()).or(pointer);
            if let Some(v) = pressed.and_then(|p| near_vertex(p, &self.design)) {
                if shift {
                    if !self.sel.remove(&v) {
                        self.sel.insert(v);
                    }
                } else if !self.sel.contains(&v) {
                    self.sel = [v].into();
                }
                if self.sel.contains(&v) {
                    let held: Vec<(Vertex, [f64; 2])> = self.sel.iter().filter_map(|&s| self.design.point(s).map(|p| (s, p))).collect();
                    let pairs = self.pairs(&held.iter().map(|h| h.0).collect::<Vec<_>>());
                    self.change(|_| {});
                    self.drag = Some((held, v, pairs, false));
                }
            } else if let Some(s) = pressed.and_then(|p| ops::shape_at(&self.design, to_plane(p), shown)) {
                self.active = s;
                self.sel.clear();
                let held: Vec<(Vertex, [f64; 2])> = self.design.vertices().into_iter().filter(|v| v.shape == s).filter_map(|v| self.design.point(v).map(|p| (v, p))).collect();
                if let Some(&(first, _)) = held.first() {
                    self.change(|_| {});
                    self.drag = Some((held, first, None, true));
                }
            }
        }
        if let (Some((held, anchor, pairs, whole)), Some(p)) = (self.drag.clone(), pointer) {
            let anchor = &anchor;
            if resp.dragged_by(egui::PointerButton::Primary) {
                let start = held.iter().find(|(v, _)| v == anchor).map(|x| x.1).unwrap_or([0.0, 0.0]);
                let origin = ui.input(|i| i.pointer.press_origin()).map(to_plane).unwrap_or(start);
                let now = to_plane(p);
                let raw = [now[0] - origin[0], now[1] - origin[1]];
                let d = if whole {
                    let g = self.grid_shown();
                    if self.snap { [ops::snap(raw[0], g), ops::snap(raw[1], g)] } else { raw }
                } else {
                    let want = self.snapped([start[0] + raw[0], start[1] + raw[1]]);
                    [want[0] - start[0], want[1] - start[1]]
                };
                for (v, at) in held.clone() {
                    if let Some(q) = self.design.point_mut(v) {
                        *q = [at[0] + d[0], at[1] + d[1]];
                    }
                }
                self.follow(pairs);
            }
        }
        if resp.drag_stopped() {
            self.drag = None;
        }
        if resp.clicked() && self.calib.is_none() {
            if let (Some((s, r)), Some(p)) = (self.drawing, pointer) {
                let at = self.snapped(to_plane(p));
                if let Some(ring) = self.design.shapes.get_mut(s).and_then(|sh| sh.rings.get_mut(r)) {
                    ring.push(at);
                }
            } else {
                match hover_v {
                    Some(v) if shift => {
                        if !self.sel.remove(&v) {
                            self.sel.insert(v);
                        }
                    }
                    Some(v) => self.sel = [v].into(),
                    None if !shift => {
                        self.sel.clear();
                        if let Some(s) = pointer.and_then(|p| ops::shape_at(&self.design, to_plane(p), shown)) {
                            self.active = s;
                        }
                    }
                    None => {}
                }
                if let Some(v) = hover_v {
                    self.active = v.shape;
                }
            }
        }
        if resp.double_clicked() && self.drawing.is_none() && hover_v.is_none()
            && let Some((v, at)) = pointer.and_then(|p| near_side(p, &self.design))
        {
            let at = self.snapped(at);
            let mirror = self.axis();
            self.change(|w| {
                let added = ops::insert_symmetric(&mut w.design, v, at, mirror);
                w.sel = added.into_iter().collect();
            });
        }

        painter.rect_filled(rect, 0.0, crate::ui::diagram::canvas_bg(ui));
        if self.bg_imagery {
            self.draw_imagery(&painter, rect, &to_plane, &to_screen, imagery);
        }
        if let Some(ph) = &self.photo {
            let (s, c) = ph.turn.to_radians().sin_cos();
            let (hw, hh) = (ph.width / 2.0, ph.width * ph.aspect / 2.0);
            let corner = |x: f64, y: f64| to_screen([ph.center[0] + x * c - y * s, ph.center[1] + x * s + y * c]);
            let mut m = egui::Mesh::with_texture(ph.texture.id());
            let tint = crate::theme::tint(ph.opacity);
            for (p, uv) in [(corner(-hw, hh), [0.0, 0.0]), (corner(hw, hh), [1.0, 0.0]), (corner(hw, -hh), [1.0, 1.0]), (corner(-hw, -hh), [0.0, 1.0])] {
                m.vertices.push(egui::epaint::Vertex { pos: p, uv: Pos2::new(uv[0], uv[1]), color: tint });
            }
            m.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(egui::Shape::mesh(m));
        }
        let under = self.bg_imagery || self.photo.is_some();
        let (minor, major) = if under {
            crate::ui::diagram::grid_over_imagery(ui)
        } else {
            (crate::ui::diagram::grid_minor(ui), crate::ui::diagram::grid_major(ui))
        };
        let step = self.grid_shown();
        let (lo, hi) = (to_plane(rect.left_bottom()), to_plane(rect.right_top()));
        let mut k = (lo[0] / step).floor() as i64;
        while (k as f64) * step <= hi[0] && k - ((lo[0] / step).floor() as i64) < 2000 {
            let x = k as f64 * step;
            let sx = to_screen([x, 0.0]).x;
            painter.line_segment([Pos2::new(sx, rect.top()), Pos2::new(sx, rect.bottom())], Stroke::new(1.0, if k % 5 == 0 { major } else { minor }));
            k += 1;
        }
        let mut k = (lo[1] / step).floor() as i64;
        while (k as f64) * step <= hi[1] && k - ((lo[1] / step).floor() as i64) < 2000 {
            let y = k as f64 * step;
            let sy = to_screen([0.0, y]).y;
            painter.line_segment([Pos2::new(rect.left(), sy), Pos2::new(rect.right(), sy)], Stroke::new(1.0, if k % 5 == 0 { major } else { minor }));
            k += 1;
        }
        let o = to_screen([0.0, 0.0]);
        painter.line_segment([Pos2::new(rect.left(), o.y), Pos2::new(rect.right(), o.y)], Stroke::new(1.5, Color32::from_rgb(0xc8, 0x5a, 0x5a)));
        painter.line_segment([Pos2::new(o.x, rect.top()), Pos2::new(o.x, rect.bottom())], Stroke::new(1.5, Color32::from_rgb(0x5a, 0xa8, 0x6a)));

        let ink = ui.visuals().text_color();
        let accent = crate::ui::diagram::info_accent(ui);
        let small = egui::FontId::proportional(size::SMALL);
        for (s, shape) in self.design.shapes.iter().enumerate().filter(|(s, _)| shown(*s)) {
            let on = s == self.active;
            for (r, ring) in shape.rings.iter().enumerate() {
                let pts: Vec<Pos2> = ring.pts.iter().map(|&p| to_screen(p)).collect();
                let open_ring = self.drawing == Some((s, r));
                let color = if on { accent } else { ink.gamma_multiply(0.7) };
                let stroke = Stroke::new(if on { 2.0 } else { 1.5 }, color);
                if pts.len() >= 2 {
                    let mut line = pts.clone();
                    if !open_ring {
                        line.push(pts[0]);
                    }
                    if r > 0 {
                        painter.extend(egui::Shape::dashed_line(&line, stroke, 6.0, 4.0));
                    } else {
                        painter.add(egui::Shape::line(line, stroke));
                    }
                }
                if !open_ring && self.dims && s == self.active {
                    for i in 0..ring.pts.len() {
                        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
                        if a.distance(b) < 48.0 {
                            continue;
                        }
                        let m = a + (b - a) * 0.5;
                        let n = Vec2::new(-(b - a).y, (b - a).x).normalized();
                        let inward = if ops::signed_area(ring) >= 0.0 { -1.0 } else { 1.0 };
                        let at = m + n * (11.0 * inward * if r > 0 { -1.0 } else { 1.0 });
                        painter.text(at, egui::Align2::CENTER_CENTER, format!("{:.2}", ops::side(ring, i)), small.clone(), ink.gamma_multiply(0.85));
                    }
                }
                if open_ring && let (Some(last), Some(p)) = (ring.pts.last(), pointer) {
                    let to = to_screen(self.snapped(to_plane(p)));
                    painter.line_segment([to_screen(*last), to], Stroke::new(1.0, color.gamma_multiply(0.6)));
                    painter.circle_stroke(to, 4.0, Stroke::new(1.0, color));
                }
            }
        }
        if let Some(d) = self.strip_hover.and_then(|t| self.edited(t)) {
            let stroke = Stroke::new(2.0, crate::ui::diagram::highlight_amber(ui));
            for (_, shape) in d.shapes.iter().enumerate().filter(|(s, sh)| shown(*s) && self.design.shapes.get(*s) != Some(*sh)) {
                for ring in &shape.rings {
                    let mut line: Vec<Pos2> = ring.pts.iter().map(|&p| to_screen(p)).collect();
                    if line.len() >= 2 {
                        line.push(line[0]);
                        painter.extend(egui::Shape::dashed_line(&line, stroke, 6.0, 4.0));
                    }
                    for p in &line {
                        painter.circle_stroke(*p, 3.0, stroke);
                    }
                }
            }
        }
        if let Some(b) = self.design.shapes.get(self.active).and_then(ops::shape_bounds).filter(|_| self.anchor_hover) {
            let amber = crate::ui::diagram::highlight_amber(ui);
            let (lo, hi) = (to_screen([b[0], b[1]]), to_screen([b[2], b[3]]));
            let r = Rect::from_two_pos(lo, hi);
            let edge = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            painter.extend(egui::Shape::dashed_line(&edge, Stroke::new(1.0, amber), 6.0, 4.0));
            let a = to_screen(self.anchor_in(b));
            painter.rect_filled(Rect::from_center_size(a, Vec2::splat(11.0)), 1.0, amber);
            painter.rect_stroke(Rect::from_center_size(a, Vec2::splat(11.0)), 1.0, Stroke::new(1.0, Color32::BLACK), egui::StrokeKind::Outside);
        }
        if let Some((axis, at)) = self.drag.as_ref().and_then(|d| d.2.as_ref().map(|p| (p.1, p.2))).or(self.axis()) {
            let line = if axis == Axis::Vertical {
                let x = to_screen([at, 0.0]).x;
                [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())]
            } else {
                let y = to_screen([0.0, at]).y;
                [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)]
            };
            painter.extend(egui::Shape::dashed_line(&line, Stroke::new(1.2, accent.gamma_multiply(0.7)), 10.0, 6.0));
        }
        if self.dims && shown(self.active) {
            self.draw_dims(&painter, &to_screen, ink, accent);
        }
        if let Some((a, b)) = self.calib {
            let mark = crate::ui::diagram::highlight_amber(ui);
            let b = b.or_else(|| a.and(pointer.map(to_plane)));
            if let (Some(a), Some(b)) = (a, b) {
                let (sa, sb) = (to_screen(a), to_screen(b));
                painter.line_segment([sa, sb], Stroke::new(2.0, mark));
                painter.text(sa + (sb - sa) * 0.5 + Vec2::new(0.0, -12.0), egui::Align2::CENTER_BOTTOM, format!("{:.3} m", (b[0] - a[0]).hypot(b[1] - a[1])), egui::FontId::proportional(size::SMALL), mark);
            }
            for (p, name) in [(a, "A"), (self.calib.and_then(|c| c.1), "B")] {
                if let Some(p) = p {
                    let s = to_screen(p);
                    painter.circle_stroke(s, 6.0, Stroke::new(2.0, mark));
                    painter.text(s + Vec2::new(9.0, -9.0), egui::Align2::LEFT_BOTTOM, name, egui::FontId::proportional(size::SMALL), mark);
                }
            }
        }
        for v in self.design.vertices().into_iter().filter(|v| shown(v.shape)) {
            let p = to_screen(self.design.point(v).unwrap());
            let picked = self.sel.contains(&v);
            let r = Rect::from_center_size(p, Vec2::splat(if picked { 9.0 } else { 7.0 }));
            painter.rect_filled(r, 1.0, if picked { accent } else { ink });
            if hover_v == Some(v) {
                painter.rect_stroke(r.expand(3.0), 2.0, Stroke::new(1.5, accent), egui::StrokeKind::Outside);
            }
        }
        let at = pointer.map(|p| self.snapped(to_plane(p)));
        let mut note = trf("Grid {g} m", &[("g", &step)]);
        if let Some(a) = at {
            note = format!("x {:.2} m · y {:.2} m · {note}", a[0], a[1]);
        }
        painter.text(rect.left_bottom() + Vec2::new(8.0, -8.0), egui::Align2::LEFT_BOTTOM, note, small.clone(), ink.gamma_multiply(0.8));
        if self.design.shapes.is_empty() {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, tr("Add a rectangle or a polygon above, or draw a shape"), egui::FontId::proportional(size::BODY), ink.gamma_multiply(0.6));
        } else if self.drawing.is_some() {
            painter.text(rect.center_top() + Vec2::new(0.0, 10.0), egui::Align2::CENTER_TOP, tr("Click to add corners · Esc when finished"), small, ink.gamma_multiply(0.8));
        }
    }

    fn on_map(&self) -> Option<(LatLon, f64)> {
        self.frame.or(self.bg_frame)
    }

    fn draw_imagery(&self, painter: &egui::Painter, rect: Rect, to_plane: &impl Fn(Pos2) -> [f64; 2], to_screen: &impl Fn([f64; 2]) -> Pos2, imagery: &mut crate::imagery::Imagery) {
        use mapache_mod_shapes::place::{from_map, to_map};
        let Some((at, rotation)) = self.on_map() else { return };
        let corners: Vec<mapache_core::EastNorth> = [rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom()].iter().map(|&p| to_map(at, rotation, to_plane(p)).project()).collect();
        let (x0, x1) = corners.iter().fold((f64::MAX, f64::MIN), |(a, b), e| (a.min(e.x), b.max(e.x)));
        let (y0, y1) = corners.iter().fold((f64::MAX, f64::MIN), |(a, b), e| (a.min(e.y), b.max(e.y)));
        let (east, north) = mapache_core::geodesy::mercator_scales(at.lat());
        let mpp = (1.0 / self.zoom) / east.max(1e-6);
        let Some((tiles, off)) = imagery.ground(mapache_core::EastNorth::new(x0, y1), mapache_core::EastNorth::new(x1, y0), mpp, at.lat()) else { return };
        let tint = crate::theme::tint(self.bg_opacity);
        let off = [off[0] / east.max(1e-6), off[1] / north.max(1e-6)];
        let screen = |x: f64, y: f64| to_screen(from_map(at, rotation, LatLon::from_en(mapache_core::EastNorth::new(x + off[0], y + off[1]))));
        for t in tiles {
            let ([sw, ne], [u0, u1]) = (t.world, t.uv);
            let mut m = egui::Mesh::with_texture(t.texture);
            for (p, uv) in [(screen(sw.x, ne.y), [u0[0], u0[1]]), (screen(ne.x, ne.y), [u1[0], u0[1]]), (screen(ne.x, sw.y), [u1[0], u1[1]]), (screen(sw.x, sw.y), [u0[0], u1[1]])] {
                m.vertices.push(egui::epaint::Vertex { pos: p, uv: Pos2::new(uv[0], uv[1]), color: tint });
            }
            m.indices.extend([0, 1, 2, 0, 2, 3]);
            painter.add(egui::Shape::mesh(m));
        }
        let credits = imagery.credits();
        if !credits.is_empty() {
            let ink = crate::ui::diagram::overlay_pill_ink();
            let g = painter.layout_no_wrap(credits, egui::FontId::proportional(size::SMALL), ink);
            let pos = rect.right_bottom() - g.size() - Vec2::new(8.0, 8.0);
            let pill = Rect::from_min_size(pos, g.size()).expand2(Vec2::new(4.0, 2.0));
            painter.rect_filled(pill, crate::ui::radius::S, crate::ui::diagram::overlay_pill_bg());
            painter.galley(pos, g, ink);
        }
    }

    fn load_photo(&mut self, ctx: &egui::Context, path: &std::path::Path) {
        match image::open(path) {
            Ok(img) => {
                let img = crate::pictures::fit(img, 4096);
                let (w, h) = (img.width() as usize, img.height() as usize);
                let texture = ctx.load_texture("shapes_photo", crate::pictures::color_image(&img.to_rgba8()), egui::TextureOptions::LINEAR);
                let b = ops::bounds(&self.design);
                self.photo = Some(Photo {
                    name: path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                    texture,
                    aspect: h as f64 / w.max(1) as f64,
                    center: b.map_or([0.0, 0.0], |b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]),
                    width: b.map_or(20.0, |b| (b[2] - b[0]).max(5.0)),
                    turn: 0.0,
                    opacity: 0.6,
                });
                self.photo_error = None;
                self.fit = true;
            }
            Err(e) => self.photo_error = Some(e.to_string()),
        }
    }

    fn background(&mut self, ui: &mut egui::Ui, map_middle: LatLon) {
        crate::theme::block(ui, |ui| {
            self.panel_head(ui, Panel::Background, icons::with("image", tr("Background image")), None, tr("Something to trace, under the design: the map's imagery where the design lies, or a picture of your own such as a floor plan. Calibrate sets the picture's size from two points a known distance apart"));
            ui.horizontal(|ui| {
                let mut on = self.bg_imagery;
                if ui.checkbox(&mut on, tr("The map's imagery")).on_hover_text(tr("The imagery layer shown on the map, where the design lies (a new one goes in the middle of the map, as it is now)")).changed() {
                    self.bg_imagery = on;
                    if on && self.frame.is_none() && self.bg_frame.is_none() {
                        let c = ops::bounds(&self.design).map_or([0.0, 0.0], |b| [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0]);
                        let at = mapache_mod_shapes::place::to_map(map_middle, self.rotation, [-c[0], -c[1]]);
                        self.bg_frame = Some((at, self.rotation));
                    }
                    if !on {
                        self.bg_frame = None;
                    }
                }
                ui.spacing_mut().slider_width = (ui.available_width() - 1.0).max(0.0);
                ui.add_enabled(self.bg_imagery, egui::Slider::new(&mut self.bg_opacity, 0.1..=1.0).show_value(false)).on_hover_text(tr("Opacity"));
            });
            if let Some(path) = std::env::var_os("MAPACHE_SHAPES_PHOTO").filter(|_| self.photo.is_none() && self.photo_error.is_none()) {
                self.load_photo(ui.ctx(), std::path::Path::new(&path));
            }
            if crate::ui::wide_button(ui, true, icons::with("image", tr("Photo…"))).on_hover_text(tr("A PNG or JPEG picture of yours under the design (a plan to trace)")).clicked()
                && let Some(path) = crate::file_dialog::FileDialog::new().add_filter(tr("Pictures"), &["png", "jpg", "jpeg"]).pick_file()
            {
                self.load_photo(ui.ctx(), &path);
            }
            if let Some(e) = &self.photo_error {
                ui.label(crate::theme::hint(e));
            }
            let mut remove = false;
            if let Some(ph) = &mut self.photo {
                ui.label(crate::theme::hint(&ph.name));
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(space::S);
                    let texts = [format!("{:.2} m", ph.center[0]), format!("{:.2} m", ph.center[1]), format!("{:.2} m", ph.width), format!("{:.1}°", ph.turn)];
                    let pairs = NumberPairs::new(ui, &["X", "Y", "W", "R"], &texts, 0.0);
                    ui.horizontal(|ui| {
                        pairs.name(ui, "X").on_hover_text(tr("Where its middle is"));
                        ui.add(crate::theme::Number::new(&mut ph.center[0]).step(0.1).speed(0.05).fixed_decimals(2).suffix(" m").width(pairs.field));
                        NumberPairs::gap(ui);
                        pairs.name(ui, "W").on_hover_text(tr("Width"));
                        ui.add(crate::theme::Number::new(&mut ph.width).step(0.1).range(0.1..=100_000.0).speed(0.05).fixed_decimals(2).suffix(" m").width(pairs.field));
                    });
                    ui.horizontal(|ui| {
                        pairs.name(ui, "Y").on_hover_text(tr("Where its middle is"));
                        ui.add(crate::theme::Number::new(&mut ph.center[1]).step(0.1).speed(0.05).fixed_decimals(2).suffix(" m").width(pairs.field));
                        NumberPairs::gap(ui);
                        pairs.name(ui, "R").on_hover_text(tr("Turn, degrees counter-clockwise"));
                        ui.add(crate::theme::Number::new(&mut ph.turn).range(-360.0..=360.0).speed(0.2).fixed_decimals(1).suffix("°").width(pairs.field));
                    });
                });
                ui.horizontal(|ui| {
                    ui.label(crate::ui::field_label(tr("Opacity")));
                    ui.spacing_mut().slider_width = (ui.available_width() - crate::theme::ROW - ui.spacing().item_spacing.x - 1.0).max(0.0);
                    ui.add(egui::Slider::new(&mut ph.opacity, 0.1..=1.0).show_value(false));
                    if crate::ui::square_icon_button(ui, "x", false).on_hover_text(tr("Remove photo")).clicked() {
                        remove = true;
                    }
                });
                match self.calib {
                    None => {
                        if crate::ui::wide_button(ui, true, icons::with("ruler", tr("Calibrate"))).on_hover_text(tr("Click two points on the photo a known distance apart, then say that distance")).clicked() {
                            self.calib = Some((None, None));
                        }
                    }
                    Some((a, b)) => {
                        ui.label(crate::theme::hint(match (a, b) {
                            (None, _) => tr("Click the first point (A) on the photo"),
                            (Some(_), None) => tr("Click the second point (B)"),
                            _ => tr("How far apart are A and B really?"),
                        }));
                        let mut apply = false;
                        ui.horizontal(|ui| {
                            if let (Some(_), Some(_)) = (a, b) {
                                ui.add(crate::theme::Number::new(&mut self.calib_m).step(0.1).range(0.01..=100_000.0).speed(0.05).fixed_decimals(3).suffix(" m"));
                                apply = ui.button(tr("Apply")).clicked();
                            }
                            if ui.button(tr("Cancel")).clicked() {
                                self.calib = None;
                            }
                        });
                        if let (Some(_), Some(_)) = (a, b) {
                            ui.checkbox(&mut self.calib_level, tr("A→B along x")).on_hover_text(tr("Also turn the photo about A so A→B runs along x (a plan scanned askew)"));
                        }
                        if let (true, Some(a), Some(b)) = (apply, a, b) {
                            ph.calibrate(a, b, self.calib_m, self.calib_level);
                            self.calib = None;
                        }
                    }
                }
            }
            if remove {
                self.photo = None;
                self.calib = None;
            }
        });
        ui.add_space(PANEL_GAP);
    }

    fn draw_dims(&self, painter: &egui::Painter, to_screen: &impl Fn([f64; 2]) -> Pos2, ink: Color32, accent: Color32) {
        let small = egui::FontId::proportional(size::SMALL);
        let soft = ink.gamma_multiply(0.75);
        let Some(shape) = self.design.shapes.get(self.active) else { return };
        if self.drawing.is_none() {
            for ring in &shape.rings {
                let n = ring.pts.len();
                if n < 3 {
                    continue;
                }
                for i in 0..n {
                    let (p, c, q) = (to_screen(ring.pts[(i + n - 1) % n]), to_screen(ring.pts[i]), to_screen(ring.pts[(i + 1) % n]));
                    if c.distance(p) < 36.0 || c.distance(q) < 36.0 {
                        continue;
                    }
                    let (a, b) = ((p - c).normalized(), (q - c).normalized());
                    let ang = ops::angle(ring, i);
                    let mut mid = (a + b).normalized();
                    if mid.length() < 0.5 {
                        mid = Vec2::new(-a.y, a.x);
                    }
                    let inward = if ang > 180.0 { -mid } else { mid };
                    if (ang - 90.0).abs() < 0.05 {
                        let s = 9.0;
                        let corner = [c + a * s, c + a * s + b * s, c + b * s];
                        painter.add(egui::Shape::line(corner.to_vec(), Stroke::new(1.0, soft)));
                    } else {
                        painter.text(c + inward * 22.0, egui::Align2::CENTER_CENTER, format!("{ang:.1}°"), small.clone(), soft);
                    }
                }
            }
        }
        if let Some(b) = ops::shape_bounds(shape) {
            let (lo, hi) = (to_screen([b[0], b[1]]), to_screen([b[2], b[3]]));
            let stroke = Stroke::new(1.0, soft);
            let tick = |at: Pos2, along: Vec2| {
                let t = Vec2::new(along.y, -along.x) * 4.0 + along * 4.0;
                painter.line_segment([at - t, at + t], stroke);
            };
            if hi.x - lo.x > 40.0 {
                let y = lo.y + 24.0;
                painter.line_segment([Pos2::new(lo.x, lo.y + 4.0), Pos2::new(lo.x, y + 4.0)], stroke);
                painter.line_segment([Pos2::new(hi.x, lo.y + 4.0), Pos2::new(hi.x, y + 4.0)], stroke);
                painter.line_segment([Pos2::new(lo.x, y), Pos2::new(hi.x, y)], stroke);
                tick(Pos2::new(lo.x, y), Vec2::X);
                tick(Pos2::new(hi.x, y), Vec2::X);
                painter.text(Pos2::new((lo.x + hi.x) / 2.0, y + 2.0), egui::Align2::CENTER_TOP, format!("{:.2} m", b[2] - b[0]), small.clone(), ink);
            }
            if lo.y - hi.y > 40.0 {
                let x = lo.x - 24.0;
                painter.line_segment([Pos2::new(lo.x - 4.0, lo.y), Pos2::new(x - 4.0, lo.y)], stroke);
                painter.line_segment([Pos2::new(lo.x - 4.0, hi.y), Pos2::new(x - 4.0, hi.y)], stroke);
                painter.line_segment([Pos2::new(x, lo.y), Pos2::new(x, hi.y)], stroke);
                tick(Pos2::new(x, lo.y), Vec2::Y);
                tick(Pos2::new(x, hi.y), Vec2::Y);
                let g = painter.layout_no_wrap(format!("{:.2} m", b[3] - b[1]), small.clone(), ink);
                let at = Pos2::new(x - 4.0, (lo.y + hi.y) / 2.0);
                painter.add(crate::theme::turned(g.clone(), at - Vec2::new(g.size().y / 2.0, 0.0), -std::f32::consts::FRAC_PI_2, ink));
            }
        }
        if self.sel.len() == 2 {
            let mut it = self.sel.iter().filter_map(|&v| self.design.point(v));
            if let (Some(a), Some(b)) = (it.next(), it.next()) {
                let (sa, sb) = (to_screen(a), to_screen(b));
                painter.extend(egui::Shape::dashed_line(&[sa, sb], Stroke::new(1.2, accent), 5.0, 4.0));
                let n = Vec2::new(-(sb - sa).y, (sb - sa).x).normalized();
                painter.text(sa + (sb - sa) * 0.5 + n * 12.0, egui::Align2::CENTER_CENTER, format!("{:.3} m", (b[0] - a[0]).hypot(b[1] - a[1])), small, accent);
            }
        }
    }

    fn side(&mut self, ui: &mut egui::Ui, map_middle: LatLon, out: &mut Vec<ActionCall>) {
        let mut drawn: Vec<(Panel, Rect)> = Vec::new();
        for p in Panel::order() {
            let top = ui.cursor().top();
            match p {
                Panel::NewShape => self.new_shapes(ui),
                Panel::Shapes => self.shape_list(ui),
                Panel::Shape => self.transform(ui),
                Panel::Vertices => self.vertices(ui),
                Panel::Axes => self.plane_turn(ui),
                Panel::Grid => self.grid_and_symmetry(ui),
                Panel::Background => self.background(ui, map_middle),
                Panel::Place => self.place(ui, map_middle, out),
            }
            let bottom = ui.cursor().top() - PANEL_GAP - ui.spacing().item_spacing.y;
            if bottom > top {
                drawn.push((p, Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=bottom)));
            }
        }
        self.move_panel(ui, &drawn);
    }

    fn panel_head(&mut self, ui: &mut egui::Ui, panel: Panel, title: String, count: Option<usize>, about: &str) {
        let mut grip = None;
        crate::theme::section_title_about(ui, title, count, about, |ui| {
            let glyph = RichText::new(icons::icon("grip-vertical")).size(size::ROW_ICON).color(ui.visuals().weak_text_color());
            grip = Some(ui.add(egui::Label::new(glyph).sense(Sense::drag()).selectable(false)));
        });
        let Some(r) = grip else { return };
        if r.drag_started() {
            self.moving = Some(panel);
        }
        if r.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        } else {
            r.on_hover_cursor(egui::CursorIcon::Grab).on_hover_ui(|ui| tool_tip(ui, tr("Move"), tr("Drag it up or down to put the panel elsewhere; the order is kept")));
        }
    }

    fn move_panel(&mut self, ui: &egui::Ui, drawn: &[(Panel, Rect)]) {
        let Some(moving) = self.moving else { return };
        let Some(y) = ui.ctx().pointer_latest_pos().map(|p| p.y) else { return };
        let others: Vec<(Panel, Rect)> = drawn.iter().copied().filter(|&(p, _)| p != moving).collect();
        let at = others.iter().filter(|(_, r)| r.center().y < y).count();
        if ui.input(|i| !i.pointer.any_down()) {
            self.moving = None;
            let order = Panel::reorder(Panel::order(), moving, others.get(at).map(|o| o.0));
            let ids: Vec<&str> = order.iter().map(|p| p.id()).collect();
            crate::ui::state::set_pref(Panel::PREF, &ids);
            ui.ctx().request_repaint();
            return;
        }
        let accent = ui.visuals().selection.stroke.color;
        if let Some((_, r)) = drawn.iter().find(|&&(p, _)| p == moving) {
            ui.painter().rect_stroke(*r, crate::theme::radius::L, Stroke::new(1.5, accent.gamma_multiply(0.6)), egui::StrokeKind::Inside);
        }
        let line = match at {
            0 => others.first().map(|(_, r)| r.top() - PANEL_GAP / 2.0 - 1.0),
            n => others.get(n - 1).map(|(_, r)| r.bottom() + PANEL_GAP / 2.0 + 1.0),
        };
        if let Some(line) = line {
            ui.painter().hline(ui.max_rect().x_range(), line, Stroke::new(2.0, accent));
        }
    }

    fn vertices(&mut self, ui: &mut egui::Ui) {
        if self.sel.is_empty() || self.sel.iter().all(|&v| self.design.point(v).is_none()) {
            return;
        }
        let (glyph, title, count) = if self.sel.len() == 1 { ("circle-dot", tr("Vertex"), None) } else { ("circle-dot", tr("Vertices"), Some(self.sel.len())) };
        crate::theme::block(ui, |ui| {
            let about = trf("The vertex picked: where it is, how long the side to the next one is and the angle inside it; changing the side or the angle moves the next vertex. With two picked, how far apart they are. {shift}+click picks more, and the tools at the drawing's left level, plumb or spread them", &[("shift", &crate::icons::shortcut("Shift"))]);
            self.panel_head(ui, Panel::Vertices, icons::with(glyph, title), count, &about);
            if self.sel.len() == 1 {
                let v = *self.sel.iter().next().unwrap();
                if let Some(p) = self.design.point(v) {
                    let mut q = p;
                    let mut changed = false;
                    crate::ui::FormGrid::new("shapes_vertex").tight().show(ui, |ui| {
                        for (k, name) in [(0, "x"), (1, "y")] {
                            ui.label(name);
                            let r = ui.add(crate::theme::Number::new(&mut q[k]).step(0.1).speed(0.05).fixed_decimals(3).suffix(" m"));
                            changed |= self.tweak(&r);
                        }
                        ui.end_row();
                    });
                    if changed {
                        let pairs = self.pairs(&[v]);
                        if let Some(at) = self.design.point_mut(v) {
                            *at = q;
                        }
                        self.follow(pairs);
                    }
                    let ring = self.design.shapes[v.shape].rings[v.ring].clone();
                    let mut len = ops::side(&ring, v.i);
                    let mut ang = ops::angle(&ring, v.i);
                    crate::ui::FormGrid::new("shapes_side_angle").tight().show(ui, |ui| {
                        ui.label(crate::ui::field_label(tr("Side to the next"))).on_hover_text(tr("Its end moves along it"));
                        let r = ui.add(crate::theme::Number::new(&mut len).step(0.1).range(0.01..=100_000.0).speed(0.05).fixed_decimals(3).suffix(" m"));
                        if self.tweak(&r) {
                            let next = Vertex { i: (v.i + 1) % ring.pts.len(), ..v };
                            let pairs = self.pairs(&[next]);
                            ops::set_side(&mut self.design.shapes[v.shape].rings[v.ring], v.i, len);
                            self.follow(pairs);
                        }
                        ui.end_row();
                        ui.label(crate::ui::field_label(tr("Angle inside"))).on_hover_text(tr("The side to the next turns about this vertex"));
                        let r = ui.add(crate::theme::Number::new(&mut ang).range(1.0..=359.0).speed(0.5).fixed_decimals(2).suffix("°"));
                        if self.tweak(&r) {
                            let next = Vertex { i: (v.i + 1) % ring.pts.len(), ..v };
                            let pairs = self.pairs(&[next]);
                            ops::set_angle(&mut self.design.shapes[v.shape].rings[v.ring], v.i, ang);
                            self.follow(pairs);
                        }
                        ui.end_row();
                    });
                }
            } else if self.sel.len() == 2 {
                let mut it = self.sel.iter().filter_map(|&v| self.design.point(v));
                if let (Some(a), Some(b)) = (it.next(), it.next()) {
                    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                    ui.label(trf("{d} m apart · Δx {x} m · Δy {y} m", &[("d", &format!("{:.3}", dx.hypot(dy))), ("x", &format!("{:.3}", dx.abs())), ("y", &format!("{:.3}", dy.abs()))]));
                }
            }
        });
        ui.add_space(PANEL_GAP);
    }

    fn place(&mut self, ui: &mut egui::Ui, map_middle: LatLon, out: &mut Vec<ActionCall>) {
        crate::theme::block(ui, |ui| {
            let problem = if self.drawing.is_some() { Some(tr("Finish drawing first").to_string()) } else { self.design.problem().map(|p| crate::i18n::tr_msg(&p)) };
            let note = problem.as_ref().filter(|_| self.drawing.is_some() || !self.design.shapes.is_empty());
            if let Some((at, rotation)) = self.frame {
                let from: Vec<String> = self.design.shapes.iter().filter_map(|s| s.source.clone()).collect();
                self.panel_head(ui, Panel::Place, icons::with("map", tr("On the map")), None, tr("The design was opened from areas on the map. Put back on the map changes them to match it, in one step you can undo, keeping their tags. Make it a new design forgets them, so placing it makes new areas"));
                ui.label(crate::theme::hint(trf("Opened from {ids}; shapes added here go on the map as new", &[("ids", &from.join(", "))])));
                let r = crate::ui::wide_button(ui, problem.is_none(), icons::with("check", tr("Put back on the map")));
                if let Some(p) = note {
                    ui.label(crate::theme::hint(p));
                }
                if r.hovered() && problem.is_none() {
                    self.map_preview = on_map(&self.design, at, rotation);
                }
                if r.on_hover_text(crate::i18n::trf("One step on the map, undone with {undo} there. It moves, adds or takes out nodes and keeps tags", &[("undo", &crate::keymap::shown("edit.undo", "Cmd+Z"))])).clicked() {
                    out.push(ActionCall::new("tool.shape_apply", json!({ "design": self.design, "at": [at.lat(), at.lon()], "rotation": rotation })));
                }
                if crate::ui::wide_button(ui, true, icons::with("file-plus", tr("Make it a new design"))).on_hover_text(tr("Forget where it came from (placing it makes new areas)")).clicked() {
                    self.frame = None;
                    for s in &mut self.design.shapes {
                        s.source = None;
                        for r in &mut s.rings {
                            r.ids.clear();
                            r.way = None;
                        }
                    }
                }
                return;
            }
            self.panel_head(ui, Panel::Place, icons::with("map-pin", tr("Place shape on the map")), None, tr("Each shape becomes an untagged area on the map, with holes a multipolygon; choose its type after. Turned turns it clockwise there. With the pointer on a button, the map shows where it would go"));
            ui.horizontal(|ui| {
                ui.label(crate::ui::field_label(tr("Turned")));
                ui.add(crate::theme::Number::new(&mut self.rotation).range(-360.0..=360.0).speed(0.5).fixed_decimals(1).suffix("°")).on_hover_text(tr("Degrees clockwise"));
            });
            let ok = problem.is_none();
            if let (Some((at, rotation)), true) = (self.bg_frame, self.bg_imagery) {
                let r = crate::ui::wide_button(ui, ok, icons::with("layers", tr("Place over the imagery")));
                if r.hovered() && ok {
                    self.map_preview = on_map(&self.design, at, rotation);
                }
                if r.on_hover_text(tr("Where it lies on the imagery under it here")).clicked() {
                    out.push(ActionCall::new("tool.shape_place", json!({ "design": self.design, "at": [at.lat(), at.lon()], "rotation": rotation })));
                }
            }
            let r = crate::ui::wide_button(ui, ok, icons::with("mouse-pointer-click", tr("Place with a click on the map")));
            if r.on_hover_text(tr("Its middle goes where you click (Esc gives up). Without tags, choose its type after")).clicked() {
                self.want_click = true;
            }
            let r = crate::ui::wide_button(ui, ok, icons::with("map-pin", tr("Place in the middle of the map")));
            if r.hovered() && ok {
                self.map_preview = self.centred_on_map(map_middle);
            }
            if let Some(p) = note {
                ui.label(crate::theme::hint(p));
            }
            if r.on_hover_text(tr("Placed untagged, so choose its type after. Move or turn it there with the usual tools")).clicked() {
                out.push(self.place_call(map_middle));
            }
        });
        ui.add_space(PANEL_GAP);
    }

    fn new_shapes(&mut self, ui: &mut egui::Ui) {
        crate::theme::block(ui, |ui| {
            self.panel_head(ui, Panel::NewShape, icons::with("square-plus", tr("New shape")), None, tr("A rectangle or a regular polygon of the sizes given, or a shape drawn corner by corner on the drawing. A hole is drawn inside the shape picked. Esc finishes drawing"));
            let row = |ui: &mut egui::Ui, (glyph, name): (&str, &str), add: &str, numbers: &mut dyn FnMut(&mut egui::Ui, f32, usize) -> egui::Response| -> bool {
                ui.horizontal(|ui| {
                    ui.add_sized(Vec2::splat(crate::theme::ROW), egui::Label::new(RichText::new(icons::icon(glyph)).size(size::ICON))).on_hover_text(name);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let added = crate::ui::square_icon_button(ui, "plus", false).on_hover_text(add).clicked();
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            let sp = ui.spacing().item_spacing.x;
                            let times = Vec2::new(space::L, crate::theme::ROW);
                            let w = ((ui.available_width() - times.x - 2.0 * sp) / 2.0).max(0.0);
                            numbers(ui, w, 0);
                            ui.add_sized(times, egui::Label::new("×"));
                            numbers(ui, w, 1);
                        });
                        added
                    })
                    .inner
                })
                .inner
            };
            let (rect, poly) = (&mut self.rect, &mut self.poly);
            let add_rect = row(ui, ("square", tr("Rectangle")), tr("Add a rectangle"), &mut |ui, w, i| {
                let r = ui.add(crate::theme::Number::new(&mut rect[i]).step(0.1).range(0.1..=10_000.0).speed(0.1).suffix(" m").width(w));
                r.on_hover_text(if i == 0 { tr("Width") } else { tr("Height") })
            });
            let add_poly = row(ui, ("pentagon", tr("Regular polygon")), tr("Add a regular polygon"), &mut |ui, w, i| {
                if i == 0 {
                    ui.add(crate::theme::Number::new(&mut poly.0).range(3..=64).width(w)).on_hover_text(tr("Sides"))
                } else {
                    ui.add(crate::theme::Number::new(&mut poly.1).step(0.1).range(0.1..=10_000.0).speed(0.1).suffix(" m").width(w)).on_hover_text(tr("Side length"))
                }
            });
            if add_rect {
                self.add_shape(ops::rectangle(self.rect[0], self.rect[1]));
            }
            if add_poly {
                self.add_shape(ops::regular(self.poly.0, self.poly.1));
            }
            {
                let idle = self.drawing.is_none();
                if crate::ui::wide_button(ui, idle, icons::with("pen-line", tr("Draw a shape"))).on_hover_text(tr("Click on the plane to add its corners, then Esc")).clicked() {
                    self.change(|w| {
                        w.design.shapes.push(Shape { rings: vec![Ring::default()], source: None });
                        w.active = w.design.shapes.len() - 1;
                        w.drawing = Some((w.active, 0));
                        w.sel.clear();
                    });
                }
                let can_hole = idle && self.design.shapes.get(self.active).is_some_and(|s| s.rings.first().is_some_and(|r| r.pts.len() >= 3));
                if crate::ui::wide_button(ui, can_hole, icons::with("square-dashed", tr("Draw a hole"))).on_hover_text(tr("For a hole in the shape picked, click its corners inside it, then Esc")).clicked() {
                    self.change(|w| {
                        let s = w.active;
                        w.design.shapes[s].rings.push(Ring::default());
                        w.drawing = Some((s, w.design.shapes[s].rings.len() - 1));
                        w.sel.clear();
                    });
                }
            }
        });
        ui.add_space(PANEL_GAP);
    }

    fn shape_list(&mut self, ui: &mut egui::Ui) {
        let mut remove = None;
        crate::theme::block(ui, |ui| {
            self.panel_head(ui, Panel::Shapes, icons::with("layers", tr("Shapes")), Some(self.design.shapes.len()), tr("The design's shapes, each placed as an area of its own. Click one to pick it. The eye hides it here while you work on the others; it is placed all the same"));
            if self.design.shapes.is_empty() {
                ui.label(crate::theme::hint(tr("None yet")));
            }
            ui.spacing_mut().item_spacing.y = 0.0;
            for s in 0..self.design.shapes.len() {
                let shape = &self.design.shapes[s];
                let (shown, active) = (self.shown(s), s == self.active);
                let points: usize = shape.rings.iter().map(|r| r.pts.len()).sum();
                let holes = shape.rings.len().saturating_sub(1);
                let mut about = vec![crate::i18n::trn("{n} point", "{n} points", points), trf("Perimeter {p} m", &[("p", &format!("{:.2}", ops::perimeter(shape)))])];
                if holes > 0 {
                    about.insert(1, crate::i18n::trn("{n} hole", "{n} holes", holes));
                }
                let area = format!("{:.2} m²", ops::area(shape));
                let name = trf("Shape {n}", &[("n", &(s + 1))]);
                let (rect, resp) = crate::theme::row(ui, crate::theme::ROW, active);
                let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(space::S, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                row.spacing_mut().item_spacing.x = space::S;
                if active {
                    crate::theme::on_accent(&mut row);
                }
                let ink = if shown { row.visuals().text_color() } else { row.visuals().weak_text_color() };
                if crate::theme::row_icon(&mut row, if shown { "eye" } else { "eye-off" }).on_hover_text(if shown { tr("Hide") } else { tr("Show") }).clicked() {
                    self.set_shown(s, !shown);
                }
                row.add(egui::Label::new(RichText::new(icons::icon("pentagon")).color(ink)).selectable(false));
                row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::theme::row_icon(ui, "x").on_hover_text(tr("Remove this shape")).clicked() {
                        remove = Some(s);
                    }
                    ui.add(egui::Label::new(RichText::new(area).color(ink.gamma_multiply(0.7))).selectable(false));
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(RichText::new(name).color(ink)).truncate().selectable(false));
                    });
                });
                if resp.on_hover_text(about.join(" · ")).clicked() {
                    self.active = s;
                }
            }
        });
        ui.add_space(PANEL_GAP);
        if let Some(s) = remove {
            self.change(|w| {
                w.design.shapes.remove(s);
                if s < w.hidden.len() {
                    w.hidden.remove(s);
                }
                w.sel.clear();
                w.drawing = None;
            });
        }
    }

    fn shown(&self, s: usize) -> bool {
        !self.hidden.get(s).copied().unwrap_or(false)
    }

    fn set_shown(&mut self, s: usize, on: bool) {
        if self.hidden.len() <= s {
            self.hidden.resize(s + 1, false);
        }
        self.hidden[s] = !on;
        if !on {
            self.sel.retain(|v| v.shape != s);
        }
    }

    fn anchor_in(&self, b: [f64; 4]) -> [f64; 2] {
        [b[0] + (b[2] - b[0]) * self.anchor.0 as f64 / 2.0, b[1] + (b[3] - b[1]) * (1.0 - self.anchor.1 as f64 / 2.0)]
    }

    fn transform(&mut self, ui: &mut egui::Ui) {
        let Some(b) = self.design.shapes.get(self.active).and_then(ops::shape_bounds) else { return };
        if self.shown_for != Some(self.active) {
            (self.turned, self.slant, self.shown_for) = (0.0, 0.0, Some(self.active));
        }
        let (w, h) = (b[2] - b[0], b[3] - b[1]);
        let at = self.anchor_in(b);
        crate::theme::block(ui, |ui| {
            self.panel_head(ui, Panel::Shape, icons::with("vector-square", &trf("Shape {n}", &[("n", &(self.active + 1))])), None, tr("The shape picked as a whole, from its anchor, the point picked in the small box: X and Y where the anchor is, W and H its size, R a turn and S a slant about it. The link keeps W and H in proportion"));
            ui.horizontal_top(|ui| {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(56.0), Sense::click());
                let p = ui.painter_at(r);
                let inner = r.shrink(10.0);
                let dark = ui.visuals().dark_mode;
                p.rect_filled(inner, 1.0, if dark { Color32::from_gray(92) } else { Color32::from_gray(196) });
                let spot = |c: u8, row: u8| Pos2::new(inner.left() + inner.width() * c as f32 / 2.0, inner.top() + inner.height() * row as f32 / 2.0);
                for c in 0..3u8 {
                    for row in 0..3u8 {
                        let on = (c, row) == self.anchor;
                        let s = if on { 11.0 } else { 6.0 };
                        let fill = if on { if dark { Color32::WHITE } else { Color32::BLACK } } else if dark { Color32::from_gray(160) } else { Color32::from_gray(120) };
                        p.rect_filled(Rect::from_center_size(spot(c, row), Vec2::splat(s)), 1.0, fill);
                    }
                }
                if self.anchor_hover != resp.hovered() {
                    self.anchor_hover = resp.hovered();
                    ui.ctx().request_repaint();
                }
                if let Some(q) = resp.on_hover_text(tr("Where X and Y are measured from, and what turning, slanting and resizing keep in place")).interact_pointer_pos().filter(|_| ui.input(|i| i.pointer.primary_clicked())) {
                    let pick = |v: f32, lo: f32, len: f32| (((v - lo) / len * 2.0).round().clamp(0.0, 2.0)) as u8;
                    self.anchor = (pick(q.x, inner.left(), inner.width()), pick(q.y, inner.top(), inner.height()));
                }
                let si = self.active;
                ui.add_space(space::M);
                ui.vertical(|ui| {
                    let sp = space::S;
                    ui.spacing_mut().item_spacing = Vec2::splat(sp);
                    let lock_w = crate::theme::ROW + sp;
                    let texts = [format!("{:.2} m", at[0]), format!("{:.2} m", at[1]), format!("{w:.2} m"), format!("{h:.2} m"), format!("{:.1}°", self.turned), format!("{:.1}°", self.slant)];
                    let pairs = NumberPairs::new(ui, &["X", "Y", "W", "H", "R", "S"], &texts, lock_w);
                    let (field, name) = (pairs.field, |ui: &mut egui::Ui, t: &str| pairs.name(ui, t));
                    let (mut w_rect, mut h_rect) = (Rect::NOTHING, Rect::NOTHING);
                    ui.horizontal(|ui| {
                        let mut x = at[0];
                        name(ui, "X");
                        let r = ui.add(crate::theme::Number::new(&mut x).step(0.1).speed(0.05).fixed_decimals(2).suffix(" m").width(field));
                        if self.tweak(&r) {
                            ops::translate(&mut self.design.shapes[si], [x - at[0], 0.0]);
                        }
                        NumberPairs::gap(ui);
                        let mut nw = w;
                        name(ui, "W").on_hover_text(tr("Width"));
                        let r = ui.add(crate::theme::Number::new(&mut nw).step(0.1).range(0.01..=100_000.0).speed(0.05).fixed_decimals(2).suffix(" m").width(field));
                        w_rect = r.rect;
                        if self.tweak(&r) && w > 1e-9 {
                            let k = nw / w;
                            ops::scale(&mut self.design.shapes[si], at, k, if self.lock { k } else { 1.0 });
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut y = at[1];
                        name(ui, "Y");
                        let r = ui.add(crate::theme::Number::new(&mut y).step(0.1).speed(0.05).fixed_decimals(2).suffix(" m").width(field));
                        if self.tweak(&r) {
                            ops::translate(&mut self.design.shapes[si], [0.0, y - at[1]]);
                        }
                        NumberPairs::gap(ui);
                        let mut nh = h;
                        name(ui, "H").on_hover_text(tr("Height"));
                        let r = ui.add(crate::theme::Number::new(&mut nh).step(0.1).range(0.01..=100_000.0).speed(0.05).fixed_decimals(2).suffix(" m").width(field));
                        h_rect = r.rect;
                        if self.tweak(&r) && h > 1e-9 {
                            let k = nh / h;
                            ops::scale(&mut self.design.shapes[si], at, if self.lock { k } else { 1.0 }, k);
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut turn = self.turned;
                        name(ui, "R").on_hover_text(tr("Turn, degrees counter-clockwise"));
                        let r = ui.add(crate::theme::Number::new(&mut turn).range(-360.0..=360.0).speed(0.5).fixed_decimals(1).suffix("°").width(field));
                        if self.tweak(&r) {
                            let about = *self.pivot.get_or_insert(at);
                            ops::rotate(&mut self.design.shapes[si], about, turn - self.turned);
                            self.turned = turn;
                        }
                        NumberPairs::gap(ui);
                        let mut slant = self.slant;
                        name(ui, "S").on_hover_text(tr("Slant sideways, degrees"));
                        let r = ui.add(crate::theme::Number::new(&mut slant).range(-80.0..=80.0).speed(0.5).fixed_decimals(1).suffix("°").width(field));
                        if self.tweak(&r) {
                            let about = *self.pivot.get_or_insert(at);
                            ops::shear(&mut self.design.shapes[si], about, self.slant, slant);
                            self.slant = slant;
                        }
                    });
                    let x = w_rect.right() + sp + crate::theme::ROW / 2.0;
                    let mid = (w_rect.center().y + h_rect.center().y) / 2.0;
                    let icon = Rect::from_center_size(Pos2::new(x, mid), Vec2::splat(crate::theme::ROW - sp));
                    let v = ui.visuals();
                    let ink = if self.lock { v.text_color().gamma_multiply(0.7) } else { v.weak_text_color().gamma_multiply(0.4) };
                    let stroke = Stroke::new(1.0, ink);
                    for (y, end) in [(w_rect.center().y, icon.top() - 1.0), (h_rect.center().y, icon.bottom() + 1.0)] {
                        ui.painter().add(egui::Shape::line(vec![Pos2::new(w_rect.right() + 2.0, y), Pos2::new(x, y), Pos2::new(x, end)], stroke));
                    }
                    let glyph = if self.lock { "link" } else { "unlink" };
                    let tip = if self.lock { tr("Width and height kept in proportion") } else { tr("Width and height apart") };
                    if ui.put(icon, egui::Button::new(RichText::new(icons::icon(glyph)).size(size::ROW_ICON)).frame(false)).on_hover_text(tip).clicked() {
                        self.lock = !self.lock;
                    }
                });
            });
        });
        ui.add_space(PANEL_GAP);
    }

    fn plane_turn(&mut self, ui: &mut egui::Ui) {
        if self.design.shapes.is_empty() {
            return;
        }
        crate::theme::block(ui, |ui| {
            self.panel_head(ui, Panel::Axes, icons::with("axis-3d", tr("Axes")), None, tr("The directions x and y the shapes are measured in; W and H, Level, Plumb and the grid follow them. Turning them turns the drawing here, and nothing moves on the map. Side along x lays x along the side after the vertex picked"));
            ui.horizontal_wrapped(|ui| {
                if ui.button(icons::with("rotate-ccw", "+90°")).on_hover_ui(|ui| tool_tip(ui, tr("Turn left"), tr("The drawing a quarter turn to the left. Nothing moves on the map"))).clicked() {
                    self.turn_plane(90.0);
                }
                if ui.button(icons::with("rotate-cw", "−90°")).on_hover_ui(|ui| tool_tip(ui, tr("Turn right"), tr("The drawing a quarter turn to the right. Nothing moves on the map"))).clicked() {
                    self.turn_plane(-90.0);
                }
                let id = egui::Id::unique("shapes_turn_by");
                let mut by: f64 = ui.data(|d| d.get_temp(id)).unwrap_or(15.0);
                ui.add(crate::theme::Number::new(&mut by).range(-180.0..=180.0).speed(0.5).fixed_decimals(1).suffix("°"));
                ui.data_mut(|d| d.insert_temp(id, by));
                if ui.button(tr("Turn")).on_hover_text(tr("Turn the axes so many degrees (the shapes turn as many counter-clockwise here)")).clicked() {
                    self.turn_plane(by);
                }
            });
            {
                let level = (self.sel.len() == 1).then(|| *self.sel.iter().next().unwrap()).and_then(|v| {
                    let ring = &self.design.shapes.get(v.shape)?.rings.get(v.ring)?.pts;
                    let (a, b) = (ring[v.i], ring[(v.i + 1) % ring.len()]);
                    Some(-(b[1] - a[1]).atan2(b[0] - a[0]).to_degrees())
                });
                if crate::ui::wide_button(ui, level.is_some(), icons::with("move-horizontal", tr("Side along x"))).on_hover_text(tr("Turn the axes so x runs along the side after the selected vertex")).clicked()
                    && let Some(d) = level
                {
                    self.turn_plane(d);
                }
            }
        });
        ui.add_space(PANEL_GAP);
    }

    fn tweak(&mut self, r: &egui::Response) -> bool {
        if r.changed() {
            if self.tweaking != Some(r.id) {
                self.change(|_| {});
                self.tweaking = Some(r.id);
            }
            return true;
        }
        if self.tweaking == Some(r.id) && !r.dragged() && !r.has_focus() && !r.is_pointer_button_down_on() {
            self.tweaking = None;
            self.pivot = None;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Key, Modifiers, RawInput};

    fn press(key: Key, modifiers: Modifiers) -> RawInput {
        RawInput { events: vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }], ..Default::default() }
    }

    #[test]
    fn panels_reordered() {
        let all = Panel::ALL.to_vec();
        let o = Panel::reorder(all.clone(), Panel::Place, Some(Panel::NewShape));
        assert_eq!(o[..3], [Panel::Place, Panel::NewShape, Panel::Shapes]);
        assert_eq!(o.len(), all.len());
        let o = Panel::reorder(all.clone(), Panel::NewShape, None);
        assert_eq!((o[0], o[7]), (Panel::Shapes, Panel::NewShape));
        let o = Panel::reorder(all.clone(), Panel::Axes, Some(Panel::Shape));
        assert_eq!(o[..4], [Panel::NewShape, Panel::Shapes, Panel::Axes, Panel::Shape]);
    }

    #[test]
    fn previewed_where_it_is_placed() {
        let mut w = ShapesWindow::default();
        w.add_shape(ops::rectangle(10.0, 4.0));
        w.rotation = 30.0;
        let at = LatLon::from_degrees(19.4443, -99.1668);
        let rings = w.centred_on_map(at);
        let call = w.place_call(at);
        let placed: Design = serde_json::from_value(call.params["design"].clone()).unwrap();
        let want: Vec<LatLon> = placed.shapes[0].rings[0].pts.iter().map(|&p| mapache_mod_shapes::place::to_map(at, 30.0, p)).collect();
        assert_eq!(rings, vec![want]);
        let (lat, lon) = rings[0].iter().fold((0.0, 0.0), |(a, b), p| (a + p.lat(), b + p.lon()));
        assert!((lat / 4.0 - at.lat()).abs() < 1e-7 && (lon / 4.0 - at.lon()).abs() < 1e-7);
    }

    #[test]
    fn flipped_in_place_over_its_anchor() {
        let mut w = ShapesWindow::default();
        w.add_shape(Ring::new(vec![[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [2.0, 4.0]]));
        let b = ops::shape_bounds(&w.design.shapes[0]).unwrap();
        w.anchor = (1, 1);
        w.apply(EditTool::MirrorLeftRight);
        assert_eq!(w.design.shapes.len(), 1, "no copy");
        assert_eq!(ops::shape_bounds(&w.design.shapes[0]), Some(b));
        assert!(w.design.shapes[0].rings[0].pts.contains(&[b[0] + 8.0, b[1] + 4.0]), "the slanted side on the other hand");
        w.anchor = (2, 1);
        w.apply(EditTool::MirrorLeftRight);
        assert_eq!(ops::shape_bounds(&w.design.shapes[0]), Some([b[2], b[1], b[2] + 10.0, b[3]]));
    }

    #[test]
    fn snaps_to_the_grid_drawn() {
        let mut w = ShapesWindow { snap: true, grid: 0.3, zoom: 100.0, ..Default::default() };
        assert_eq!(w.snapped([1.0, 0.4]), [ops::snap(1.0, 0.3), 0.3]);
        w.zoom = 10.0;
        assert_eq!(w.grid_shown(), 1.5);
        assert_eq!(w.snapped([2.0, 0.4]), [1.5, 0.0]);
    }

    #[test]
    fn a_tool_previewed_then_done() {
        let mut w = ShapesWindow::default();
        w.add_shape(Ring::new(vec![[0.0, 0.0], [10.0, 0.5], [10.0, 4.0], [0.0, 4.0]]));
        let v = |i| Vertex { shape: 0, ring: 0, i };
        assert!(w.edited(EditTool::Level).is_none(), "nothing selected");
        w.sel = [v(0), v(1)].into();
        let before = w.design.clone();
        let after = w.edited(EditTool::Level).unwrap();
        assert_eq!(w.design, before, "only shown");
        assert_eq!(after.shapes[0].rings[0].pts[0][1], after.shapes[0].rings[0].pts[1][1]);
        let steps = w.undo.len();
        w.apply(EditTool::Level);
        assert_eq!(w.design, after);
        assert_eq!(w.undo.len(), steps + 1);
    }

    #[test]
    fn opened_again_it_starts_afresh() {
        let at = Some((LatLon::from_degrees(40.0, -3.0), 0.0));
        let from_map = |id: &str| Design { shapes: vec![Shape { rings: vec![ops::rectangle(20.0, 10.0)], source: Some(id.into()) }] };
        let mut w = ShapesWindow::default();
        w.show_design(Some(from_map("w1")), at);
        w.grid = 0.5;
        w.symmetry = Some(Axis::Vertical);
        w.turned = 15.0;
        w.scroll_top = false;
        w.show_design(Some(from_map("w1")), at);
        assert_eq!((w.symmetry, w.turned, w.scroll_top), (Some(Axis::Vertical), 15.0, false));
        w.show_design(Some(from_map("w2")), at);
        assert_eq!((w.symmetry, w.turned, w.scroll_top, w.grid), (None, 0.0, true, 0.5));
        assert_eq!(w.sources(), ["w2"]);
        w.close();
        w.show_design(None, None);
        assert!(w.open && w.design.shapes.is_empty() && w.axes().is_none() && w.undo.is_empty());
        w.add_shape(ops::rectangle(1.0, 1.0));
        w.show_design(None, None);
        assert_eq!(w.design.shapes.len(), 1);
    }

    #[test]
    fn symmetric_points_come_and_go_in_pairs() {
        let mut w = ShapesWindow::default();
        w.add_shape(ops::rectangle(10.0, 4.0));
        w.symmetry = Some(Axis::Vertical);
        let (axis, at) = w.axis().unwrap();
        let v = Vertex { shape: 0, ring: 0, i: 1 };
        let x = w.design.point(v).unwrap()[0];
        let added = ops::insert_symmetric(&mut w.design, v, [x, 1.0], Some((axis, at)));
        assert_eq!(added.len(), 2);
        assert_eq!(w.design.shapes[0].rings[0].pts.len(), 6);
        w.sel = [added[0]].into();
        w.delete_selected();
        assert_eq!(w.design.shapes[0].rings[0].pts.len(), 4);
    }

    #[test]
    fn axes_turned_the_map_stays() {
        let mut w = ShapesWindow::default();
        w.add_shape(ops::rectangle(10.0, 4.0));
        let at = LatLon::from_degrees(19.4443, -99.1668);
        w.frame = Some((at, -30.0));
        let v = Vertex { shape: 0, ring: 0, i: 2 };
        let on_map = |w: &ShapesWindow| {
            let (at, r) = w.frame.unwrap();
            mapache_mod_shapes::place::to_map(at, r, w.design.point(v).unwrap())
        };
        let before = on_map(&w);
        let was = w.design.point(v);
        w.turn_plane(37.5);
        assert_ne!(w.design.point(v), was, "turned here");
        let after = on_map(&w);
        assert!((before.lat() - after.lat()).abs() < 2e-7 && (before.lon() - after.lon()).abs() < 2e-7, "{before:?} {after:?}");
        w.step_back();
        assert_eq!(w.frame.map(|f| f.1), Some(-30.0));
        assert_eq!(w.design.point(v), was);
    }

    #[test]
    fn a_photo_calibrated_by_two_points() {
        let ctx = egui::Context::default();
        let texture = ctx.load_texture("t", egui::ColorImage::filled([4, 2], Color32::WHITE), egui::TextureOptions::LINEAR);
        let mut ph = Photo { name: String::new(), texture, aspect: 0.5, center: [10.0, 5.0], width: 20.0, turn: 0.0, opacity: 1.0 };
        let (a, b) = ([2.0, 1.0], [6.0, 1.0]);
        ph.calibrate(a, b, 6.0, false);
        assert!((ph.width - 30.0).abs() < 1e-9);
        assert!((ph.center[0] - 14.0).abs() < 1e-9 && (ph.center[1] - 7.0).abs() < 1e-9, "{:?}", ph.center);
        let mut ph2 = Photo { name: String::new(), texture: ph.texture.clone(), aspect: 0.5, center: [3.0, 3.0], width: 10.0, turn: 0.0, opacity: 1.0 };
        ph2.calibrate([0.0, 0.0], [3.0, 3.0], 3.0 * 2f64.sqrt(), true);
        assert!((ph2.turn + 45.0).abs() < 1e-9, "{}", ph2.turn);
        assert!((ph2.center[0] - 18f64.sqrt()).abs() < 1e-9 && ph2.center[1].abs() < 1e-9, "{:?}", ph2.center);
    }

    #[test]
    fn its_keys_undo_redo_and_delete_here() {
        let ctx = egui::Context::default();
        let mut w = ShapesWindow::default();
        w.add_shape(ops::rectangle(10.0, 4.0));
        w.add_shape(ops::rectangle(2.0, 2.0));
        assert_eq!(w.design.shapes.len(), 2);
        let mut used = false;
        ctx.run_ui(press(Key::Z, Modifiers::COMMAND), |ui| used = w.keys(ui.ctx())).textures_delta.clear();
        assert!(used && w.design.shapes.len() == 1, "⌘Z undid the second shape");
        ctx.run_ui(press(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT), |ui| used = w.keys(ui.ctx())).textures_delta.clear();
        assert!(used && w.design.shapes.len() == 2, "⇧⌘Z redid it, not undid again");
        w.sel = [Vertex { shape: 0, ring: 0, i: 0 }].into();
        ctx.run_ui(press(Key::Delete, Modifiers::NONE), |ui| used = w.keys(ui.ctx())).textures_delta.clear();
        assert_eq!(w.design.shapes[0].rings[0].pts.len(), 3);
        ctx.run_ui(press(Key::A, Modifiers::NONE), |ui| used = w.keys(ui.ctx())).textures_delta.clear();
        assert!(!used);
    }
}
