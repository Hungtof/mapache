use eframe::egui::{self, Color32, RichText, Vec2};
use mapache_core::{Changes, Prim};
use mapache_editor::review::{ChangeItem, ChangeKind, Review};
use mapache_editor::{ActionCall, Editor};
use mapache_io::upload_limit::Allowance;
use mapache_validator::Severity;
use serde_json::json;

use crate::icons;
use crate::i18n::{tr, trf, trn, trnf};

pub const MANY_AT_ONCE: usize = 10;

pub const CODE_OF_CONDUCT: &str = "https://wiki.openstreetmap.org/wiki/Automated_Edits_code_of_conduct";

pub fn automated_edit_hint(ui: &mut egui::Ui) {
    ui.horizontal_wrapped(|ui| {
        crate::ui::notice_raw(ui, crate::ui::Status::Warning, tr("Changing many objects at once is an automated edit, so OpenStreetMap expects it documented and agreed first."));
        crate::ui::web_link(ui, tr("Automated Edits code of conduct"), CODE_OF_CONDUCT).on_hover_text(CODE_OF_CONDUCT);
    });
}

fn over_limit(a: &Allowance, n: usize, now: i64) -> Option<(String, Option<String>)> {
    let left = a.left(now);
    if n <= left {
        return None;
    }
    let what = if left >= mapache_io::upload::PART {
        trf("This account can send about {left} more changes this hour, and there are {n}. The upload would stop partway and leave the map half edited until you send the rest.", &[("left", &left), ("n", &n)])
    } else {
        trnf("This account can send about {left} more changes this hour, and there is {n}. The server would refuse the upload.", "This account can send about {left} more changes this hour, and there are {n}. The server would refuse the upload.", n, &[("left", &left)])
    };
    let when = match a.wait(n, now) {
        Some(secs) => {
            let hours = (secs.max(1) as usize).div_ceil(3600);
            Some(if hours < 48 { trn("They will fit in about {n} hour.", "They will fit in about {n} hours.", hours) } else { trn("They will fit in about {n} day.", "They will fit in about {n} days.", hours.div_ceil(24)) })
        }
        None if a.is_new() => Some(tr("The limit is low for new accounts. It starts growing with your first upload.").to_string()),
        None => None,
    };
    Some((what, when))
}

fn automatic_steps(h: &mapache_core::History) -> String {
    const SHOWN: usize = 3;
    let mut what: Vec<String> = h.agents().into_iter().map(str::to_string).collect();
    for name in h.mechanical_names() {
        let name = crate::i18n::tr_msg(name);
        if !what.contains(&name) {
            what.push(name);
        }
    }
    let more = what.len() > SHOWN;
    what.truncate(SHOWN);
    if more {
        what.push("…".into());
    }
    what.join(", ")
}

fn says_mechanical(extra: &[(String, String)]) -> bool {
    extra.iter().any(|(k, v)| matches!(k.trim(), "mechanical" | "bot") && !v.trim().is_empty())
}

fn mark_mechanical(extra: &mut Vec<(String, String)>) -> Option<usize> {
    match extra.iter_mut().find(|(k, _)| k.trim() == "mechanical") {
        Some((_, v)) => *v = "yes".into(),
        None => extra.push(("mechanical".into(), "yes".into())),
    }
    let i = match extra.iter().position(|(k, _)| k.trim() == "description") {
        Some(i) => i,
        None => {
            extra.push(("description".into(), String::new()));
            extra.len() - 1
        }
    };
    extra[i].1.trim().is_empty().then_some(i)
}

pub const CREATED: Color32 = crate::theme::GOOD;
pub const MODIFIED: Color32 = crate::theme::WARNING;
pub const DELETED: Color32 = crate::theme::ERROR;

pub fn ink(ui: &egui::Ui, c: Color32) -> Color32 {
    match c {
        CREATED => crate::theme::good(ui),
        MODIFIED => crate::theme::warning(ui),
        DELETED => crate::theme::error(ui),
        other => other,
    }
}

fn section_rule(ui: &mut egui::Ui) {
    ui.add(egui::Separator::default().horizontal().spacing(crate::theme::space::L));
}

fn in_source(source: &str, name: &str) -> bool {
    source.split(';').any(|s| s.trim().eq_ignore_ascii_case(name))
}

fn add_source(source: &mut String, name: &str) {
    if in_source(source, name) {
        return;
    }
    let kept = source.trim().trim_end_matches(';').trim_end().to_string();
    *source = if kept.is_empty() { name.to_string() } else { format!("{kept}; {name}") };
}

pub fn kind_color(k: ChangeKind) -> Color32 {
    match k {
        ChangeKind::Created => CREATED,
        ChangeKind::Modified => MODIFIED,
        ChangeKind::Deleted => DELETED,
    }
}

#[derive(Default)]
pub struct ReviewPanel {
    pub open: bool,
    comment: String,
    comment_edited: bool,
    source: String,
    review_requested: bool,
    extra_tags: Vec<(String, String)>,
    focus_tag: Option<usize>,
    foot: f32,
    filter: Option<ChangeKind>,
    key: Option<(u64, u64)>,
    review: Review,
    pub changes: Changes,
    automatic: usize,
    pub last_changesets: Vec<(u64, String)>,
    pub upload_into: Option<u64>,
    pub upload_as: Option<String>,
    keep_open: bool,
}

pub enum Out {
    Call(ActionCall),
    App(&'static str),
    Zoom(mapache_core::BBox),
    Hover(Prim),
    UndoAgent(usize),
}

pub(crate) fn account_picker(ui: &mut egui::Ui, id: &str, label: &str, names: &[&str], default: Option<usize>, chosen: &mut Option<String>) -> bool {
    let current: Option<&str> = names.iter().copied().find(|n| chosen.as_deref() == Some(*n)).or(default.and_then(|d| names.get(d).copied()));
    let mut changed = false;
    ui.label(label);
    egui::ComboBox::from_id_salt(id).selected_text(current.map(str::to_string).unwrap_or_else(|| tr("Pick an account").to_string())).show_ui(ui, |ui| {
        for (i, name) in names.iter().enumerate() {
            let text = if Some(i) == default { trf("{user} (default)", &[("user", name)]) } else { name.to_string() };
            if ui.selectable_label(Some(*name) == current, text).clicked() && Some(*name) != current {
                *chosen = (Some(i) != default).then(|| name.to_string());
                changed = true;
            }
        }
    });
    changed
}

pub(crate) fn offers_pick(names: &[&str], default: Option<usize>) -> bool {
    names.len() > 1 || (default.is_none() && !names.is_empty())
}

pub struct AccountView<'a> {
    pub server: &'a str,
    pub web: &'a str,
    pub live: bool,
    pub real: bool,
    pub user: Option<&'a str>,
    pub accounts: Vec<&'a str>,
    pub default: Option<usize>,
    pub can_sign_in: bool,
    pub busy: bool,
    pub blocker: Option<String>,
    pub can_match: Option<String>,
    pub imagery_used: &'a [String],
    pub open_changesets: Vec<(u64, String, usize)>,
    pub allowance: Option<Allowance>,
    pub recent_comments: &'a [String],
    pub recent_sources: &'a [String],
    pub recent_tags: &'a [String],
}

impl ReviewPanel {
    pub fn open(&mut self) {
        self.open = true;
        self.key = None;
    }

    pub fn close(&mut self) {
        self.open = false;
        self.changes = Changes::default();
        self.key = None;
    }

    pub fn refresh(&mut self, editor: &Editor) -> bool {
        let Some(l) = editor.layer() else {
            let had = self.key.take().is_some();
            self.review = Review::default();
            self.changes = Changes::default();
            self.automatic = 0;
            return had;
        };
        let key = (l.uid, l.ds.generation());
        if self.key == Some(key) {
            return false;
        }
        self.key = Some(key);
        self.changes = l.ds.changes();
        self.review = mapache_editor::review::review(&l.ds, &editor.presets, &self.changes);
        self.automatic = mapache_editor::review::listed_among(&l.ds, &self.changes, &l.history.touched_automatically());
        if !self.comment_edited {
            self.comment = self.review.comment.clone();
        }
        true
    }

    pub fn comment(&self) -> &str {
        self.comment.trim()
    }

    pub fn source(&self) -> &str {
        self.source.trim()
    }

    pub fn review_requested(&self) -> bool {
        self.review_requested
    }

    pub fn extra_tags(&self) -> &[(String, String)] {
        &self.extra_tags
    }

    pub fn comment_written(&self) -> bool {
        self.comment_edited
    }

    pub fn keep_open(&self) -> bool {
        self.keep_open
    }

    fn changeset_tags(&mut self, ui: &mut egui::Ui, recent: &[String]) {
        crate::theme::section_title(ui, tr("Tags"), Some(self.extra_tags.len() + 2), |_| {});
        ui.scope(|ui| self.changeset_tag_rows(ui, recent));
    }

    fn changeset_tag_rows(&mut self, ui: &mut egui::Ui, recent: &[String]) {
        let made = mapache_io::upload::default_tags(&self.comment, &self.source, self.review_requested);
        let mono = egui::TextStyle::Monospace;
        let gap = crate::theme::space::S;
        let bin = crate::theme::ROW;
        let full = ui.available_width();
        let key_w = (full * 0.34).max(90.0);
        let val_w = (full - key_w - bin - 2.0 * gap).max(60.0);
        ui.spacing_mut().item_spacing = egui::vec2(gap, crate::theme::space::XS);
        for (k, v) in &made {
            let overridden = self.extra_tags.iter().any(|(ek, ev)| ek.trim() == k && !ev.trim().is_empty());
            let text = |s: &str| {
                let t = RichText::new(s).monospace().weak();
                if overridden { t.strikethrough() } else { t }
            };
            let cell = |ui: &mut egui::Ui, w: f32, t: RichText, tip: &str| {
                ui.allocate_ui_with_layout(egui::vec2(w, crate::theme::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_min_width(w);
                    ui.add_space(crate::theme::space::S);
                    ui.add(egui::Label::new(t).truncate()).on_hover_text(tip);
                });
            };
            ui.horizontal(|ui| {
                cell(ui, key_w, text(k), tr("Set by the fields above"));
                cell(ui, val_w, text(v), v);
            });
        }
        let mut remove = None;
        for (i, (k, v)) in self.extra_tags.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add_sized([key_w, crate::theme::ROW], crate::ui::TextEdit::singleline(k).font(mono.clone()).hint_text(tr("key")));
                let hint = if k.trim() == "description" { tr("link to where it's documented") } else { tr("value") };
                let r = ui.add_sized([val_w, crate::theme::ROW], crate::ui::TextEdit::singleline(v).font(mono.clone()).hint_text(hint));
                if self.focus_tag == Some(i) {
                    r.request_focus();
                    self.focus_tag = None;
                }
                if ui.add_sized([bin, crate::theme::ROW], egui::Button::new(icons::icon("trash-2")).frame(false)).on_hover_text(tr("Remove this tag")).clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.extra_tags.remove(i);
            self.focus_tag = None;
        }
        ui.add_space(crate::theme::space::S);
        ui.horizontal(|ui| {
            if ui.small_button(icons::with("plus", tr("Add a tag"))).on_hover_text(tr("hashtags, locale, imagery_used… (one with the same key as above replaces it)")).clicked() {
                self.extra_tags.push((String::new(), String::new()));
            }
            if !recent.is_empty()
                && let (Some(i), _) = crate::ui::recent_menu(ui, recent, true, true)
                && let Some((k, v)) = recent[i].split_once('=')
            {
                match self.extra_tags.iter_mut().find(|(ek, _)| ek.trim() == k) {
                    Some(row) => row.1 = v.to_string(),
                    None => self.extra_tags.push((k.to_string(), v.to_string())),
                }
            }
        });
    }

    pub fn set_hints(&mut self, comment: Option<String>) {
        if let Some(c) = comment {
            self.comment = c;
            self.comment_edited = true;
        }
    }

    pub fn uploaded(&mut self) {
        self.comment_edited = false;
        self.key = None;
    }

    fn account_ui(&mut self, ui: &mut egui::Ui, acc: &AccountView, out: &mut Vec<Out>) {
        egui::Frame::group(ui.style()).inner_margin(crate::theme::space::M).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::icon(crate::servers::icon(&mapache_io::osm_auth::Server::by_web(acc.web)))));
                ui.label(tr(acc.server));
            });
            if offers_pick(&acc.accounts, acc.default) {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icons::icon("user")));
                    // TRANSLATORS: the account a changeset is uploaded as.
                    if account_picker(ui, "upload_as", tr("Upload as"), &acc.accounts, acc.default, &mut self.upload_as) {
                        self.upload_into = None;
                    }
                });
            }
            match acc.user {
                Some(_) if offers_pick(&acc.accounts, acc.default) => {}
                Some(u) => {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icons::icon("user")));
                        crate::theme::user_link(ui, acc.web, u);
                    });
                }
                None if !acc.can_sign_in => {
                    ui.label(crate::theme::hint(tr("This build can't sign in to this server, as it was built without an app registration there.")));
                }
                None => {
                    ui.horizontal(|ui| {
                        if ui.add_enabled(!acc.busy, egui::Button::new(icons::with("log-in", tr("Sign in…")))).on_hover_text(tr("Opens the server's sign-in page in your browser")).clicked() {
                            out.push(Out::App("app.sign_in"));
                        }
                    });
                }
            }
        });
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, editor: &Editor, acc: &AccountView) -> Vec<Out> {
        let mut out = Vec::new();
        let Some(l) = editor.layer() else {
            crate::ui::empty_state(ui, tr("No data layer"));
            return out;
        };
        let (c, m, d) = self.review.counts;
        if c + m + d == 0 && !self.last_changesets.is_empty() {
            ui.label(RichText::new(icons::with("circle-check", tr("Uploaded"))).color(ink(ui, CREATED)));
            for (id, url) in &self.last_changesets {
                crate::ui::web_link(ui, &trf("Changeset {id}", &[("id", id)]), url);
            }
            if let Some((task, _)) = editor.task_check() {
                ui.add_space(crate::theme::space::S);
                ui.label(crate::theme::hint(tr("Done with the task? Mark it as mapped in the Tasking Manager.")));
                task_row(ui, &l.ds, &task, &[], &mut out);
            }
            ui.add_space(crate::theme::space::M);
        }
        if c + m + d == 0 {
            ui.label(RichText::new(tr("This layer has no changes to upload.")).weak());
            if crate::theme::dialog_buttons(ui, |ui| ui.button(tr("Close")).clicked(), |_| {}) {
                out.push(Out::App("app.review_close"));
            }
            return out;
        }

        let issues = editor.issues();
        let errors = issues.iter().filter(|i| i.severity == Severity::Error).count();
        let warnings = issues.iter().filter(|i| i.severity == Severity::Warning).count();

        let h = (ui.available_height() - self.foot).max(120.0);
        let left_w = (ui.available_width() * 0.5).clamp(300.0, 460.0);
        ui.allocate_ui(Vec2::new(ui.available_width(), h), |ui| ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(left_w, h), egui::Layout::top_down(egui::Align::Min), |ui| {
                crate::ui::Scroll::vertical().id_salt("review_summary").auto_shrink([false, false]).show(ui, |ui| {
                    kind_filters(ui, self.review.listed(), &mut self.filter);
                    ui.add_space(crate::theme::space::M);

                    if !editor.conflicts.is_empty() {
                        conflicts_ui(ui, editor, &mut out);
                        ui.add_space(crate::theme::space::M);
                    }

                    let (icon, color, text) = if errors > 0 {
                        ("circle-x", DELETED, trn("{n} error must be fixed before uploading", "{n} errors must be fixed before uploading", errors))
                    } else if warnings > 0 {
                        ("triangle-alert", MODIFIED, trn("{n} warning worth a look", "{n} warnings worth a look", warnings))
                    } else {
                        ("circle-check", CREATED, tr("No problems found").to_string())
                    };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(icons::with(icon, &text)).color(ink(ui, color)));
                        if errors + warnings > 0 && ui.small_button(tr("Show")).clicked() {
                            out.push(Out::App("ui.show_issues"));
                        }
                    });
                    ui.add_space(crate::theme::space::M);

                    if let Some((task, outside)) = editor.task_check() {
                        task_row(ui, &l.ds, &task, &outside, &mut out);
                        ui.add_space(crate::theme::space::M);
                    }

                    crate::theme::section_title(ui, tr("Comment"), None, |_| {});
                    let r = ui.add(
                        crate::ui::TextEdit::multiline(&mut self.comment)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .hint_text(tr("Describe what you changed and why")),
                    );
                    if r.changed() {
                        self.comment_edited = true;
                    }
                    ui.horizontal(|ui| {
                        let n = self.comment.chars().count();
                        ui.label(crate::theme::hint(format!("{n}/255")).color(if n > 255 { crate::theme::error(ui) } else { ui.visuals().weak_text_color() }));
                        if self.comment_edited && ui.small_button(tr("Use suggestion")).clicked() {
                            self.comment = self.review.comment.clone();
                            self.comment_edited = false;
                        }
                        if !acc.recent_comments.is_empty()
                            && let (Some(i), _) = crate::ui::recent_menu(ui, acc.recent_comments, false, true)
                        {
                            self.comment = acc.recent_comments[i].clone();
                            self.comment_edited = true;
                        }
                    });
                    let agents = l.history.agents().join(", ");
                    if !agents.is_empty() && !self.comment.contains(&agents) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(crate::theme::hint(icons::with("bot", &trf("An AI agent ({agents}) made some of these changes, and other mappers may want to know.", &[("agents", &agents)]))));
                            if ui.small_button(tr("Say so in the comment")).clicked() {
                                let sep = if self.comment.trim().is_empty() { "" } else { " " };
                                self.comment = format!("{}{sep}{}", self.comment.trim_end(), trf("(with help from {agents})", &[("agents", &agents)]));
                                self.comment_edited = true;
                            }
                        });
                    }
                    if self.automatic >= MANY_AT_ONCE && !says_mechanical(&self.extra_tags) {
                        ui.horizontal_wrapped(|ui| {
                            crate::ui::notice_raw(ui, crate::ui::Status::Warning, &crate::i18n::trnf("{n} object was changed automatically ({what}). Unless you checked each one, the code of conduct asks to mark the changeset as mechanical and link where it's documented.", "{n} objects were changed automatically ({what}). Unless you checked each one, the code of conduct asks to mark the changeset as mechanical and link where it's documented.", self.automatic, &[("what", &automatic_steps(&l.history))]));
                            crate::ui::web_link(ui, tr("Code of conduct"), CODE_OF_CONDUCT).on_hover_text(CODE_OF_CONDUCT);
                            if ui.small_button(tr("Mark as mechanical")).on_hover_text(tr("Adds mechanical=yes and a description tag for the link")).clicked() {
                                self.focus_tag = mark_mechanical(&mut self.extra_tags);
                            }
                        });
                    }
                    crate::theme::section_title(ui, tr("Source"), None, |_| {});
                    ui.add(crate::ui::TextEdit::singleline(&mut self.source).desired_width(f32::INFINITY).hint_text(tr("survey; Esri World Imagery; …")));
                    if !acc.recent_sources.is_empty()
                        && let (Some(i), _) = crate::ui::recent_menu(ui, acc.recent_sources, false, true)
                    {
                        self.source = acc.recent_sources[i].clone();
                    }
                    let missing: Vec<&String> = acc.imagery_used.iter().filter(|n| !in_source(&self.source, n)).collect();
                    if !missing.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            for name in &missing {
                                if ui.small_button(icons::with("plus", name)).on_hover_text(tr("Shown while you edited. Add it to the source")).clicked() {
                                    add_source(&mut self.source, name);
                                }
                            }
                            if missing.len() > 1 && ui.small_button(tr("Add all")).clicked() {
                                for name in &missing {
                                    add_source(&mut self.source, name);
                                }
                            }
                        });
                    }
                    section_rule(ui);
                    self.changeset_tags(ui, acc.recent_tags);
                    ui.add_space(crate::theme::space::M);
                    if !acc.open_changesets.is_empty() || self.upload_into.is_some() {
                        if self.upload_into.is_some_and(|id| !acc.open_changesets.iter().any(|o| o.0 == id)) {
                            self.upload_into = None;
                        }
                        ui.horizontal(|ui| {
                            ui.label(tr("Changeset"));
                            let shown = match self.upload_into.and_then(|id| acc.open_changesets.iter().find(|o| o.0 == id)) {
                                Some((id, c, _)) => format!("#{id} · {c}"),
                                None => tr("New changeset").to_string(),
                            };
                            egui::ComboBox::from_id_salt("upload_into").selected_text(shown).width(ui.available_width()).truncate().show_ui(ui, |ui| {
                                if ui.selectable_label(self.upload_into.is_none(), tr("New changeset")).clicked() {
                                    self.upload_into = None;
                                }
                                for (id, c, n) in &acc.open_changesets {
                                    let label = crate::i18n::trnf("#{id} · {comment} ({n} change, open)", "#{id} · {comment} ({n} changes, open)", *n, &[("id", id), ("comment", c)]);
                                    if ui.selectable_label(self.upload_into == Some(*id), label).clicked() {
                                        self.upload_into = Some(*id);
                                    }
                                }
                            });
                        });
                        if self.upload_into.is_some() {
                            ui.label(crate::theme::hint(tr("It keeps its own comment and tags; the fields above are for new changesets.")));
                        }
                    }
                    section_rule(ui);

                    if let Some(u) = mapache_editor::config::unsure_uploads().into_iter().find(|u| u.server == acc.web) {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button(icons::with("refresh-cw", tr("Check the changeset again"))).on_hover_text(tr("Read the changeset from the server. If the part is there, this layer gets its ids; if not, uploads go on")).clicked() {
                                out.push(Out::Call(ActionCall::new("osm.upload_check", json!({}))));
                            }
                            crate::ui::web_link(ui, &trf("Changeset {id} on the server", &[("id", &u.changeset)]), mapache_io::url::changeset_page(&u.server, u.changeset));
                            if ui.small_button(tr("I looked, upload anyway")).on_hover_text(tr("Only once you know from the server, because if the part did arrive, uploading again creates its new objects twice")).clicked() {
                                out.push(Out::Call(ActionCall::new("osm.upload_check", json!({ "discard": true }))));
                            }
                        });
                        ui.add_space(crate::theme::space::S);
                    }
                    self.account_ui(ui, acc, &mut out);
                    ui.add_space(crate::theme::space::M);
                    ui.checkbox(&mut self.keep_open, tr("Leave the changeset open after uploading"))
                        .on_hover_text(tr("To add more to it later (Your changesets closes it, or the server after an hour without changes)"));
                    ui.checkbox(&mut self.review_requested, tr("I'd like someone to review my edits"))
                        .on_hover_text(tr("Adds review_requested=yes to the changeset, so other mappers looking for edits to check will find it"));
                    let n = c + m + d;
                    if let Some((what, when)) = acc.allowance.as_ref().and_then(|a| over_limit(a, n, mapache_core::timestamp::now())) {
                        crate::ui::notice_raw(ui, crate::ui::Status::Warning, &what);
                        if let Some(when) = when {
                            ui.label(crate::theme::hint(when));
                        }
                    }
                    if n > mapache_io::upload::PART {
                        let parts = n.div_ceil(mapache_io::upload::PART);
                        let changesets = n.div_ceil(mapache_io::upload::MAX_CHANGESET);
                        let text = if changesets > 1 {
                            trf("Sent in {parts} parts, in {changesets} changesets (at most 10000 changes each). If one fails, the ones before it stay uploaded.", &[("parts", &parts), ("changesets", &changesets)])
                        } else {
                            trf("Sent in {parts} parts of up to 1000 changes. If one fails, the ones before it stay uploaded.", &[("parts", &parts)])
                        };
                        ui.label(crate::theme::hint(text));
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                if let Some(b) = &acc.blocker {
                    let red = ink(ui, DELETED);
                    let frame = crate::theme::block_frame(ui).stroke(egui::Stroke::new(1.0, red));
                    crate::theme::block_in(ui, frame, |ui| {
                        ui.label(RichText::new(icons::with("ban", &trf("Can't upload: {why}.", &[("why", &crate::i18n::tr_msg(b))]))).color(red));
                        if let Some(key) = &acc.can_match {
                            ui.add_space(crate::theme::space::S);
                            let tip = tr("Asks the server for the objects the upload would touch. If all are there at the same versions, the layer can be uploaded there.");
                            if ui.add_enabled(!acc.busy, egui::Button::new(icons::with("search-check", &trf("Check it against {server}", &[("server", &acc.server)])))).on_hover_text(tip).clicked() {
                                out.push(Out::Call(ActionCall::new("osm.match_server", serde_json::json!({ "server": key }))));
                            }
                        }
                    });
                    ui.add_space(crate::theme::space::M);
                }
                let items: Vec<&ChangeItem> = self.review.items.iter().filter(|i| self.filter.is_none_or(|f| i.kind == f)).collect();
                change_rows(ui, l, &editor.data_server().web, &items, &mut out);
            });
        }));

        let why = if acc.blocker.is_some() {
            Some(tr("Can't upload, see why above the changes"))
        } else if errors > 0 {
            Some(tr("Fix the errors first"))
        } else if self.comment.trim().is_empty() {
            Some(tr("Write a comment first"))
        } else if self.comment.chars().count() > 255 {
            Some(tr("The comment is longer than 255 characters"))
        } else if !editor.conflicts.is_empty() {
            Some(tr("Resolve the conflicts first"))
        } else if acc.user.is_none() {
            Some(tr("Sign in first"))
        } else if acc.busy {
            Some(tr("Busy"))
        } else {
            None
        };
        let top = ui.cursor().top();
        let cancel = crate::theme::dialog_buttons(
            ui,
            |ui| ui.button(tr("Cancel")).clicked(),
            |ui| {
                let label = if acc.live {
                    tr("Upload to OpenStreetMap").to_string()
                } else if acc.real {
                    trf("Upload to {server}", &[("server", &tr(acc.server))])
                } else {
                    tr("Upload").to_string()
                };
                let r = crate::ui::primary_button_if(ui, why.is_none(), icons::with("cloud-upload", &label));
                if let Some(w) = why {
                    let _ = r.on_disabled_hover_text(w);
                } else if r.on_hover_text(crate::i18n::trnf("Send {n} change to {server}", "Send {n} changes to {server}", c + m + d, &[("server", &tr(acc.server))])).clicked() {
                    out.push(Out::App("app.upload"));
                }
                if ui.button(icons::with("file-down", tr("Export .osc…"))).clicked() {
                    out.push(Out::App("app.export_changes"));
                }
                if ui
                    .add_enabled(acc.user.is_some() && !acc.busy, egui::Button::new(icons::icon("git-compare")).min_size(Vec2::new(crate::theme::ROW, 0.0)))
                    .on_hover_text(tr("Check the server for newer versions of what you edited, and merge them"))
                    .clicked()
                {
                    out.push(Out::App("app.check_conflicts"));
                }
            },
        );
        self.foot = ui.cursor().top() - top;
        if cancel {
            out.push(Out::App("app.review_close"));
        }
        out
    }
}

pub fn change_rows(ui: &mut egui::Ui, l: &mapache_editor::Layer, web: &str, items: &[&ChangeItem], out: &mut Vec<Out>) {
    let by_user = l.history.touched_by_user();
    let touched = |set: &[Prim], p: Prim| {
        set.binary_search(&p).is_ok() || matches!(p, Prim::Way(w) if l.ds.way(w).nodes.iter().any(|&n| set.binary_search(&Prim::Node(n)).is_ok()))
    };
    let agents: Vec<(String, Vec<Prim>)> = l.history.agents().into_iter().map(|a| (a.to_string(), l.history.touched_by_agent(a))).collect();
    let mut groups: Vec<Vec<&ChangeItem>> = vec![Vec::new(); agents.len()];
    let mut yours = Vec::new();
    for &i in items {
        match agents.iter().position(|(_, set)| touched(set, i.prim)) {
            Some(g) => groups[g].push(i),
            None => yours.push(i),
        }
    }
    enum Row<'a> {
        Yours(String),
        Agent(&'a str, usize),
        Item(&'a ChangeItem, bool),
    }
    let mut rows: Vec<Row> = Vec::with_capacity(items.len() + agents.len() + 1);
    let any_agent = groups.iter().any(|g| !g.is_empty());
    if any_agent && !yours.is_empty() {
        rows.push(Row::Yours(trf("Your changes · {n}", &[("n", &yours.len())])));
    }
    rows.extend(yours.iter().map(|i| Row::Item(i, false)));
    for ((name, _), group) in agents.iter().zip(&groups).filter(|(_, g)| !g.is_empty()) {
        rows.push(Row::Agent(name, group.len()));
        rows.extend(group.iter().map(|i| Row::Item(i, true)));
    }
    let sel = l.selection();
    crate::ui::Scroll::vertical().auto_shrink([false, false]).show_rows(ui, 30.0, rows.len(), |ui, range| {
        for row in &rows[range] {
            let (item, agent) = match row {
                Row::Yours(text) => {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 30.0), egui::Sense::hover());
                    ui.painter().text(rect.left_center() + Vec2::new(4.0, 2.0), egui::Align2::LEFT_CENTER, icons::with("user", text), egui::FontId::proportional(crate::theme::size::BODY), ui.visuals().strong_text_color());
                    continue;
                }
                Row::Agent(name, n) => {
                    ui.allocate_ui_with_layout(Vec2::new(ui.available_width(), 30.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_height(30.0);
                        ui.label(RichText::new(icons::with("bot", &trf("{agent} · {n}", &[("agent", name), ("n", n)]))).color(ui.visuals().strong_text_color()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (all, last) = l.history.agent_steps(name);
                            if all == 0 {
                                return;
                            }
                            let yours_after = || crate::i18n::trf("Your own edits come after the agent's, so undo yours first ({undo})", &[("undo", &crate::keymap::shown("edit.undo", "Cmd+Z"))]);
                            let (label, hint) = if last == 0 {
                                (tr("Undo its changes").to_string(), None)
                            } else if last < all {
                                (trn("Undo its last {n} step", "Undo its last {n} steps", last), Some(crate::i18n::trf("Its earlier steps come before some of yours, so undo those ({undo}) to reach them", &[("undo", &crate::keymap::shown("edit.undo", "Cmd+Z"))])))
                            } else if l.history.agent_has_past_steps(name) {
                                (trn("Undo its last {n} step", "Undo its last {n} steps", last), None)
                            } else {
                                (tr("Undo its changes").to_string(), Some(trn("Undo its {n} step", "Undo its {n} steps", all)))
                            };
                            let mut b = ui.add_enabled(last > 0, egui::Button::new(RichText::new(label).size(crate::theme::size::SMALL))).on_disabled_hover_text(yours_after());
                            if let Some(h) = hint {
                                b = b.on_hover_text(h);
                            }
                            if b.clicked() {
                                out.push(Out::UndoAgent(last));
                            }
                        });
                    });
                    continue;
                }
                Row::Item(item, agent) => (*item, *agent),
            };
            let (rect, resp) = crate::theme::row_sized(ui, Vec2::new(ui.available_width(), 30.0), sel.contains(&item.prim), true);
            let p = ui.painter_at(rect);
            let color = ink(ui, kind_color(item.kind));
            p.rect_filled(egui::Rect::from_min_size(rect.left_top() + Vec2::new(2.0, 6.0), Vec2::new(3.0, 18.0)), 1.5, color);
            let icon = icons::prim(&l.ds, item.prim);
            p.text(rect.left_center() + Vec2::new(12.0, 0.0), egui::Align2::LEFT_CENTER, icons::icon(icon), egui::FontId::proportional(crate::theme::size::ROW_ICON), ui.visuals().weak_text_color());
            let mut title = item.label.clone();
            if let Some(n) = &item.name {
                title = format!("{title} · {n}");
            }
            let mut parts = Vec::new();
            if item.kind == ChangeKind::Modified {
                if item.nodes_added > 0 {
                    parts.push(crate::i18n::trnf("{n} node added", "{n} nodes added", item.nodes_added, &[("n", &item.nodes_added)]));
                }
                if item.nodes_moved > 0 {
                    parts.push(crate::i18n::trnf("{n} node moved", "{n} nodes moved", item.nodes_moved, &[("n", &item.nodes_moved)]));
                }
            }
            let mut tail = if parts.is_empty() && item.geometry_only { trf("{id} · moved", &[("id", &item.id)]) } else if parts.is_empty() { item.id.clone() } else { format!("{} · {}", item.id, parts.join(", ")) };
            let both = agent && touched(&by_user, item.prim);
            if both {
                tail = format!("{} {tail}", icons::icon("user"));
            }
            let revert = (item.kind == ChangeKind::Modified && ui.rect_contains_pointer(rect) && l.revert(item.prim).is_some()).then(|| egui::Rect::from_min_max(egui::pos2(rect.right() - 28.0, rect.top()), rect.right_bottom()));
            let right = revert.map_or(rect.right(), |r| r.left());
            let room = (right - rect.left() - 34.0 - 12.0).max(40.0);
            let line = |text: String, font: egui::FontId, color: Color32, width: f32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text, font, color);
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                ui.fonts_mut(|f| f.layout_job(job))
            };
            let small = egui::FontId::monospace(crate::theme::size::SMALL);
            let title_w = p.layout_no_wrap(title.clone(), egui::FontId::proportional(crate::theme::size::BODY), Color32::WHITE).size().x;
            let tail_g = line(tail.clone(), small, ui.visuals().weak_text_color(), (room - title_w.min(room * 0.5)).max(30.0));
            let tail_cut = tail_g.elided;
            let g = line(title, egui::FontId::proportional(crate::theme::size::BODY), ui.visuals().text_color(), (room - tail_g.size().x).max(30.0));
            p.galley(egui::pos2(rect.left() + 32.0, rect.center().y - g.size().y / 2.0), g, Color32::WHITE);
            p.galley(egui::pos2(right - 4.0 - tail_g.size().x, rect.center().y - tail_g.size().y / 2.0), tail_g, Color32::WHITE);
            let resp = if tail_cut { resp.on_hover_text(tail) } else { resp };
            let resp = if both { resp.on_hover_text(tr("Changed by an AI agent and by you")) } else if agent { resp.on_hover_text(tr("Changed by an AI agent")) } else { resp };
            if let Some(c) = crate::object_menu::show(&resp, &l.ds, web, item.prim) {
                out.push(Out::Call(c));
            }
            if let Some(r) = revert
                && ui.put(r, egui::Button::new(RichText::new(icons::icon("rotate-ccw")).size(crate::theme::size::ROW_ICON)).frame(false)).on_hover_text(tr("Revert")).clicked()
            {
                out.push(Out::Call(ActionCall::new("edit.revert", json!({ "ids": [item.id] }))));
            }
            if ui.rect_contains_pointer(rect) && item.kind == ChangeKind::Modified {
                out.push(Out::Hover(item.prim));
            }
            if resp.clicked() {
                if item.kind == ChangeKind::Deleted {
                    let b = l.ds.bbox_of_any(&[item.prim]);
                    if !b.is_empty() {
                        out.push(Out::Zoom(b));
                    }
                } else {
                    out.push(Out::Call(ActionCall::new("selection.set", json!({ "ids": [item.id] }))));
                    out.push(Out::App("view.zoom_selection"));
                }
            }
        }
    });
}

pub fn kind_filters(ui: &mut egui::Ui, counts: (usize, usize, usize), filter: &mut Option<ChangeKind>) {
    let (c, m, d) = counts;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = crate::theme::space::S;
        for (kind, n, label) in [
            (ChangeKind::Created, c, crate::i18n::trn("{n} created", "{n} created", c)),
            (ChangeKind::Modified, m, crate::i18n::trn("{n} modified", "{n} modified", m)),
            (ChangeKind::Deleted, d, crate::i18n::trn("{n} deleted", "{n} deleted", d)),
        ] {
            let on = *filter == Some(kind);
            let text = RichText::new(label).color(if n == 0 { ui.visuals().weak_text_color() } else { ink(ui, kind_color(kind)) });
            if ui.add(egui::Button::new(text).selected(on)).on_hover_text(tr("Show only these")).clicked() {
                *filter = if on { None } else { Some(kind) };
            }
        }
    });
}

fn conflicts_ui(ui: &mut egui::Ui, editor: &Editor, out: &mut Vec<Out>) {
    crate::ui::alert_card(ui, crate::ui::Status::Warning, |ui| {
        ui.label(crate::theme::strong(icons::with("git-merge", &crate::i18n::trn("{n} conflict with the server", "{n} conflicts with the server", editor.conflicts.len())), crate::theme::size::SECTION));
        ui.label(crate::theme::hint(tr("Changed here and on the server since you downloaded. Pick what to keep; everything else was merged.")));
        ui.add_space(crate::theme::space::S);
        let Some(l) = editor.layer() else { return };
        for (i, c) in editor.conflicts.iter().enumerate() {
            ui.separator();
            ui.horizontal(|ui| {
                let label = crate::props::kind_of(editor, &l.ds, c.prim).unwrap_or_else(|| c.id.to_string());
                if ui.link(format!("{label} · {}", c.id)).on_hover_text(tr("Select and frame")).clicked() {
                    out.push(Out::Call(ActionCall::new("selection.set", json!({ "ids": [c.id.to_string()] }))));
                    out.push(Out::App("view.zoom_selection"));
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button(tr("All theirs")).clicked() {
                        out.push(Out::Call(ActionCall::new("conflict.choose", json!({ "index": i, "side": "theirs" }))));
                    }
                    if ui.small_button(tr("All mine")).clicked() {
                        out.push(Out::Call(ActionCall::new("conflict.choose", json!({ "index": i, "side": "mine" }))));
                    }
                });
            });
            crate::ui::FormGrid::new(("clashes", i)).columns(3).show(ui, |ui| {
                for cl in &c.clashes {
                    ui.label(RichText::new(cl.part.label()).monospace());
                    use mapache_editor::conflict::Side;
                    for (side, value, tip) in [(Side::Mine, &cl.mine, tr("Keep mine")), (Side::Theirs, &cl.theirs, tr("Take the server's"))] {
                        let on = cl.choice == Some(side);
                        let text = crate::theme::ellipsize(value, 28);
                        if ui.add(egui::Button::new(text).selected(on)).on_hover_text(format!("{tip}: {value}")).clicked() {
                            let side = if side == Side::Mine { "mine" } else { "theirs" };
                            out.push(Out::Call(ActionCall::new("conflict.choose", json!({ "index": i, "side": side, "part": cl.part.name() }))));
                        }
                    }
                    ui.end_row();
                }
            });
        }
        ui.add_space(crate::theme::space::M);
        let ready = editor.conflicts.iter().filter(|c| c.decided()).count();
        if ui.add_enabled(ready > 0, egui::Button::new(icons::with("check", &trf("Apply {ready} of {n}", &[("ready", &ready), ("n", &editor.conflicts.len())])))).clicked() {
            out.push(Out::Call(ActionCall::new("conflict.apply", serde_json::Value::Null)));
        }
    });
}

fn task_row(ui: &mut egui::Ui, ds: &mapache_core::DataSet, task: &mapache_editor::tasking::TaskArea, outside: &[Prim], out: &mut Vec<Out>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(icons::with("square-dashed", &trf("Task {tasks} of Tasking Manager project #{project}", &[("tasks", &task.task_list()), ("project", &task.project)])));
        if let Some(page) = task.page()
            && ui.small_button(icons::with("external-link", tr("Open"))).on_hover_text(tr("The project's tasks in the Tasking Manager (lock, mark as mapped or validate them there)")).clicked()
        {
            ui.ctx().open_url(egui::OpenUrl::new_tab(page));
        }
    });
    if !outside.is_empty() {
        ui.horizontal_wrapped(|ui| {
            let text = trn("{n} change outside the task's boundary", "{n} changes outside the task's boundary", outside.len());
            ui.label(RichText::new(icons::with("triangle-alert", &text)).color(ink(ui, MODIFIED))).on_hover_text(tr("Changed objects with no point inside the task, which may belong to another task"));
            if ui.small_button(tr("Select")).clicked() {
                out.push(Out::Call(crate::map::select(ds, outside)));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imagery_joins_the_source_once() {
        let mut s = String::new();
        add_source(&mut s, "Esri World Imagery");
        assert_eq!(s, "Esri World Imagery");
        add_source(&mut s, "PNOA");
        add_source(&mut s, "esri world imagery");
        assert_eq!(s, "Esri World Imagery; PNOA");
        let mut typed = "survey;".to_string();
        add_source(&mut typed, "PNOA");
        assert_eq!(typed, "survey; PNOA");
        assert!(in_source("survey ; PNOA", "PNOA") && !in_source("PNOA 2020", "PNOA"));
    }

    fn tags(t: &[(&str, &str)]) -> Vec<(String, String)> {
        t.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    #[test]
    fn an_upload_over_the_hours_limit_is_warned_of() {
        use mapache_io::changesets::Changeset;
        let now = mapache_core::timestamp::parse("2026-12-13T12:00:00Z").unwrap();
        let sent = |at: &str, changes: u64| Changeset { id: 1, open: false, user: "ana".into(), uid: 1, created_at: at.into(), closed_at: None, changes, comments: 0, tags: Vec::new(), bbox: None };
        let of = |v: &[Changeset]| Allowance::new(v, v.last().and_then(Changeset::created));
        let new = of(&[]);
        assert_eq!(over_limit(&new, 1_000, now), None);
        let (what, when) = over_limit(&new, 3_000, now).unwrap();
        assert!(what.contains("about 1000 more") && what.contains("3000") && what.contains("partway"), "{what}");
        assert!(when.unwrap().contains("first upload"));
        let begun = of(&[sent("2026-12-13 11:30", 900)]);
        let (what, when) = over_limit(&begun, 200, now).unwrap();
        assert!(what.contains("about 100 more") && what.contains("refuse"), "{what}");
        assert_eq!(when.as_deref(), Some("They will fit in about 1 hour."));
        assert_eq!(over_limit(&begun, 20_000, now).unwrap().1.as_deref(), Some("They will fit in about 4 days."));
        let old = of(&[sent("2020-01-01 10:00", 5)]);
        assert_eq!(over_limit(&old, 100_000, now), None);
        assert_eq!(over_limit(&old, 100_001, now).unwrap().1, None);
    }

    #[test]
    fn the_notice_names_what_changed_objects_automatically() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        let draw = |lon: f64| ActionCall::new("draw.node", json!({ "lat": 0.0, "lon": lon, "tags": { "name": "C/ Mayor" } }));
        e.run(&draw(0.0)).unwrap();
        let what = |e: &Editor| automatic_steps(&e.layer().unwrap().history);
        assert_eq!(what(&e), "", "drawn by hand");
        e.run_id("edit.batch", json!({ "name": "Benches", "calls": [draw(0.001)], "mechanical": true })).unwrap();
        e.run_as(&draw(0.002), &mapache_editor::Grants::NONE, "bot").unwrap();
        assert_eq!(what(&e), "bot, Benches");
        for (name, lon) in [("Benches", 0.003), ("Trees", 0.004), ("Lamps", 0.005)] {
            e.run_id("edit.batch", json!({ "name": name, "calls": [draw(lon)], "mechanical": true })).unwrap();
        }
        assert_eq!(what(&e), "bot, Benches, Trees, …");
    }

    #[test]
    fn marking_a_changeset_as_mechanical() {
        let mut t = Vec::new();
        assert!(!says_mechanical(&t));
        assert_eq!(mark_mechanical(&mut t), Some(1));
        assert_eq!(t, tags(&[("mechanical", "yes"), ("description", "")]));
        assert!(says_mechanical(&t));
        let mut t = tags(&[("hashtags", "#fix"), ("description", "https://wiki.openstreetmap.org/wiki/Automated_edits/ana"), ("mechanical", "")]);
        assert!(!says_mechanical(&t), "an empty value isn't sent");
        assert_eq!(mark_mechanical(&mut t), None, "nothing left to fill in");
        assert_eq!(t[1].1, "https://wiki.openstreetmap.org/wiki/Automated_edits/ana");
        assert_eq!(t[2], ("mechanical".to_string(), "yes".to_string()));
        assert_eq!(t.len(), 3);
        assert!(says_mechanical(&tags(&[("bot", "yes")])));
    }
}
