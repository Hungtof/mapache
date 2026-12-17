use eframe::egui::{self, RichText};
use mapache_core::OsmId;
use mapache_io::osm_auth::Server;
use serde_json::Value;

use crate::i18n::{tr, trf, trn};
use crate::icons;
use crate::servers;
use crate::theme::space;

pub struct ObjectWindow {
    pub open: bool,
    pub text: String,
    focus: bool,
    new_layer: bool,
    members: bool,
    levels: i64,
    referrers: bool,
    waiting: Option<Value>,
    outcome: Option<Outcome>,
    pub press: bool,
    pick: Option<Server>,
    asked_from: Option<Server>,
}

impl Default for ObjectWindow {
    fn default() -> Self {
        ObjectWindow { open: false, text: String::new(), focus: false, new_layer: false, members: true, levels: 0, referrers: false, waiting: None, outcome: None, press: false, pick: None, asked_from: None }
    }
}

enum Outcome {
    Done { downloaded: Vec<OsmId>, deleted: Vec<(OsmId, u32)>, missing: Vec<OsmId> },
    Failed(String),
}

pub enum Ask {
    Download(Run),
    History(OsmId, String),
    Cancel,
}

pub struct Run {
    pub ids: Vec<OsmId>,
    pub new_layer: bool,
    pub members: bool,
    pub levels: i64,
    pub referrers: bool,
    pub server: String,
}

impl Run {
    pub fn ids_json(&self) -> Value {
        Value::Array(self.ids.iter().map(|i| Value::String(i.to_string())).collect())
    }
}

fn claims(text: &str) -> (Vec<Server>, Vec<String>) {
    let (mut servers, mut off) = (Vec::new(), Vec::new());
    for t in text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| t.contains("://")) {
        if let Some(s) = Server::of_address(t) {
            if !servers.contains(&s) {
                servers.push(s);
            }
        } else if let Some((_, name)) = mapache_io::osm_auth::module_of_site(t)
            && !off.contains(&name)
        {
            off.push(name);
        }
    }
    (servers, off)
}

fn ids(v: &Value) -> Vec<OsmId> {
    v.as_array().into_iter().flatten().filter_map(|i| i.as_str()?.parse().ok()).collect()
}

impl ObjectWindow {
    pub fn show(&mut self, text: Option<&str>) {
        if let Some(t) = text {
            self.text = t.to_string();
        }
        self.open = true;
        self.focus = true;
        self.pick = None;
    }

    pub fn waiting(&self) -> Option<&Value> {
        self.waiting.as_ref()
    }

    pub fn started(&mut self, ids: Option<Value>) {
        self.waiting = ids;
        self.outcome = None;
    }

    pub fn finished(&mut self, result: &Value) {
        self.waiting = None;
        let deleted: Vec<(OsmId, u32)> = result["deleted"].as_array().into_iter().flatten().filter_map(|d| Some((d["id"].as_str()?.parse().ok()?, d["version"].as_u64()? as u32))).collect();
        let (downloaded, missing) = (ids(&result["downloaded"]), ids(&result["missing"]));
        if deleted.is_empty() && missing.is_empty() {
            self.open = false;
            self.outcome = None;
        } else {
            self.outcome = Some(Outcome::Done { downloaded, deleted, missing });
        }
    }

    pub fn failed(&mut self, why: &str) {
        self.waiting = None;
        self.outcome = (why != "cancelled").then(|| Outcome::Failed(why.to_string()));
    }

    pub fn ui(&mut self, ctx: &egui::Context, default: &Server, choices: &[Server], stage: Option<&str>) -> Option<Ask> {
        if !self.open {
            return None;
        }
        let mut ask = None;
        let mut open = true;
        crate::theme::window(ctx, "cloud-download", tr("Download objects"), egui::Id::unique("download_object_window")).open(&mut open).collapsible(false).default_width(520.0).min_width(crate::ui::width::MODAL_SM).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(tr("Ids or addresses of objects"));
                crate::theme::info(ui, tr("Each with its type (n123, w45, r6, node/123, way 45, or an openstreetmap.org address), separated by commas, spaces or lines."));
            });
            ui.add_space(space::S);
            let r = ui.add(crate::ui::TextEdit::multiline(&mut self.text).font(egui::TextStyle::Monospace).desired_rows(3).desired_width(f32::INFINITY).hint_text("w123, n456, https://www.openstreetmap.org/relation/789"));
            if std::mem::take(&mut self.focus) {
                r.request_focus();
            }
            if r.changed() {
                self.outcome = None;
            }
            let (ids, bad) = OsmId::parse_list(&self.text);
            ui.add_space(space::S);
            if !ids.is_empty() {
                let mut list = ids.iter().take(12).map(ToString::to_string).collect::<Vec<_>>().join(", ");
                if ids.len() > 12 {
                    list.push_str(", …");
                }
                ui.label(crate::theme::hint(format!("{} · {list}", trn("{n} object", "{n} objects", ids.len()))));
            }
            if !bad.is_empty() {
                crate::ui::notice_small(ui, crate::ui::Status::Warning, &trf("Not understood (an id needs n, w or r before it): {text}", &[("text", &bad.join(", "))]));
            }
            let (claimed, off) = claims(&self.text);
            let locked = claimed.first().filter(|_| claimed.len() == 1).cloned();
            let from = locked.clone().or_else(|| self.pick.clone()).unwrap_or_else(|| default.clone());
            let problem = if let Some(map) = off.first() {
                Some(trf("An address is from {map}. Turn on its module in Settings → Modules to download from there", &[("map", &tr(map))]))
            } else if claimed.len() > 1 {
                Some(trf("The addresses are from {servers}. Download those of one server at a time", &[("servers", &claimed.iter().map(servers::label).collect::<Vec<_>>().join(", "))]))
            } else {
                locked.as_ref().filter(|s| !choices.contains(s)).map(|s| trf("{map} is another map than the one in use. Switch to it first in Settings → Services", &[("map", &servers::label(s))]))
            };
            if let Some(p) = &problem {
                crate::ui::notice_small(ui, crate::ui::Status::Warning, p);
            }
            ui.add_space(space::L);
            ui.checkbox(&mut self.members, tr("Relations with their members"));
            ui.spacing_mut().indent = crate::theme::space::L;
            ui.indent("levels", |ui| {
                ui.horizontal(|ui| {
                    ui.add_enabled_ui(self.members, |ui| {
                        ui.label(tr("Sublevels of member relations"));
                        let n = crate::theme::Number::new(&mut self.levels)
                            .range(-1..=20)
                            .formatter(|v, _| if v < 0.0 { "∞".to_string() } else { format!("{v:.0}") })
                            .parser(|t| if matches!(t.trim(), "∞" | "-1" | "inf") { Some(-1.0) } else { t.trim().parse().ok() });
                        ui.add(n);
                    });
                    crate::theme::info(ui, tr("How many levels deep to fetch nested members of relations:\n\n0: Direct members only (nested relations come without their members)\n\n1: Members of nested relations\n\n2: Members of the relations nested in those, and so on\n\n∞ (click the left arrow at 0): All levels\n\nClick the arrows to step by 1 (hold to repeat, or hold Shift to step by 10). You can also drag the number, or double-click to type a value. Loops are skipped automatically (each relation is fetched once). Requests exceeding 50,000 objects are blocked, so download the area instead."));
                });
            });
            ui.checkbox(&mut self.referrers, tr("Also the ways and relations that use them"));
            ui.checkbox(&mut self.new_layer, tr("Into a new layer"));
            if let Some(o) = &self.outcome {
                ui.add_space(space::L);
                let asked = self.asked_from.clone().unwrap_or_else(|| from.clone());
                if let Some(id) = outcome_ui(ui, o, &servers::label(&asked)) {
                    ask = Some(Ask::History(id, asked.key()));
                }
            }
            ui.add_space(space::L);
            ui.horizontal(|ui| {
                ui.label(tr("From"));
                ui.add_enabled_ui(claimed.is_empty() && off.is_empty() && self.waiting.is_none(), |ui| {
                    egui::ComboBox::from_id_salt("objects_from").selected_text(icons::with(servers::icon(&from), &servers::label(&from))).show_ui(ui, |ui| {
                        for s in choices {
                            if ui.selectable_label(from.web == s.web, icons::with(servers::icon(s), &servers::label(s))).clicked() {
                                self.pick = Some(s.clone());
                            }
                        }
                    });
                });
                if self.waiting.is_some() {
                    crate::ui::loading_row(ui, stage.map_or_else(|| tr("Waiting for another download to finish").to_string(), str::to_string));
                }
            });
            {
                let close = crate::theme::dialog_buttons(
                    ui,
                    |ui| ui.button(tr("Close")).clicked(),
                    |ui| {
                        if stage.is_some() {
                            if ui.button(tr("Cancel")).on_hover_text(icons::shortcut("Escape")).clicked() {
                                ask = Some(Ask::Cancel);
                            }
                        } else {
                            let ok = !ids.is_empty() && bad.is_empty() && problem.is_none() && self.waiting.is_none();
                            if crate::ui::submit_button(ui, ok, icons::with("cloud-download", tr("Download")), &r) || (ok && std::mem::take(&mut self.press)) {
                                self.asked_from = Some(from.clone());
                                ask = Some(Ask::Download(Run { ids: ids.clone(), new_layer: self.new_layer, members: self.members, levels: if self.members { self.levels } else { 0 }, referrers: self.referrers, server: from.key() }));
                            }
                        }
                    },
                );
                if close {
                    self.open = false;
                }
            }
        });
        if !open {
            self.open = false;
        }
        ask
    }
}

fn outcome_ui(ui: &mut egui::Ui, o: &Outcome, server: &str) -> Option<OsmId> {
    let mut history = None;
    match o {
        Outcome::Failed(why) => {
            crate::ui::notice(ui, crate::ui::Status::Warning, &trf("Couldn't download them: {why}", &[("why", &crate::i18n::tr_msg(why))]));
        }
        Outcome::Done { downloaded, deleted, missing } => {
            let line = |ui: &mut egui::Ui, icon: &str, color: egui::Color32, id: Option<&OsmId>, text: String| {
                ui.label(RichText::new(icons::icon(icon)).color(color));
                if let Some(id) = id {
                    ui.label(RichText::new(id.to_string()).monospace());
                }
                ui.label(text);
            };
            crate::ui::Scroll::vertical().max_height(180.0).show(ui, |ui| {
                if !downloaded.is_empty() {
                    let mut list = downloaded.iter().take(8).map(ToString::to_string).collect::<Vec<_>>().join(", ");
                    if downloaded.len() > 8 {
                        list.push_str(", …");
                    }
                    let good = crate::theme::good(ui);
                    ui.horizontal(|ui| line(ui, "check", good, None, format!("{} · {list}", trn("{n} downloaded and selected", "{n} downloaded and selected", downloaded.len()))));
                }
                let weak = ui.visuals().weak_text_color();
                for (id, version) in deleted {
                    ui.horizontal(|ui| {
                        line(ui, "trash-2", weak, Some(id), trf("deleted on {server} (version {version})", &[("server", &server), ("version", version)]));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(icons::with("history", tr("History"))).on_hover_text(trf("The versions of {id} on {server}, its deletion the last", &[("id", id), ("server", &server)])).clicked() {
                                history = Some(*id);
                            }
                        });
                    });
                }
                let error = crate::theme::error(ui);
                for id in missing {
                    ui.horizontal(|ui| line(ui, "circle-x", error, Some(id), trf("doesn't exist on {server}", &[("server", &server)])));
                }
            });
        }
    }
    history
}
