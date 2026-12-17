use eframe::egui::{self, text::LayoutJob, Color32, RichText, TextFormat};
use mapache_core::BBox;
use mapache_io::overpass::Count;

use crate::i18n::{tr, trf};
use crate::icons;
use crate::loader::Pending;
use crate::theme::space;

const OVERPASS_QL_DOCS: &str = "https://wiki.openstreetmap.org/wiki/Overpass_API/Overpass_QL";

const EXAMPLES: &[&str] = &["highway=bus_stop", "building -addr:housenumber", "amenity -name", "fixme | FIXME", "shop type:node"];

const RECENT: &str = "query.recent";
const SAVED: &str = "query.saved";
const MAX_RECENT: usize = 12;

#[derive(Default)]
pub struct QueryWindow {
    pub open: bool,
    pub text: String,
    new_layer: bool,
    focus: bool,
    saving: Option<String>,
    name_focus: bool,
    failed: Option<(String, String)>,
    counting: Option<(String, Pending<Result<Count, String>>)>,
    counted: Option<(String, Result<Count, String>)>,
}

pub struct Run {
    pub query: String,
    pub new_layer: bool,
}

impl QueryWindow {
    pub fn show(&mut self) {
        self.open = true;
        self.focus = true;
    }

    pub fn show_failed(&mut self, query: &str, why: &str) {
        self.text = query.to_string();
        self.failed = Some((query.to_string(), why.to_string()));
        self.show();
    }

    pub fn counting(&self) -> bool {
        self.open && self.counting.is_some()
    }

    pub fn ui(&mut self, ctx: &egui::Context, area: BBox, from_rectangle: bool, server: &Result<mapache_io::osm_auth::Server, String>) -> Option<Run> {
        if !self.open {
            return None;
        }
        let mut run = None;
        let mut open = true;
        if let Some((ql, p)) = &self.counting
            && let Some(r) = p.take()
        {
            self.counted = Some((ql.clone(), r));
            self.counting = None;
        }
        crate::theme::window(ctx, "search", tr("Download with a query"), egui::Id::unique("query_download_window")).open(&mut open).collapsible(false).default_width(820.0).min_width(crate::ui::width::MODAL_LG).show(ctx, |ui| {
            self.top_row(ui, &area, from_rectangle);
            ui.add_space(space::M);
            let is_ql = self.text.contains('\n') || mapache_io::overpass::looks_ql(self.text.trim());
            let failed = self.failed.as_ref().filter(|(t, _)| *t == self.text).map(|(_, e)| e.clone());
            let bad_line = failed.as_deref().and_then(error_line);
            let mut layouter = |ui: &egui::Ui, text: &dyn egui::TextBuffer, wrap: f32| {
                let mut job = if is_ql { ql_job(ui, text.as_str(), bad_line) } else { plain_job(ui, text.as_str()) };
                job.wrap.max_width = wrap;
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let r = ui.add(
                crate::ui::TextEdit::multiline(&mut self.text)
                    .font(egui::TextStyle::Monospace)
                    .desired_rows(if is_ql { 18 } else { 4 })
                    .desired_width(f32::INFINITY)
                    .hint_text("building -addr:housenumber")
                    .layouter(&mut layouter),
            );
            if std::mem::take(&mut self.focus) {
                r.request_focus();
            }
            ui.add_space(space::M);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = egui::vec2(space::S, space::S);
                ui.label(crate::theme::hint(tr("Examples:")));
                for ex in EXAMPLES {
                    if ui.small_button(RichText::new(*ex).monospace()).clicked() {
                        self.text = ex.to_string();
                    }
                }
                let from = match server {
                    Ok(s) => trf("Only matching objects come (with what they need), from {server}.", &[("server", &crate::servers::label(s))]),
                    Err(e) => crate::i18n::tr_msg(e),
                };
                crate::theme::info(ui, format!("{} {from}", tr("Search syntax (key, key=value, -key, key~text, type:way, a | b) or Overpass QL, where {{bbox}} is the area and overpass-turbo's {{center}} and {{geocodeArea:…}} work too.")));
            });
            let text_ql = mapache_io::overpass::ql_text(&self.text);
            ui.add_space(space::S);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = space::L;
                if ui.link(icons::with("circle-help", tr("Tag query reference"))).clicked() {
                    crate::query_help::request(ui.ctx());
                }
                crate::ui::web_link(ui, tr("Overpass QL reference"), OVERPASS_QL_DOCS).on_hover_text(OVERPASS_QL_DOCS);
                if let Ok(q) = &text_ql {
                    let url = turbo_url(q, &area);
                    crate::ui::web_link(ui, tr("Open in overpass-turbo"), &url).on_hover_text(tr("See the query on a map, to work on it"));
                }
            });
            let ql = if self.text.trim().is_empty() { Err(String::new()) } else { mapache_io::overpass::ql_for(&self.text, &area) };
            if let (false, Ok(text)) = (is_ql, text_ql) {
                ui.add_space(space::L);
                let mut edit = false;
                let shown = crate::theme::collapsible_with(ui, "query.ql", tr("Overpass QL"), None, false, |ui| {
                    edit = ui.button(icons::with("pencil", tr("Edit as Overpass QL"))).clicked();
                });
                if shown {
                    ui.add_space(space::S);
                    crate::theme::header_card(ui, |ui| ui.add(egui::Label::new(RichText::new(&text).monospace()).selectable(true)));
                }
                if edit {
                    self.text = text;
                    self.focus = true;
                }
            }
            self.messages(ui, &ql, failed.as_deref(), &area);
            ui.add_space(space::XL);
            ui.checkbox(&mut self.new_layer, tr("Into a new layer"));
            let cancel = crate::theme::dialog_buttons(
                ui,
                |ui| ui.button(tr("Cancel")).clicked(),
                |ui| {
                    if crate::ui::submit_button(ui, ql.is_ok(), icons::with("cloud-download", tr("Download")), &r) {
                        remember_recent(&self.text);
                        run = Some(Run { query: self.text.clone(), new_layer: self.new_layer });
                    }
                    let busy = self.counting.is_some();
                    let endpoint = server.as_ref().ok().and_then(|s| s.overpass());
                    if let Ok(q) = &ql
                        && let Some(endpoint) = endpoint
                        && ui.add_enabled(!busy, egui::Button::new(icons::with("sigma", tr("Count")))).on_hover_text(tr("How many objects it would bring, without downloading them")).clicked()
                    {
                        let (q2, ctx) = (q.clone(), ui.ctx().clone());
                        self.counting = Some((q.clone(), Pending::spawn(&ctx, move || mapache_io::overpass::count(&endpoint, &q2, &mapache_io::Progress::new(0)))));
                    }
                },
            );
            if cancel {
                self.open = false;
            }
        });
        if self.counting.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        if !open || run.is_some() {
            self.open = false;
            self.saving = None;
        }
        run
    }

    fn top_row(&mut self, ui: &mut egui::Ui, area: &BBox, from_rectangle: bool) {
        let size = mapache_core::measure::format_box(area);
        let where_ = if from_rectangle { trf("In the download rectangle ({size})", &[("size", &size)]) } else { trf("In the visible map ({size})", &[("size", &size)]) };
        let recent: Vec<String> = crate::theme::pref(RECENT).unwrap_or_default();
        let mut saved: Vec<(String, String)> = crate::theme::pref(SAVED).unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(icons::with("square-dashed", &where_));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                crate::ui::menu_with(ui, egui::Button::new(icons::with("bookmark", tr("Saved"))), true, |ui| {
                    let mut gone = None;
                    for (i, (name, query)) in saved.iter().enumerate() {
                        ui.horizontal(|ui| {
                            if ui.small_button(icons::icon("trash-2")).on_hover_text(tr("Forget this query")).clicked() {
                                gone = Some(i);
                            }
                            if ui.selectable_label(false, name).on_hover_text(RichText::new(query).monospace()).clicked() {
                                self.text = query.clone();
                                self.focus = true;
                                ui.close();
                            }
                        });
                    }
                    if let Some(i) = gone {
                        saved.remove(i);
                        crate::theme::set_pref(SAVED, &saved);
                    }
                    if !saved.is_empty() {
                        ui.separator();
                    }
                    let can = !self.text.trim().is_empty();
                    if ui.add_enabled(can, egui::Button::new(icons::with("bookmark-plus", tr("Save this query…"))).frame(false)).clicked() {
                        self.saving = Some(default_name(&self.text));
                        self.name_focus = true;
                        ui.close();
                    }
                });
                ui.add_enabled_ui(!recent.is_empty(), |ui| {
                    let (picked, r) = crate::ui::recent_menu(ui, &recent, true);
                    r.on_disabled_hover_text(tr("Queries you run appear here"));
                    if let Some(i) = picked {
                        self.text = recent[i].clone();
                        self.focus = true;
                    }
                });
            });
        });
        if let Some(name) = &mut self.saving {
            ui.add_space(space::S);
            let mut done = None;
            ui.horizontal(|ui| {
                ui.label(tr("Save as"));
                let r = ui.add(crate::ui::TextEdit::singleline(name).desired_width(ui.available_width() - crate::theme::ROW * 8.0));
                if std::mem::take(&mut self.name_focus) {
                    r.request_focus();
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let escape = ui.input(|i| i.key_pressed(egui::Key::Escape));
                if ui.button(tr("Cancel")).clicked() || escape {
                    done = Some(false);
                }
                if ui.add_enabled(!name.trim().is_empty(), egui::Button::new(tr("Save"))).clicked() || enter && !name.trim().is_empty() {
                    done = Some(true);
                }
            });
            match done {
                Some(true) => {
                    let name = name.trim().to_string();
                    saved.retain(|(n, _)| *n != name);
                    saved.push((name, self.text.clone()));
                    crate::theme::set_pref(SAVED, &saved);
                    self.saving = None;
                }
                Some(false) => self.saving = None,
                None => {}
            }
        }
    }

    fn messages(&self, ui: &mut egui::Ui, ql: &Result<String, String>, failed: Option<&str>, area: &BBox) {
        let error = ql.as_ref().err().filter(|e| !e.is_empty());
        let large = (area.max.lat() - area.min.lat()) * (area.max.lon() - area.min.lon()) > 1.0;
        let current = ql.as_ref().ok();
        let counting = self.counting.as_ref().is_some_and(|(q, _)| Some(q) == current);
        let counted = self.counted.as_ref().filter(|(q, _)| Some(q) == current).map(|(_, r)| r);
        if error.is_none() && failed.is_none() && !large && !counting && counted.is_none() {
            return;
        }
        ui.add_space(space::L);
        ui.spacing_mut().item_spacing.y = space::S;
        if let Some(e) = error.map(String::as_str).or(failed) {
            crate::ui::notice_raw(ui, crate::ui::Status::Error, &crate::i18n::tr_msg(e));
        }
        if large {
            crate::ui::notice_raw(ui, crate::ui::Status::Warning, tr("A large area, so the query may take long or time out. Count first to see how much it brings."));
        }
        if counting {
            crate::ui::loading_row(ui, tr("Counting…"));
        }
        match counted {
            Some(Ok(c)) if c.total() == 0 => {
                crate::ui::notice_raw(ui, crate::ui::Status::Warning, tr("Nothing matches the query in this area"));
            }
            Some(Ok(c)) => {
                let text = format!("{} ({}, {}, {})", crate::i18n::trn("{n} object", "{n} objects", c.total() as usize), crate::i18n::trn("{n} node", "{n} nodes", c.nodes as usize), crate::i18n::trn("{n} way", "{n} ways", c.ways as usize), crate::i18n::trn("{n} relation", "{n} relations", c.relations as usize));
                ui.label(icons::with("sigma", &text));
            }
            Some(Err(e)) => {
                crate::ui::notice_raw(ui, crate::ui::Status::Error, &crate::i18n::tr_msg(e));
            }
            None => {}
        }
    }
}

fn remember_recent(query: &str) {
    let q = query.trim().to_string();
    let mut recent: Vec<String> = crate::theme::pref(RECENT).unwrap_or_default();
    recent.retain(|r| *r != q);
    recent.insert(0, q);
    recent.truncate(MAX_RECENT);
    crate::theme::set_pref(RECENT, &recent);
}

fn default_name(query: &str) -> String {
    let line = query.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('[') && !l.chars().all(|c| "();".contains(c))).unwrap_or(query.trim());
    line.chars().take(40).collect()
}

fn error_line(e: &str) -> Option<usize> {
    let rest = &e[e.find("line ")? + 5..];
    rest[..rest.find(':')?].trim().parse().ok()
}

fn turbo_url(ql: &str, area: &BBox) -> String {
    let c = area.center();
    let width = (area.max.lon() - area.min.lon()).max(1e-6);
    let zoom = (360.0 / width).log2().round().clamp(1.0, 19.0) + 1.0;
    format!("https://overpass-turbo.eu/?Q={}&C={:.5};{:.5};{zoom:.0}", mapache_io::url::encode(ql), c.lat(), c.lon())
}

fn mono(ui: &egui::Ui) -> egui::FontId {
    egui::TextStyle::Monospace.resolve(ui.style())
}

fn plain_job(ui: &egui::Ui, text: &str) -> LayoutJob {
    LayoutJob::simple(text.to_string(), mono(ui), ui.visuals().text_color(), f32::INFINITY)
}

fn ql_job(ui: &egui::Ui, text: &str, bad: Option<usize>) -> LayoutJob {
    const WORDS: &[&str] = &[
        "node", "way", "rel", "relation", "nwr", "nw", "nr", "wr", "area", "out", "meta", "body", "skel", "ids", "tags", "geom", "center", "bb", "qt", "asc", "count", "timeout", "maxsize", "bbox", "date",
        "diff", "adiff", "is_in", "foreach", "if", "around", "poly", "newer", "changed", "user", "uid", "id", "pivot", "convert", "make", "retro", "complete", "for", "timeline", "local", "xml", "json", "csv",
    ];
    let v = ui.visuals();
    let (base, word, string, shortcut, comment) = (v.text_color(), v.hyperlink_color, crate::theme::good(ui), crate::theme::warning(ui), v.weak_text_color());
    let red = crate::theme::error(ui).gamma_multiply(0.25);
    let font = mono(ui);
    let mut job = LayoutJob::default();
    let mut line = 1;
    let mut push = |job: &mut LayoutJob, piece: &str, color: Color32| {
        for part in piece.split_inclusive('\n') {
            let background = if Some(line) == bad { red } else { Color32::TRANSPARENT };
            job.append(part, 0.0, TextFormat { font_id: font.clone(), color, background, ..Default::default() });
            if part.ends_with('\n') {
                line += 1;
            }
        }
    };
    let mut rest = text;
    while !rest.is_empty() {
        let end_of = |s: &str, close: &str, skip: usize| s[skip..].find(close).map_or(s.len(), |i| skip + i + close.len());
        let (len, color) = if rest.starts_with("//") {
            (rest.find('\n').unwrap_or(rest.len()), comment)
        } else if rest.starts_with("/*") {
            (end_of(rest, "*/", 2), comment)
        } else if rest.starts_with("{{") {
            (end_of(rest, "}}", 2), shortcut)
        } else if let Some(q) = rest.chars().next().filter(|c| *c == '"' || *c == '\'') {
            let mut len = rest.len();
            let mut escaped = false;
            for (i, c) in rest.char_indices().skip(1) {
                match c {
                    '\\' if !escaped => escaped = true,
                    '\n' => {
                        len = i;
                        break;
                    }
                    c if c == q && !escaped => {
                        len = i + 1;
                        break;
                    }
                    _ => escaped = false,
                }
            }
            (len, string)
        } else if rest.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            let len = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(rest.len());
            (len, if WORDS.contains(&&rest[..len]) { word } else { base })
        } else {
            (rest.chars().next().map_or(1, char::len_utf8), base)
        };
        push(&mut job, &rest[..len], color);
        rest = &rest[len..];
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overpass_errors_name_their_line() {
        assert_eq!(error_line("Overpass rejected the query: line 3: parse error: Unknown type \"nod\""), Some(3));
        assert_eq!(error_line("Overpass is busy"), None);
    }

    #[test]
    fn a_saved_query_is_named_after_its_first_statement() {
        assert_eq!(default_name("[out:xml][timeout:120];\n(\n  nwr[\"shop\"]({{bbox}});\n);\nout meta;"), "nwr[\"shop\"]({{bbox}});");
        assert_eq!(default_name("amenity=cafe"), "amenity=cafe");
    }

    #[test]
    fn turbo_gets_the_query_and_the_place() {
        let url = turbo_url("node({{bbox}});out;", &BBox::from_degrees(19.40, -99.15, 19.45, -99.10));
        assert!(url.starts_with("https://overpass-turbo.eu/?Q=node%28%7B%7Bbbox%7D%7D%29%3Bout%3B&C=19.42500;-99.12500;"), "{url}");
    }
}
