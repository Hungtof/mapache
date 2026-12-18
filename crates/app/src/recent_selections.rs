use eframe::egui;
use mapache_core::{DataSet, Prim};
use mapache_editor::{ActionCall, Editor};
use serde_json::json;

use crate::i18n::{tr, trf, trn};
use crate::icons;

const LOOKED_AT: usize = 300;

#[derive(Default)]
pub struct RecentSelections {
    pub hover: Vec<Prim>,
    rows: Option<(Key, Rows)>,
    naming: Option<(usize, String, bool)>,
}

#[derive(Default)]
struct Rows {
    pins: Vec<(Vec<Prim>, String)>,
    recent: Vec<(Vec<Prim>, String)>,
}

type Key = (u64, u64, Vec<(std::time::SystemTime, usize)>, u64);

impl RecentSelections {
    pub fn ui(&mut self, ui: &mut egui::Ui, rect: egui::Rect, editor: &Editor) -> Vec<ActionCall> {
        let mut hover = Vec::new();
        let layer = editor.layer();
        let empty = layer.is_none_or(|l| l.selection_history().entries().next().is_none() && l.selection_history().pins().is_empty());
        let mut out = Vec::new();
        let mut renamed = None;
        let tip = format!("{}\n{}", crate::keymap::with_key(tr("Previous selection"), "selection.back"), crate::keymap::with_key(tr("Next selection"), "selection.forward"));
        let click_tip = trf("Click selects it again, {shift}+click adds it to the selection", &[("shift", &icons::shortcut("Shift"))]);
        let mut open = false;
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
            ui.add_enabled_ui(!empty, |ui| {
                let button = egui::Button::new(icons::icon("mouse-pointer-click")).frame(false);
                let r = crate::ui::menu_with(ui, button, true, |ui| {
                    open = true;
                    let Some(l) = layer else { return };
                    self.rows(editor, l);
                    let Some((_, rows)) = &self.rows else { return };
                    let h = l.selection_history();
                    let current = h.current();
                    let whens: Vec<std::time::SystemTime> = h.entries().map(|e| e.when).collect();
                    ui.set_width(crate::ui::width::INPUT_LG);
                    if !rows.pins.is_empty() {
                        ui.label(crate::ui::hint(tr("Pinned")));
                    }
                    for (i, ((prims, text), pin)) in rows.pins.iter().zip(h.pins()).enumerate() {
                        if let Some((at, buf, focus)) = &mut self.naming
                            && *at == i
                        {
                            let r = ui.add(crate::ui::TextEdit::singleline(buf).desired_width(f32::INFINITY).hint_text(text.as_str()));
                            if std::mem::take(focus) {
                                r.request_focus();
                            }
                            if r.lost_focus() {
                                if !ui.input(|i| i.key_pressed(egui::Key::Escape)) && buf.trim() != pin.name {
                                    renamed = Some(ActionCall::new("selection.rename_pin", json!({ "index": i, "name": buf.trim() })));
                                }
                                self.naming = None;
                            }
                            continue;
                        }
                        let (shown, note) = if pin.name.is_empty() { (text.clone(), String::new()) } else { (pin.name.clone(), trn("{n} object", "{n} objects", prims.len())) };
                        let (r, icons) = crate::ui::list_row_actions(ui, false, &shown, &note, prims.is_empty(), &["pencil", "pin-off"]);
                        if ui.rect_contains_pointer(r.rect) {
                            hover.clone_from(prims);
                        }
                        if let [rename, unpin] = &icons[..] {
                            if rename.clone().on_hover_text(tr("Rename")).clicked() {
                                if let Some(call) = rename_call(self.naming.take(), h.pins()) {
                                    renamed = Some(call);
                                }
                                self.naming = Some((i, pin.name.clone(), true));
                            }
                            if unpin.clone().on_hover_text(tr("Unpin")).clicked() {
                                out.push(ActionCall::new("selection.unpin", json!({ "index": i })));
                            }
                        }
                        if r.on_hover_text(&click_tip).clicked() {
                            let add = ui.input(|i| i.modifiers.shift);
                            out.push(ActionCall::new("selection.restore", json!({ "index": i, "pinned": true, "add": add })));
                            ui.close();
                        }
                    }
                    if rows.recent.iter().any(|(prims, _)| !prims.is_empty()) {
                        ui.label(crate::ui::hint(tr("Recent selections")));
                    }
                    for (i, ((prims, text), when)) in rows.recent.iter().zip(&whens).enumerate() {
                        if prims.is_empty() {
                            continue;
                        }
                        let is_pinned = rows.pins.iter().any(|(p, _)| mapache_editor::selection_history::same_objects(p, prims));
                        let actions: &[&str] = if is_pinned { &[] } else { &["pin"] };
                        let (r, icons) = crate::ui::list_row_actions(ui, current == Some(i), text, &crate::history_list::ago(*when), false, actions);
                        if ui.rect_contains_pointer(r.rect) {
                            hover.clone_from(prims);
                        }
                        if let [pin] = &icons[..]
                            && pin.clone().on_hover_text(tr("Pin it and name it")).clicked()
                        {
                            out.push(ActionCall::new("selection.pin", json!({ "recent": i })));
                            self.naming = Some((h.pins().len(), String::new(), true));
                        }
                        if r.on_hover_text(&click_tip).clicked() {
                            let add = ui.input(|i| i.modifiers.shift);
                            out.push(ActionCall::new("selection.restore", json!({ "index": i, "add": add })));
                            ui.close();
                        }
                    }
                });
                r.response.on_hover_text(format!("{}\n{tip}", tr("Recent selections")));
            });
        });
        if !open && self.naming.is_some() {
            let naming = self.naming.take();
            if let Some(l) = layer
                && !ui.input(|i| i.key_pressed(egui::Key::Escape))
            {
                renamed = rename_call(naming, l.selection_history().pins());
            }
        }
        self.hover = hover;
        out.splice(0..0, renamed);
        out
    }

    fn rows(&mut self, editor: &Editor, l: &mapache_editor::Layer) {
        let h = l.selection_history();
        let key: Key = (l.uid, l.ds.generation(), h.entries().map(|e| (e.when, e.prims.len())).collect(), h.pins_version());
        if self.rows.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let row = |prims: &[Prim]| {
            let live: Vec<Prim> = prims.iter().copied().filter(|&p| l.ds.is_live(p)).collect();
            let text = if live.is_empty() { String::new() } else { describe(editor, &l.ds, &live) };
            (live, text)
        };
        let mut rows = Rows { pins: h.pins().iter().map(|p| row(&p.prims)).collect(), recent: h.entries().map(|e| row(&e.prims)).collect() };
        for (live, text) in &mut rows.pins {
            if live.is_empty() {
                *text = tr("None of its objects are left").to_string();
            }
        }
        self.rows = Some((key, rows));
    }
}

fn rename_call(naming: Option<(usize, String, bool)>, pins: &[mapache_editor::selection_history::Pin]) -> Option<ActionCall> {
    let (i, buf, _) = naming?;
    let was = &pins.get(i)?.name;
    (buf.trim() != was).then(|| ActionCall::new("selection.rename_pin", json!({ "index": i, "name": buf.trim() })))
}

fn describe(editor: &Editor, ds: &DataSet, live: &[Prim]) -> String {
    if let [p] = live {
        return crate::view3d::pointed_name(ds, *p);
    }
    let some = &live[..live.len().min(LOOKED_AT)];
    let mut parts = vec![trn("{n} object", "{n} objects", live.len())];
    let first = editor.presets.match_prim(ds, some[0]);
    if let Some(r) = first.filter(|&r| some.iter().all(|&p| editor.presets.match_prim(ds, p) == Some(r))) {
        parts.push(crate::props::kind_named(editor, r, false));
    }
    if let Some(name) = ds.tag(some[0], "name").filter(|n| some.iter().all(|&p| ds.tag(p, "name") == Some(*n))) {
        parts.push(name.to_string());
    }
    parts.join(" · ")
}
