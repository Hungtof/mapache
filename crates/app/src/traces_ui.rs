use eframe::egui::{self, RichText};
use mapache_editor::{Account, ActionCall, Editor};
use serde_json::{json, Value};

use crate::i18n::{tr, trf};
use crate::icons;
use crate::loader::Pending;

pub enum Out {
    Fetch(ActionCall),
    SignIn,
}

struct Row {
    id: u64,
    name: String,
    description: String,
    tags: String,
    visibility: String,
    date: String,
    pending: bool,
}

fn row(v: &Value) -> Option<Row> {
    Some(Row {
        id: v["id"].as_u64()?,
        name: v["name"].as_str().unwrap_or("").to_string(),
        description: v["description"].as_str().unwrap_or("").to_string(),
        tags: v["tags"].as_array().map(|t| t.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
        visibility: v["visibility"].as_str().unwrap_or("").to_string(),
        date: v["timestamp"].as_str().unwrap_or("").chars().take(10).collect(),
        pending: v["pending"].as_bool().unwrap_or(false),
    })
}

#[derive(Default)]
pub struct TracesWindow {
    pub open: bool,
    list: Option<(String, Result<Vec<Row>, String>)>,
    list_rx: Option<Pending<Result<Vec<Row>, String>>>,
    filter: String,
}

impl TracesWindow {
    pub fn show(&mut self) {
        self.open = true;
        self.list = None;
    }

    pub fn ui(&mut self, ctx: &egui::Context, editor: &Editor, account: Option<&Account>) -> Vec<Out> {
        let mut out = Vec::new();
        if !self.open {
            return out;
        }
        if let Some(r) = self.list_rx.as_ref().and_then(Pending::take) {
            self.list_rx = None;
            if let Some(l) = self.list.as_mut() {
                l.1 = r;
            }
        }
        let mut open = self.open;
        crate::theme::window(ctx, "route", tr("Your GPS traces"), egui::Id::unique("traces_window")).open(&mut open).default_width(520.0).default_height(460.0).show(ctx, |ui| {
            let Some(a) = account else {
                if crate::ui::sign_in_prompt(ui, tr("Sign in to see your GPS traces."), tr("Sign in…")) {
                    out.push(Out::SignIn);
                }
                return;
            };
            if !a.can("allow_read_gpx") {
                if crate::ui::sign_in_prompt(ui, tr("Mapache isn't allowed to read your GPS traces yet. Signing in again asks the server for it, keeping what you already allowed."), tr("Sign in to read your traces…")) {
                    out.push(Out::SignIn);
                }
                return;
            }
            let key = format!("{}|{}", a.server, a.user);
            if self.list.as_ref().is_none_or(|(k, _)| *k != key) && self.list_rx.is_none() {
                self.list = Some((key, Ok(Vec::new())));
                self.list_rx = Some(crate::loader::detached(editor, ctx, "gpx.mine", json!({ "account": a.user }), |r| {
                    r.and_then(|v| v.as_array().map(|a| a.iter().filter_map(row).collect()).ok_or_else(|| "an unexpected answer".to_string()))
                }));
            }
            ui.horizontal(|ui| {
                crate::ui::search_field(ui, &mut self.filter, tr("Filter by name, description or tag"), ui.available_width() - 40.0);
                if ui.add_enabled(self.list_rx.is_none(), egui::Button::new(icons::icon("refresh-cw"))).on_hover_text(tr("Load the list again")).clicked() {
                    self.list = None;
                }
            });
            ui.add_space(crate::theme::space::S);
            if self.list_rx.is_some() {
                crate::ui::loading_row(ui, tr("Loading your traces…"));
                return;
            }
            match self.list.as_ref().map(|l| &l.1) {
                Some(Err(e)) => {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                }
                Some(Ok(rows)) if rows.is_empty() => {
                    crate::ui::empty_state(ui, tr("You have no GPS traces on this server."));
                }
                Some(Ok(rows)) => {
                    let f = crate::i18n::Search::new(&self.filter);
                    let shown: Vec<&Row> = rows.iter().filter(|r| f.is_empty() || f.finds(&r.name) || f.finds(&r.description) || f.finds(&r.tags)).collect();
                    ui.label(crate::theme::hint(trf("{n} of {total}", &[("n", &shown.len()), ("total", &rows.len())])));
                    crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for r in shown {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.set_width(ui.available_width() - 90.0);
                                    ui.label(RichText::new(&r.name).strong());
                                    let seen = match r.visibility.as_str() {
                                        // TRANSLATORS: a GPS trace's visibility on OpenStreetMap.
                                        "private" => crate::i18n::trc("GPS trace", "Private"),
                                        "trackable" => crate::i18n::trc("GPS trace", "Trackable"),
                                        "public" => crate::i18n::trc("GPS trace", "Public"),
                                        "identifiable" => crate::i18n::trc("GPS trace", "Identifiable"),
                                        other => other,
                                    };
                                    let mut meta = vec![r.date.clone(), seen.to_string()];
                                    if !r.tags.is_empty() {
                                        meta.push(r.tags.clone());
                                    }
                                    ui.label(crate::theme::hint(meta.join(" · ")));
                                    if !r.description.is_empty() {
                                        ui.label(RichText::new(&r.description).size(crate::theme::size::SMALL));
                                    }
                                });
                                let b = ui.add_enabled(!r.pending, egui::Button::new(icons::with("map", tr("Open"))));
                                let b = if r.pending { b.on_disabled_hover_text(tr("The server is still processing it")) } else { b.on_hover_text(tr("Open it as a reference layer")) };
                                if b.clicked() {
                                    out.push(Out::Fetch(ActionCall::new("gpx.open", json!({ "id": r.id, "name": r.name, "account": a.user }))));
                                }
                            });
                            ui.separator();
                        }
                    });
                }
                None => {}
            }
        });
        self.open = open;
        out
    }
}
