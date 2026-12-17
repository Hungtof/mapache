use std::collections::HashMap;
use std::time::{Duration, Instant};
use crate::loader::Pending;

use eframe::egui::{self, RichText};
use mapache_io::changesets::{Changeset, Comment};
use mapache_editor::Editor;
use mapache_io::osm_auth::Server;
use mapache_io::upload_limit::{self, Allowance};
use serde_json::{json, Value};

use crate::i18n::{tr, trf};
use crate::icons;

pub enum Ask {
    SignInForComments,
    Frame(mapache_core::BBox),
    UploadInto(u64),
}

const LISTED: usize = 30;
const FRESH: Duration = Duration::from_secs(600);

type Detail = Result<(Changeset, Vec<Comment>), String>;

#[derive(Default)]
pub struct ChangesetsWindow {
    pub open: bool,
    list: Option<(String, Result<Vec<Changeset>, String>)>,
    list_rx: Option<Pending<Result<Vec<Changeset>, String>>>,
    listed_at: Option<Instant>,
    first: Option<(String, Option<i64>)>,
    first_rx: Option<Pending<Option<i64>>>,
    shown: Option<u64>,
    details: HashMap<u64, Detail>,
    detail_rx: Option<Pending<(u64, Detail)>>,
    write_rx: Option<Pending<(u64, Result<String, String>)>>,
    note: Option<Result<String, String>>,
    draft: String,
}

fn list_of(answer: Result<Value, String>) -> Result<Vec<Changeset>, String> {
    answer.and_then(|v| v.as_array().map(|a| a.iter().filter_map(Changeset::from_json).collect()).ok_or_else(|| "an unexpected answer".to_string()))
}

impl ChangesetsWindow {
    pub fn open_ones(&self) -> Vec<(u64, String, usize)> {
        match &self.list {
            Some((_, Ok(v))) => v.iter().filter(|c| c.open).map(|c| (c.id, c.tag("comment").unwrap_or("").to_string(), c.changes as usize)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn refresh(&mut self, editor: &Editor, ctx: &egui::Context, server: &Server, user: &str) {
        let key = format!("{}|{user}", server.key());
        let rx = crate::loader::detached(editor, ctx, "changeset.list", json!({ "limit": LISTED, "account": user }), list_of);
        self.list_rx = Some(rx);
        match self.list.take() {
            Some((k, l)) if k == key => self.list = Some((k, l)),
            _ => {
                self.list = Some((key, Ok(Vec::new())));
                self.listed_at = None;
            }
        }
    }

    pub fn update(&mut self, editor: &Editor, ctx: &egui::Context, server: &Server, user: &str) {
        let key = format!("{}|{user}", server.key());
        let other = self.list.as_ref().is_none_or(|(k, _)| *k != key);
        if other || (self.list_rx.is_none() && self.listed_at.is_some_and(|t| t.elapsed() > FRESH)) {
            self.refresh(editor, ctx, server, user);
        }
        self.receive(editor, ctx, server, user);
    }

    pub fn allowance(&mut self, editor: &Editor, ctx: &egui::Context, server: &Server, user: &str, n: usize) -> Option<Allowance> {
        if !upload_limit::known(server) || self.listed_at.is_none() {
            return None;
        }
        let (key, Ok(list)) = self.list.as_ref()? else { return None };
        let a = Allowance::new(list, list.last().and_then(Changeset::created));
        if list.len() < LISTED || a.left(mapache_core::timestamp::now()) >= n {
            return Some(a);
        }
        match &self.first {
            Some((k, first)) if k == key => first.map(|f| Allowance::new(list, Some(f))),
            _ => {
                let key = key.clone();
                self.first_rx = Some(crate::loader::detached(editor, ctx, "changeset.list", json!({ "limit": 1, "oldest": true, "account": user }), |r| list_of(r).ok()?.first()?.created()));
                self.first = Some((key, None));
                None
            }
        }
    }

    fn fetch_detail(&mut self, editor: &Editor, ctx: &egui::Context, id: u64) {
        let parse = |v: Value| -> Option<(Changeset, Vec<Comment>)> { Some((Changeset::from_json(&v)?, v["discussion"].as_array()?.iter().filter_map(Comment::from_json).collect())) };
        self.detail_rx = Some(crate::loader::detached(editor, ctx, "changeset.get", json!({ "id": id }), move |r| (id, r.and_then(|v| parse(v).ok_or_else(|| "an unexpected answer".to_string())))));
    }

    fn receive(&mut self, editor: &Editor, ctx: &egui::Context, server: &Server, user: &str) {
        if let Some(r) = self.list_rx.as_ref().and_then(Pending::take) {
            self.list_rx = None;
            self.listed_at = Some(Instant::now());
            if let Some(l) = &mut self.list {
                l.1 = r;
            }
        }
        if let Some(got) = self.first_rx.as_ref().and_then(Pending::poll) {
            self.first_rx = None;
            if let Some(f) = &mut self.first {
                f.1 = got.ok().flatten();
            }
        }
        if let Some(got) = self.detail_rx.as_ref().and_then(Pending::poll) {
            self.detail_rx = None;
            if let Ok((id, d)) = got {
                self.details.insert(id, d);
            }
        }
        if let Some(got) = self.write_rx.as_ref().and_then(Pending::poll) {
            self.write_rx = None;
            let (id, r) = got.unwrap_or_else(|e| (0, Err(e)));
            if r.is_ok() {
                self.draft.clear();
                self.details.remove(&id);
                self.fetch_detail(editor, ctx, id);
                self.refresh(editor, ctx, server, user);
            }
            self.note = Some(r);
        }
    }

    pub fn ui(&mut self, editor: &Editor, ctx: &egui::Context, server: &Server, account: Option<&mapache_editor::Account>) -> Option<Ask> {
        if !self.open {
            return None;
        }
        let mut ask = None;
        let mut open = self.open;
        let user = account.map(|a| a.user.clone());
        if let Some(u) = &user {
            self.update(editor, ctx, server, u);
        }
        crate::theme::window(ctx, "git-commit-horizontal", tr("Your changesets"), egui::Id::unique("changesets_window")).open(&mut open).default_width(460.0).default_height(520.0).show(ctx, |ui| {
            let Some(account) = account else {
                if crate::ui::sign_in_prompt(ui, tr("Sign in to see your changesets."), tr("Sign in…")) {
                    ask = Some(Ask::SignInForComments);
                }
                return;
            };
            ui.horizontal(|ui| {
                ui.label(crate::theme::hint(trf("{user} on {server}", &[("user", &account.user), ("server", &tr(&mapache_editor::server_label(&server.web)))])));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.list_rx.is_some() {
                        ui.spinner();
                    } else if ui.button(icons::with("refresh-cw", tr("Refresh"))).clicked() {
                        self.refresh(editor, ctx, server, &account.user);
                    }
                });
            });
            if let Some(n) = &self.note {
                let (text, color) = match n {
                    Ok(t) => (crate::i18n::tr_msg(t), ui.visuals().weak_text_color()),
                    Err(e) => (crate::i18n::tr_msg(e), crate::theme::warning(ui)),
                };
                ui.label(RichText::new(text).color(color).size(crate::theme::size::SMALL));
            }
            ui.add_space(crate::theme::space::S);
            let list = match &self.list {
                Some((_, Ok(v))) => v.clone(),
                Some((_, Err(e))) => {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                    return;
                }
                None => return,
            };
            if list.is_empty() && self.list_rx.is_none() {
                crate::ui::empty_state(ui, tr("No changesets yet."));
                return;
            }
            crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for c in &list {
                    let comment = c.tag("comment").unwrap_or("").to_string();
                    let unfolded = self.shown == Some(c.id);
                    let row = ui.horizontal(|ui| {
                        let state = if c.open { RichText::new(tr("open")).color(crate::theme::good(ui)).strong() } else { RichText::new(tr("closed")).weak() };
                        let title = if comment.is_empty() { RichText::new(tr("(no comment)")).weak() } else { RichText::new(&comment) };
                        let r = crate::theme::list_row(ui, unfolded, &format!("#{} · {}", c.id, title.text()), false);
                        (r, state)
                    });
                    let (r, state) = row.inner;
                    ui.horizontal(|ui| {
                        ui.add_space(crate::theme::space::L);
                        ui.label(state);
                        let n = crate::i18n::trnf("{n} change · {date}", "{n} changes · {date}", c.changes as usize, &[("date", &c.created_at)]);
                        ui.label(crate::theme::hint(n));
                        if c.comments > 0 {
                            ui.label(crate::theme::hint(icons::with("message-square", &c.comments.to_string())));
                        }
                    });
                    if r.clicked() {
                        self.shown = if unfolded { None } else { Some(c.id) };
                        self.draft.clear();
                        self.note = None;
                        if !unfolded && !self.details.contains_key(&c.id) {
                            self.fetch_detail(editor, ctx, c.id);
                        }
                    }
                    if self.shown == Some(c.id)
                        && let Some(a) = self.detail(editor, ui, server, account, c)
                    {
                        ask = Some(a);
                    }
                    ui.add_space(crate::theme::space::XS);
                }
            });
        });
        self.open = open;
        ask
    }

    fn detail(&mut self, editor: &Editor, ui: &mut egui::Ui, server: &Server, account: &mapache_editor::Account, c: &Changeset) -> Option<Ask> {
        let mut ask = None;
        crate::theme::block(ui, |ui| {
            crate::ui::FormGrid::new(("cs_tags", c.id)).tight().show(ui, |ui| {
                for (k, v) in &c.tags {
                    ui.label(RichText::new(k).monospace().weak());
                    ui.label(RichText::new(v).monospace());
                    ui.end_row();
                }
                if let Some(closed) = &c.closed_at {
                    ui.label(crate::theme::hint(tr("closed at")));
                    ui.label(crate::theme::hint(closed.as_str()));
                    ui.end_row();
                }
            });
            ui.add_space(crate::theme::space::S);
            ui.horizontal_wrapped(|ui| {
                crate::ui::web_link(ui, tr("On the website"), mapache_io::url::changeset_page(&server.web, c.id));
                if let Some(b) = c.bbox
                    && ui.button(icons::with("scan", tr("Frame"))).on_hover_text(tr("Show where its edits are")).clicked()
                {
                    ask = Some(Ask::Frame(b));
                }
                if c.open {
                    if ui.button(icons::with("cloud-upload", tr("Upload into it"))).on_hover_text(tr("The next upload adds to this changeset (Review & Upload)")).clicked() {
                        ask = Some(Ask::UploadInto(c.id));
                    }
                    let busy = self.write_rx.is_some();
                    if ui.add_enabled(!busy, egui::Button::new(icons::with("lock", tr("Close it")))).on_hover_text(tr("No more changes go into it")).clicked() {
                        self.write(editor, ui.ctx(), &account.user, c.id, None);
                    }
                }
            });
            ui.add_space(crate::theme::space::S);
            ui.label(crate::theme::strong(tr("Discussion"), crate::theme::size::BODY));
            match self.details.get(&c.id) {
                None => {
                    crate::ui::loading_row(ui, tr("Loading…"));
                }
                Some(Err(e)) => {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                }
                Some(Ok((_, comments))) => {
                    if comments.is_empty() {
                        crate::ui::empty_state(ui, tr("No comments."));
                    }
                    for m in comments {
                        crate::ui::comment_row(ui, &server.web, &m.user, m.date.as_str(), &m.text);
                    }
                }
            }
            if account.can("allow_write_changeset_comments") {
                ui.add(crate::ui::TextEdit::multiline(&mut self.draft).desired_rows(2).desired_width(f32::INFINITY).hint_text(tr("Write a comment")));
                let can = !self.draft.trim().is_empty() && self.write_rx.is_none();
                if ui.add_enabled(can, egui::Button::new(icons::with("send", tr("Comment")))).clicked() {
                    let text = self.draft.trim().to_string();
                    self.write(editor, ui.ctx(), &account.user, c.id, Some(text));
                }
            } else if ui.button(icons::with("log-in", tr("Sign in to comment…"))).on_hover_text(tr("Opens the server's page to allow Mapache to comment on changesets")).clicked() {
                ask = Some(Ask::SignInForComments);
            }
        });
        ask
    }

    fn write(&mut self, editor: &Editor, ctx: &egui::Context, user: &str, id: u64, text: Option<String>) {
        let rx = match text {
            None => crate::loader::detached(editor, ctx, "changeset.close", json!({ "id": id, "account": user }), move |r| (id, r.map(|_| format!("Closed changeset {id}")))),
            Some(t) => crate::loader::detached(editor, ctx, "changeset.comment", json!({ "id": id, "text": t, "account": user }), move |r| (id, r.map(|_| format!("Commented on changeset {id}")))),
        };
        self.write_rx = Some(rx);
    }
}
