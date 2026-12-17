use eframe::egui::{self, RichText};
use mapache_core::OsmId;
use mapache_io::history::Version;

use crate::i18n::{tr, trf};

#[derive(Default)]
pub struct HistoryWindow {
    pub shown: Option<(OsmId, Result<Vec<Version>, String>)>,
}

pub use mapache_core::timestamp::minutes as date;

impl HistoryWindow {
    pub fn ui(&mut self, ctx: &egui::Context, server: &mapache_io::osm_auth::Server) {
        let Some((id, result)) = &self.shown else { return };
        let mut open = true;
        let site = &server.web;
        let web = mapache_io::url::object_page(site, *id);
        let site_name = site.trim_start_matches("https://");
        crate::theme::window(ctx, "history", trf("History of {id}", &[("id", id)]), egui::Id::unique("history_window")).open(&mut open).default_size([460.0, 520.0]).collapsible(false).show(ctx, |ui| {
            crate::ui::web_link(ui, &trf("Open on {site}", &[("site", &site_name)]), &web);
            ui.add_space(crate::theme::space::S);
            let versions = match result {
                Ok(v) => v,
                Err(e) => {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                    return;
                }
            };
            crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for (i, v) in versions.iter().enumerate().rev() {
                    let prev = i.checked_sub(1).map(|j| &versions[j]);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::theme::strong(format!("v{}", v.version), crate::theme::size::SECTION));
                        ui.label(RichText::new(date(v.timestamp)).weak());
                        if v.user.is_empty() {
                            ui.label(RichText::new(tr("anonymous")).weak());
                        } else {
                            crate::theme::user_link(ui, site, &v.user);
                        }
                        crate::ui::web_link(ui, &trf("changeset {n}", &[("n", &v.changeset)]), mapache_io::url::changeset_page(site, v.changeset));
                    });
                    if !v.visible {
                        ui.label(RichText::new(tr("deleted")).color(crate::theme::error(ui)));
                        continue;
                    }
                    let Some(p) = prev else {
                        ui.label(RichText::new(crate::i18n::trn("created with {n} tag", "created with {n} tags", v.tags.len())).weak());
                        continue;
                    };
                    if !p.visible {
                        ui.label(RichText::new(tr("restored")).color(crate::theme::good(ui)));
                    }
                    let mut any = false;
                    for (k, val) in &v.tags {
                        match p.tags.get(k) {
                            None => {
                                ui.label(RichText::new(format!("+ {k}={val}")).monospace().color(crate::theme::good(ui)));
                                any = true;
                            }
                            Some(old) if old != val => {
                                ui.label(RichText::new(format!("~ {k}: {old} → {val}")).monospace().color(crate::theme::warning(ui)));
                                any = true;
                            }
                            _ => {}
                        }
                    }
                    for (k, old) in &p.tags {
                        if !v.tags.contains_key(k) {
                            ui.label(RichText::new(format!("− {k}={old}")).monospace().color(crate::theme::error(ui)));
                            any = true;
                        }
                    }
                    if p.geometry != v.geometry && p.visible {
                        let what = match id.kind {
                            mapache_core::OsmType::Node => "moved",
                            mapache_core::OsmType::Way => "nodes changed",
                            mapache_core::OsmType::Relation => "members changed",
                        };
                        ui.label(RichText::new(what).italics());
                        any = true;
                    }
                    if !any {
                        ui.label(RichText::new(tr("no visible change (e.g. a node of the way moved)")).weak());
                    }
                }
            });
        });
        if !open {
            self.shown = None;
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn dates() {
        assert_eq!(super::date(0), "1970-01-01 00:00");
        assert_eq!(super::date(1_709_648_400), "2024-03-05 14:20");
    }
}
