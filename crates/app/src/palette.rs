use eframe::egui::{self, Color32, Key};

use mapache_core::{BBox, LatLon, OsmId};
use mapache_io::geocode::{self, Place};
use mapache_editor::query::Query;
use mapache_editor::{ActionCall, Editor};
use mapache_presets::fold;
use serde_json::{json, Value};
use crate::i18n::{tr, trf, trn};

pub struct AppCommand {
    pub id: &'static str,
    pub name: &'static str,
    pub shortcut: Option<&'static str>,
    pub icon: &'static str,
}

pub const APP_COMMANDS: &[AppCommand] = &[
    AppCommand { id: "app.open_dialog", name: "Open file…", shortcut: Some("Cmd+O"), icon: "folder-open" },
    AppCommand { id: "app.open_reference", name: "Open reference layer (GeoJSON, KML, Shapefile)…", shortcut: Some("Cmd+Shift+O"), icon: "map" },
    AppCommand { id: "app.save", name: "Save", shortcut: Some("Cmd+S"), icon: "save" },
    AppCommand { id: "app.save_as", name: "Save as…", shortcut: Some("Cmd+Shift+S"), icon: "save" },
    AppCommand { id: "app.open_session", name: "Open session…", shortcut: None, icon: "folder-open" },
    AppCommand { id: "app.save_session", name: "Save session…", shortcut: None, icon: "archive" },
    AppCommand { id: "app.export_journal", name: "Save steps as macro (JSON)…", shortcut: None, icon: "file-code" },
    AppCommand { id: "app.download_area", name: "Download area… (drag a rectangle)", shortcut: Some("D"), icon: "cloud-download" },
    AppCommand { id: "app.download_view", name: "Download visible area", shortcut: Some("Alt+D"), icon: "cloud-download" },
    AppCommand { id: "app.download_selected_polygon", name: "Download OSM data inside the selected polygon", shortcut: None, icon: "cloud-download" },
    AppCommand { id: "app.download_along_selected", name: "Download OSM data along the selected line", shortcut: None, icon: "route" },
    AppCommand { id: "app.download_object", name: "Download objects by id or address…", shortcut: None, icon: "cloud-download" },
    AppCommand { id: "app.query_download", name: "Download with a query (Overpass)…", shortcut: None, icon: "search" },
    AppCommand { id: "app.review", name: "Review & upload changes…", shortcut: Some("Cmd+Shift+U"), icon: "cloud-upload" },
    AppCommand { id: "app.changesets", name: "Your changesets", shortcut: None, icon: "git-commit-horizontal" },
    AppCommand { id: "view.zoom_in", name: "Zoom in", shortcut: Some("Plus"), icon: "zoom-in" },
    AppCommand { id: "view.zoom_out", name: "Zoom out", shortcut: Some("Minus"), icon: "zoom-out" },
    AppCommand { id: "view.zoom_data", name: "Zoom to all data", shortcut: Some("Home"), icon: "maximize" },
    AppCommand { id: "view.zoom_selection", name: "Zoom to selection (frame selected)", shortcut: Some("F"), icon: "scan" },
    AppCommand { id: "view.zoom_area", name: "Zoom to an area (drag a rectangle)", shortcut: Some("Z"), icon: "zoom-in" },
    AppCommand { id: "view.isolate", name: "Focus on the selection (again to show everything)", shortcut: None, icon: "focus" },
    AppCommand { id: "ui.toggle_left", name: "Show/hide the left panel", shortcut: Some("Cmd+B"), icon: "panel-left" },
    AppCommand { id: "ui.toggle_right", name: "Show/hide the right panel", shortcut: Some("Cmd+Alt+B"), icon: "panel-right" },
    AppCommand { id: "ui.toggle_panels", name: "Show/hide both panels", shortcut: Some("Cmd+\\"), icon: "columns-3" },
    AppCommand { id: "ui.toggle_download_bounds", name: "Show/hide shading where data isn't downloaded", shortcut: None, icon: "square-dashed" },
    AppCommand { id: "ui.toggle_osm_map_veil", name: "Dim OSM maps under the data: on/off", shortcut: None, icon: "contrast" },
    AppCommand { id: "ui.toggle_oneway_arrows", name: "Show/hide one-way arrows", shortcut: None, icon: "triangle" },
    AppCommand { id: "ui.toggle_way_direction", name: "Direction of selected ways: show/hide", shortcut: None, icon: "move-right" },
    AppCommand { id: "ui.toggle_right_angles", name: "Right angles of the selected way: show/hide", shortcut: None, icon: "square-dashed-bottom" },
    AppCommand { id: "ui.toggle_new_highlight", name: "Highlight new objects: on/off", shortcut: None, icon: "sparkles" },
    AppCommand { id: "ui.toggle_shortcut_tips", name: "Shortcut tips: on/off", shortcut: None, icon: "lightbulb" },
    AppCommand { id: "ui.toggle_lanes", name: "Roads with their lanes: show/hide", shortcut: Some("V"), icon: "road" },
    AppCommand { id: "ui.toggle_wireframe", name: "Wireframe: on/off", shortcut: None, icon: "scan" },
    AppCommand { id: "app.copy", name: "Copy objects (⌘C on the map)", shortcut: None, icon: "clipboard-copy" },
    AppCommand { id: "app.paste", name: "Paste objects at the pointer (⌘V on the map)", shortcut: None, icon: "clipboard-paste" },
    AppCommand { id: "app.paste_in_place", name: "Paste objects at their original position (⌥⌘V)", shortcut: None, icon: "clipboard-paste" },
    AppCommand { id: "app.copy_tags", name: "Copy tags", shortcut: Some("Cmd+Shift+C"), icon: "clipboard-copy" },
    AppCommand { id: "app.paste_tags", name: "Paste tags onto the selection", shortcut: Some("Cmd+Shift+V"), icon: "clipboard-paste" },
    AppCommand { id: "app.replace_tags", name: "Find and replace in tags…", shortcut: Some("Cmd+Shift+F"), icon: "replace" },
    AppCommand { id: "app.cycle_imagery", name: "Cycle imagery layers (the top one goes under the others)", shortcut: None, icon: "layers" },
    AppCommand { id: "app.add_panoramax", name: "Add layer: Panoramax photos", shortcut: None, icon: "camera" },
    AppCommand { id: "app.add_mapillary", name: "Add layer: Mapillary photos", shortcut: None, icon: "camera" },
    AppCommand { id: "app.add_photo_folder", name: "Add layer: your photos (folder)", shortcut: None, icon: "folder-open" },
    AppCommand { id: "app.add_notes", name: "Add layer: OSM notes", shortcut: None, icon: "message-square" },
    AppCommand { id: "app.new_note", name: "New OSM note (then click where it goes)", shortcut: Some("N"), icon: "message-square-plus" },
    AppCommand { id: "app.gpx_mine", name: "Your GPS traces on OpenStreetMap", shortcut: None, icon: "route" },
    AppCommand { id: "app.gpx_area", name: "GPS traces in view (reference layer)", shortcut: None, icon: "footprints" },
    AppCommand { id: "app.building_mode", name: "Draw buildings (rectangles by corner, corner and width)", shortcut: Some("B"), icon: "rectangle-horizontal" },
    AppCommand { id: "app.history", name: "History of the selected object", shortcut: Some("H"), icon: "history" },
    AppCommand { id: "app.buildings_3d", name: "3D view around the selection (or the map's middle)", shortcut: None, icon: "box" },
    AppCommand { id: "app.settings", name: "Settings (theme, language, keys, mouse, services)…", shortcut: Some("Cmd+,"), icon: "settings" },
    AppCommand { id: "app.agents", name: "AI agents: allow, connect, disconnect…", shortcut: None, icon: "bot" },
    AppCommand { id: "app.query_help", name: "Tag query reference", shortcut: None, icon: "circle-help" },
    AppCommand { id: "app.automation_guide", name: "Automation guide (on the web)", shortcut: None, icon: "book-open" },
    AppCommand { id: "app.licenses", name: "Third-party licenses", shortcut: None, icon: "scale" },
];

pub enum Pick {
    Action(ActionCall),
    App(&'static str),
    GoTo(BBox),
    Objects(String),
    Query(String),
    Refused(String),
}

struct Item {
    icon: String,
    label: String,
    detail: String,
    shortcut: Option<String>,
    disabled: Option<String>,
    pick: PickKind,
}

enum PickKind {
    Action(ActionCall),
    App(&'static str),
    SearchPlaces(String),
    GoTo(BBox),
    Objects(String),
    Query(String),
    Prefix(&'static str),
}

type PlaceResult = Result<Vec<Place>, String>;

#[derive(Default)]
pub struct Palette {
    pub open: bool,
    query: String,
    cursor: usize,
    just_opened: bool,
    places: Option<(String, PlaceResult)>,
    searching: Option<(String, crate::loader::Pending<PlaceResult>)>,
    keys: Option<((u64, u64), std::collections::HashSet<String>)>,
    count: Option<((u64, u64, String), Option<usize>)>,
    to_end: bool,
}

fn around(p: LatLon) -> BBox {
    let d = 15_000;
    BBox {
        min: LatLon { lat: p.lat - d, lon: p.lon - d },
        max: LatLon { lat: p.lat + d, lon: p.lon + d },
    }
}

impl Palette {
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.query.clear();
        self.cursor = 0;
        self.just_opened = self.open;
    }

    pub fn open_with(&mut self, q: &str) {
        self.open = true;
        self.query = q.to_string();
        self.cursor = 0;
        self.just_opened = true;
        self.to_end = true;
    }

    pub fn searching(&self) -> bool {
        self.open && self.searching.is_some()
    }

    fn query_items(&self, q: &str, editor: &Editor) -> Vec<Item> {
        let item = |icon: &str, label: String, detail: String, disabled: Option<String>, pick: PickKind| Item { icon: icon.into(), label, detail, shortcut: None, disabled, pick };
        let syntax = tr("key · key=value · key~text · -key · name:* · type:way · n123 · modified · new · a | b").to_string();
        let reference = || item("circle-help", tr("Tag query reference").into(), String::new(), None, PickKind::App("app.query_help"));
        if q.is_empty() {
            return vec![item("circle-help", syntax, String::new(), None, PickKind::App("app.query_help"))];
        }
        let bad = Query::parse(q).err();
        let count = self.count.as_ref().filter(|((.., t), _)| t == q).and_then(|(_, n)| *n);
        let mut items = vec![item(
            "search",
            trf("Select: {q}", &[("q", &q)]),
            count.map(|n| trn("{n} object", "{n} objects", n)).or(bad.clone()).unwrap_or_default(),
            bad.clone().or_else(|| editor.layer().is_none().then(|| tr("No data").to_string())),
            PickKind::Action(ActionCall::new("selection.query", json!({ "query": q }))),
        )];
        for (icon, label, params) in [
            ("eye-off", trf("Hide: {query}", &[("query", &q)]), json!({ "query": q })),
            ("eye-dashed", trf("Dim: {query}", &[("query", &q)]), json!({ "query": q, "mode": "dim" })),
            ("focus", trf("Hide everything except: {query}", &[("query", &q)]), json!({ "query": q, "invert": true })),
        ] {
            items.push(item(icon, label, tr("View").into(), bad.clone(), PickKind::Action(ActionCall::new("filter.add", params))));
        }
        let overpass = mapache_io::overpass::ql_text(q).err().map(|e| crate::i18n::tr_msg(&e));
        items.push(item("cloud-download", tr("Download with a query (Overpass)…").into(), String::new(), overpass, PickKind::Query(q.to_string())));
        items.sort_by_key(|i| i.disabled.is_some());
        items.push(reference());
        items
    }

    fn items(&self, editor: &Editor) -> Vec<Item> {
        let q = self.query.trim();
        if let Some(t) = q.strip_prefix('?') {
            return self.query_items(t.trim(), editor);
        }
        let fq = fold(q);
        let mut items = Vec::new();
        let coords = geocode::parse_coordinates(q);
        if let Some(p) = coords {
            items.push(Item {
                icon: "locate".into(),
                label: trf("Go to {lat}, {lon}", &[("lat", &format!("{:.6}", p.lat())), ("lon", &format!("{:.6}", p.lon()))]),
                detail: tr("coordinates").into(),
                shortcut: None,
                disabled: None,
                pick: PickKind::GoTo(around(p)),
            });
        }
        if let Some((_, result)) = self.places.as_ref().filter(|(pq, _)| !q.is_empty() && pq == q) {
            match result {
                Ok(list) if list.is_empty() => items.push(Item {
                    icon: "map-pin-off".into(),
                    label: trf("No places found for “{q}”", &[("q", &q)]),
                    detail: String::new(),
                    shortcut: None,
                    disabled: Some(tr("Try other words or add the city").into()),
                    pick: PickKind::App("none"),
                }),
                Ok(list) => {
                    for p in list {
                        items.push(Item {
                            icon: "map-pin".into(),
                            label: p.name.clone(),
                            detail: p.kind.clone(),
                            shortcut: None,
                            disabled: None,
                            pick: PickKind::GoTo(p.bbox.unwrap_or_else(|| around(p.at))),
                        });
                    }
                }
                Err(e) => items.push(Item {
                    icon: "triangle-alert".into(),
                    label: e.clone(),
                    detail: String::new(),
                    shortcut: None,
                    disabled: Some(e.clone()),
                    pick: PickKind::App("none"),
                }),
            }
        }
        if q.is_empty() {
        } else if let (ids, bad) = OsmId::parse_list(q)
            && !ids.is_empty()
            && bad.is_empty()
        {
            let loaded = (ids.len() == 1).then(|| ids[0].to_string()).filter(|id| editor.resolve(id).is_ok());
            match loaded {
                Some(id) => items.push(Item {
                    icon: "locate".into(),
                    label: trf("Go to {id}", &[("id", &id)]),
                    detail: tr("select and center").into(),
                    shortcut: None,
                    disabled: None,
                    pick: PickKind::Action(ActionCall::new("selection.set", json!({ "ids": [id] }))),
                }),
                None => {
                    let list = ids.iter().take(3).map(ToString::to_string).collect::<Vec<_>>().join(", ");
                    let list = if ids.len() > 3 { format!("{list}, …") } else { list };
                    items.push(Item {
                        icon: "cloud-download".into(),
                        label: trf("Download {id}…", &[("id", &list)]),
                        detail: trf("from {server}", &[("server", &tr(&editor.data_server().name))]),
                        shortcut: None,
                        disabled: None,
                        pick: PickKind::Objects(q.to_string()),
                    });
                }
            }
        }
        let keys = self.keys.as_ref().map(|(_, ks)| ks);
        let word = !q.is_empty() && !q.contains(char::is_whitespace) && !Query::looks_like_query(q);
        let bare_key = word && keys.is_some_and(|ks| ks.contains(q));
        let key_start = word && q.len() > 1 && q.ends_with(':') && keys.is_some_and(|ks| ks.iter().any(|k| k.starts_with(q)));
        let tq = if key_start { format!("{q}*") } else { q.to_string() };
        let tag_query = (Query::looks_like_query(q) || bare_key || key_start).then(|| Item {
            icon: "search".into(),
            label: trf("Select: {q}", &[("q", &tq)]),
            detail: tr("tag query").into(),
            shortcut: None,
            disabled: Query::parse(&tq).err().or_else(|| editor.layer().is_none().then(|| tr("No data").to_string())),
            pick: PickKind::Action(ActionCall::new("selection.query", json!({ "query": tq }))),
        });
        let mut tag_query = tag_query;
        if Query::looks_like_query(q) || key_start {
            items.extend(tag_query.take());
        }
        let wiki_q = q.strip_prefix("wiki ").unwrap_or(q).trim();
        let simple_tag = !wiki_q.is_empty() && !wiki_q.contains(' ') && wiki_q.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) && wiki_q.chars().filter(|&c| c == '=').count() <= 1;
        if simple_tag && (q.starts_with("wiki ") || wiki_q.contains('=') || bare_key) {
            let (k, v) = wiki_q.split_once('=').map_or((wiki_q, None), |(k, v)| (k, Some(v)));
            items.push(Item {
                icon: "book-open".into(),
                label: trf("Wiki: {tag}", &[("tag", &wiki_q)]),
                detail: tr("what the OSM wiki says").into(),
                shortcut: None,
                disabled: None,
                pick: PickKind::Action(ActionCall::new("tag.wiki", json!({ "key": k, "value": v }))),
            });
        }
        items.extend(tag_query);
        let matches = |name: &str, id: &str| fq.is_empty() || fold(tr(name)).contains(&fq) || fold(name).contains(&fq) || id.contains(&fq);
        let named = |name: &str| !fq.is_empty() && (fold(tr(name)).starts_with(&fq) || fold(name).starts_with(&fq));
        let before = items.len();
        let mut weak: Vec<bool> = Vec::new();
        for c in APP_COMMANDS {
            if (c.id == "app.buildings_3d" && !editor.has_3d()) || (c.id == "ui.toggle_lanes" && !editor.modules().any(|(m, on)| on && m.id == "lanes")) {
                continue;
            }
            if matches(c.name, c.id) {
                weak.push(!named(c.name));
                items.push(Item {
                    icon: c.icon.into(),
                    label: crate::i18n::tr_msg(c.name),
                    detail: if c.id.starts_with("view.") { tr("View").into() } else { tr("App").into() },
                    shortcut: crate::keymap::display(c.id),
                    disabled: None,
                    pick: PickKind::App(c.id),
                });
            }
        }
        if matches("Search by tags", "palette.tags") {
            weak.push(!named("Search by tags"));
            items.push(Item {
                icon: "search".into(),
                label: tr("Search by tags").into(),
                detail: tr("App").into(),
                shortcut: Some("?".into()),
                disabled: None,
                pick: PickKind::Prefix("?"),
            });
        }
        for a in editor.actions() {
            let needs_params = a.params.iter().any(|p| p.required);
            if needs_params || a.scripts_only || !matches(&a.name, &a.id) {
                continue;
            }
            weak.push(!named(&a.name));
            items.push(Item {
                icon: a.icon.clone().unwrap_or_default(),
                label: tr(&a.name).into(),
                detail: tr(&a.category).into(),
                shortcut: crate::keymap::display(&a.id),
                disabled: editor.check(&a.id).err().map(|e| tr(&e).to_string()),
                pick: PickKind::Action(ActionCall::new(a.id.clone(), Value::Null)),
            });
        }
        if !q.is_empty() {
            let has_sel = !editor.selection().is_empty();
            let here = editor.layer().zip(editor.selection().first()).and_then(|(l, &p)| mapache_presets::Here::of_prim(&l.ds, p));
            let sets = editor.layer().map(|l| mapache_presets::selection_geometries(&l.ds, l.selection())).unwrap_or_default();
            for r in editor.presets.search(q, None, here.as_ref()).into_iter().filter(|&r| mapache_presets::fits_all(&editor.presets.get(r).geometry, &sets)).take(8) {
                let p = editor.presets.get(r);
                weak.push(!named(&p.name));
                items.push(Item {
                    icon: "shapes".into(),
                    label: trf("Apply preset: {name}", &[("name", &p.name)]),
                    detail: editor.presets.pack_of(r).short_name().to_string(),
                    shortcut: None,
                    disabled: (!has_sel).then(|| tr("Select something first").to_string()),
                    pick: PickKind::Action(ActionCall::new("preset.apply", json!({ "preset": p.id }))),
                });
            }
        }
        let block: Vec<Item> = items.drain(before..).collect();
        let mut block: Vec<(bool, Item)> = weak.into_iter().zip(block).collect();
        block.sort_by_key(|(weak, _)| *weak);
        items.extend(block.into_iter().map(|(_, i)| i));
        let searching = self.searching.as_ref().is_some_and(|(s, _)| s == q);
        if searching {
            items.push(Item {
                icon: "loader".into(),
                label: trf("Searching places for “{q}”…", &[("q", &q)]),
                detail: "OpenStreetMap Nominatim".into(),
                shortcut: None,
                disabled: Some("Searching".into()),
                pick: PickKind::App("none"),
            });
        } else if q.chars().count() >= 3 && coords.is_none() && self.places.as_ref().is_none_or(|(pq, _)| pq != q) {
            items.push(Item {
                icon: "map-pin".into(),
                label: trf("Search places for “{q}”", &[("q", &q)]),
                detail: "OpenStreetMap Nominatim".into(),
                shortcut: Some("Enter".into()),
                disabled: None,
                pick: PickKind::SearchPlaces(q.to_string()),
            });
        }
        if q.is_empty() {
            items.sort_by_key(|i| i.disabled.is_some());
        } else {
            items.sort_by_key(|i| i.disabled.is_some() && matches!(&i.pick, PickKind::Action(c) if c.action == "preset.apply"));
        }
        items
    }

    pub fn ui(&mut self, ctx: &egui::Context, editor: &Editor) -> (Option<Pick>, Option<String>) {
        if !self.open {
            return (None, None);
        }
        if let Some((q, rx)) = &self.searching
            && let Some(r) = rx.take()
        {
            self.places = Some((q.clone(), r));
            self.searching = None;
            self.cursor = 0;
        }
        match editor.layer() {
            Some(l) => {
                let at = (l.uid, l.ds.generation());
                if self.keys.as_ref().is_none_or(|(k, _)| *k != at) {
                    self.keys = Some((at, l.ds.key_counts().into_iter().map(|(k, _)| k).collect()));
                }
            }
            None => self.keys = None,
        }
        match (editor.layer(), self.query.trim().strip_prefix('?')) {
            (Some(l), Some(t)) => {
                let at = (l.uid, l.ds.generation(), t.trim().to_string());
                if self.count.as_ref().is_none_or(|(k, _)| *k != at) {
                    let n = Query::parse(t.trim()).ok().map(|q| q.count(&l.ds));
                    self.count = Some((at, n));
                }
            }
            _ => self.count = None,
        }
        let items = self.items(editor);
        self.cursor = self.cursor.min(items.len().saturating_sub(1));
        let (up, down, enter, esc) = ctx.input(|i| {
            (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown), i.key_pressed(Key::Enter), i.key_pressed(Key::Escape))
        });
        if up {
            self.cursor = self.cursor.saturating_sub(1);
        }
        if down {
            self.cursor = (self.cursor + 1).min(items.len().saturating_sub(1));
        }
        let mut follow = up || down;
        let mut picked: Option<usize> = None;
        let mut hovered_tool = None;
        let modal = crate::theme::modal(ctx, "palette", |ui| {
            ui.set_width(crate::ui::width::MODAL_LG);
            let r = ui.add(
                crate::ui::TextEdit::singleline(&mut self.query)
                    .hint_text(tr("Action, preset, place, coordinates, tag query (highway=residential) or id (w123)…"))
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Heading),
            );
            if self.just_opened {
                r.request_focus();
                self.just_opened = false;
            }
            if self.to_end {
                let mut st = egui::TextEdit::load_state(ui.ctx(), r.id).unwrap_or_default();
                st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(self.query.chars().count()))));
                st.store(ui.ctx(), r.id);
                self.to_end = false;
            }
            if r.changed() {
                self.cursor = 0;
                follow = true;
            }
            ui.add_space(crate::theme::space::M);
            crate::ui::Scroll::vertical().max_height(420.0).auto_shrink([false, false]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = crate::theme::space::XS;
                for (i, it) in items.iter().enumerate() {
                    let active = i == self.cursor;
                    let (rect, resp) = crate::theme::row(ui, crate::theme::ROW + crate::theme::space::S, active);
                    let v = ui.visuals();
                    let (strong, weak) = if active {
                        (v.selection.stroke.color, v.selection.stroke.color.gamma_multiply(0.75))
                    } else if it.disabled.is_some() {
                        (Color32::GRAY, v.weak_text_color())
                    } else {
                        (v.text_color(), v.weak_text_color())
                    };
                    let pad = crate::theme::space::M;
                    let mut right = rect.right() - pad;
                    if let Some(s) = &it.shortcut {
                        let g = ui.painter().layout_no_wrap(crate::icons::shortcut(s), egui::FontId::proportional(crate::theme::size::BODY), weak);
                        right -= g.size().x;
                        ui.painter().galley(egui::pos2(right, rect.center().y - g.size().y / 2.0), g, weak);
                        right -= pad;
                    }
                    let fit = |text: String, size: f32, color: Color32, width: f32| {
                        let mut job = egui::text::LayoutJob::simple_singleline(text, egui::FontId::proportional(size), color);
                        job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(0.0));
                        ui.fonts_mut(|f| f.layout_job(job))
                    };
                    let mut x = rect.left() + pad;
                    let g = fit(crate::icons::with(&it.icon, &it.label), crate::theme::size::BODY, strong, right - x);
                    let w = g.size().x;
                    ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, strong);
                    x += w + pad;
                    let detail = match (&it.disabled, &it.pick) {
                        (Some(why), PickKind::Action(_) | PickKind::Query(_)) => why,
                        _ => &it.detail,
                    };
                    if !detail.is_empty() && right - x > 40.0 {
                        let g = fit(detail.clone(), crate::theme::size::SMALL, weak, right - x);
                        ui.painter().galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, weak);
                    }
                    let resp = match &it.disabled {
                        Some(why) => resp.on_hover_text(why),
                        None => resp,
                    };
                    if active && follow {
                        resp.scroll_to_me(None);
                    }
                    if (resp.hovered() || active)
                        && let PickKind::Action(c) = &it.pick
                        && c.action.starts_with("tool.") && it.disabled.is_none()
                    {
                        hovered_tool = Some(c.action[5..].to_string());
                    }
                    if resp.clicked() {
                        picked = Some(i);
                    }
                }
            });
        });
        if enter && !items.is_empty() {
            picked = Some(self.cursor);
        }
        if esc || modal.should_close() {
            self.open = false;
        }
        let pick = picked.and_then(|i| items.into_iter().nth(i)).and_then(|it| {
            if let Some(why) = it.disabled {
                return matches!(it.pick, PickKind::Action(_) | PickKind::Query(_)).then(|| {
                    self.open = false;
                    Pick::Refused(why)
                });
            }
            match it.pick {
                PickKind::SearchPlaces(q) => {
                    let query = q.clone();
                    self.searching = Some((q, crate::loader::Pending::spawn(ctx, move || geocode::search(&query))));
                    None
                }
                PickKind::GoTo(b) => {
                    self.open = false;
                    Some(Pick::GoTo(b))
                }
                PickKind::Action(c) => {
                    self.open = false;
                    Some(Pick::Action(c))
                }
                PickKind::App(id) => {
                    self.open = false;
                    Some(Pick::App(id))
                }
                PickKind::Objects(t) => {
                    self.open = false;
                    Some(Pick::Objects(t))
                }
                PickKind::Query(t) => {
                    self.open = false;
                    Some(Pick::Query(t))
                }
                PickKind::Prefix(p) => {
                    self.query = p.to_string();
                    self.cursor = 0;
                    self.just_opened = true;
                    self.to_end = true;
                    None
                }
            }
        });
        (pick, hovered_tool)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overpass_left_out_for_what_exists_only_here() {
        let overpass = |q: &str| {
            let items = Palette::default().query_items(q, &Editor::new());
            items.into_iter().find(|i| matches!(i.pick, PickKind::Query(_))).unwrap().disabled
        };
        assert!(overpass("building").is_none());
        assert!(overpass("modified").is_some());
        assert!(overpass("new building").is_some());
        assert!(overpass("a |").is_some());
        assert!(overpass("n123").is_none(), "an object by its id (issue #67)");
        assert!(overpass("n-1").is_some(), "one not uploaded yet");
    }
}
