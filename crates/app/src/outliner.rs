use eframe::egui::{self, Color32, RichText, Sense, Vec2};
use mapache_editor::{ActionCall, Editor};
use mapache_validator::Severity;
use serde_json::{json, Value};

use crate::icons;
use crate::imagery::{self, Imagery};
use crate::i18n::{tr, trc, trf};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Layers,
    View,
    Issues,
    History,
    Changes,
    Analysis,
}

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Tab::Layers => "layers",
            Tab::View => "view",
            Tab::Issues => "issues",
            Tab::History => "history",
            Tab::Changes => "changes",
            Tab::Analysis => "analysis",
        }
    }

    pub fn from_name(s: &str) -> Option<Tab> {
        let s = if s == "ontologies" { "analysis" } else { s };
        [Tab::Layers, Tab::View, Tab::Issues, Tab::History, Tab::Changes, Tab::Analysis].into_iter().find(|t| t.name() == s)
    }

    pub fn clicked(self, open: bool, current: Tab) -> (bool, Tab) {
        if open && self == current { (false, current) } else { (true, self) }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Data,
    Reference,
    Imagery,
    Photos,
    Notes,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum NoteGroup {
    Mine,
    Open,
    Resolved,
    Hidden,
}

pub struct Overlays<'a> {
    pub photos: &'a mut crate::photos::Photos,
    pub notes: &'a mut crate::notes_ui::Notes,
    pub scale: f64,
    pub notes_server: String,
    pub me: Option<String>,
}

pub(crate) const QUICK_FILTERS: &[(&str, &str, &str, bool)] = &[
    ("Buildings", "building", "building | building:part", false),
    ("Land", "trees", "landuse | natural | leisure", false),
    ("Paths", "footprints", "highway=footway | highway=path | highway=steps | highway=cycleway | highway=bridleway | highway=track", false),
    ("Points", "map-pin", "type:node", false),
    ("Only roads", "route", "highway", true),
    ("Only changes", "file-diff", "modified", true),
    ("Only fixme", "wrench", "fixme | FIXME", true),
];

pub struct Outliner {
    levels: Option<((u64, u64), Vec<i32>)>,
    row_editable: bool,
    row_check: Option<String>,
    row_moves: Option<(bool, bool)>,
    pub tab: Tab,
    pub show_bounds: bool,
    pub veil_osm_maps: bool,
    pub veil_strength: u8,
    pub veil_strength_changed: bool,
    pub veil_strength_done: bool,
    pub show_direction: bool,
    pub show_right_angles: bool,
    pub show_oneway: bool,
    pub highlight_new: bool,
    pub color_sidewalks: bool,
    pub show_lanes: bool,
    pub show_zebras: bool,
    pub earth: bool,
    pub lanes_opacity: u8,
    pub lanes_opacity_changed: bool,
    pub lanes_opacity_done: bool,
    new_filter: String,
    offset_open: Option<usize>,
    offset_name: String,
    transfer_open: Option<usize>,
    transfer: (String, String, f64, bool),
    new_filter_dim: bool,
    renaming: Option<(Kind, usize, String, bool)>,
    confirm_delete: Option<usize>,
    rels_open: rustc_hash::FxHashSet<u64>,
    rels_filter: String,
    rels_cache: rustc_hash::FxHashMap<u64, RelTree>,
    rels_unfolded: rustc_hash::FxHashSet<(u64, mapache_core::RelIdx)>,
    rels_kinds_open: rustc_hash::FxHashSet<(u64, String)>,
    pub hover: Vec<mapache_core::Prim>,
    pub note_hover: Option<i64>,
    notes_open: rustc_hash::FxHashSet<NoteGroup>,
    pub zoom_to: Option<mapache_core::BBox>,
    pub change_hover: Option<mapache_core::Prim>,
    pub poi_on: bool,
    pub poi_hidden: Vec<String>,
    pub view: mapache_core::BBox,
    pub rating: Option<(String, String)>,
    pub analysis: crate::analysis_ui::AnalysisTab,
    pub poi_changed: bool,
    changes: (crate::throttle::Throttled<(u64, u64), mapache_editor::review::Review>, Option<mapache_editor::review::ChangeKind>),
    change_count: crate::throttle::Throttled<(u64, u64), usize>,
    checkable: std::collections::HashMap<u64, crate::throttle::Throttled<u64, bool>>,
}

struct RelTree {
    generation: u64,
    lang: &'static str,
    count: usize,
    built: bool,
    rows: Vec<RelRow>,
    children: Vec<Vec<usize>>,
    roots: Vec<usize>,
    groups: Vec<RelGroup>,
}

struct RelGroup {
    kind: String,
    icon: &'static str,
    rows: Vec<usize>,
}

const SHORT_LIST: usize = 12;

fn kind_groups(rows: &[RelRow]) -> Vec<RelGroup> {
    if rows.len() <= SHORT_LIST {
        return Vec::new();
    }
    let mut at: rustc_hash::FxHashMap<&str, usize> = Default::default();
    let mut groups: Vec<RelGroup> = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let g = *at.entry(&row.kind).or_insert_with(|| {
            groups.push(RelGroup { kind: row.kind.clone(), icon: row.icon, rows: Vec::new() });
            groups.len() - 1
        });
        groups[g].rows.push(i);
    }
    if groups.len() < 2 {
        return Vec::new();
    }
    groups.sort_by_cached_key(|g| g.kind.to_lowercase());
    groups
}

enum Shown {
    Kind(usize, usize, Option<bool>),
    Rel(usize, usize, bool, bool),
}

struct RelRow {
    rel: mapache_core::RelIdx,
    icon: &'static str,
    name: String,
    kind: String,
    key: String,
    missing: usize,
}

impl Default for Outliner {
    fn default() -> Self {
        Outliner {
            levels: None,
            row_editable: false,
            row_check: None,
            row_moves: None,
            tab: Tab::Layers,
            view: mapache_core::BBox::EMPTY,
            rating: None,
            analysis: Default::default(),
            show_bounds: true,
            veil_osm_maps: true,
            veil_strength: mapache_editor::config::OSM_MAP_VEIL,
            veil_strength_changed: false,
            veil_strength_done: false,
            show_direction: true,
            show_right_angles: true,
            show_oneway: true,
            highlight_new: true,
            color_sidewalks: false,
            show_lanes: true,
            show_zebras: true,
            earth: true,
            lanes_opacity: mapache_editor::config::LANES_OPACITY,
            lanes_opacity_changed: false,
            lanes_opacity_done: false,
            new_filter: String::new(),
            new_filter_dim: false,
            offset_open: None,
            offset_name: String::new(),
            transfer_open: None,
            transfer: (String::new(), "footway=sidewalk".into(), 5.0, false),
            renaming: None,
            confirm_delete: None,
            rels_open: Default::default(),
            rels_filter: String::new(),
            rels_cache: Default::default(),
            rels_unfolded: Default::default(),
            rels_kinds_open: Default::default(),
            hover: Vec::new(),
            note_hover: None,
            notes_open: Default::default(),
            zoom_to: None,
            change_hover: None,
            poi_on: true,
            poi_hidden: Vec::new(),
            poi_changed: false,
            changes: Default::default(),
            change_count: Default::default(),
            checkable: Default::default(),
        }
    }
}

#[derive(Default)]
struct RowOut {
    clicked: bool,
    toggle: bool,
    delete: bool,
    fit: bool,
    rename: Option<String>,
    merge: bool,
    check: bool,
    edit: bool,
    convert: bool,
    move_up: bool,
    move_down: bool,
}

const ROW_H: f32 = crate::theme::ROW;

impl Outliner {
    pub fn forget_closed(&mut self, live: &[u64]) {
        self.rels_cache.retain(|uid, _| live.contains(uid));
        self.rels_open.retain(|uid| live.contains(uid));
        self.rels_unfolded.retain(|(uid, _)| live.contains(uid));
        self.rels_kinds_open.retain(|(uid, _)| live.contains(uid));
    }

    fn change_count(&mut self, editor: &Editor, ctx: &egui::Context) -> usize {
        let Some(l) = editor.layer() else { return 0 };
        let (&n, wait) = self.change_count.get((l.uid, l.ds.generation()), std::time::Instant::now(), crate::throttle::EVERY, || mapache_editor::review::listed_count(&l.ds, &l.ds.changes()));
        if let Some(wait) = wait {
            ctx.request_repaint_after(wait);
        }
        n
    }
}

pub(crate) fn level_name(level: i32) -> String {
    match level {
        0 => tr("Ground").to_string(),
        l if l < 0 => format!("−{}", -l),
        l => format!("+{l}"),
    }
}

fn active_filters(editor: &Editor) -> usize {
    let f = &editor.view.filters;
    let on = if f.off { 0 } else { f.filters.iter().filter(|f| f.enabled).count() };
    on + usize::from(!f.only.is_empty())
}

impl Outliner {
    pub fn imagery_reordered(&mut self, order: &[usize]) {
        self.offset_open = self.offset_open.map(|i| imagery::moved(order, i));
    }

    pub fn ask_close(&mut self, i: usize) {
        self.confirm_delete = Some(i);
    }

    pub fn rail(&mut self, ui: &mut egui::Ui, editor: &Editor, open: bool) -> Option<Tab> {
        let mut clicked = None;
        ui.spacing_mut().item_spacing.y = 4.0;
        let issues = editor.issues();
        let analysis = editor.modules().any(|(m, on)| m.id == "analysis" && on);
        if !analysis && self.tab == Tab::Analysis {
            self.tab = Tab::Layers;
        }
        let tabs = [(Tab::Layers, "layers", tr("Layers")), (Tab::View, "eye", tr("View: filters")), (Tab::Issues, "triangle-alert", tr("Issues")), (Tab::Analysis, "chart-no-axes-combined", tr("Analysis")), (Tab::Changes, "file-diff", tr("Changes to upload")), (Tab::History, "history", tr("History"))];
        for (tab, icon, tip) in tabs.into_iter().filter(|(t, ..)| *t != Tab::Analysis || analysis) {
            if matches!(tab, Tab::Issues | Tab::Changes) {
                let (r, _) = ui.allocate_exact_size(Vec2::new(28.0, crate::theme::space::M), egui::Sense::hover());
                let y = r.center().y;
                ui.painter().line_segment([egui::pos2(r.left() + crate::theme::space::S, y), egui::pos2(r.right() - crate::theme::space::S, y)], ui.visuals().widgets.noninteractive.bg_stroke);
            }
            let on = open && self.tab == tab;
            let b = crate::theme::toolbar_toggle(icon, on);
            let filters = if tab == Tab::View { active_filters(editor) } else { 0 };
            let changed = if tab == Tab::Changes { self.change_count(editor, ui.ctx()) } else { 0 };
            let tip = if changed > 0 { format!("{tip} · {}", crate::i18n::trnf("{n} change", "{n} changes", changed, &[("n", &changed)])) } else { tip.to_string() };
            let tip = if filters > 0 { format!("{tip} · {}", crate::i18n::trnf("{n} filter on", "{n} filters on", filters, &[("n", &filters)])) } else { tip.to_string() };
            let r = ui.add(b).on_hover_text(tip);
            if r.clicked() {
                clicked = Some(tab);
            }
            let badge = |n: usize| {
                let (fill, ink) = (Color32::BLACK, Color32::WHITE);
                let text = if n > 99 { "99+".to_string() } else { n.to_string() };
                let font = egui::FontId::proportional(9.5);
                let galley = ui.painter().layout_no_wrap(text, font, ink);
                let w = (galley.size().x + 6.0).max(14.0);
                let rect = egui::Rect::from_center_size(r.rect.right_top() + Vec2::new(-4.0, 4.0), Vec2::new(w, 14.0));
                ui.painter().rect(rect, 7.0, fill, egui::Stroke::new(1.5, ui.visuals().panel_fill), egui::StrokeKind::Outside);
                ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
            };
            if tab == Tab::Issues && !issues.is_empty() {
                badge(issues.len());
            }
            if filters > 0 {
                badge(filters);
            }
            if changed > 0 {
                badge(changed);
            }
        }
        clicked
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, editor: &Editor, imagery: &mut Imagery, overlays: Overlays) -> (Vec<ActionCall>, Vec<&'static str>) {
        self.hover.clear();
        let mut calls = Vec::new();
        let mut cmds = Vec::new();
        match self.tab {
            Tab::Layers => self.layers_tab(ui, editor, imagery, overlays, &mut calls, &mut cmds),
            Tab::View => self.view_tab(ui, editor, &mut calls, &mut cmds),
            Tab::Issues => issues_tab(ui, editor, &mut calls, &mut cmds),
            Tab::History => {
                let o = crate::history_list::ui(ui, editor, &mut calls);
                if !o.hover.is_empty() {
                    self.hover = o.hover;
                }
                if o.zoom_to.is_some() {
                    self.zoom_to = o.zoom_to;
                }
            }
            Tab::Changes => self.changes_tab(ui, editor, &mut calls, &mut cmds),
            Tab::Analysis => crate::analysis_ui::tab(ui, &mut self.analysis, editor, self.view, &mut calls, &mut self.hover),
        }
        (calls, cmds)
    }

    fn changes_tab(&mut self, ui: &mut egui::Ui, editor: &Editor, calls: &mut Vec<ActionCall>, cmds: &mut Vec<&'static str>) {
        crate::theme::panel_title(ui, tr("Changes to upload"), |ui| {
            let any = self.change_count(editor, ui.ctx()) > 0;
            if crate::theme::icon_button_if(ui, any, "cloud-upload").on_hover_text(tr("Review & upload…")).clicked() {
                cmds.push("app.review");
            }
        });
        let Some(l) = editor.layer() else {
            crate::ui::empty_state(ui, tr("No data layer"));
            return;
        };
        if self.changes.0.key().is_some_and(|k| k.0 != l.uid) {
            self.changes.0 = Default::default();
        }
        let (throttled, filter) = (&mut self.changes.0, &mut self.changes.1);
        let (review, wait) = throttled.get((l.uid, l.ds.generation()), std::time::Instant::now(), crate::throttle::EVERY, || mapache_editor::review::review(&l.ds, &editor.presets, &l.ds.changes()));
        if let Some(wait) = wait {
            ui.ctx().request_repaint_after(wait);
        }
        let (c, m, d) = review.counts;
        if c + m + d == 0 {
            ui.label(RichText::new(tr("This layer has no changes to upload.")).weak());
            return;
        }
        crate::review::kind_filters(ui, review.listed(), filter);
        ui.add_space(crate::theme::space::S);
        let there = |p: mapache_core::Prim| match p {
            mapache_core::Prim::Node(n) => (n.0 as usize) < l.ds.node_count(),
            mapache_core::Prim::Way(w) => (w.0 as usize) < l.ds.way_count(),
            mapache_core::Prim::Relation(r) => (r.0 as usize) < l.ds.relation_count(),
        };
        let items: Vec<_> = review.items.iter().filter(|i| there(i.prim) && filter.is_none_or(|f| i.kind == f)).collect();
        let mut out = Vec::new();
        crate::review::change_rows(ui, l, &editor.data_server().web, &items, &mut out);
        for o in out {
            match o {
                crate::review::Out::Call(c) => calls.push(c),
                crate::review::Out::App(id) => cmds.push(id),
                crate::review::Out::Zoom(b) => self.zoom_to = Some(b),
                crate::review::Out::Hover(p) => self.change_hover = Some(p),
                crate::review::Out::UndoAgent(n) => calls.extend((0..n).map(|_| mapache_editor::ActionCall::new("edit.undo", serde_json::json!({})))),
            }
        }
    }

    fn view_tab(&mut self, ui: &mut egui::Ui, editor: &Editor, calls: &mut Vec<ActionCall>, cmds: &mut Vec<&'static str>) {
        let view = &editor.view;
        crate::theme::panel_title(ui, tr("View"), |_| {});
        let mut shade = self.show_bounds;
        if ui.checkbox(&mut shade, tr("Shade areas not downloaded"))
            .on_hover_text(tr("Outside the downloaded areas objects may be missing, so drawing or connecting there can duplicate or miss what exists."))
            .changed()
        {
            cmds.push("ui.toggle_download_bounds");
        }
        let mut veil = self.veil_osm_maps;
        if ui.checkbox(&mut veil, tr("Dim OSM maps under the data"))
            .on_hover_text(tr("Maps drawn from OSM, like OpenStreetMap Carto, show the same streets and names as your data. Dimming them where the data is makes your data stand out. Aerial imagery is never dimmed."))
            .changed()
        {
            cmds.push("ui.toggle_osm_map_veil");
        }
        if self.veil_osm_maps {
            ui.indent("osm_map_veil", |ui| {
                let r = crate::theme::percent_slider(ui, &mut self.veil_strength, 10..=90, tr("Strength")).on_hover_text(tr("How much maps drawn from OSM are dimmed where the data is. Lower it to read them better"));
                self.veil_strength_changed |= r.changed();
                self.veil_strength_done |= r.drag_stopped() || (r.changed() && !r.dragged());
            });
        }
        let mut direction = self.show_direction;
        if ui.checkbox(&mut direction, tr("Show direction of selected ways"))
            .on_hover_text(tr("Arrows along a selected one-way street show where traffic goes; along other ways (not streets), the way's direction."))
            .changed()
        {
            cmds.push("ui.toggle_way_direction");
        }
        let mut right = self.show_right_angles;
        if ui.checkbox(&mut right, tr("Show right angles of the selected way"))
            .on_hover_text(tr("On a selected closed way (a building, an area), a square marks each corner of exactly 90°, as Orthogonalize leaves them."))
            .changed()
        {
            cmds.push("ui.toggle_right_angles");
        }
        let mut oneway = self.show_oneway;
        if ui.checkbox(&mut oneway, tr("Show one-way streets"))
            .on_hover_text(tr("Solid arrows along one-way streets, in each street's color, pointing where traffic goes."))
            .changed()
        {
            cmds.push("ui.toggle_oneway_arrows");
        }
        let mut new = self.highlight_new;
        if ui.checkbox(&mut new, tr("Highlight new objects"))
            .on_hover_text(tr("A green halo under ways you added that aren't uploaded yet (pieces of a split way too); they keep their own color."))
            .changed()
        {
            cmds.push("ui.toggle_new_highlight");
        }
        if editor.modules().any(|(m, on)| on && m.id == "sidewalks") {
            let mut c = self.color_sidewalks;
            if ui.checkbox(&mut c, tr("Color sidewalks by surface")).on_hover_text(tr("Sidewalks and crossings drawn apart in their surface's color; magenta where it isn't mapped yet")).changed() {
                cmds.push("ui.toggle_sidewalk_colors");
            }
            if self.color_sidewalks {
                ui.indent("sidewalk_legend", |ui| {
                    let surfaces = mapache_mod_sidewalks::SURFACES.iter().map(|(s, c)| (crate::theme::rgb(*c), tr(&s.replace([':', '_'], " ")).to_string()));
                    crate::ui::legend(ui, surfaces.chain([(crate::theme::rgb([0xd0, 0x40, 0xc8]), tr("no surface").to_string())]));
                });
            }
        }
        if editor.modules().any(|(m, on)| on && m.id == "ontology") {
            crate::ontology_ui::rating_picker(ui, &mut self.rating);
        }
        if editor.modules().any(|(m, on)| on && m.id == "lanes") {
            let mut c = self.show_lanes;
            if ui.checkbox(&mut c, tr("Roads with their lanes")).on_hover_text(tr("Zoomed in, roads drawn as wide as their lanes, with markings, turn arrows, bus and bike lanes")).changed() {
                cmds.push("ui.toggle_lanes");
            }
            if self.show_lanes {
                ui.indent("lanes_options", |ui| {
                    let mut z = self.show_zebras;
                    if ui.checkbox(&mut z, tr("Zebra crossings")).on_hover_text(tr("Marked pedestrian crossings painted on roads drawn with lanes")).changed() {
                        cmds.push("ui.toggle_zebras");
                    }
                    let r = crate::theme::percent_slider(ui, &mut self.lanes_opacity, 20..=100, tr("Opacity")).on_hover_text(tr("How opaque roads drawn with their lanes are. Lower it to see the imagery's markings under them"));
                    self.lanes_opacity_changed |= r.changed();
                    self.lanes_opacity_done |= r.drag_stopped() || (r.changed() && !r.dragged());
                });
            }
        }
        if ui.checkbox(&mut self.poi_on, tr("Icons on points")).on_hover_text(tr("The preset's icon (or yours, Settings → Map) on tagged points when zoomed in")).changed() {
            self.poi_changed = true;
        }
        if self.poi_on {
            ui.indent("poi_groups", |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (id, name, icon) in crate::poi::GROUPS {
                        let mut on = !self.poi_hidden.iter().any(|h| h == id);
                        if ui.checkbox(&mut on, icons::with(icon, tr(name))).changed() {
                            self.poi_hidden.retain(|h| h != id);
                            if !on {
                                self.poi_hidden.push(id.to_string());
                            }
                            self.poi_changed = true;
                        }
                    }
                });
            });
        }

        crate::theme::section_after_rule(ui, tr("Filters"), None, |ui| {
            let f = &view.filters;
            if (f.is_active() || f.any_set()) && ui.button(tr("Clear")).on_hover_text(tr("Show everything")).clicked() {
                calls.push(ActionCall::new("filter.clear", Value::Null));
            }
            if f.any_set() {
                let mut on = !f.off;
                if ui.checkbox(&mut on, trc("view filters", "On")).on_hover_text(crate::keymap::with_key(tr("View filters: on/off"), "filter.toggle")).changed() {
                    calls.push(ActionCall::new("filter.toggle", json!({ "on": on })));
                }
            }
        });
        if let Some(l) = editor.layer() {
            let key = (l.uid, l.ds.generation());
            if self.levels.as_ref().is_none_or(|c| c.0 != key) {
                let found: std::collections::BTreeSet<i32> = l.ds.way_indices().filter(|&w| l.ds.is_live(mapache_core::Prim::Way(w))).map(|w| mapache_core::filter::level(&l.ds, mapache_core::Prim::Way(w))).collect();
                self.levels = Some((key, found.into_iter().collect()));
            }
            let levels = self.levels.as_ref().map(|c| c.1.clone()).unwrap_or_default();
            if levels.len() > 1 {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(crate::theme::space::S);
                    // TRANSLATORS: map levels (underground, ground, bridges), not floors.
                    ui.label(trc("map levels", "Levels"));
                    let hidden = &view.filters.hidden_levels;
                    for &lv in &levels {
                        let shown = !hidden.contains(&lv);
                        let text = level_name(lv);
                        let tip = match lv {
                            0 => tr("On the ground").to_string(),
                            l if l < 0 => trf("Underground, level {n} (tunnels, the metro…)", &[("n", &l)]),
                            l => trf("Above the ground, level {n} (bridges…)", &[("n", &l)]),
                        };
                        if ui.add(egui::Button::selectable(shown, text)).on_hover_text(tip).clicked() {
                            let mut next: Vec<i32> = hidden.clone();
                            if shown {
                                next.push(lv);
                            } else {
                                next.retain(|&x| x != lv);
                            }
                            calls.push(ActionCall::new("filter.levels", json!({ "hidden": next })));
                        }
                    }
                });
            }
        }
        const QUICK: &[(&str, &str, &str, bool)] = QUICK_FILTERS;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(crate::theme::space::S);
            for (label, icon, query, invert) in QUICK {
                let existing = view.filters.filters.iter().position(|f| f.text == *query && f.invert == *invert);
                let on = existing.is_some_and(|i| view.filters.filters[i].enabled);
                let tip = if *invert { trf("Hide everything except: {query}", &[("query", query)]) } else { trf("Hide: {query}", &[("query", query)]) };
                if ui.add(egui::Button::new(icons::with(icon, tr(label))).selected(on)).on_hover_text(tip).clicked() {
                    calls.push(match existing {
                        Some(i) => ActionCall::new("filter.set", json!({ "index": i })),
                        None => ActionCall::new("filter.add", json!({ "query": query, "invert": invert })),
                    });
                }
            }
        });
        ui.add_space(crate::theme::space::M);
        for (i, f) in view.filters.filters.iter().enumerate() {
            ui.horizontal(|ui| {
                let mut on = f.enabled;
                if ui.checkbox(&mut on, "").on_hover_text(tr("On / off")).changed() {
                    calls.push(ActionCall::new("filter.set", json!({ "index": i, "enabled": on })));
                }
                let (icon, tip, next) = match f.mode {
                    mapache_core::filter::FilterMode::Hide => ("eye-off", "Hides matches · click to dim instead", "dim"),
                    mapache_core::filter::FilterMode::Dim => ("eye-dashed", "Dims matches · click to hide instead", "hide"),
                };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let icon_btn = |ui: &mut egui::Ui, name: &str, on: bool| {
                        let color = if on { ui.visuals().selection.stroke.color } else { ui.visuals().text_color() };
                        ui.add(egui::Button::new(RichText::new(icons::icon(name)).size(crate::theme::size::ROW_ICON).color(color)).frame(on).selected(on).min_size(Vec2::new(20.0, 20.0)))
                    };
                    if icon_btn(ui, "x", false).on_hover_text(tr("Remove")).clicked() {
                        calls.push(ActionCall::new("filter.remove", json!({ "index": i })));
                    }
                    if icon_btn(ui, "circle-off", f.invert).on_hover_text(tr("Invert: apply to everything that does NOT match")).clicked() {
                        calls.push(ActionCall::new("filter.set", json!({ "index": i, "invert": !f.invert, "enabled": true })));
                    }
                    if icon_btn(ui, icon, false).on_hover_text(tip).clicked() {
                        calls.push(ActionCall::new("filter.set", json!({ "index": i, "mode": next, "enabled": true })));
                    }
                    let w = ui.available_width().max(10.0);
                    let text = if f.invert { trf("not {query}", &[("query", &f.text)]) } else { f.text.clone() };
                    let color = if f.enabled && !view.filters.off { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
                    let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::monospace(crate::theme::size::SMALL), color);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(w);
                    let galley = ui.fonts_mut(|fo| fo.layout_job(job));
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
                    ui.painter().galley(egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0), galley, color);
                    resp.on_hover_text(&f.text);
                });
            });
        }
        ui.add_space(crate::theme::space::S);
        let w = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(w, crate::theme::ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mode = if self.new_filter_dim { "dim" } else { "hide" };
            if ui.add(egui::Button::new(if self.new_filter_dim { tr("Dim") } else { tr("Hide") }).min_size(Vec2::new(48.0, 0.0))).on_hover_text(tr("What the new filter does")).clicked() {
                self.new_filter_dim = !self.new_filter_dim;
            }
            let r = ui.add(crate::ui::TextEdit::singleline(&mut self.new_filter).hint_text(tr("+ filter, e.g. landuse")).desired_width(ui.available_width().max(40.0)));
            let submit = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if submit && !self.new_filter.trim().is_empty() {
                calls.push(ActionCall::new("filter.add", json!({ "query": self.new_filter.trim(), "mode": mode })));
                self.new_filter.clear();
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::theme::hint(tr("key · key=value · key~text · -key · name:* · type:way · n123 · modified · new · a | b")));
            crate::query_help::button(ui);
        });
    }

    fn layers_tab(&mut self, ui: &mut egui::Ui, editor: &Editor, imagery: &mut Imagery, overlays: Overlays, calls: &mut Vec<ActionCall>, cmds: &mut Vec<&'static str>) {
        crate::theme::panel_title(ui, tr("Layers"), |_| {});

        crate::theme::scroll(ui, |ui| {
            let n = editor.layers().len();
            if section_header(ui, "data", tr("Data"), tr("Add data"), Some(n), |ui| {
                if ui.button(icons::with("folder-open", tr("Open file…"))).clicked() {
                    cmds.push("app.open_dialog");
                    ui.close();
                }
                if ui.button(icons::with("file-plus", tr("New data layer"))).clicked() {
                    calls.push(ActionCall::new("file.new", serde_json::Value::Null));
                    ui.close();
                }
                ui.separator();
                if ui.button(icons::with("cloud-download", tr("Download area…"))).clicked() {
                    cmds.push("app.download_area");
                    ui.close();
                }
                if ui.button(icons::with("cloud-download", tr("Download visible area"))).clicked() {
                    cmds.push("app.download_view");
                    ui.close();
                }
                if ui.button(icons::with("search", tr("Download with a query…"))).on_hover_text(tr("Objects matching a query, from openstreetmap.org (Overpass)")).clicked() {
                    cmds.push("app.query_download");
                    ui.close();
                }
                if ui.button(icons::with("cloud-download", tr("Download objects…"))).on_hover_text(tr("By their ids (w123) or their openstreetmap.org addresses")).clicked() {
                    cmds.push("app.download_object");
                    ui.close();
                }
            }) {
                let active = editor.active_index();
                for (i, l) in editor.layers().iter().enumerate() {
                    let foreign = l.server().is_some_and(|s| s != editor.server.web);
                    let unknown = l.server().is_none() && l.ds.has_server_objects() && !l.ds.upload_never;
                    let checkable = unknown && {
                        let (&c, wait) = self.checkable.entry(l.uid).or_default().get(l.ds.generation(), std::time::Instant::now(), crate::throttle::EVERY, || mapache_editor::download::can_check(&l.ds));
                        if let Some(wait) = wait {
                            ui.ctx().request_repaint_after(wait);
                        }
                        c
                    };
                    let here = tr(&mapache_editor::server_label(&editor.server.web)).to_string();
                    let icon = if foreign { "globe" } else if unknown { "file-question-mark" } else if l.is_dirty() { "file-pen" } else { "file" };
                    let tip = match (foreign, unknown, l.is_dirty()) {
                        (true, ..) => trf("From {from} · can't be uploaded to {server}", &[("from", &tr(&mapache_editor::server_label(l.server().unwrap_or_default()))), ("server", &here)]),
                        (false, true, _) if checkable => trf("From a file that doesn't say its server · its menu checks it against {server}", &[("server", &here)]),
                        (false, true, _) => tr("From a file that doesn't say its server").to_string(),
                        (false, false, true) => tr("Unsaved changes").to_string(),
                        (false, false, false) => tr("Data layer").to_string(),
                    };
                    self.row_check = checkable.then(|| here.clone());
                    let r = self.row(ui, Kind::Data, i, icon, &l.name, l.visible, active == Some(i), &tip, None);
                    self.row_check = None;
                    if r.check {
                        if active != Some(i) {
                            calls.push(ActionCall::new("layer.activate", json!({ "index": i })));
                        }
                        calls.push(ActionCall::new("osm.match_server", json!({ "server": editor.server.key() })));
                    }
                    if r.clicked && active != Some(i) {
                        calls.push(ActionCall::new("layer.activate", json!({ "index": i })));
                    }
                    if r.toggle {
                        calls.push(ActionCall::new("layer.set_visible", json!({ "index": i, "visible": !l.visible })));
                    }
                    if let Some(name) = r.rename {
                        calls.push(ActionCall::new("layer.rename", json!({ "index": i, "name": name })));
                    }
                    if r.merge {
                        calls.push(ActionCall::new("layer.merge", json!({ "from": i })));
                    }
                    if r.delete {
                        calls.push(ActionCall::new("layer.close", json!({ "index": i })));
                    }
                    self.relations(ui, editor, i, active == Some(i), calls, cmds);
                }
                self.checkable.retain(|uid, _| editor.layers().iter().any(|l| l.uid == *uid));
            }
            let n = editor.references().len();
            if section_header(ui, "reference", tr("Reference"), tr("Add a reference layer"), Some(n), |ui| {
                if ui.button(icons::with("map", tr("Open reference layer…"))).on_hover_text(tr("GeoJSON, KML, KMZ, Shapefile or GPX")).clicked() {
                    cmds.push("app.open_reference");
                    ui.close();
                }
                if ui.button(icons::with("route", tr("Your GPS traces…"))).on_hover_text(tr("Your traces on OpenStreetMap, to open one as a reference layer")).clicked() {
                    cmds.push("app.gpx_mine");
                    ui.close();
                }
                if ui.button(icons::with("footprints", tr("GPS traces in view"))).on_hover_text(tr("Every public trace on OpenStreetMap in the view, together as one reference layer")).clicked() {
                    cmds.push("app.gpx_area");
                    ui.close();
                }
            }) {
                for (i, r) in editor.references().iter().enumerate() {
                    let tip = crate::i18n::trn("{n} feature", "{n} features", r.data.features.len());
                    let o = self.row(ui, Kind::Reference, i, "map", &r.name, r.visible, false, &tip, None);
                    if o.fit {
                        self.zoom_to = Some(r.data.bbox());
                    }
                    if o.toggle {
                        calls.push(ActionCall::new("reference.set_visible", json!({ "index": i, "visible": !r.visible })));
                    }
                    if let Some(name) = o.rename {
                        calls.push(ActionCall::new("reference.rename", json!({ "index": i, "name": name })));
                    }
                    if o.delete {
                        calls.push(ActionCall::new("reference.close", json!({ "index": i })));
                    }
                    if o.convert {
                        calls.push(ActionCall::new("reference.to_data", json!({ "index": i })));
                    }
                    if let Some(t) = &r.task {
                        ui.indent(("tm_task", i), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(crate::theme::hint(trf("Task {tasks} of Tasking Manager project #{project}", &[("tasks", &t.task_list()), ("project", &t.project)])));
                                if let Some(page) = t.page()
                                    && ui.small_button(icons::icon("external-link")).on_hover_text(tr("The project's tasks in the Tasking Manager (lock, mark as mapped or validate them there)")).clicked()
                                {
                                    ui.ctx().open_url(egui::OpenUrl::new_tab(page));
                                }
                            });
                        });
                    }
                    let mut props: Vec<&str> = r
                        .data
                        .features
                        .iter()
                        .filter(|f| f.parts.iter().any(|g| matches!(g, mapache_io::vector::Geometry::Point(_))))
                        .flat_map(|f| f.properties.iter().map(|(k, _)| k.as_str()))
                        .collect();
                    props.sort_unstable();
                    props.dedup();
                    if o.clicked && !props.is_empty() {
                        self.transfer_open = if self.transfer_open == Some(i) { None } else { Some(i) };
                    }
                    if self.transfer_open == Some(i) && !props.is_empty() {
                        let (prop, query, meters, overwrite) = &mut self.transfer;
                        if !props.contains(&prop.as_str()) {
                            *prop = props.iter().find(|p| **p == "surface").unwrap_or(&props[0]).to_string();
                        }
                        ui.indent(("transfer", i), |ui| {
                            ui.label(crate::theme::hint(tr("Copy a property of its points to the ways nearby (most common value)")));
                            crate::ui::select(("transfer_prop", i)).selected_text(prop.as_str()).show_ui(ui, |ui| {
                                for p in &props {
                                    ui.selectable_value(prop, p.to_string(), *p);
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(crate::theme::hint(tr("to")));
                                ui.add(crate::ui::TextEdit::singleline(query).desired_width(130.0).font(egui::TextStyle::Monospace));
                            });
                            ui.horizontal(|ui| {
                                ui.add(crate::theme::Number::new(meters).step(0.5).range(0.5..=100.0).speed(0.5).suffix(" m"));
                                ui.checkbox(overwrite, tr("replace values"));
                            });
                            if ui.button(icons::with("arrow-right-left", tr("Copy to the ways"))).clicked() {
                                calls.push(ActionCall::new("reference.transfer_tag", json!({ "layer": i, "property": prop, "match": query, "meters": meters, "overwrite": overwrite })));
                            }
                        });
                    }
                }
            }
            let n = imagery.layers.len();
            let mut delete = None;
            let mut add_custom = None;
            let mut ask_offsets = None;
            let mut drag_imagery = None;
            let mut reorder = None;
            let imagery_n = imagery.layers.len();
            if section_header(ui, "imagery", tr("Imagery"), tr("Add imagery"), Some(imagery_n), |ui| {
                if !self.earth {
                    ui.label(crate::theme::hint(tr("Imagery of real places isn't offered, because this map's places aren't on Earth.")));
                }
                for s in imagery.offered() {
                    if ui.button(icons::with("image", &s.name)).clicked() {
                        imagery.add(s);
                        ui.close();
                    }
                }
                let (mut forget, mut edit) = (None, None);
                for (i, c) in imagery.custom.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.button(icons::with("image", &c.name)).on_hover_text(&c.url).clicked() {
                            add_custom = Some(i);
                        }
                        if crate::theme::icon_button(ui, "pencil").on_hover_text(tr("Edit this imagery")).clicked() {
                            edit = Some(i);
                        }
                        if crate::theme::icon_button(ui, "trash-2").on_hover_text(tr("Forget this imagery")).clicked() {
                            forget = Some(i);
                        }
                    });
                }
                if let Some(i) = forget {
                    imagery.forget_custom(i);
                }
                if let Some(i) = edit {
                    imagery.edit_custom(i);
                    ui.close();
                }
                if add_custom.is_some() {
                    ui.close();
                }
                ui.separator();
                if ui
                    .add_enabled(self.earth, egui::Button::new(icons::with("library", tr("Imagery for this area…"))))
                    .on_hover_text(tr("Aerial photos and maps from the editor-layer-index"))
                    .on_disabled_hover_text(tr("Aerial photos and maps are of real places, and this map's places aren't on Earth"))
                    .clicked()
                {
                    imagery.browser.open = true;
                    ui.close();
                }
                if ui.button(icons::with("link", tr("From an address…"))).on_hover_text(tr("Tiles or a WMS of your own, by their address")).clicked() {
                    imagery.address.open = true;
                    ui.close();
                }
            }) {
                for i in (0..n).rev() {
                    let (name, visible, mut opacity) = {
                        let l = &imagery.layers[i];
                        (l.name.clone(), l.visible, l.opacity)
                    };
                    let tip = trf("{name} · click to adjust the offset", &[("name", &imagery.layers[i].source.name)]);
                    let source_id = imagery.layers[i].source.id.clone();
                    let saved = imagery.custom.iter().position(|c| imagery::Source::custom(c).id == source_id);
                    self.row_editable = saved.is_some();
                    self.row_moves = Some((i + 1 < n, i > 0));
                    let o = self.row(ui, Kind::Imagery, i, "image", &name, visible, false, &tip, Some(&mut opacity));
                    self.row_editable = false;
                    self.row_moves = None;
                    if o.move_up {
                        reorder = Some((i, i + 1));
                    } else if o.move_down {
                        reorder = Some((i, i - 1));
                    }
                    if let (true, Some(s)) = (o.edit, saved) {
                        imagery.edit_custom(s);
                    }
                    let l = &mut imagery.layers[i];
                    l.opacity = opacity;
                    if o.clicked {
                        self.offset_open = if self.offset_open == Some(i) { None } else { Some(i) };
                    }
                    if self.offset_open == Some(i) || l.offset != [0.0, 0.0] || l.is_moving() {
                        ui.horizontal(|ui| {
                            ui.add_space(crate::theme::space::S);
                            let moving = l.is_moving();
                            let tip = if moving { tr("Stop moving it") } else { tr("Move the imagery by dragging it on the map, to line it up with GPS traces or other imagery") };
                            if ui.add(egui::Button::new(icons::icon("move")).selected(moving)).on_hover_text(tip).clicked() {
                                drag_imagery = Some((i, !moving));
                            }
                            let width = crate::theme::Number::<f64>::width_for(ui, "-888888.88 m N");
                            let range = -imagery::MAX_OFFSET..=imagery::MAX_OFFSET;
                            ui.add(crate::theme::Number::new(&mut l.offset[0]).step(0.1).speed(0.1).suffix(" m E").range(range.clone()).formatter(|m, _| imagery::offset_text(m)).width(width));
                            ui.add(crate::theme::Number::new(&mut l.offset[1]).step(0.1).speed(0.1).suffix(" m N").range(range).formatter(|m, _| imagery::offset_text(m)).width(width));
                            if crate::theme::icon_button_if(ui, l.offset != [0.0, 0.0], "rotate-ccw").on_hover_text(tr("No offset")).clicked() {
                                l.clear_offset();
                            }
                            if imagery::saved_offsets_menu(ui, l, &mut imagery.saved_offsets, &mut self.offset_name, imagery.view_center) {
                                imagery.settings_changed = true;
                            }
                            if crate::theme::icon_button(ui, "users").on_hover_text(tr("Offsets others measured for this imagery near here (Imagery Offset Database)")).clicked() {
                                ask_offsets = Some(i);
                            }
                        });
                    }
                    if o.toggle {
                        l.toggle_visible();
                    }
                    if let Some(name) = o.rename {
                        l.name = name;
                    }
                    if o.delete {
                        delete = Some(i);
                    }
                }
                if let Some(e) = &imagery.last_error {
                    let c = crate::theme::warning(ui);
                    ui.label(RichText::new(crate::i18n::tr_msg(e)).small().color(c));
                }
            }
            match drag_imagery {
                Some((i, true)) => imagery.start_moving(i),
                Some((_, false)) => {
                    imagery.stop_moving(true);
                }
                None => {}
            }
            if let Some(i) = delete {
                imagery.layers.remove(i);
            }
            if let Some(order) = reorder.and_then(|(from, to)| imagery.move_layer(from, to)) {
                self.imagery_reordered(&order);
            }
            if let Some(i) = ask_offsets {
                imagery.ask_offsets(i, ui.ctx());
            }
            if let Some(c) = add_custom.and_then(|i| imagery.custom.get(i)) {
                let s = std::sync::Arc::new(imagery::Source::custom(c));
                imagery.add(s);
            }

            let Overlays { photos, notes, scale, notes_server, me } = overlays;
            let n = photos.layers.len() + notes.added as usize;
            let (mut toggle_photo, mut remove_photo) = (None, None);
            if section_header(ui, "photos", tr("Photos and notes"), tr("Add photos or notes"), Some(n), |ui| {
                if ui.button(icons::with("camera", tr("Panoramax photos"))).on_hover_text(tr("Street-level photos from Panoramax, shown when zoomed in")).clicked() {
                    cmds.push("app.add_panoramax");
                    ui.close();
                }
                if ui.button(icons::with("camera", tr("Mapillary photos"))).on_hover_text(tr("Street-level photos from Mapillary (needs a client token, Settings → Services)")).clicked() {
                    cmds.push("app.add_mapillary");
                    ui.close();
                }
                if ui.button(icons::with("folder-open", tr("Your photos…"))).on_hover_text(tr("Geotagged photos (JPEG) from a folder, placed by their GPS position")).clicked() {
                    cmds.push("app.add_photo_folder");
                    ui.close();
                }
                ui.separator();
                if ui.button(icons::with("message-square", tr("OSM notes"))).on_hover_text(tr("The notes of the area, to read, comment on and resolve")).clicked() {
                    cmds.push("app.add_notes");
                    ui.close();
                }
            }) {
                for (i, &(source, visible)) in photos.layers.iter().enumerate() {
                    let tip = if source == crate::photos::Source::Local {
                        crate::i18n::trnf("{n} photo from {dirs}", "{n} photos from {dirs}", photos.local.len(), &[("dirs", &photos.local_dirs.iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join(", "))])
                    } else if source == crate::photos::Source::Mapillary && photos.mapillary_token.trim().is_empty() {
                        tr("Needs a client token (Settings → Services)").to_string()
                    } else if scale > source.max_scale() {
                        trf("Zoom in (under {scale} m/pt) to see them", &[("scale", &source.max_scale())])
                    } else {
                        trf("Street-level photos from {source}", &[("source", &source.name())])
                    };
                    let o = self.row(ui, Kind::Photos, i, if source == crate::photos::Source::Local { "folder-open" } else { "camera" }, tr(source.name()), visible, false, &tip, None);
                    if let Some((_, e)) = photos.failed.iter().find(|(s, _)| *s == source).filter(|_| visible) {
                        crate::ui::notice_small(ui, crate::ui::Status::Warning, e);
                    }
                    if o.toggle {
                        toggle_photo = Some((source, !visible));
                    }
                    if o.delete {
                        remove_photo = Some(source);
                    }
                }
                if notes.added {
                    let tip = if scale > crate::notes_ui::MAX_SCALE { tr("Zoom in to see notes").to_string() } else { trf("Notes from {server}", &[("server", &notes_server)]) };
                    let o = self.row(ui, Kind::Notes, 0, "message-square", tr("OSM notes"), notes.enabled, false, &tip, None);
                    if o.toggle {
                        notes.enabled = !notes.enabled;
                    }
                    if o.delete {
                        notes.added = false;
                        notes.enabled = false;
                    }
                    self.notes_tree(ui, notes, me.as_deref());
                }
            }
            if let Some((source, on)) = toggle_photo {
                photos.set_visible(source, on);
            }
            if let Some(source) = remove_photo {
                photos.remove(source);
            }
        });
    }

    fn notes_tree(&mut self, ui: &mut egui::Ui, notes: &mut crate::notes_ui::Notes, me: Option<&str>) {
        self.note_hover = None;
        if !notes.enabled || notes.notes.is_empty() {
            return;
        }
        let mine = |n: &mapache_io::notes::Note| me.is_some_and(|u| n.comments.first().is_some_and(|c| c.action == "opened" && c.user == u));
        let mut groups: [(NoteGroup, &str, String, Vec<usize>); 4] = [
            (NoteGroup::Mine, "user-round", tr("My notes").to_string(), Vec::new()),
            // TRANSLATORS: notes not resolved yet (a group in the layer list).
            (NoteGroup::Open, "message-square", crate::i18n::trc("notes", "Open").to_string(), Vec::new()),
            // TRANSLATORS: notes resolved (a group in the layer list).
            (NoteGroup::Resolved, "message-square-check", crate::i18n::trc("notes", "Resolved").to_string(), Vec::new()),
            // TRANSLATORS: notes the user hid from the map (a group in the layer list).
            (NoteGroup::Hidden, "eye-off", crate::i18n::trc("notes", "Hidden").to_string(), Vec::new()),
        ];
        for (i, n) in notes.notes.iter().enumerate() {
            let g = if notes.is_hidden(n.id) { 3 } else if mine(n) { 0 } else if n.open { 1 } else { 2 };
            groups[g].3.push(i);
        }
        let plain = |ui: &mut egui::Ui, t: RichText| ui.add(egui::Label::new(t).selectable(false));
        let open_color = Color32::from_rgb(0xe0, 0x45, 0x45);
        let resolved_color = Color32::from_rgb(0x4c, 0xb8, 0x5e);
        let mut show = None;
        for (group, icon, title, rows) in groups {
            if rows.is_empty() {
                continue;
            }
            let open = self.notes_open.contains(&group);
            let (rect, resp) = crate::theme::row(ui, ROW_H, false);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(crate::theme::space::S, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
            child.spacing_mut().item_spacing.x = 6.0;
            child.add_space(crate::theme::space::L);
            plain(&mut child, RichText::new(icons::icon(if open { "chevron-down" } else { "chevron-right" })).weak().size(crate::theme::size::ROW_ICON));
            let icon = RichText::new(icons::icon(icon));
            plain(&mut child, match group {
                NoteGroup::Mine | NoteGroup::Hidden => icon.weak(),
                NoteGroup::Open => icon.color(open_color),
                NoteGroup::Resolved => icon.color(resolved_color),
            });
            plain(&mut child, RichText::new(&title));
            plain(&mut child, crate::theme::hint(rows.len().to_string()));
            if resp.clicked() {
                if open {
                    self.notes_open.remove(&group);
                } else {
                    self.notes_open.insert(group);
                }
            }
            if !open {
                continue;
            }
            crate::theme::virtual_rows(ui, ROW_H, rows.len(), |ui, k| {
                let n = &notes.notes[rows[k]];
                let selected = notes.open == Some(n.id);
                let (rect, resp) = crate::theme::row(ui, ROW_H, selected);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(crate::theme::space::S, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                child.spacing_mut().item_spacing.x = 6.0;
                if selected {
                    crate::theme::on_accent(&mut child);
                }
                child.add_space(crate::theme::space::L + crate::theme::size::ROW_ICON + 6.0);
                if matches!(group, NoteGroup::Mine | NoteGroup::Hidden) {
                    let (status, color) = if n.open { ("message-square", open_color) } else { ("message-square-check", resolved_color) };
                    plain(&mut child, RichText::new(icons::icon(status)).color(color));
                } else {
                    child.add_space(crate::theme::size::ICON + 6.0);
                }
                let text = n.comments.first().map(|c| c.text.lines().next().unwrap_or("").trim().to_string()).filter(|t| !t.is_empty()).unwrap_or_else(|| trf("Note {id}", &[("id", &n.id)]));
                let mut job = egui::text::LayoutJob::default();
                let font = egui::TextStyle::Body.resolve(child.style());
                job.append(&text, 0.0, egui::TextFormat::simple(font.clone(), child.visuals().text_color()));
                job.append(&format!("#{}", n.id), 6.0, egui::TextFormat::simple(font, child.visuals().weak_text_color()));
                child.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if group == NoteGroup::Hidden && crate::theme::icon_button(ui, "eye").on_hover_text(tr("Show again")).clicked() {
                        show = Some(n.id);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(job).truncate().selectable(false)));
                });
                if ui.rect_contains_pointer(rect) {
                    self.note_hover = Some(n.id);
                }
                let resp = resp.on_hover_text(format!("{text}\n{}", tr("Click: open it and zoom the map to it")));
                if resp.clicked() {
                    notes.open = Some(n.id);
                    notes.new_at = None;
                    let d = 0.0006;
                    self.zoom_to = Some(mapache_core::BBox::from_degrees(n.at.lat() - d, n.at.lon() - d, n.at.lat() + d, n.at.lon() + d));
                }
            });
        }
        if let Some(id) = show {
            notes.set_hidden(id, false);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn relations(&mut self, ui: &mut egui::Ui, editor: &Editor, index: usize, active: bool, calls: &mut Vec<ActionCall>, cmds: &mut Vec<&'static str>) {
        let l = &editor.layers()[index];
        let ds = &l.ds;
        let lang = crate::i18n::current();
        let open = self.rels_open.contains(&l.uid);
        let fresh = self.rels_cache.get(&l.uid).is_some_and(|c| c.generation == ds.generation() && c.lang == lang && (c.built || !open));
        if !fresh && !open {
            let count = ds.relation_indices().filter(|&r| ds.is_live(mapache_core::Prim::Relation(r))).count();
            let tree = RelTree { generation: ds.generation(), lang, count, built: false, rows: Vec::new(), children: Vec::new(), roots: Vec::new(), groups: Vec::new() };
            self.rels_cache.insert(l.uid, tree);
        } else if !fresh {
            let mut rows: Vec<RelRow> = ds
                .relation_indices()
                .filter(|&r| ds.is_live(mapache_core::Prim::Relation(r)))
                .map(|r| {
                    let p = mapache_core::Prim::Relation(r);
                    let kind = crate::props::relation_kind(editor, ds, p);
                    let name = ds.label(p);
                    let icon = icons::relation(ds, p);
                    let key = format!("{name} {kind}");
                    let missing = ds.members_to_download(r).0.len();
                    RelRow { rel: r, icon, name, kind, key, missing }
                })
                .collect();
            rows.sort_by(|a, b| a.key.cmp(&b.key));
            let at: rustc_hash::FxHashMap<mapache_core::RelIdx, usize> = rows.iter().enumerate().map(|(i, r)| (r.rel, i)).collect();
            let mut children: Vec<Vec<usize>> = vec![Vec::new(); rows.len()];
            let mut has_parent = vec![false; rows.len()];
            for (i, row) in rows.iter().enumerate() {
                for m in &ds.relation(row.rel).members {
                    if let mapache_core::Prim::Relation(c) = m.prim
                        && let Some(&j) = at.get(&c)
                        && j != i && !children[i].contains(&j)
                    {
                        children[i].push(j);
                        has_parent[j] = true;
                    }
                }
            }
            let mut roots: Vec<usize> = (0..rows.len()).filter(|&i| !has_parent[i]).collect();
            let mut seen = vec![false; rows.len()];
            let mut stack = roots.clone();
            while let Some(i) = stack.pop() {
                if !std::mem::replace(&mut seen[i], true) {
                    stack.extend(children[i].iter().copied());
                }
            }
            roots.extend((0..rows.len()).filter(|&i| !seen[i]));
            roots.sort_unstable();
            let groups = kind_groups(&rows);
            self.rels_cache.insert(l.uid, RelTree { generation: ds.generation(), lang, count: rows.len(), built: true, rows, children, roots, groups });
        }
        let tree = &self.rels_cache[&l.uid];
        let rows = &tree.rows;
        if tree.count == 0 {
            return;
        }
        let (rect, resp) = crate::theme::row(ui, ROW_H, false);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(crate::theme::space::S, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        child.spacing_mut().item_spacing.x = 6.0;
        child.add_space(crate::theme::space::L);
        let plain = |ui: &mut egui::Ui, t: RichText| ui.add(egui::Label::new(t).selectable(false));
        plain(&mut child, RichText::new(icons::icon(if open { "chevron-down" } else { "chevron-right" })).weak().size(crate::theme::size::ROW_ICON));
        plain(&mut child, RichText::new(icons::icon("network")).weak());
        plain(&mut child, RichText::new(tr("Relations")));
        plain(&mut child, crate::theme::hint(tree.count.to_string()));
        if resp.on_hover_text(tr("This layer's relations")).clicked() {
            if open {
                self.rels_open.remove(&l.uid);
            } else {
                self.rels_open.insert(l.uid);
            }
        }
        if !open {
            return;
        }
        let indent = crate::theme::space::XL + crate::theme::space::L;
        if rows.len() > SHORT_LIST {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                crate::ui::search_field(ui, &mut self.rels_filter, tr("Filter relations"), ui.available_width());
            });
        }
        let q = crate::i18n::Search::new(&self.rels_filter);
        let mut shown: Vec<Shown> = Vec::new();
        let tree_from = |shown: &mut Vec<Shown>, starts: &[usize], top: usize| {
            let mut stack: Vec<(usize, usize, Vec<usize>)> = starts.iter().rev().map(|&i| (i, top, Vec::new())).collect();
            while let Some((i, depth, path)) = stack.pop() {
                let kids: Vec<usize> = tree.children[i].iter().copied().filter(|c| !path.contains(c) && *c != i).collect();
                let unfolded = self.rels_unfolded.contains(&(l.uid, rows[i].rel));
                shown.push(Shown::Rel(i, depth, !kids.is_empty(), unfolded));
                if unfolded && depth < top + 8 {
                    let mut p = path.clone();
                    p.push(i);
                    stack.extend(kids.iter().rev().map(|&c| (c, depth + 1, p.clone())));
                }
            }
        };
        match (q.is_empty(), tree.groups.is_empty()) {
            (true, true) => tree_from(&mut shown, &tree.roots, 0),
            (true, false) => {
                for (g, group) in tree.groups.iter().enumerate() {
                    let unfolded = self.rels_kinds_open.contains(&(l.uid, group.kind.clone()));
                    shown.push(Shown::Kind(g, group.rows.len(), Some(unfolded)));
                    if unfolded {
                        tree_from(&mut shown, &group.rows, 1);
                    }
                }
            }
            (false, true) => shown.extend((0..rows.len()).filter(|&i| q.finds(&rows[i].key)).map(|i| Shown::Rel(i, 0, false, false))),
            (false, false) => {
                for (g, group) in tree.groups.iter().enumerate() {
                    let found: Vec<usize> = group.rows.iter().copied().filter(|&i| q.finds(&rows[i].key)).collect();
                    if !found.is_empty() {
                        shown.push(Shown::Kind(g, found.len(), None));
                        shown.extend(found.into_iter().map(|i| Shown::Rel(i, 1, false, false)));
                    }
                }
            }
        }
        if shown.is_empty() {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                crate::ui::empty_state(ui, tr("No relation matches"));
            });
            return;
        }
        let selection = if active { l.selection() } else { &[] };
        let only = editor.view.filters.only.clone();
        let web = l.server().map_or_else(|| editor.download_server.web.clone(), |w| w.to_string());
        let mut hover = None;
        let mut fold: Option<mapache_core::RelIdx> = None;
        let mut fold_kind: Option<usize> = None;
        let lead = indent - crate::theme::space::L - crate::theme::space::S;
        crate::theme::virtual_rows(ui, ROW_H, shown.len(), |ui, k| {
            let (i, depth, has_kids, unfolded) = match shown[k] {
                Shown::Rel(i, depth, has_kids, unfolded) => (i, depth, has_kids, unfolded),
                Shown::Kind(g, n, unfolded) => {
                    let group = &tree.groups[g];
                    let (rect, resp) = crate::theme::row(ui, ROW_H, false);
                    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(crate::theme::space::S, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    child.spacing_mut().item_spacing.x = 6.0;
                    child.add_space(lead);
                    match unfolded {
                        Some(open) => {
                            plain(&mut child, RichText::new(icons::icon(if open { "chevron-down" } else { "chevron-right" })).weak().size(crate::theme::size::ROW_ICON));
                            if resp.clicked() {
                                fold_kind = Some(g);
                            }
                        }
                        None => {
                            child.add_space(crate::theme::size::ROW_ICON);
                        }
                    }
                    plain(&mut child, RichText::new(icons::icon(group.icon)).weak().size(crate::theme::size::ROW_ICON));
                    let mut job = egui::text::LayoutJob::default();
                    let font = egui::TextStyle::Body.resolve(child.style());
                    job.append(&group.kind, 0.0, egui::TextFormat::simple(font.clone(), child.visuals().text_color()));
                    job.append(&n.to_string(), 6.0, egui::TextFormat::simple(font, child.visuals().weak_text_color()));
                    child.add(egui::Label::new(job).truncate().selectable(false));
                    return;
                }
            };
            let row = &rows[i];
            let p = mapache_core::Prim::Relation(row.rel);
            let selected = selection.contains(&p);
            let (rect, resp) = crate::theme::row(ui, ROW_H, selected);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(crate::theme::space::S, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            child.spacing_mut().item_spacing.x = 6.0;
            if selected {
                crate::theme::on_accent(&mut child);
            }
            let id = ds.osm_id(p);
            let solo = only[..] == [id] && active;
            let icon = RichText::new(icons::icon("focus")).size(crate::theme::size::ROW_ICON);
            let icon = if solo { icon.color(child.visuals().selection.stroke.color) } else { icon.weak() };
            let b = child.add(egui::Button::new(icon).frame(false)).on_hover_text(if solo { tr("Show everything again") } else { tr("Show only this relation") });
            if b.clicked() {
                if !active {
                    calls.push(ActionCall::new("layer.activate", json!({ "index": index })));
                }
                calls.push(ActionCall::new("filter.only", if solo { json!({}) } else { json!({ "id": id.to_string() }) }));
            }
            if row.missing > 0 {
                let color = if selected { child.visuals().selection.stroke.color } else { crate::theme::warning(&child) };
                let (text, tip) = missing_members(row.missing);
                let text = RichText::new(text).size(crate::theme::size::SMALL).color(color);
                if child.add(egui::Button::new(text).frame(false)).on_hover_text(tip).clicked() {
                    if !active {
                        calls.push(ActionCall::new("layer.activate", json!({ "index": index })));
                    }
                    calls.push(ActionCall::new("relation.download_members", json!({ "ids": [id.to_string()] })));
                }
            }
            let mut child = child.new_child(egui::UiBuilder::new().max_rect(child.available_rect_before_wrap()).layout(egui::Layout::left_to_right(egui::Align::Center)));
            child.spacing_mut().item_spacing.x = 6.0;
            child.add_space(lead + depth as f32 * crate::theme::space::L);
            let chevron = RichText::new(icons::icon(if unfolded { "chevron-down" } else { "chevron-right" })).size(crate::theme::size::ROW_ICON).weak();
            if has_kids {
                let n = tree.children[i].len();
                let tip = crate::i18n::trn("{n} member relation", "{n} member relations", n);
                if child.add(egui::Button::new(chevron).frame(false)).on_hover_text(tip).clicked() {
                    fold = Some(row.rel);
                }
            } else {
                child.add_space(crate::theme::size::ROW_ICON);
            }
            child.add(egui::Label::new(RichText::new(icons::icon(row.icon)).weak().size(crate::theme::size::ROW_ICON)).selectable(false));
            let mut job = egui::text::LayoutJob::default();
            let font = egui::TextStyle::Body.resolve(child.style());
            job.append(&row.name, 0.0, egui::TextFormat::simple(font.clone(), child.visuals().text_color()));
            job.append(&row.kind, 6.0, egui::TextFormat::simple(font, child.visuals().weak_text_color()));
            child.add(egui::Label::new(job).truncate().selectable(false));
            if resp.hovered() && active {
                hover = Some(p);
            }
            let resp = resp.on_hover_text(format!("{} · {}\n{}", row.name, row.kind, tr("Click: select · double-click: select and frame")));
            if let Some(c) = crate::object_menu::show(&resp, ds, &web, p) {
                if !active {
                    calls.push(ActionCall::new("layer.activate", json!({ "index": index })));
                }
                calls.push(c);
            }
            if resp.clicked() || resp.double_clicked() {
                if !active {
                    calls.push(ActionCall::new("layer.activate", json!({ "index": index })));
                }
                calls.push(ActionCall::new("selection.set", json!({ "ids": [ds.osm_id(p).to_string()] })));
                if resp.double_clicked() {
                    cmds.push("view.zoom_selection");
                }
            }
        });
        if let Some(p) = hover {
            self.hover = vec![p];
        }
        if let Some(r) = fold {
            let key = (l.uid, r);
            if !self.rels_unfolded.remove(&key) {
                self.rels_unfolded.insert(key);
            }
        }
        if let Some(g) = fold_kind {
            let key = (l.uid, tree.groups[g].kind.clone());
            if !self.rels_kinds_open.remove(&key) {
                self.rels_kinds_open.insert(key);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut egui::Ui,
        kind: Kind,
        index: usize,
        icon: &str,
        name: &str,
        visible: bool,
        active: bool,
        tip: &str,
        opacity: Option<&mut f32>,
    ) -> RowOut {
        let mut out = RowOut::default();
        let width = ui.available_width();
        let (rect, resp) = crate::theme::row_sized(ui, Vec2::new(width, ROW_H), active, false);
        let visuals = ui.visuals().clone();
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(Vec2::new(crate::theme::space::S, 0.0))).layout(egui::Layout::left_to_right(egui::Align::Center)));
        let ui = &mut child;
        ui.spacing_mut().item_spacing.x = 6.0;
        if active {
            crate::theme::on_accent(ui);
        }
        let eye = crate::theme::row_icon(ui, if visible { "eye" } else { "eye-off" })
            .on_hover_text(if visible { tr("Hide") } else { tr("Show") });
        out.toggle = eye.clicked();
        let ink = visuals.selection.stroke.color;
        let dim = match (active, visible) {
            (true, true) => ink,
            (true, false) => ink.gamma_multiply(0.6),
            (false, true) => visuals.text_color(),
            (false, false) => visuals.weak_text_color(),
        };
        ui.add(egui::Label::new(RichText::new(icons::icon(icon)).color(dim)).selectable(false));

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let del = crate::theme::row_icon(ui, "x")
                .on_hover_text(tr("Close"));
            out.delete |= del.clicked();
            if kind == Kind::Reference {
                let fit = crate::theme::row_icon(ui, "scan").on_hover_text(tr("Zoom to the layer"));
                out.fit |= fit.clicked();
            }
            let opacity = opacity.filter(|op| **op < 1.0 || ui.rect_contains_pointer(rect));
            if let Some(op) = opacity {
                let mut pct = (*op * 100.0).round();
                ui.add(crate::theme::Number::new(&mut pct).step(5.0).range(0.0..=100.0).suffix("%").speed(1.0))
                    .on_hover_text(tr("Opacity"));
                *op = pct / 100.0;
            }
            if let Some((up, down)) = self.row_moves.filter(|_| ui.rect_contains_pointer(rect)) {
                let arrow = |ui: &mut egui::Ui, on: bool, icon: &str, tip: &str| {
                    crate::theme::row_icon_if(ui, on, icon).on_hover_text(tip).clicked()
                };
                out.move_down |= arrow(ui, down, "chevron-down", tr("Move down"));
                out.move_up |= arrow(ui, up, "chevron-up", tr("Move up"));
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                let editing = matches!(&self.renaming, Some((k, i, _, _)) if *k == kind && *i == index);
                if editing {
                    let Some((_, _, text, focused)) = &mut self.renaming else { unreachable!() };
                    let r = ui
                        .scope(|ui| {
                            ui.visuals_mut().override_text_color = None;
                            ui.add(crate::ui::TextEdit::singleline(text).desired_width(ui.available_width()))
                        })
                        .inner;
                    if !*focused {
                        r.request_focus();
                        *focused = true;
                    }
                    let (enter, esc) = ui.input(|i| (i.key_pressed(egui::Key::Enter), i.key_pressed(egui::Key::Escape)));
                    if esc {
                        self.renaming = None;
                    } else if enter || r.lost_focus() {
                        out.rename = Some(text.trim().to_string()).filter(|t| !t.is_empty() && t != name);
                        self.renaming = None;
                    }
                } else {
                    let label = ui.add(egui::Label::new(RichText::new(name).color(dim)).truncate().sense(Sense::click()));
                    let label = label.on_hover_text(if tip.is_empty() { name.to_string() } else { format!("{name}\n{tip}") });
                    let fixed_name = matches!(kind, Kind::Photos | Kind::Notes);
                    if (label.double_clicked() || resp.double_clicked()) && !fixed_name {
                        self.renaming = Some((kind, index, name.to_string(), false));
                    } else if label.clicked() {
                        out.clicked = true;
                    }
                }
            });
        });
        out.clicked |= resp.clicked();
        resp.context_menu(|ui| {
            if !matches!(kind, Kind::Photos | Kind::Notes) && ui.button(icons::with("pencil", tr("Rename"))).clicked() {
                self.renaming = Some((kind, index, name.to_string(), false));
                ui.close();
            }
            if ui.button(icons::with(if visible { "eye-off" } else { "eye" }, if visible { tr("Hide") } else { tr("Show") })).clicked() {
                out.toggle = true;
                ui.close();
            }
            if kind == Kind::Reference && ui.button(icons::with("file-input", tr("Convert to data"))).on_hover_text(tr("Its lines, areas and points into the data layer (simplified), to tag and upload; only from sources whose license allows it in OSM")).clicked() {
                out.convert = true;
                ui.close();
            }
            if kind == Kind::Imagery && self.row_editable && ui.button(icons::with("pencil", tr("Edit source…"))).clicked() {
                out.edit = true;
                ui.close();
            }
            if kind == Kind::Data && !active && ui.button(icons::with("merge", tr("Merge into the active layer"))).on_hover_text(tr("Its data and edits join the active layer, and this one goes")).clicked() {
                out.merge = true;
                ui.close();
            }
            if let Some(server) = self.row_check.as_deref().filter(|_| kind == Kind::Data)
                && ui.button(icons::with("search-check", &trf("Check it against {server}", &[("server", &server)]))).on_hover_text(tr("Asks the server for the objects the upload would touch or use, and for some others as they were at the file's versions. If they match, the layer is that server's, so it can be uploaded there and downloads go into it.")).clicked()
            {
                out.check = true;
                ui.close();
            }
            ui.separator();
            if ui.button(icons::with("x", tr("Close"))).clicked() {
                out.delete = true;
                ui.close();
            }
        });
        out
    }

    pub fn confirm_dialog(&mut self, ctx: &egui::Context, editor: &Editor, calls: &mut Vec<ActionCall>) {
        let Some(i) = self.confirm_delete else { return };
        let Some(layer) = editor.layers().get(i) else {
            self.confirm_delete = None;
            return;
        };
        let title = trf("Close “{name}”?", &[("name", &layer.name)]);
        match crate::theme::confirm(ctx, "close_layer", "file-x", &title, &icons::with("x", tr("Close")), true, |ui| {
            ui.label(tr("It has unsaved changes that will be lost."));
        }) {
            Some(true) => {
                calls.push(ActionCall::new("layer.close", json!({ "index": i, "force": true })));
                self.confirm_delete = None;
            }
            Some(false) => self.confirm_delete = None,
            None => {}
        }
    }
}

fn section_header(ui: &mut egui::Ui, id: &str, title: &str, add_tip: &str, count: Option<usize>, add: impl FnOnce(&mut egui::Ui)) -> bool {
    crate::theme::collapsible_with(ui, &format!("layers.{id}"), title, count, true, |ui| {
        let button = egui::Button::new(RichText::new(icons::icon("plus")).size(crate::theme::size::ROW_ICON)).frame(false);
        crate::ui::menu_with(ui, button, false, add).response.on_hover_text(add_tip);
    })
}

fn issues_tab(ui: &mut egui::Ui, editor: &Editor, calls: &mut Vec<ActionCall>, cmds: &mut Vec<&'static str>) {
    crate::theme::panel_title(ui, tr("Issues"), |_| {});
    let packs = mapache_packs::manage::enabled();
    let n: usize = packs.iter().map(|c| c.pack.rules.len() + c.pack.mapcss.iter().map(|m| m.rules.len()).sum::<usize>()).sum();
    ui.label(crate::theme::hint(if n == 0 { tr("Built-in checks").to_string() } else { crate::i18n::trn("Built-in + {n} rule of the packs", "Built-in + {n} rules of the packs", n) }));
    let Some(l) = editor.layer() else {
        crate::ui::empty_state(ui, tr("No data"));
        return;
    };
    let issues = editor.issues();
    let ignored_line = |ui: &mut egui::Ui, calls: &mut Vec<ActionCall>| {
        if editor.ignored.is_empty() {
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let n = editor.ignored_hidden;
            ui.label(crate::theme::hint(crate::i18n::trn("{n} ignored here", "{n} ignored here", n)));
            if ui.button(icons::with("eye", tr("Show them again"))).on_hover_text(trf("Empty the ignore list ({n} kept)", &[("n", &editor.ignored.len())])).clicked() {
                calls.push(ActionCall::new("issue.unignore", json!({})));
            }
        });
    };
    if issues.is_empty() {
        ui.label(RichText::new(icons::with("circle-check", tr("No problems in your changes"))).weak());
        ignored_line(ui, calls);
        return;
    }
    let count = |s| issues.iter().filter(|i| i.severity == s).count();
    let parts: Vec<String> = [
        (Severity::Error, crate::i18n::trn("{n} error", "{n} errors", count(Severity::Error))),
        (Severity::Warning, crate::i18n::trn("{n} warning", "{n} warnings", count(Severity::Warning))),
        (Severity::Info, crate::i18n::trn("{n} note", "{n} notes", count(Severity::Info))),
    ]
    .into_iter()
    .filter(|(s, _)| count(*s) > 0)
    .map(|(_, text)| text)
    .collect();
    ui.label(crate::theme::hint(parts.join(" · ")));
    ignored_line(ui, calls);
    ui.add_space(crate::theme::space::S);
    let selected = l.selection();
    enum Group {
        Kind,
        Pack(String),
    }
    enum Entry {
        Head { id: String, title: String, source: Option<String>, idxs: Vec<usize>, group: Group },
        Row(usize),
        Loose(usize),
    }
    let pack_of = |i: &mapache_validator::Issue| -> Option<String> { i.code.starts_with("onto_").then(|| i.message.split_once(": ").map(|(p, _)| p.to_string())).flatten() };
    let modules = editor.module_checks();
    let source_of = |code: &str| -> Option<String> {
        if code == "rule" {
            return Some(tr("rule file").to_string());
        }
        modules.iter().find(|(_, list)| list.iter().any(|(c, _)| *c == code)).map(|(name, _)| tr(name).to_string())
    };
    let mut kinds: Vec<((&str, &str), Vec<usize>)> = Vec::new();
    let mut packs: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (idx, issue) in issues.iter().enumerate() {
        match pack_of(issue) {
            Some(p) => packs.entry(p).or_default().push(idx),
            None => match kinds.iter_mut().find(|(k, _)| *k == (issue.code, issue.message.as_str())) {
                Some((_, v)) => v.push(idx),
                None => kinds.push(((issue.code, issue.message.as_str()), vec![idx])),
            },
        }
    }
    let mut order: Vec<Entry> = Vec::new();
    for ((code, message), idxs) in kinds {
        if let [one] = idxs[..] {
            order.push(Entry::Loose(one));
            continue;
        }
        let rows = idxs.iter().map(|&i| Entry::Row(i)).collect::<Vec<_>>();
        order.push(Entry::Head { id: format!("issues.kind.{code}.{message}"), title: crate::i18n::tr_msg(message), source: source_of(code), idxs, group: Group::Kind });
        order.extend(rows);
    }
    for (pack, idxs) in packs {
        let rows = idxs.iter().map(|&i| Entry::Row(i)).collect::<Vec<_>>();
        order.push(Entry::Head { id: format!("issues.pack.{pack}"), title: pack.clone(), source: None, idxs, group: Group::Pack(pack) });
        order.extend(rows);
    }
    crate::theme::scroll(ui, |ui| {
        let mut group: Option<Group> = None;
        let mut open = true;
        for entry in order {
            let idx = match entry {
                Entry::Head { id, title, source, idxs, group: g } => {
                    let packed = matches!(g, Group::Pack(_));
                    open = crate::theme::collapsible_with(ui, &id, title, Some(idxs.len()), packed, |ui| {
                        if crate::theme::icon_button(ui, "scan").on_hover_text(tr("Select them all")).clicked() {
                            let prims: Vec<mapache_core::Prim> = idxs.iter().flat_map(|&i| issues[i].prims.iter().copied()).collect();
                            calls.push(ActionCall::new("selection.set", json!({ "ids": l.ds.id_strings(prims) })));
                            cmds.push("view.zoom_selection");
                        }
                        if let Some(s) = &source {
                            ui.label(crate::theme::hint(s));
                        }
                    });
                    group = Some(g);
                    continue;
                }
                Entry::Row(idx) => {
                    if !open {
                        continue;
                    }
                    idx
                }
                Entry::Loose(idx) => {
                    group = None;
                    idx
                }
            };
            let issue = &issues[idx];
            let live: Vec<mapache_core::Prim> = issue.prims.iter().copied().filter(|&p| l.ds.is_live(p)).collect();
            let on = !live.is_empty() && live.iter().all(|p| selected.contains(p));
            let ids: Vec<String> = l.ds.id_strings(issue.prims.iter().copied());
            let live_ids: Vec<String> = l.ds.id_strings(live.iter().copied());
            let fix_text = match &issue.fix {
                Some(f) if f.action == mapache_validator::CHOOSE_TYPE => tr(&f.label).to_string(),
                _ => tr("Fix").to_string(),
            };
            let fix_w = match issue.fix {
                Some(_) => ui.painter().layout_no_wrap(fix_text.clone(), egui::FontId::proportional(crate::theme::size::BODY), Color32::WHITE).size().x + 2.0 * crate::theme::space::M + crate::theme::space::S,
                None => 0.0,
            };
            let can_ignore = issue.severity != Severity::Error;
            let ignore_w = if can_ignore { crate::theme::ROW } else { 0.0 };
            let room = ui.available_width() - 28.0 - 4.0;
            let beside = issue.fix.is_none() || room - fix_w - ignore_w >= 100.0;
            let (rect, resp) = crate::theme::row_sized(ui, Vec2::new(ui.available_width(), if beside { 38.0 } else { 48.0 }), on, true);
            let painter = ui.painter_at(rect);
            let (sev_icon, color) = crate::theme::severity(ui, issue.severity);
            let first_y = rect.top() + 3.0;
            painter.text(
                if beside { rect.left_center() } else { egui::pos2(rect.left(), first_y + 10.0) } + Vec2::new(6.0, 0.0),
                egui::Align2::LEFT_CENTER,
                icons::icon(sev_icon),
                egui::FontId::proportional(crate::theme::size::ROW_ICON),
                color,
            );
            let text_x = rect.left() + 28.0;
            let (msg_w, what_w) = if beside { (room - fix_w - ignore_w, room - fix_w - ignore_w) } else { (room - ignore_w, room - fix_w) };
            let text_color = ui.visuals().text_color();
            let line = |text: String, font: egui::FontId, color: Color32, width: f32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let message = crate::i18n::tr_msg(&issue.message);
            let detail = crate::i18n::tr_msg(&issue.detail);
            let (message, what) = match &group {
                Some(Group::Pack(pack)) => (message.strip_prefix(&format!("{pack}: ")).map(str::to_string).unwrap_or(message), None),
                Some(Group::Kind) => (ids.join(", "), Some(detail.clone())),
                None => (message, None),
            };
            let msg = line(message, egui::FontId::proportional(crate::theme::size::BODY), text_color, msg_w);
            let msg_h = msg.size().y;
            painter.galley(egui::pos2(text_x, first_y), msg, text_color);
            let what = what.unwrap_or_else(|| if issue.detail.is_empty() { ids.join(", ") } else { format!("{} · {detail}", ids.join(", ")) });
            let what = line(what, egui::FontId::proportional(crate::theme::size::SMALL), ui.visuals().weak_text_color(), what_w);
            let fix_mid = if beside { rect.center().y } else { rect.bottom() - 14.0 };
            let what_y = if beside { first_y + 1.0 + msg_h } else { fix_mid - what.size().y / 2.0 };
            if what_w >= 40.0 {
                painter.galley(egui::pos2(text_x, what_y), what, text_color);
            }
            let mut fixed = false;
            if can_ignore {
                let at = if beside { egui::pos2(rect.right() - fix_w - ignore_w, rect.center().y - 11.0) } else { egui::pos2(rect.right() - ignore_w, first_y + msg_h / 2.0 - 11.0) };
                let b = egui::Rect::from_min_size(at, Vec2::new(ignore_w - 2.0, 22.0));
                let r = ui.put(b, egui::Button::new(RichText::new(icons::icon("eye-off")).weak()).frame(false)).on_hover_text(tr("Ignore this one (right-click for every one like it)"));
                if r.clicked() {
                    calls.push(ActionCall::new("issue.ignore", json!({ "index": idx })));
                    fixed = true;
                }
                if r.secondary_clicked() {
                    calls.push(ActionCall::new("issue.ignore", json!({ "index": idx, "all": true })));
                    fixed = true;
                }
            }
            if let Some(fix) = &issue.fix {
                let b = egui::Rect::from_min_size(egui::pos2(rect.right() - fix_w, fix_mid - 11.0), Vec2::new(fix_w - 4.0, 22.0));
                let r = ui.put(b, egui::Button::new(fix_text)).on_hover_text(crate::i18n::tr_msg(&fix.label));
                if r.clicked() {
                    calls.push(ActionCall::new("issue.fix", json!({ "index": idx })));
                    fixed = true;
                }
            }
            let full = crate::i18n::tr_msg(&issue.message);
            let resp = resp.on_hover_text(if issue.detail.is_empty() { full } else { format!("{full}\n{}", crate::i18n::tr_msg(&issue.detail)) });
            if can_ignore {
                resp.context_menu(|ui| {
                    if ui.button(icons::with("eye-off", tr("Ignore this one"))).clicked() {
                        calls.push(ActionCall::new("issue.ignore", json!({ "index": idx })));
                        ui.close();
                    }
                    if ui.button(icons::with("eye-off", tr("Ignore every one like it"))).clicked() {
                        calls.push(ActionCall::new("issue.ignore", json!({ "index": idx, "all": true })));
                        ui.close();
                    }
                    match &issue.source {
                        Some(src) if mapache_packs::manage::pack_rules(&src.pack).iter().any(|r| r.id == src.rule) => {
                            ui.separator();
                            if ui.button(icons::with("circle-off", tr("Turn off this rule"))).on_hover_text(tr("For every object, until you turn it on again in Settings → Validation")).clicked() {
                                calls.push(ActionCall::new("validator.set_enabled", json!({ "pack": src.pack, "rule": src.rule, "enabled": false })));
                                ui.close();
                            }
                        }
                        Some(_) => {}
                        None => {
                            if let Some(title) = mapache_validator::check_title(issue.code).filter(|_| !mapache_validator::INTEGRITY.contains(&issue.code)) {
                                ui.separator();
                                if ui.button(icons::with("circle-off", &trf("Turn off the check “{check}”", &[("check", &tr(title))]))).on_hover_text(tr("For every object, until you turn it on again in Settings → Validation")).clicked() {
                                    calls.push(ActionCall::new("validator.set_enabled", json!({ "id": issue.code, "enabled": false })));
                                    ui.close();
                                }
                            }
                        }
                    }
                });
            }
            if resp.clicked() && !fixed && !live_ids.is_empty() {
                calls.push(ActionCall::new("selection.set", json!({ "ids": live_ids })));
                cmds.push("view.zoom_selection");
            }
        }
    });
}

pub fn missing_members(n: usize) -> (String, String) {
    let tip = crate::i18n::trn("{n} member not downloaded. Download it (ways with their nodes; a route master's routes whole)", "{n} members not downloaded. Download them (ways with their nodes; a route master's routes whole)", n);
    (icons::with("cloud-download", &n.to_string()), tip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tab_clicked() {
        assert_eq!(Tab::Issues.clicked(true, Tab::Issues), (false, Tab::Issues));
        assert_eq!(Tab::View.clicked(true, Tab::Issues), (true, Tab::View));
        assert_eq!(Tab::Issues.clicked(false, Tab::Issues), (true, Tab::Issues));
        assert_eq!(Tab::History.clicked(false, Tab::Layers), (true, Tab::History));
    }

    #[test]
    fn relations_grouped_by_kind() {
        let row = |i: u32, kind: &str| RelRow { rel: mapache_core::RelIdx(i), icon: "network", name: format!("r{i}"), kind: kind.into(), key: String::new(), missing: 0 };
        let kinds = ["Bus Route", "Library", "street", "Bus Route", "Route Master"];
        let rows: Vec<RelRow> = (0..SHORT_LIST as u32 + 1).map(|i| row(i, kinds[i as usize % kinds.len()])).collect();
        let groups = kind_groups(&rows);
        assert_eq!(groups.iter().map(|g| g.kind.as_str()).collect::<Vec<_>>(), ["Bus Route", "Library", "Route Master", "street"]);
        assert_eq!(groups[0].rows, [0, 3, 5, 8, 10]);
        assert_eq!(groups.iter().map(|g| g.rows.len()).sum::<usize>(), rows.len());
        assert!(kind_groups(&rows[..SHORT_LIST]).is_empty());
        let one: Vec<RelRow> = (0..SHORT_LIST as u32 + 1).map(|i| row(i, "Bus Route")).collect();
        assert!(kind_groups(&one).is_empty());
    }

    #[test]
    fn a_closed_layers_relations_are_let_go() {
        let mut o = Outliner::default();
        for uid in [1, 2] {
            o.rels_cache.insert(uid, RelTree { generation: 0, lang: "en", count: 0, built: false, rows: Vec::new(), children: Vec::new(), roots: Vec::new(), groups: Vec::new() });
            o.rels_open.insert(uid);
            o.rels_unfolded.insert((uid, mapache_core::RelIdx(0)));
            o.rels_kinds_open.insert((uid, "Bus Route".into()));
        }
        o.forget_closed(&[2]);
        assert_eq!(o.rels_cache.keys().copied().collect::<Vec<_>>(), [2]);
        assert_eq!(o.rels_open.iter().copied().collect::<Vec<_>>(), [2]);
        assert_eq!(o.rels_unfolded.iter().map(|k| k.0).collect::<Vec<_>>(), [2]);
        assert_eq!(o.rels_kinds_open.iter().map(|k| k.0).collect::<Vec<_>>(), [2]);
    }
}
