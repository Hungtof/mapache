use eframe::egui::{self, Color32, Event, Key, RichText, Sense, Vec2};
use mapache_editor::{ActionCall, Editor};
use serde_json::json;

use crate::icons;
use crate::keymap::{self, Keymap};
use crate::i18n::{tr, trf, trn};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
    General,
    Map,
    Keyboard,
    Tagging,
    Modules,
    Module(&'static str),
    Validation,
    Packs,
    Services,
    Automation,
}

#[derive(Default)]
pub struct SettingsWindow {
    pub open: bool,
    section: Option<Section>,
    search: String,
    find: String,
    capturing: Option<String>,
    note: Option<String>,
    mapillary: Option<String>,
    panoramax: Option<String>,
    panoramax_token: Option<String>,
    overpass_other: bool,
    overpass_bad: bool,
    overpass_probes: Vec<(String, crate::loader::Pending<mapache_io::overpass::Probe>, Option<mapache_io::overpass::Probe>)>,
    confirm_real: Option<(usize, String)>,
    add_server: String,
    add_user: String,
    pub add_error: Option<String>,
    pub sign_in_mismatch: Option<(String, String, String)>,
    rule_form: Option<RuleForm>,
    pub rule_test: Option<Result<(usize, Vec<String>), String>>,
    open_pack: Option<String>,
    pack_rows: Option<Vec<RuleRow>>,
    rule_filter: String,
    custom: Option<String>,
    icon_form: Option<(String, String, String)>,
    imagery_keys: Option<std::collections::BTreeMap<String, String>>,
    pack_confirm: Option<String>,
    pack_url: String,
    pack_licence: Option<(String, String, String)>,
    focus_module: Option<String>,
}

const MODULE_PAGES: [&str; 2] = ["lanes", "sidewalks"];

fn search_index(st: &State) -> Vec<(Section, String)> {
    let mut out: Vec<(Section, String)> = [
        (Section::General, "Appearance"),
        (Section::General, "Theme"),
        (Section::General, "Link color"),
        (Section::General, "Language"),
        (Section::General, "Interface language"),
        (Section::General, "Help us translate Mapache"),
        (Section::General, "Help and updates"),
        (Section::General, "Hints over the map"),
        (Section::General, "New versions in the start window"),
        (Section::General, "At start"),
        (Section::General, "An empty layer to draw on"),
        (Section::General, "The start window"),
        (Section::Keyboard, "Mouse and trackpad"),
        (Section::Keyboard, "Drag on empty map"),
        (Section::Keyboard, "Two fingers on a trackpad"),
        (Section::Keyboard, "Reverse scrolling on the map"),
        (Section::Keyboard, "Ask before long drags"),
        (Section::Keyboard, "Shortcuts"),
        (Section::Services, "Accounts"),
        (Section::Services, "If it's busy, try the other public instances"),
        (Section::Services, "Imagery keys"),
        (Section::Services, "Street photos"),
        (Section::Map, "Map style"),
        (Section::Map, "Style layers"),
        (Section::Map, "Get JOSM styles…"),
        (Section::Map, "Background at start"),
        (Section::Map, "Point icons"),
        (Section::Tagging, "Presets"),
        (Section::Tagging, "Tagging help"),
        (Section::Tagging, "Download the wiki for offline use"),
        (Section::Validation, "Checks"),
        (Section::Validation, "Packs' rules"),
        (Section::Validation, "My rules"),
        (Section::Packs, "Packs"),
        (Section::Packs, "Other packs"),
        (Section::Packs, "Catalog"),
        (Section::Automation, "Remote control"),
        (Section::Automation, "AI agents"),
    ]
    .into_iter()
    .map(|(s, name)| (s, tr(name).to_string()))
    .collect();
    out.push((Section::Services, "Overpass".to_string()));
    for (info, on) in modules_sorted(st) {
        let page = if on && MODULE_PAGES.contains(&info.id) { Section::Module(info.id) } else { Section::Modules };
        out.push((page, tr(info.name).to_string()));
    }
    out
}

fn modules_sorted(st: &State) -> Vec<(mapache_editor::module::ModuleInfo, bool)> {
    let mut all: Vec<_> = st.editor.modules().collect();
    all.sort_by_cached_key(|(m, _)| (m.early, mapache_core::text::fold(tr(m.name))));
    all
}

#[allow(clippy::enum_variant_names)]
pub enum Out {
    Agents(crate::agents_ui::Out),
    Call(ActionCall),
    App(&'static str),
    KeymapChanged,
    SetKeymapPreset(&'static str),
    SetDragPans(bool),
    SetPadPans(bool),
    SetScrollReversed(bool),
    SetFarDrag(bool, f64),
    SetTheme(&'static str),
    SetAccent(Option<Color32>),
    SetLink(Option<Color32>),
    SetServer(String),
    SetRemote(bool),
    SetLanguage(&'static str),
    SetTagHints(bool),
    SetModeHelp(bool),
    SetCheckUpdates(bool),
    SetOverpass(String),
    SetOverpassFallback(bool),
    SetModule(String, bool),
    SetRoadWidths(std::collections::BTreeMap<String, f64>),
    SetDrivingSide(String),
    SetCentreColour(String),
    SetLanes(LanesOptions),
    Validator(ActionCall),
    SetMyRules(Vec<mapache_packs::pack::Rule>),
    TestRule(Box<mapache_packs::pack::Rule>),
    SetStyleLayers(Vec<mapache_editor::config::StyleLayer>),
    SetStyleOptions(String, std::collections::BTreeMap<String, bool>),
    SetIconRules(Vec<mapache_editor::config::IconRule>),
    SignIn(String, String),
    SignOut(String, String),
    AddAccount(String, String),
    RemoveAccount(String, String),
    MakeDefault(String, String),
    SetMapillaryToken(String),
    SetPanoramaxServer(String),
    SetPanoramaxToken(String),
    SetStartImagery(Option<String>),
    SetStartLayer(bool),
    SetStartWindow(bool),
    SetImageryKey(String, String),
    ExportOntology(String),
    InstallPack(serde_json::Value),
    OpenFolder(std::path::PathBuf),
}

pub struct ServerChoice {
    pub key: String,
    pub name: String,
    pub icon: &'static str,
    pub live: bool,
    pub real: bool,
    pub world: String,
    pub warning: Option<String>,
    pub web: String,
    pub can_sign_in: bool,
}

pub struct AccountRow {
    pub server: String,
    pub user: String,
    pub signed_in: bool,
    pub default: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LanesOptions {
    pub zoom: String,
    pub repeat_arrows: bool,
    pub arrow_every: u16,
    pub sign_lines: bool,
    pub bus: Option<[u8; 3]>,
    pub bike: Option<[u8; 3]>,
}

pub struct State<'a> {
    pub editor: &'a Editor,
    pub icon_rules: &'a [mapache_editor::config::IconRule],
    pub style_layers: &'a [mapache_editor::config::StyleLayer],
    pub style_stats: &'a rustc_hash::FxHashMap<String, (usize, usize)>,
    pub style_options: &'a rustc_hash::FxHashMap<String, Vec<mapache_render::mapcss::StyleSetting>>,
    pub main_style_options: &'a std::collections::BTreeMap<String, std::collections::BTreeMap<String, bool>>,
    pub ui_theme: &'a str,
    pub accent: Option<Color32>,
    pub link: Option<Color32>,
    pub servers: Vec<ServerChoice>,
    pub accounts: Vec<AccountRow>,
    pub mapillary_token: &'a str,
    pub panoramax_server: &'a str,
    pub panoramax_token: &'a str,
    pub keymap_preset: &'a str,
    pub drag_pans: bool,
    pub pad_pans: bool,
    pub scroll_reversed: bool,
    pub far_drag: (bool, f64),
    pub overpass: &'a str,
    pub overpass_fallback: bool,
    pub start_imagery: Option<String>,
    pub imagery_offered: Vec<std::sync::Arc<crate::imagery::Source>>,
    pub start_layer: bool,
    pub start_window: bool,
    pub imagery_keys: &'a std::collections::BTreeMap<String, String>,
    pub server_key: String,
    pub server_world: String,
    pub server_earth: bool,
    pub remote_on: bool,
    pub remote_error: Option<&'a str>,
    pub tag_hints: bool,
    pub mode_help: bool,
    pub check_updates: bool,
    pub road_widths: &'a std::collections::BTreeMap<String, f64>,
    pub driving_side: &'a str,
    pub centre_colour: &'a str,
    pub lanes: LanesOptions,
    pub agents: crate::agents_ui::State,
}

fn recorded_key(events: &[Event]) -> Option<(Key, egui::Modifiers)> {
    events.iter().find_map(|e| match e {
        Event::Key { key, pressed: true, modifiers, .. } if !keymap::is_modifier(*key) => Some((*key, *modifiers)),
        _ => None,
    })
}

impl SettingsWindow {
    pub fn show(&mut self) {
        self.open = true;
        self.capturing = None;
    }

    pub fn ask_licence(&mut self, url: String, id: String, licence: String) {
        self.pack_licence = Some((url, id, licence));
        self.show_section("packs");
    }

    pub fn show_section(&mut self, name: &str) {
        self.show();
        let (name, module) = name.split_once(':').map_or((name, None), |(s, m)| (s, Some(m)));
        if let Some(page) = MODULE_PAGES.iter().find(|p| Some(**p) == module.or(Some(name))) {
            self.focus_module = None;
            self.section = Some(Section::Module(page));
            return;
        }
        self.focus_module = module.map(str::to_string);
        self.section = Some(match name {
            "map" => Section::Map,
            "keyboard" | "keymap" => Section::Keyboard,
            "tagging" | "presets" => Section::Tagging,
            "modules" => Section::Modules,
            "validation" => Section::Validation,
            "packs" | "ontology" => Section::Packs,
            "services" | "account" => Section::Services,
            "automation" => Section::Automation,
            _ => Section::General,
        });
    }

    pub fn capturing(&self) -> bool {
        self.open && self.capturing.is_some()
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn captured_from_menu(&mut self, keys: &mut Keymap, menu_id: &str) -> bool {
        let Some(id) = self.capturing.clone() else { return false };
        if let Some(acc) = keys.menu_accelerator(menu_id) {
            self.assign(keys, &id, Some(acc));
        }
        true
    }

    fn assign(&mut self, keys: &mut Keymap, id: &str, shortcut: Option<String>) {
        self.note = keys.set(id, shortcut.clone()).map(|other| {
            trf("{key} was used by \"{other}\", which now has no shortcut", &[("key", &icons::shortcut(shortcut.as_deref().unwrap_or(""))), ("other", &tr(&other))])
        });
        self.capturing = None;
    }

    pub fn ui(&mut self, ctx: &egui::Context, keys: &mut Keymap, st: &State) -> Vec<Out> {
        let mut out = Vec::new();
        if !self.open {
            return out;
        }
        if let Some(id) = self.capturing.clone() {
            let pressed = ctx.input_mut(|i| {
                let found = recorded_key(&i.events);
                if found.is_some() {
                    i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_)));
                }
                found
            });
            if let Some((key, mods)) = pressed {
                if key == Key::Escape && mods.is_none() {
                    self.capturing = None;
                } else {
                    self.assign(keys, &id, Some(keymap::format(mods, key)));
                    out.push(Out::KeymapChanged);
                }
            }
        }
        let mut open = self.open;
        crate::theme::window(ctx, "settings", tr("Settings"), egui::Id::unique("settings_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([840.0, 540.0])
            .min_size([600.0, 360.0])
            .show(ctx, |ui| {
                let top = ui.cursor().min.y;
                let bg = egui::Painter::new(ui.ctx().clone(), ui.layer_id(), ui.ctx().content_rect()).add(egui::Shape::Noop);
                let content = ui.max_rect();
                ui.horizontal_top(|ui| {
                    let column = ui.vertical(|ui| {
                        ui.set_width(185.0);
                        ui.spacing_mut().item_spacing.y = crate::theme::space::XS;
                        crate::ui::search_field(ui, &mut self.find, tr("Search settings"), f32::INFINITY);
                        ui.add_space(crate::theme::space::S);
                        let sections = [
                            (Section::General, "panels-top-left", tr("General")),
                            (Section::Keyboard, "keyboard", tr("Keyboard and mouse")),
                            (Section::Services, "server", tr("Services")),
                            (Section::Map, "map", tr("Map")),
                            (Section::Tagging, "tag", tr("Tagging")),
                            (Section::Validation, "list-checks", tr("Validation")),
                            (Section::Packs, "package", tr("Packs")),
                            (Section::Automation, "bot", tr("Automation")),
                            (Section::Modules, "puzzle", tr("Modules")),
                        ];
                        let now = self.section.unwrap_or(Section::General);
                        let q = crate::i18n::Search::new(&self.find);
                        if !q.is_empty() {
                            let found: Vec<(Section, String)> = search_index(st).into_iter().filter(|(_, name)| q.finds(name)).collect();
                            if found.is_empty() {
                                ui.label(crate::theme::hint(tr("No setting is named so")));
                            }
                            crate::ui::Scroll::vertical().id_salt("settings_found").show(ui, |ui| {
                                for (s, name) in found {
                                    let (_, icon, section) = sections.iter().find(|(x, ..)| *x == s || (matches!(s, Section::Module(_)) && *x == Section::Modules)).copied().unwrap_or(sections[0]);
                                    if crate::theme::list_row_note(ui, false, &icons::with(icon, &name), section, false).clicked() {
                                        self.section = Some(s);
                                        self.capturing = None;
                                    }
                                }
                            });
                            return;
                        }
                        for (s, icon, label) in sections {
                            if s == Section::Modules {
                                ui.separator();
                            }
                            let on = now == s;
                            if crate::theme::list_row(ui, on, &icons::with(icon, label), !on).clicked() {
                                self.section = Some(s);
                                self.capturing = None;
                            }
                        }
                        ui.spacing_mut().indent = crate::theme::space::L;
                        ui.indent("module_pages", |ui| {
                            for (info, _) in modules_sorted(st).into_iter().filter(|(m, on)| *on && MODULE_PAGES.contains(&m.id)) {
                                let page = Section::Module(info.id);
                                let on = self.section == Some(page);
                                if crate::theme::list_row(ui, on, tr(info.name), !on).clicked() {
                                    self.section = Some(page);
                                    self.capturing = None;
                                }
                            }
                        });
                    });
                    let m = crate::theme::MARGIN;
                    let right = column.response.rect.right() + crate::theme::space::L;
                    let rect = egui::Rect::from_min_max(egui::pos2(content.left() - m, top - crate::theme::space::M), egui::pos2(right, content.bottom() + m));
                    let corner = egui::CornerRadius { sw: crate::theme::radius::L as u8, ..Default::default() };
                    let fill = ui.visuals().panel_fill;
                    let line = ui.visuals().widgets.noninteractive.bg_stroke;
                    let p = egui::Painter::new(ui.ctx().clone(), ui.layer_id(), ui.ctx().content_rect());
                    p.set(bg, egui::Shape::Vec(vec![egui::Shape::rect_filled(rect, corner, fill), egui::Shape::line_segment([rect.right_top(), rect.right_bottom()], line)]));
                    let gap = 2.0 * crate::theme::space::L;
                    ui.add_space(gap);
                    let page = || crate::ui::Scroll::vertical().auto_shrink([false, false]);
                    ui.vertical(|ui| match self.section.unwrap_or(Section::General) {
                        Section::General => {
                            page().show(ui, |ui| general(ui, st, &mut out));
                        }
                        Section::Map => {
                            page().show(ui, |ui| {
                                map(ui, st, &mut out);
                                crate::theme::group_gap(ui);
                                self.icon_rules(ui, st, &mut out);
                            });
                        }
                        Section::Keyboard => {
                            mouse(ui, st, &mut out);
                            crate::theme::group_gap(ui);
                            crate::theme::group_title(ui, tr("Shortcuts"), None);
                            self.keymap(ui, keys, st, &mut out);
                        }
                        Section::Modules => {
                            page().show(ui, |ui| modules(ui, st, &mut out, &mut self.focus_module, &mut self.section));
                        }
                        Section::Module(id) => {
                            page().show(ui, |ui| module_page(ui, id, st, &mut out));
                        }
                        Section::Tagging => {
                            page().show(ui, |ui| {
                                self.presets(ui, st);
                                crate::theme::group_gap(ui);
                                tagging_help(ui, st, &mut out);
                            });
                        }
                        Section::Validation => {
                            page().show(ui, |ui| self.validation(ui, st, &mut out));
                        }
                        Section::Packs => {
                            page().show(ui, |ui| packs(ui, st, &mut out, &mut self.pack_confirm, &mut self.pack_url, &mut self.pack_licence));
                        }
                        Section::Services => {
                            page().show(ui, |ui| {
                                self.account(ui, st, &mut out);
                                if st.server_earth {
                                    crate::theme::group_gap(ui);
                                    self.imagery_keys(ui, st, &mut out);
                                    crate::theme::group_gap(ui);
                                    self.street_photos(ui, st, &mut out);
                                }
                            });
                        }
                        Section::Automation => {
                            page().show(ui, |ui| {
                                remote_control(ui, st, &mut out);
                                crate::theme::group_gap(ui);
                                crate::theme::group_title(ui, tr("AI agents"), None);
                                let mut agents = Vec::new();
                                crate::agents_ui::section(ui, &st.agents, &mut agents);
                                out.extend(agents.into_iter().map(Out::Agents));
                            });
                        }
                    });
                });
            });
        if !open {
            self.open = false;
            self.capturing = None;
        }
        out
    }

    fn street_photos(&mut self, ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
        let mapillary = if crate::photos::BUILT_MAPILLARY_TOKEN.is_empty() {
            tr("For Mapillary, paste a client token (mapillary.com → Developers → register an app).")
        } else {
            tr("Mapillary works with Mapache's own token. A client token of yours (mapillary.com → Developers → register an app), if given, is used instead.")
        };
        let help = format!("{} {mapillary}", tr("Panoramax photos come from its catalog of every Panoramax server. If your network blocks it, give another server, such as explore.panoramax.fr, or the address of a STAC API (ending in /api, /stac…). A server that asks for a token gets the one below, and only that server."));
        crate::theme::group_title(ui, tr("Street photos"), Some(&help));
        crate::ui::FormGrid::new("street_photos").columns(3).show(ui, |ui| {
            ui.label(tr("Panoramax server"));
            let server = self.panoramax.get_or_insert_with(|| st.panoramax_server.to_string());
            ui.add_sized([320.0, crate::theme::ROW], crate::ui::TextEdit::singleline(server).hint_text(crate::photos::PANORAMAX).font(egui::TextStyle::Monospace));
            if ui.add_enabled(server.trim() != st.panoramax_server, egui::Button::new(tr("Save"))).clicked() {
                out.push(Out::SetPanoramaxServer(server.trim().to_string()));
            }
            ui.end_row();
            ui.label(tr("Panoramax token"));
            let token = self.panoramax_token.get_or_insert_with(|| st.panoramax_token.to_string());
            ui.add_sized([320.0, crate::theme::ROW], crate::ui::TextEdit::singleline(token).password(true).hint_text(tr("Only for a server that asks for one")).font(egui::TextStyle::Monospace));
            if ui.add_enabled(token.trim() != st.panoramax_token, egui::Button::new(tr("Save"))).clicked() {
                out.push(Out::SetPanoramaxToken(token.trim().to_string()));
            }
            ui.end_row();
            ui.label(tr("Mapillary token"));
            let token = self.mapillary.get_or_insert_with(|| st.mapillary_token.to_string());
            ui.add_sized([320.0, crate::theme::ROW], crate::ui::TextEdit::singleline(token).password(true).hint_text(tr("Mapillary client token (MLY|…)")).font(egui::TextStyle::Monospace));
            if ui.add_enabled(token.trim() != st.mapillary_token, egui::Button::new(tr("Save"))).clicked() {
                out.push(Out::SetMapillaryToken(token.trim().to_string()));
            }
            ui.end_row();
        });
    }

    fn imagery_keys(&mut self, ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
        crate::theme::group_title(ui, tr("Imagery keys"), Some(tr("Some imagery needs a key of yours. With one, it shows in Layers → Add → Imagery for this area. Keys stay in your settings on this computer.")));
        let typed = self.imagery_keys.get_or_insert_with(|| st.imagery_keys.clone());
        crate::ui::FormGrid::new("imagery_keys").columns(3).show(ui, |ui| {
            for (id, label, link) in crate::imagery::KEY_PROVIDERS {
                crate::ui::web_link(ui, tr(label), *link).on_hover_text(tr("Where to get one"));
                let saved = st.imagery_keys.get(*id).map(String::as_str).unwrap_or("");
                let k = typed.entry(id.to_string()).or_default();
                ui.add_sized([260.0, crate::theme::ROW], crate::ui::TextEdit::singleline(k).password(true).font(egui::TextStyle::Monospace));
                if ui.add_enabled(k.trim() != saved, egui::Button::new(tr("Save"))).clicked() {
                    out.push(Out::SetImageryKey(id.to_string(), k.trim().to_string()));
                }
                ui.end_row();
            }
        });
    }

    fn icon_rules(&mut self, ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
        crate::theme::group_title(ui, tr("Point icons"), Some(tr("Points show their preset's icon. Give some points another icon (or none). The first rule that matches wins.")));
        let atlas = crate::poi::atlas(ui.ctx());
        let ink = ui.visuals().text_color();
        let icon_image = move |name: &str, side: f32| atlas.find(name).map(|i| egui::Image::new((atlas.tex.id(), egui::vec2(side, side))).uv(atlas.uv(i)).tint(ink));
        let mut rules = st.icon_rules.to_vec();
        let mut remove = None;
        for (i, r) in rules.iter().enumerate() {
            ui.horizontal(|ui| {
                match icon_image(&r.icon, 16.0) {
                    Some(img) => {
                        ui.add(img);
                    }
                    None => {
                        ui.label(RichText::new(icons::icon("circle-off")).weak());
                    }
                }
                ui.label(RichText::new(&r.when).monospace());
                ui.label(crate::theme::hint(if r.icon.is_empty() { tr("no icon").to_string() } else { r.icon.clone() }));
                if crate::theme::icon_button(ui, "x").on_hover_text(tr("Delete")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            rules.remove(i);
            out.push(Out::SetIconRules(rules.clone()));
        }
        if self.icon_form.is_none() && ui.button(icons::with("plus", tr("New icon rule"))).clicked() {
            self.icon_form = Some((String::new(), String::new(), String::new()));
        }
        let mut done = None;
        if let Some((when, icon, search)) = &mut self.icon_form {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(tr("Points"));
                    ui.add(crate::ui::TextEdit::singleline(when).hint_text("amenity=bench").desired_width(220.0)).on_hover_text(tr("Search syntax: key, key=value, -key, key~text, a | b"));
                    crate::query_help::button(ui);
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Icon"));
                    match icon_image(icon, 20.0) {
                        Some(img) => {
                            ui.add(img);
                            ui.label(RichText::new(icon.as_str()).monospace().weak());
                        }
                        None => {
                            ui.label(crate::theme::hint(tr("none (the points show no icon)")));
                        }
                    }
                });
                crate::ui::search_field(ui, search, tr("Find an icon: bench, bus, cafe…"), f32::INFINITY);
                let q = crate::i18n::Search::new(search);
                let names: Vec<&str> = atlas.names().into_iter().filter(|n| q.finds(n)).take(160).collect();
                crate::ui::Scroll::vertical().id_salt("icon_picker").max_height(150.0).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                        if ui.selectable_label(icon.is_empty(), RichText::new(icons::icon("circle-off"))).on_hover_text(tr("No icon")).clicked() {
                            icon.clear();
                        }
                        for n in names {
                            let Some(i) = atlas.find(n) else { continue };
                            let img = egui::Image::new((atlas.tex.id(), egui::vec2(18.0, 18.0))).uv(atlas.uv(i)).tint(ui.visuals().text_color());
                            if ui.add(egui::Button::image(img).selected(*icon == n)).on_hover_text(n).clicked() {
                                *icon = n.to_string();
                            }
                        }
                    });
                });
                let valid = mapache_core::query::Query::parse(when.trim());
                if let (Err(e), false) = (&valid, when.trim().is_empty()) {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(valid.is_ok(), egui::Button::new(tr("Save"))).clicked() {
                        done = Some(true);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        done = Some(false);
                    }
                });
            });
        }
        match done {
            Some(true) => {
                if let Some((when, icon, _)) = self.icon_form.take() {
                    rules.push(mapache_editor::config::IconRule { when: when.trim().to_string(), icon });
                    out.push(Out::SetIconRules(rules));
                }
            }
            Some(false) => self.icon_form = None,
            None => {}
        }
    }

    fn validation(&mut self, ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
        let settings = mapache_validator::check_settings();
        let changes = mapache_packs::manage::check_changes();
        let row = |ui: &mut egui::Ui, code: &str, title: &str, out: &mut Vec<Out>| {
            ui.horizontal(|ui| {
                let integrity = mapache_validator::INTEGRITY.contains(&code);
                let mut on = mapache_validator::is_enabled(code);
                if integrity {
                    ui.add_enabled(false, egui::Checkbox::new(&mut on, title)).on_disabled_hover_text(tr("Checks that the data holds together (always on)"));
                } else if ui.checkbox(&mut on, title).changed() {
                    out.push(Out::Validator(ActionCall::new("validator.set_enabled", json!({ "id": code, "enabled": on }))));
                }
                if changes.contains_key(code) {
                    ui.label(crate::theme::hint(icons::icon("pencil"))).on_hover_text(tr("Changed by you"));
                }
                if !integrity {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let set = settings.get(code).and_then(|s| s.severity);
                        if let Some(new) = severity_combo(ui, ("check_sev", code), set) {
                            out.push(Out::Validator(ActionCall::new("validator.set_severity", json!({ "id": code, "severity": severity_name(new) }))));
                        }
                    });
                }
            });
        };
        crate::theme::group_title(ui, tr("Checks"), Some(tr("Turn off what doesn't apply to your mapping, or give a check another severity. Changes apply at once and are kept apart from Mapache's pack, so they stay when it is updated.")));
        for (code, title) in mapache_validator::BUILTIN {
            row(ui, code, tr(title), out);
        }
        for (name, list) in &st.editor.module_checks() {
            ui.add_space(crate::theme::space::S);
            ui.horizontal(|ui| {
                ui.label(crate::theme::strong(tr(name), crate::theme::size::SECTION));
                crate::theme::info(ui, tr("Checks added by a module you turned on."));
            });
            for (code, title) in list {
                row(ui, code, tr(title), out);
            }
        }
        if !changes.is_empty() {
            ui.add_space(crate::theme::space::S);
            if ui.button(icons::with("rotate-ccw", tr("Back to the packs' settings"))).on_hover_text(tr("Forget your changes to the checks")).clicked() {
                out.push(Out::Validator(ActionCall::new("validator.discard_changes", json!({ "pack": mapache_packs::manage::CHECKS_PACK }))));
            }
        }
        if !st.editor.ignored.is_empty() {
            crate::theme::group_gap(ui);
            crate::theme::group_title(ui, trf("Ignored ({n})", &[("n", &st.editor.ignored.len())]), Some(tr("Warnings and notes you set aside in the Issues tab, every one of a kind or one on its objects. Their checks still run.")));
            for key in &st.editor.ignored {
                let (title, ids) = mapache_editor::ignored_parts(key);
                ui.horizontal(|ui| {
                    if ui.button(icons::with("eye", tr("Show again"))).clicked() {
                        out.push(Out::Call(ActionCall::new("issue.unignore", json!({ "key": key }))));
                    }
                    ui.label(crate::i18n::tr_msg(title));
                    ui.label(crate::theme::hint(match ids {
                        Some(ids) => ids.replace(',', ", "),
                        None => tr("every one").to_string(),
                    }));
                });
            }
        }
        crate::theme::group_gap(ui);
        crate::theme::group_title(ui, tr("Packs' rules"), Some(tr("The rules of the packs turned on in Settings → Packs. Turn off one that doesn't apply to your mapping, or give it another severity. Your changes are kept apart from the pack, so they stay when it is updated. Rule files and JOSM's rules are added in Settings → Packs.")));
        let listed = mapache_packs::manage::listed();
        let lang = mapache_packs::manage::language();
        let mut any = false;
        for c in mapache_packs::manage::enabled().iter().filter(|c| c.id() != mapache_packs::manage::LOCAL) {
            let id = c.id().to_string();
            let mine: Vec<&mapache_packs::manage::Listed> = listed.iter().filter(|l| l.changes > 0 && (l.id == id || l.inside.as_deref() == Some(id.as_str()))).collect();
            let n = c.pack.rules.len() + c.pack.mapcss.iter().map(|m| m.rules.len()).sum::<usize>();
            let changed: usize = mine.iter().map(|l| l.changes).sum();
            if n == 0 && changed == 0 {
                continue;
            }
            any = true;
            let open = self.open_pack.as_deref() == Some(id.as_str());
            ui.horizontal(|ui| {
                if ui.add(egui::Button::new(icons::icon(if open { "chevron-down" } else { "chevron-right" })).frame(false)).on_hover_text(tr("Its rules")).clicked() {
                    self.open_pack = if open { None } else { Some(id.clone()) };
                    self.pack_rows = None;
                    self.rule_filter.clear();
                }
                ui.label(c.pack.name.get(&lang).unwrap_or(&id));
                ui.label(crate::theme::hint(crate::i18n::trn("{n} rule", "{n} rules", n)));
                if changed > 0 {
                    ui.label(crate::theme::hint(crate::i18n::trn("{n} changed by you", "{n} changed by you", changed)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button(icons::with("rotate-ccw", tr("Discard my changes"))).clicked() {
                            for l in &mine {
                                out.push(Out::Validator(ActionCall::new("validator.discard_changes", json!({ "pack": l.id }))));
                            }
                            self.pack_rows = None;
                        }
                    });
                }
            });
            if !open {
                continue;
            }
            let rows = self.pack_rows.get_or_insert_with(|| {
                let said = mapache_validator::packs::mapcss_messages(c);
                mapache_packs::manage::pack_rules(&id)
                    .into_iter()
                    .map(|r| {
                        let message = if r.file.is_some() { said.get(&r.id).cloned().unwrap_or_default() } else { r.say.clone() };
                        RuleRow { message: if message.is_empty() { r.id.clone() } else { message }, row: r }
                    })
                    .collect()
            });
            let mut stale = false;
            ui.indent(("pack_rules", &id), |ui| {
                crate::ui::search_field(ui, &mut self.rule_filter, tr("Filter rules"), f32::INFINITY);
                let q = crate::i18n::Search::new(&self.rule_filter);
                let shown: Vec<&RuleRow> = rows.iter().filter(|r| q.finds(&r.message) || q.finds(&r.row.id)).collect();
                let w = ui.available_width();
                for r in &shown {
                    let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(w, crate::theme::ROW));
                    if !ui.is_rect_visible(row) {
                        ui.allocate_exact_size(row.size(), egui::Sense::hover());
                        continue;
                    }
                    ui.allocate_ui_with_layout(row.size(), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let mut on = !r.row.off;
                        if ui.checkbox(&mut on, "").changed() {
                            out.push(Out::Validator(ActionCall::new("validator.set_enabled", json!({ "pack": id, "rule": r.row.id, "enabled": on }))));
                            stale = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if let Some(new) = severity_combo(ui, ("rule_sev", &id, &r.row.id), r.row.set) {
                                out.push(Out::Validator(ActionCall::new("validator.set_severity", json!({ "pack": id, "rule": r.row.id, "severity": severity_name(new) }))));
                                stale = true;
                            }
                            if r.row.off || r.row.set.is_some() {
                                ui.label(crate::theme::hint(icons::icon("pencil"))).on_hover_text(tr("Changed by you"));
                            }
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                let tip = match &r.row.file {
                                    Some(f) => format!("{}\n{f}", r.row.id),
                                    None => r.row.id.clone(),
                                };
                                ui.add(egui::Label::new(r.message.as_str()).truncate()).on_hover_text(tip);
                            });
                        });
                    });
                }
            });
            if stale {
                self.pack_rows = None;
            }
        }
        if !any {
            crate::ui::empty_state(ui, tr("No pack turned on has rules."));
        }
        crate::theme::group_gap(ui);
        crate::theme::group_title(ui, tr("My rules"), Some(tr("Rules of your own, saying which objects (a search, as in the search box) and what to say of them. They are a pack, My rules, in Settings → Packs.")));
        let lang = mapache_packs::manage::language();
        let mut rules = mapache_packs::manage::local_rules().to_vec();
        let mut changed = false;
        let mut edit = None;
        let mut remove = None;
        for (i, r) in rules.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                let mut on = !r.off;
                if ui.checkbox(&mut on, "").changed() {
                    r.off = !on;
                    changed = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if crate::theme::icon_button(ui, "x").on_hover_text(tr("Delete")).clicked() {
                        remove = Some(i);
                    }
                    if crate::theme::icon_button(ui, "pencil").on_hover_text(tr("Edit")).clicked() {
                        edit = Some(i);
                    }
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let say = r.say.as_ref().and_then(|t| t.get(&lang)).unwrap_or_default();
                        ui.add(egui::Label::new(format!("{} → {say}", r.when.as_deref().unwrap_or_default())).truncate());
                    });
                });
            });
        }
        if let Some(i) = remove {
            rules.remove(i);
            changed = true;
        }
        if let Some(i) = edit {
            self.rule_form = Some(RuleForm::of(Some(i), &rules[i], &lang));
            self.rule_test = None;
        }
        if self.rule_form.is_none() && ui.button(icons::with("plus", tr("New rule"))).clicked() {
            self.rule_form = Some(RuleForm::of(None, &mapache_packs::pack::Rule::default(), &lang));
            self.rule_test = None;
        }
        if let Some(form) = &mut self.rule_form {
            let mut done = None;
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.set_width(ui.available_width());
                crate::ui::form_grid(ui, "rule_form", |ui| {
                    ui.label(tr("Objects"));
                    ui.horizontal(|ui| {
                        ui.add(crate::ui::TextEdit::singleline(&mut form.when).hint_text("highway=residential -surface").desired_width(crate::ui::width::INPUT_LG)).on_hover_text(tr("Search syntax: key, key=value, -key, key!=a|b, key~text, key!~/pattern/, type:way, a | b"));
                        crate::query_help::button(ui);
                    });
                    ui.end_row();
                    ui.label(tr("Message"));
                    ui.add(crate::ui::TextEdit::singleline(&mut form.message).hint_text(tr("{0.tag} without surface")).desired_width(crate::ui::width::INPUT_LG)).on_hover_text(tr("{0.key}, {0.value} and {0.tag} are those of the search's first term on the object, {1.…} the second's"));
                    ui.end_row();
                    ui.label(tr("Severity"));
                    if let Some(s) = crate::ui::segmented_pick(ui, form.severity.as_str(), &["warning", "error", "info"].map(|s| (s, sev_label(s)))) {
                        form.severity = s.to_string();
                    }
                    ui.end_row();
                    ui.label(tr("Fix"));
                    let hint = if form.keeps_action() { tr("keeps its fix (an action)") } else { tr("surface=asphalt -fixme (optional)") };
                    ui.add(crate::ui::TextEdit::singleline(&mut form.fix).hint_text(hint).desired_width(crate::ui::width::INPUT_LG)).on_hover_text(tr("Tags to set (key=value) or remove (-key) when the fix is clicked"));
                    ui.end_row();
                });
                let rule = form.rule(&lang).and_then(|r| mapache_packs::manage::rule_pack(r.clone()).map(|_| r));
                if let Err(e) = &rule
                    && !form.when.trim().is_empty()
                {
                    crate::ui::notice_raw(ui, crate::ui::Status::Warning, &crate::i18n::tr_msg(e));
                }
                match &self.rule_test {
                    Some(Ok((n, ids))) => {
                        ui.horizontal(|ui| {
                            ui.label(crate::i18n::trn("{n} object of the data would be flagged", "{n} objects of the data would be flagged", *n));
                            if *n > 0 && ui.button(tr("Select them")).clicked() {
                                out.push(Out::Call(ActionCall::new("selection.set", json!({ "ids": ids }))));
                            }
                        });
                    }
                    Some(Err(e)) => {
                        crate::ui::notice(ui, crate::ui::Status::Warning, e);
                    }
                    None => {}
                }
                ui.horizontal(|ui| {
                    if ui.add_enabled(rule.is_ok() && st.editor.layer().is_some(), egui::Button::new(icons::with("flask-conical", tr("Try on the data")))).clicked()
                        && let Ok(r) = &rule
                    {
                        out.push(Out::TestRule(Box::new(r.clone())));
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(rule.is_ok(), egui::Button::new(tr("Save"))).clicked() {
                            done = rule.as_ref().ok().cloned().map(Some);
                        }
                        if ui.button(tr("Cancel")).clicked() {
                            done = Some(None);
                        }
                    });
                });
            });
            match done {
                Some(Some(r)) => {
                    match form.at {
                        Some(i) if i < rules.len() => rules[i] = r,
                        _ => rules.push(r),
                    }
                    changed = true;
                    self.rule_form = None;
                }
                Some(None) => self.rule_form = None,
                None => {}
            }
        }
        if changed {
            out.push(Out::SetMyRules(rules));
        }
        ui.add_space(crate::theme::space::M);
        crate::ui::fold(ui, "settings.custom_mapcss", tr("My MapCSS"), |ui| {
            ui.horizontal(|ui| {
                ui.label(crate::theme::hint(tr("JOSM tag checker MapCSS")));
                crate::theme::info(ui, tr("Rules written by hand, in JOSM's tag checker MapCSS (throwWarning, fixAdd…)."));
            });
            let text = self.custom.get_or_insert_with(mapache_packs::manage::local_mapcss);
            ui.add(crate::ui::TextEdit::multiline(text).font(egui::TextStyle::Monospace).desired_rows(8).desired_width(f32::INFINITY).hint_text("way[highway][!surface] {\n  throwWarning: tr(\"highway without surface\");\n}"));
            let parsed = mapache_validator::mapcss::RuleSet::parse("check", text);
            ui.horizontal(|ui| {
                ui.label(crate::theme::hint(crate::i18n::trnf("{n} rule ({m} not supported)", "{n} rules ({m} not supported)", parsed.len(), &[("m", &parsed.skipped)])));
                if ui.button(tr("Save")).clicked() {
                    out.push(Out::Validator(ActionCall::new("validator.set_my_mapcss", json!({ "mapcss": text }))));
                }
            });
        });
    }

    fn keymap(&mut self, ui: &mut egui::Ui, keys: &mut Keymap, st: &State, out: &mut Vec<Out>) {
        let mut josm = st.keymap_preset == "josm";
        let about = crate::i18n::trf("JOSM's keys for the commands both editors have ({multipolygon} multipolygon, 1 and 3 zoom, {download} download…). Your own changes stay on top", &[("multipolygon", &icons::shortcut("Cmd+B")), ("download", &icons::shortcut("Cmd+Shift+Down"))]);
        if crate::ui::setting_row(ui, tr("Shortcuts like"), Some(&about), |ui| crate::ui::either(ui, &mut josm, "Mapache", "JOSM").changed()) {
            out.push(Out::SetKeymapPreset(if josm { "josm" } else { "mapache" }));
        }
        ui.add_space(crate::theme::space::M);
        ui.horizontal(|ui| {
            crate::ui::search_field(ui, &mut self.search, tr("Search commands or keys"), crate::ui::width::INPUT_MD);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!keys.overrides().is_empty(), egui::Button::new(tr("Reset all"))).on_hover_text(tr("Back to the default shortcuts")).clicked() {
                    keys.reset_all();
                    self.note = None;
                    out.push(Out::KeymapChanged);
                }
            });
        });
        if let Some(n) = &self.note {
            crate::ui::notice_small(ui, crate::ui::Status::Warning, n);
        }
        ui.add_space(crate::theme::space::S);
        let q = crate::i18n::Search::new(&self.search);
        let mut cats: Vec<String> = Vec::new();
        for b in &keys.bindings {
            if !cats.contains(&b.category) {
                cats.push(b.category.clone());
            }
        }
        let bindings = keys.bindings.clone();
        crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for cat in cats {
                let rows: Vec<_> = bindings
                    .iter()
                    .filter(|b| b.category == cat)
                    .filter(|b| {
                        q.finds(&b.name) || q.finds(tr(&b.name)) || q.finds(&b.id)
                            || keys.get(&b.id).is_some_and(|s| q.finds(&s) || q.finds(&icons::shortcut(&s)))
                    })
                    .collect();
                if rows.is_empty() {
                    continue;
                }
                ui.add_space(crate::theme::space::M);
                ui.label(crate::theme::strong(tr(&cat), crate::theme::size::SECTION));
                for b in rows {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 26.0), Sense::hover());
                    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)));
                    row.add_sized([20.0, 20.0], egui::Label::new(RichText::new(icons::icon(&b.icon)).weak()));
                    row.label(tr(&b.name));
                    row.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let current = keys.get(&b.id);
                        let modified = !keys.is_default(&b.id);
                        ui.add_enabled_ui(modified, |ui| {
                            let tip = match &b.default {
                                Some(d) => trf("Reset to {key}", &[("key", &icons::shortcut(d))]),
                                None => tr("Reset (no shortcut)").into(),
                            };
                            if crate::theme::icon_button(ui, "rotate-ccw").on_hover_text(tip).clicked() {
                                keys.reset(&b.id);
                                out.push(Out::KeymapChanged);
                            }
                        });
                        if crate::theme::icon_button_if(ui, current.is_some(), "x").on_hover_text(tr("Remove the shortcut")).clicked() {
                            self.assign(keys, &b.id, None);
                            out.push(Out::KeymapChanged);
                        }
                        let recording = self.capturing.as_deref() == Some(b.id.as_str());
                        let text = if recording {
                            RichText::new(tr("Press a key…")).italics()
                        } else {
                            match &current {
                                Some(s) => RichText::new(icons::shortcut(s)).monospace().strong(),
                                None => RichText::new(tr("—")).weak(),
                            }
                        };
                        let btn = egui::Button::new(text).min_size(Vec2::new(120.0, 22.0)).selected(recording);
                        if ui.add(btn).on_hover_text(if recording { tr("Press the new shortcut · Esc cancels") } else { tr("Click, then press the new shortcut") }).clicked() {
                            self.capturing = if recording { None } else { Some(b.id.clone()) };
                            self.note = None;
                        }
                        if modified {
                            ui.label(RichText::new(tr("●")).color(crate::theme::indicator(ui)).size(9.0)).on_hover_text(tr("Changed from the default"));
                        }
                    });
                }
            }
        });
    }

    fn account(&mut self, ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
        if let Some((i, pick)) = self.confirm_real.clone()
            && let Some(a) = st.servers.get(i)
        {
            let answer = if a.live {
                crate::theme::confirm(ui.ctx(), "live_uploads", "cloud-upload", tr("Upload to the real OpenStreetMap?"), tr("Upload to OpenStreetMap"), false, |ui| {
                    ui.label(tr("Your uploads will change openstreetmap.org, the map everyone uses, under your account."));
                })
            } else {
                let title = trf("Upload to {server}?", &[("server", &a.name)]);
                let yes = trf("Upload to {server}", &[("server", &a.name)]);
                crate::theme::confirm(ui.ctx(), &format!("{}_uploads", a.key), "cloud-upload", &title, &yes, false, |ui| {
                    ui.label(trf("Your uploads will change {server}, a map other people use too, under your account.", &[("server", &a.name)]));
                    if let Some(w) = &a.warning {
                        crate::ui::notice_raw(ui, crate::ui::Status::Warning, tr(w));
                    }
                })
            };
            match answer {
                Some(true) => {
                    out.push(Out::SetServer(a.key.clone()));
                    out.push(Out::MakeDefault(a.key.clone(), pick));
                    self.confirm_real = None;
                }
                Some(false) => self.confirm_real = None,
                None => {}
            }
        }
        let mut choose = |i: usize, a: &ServerChoice, user: String, out: &mut Vec<Out>| {
            if a.world != st.server_world {
                out.push(Out::SetServer(a.key.clone()));
                out.push(Out::MakeDefault(a.key.clone(), user));
                return;
            }
            if a.real && a.key != st.server_key {
                self.confirm_real = Some((i, user));
                return;
            }
            if a.key != st.server_key {
                out.push(Out::SetServer(a.key.clone()));
            }
            out.push(Out::MakeDefault(a.key.clone(), user));
        };

        crate::theme::group_title(ui, tr("Accounts"), Some(tr("Each account signs in through your browser, as whoever is signed in to the site there. To sign in as another account, sign out of the site first. The account picked is the one in use, and its server the one downloads come from and uploads go to.")));
        if st.accounts.is_empty() {
            crate::ui::empty_state(ui, tr("No accounts yet. Add yours below, then sign in."));
        } else {
            use crate::theme::Col;
            let rows: Vec<(&AccountRow, usize, &ServerChoice)> = st.accounts.iter().filter_map(|row| st.servers.iter().enumerate().find(|(_, s)| s.key == row.server).map(|(at, s)| (row, at, s))).collect();
            let (sign_in, sign_out) = (icons::with("log-in", tr("Sign in…")).to_string(), tr("Sign out").to_string());
            let state = crate::theme::col_width(ui, &[tr("Signed in"), tr("Not signed in"), tr("State")], false);
            let action = crate::theme::col_width(ui, &[&sign_in, &sign_out], true);
            let pill = |t: &str| crate::theme::col_width(ui, &[t], true) + crate::theme::space::M;
            let need = |texts: Vec<String>, extra: f32| crate::theme::col_width(ui, &texts.iter().map(String::as_str).collect::<Vec<_>>(), false) + extra;
            let active_pill = pill(crate::i18n::trc("account", "Active"));
            let users = need(rows.iter().map(|(r, _, _)| r.user.clone()).collect(), active_pill);
            let test = if rows.iter().any(|(_, _, s)| !s.real) { pill(tr("Test")) } else { 0.0 };
            let servers = need(rows.iter().map(|(_, _, s)| icons::with(s.icon, &s.name).to_string()).collect(), test);
            let cols = [Col::Fixed(crate::theme::ROW - crate::theme::space::S), Col::Share(users), Col::Share(servers), Col::Fixed(state), Col::Fixed(action), Col::Fixed(crate::theme::ROW)];
            // TRANSLATORS: column titles of the list of accounts.
            let header = [String::new(), tr("Account").to_string(), tr("Server").to_string(), tr("State").to_string()];
            let mut chosen = None;
            crate::theme::table(ui, "accounts", &cols, &header, rows.len(), |ui, r, c| {
                let (row, at, s) = rows[r];
                let active = row.default && row.server == st.server_key;
                match c {
                    0 => {
                        if ui.radio(active, "").on_hover_text(tr("Use this account (and its server)")).clicked() && !active {
                            chosen = Some((at, s, row.user.clone()));
                        }
                    }
                    1 => {
                        let room = ui.available_width() - if active { active_pill } else { 0.0 };
                        ui.scope(|ui| {
                            ui.set_max_width(room.max(0.0));
                            crate::theme::user_link(ui, &s.web, &row.user);
                        });
                        if active {
                            // TRANSLATORS: the account uploads and notes go as unless another is picked.
                            crate::theme::pill(ui, crate::i18n::trc("account", "Active")).on_hover_text(tr("Uploads and notes go as this account unless you pick another when uploading or writing a note"));
                        }
                    }
                    2 => {
                        let room = ui.available_width() - if s.real { 0.0 } else { test };
                        ui.scope(|ui| {
                            ui.set_max_width(room.max(0.0));
                            ui.add(egui::Label::new(icons::with(s.icon, &s.name)).truncate());
                        });
                        if !s.real {
                            // TRANSLATORS: a server for trying things out, not a map people use.
                            crate::theme::warning_pill(ui, tr("Test")).on_hover_text(tr("A server for trying things out. What you upload there isn't on the map people use"));
                        }
                    }
                    3 if row.signed_in => {
                        ui.label(tr("Signed in"));
                    }
                    3 => {
                        ui.label(RichText::new(tr("Not signed in")).weak());
                    }
                    4 if row.signed_in => {
                        if ui.button(sign_out.as_str()).on_hover_text(trf("Sign out of {user}; it stays in the list", &[("user", &row.user)])).clicked() {
                            out.push(Out::SignOut(row.server.clone(), row.user.clone()));
                        }
                    }
                    4 => {
                        let b = ui.add_enabled(s.can_sign_in, egui::Button::new(sign_in.as_str()));
                        let b = b.on_hover_text(trf("Opens {server}'s sign-in page in your browser. Sign in there as {user}", &[("server", &s.name), ("user", &row.user)]));
                        let b = b.on_disabled_hover_text(tr("This build can't sign in to this server, as it was built without an app registration there."));
                        if b.clicked() {
                            self.sign_in_mismatch = None;
                            out.push(Out::SignIn(row.server.clone(), row.user.clone()));
                        }
                    }
                    _ => {
                        if crate::ui::row_icon_button_if(ui, true, "x").on_hover_text(trf("Take {user} out of the list", &[("user", &row.user)])).clicked() {
                            out.push(Out::RemoveAccount(row.server.clone(), row.user.clone()));
                        }
                    }
                }
            });
            if let Some((at, s, user)) = chosen {
                choose(at, s, user, out);
            }
            if let Some((key, user, got)) = &self.sign_in_mismatch
                && let Some(s) = st.servers.iter().find(|s| s.key == *key)
                && st.accounts.iter().any(|r| r.server == *key && r.user == *user && !r.signed_in)
            {
                ui.add_space(crate::theme::space::S);
                ui.horizontal_wrapped(|ui| {
                    crate::ui::notice_raw(ui, crate::ui::Status::Warning, &trf("The browser signed in as {got}, not {user}. Sign out of the site, then sign in again.", &[("got", got), ("user", user)]));
                    crate::ui::web_link(ui, tr("Sign out of the site"), format!("{}/logout", s.web.trim_end_matches('/')));
                });
            }
        }
        ui.add_space(crate::theme::space::L);
        if self.add_server.is_empty() || !st.servers.iter().any(|s| s.key == self.add_server) {
            self.add_server = st.server_key.clone();
        }
        let mut add = false;
        ui.horizontal(|ui| {
            let shown = st.servers.iter().find(|s| s.key == self.add_server).map(|s| s.name.clone()).unwrap_or_default();
            crate::ui::select("add_account_server").selected_text(shown).show_ui(ui, |ui| {
                for s in &st.servers {
                    ui.selectable_value(&mut self.add_server, s.key.clone(), icons::with(s.icon, &s.name));
                }
            });
            let field = ui.add(crate::ui::TextEdit::singleline(&mut self.add_user).hint_text(tr("User name")).desired_width(180.0));
            if field.changed() {
                self.add_error = None;
            }
            let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let typed = !self.add_user.trim().is_empty();
            if ui.add_enabled(typed, egui::Button::new(icons::with("plus", tr("Add account")))).on_hover_text(tr("Adds it to the list; then sign in with it")).clicked() || (enter && typed) {
                add = true;
            }
        });
        if add {
            out.push(Out::AddAccount(self.add_server.clone(), self.add_user.trim().to_string()));
            self.add_user.clear();
        }
        if let Some(e) = &self.add_error {
            crate::ui::notice(ui, crate::ui::Status::Error, e);
        }
        if st.server_world == mapache_io::osm_auth::OSM_WORLD {
            self.overpass(ui, st, out);
        }
    }

    fn overpass(&mut self, ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
        use crate::theme::space;
        let public = mapache_io::overpass::PUBLIC;
        let current = mapache_io::overpass::endpoint();
        let picked = public.iter().position(|(_, e)| *e == current);
        crate::theme::group_gap(ui);
        crate::theme::group_title(ui, "Overpass", Some(tr("Where queries, large areas, polygons and lines come from on openstreetmap.org. The public instances are run by volunteers and are often busy. If one is slow, pick another.")));
        let other = picked.is_none() || self.overpass_other;
        let shown = match picked {
            Some(i) if !self.overpass_other => public[i].0.to_string(),
            _ => tr("Other…").to_string(),
        };
        crate::ui::setting_row(ui, tr("Instance"), None, |ui| {
            crate::ui::select("overpass_instance").selected_text(shown).width(crate::theme::ROW * 10.0).show_ui(ui, |ui| {
                for (i, (name, endpoint)) in public.iter().enumerate() {
                    let on = picked == Some(i) && !self.overpass_other;
                    if ui.selectable_label(on, *name).on_hover_text(*endpoint).clicked() {
                        self.overpass_other = false;
                        if !on {
                            out.push(Out::SetOverpass(if i == 0 { String::new() } else { endpoint.to_string() }));
                        }
                    }
                }
                if ui.selectable_label(other, tr("Other…")).on_hover_text(tr("Another address, such as your own instance")).clicked() {
                    self.overpass_other = true;
                }
            });
        });
        if other {
            ui.add_space(space::S);
            let now = if picked.is_none() { st.overpass } else { "" };
            let id = ui.make_persistent_id("overpass_url");
            let typed = crate::theme::commit_field(ui, id, now, |ui, buf| {
                ui.add(crate::ui::TextEdit::singleline(buf).id(id.with("edit")).hint_text("https://…/api/interpreter").desired_width(f32::INFINITY))
            });
            if let Some(url) = typed {
                self.overpass_bad = !(url.is_empty() || url.starts_with("https://") || url.starts_with("http://"));
                if !self.overpass_bad {
                    self.overpass_other = !url.is_empty();
                    out.push(Out::SetOverpass(url));
                }
            }
            if self.overpass_bad {
                crate::ui::notice_raw(ui, crate::ui::Status::Error, tr("An Overpass address starts with https:// (or http://)"));
            }
        }
        let mut fallback = st.overpass_fallback;
        if crate::ui::setting_toggle(ui, &mut fallback, tr("If it's busy, try the other public instances"), Some(tr("Off, queries go only to the instance chosen here (Try another instance still asks the next one)"))) {
            out.push(Out::SetOverpassFallback(fallback));
        }
        self.overpass_probes(ui, &current, out);
    }

    fn overpass_probes(&mut self, ui: &mut egui::Ui, current: &str, out: &mut Vec<Out>) {
        use crate::theme::space;
        let public = mapache_io::overpass::PUBLIC;
        for (_, pending, answer) in &mut self.overpass_probes {
            if answer.is_none()
                && let Some(a) = pending.take()
            {
                *answer = Some(a);
            }
        }
        let busy = self.overpass_probes.iter().any(|(_, _, a)| a.is_none());
        ui.add_space(space::M);
        if ui.add_enabled(!busy, egui::Button::new(icons::with("gauge", tr("Test the instances")))).on_hover_text(tr("Asks each one a tiny query to see how long it takes and how recent its data is")).clicked() {
            let mut endpoints: Vec<String> = public.iter().map(|(_, e)| e.to_string()).collect();
            if !endpoints.iter().any(|e| e == current) {
                endpoints.push(current.to_string());
            }
            self.overpass_probes = endpoints
                .into_iter()
                .map(|e| {
                    let to = e.clone();
                    (e, crate::loader::Pending::spawn(ui.ctx(), move || mapache_io::overpass::probe(&to)), None)
                })
                .collect();
        }
        if self.overpass_probes.is_empty() {
            return;
        }
        if busy {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        }
        ui.add_space(space::S);
        let now = mapache_core::timestamp::now();
        egui::Grid::new("overpass_probes").num_columns(3).spacing([space::L, space::S]).show(ui, |ui| {
            for (endpoint, _, answer) in &self.overpass_probes {
                let name = public.iter().find(|(_, e)| e == endpoint).map_or(endpoint.as_str(), |(n, _)| n);
                ui.label(name).on_hover_text(endpoint);
                match answer {
                    None => {
                        crate::ui::loading_row(ui, tr("Asking…"));
                    }
                    Some(Ok((took, base))) => {
                        let secs = took.as_secs_f32();
                        let speed = trf("{s} s", &[("s", &format!("{secs:.1}"))]);
                        let color = if secs < 3.0 { crate::theme::good(ui) } else if secs < 10.0 { crate::theme::warning(ui) } else { crate::theme::error(ui) };
                        let age = base.map(|b| crate::i18n::trnf("data {n} minute old", "data {n} minutes old", ((now - b).max(0) / 60) as usize, &[]));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(speed).color(color));
                            if let Some(a) = age {
                                ui.label(RichText::new(format!("· {a}")).weak());
                            }
                        });
                    }
                    Some(Err(e)) => {
                        crate::ui::notice(ui, crate::ui::Status::Error, e);
                    }
                }
                if endpoint == current {
                    ui.label(RichText::new(tr("in use")).weak());
                } else if ui.button(tr("Use")).clicked() {
                    self.overpass_other = false;
                    let default = public.first().is_some_and(|(_, e)| e == endpoint);
                    out.push(Out::SetOverpass(if default { String::new() } else { endpoint.clone() }));
                }
                ui.end_row();
            }
        });
    }
}

const SHOW_ACCENT: bool = false;

fn colors(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    const READY: [[u8; 3]; 6] = [[0xff, 0xdc, 0x00], [0xc9, 0x9a, 0x2e], [0x2a, 0x9d, 0x8f], [0xe0, 0x7a, 0x2f], [0x47, 0x72, 0xb3], [0x8a, 0x8a, 0x90]];
    let swatch = |ui: &mut egui::Ui, c: Color32, on: bool| -> bool {
        let (rect, resp) = ui.allocate_exact_size(Vec2::splat(crate::theme::ROW - 4.0), egui::Sense::click());
        ui.painter().rect_filled(rect, 4.0, c);
        if on || resp.hovered() {
            ui.painter().rect_stroke(rect.expand(2.0), 5.0, egui::Stroke::new(1.5, ui.visuals().strong_text_color()), egui::StrokeKind::Outside);
        }
        resp.on_hover_text(crate::theme::to_hex(c)).clicked()
    };
    let accent = st.accent.unwrap_or(crate::theme::ACCENT);
    let link = st.link.unwrap_or_else(|| crate::theme::default_link(!ui.visuals().dark_mode));
    if SHOW_ACCENT {
        crate::ui::setting_row(ui, tr("Highlight"), Some(tr("The highlight marks what is selected or on; text over it turns dark or white to stay readable.")), |ui| {
            let mut c = accent;
            if egui::widgets::color_picker::color_edit_button_srgba(ui, &mut c, egui::widgets::color_picker::Alpha::Opaque).changed() {
                out.push(Out::SetAccent(Some(c)));
            }
            for rgb in READY {
                let c = crate::theme::rgb(rgb);
                if swatch(ui, c, c == accent) && c != accent {
                    out.push(Out::SetAccent(Some(c)));
                }
            }
            if ui.add_enabled(st.accent.is_some(), egui::Button::new(RichText::new(tr("Default")).color(crate::ui::color::ink_tertiary(ui))).frame_when_inactive(false)).on_hover_text(tr("The logo's yellow")).clicked() {
                out.push(Out::SetAccent(None));
            }
        });
    }
    crate::ui::setting_row(ui, tr("Link color"), Some(tr("Links in panels and windows")), |ui| {
        let mut c = link;
        if egui::widgets::color_picker::color_edit_button_srgba(ui, &mut c, egui::widgets::color_picker::Alpha::Opaque).changed() {
            out.push(Out::SetLink(Some(c)));
        }
        if ui.add_enabled(st.link.is_some(), egui::Button::new(RichText::new(tr("Default")).color(crate::ui::color::ink_tertiary(ui))).frame_when_inactive(false)).on_hover_text(tr("Each theme's own blue")).clicked() {
            out.push(Out::SetLink(None));
        }
    });
}

const TRANSLATING_URL: &str = "https://github.com/oxcar/mapache/blob/main/CONTRIBUTING.md#translations";

fn general(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::theme::group_title(ui, tr("Appearance"), None);
    crate::ui::setting_row(ui, tr("Theme"), Some(tr("The map has its own style (Map section).")), |ui| {
        crate::ui::segments(ui, |s| {
            for (id, icon, label) in [("dark", "moon", tr("Dark")), ("light", "sun", tr("Light")), ("system", "sun-moon", tr("System"))] {
                let on = crate::theme::theme_preference(st.ui_theme) == crate::theme::theme_preference(id);
                let b = s.add(on, icons::with(icon, label));
                let b = if id == "system" { b.on_hover_text(tr("Dark or light as the computer is set, changing when it does")) } else { b };
                if b.clicked() {
                    out.push(Out::SetTheme(id));
                }
            }
        });
    });
    colors(ui, st, out);
    crate::theme::group_gap(ui);
    crate::theme::group_title(ui, tr("Language"), None);
    let languages: Vec<(&'static str, String)> = crate::i18n::languages().iter().map(|l| (l.code.as_str(), if l.percent < 100 { format!("{} · {} %", l.name, l.percent) } else { l.name.clone() })).collect();
    crate::ui::setting_row(ui, tr("Interface language"), Some(tr("Menus, panels, tools, presets and messages. Rules downloaded from JOSM keep their own wording.")), |ui| {
        if let Some(code) = crate::ui::segmented_pick(ui, crate::i18n::current(), &languages) {
            out.push(Out::SetLanguage(code));
        }
    });
    ui.add_space(crate::theme::space::S);
    crate::ui::web_link_small(ui, tr("Help us translate Mapache"), TRANSLATING_URL).on_hover_text(tr("How to translate it, in the contributing guide"));
    crate::theme::group_gap(ui);
    crate::theme::group_title(ui, tr("Help and updates"), None);
    let mut on = st.mode_help;
    if crate::ui::setting_toggle(ui, &mut on, tr("Hints over the map"), Some(tr("In drawing, building mode, a new note, an area to download and the modules' tools on the map (cutting a building, moving a sidewalk…), a blue tag at the top of the map says what each click does and how to leave."))) {
        out.push(Out::SetModeHelp(on));
    }
    let mut on = st.check_updates;
    if crate::ui::setting_toggle(ui, &mut on, tr("New versions in the start window"), Some(tr("Mapache asks GitHub each time it opens, in the start window, and again 6 hours later if it stays open. It sends nothing but its version."))) {
        out.push(Out::SetCheckUpdates(on));
    }
    crate::theme::group_gap(ui);
    at_start(ui, st, out);
}

fn tagging_help(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::theme::group_title(ui, tr("Tagging help"), None);
    let mut on = st.tag_hints;
    if crate::ui::setting_toggle(ui, &mut on, tr("Suggest what all of OSM uses (taginfo) and warn about outdated tags (OSM wiki)"), Some(tr("Only the keys and values you type are sent; names, addresses and other free text never are. Without it, suggestions come from the loaded data and the presets."))) {
        out.push(Out::SetTagHints(on));
    }
    ui.add_space(crate::theme::space::M);
    let off = crate::tag_hints::offline_status();
    match (&off.working, &off.data_until) {
        (Some(w), _) => {
            crate::ui::loading_row(ui, w.as_str());
        }
        (None, Some(d)) => {
            ui.horizontal_wrapped(|ui| {
                crate::ui::notice_raw(ui, crate::ui::Status::Good, &trf("Wiki saved for offline use (as of {date})", &[("date", d)]));
                if ui.button(tr("Update")).clicked() {
                    out.push(Out::Call(ActionCall::new("tag.wiki_offline", serde_json::json!({}))));
                }
                if crate::ui::destructive_button(ui, tr("Delete")).clicked() {
                    out.push(Out::Call(ActionCall::new("tag.wiki_offline", serde_json::json!({ "remove": true }))));
                }
            });
        }
        (None, None) if off.stale => {
            crate::ui::notice_with(ui, crate::ui::Status::Warning, tr("The wiki saved for offline use comes from an older Mapache. Update it to use it"), |ui| {
                if ui.button(tr("Update")).clicked() {
                    out.push(Out::Call(ActionCall::new("tag.wiki_offline", serde_json::json!({}))));
                }
            });
        }
        (None, None) => {
            if ui.button(icons::with("download", tr("Download the wiki for offline use"))).clicked() {
                out.push(Out::Call(ActionCall::new("tag.wiki_offline", serde_json::json!({}))));
            }
        }
    }
    if let Some(e) = &off.error {
        crate::ui::notice(ui, crate::ui::Status::Warning, e);
    }
}

fn remote_control(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::theme::group_title(ui, tr("Remote control"), None);
    let mut on = st.remote_on;
    if crate::ui::setting_toggle(ui, &mut on, tr("Open “Edit in JOSM” links in Mapache (port 8111)"), Some(tr("openstreetmap.org, Osmose, MapRoulette and other tools send these links to the editor on your computer; Mapache loads the area or objects from openstreetmap.org."))) {
        out.push(Out::SetRemote(on));
    }
    if let (true, Some(e)) = (st.remote_on, st.remote_error) {
        crate::ui::notice_raw(ui, crate::ui::Status::Warning, &trf("Not listening: {error}. Is JOSM open? Close it and turn this off and on.", &[("error", &e)]));
    }
}

impl SettingsWindow {
    fn presets(&mut self, ui: &mut egui::Ui, st: &State) {
        crate::theme::group_title(ui, tr("Presets"), Some(tr("The feature types offered when tagging, from the packs turned on in Settings → Packs. A JOSM presets file (.xml, like those on the JOSM wiki) is added there, as a pack.")));
        if !st.editor.presets.packs().any(|(p, on)| on && !p.presets.is_empty()) {
            crate::ui::notice_raw(ui, crate::ui::Status::Warning, tr("No presets are on. Turn on iD's presets in Settings → Packs (without them, the checks that read presets say nothing)."));
        }
        for (pack, _) in st.editor.presets.packs().filter(|(p, on)| *on && !p.presets.is_empty()) {
            ui.horizontal(|ui| {
                ui.label(crate::theme::strong(pack.name.clone(), crate::theme::size::BODY));
                ui.label(crate::theme::hint(crate::i18n::trn("{n} preset", "{n} presets", pack.presets.len())));
            });
        }
    }
}

fn modules(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>, focus: &mut Option<String>, section: &mut Option<Section>) {
    let all = modules_sorted(st);
    let on = all.iter().filter(|(_, e)| *e).count();
    ui.horizontal(|ui| {
        ui.label(crate::theme::strong(tr("Modules"), crate::theme::size::TITLE));
        ui.label(crate::theme::hint(crate::i18n::trnf("{on} of {n} on", "{on} of {n} on", all.len(), &[("on", &on)])));
        crate::theme::info(ui, tr("Optional parts of the editor, each with its own tools, checks and panels."));
    });
    ui.add_space(crate::theme::space::M);
    for (info, enabled) in all {
        if focus.as_deref() == Some(info.id) {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
            *focus = None;
        }
        crate::theme::toggle_card(ui, enabled).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let mut on = enabled;
                let name = crate::theme::strong(tr(info.name), crate::theme::size::SECTION);
                if ui.checkbox(&mut on, if enabled { name } else { name.weak() }).changed() {
                    out.push(Out::SetModule(info.id.to_string(), on));
                }
                crate::theme::info(ui, tr(info.description));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if enabled && MODULE_PAGES.contains(&info.id) && ui.button(format!("{} {}", tr("Options"), icons::icon("chevron-right"))).clicked() {
                        *section = Some(Section::Module(info.id));
                    }
                    module_pills(ui, st, &info, enabled);
                });
            });
        });
        ui.add_space(crate::theme::space::S);
    }
}

fn module_pills(ui: &mut egui::Ui, st: &State, info: &mapache_editor::module::ModuleInfo, enabled: bool) {
    if enabled {
        crate::theme::pill(ui, tr("On"));
    }
    if !st.server_earth && st.editor.module_earth_only(info.id) {
        crate::theme::warning_pill(ui, tr("Not on this map")).on_hover_text(tr("It works with real places, and this map's aren't on Earth, so it does nothing here"));
    }
    if info.early {
        crate::theme::warning_pill(ui, tr("Early development")).on_hover_text(tr("It works, but much is still missing and it may change, so check what it does before uploading."));
    }
}

fn module_page(ui: &mut egui::Ui, id: &str, st: &State, out: &mut Vec<Out>) {
    let Some((info, enabled)) = st.editor.modules().find(|(m, _)| m.id == id) else { return };
    crate::theme::panel_title_with(ui, |ui| {
        ui.label(crate::theme::strong(tr(info.name), crate::theme::size::TITLE));
        crate::theme::info(ui, tr(info.description));
    }, |ui| module_pills(ui, st, &info, enabled));
    ui.add_space(crate::theme::space::M);
    if !enabled {
        ui.label(crate::theme::hint(tr("It's off. Turn it on in Modules to change its options.")));
        return;
    }
    match id {
        "sidewalks" => {
            crate::theme::group_title(ui, tr("Street widths by kind"), Some(tr("On streets without width or lanes tags, sidewalks go half this width plus the distance beyond the curb from their axis.")));
            road_widths(ui, st, out);
        }
        "lanes" => {
            driving_side(ui, st, out);
            centre_colour(ui, st, out);
            lanes_drawing(ui, st, out);
        }
        _ => {}
    }
}

const SHOW_PACK_FOLDERS: bool = false;

fn packs(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>, confirm: &mut Option<String>, url: &mut String, asked: &mut Option<(String, String, String)>) {
    use mapache_packs::{catalog, manage};
    let listed = manage::listed();
    let mut packs: Vec<&manage::Listed> = listed.iter().collect();
    packs.sort_by_key(|p| !p.default);
    let (cat, origin) = catalog::current();
    let lang = manage::language();
    let busy = manage::installing();
    let onto = st.editor.modules().any(|(m, on)| m.id == "ontology" && on);
    let convert = manage::can_convert();
    ui.horizontal(|ui| {
        ui.label(crate::theme::strong(tr("Packs"), crate::theme::size::TITLE));
        let on = packs.iter().filter(|p| p.enabled).count();
        ui.label(crate::theme::hint(crate::i18n::trnf("{on} of {n} on", "{on} of {n} on", packs.len(), &[("on", &on)])));
        crate::theme::info(ui, tr("Checks that come in packs (rules on tags and kinds of things), each pack turned on or off. They are folders in Mapache's settings folder, which you can edit."));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if SHOW_PACK_FOLDERS
                && ui.button(icons::with("folder-open", tr("Open the packs folder"))).clicked()
                && let Ok(dir) = manage::folder_of(None)
            {
                out.push(Out::OpenFolder(dir));
            }
        });
    });
    ui.add_space(crate::theme::space::M);
    egui::Frame::group(ui.style()).inner_margin(crate::theme::space::L).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(crate::theme::strong(tr("Other packs"), crate::theme::size::SECTION));
            crate::theme::info(
                ui,
                if convert {
                    tr("Mapache packs (.json), OWL + SHACL (Turtle .ttl, OWL/XML .owl), OpenSidewalks-style JSON Schema, JOSM's validator rules (MapCSS .mapcss) or JOSM presets (.xml); they're converted on this computer.")
                } else {
                    tr("Mapache packs (.json), JOSM's validator rules (MapCSS .mapcss) or JOSM presets (.xml). With the Ontologies module on, also OWL + SHACL and JSON Schema, converted on this computer.")
                },
            );
        });
        ui.add_space(crate::theme::space::M);
        ui.horizontal(|ui| {
            ui.add(crate::ui::TextEdit::singleline(url).hint_text(tr("An address (https://…)")).desired_width(crate::ui::width::INPUT_LG));
            let ok = url.trim().starts_with("http") && busy.is_none();
            if ui.add_enabled(ok, egui::Button::new(icons::with("cloud-download", tr("Install")))).clicked() {
                out.push(Out::InstallPack(json!({ "url": url.trim() })));
                url.clear();
                *asked = None;
            }
        });
        if let Some((at, id, licence)) = asked.clone() {
            ui.add_space(crate::theme::space::S);
            let said = if licence.is_empty() {
                trf("{id} doesn't state a license. Mapache can download it for your own use; it isn't shared.", &[("id", &id)])
            } else {
                trf("{id} is under {licence}, which isn't open. Mapache can download it for your own use; it isn't shared.", &[("id", &id), ("licence", &licence)])
            };
            match crate::ui::inline_confirm(ui, &said, tr("Accept and install"), busy.is_none(), false) {
                Some(true) => {
                    out.push(Out::InstallPack(json!({ "url": at, "accept_licence": true })));
                    *asked = None;
                }
                Some(false) => *asked = None,
                None => {}
            }
        }
        ui.add_space(crate::theme::space::M);
        ui.horizontal_wrapped(|ui| {
            if ui.button(icons::with("file-plus", tr("Add a file…"))).on_hover_text(tr("A pack, a file of JOSM's validator rules (.mapcss) or a JOSM presets file (.xml); rule and preset files become packs, turned on")).clicked() {
                out.push(Out::App("app.add_pack"));
            }
            if ui.button(icons::with("cloud-download", tr("Get JOSM's rules"))).clicked() {
                out.push(Out::App("app.josm_rules"));
            }
            if onto {
                if ui.button(icons::with("book-open", tr("Make from the OSM wiki"))).on_hover_text(tr("Uses the wiki downloaded for offline use")).clicked() {
                    out.push(Out::Call(ActionCall::new("ontology.generate", json!({ "source": "wiki" }))));
                }
                if ui.button(icons::with("shapes", tr("Make from the presets"))).clicked() {
                    out.push(Out::Call(ActionCall::new("ontology.generate", json!({ "source": "presets" }))));
                }
            }
        });
    });
    ui.add_space(crate::theme::space::S);
    crate::theme::section_title(ui, tr("Installed packs"), None, |_| {});
    ui.add_space(crate::theme::space::XS);
    if let Some(what) = &busy {
        crate::ui::loading_row(ui, trf("Installing {what}…", &[("what", what)]));
    }
    if packs.is_empty() {
        crate::ui::empty_state(ui, tr("No packs yet. Install one from the catalog below, or add a file."));
    }
    let name_of = |id: &str| packs.iter().find(|x| x.id == id).map_or_else(|| id.to_string(), |x| x.name.clone());
    for p in packs.iter() {
        let newer = p.catalog.as_ref().filter(|_| !p.default).and_then(|c| cat.entry(c)).filter(|e| e.version != p.version);
        let extension = packs.iter().find(|x| x.extends.as_deref() == Some(p.id.as_str()));
        ui.horizontal(|ui| {
            let mut on = p.enabled;
            if ui.add_enabled(!p.broken || p.enabled || p.backup, egui::Checkbox::new(&mut on, crate::theme::strong(&p.name, crate::theme::size::BODY))).changed() {
                out.push(Out::Call(ActionCall::new("pack.enable", json!({ "id": p.id, "on": on }))));
            }
            let mut about = Vec::new();
            if p.default {
                about.push(tr("default pack").to_string());
            }
            if p.rules > 0 {
                about.push(trn("{n} rule", "{n} rules", p.rules));
            }
            if p.classes > 0 {
                about.push(trn("{n} class", "{n} classes", p.classes));
            }
            if !p.licence.is_empty() {
                about.push(p.licence.clone());
            }
            if let Some(b) = &p.extends {
                about.push(trf("extends {pack}", &[("pack", &name_of(b))]));
            }
            ui.label(crate::theme::hint(about.join(" · ")));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mine = p.id == manage::LOCAL;
                if !p.default && !mine && crate::theme::icon_button(ui, "trash-2").on_hover_text(tr("Remove this pack")).clicked() {
                    if extension.is_some() {
                        *confirm = Some(format!("remove:{}", p.id));
                    } else {
                        out.push(Out::Call(ActionCall::new("pack.remove", json!({ "id": p.id }))));
                    }
                }
                if SHOW_PACK_FOLDERS
                    && !p.backup
                    && crate::theme::icon_button(ui, "folder-open").on_hover_text(tr("Open its folder")).clicked()
                    && let Ok(dir) = manage::folder_of(Some(&p.id))
                {
                    out.push(Out::OpenFolder(dir));
                }
                if !p.broken && !mine {
                    if crate::theme::icon_button(ui, "git-branch-plus").on_hover_text(tr("Extend: a new pack of your own changes to this one, which its updates still reach")).clicked() {
                        out.push(Out::Call(ActionCall::new("pack.extend", json!({ "id": p.id, "name": trf("{name} (mine)", &[("name", &p.name)]) }))));
                    }
                    if crate::theme::icon_button(ui, "copy-plus").on_hover_text(tr("Duplicate: a copy to change freely, which updates never reach; it takes this one's place")).clicked() {
                        out.push(Out::Call(ActionCall::new("pack.duplicate", json!({ "id": p.id, "name": trf("{name} (copy)", &[("name", &p.name)]) }))));
                    }
                }
                let restorable = p.default || p.catalog.is_some() || p.source.starts_with("https://") || p.source.starts_with("http://") || mapache_packs::store::is_local(&p.source);
                if restorable
                    && !p.backup
                    && (p.modified || p.broken)
                    && ui.add_enabled(busy.is_none(), egui::Button::new(icons::with("rotate-ccw", tr("Restore")))).on_hover_text(tr("Install it again from where it came from, over the changes in its files")).clicked()
                {
                    out.push(Out::InstallPack(json!({ "restore": p.id })));
                }
                if onto
                    && !p.broken
                    && !mapache_mod_ontology::export::no_derivatives(&p.licence)
                    && crate::theme::icon_button(ui, "download").on_hover_text(tr("Export as OWL + SHACL (Turtle)…")).clicked()
                {
                    out.push(Out::ExportOntology(p.id.clone()));
                }
                if let Some(e) = newer
                    && ui.add_enabled(busy.is_none(), egui::Button::new(icons::with("refresh-cw", &trf("Update to {version}", &[("version", &e.version)])))).clicked()
                {
                    out.push(Out::InstallPack(json!({ "id": e.id, "accept_licence": true })));
                }
                if p.modified && !p.broken {
                    crate::theme::pill(ui, tr("Edited")).on_hover_text(tr("Its files were changed since it was installed"));
                }
                if p.backup && !p.broken {
                    crate::theme::pill(ui, tr("Built in")).on_hover_text(tr("The copy built into Mapache runs until this pack is downloaded"));
                }
            });
        });
        ui.indent(("pack_about", &p.id), |ui| {
            if p.id == manage::LOCAL {
                ui.label(crate::theme::hint(tr("Your own rules, written in Settings → Validation")));
            }
            if !p.attribution.is_empty() {
                ui.label(crate::theme::hint(&p.attribution));
            }
            if p.watched {
                let file = std::path::Path::new(&p.source).file_name().map_or_else(|| p.source.clone(), |f| f.to_string_lossy().into_owned());
                ui.label(crate::theme::hint(trf("From {file}, installed again each time it is saved", &[("file", &file)]))).on_hover_text(&p.source);
            }
            if let Some(why) = &p.reload_error {
                let c = crate::theme::warning(ui);
                ui.label(egui::RichText::new(trf("Its last save couldn't be read, so the pack is as it was: {why}", &[("why", why)])).color(c));
            }
            if let Some(e) = &p.inside {
                ui.label(crate::theme::hint(trf("Checked inside {pack}, which extends it", &[("pack", &name_of(e))])));
            }
            if p.changes > 0 {
                ui.horizontal(|ui| {
                    ui.label(crate::theme::hint(trn("{n} change of yours, made in Settings → Validation", "{n} changes of yours, made in Settings → Validation", p.changes)));
                    if ui.button(icons::with("rotate-ccw", tr("Discard"))).on_hover_text(tr("Back to the pack's rules and severities")).clicked() {
                        out.push(Out::Validator(ActionCall::new("validator.discard_changes", json!({ "pack": p.id }))));
                    }
                });
            }
            if let Some(why) = &p.problem {
                let c = crate::theme::warning(ui);
                let text = if p.backup && p.enabled { trf("Its files couldn't be read, so the built-in copy is used instead: {why}", &[("why", why)]) } else { trf("Not checked: {why}", &[("why", why)]) };
                ui.label(egui::RichText::new(text).color(c));
            }
            if let Some(v) = &p.newer {
                ui.label(crate::theme::hint(trf("Mapache brings version {version}; Restore puts it in place of your changes", &[("version", v)])));
            }
            if let Some(e) = extension
                && confirm.as_deref() == Some(format!("remove:{}", p.id).as_str())
            {
                let msg = trf("{pack} extends it, and won't be checked without it.", &[("pack", &e.name)]);
                match crate::ui::inline_confirm(ui, &msg, tr("Remove anyway"), true, true) {
                    Some(true) => {
                        out.push(Out::Call(ActionCall::new("pack.remove", json!({ "id": p.id, "force": true }))));
                        *confirm = None;
                    }
                    Some(false) => *confirm = None,
                    None => {}
                }
            }
            if !p.report.is_empty() {
                crate::ui::fold(ui, &format!("settings.pack_report.{}", p.id), crate::theme::hint(trn("{n} note on its conversion", "{n} notes on its conversion", p.report.len())), |ui| {
                    for line in &p.report {
                        ui.label(crate::theme::hint(line));
                    }
                });
            }
        });
    }

    crate::theme::section_after_rule(ui, tr("Catalog"), None, |ui| {
        let state = catalog::refresh_state();
        let running = state == catalog::Refresh::Running;
        if ui.add_enabled(!running, egui::Button::new(icons::with("refresh-cw", tr("Check for updates")))).on_hover_text(tr("Fetch the newest catalog from Mapache's repository")).clicked() {
            let ctx = ui.ctx().clone();
            catalog::refresh_in_background(move || ctx.request_repaint());
        }
    });
    let from = match (origin, catalog::refresh_state()) {
        (_, catalog::Refresh::Running) => Some(tr("Checking for a newer catalog…").to_string()),
        (catalog::Origin::Remote, _) => Some(tr("The newest catalog, from Mapache's repository").to_string()),
        (_, catalog::Refresh::Failed(e)) => Some(trf("Mapache's repository couldn't be reached: {e}", &[("e", &e)])),
        _ => None,
    };
    if let Some(from) = from {
        ui.label(crate::theme::hint(from));
    }
    for e in &cat.entries {
        let installed = packs.iter().any(|p| p.catalog.as_deref() == Some(&e.id) || p.id == e.id);
        let open = catalog::permissive(&e.licence);
        ui.add_space(crate::theme::space::XS);
        ui.horizontal(|ui| {
            ui.label(crate::theme::strong(e.name.get(&lang).unwrap_or(&e.id), crate::theme::size::BODY));
            ui.label(crate::theme::hint(format!("{} · {}", e.version, e.licence)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if installed {
                    ui.label(crate::theme::hint(tr("Installed")));
                } else if manage::needs_converter(&e.format) && !convert {
                    ui.label(crate::theme::hint(tr("Needs the Ontologies module"))).on_hover_text(tr("It is OWL + SHACL or JSON Schema, which the Ontologies module converts; turn it on in Modules"));
                } else if ui.add_enabled(busy.is_none(), egui::Button::new(icons::with("download", tr("Install")))).clicked() {
                    if open {
                        out.push(Out::InstallPack(json!({ "id": e.id })));
                    } else {
                        *confirm = Some(e.id.clone());
                    }
                }
            });
        });
        ui.indent(("pack_entry", &e.id), |ui| {
            if let Some(d) = e.description.get(&lang) {
                ui.label(crate::theme::hint(d));
            }
            if confirm.as_deref() == Some(e.id.as_str()) {
                let msg = trf("Under {licence}, Mapache downloads it from its source for your own use and converts it on this computer; it isn't shared.", &[("licence", &e.licence)]);
                match crate::ui::inline_confirm(ui, &msg, tr("Accept and install"), busy.is_none(), false) {
                    Some(true) => {
                        out.push(Out::InstallPack(json!({ "id": e.id, "accept_licence": true })));
                        *confirm = None;
                    }
                    Some(false) => *confirm = None,
                    None => {}
                }
            }
        });
    }
}

fn driving_side(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::ui::setting_row(ui, tr("Traffic drives on"), None, |ui| {
        if let Some(v) = crate::ui::segmented_pick(ui, st.driving_side, &[("", tr("Side of the place")), ("right", tr("Right")), ("left", tr("Left"))]) {
            out.push(Out::SetDrivingSide(v.to_string()));
        }
    });
}

fn centre_colour(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::ui::setting_row(ui, tr("Center lines"), None, |ui| {
        if let Some(v) = crate::ui::segmented_pick(ui, st.centre_colour, &[("", tr("Color of the place")), ("white", crate::i18n::trc("centre line", "White")), ("yellow", crate::i18n::trc("centre line", "Yellow"))]) {
            out.push(Out::SetCentreColour(v.to_string()));
        }
    });
}

pub const LANES_ARROW_EVERY: std::ops::RangeInclusive<u16> = 20..=200;

fn lanes_drawing(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    let mut o = st.lanes.clone();
    // TRANSLATORS: from how close roads are drawn with their lanes.
    crate::ui::setting_row(ui, tr("Draw lanes from"), Some(tr("How close you zoom in before roads are drawn with their lanes. Farther shows more of them, and takes longer to draw.")), |ui| {
        if let Some(v) = crate::ui::segmented_pick(ui, o.zoom.as_str(), &[("closer", tr("Closer")), ("", tr("Usual")), ("farther", tr("Farther"))]) {
            o.zoom = v.to_string();
        }
    });
    crate::ui::setting_check(ui, &mut o.repeat_arrows, tr("Repeat turn arrows along the road"), Some(tr("A lane that turns has its arrow again along the road, evenly, about this often, so you see where it starts. When off, it has one arrow before the road's end.")), |ui| {
        ui.horizontal(|ui| {
            // TRANSLATORS: "Repeat turn arrows along the road" every … m.
            ui.label(tr("every"));
            ui.add(crate::theme::Number::new(&mut o.arrow_every).range(LANES_ARROW_EVERY).suffix(" m"));
        });
    });
    crate::ui::setting_toggle(ui, &mut o.sign_lines, tr("Stop lines at signals, stops and give ways along the road"), Some(tr("Worked out from the signal or sign and the road's direction, only when it's clear. Those where lanes come into a junction are always drawn.")));
    for (name, slot, usual) in [(tr("Bus lanes"), &mut o.bus, crate::lanes_ui::BUS_RED), (tr("Bike lanes"), &mut o.bike, crate::lanes_ui::BIKE_GREEN)] {
        crate::ui::setting_row(ui, name, None, |ui| {
            let mut c = slot.unwrap_or([usual.r(), usual.g(), usual.b()]);
            if ui.color_edit_button_srgb(&mut c).changed() {
                *slot = Some(c);
            }
            if slot.is_some() && ui.button(tr("Usual color")).clicked() {
                *slot = None;
            }
        });
    }
    if o != st.lanes {
        out.push(Out::SetLanes(o));
    }
}

fn road_widths(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    let mut widths = st.road_widths.clone();
    let mut changed = false;
    crate::ui::FormGrid::new("sidewalk_road_widths").columns(3).tight().show(ui, |ui| {
        for (kind, default) in mapache_mod_sidewalks::crossings::DEFAULT_WIDTHS {
            let label = match *kind {
                "motorway" => tr("Motorway"),
                "trunk" => tr("Trunk road"),
                "primary" => tr("Primary road"),
                "secondary" => tr("Secondary road"),
                "tertiary" => tr("Tertiary road"),
                "residential" => tr("Residential street"),
                "unclassified" => tr("Minor road"),
                "living_street" => tr("Living street"),
                _ => tr("Other roads"),
            };
            ui.label(label);
            let mut v = widths.get(*kind).copied().unwrap_or(*default) as f32;
            if ui.add(crate::theme::Number::new(&mut v).step(0.1).range(2.0..=40.0).speed(0.1).fixed_decimals(1).suffix(" m")).changed() {
                widths.insert(kind.to_string(), ((v * 10.0).round() / 10.0) as f64);
                changed = true;
            }
            if widths.contains_key(*kind) {
                if ui.small_button(icons::icon("rotate-ccw")).on_hover_text(trf("Back to {v} m", &[("v", &format!("{default:.1}"))])).clicked() {
                    widths.remove(*kind);
                    changed = true;
                }
            } else {
                ui.label("");
            }
            ui.end_row();
        }
    });
    if changed {
        out.push(Out::SetRoadWidths(widths));
    }
}

fn mouse(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::theme::group_title(ui, tr("Mouse and trackpad"), None);
    let (shift, alt, cmd) = (icons::shortcut("Shift"), icons::shortcut("Alt"), icons::shortcut("Cmd"));
    let mut pans = st.drag_pans;
    let about = crate::i18n::trf("Either way, {shift} + drag selects with a box and {alt} + drag with a lasso; dragging an object moves it; the right or middle button, or Space + drag, move the map.", &[("shift", &shift), ("alt", &alt)]);
    if crate::ui::setting_row(ui, tr("Drag on empty map"), Some(&about), |ui| crate::ui::either(ui, &mut pans, tr("Select"), tr("Move the map")).changed()) {
        out.push(Out::SetDragPans(pans));
    }
    let mut pad = st.pad_pans;
    let about = crate::i18n::trf("Pinching zooms, and so does {cmd} + scrolling. A trackpad that scrolls in steps, as a mouse wheel does, can't be told apart from one, so it zooms.", &[("cmd", &cmd)]);
    if crate::ui::setting_row(ui, tr("Two fingers on a trackpad"), Some(&about), |ui| crate::ui::either(ui, &mut pad, tr("Zoom"), tr("Move the map")).changed()) {
        out.push(Out::SetPadPans(pad));
    }
    let mut reversed = st.scroll_reversed;
    if crate::ui::setting_toggle(ui, &mut reversed, tr("Reverse scrolling on the map"), Some(tr("Moving or zooming the map by scrolling (two fingers, a mouse wheel) goes the way the system scrolls, as macOS's Natural scrolling has it. Reversed, it goes the other way on the map only. Pinching isn't reversed."))) {
        out.push(Out::SetScrollReversed(reversed));
    }
    let (mut on, mut meters) = st.far_drag;
    let (flipped, typed) = crate::ui::setting_check(ui, &mut on, tr("Ask before long drags"), Some(tr("A drag that moves a point or the selection farther than this asks before moving it: usually a point grabbed when the map was meant to move.")), |ui| {
        ui.add(crate::theme::Number::new(&mut meters).range(10.0..=10_000.0).step(10.0).speed(1.0).fixed_decimals(0).suffix(" m")).changed()
    });
    let changed = flipped || typed;
    if changed {
        out.push(Out::SetFarDrag(on, meters));
    }
}

fn map(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::theme::group_title(ui, tr("Map style"), Some(tr("Styles are MapCSS, as JOSM's. They support node/way/area/relation selectors with tag conditions (also regexes, numbers, classes, zoom ranges, parent > child, the style's options); color, width, z-index (draw layer 0–9), casings, dashes, fills, symbol shapes and outlines, icons, text labels, visibility. Rules Mapache can't draw yet are left out. The canvas block sets the background and selection colors.")));
    let style = st.editor.view.style.as_str();
    let mut styles: Vec<(Option<&str>, String)> = [("dark", "moon", "Dark"), ("light", "sun", "Light"), ("wireframe", "scan", "Wireframe")].into_iter().map(|(id, icon, label)| (Some(id), icons::with(icon, tr(label)))).collect();
    if !matches!(style, "dark" | "light" | "wireframe") {
        let name = std::path::Path::new(style).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        styles.push((Some(style), icons::with("file-code", &name)));
    }
    styles.push((None, icons::with("file-code", tr("MapCSS file…"))));
    match crate::ui::segmented_pick(ui, Some(style), &styles) {
        Some(Some(id)) => out.push(Out::Call(ActionCall::new("map.style", json!({ "style": id })))),
        Some(None) => out.push(Out::App("app.open_style")),
        None => {}
    }
    if let Some(opts) = st.style_options.get(&format!("main:{style}")).filter(|o| !o.is_empty() && !matches!(style, "dark" | "light" | "wireframe")) {
        let mut values = st.main_style_options.get(style).cloned().unwrap_or_default();
        let title = std::path::Path::new(style).file_stem().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
        if style_options_ui(ui, "style_opts:main", &title, opts, &mut values) {
            out.push(Out::SetStyleOptions(style.to_string(), values));
        }
    }
    crate::theme::group_gap(ui);
    crate::theme::group_title(ui, tr("Style layers"), Some(tr("JOSM map paint styles drawn over the map style, in this order (the last one on top).")));
    let mut layers = st.style_layers.to_vec();
    let mut changed = false;
    let mut remove = None;
    let mut swap = None;
    let n = layers.len();
    for (i, l) in layers.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            changed |= ui.checkbox(&mut l.enabled, &l.title).changed();
            if let Some((rules, skipped)) = st.style_stats.get(&l.id) {
                ui.label(crate::theme::hint(if *skipped > 0 { crate::i18n::trnf("{n} rule ({m} not supported)", "{n} rules ({m} not supported)", *rules, &[("m", skipped)]) } else { crate::i18n::trn("{n} rule", "{n} rules", *rules) }));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if crate::theme::icon_button(ui, "trash-2").on_hover_text(tr("Remove this style")).clicked() {
                    remove = Some(i);
                }
                if crate::theme::icon_button_if(ui, i + 1 < n, "chevron-down").on_hover_text(tr("Move down")).clicked() {
                    swap = Some((i, i + 1));
                }
                if crate::theme::icon_button_if(ui, i > 0, "chevron-up").on_hover_text(tr("Move up")).clicked() {
                    swap = Some((i, i - 1));
                }
            });
        });
        if let Some(opts) = st.style_options.get(&l.id).filter(|o| !o.is_empty() && l.enabled) {
            changed |= style_options_ui(ui, &format!("style_opts:{}", l.id), &l.title, opts, &mut l.options);
        }
    }
    if let Some((a, b)) = swap {
        layers.swap(a, b);
        changed = true;
    }
    if let Some(i) = remove {
        layers.remove(i);
        changed = true;
    }
    if changed {
        out.push(Out::SetStyleLayers(layers));
    }
    if ui.button(icons::with("palette", tr("Get JOSM styles…"))).clicked() {
        out.push(Out::App("app.style_catalog"));
    }
    crate::theme::group_gap(ui);
    crate::theme::group_title(ui, tr("Background at start"), Some(tr("Shown when Mapache opens; more imagery is in Layers → Add.")));
    let mut imagery: Vec<(Option<&str>, String)> = vec![(None, tr("None").to_string())];
    imagery.extend(st.imagery_offered.iter().map(|s| (Some(s.id.as_str()), icons::with("image", &s.name))));
    if let Some(id) = crate::ui::segmented_pick(ui, st.start_imagery.as_deref(), &imagery) {
        out.push(Out::SetStartImagery(id.map(str::to_string)));
    }
}

fn at_start(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    crate::theme::group_title(ui, tr("At start"), None);
    let mut layer = st.start_layer;
    if crate::ui::setting_toggle(ui, &mut layer, tr("An empty layer to draw on"), Some(tr("When Mapache opens with no file, and for a new session; it gives way to the first file opened while it is still empty."))) {
        out.push(Out::SetStartLayer(layer));
    }
    let mut start = st.start_window;
    if crate::ui::setting_toggle(ui, &mut start, tr("The start window"), Some(tr("Recent files and downloads, picking up where you left off, a tip; also in Help → Start Window. Unsaved edits to recover are offered either way."))) {
        out.push(Out::SetStartWindow(start));
    }
}

fn style_options_ui(ui: &mut egui::Ui, id: &str, title: &str, opts: &[mapache_render::mapcss::StyleSetting], values: &mut std::collections::BTreeMap<String, bool>) -> bool {
    let mut changed = false;
    if crate::theme::collapsible_with(ui, id, trf("{style}: options", &[("style", &title)]), Some(opts.len()), false, |_| {}) {
        let mut group: Option<&str> = None;
        for o in opts {
            if o.group.as_deref() != group {
                group = o.group.as_deref();
                if let Some(g) = group {
                    ui.add_space(crate::theme::space::XS);
                    ui.label(crate::theme::hint(g));
                }
            }
            let mut on = values.get(&o.name).copied().unwrap_or(o.default);
            if ui.checkbox(&mut on, &o.label).changed() {
                if on == o.default {
                    values.remove(&o.name);
                } else {
                    values.insert(o.name.clone(), on);
                }
                changed = true;
            }
        }
    }
    changed
}

struct RuleForm {
    at: Option<usize>,
    was: mapache_packs::pack::Rule,
    when: String,
    message: String,
    severity: String,
    fix: String,
}

impl RuleForm {
    fn of(at: Option<usize>, r: &mapache_packs::pack::Rule, lang: &str) -> RuleForm {
        use mapache_packs::pack::Severity as S;
        let fix = r.fix.as_ref().and_then(|f| f.tags.as_ref()).map(|tags| {
            tags.iter()
                .map(|(k, v)| match v {
                    Some(v) => mapache_core::query::Term::Eq(k.as_str().into(), vec![v.clone()]).to_string(),
                    None => mapache_core::query::Term::Lacks(k.as_str().into()).to_string(),
                })
                .collect::<Vec<_>>()
                .join(" ")
        });
        RuleForm {
            at,
            was: r.clone(),
            when: r.when.clone().unwrap_or_default(),
            message: r.say.as_ref().and_then(|t| t.get(lang)).unwrap_or_default().to_string(),
            severity: match r.severity {
                Some(S::Error) => "error",
                Some(S::Info) => "info",
                _ => "warning",
            }
            .to_string(),
            fix: fix.unwrap_or_default(),
        }
    }

    fn keeps_action(&self) -> bool {
        self.was.fix.as_ref().is_some_and(|f| f.action.is_some())
    }

    fn rule(&self, lang: &str) -> Result<mapache_packs::pack::Rule, String> {
        use mapache_core::query::{Key, Query, Term};
        use mapache_packs::pack::Severity as S;
        let when = self.when.trim();
        if when.is_empty() {
            return Err("which objects: a search".into());
        }
        Query::parse(when)?;
        let mut r = self.was.clone();
        r.when = Some(when.to_string());
        let message = if self.message.trim().is_empty() { when } else { self.message.trim() };
        if r.say.as_ref().and_then(|t| t.get(lang)) != Some(message) {
            r.say = Some(mapache_packs::pack::Text(std::collections::BTreeMap::from([(lang.to_string(), message.to_string())])));
        }
        r.severity = match self.severity.as_str() {
            "error" => Some(S::Error),
            "info" => Some(S::Info),
            _ => None,
        };
        let fix = self.fix.trim();
        if fix.is_empty() {
            if !self.keeps_action() {
                r.fix = None;
            }
        } else {
            let q = Query::parse(fix)?;
            let [terms] = q.groups() else { return Err("a fix: tags to set (key=value) or remove (-key)".into()) };
            let mut tags = std::collections::BTreeMap::new();
            for t in terms {
                match t {
                    Term::Eq(Key::Exact(k), vs) if vs.len() == 1 => tags.insert(k.clone(), Some(vs[0].clone())),
                    Term::Lacks(Key::Exact(k)) => tags.insert(k.clone(), None),
                    _ => return Err(format!("a fix sets key=value or removes -key, not {t}")),
                };
            }
            r.fix = Some(mapache_packs::pack::RuleFix { tags: Some(tags), ..Default::default() });
        }
        Ok(r)
    }
}

struct RuleRow {
    row: mapache_packs::manage::RuleRow,
    message: String,
}

fn severity_combo(ui: &mut egui::Ui, salt: impl std::hash::Hash + std::fmt::Debug, set: Option<mapache_packs::pack::Severity>) -> Option<Option<mapache_packs::pack::Severity>> {
    use mapache_packs::pack::Severity as S;
    let label = |s: Option<S>| match s {
        None => tr("Default"),
        Some(s) => sev_label(severity_name(Some(s))),
    };
    let mut picked = set;
    crate::ui::select(salt).width(90.0).selected_text(label(set)).show_ui(ui, |ui| {
        for s in [None, Some(S::Error), Some(S::Warning), Some(S::Info)] {
            ui.selectable_value(&mut picked, s, label(s));
        }
    });
    (picked != set).then_some(picked)
}

fn severity_name(s: Option<mapache_packs::pack::Severity>) -> &'static str {
    match s {
        None => "default",
        Some(mapache_packs::pack::Severity::Error) => "error",
        Some(mapache_packs::pack::Severity::Warning) => "warning",
        Some(mapache_packs::pack::Severity::Info) => "info",
    }
}

fn sev_label(s: &str) -> &'static str {
    match s {
        "error" => tr("Error"),
        "info" => tr("Info"),
        _ => tr("Warning"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::Modifiers;

    fn key(key: Key, pressed: bool, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: Some(key), pressed, repeat: false, modifiers }
    }

    #[test]
    fn a_shortcut_is_recorded_without_its_modifier_keys() {
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        assert_eq!(recorded_key(&[key(Key::ControlLeft, true, ctrl)]), None, "Ctrl alone: still waiting");
        let events = [key(Key::ControlLeft, true, ctrl), key(Key::K, true, ctrl)];
        let (k, m) = recorded_key(&events).unwrap();
        assert_eq!((k, m), (Key::K, ctrl));
        let both = ctrl | Modifiers::SHIFT;
        let events = [key(Key::ControlLeft, true, ctrl), key(Key::ShiftRight, true, both), key(Key::AltLeft, false, both), key(Key::K, true, both)];
        assert_eq!(recorded_key(&events), Some((Key::K, both)));
        assert_eq!(recorded_key(&[key(Key::SuperLeft, true, Modifiers::NONE)]), None);
        assert_eq!(keymap::format(both, Key::K), if cfg!(target_os = "macos") { "Cmd+Control+Shift+K" } else { "Cmd+Shift+K" });
    }
}
