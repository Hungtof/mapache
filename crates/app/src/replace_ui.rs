use eframe::egui::{self, RichText};
use mapache_editor::{ActionCall, Editor};
use serde_json::{json, Value};

use crate::i18n::{tr, tr_msg, trn, trnf};
use crate::icons;

#[derive(Default)]
pub struct ReplaceWindow {
    pub open: bool,
    key: String,
    find: String,
    replace: String,
    keys: bool,
    all: bool,
    query: String,
    focus: bool,
    preview: Option<(String, u64, Result<Value, String>)>,
}

impl ReplaceWindow {
    pub fn show(&mut self, has_selection: bool) {
        self.open = true;
        self.focus = true;
        self.all = !has_selection;
    }

    fn params(&self) -> Value {
        json!({ "key": self.key, "find": self.find, "replace": self.replace, "keys": self.keys, "all": self.all, "query": self.query })
    }

    pub fn ui(&mut self, ctx: &egui::Context, editor: &mut Editor) -> Option<ActionCall> {
        if !self.open {
            return None;
        }
        let mut out = None;
        let mut open = true;
        let has_selection = !editor.selection().is_empty();
        if !has_selection {
            self.all = true;
        }
        crate::theme::window(ctx, "replace", tr("Find and replace in tags"), egui::Id::unique("replace_tags_window")).open(&mut open).collapsible(false).default_width(crate::ui::width::MODAL_MD).show(ctx, |ui| {
            let field = |ui: &mut egui::Ui, label: &str, text: &mut String, hint: &str, query: bool| {
                ui.horizontal(|ui| {
                    ui.label(crate::theme::hint(label));
                    if query {
                        crate::query_help::button(ui);
                    }
                });
                ui.add(crate::ui::TextEdit::singleline(text).font(egui::TextStyle::Monospace).desired_width(f32::INFINITY).hint_text(hint))
            };
            ui.horizontal(|ui| {
                ui.label(crate::theme::hint(tr("Replace in")));
                crate::theme::switch(ui, &mut self.keys, tr("Values"), tr("Keys"));
            });
            ui.add_space(crate::theme::space::S);
            if !self.keys {
                field(ui, tr("Keys (whole key, a regular expression; empty for any)"), &mut self.key, "name|addr:street", false);
            }
            let f = field(ui, tr("Find (regular expression)"), &mut self.find, "^C/\\s*", false);
            if std::mem::take(&mut self.focus) {
                f.request_focus();
            }
            field(ui, tr("Replace with ($1 for a group; empty removes what matches)"), &mut self.replace, "Calle ", false);
            ui.add_space(crate::theme::space::S);
            ui.horizontal(|ui| {
                ui.label(crate::theme::hint(tr("Where")));
                ui.add_enabled_ui(has_selection, |ui| {
                    crate::theme::switch(ui, &mut self.all, tr("Selection"), tr("All data"));
                });
            });
            field(ui, tr("Only objects matching (optional)"), &mut self.query, "highway type:way", true);

            let params = self.params();
            let key = params.to_string();
            let generation = editor.layer().map(|l| l.ds.generation()).unwrap_or(0);
            if self.preview.as_ref().is_none_or(|(k, g, _)| *k != key || *g != generation) {
                let r = if self.find.is_empty() {
                    Err(String::new())
                } else {
                    mapache_editor::replace::Replace::from_params(&params).and_then(|_| editor.run(&ActionCall::new("tag.replace_preview", params.clone())))
                };
                self.preview = Some((key, generation, r));
            }
            ui.add_space(crate::theme::space::M);
            let mut ready = false;
            match &self.preview {
                Some((_, _, Ok(v))) => {
                    let objects = v["objects"].as_u64().unwrap_or(0);
                    let tags = v["tags"].as_u64().unwrap_or(0);
                    ready = objects > 0;
                    ui.label(crate::theme::strong(trnf("{n} tag in {objects}", "{n} tags in {objects}", tags as usize, &[("objects", &trn("{n} object", "{n} objects", objects as usize))]), crate::theme::size::SECTION));
                    crate::ui::Scroll::vertical().max_height(220.0).show(ui, |ui| {
                        for c in v["changes"].as_array().into_iter().flatten().take(200) {
                            let id = c["id"].as_str().unwrap_or("");
                            let from = c["from"].as_str().unwrap_or("");
                            let to = c["to"].as_str().map_or_else(|| tr("(removed)").to_string(), str::to_string);
                            let line = if self.keys { format!("{id}  {from} → {to}") } else { format!("{id}  {}: {from} → {to}", c["key"].as_str().unwrap_or("")) };
                            let tip = format!("{line}\n{}", tr("Click: select it"));
                            let r = ui.add(egui::Label::new(RichText::new(line).monospace().size(crate::theme::size::SMALL)).truncate().sense(egui::Sense::click()));
                            if r.on_hover_text(tip).clicked() {
                                out = Some(ActionCall::new("selection.set", json!({ "ids": [id] })));
                            }
                        }
                        if tags > 200 {
                            ui.label(crate::theme::hint(trn("… and {n} more", "… and {n} more", (tags - 200) as usize)));
                        }
                    });
                    if objects as usize >= crate::review::MANY_AT_ONCE {
                        crate::review::automated_edit_hint(ui);
                    }
                    let conflicts = v["conflicts"].as_array().map_or(0, Vec::len);
                    if conflicts > 0 {
                        crate::ui::notice_raw(ui, crate::ui::Status::Warning, &trn("{n} key not renamed because the object already has the new key with another value", "{n} keys not renamed because the objects already have the new key with another value", conflicts));
                    }
                }
                Some((_, _, Err(e))) if !e.is_empty() => {
                    crate::ui::notice_raw(ui, crate::ui::Status::Error, &tr_msg(e));
                }
                _ => {
                    ui.label(crate::theme::hint(tr("Type what to find, and what would change shows here.")));
                }
            }
            let close = crate::theme::dialog_buttons(
                ui,
                |ui| ui.button(tr("Close")).clicked(),
                |ui| {
                    if crate::ui::primary_button_if(ui, ready, icons::with("replace", tr("Replace"))).on_hover_text(tr("All at once, so one undo takes it back")).clicked() {
                        out = Some(ActionCall::new("tag.replace", self.params()));
                    }
                },
            );
            if close {
                self.open = false;
            }
        });
        if !open {
            self.open = false;
        }
        out
    }
}
