use std::collections::{BTreeMap, BTreeSet};

use crate::loader::Pending;

use eframe::egui::{self, RichText};
use mapache_core::{BBox, LatLon};
use mapache_editor::Editor;
use mapache_io::notes::Note;
use serde_json::{json, Value};

use crate::icons;
use crate::i18n::{tr, trf};

pub const MAX_SCALE: f64 = 60.0;

#[derive(Default)]
pub struct Notes {
    pub added: bool,
    pub enabled: bool,
    pub notes: Vec<Note>,
    loaded_for: Option<BBox>,
    wanted: crate::throttle::Settle,
    rx: Option<Pending<Result<Vec<Note>, String>>>,
    write_rx: Option<Pending<Result<Note, String>>>,
    pub error: Option<String>,
    pub loaded: Option<Result<usize, String>>,
    pub open: Option<i64>,
    pub new_at: Option<LatLon>,
    new_draft: String,
    draft: String,
    draft_for: Option<i64>,
    sending_new: bool,
    pub as_user: Option<String>,
    hidden: BTreeSet<i64>,
    hidden_on: Option<String>,
    hidden_changed: bool,
}

pub enum Ask {
    SignInForNotes,
    MovePin,
}

impl Notes {
    pub fn is_hidden(&self, id: i64) -> bool {
        self.hidden.contains(&id)
    }

    pub fn set_hidden(&mut self, id: i64, hide: bool) {
        self.hidden_changed |= if hide { self.hidden.insert(id) } else { self.hidden.remove(&id) };
        if hide && self.open == Some(id) {
            self.open = None;
        }
    }

    pub fn keep_hidden(&mut self, server: &str, saved: &mut BTreeMap<String, BTreeSet<i64>>) -> bool {
        let changed = std::mem::take(&mut self.hidden_changed);
        if let Some(on) = self.hidden_on.as_ref().filter(|_| changed) {
            if self.hidden.is_empty() {
                saved.remove(on);
            } else {
                saved.insert(on.clone(), self.hidden.clone());
            }
        }
        if self.hidden_on.as_deref() != Some(server) {
            self.hidden = saved.get(server).cloned().unwrap_or_default();
            self.hidden_on = Some(server.to_string());
        }
        changed
    }

    pub fn on_map(&self, lit: Option<i64>) -> impl Iterator<Item = &Note> {
        self.notes.iter().filter(move |n| self.enabled && (!self.is_hidden(n.id) || self.open == Some(n.id) || lit == Some(n.id)))
    }

    pub fn tick(&mut self, editor: &Editor, ctx: &egui::Context, view: BBox, scale: f64) {
        if let Some(rx) = &self.rx
            && let Some(r) = rx.take()
        {
            self.rx = None;
            match r {
                Ok(n) => {
                    self.loaded = Some(Ok(n.len()));
                    self.notes = n;
                }
                Err(e) => self.loaded = Some(Err(e)),
            }
        }
        if let Some(rx) = &self.write_rx
            && let Some(r) = rx.take()
        {
            self.write_rx = None;
            match r {
                Ok(note) => {
                    if self.sending_new {
                        self.new_draft.clear();
                        self.new_at = None;
                    } else {
                        self.draft.clear();
                    }
                    self.open = Some(note.id);
                    match self.notes.iter_mut().find(|n| n.id == note.id) {
                        Some(n) => *n = note,
                        None => self.notes.push(note),
                    }
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            }
        }
        if !self.enabled || scale > MAX_SCALE || view.is_empty() || self.rx.is_some() {
            return;
        }
        if self.loaded_for.is_some_and(|l| l.contains(view.min) && l.contains(view.max)) {
            return;
        }
        if let Some(ask) = self.wanted.ready(view, ctx) {
            self.loaded_for = Some(ask);
            let bbox = json!(ask.swne());
            let rx = crate::loader::detached(editor, ctx, "note.list", json!({ "bbox": bbox }), |r| r.and_then(|v| v.as_array().map(|a| a.iter().filter_map(Note::from_json).collect()).ok_or_else(|| "an unexpected answer".to_string())));
            self.rx = Some(rx);
        }
    }

    pub fn pending(&self) -> bool {
        self.enabled && (self.rx.is_some() || self.wanted.waiting())
    }

    fn send(&mut self, editor: &Editor, ctx: &egui::Context, id: &str, params: Value) {
        self.sending_new = id == "note.create";
        self.error = None;
        self.write_rx = Some(crate::loader::detached(editor, ctx, id, params, |r| r.and_then(|v| Note::from_json(&v).ok_or_else(|| "an unexpected answer".to_string()))));
    }

    pub fn window(&mut self, editor: &Editor, ctx: &egui::Context, web: &str, accounts: &[mapache_editor::Account]) -> Option<Ask> {
        let signed: Vec<&mapache_editor::Account> = accounts.iter().filter(|a| a.signed_in()).collect();
        let default = accounts.first().and_then(|a| mapache_editor::default_index(accounts, &a.server));
        let fallback = accounts.first().and_then(|a| mapache_editor::default_account(accounts, &a.server));
        let account = self.as_user.as_deref().and_then(|u| signed.iter().copied().find(|a| a.user == u)).or(fallback).cloned();
        let names: Vec<&str> = signed.iter().map(|a| a.user.as_str()).collect();
        let token = account.as_ref().filter(|a| a.signed_in() && (a.can("allow_write_notes") || a.permissions.is_empty())).map(|a| a.token.as_str());
        let as_user = account.as_ref().map(|a| a.user.clone()).unwrap_or_default();
        let mut ask = None;
        let busy = self.write_rx.is_some();
        if let Some(at) = self.new_at {
            let mut open = true;
            crate::theme::window(ctx, "message-square-plus", tr("New note"), egui::Id::unique("new_note_window")).open(&mut open).default_width(360.0).collapsible(false).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(trf("At {lat}, {lon} (the blue pin)", &[("lat", &format!("{:.6}", at.lat())), ("lon", &format!("{:.6}", at.lon()))])).weak());
                    if ui.button(icons::with("map-pin", tr("Move pin"))).on_hover_text(tr("Then click on the map where the note should go")).clicked() {
                        ask = Some(Ask::MovePin);
                    }
                    crate::theme::info(ui, tr("Describe what's wrong or missing so a mapper can fix it. Notes are public."));
                });
                ui.add(crate::ui::TextEdit::multiline(&mut self.new_draft).desired_rows(4).desired_width(f32::INFINITY));
                if let Some(e) = self.error.as_ref().filter(|_| self.sending_new) {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                }
                if crate::review::offers_pick(&names, default) {
                    // TRANSLATORS: the account a note is written as.
                    ui.horizontal(|ui| crate::review::account_picker(ui, "new_note_as", tr("Write as"), &names, default, &mut self.as_user));
                }
                ui.horizontal(|ui| match token {
                    Some(_) => {
                        if ui.add_enabled(!busy && !self.new_draft.trim().is_empty(), egui::Button::new(icons::with("message-square-plus", tr("Create note")))).clicked() {
                            self.send(editor, ctx, "note.create", json!({ "lat": at.lat(), "lon": at.lon(), "text": self.new_draft, "account": as_user }));
                        }
                    }
                    None => {
                        if ui.button(icons::with("log-in", tr("Sign in to write notes…"))).on_hover_text(tr("Opens the server's page to allow Mapache to write notes")).clicked() {
                            ask = Some(Ask::SignInForNotes);
                        }
                    }
                });
            });
            if !open {
                self.new_at = None;
            }
        }
        let Some(id) = self.open else { return ask };
        let Some(note) = self.notes.iter().find(|n| n.id == id).cloned() else {
            self.open = None;
            return ask;
        };
        if self.draft_for != Some(id) {
            self.draft_for = Some(id);
            self.draft.clear();
            if !busy {
                self.error = None;
            }
        }
        let mut open = true;
        crate::theme::window(ctx, "message-square", trf("Note {id}", &[("id", &id)]), egui::Id::unique("note_window")).open(&mut open).default_size([380.0, 420.0]).collapsible(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                // TRANSLATORS: a note's state, in a small pill.
                let (text, status) = if note.open { (crate::i18n::trc("note", "open"), crate::ui::Status::Error) } else { (crate::i18n::trc("note", "resolved"), crate::ui::Status::Good) };
                crate::ui::status_pill(ui, status, text);
                crate::ui::web_link(ui, tr("Open on the website"), mapache_io::url::note_page(web, id));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.is_hidden(id) {
                        if ui.button(icons::with("eye", tr("Show again"))).clicked() {
                            self.set_hidden(id, false);
                        }
                    } else if ui.button(icons::with("eye-off", tr("Hide"))).on_hover_text(tr("Only for you. It stays under Hidden in the layer list")).clicked() {
                        self.set_hidden(id, true);
                        ctx.request_repaint();
                    }
                });
            });
            ui.separator();
            crate::ui::Scroll::vertical().max_height(220.0).auto_shrink([false, false]).show(ui, |ui| {
                for c in &note.comments {
                    crate::ui::comment_row(ui, web, &c.user, &format!("{} · {}", c.action, c.date), &c.text);
                }
            });
            ui.separator();
            if let Some(e) = self.error.as_ref().filter(|_| !self.sending_new) {
                crate::ui::notice_with(ui, crate::ui::Status::Warning, &crate::i18n::tr_msg(e), |ui| {
                    if e.contains("sign in again") && ui.button(icons::with("log-in", tr("Sign in to write notes…"))).clicked() {
                        ask = Some(Ask::SignInForNotes);
                    }
                });
            }
            if crate::review::offers_pick(&names, default) {
                ui.horizontal(|ui| crate::review::account_picker(ui, "note_as", tr("Write as"), &names, default, &mut self.as_user));
            }
            match token {
                None => {
                    if crate::ui::sign_in_prompt(ui, tr("Sign in to comment or resolve."), tr("Sign in to write notes…")) {
                        ask = Some(Ask::SignInForNotes);
                    }
                }
                Some(_) => {
                    ui.add(crate::ui::TextEdit::multiline(&mut self.draft).hint_text(tr("Comment")).desired_rows(2).desired_width(f32::INFINITY));
                    ui.horizontal(|ui| {
                        let has_text = !self.draft.trim().is_empty();
                        let mut act = None;
                        if note.open {
                            if ui.add_enabled(!busy && has_text, egui::Button::new(icons::with("message-square", tr("Comment")))).clicked() {
                                act = Some("comment");
                            }
                            if ui.add_enabled(!busy, egui::Button::new(icons::with("check", tr("Resolve")))).on_hover_text(tr("Close the note (with the comment, if any)")).clicked() {
                                act = Some("close");
                            }
                        } else if ui.add_enabled(!busy, egui::Button::new(icons::with("rotate-ccw", tr("Reopen")))).clicked() {
                            act = Some("reopen");
                        }
                        if let Some(what) = act {
                            self.send(editor, ctx, &format!("note.{what}"), json!({ "id": id, "text": self.draft, "account": as_user }));
                        }
                        if busy {
                            ui.add(egui::Spinner::new());
                        }
                    });
                }
            }
        });
        if !open {
            self.open = None;
            self.error = None;
        }
        ask
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: i64) -> Note {
        Note { id, at: LatLon::from_degrees(0.0, 0.0), open: true, comments: Vec::new() }
    }

    #[test]
    fn hidden_notes_stay_off_the_map_and_in_the_settings() {
        let mut saved = BTreeMap::new();
        let mut n = Notes { enabled: true, notes: vec![note(1), note(2)], ..Default::default() };
        let drawn = |n: &Notes, lit| n.on_map(lit).map(|n| n.id).collect::<Vec<_>>();
        assert!(!n.keep_hidden("live", &mut saved));
        n.open = Some(1);
        n.set_hidden(1, true);
        assert_eq!((n.open, drawn(&n, None)), (None, vec![2]));
        assert_eq!(drawn(&n, Some(1)), [1, 2]);
        n.open = Some(1);
        assert_eq!(drawn(&n, None), [1, 2]);
        assert!(n.keep_hidden("live", &mut saved) && !n.keep_hidden("live", &mut saved));
        assert!(!n.keep_hidden("dev", &mut saved) && !n.is_hidden(1));
        n.set_hidden(7, true);
        assert!(n.keep_hidden("live", &mut saved));
        assert!(n.is_hidden(1) && !n.is_hidden(7) && saved["dev"].contains(&7));
        let mut n = Notes::default();
        n.keep_hidden("live", &mut saved);
        assert!(n.is_hidden(1));
        n.set_hidden(1, false);
        assert!(n.keep_hidden("live", &mut saved) && !saved.contains_key("live"));
    }
}
