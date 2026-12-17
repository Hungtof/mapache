use std::path::PathBuf;

use eframe::egui;
use mapache_editor::config::{LastWork, Recent, RecentDownload};

use crate::autosave;
use crate::i18n::{tr, trf, trn, trnf};
use crate::{icons, theme};

pub enum StartOut {
    Recover,
    Discard,
    Open(PathBuf),
    Forget(PathBuf),
    ClearRecent,
    Download(RecentDownload),
    Resume,
    ShowAtStart(bool),
    Settings(&'static str),
    Url(String),
    App(&'static str),
}

pub struct StartState<'a> {
    pub version: String,
    pub new_version: Option<String>,
    pub available: Option<String>,
    pub updates_off: bool,
    pub dev_server: Option<String>,
    pub mode: Option<(String, String)>,
    pub recover: &'a mut Vec<(autosave::Found, bool)>,
    pub recent: &'a [Recent],
    pub downloads: &'a [RecentDownload],
    pub last: Option<&'a LastWork>,
    pub show_at_start: bool,
}

pub struct StartWindow {
    pub open: bool,
    pub tip: usize,
    logo: Option<egui::TextureHandle>,
}

impl StartWindow {
    pub fn new(open: bool, tip: usize) -> Self {
        StartWindow { open, tip, logo: None }
    }

    pub fn ui(&mut self, ctx: &egui::Context, st: StartState) -> Vec<StartOut> {
        let mut out = Vec::new();
        if !self.open {
            return out;
        }
        let mut open = true;
        theme::window(ctx, "map", tr("Welcome to Mapache"), egui::Id::unique("start_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(theme::ROW * 26.0)
            .show(ctx, |ui| {
                ui.set_width(theme::ROW * 26.0);
                let logo = self.logo.get_or_insert_with(|| ui.ctx().load_texture("start_logo", crate::icons::logo(96), egui::TextureOptions::LINEAR)).clone();
                header(ui, &st, &logo, &mut out);
                if !st.recover.is_empty() {
                    theme::group_gap(ui);
                    recover(ui, st.recover, &mut out);
                }
                if let Some(last) = st.last.filter(|l| !l.is_empty()) {
                    theme::group_gap(ui);
                    resume(ui, last, &mut out);
                }
                theme::group_gap(ui);
                ui.spacing_mut().item_spacing.x = theme::space::L * 2.0;
                let lists = ui.scope(|ui| {
                    ui.columns(2, |cols| {
                        for c in cols.iter_mut() {
                            c.spacing_mut().item_spacing.x = theme::space::M;
                        }
                        cols[0].with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| recent_files(ui, st.recent, &mut out));
                        cols[1].with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| recent_downloads(ui, st.downloads, &mut out));
                    });
                });
                let r = lists.response.rect;
                ui.painter().vline(r.center().x, r.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
                ui.spacing_mut().item_spacing.x = theme::space::M;
                ui.add_space(theme::space::L);
                self.tip_box(ui);
                theme::group_gap(ui);
                footer(ui, st.show_at_start, &mut out);
            });
        let started = out.iter().any(|o| matches!(o, StartOut::Recover | StartOut::Open(_) | StartOut::Download(_) | StartOut::Resume));
        if !open || started {
            self.open = false;
        }
        out
    }

    fn tip_box(&mut self, ui: &mut egui::Ui) {
        let frame = theme::block_frame(ui).inner_margin(theme::MARGIN);
        theme::block_in(ui, frame, |ui| {
            ui.horizontal(|ui| {
                ui.label(theme::strong(icons::with("lightbulb", tr("Tip")), theme::size::TITLE));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::icon_button(ui, "chevron-right").on_hover_text(tr("Next tip")).clicked() {
                        self.tip += 1;
                    }
                    if theme::icon_button(ui, "chevron-left").on_hover_text(tr("Previous tip")).clicked() {
                        self.tip = self.tip.checked_sub(1).unwrap_or(crate::tips::TIPS.len() - 1);
                    }
                });
            });
            ui.label(crate::tips::tip(self.tip));
        });
    }
}

fn header(ui: &mut egui::Ui, st: &StartState, logo: &egui::TextureHandle, out: &mut Vec<StartOut>) {
    let release = |v: &str| StartOut::Url(format!("https://github.com/oxcar/mapache/releases/tag/v{v}"));
    ui.horizontal(|ui| {
        ui.add(egui::Image::new(logo).fit_to_exact_size(egui::vec2(theme::ROW, theme::ROW)));
        ui.label(egui::RichText::new(&st.version).weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if let Some(v) = &st.available {
                if ui.link(icons::with("download", &trf("Mapache {version} is out", &[("version", v)]))).clicked() {
                    out.push(StartOut::Url(site_url()));
                }
            } else if let Some(v) = &st.new_version {
                if ui.link(icons::with("sparkles", &trf("What's new in {version}", &[("version", v)]))).clicked() {
                    out.push(release(v));
                }
            } else if st.updates_off && ui.link(tr("Tell me about new versions")).on_hover_text(tr("Settings → General → Updates")).clicked() {
                out.push(StartOut::Settings("general"));
            }
        });
    });
    if let Some((map, host)) = &st.mode {
        ui.add_space(theme::space::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(icons::with("map", &trf("In {map} mode, what you upload goes to {host}, a fictional world shared with other mappers, not to OpenStreetMap.", &[("map", map), ("host", host)]))).color(theme::warning(ui)));
            if ui.link(tr("Change")).clicked() {
                out.push(StartOut::Settings("services"));
            }
        });
    }
    if let Some(host) = &st.dev_server {
        ui.add_space(theme::space::S);
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(icons::with("flask-conical", &trf("Development server. What you upload goes to {host}", &[("host", host)]))).color(theme::warning(ui)));
            if ui.link(tr("Change")).clicked() {
                out.push(StartOut::Settings("services"));
            }
        });
    }
}

fn section(ui: &mut egui::Ui, icon: &str, title: &str) {
    ui.label(theme::strong(icons::with(icon, title), theme::size::TITLE));
    ui.add_space(theme::space::M);
}

fn recover(ui: &mut egui::Ui, list: &mut [(autosave::Found, bool)], out: &mut Vec<StartOut>) {
    crate::ui::alert_card(ui, crate::ui::Status::Warning, |ui| {
        section(ui, "life-buoy", tr("Recover unsaved edits"));
        ui.label(egui::RichText::new(tr("Mapache closed without saving these layers. Their last autosave can be reopened.")).weak());
        for (f, on) in list.iter_mut() {
            let source = f.meta.source.as_ref().and_then(|p| p.file_name()).map(|n| trf(" · from {file}", &[("file", &n.to_string_lossy())])).unwrap_or_default();
            ui.checkbox(on, trnf("{name} — {n} change, {ago}{source}", "{name} — {n} changes, {ago}{source}", f.meta.changes, &[("name", &f.meta.name), ("ago", &autosave::ago(f.meta.saved)), ("source", &source)]));
        }
        let any = list.iter().any(|(_, on)| *on);
        ui.horizontal(|ui| {
            if crate::ui::primary_button_if(ui, any, icons::with("rotate-ccw", tr("Recover"))).clicked() {
                out.push(StartOut::Recover);
            }
            if crate::ui::destructive_button_if(ui, any, icons::with("trash-2", tr("Discard"))).on_hover_text(tr("Delete the selected autosaves for good")).clicked() {
                out.push(StartOut::Discard);
            }
        });
    });
}

fn resume(ui: &mut egui::Ui, last: &LastWork, out: &mut Vec<StartOut>) {
    ui.horizontal(|ui| {
        let mut what = Vec::new();
        if !last.files.is_empty() {
            what.push(trn("{n} file", "{n} files", last.files.len()));
        }
        if !last.downloads.is_empty() {
            what.push(trn("{n} download", "{n} downloads", last.downloads.len()));
        }
        if crate::ui::primary_button(ui, icons::with("history", tr("Pick up where you left off"))).on_hover_text(tr("Open the files again and download the same areas again (fresh data), with the imagery and the view; edits left unsaved are offered above")).clicked() {
            out.push(StartOut::Resume);
        }
        ui.label(egui::RichText::new(what.join(" · ")).weak());
    });
}

fn file_icon(path: &std::path::Path) -> &'static str {
    let name = path.to_string_lossy().to_lowercase();
    if name.ends_with(".mapache") {
        "archive"
    } else if name.ends_with(".gpx") {
        "route"
    } else if [".geojson", ".json", ".kml", ".kmz", ".shp"].iter().any(|e| name.ends_with(e)) {
        "map"
    } else {
        "file"
    }
}

fn recent_files(ui: &mut egui::Ui, list: &[Recent], out: &mut Vec<StartOut>) {
    ui.horizontal(|ui| {
        ui.label(theme::strong(icons::with("clock", tr("Recent")), theme::size::TITLE));
        if !list.is_empty() {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.link(egui::RichText::new(tr("Clear")).small()).on_hover_text(tr("Empty the list (the files stay)")).clicked() {
                    out.push(StartOut::ClearRecent);
                }
            });
        }
    });
    ui.add_space(theme::space::M);
    if list.is_empty() {
        if ui.button(icons::with("folder-open", tr("Open…"))).clicked() {
            out.push(StartOut::App("app.open_dialog"));
        }
        return;
    }
    for r in list.iter().take(8) {
        let name = r.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let there = r.path.exists();
        list_row(
            ui,
            out,
            |ui, out| {
                if !there && theme::icon_button(ui, "x").on_hover_text(tr("Take it out of the list")).clicked() {
                    out.push(StartOut::Forget(r.path.clone()));
                }
                ui.label(egui::RichText::new(autosave::ago(r.at)).weak().small());
            },
            |ui, out| {
                let b = ui.add_enabled(there, egui::Button::new(icons::with(file_icon(&r.path), &name)).frame(false).truncate());
                let tip = if there { format!("{}\n{}", r.path.display(), autosave::ago(r.at)) } else { trf("{path} isn't there any more", &[("path", &r.path.display().to_string())]) };
                if b.on_hover_text(&tip).on_disabled_hover_text(&tip).clicked() {
                    out.push(StartOut::Open(r.path.clone()));
                }
            },
        );
    }
}

fn recent_downloads(ui: &mut egui::Ui, list: &[RecentDownload], out: &mut Vec<StartOut>) {
    ui.horizontal(|ui| {
        ui.label(theme::strong(icons::with("cloud-download", tr("Recent downloads")), theme::size::TITLE));
    });
    ui.add_space(theme::space::M);
    if list.is_empty() {
        if ui.button(icons::with("cloud-download", tr("Download Area…"))).clicked() {
            out.push(StartOut::App("app.download_area"));
        }
        return;
    }
    for d in list.iter().take(8) {
        let icon = if d.action == "osm.download_query" { "search" } else { "square-dashed" };
        list_row(
            ui,
            out,
            |ui, _| {
                ui.label(egui::RichText::new(autosave::ago(d.at)).weak().small());
            },
            |ui, out| {
                if ui.add(egui::Button::new(icons::with(icon, &d.label)).frame(false).truncate()).on_hover_text(tr("Download it again")).clicked() {
                    out.push(StartOut::Download(d.clone()));
                }
            },
        );
    }
}

fn list_row(ui: &mut egui::Ui, out: &mut Vec<StartOut>, right: impl FnOnce(&mut egui::Ui, &mut Vec<StartOut>), left: impl FnOnce(&mut egui::Ui, &mut Vec<StartOut>)) {
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            right(ui, out);
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| left(ui, out));
        });
    });
}

fn footer(ui: &mut egui::Ui, show: bool, out: &mut Vec<StartOut>) {
    ui.horizontal(|ui| {
        let mut on = show;
        if ui.checkbox(&mut on, tr("Show when Mapache opens")).on_hover_text(tr("Also in Settings → General → At start, and Help → Start Window")).changed() {
            out.push(StartOut::ShowAtStart(on));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.link(tr("Report a problem")).clicked() {
                out.push(StartOut::Url("https://github.com/oxcar/mapache/issues".into()));
            }
            ui.label(egui::RichText::new("·").weak());
            if ui.link(tr("User guide")).clicked() {
                out.push(StartOut::Url(guide_url("getting-started")));
            }
        });
    });
}

const SITE: &str = "https://oxcar.github.io/mapache/";

fn site_lang() -> &'static str {
    if crate::i18n::current() == "es" { "es" } else { "en" }
}

pub fn site_url() -> String {
    format!("{SITE}?lang={}", site_lang())
}

pub fn guide_url(page: &str) -> String {
    let lang = if site_lang() == "es" { "es/" } else { "" };
    format!("{SITE}guide/{lang}{page}")
}
