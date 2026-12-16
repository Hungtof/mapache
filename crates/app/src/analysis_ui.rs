use eframe::egui::{self, RichText};
use mapache_core::{BBox, DataSet, Prim};
use mapache_editor::{ActionCall, Editor};

use crate::i18n::{tr, trf, trn, trnf};
use crate::icons;
use crate::ontology_ui::count;

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Area {
    #[default]
    All,
    View,
    Selection,
    Inside(Prim),
}

struct Measured {
    summary: mapache_mod_analysis::Summary,
    objects: Vec<Prim>,
    issues: Vec<mapache_validator::Issue>,
    generation: u64,
}

struct Running<T> {
    work: crate::loader::Pending<T>,
    auto: bool,
}

impl<T: Send + 'static> Running<T> {
    fn poll(&mut self) -> Option<Result<T, String>> {
        self.work.poll()
    }
}

fn spawn<T: Send + 'static>(ctx: &egui::Context, auto: bool, f: impl FnOnce() -> T + Send + 'static) -> Running<T> {
    Running { work: crate::loader::Pending::spawn(ctx, f), auto }
}

#[derive(Clone, PartialEq, Default)]
pub enum MapMeasure {
    Objects,
    #[default]
    Problems,
    Incomplete(Option<(String, String)>),
    Unfit(Option<(String, String)>),
    Untagged,
    Age,
    Editors,
    Rating(String, String),
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum GapRule {
    #[default]
    EmptyResidential,
    BuildingsWithoutAddress,
    StreetsWithoutAddresses,
    StreetsWithoutSidewalks,
    Reference,
}

impl GapRule {
    fn name(self) -> String {
        match self {
            GapRule::EmptyResidential => tr("Residential areas without buildings").to_string(),
            GapRule::BuildingsWithoutAddress => tr("Buildings without an address by a named street").to_string(),
            GapRule::StreetsWithoutAddresses => tr("Named streets without addresses").to_string(),
            GapRule::StreetsWithoutSidewalks => tr("Streets without sidewalk information").to_string(),
            GapRule::Reference => tr("A reference layer's features not in OSM").to_string(),
        }
    }

    fn within(self) -> Option<f64> {
        match self {
            GapRule::EmptyResidential | GapRule::StreetsWithoutSidewalks => None,
            GapRule::BuildingsWithoutAddress => Some(50.0),
            GapRule::StreetsWithoutAddresses => Some(100.0),
            GapRule::Reference => Some(10.0),
        }
    }
}

struct Gaps {
    rule: GapRule,
    within: f64,
    layer: usize,
    query: String,
    found: Option<(Vec<mapache_mod_analysis::coverage::Candidate>, u64)>,
    at: usize,
    error: Option<String>,
    running: Option<Running<(Result<Vec<mapache_mod_analysis::coverage::Candidate>, String>, u64)>>,
}

impl Default for Gaps {
    fn default() -> Self {
        Gaps { rule: GapRule::default(), within: 50.0, layer: 0, query: "building".into(), found: None, at: 0, error: None, running: None }
    }
}

struct ClassLine {
    pack: String,
    pack_name: String,
    class: String,
    label: String,
    objects: Vec<Prim>,
    unfit: Vec<Prim>,
    incomplete: Option<(Vec<Prim>, f64)>,
    keys: Vec<(String, Vec<Prim>, bool)>,
}

fn class_lines(s: &mapache_mod_analysis::Summary) -> Vec<ClassLine> {
    let mut out: Vec<ClassLine> = s
        .conformance
        .classes
        .iter()
        .map(|c| ClassLine { pack: c.pack.clone(), pack_name: c.pack_name.clone(), class: c.class.clone(), label: c.label.clone(), objects: c.objects.clone(), unfit: c.unfit.clone(), incomplete: None, keys: c.keys.iter().map(|(k, v)| (k.clone(), v.clone(), true)).collect() })
        .collect();
    for p in &s.profiles {
        let i = match s.conformance.classes.iter().position(|c| c.pack == p.pack && c.class == p.class) {
            Some(i) => i,
            None => {
                out.push(ClassLine { pack: p.pack.clone(), pack_name: p.pack_name.clone(), class: p.class.clone(), label: p.label.clone(), objects: p.objects.clone(), unfit: Vec::new(), incomplete: None, keys: Vec::new() });
                out.len() - 1
            }
        };
        let line = &mut out[i];
        let complete: rustc_hash::FxHashSet<Prim> = p.complete.iter().copied().collect();
        line.incomplete = Some((p.objects.iter().copied().filter(|q| !complete.contains(q)).collect(), p.completeness));
        for k in p.keys.iter().filter(|k| !k.missing.is_empty()) {
            match line.keys.iter_mut().find(|(name, ..)| *name == k.key) {
                Some((_, v, _)) => {
                    v.extend(&k.missing);
                    v.sort_unstable();
                    v.dedup();
                }
                None => line.keys.push((k.key.clone(), k.missing.clone(), k.counts)),
            }
        }
    }
    for l in &mut out {
        l.keys.sort_by(|a, b| b.2.cmp(&a.2).then(b.1.len().cmp(&a.1.len())).then(a.0.cmp(&b.0)));
    }
    out
}

struct Walk {
    title: String,
    prims: Vec<Prim>,
    at: usize,
}

fn to_check(l: &ClassLine) -> bool {
    !l.unfit.is_empty() || l.incomplete.as_ref().is_some_and(|(v, _)| !v.is_empty())
}

fn class_line(ui: &mut egui::Ui, l: &ClassLine, ds: &DataSet, calls: &mut Vec<ActionCall>, hover: &mut Vec<Prim>, picked: &mut Option<Walk>, rows: &mut Vec<egui::Rect>) {
    let first = ui.horizontal(|ui| {
        ui.add(egui::Label::new(&l.label).truncate());
        number(ui, trn("{n} object", "{n} objects", l.objects.len()), tr("Select them"), false, &l.objects, ds, calls, hover, &l.label, picked);
    });
    rows.push(first.response.rect);
    if let Some((_, share)) = &l.incomplete {
        let pct = format!("{:.0}", share * 100.0);
        let fill = if ui.visuals().dark_mode { egui::Color32::from_gray(90) } else { egui::Color32::from_gray(200) };
        let text = RichText::new(trf("{share} % of the keys", &[("share", &pct)])).size(crate::theme::size::SMALL).color(ui.visuals().strong_text_color());
        ui.add(egui::ProgressBar::new(*share as f32).desired_height(16.0).fill(fill).text(text)).on_hover_text(trf("On average, {share} % of the keys its objects should carry", &[("share", &pct)]));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
        if !l.unfit.is_empty() {
            number(ui, trn("{n} doesn't fit", "{n} don't fit", l.unfit.len()), tr("Select those with a warning or an error about the class"), true, &l.unfit, ds, calls, hover, &l.label, picked);
        }
        if let Some((incomplete, _)) = &l.incomplete
            && !incomplete.is_empty()
        {
            number(ui, trn("{n} incomplete", "{n} incomplete", incomplete.len()), tr("Select those without every key they should carry"), true, incomplete, ds, calls, hover, &l.label, picked);
        }
        if l.unfit.is_empty() && l.incomplete.as_ref().is_none_or(|(v, _)| v.is_empty()) {
            ui.label(crate::theme::hint(tr("All fit")));
        }
    });
    if !l.keys.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
            for (k, prims, counts) in l.keys.iter().take(8) {
                let text = if *counts { format!("{k} {}", prims.len()) } else { format!("({k}) {}", prims.len()) };
                number(ui, text, &trf("Select the objects at fault on {key}", &[("key", k)]), true, prims, ds, calls, hover, &l.label, picked);
            }
        });
    }
    ui.add_space(crate::theme::space::XS);
}

#[allow(clippy::too_many_arguments)]
fn number(ui: &mut egui::Ui, text: String, tip: &str, framed: bool, prims: &[Prim], ds: &DataSet, calls: &mut Vec<ActionCall>, hover: &mut Vec<Prim>, what: &str, picked: &mut Option<Walk>) {
    number_shown(ui, text.clone().into(), text, tip, framed, prims, ds, calls, hover, what, picked);
}

#[allow(clippy::too_many_arguments)]
fn number_shown(ui: &mut egui::Ui, shown: egui::WidgetText, text: String, tip: &str, framed: bool, prims: &[Prim], ds: &DataSet, calls: &mut Vec<ActionCall>, hover: &mut Vec<Prim>, what: &str, picked: &mut Option<Walk>) {
    if count(ui, shown, tip, framed, prims, ds, calls, hover) && prims.len() > 1 {
        let title = if what.is_empty() { text } else { format!("{what}: {text}") };
        *picked = Some(Walk { title, prims: prims.to_vec(), at: 0 });
    }
}

#[derive(Default)]
struct Stepped {
    go: Option<usize>,
    stop: bool,
}

#[allow(clippy::too_many_arguments)]
fn walk_card(ui: &mut egui::Ui, title: &str, stop_tip: &str, at: usize, n: usize, current: &[Prim], hover: &mut Vec<Prim>, more: Option<impl FnOnce(&mut egui::Ui, &mut Vec<Prim>)>) -> Stepped {
    let mut out = Stepped::default();
    ui.add_space(crate::theme::space::S);
    crate::theme::block(ui, |ui| {
        ui.spacing_mut().item_spacing.y = crate::theme::space::S;
        ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), crate::theme::ROW), egui::Layout::right_to_left(egui::Align::Min), |ui| {
            out.stop = crate::theme::icon_button(ui, "x").on_hover_text(stop_tip).clicked();
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                ui.add(egui::Label::new(RichText::new(title).strong()).wrap());
            });
        });
        ui.horizontal(|ui| {
            if ui.add_enabled(n > 1, egui::Button::new(icons::icon("chevron-left"))).on_hover_text(tr("Previous")).clicked() {
                out.go = Some((at + n - 1) % n);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(n > 1, egui::Button::new(icons::icon("chevron-right"))).on_hover_text(tr("Next")).clicked() {
                    out.go = Some((at + 1) % n);
                }
                let middle = egui::Button::new(trf("{i} of {n}", &[("i", &(at + 1)), ("n", &n)])).frame(false).wrap_mode(egui::TextWrapMode::Truncate);
                let r = ui.add_sized(egui::vec2(ui.available_width(), crate::theme::ROW), middle).on_hover_text(tr("Go to it"));
                if r.hovered() {
                    *hover = current.to_vec();
                }
                if r.clicked() {
                    out.go = Some(at);
                }
            });
        });
        if let Some(more) = more {
            ui.horizontal(|ui| more(ui, hover));
        }
    });
    out
}

fn frame(calls: &mut Vec<ActionCall>, b: BBox) {
    calls.push(ActionCall::new("view.fit", serde_json::json!({ "points": [[b.min.lat(), b.min.lon()], [b.max.lat(), b.max.lon()]], "meters": 120 })));
}

fn element_label(e: mapache_mod_ontology::pack::Element) -> &'static str {
    use mapache_mod_ontology::pack::Element;
    match e {
        Element::Omission => tr("Completeness: omission"),
        Element::Commission => tr("Completeness: commission"),
        Element::ConceptualConsistency => tr("Logical consistency: conceptual"),
        Element::DomainConsistency => tr("Logical consistency: domain"),
        Element::TopologicalConsistency => tr("Logical consistency: topological"),
        Element::NonQuantitativeAttribute => tr("Thematic accuracy: attributes"),
        Element::ClassificationCorrectness => tr("Thematic accuracy: classification"),
        Element::TemporalValidity => tr("Temporal quality: validity"),
    }
}

pub const HEATMAP_OPACITY: u8 = 40;

pub struct AnalysisTab {
    area: Area,
    lines: Vec<ClassLine>,
    walk: Option<Walk>,
    before: Option<mapache_mod_analysis::compare::Figures>,
    before_error: Option<String>,
    result: Option<(mapache_mod_analysis::Summary, u64, Area, usize)>,
    measured: Option<(Vec<Prim>, Vec<mapache_validator::Issue>)>,
    map: MapMeasure,
    heatmap: bool,
    zoom: u8,
    live: Option<mapache_mod_analysis::grid::LiveGrid>,
    pub grid: Option<std::sync::Arc<mapache_mod_analysis::grid::Grid>>,
    grid_error: Option<String>,
    grid_area: Option<mapache_mod_analysis::grid::Area>,
    gaps: Gaps,
    pub heatmap_opacity: u8,
    pub heatmap_opacity_changed: bool,
    pub heatmap_opacity_done: bool,
    running: Option<(Running<Measured>, Area, usize, mapache_mod_analysis::grid::Area)>,
    pub gap_marks: Option<(std::sync::Arc<Vec<BBox>>, usize)>,
    layer: Option<u64>,
}

impl Default for AnalysisTab {
    fn default() -> Self {
        AnalysisTab { area: Area::All, lines: Vec::new(), walk: None, before: None, before_error: None, result: None, measured: None, map: MapMeasure::default(), heatmap: false, zoom: 16, live: None, grid: None, grid_error: None, grid_area: None, gaps: Gaps::default(), heatmap_opacity: HEATMAP_OPACITY, heatmap_opacity_changed: false, heatmap_opacity_done: false, running: None, gap_marks: None, layer: None }
    }
}

pub fn grid_value(m: &mapache_mod_analysis::grid::Measure, v: f64) -> String {
    use mapache_mod_analysis::grid::Measure as M;
    match m {
        M::Problems | M::Incomplete { .. } | M::Unfit { .. } | M::Rating { .. } => {
            let pct = v * 100.0;
            if (pct - pct.round()).abs() < 0.005 { format!("{pct:.0} %") } else { format!("{pct:.2} %") }
        }
        M::Age => span(v as u32),
        M::Objects | M::Untagged | M::Editors => format!("{v:.0}"),
    }
}

pub fn cell_tag(c: &mapache_mod_analysis::grid::Cell, m: &mapache_mod_analysis::grid::Measure) -> String {
    use mapache_mod_analysis::grid::Measure as M;
    let v = grid_value(m, c.value);
    let k = c.behind.len();
    let parts = match m {
        M::Objects => Vec::new(),
        M::Problems => vec![trf("{share} with problems", &[("share", &v)]), trn("{n} with problems", "{n} with problems", k)],
        M::Incomplete { .. } => vec![trf("{share} of the keys missing", &[("share", &v)]), trn("{n} incomplete", "{n} incomplete", k)],
        M::Unfit { .. } => vec![trf("{share} don't fit", &[("share", &v)]), trn("{n} doesn't fit", "{n} don't fit", k)],
        M::Rating { .. } => vec![trf("{share} hard going", &[("share", &v)]), trn("{n} hard going", "{n} hard going", k)],
        M::Untagged => vec![trn("{n} untagged", "{n} untagged", k)],
        M::Age => vec![trf("Last edited: half within {median}", &[("median", &v)])],
        M::Editors => vec![trn("{n} person edited it last", "{n} people edited it last", c.value as usize)],
    };
    let mut parts = parts;
    parts.push(trn("{n} object", "{n} objects", c.objects));
    parts.join(" · ")
}

pub const STEPS: [[u8; 3]; 5] = [[0xb7, 0xd3, 0xf6], [0x6d, 0xa7, 0xec], [0x39, 0x87, 0xe5], [0x1c, 0x5c, 0xab], [0x0d, 0x36, 0x6b]];

fn rebuild_grid(t: &mut AnalysisTab, ds: &DataSet, packs: &[std::sync::Arc<mapache_mod_ontology::Compiled>], ignored: impl Fn(&mapache_validator::Issue) -> bool) {
    use mapache_mod_analysis::grid::Measure as M;
    t.grid_error = None;
    if !t.heatmap {
        t.grid = None;
        t.live = None;
        return;
    }
    let measure = match &t.map {
        MapMeasure::Objects => M::Objects,
        MapMeasure::Problems => M::Problems,
        MapMeasure::Incomplete(c) => M::Incomplete { pack: c.as_ref().map(|x| x.0.clone()), class: c.as_ref().map(|x| x.1.clone()) },
        MapMeasure::Unfit(c) => M::Unfit { pack: c.as_ref().map(|x| x.0.clone()), class: c.as_ref().map(|x| x.1.clone()) },
        MapMeasure::Untagged => M::Untagged,
        MapMeasure::Age => M::Age,
        MapMeasure::Editors => M::Editors,
        MapMeasure::Rating(pack, profile) => M::Rating { pack: pack.clone(), profile: profile.clone() },
    };
    let (Some((_, issues)), Some(area)) = (&t.measured, &t.grid_area) else { return };
    match mapache_mod_analysis::grid::LiveGrid::new(ds, area.clone(), t.zoom, measure, packs, issues.clone(), ignored) {
        Ok(g) => {
            t.grid = Some(g.grid());
            t.live = Some(g);
        }
        Err(e) => {
            t.grid = None;
            t.live = None;
            t.grid_error = Some(e);
        }
    }
}

fn on_layer(t: &mut AnalysisTab, layer: Option<u64>) {
    if t.layer == layer {
        return;
    }
    let (map, heatmap, zoom, heatmap_opacity) = (t.map.clone(), t.heatmap, t.zoom, t.heatmap_opacity);
    *t = AnalysisTab { map, heatmap, zoom, heatmap_opacity, layer, ..AnalysisTab::default() };
}

pub fn follow(t: &mut AnalysisTab, editor: &Editor) {
    on_layer(t, editor.layer().map(|l| l.uid));
    let (Some(live), Some(l)) = (t.live.as_mut(), editor.layer()) else { return };
    let packs = mapache_mod_ontology::enabled();
    match live.update(&l.ds, &packs, |i| mapache_editor::is_ignored(&l.ds, &editor.ignored, i)) {
        Ok(true) => t.grid = Some(live.grid()),
        Ok(false) => {}
        Err(e) => {
            t.grid = None;
            t.live = None;
            t.grid_error = Some(e);
        }
    }
}

fn objects(ds: &DataSet, area: Area, view: BBox, selection: &[Prim]) -> Vec<Prim> {
    match area {
        Area::All => mapache_mod_analysis::measure::all(ds),
        Area::View => mapache_mod_analysis::in_bbox(ds, &view),
        Area::Selection => mapache_mod_analysis::measured(ds, selection.iter().copied()),
        Area::Inside(a) if ds.is_live(a) => mapache_mod_analysis::inside(ds, a),
        Area::Inside(_) => Vec::new(),
    }
}

fn heatmap(ui: &mut egui::Ui, t: &mut AnalysisTab, ds: &DataSet, packs: &[std::sync::Arc<mapache_mod_ontology::Compiled>], editor: &Editor) {
    let profiles: Vec<(String, String, String)> = t.result.as_ref().map(|(s, ..)| s.profiles.iter().map(|r| (r.pack.clone(), r.class.clone(), r.label.clone())).collect()).unwrap_or_default();
    let unfit: Vec<(String, String, String)> = t.lines.iter().filter(|l| !l.unfit.is_empty()).map(|l| (l.pack.clone(), l.class.clone(), l.label.clone())).collect();
    let name_of = |list: &[(String, String, String)], pk: &str, cl: &str| list.iter().find(|x| x.0 == pk && x.1 == cl).map(|x| x.2.clone()).unwrap_or_else(|| cl.to_string());
    let lang = mapache_mod_ontology::language();
    let rated: Vec<(String, String, String)> = packs
        .iter()
        .filter_map(|c| c.assessment.as_ref().map(|a| (c, a)))
        .flat_map(|(c, a)| {
            let hard = a.level(mapache_mod_analysis::grid::HARD).and_then(|l| l.label.get(&lang)).map_or_else(|| trf("Level {n}", &[("n", &mapache_mod_analysis::grid::HARD.to_string())]), str::to_string);
            let lang = &lang;
            a.profiles.iter().map(move |p| (c.id().to_string(), p.id.clone(), trf("{level} or worse: {profile}", &[("level", &hard), ("profile", &p.label.get(lang).unwrap_or(&p.id))])))
        })
        .collect();
    let label = |m: &MapMeasure| -> String {
        match m {
            MapMeasure::Objects => tr("Objects").to_string(),
            MapMeasure::Problems => tr("With problems").to_string(),
            MapMeasure::Incomplete(None) => tr("Incomplete (every class)").to_string(),
            MapMeasure::Incomplete(Some((pk, cl))) => trf("Incomplete: {class}", &[("class", &name_of(&profiles, pk, cl))]),
            MapMeasure::Unfit(None) => tr("Doesn't fit (every class)").to_string(),
            MapMeasure::Unfit(Some((pk, cl))) => trf("Doesn't fit: {class}", &[("class", &name_of(&unfit, pk, cl))]),
            MapMeasure::Untagged => tr("Untagged").to_string(),
            MapMeasure::Age => tr("Age").to_string(),
            MapMeasure::Editors => tr("Editors").to_string(),
            MapMeasure::Rating(pk, pr) => name_of(&rated, pk, pr),
        }
    };
    crate::theme::group_title(ui, tr("Heatmap"), None);
    let mut changed = false;
    ui.horizontal(|ui| {
        let zooms = [15u8, 16, 17];
        let names = zooms.map(|z| format!("z{z}"));
        let width = ui.available_width() - crate::ui::segments_width(ui, &names.each_ref().map(String::as_str)) - ui.spacing().item_spacing.x;
        let shown = label(&t.map);
        egui::ComboBox::from_id_salt("analysis_map").selected_text(shown.clone()).width(width.max(combo_width(ui, &shown))).show_ui(ui, |ui| {
            let mut choices = vec![MapMeasure::Objects, MapMeasure::Problems, MapMeasure::Incomplete(None)];
            choices.extend(profiles.iter().map(|(pk, cl, _)| MapMeasure::Incomplete(Some((pk.clone(), cl.clone())))));
            choices.push(MapMeasure::Unfit(None));
            choices.extend(unfit.iter().map(|(pk, cl, _)| MapMeasure::Unfit(Some((pk.clone(), cl.clone())))));
            choices.extend([MapMeasure::Untagged, MapMeasure::Age, MapMeasure::Editors]);
            choices.extend(rated.iter().map(|(pk, pr, _)| MapMeasure::Rating(pk.clone(), pr.clone())));
            for c in choices {
                let text = label(&c);
                if ui.selectable_label(t.map == c, text).clicked() && t.map != c {
                    t.map = c;
                    changed = true;
                }
            }
        });
        crate::ui::segments(ui, |s| {
            for (z, name) in zooms.into_iter().zip(names) {
                if s.add(t.zoom == z, name).on_hover_text(tr("Cells are map tiles at this zoom (z15 about 1 km, z16 600 m, z17 300 m)")).clicked() && t.zoom != z {
                    t.zoom = z;
                    changed = true;
                }
            }
        });
    });
    if changed {
        rebuild_grid(t, ds, packs, |i| mapache_editor::is_ignored(ds, &editor.ignored, i));
    }
    if let Some(e) = &t.grid_error {
        crate::ui::notice(ui, crate::ui::Status::Warning, e);
    }
    if let Some(g) = &t.grid {
        crate::ui::legend(
            ui,
            STEPS.iter().enumerate().map(|(i, c)| {
                let label = match i {
                    0 => trf("under {v}", &[("v", &grid_value(&g.measure, g.breaks[0]))]),
                    _ => format!("≥ {}", grid_value(&g.measure, g.breaks[i - 1])),
                };
                (crate::theme::rgb(*c), label)
            }),
        );
        let r = crate::theme::percent_slider(ui, &mut t.heatmap_opacity, 10..=90, tr("Opacity")).on_hover_text(tr("How opaque the cells are. Lower it to see the map under them"));
        t.heatmap_opacity_changed |= r.changed();
        t.heatmap_opacity_done |= r.drag_stopped() || (r.changed() && !r.dragged());
    }
}

fn button_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE).size().x) + 2.0 * ui.spacing().button_padding.x
}

fn combo_width(ui: &egui::Ui, text: &str) -> f32 {
    button_width(ui, text) + ui.spacing().icon_width + ui.spacing().icon_spacing
}

fn pick_area(ui: &mut egui::Ui, area: &mut Area, ds: &DataSet, selection: &[Prim], width: f32) {
    let chosen = match *area {
        Area::Inside(a) if ds.is_live(a) => Some(a),
        _ => None,
    };
    let selected = match selection {
        [a] if mapache_mod_analysis::is_area(ds, *a) => Some(*a),
        _ => None,
    };
    let inside = |a: Prim| trf("Inside {name}", &[("name", &ds.label(a))]);
    let mut options = vec![(Area::All, tr("All data").to_string()), (Area::View, tr("The view").to_string()), (Area::Selection, tr("The selection").to_string())];
    for a in chosen.into_iter().chain(selected.filter(|&s| Some(s) != chosen)) {
        options.push((Area::Inside(a), inside(a)));
    }
    let shown = options.iter().find(|(a, _)| a == area).map_or_else(|| tr("All data").to_string(), |(_, n)| n.clone());
    let tip = tr("Only what lies inside this area (a boundary, a multipolygon, a closed way). Select one to choose it");
    egui::ComboBox::from_id_salt("analysis_area").selected_text(shown.clone()).width(width.max(combo_width(ui, &shown))).show_ui(ui, |ui| {
        for (a, name) in options {
            let r = ui.selectable_value(area, a, name);
            if matches!(a, Area::Inside(_)) {
                r.on_hover_text(tip);
            }
        }
    });
}

impl AnalysisTab {
    pub fn busy(&self) -> bool {
        self.running.is_some() || self.gaps.running.is_some()
    }
}

fn span(days: u32) -> String {
    match days {
        d if d < 60 => trn("{n} day", "{n} days", d as usize),
        d if d < 730 => trn("{n} month", "{n} months", (d as f64 / 30.44).round() as usize),
        d => trn("{n} year", "{n} years", (d as f64 / 365.25).round() as usize),
    }
}

pub fn tab(ui: &mut egui::Ui, t: &mut AnalysisTab, editor: &Editor, view: BBox, calls: &mut Vec<ActionCall>, hover: &mut Vec<Prim>) {
    crate::theme::panel_title(ui, tr("Analysis"), |_| {});
    on_layer(t, editor.layer().map(|l| l.uid));
    let Some(l) = editor.layer() else {
        crate::ui::empty_state(ui, tr("No data"));
        return;
    };
    let ds = &l.ds;
    if !ds.has_live() {
        crate::ui::empty_state(ui, tr("No data loaded in this layer"));
        t.gap_marks = None;
        return;
    }
    let mut clicked = false;
    ui.horizontal(|ui| {
        let analyse = icons::with("chart-no-axes-combined", tr("Analyze"));
        let width = ui.available_width() - button_width(ui, &analyse) - ui.spacing().item_spacing.x;
        pick_area(ui, &mut t.area, ds, l.selection(), width);
        clicked = ui.add_enabled(t.running.is_none(), egui::Button::new(analyse)).on_hover_text(tr("Measure the area; all loaded data is checked for issues first")).clicked();
    });
    let packs = mapache_mod_ontology::enabled();
    let packs_key = std::sync::Arc::as_ptr(&packs) as usize;
    let onto = editor.modules().any(|(m, on)| m.id == "ontology" && on);
    if !onto || packs.is_empty() {
        ui.label(crate::theme::hint(tr("Completeness needs the Ontologies module and a pack with profiles, such as Mapping basics (Settings → Packs).")));
    }
    let stale = t.result.as_ref().is_some_and(|(_, generation, area, pk)| *generation != ds.generation() || *area != t.area || *pk != packs_key);
    if let Some((got, area, pk, grid_area)) = t.running.as_mut().and_then(|(run, area, pk, ga)| run.poll().map(|m| (m, *area, *pk, ga.clone()))) {
        let auto = t.running.take().is_some_and(|(run, ..)| run.auto);
        let m = match got {
            Ok(m) => m,
            Err(e) => {
                t.grid_error = Some(e);
                return;
            }
        };
        t.lines = class_lines(&m.summary);
        t.walk = None;
        t.result = Some((m.summary, m.generation, area, pk));
        t.grid_area = Some(grid_area);
        t.measured = Some((m.objects, m.issues));
        if auto && let Ok(m) = std::env::var("MAPACHE_ANALYSIS_MAP") {
            t.heatmap = true;
            t.map = match m.as_str() {
                "objects" => MapMeasure::Objects,
                "problems" => MapMeasure::Problems,
                "incomplete" => MapMeasure::Incomplete(None),
                "unfit" => MapMeasure::Unfit(None),
                "untagged" => MapMeasure::Untagged,
                "age" => MapMeasure::Age,
                "editors" => MapMeasure::Editors,
                "rating" => packs.iter().find_map(|c| c.assessment.as_ref().and_then(|a| a.profiles.first()).map(|p| MapMeasure::Rating(c.id().to_string(), p.id.clone()))).unwrap_or_default(),
                _ => t.map.clone(),
            };
        }
        rebuild_grid(t, ds, &packs, |i| mapache_editor::is_ignored(ds, &editor.ignored, i));
        if auto && let Some(path) = std::env::var_os("MAPACHE_ANALYSIS_COMPARE") {
            t.before = std::fs::read_to_string(path).ok().and_then(|text| mapache_mod_analysis::compare::Figures::read(&text).ok());
        }
        if auto
            && std::env::var_os("MAPACHE_ANALYSIS_WALK").is_some()
            && let Some(l) = t.lines.iter().find(|l| !l.unfit.is_empty())
        {
            t.walk = Some(Walk { title: format!("{}: {}", l.label, trn("{n} doesn't fit", "{n} don't fit", l.unfit.len())), prims: l.unfit.clone(), at: 0 });
            visit(ds, l.unfit[0], calls);
        }
    }
    {
        let auto = t.result.is_none() && t.running.is_none() && std::env::var_os("MAPACHE_ANALYSIS").is_some();
        if (clicked && t.running.is_none()) || auto {
            let copy = ds.copy_for_reading();
            let (area, selection, ignored, packs) = (t.area, l.selection().to_vec(), editor.ignored.clone(), packs.clone());
            let grid_area = match t.area {
                Area::All => mapache_mod_analysis::grid::Area::All,
                Area::View => mapache_mod_analysis::grid::Area::Box(view),
                Area::Selection => mapache_mod_analysis::grid::Area::These(l.selection().to_vec()),
                Area::Inside(a) => mapache_mod_analysis::grid::Area::Inside(a),
            };
            let run = spawn(ui.ctx(), auto, move || {
                let ds = copy;
                let objects = objects(&ds, area, view, &selection);
                let issues = mapache_mod_analysis::all_issues(&ds, &packs);
                let summary = mapache_mod_analysis::measure::summary(&ds, &objects, &packs, &issues, |i| mapache_editor::is_ignored(&ds, &ignored, i));
                Measured { summary, objects, issues, generation: ds.generation() }
            });
            t.running = Some((run, t.area, packs_key, grid_area));
        }
        if t.running.is_some() {
            crate::ui::loading_row(ui, tr("Analyzing…"));
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        } else if stale {
            ui.label(crate::theme::hint(tr("The data, the area or the packs changed, so analyze again")));
        }
    }
    if t.result.is_none() {
        gaps(ui, t, editor, view, false, calls, hover);
        return;
    }
    let mut heatmap_toggled = false;
    ui.horizontal(|ui| {
        let labels = [icons::with("download", tr("Export")), icons::with("git-compare", tr("Compare…")), icons::with("grid", tr("Heatmap"))];
        let need: Vec<f32> = labels.iter().map(|l| button_width(ui, l)).collect();
        let gaps = ui.spacing().item_spacing.x * (labels.len() - 1) as f32;
        let extra = ((ui.available_width() - gaps - need.iter().sum::<f32>()) / labels.len() as f32).max(0.0);
        let size = |i: usize| egui::vec2(need[i] + extra, crate::theme::ROW);
        let centred = |text: &String| (egui::Atom::grow(), text.clone(), egui::Atom::grow());
        crate::ui::menu_with(ui, egui::Button::new(centred(&labels[0])).min_size(size(0)).wrap_mode(egui::TextWrapMode::Extend), false, |ui| {
            let area = match &t.grid_area {
                Some(mapache_mod_analysis::grid::Area::Box(b)) => serde_json::json!(b.swne()),
                Some(mapache_mod_analysis::grid::Area::These(_)) => serde_json::json!("selection"),
                Some(mapache_mod_analysis::grid::Area::Inside(a)) => serde_json::json!({ "inside": ds.osm_id(*a).to_string() }),
                _ => serde_json::json!("all"),
            };
            let measure: Option<serde_json::Value> = t.heatmap.then(|| match &t.map {
                MapMeasure::Objects => serde_json::json!({ "measure": "objects" }),
                MapMeasure::Problems => serde_json::json!({ "measure": "problems" }),
                MapMeasure::Incomplete(None) => serde_json::json!({ "measure": "incomplete" }),
                MapMeasure::Incomplete(Some((pk, cl))) => serde_json::json!({ "measure": "incomplete", "pack": pk, "class": cl }),
                MapMeasure::Unfit(None) => serde_json::json!({ "measure": "unfit" }),
                MapMeasure::Unfit(Some((pk, cl))) => serde_json::json!({ "measure": "unfit", "pack": pk, "class": cl }),
                MapMeasure::Untagged => serde_json::json!({ "measure": "untagged" }),
                MapMeasure::Age => serde_json::json!({ "measure": "age" }),
                MapMeasure::Editors => serde_json::json!({ "measure": "editors" }),
                MapMeasure::Rating(pk, pr) => serde_json::json!({ "measure": "rating", "pack": pk, "profile": pr }),
            });
            let mut export = |name: &str, ext: &str, filter: &str, grid: bool| {
                let Some(path) = crate::file_dialog::FileDialog::new().set_file_name(format!("{name}.{ext}")).add_filter(filter, &[ext]).save_file() else { return };
                let mut p = serde_json::json!({ "path": path.to_string_lossy(), "format": ext, "area": area });
                if grid && let (Some(m), Some(obj)) = (&measure, p.as_object_mut()) {
                    if let Some(mo) = m.as_object() {
                        obj.extend(mo.clone());
                    }
                    obj.insert("zoom".into(), serde_json::json!(t.zoom));
                }
                calls.push(ActionCall::new("analysis.export", p));
            };
            if ui.button(tr("Summary (JSON)")).clicked() {
                export("analysis", "json", "JSON", true);
                ui.close();
            }
            if ui.button(tr("Completeness by class and key (CSV)")).clicked() {
                export("completeness", "csv", "CSV", false);
                ui.close();
            }
            if ui.button(tr("Objects with their classes (GeoJSON)")).on_hover_text(tr("Each object a pack says something about, with its classes, whether it fits, its keys at fault and its level per profile")).clicked() {
                export("analysis-objects", "geojson", "GeoJSON", false);
                ui.close();
            }
            if measure.is_some() {
                if ui.button(tr("The grid (GeoJSON)")).clicked() {
                    export("analysis-grid", "geojson", "GeoJSON", true);
                    ui.close();
                }
                if ui.button(tr("The grid (CSV)")).clicked() {
                    export("analysis-grid", "csv", "CSV", true);
                    ui.close();
                }
            }
        });
        if ui.add(egui::Button::new(centred(&labels[1])).min_size(size(1)).wrap_mode(egui::TextWrapMode::Extend)).on_hover_text(tr("Compare with an earlier JSON export of the same area, to see what changed since")).clicked()
            && let Some(path) = crate::file_dialog::FileDialog::new().add_filter("JSON", &["json"]).pick_file()
        {
            let got = std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|text| mapache_mod_analysis::compare::Figures::read(&text));
            (t.before, t.before_error) = match got {
                Ok(f) => (Some(f), None),
                Err(e) => (None, Some(e)),
            };
        }
        let tip = if t.heatmap { tr("Hide heatmap") } else { tr("Show heatmap") };
        heatmap_toggled = ui.add(egui::Button::new(centred(&labels[2])).selected(t.heatmap).min_size(size(2)).wrap_mode(egui::TextWrapMode::Extend)).on_hover_text(tip).clicked();
    });
    if heatmap_toggled {
        t.heatmap = !t.heatmap;
        rebuild_grid(t, ds, &packs, |i| mapache_editor::is_ignored(ds, &editor.ignored, i));
    }
    if let Some(e) = &t.before_error {
        crate::ui::notice(ui, crate::ui::Status::Error, e);
    }
    walk(ui, t, ds, calls, hover);
    if t.heatmap {
        ui.add_space(crate::theme::space::M);
        crate::theme::block(ui, |ui| {
            heatmap(ui, t, ds, &packs, editor);
        });
    }
    let Some(result) = t.result.take() else { return };
    let s = &result.0;
    let mut picked: Option<Walk> = None;
    ui.add_space(crate::theme::space::M);
    crate::theme::scroll(ui, |ui| {
        let compared = t.before.is_some();
        if let Some(before) = &t.before
            && !changes(ui, s, before, &t.lines)
        {
            t.before = None;
        }
        if compared {
            crate::theme::section_after_rule(ui, tr("Overview"), None, |_| {});
        } else {
            crate::theme::section_title(ui, tr("Overview"), None, |_| {});
        }
        ui.label(trn("{n} object", "{n} objects", s.objects));
        ui.spacing_mut().indent = crate::theme::space::L;
        ui.indent("analysis.overview", |ui| {
            let open = ui
                .horizontal(|ui| {
                    number(ui, trnf("{n} with problems", "{n} with problems", s.with_problems.len(), &[]), tr("Select them"), true, &s.with_problems, ds, calls, hover, "", &mut picked);
                    crate::theme::more(ui, "analysis.more.problems")
                })
                .inner;
            if open {
                crate::theme::more_text(ui, trf("{rate} % have an error or warning", &[("rate", &format!("{:.1}", s.issue_rate()))]));
            }
            if !s.untagged.is_empty() {
                number(ui, trn("{n} untagged way or relation", "{n} untagged ways and relations", s.untagged.len()), tr("Select them"), true, &s.untagged, ds, calls, hover, "", &mut picked);
            }
            let aged = s.objects > s.age.unknown;
            let open = ui
                .horizontal(|ui| {
                    ui.label(trn("{n} person edited it last", "{n} people edited it last", s.editors));
                    aged && crate::theme::more(ui, "analysis.more.editors")
                })
                .inner;
            if open {
                crate::theme::more_text(ui, trf("Last edited: half within {median}, 90 % within {p90}", &[("median", &span(s.age.median_days)), ("p90", &span(s.age.p90_days))]));
            }
        });

        if !s.issues.is_empty() {
            crate::theme::section_after_rule(ui, tr("Issues"), Some(s.issues.iter().map(|r| r.count).sum()), |_| {});
            for r in &s.issues {
                ui.horizontal(|ui| {
                    let (icon, color) = crate::theme::severity(ui, r.severity);
                    ui.label(RichText::new(icons::icon(icon)).color(color));
                    let title = crate::i18n::tr_msg(&r.title);
                    let count_id = egui::Id::unique(("analysis_issue_count", title.as_str()));
                    let count_w: f32 = ui.data(|d| d.get_temp(count_id)).unwrap_or(crate::theme::ROW);
                    let title_w = (ui.available_width() - count_w - ui.spacing().item_spacing.x).max(0.0);
                    ui.scope(|ui| {
                        ui.set_max_width(title_w);
                        ui.add(egui::Label::new(title.as_str()).truncate());
                    });
                    let from = ui.cursor().left();
                    number(ui, r.count.to_string(), tr("Select them"), true, &r.objects, ds, calls, hover, &title, &mut picked);
                    let w = ui.min_rect().right() - from;
                    ui.data_mut(|d| d.insert_temp(count_id, w));
                });
            }
        }

        if !t.lines.is_empty() {
            crate::theme::section_info_after_rule(ui, tr("Classes"), tr("For each ontology class, its objects, those that don't fit the pack (a warning or an error), those without every key they should carry, and the keys at fault."));
            let mut rest = &t.lines[..];
            while let Some(first) = rest.first() {
                let n = rest.iter().take_while(|l| l.pack == first.pack).count();
                let (group, after) = rest.split_at(n);
                rest = after;
                let (todo, fine): (Vec<&ClassLine>, Vec<&ClassLine>) = group.iter().partition(|l| to_check(l));
                let open = crate::theme::collapsible(ui, &format!("analysis.classes.{}", first.pack), &first.pack_name, Some(group.len()), |ui| {
                    ui.label(crate::theme::hint(trn("{n} to check", "{n} to check", todo.len())));
                });
                if !open {
                    continue;
                }
                ui.spacing_mut().indent = crate::theme::space::L;
                crate::theme::indent_marked(ui, ("analysis.pack", &first.pack), |ui, rows| {
                    for l in todo {
                        class_line(ui, l, ds, calls, hover, &mut picked, rows);
                    }
                    if !fine.is_empty() && crate::theme::collapsible_with(ui, &format!("analysis.classes.{}.fine", first.pack), trn("{n} class with nothing to check", "{n} classes with nothing to check", fine.len()), None, false, |_| {}) {
                        crate::theme::indent_marked(ui, ("analysis.fine", &first.pack), |ui, rows| {
                            for l in fine {
                                class_line(ui, l, ds, calls, hover, &mut picked, rows);
                            }
                        });
                    }
                });
            }
        }
        let c = &s.conformance;
        if !c.elements.is_empty() {
            crate::theme::section_after_rule(ui, tr("Quality elements (ISO 19157)"), None, |_| {});
            for e in &c.elements {
                ui.horizontal(|ui| {
                    ui.label(element_label(e.element));
                    number(ui, trn("{n} object", "{n} objects", e.objects.len()), tr("Select them"), false, &e.objects, ds, calls, hover, element_label(e.element), &mut picked);
                });
            }
        }
        if c.ratings.iter().any(|x| !x.levels.is_empty()) {
            crate::theme::section_info_after_rule(ui, tr("Accessibility"), tr("How each profile rates the objects the pack's rules say something about. White means no rule matched what is mapped, not proof that it's fine."));
        }
        let lang = mapache_mod_ontology::language();
        for row in &c.ratings {
            let Some(a) = packs.iter().find(|p| p.id() == row.pack).and_then(|p| p.assessment.as_ref()) else { continue };
            if row.levels.is_empty() {
                continue;
            }
            ui.add_space(crate::theme::space::S);
            ui.label(RichText::new(format!("{} · {}", row.pack_name, row.label)).strong());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                for (level, prims) in &row.levels {
                    let l = a.level(*level);
                    let name = l.and_then(|x| x.label.get(&lang)).map(str::to_string).unwrap_or_else(|| level.to_string());
                    let text = format!("{name} {}", prims.len());
                    let mut job = egui::text::LayoutJob::default();
                    let font = egui::FontId::proportional(crate::theme::size::SMALL);
                    job.append("■ ", 0.0, egui::TextFormat { font_id: font.clone(), color: l.map_or(egui::Color32::GRAY, |x| crate::ontology_ui::colour(&x.colour)), ..Default::default() });
                    job.append(&text, 0.0, egui::TextFormat { font_id: font, color: ui.visuals().text_color(), ..Default::default() });
                    number_shown(ui, job.into(), text, tr("Select them"), true, prims, ds, calls, hover, &format!("{} · {}", row.pack_name, row.label), &mut picked);
                }
                if !row.impassable.is_empty() {
                    number(ui, trn("{n} can't be passed", "{n} can't be passed", row.impassable.len()), tr("Select them"), true, &row.impassable, ds, calls, hover, &format!("{} · {}", row.pack_name, row.label), &mut picked);
                }
            });
        }
        gaps(ui, t, editor, view, true, calls, hover);
    });
    if picked.is_some() {
        t.walk = picked;
    }
    t.result = Some(result);
}

fn signed(d: i64) -> String {
    if d < 0 { format!("−{}", -d) } else { format!("+{d}") }
}

fn changes(ui: &mut egui::Ui, s: &mapache_mod_analysis::Summary, before: &mapache_mod_analysis::compare::Figures, lines: &[ClassLine]) -> bool {
    let d = mapache_mod_analysis::compare::compare(&mapache_mod_analysis::compare::Figures::of(s), before);
    let n = |v: &serde_json::Value| v.as_i64().unwrap_or(0);
    let title = match before.measured_at.as_deref().and_then(mapache_core::timestamp::parse) {
        Some(at) => trf("Since {date}", &[("date", &mapache_core::timestamp::minutes(at))]),
        None => tr("Since the earlier measure").to_string(),
    };
    let mut keep = true;
    crate::theme::section_title(ui, title, None, |ui| {
        if ui.small_button(icons::icon("x")).on_hover_text(tr("Stop comparing")).clicked() {
            keep = false;
        }
    });
    let mut any = false;
    let mut line = |ui: &mut egui::Ui, what: String, parts: Vec<String>| {
        if !parts.is_empty() {
            any = true;
            ui.horizontal_wrapped(|ui| {
                ui.label(what);
                ui.label(crate::theme::hint(parts.join(" · ")));
            });
        }
    };
    let count = |name: &str, v: i64| (v != 0).then(|| format!("{name} {}", signed(v)));
    let overview: Vec<String> = [count(tr("objects"), n(&d["objects"])), count(tr("with problems"), n(&d["with_problems"])), count(tr("untagged"), n(&d["untagged"]))].into_iter().flatten().collect();
    line(ui, tr("Overview").to_string(), overview);
    if let Some(issues) = d["issues"].as_object() {
        for (code, v) in issues {
            let title = s.issues.iter().find(|r| r.code == code.as_str()).map(|r| r.title.to_string()).or_else(|| mapache_validator::check_title(code).map(str::to_string)).unwrap_or_else(|| code.clone());
            line(ui, crate::i18n::tr_msg(&title), vec![signed(n(v))]);
        }
    }
    for c in d["classes"].as_array().into_iter().flatten() {
        let (pack, class) = (c["pack"].as_str().unwrap_or_default(), c["class"].as_str().unwrap_or_default());
        let label = lines.iter().find(|l| l.pack == pack && l.class == class).map_or_else(|| class.to_string(), |l| l.label.clone());
        let mut parts: Vec<String> = [count(tr("objects"), n(&c["objects"])), count(tr("don't fit"), n(&c["unfit"])), count(tr("incomplete"), n(&c["incomplete"]))].into_iter().flatten().collect();
        if let Some(x) = c["completeness"].as_f64().filter(|x| x.abs() >= 0.0005) {
            parts.push(trf("keys {change} %", &[("change", &format!("{}{:.1}", if x < 0.0 { "−" } else { "+" }, x.abs() * 100.0))]));
        }
        line(ui, label, parts);
    }
    for r in d["impassable"].as_array().into_iter().flatten() {
        let (pack, profile) = (r["pack"].as_str().unwrap_or_default(), r["profile"].as_str().unwrap_or_default());
        let label = s.conformance.ratings.iter().find(|x| x.pack == pack && x.profile == profile).map_or_else(|| format!("{pack} · {profile}"), |x| format!("{} · {}", x.pack_name, x.label));
        line(ui, label, vec![format!("{} {}", tr("can't be passed"), signed(n(&r["impassable"])))]);
    }
    if !any {
        ui.label(crate::theme::hint(tr("Nothing changed")));
    }
    keep
}

fn gaps(ui: &mut egui::Ui, t: &mut AnalysisTab, editor: &Editor, view: BBox, after: bool, calls: &mut Vec<ActionCall>, hover: &mut Vec<Prim>) {
    let Some(l) = editor.layer() else { return };
    let ds = &l.ds;
    let g = &mut t.gaps;
    let about = tr("Finds places where data is probably still missing, such as residential areas without buildings or streets without addresses. They're hints to check on imagery or on the ground, not errors.");
    if after {
        crate::theme::section_info_after_rule(ui, tr("Coverage gaps"), about);
    } else {
        crate::theme::section_title_info(ui, tr("Coverage gaps"), about);
    }
    let mut changed = false;
    egui::ComboBox::from_id_salt("analysis_gaps").selected_text(g.rule.name()).width(ui.available_width().min(crate::ui::width::INPUT_LG)).show_ui(ui, |ui| {
        for r in [GapRule::EmptyResidential, GapRule::BuildingsWithoutAddress, GapRule::StreetsWithoutAddresses, GapRule::StreetsWithoutSidewalks, GapRule::Reference] {
            if ui.selectable_label(g.rule == r, r.name()).clicked() && g.rule != r {
                g.rule = r;
                g.within = r.within().unwrap_or(g.within);
                changed = true;
            }
        }
    });
    if g.rule == GapRule::Reference {
        let refs = editor.references();
        if refs.is_empty() {
            ui.label(crate::theme::hint(tr("Open a reference layer first (File → Open Reference Layer…).")));
        } else {
            g.layer = g.layer.min(refs.len() - 1);
            ui.horizontal(|ui| {
                ui.label(tr("Layer"));
                egui::ComboBox::from_id_salt("analysis_gaps_layer").selected_text(refs[g.layer].name.as_str()).show_ui(ui, |ui| {
                    for (i, r) in refs.iter().enumerate() {
                        changed |= ui.selectable_value(&mut g.layer, i, r.name.as_str()).changed();
                    }
                });
            });
            ui.horizontal(|ui| {
                ui.label(tr("Answered by"));
                changed |= ui.add(crate::ui::TextEdit::singleline(&mut g.query).desired_width(crate::ui::width::INPUT_SM)).on_hover_text(tr("The OSM objects that answer a feature, in search syntax (building, highway, amenity=bench…)")).changed();
            });
        }
    }
    if g.rule.within().is_some() {
        ui.horizontal(|ui| {
            ui.label(tr("Within"));
            changed |= ui.add(crate::theme::Number::new(&mut g.within).range(1.0..=1000.0).speed(1.0).suffix(" m")).changed();
        });
    }
    if changed {
        g.found = None;
        g.error = None;
        t.gap_marks = None;
    }
    if let Some(got) = g.running.as_mut().and_then(Running::poll) {
        g.running = None;
        let (answer, generation) = got.unwrap_or_else(|e| (Err(e), 0));
        match answer {
            Ok(found) => {
                t.gap_marks = Some((std::sync::Arc::new(found.iter().map(|c| c.bbox).collect()), 0));
                g.found = Some((found, generation));
                g.at = 0;
                g.error = None;
            }
            Err(e) => {
                g.found = None;
                g.error = Some(e);
                t.gap_marks = None;
            }
        }
    }
    let stale = g.found.as_ref().is_some_and(|(_, generation)| *generation != ds.generation());
    ui.horizontal(|ui| {
        let auto = g.found.is_none() && g.error.is_none() && g.running.is_none() && std::env::var_os("MAPACHE_ANALYSIS_GAPS").is_some();
        if auto {
            g.rule = match std::env::var("MAPACHE_ANALYSIS_GAPS").as_deref() {
                Ok("buildings_without_address") => GapRule::BuildingsWithoutAddress,
                Ok("streets_without_addresses") => GapRule::StreetsWithoutAddresses,
                Ok("streets_without_sidewalks") => GapRule::StreetsWithoutSidewalks,
                Ok("reference") => GapRule::Reference,
                _ => GapRule::EmptyResidential,
            };
            g.within = g.rule.within().unwrap_or(g.within);
        }
        let clicked = ui.add_enabled(g.running.is_none(), egui::Button::new(icons::with("scan-search", tr("Find")))).on_hover_text(tr("Look for these places in the area chosen above")).clicked();
        if clicked || auto {
            use mapache_mod_analysis::coverage::Heuristic as H;
            let layer = g.layer;
            let refs: Vec<mapache_editor::ReferenceLayer> = match (g.rule, editor.references().get(layer)) {
                (GapRule::Reference, Some(r)) => vec![mapache_editor::ReferenceLayer { uid: r.uid, name: r.name.clone(), path: r.path.clone(), data: r.data.clone(), visible: r.visible, task: None }],
                _ => Vec::new(),
            };
            let h = match g.rule {
                GapRule::EmptyResidential => H::EmptyResidential,
                GapRule::BuildingsWithoutAddress => H::BuildingsWithoutAddress { within: g.within },
                GapRule::StreetsWithoutAddresses => H::StreetsWithoutAddresses { within: g.within },
                GapRule::StreetsWithoutSidewalks => H::StreetsWithoutSidewalks,
                GapRule::Reference => H::Reference { layer: 0, query: g.query.clone(), within: g.within },
            };
            let copy = ds.copy_for_reading();
            let (area, selection) = (t.area, l.selection().to_vec());
            g.running = Some(spawn(ui.ctx(), auto, move || {
                let ds = copy;
                let objs = objects(&ds, area, view, &selection);
                let found = mapache_mod_analysis::coverage::find(&ds, &objs, &h, &refs).map(|mut v| {
                    for c in &mut v {
                        if let Some(f) = &mut c.feature {
                            f.0 = layer;
                        }
                    }
                    v
                });
                (found, ds.generation())
            }));
        }
        if g.running.is_some() {
            ui.spinner();
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        } else if stale {
            ui.label(crate::theme::hint(tr("The data changed, so find again")));
        }
    });
    if let Some(e) = &g.error {
        crate::ui::notice(ui, crate::ui::Status::Warning, e);
    }
    let Some((found, _)) = &g.found else { return };
    if found.is_empty() {
        crate::ui::empty_state(ui, tr("None found."));
        return;
    }
    let all: Vec<Prim> = found.iter().flat_map(|c| c.prims.iter().copied()).collect();
    let title = trn("{n} place", "{n} places", found.len());
    let stepped = walk_card(ui, &title, tr("Clear the places and their marks on the map"), g.at, found.len(), &found[g.at].prims, hover, (!all.is_empty()).then_some(|ui: &mut egui::Ui, hover: &mut Vec<Prim>| {
        count(ui, tr("Select all").to_string(), tr("Select the objects of every place"), true, &all, ds, calls, hover);
    }));
    let (go, clear) = (stepped.go, stepped.stop);
    if clear {
        g.found = None;
        g.at = 0;
        t.gap_marks = None;
        return;
    }
    if let Some(i) = go {
        g.at = i;
        let c = &found[i];
        frame(calls, c.bbox);
        match c.feature {
            Some((layer, feature)) => calls.push(ActionCall::new("reference.select", serde_json::json!({ "layer": layer, "feature": feature }))),
            None => calls.push(crate::map::select(ds, &c.prims)),
        }
        if let Some((_, at)) = &mut t.gap_marks {
            *at = i;
        }
    }
}

fn walk(ui: &mut egui::Ui, t: &mut AnalysisTab, ds: &DataSet, calls: &mut Vec<ActionCall>, hover: &mut Vec<Prim>) {
    let Some(w) = &mut t.walk else { return };
    w.prims.retain(|&p| ds.is_live(p));
    if w.prims.is_empty() {
        t.walk = None;
        return;
    }
    w.at = w.at.min(w.prims.len() - 1);
    let stepped = walk_card(ui, &w.title, tr("Stop going through them"), w.at, w.prims.len(), &w.prims[w.at..=w.at], hover, None::<fn(&mut egui::Ui, &mut Vec<Prim>)>);
    if let Some(i) = stepped.go {
        w.at = i;
        visit(ds, w.prims[i], calls);
    }
    if stepped.stop {
        t.walk = None;
    }
}

fn visit(ds: &DataSet, p: Prim, calls: &mut Vec<ActionCall>) {
    if let Some(b) = mapache_mod_ontology::spatial::bbox(ds, p) {
        frame(calls, b);
    }
    calls.push(crate::map::select(ds, &[p]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shares_are_whole_when_they_are_else_two_decimals() {
        let m = mapache_mod_analysis::grid::Measure::Problems;
        assert_eq!(grid_value(&m, 0.2), "20 %");
        assert_eq!(grid_value(&m, 0.0), "0 %");
        assert_eq!(grid_value(&m, 2.0 / 690.0), "0.29 %");
        assert_eq!(grid_value(&m, 1.0 / 3.0), "33.33 %");
    }
}
