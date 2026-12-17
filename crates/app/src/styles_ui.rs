use eframe::egui::{self, RichText};
use mapache_io::styles::CatalogEntry;

use crate::i18n::tr;
use crate::icons;

enum State {
    Idle,
    Loading(crate::loader::Pending<Result<Vec<CatalogEntry>, String>>),
    Ready(Vec<CatalogEntry>),
    Failed(String),
}

pub struct StyleCatalog {
    pub open: bool,
    state: State,
    search: String,
}

impl Default for StyleCatalog {
    fn default() -> Self {
        StyleCatalog { open: false, state: State::Idle, search: String::new() }
    }
}

impl StyleCatalog {
    pub fn show(&mut self, ctx: &egui::Context) {
        self.open = true;
        if matches!(self.state, State::Idle | State::Failed(_)) {
            self.state = State::Loading(crate::loader::Pending::spawn(ctx, mapache_io::styles::fetch_catalog));
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, installed: &[String], busy: bool) -> Option<CatalogEntry> {
        if !self.open {
            return None;
        }
        if let State::Loading(rx) = &self.state
            && let Some(r) = rx.take()
        {
            self.state = match r {
                Ok(list) => State::Ready(list),
                Err(e) => State::Failed(e),
            };
        }
        let lang = crate::i18n::current();
        let mut pick = None;
        let mut open = true;
        crate::theme::window(ctx, "palette", tr("JOSM map styles"), egui::Id::unique("style_catalog")).open(&mut open).collapsible(false).default_size([560.0, 520.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                crate::ui::search_field(ui, &mut self.search, tr("Find a style"), ui.available_width() - crate::ui::ROW);
                crate::theme::info(ui, tr("Map paint styles from JOSM's list, drawn over the map style. Each has its author's license; they are downloaded on request. Rules Mapache can't draw yet are left out."));
            });
            match &self.state {
                State::Idle | State::Loading(_) => {
                    crate::ui::loading_row(ui, tr("Getting JOSM's list…"));
                }
                State::Failed(e) => {
                    crate::ui::notice(ui, crate::ui::Status::Error, e);
                }
                State::Ready(list) => {
                    let q = crate::i18n::Search::new(&self.search);
                    let shown: Vec<&CatalogEntry> = list
                        .iter()
                        .filter(|e| q.finds(e.title(lang)) || q.finds(e.get_in("description", lang).unwrap_or("")))
                        .collect();
                    ui.label(crate::theme::hint(crate::i18n::trn("{n} style", "{n} styles", shown.len())));
                    crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        for e in shown {
                            ui.horizontal(|ui| {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                    if installed.contains(&e.id()) {
                                        ui.label(crate::theme::hint(tr("Installed")));
                                    } else if ui.add_enabled(!busy, egui::Button::new(icons::with("download", tr("Install")))).clicked() {
                                        pick = Some(e.clone());
                                    }
                                    ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                                        ui.label(RichText::new(e.title(lang)).strong());
                                        if let Some(d) = e.get_in("description", lang) {
                                            ui.label(crate::theme::hint(d));
                                        }
                                        let by = [e.get("author"), e.get("version")].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                                        if !by.is_empty() {
                                            ui.label(crate::theme::hint(by));
                                        }
                                    });
                                });
                            });
                            ui.separator();
                        }
                    });
                }
            }
        });
        if !open {
            self.open = false;
        }
        pick
    }
}
