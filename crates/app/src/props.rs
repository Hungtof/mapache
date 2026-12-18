use std::collections::BTreeMap;

use crate::icons;
use eframe::egui::{self, Color32, RichText};
use mapache_core::{DataSet, Prim};
use mapache_editor::{ActionCall, Editor};
use mapache_presets::{geometries_for, geometry_of, FieldKind, PresetRef};
use rustc_hash::FxHashMap;
use serde_json::{json, Map, Value};
use crate::i18n::{tr, tr_msg, trf, trn};

const MIXED: &str = "‹mixed›";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelKey(u64, u64);

impl SelKey {
    pub fn of(l: &mapache_editor::Layer) -> SelKey {
        SelKey(l.ds.generation(), l.selection_version())
    }
}

struct Shown {
    key: SelKey,
    tags: std::rc::Rc<BTreeMap<String, Option<String>>>,
    measured: Option<String>,
    here: Option<mapache_presets::Here<'static>>,
    countries: Vec<String>,
    geometries: Vec<mapache_presets::Geometry>,
}

#[derive(Default)]
pub struct Props {
    pub tags_copied: bool,
    pub drag_pans: bool,
    pub pad_pans: bool,
    pub shortcut_tips: bool,
    coords_dragged: Option<(Prim, [f64; 2])>,
    coords_mark: Option<mapache_editor::module::Mark>,
    coords_cancelled: bool,
    shown: Option<Shown>,
    button_marks: Vec<mapache_editor::module::Mark>,
    gap_mark: Option<mapache_editor::module::Mark>,
    join_marks: Vec<mapache_editor::module::Mark>,
    kept_gap: Option<(Prim, u64, mapache_editor::module::Mark)>,
    text: String,
    fields: FxHashMap<String, String>,
    as_place: rustc_hash::FxHashSet<String>,
    address_near: Option<(Option<String>, std::rc::Rc<Vec<mapache_presets::address::Near>>)>,
    pub(crate) search: Option<String>,
    search_for: u64,
    focus_search: bool,
    text_mode: bool,
    rows: FxHashMap<String, (String, String)>,
    new_row: (String, String),
    role_edit: Option<(Prim, usize, String)>,
    moved: Option<(Prim, usize, usize, std::time::Instant)>,
    member_drag: Option<(Prim, Vec<usize>, String, u64)>,
    went: Option<(Prim, usize)>,
    picked: Option<crate::members_list::Picked>,
    came_from: Option<(Prim, Vec<usize>)>,
    members_copied: Option<CopiedMembers>,
    role_for: Option<String>,
    links: Option<((Prim, u64), Vec<crate::continuity::Link>)>,
    sortable: Option<((Prim, u64), bool)>,
    pub members_list: Option<egui::Id>,
    pub picked_prims: Vec<Prim>,
    add_rel: (Vec<Prim>, String, String),
    rel_found: Option<RelFound>,
    member_of: Option<MemberOf>,
    solo: Option<(SelKey, std::sync::Arc<[mapache_core::OsmId]>, bool)>,
    pub wants_history: bool,
    pub wants_isolate: bool,
    connected: Option<((u64, u64), Vec<Prim>)>,
    scrolls: bool,
    pub preview_call: Option<ActionCall>,
    suggest: Option<(String, egui::Rect, egui::Id)>,
    suggest_sel: Option<usize>,
    tab_to: Option<usize>,
    counts: Option<(u64, FxHashMap<String, Vec<(String, usize)>>)>,
    pub favorites: Vec<String>,
    pub recent: Vec<String>,
    pub prefs_changed: bool,
    inspectors: Option<(SelKey, Vec<mapache_editor::module::Inspector>)>,
    inspecting: bool,
    key_issues: Vec<mapache_validator::Issue>,
    form_keys: Vec<(String, String)>,
    reveal: Option<(String, String, u64)>,
    pub wiki_request: Option<(String, Option<String>)>,
    pub hover: Vec<Prim>,
    pub focus: Option<Vec<Prim>>,
    pub fit: Option<Vec<Prim>>,
    map_mode_for: Option<(u64, usize, usize)>,
    auto_mode_for: Option<u64>,
    pub click: Option<(String, String, bool, Value)>,
    aiming: Option<(String, Vec<Prim>)>,
    members_mode: Option<Prim>,
    members_mode_new: bool,
    merge_from: Option<Prim>,
    pub click_once: bool,
    pub photos_near: Vec<(usize, String)>,
    pub photo_layers: bool,
    pub panoramax: String,
    pub open_photo: Option<usize>,
    pub hints: crate::tag_hints::TagHints,
    wikidata: crate::wikidata::Wikidata,
}

struct Suggestion {
    text: String,
    count: Option<String>,
    about: Option<String>,
}

const RECENT: usize = 12;

impl Props {
    pub fn refresh_inspectors(&mut self) {
        self.inspectors = None;
    }
    pub fn open_type_search(&mut self, editor: &Editor) {
        self.search = Some(String::new());
        self.search_for = editor.layer().map_or(0, |l| l.selection_version());
        self.focus_search = true;
    }

    pub fn note_used(&mut self, id: &str) {
        self.recent.retain(|r| r != id);
        self.recent.insert(0, id.to_string());
        self.recent.truncate(RECENT);
        self.prefs_changed = true;
    }

    fn toggle_favorite(&mut self, id: &str) {
        if self.favorites.iter().any(|f| f == id) {
            self.favorites.retain(|f| f != id);
        } else {
            self.favorites.push(id.to_string());
        }
        self.prefs_changed = true;
    }
}

fn common_tags(ds: &DataSet, sel: &[Prim]) -> BTreeMap<String, Option<String>> {
    let mut seen: rustc_hash::FxHashMap<mapache_core::Sym, (Option<mapache_core::Sym>, usize)> = Default::default();
    for &p in sel {
        for &(k, v) in ds.tags(p) {
            let (slot, n) = seen.entry(k).or_insert((Some(v), 0));
            *n += 1;
            if *slot != Some(v) {
                *slot = None;
            }
        }
    }
    seen.into_iter().map(|(k, (v, n))| (ds.str(k).to_string(), v.filter(|_| n == sel.len()).map(|v| ds.str(v).to_string()))).collect()
}

fn text_edit(tags: &BTreeMap<String, Option<String>>, parsed: &[(String, String)]) -> Result<(Map<String, Value>, Vec<(String, String)>), String> {
    for (i, (k, _)) in parsed.iter().enumerate() {
        if parsed[..i].iter().any(|(pk, _)| pk == k) {
            return Err(trf("{key} is on more than one line", &[("key", k)]));
        }
    }
    let written = |k: &String| parsed.iter().any(|(pk, _)| pk == k);
    let gone: Vec<&String> = tags.iter().filter(|(k, v)| v.is_none() && !written(k)).map(|(k, _)| k).collect();
    let new: Vec<&String> = parsed.iter().filter(|(k, v)| v == MIXED && tags.get(k) != Some(&None)).map(|(k, _)| k).collect();
    if !new.is_empty() && new.len() != gone.len() {
        return Err(trf("A key written with {mixed} takes the values of a {mixed} key it replaces, line for line", &[("mixed", &MIXED)]));
    }
    let renames: Vec<(String, String)> = gone.iter().zip(&new).map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let mut changes = Map::new();
    for (k, v) in parsed {
        if v != MIXED && tags.get(k) != Some(&Some(v.clone())) {
            changes.insert(k.clone(), if v.is_empty() { Value::Null } else { json!(v) });
        }
    }
    for k in tags.keys() {
        if !written(k) && !renames.iter().any(|(from, _)| from == k) {
            changes.insert(k.clone(), Value::Null);
        }
    }
    Ok((changes, renames))
}

fn tags_text(tags: &BTreeMap<String, Option<String>>) -> String {
    tags.iter()
        .map(|(k, v)| format!("{k}={}", v.as_deref().unwrap_or(MIXED)))
        .collect::<Vec<_>>()
        .join("\n")
}

const CONNECTED_FOR: usize = 50;

const OFTEN: usize = 10;

fn wiki_relations(p: &mapache_io::wiki_pack::Pack, tags: &BTreeMap<String, Option<String>>) -> (BTreeMap<String, String>, Vec<String>) {
    let mut implied = BTreeMap::new();
    let mut often: Vec<String> = Vec::new();
    for (k, v) in tags {
        let Some(v) = v else { continue };
        for t in p.implies(k, Some(v)) {
            if let Some((ik, iv)) = t.split_once('=')
                && tags.get(ik).is_some_and(|x| x.as_deref() == Some(iv))
            {
                implied.entry(ik.to_string()).or_insert_with(|| format!("{k}={v}"));
            }
        }
        for t in p.combination(k, Some(v)) {
            let key = t.split_once('=').map_or(t.as_str(), |(k, _)| k);
            if !tags.contains_key(key) && !often.contains(t) && often.len() < OFTEN {
                often.push(t.clone());
            }
        }
    }
    (implied, often)
}

fn replacement(key: &str, value: &str, whole_key: bool, with: &str, tags: &BTreeMap<String, Option<String>>) -> Option<(Map<String, Value>, Vec<String>)> {
    let parts: Vec<(&str, Option<&str>)> = with.split(" + ").map(str::trim).map(|t| t.split_once('=').map_or((t, None), |(k, v)| (k, Some(v)))).collect();
    let name = |t: &str| !t.is_empty() && !t.contains(['*', '+', '#']);
    if !parts.iter().all(|(k, v)| name(k) && !k.contains(char::is_whitespace) && v.is_none_or(name)) {
        return None;
    }
    let bare = parts.iter().filter(|(_, v)| v.is_none()).count();
    let mut add = Map::new();
    let mut left = Vec::new();
    for (k, v) in &parts {
        let has = tags.get(*k).filter(|_| *k != key);
        match v {
            Some(v) => drop(add.insert(k.to_string(), json!(v))),
            None if whole_key && bare == 1 => {
                if has.is_some_and(|x| x.as_deref() != Some(value)) {
                    return None;
                }
                add.insert(k.to_string(), json!(value));
            }
            None if has.is_some_and(Option::is_some) => {}
            None => left.push(k.to_string()),
        }
    }
    if left.is_empty() {
        add.entry(key.to_string()).or_insert(Value::Null);
        return Some((add, left));
    }
    let overwrites = add.contains_key(key);
    add.retain(|k, v| tags.get(k).and_then(Option::as_deref) != v.as_str());
    (!overwrites).then_some((add, left))
}

fn outdated_note(ui: &mut egui::Ui, key: &str, value: Option<&str>, o: &mapache_io::wiki::Outdated, tags: &BTreeMap<String, Option<String>>) -> Option<Map<String, Value>> {
    let mut picked = None;
    let status = tr(&o.status);
    let text = if o.whole_key {
        trf("The wiki marks the key {key} as {status}", &[("key", &key), ("status", &status)])
    } else {
        trf("The wiki marks {tag} as {status}", &[("tag", &format!("{key}={}", value.unwrap_or(""))), ("status", &status)])
    };
    crate::ui::notice_small(ui, crate::ui::Status::Warning, &text);
    if o.replaced_by.is_empty() {
        return None;
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(crate::theme::hint(tr("Use instead:")));
        for r in o.replaced_by.iter().take(4) {
            let Some((changes, left)) = value.and_then(|v| replacement(key, v, o.whole_key, r, tags)) else {
                ui.label(RichText::new(r).monospace().weak());
                continue;
            };
            if changes.is_empty() {
                ui.label(RichText::new(left.join(" + ")).monospace().weak()).on_hover_text(tr("Fill it in, then the old tag can be replaced"));
                continue;
            }
            let (text, tip) = if left.is_empty() {
                (r.clone(), tr("Replace it").to_string())
            } else {
                let adds = changes.iter().map(|(k, v)| format!("{k}={}", v.as_str().unwrap_or_default())).collect::<Vec<_>>().join(" + ");
                (adds, trf("Add it. The old tag stays until you fill in {keys} too", &[("keys", &left.join(", "))]))
            };
            if ui.small_button(RichText::new(text).monospace()).on_hover_text(tip).clicked() {
                picked = Some(changes);
            }
            if !left.is_empty() {
                ui.label(RichText::new(format!("+ {}", left.join(" + "))).monospace().weak());
            }
        }
    });
    picked
}

fn yes_or_no(options: &[String]) -> bool {
    options.len() == 2 && options.iter().any(|o| o == "no") && options.iter().any(|o| o == "yes")
}

fn no_before_yes(options: &[String]) -> Vec<&String> {
    let mut v: Vec<&String> = options.iter().collect();
    if let (Some(y), Some(n)) = (v.iter().position(|o| *o == "yes"), v.iter().position(|o| *o == "no"))
        && y < n
    {
        v.swap(y, n);
    }
    v
}

fn set_tags(changes: Map<String, Value>) -> Option<ActionCall> {
    (!changes.is_empty()).then(|| ActionCall::new("edit.set_tags", json!({ "tags": changes })))
}

impl Props {
    fn suggestions(&mut self, ctx: &egui::Context, editor: &Editor, ds: &DataSet, key: Option<&str>, typed: &str) -> Vec<Suggestion> {
        const MAX: usize = 10;
        const LOCAL: usize = 5;
        let generation = ds.generation();
        if self.counts.as_ref().is_none_or(|(g, _)| *g != generation) {
            self.counts = Some((generation, FxHashMap::default()));
        }
        let cache = &mut self.counts.as_mut().unwrap().1;
        let id = key.unwrap_or("").to_string();
        let used = cache
            .entry(id)
            .or_insert_with(|| match key {
                Some(k) => ds.value_counts(k),
                None => ds.key_counts(),
            })
            .clone();
        let osm = match key {
            Some(k) => self.hints.values(ctx, k),
            None => self.hints.keys(ctx, typed),
        };
        let t = typed.trim().to_lowercase();
        let q = crate::i18n::Search::new(typed);
        let wanted = |s: &str| s.to_lowercase() != t && q.finds(s);
        let mut out: Vec<Suggestion> = Vec::new();
        for (v, _) in used.iter().filter(|(v, _)| wanted(v)).take(LOCAL) {
            out.push(Suggestion { text: v.clone(), count: None, about: None });
        }
        for u in osm.iter().filter(|u| wanted(&u.text)) {
            let count = Some(mapache_io::taginfo::short_count(u.count));
            if let Some(o) = out.iter_mut().find(|o| o.text == u.text) {
                o.count = count;
                o.about = u.description.clone();
            } else if out.len() < MAX {
                out.push(Suggestion { text: u.text.clone(), count, about: u.description.clone() });
            }
        }
        if let Some(k) = key {
            for v in editor.presets.options_for_key(k) {
                if out.len() < MAX && wanted(&v) && !out.iter().any(|o| o.text == v) {
                    out.push(Suggestion { text: v, count: None, about: None });
                }
            }
        }
        out
    }

    fn role_suggestions(&mut self, ctx: &egui::Context, editor: &Editor, ds: &DataSet, r: mapache_core::RelIdx, typed: &str) -> Vec<Suggestion> {
        const MAX: usize = 10;
        let rp = Prim::Relation(r);
        let rtype = ds.tag(rp, "type").unwrap_or_default().to_string();
        let kind = ds.tag(rp, &rtype).map(str::to_string);
        let generation = ds.generation();
        if self.counts.as_ref().is_none_or(|(g, _)| *g != generation) {
            self.counts = Some((generation, FxHashMap::default()));
        }
        let cache = &mut self.counts.as_mut().unwrap().1;
        let local = cache
            .entry(format!("\nroles {rtype}={}", kind.as_deref().unwrap_or("")))
            .or_insert_with(|| {
                let mut n: FxHashMap<String, usize> = FxHashMap::default();
                for o in ds.relation_indices().filter(|&o| ds.is_live(Prim::Relation(o))) {
                    let op = Prim::Relation(o);
                    if ds.tag(op, "type").unwrap_or_default() != rtype || ds.tag(op, &rtype) != kind.as_deref() {
                        continue;
                    }
                    for m in &ds.relation(o).members {
                        *n.entry(ds.str(m.role).to_string()).or_default() += 1;
                    }
                }
                let mut v: Vec<(String, usize)> = n.into_iter().collect();
                v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
                v
            })
            .clone();
        let preset: Vec<String> = editor.presets.match_prim(ds, rp).map(|x| editor.presets.get(x).roles.iter().map(|r| r.role.clone()).collect()).unwrap_or_default();
        let osm = self.hints.roles(ctx, &rtype);
        let t = typed.trim().to_lowercase();
        let q = crate::i18n::Search::new(typed);
        let wanted = |s: &str| !s.is_empty() && s.to_lowercase() != t && q.finds(s);
        let mut out: Vec<Suggestion> = Vec::new();
        for v in local.iter().map(|(v, _)| v).chain(&preset) {
            if out.len() < MAX && wanted(v) && !out.iter().any(|o| o.text == *v) {
                out.push(Suggestion { text: v.clone(), count: None, about: None });
            }
        }
        for u in osm.iter().filter(|u| wanted(&u.text)) {
            let count = Some(mapache_io::taginfo::short_count(u.count));
            if let Some(o) = out.iter_mut().find(|o| o.text == u.text) {
                o.count = count;
            } else if out.len() < MAX {
                out.push(Suggestion { text: u.text.clone(), count, about: None });
            }
        }
        out
    }

    fn suggestion_popup(&mut self, ui: &egui::Ui, id: &str, items: &[Suggestion]) -> Option<String> {
        self.suggestion_picked(ui, id, items).map(|k| items[k].text.clone())
    }

    fn suggestion_picked(&mut self, ui: &egui::Ui, id: &str, items: &[Suggestion]) -> Option<usize> {
        let (sid, rect, field) = self.suggest.clone()?;
        if sid != id || items.is_empty() {
            return None;
        }
        let mut picked = None;
        let n = items.len();
        let (down, up, enter) = ui.ctx().input_mut(|i| {
            (i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown), i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp), self.suggest_sel.is_some() && i.key_pressed(egui::Key::Enter))
        });
        if down {
            self.suggest_sel = Some(self.suggest_sel.map_or(0, |k| (k + 1).min(n - 1)));
        }
        if up {
            self.suggest_sel = self.suggest_sel.and_then(|k| k.checked_sub(1));
        }
        let sel = self.suggest_sel.filter(|&k| k < n);
        if enter {
            picked = sel;
        }
        let pad = crate::theme::space::S;
        let font = egui::TextStyle::Monospace.resolve(ui.style());
        let small = egui::FontId::proportional(crate::theme::size::SMALL);
        let need = ui.ctx().fonts_mut(|f| {
            items
                .iter()
                .map(|s| {
                    let t = f.layout_no_wrap(s.text.clone(), font.clone(), egui::Color32::WHITE).size().x;
                    let c = s.count.as_ref().map_or(0.0, |c| f.layout_no_wrap(c.clone(), small.clone(), egui::Color32::WHITE).size().x + 2.0 * pad);
                    t + c + 2.0 * pad
                })
                .fold(0.0f32, f32::max)
        });
        let screen = ui.ctx().content_rect();
        let w = need.max(rect.width() - 8.0).min(screen.width() - 16.0);
        let x = rect.left().min(screen.right() - w - 16.0).max(screen.left());
        let r = egui::Area::new(egui::Id::unique(("suggest", id))).fixed_pos(egui::pos2(x, rect.bottom() + 2.0)).order(egui::Order::Foreground).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(4.0).show(ui, |ui| {
                ui.set_min_width(w);
                ui.spacing_mut().item_spacing.y = 0.0;
                for (k, s) in items.iter().enumerate() {
                    let (row, resp) = crate::theme::row_sized(ui, egui::vec2(w, crate::theme::ROW), sel == Some(k), false);
                    if sel == Some(k) {
                        resp.scroll_to_me(None);
                    }
                    ui.painter().text(row.left_center() + egui::vec2(pad, 0.0), egui::Align2::LEFT_CENTER, &s.text, font.clone(), ui.visuals().text_color());
                    if let Some(c) = &s.count {
                        ui.painter().text(row.right_center() - egui::vec2(pad, 0.0), egui::Align2::RIGHT_CENTER, c, small.clone(), ui.visuals().weak_text_color());
                    }
                    let resp = match &s.about {
                        Some(a) => resp.on_hover_text(a),
                        None => resp,
                    };
                    if resp.clicked() {
                        picked = Some(k);
                    }
                }
            });
        });
        let elsewhere = ui.ctx().memory(|m| m.focused() != Some(field));
        if picked.is_some() || ui.input(|i| i.key_pressed(egui::Key::Escape)) || (!r.response.hovered() && elsewhere) {
            self.suggest = None;
            self.suggest_sel = None;
        }
        picked
    }

    fn over_suggestions(ctx: &egui::Context, id: &str) -> bool {
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(("suggest", id)));
        ctx.pointer_latest_pos().is_some_and(|p| ctx.layer_id_at(p) == Some(layer))
    }

    fn tags_table_ui(&mut self, ui: &mut egui::Ui, editor: &Editor, ds: &DataSet, tags: &BTreeMap<String, Option<String>>, out: &mut Vec<ActionCall>) {
        let edited = edited_tags(editor, ds);
        const ROW: f32 = crate::theme::ROW;
        let gap = crate::theme::space::S;
        let full = ui.available_width();
        let mono = egui::TextStyle::Monospace;
        let char_w = {
            let font = mono.resolve(ui.style());
            ui.fonts_mut(|f| f.glyph_width(&font, 'm'))
        };
        let key_w = (full * 0.44).max(60.0).floor();
        let val_w = (full - key_w).max(60.0);
        let fits = |text: &str, w: f32| text.chars().count() as f32 * char_w + 14.0 <= w;
        let margin = egui::Margin::symmetric(6, 0);
        let cell = egui::Frame::NONE.inner_margin(margin);
        let mut changes = Map::new();
        ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
        let known: BTreeMap<&str, &str> = tags.iter().filter_map(|(k, v)| Some((k.as_str(), v.as_deref()?))).collect();
        let upgrade = mapache_validator::upgrade_tags(&known);
        if let Some(u) = &upgrade {
            ui.horizontal_wrapped(|ui| {
                let what = match (u.removed.is_empty(), u.added.is_empty()) {
                    (false, false) => format!("{} → {}", u.removed.join(", "), u.added.join(", ")),
                    (false, true) => u.removed.join(", "),
                    _ => format!("+ {}", u.added.join(", ")),
                };
                crate::ui::notice_small(ui, crate::ui::Status::Warning, &trf("Outdated: {tags}", &[("tags", &what)]));
                if ui.button(tr("Upgrade tags")).clicked() {
                    changes.extend(u.changes.clone());
                }
            });
        }
        let covered: Vec<&str> = upgrade.iter().flat_map(|u| u.removed.iter()).filter_map(|t| t.split('=').next()).collect();
        let listed: Vec<(String, Option<String>)> = tags.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        let wiki = self.hints.outdated(ui.ctx(), &listed);
        let pack = crate::tag_hints::pack();
        let (implied, often) = pack.as_deref().map(|p| wiki_relations(p, tags)).unwrap_or_default();
        let tab = ui.input(|i| i.key_pressed(egui::Key::Tab) && !i.modifiers.any());
        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let left = ui.cursor().left();
        let table_top = ui.cursor().top();
        let table_bg = ui.painter().add(egui::Shape::Noop);
        let mut rows_at: Vec<egui::Rect> = Vec::new();
        let mut outlines: Vec<(egui::Rect, egui::Stroke)> = Vec::new();
        ui.spacing_mut().item_spacing.y = 1.0;
        for (i, (k, v)) in tags.iter().enumerate() {
            let shown_v = v.clone().unwrap_or_default();
            let (kb, vb) = self.rows.entry(k.clone()).or_insert_with(|| (k.clone(), shown_v.clone()));
            let state = edited.get(k.as_str());
            let row_rect = egui::Rect::from_min_size(egui::pos2(left, ui.cursor().top()), egui::vec2(full, ROW));
            let pointed = ui.rect_contains_pointer(row_rect);
            let hover_fill = crate::ui::color::row_hover(ui);
            if pointed {
                ui.painter().rect_filled(row_rect.shrink(1.0), 0.0, hover_fill);
            }
            let row = ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (key_color, value_color) = match state {
                    Some(Edited::Added) => (Some(crate::review::ink(ui, crate::review::CREATED)), Some(crate::review::ink(ui, crate::review::CREATED))),
                    Some(Edited::Changed(_)) => (None, Some(crate::review::ink(ui, crate::review::MODIFIED))),
                    None => (None, None),
                };
                let key_fits = fits(kb, key_w);
                let kr = ui
                    .add_sized([key_w, ROW], crate::ui::TextEdit::singleline(kb).frame(cell).font(mono.clone()).align(egui::Align2::LEFT_CENTER).text_color(key_color.unwrap_or(ui.visuals().weak_text_color())))
                    .on_hover_cursor(egui::CursorIcon::Text);
                let kr = if key_fits || kr.has_focus() { kr } else { kr.on_hover_text(k.as_str()) };
                let hint = if v.is_none() { MIXED } else { "" };
                let value_fits = fits(vb, val_w);
                let mut value_edit = crate::ui::TextEdit::singleline(vb).frame(cell).font(mono.clone()).align(egui::Align2::LEFT_CENTER).hint_text(hint);
                if let Some(c) = value_color {
                    value_edit = value_edit.text_color(c);
                }
                let color = issue_color(ui, &self.key_issues, &[k.as_str()]);
                let vr = ui.add_sized([val_w, ROW], value_edit).on_hover_cursor(egui::CursorIcon::Text);
                if let Some(c) = color.filter(|_| !vr.has_focus()) {
                    outlines.push((vr.rect, egui::Stroke::new(1.0, c)));
                }
                let vr = if value_fits || vr.has_focus() { vr } else { vr.on_hover_text(shown_v.as_str()) };
                let vr = match state {
                    Some(Edited::Added) if !vr.has_focus() => vr.on_hover_text(tr("Added in this session")),
                    Some(Edited::Changed(old)) if !vr.has_focus() => vr.on_hover_text(trf("Changed in this session; it was “{old}”", &[("old", old)])),
                    _ => vr,
                };
                let (mut del, mut info) = (None, None);
                if pointed {
                    ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                    let icons = egui::Rect::from_min_max(egui::pos2(vr.rect.right() - 2.0 * ROW, vr.rect.top()), vr.rect.max);
                    ui.painter().rect_filled(icons.shrink(1.0), 0.0, hover_fill);
                    let square = |i: f32| egui::Rect::from_min_size(egui::pos2(icons.left() + i * ROW, icons.top()), egui::vec2(ROW, ROW));
                    let weak = ui.visuals().weak_text_color();
                    info = Some(ui.put(square(0.0), egui::Button::new(RichText::new(crate::icons::icon("book-open")).size(crate::theme::size::ROW_ICON).color(weak)).frame(true).frame_when_inactive(false)).on_hover_text(tr("What the OSM wiki says about it")));
                    del = Some(ui.put(square(1.0), egui::Button::new(RichText::new(crate::icons::icon("x")).size(crate::theme::size::ROW_ICON).color(weak)).frame(true).frame_when_inactive(false)).on_hover_text(tr("Delete tag")));
                }
                (kr, vr, del, info)
            });
            let (kr, vr, del, info) = row.inner;
            rows_at.push(row.response.rect);
            if self.tab_to == Some(i) {
                kr.request_focus();
                self.tab_to = None;
            }
            if tab && kr.has_focus() {
                vr.request_focus();
            } else if tab && vr.has_focus() {
                self.tab_to = Some(i + 1);
            }
            if info.as_ref().is_some_and(egui::Response::clicked) {
                self.wiki_request = Some((k.clone(), v.clone()));
            }
            let inset = egui::Rect::from_min_max(ui.cursor().min + egui::vec2(margin.left as f32, 0.0), egui::pos2(left + full - margin.right as f32, ui.max_rect().max.y));
            let noted = ui
                .scope_builder(egui::UiBuilder::new().max_rect(inset).layout(egui::Layout::top_down(egui::Align::Min)), |ui| {
                    ui.spacing_mut().item_spacing.y = crate::theme::space::XS;
                    if let Some(by) = implied.get(k) {
                        ui.label(crate::theme::hint(trf("{by} already implies it, says the wiki", &[("by", by)])));
                    }
                    key_issues(ui, &self.key_issues, &[k.as_str()], out);
                    if let (Some(f), Some(v)) = (editor.presets.value_field(k), v.as_deref().filter(|v| !v.trim().is_empty()))
                        && let Some(links) = value_links(f, v, warned(&self.key_issues, &[k.as_str()]), &self.panoramax)
                        && let Some(kept) = value_line(ui, &links, v, false)
                    {
                        return Some(Map::from_iter([(k.clone(), json!(kept))]));
                    }
                    if let Some(o) = wiki[i].as_ref().filter(|_| !covered.contains(&k.as_str())) {
                        return outdated_note(ui, k, v.as_deref(), o, tags);
                    }
                    None
                })
                .inner;
            if let Some(c) = noted {
                changes.extend(c);
                continue;
            }
            if del.as_ref().is_some_and(egui::Response::clicked) {
                changes.insert(k.clone(), Value::Null);
                continue;
            }
            let sid = format!("v:{k}");
            if vr.gained_focus() || (vr.has_focus() && vr.changed()) {
                self.suggest = Some((sid.clone(), vr.rect, vr.id));
                self.suggest_sel = None;
            }
            if let Some(sg) = self.suggest.as_mut().filter(|sg| sg.2 == vr.id) {
                sg.1 = vr.rect;
            }
            if self.suggest.as_ref().is_some_and(|(s, ..)| *s == sid) {
                let typed = self.rows.get(k).map(|r| r.1.clone()).unwrap_or_default();
                let items = self.suggestions(ui.ctx(), editor, ds, Some(k), &typed);
                if let Some(v) = self.suggestion_popup(ui, &sid, &items) {
                    if let Some(row) = self.rows.get_mut(k) {
                        row.1 = v.clone();
                    }
                    changes.insert(k.clone(), json!(v));
                    continue;
                }
            }
            let Some((kb, vb)) = self.rows.get_mut(k) else { continue };
            if (kr.lost_focus() || vr.lost_focus()) && escaped {
                *kb = k.clone();
                *vb = shown_v.clone();
            } else if kr.lost_focus() || vr.lost_focus() {
                let (nk, nv) = (kb.trim().to_string(), vb.trim().to_string());
                if nk != *k {
                    if nk.is_empty() {
                        changes.insert(k.clone(), Value::Null);
                    } else if nv.is_empty() || v.as_deref() == Some(nv.as_str()) {
                        out.push(ActionCall::new("edit.rename_key", json!({ "from": k, "to": nk })));
                        *kb = k.clone();
                    } else {
                        changes.insert(k.clone(), Value::Null);
                        changes.insert(nk, json!(nv));
                    }
                } else if v.as_deref() != Some(nv.as_str()) && !(v.is_none() && nv.is_empty()) {
                    changes.insert(nk, if nv.is_empty() { Value::Null } else { json!(nv) });
                }
            }
        }
        let (nk, nv) = &mut self.new_row;
        let (kr, vr) = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let kr = ui.add_sized([key_w, ROW], crate::ui::TextEdit::singleline(nk).frame(cell).font(mono.clone()).align(egui::Align2::LEFT_CENTER).hint_text(tr("+ key")));
                let vr = ui.add_sized([val_w, ROW], crate::ui::TextEdit::singleline(nv).frame(cell).font(mono.clone()).align(egui::Align2::LEFT_CENTER).hint_text(tr("value")));
                (kr, vr)
            })
            .inner;
        rows_at.push(egui::Rect::from_min_max(egui::pos2(left, kr.rect.top()), egui::pos2(left + full, kr.rect.bottom())));
        {
            let v = ui.visuals();
            let line = v.widgets.noninteractive.bg_stroke;
            let bottom = kr.rect.bottom();
            let rect = egui::Rect::from_min_max(egui::pos2(left, table_top), egui::pos2(left + full, bottom));
            ui.painter().set(table_bg, egui::epaint::RectShape::new(rect, crate::theme::radius::M, v.text_edit_bg_color(), v.widgets.inactive.bg_stroke, egui::StrokeKind::Inside));
            for (n, r) in rows_at.iter().enumerate() {
                if n > 0 {
                    ui.painter().hline(rect.x_range().shrink(1.0), r.top() - 0.5, line);
                }
                ui.painter().vline(left + key_w, r.y_range(), line);
            }
            for (r, stroke) in outlines {
                ui.painter().rect_stroke(r.shrink(1.0), crate::theme::radius::S, stroke, egui::StrokeKind::Inside);
            }
        }
        ui.spacing_mut().item_spacing.y = gap;
        if self.tab_to.is_some_and(|i| i >= tags.len()) {
            kr.request_focus();
            self.tab_to = None;
        }
        if tab && kr.has_focus() {
            vr.request_focus();
        }
        if kr.gained_focus() || (kr.has_focus() && kr.changed()) {
            self.suggest = Some(("k:new".into(), kr.rect, kr.id));
            self.suggest_sel = None;
        }
        if vr.gained_focus() || (vr.has_focus() && vr.changed()) {
            self.suggest = Some(("v:new".into(), vr.rect, vr.id));
            self.suggest_sel = None;
        }
        let (typed_k, typed_v) = (self.new_row.0.clone(), self.new_row.1.clone());
        if self.suggest.as_ref().is_some_and(|(s, ..)| s == "k:new") {
            let items = self.suggestions(ui.ctx(), editor, ds, None, &typed_k);
            if let Some(k) = self.suggestion_popup(ui, "k:new", &items) {
                self.new_row.0 = k;
                vr.request_focus();
            }
        }
        if self.suggest.as_ref().is_some_and(|(s, ..)| s == "v:new") && !typed_k.trim().is_empty() {
            let items = self.suggestions(ui.ctx(), editor, ds, Some(typed_k.trim()), &typed_v);
            if let Some(v) = self.suggestion_popup(ui, "v:new", &items) {
                self.new_row.1 = v;
            }
        }
        let (nk, nv) = &mut self.new_row;
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (kr.lost_focus() || vr.lost_focus()) && escaped {
            *nk = String::new();
            *nv = String::new();
        } else if (vr.lost_focus() || (kr.lost_focus() && !nv.trim().is_empty()) || enter) && !nk.trim().is_empty() && !nv.trim().is_empty() {
            changes.insert(nk.trim().to_string(), json!(nv.trim()));
            *nk = String::new();
            *nv = String::new();
            kr.request_focus();
        }
        if !often.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(crate::theme::hint(tr("Often with:")));
                for t in &often {
                    let b = ui.small_button(RichText::new(t).monospace()).on_hover_text(if t.contains('=') { tr("Add this tag") } else { tr("Add this key, then type its value") });
                    if b.clicked() {
                        match t.split_once('=') {
                            Some((k, v)) => {
                                changes.insert(k.to_string(), json!(v));
                            }
                            None => {
                                self.new_row = (t.clone(), String::new());
                                vr.request_focus();
                            }
                        }
                    }
                }
            });
        }
        out.extend(set_tags(changes));
    }

    fn tags_text_ui(&mut self, ui: &mut egui::Ui, tags: &BTreeMap<String, Option<String>>, out: &mut Vec<ActionCall>) {
        let r = ui.add(
            crate::ui::TextEdit::multiline(&mut self.text)
                .code_editor()
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .hint_text(tr("highway=residential\nname=Main Street")),
        );
        let mut problems = Vec::new();
        let parsed: Vec<(String, String)> = self
            .text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .filter_map(|l| match l.split_once('=') {
                Some((k, v)) if !k.trim().is_empty() => Some((k.trim().to_string(), v.trim().to_string())),
                _ => {
                    problems.push(trf("Missing \"=\" in: {line}", &[("line", &l)]));
                    None
                }
            })
            .collect();
        for p in &problems {
            let c = crate::theme::warning(ui);
            ui.label(RichText::new(p).color(c).small());
        }
        let edit = if problems.is_empty() { text_edit(tags, &parsed) } else { Err(String::new()) };
        if problems.is_empty()
            && let Err(p) = &edit
        {
            let c = crate::theme::warning(ui);
            ui.label(RichText::new(p).color(c).small());
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.text = tags_text(tags);
        } else if r.lost_focus()
            && let Ok((changes, renames)) = edit
        {
            out.extend(set_tags(changes));
            out.extend(renames.into_iter().map(|(from, to)| ActionCall::new("edit.rename_key", json!({ "from": from, "to": to }))));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn field_row(&mut self, ui: &mut egui::Ui, editor: &Editor, ds: &DataSet, f: &mapache_presets::Field, tags: &BTreeMap<String, Option<String>>, label_w: f32, out: &mut Vec<ActionCall>) {
        ui.horizontal_top(|ui| {
            let tip = match f.address_prefix() {
                Some(p) => format!("{p}:*"),
                None if f.keys.is_empty() => f.key.clone(),
                None => f.keys.join(", "),
            };
            ui.allocate_ui_with_layout(egui::vec2(label_w, crate::theme::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_size(egui::vec2(label_w, crate::theme::ROW));
                let name = crate::ui::field_label(&f.label);
                let label = ui.add(egui::Label::new(name).truncate().selectable(false).sense(egui::Sense::click())).on_hover_text(format!("{}\n{tip}\n{}", f.label, tr("Click: what the OSM wiki says")));
                if label.hovered() && !f.key.is_empty() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().hline(label.rect.x_range(), label.rect.bottom(), egui::Stroke::new(1.0, ui.visuals().weak_text_color()));
                }
                if label.clicked() && !f.key.is_empty() {
                    let value = tags.get(&f.key).cloned().flatten();
                    self.wiki_request = Some((f.key.clone(), value));
                }
            });
            ui.vertical(|ui| {
                let keys: Vec<&str> = std::iter::once(f.key.as_str()).chain(f.keys.iter().map(String::as_str)).collect();
                let color = issue_color(ui, &self.key_issues, &keys);
                crate::theme::flagged(ui, color, |ui| self.field_input(ui, editor, ds, f, tags, out));
                key_issues(ui, &self.key_issues, &keys, out);
            });
        });
    }

    fn forget_typed(&mut self, same_selection: bool) {
        self.fields.clear();
        self.rows.clear();
        self.address_near = None;
        if !same_selection {
            self.as_place.clear();
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn address_input(&mut self, ui: &mut egui::Ui, ds: &DataSet, sel: &[Prim], f: &mapache_presets::Field, tags: &BTreeMap<String, Option<String>>, countries: &[String], out: &mut Vec<ActionCall>) {
        const MIN_W: f32 = 56.0;
        const STREET_W: f32 = 80.0;
        let Some(prefix) = f.address_prefix() else { return };
        let key = |part: &str| format!("{prefix}:{part}");
        let gap = crate::theme::space::XS;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(gap, gap);
            let w = ui.available_width();
            for row in f.address_rows(countries, tags.keys().map(String::as_str)) {
                let mut lines: Vec<Vec<(mapache_presets::address::Cell, f32)>> = vec![Vec::new()];
                let mut used = 0.0;
                for c in row {
                    let least = crate::ui::col_width(ui, &[address_part_name(&c.part, countries)], false) + 2.0 * crate::theme::space::M;
                    let least = least.max(if matches!(c.part.as_str(), "street" | "place") { STREET_W } else { MIN_W }) ;
                    if used > 0.0 && used + gap + least > w {
                        lines.push(Vec::new());
                        used = 0.0;
                    }
                    used += least + if used > 0.0 { gap } else { 0.0 };
                    lines.last_mut().unwrap().push((c, least));
                }
                for line in lines {
                    let spare = (w - gap * (line.len() as f32 - 1.0) - line.iter().map(|(_, least)| least).sum::<f32>()).max(0.0);
                    let all: f32 = line.iter().map(|(c, _)| c.width).sum();
                    ui.horizontal(|ui| {
                        for (c, least) in &line {
                            let part = if c.either && !tags.contains_key(&key(&c.part)) && self.as_place.contains(prefix) { "place" } else { c.part.as_str() };
                            let k = key(part);
                            let now = tags.get(&k).cloned();
                            let mixed = matches!(now, Some(None));
                            let shown = now.flatten().unwrap_or_default();
                            let name = address_part_name(part, countries);
                            let size = egui::vec2((least + spare * c.width / all).min(w), crate::theme::ROW);
                            ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                let either = c.either && !mixed;
                                let chevron = either.then(|| RichText::new(icons::icon("chevron-down")).size(crate::theme::size::ROW_ICON).color(egui::Color32::TRANSPARENT));
                                let (r, left) = tag_box_with(&mut self.fields, ui, &k, &shown, if mixed { MIXED } else { name }, 1, chevron);
                                if either {
                                    let at = egui::Rect::from_min_max(egui::pos2(r.rect.right() - crate::theme::ROW, r.rect.top()), r.rect.right_bottom());
                                    ui.scope_builder(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)), |ui| {
                                        self.street_or_place(ui, part, &shown, prefix, countries, out);
                                    });
                                }
                                let offers: &[&'static str] = match (part, c.either) {
                                    ("street", true) => &["street", "place"],
                                    ("place", true) => &["place", "street"],
                                    ("street", _) => &["street"],
                                    ("place", _) => &["place"],
                                    ("city", _) => &["city"],
                                    ("postcode", _) => &["postcode"],
                                    _ => &[],
                                };
                                if !offers.is_empty() {
                                    let street = ["street", "place"].iter().find_map(|p| tags.get(&key(p))?.as_deref());
                                    if let Some((to, v)) = self.address_offered(ui, ds, sel, &r, &k, offers, street) {
                                        let to = key(to);
                                        for k in [&k, &to] {
                                            self.fields.remove(k);
                                        }
                                        if c.either {
                                            self.as_place.remove(prefix);
                                        }
                                        let mut m = Map::new();
                                        if to != k && tags.contains_key(&k) {
                                            m.insert(k, Value::Null);
                                        }
                                        m.insert(to, json!(v));
                                        out.extend(set_tags(m));
                                        return;
                                    }
                                    if ui.input(|i| i.pointer.any_down()) && Self::over_suggestions(ui.ctx(), &format!("a:{k}")) {
                                        return;
                                    }
                                }
                                r.on_hover_text(format!("{name}\n{k}"));
                                if let Some(v) = left {
                                    let v = v.trim();
                                    out.extend(set_tags(Map::from_iter([(k, if v.is_empty() { Value::Null } else { json!(v) })])));
                                }
                            });
                        }
                    });
                }
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn address_offered(&mut self, ui: &egui::Ui, ds: &DataSet, sel: &[Prim], r: &egui::Response, key: &str, parts: &[&'static str], street: Option<&str>) -> Option<(&'static str, String)> {
        const MAX: usize = 10;
        const OTHERS: usize = 3;
        let sid = format!("a:{key}");
        if r.gained_focus() || (r.has_focus() && r.changed()) {
            self.suggest = Some((sid.clone(), r.rect, r.id));
            self.suggest_sel = None;
        }
        self.suggest.as_mut().filter(|sg| sg.2 == r.id)?.1 = r.rect;
        if self.address_near.as_ref().is_none_or(|(s, _)| s.as_deref() != street) {
            self.address_near = Some((street.map(str::to_string), mapache_presets::address::near(ds, sel, street).into()));
        }
        let near = self.address_near.as_ref()?.1.clone();
        let typed = self.fields.get(key).cloned().unwrap_or_default();
        let q = crate::i18n::Search::new(&typed);
        let (own, others) = parts.split_first()?;
        let of = |parts: &[&str]| near.iter().filter(|n| parts.contains(&n.part) && n.value != typed.trim() && q.finds(&n.value)).collect::<Vec<_>>();
        let others = of(others);
        let mut offered = of(&[own]);
        offered.truncate(MAX - others.len().min(OTHERS));
        offered.extend(others);
        offered.truncate(MAX);
        let items: Vec<Suggestion> = offered
            .iter()
            .map(|n| {
                let kind = (parts.len() > 1).then(|| address_part_name(n.part, &[]).to_string());
                let same = n.same_street.then(|| tr("Same street").to_string());
                let far = (n.metres >= 1.0).then(|| format!("{:.0} m", n.metres));
                let count = [kind, same, far].into_iter().flatten().collect::<Vec<_>>().join(" · ");
                Suggestion { text: n.value.clone(), count: (!count.is_empty()).then_some(count), about: None }
            })
            .collect();
        let k = self.suggestion_picked(ui, &sid, &items)?;
        Some((offered[k].part, offered[k].value.clone()))
    }

    #[allow(clippy::too_many_arguments)]
    fn street_or_place(&mut self, ui: &mut egui::Ui, part: &str, shown: &str, prefix: &str, countries: &[String], out: &mut Vec<ActionCall>) {
        let arrow = RichText::new(icons::icon("chevron-down")).size(crate::theme::size::ROW_ICON).weak();
        let button = crate::ui::menu_with(ui, egui::Button::new(arrow).frame(false), false, |ui| {
            for other in ["street", "place"] {
                let to = format!("{prefix}:{other}");
                if ui.selectable_label(other == part, address_part_name(other, countries)).on_hover_text(&to).clicked() {
                    ui.close();
                    if other == part {
                        continue;
                    }
                    if !shown.is_empty() {
                        let from = format!("{prefix}:{part}");
                        for k in [&from, &to] {
                            self.fields.remove(k);
                        }
                        self.as_place.remove(prefix);
                        out.extend(set_tags(Map::from_iter([(from, Value::Null), (to, json!(shown))])));
                    } else if other == "place" {
                        self.as_place.insert(prefix.to_string());
                    } else {
                        self.as_place.remove(prefix);
                    }
                }
            }
        });
        button.response.on_hover_text(tr("Street or place"));
    }

    fn field_input(&mut self, ui: &mut egui::Ui, editor: &Editor, ds: &DataSet, f: &mapache_presets::Field, tags: &BTreeMap<String, Option<String>>, out: &mut Vec<ActionCall>) {
        let set = |out: &mut Vec<ActionCall>, key: &str, v: Option<&str>| {
            let mut m = Map::new();
            m.insert(key.to_string(), v.filter(|v| !v.trim().is_empty()).map_or(Value::Null, |v| json!(v.trim())));
            out.extend(set_tags(m));
        };
        let current = |key: &str| tags.get(key).cloned();
        let cur = current(&f.key);
        let shown = cur.clone().flatten().unwrap_or_default();
        let mixed = matches!(cur, Some(None));
        let hint = if mixed { MIXED.to_string() } else { f.placeholder.clone() };
        match f.kind {
            FieldKind::Address => {
                let countries = self.shown.as_ref().map(|s| s.countries.clone()).unwrap_or_default();
                self.address_input(ui, ds, editor.selection(), f, tags, &countries, out);
            }
            FieldKind::Structure => {
                let on = |k: &str| current(k).flatten().is_some_and(|v| v != "no");
                let any_mixed = f.keys.iter().any(|k| matches!(current(k), Some(None)));
                let now = if any_mixed { Some("") } else { f.keys.iter().find(|k| on(k)).map(String::as_str) };
                let mut options: Vec<(Option<&str>, String)> = vec![(None, "—".to_string())];
                options.extend(f.keys.iter().map(|k| (Some(k.as_str()), f.option_label(k).to_string())));
                if let Some(pick) = crate::ui::segmented_pick(ui, now, &options) {
                    let mut m: Map<String, Value> = f.keys.iter().filter(|o| Some(o.as_str()) != pick && current(o).is_some()).map(|o| (o.clone(), Value::Null)).collect();
                    if let Some(k) = pick {
                        m.insert(k.to_string(), json!("yes"));
                    }
                    out.extend(set_tags(m));
                }
            }
            FieldKind::Check | FieldKind::Radio if f.kind == FieldKind::Check || yes_or_no(&f.options) => {
                let now = if mixed { Some("") } else { Some(shown.as_str()).filter(|v| !v.is_empty()) };
                if let Some(val) = crate::ui::segmented_pick(ui, now, &[(None, "—"), (Some("no"), tr("No")), (Some("yes"), tr("Yes"))]) {
                    set(out, &f.key, val);
                }
            }
            FieldKind::Radio if !f.options.is_empty() && f.options.len() <= 3 => {
                let facing = facing_field(f, editor);
                ui.horizontal_wrapped(|ui| {
                    crate::ui::segments(ui, |s| {
                        for o in no_before_yes(&f.options) {
                            let on = &shown == o;
                            if s.add(on, f.option_label(o)).clicked() {
                                set(out, &f.key, if on { None } else { Some(o) });
                            }
                        }
                    });
                    if facing {
                        let way = match editor.selection() {
                            [Prim::Node(n)] => mapache_core::facing::way_bearing(ds, *n),
                            _ => None,
                        };
                        let now = mapache_core::facing::parse(&shown, way).first().map(|f| f.from);
                        if let Some(v) = self.direction_tools(ui, editor, &f.key, now) {
                            set(out, &f.key, Some(&v));
                        }
                    }
                });
            }
            FieldKind::Access => {
                let everyone = current("access").flatten();
                fn label<'a>(f: &'a mapache_presets::Field, k: &'a String) -> &'a str {
                    f.key_labels.get(k).map_or(k.as_str(), String::as_str)
                }
                let label_w = crate::ui::col_width(ui, &f.keys.iter().map(|k| label(f, k)).collect::<Vec<_>>(), false);
                let list_w = (ui.available_width() - label_w - crate::ui::space::M).max(crate::ui::width::NUM_SM);
                crate::ui::FormGrid::new(("access", &f.key)).tight().label_width(label_w.min(list_w)).show(ui, |ui| {
                    for k in &f.keys {
                        ui.label(label(f, k)).on_hover_text(k);
                        let now = current(k);
                        let shown = now.clone().flatten().unwrap_or_default();
                        let text = if matches!(now, Some(None)) {
                            RichText::new(MIXED).weak()
                        } else if !shown.is_empty() {
                            RichText::new(f.option_label(&shown))
                        } else {
                            match everyone.as_deref().filter(|_| k != "access") {
                                Some(v) => RichText::new(f.option_label(v)).weak(),
                                None => RichText::new(&f.placeholder).weak(),
                            }
                        };
                        crate::ui::select(("access", k)).selected_text(text).width(list_w).truncate().height(320.0).show_ui(ui, |ui| {
                            if ui.selectable_label(shown.is_empty(), "—").clicked() {
                                set(out, k, None);
                            }
                            for o in &f.options {
                                let r = ui.selectable_label(shown == *o, f.option_label(o));
                                let r = match f.option_descriptions.get(o) {
                                    Some(d) => r.on_hover_text(d),
                                    None => r,
                                };
                                if r.clicked() {
                                    set(out, k, Some(o));
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
            }
            FieldKind::Combo | FieldKind::Radio if !f.options.is_empty() => {
                let text = if shown.is_empty() { RichText::new(hint).weak() } else { RichText::new(f.option_label(&shown)) };
                crate::ui::select(("field", &f.key)).selected_text(text).width(ui.available_width()).truncate().height(320.0).show_ui(ui, |ui| {
                    if ui.selectable_label(shown.is_empty(), "—").clicked() {
                        set(out, &f.key, None);
                    }
                    for o in no_before_yes(&f.options) {
                        if ui.selectable_label(&shown == o, f.option_label(o)).clicked() {
                            set(out, &f.key, Some(o));
                        }
                    }
                });
            }
            FieldKind::MultiCombo => {
                let values: Vec<String> = shown.split(';').map(|v| v.trim().to_string()).filter(|v| !v.is_empty()).collect();
                let used: Vec<String> = if f.options.is_empty() {
                    let mut v: Vec<String> = Vec::new();
                    for s in self.suggestions(ui.ctx(), editor, ds, Some(&f.key), "") {
                        for part in s.text.split(';').map(str::trim).filter(|p| !p.is_empty()) {
                            if !values.iter().any(|x| x == part) && !v.iter().any(|x| x == part) {
                                v.push(part.to_string());
                            }
                        }
                    }
                    v
                } else {
                    Vec::new()
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = ui.spacing().item_spacing.y;
                    let mut new = values.clone();
                    for v in &values {
                        if crate::ui::value_chip(ui, f.option_label(v)).on_hover_text(tr("Remove")).clicked() {
                            new.retain(|x| x != v);
                        }
                    }
                    let choices: Vec<&String> = f.options.iter().filter(|o| !values.contains(o)).chain(&used).collect();
                    let items: Vec<(String, String)> = choices.iter().map(|o| (f.option_label(o).to_string(), String::new())).collect();
                    let own = |t: &str| !t.contains(';') && !values.iter().any(|v| v == t);
                    match add_menu(ui, &mut self.fields, &f.key, &items, f.options.is_empty().then_some(&own as &dyn Fn(&str) -> bool), !values.is_empty()) {
                        Some(Ok(i)) => new.push(choices[i].clone()),
                        Some(Err(typed)) => new.push(typed),
                        None => {}
                    }
                    if new != values {
                        let joined = new.join(";");
                        set(out, &f.key, Some(&joined));
                    }
                });
            }
            FieldKind::Checks => {
                let entries = f.check_keys(tags.keys().map(String::as_str));
                let label = |opt: &str| f.option_label(opt).to_string();
                let own = |t: &str| !t.contains(|c: char| c.is_whitespace() || c == '=');
                let prefixed = f.keys.is_empty() && !f.key.is_empty();
                let key = f.keys.first().filter(|_| f.key.is_empty()).unwrap_or(&f.key);
                let used: Vec<String> = if prefixed {
                    let typed = self.fields.get(&format!("add:{key}")).map_or("", |t| t.trim()).to_string();
                    self.suggestions(ui.ctx(), editor, ds, None, &format!("{}{typed}", f.key))
                        .into_iter()
                        .filter_map(|s| s.text.strip_prefix(f.key.as_str()).map(str::to_string))
                        .filter(|rest| !rest.is_empty() && own(rest) && !entries.iter().any(|(_, opt)| opt == rest))
                        .collect()
                } else {
                    Vec::new()
                };
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = ui.spacing().item_spacing.y;
                    let mut off = Vec::new();
                    for (k, opt) in &entries {
                        let (text, tip) = match current(k) {
                            Some(Some(v)) if v != "no" => (if v == "yes" { label(opt) } else { format!("{} ({v})", label(opt)) }, format!("{k}={v}")),
                            Some(None) => (format!("{} ({MIXED})", label(opt)), k.clone()),
                            _ => {
                                off.push((k, opt));
                                continue;
                            }
                        };
                        if crate::ui::value_chip(ui, &text).on_hover_text(format!("{tip}\n{}", tr("Remove"))).clicked() {
                            set(out, k, None);
                        }
                    }
                    let mut items: Vec<(String, String)> = off.iter().map(|(k, opt)| (label(opt), format!("{k}=yes"))).collect();
                    items.extend(used.iter().map(|rest| (label(rest), format!("{}{rest}=yes", f.key))));
                    match add_menu(ui, &mut self.fields, key, &items, prefixed.then_some(&own as &dyn Fn(&str) -> bool), off.len() < entries.len()) {
                        Some(Ok(i)) => match off.get(i) {
                            Some((k, _)) => set(out, k, Some("yes")),
                            None => set(out, &format!("{}{}", f.key, used[i - off.len()]), Some("yes")),
                        },
                        Some(Err(typed)) => set(out, &format!("{}{typed}", f.key), Some("yes")),
                        None => {}
                    }
                });
            }
            FieldKind::Localized => {
                ui.vertical(|ui| {
                    let have = mapache_presets::languages::translations(&f.key, tags.keys().map(String::as_str));
                    let pending_id = format!("lang+:{}", f.key);
                    let mut pending: Vec<String> = self.fields.get(&pending_id).map(|p| p.split(',').filter(|l| !l.is_empty()).map(str::to_string).collect()).unwrap_or_default();
                    pending.retain(|l| !have.iter().any(|(h, _)| h == l));
                    let rows: Vec<(String, String)> = have.into_iter().chain(pending.iter().map(|l| (l.clone(), format!("{}:{l}", f.key)))).collect();
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = crate::theme::space::S;
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let add = egui::Button::new(RichText::new(icons::icon("languages")).color(ui.visuals().weak_text_color())).frame_when_inactive(false).min_size(egui::vec2(crate::theme::ROW, crate::theme::ROW));
                            crate::ui::menu_with(ui, add, false, |ui| {
                                crate::ui::Scroll::vertical().max_height(300.0).auto_shrink([true, true]).show(ui, |ui| {
                                    for (code, name) in mapache_presets::languages::LANGUAGES.iter().filter(|(c, _)| !rows.iter().any(|(l, _)| l == c)) {
                                        if ui.button(format!("{name}  ·  {code}")).clicked() {
                                            pending.push(code.to_string());
                                            ui.close();
                                        }
                                    }
                                });
                                let buf = self.fields.entry(format!("lang?:{}", f.key)).or_default();
                                let r = ui.add(crate::ui::TextEdit::singleline(buf).hint_text(tr("Other code (sr-Latn…)")).desired_width(crate::ui::width::INPUT_SM));
                                let code = buf.trim().to_string();
                                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) && mapache_presets::languages::is_language_code(&code) {
                                    if !rows.iter().any(|(l, _)| *l == code) {
                                        pending.push(code);
                                    }
                                    buf.clear();
                                    ui.close();
                                }
                            })
                            .response
                            .on_hover_text(tr("Add a language"));
                            if let Some(v) = tag_field(&mut self.fields, ui, &f.key, &shown, hint, 1) {
                                set(out, &f.key, Some(&v));
                            }
                        });
                    });
                    let mono = egui::TextStyle::Monospace.resolve(ui.style());
                    let code_w = rows.iter().map(|(l, _)| ui.painter().layout_no_wrap(l.clone(), mono.clone(), Color32::WHITE).size().x).fold(0.0, f32::max);
                    for (lang, key) in &rows {
                        let now = current(key);
                        let value = now.clone().flatten().unwrap_or_default();
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = crate::theme::space::S;
                            let name = mapache_presets::languages::language_name(lang).unwrap_or(lang);
                            ui.allocate_ui_with_layout(egui::vec2(code_w, crate::theme::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                ui.set_min_width(code_w);
                                ui.label(RichText::new(lang.as_str()).monospace().weak()).on_hover_text(name);
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if crate::theme::icon_button(ui, "x").on_hover_text(tr("Remove")).clicked() {
                                    if now.is_some() {
                                        set(out, key, None);
                                    }
                                    pending.retain(|l| l != lang);
                                }
                                let hint = if matches!(now, Some(None)) { MIXED.to_string() } else { name.to_string() };
                                if let Some(v) = tag_field(&mut self.fields, ui, key, &value, hint, 1).filter(|v| !(v.trim().is_empty() && now.is_none())) {
                                    set(out, key, Some(&v));
                                }
                            });
                        });
                    }
                    self.fields.insert(pending_id, pending.join(","));
                });
            }
            FieldKind::Wikidata if self.hints.on && !f.key.is_empty() && editor.on_earth() => {
                use mapache_io::wikidata::is_item_id;
                let wp_key = f.keys.iter().find(|k| k.ends_with("wikipedia")).cloned();
                let named = f.key.strip_suffix(":wikidata").and_then(|k| current(k).flatten()).or_else(|| current("name").flatten()).unwrap_or_default();
                ui.vertical(|ui| {
                    if mixed {
                        ui.label(crate::theme::hint(MIXED));
                    } else if !shown.is_empty() {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = crate::theme::space::S;
                            let item = is_item_id(&shown).then(|| self.wikidata.item(ui.ctx(), &shown)).flatten();
                            let label = match &item {
                                Some(Ok(it)) if !it.label.is_empty() => it.label.clone(),
                                _ => shown.clone(),
                            };
                            ui.label(RichText::new(label).strong());
                            if is_item_id(&shown) {
                                crate::ui::web_link_small(ui, &shown, format!("https://www.wikidata.org/wiki/{shown}"));
                            }
                            if crate::theme::icon_button(ui, "x").on_hover_text(tr("Remove")).clicked() {
                                set(out, &f.key, None);
                            }
                            ui.end_row();
                            match &item {
                                _ if !is_item_id(&shown) => {
                                    ui.label(crate::theme::hint(tr("Not a Wikidata item id (Q and a number)")));
                                }
                                None => {
                                    ui.label(crate::theme::hint(tr("Looking it up…")));
                                }
                                Some(Err(e)) => {
                                    ui.label(crate::theme::hint(e.as_str()));
                                }
                                Some(Ok(it)) => {
                                    if !it.description.is_empty() {
                                        ui.label(crate::theme::hint(it.description.as_str()));
                                    }
                                    if let (Some(wp), Some(v)) = (&wp_key, it.wikipedia_tag())
                                        && current(wp).is_none()
                                    {
                                        ui.end_row();
                                        if ui.button(crate::icons::with("plus", &trf("Also {key}={value}", &[("key", wp), ("value", &v)]))).on_hover_text(tr("Its Wikipedia article")).clicked() {
                                            set(out, wp, Some(&v));
                                        }
                                    }
                                }
                            }
                        });
                    }
                    let buf_id = format!("wd?:{}", f.key);
                    let buf = self.fields.entry(buf_id.clone()).or_default();
                    let hint = if named.is_empty() { tr("Search Wikidata, or type its id").to_string() } else { trf("Search Wikidata ({name})", &[("name", &named)]) };
                    let r = ui.add(crate::ui::TextEdit::singleline(buf).hint_text(hint).desired_width(f32::INFINITY));
                    let typed = buf.trim().to_string();
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        let q = if typed.is_empty() { named.clone() } else { typed.clone() };
                        if is_item_id(&q) {
                            set(out, &f.key, Some(&q));
                            self.fields.insert(buf_id.clone(), String::new());
                        } else if !q.is_empty() {
                            self.wikidata.find(ui.ctx(), &q);
                            self.fields.insert("wd@".into(), f.key.clone());
                        }
                    }
                    if self.fields.get("wd@") == Some(&f.key)
                        && let Some((_, answer)) = self.wikidata.found()
                    {
                        match answer {
                            None => {
                                ui.label(crate::theme::hint(tr("Searching…")));
                            }
                            Some(Err(e)) => {
                                ui.label(crate::theme::hint(e));
                            }
                            Some(Ok(items)) if items.is_empty() => {
                                ui.label(crate::theme::hint(tr("Nothing found")));
                            }
                            Some(Ok(items)) => {
                                for it in &items {
                                    let text = if it.description.is_empty() { it.label.clone() } else { format!("{} — {}", it.label, it.description) };
                                    let pick = ui.add(egui::Button::new(RichText::new(text)).frame(false).wrap()).on_hover_text(it.id.as_str());
                                    if pick.clicked() {
                                        set(out, &f.key, Some(&it.id));
                                        self.wikidata.clear_search();
                                        self.fields.remove("wd@");
                                        self.fields.insert(buf_id.clone(), String::new());
                                    }
                                }
                            }
                        }
                    }
                });
            }
            FieldKind::Date => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = crate::theme::space::S;
                    let today = chrono::Local::now().format("%Y-%m-%d").to_string();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.add_enabled(shown != today, egui::Button::new(tr("Today"))).on_hover_text(today.as_str()).clicked() {
                            self.fields.insert(f.key.clone(), today.clone());
                            set(out, &f.key, Some(&today));
                        }
                        let buf = self.fields.entry(f.key.clone()).or_insert_with(|| shown.clone());
                        let r = ui.add(crate::ui::TextEdit::singleline(buf).hint_text(if hint.is_empty() { "YYYY-MM-DD".to_string() } else { hint.clone() }).desired_width(f32::INFINITY));
                        if left_changed(ui, &r, buf, &shown) {
                            set(out, &f.key, Some(buf));
                        }
                    });
                });
            }
            FieldKind::Colour => {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = crate::theme::space::S;
                    let side = crate::theme::ROW - 6.0;
                    for part in shown.split(';') {
                        if let Some([r, g, b]) = mapache_mod_buildings::model::colour(part) {
                            let (rect, resp) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                            ui.painter().rect_filled(rect, 3.0, Color32::from_rgb(r, g, b));
                            ui.painter().rect_stroke(rect, 3.0, egui::Stroke::new(1.0, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
                            resp.on_hover_text(part.trim());
                        }
                    }
                    if let Some(v) = tag_field(&mut self.fields, ui, &f.key, &shown, hint, 1) {
                        set(out, &f.key, Some(&v));
                    }
                });
            }
            FieldKind::Identifier => {
                let links = (!shown.trim().is_empty() && !mixed).then(|| value_links(f, &shown, warned(&self.key_issues, &[f.key.as_str()]), &self.panoramax)).flatten();
                let single = links.as_ref().and_then(ValueLinks::single).map(str::to_string);
                let (r, v) = tag_box_with(&mut self.fields, ui, &f.key, &shown, hint, 1, single.is_some().then(|| link_suffix(ui)));
                if let Some(v) = v {
                    set(out, &f.key, Some(&v));
                }
                if let Some(url) = &single {
                    link_in_field(ui, &r, url);
                }
                if let Some(links) = &links
                    && let Some(kept) = value_line(ui, links, &shown, true)
                {
                    self.fields.insert(f.key.clone(), kept.clone());
                    set(out, &f.key, Some(&kept));
                }
                if f.numbered && !mixed {
                    for (k, v) in tags.iter().filter(|(k, _)| *k != &f.key && f.has_key(k)) {
                        let Some(v) = v.as_deref().filter(|v| !v.trim().is_empty()) else { continue };
                        ui.horizontal_wrapped(|ui| {
                            ui.label(crate::theme::hint(k));
                            if let Some(links) = value_links(f, v, warned(&self.key_issues, &[k.as_str()]), &self.panoramax)
                                && let Some(kept) = value_line(ui, &links, v, false)
                            {
                                set(out, k, Some(&kept));
                            }
                        });
                    }
                }
            }
            FieldKind::Textarea => {
                if let Some(v) = tag_field(&mut self.fields, ui, &f.key, &shown, hint, 3) {
                    set(out, &f.key, Some(&v));
                }
            }
            FieldKind::Number if facing_field(f, editor) => {
                ui.allocate_ui_with_layout(egui::vec2(ui.available_width(), crate::theme::ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let typed = self.fields.get(&f.key).cloned().unwrap_or_else(|| shown.clone());
                    let now = mapache_core::facing::parse(&typed, None).first().map(|f| f.from);
                    if let Some(v) = self.direction_tools(ui, editor, &f.key, now) {
                        set(out, &f.key, Some(&v));
                    }
                    let buf = self.fields.entry(f.key.clone()).or_insert_with(|| shown.clone());
                    let r = ui.add(crate::ui::TextEdit::singleline(buf).hint_text(hint).desired_width(ui.available_width()));
                    if left_changed(ui, &r, buf, &shown) {
                        set(out, &f.key, Some(&buf.clone()));
                    }
                });
            }
            _ => {
                let form = self.form_keys.iter().find(|(k, _)| *k == f.key).map(|(_, title)| title.clone());
                let linked = if f.linked() { Some(f) } else { editor.presets.value_field(&f.key).filter(|v| v.linked()) };
                let links = linked.filter(|_| !shown.trim().is_empty() && !mixed).and_then(|lf| value_links(lf, &shown, warned(&self.key_issues, &[f.key.as_str()]), &self.panoramax));
                let single = links.as_ref().and_then(ValueLinks::single).map(str::to_string);
                let buf = self.fields.entry(f.key.clone()).or_insert_with(|| shown.clone());
                let edit = crate::ui::TextEdit::singleline(buf).hint_text(hint);
                let r = match form {
                    Some(title) => {
                        let ink = crate::ui::color::ink_tertiary(ui);
                        let room = if single.is_some() { "calendar" } else { "" };
                        let reserve = RichText::new(format!("{}{}", icons::icon("calendar"), icons::icon(room))).size(crate::theme::size::ROW_ICON).color(egui::Color32::TRANSPARENT);
                        let r = ui.add(edit.suffix(reserve).desired_width(f32::INFINITY));
                        let slot = |i: f32| egui::Rect::from_min_size(egui::pos2(r.rect.right() - (i + 1.0) * crate::theme::ROW, r.rect.top()), egui::vec2(crate::theme::ROW, r.rect.height()));
                        let at = slot(0.0).shrink(2.0);
                        let cal = ui.interact(at, r.id.with("calendar"), egui::Sense::click());
                        if cal.hovered() {
                            ui.painter().rect_filled(at, crate::theme::radius::S, ui.visuals().widgets.hovered.weak_bg_fill);
                        }
                        ui.painter().text(at.center(), egui::Align2::CENTER_CENTER, icons::icon("calendar"), egui::FontId::proportional(crate::theme::size::ROW_ICON), ink);
                        let go = cal.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(trf("Edit in {section}", &[("section", &tr_msg(&title))])).clicked();
                        if let Some(url) = &single {
                            let at = slot(1.0);
                            ui.painter().text(at.center(), egui::Align2::CENTER_CENTER, icons::icon("external-link"), egui::FontId::proportional(crate::theme::size::ROW_ICON), ui.visuals().hyperlink_color);
                            crate::ui::link_icon(ui, at, r.id.with("link"), url);
                        }
                        if go {
                            self.reveal = Some((title, f.key.clone(), editor.layer().map_or(0, |l| l.selection_version())));
                            ui.ctx().request_repaint();
                        }
                        r
                    }
                    None => {
                        let edit = if single.is_some() { edit.suffix(link_suffix(ui)) } else { edit };
                        let r = ui.add(edit.desired_width(f32::INFINITY));
                        if let Some(url) = &single {
                            link_in_field(ui, &r, url);
                        }
                        r
                    }
                };
                let typed = buf.clone();
                let combo = matches!(f.kind, FieldKind::Combo | FieldKind::Radio) && !f.key.is_empty();
                let sid = format!("f:{}", f.key);
                if combo && (r.gained_focus() || (r.has_focus() && r.changed())) {
                    self.suggest = Some((sid.clone(), r.rect, r.id));
                    self.suggest_sel = None;
                }
                if let Some(sg) = self.suggest.as_mut().filter(|sg| sg.2 == r.id) {
                    sg.1 = r.rect;
                }
                if combo && self.suggest.as_ref().is_some_and(|(s, ..)| *s == sid) {
                    let items = self.suggestions(ui.ctx(), editor, ds, Some(&f.key), &typed);
                    if let Some(v) = self.suggestion_popup(ui, &sid, &items) {
                        self.fields.insert(f.key.clone(), v.clone());
                        if v != shown {
                            set(out, &f.key, Some(&v));
                        }
                        return;
                    }
                }
                if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    self.fields.insert(f.key.clone(), shown.clone());
                } else if r.lost_focus() && typed != shown && !(combo && Self::over_suggestions(ui.ctx(), &sid)) {
                    set(out, &f.key, Some(&typed));
                }
                if let Some(links) = &links
                    && let Some(kept) = value_line(ui, links, &shown, true)
                {
                    self.fields.insert(f.key.clone(), kept.clone());
                    set(out, &f.key, Some(&kept));
                }
            }
        }
    }

    fn direction_tools(&mut self, ui: &mut egui::Ui, editor: &Editor, key: &str, now: Option<f64>) -> Option<String> {
        let side = crate::theme::ROW;
        let aim = |ui: &mut egui::Ui, me: &mut Self| {
            let on = me.aiming.as_ref().is_some_and(|a| a.0 == key);
            let b = egui::Button::selectable(on, RichText::new(icons::icon("crosshair")).size(crate::theme::size::ICON)).min_size(egui::vec2(side, side));
            if ui.add(b).on_hover_text(tr("Point it on the map (click where it faces)")).clicked() {
                me.aiming = if on { None } else { Some((key.to_string(), editor.selection().to_vec())) };
            }
        };
        let rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
        if rtl {
            crate::theme::unflagged(ui, |ui| aim(ui, self));
        }
        let set = crate::theme::unflagged(ui, |ui| compass(ui, key, now)).map(|d| d.to_string());
        if let Some(v) = &set {
            self.fields.insert(key.to_string(), v.clone());
        }
        if !rtl {
            crate::theme::unflagged(ui, |ui| aim(ui, self));
        }
        set
    }

    pub fn stop_map_mode(&mut self) -> bool {
        self.click = None;
        let aimed = self.aiming.take().is_some();
        let members = self.members_mode.take().is_some();
        let merging = self.merge_from.take().is_some();
        self.map_mode_for.take().is_some() || aimed || members || merging
    }

    pub fn start_merge_into(&mut self, from: Prim) {
        self.stop_map_mode();
        self.merge_from = Some(from);
    }

    pub fn map_mode_on(&self) -> bool {
        self.map_mode_for.is_some() || self.aiming.is_some() || self.members_mode.is_some() || self.merge_from.is_some()
    }

    pub fn marks(&self) -> Vec<mapache_editor::module::Mark> {
        let mut marks = match &self.inspectors {
            Some((_, list)) if self.inspecting => list.iter().flat_map(|i| i.marks.iter().cloned()).chain(self.button_marks.iter().cloned()).collect(),
            _ => Vec::new(),
        };
        marks.extend(self.gap_mark.clone());
        marks.extend(self.join_marks.iter().cloned());
        marks.extend(self.coords_mark.clone());
        marks
    }

    pub fn isolated(&self, ui: &mut egui::Ui, editor: &Editor) -> Vec<ActionCall> {
        let mut out = Vec::new();
        let only = &editor.view.filters.only;
        if only.is_empty() {
            return out;
        }
        self.line_up(ui);
        crate::theme::header_card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(icons::icon("focus")).size(crate::theme::size::ICON));
                ui.label(crate::theme::strong(tr("Focus mode"), crate::theme::size::SECTION));
            });
            ui.label(crate::theme::hint(trn("{n} object in focus", "{n} objects in focus", only.len())));
            if let [id] = &only[..] {
                let name = editor.layer().and_then(|l| l.ds.find(*id).map(|p| l.ds.label(p))).unwrap_or_else(|| id.to_string());
                ui.label(crate::theme::hint(name));
            }
            ui.add_space(crate::theme::space::XS);
            ui.columns(2, |c| {
                let w = c[0].available_width();
                if c[0].add_sized([w, crate::theme::ROW], egui::Button::new(icons::with("scan", tr("Select all")))).clicked() {
                    let ids: Vec<String> = only.iter().map(|i| i.to_string()).filter(|i| editor.resolve(i).is_ok()).collect();
                    out.push(ActionCall::new("selection.set", json!({ "ids": ids })));
                }
                if c[1].add_sized([w, crate::theme::ROW], egui::Button::new(icons::with("eye", tr("Focus mode off")))).clicked() {
                    out.push(ActionCall::new("filter.only", json!({})));
                }
            });
        });
        ui.add_space(crate::theme::space::S);
        out
    }

    pub fn cancel_coords_drag(&mut self) -> bool {
        self.coords_cancelled = self.coords_dragged.take().is_some();
        self.coords_cancelled
    }

    pub fn ui(&mut self, ui: &mut egui::Ui, editor: &Editor) -> Vec<ActionCall> {
        let mut out = Vec::new();
        let head = ui.scope(|ui| {
            self.line_up(ui);
            self.head(ui, editor, &mut out)
        });
        if head.response.rect.height() > 1.0 {
            ui.add_space(crate::theme::space::M);
            ui.scope(|ui| {
                self.line_up(ui);
                crate::ui::section_rule(ui);
            });
        }
        let head = head.inner;
        let scroll = crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| self.body(ui, editor, head, &mut out));
        use crate::ui::ScrollOutputExt;
        self.scrolls = scroll.overflows_y();
        out
    }

    fn line_up(&self, ui: &mut egui::Ui) {
        if self.scrolls {
            ui.set_max_width(ui.available_width() - ui.spacing().scroll.allocated_width());
        }
    }

    fn head(&mut self, ui: &mut egui::Ui, editor: &Editor, out: &mut Vec<ActionCall>) -> Head {
        self.inspecting = false;
        self.preview_call = None;
        self.button_marks.clear();
        self.gap_mark = None;
        self.join_marks.clear();
        self.coords_mark = None;
        if ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !ui.clip_rect().contains(p))) || self.kept_gap.as_ref().is_some_and(|(p, ..)| editor.selection() != [*p]) {
            self.kept_gap = None;
        }
        self.hover.clear();
        self.click = None;
        self.members_list = None;
        self.picked_prims.clear();
        let Some(l) = editor.layer() else { return Head::default() };
        let ds = &l.ds;
        let sel = l.selection();
        if self.search_for != l.selection_version() {
            self.search = None;
        }
        if self.aiming.as_ref().is_some_and(|a| a.1 != *sel) {
            self.aiming = None;
        }
        if self.merge_from.is_some_and(|p| sel[..] != [p]) {
            self.merge_from = None;
        }
        if let Some(from) = self.merge_from {
            let hint = trf("Click the object to merge {name} into · Esc cancels", &[("name", &ds.label(from))]);
            self.click = Some(("edit.merge_into".into(), hint, false, json!({ "ids": [ds.osm_id(from).to_string()], "ask": true })));
            self.click_once = true;
        }
        if let Some((key, _)) = &self.aiming {
            let hint = trf("Click where it faces · {shift} snaps to 45° · Esc cancels", &[("shift", &icons::shortcut("Shift"))]);
            self.click = Some(("tool.aim_direction".into(), hint, true, json!({ "key": key })));
            self.click_once = true;
        }
        if sel.is_empty() {
            self.shown = None;
            self.solo = None;
            return Head::default();
        }
        self.key_issues = match sel[..] {
            [p] => editor.object_issues(p).into_iter().filter(|i| i.key.is_some() && i.prims.contains(&p)).collect(),
            _ => Vec::new(),
        };

        let key = SelKey::of(l);
        if self.shown.as_ref().is_none_or(|s| s.key != key) {
            let tags = common_tags(ds, sel);
            self.text = tags_text(&tags);
            self.forget_typed(self.shown.as_ref().is_some_and(|s| s.key.1 == key.1));
            let mut geometries: Vec<mapache_presets::Geometry> = sel.iter().take(300).map(|&p| geometry_of(ds, p)).collect();
            geometries.sort_by_key(|g| *g as u8);
            geometries.dedup();
            let here = sel.iter().take(300).find_map(|&p| mapache_presets::Here::of_prim(ds, p));
            let countries = here.as_ref().map(|h| mapache_core::borders::Borders::builtin().countries_at(h.at.lon(), h.at.lat())).unwrap_or_default();
            self.shown = Some(Shown { key, tags: tags.into(), measured: measure_line(ds, sel), here, countries, geometries });
        }
        let measured = self.shown.as_ref().and_then(|s| s.measured.clone());

        let preset: Option<PresetRef> = {
            let first = editor.presets.match_prim(ds, sel[0]);
            first.filter(|&r| sel.iter().take(300).all(|&p| editor.presets.match_prim(ds, p) == Some(r)))
        };
        let geom = geometry_of(ds, sel[0]);
        let geoms = geometries_for(ds, sel[0]);
        let title = match preset {
            Some(r) => kind_named(editor, r, sel.iter().take(300).all(|&p| mapache_presets::is_superroute(ds, p))),
            None if sel.len() > 1 && sel.iter().take(300).all(|&p| editor.presets.match_prim(ds, p).is_none()) => tr("Untyped").to_string(),
            None if sel.len() > 1 => tr("Mixed types").to_string(),
            None if geoms.len() > 1 => tr("Untyped (area or line)").to_string(),
            None => trf("Untyped ({geometry})", &[("geometry", &tr(geom.label()))]),
        };
        let mut toggle_search = false;
        let mut history = false;
        let mut move_to: Option<serde_json::Value> = None;
        let mut isolate = false;
        let mut search_button = egui::Rect::NOTHING;
        let only = &editor.view.filters.only;
        let key = SelKey::of(l);
        let solo = match &self.solo {
            Some((k, o, solo)) if *k == key && std::sync::Arc::ptr_eq(o, only) => *solo,
            _ => {
                let solo = sel.len() == only.len() && {
                    let mut a: Vec<_> = sel.iter().map(|&p| ds.osm_id(p)).collect();
                    let mut b = only.to_vec();
                    a.sort_unstable();
                    b.sort_unstable();
                    a == b
                };
                self.solo = Some((key, only.clone(), solo));
                solo
            }
        };
        let icon = preset.and_then(|r| editor.presets.get(r).icon.as_deref()).and_then(|i| {
            let atlas = crate::poi::atlas(ui.ctx());
            atlas.find(i).map(|n| (atlas.tex.id(), atlas.uv(n)))
        });
        let named = if sel.len() == 1 { self::title(ds, sel[0]) } else { None };
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = crate::theme::space::S;
            let open = self.search.is_some();
            let mut type_button = |ui: &mut egui::Ui| {
                let chevron = RichText::new(icons::icon(if open { "chevron-up" } else { "chevron-down" })).size(crate::theme::size::ROW_ICON).weak();
                let b = egui::Button::new(crate::theme::strong(title.clone(), crate::theme::size::TITLE)).right_text(chevron).selected(open).truncate();
                let r = ui.add(b).on_hover_text(if open { tr("Cancel") } else { tr("Change type…") });
                search_button = r.rect;
                toggle_search = r.clicked();
            };
            let title_font = egui::FontId::new(crate::theme::size::TITLE, egui::FontFamily::Name(crate::theme::SEMIBOLD.into()));
            let tile = (ui.fonts_mut(|f| f.row_height(&title_font)) + 2.0 * ui.spacing().button_padding.y).max(crate::theme::ROW).round();
            let gap = crate::theme::space::M;
            let w = ui.available_width();
            ui.allocate_ui_with_layout(egui::vec2(w, tile), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_min_size(egui::vec2(w, tile));
                ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                if sel.len() == 1 && ds.meta(sel[0]).id > 0 && crate::ui::square_icon(ui, "history").on_hover_text(tr("History")).clicked() {
                    history = true;
                }
                if !solo && crate::ui::square_icon(ui, "focus").on_hover_text(trn("Focus on this object", "Focus on these objects", sel.len())).clicked() {
                    isolate = true;
                }
                let key = (l.selection_version(), ds.generation());
                if self.connected.as_ref().is_none_or(|(k, _)| *k != key) {
                    let found = if sel.len() <= CONNECTED_FOR && sel.iter().any(|p| matches!(p, Prim::Way(_))) { editor.connected_pieces(sel).added.into_iter().map(Prim::Way).collect() } else { Vec::new() };
                    self.connected = Some((key, found));
                }
                if let Some((_, pieces)) = self.connected.as_ref().filter(|(_, p)| !p.is_empty()) {
                    let tip = crate::keymap::with_key(&trn("Select the {n} connected piece", "Select the {n} connected pieces", pieces.len()), "selection.connected");
                    let r = crate::ui::square_icon(ui, "waypoints");
                    if r.hovered() {
                        self.hover.clone_from(pieces);
                    }
                    if r.on_hover_text(tip).clicked() {
                        out.push(ActionCall::new("selection.connected", Value::Null));
                    }
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(tile, tile), egui::Sense::hover());
                    ui.painter().rect_filled(rect, crate::theme::radius::M, ui.visuals().widgets.inactive.weak_bg_fill);
                    let ink = ui.visuals().text_color();
                    match icon {
                        Some((tex, uv)) => {
                            ui.painter().image(tex, egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(crate::theme::size::ICON)), uv, ink);
                        }
                        None => {
                            let g = match geom {
                                mapache_presets::Geometry::Point | mapache_presets::Geometry::Vertex => "map-pin",
                                mapache_presets::Geometry::Line => "spline",
                                mapache_presets::Geometry::Area => "pentagon",
                                mapache_presets::Geometry::Relation => "network",
                            };
                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, icons::icon(g), egui::FontId::proportional(crate::theme::size::ROW_ICON), ink);
                        }
                    }
                    ui.spacing_mut().button_padding.x = crate::theme::space::S;
                    type_button(ui);
                });
            });
            if let Some(n) = &named {
                ui.add(egui::Label::new(crate::theme::hint(n)).truncate()).on_hover_text(n.as_str());
            }
            let measured = measured.clone();
            let point = match (sel[0], &measured) {
                (Prim::Node(n), Some(_)) if sel.len() == 1 => Some(n),
                _ => None,
            };
            if sel.len() > 1 {
                ui.label(crate::theme::hint(trn("{n} object selected", "{n} objects selected", sel.len())));
                if let Some(line) = &measured {
                    ui.label(crate::theme::hint(line));
                }
            } else {
                let p = sel[0];
                let m = ds.meta(p);
                let state = if m.is_new() {
                    tr("new")
                } else if m.is_modified() {
                    tr("modified")
                } else {
                    tr("unchanged")
                };
                let ink = crate::ui::color::ink_tertiary(ui);
                let font = egui::FontId::proportional(crate::theme::size::SMALL);
                let small = |t: String| RichText::new(t).font(font.clone()).color(ink);
                let what = format!("{} · v{} · {}", ds.osm_id(p), m.version, state);
                let user = (m.user != mapache_core::Sym::EMPTY).then(|| ds.str(m.user).to_string());
                let ago = (m.timestamp > 0).then(|| crate::autosave::ago(m.timestamp as u64));
                let by = match (&user, &ago) {
                    (Some(u), Some(a)) => format!("{u}, {a}"),
                    (Some(u), None) => u.clone(),
                    _ => String::new(),
                };
                let whole = ui.painter().layout_no_wrap(format!("{what} · {by}"), font.clone(), ink).size().x;
                let one_line = user.is_none() || whole <= ui.available_width();
                ui.scope(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, crate::theme::space::XS);
                    ui.spacing_mut().interact_size.y = 0.0;
                    ui.style_mut().text_styles.insert(egui::TextStyle::Body, font.clone());
                    let by_line = |ui: &mut egui::Ui| {
                        if let Some(u) = &user {
                            crate::theme::user_link(ui, &editor.data_server().web, u);
                        }
                        if let Some(a) = &ago {
                            ui.add(egui::Label::new(small(format!(", {a}"))).truncate()).on_hover_text(crate::history_ui::date(m.timestamp));
                        }
                    };
                    if one_line {
                        ui.horizontal(|ui| {
                            ui.add(egui::Label::new(small(what.clone())).truncate());
                            if user.is_some() {
                                ui.label(small(" · ".to_string()));
                                by_line(ui);
                            }
                        });
                    } else {
                        ui.add(egui::Label::new(small(what.clone())).truncate());
                        ui.horizontal(by_line);
                    }
                });
                if let (None, Some(line)) = (point, &measured) {
                    ui.label(crate::theme::hint(line));
                }
            }
            if let Some(n) = point {
                let p = sel[0];
                let c = ds.coord(n);
                let now = [c.lat(), c.lon()];
                if self.coords_dragged.is_some_and(|d| d.0 != p) {
                    self.coords_dragged = None;
                }
                let mut vals = self.coords_dragged.map_or(now, |d| d.1);
                let pasted = std::cell::Cell::new(None);
                let mut dragging = false;
                let mut apply = false;
                let mut swap = false;
                ui.add_space(crate::theme::space::S);
                ui.horizontal(|ui| {
                    use crate::theme::space;
                    let labels = [tr("Lat"), tr("Lon")];
                    let font = egui::TextStyle::Body.resolve(ui.style());
                    let label_w: f32 = labels.iter().map(|l| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::WHITE).size().x).sum();
                    let field_w = ((ui.available_width() - label_w - 2.0 * crate::theme::ROW - 2.0 * space::M - 3.0 * space::S) / 2.0).max(40.0);
                    ui.spacing_mut().button_padding.x = space::S;
                    for i in 0..2 {
                        ui.spacing_mut().item_spacing.x = space::S;
                        ui.label(crate::theme::hint(labels[i]));
                        ui.spacing_mut().item_spacing.x = space::M;
                        let max = [90.0, 180.0][i];
                        let parser = |t: &str| match two_numbers(t) {
                            Some(pair) => {
                                let pair = lat_lon(pair)?;
                                pasted.set(Some(pair));
                                Some(pair[i])
                            }
                            None => t.trim().parse().ok().filter(|v: &f64| v.is_finite()),
                        };
                        let mono = egui::TextStyle::Monospace.resolve(ui.style());
                        let was = ui.style().text_styles.clone();
                        ui.style_mut().text_styles.insert(egui::TextStyle::Button, mono.clone());
                        ui.style_mut().text_styles.insert(egui::TextStyle::Body, mono);
                        let r = ui.add_sized([field_w, crate::theme::ROW], crate::theme::Number::new(&mut vals[i]).range(-max..=max).fixed_decimals(7).step(1e-6).speed(1e-6).shift_faster().on_enter().no_arrows().parser(parser));
                        dragging |= r.dragged();
                        apply |= r.drag_stopped() || (r.changed() && !r.dragged());
                        ui.style_mut().text_styles = was;
                    }
                    ui.spacing_mut().item_spacing.x = space::S;
                    let can_swap = now[1].abs() <= 90.0;
                    swap = crate::ui::row_icon_button_if(ui, can_swap, "arrow-left-right").on_hover_text(tr("Swap latitude and longitude")).clicked();
                    let id = ui.scope_id().with(("copy_coords", ds.osm_id(p)));
                    crate::ui::copy_button(ui, id, tr("Copy coordinates"), || coords_text(c), |ui, icon| crate::ui::row_icon_button_if(ui, true, icon));
                });
                if self.coords_cancelled {
                    self.coords_cancelled = dragging;
                    (vals, dragging, apply) = (now, false, false);
                }
                if let Some(pair) = pasted.get() {
                    vals = pair;
                    apply = true;
                }
                if swap {
                    vals = [now[1], now[0]];
                    apply = true;
                }
                self.coords_dragged = dragging.then_some((p, vals));
                self.coords_mark = dragging.then_some(mapache_editor::module::Mark::Gap { from: now, to: vals });
                if apply && mapache_core::LatLon::from_degrees(vals[0], vals[1]) != c {
                    move_to = Some(json!({ "coords": { ds.osm_id(p).to_string(): vals } }));
                }
            }
        });
        self.wants_history |= history;
        if let Some(params) = move_to {
            out.push(ActionCall::new("edit.set_coords", params));
        }
        if isolate {
            self.wants_isolate = true;
        }
        let mut search_opened = false;
        if toggle_search {
            self.search = if self.search.is_some() { None } else { Some(String::new()) };
            self.search_for = l.selection_version();
            search_opened = self.search.is_some();
            self.suggest = None;
        }
        Head { preset, search_opened, search_button }
    }

    fn body(&mut self, ui: &mut egui::Ui, editor: &Editor, head: Head, out: &mut Vec<ActionCall>) {
        let Some(l) = editor.layer() else {
            crate::theme::panel_title(ui, tr("No data open"), |_| {});
            crate::theme::block(ui, |ui| {
                let (cmd, alt) = if cfg!(target_os = "macos") { ("⌘", "⌥") } else { ("Ctrl", "Alt") };
                gesture_rows(ui, "start_hints", &[
                    (&[Gesture::Key(cmd), Gesture::Plus, Gesture::Key("K")], "Command Palette"),
                    (&[Gesture::Key(cmd), Gesture::Plus, Gesture::Key("K"), Gesture::Plus, Gesture::Typed("place")], "Search a location"),
                    (&[Gesture::Key(cmd), Gesture::Plus, Gesture::Key("N")], "New layer to draw on"),
                    (&[Gesture::Key(cmd), Gesture::Plus, Gesture::Key("O")], "Open a file"),
                    (&[Gesture::Key("D")], "Download an area"),
                    (&[Gesture::Key(alt), Gesture::Plus, Gesture::Key("D")], "Download what you see"),
                ]);
            });
            return;
        };
        let ds = &l.ds;
        let sel = l.selection();
        if sel.is_empty() {
            if !editor.view.filters.only.is_empty() || !self.shortcut_tips {
                return;
            }
            crate::theme::block(ui, |ui| {
                gesture_hints(ui, self.drag_pans, self.pad_pans);
            });
            ui.add_space(crate::theme::space::M);
            crate::theme::block(ui, |ui| {
                adding_hints(ui);
            });
            return;
        }
        let Head { preset, search_opened, search_button } = head;
        let (tags, here, geometries) = self.shown.as_ref().map(|s| (s.tags.clone(), s.here.clone(), s.geometries.clone())).unwrap_or_default();
        let geoms = geometries_for(ds, sel[0]);
        let search_top = ui.cursor().top();
        if let Some(q) = &mut self.search {
            if search_opened || self.focus_search {
                ui.scroll_to_cursor(Some(egui::Align::TOP));
            }
            let r = crate::ui::search_field(ui, q, tr("Search presets: building, bus stop, street…"), f32::INFINITY);
            if search_opened || std::mem::take(&mut self.focus_search) {
                r.request_focus();
            }
            let sets = mapache_presets::selection_geometries(ds, sel);
            let fits = |r: &mapache_presets::PresetRef| mapache_presets::fits_all(&editor.presets.get(*r).geometry, &sets) && editor.presets.get(*r).is_for(here.as_ref());
            let by_id = |ids: &[String]| -> Vec<mapache_presets::PresetRef> { ids.iter().filter_map(|id| editor.presets.find(id)).filter(|r| fits(r)).collect() };
            let (mut usual, usual_on) = match sel[..] {
                [Prim::Node(n)] if geoms.contains(&mapache_presets::Geometry::Vertex) => editor.presets.expected_vertices(ds, n),
                _ => Default::default(),
            };
            usual.retain(|r| fits(r));
            let usual_title = match usual_on[..] {
                [on] => trf("Usual on {name}", &[("name", &editor.presets.get(on).name)]),
                _ => tr("Usual on these ways").to_string(),
            };
            let mut groups: Vec<(Option<&str>, Vec<mapache_presets::PresetRef>)> = Vec::new();
            if q.trim().is_empty() {
                let favs = by_id(&self.favorites);
                let recent = by_id(&self.recent);
                let mut here: Vec<_> = usual.iter().copied().filter(|r| !favs.contains(r)).collect();
                here.sort_by_key(|r| recent.iter().position(|x| x == r).unwrap_or(usize::MAX));
                let recent: Vec<_> = recent.into_iter().filter(|r| !favs.contains(r) && !here.contains(r)).collect();
                groups.push((Some(tr("Favorites")), favs));
                groups.push((Some(&usual_title), here));
                groups.push((Some(tr("Recent")), recent));
            } else {
                let mut hits: Vec<_> = editor.presets.search(q, None, here.as_ref()).into_iter().filter(|r| fits(r)).collect();
                let is_fav = |r: &mapache_presets::PresetRef| self.favorites.contains(&editor.presets.get(*r).id);
                hits.sort_by_key(|r| (usual.iter().position(|x| x == r).unwrap_or(usize::MAX), !is_fav(r)));
                hits.truncate(30);
                groups.push((None, hits));
            }
            let others: Vec<PresetRef> = if q.trim().is_empty() { Vec::new() } else { editor.presets.search(q, None, here.as_ref()).into_iter().filter(|r| !fits(r)).take(5).collect() };
            let first = groups.iter().flat_map(|(_, v)| v.first()).next().copied();
            let mut chosen = None;
            let mut star = None;
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.y = crate::theme::space::XS;
                for (title, list) in &groups {
                    if list.is_empty() {
                        continue;
                    }
                    if let Some(t) = title {
                        ui.label(crate::theme::hint(*t));
                    }
                    for h in list {
                        let p = editor.presets.get(*h);
                        let pack = editor.presets.pack_of(*h).short_name();
                        let fav = self.favorites.contains(&p.id);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                            let icon = RichText::new(crate::icons::icon("star")).size(crate::theme::size::ROW_ICON);
                            let icon = if fav { icon.color(crate::theme::warning(ui)) } else { icon.weak() };
                            if ui.add(egui::Button::new(icon).frame(false)).on_hover_text(if fav { tr("Remove from favorites") } else { tr("Add to favorites") }).clicked() {
                                star = Some(p.id.clone());
                            }
                            if crate::theme::list_row(ui, false, &format!("{}  ·  {pack}", p.name), false).clicked() {
                                chosen = Some(p.id.clone());
                            }
                        });
                    }
                }
                if groups.iter().all(|(_, v)| v.is_empty()) {
                    ui.label(crate::theme::hint(if q.trim().is_empty() { tr("Type to search. Star presets to keep them here.") } else { tr("No preset matches") }));
                }
                if !others.is_empty() {
                    ui.add_space(crate::theme::space::S);
                    ui.label(crate::theme::hint(tr("Only for other geometries:")));
                    let mut mine: Vec<String> = Vec::new();
                    for g in sets.iter().flatten() {
                        let g = tr(g.label()).to_string();
                        if !mine.contains(&g) {
                            mine.push(g);
                        }
                    }
                    let mine = mine.join(", ");
                    for r in &others {
                        let p = editor.presets.get(*r);
                        let theirs = p.geometry.iter().map(|g| tr(g.label()).to_string()).collect::<Vec<_>>().join(", ");
                        ui.label(RichText::new(format!("{}  ·  {theirs}", p.name)).weak()).on_hover_text(trf("Only as {theirs}, not for this {mine}", &[("theirs", &theirs), ("mine", &mine)]));
                    }
                }
            });
            if let (Some(first), true) = (first, ui.input(|i| i.key_pressed(egui::Key::Enter))) {
                chosen = Some(editor.presets.get(first).id.clone());
            }
            if let Some(id) = star {
                self.toggle_favorite(&id);
            }
            if let Some(id) = chosen {
                out.push(ActionCall::new("preset.apply", json!({ "preset": id })));
                self.search = None;
            }
            let area = egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), search_top..=ui.cursor().top()).intersect(ui.clip_rect());
            let outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.contains(p) && !search_button.contains(p)));
            if outside || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.search = None;
            }
        }
        let key = SelKey::of(l);
        let version = l.selection_version();
        let scope = egui::Id::unique(("selection", version));
        if self.inspectors.as_ref().map(|c| c.0) != Some(key) {
            self.inspectors = Some((key, editor.inspectors()));
        }
        let cache = self.inspectors.take();
        let list: &[mapache_editor::module::Inspector] = cache.as_ref().map_or(&[], |c| &c.1);
        let replaces_members = list.iter().any(|i| i.replaces_members);
        self.form_keys = list.iter().flat_map(|i| i.hours.iter().flat_map(|h| h.fields.iter().map(|f| (f.key.clone(), i.title.clone())))).collect();
        if self.reveal.as_ref().is_some_and(|(title, _, asked)| *asked != version || !list.iter().any(|i| i.title == *title)) {
            self.reveal = None;
        }
        let onto = editor.modules().any(|(m, on)| m.id == "ontology" && on);
        let (mut hover, mut focus) = (Vec::new(), None);
        let mut mode_on: Option<(usize, usize)> = self.map_mode_for.filter(|m| m.0 == version).map(|m| (m.1, m.2));
        if mode_on.is_none() && self.auto_mode_for != Some(version) {
            mode_on = list.iter().enumerate().find_map(|(k, ins)| ins.map_modes.iter().position(|m| m.start).map(|i| (k, i)));
            if mode_on.is_some() {
                self.auto_mode_for = Some(version);
            }
        }

        #[derive(Clone, Copy)]
        enum Section {
            Module(usize),
            Fields,
            Tags,
            MemberOf,
            Members(mapache_core::RelIdx),
        }
        let mut shown: Vec<Section> = (0..list.len()).map(Section::Module).collect();
        if preset.is_some() {
            shown.push(Section::Fields);
        }
        shown.push(Section::Tags);
        if !sel.is_empty() {
            shown.push(Section::MemberOf);
        }
        if let &[Prim::Relation(r)] = sel {
            shown.push(Section::Members(r));
        }
        let ids: Vec<String> = shown
            .iter()
            .map(|s| match s {
                Section::Module(k) => format!("module:{}", list[*k].title),
                Section::Fields => "fields".into(),
                Section::Tags => "tags".into(),
                Section::MemberOf => "member_of".into(),
                Section::Members(_) => "members".into(),
            })
            .collect();
        let mut spans = Vec::new();
        for (n, i) in crate::panel_order::order(&ids).into_iter().enumerate() {
            let id = ids[i].clone();
            if n > 0 {
                ui.add_space(crate::theme::space::XL);
                crate::ui::section_rule(ui);
                ui.add_space(crate::theme::space::XS);
            }
            let top = ui.cursor().top();
            match shown[i] {
                Section::Module(k) => {
                    let ins = &list[k];
                    let mut mine = mode_on.filter(|m| m.0 == k).map(|m| m.1);
                    let reveal = self.reveal.as_ref().filter(|r| r.0 == ins.title).map(|r| r.1.clone());
                    if let Some(key) = &reveal {
                        crate::theme::set_open(&format!("props.inspector.{}", ins.title), true);
                        if let Some(h) = &ins.hours {
                            crate::hours_ui::open_tab(ui.ctx(), h, key, scope);
                        }
                    }
                    inspector(ui, &id, ins, ds, out, &mut hover, &mut focus, &mut mine, &mut self.preview_call, &mut self.button_marks, onto, scope, &self.key_issues);
                    if reveal.is_some() {
                        ui.scroll_to_rect(egui::Rect::from_x_y_ranges(ui.max_rect().x_range(), top..=ui.cursor().top()), Some(egui::Align::TOP));
                        self.reveal = None;
                    }
                    match mine {
                        Some(i) => mode_on = Some((k, i)),
                        None if mode_on.is_some_and(|m| m.0 == k) => mode_on = None,
                        None => {}
                    }
                    if ins.profile.is_some() && self.photo_layers && !self.photos_near.is_empty() {
                        ui.add_space(crate::theme::space::S);
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                            for (n, (i, about)) in self.photos_near.iter().enumerate() {
                                if ui.small_button(icons::with("camera", &(n + 1).to_string())).on_hover_text(about).clicked() {
                                    self.open_photo = Some(*i);
                                }
                            }
                        });
                    }
                    if let Some(m) = mode_on.filter(|m| m.0 == k).and_then(|m| ins.map_modes.get(m.1)) {
                        self.click = Some((m.action.clone(), m.hint.clone(), m.anywhere, Value::Null));
                        self.click_once = m.once;
                    }
                }
                Section::Fields => {
                    if let Some(r) = preset.filter(|_| crate::theme::collapsible(ui, "props.fields", tr("Fields"), None, |ui| crate::panel_order::grip(ui, "fields"))) {
                        let label_w = (ui.available_width() * 0.36).clamp(88.0, 132.0).floor();
                        let was = ui.spacing().item_spacing.y;
                        ui.spacing_mut().item_spacing.y = crate::theme::space::S + crate::theme::space::XS;
                        let (mut main, mut unused) = preset_fields(&editor.presets, r, &tags, &geometries, here.as_ref());
                        let edited: Vec<&str> = list.iter().filter(|i| crate::theme::is_open(&format!("props.inspector.{}", i.title), true)).flat_map(|i| i.keys.iter().copied()).collect();
                        main.retain(|f| !edited.contains(&f.key.as_str()));
                        unused.retain(|f| !edited.contains(&f.key.as_str()));
                        if !main.is_empty() {
                            for f in &main {
                                self.field_row(ui, editor, ds, f, &tags, label_w, out);
                            }
                        }
                        if !unused.is_empty() {
                            let n = unused.len();
                            crate::theme::show_more(ui, "props.more_fields", trn("Show {n} more field", "Show {n} more fields", n), trn("Hide {n} field", "Hide {n} fields", n), |ui| {
                                for f in &unused {
                                    self.field_row(ui, editor, ds, f, &tags, label_w, out);
                                }
                            });
                        }
                        ui.spacing_mut().item_spacing.y = was;
                    }
                }
                Section::Tags => {
                    let tags_open = crate::theme::collapsible(ui, "props.tags", tr("Tags"), Some(tags.len()), |ui| {
                        crate::panel_order::grip(ui, "tags");
                        let (t, g) = crate::ui::segments(ui, |s| {
                            let t = s.add(self.text_mode, crate::icons::icon("text")).on_hover_text(tr("Edit as text (key=value)"));
                            let g = s.add(!self.text_mode, crate::icons::icon("table")).on_hover_text(tr("Table"));
                            (t, g)
                        });
                        if t.clicked() {
                            self.text_mode = true;
                            self.text = tags_text(&tags);
                        }
                        if g.clicked() {
                            self.text_mode = false;
                        }
                        let paste = crate::keymap::with_key(tr("Paste tags onto the selection"), "app.paste_tags");
                        let none_copied = match crate::keymap::display("app.copy_tags") {
                            Some(k) => trf("No tags copied. Copy an object's tags ({key}), or key=value lines in another program", &[("key", &crate::icons::shortcut(&k))]),
                            None => tr("No tags copied. Copy an object's tags, or key=value lines in another program").to_string(),
                        };
                        if ui.add_enabled(self.tags_copied, egui::Button::new(crate::icons::icon("clipboard-paste")).frame(false)).on_hover_text(paste).on_disabled_hover_text(none_copied).clicked() {
                            out.push(ActionCall::new("app.paste_tags", Value::Null));
                        }
                        let copy = crate::keymap::with_key(tr("Copy tags"), "app.copy_tags");
                        let none = if tags.is_empty() { tr("No tags to copy") } else { tr("The selected objects share no tags") };
                        if ui.add_enabled(tags.values().any(Option::is_some), egui::Button::new(crate::icons::icon("copy")).frame(false)).on_hover_text(copy).on_disabled_hover_text(none).clicked() {
                            out.push(ActionCall::new("app.copy_tags", Value::Null));
                        }
                    });
                    if tags_open {
                        if self.text_mode {
                            self.tags_text_ui(ui, &tags, out);
                        } else {
                            self.tags_table_ui(ui, editor, ds, &tags, out);
                        }
                    }
                }
                Section::MemberOf => self.member_of_ui(ui, editor, l, out),
                Section::Members(r) => self.members_ui(ui, editor, ds, r, !replaces_members, out),
            }
            spans.push((id, egui::Rangef::new(top, ui.cursor().top())));
        }
        crate::panel_order::drop(ui, &ids, &spans);
        if std::mem::take(&mut self.members_mode_new) {
            mode_on = None;
            self.aiming = None;
        } else if mode_on.is_some() || self.aiming.is_some() {
            self.members_mode = None;
        }
        self.map_mode_for = mode_on.map(|(k, i)| (version, k, i));
        if !hover.is_empty() {
            self.hover = hover;
        }
        if focus.is_some() {
            self.focus = focus;
        }
        self.inspecting = !list.is_empty();
        self.inspectors = cache;
        if let Some(i) = out.iter().position(|c| c.action == "app.add_key") {
            let c = out.remove(i);
            if let Some(k) = c.params.get("key").and_then(Value::as_str) {
                self.new_row = (k.to_string(), String::new());
            }
        }
    }

    fn member_of_ui(&mut self, ui: &mut egui::Ui, editor: &Editor, l: &mapache_editor::Layer, out: &mut Vec<ActionCall>) {
        let ds = &l.ds;
        let sel = l.selection();
        let key = SelKey::of(l);
        if self.member_of.as_ref().is_none_or(|c| c.0 != key) {
            self.member_of = Some((key, member_of_rows(ds, sel)));
        }
        let Some(cache) = self.member_of.take() else { return };
        let mut came_from = None;
        let rows = &cache.1;
        let many = sel.len() > 1;
        let rels = rows.iter().filter(|w| w.first).count();
        let mut parents = false;
        let on_server = !many && ds.server.is_some() && ds.osm_id(sel[0]).id > 0;
        let open = crate::theme::collapsible(ui, "props.member_of", tr("Member of"), Some(rels), |ui| {
            crate::panel_order::grip(ui, "member_of");
            if on_server && crate::theme::icon_button(ui, "cloud-download").on_hover_text(tr("Download the ways and relations that use it")).clicked() {
                parents = true;
            }
        });
        if parents {
            out.push(ActionCall::new("osm.download_referrers", json!({ "ids": [ds.osm_id(sel[0]).to_string()] })));
        }
        let missing = |r: mapache_core::RelIdx| {
            let there: rustc_hash::FxHashSet<Prim> = ds.relation(r).members.iter().map(|m| m.prim).collect();
            sel.iter().copied().filter(|p| !there.contains(p)).collect::<Vec<Prim>>()
        };
        const MAX_ROWS: usize = 100;
        for row in rows.iter().filter(|_| open).take(MAX_ROWS) {
            let (r, rp) = (row.rel, Prim::Relation(row.rel));
            let rid = ds.osm_id(rp).to_string();
            let w = ui.available_width();
            ui.allocate_ui_with_layout(egui::vec2(w, crate::theme::ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let hint = if many { trn("Remove the {n} selected object from this relation", "Remove the {n} selected objects from this relation", row.count) } else { tr("Remove from this relation").to_string() };
                if crate::theme::icon_button(ui, "x").on_hover_text(hint).clicked() {
                    out.push(match &row.indices[..] {
                        [i] => ActionCall::new("relation.remove_member", json!({ "relation": rid, "index": i })),
                        ix => ActionCall::new("relation.remove_members", json!({ "relation": rid, "indices": ix })),
                    });
                }
                let others = sel.len() - row.count;
                if many && others > 0 {
                    let hint = trn("Add the other {n} selected object", "Add the other {n} selected objects", others);
                    if crate::theme::icon_button(ui, "plus").on_hover_text(hint).clicked() {
                        let ids = ds.id_strings(missing(r));
                        out.push(ActionCall::new("relation.add_member", json!({ "relation": rid, "ids": ids, "connect": true })));
                    }
                }
                let mut role = match row.role {
                    Some(x) if ds.str(x).is_empty() => tr("no role").to_string(),
                    Some(x) => ds.str(x).to_string(),
                    None => tr("mixed roles").to_string(),
                };
                if many {
                    // TRANSLATORS: how many of the selected objects are in a relation.
                    role = format!("{role} · {}", trf("{k} of {n}", &[("k", &row.count), ("n", &sel.len())]));
                }
                let rest = ui.available_width().max(0.0);
                ui.allocate_ui_with_layout(egui::vec2(rest, crate::theme::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.set_max_width(rest);
                    let name = relation_label(editor, ds, r);
                    ui.label(RichText::new(icons::icon(icons::relation(ds, rp))).weak());
                    let link = egui::Label::new(RichText::new(&name).color(ui.visuals().hyperlink_color)).truncate().selectable(false).sense(egui::Sense::click());
                    if ui.add(link).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        out.push(crate::map::select(ds, &[rp]));
                        came_from = Some((rp, row.indices.clone()));
                    }
                    ui.add(egui::Label::new(RichText::new(role).weak()).truncate());
                });
            });
        }
        if open && rows.len() > MAX_ROWS {
            ui.label(crate::theme::hint(trn("and {n} more", "and {n} more", rows.len() - MAX_ROWS)));
        }
        if self.add_rel.0 != *sel {
            self.add_rel = (sel.to_vec(), String::new(), String::new());
        }
        if open {
            let (_, q, role) = &mut self.add_rel;
            ui.add_space(crate::theme::space::M);
            ui.label(crate::theme::strong(tr("Add to relation"), crate::theme::size::BODY));
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.horizontal(|ui| {
                    const ROLE_W: f32 = 80.0;
                    crate::ui::search_field(ui, q, tr("Find a relation by name, ref or type"), ui.available_width() - ROLE_W - ui.spacing().item_spacing.x);
                    ui.add_sized([ui.available_width(), crate::theme::ROW], crate::ui::TextEdit::singleline(role).hint_text(tr("role")));
                });
                let ql = crate::i18n::Search::new(q);
                let mut near: Vec<mapache_core::RelIdx> = Vec::new();
                for &sp in sel.iter().take(50) {
                    let ns: Vec<_> = match sp {
                        Prim::Way(w) => ds.way(w).nodes.clone(),
                        Prim::Node(n) => vec![n],
                        _ => vec![],
                    };
                    for n in ns {
                        for w in ds.ways_of(n) {
                            near.extend(ds.relations_of(Prim::Way(w)).iter().copied());
                        }
                    }
                }
                near.sort_unstable();
                near.dedup();
                let mut list: Vec<mapache_core::RelIdx> = near;
                if !ql.is_empty() {
                    list = relations_found(&mut self.rel_found, editor, l, q).to_vec();
                }
                list.retain(|r| !sel.contains(&Prim::Relation(*r)));
                let already: FxHashMap<mapache_core::RelIdx, usize> = rows.iter().map(|w| (w.rel, w.count)).collect();
                ui.scope(|ui| {
                    if list.is_empty() {
                        if !ql.is_empty() {
                            ui.label(RichText::new(tr("No relation matches")).weak());
                        }
                    } else if ql.is_empty() {
                        ui.add_space(crate::theme::space::XS);
                        ui.label(crate::theme::hint(tr("Nearby relations")));
                    }
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for r in list.into_iter().take(60) {
                        let has = already.get(&r).copied().unwrap_or(0);
                        let note = match has {
                            0 => String::new(),
                            _ if many => trf("{k} of {n} already in it", &[("k", &has), ("n", &sel.len())]),
                            _ => tr("already in it").to_string(),
                        };
                        let mut b = crate::theme::list_row_note(ui, false, &relation_label(editor, ds, r), &note, false);
                        if has == sel.len() {
                            b = b.on_hover_text(trn("Already in it, so it goes in a second time", "All already in it, so they go in a second time", sel.len()));
                        }
                        if b.clicked() {
                            let new = missing(r);
                            let ids = ds.id_strings(if new.is_empty() { sel.to_vec() } else { new });
                            out.push(ActionCall::new(
                                "relation.add_member",
                                json!({ "relation": ds.osm_id(Prim::Relation(r)).to_string(), "ids": ids, "role": role.trim(), "connect": true }),
                            ));
                        }
                    }
                });
            });
        }
        if came_from.is_some() {
            self.came_from = came_from;
        }
        self.member_of = Some(cache);
    }
}

struct MemberOfRow {
    rel: mapache_core::RelIdx,
    indices: Vec<usize>,
    count: usize,
    role: Option<mapache_core::Sym>,
    first: bool,
}

type MemberOf = (SelKey, Vec<MemberOfRow>);

fn member_of_rows(ds: &DataSet, sel: &[Prim]) -> Vec<MemberOfRow> {
    let mut seen = rustc_hash::FxHashSet::default();
    let rels: Vec<mapache_core::RelIdx> = sel.iter().flat_map(|&p| ds.relations_of(p).iter().copied()).filter(|&r| seen.insert(r)).collect();
    if rels.is_empty() {
        return Vec::new();
    }
    let picked: rustc_hash::FxHashSet<Prim> = sel.iter().copied().collect();
    let mut out = Vec::new();
    for r in rels {
        let members = &ds.relation(r).members;
        let indices: Vec<usize> = (0..members.len()).filter(|&i| picked.contains(&members[i].prim)).collect();
        let Some(&i0) = indices.first() else { continue };
        if sel.len() == 1 {
            out.extend(indices.iter().map(|&i| MemberOfRow { rel: r, indices: vec![i], count: 1, role: Some(members[i].role), first: i == i0 }));
            continue;
        }
        let count = indices.iter().map(|&i| members[i].prim).collect::<rustc_hash::FxHashSet<_>>().len();
        let role = Some(members[i0].role).filter(|&x| indices.iter().all(|&i| members[i].role == x));
        out.push(MemberOfRow { rel: r, indices, count, role, first: true });
    }
    out
}

fn relations_found<'a>(found: &'a mut Option<RelFound>, editor: &Editor, l: &mapache_editor::Layer, q: &str) -> &'a [mapache_core::RelIdx] {
    let ds = &l.ds;
    let key = (l.uid, ds.generation(), crate::i18n::current(), q.to_string());
    if found.as_ref().is_none_or(|c| c.0 != key) {
        let ql = crate::i18n::Search::new(q);
        let list = ds.relation_indices().filter(|&r| ds.is_live(Prim::Relation(r)) && ql.finds(&format!("{} {}", relation_label(editor, ds, r), ds.osm_id(Prim::Relation(r))))).collect();
        *found = Some((key, list));
    }
    found.as_ref().map_or(&[], |c| &c.1)
}

type RelFound = ((u64, u64, &'static str, String), Vec<mapache_core::RelIdx>);

pub(crate) fn kind_of(editor: &Editor, ds: &DataSet, p: Prim) -> Option<String> {
    editor.presets.match_prim(ds, p).map(|r| kind_named(editor, r, mapache_presets::is_superroute(ds, p)))
}

pub(crate) fn kind_named(editor: &Editor, r: PresetRef, superroute: bool) -> String {
    let preset = editor.presets.get(r);
    if !superroute || preset.tags.get("type").is_none_or(|t| t != "route") {
        return preset.name.clone();
    }
    match preset.tags.len() {
        1 => tr("Superroute").to_string(),
        _ => trf("Superroute ({type})", &[("type", &preset.name)]),
    }
}

pub(crate) fn relation_kind(editor: &Editor, ds: &DataSet, p: Prim) -> String {
    kind_of(editor, ds, p).or_else(|| ds.tag(p, "type").map(str::to_string)).unwrap_or_else(|| tr("Relation").to_string())
}

fn relation_label(editor: &Editor, ds: &DataSet, r: mapache_core::RelIdx) -> String {
    let rp = Prim::Relation(r);
    let kind = relation_kind(editor, ds, rp);
    let id = ds.osm_id(rp);
    match title(ds, rp) {
        Some(n) => format!("{n} · {kind}"),
        None if id.id < 0 => trf("{kind} · new, no name", &[("kind", &kind)]),
        None => trf("{kind} · no name ({id})", &[("kind", &kind), ("id", &id)]),
    }
}

impl Props {
    #[allow(clippy::too_many_arguments)]
    fn member_drop(&mut self, ui: &mut egui::Ui, ds: &DataSet, r: mapache_core::RelIdx, rid: &str, top: f32, list_rows: &[ListRow], out: &mut Vec<ActionCall>) {
        let rp = Prim::Relation(r);
        let Some((_, rows, carried, _)) = self.member_drag.clone().filter(|(p, _, _, g)| *p == rp && *g == ds.generation()) else {
            self.member_drag = None;
            return;
        };
        let n = ds.relation(r).members.len();
        let gap = ui.spacing().item_spacing.y;
        let step = crate::theme::ROW + gap;
        let list = egui::Rect::from_x_y_ranges(ui.min_rect().x_range(), top..=(top + list_rows.len() as f32 * step));
        let slot = ui.ctx().pointer_latest_pos().filter(|p| list.expand2(egui::vec2(0.0, step)).contains(*p)).map(|p| (((p.y - top) / step).round().max(0.0) as usize).min(list_rows.len()));
        let at = slot.map(|k| list_rows[..k].iter().filter(|x| matches!(x, ListRow::Member(_))).count());
        let cancel = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if cancel || !ui.input(|i| i.pointer.primary_down()) {
            self.member_drag = None;
            let Some(at) = at.filter(|_| !cancel) else { return };
            let to = at - rows.iter().filter(|&&r| r < at).count();
            let order = mapache_tools::members::moved_to(n, &rows, to);
            if order.iter().enumerate().all(|(k, &i)| k == i) {
                return;
            }
            let went = mapache_tools::members::positions(&order);
            if let Some(p) = &mut self.picked {
                p.expect(crate::members_list::sent_by_order(&order));
            }
            self.moved = Some((rp, went[rows[0]], rows[0], std::time::Instant::now()));
            out.push(ActionCall::new("relation.move_members", json!({ "relation": rid, "indices": rows, "to": to })));
            return;
        }
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        ui.ctx().request_repaint();
        if let Some(k) = slot {
            let y = top + k as f32 * step - gap / 2.0;
            crate::ui::drop_line(ui, list.x_range(), y);
        }
        if let Some(p) = ui.ctx().pointer_latest_pos() {
            egui::Area::new(egui::Id::unique("member-drag-carried")).order(egui::Order::Tooltip).fixed_pos(p + egui::vec2(14.0, 6.0)).interactable(false).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(220.0);
                    ui.add(egui::Label::new(RichText::new(&carried).strong()).truncate());
                });
            });
        }
        let clip = ui.clip_rect();
        if let Some(y) = ui.ctx().pointer_latest_pos().map(|p| p.y) {
            let edge = 2.0 * step;
            if y < clip.top() + edge {
                ui.scroll_with_delta(egui::vec2(0.0, step / 2.0));
            } else if y > clip.bottom() - edge {
                ui.scroll_with_delta(egui::vec2(0.0, -step / 2.0));
            }
        }
    }

    fn members_ui(&mut self, ui: &mut egui::Ui, editor: &Editor, ds: &DataSet, r: mapache_core::RelIdx, open: bool, out: &mut Vec<ActionCall>) {
        use crate::members_list::{sent_by_order, sent_by_removing, Picked};
        use mapache_tools::members as order_of;
        let rp = Prim::Relation(r);
        let rid = ds.osm_id(rp).to_string();
        let members = &ds.relation(r).members;
        let n = members.len();
        self.picked.get_or_insert_with(|| Picked::new(rp, ds.generation())).sync(rp, ds.generation(), n);
        let came: Option<usize> = self.came_from.take_if(|(p, _)| *p == rp).and_then(|(_, rows)| {
            let rows: Vec<usize> = rows.into_iter().filter(|&i| i < n).collect();
            self.picked.as_mut()?.set(&rows);
            rows.first().copied()
        });
        let id = if open { "props.members" } else { "props.members.raw" };
        let missing = ds.members_to_download(r).0.len();
        let alone = editor.selection() == [rp];
        let show_sort = alone && n >= 2;
        let can_sort = show_sort && {
            let key = (rp, ds.generation());
            match self.sortable {
                Some((k, can)) if k == key => can,
                _ => {
                    let can = editor.check("tool.sort_members").is_ok();
                    self.sortable = Some((key, can));
                    can
                }
            }
        };
        let all_reversed = order_of::reversed(ds, members, &[]);
        let can_reverse = show_sort && changes(&all_reversed);
        let (mut sort, mut reverse, mut download) = (false, false, false);
        if self.members_mode.is_some_and(|m| m != rp) || !alone || !open {
            self.members_mode = None;
        }
        let mut mode_on = self.members_mode.is_some();
        let copied = self.members_copied.as_ref().map(|c| c.ids.len());
        let mut paste = false;
        let shown = crate::theme::collapsible_with(ui, id, tr("Members"), Some(n), open, |ui| {
            crate::panel_order::grip(ui, "members");
            if missing > 0 {
                let (text, hover) = crate::outliner::missing_members(missing);
                if ui.add(egui::Button::new(egui::RichText::new(text).color(crate::theme::warning(ui))).small()).on_hover_text(hover).clicked() {
                    download = true;
                }
            }
            let named = |name: &str, what: &str| format!("{name}\n{what}");
            if show_sort {
                let b = ui.add_enabled(can_sort, egui::Button::new(icons::icon("arrow-down-wide-narrow")).small());
                if b.on_hover_text(named(tr("Sort"), tr("Points first, then the ways end to end, then relations")))
                    .on_disabled_hover_text(named(tr("Sort"), tr("Sorting leaves them as they are (it chains the ways that meet at their ends)")))
                    .clicked()
                {
                    sort = true;
                }
                let b = ui.add_enabled(can_reverse, egui::Button::new(icons::icon("arrow-up-down")).small());
                if b.on_hover_text(named(tr("Reverse"), tr("All the members in the opposite order (stops and platforms stay in front, roles as they are)")))
                    .on_disabled_hover_text(named(tr("Reverse"), tr("Reversing leaves them as they are")))
                    .clicked()
                {
                    reverse = true;
                }
            }
            if alone && open && ui.add(egui::Button::selectable(mode_on, icons::icon("mouse-pointer-click")).small()).on_hover_text(named(tr("Edit on the map"), tr("A click on an object adds it, on a member takes it out"))).clicked() {
                mode_on = !mode_on;
            }
            if let Some(k) = copied.filter(|_| open) {
                let name = format!("{}  ({})", trn("Paste {n} member", "Paste {n} members", k), icons::shortcut("Cmd+V"));
                if ui.add(egui::Button::new(icons::icon("clipboard-paste")).small()).on_hover_text(named(&name, tr("Below the selected members, else at the end"))).clicked() {
                    paste = true;
                }
            }
        });
        if paste {
            let at = self.picked.as_ref().and_then(|p| p.rows.last().map(|&i| i + 1)).unwrap_or(n);
            self.paste_members(&rid, at, out);
        }
        match (mode_on, self.members_mode.is_some()) {
            (true, false) => {
                self.members_mode = Some(rp);
                self.members_mode_new = true;
            }
            (false, true) => self.members_mode = None,
            _ => {}
        }
        if self.members_mode.is_some() {
            let after = self.picked.as_mut().filter(|p| p.rows.len() == 1).map(|p| {
                let at = p.indices()[0] + 1;
                p.expect_insert(at);
                at
            });
            let hint = trf("Click an object to add it to the relation, a member to take it out · {back} undoes · Enter or Esc finishes", &[("back", &icons::shortcut("Backspace"))]);
            let mut own = json!({ "relation": rid });
            if let Some(at) = after {
                own["index"] = json!(at);
            }
            self.click = Some(("relation.toggle_member".into(), hint, false, own));
            self.click_once = false;
        }
        if sort {
            out.push(ActionCall::new("tool.sort_members", json!({})));
        }
        if reverse {
            out.push(ActionCall::new("relation.reverse_members", json!({ "relation": rid })));
            if let Some(p) = &mut self.picked {
                p.expect(sent_by_order(&all_reversed));
            }
        }
        if download {
            out.push(ActionCall::new("relation.download_members", json!({ "ids": [rid] })));
        }
        if !shown {
            self.member_drag = None;
            return;
        }
        let chained = matches!(ds.tag(rp, "type").unwrap_or(""), "" | "route" | "superroute" | "waterway" | "multipolygon" | "boundary" | "multilinestring");
        let rings = matches!(ds.tag(rp, "type"), Some("multipolygon" | "boundary"));
        let key = (rp, ds.generation());
        let links = match self.links.take() {
            Some((k, l)) if k == key => l,
            _ => match (chained, rings) {
                (true, true) => crate::continuity::rings(ds, members),
                (true, false) => crate::continuity::continuity(ds, members),
                _ => Vec::new(),
            },
        };
        let wide = crate::continuity::wide(&links);
        match &self.kept_gap {
            Some((p, g, mark)) if *p == rp && *g == ds.generation() => self.gap_mark = Some(mark.clone()),
            _ => self.kept_gap = None,
        }
        let mut go: Option<usize> = came;
        if let Some(i) = came {
            self.moved = Some((rp, i, i, std::time::Instant::now()));
        }
        let mut warned: Option<usize> = None;
        if chained && !rings {
            use crate::continuity::Break;
            let gaps = links.iter().filter(|l| matches!(l.brk, Break::Gap { .. }) && !l.side).count();
            let apart = links.iter().filter(|l| matches!(l.brk, Break::Gap { .. }) && l.side).count();
            let loose = links.iter().filter(|l| matches!(l.brk, Break::Loose { .. })).count();
            let branches = links.iter().filter(|l| l.branch_out.is_some()).count();
            let forks = links.iter().filter(|l| matches!(l.brk, Break::Fork { .. })).count();
            let midways = links.iter().filter(|l| matches!(l.brk, Break::Midway { .. })).count();
            let against = links.iter().filter(|l| matches!(l.brk, Break::AgainstRole { .. })).count();
            let inner = links.iter().filter(|l| l.inner > 0).count();
            let last = self.went.filter(|(p, _)| *p == rp).map(|(_, i)| i);
            let mark = |ui: &mut egui::Ui, text: RichText, kind: &dyn Fn(&crate::continuity::Link) -> bool| {
                let rows: Vec<usize> = links.iter().enumerate().filter(|(_, l)| kind(l)).map(|(i, _)| i).collect();
                let hint = if rows.len() > 1 { tr("Click to go to the next one, in the list and on the map") } else { tr("Click to go to it, in the list and on the map") };
                let r = ui.add(egui::Label::new(text).selectable(false).sense(egui::Sense::click())).on_hover_text(hint).on_hover_cursor(egui::CursorIcon::PointingHand);
                r.clicked().then(|| rows.iter().copied().find(|&i| last.is_none_or(|l| i > l)).or(rows.first().copied())).flatten()
            };
            let warn = |ui: &mut egui::Ui, text: String, kind: &dyn Fn(&crate::continuity::Link) -> bool| {
                let text = RichText::new(text).color(crate::theme::warning(ui)).size(crate::theme::size::SMALL);
                mark(ui, text, kind)
            };
            if gaps > 0 {
                warned = warned.or(warn(ui, crate::i18n::trn("⚠ {n} gap between ways (red cut)", "⚠ {n} gaps between ways (red cuts)", gaps), &|l| matches!(l.brk, Break::Gap { .. }) && !l.side));
            }
            if apart > 0 {
                warned = warned.or(warn(ui, crate::i18n::trn("⚠ {n} variant doesn't join the route (red cut)", "⚠ {n} variants don't join the route (red cuts)", apart), &|l| matches!(l.brk, Break::Gap { .. }) && l.side));
            }
            if branches > 0 {
                warned = warned.or(warn(ui, crate::i18n::trn("⚠ {n} branch that leads nowhere (orange, on the side)", "⚠ {n} branches that lead nowhere (orange, on the side)", branches), &|l| l.branch_out.is_some()));
            }
            if forks > 0 {
                warned = warned.or(warn(ui, crate::i18n::trn("⚠ {n} way starts in the middle of another (orange dot)", "⚠ {n} ways start in the middle of others (orange dots)", forks), &|l| matches!(l.brk, Break::Fork { .. })));
            }
            if midways > 0 {
                warned = warned.or(warn(ui, crate::i18n::trn("⚠ {n} way to split where the route goes on along it (orange cut)", "⚠ {n} ways to split where the route goes on along them (orange cuts)", midways), &|l| matches!(l.brk, Break::Midway { .. })));
            }
            if against > 0 {
                warned = warned.or(warn(ui, crate::i18n::trn("⚠ {n} way whose role says the other way (orange arrow)", "⚠ {n} ways whose roles say the other way (orange arrows)", against), &|l| matches!(l.brk, Break::AgainstRole { .. })));
            }
            if inner > 0 {
                warned = warned.or(warn(ui, crate::i18n::trn("⚠ {n} route in it with breaks of its own (orange ring)", "⚠ {n} routes in it with breaks of their own (orange rings)", inner), &|l| l.inner > 0));
            }
            if loose > 0 {
                let text = crate::i18n::trn("{n} alternative joins the route at one end only", "{n} alternatives join the route at one end only", loose);
                warned = warned.or(mark(ui, crate::theme::hint(text), &|l| matches!(l.brk, Break::Loose { .. })));
            }
            if gaps + apart + branches + forks + midways + against + inner > 0 {
                ui.label(crate::theme::hint(tr("Click a warning to go to its mark. Click a mark to see it on the map and fix it")));
            }
            if let Some(i) = warned {
                self.went = Some((rp, i));
                self.focus = Some(crate::continuity::about_row(members, &links, i));
                self.moved = Some((rp, i, i, std::time::Instant::now()));
            }
        }
        go = go.or(warned);
        let list_id = egui::Id::unique(("members-list", rp));
        self.members_list = Some(list_id);
        if ui.memory(|m| m.has_focus(list_id)) {
            ui.memory_mut(|m| m.set_focus_lock_filter(list_id, egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true }));
            if let Some(i) = self.member_keys(ui, ds, r, &rid, list_id, out) {
                go = Some(i);
                self.hover = vec![members[i].prim];
            }
        }
        self.members_bar(ui, editor, ds, r, &rid, out);
        let fillable: Vec<usize> = if editor.selection() == [rp] && editor.check("tool.pt_fill_gaps").is_ok() {
            let a = mapache_mod_transit::route::analyze(ds, r);
            mapache_mod_transit::edit::gaps(&a).iter().map(|g| g.after.0).collect()
        } else {
            Vec::new()
        };
        const FLASH: f32 = 0.9;
        let flash = self.moved.filter(|(p, ..)| *p == rp).map(|(_, to, from, at)| (to, from, at.elapsed().as_secs_f32())).filter(|(.., t)| *t < FLASH);
        if flash.is_some() {
            ui.ctx().request_repaint();
        } else {
            self.moved = None;
        }
        if mapache_core::multipolygon::is_multipolygon(ds, r) {
            let rings = mapache_core::multipolygon::rings(ds, r);
            let text = if rings.unclosed.is_empty() {
                format!("{}, {}", crate::i18n::trn("{n} outer ring", "{n} outer rings", rings.outer.len()), crate::i18n::trn("{n} inner ring", "{n} inner rings", rings.inner.len()))
            } else {
                crate::i18n::trn("⚠ {n} way doesn't close into a ring", "⚠ {n} ways don't close into rings", rings.unclosed.len())
            };
            ui.label(crate::theme::hint(text));
        }
        let picked: Vec<usize> = self.picked.as_ref().map(|p| p.indices()).unwrap_or_default();
        let mut seen = rustc_hash::FxHashSet::default();
        self.picked_prims = picked.iter().map(|&i| members[i].prim).filter(|&p| ds.is_live(p) && seen.insert(p)).collect();
        let mut clicked: Option<(usize, bool)> = None;
        let top = ui.cursor().top();
        let rows: Vec<ListRow> = (0..n).flat_map(|i| links.get(i).filter(|l| matches!(l.brk, crate::continuity::Break::Gap { .. })).map(|_| ListRow::Gap(i)).into_iter().chain([ListRow::Member(i)])).collect();
        let go = go.and_then(|i| rows.iter().position(|x| *x == ListRow::Member(i)));
        crate::theme::virtual_rows_to(ui, crate::theme::ROW, rows.len(), go, |ui, k| {
                let i = match rows[k] {
                    ListRow::Member(i) => i,
                    ListRow::Gap(i) => {
                        let c = crate::continuity::gap_row(ui, ds, members, &links, i, wide, fillable.contains(&i) && !links.get(i).is_some_and(|l| l.side));
                        self.cell_did(ds, r, &rid, i, &fillable, c, out);
                        return;
                    }
                };
                let m = members[i];
                let is_picked = picked.binary_search(&i).is_ok();
                let row = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), crate::theme::ROW));
                let row_resp = ui.interact(row, ui.scope_id().with(("member-row", i)), egui::Sense::click_and_drag());
                if row_resp.drag_started() {
                    let rows = if is_picked { picked.clone() } else { vec![i] };
                    let carried = match rows.len() {
                        1 => format!("{}  {}", icons::icon(icons::prim(ds, m.prim)), member_label(editor, ds, m.prim)),
                        k => crate::i18n::trn("{n} member", "{n} members", k),
                    };
                    self.member_drag = Some((rp, rows, carried, ds.generation()));
                }
                let dragged = self.member_drag.as_ref().is_some_and(|(p, rows, ..)| *p == rp && rows.contains(&i));
                if row_resp.secondary_clicked() {
                    clicked = Some((i, true));
                }
                let them: &[usize] = if is_picked { &picked } else { std::slice::from_ref(&i) };
                let did = member_menu(&row_resp, ds, r, i, them, self.members_copied.as_ref(), out);
                self.member_menu_did(ui.ctx(), ds, r, &rid, them, did, out);
                if row_resp.double_clicked() && ds.is_live(m.prim) {
                    out.push(crate::map::select(ds, &[m.prim]));
                } else if row_resp.clicked() {
                    clicked = Some((i, false));
                }
                if is_picked {
                    ui.painter().rect_filled(row, crate::theme::ROW_RADIUS, crate::ui::color::accent_soft(ui));
                }
                let hovered = ui.rect_contains_pointer(row);
                if hovered && ds.is_live(m.prim) {
                    ui.painter().rect_filled(row, crate::theme::ROW_RADIUS, ui.visuals().widgets.hovered.weak_bg_fill);
                    self.hover = vec![m.prim];
                    self.join_marks = links.get(i).map(|l| l.joins.iter().filter(|&&n| ds.is_placed(n)).map(|&n| mapache_editor::module::Mark::Join { at: degrees(ds, n) }).collect()).unwrap_or_default();
                }
                if let Some((to, from, t)) = flash {
                    let k = 1.0 - t / FLASH;
                    let strength = if i == to { 0.55 } else if i == from { 0.2 } else { 0.0 };
                    if strength > 0.0 {
                        ui.painter().rect_filled(row, crate::theme::ROW_RADIUS, crate::ui::indicator(ui).gamma_multiply(strength * k * k));
                    }
                }
                ui.horizontal(|ui| {
                    let c = if chained { crate::continuity::cell(ui, ds, members, &links, i, wide, fillable.contains(&i) && !links.get(i).is_some_and(|l| l.side)) } else { Default::default() };
                    self.cell_did(ds, r, &rid, i, &fillable, c, out);
                    let icon = icons::prim(ds, m.prim);
                    ui.add(egui::Label::new(RichText::new(icons::icon(icon)).weak()).selectable(false));
                    let role_id = egui::Id::unique(("member-role", rp, i));
                    let editing = matches!(&self.role_edit, Some((p, j, _)) if *p == rp && *j == i);
                    let sid = format!("role:{i}");
                    if !editing {
                        let role = ds.str(m.role).to_string();
                        let resp = ui.add(crate::ui::TextEdit::singleline(&mut role.clone()).id(role_id).desired_width(70.0).hint_text(tr("role")));
                        if resp.gained_focus() || resp.has_focus() {
                            self.role_edit = Some((rp, i, role));
                            self.suggest = Some((sid.clone(), resp.rect, resp.id));
                            self.suggest_sel = None;
                        }
                    } else if let Some((_, _, text)) = &mut self.role_edit {
                        let resp = ui.add(crate::ui::TextEdit::singleline(text).id(role_id).desired_width(70.0).hint_text(tr("role")));
                        let typed = text.trim().to_string();
                        if resp.has_focus() && resp.changed() {
                            self.suggest = Some((sid.clone(), resp.rect, resp.id));
                            self.suggest_sel = None;
                        }
                        if let Some((x, at, _)) = &mut self.suggest
                            && *x == sid
                        {
                            *at = resp.rect;
                        }
                        let listed = self.suggest.as_ref().is_some_and(|(x, ..)| *x == sid);
                        let mut chosen = None;
                        if listed {
                            let items = self.role_suggestions(ui.ctx(), editor, ds, r, &typed);
                            chosen = self.suggestion_popup(ui, &sid, &items);
                        }
                        let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        let waiting = resp.lost_focus() && Self::over_suggestions(ui.ctx(), &sid);
                        let entered = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let chosen_now = chosen.is_some();
                        let role = chosen.or_else(|| (resp.lost_focus() && !escaped && !waiting).then_some(typed));
                        if let Some(role) = role {
                            let several = is_picked && picked.len() > 1;
                            let meant = chosen_now || entered || role != ds.str(m.role);
                            let call = if several && meant && picked.iter().any(|&j| ds.str(members[j].role) != role) {
                                Some(ActionCall::new("relation.set_roles", json!({ "relation": rid, "indices": picked, "role": role })))
                            } else if !several && role != ds.str(m.role) {
                                Some(ActionCall::new("relation.set_role", json!({ "relation": rid, "index": i, "role": role })))
                            } else {
                                None
                            };
                            if let Some(call) = call {
                                out.push(call);
                                if let Some(p) = &mut self.picked {
                                    p.expect(sent_by_order(&(0..n).collect::<Vec<_>>()));
                                }
                            }
                            self.role_edit = None;
                            ui.memory_mut(|m| m.surrender_focus(role_id));
                        } else if (resp.lost_focus() && !waiting) || (!resp.has_focus() && !listed) {
                            self.role_edit = None;
                        }
                    }
                    let label = member_label(editor, ds, m.prim);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                        if (hovered || is_picked) && picked.len() < 2 {
                            if crate::theme::row_icon_button_if(ui, true, "x").on_hover_text(tr("Remove member")).clicked() {
                                if let Some(p) = &mut self.picked {
                                    p.expect(sent_by_removing(n, &[i]));
                                }
                                out.push(ActionCall::new("relation.remove_member", json!({ "relation": rid, "index": i })));
                            }
                            for (up, icon, text) in [(false, "chevron-down", tr("Move down")), (true, "chevron-up", tr("Move up"))] {
                                let order = order_of::shifted(n, &[i], up);
                                if crate::theme::row_icon_button_if(ui, order.is_some(), icon).on_hover_text(text).clicked() {
                                    if let (Some(order), Some(p)) = (order, &mut self.picked) {
                                        let to = if up { i - 1 } else { i + 1 };
                                        p.expect(sent_by_order(&order));
                                        self.moved = Some((rp, to, i, std::time::Instant::now()));
                                    }
                                    out.push(ActionCall::new("relation.shift_members", json!({ "relation": rid, "indices": [i], "by": if up { -1 } else { 1 } })));
                                }
                            }
                        }
                        let w = ui.available_width().max(0.0);
                        let live = ds.is_live(m.prim);
                        let color = if live { ui.visuals().hyperlink_color } else { ui.visuals().weak_text_color() };
                        ui.allocate_ui_with_layout(egui::vec2(w, crate::theme::ROW), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_max_width(w);
                            let text = egui::Label::new(RichText::new(&label).color(color)).truncate();
                            if live {
                                let resp = ui.add(text.selectable(false).show_tooltip_when_elided(false).sense(egui::Sense::click())).on_hover_ui(|ui| member_card(ui, ds, m.prim, &label));
                                let did = member_menu(&resp, ds, r, i, them, self.members_copied.as_ref(), out);
                                self.member_menu_did(ui.ctx(), ds, r, &rid, them, did, out);
                                if resp.secondary_clicked() {
                                    clicked = Some((i, true));
                                }
                                if resp.double_clicked() {
                                    out.push(crate::map::select(ds, &[m.prim]));
                                } else if resp.clicked() {
                                    clicked = Some((i, false));
                                }
                            } else {
                                ui.add(text).on_hover_text(tr("Not downloaded. Use Download above the members, or download the area"));
                            }
                        });
                    });
                });
                if dragged {
                    ui.painter().rect_filled(row, crate::theme::ROW_RADIUS, ui.visuals().panel_fill.gamma_multiply(0.7));
                }
        });
        self.member_drop(ui, ds, r, &rid, top, &rows, out);
        let area = egui::Rect::from_x_y_ranges(ui.min_rect().x_range(), top..=ui.cursor().top().max(top));
        ui.interact(area, list_id, egui::Sense::focusable_noninteractive());
        if let Some((i, right)) = clicked {
            let mods = ui.input(|x| x.modifiers);
            if let Some(p) = &mut self.picked {
                if right {
                    p.menu_on(i);
                } else {
                    p.click(i, mods.shift, mods.command);
                }
            }
            ui.memory_mut(|m| m.request_focus(list_id));
        }
        self.links = Some((key, links));
    }

    pub fn edit_members_on_map(&mut self, rel: Prim) {
        self.members_mode = Some(rel);
        self.members_mode_new = true;
    }

    pub fn pick_members(&mut self, rel: Prim, generation: u64, rows: &[usize]) {
        let mut p = crate::members_list::Picked::new(rel, generation);
        for (k, &i) in rows.iter().enumerate() {
            p.click(i, false, k > 0);
        }
        self.picked = Some(p);
    }

    #[allow(clippy::too_many_arguments)]
    fn cell_did(&mut self, ds: &DataSet, r: mapache_core::RelIdx, rid: &str, i: usize, fillable: &[usize], c: crate::continuity::CellOut, out: &mut Vec<ActionCall>) {
        let rp = Prim::Relation(r);
        let members = &ds.relation(r).members;
        if !c.hover.is_empty() {
            self.hover = c.hover;
        }
        if let Some((a, b)) = c.gap {
            self.gap_mark = Some(gap_line(ds, a, b));
        }
        if c.fit.is_some() {
            self.fit = c.fit;
        }
        if let Some((a, b)) = c.keep_gap {
            self.kept_gap = Some((rp, ds.generation(), gap_line(ds, a, b)));
        }
        match c.fix {
            Some(crate::continuity::Fix::Remove(ix)) => {
                if let Some(p) = &mut self.picked {
                    p.expect(crate::members_list::sent_by_removing(members.len(), &ix));
                }
                out.push(ActionCall::new("relation.remove_members", json!({ "relation": rid, "indices": ix })));
            }
            Some(crate::continuity::Fix::Split { way, at }) => {
                out.push(crate::map::select(ds, &[Prim::Node(at), members[way].prim]));
                out.push(ActionCall::new("tool.split_way", json!({})));
                out.push(crate::map::select(ds, &[rp]));
            }
            Some(crate::continuity::Fix::SetRole { member, role }) => {
                out.push(ActionCall::new("relation.set_role", json!({ "relation": rid, "index": member, "role": role })));
            }
            Some(crate::continuity::Fix::MoveHere(from)) => {
                out.push(ActionCall::new("relation.move_member", json!({ "relation": rid, "from": from, "to": i })));
                self.moved = Some((rp, i, from, std::time::Instant::now()));
            }
            None => {}
        }
        if let Some(p) = c.open {
            out.push(crate::map::select(ds, &[p]));
        }
        if c.fill {
            let g = fillable.iter().position(|&m| m == i).unwrap_or(0);
            out.push(ActionCall::new("tool.pt_fill_gaps", json!({ "gaps": [g] })));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn member_menu_did(&mut self, ctx: &egui::Context, ds: &DataSet, r: mapache_core::RelIdx, rid: &str, them: &[usize], did: Option<MenuDid>, out: &mut Vec<ActionCall>) {
        match did {
            Some(MenuDid::Sent(sent)) => {
                if let Some(p) = &mut self.picked {
                    p.expect(sent);
                }
            }
            Some(MenuDid::Copy) => self.members_copied = Some(copy_members(ctx, ds, &ds.relation(r).members, them)),
            Some(MenuDid::Paste(at)) => self.paste_members(rid, at, out),
            None => {}
        }
    }

    fn paste_members(&mut self, rid: &str, at: usize, out: &mut Vec<ActionCall>) {
        let Some(c) = &self.members_copied else { return };
        out.push(ActionCall::new("relation.add_member", json!({ "relation": rid, "ids": c.ids, "roles": c.roles, "index": at })));
        if let Some(p) = &mut self.picked {
            p.expect_added(at, c.ids.len());
        }
    }

    fn member_keys(&mut self, ui: &mut egui::Ui, ds: &DataSet, r: mapache_core::RelIdx, rid: &str, list_id: egui::Id, out: &mut Vec<ActionCall>) -> Option<usize> {
        use crate::members_list::{sent_by_order, sent_by_removing};
        use egui::{Key, Modifiers};
        use mapache_tools::members as order_of;
        let members = &ds.relation(r).members;
        let n = members.len();
        let rp = Prim::Relation(r);
        let (copy, paste) = ui.input(|i| (i.events.iter().any(|e| matches!(e, egui::Event::Copy)), i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None })));
        let rows = self.picked.as_ref().map(|p| p.indices()).unwrap_or_default();
        if copy && !rows.is_empty() {
            self.members_copied = Some(copy_members(ui.ctx(), ds, members, &rows));
        }
        if paste.is_some_and(|t| self.members_copied.as_ref().is_some_and(|c| c.text == t)) {
            self.paste_members(rid, rows.last().map_or(n, |&i| i + 1), out);
        }
        let p = self.picked.as_mut()?;
        let key = |m: Modifiers, k: Key| ui.input_mut(|i| i.consume_key(m, k));
        for (up, k) in [(true, Key::ArrowUp), (false, Key::ArrowDown)] {
            let idx = p.indices();
            if key(Modifiers::ALT | Modifiers::COMMAND, k) {
                if idx.is_empty() {
                    return None;
                }
                let order = order_of::to_end(n, &idx, up);
                out.push(ActionCall::new("relation.move_members", json!({ "relation": rid, "indices": idx, "to": if up { 0 } else { n - idx.len() } })));
                p.expect(sent_by_order(&order));
                return Some(if up { 0 } else { n - 1 });
            }
            if key(Modifiers::ALT, k) {
                let order = order_of::shifted(n, &idx, up)?;
                out.push(ActionCall::new("relation.shift_members", json!({ "relation": rid, "indices": idx, "by": if up { -1 } else { 1 } })));
                let to = order_of::positions(&order)[p.cursor];
                p.expect(sent_by_order(&order));
                return Some(to);
            }
            if key(Modifiers::SHIFT, k) {
                p.step(up, true, n);
                return Some(p.cursor);
            }
            if key(Modifiers::NONE, k) {
                p.step(up, false, n);
                return Some(p.cursor);
            }
        }
        if key(Modifiers::COMMAND, Key::A) {
            p.all(n);
        }
        if key(Modifiers::NONE, Key::Delete) || key(Modifiers::NONE, Key::Backspace) {
            let idx = p.indices();
            if !idx.is_empty() {
                out.push(ActionCall::new("relation.remove_members", json!({ "relation": rid, "indices": idx })));
                p.expect(sent_by_removing(n, &idx));
            }
        }
        if key(Modifiers::COMMAND, Key::Enter) {
            let prims: Vec<Prim> = p.rows.iter().map(|&i| members[i].prim).filter(|&x| ds.is_live(x)).collect();
            if !prims.is_empty() {
                out.push(crate::map::select(ds, &prims));
            }
        } else if key(Modifiers::NONE, Key::Enter) {
            let at = p.cursor;
            ui.memory_mut(|m| m.request_focus(egui::Id::unique(("member-role", rp, at))));
        }
        if key(Modifiers::NONE, Key::Escape) {
            if p.rows.is_empty() {
                ui.memory_mut(|m| m.surrender_focus(list_id));
            } else {
                p.rows.clear();
                self.role_for = None;
            }
        }
        None
    }

    fn members_bar(&mut self, ui: &mut egui::Ui, editor: &Editor, ds: &DataSet, r: mapache_core::RelIdx, rid: &str, out: &mut Vec<ActionCall>) {
        use crate::members_list::{sent_by_order, sent_by_removing};
        use mapache_tools::members as order_of;
        let members = &ds.relation(r).members;
        let n = members.len();
        let rp = Prim::Relation(r);
        let idx = self.picked.as_ref().map(|p| p.indices()).unwrap_or_default();
        if n == 0 {
            self.role_for = None;
            return;
        }
        let any = !idx.is_empty();
        if !any {
            self.role_for = None;
        }
        let up = order_of::shifted(n, &idx, true);
        let down = order_of::shifted(n, &idx, false);
        let rev = order_of::reversed(ds, members, &idx);
        let prims: Vec<Prim> = idx.iter().map(|&i| members[i].prim).filter(|&x| ds.is_live(x)).collect();
        let mut act: Option<(ActionCall, Vec<Option<usize>>)> = None;
        let (mut role, mut zoom, mut select) = (false, false, false);
        let shift = |order: &Option<Vec<usize>>, by: i32| order.as_ref().map(|o| (ActionCall::new("relation.shift_members", json!({ "relation": rid, "indices": idx, "by": by })), sent_by_order(o)));
        ui.horizontal(|ui| {
            if any {
                ui.label(crate::theme::hint(trn("{n} selected", "{n} selected", idx.len())));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                let b = crate::theme::row_icon_button_if;
                if b(ui, any, "x").on_hover_text(trn("Remove {n} member", "Remove {n} members", idx.len())).clicked() {
                    act = Some((ActionCall::new("relation.remove_members", json!({ "relation": rid, "indices": idx })), sent_by_removing(n, &idx)));
                }
                if b(ui, !prims.is_empty(), "square-mouse-pointer").on_hover_text(tr("Select them on the map")).clicked() {
                    select = true;
                }
                if b(ui, !prims.is_empty(), "scan-search").on_hover_text(tr("Zoom to them")).clicked() {
                    zoom = true;
                }
                if b(ui, any, "tag").on_hover_text(tr("Give them a role")).clicked() {
                    role = true;
                }
                let can_rev = any && changes(&rev);
                if b(ui, can_rev, "arrow-up-down").on_hover_text(tr("Reverse order")).on_disabled_hover_text(tr("Reversing leaves them as they are")).clicked() {
                    act = Some((ActionCall::new("relation.reverse_members", json!({ "relation": rid, "indices": idx })), sent_by_order(&rev)));
                }
                for (top, icon, text) in [(false, "arrow-down-to-line", tr("To the bottom")), (true, "arrow-up-to-line", tr("To the top"))] {
                    let order = order_of::to_end(n, &idx, top);
                    if b(ui, any && changes(&order), icon).on_hover_text(text).clicked() {
                        let call = ActionCall::new("relation.move_members", json!({ "relation": rid, "indices": idx, "to": if top { 0 } else { n - idx.len() } }));
                        act = Some((call, sent_by_order(&order)));
                    }
                }
                if b(ui, down.is_some(), "chevron-down").on_hover_text(tr("Move down")).clicked() {
                    act = shift(&down, 1);
                }
                if b(ui, up.is_some(), "chevron-up").on_hover_text(tr("Move up")).clicked() {
                    act = shift(&up, -1);
                }
            });
        });
        if let Some((call, sent)) = act {
            out.push(call);
            if let Some(p) = &mut self.picked {
                p.expect(sent);
            }
        }
        if zoom {
            self.fit = Some(prims.clone());
        }
        if select {
            out.push(crate::map::select(ds, &prims));
        }
        let field = egui::Id::unique(("members-role", rp));
        if role {
            self.role_for = if self.role_for.is_some() { None } else { Some(String::new()) };
            ui.memory_mut(|m| m.request_focus(field));
        }
        let Some(typed) = self.role_for.clone() else { return };
        let offer: Vec<String> = self.role_suggestions(ui.ctx(), editor, ds, r, &typed).into_iter().map(|s| s.text).collect();
        let Some(text) = &mut self.role_for else { return };
        let mut give: Option<String> = None;
        let mut close = false;
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                let f = ui.add(crate::ui::TextEdit::singleline(text).id(field).hint_text(tr("role")).desired_width((ui.available_width() - 110.0).max(60.0)));
                if f.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    give = Some(text.trim().to_string());
                }
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) && (f.has_focus() || f.lost_focus()) {
                    close = true;
                }
                if ui.button(tr("Set role")).clicked() {
                    give = Some(text.trim().to_string());
                }
                if crate::theme::icon_button(ui, "x").on_hover_text(tr("Cancel")).clicked() {
                    close = true;
                }
            });
            ui.horizontal_wrapped(|ui| {
                for o in offer.iter().take(16) {
                    if ui.small_button(o).clicked() {
                        give = Some(o.clone());
                    }
                }
                if ui.small_button(tr("(no role)")).clicked() {
                    give = Some(String::new());
                }
            });
        });
        if let Some(role) = give {
            out.push(ActionCall::new("relation.set_roles", json!({ "relation": rid, "indices": idx, "role": role })));
            if let Some(p) = &mut self.picked {
                p.expect(sent_by_order(&(0..n).collect::<Vec<_>>()));
            }
            close = true;
        }
        if close {
            self.role_for = None;
        }
    }
}

struct Head {
    preset: Option<PresetRef>,
    search_opened: bool,
    search_button: egui::Rect,
}

impl Default for Head {
    fn default() -> Self {
        Head { preset: None, search_opened: false, search_button: egui::Rect::NOTHING }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ListRow {
    Member(usize),
    Gap(usize),
}

fn gap_line(ds: &DataSet, a: mapache_core::NodeIdx, b: mapache_core::NodeIdx) -> mapache_editor::module::Mark {
    mapache_editor::module::Mark::Gap { from: degrees(ds, a), to: degrees(ds, b) }
}

fn degrees(ds: &DataSet, n: mapache_core::NodeIdx) -> [f64; 2] {
    let p = ds.coord(n);
    [p.lat(), p.lon()]
}

fn changes(order: &[usize]) -> bool {
    order.iter().enumerate().any(|(k, &i)| k != i)
}

fn member_menu(resp: &egui::Response, ds: &DataSet, r: mapache_core::RelIdx, i: usize, them: &[usize], copied: Option<&CopiedMembers>, out: &mut Vec<ActionCall>) -> Option<MenuDid> {
    let mut did = None;
    resp.context_menu(|ui| {
        let members = &ds.relation(r).members;
        let rid = ds.osm_id(Prim::Relation(r)).to_string();
        let prims: Vec<Prim> = them.iter().map(|&j| members[j].prim).filter(|&x| ds.is_live(x)).collect();
        let text = if them.len() > 1 { tr("Select them on the map") } else { tr("Select this member") };
        if ui.add_enabled(!prims.is_empty(), egui::Button::new(icons::with("square-mouse-pointer", text))).clicked() {
            out.push(crate::map::select(ds, &prims));
            ui.close();
        }
        let changed = mapache_tools::SortMembers::sorted(ds, r, i) != *members;
        let b = ui.add_enabled(changed, egui::Button::new(icons::with("arrow-down-wide-narrow", tr("Sort from here"))));
        let b = b.on_hover_text(tr("This member and those below it, going on from the ways above (those above stay as they are)")).on_disabled_hover_text(tr("From here down, sorting leaves them as they are (it chains the ways that meet at their ends)"));
        if b.clicked() {
            out.push(ActionCall::new("tool.sort_members", json!({ "from": i })));
            ui.close();
        }
        if them.len() > 1 {
            let order = mapache_tools::members::reversed(ds, members, them);
            if ui.add_enabled(changes(&order), egui::Button::new(icons::with("arrow-up-down", tr("Reverse their order")))).clicked() {
                out.push(ActionCall::new("relation.reverse_members", json!({ "relation": rid, "indices": them })));
                did = Some(MenuDid::Sent(crate::members_list::sent_by_order(&order)));
                ui.close();
            }
            if ui.button(icons::with("x", &trn("Remove {n} member", "Remove {n} members", them.len()))).clicked() {
                out.push(ActionCall::new("relation.remove_members", json!({ "relation": rid, "indices": them })));
                did = Some(MenuDid::Sent(crate::members_list::sent_by_removing(members.len(), them)));
                ui.close();
            }
        }
        ui.separator();
        let copy = format!("{}  ({})", trn("Copy {n} member", "Copy {n} members", them.len()), icons::shortcut("Cmd+C"));
        if ui.button(icons::with("copy", &copy)).clicked() {
            did = Some(MenuDid::Copy);
            ui.close();
        }
        if let Some(c) = copied {
            let n = c.ids.len();
            let (first, last) = (them.iter().min().copied().unwrap_or(i), them.iter().max().copied().unwrap_or(i));
            if ui.button(icons::with("clipboard-paste", &trn("Paste {n} member above", "Paste {n} members above", n))).clicked() {
                did = Some(MenuDid::Paste(first));
                ui.close();
            }
            let below = format!("{}  ({})", trn("Paste {n} member below", "Paste {n} members below", n), icons::shortcut("Cmd+V"));
            if ui.button(icons::with("clipboard-paste", &below)).clicked() {
                did = Some(MenuDid::Paste(last + 1));
                ui.close();
            }
        }
    });
    did
}

enum MenuDid {
    Sent(Vec<Option<usize>>),
    Copy,
    Paste(usize),
}

struct CopiedMembers {
    ids: Vec<String>,
    roles: Vec<String>,
    text: String,
}

fn copy_members(ctx: &egui::Context, ds: &DataSet, members: &[mapache_core::Member], rows: &[usize]) -> CopiedMembers {
    let them: Vec<&mapache_core::Member> = rows.iter().filter_map(|&i| members.get(i)).collect();
    let ids: Vec<String> = them.iter().map(|m| ds.osm_id(m.prim).to_string()).collect();
    let roles: Vec<String> = them.iter().map(|m| ds.str(m.role).to_string()).collect();
    let text = ids.iter().zip(&roles).map(|(id, role)| format!("{id}\t{role}")).collect::<Vec<_>>().join("\n");
    ctx.copy_text(text.clone());
    CopiedMembers { ids, roles, text }
}

fn tr_parts(s: &str) -> String {
    if !s.contains(" · ") {
        return tr_msg(s);
    }
    let pieces: Vec<(String, bool)> = s.split(" · ").map(|p| (tr_msg(p), tr_msg(p) != p || !p.chars().any(char::is_alphabetic) || p.ends_with(" m"))).collect();
    if pieces.iter().all(|(_, ok)| *ok) {
        return pieces.into_iter().map(|(t, _)| t).collect::<Vec<_>>().join(" · ");
    }
    let whole = tr_msg(s);
    if whole != s { whole } else { pieces.into_iter().map(|(t, _)| t).collect::<Vec<_>>().join(" · ") }
}

fn status_look(ui: &egui::Ui, status: mapache_editor::module::Status, icon: &'static str) -> (&'static str, egui::Color32) {
    use mapache_editor::module::Status;
    match status {
        Status::Ok => ("circle-check", crate::theme::good(ui)),
        Status::Warning => ("triangle-alert", crate::theme::warning(ui)),
        Status::Error => ("circle-x", crate::theme::error(ui)),
        Status::Info => (icon, ui.visuals().weak_text_color()),
    }
}

fn panel_row(ui: &mut egui::Ui, row: &mapache_editor::module::Row, ds: &mapache_core::DataSet, out: &mut Vec<ActionCall>, hover: &mut Vec<Prim>) {
    let (icon, color) = status_look(ui, row.status, row.icon);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = crate::theme::space::S;
        ui.label(RichText::new(crate::icons::icon(icon)).color(color).size(crate::theme::size::ROW_ICON));
        let text = tr_msg(&row.text);
        if row.prims.is_empty() {
            ui.add(egui::Label::new(text).truncate());
        } else {
            let r = ui.add(egui::Label::new(text).truncate().selectable(false).sense(egui::Sense::click())).on_hover_text(tr("Select them"));
            if r.hovered() {
                *hover = row.prims.clone();
                let y = r.rect.bottom() - 1.0;
                ui.painter().line_segment([egui::pos2(r.rect.left(), y), egui::pos2(r.rect.right(), y)], egui::Stroke::new(1.0, ui.visuals().text_color()));
            }
            if r.clicked() {
                out.push(crate::map::select(ds, &row.prims));
            }
        }
    });
    if !row.detail.is_empty() {
        ui.label(crate::theme::hint(tr_parts(&row.detail)));
    }
}

pub(crate) struct PanelCx<'a> {
    pub out: &'a mut Vec<ActionCall>,
    pub hover: &'a mut Vec<Prim>,
    pub preview: &'a mut Option<ActionCall>,
    pub scope: egui::Id,
    pub issues: &'a [mapache_validator::Issue],
}

impl PanelCx<'_> {
    pub fn offer(&mut self, r: &egui::Response, call: ActionCall) {
        if r.hovered() {
            *self.preview = Some(call.clone());
        }
        if r.clicked() {
            self.out.push(call);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn inspector(ui: &mut egui::Ui, section: &str, ins: &mapache_editor::module::Inspector, ds: &mapache_core::DataSet, out: &mut Vec<ActionCall>, hover: &mut Vec<Prim>, focus: &mut Option<Vec<Prim>>, mode_on: &mut Option<usize>, preview: &mut Option<ActionCall>, marks: &mut Vec<mapache_editor::module::Mark>, onto: bool, scope: egui::Id, issues: &[mapache_validator::Issue]) {
    let open = crate::theme::collapsible(ui, &format!("props.inspector.{}", ins.title), tr_msg(&ins.title), None, |ui| {
        crate::panel_order::grip(ui, section);
        if let Some(b) = &ins.corner
            && ui.add_enabled(b.enabled, egui::Button::new(crate::icons::with(b.icon, tr(&b.label)))).clicked()
        {
            out.push(ActionCall::new(&b.action, b.params.clone()));
        }
    });
    if !open {
        *mode_on = None;
        return;
    }
    ui.add_space(crate::theme::space::XS);
    crate::theme::block(ui, |ui| {
        inspector_body(ui, ins, ds, out, hover, focus, mode_on, preview, marks, onto, scope, issues);
    });
}

#[allow(clippy::too_many_arguments)]
fn inspector_body(ui: &mut egui::Ui, ins: &mapache_editor::module::Inspector, ds: &mapache_core::DataSet, out: &mut Vec<ActionCall>, hover: &mut Vec<Prim>, focus: &mut Option<Vec<Prim>>, mode_on: &mut Option<usize>, preview: &mut Option<ActionCall>, marks: &mut Vec<mapache_editor::module::Mark>, onto: bool, scope: egui::Id, issues: &[mapache_validator::Issue]) {
    if !ins.summary.is_empty() && ins.lanes.is_none() {
        ui.label(crate::theme::hint(tr_msg(&ins.summary)));
    }
    if !ins.rows.is_empty() {
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.y = crate::theme::space::XS;
            for (i, row) in ins.rows.iter().enumerate() {
                if row.indent {
                    ui.spacing_mut().indent = crate::theme::space::L;
                    ui.indent(("row_indent", i), |ui| panel_row(ui, row, ds, out, hover));
                } else {
                    panel_row(ui, row, ds, out, hover);
                }
            }
        });
    }
    let gap = |ui: &mut egui::Ui| {
        if ui.min_rect().height() > 0.0 {
            ui.add_space(crate::theme::space::S);
        }
    };
    if !ins.buttons.is_empty() || !ins.map_modes.is_empty() {
        gap(ui);
        enum Item {
            Mode(usize),
            Button(usize),
        }
        let mut rows: Vec<Vec<Item>> = vec![(0..ins.map_modes.len()).map(Item::Mode).collect()];
        for (k, b) in ins.buttons.iter().enumerate() {
            if b.new_row && !rows.last().unwrap().is_empty() {
                rows.push(Vec::new());
            }
            rows.last_mut().unwrap().push(Item::Button(k));
        }
        let pointed = std::env::var("MAPACHE_BUTTON_HOVER").ok();
        let mut item = |ui: &mut egui::Ui, it: &Item, width: Option<f32>| {
            let fit = |b: egui::Button<'static>| match width {
                Some(w) => b.min_size(egui::Vec2::new(w, 0.0)).frame_when_inactive(true),
                None => b,
            };
            match *it {
                Item::Mode(i) => {
                    let m = &ins.map_modes[i];
                    let on = *mode_on == Some(i);
                    let b = egui::Button::selectable(on, crate::icons::with(m.icon, tr(&m.label))).frame_when_inactive(true);
                    if ui.add(fit(b)).on_hover_text(tr_msg(&m.hint)).clicked() {
                        *mode_on = if on { None } else { Some(i) };
                    }
                }
                Item::Button(k) => {
                    let b = &ins.buttons[k];
                    let r = ui.add_enabled(b.enabled, fit(egui::Button::new(crate::icons::with(b.icon, &tr_msg(&b.label)))));
                    if r.hovered() || pointed.as_deref() == Some(b.action.as_str()) {
                        marks.extend(b.marks.iter().cloned());
                        if b.preview && b.enabled && b.action.starts_with("tool.") {
                            *preview = Some(ActionCall::new(&b.action, b.params.clone()));
                        }
                    }
                    let r = if b.hint.is_empty() { r } else { r.on_hover_text(tr_msg(&b.hint)) };
                    if r.clicked() {
                        out.push(ActionCall::new(&b.action, b.params.clone()));
                    }
                }
            }
        };
        if ins.buttons.iter().any(|b| b.new_row) {
            ui.spacing_mut().item_spacing.x = crate::theme::space::S;
            ui.spacing_mut().button_padding.x = crate::theme::space::S;
            for row in rows.iter().filter(|r| !r.is_empty()) {
                ui.columns(row.len(), |cols| {
                    for (c, it) in cols.iter_mut().zip(row) {
                        let w = c.available_width();
                        item(c, it, Some(w));
                    }
                });
            }
        } else {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = crate::theme::space::S;
                for it in rows.iter().flatten() {
                    item(ui, it, None);
                }
            });
        }
    }
    let cx = &mut PanelCx { out: &mut *out, hover: &mut *hover, preview: &mut *preview, scope, issues };
    if let Some(j) = &ins.junction {
        gap(ui);
        crate::junction_ui::show(ui, j, cx);
    }
    if let Some(p) = &ins.profile {
        gap(ui);
        crate::profile_ui::show(ui, p, ds, onto, cx);
    }
    if let Some(c) = &ins.crossings {
        gap(ui);
        crate::crossings_ui::show(ui, c, cx);
    }
    if let Some(b) = &ins.building {
        gap(ui);
        crate::building_ui::show(ui, b, cx);
    }
    if let Some(l) = &ins.lanes {
        gap(ui);
        crate::lanes_ui::show(ui, l, ds, &ins.summary, cx);
    }
    if let Some(c) = &ins.connectivity {
        gap(ui);
        crate::lanes_ui::show_connectivity(ui, c, cx);
    }
    if let Some(h) = &ins.hours {
        gap(ui);
        crate::hours_ui::show(ui, h, cx);
    }
    if let Some(b) = &ins.brand {
        gap(ui);
        crate::brands_ui::show(ui, b, cx);
    }
    if let Some(g) = &ins.generate {
        gap(ui);
        crate::profile_ui::show_generate(ui, g, cx);
    }
    for list in &ins.lists {
        if !crate::theme::collapsible(ui, list.id, tr_msg(&list.title), Some(list.count), |_| {}) {
            continue;
        }
        if list.items.is_empty() {
            ui.label(crate::theme::hint(tr("None yet")));
        }
        for item in &list.items {
            list_item(ui, item, ds, out, hover, focus, list.opens);
        }
    }
}

fn list_item(ui: &mut egui::Ui, item: &mapache_editor::module::Item, ds: &mapache_core::DataSet, out: &mut Vec<ActionCall>, hover: &mut Vec<Prim>, focus: &mut Option<Vec<Prim>>, opens: bool) {
    let (icon, color) = status_look(ui, item.status, item.icon);
    let h = crate::theme::ROW * 1.6;
    let (rect, resp) = crate::theme::row(ui, h, false);
    if resp.hovered() {
        *hover = item.prims.clone();
    }
    let mut row = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(egui::vec2(crate::theme::space::XS, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
    row.spacing_mut().item_spacing.x = crate::theme::space::M;
    let mut pressed = false;
    for b in item.buttons.iter().rev() {
        let r = row.add_enabled(b.enabled, egui::Button::new(crate::icons::icon(b.icon)).frame(false)).on_hover_text(tr(&b.label));
        if r.hovered() {
            *hover = item.prims.clone();
        }
        if r.clicked() {
            out.push(ActionCall::new(&b.action, b.params.clone()));
            pressed = true;
        }
    }
    let left = row.available_rect_before_wrap();
    let mut text = row.new_child(egui::UiBuilder::new().max_rect(left).layout(egui::Layout::left_to_right(egui::Align::Center)));
    text.spacing_mut().item_spacing.x = crate::theme::space::S;
    let badge_w = 22.0;
    text.allocate_ui_with_layout(egui::vec2(badge_w, h), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.label(crate::theme::hint(&item.badge).monospace());
    });
    text.label(RichText::new(crate::icons::icon(icon)).color(color).size(crate::theme::size::ROW_ICON));
    let tw = text.available_width().max(0.0);
    let layout = if item.detail.is_empty() { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::top_down(egui::Align::Min) };
    text.allocate_ui_with_layout(egui::vec2(tw, h), layout, |ui| {
        ui.set_max_width(tw);
        ui.spacing_mut().item_spacing.y = 0.0;
        if !item.detail.is_empty() {
            ui.add_space(crate::ui::space::XS);
        }
        ui.add(egui::Label::new(tr_msg(&item.text)).truncate().selectable(false));
        if !item.detail.is_empty() {
            ui.add(egui::Label::new(crate::theme::hint(tr_parts(&item.detail))).truncate().selectable(false));
        }
    });
    if pressed || item.prims.is_empty() {
        return;
    }
    if opens {
        if resp.on_hover_text(tr("Click: open it")).clicked() {
            out.push(crate::map::select(ds, &item.prims));
        }
        return;
    }
    let resp = resp.on_hover_text(tr("Click: show on the map · double-click: select"));
    if resp.double_clicked() {
        out.push(crate::map::select(ds, &item.prims));
    } else if resp.clicked() {
        *focus = Some(item.prims.clone());
    }
}

use mapache_core::measure::{format_area as fmt_area, format_length as fmt_length};

fn two_numbers(text: &str) -> Option<[f64; 2]> {
    let mut parts = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|s| !s.is_empty());
    let a: f64 = parts.next()?.parse().ok().filter(|v: &f64| v.is_finite())?;
    let b: f64 = parts.next()?.parse().ok().filter(|v: &f64| v.is_finite())?;
    parts.next().is_none().then_some([a, b])
}

fn coords_text(c: mapache_core::LatLon) -> String {
    format!("{:.7}, {:.7}", c.lat(), c.lon())
}

fn lat_lon([a, b]: [f64; 2]) -> Option<[f64; 2]> {
    let fits = |lat: f64, lon: f64| lat.abs() <= 90.0 && lon.abs() <= 180.0;
    if fits(a, b) {
        Some([a, b])
    } else {
        fits(b, a).then_some([b, a])
    }
}

fn measure_line(ds: &DataSet, sel: &[Prim]) -> Option<String> {
    if let [Prim::Node(n)] = sel {
        let c = ds.coord(*n);
        return Some(coords_text(c));
    }
    let m = mapache_core::measure::measure(ds, sel);
    let mut parts = Vec::new();
    if m.length > 0.0 {
        parts.push(trf("Length {len}", &[("len", &fmt_length(m.length))]));
    }
    if m.area > 0.0 {
        parts.push(trf("Area {area} · perimeter {len}", &[("area", &fmt_area(m.area)), ("len", &fmt_length(m.perimeter))]));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

#[derive(Clone)]
enum Gesture {
    Key(&'static str),
    Shortcut(String),
    Left,
    Right,
    Plus,
    Drag,
    Twice,
    Fingers,
    Typed(&'static str),
}

fn facing_field(f: &mapache_presets::Field, editor: &Editor) -> bool {
    mapache_core::facing::KEYS.contains(&f.key.as_str()) && !f.options.iter().any(|o| o.contains("clockwise")) && editor.selection().iter().any(|p| p.node().is_some())
}

fn compass(ui: &mut egui::Ui, id: &str, now: Option<f64>) -> Option<i64> {
    let side = crate::theme::ROW;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::click_and_drag());
    let r = r.on_hover_text(trf("Click or drag to set where it faces (by 45° with {shift})", &[("shift", &icons::shortcut("Shift"))]));
    let key = egui::Id::unique(("compass", id));
    let c = rect.center();
    let pointed = |ui: &egui::Ui| {
        let p = ui.input(|i| i.pointer.interact_pos())? - c;
        if p.length() < 1.0 {
            return None;
        }
        let d = (p.x as f64).atan2(-p.y as f64).to_degrees().rem_euclid(360.0);
        let snap = ui.input(|i| i.modifiers.shift);
        Some(if snap { (d / 45.0).round() * 45.0 } else { d.round() } as i64 % 360)
    };
    let dragging = (r.dragged() || r.is_pointer_button_down_on()).then(|| pointed(ui)).flatten();
    if let Some(d) = dragging {
        ui.data_mut(|m| m.insert_temp(key, d));
    }
    let set = if r.clicked() || r.drag_stopped() { pointed(ui).or_else(|| ui.data(|m| m.get_temp::<i64>(key))) } else { None };
    if set.is_some() || !(r.dragged() || r.is_pointer_button_down_on()) {
        ui.data_mut(|m| m.remove::<i64>(key));
    }
    let v = ui.visuals();
    let (rim, ink, weak) = (v.widgets.inactive.bg_stroke.color, v.strong_text_color(), v.weak_text_color());
    let radius = side / 2.0 - 2.0;
    let p = ui.painter();
    p.circle_stroke(c, radius, egui::Stroke::new(1.0, if r.hovered() { ink } else { rim }));
    p.line_segment([c + egui::vec2(0.0, -radius), c + egui::vec2(0.0, -radius + 3.0)], egui::Stroke::new(1.5, weak));
    if let Some(d) = dragging.map(|d| d as f64).or(now) {
        let a = (d as f32).to_radians();
        let tip = c + egui::vec2(a.sin(), -a.cos()) * (radius - 1.5);
        p.line_segment([c, tip], egui::Stroke::new(2.0, ink));
        p.circle_filled(tip, 2.0, ink);
    }
    set
}

fn keycap(ui: &mut egui::Ui, text: &str) {
    let font = egui::FontId::proportional(crate::theme::size::SMALL);
    let ink = ui.visuals().text_color();
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, ink);
    let size = galley.size() + egui::vec2(10.0, 4.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size.x.max(20.0), size.y), egui::Sense::hover());
    let p = ui.painter();
    let edge = ui.visuals().weak_text_color().gamma_multiply(0.7);
    p.rect_filled(rect.translate(egui::vec2(0.0, 1.5)), 4.0, edge);
    p.rect(rect, 4.0, ui.visuals().widgets.inactive.bg_fill, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    p.galley(rect.center() - galley.size() / 2.0, galley, ink);
}

fn mouse(ui: &mut egui::Ui, left: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(14.0, 20.0), egui::Sense::hover());
    let body = egui::Rect::from_center_size(rect.center(), egui::vec2(12.0, 18.0));
    let p = ui.painter();
    let ink = ui.visuals().text_color().gamma_multiply(0.8);
    let stroke = egui::Stroke::new(1.3, ink);
    let r = egui::CornerRadius::same(6);
    let split = body.top() + body.height() * 0.42;
    let half = if left {
        egui::Rect::from_min_max(body.left_top(), egui::pos2(body.center().x, split))
    } else {
        egui::Rect::from_min_max(egui::pos2(body.center().x, body.top()), egui::pos2(body.right(), split))
    };
    let corner = if left { egui::CornerRadius { nw: 6, ..Default::default() } } else { egui::CornerRadius { ne: 6, ..Default::default() } };
    p.rect_filled(half, corner, ink);
    p.rect_stroke(body, r, stroke, egui::StrokeKind::Inside);
    p.line_segment([egui::pos2(body.left(), split), egui::pos2(body.right(), split)], stroke);
    p.line_segment([egui::pos2(body.center().x, body.top()), egui::pos2(body.center().x, split)], stroke);
    resp
}

fn fingers(ui: &mut egui::Ui) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(22.0, 16.0), egui::Sense::hover());
    let pad = egui::Rect::from_center_size(rect.center(), egui::vec2(20.0, 14.0));
    let p = ui.painter();
    let ink = ui.visuals().text_color().gamma_multiply(0.8);
    p.rect_stroke(pad, egui::CornerRadius::same(3), egui::Stroke::new(1.3, ink), egui::StrokeKind::Inside);
    for dx in [-3.5, 3.5] {
        p.circle_filled(pad.center() + egui::vec2(dx, 0.0), 2.2, ink);
    }
    resp
}

fn gesture_hints(ui: &mut egui::Ui, drag_pans: bool, pad_pans: bool) {
    use Gesture::*;
    let mac = cfg!(target_os = "macos");
    let (shift, cmd) = if mac { ("⇧ Shift", "⌘") } else { ("Shift", "Ctrl") };
    let (search, place, add, shift_drag) = (
        [Key(cmd), Plus, Key("K")],
        [Key(cmd), Plus, Key("K"), Plus, Typed("place")],
        [Key(shift), Plus, Left],
        [Key(shift), Plus, Left, Plus, Drag],
    );
    let mut rows: Vec<(&[Gesture], &str)> = vec![(&search, "Command Palette"), (&place, "Search a location"), (&[Left], "Select"), (&add, "Add to the selection")];
    if drag_pans {
        rows.push((&[Left, Plus, Drag], "Move the map"));
        rows.push((&shift_drag, "Select an area (on empty space)"));
    } else {
        rows.push((&[Left, Plus, Drag], "Select an area (on empty space)"));
    }
    rows.extend([
        (&[Right][..], "Radial menu (tools)"),
        (&[Right, Plus, Drag], "Move the map"),
    ]);
    if !drag_pans {
        rows.push((&[Key("Space"), Plus, Left, Plus, Drag], "Move the map"));
    }
    let (pad, pad_zoom) = ([Fingers, Plus, Drag], [Key(cmd), Plus, Fingers, Plus, Drag]);
    if pad_pans {
        rows.push((&pad, "Move the map"));
        rows.push((&pad_zoom, "Zoom"));
    } else {
        rows.push((&pad, "Zoom"));
    }
    gesture_rows(ui, "gesture_hints", &rows);
}

fn adding_hints(ui: &mut egui::Ui) {
    use Gesture::*;
    let cmd = if cfg!(target_os = "macos") { "⌘" } else { "Ctrl" };
    let key = |id: &str| crate::keymap::display(id).map(|k| vec![Shortcut(crate::icons::shortcut(&k))]);
    let mut rows: Vec<(Vec<Gesture>, &str)> = vec![(vec![Left, Twice], "Draw (on empty space)")];
    rows.extend(key("app.building_mode").map(|k| (k, "Draw buildings")));
    rows.extend(key("app.new_note").map(|k| (k, "New note")));
    rows.push((vec![Key(cmd), Plus, Key("C")], "Copy"));
    rows.push((vec![Key(cmd), Plus, Key("V")], "Paste at the pointer"));
    let rows: Vec<(&[Gesture], &str)> = rows.iter().map(|(g, w)| (&g[..], *w)).collect();
    gesture_rows(ui, "adding_hints", &rows);
}

fn gesture_rows(ui: &mut egui::Ui, id: &str, rows: &[(&[Gesture], &str)]) {
    use Gesture::*;
    let weak = ui.visuals().weak_text_color();
    let col = egui::Id::unique("gesture_rows_column");
    let wide: f32 = ui.data(|d| d.get_temp(col)).unwrap_or(0.0);
    let mut widest = wide;
    crate::ui::form_grid(ui, id, |ui| {
        for (parts, what) in rows {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                for g in parts.iter() {
                    match g {
                        Key(k) => keycap(ui, tr(k)),
                        Shortcut(k) => keycap(ui, k),
                        Left => {
                            mouse(ui, true).on_hover_text(tr("Left click"));
                        }
                        Right => {
                            mouse(ui, false).on_hover_text(tr("Right click"));
                        }
                        Plus => {
                            ui.label(RichText::new("+").color(weak));
                        }
                        Drag => {
                            ui.label(RichText::new(icons::icon("move")).size(crate::theme::size::ROW_ICON).color(weak)).on_hover_text(tr("Drag"));
                        }
                        Fingers => {
                            fingers(ui).on_hover_text(tr("Two fingers on a trackpad"));
                        }
                        Twice => {
                            ui.label(RichText::new("×2").color(weak).size(crate::theme::size::SMALL)).on_hover_text(tr("Double-click"));
                        }
                        Typed(word) => {
                            ui.label(RichText::new(tr(word)).italics().color(weak)).on_hover_text(tr("Type it"));
                        }
                    }
                }
                let w = ui.min_rect().width();
                widest = widest.max(w);
                ui.add_space((wide - w).max(0.0));
            });
            ui.add(egui::Label::new(RichText::new(tr(what)).weak()).wrap());
            ui.end_row();
        }
    });
    if widest > wide {
        ui.data_mut(|d| d.insert_temp(col, widest));
        ui.ctx().request_repaint();
    }
}

fn preset_fields<'a>(presets: &'a mapache_presets::PresetIndex, r: PresetRef, tags: &BTreeMap<String, Option<String>>, geometries: &[mapache_presets::Geometry], here: Option<&mapache_presets::Here>) -> (Vec<&'a mapache_presets::Field>, Vec<&'a mapache_presets::Field>) {
    let tag = |k: &str| tags.get(k).map(|v| v.as_deref().unwrap_or("*"));
    let mut main = presets.fields(r, geometries, here);
    main.retain(|f| f.applies(tag));
    let mut more = presets.more_fields(r, geometries, here);
    more.retain(|f| f.applies(tag));
    let (used, unused): (Vec<_>, Vec<_>) = more.into_iter().partition(|f| f.in_use(tags.keys().map(String::as_str)));
    main.extend(used);
    (main, unused)
}

fn add_menu(ui: &mut egui::Ui, bufs: &mut FxHashMap<String, String>, key: &str, items: &[(String, String)], own: Option<&dyn Fn(&str) -> bool>, after_chips: bool) -> Option<Result<usize, String>> {
    let id = format!("add:{key}");
    let ink = crate::ui::color::ink_tertiary(ui);
    let button = if after_chips {
        egui::Button::new(RichText::new(icons::icon("plus")).color(ink)).min_size(egui::vec2(crate::theme::CHIP, crate::theme::CHIP))
    } else {
        egui::Button::new(RichText::new(icons::with("plus", tr("Add"))).color(ink))
    };
    let r = crate::ui::menu_with(ui, button.frame_when_inactive(false), true, |ui| {
        let query = bufs.entry(id.clone()).or_default();
        let hint = if own.is_some() { tr("Search, or type another") } else { tr("Search") };
        let r = crate::ui::search_field(ui, query, hint, crate::ui::width::INPUT_MD);
        if ui.memory(|m| m.focused().is_none()) {
            r.request_focus();
        }
        let typed = query.trim().to_string();
        let shown = add_order(items.iter().map(|(name, _)| name.as_str()), &typed);
        let exact = shown.iter().copied().find(|&i| mapache_core::text::fold(&items[i].0) == mapache_core::text::fold(&typed));
        let own_ok = !typed.is_empty() && exact.is_none() && own.is_some_and(|ok| ok(&typed));
        let mut picked = None;
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            picked = add_choice(exact, &shown, own_ok.then_some(&typed));
            if picked.is_none() {
                r.request_focus();
            }
        }
        crate::ui::Scroll::vertical().max_height(300.0).auto_shrink([true, true]).show(ui, |ui| {
            for &i in &shown {
                let (name, tip) = &items[i];
                let b = ui.button(name);
                if (if tip.is_empty() { b } else { b.on_hover_text(tip) }).clicked() {
                    picked = Some(Ok(i));
                }
            }
            if own_ok && ui.button(trf("Add “{value}”", &[("value", &typed)])).clicked() {
                picked = Some(Err(typed.clone()));
            }
        });
        if picked.is_some() {
            ui.close();
        }
        picked
    });
    let open = r.inner.is_some();
    let picked = r.inner.flatten();
    if !open || picked.is_some() {
        bufs.remove(&id);
    }
    picked
}

fn add_choice(exact: Option<usize>, shown: &[usize], own: Option<&String>) -> Option<Result<usize, String>> {
    exact.or(shown.first().copied()).map(Ok).or_else(|| own.map(|t| Err(t.clone())))
}

fn add_order<'a>(names: impl Iterator<Item = &'a str>, typed: &str) -> Vec<usize> {
    let q = mapache_core::text::fold(typed.trim());
    let mut shown: Vec<(bool, String, usize)> = names
        .enumerate()
        .filter_map(|(i, name)| {
            let folded = mapache_core::text::fold(name);
            folded.contains(&q).then(|| (!folded.starts_with(&q), folded, i))
        })
        .collect();
    shown.sort();
    shown.into_iter().map(|(.., i)| i).collect()
}

#[derive(Debug, PartialEq)]
struct ValueLinks<'a> {
    items: Vec<ValueItem<'a>>,
    pasted: Vec<(&'a str, String)>,
    several: bool,
}

#[derive(Debug, PartialEq)]
enum ValueItem<'a> {
    Link(&'a str, String),
    Invalid(usize, &'a str),
}

impl ValueLinks<'_> {
    fn single(&self) -> Option<&str> {
        match (self.several, self.pasted.is_empty(), self.items.as_slice()) {
            (false, true, [ValueItem::Link(_, url)]) => Some(url),
            _ => None,
        }
    }

    fn kept(&self, value: &str) -> String {
        self.pasted.iter().fold(value.to_string(), |acc, (v, id)| acc.replacen(v, id, 1))
    }
}

fn value_links<'a>(f: &mapache_presets::Field, value: &'a str, flagged: bool, panoramax: &str) -> Option<ValueLinks<'a>> {
    let values = f.values(value);
    let pasted: Vec<(&str, String)> = values.iter().filter_map(|v| Some((*v, f.id_in_url(v)?))).collect();
    let link = |v: &str| f.link(v).filter(|_| !flagged).map(|u| crate::photos::on_panoramax_server(u, panoramax));
    let valid = |v: &str| flagged || f.valid(v);
    let items: Vec<ValueItem> = values
        .iter()
        .enumerate()
        .filter(|(_, v)| !pasted.iter().any(|(p, _)| p == *v))
        .filter_map(|(i, v)| if !valid(v) { Some(ValueItem::Invalid(i + 1, v)) } else { link(v).map(|u| ValueItem::Link(v, u)) })
        .collect();
    (!pasted.is_empty() || !items.is_empty()).then_some(ValueLinks { items, pasted, several: values.len() > 1 })
}

fn value_line(ui: &mut egui::Ui, links: &ValueLinks, value: &str, in_field: bool) -> Option<String> {
    if in_field && links.single().is_some() {
        return None;
    }
    let mut kept = None;
    crate::theme::unflagged(ui, |ui| ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(crate::theme::space::S, crate::theme::space::XS);
        if !links.pasted.is_empty() {
            let label = match links.pasted.as_slice() {
                [(_, id)] => trf("Keep only the id: {id}", &[("id", id)]),
                _ => tr("Keep only the ids").to_string(),
            };
            if ui.button(label).on_hover_text(tr("The address names it; the tag takes the id alone")).clicked() {
                kept = Some(links.kept(value));
            }
        }
        for item in &links.items {
            match item {
                ValueItem::Invalid(n, v) => {
                    let what = if links.several { trf("{n}: doesn't look like a valid one", &[("n", &n.to_string())]) } else { tr("Doesn't look like a valid one").to_string() };
                    crate::ui::notice_small(ui, crate::ui::Status::Warning, &what).on_hover_text(*v);
                }
                ValueItem::Link(v, url) if links.several => {
                    crate::ui::link_chip(ui, v, url);
                }
                ValueItem::Link(v, url) => {
                    crate::ui::web_link_small(ui, tr("Open"), url).on_hover_text(*v);
                }
            }
        }
    }));
    kept
}

fn link_suffix(ui: &egui::Ui) -> RichText {
    RichText::new(icons::icon("external-link")).size(crate::theme::size::ROW_ICON).color(ui.visuals().hyperlink_color)
}

fn link_in_field(ui: &mut egui::Ui, field: &egui::Response, url: &str) {
    let at = egui::Rect::from_min_max(egui::pos2(field.rect.right() - crate::theme::ROW, field.rect.top()), field.rect.right_bottom());
    crate::ui::link_icon(ui, at, field.id.with("link"), url);
}

fn worst_issue(issues: &[mapache_validator::Issue], keys: &[&str]) -> Option<mapache_validator::Severity> {
    issues.iter().filter(|i| i.key.as_deref().is_some_and(|k| keys.contains(&k))).map(|i| i.severity).min()
}

fn issue_color(ui: &egui::Ui, issues: &[mapache_validator::Issue], keys: &[&str]) -> Option<egui::Color32> {
    Some(crate::theme::severity(ui, worst_issue(issues, keys)?).1)
}

fn warned(issues: &[mapache_validator::Issue], keys: &[&str]) -> bool {
    worst_issue(issues, keys).is_some_and(|s| s != mapache_validator::Severity::Info)
}

pub(crate) fn key_issues(ui: &mut egui::Ui, issues: &[mapache_validator::Issue], keys: &[&str], out: &mut Vec<ActionCall>) {
    for issue in issues.iter().filter(|i| i.key.as_deref().is_some_and(|k| keys.contains(&k))) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = crate::theme::space::S;
            let (icon, color) = crate::theme::severity(ui, issue.severity);
            let message = crate::i18n::tr_msg(&issue.message);
            let r = ui.label(RichText::new(icons::with(icon, &message)).color(color).size(crate::theme::size::SMALL));
            if !issue.detail.is_empty() {
                r.on_hover_text(crate::i18n::tr_msg(&issue.detail));
            }
            if let Some(fix) = issue.fix.as_ref().filter(|f| f.action != mapache_validator::CHOOSE_TYPE)
                && ui.button(crate::i18n::tr_msg(&fix.label)).clicked()
            {
                out.push(ActionCall::new(fix.action.clone(), fix.params.clone()));
            }
        });
    }
}

fn address_part_name<'a>(part: &'a str, countries: &[String]) -> &'a str {
    let local = ["JP", "VN"].into_iter().find(|c| countries.iter().any(|x| x == c));
    match (part, local) {
        ("province", Some("JP")) => tr("Prefecture"),
        ("county", Some("JP")) => tr("District"),
        ("suburb", Some("JP")) | ("subdistrict", Some("VN")) => tr("Ward"),
        ("quarter", Some("JP")) => "Ōaza",
        ("neighbourhood", Some("JP")) => "Chōme",
        ("housenumber", Some("JP")) => tr("Building number"),
        ("street", _) => tr("Street"),
        ("housenumber", _) => tr("Number"),
        ("housename", _) => tr("House name"),
        ("conscriptionnumber", _) => tr("Conscription number"),
        ("streetnumber", _) => tr("Number on the street"),
        ("provisionalnumber", _) => tr("Provisional number"),
        ("block_number", _) => tr("Block number"),
        ("unit", _) => tr("Unit"),
        ("floor", _) => tr("Floor"),
        ("door", _) => tr("Door"),
        ("flats", _) => tr("Flats"),
        ("place", _) => tr("Place"),
        ("hamlet", _) => tr("Hamlet"),
        ("neighbourhood", _) => tr("Neighborhood"),
        ("quarter", _) => tr("Quarter"),
        ("suburb", _) => tr("Suburb"),
        ("town", _) => tr("Town"),
        ("city", _) => tr("City"),
        ("postcode", _) => tr("Postcode"),
        ("subdistrict", _) => tr("Subdistrict"),
        ("district", _) => tr("District"),
        ("county", _) => tr("County"),
        ("province", _) => tr("Province"),
        ("state", _) => tr("State"),
        ("country", _) => tr("Country"),
        _ => part,
    }
}

fn tag_field(fields: &mut FxHashMap<String, String>, ui: &mut egui::Ui, key: &str, shown: &str, hint: impl Into<egui::WidgetText>, rows: usize) -> Option<String> {
    tag_box(fields, ui, key, shown, hint, rows).1
}

fn tag_box(fields: &mut FxHashMap<String, String>, ui: &mut egui::Ui, key: &str, shown: &str, hint: impl Into<egui::WidgetText>, rows: usize) -> (egui::Response, Option<String>) {
    tag_box_with(fields, ui, key, shown, hint, rows, None)
}

fn tag_box_with(fields: &mut FxHashMap<String, String>, ui: &mut egui::Ui, key: &str, shown: &str, hint: impl Into<egui::WidgetText>, rows: usize, suffix: Option<RichText>) -> (egui::Response, Option<String>) {
    let buf = fields.entry(key.to_string()).or_insert_with(|| shown.to_string());
    let edit = if rows > 1 { crate::ui::TextEdit::multiline(buf).desired_rows(rows) } else { crate::ui::TextEdit::singleline(buf) };
    let edit = match suffix {
        Some(s) => edit.suffix(s),
        None => edit,
    };
    let r = ui.add(edit.hint_text(hint).desired_width(f32::INFINITY));
    let left = left_changed(ui, &r, buf, shown).then(|| buf.clone());
    (r, left)
}

fn left_changed(ui: &egui::Ui, r: &egui::Response, buf: &mut String, shown: &str) -> bool {
    if !r.lost_focus() {
        return false;
    }
    if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        *buf = shown.to_string();
        return false;
    }
    buf.trim() != shown
}

enum Edited {
    Added,
    Changed(String),
}

fn title(ds: &DataSet, p: Prim) -> Option<String> {
    let tag = |k: &str| ds.tag(p, k).map(str::trim).filter(|v| !v.is_empty());
    let title = ds.title(p);
    match tag("stage").filter(|s| matches!(p, Prim::Relation(_)) && !tag("name").is_some_and(|n| mapache_core::text::says(n, s))) {
        Some(stage) => Some(match title {
            Some(t) => trf("{name}, stage {stage}", &[("name", &t), ("stage", &stage)]),
            None => trf("Stage {stage}", &[("stage", &stage)]),
        }),
        None => title,
    }
}

fn member_card(ui: &mut egui::Ui, ds: &DataSet, p: Prim, label: &str) {
    const MOST: usize = 12;
    ui.set_max_width(crate::ui::width::INPUT_MD);
    ui.label(RichText::new(label).strong());
    ui.label(crate::theme::hint(ds.osm_id(p).to_string()));
    let tags = ds.tags(p);
    for (k, v) in tags.iter().take(MOST) {
        ui.add(egui::Label::new(RichText::new(format!("{}={}", ds.str(*k), ds.str(*v))).monospace()).truncate());
    }
    if tags.len() > MOST {
        ui.label(crate::theme::hint(crate::i18n::trn("and {n} more", "and {n} more", tags.len() - MOST)));
    }
}

fn member_label(editor: &Editor, ds: &DataSet, p: Prim) -> String {
    if !ds.is_live(p) {
        return ds.osm_id(p).to_string();
    }
    let kind = kind_of(editor, ds, p).unwrap_or_else(|| ds.osm_id(p).to_string());
    match title(ds, p) {
        Some(title) => format!("{title} · {kind}"),
        None => kind,
    }
}

fn edited_tags(editor: &Editor, ds: &DataSet) -> FxHashMap<String, Edited> {
    let mut out: FxHashMap<String, Edited> = FxHashMap::default();
    let (Some(l), sel) = (editor.layer(), editor.selection()) else { return out };
    if sel.len() > 20 {
        return out;
    }
    for &p in sel {
        let now: Vec<(&str, &str)> = ds.tags(p).iter().map(|(k, v)| (ds.str(*k), ds.str(*v))).collect();
        if ds.meta(p).is_new() {
            for (k, _) in &now {
                out.insert(k.to_string(), Edited::Added);
            }
            continue;
        }
        let Some(before) = l.history.original_tags(p) else { continue };
        for (k, v) in &now {
            match before.iter().find(|(bk, _)| ds.str(*bk) == *k) {
                None => {
                    out.insert(k.to_string(), Edited::Added);
                }
                Some((_, bv)) if ds.str(*bv) != *v => {
                    out.entry(k.to_string()).or_insert_with(|| Edited::Changed(ds.str(*bv).to_string()));
                }
                _ => {}
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_renames_a_mixed_key_in_place() {
        let tags: BTreeMap<String, Option<String>> = [("leisure", Some("fitness_station")), ("name", None), ("note", None)].into_iter().map(|(k, v)| (k.to_string(), v.map(str::to_string))).collect();
        let lines = |t: &[(&str, &str)]| t.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>();
        let (changes, renames) = text_edit(&tags, &lines(&[("leisure", "fitness_station"), ("ref", MIXED), ("note", MIXED)])).unwrap();
        assert!(changes.is_empty());
        assert_eq!(renames, [("name".to_string(), "ref".to_string())]);
        let (changes, renames) = text_edit(&tags, &lines(&[("leisure", "park"), ("ref", MIXED), ("description", MIXED)])).unwrap();
        assert_eq!(changes, Map::from_iter([("leisure".to_string(), json!("park"))]));
        assert_eq!(renames, [("name".to_string(), "ref".to_string()), ("note".to_string(), "description".to_string())]);
        let (changes, renames) = text_edit(&tags, &lines(&[("leisure", "fitness_station"), ("note", MIXED)])).unwrap();
        assert_eq!(changes, Map::from_iter([("name".to_string(), Value::Null)]));
        assert!(renames.is_empty());
        assert!(text_edit(&tags, &lines(&[("ref", MIXED), ("ref2", MIXED), ("note", MIXED)])).is_err());
        assert!(text_edit(&tags, &lines(&[("note", MIXED), ("note", "x")])).is_err());
    }

    fn field(v: serde_json::Value) -> mapache_presets::Field {
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn one_value_has_its_link_in_the_field() {
        let web = field(json!({ "key": "website", "label": "Website", "type": "url" }));
        let l = value_links(&web, "example.com", false, "").unwrap();
        assert_eq!(l.single(), Some("https://example.com"));
        assert_eq!(l.items, vec![ValueItem::Link("example.com", "https://example.com".into())]);
        let tel = field(json!({ "key": "phone", "label": "Phone", "type": "tel" }));
        assert_eq!(value_links(&tel, "+34 91 123 45 67;ext=100", false, "").unwrap().single(), Some("tel:+34911234567;ext=100"));
    }

    #[test]
    fn several_values_each_have_a_link_and_none_is_the_fields() {
        let web = field(json!({ "key": "website", "label": "Website", "type": "url" }));
        let l = value_links(&web, "a.com; https://b.org/menu", false, "").unwrap();
        assert!(l.several);
        assert_eq!(l.single(), None);
        assert_eq!(l.items, vec![ValueItem::Link("a.com", "https://a.com".into()), ValueItem::Link("https://b.org/menu", "https://b.org/menu".into())]);
    }

    #[test]
    fn pasted_addresses_keep_their_ids_and_the_rest_its_links() {
        let insta = field(json!({ "key": "contact:instagram", "label": "Instagram", "type": "identifier", "url_format": "https://instagram.com/{value}", "separator": ";" }));
        let one = "https://www.instagram.com/foo/";
        let l = value_links(&insta, one, false, "").unwrap();
        assert_eq!(l.pasted, vec![(one, "foo".to_string())]);
        assert!(l.items.is_empty() && l.single().is_none());
        assert_eq!(l.kept(one), "foo");
        let mixed = "bar;https://instagram.com/foo";
        let l = value_links(&insta, mixed, false, "").unwrap();
        assert_eq!(l.items, vec![ValueItem::Link("bar", "https://instagram.com/bar".into())]);
        assert_eq!(l.single(), None, "a pasted address beside it: the line shows both");
        assert_eq!(l.kept(mixed), "bar;foo");
    }

    #[test]
    fn values_that_dont_look_valid_are_said_by_their_place() {
        let id = field(json!({ "key": "ref:x", "label": "X", "type": "identifier", "url_format": "https://x.org/{value}", "pattern": "^[0-9]+$", "separator": ";" }));
        let l = value_links(&id, "12;ab", false, "").unwrap();
        assert_eq!(l.items, vec![ValueItem::Link("12", "https://x.org/12".into()), ValueItem::Invalid(2, "ab")]);
        assert_eq!(value_links(&id, "12;ab", true, ""), None);
    }

    #[test]
    fn a_value_without_links_shows_nothing() {
        let name = field(json!({ "key": "name", "label": "Name", "type": "text" }));
        assert_eq!(value_links(&name, "Restaurante HAN", false, ""), None);
    }
    use mapache_core::NodeIdx;

    #[test]
    fn no_comes_before_yes() {
        let o = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let shown = |v: &[&str]| no_before_yes(&o(v)).into_iter().cloned().collect::<Vec<_>>();
        assert_eq!(shown(&["yes", "no", "only"]), o(&["no", "yes", "only"]));
        assert_eq!(shown(&["yes", "limited", "no"]), o(&["no", "limited", "yes"]), "the others stay in place");
        assert_eq!(shown(&["no", "yes"]), o(&["no", "yes"]));
        assert_eq!(shown(&["a", "b"]), o(&["a", "b"]));
        assert!(yes_or_no(&o(&["yes", "no"])) && !yes_or_no(&o(&["yes", "no", "only"])));
    }

    #[test]
    fn add_menu_order() {
        let names = ["Pizza", "burger", "Coffee Shop", "Kebab", "Bagel", "Ébano", "Barbecue"];
        let order = |typed| add_order(names.iter().copied(), typed).into_iter().map(|i| names[i]).collect::<Vec<_>>();
        assert_eq!(order(""), ["Bagel", "Barbecue", "burger", "Coffee Shop", "Ébano", "Kebab", "Pizza"]);
        assert_eq!(order("b"), ["Bagel", "Barbecue", "burger", "Ébano", "Kebab"]);
        assert_eq!(order(" BUR "), ["burger"]);
        assert_eq!(order("eba"), ["Ébano", "Kebab"]);
        assert!(order("sushi").is_empty());
        let own = "gas".to_string();
        assert_eq!(add_choice(Some(3), &[1, 3], Some(&own)), Some(Ok(3)));
        assert_eq!(add_choice(None, &[1, 3], Some(&own)), Some(Ok(1)));
        assert_eq!(add_choice(None, &[], Some(&own)), Some(Err(own.clone())));
        assert_eq!(add_choice(None, &[], None), None);
    }

    #[test]
    fn coordinates_pasted() {
        assert_eq!(two_numbers("19.4417500, -99.1570200"), Some([19.44175, -99.15702]));
        assert_eq!(two_numbers(&coords_text(mapache_core::LatLon::from_degrees(35.6275154, -139.7386302))), Some([35.6275154, -139.7386302]), "what Copy copies");
        assert_eq!(two_numbers(" 40.4 -3.7 "), Some([40.4, -3.7]));
        assert_eq!(two_numbers("40.4,-3.7"), Some([40.4, -3.7]));
        assert_eq!(two_numbers("-96.7261419, 17.0588889"), Some([-96.7261419, 17.0588889]));
        for bad in ["40.4", "1, 2, 3", "north, south", "", "NaN, 3", "40.4, inf"] {
            assert_eq!(two_numbers(bad), None, "{bad}");
        }
        assert_eq!(lat_lon([40.4, -3.7]), Some([40.4, -3.7]));
        assert_eq!(lat_lon([-96.7261419, 17.0588889]), Some([17.0588889, -96.7261419]));
        assert_eq!(lat_lon([95.0, 200.0]), None);
        assert_eq!(lat_lon([120.0, 100.0]), None);
    }

    struct AddressForm {
        ctx: egui::Context,
        props: Props,
        field: mapache_presets::Field,
        tags: BTreeMap<String, Option<String>>,
        ds: std::rc::Rc<DataSet>,
        sel: Vec<Prim>,
        out: Vec<ActionCall>,
    }

    impl AddressForm {
        fn new(ds: std::rc::Rc<DataSet>, sel: &[Prim], tags: &[(&str, Option<&str>)]) -> AddressForm {
            crate::i18n::set("en");
            let field = mapache_packs::manage::bundled_presets("en").iter().find_map(|p| p.fields.get("address").cloned()).unwrap();
            let tags = tags.iter().map(|(k, v)| (k.to_string(), v.map(str::to_string))).collect();
            AddressForm { ctx: Default::default(), props: Props::default(), field, tags, ds, sel: sel.to_vec(), out: Vec::new() }
        }

        fn frame(&mut self, events: Vec<egui::Event>) -> bool {
            let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 400.0))), ..Default::default() };
            let AddressForm { ctx, props, field, tags, ds, sel, out } = self;
            ctx.run_ui(input, |ui| {
                ui.set_width(220.0);
                props.address_input(ui, ds, sel, field, tags, &["ES".to_string()], out);
            })
            .textures_delta
            .clear();
            egui::Popup::is_any_open(ctx)
        }

        fn click(&mut self, at: egui::Pos2) -> bool {
            let press = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
            for e in [egui::Event::PointerMoved(at), press(true), press(false)] {
                self.frame(vec![e]);
            }
            self.frame(vec![])
        }

        fn key(&mut self, key: egui::Key) {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
        }

        fn focus(&mut self, key: &str) {
            let sid = format!("a:{key}");
            let found = (0..12).flat_map(|y| (0..6).map(move |x| egui::pos2(30.0 + 35.0 * x as f32, 20.0 + 12.0 * y as f32))).any(|at| {
                self.click(at);
                self.props.suggest.as_ref().is_some_and(|(s, ..)| *s == sid)
            });
            assert!(found, "{key}");
        }

        fn asked(&mut self) -> Vec<Value> {
            std::mem::take(&mut self.out).into_iter().map(|a| a.params["tags"].clone()).collect()
        }
    }

    #[test]
    fn an_address_s_street_or_place_is_the_one_picked() {
        let pick = |tags: &[(&str, Option<&str>)], picked: bool, down: f32| {
            let mut f = AddressForm::new(Default::default(), &[], tags);
            if picked {
                f.props.as_place.insert("addr".into());
            }
            let arrow = (0..44).map(|i| egui::pos2(10.0 + 5.0 * i as f32, 20.0)).find(|at| f.click(*at)).expect("the arrow's menu");
            f.click(arrow + egui::vec2(8.0, down));
            (f.asked(), f.props.as_place.contains("addr"))
        };
        assert_eq!(pick(&[], false, 50.0), (vec![], true));
        let street = [("addr:street", Some("Lavapiés"))];
        assert_eq!(pick(&street, false, 50.0).0, [json!({ "addr:street": null, "addr:place": "Lavapiés" })]);
        assert_eq!(pick(&[("addr:place", Some("Lavapiés"))], true, 25.0), (vec![json!({ "addr:place": null, "addr:street": "Lavapiés" })], false));
        assert_eq!(pick(&street, false, 25.0), (vec![], false));
    }

    #[test]
    fn an_address_s_parts_are_offered_from_around() {
        let mut b = mapache_core::testkit::Builder::new();
        let (p, q) = (b.point(0.0005, -0.01), b.point(0.0005, 0.01));
        b.way(&[p, q], &[("highway", "residential"), ("name", "Calle Mayor")]);
        b.node(0.001, 0.0, &[("place", "hamlet"), ("name", "El Caserío")]);
        b.node(0.003, 0.0, &[("addr:postcode", "28001"), ("addr:city", "Madrid")]);
        b.node(0.004, 0.0, &[("addr:postcode", "28002"), ("addr:street", "Calle Mayor")]);
        let house = Prim::Node(b.node(0.0, 0.0, &[("building", "yes")]));
        let ds = std::rc::Rc::new(b.done());
        let form = |tags: &[(&str, Option<&str>)]| {
            let mut f = AddressForm::new(ds.clone(), &[house], tags);
            f.click(egui::pos2(30.0, 20.0));
            f
        };
        let (down, enter) = (egui::Key::ArrowDown, egui::Key::Enter);
        let mut f = form(&[]);
        assert!(f.asked().is_empty());
        f.key(down);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:street": "Calle Mayor" })]);
        let mut f = form(&[]);
        f.key(down);
        f.key(down);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:place": "El Caserío" })]);
        let mut f = form(&[]);
        f.frame(vec![egui::Event::Text("caseri".into())]);
        f.key(down);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:place": "El Caserío" })]);
        let mut f = form(&[]);
        f.frame(vec![egui::Event::Text("Calle".into())]);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:street": "Calle" })]);
        let mut f = form(&[]);
        f.frame(vec![egui::Event::Text("cas".into())]);
        f.click(egui::pos2(60.0, 50.0));
        assert_eq!(f.asked(), [json!({ "addr:place": "El Caserío" })]);
        let mut f = AddressForm::new(ds.clone(), &[house], &[("addr:street", Some("Calle Mayor"))]);
        f.focus("addr:postcode");
        f.key(down);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:postcode": "28002" })]);
        f.focus("addr:city");
        f.key(down);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:city": "Madrid" })]);
        let mut f = AddressForm::new(ds.clone(), &[house], &[]);
        f.props.as_place.insert("addr".into());
        f.focus("addr:postcode");
        f.key(down);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:postcode": "28001" })]);
        f.tags.insert("addr:postcode".into(), Some("28001".into()));
        f.props.forget_typed(true);
        f.focus("addr:place");
        f.frame(vec![egui::Event::Text("Las Eras".into())]);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:place": "Las Eras" })]);
        f.props.forget_typed(false);
        f.focus("addr:street");
        f.props.as_place.insert("addr".into());
        f.tags.insert("addr:street".into(), Some("Calle Mayor".into()));
        f.focus("addr:street");
        let mut f = form(&[("addr:street", None)]);
        f.key(down);
        f.key(down);
        f.key(enter);
        assert_eq!(f.asked(), [json!({ "addr:street": null, "addr:place": "El Caserío" })]);
    }

    #[test]
    fn objects_titled_by_what_tells_them_apart() {
        use mapache_core::testkit::Builder;
        crate::i18n::set("en");
        let mut b = Builder::new();
        let (p, q) = (b.point(0.0, 0.0), b.point(0.0, 0.001));
        let road = Prim::Way(b.way(&[p, q], &[("ref", "A-7"), ("name", "Coast Road")]));
        let plain = Prim::Way(b.way(&[p, q], &[("ref", "A-7")]));
        let mut rel = |tags: &[(&str, &str)]| Prim::Relation(b.rel(&[(road, "")], tags));
        let cases = [
            (rel(&[("ref", "GR 5"), ("name", "Lakes Way")]), Some("GR 5 · Lakes Way")),
            (rel(&[("ref", "12"), ("name", "Bus 12: Soria => Burgos"), ("from", "Soria"), ("to", "Burgos")]), Some("Bus 12: Soria => Burgos")),
            (rel(&[("ref", "1"), ("name", "Bus 12")]), Some("1 · Bus 12")),
            (rel(&[("ref", "gr 5"), ("name", "GR 5: Lakes Way")]), Some("GR 5: Lakes Way")),
            (rel(&[("ref", "12"), ("from", "Soria"), ("to", "Burgos")]), Some("12 · Soria → Burgos")),
            (rel(&[("from", "Soria")]), None),
            (rel(&[("ref", "GR 5"), ("name", "Lakes Way"), ("stage", "3")]), Some("GR 5 · Lakes Way, stage 3")),
            (rel(&[("name", "Lakes Way 3"), ("stage", "3")]), Some("Lakes Way 3")),
            (rel(&[("stage", "3")]), Some("Stage 3")),
            (road, Some("Coast Road")),
            (plain, Some("A-7")),
        ];
        for (p, want) in cases {
            assert_eq!(title(&b.ds, p).as_deref(), want);
        }
    }

    #[test]
    fn common_tags_of_a_selection() {
        let mut b = mapache_core::testkit::Builder::new();
        let a = b.node(0.0, 0.0, &[("amenity", "bench"), ("backrest", "yes"), ("material", "wood")]);
        let c = b.node(0.0, 0.001, &[("amenity", "bench"), ("backrest", "no")]);
        let d = b.node(0.0, 0.002, &[("amenity", "bench"), ("backrest", "yes"), ("colour", "red")]);
        let ds = b.done();
        let t = common_tags(&ds, &[Prim::Node(a), Prim::Node(c), Prim::Node(d)]);
        let got: Vec<(&str, Option<&str>)> = t.iter().map(|(k, v)| (k.as_str(), v.as_deref())).collect();
        assert_eq!(got, [("amenity", Some("bench")), ("backrest", None), ("colour", None), ("material", None)]);
        let one = common_tags(&ds, &[Prim::Node(a)]);
        assert_eq!(one.get("material"), Some(&Some("wood".to_string())));
        assert!(common_tags(&ds, &[]).is_empty());
    }

    #[test]
    fn what_replaces_an_outdated_tag() {
        let on = |tags: &[(&str, &str)]| -> BTreeMap<String, Option<String>> { tags.iter().map(|(k, v)| (k.to_string(), Some(v.to_string()))).collect() };
        let got = |key: &str, value: &str, whole: bool, with: &str, tags: &[(&str, &str)]| replacement(key, value, whole, with, &on(tags)).map(|(c, left)| (Value::Object(c), left.join(",")));
        let full = |c: Value| Some((c, String::new()));
        assert_eq!(got("power", "busbar", false, "power=line + line=busbar", &[("power", "busbar")]), full(json!({"power": "line", "line": "busbar"})));
        assert_eq!(got("barrier", "wood_fence", false, "barrier=fence + material=wood", &[]), full(json!({"barrier": "fence", "material": "wood"})));
        assert_eq!(got("highway", "ford", false, "ford=yes", &[]), full(json!({"highway": null, "ford": "yes"})));
        let signals = "crossing:markings + crossing:signals=yes";
        let old = ("crossing", "traffic_signals");
        assert_eq!(got(old.0, old.1, false, signals, &[old]), Some((json!({"crossing:signals": "yes"}), "crossing:markings".into())));
        assert_eq!(got(old.0, old.1, false, signals, &[old, ("crossing:signals", "yes")]), Some((json!({}), "crossing:markings".into())));
        let unmarked = [("crossing", "unmarked"), ("crossing:markings", "no")];
        let with = "crossing:markings=no + crossing:signals";
        assert_eq!(got("crossing", "unmarked", false, with, &unmarked), Some((json!({}), "crossing:signals".into())));
        assert_eq!(got("crossing", "unmarked", false, with, &[unmarked[0], unmarked[1], ("crossing:signals", "no")]), full(json!({"crossing": null, "crossing:markings": "no"})));
        assert_eq!(got(old.0, old.1, false, signals, &[old, ("crossing:markings", "zebra")]), full(json!({"crossing": null, "crossing:signals": "yes"})));
        assert_eq!(got("natural", "riverbed", false, "natural=water + water=river + intermittent", &[("natural", "riverbed")]), None);
        assert_eq!(got("altitude", "12", true, "ele", &[("altitude", "12")]), full(json!({"altitude": null, "ele": "12"})));
        assert_eq!(got("altitude", "12", true, "ele", &[("altitude", "12"), ("ele", "15")]), None);
        assert_eq!(got("busway:right", "lane", true, "bus:lanes + access:lanes", &[]), Some((json!({}), "bus:lanes,access:lanes".into())));
        assert_eq!(got("demolished", "yes", true, "demolished:*", &[]), None);
        assert_eq!(got("destroyed", "yes", false, "destroyed:*=yes", &[]), None);
        assert_eq!(got(old.0, old.1, false, "crossing:markings+tag:crossing:signals=yes", &[old]), None);
        assert_eq!(got("crossing", "unmarked", false, "crossing:markings=no+key:crossing:signals", &[]), None);
    }

    #[test]
    fn implied_and_often_with_from_the_wiki() {
        use mapache_io::wiki_pack::{Entry, Pack};
        let mut p = Pack::default();
        p.entries.insert("highway=motorway".into(), Entry { implies: vec!["oneway=yes".into(), "foot=no".into()], combination: vec!["ref".into(), "lanes".into(), "toll=yes".into(), "name".into()], ..Default::default() });
        p.entries.insert("oneway".into(), Entry { combination: vec!["ref".into(), "oneway:bicycle".into()], ..Default::default() });
        let tags: BTreeMap<String, Option<String>> = [("highway", "motorway"), ("oneway", "yes"), ("foot", "yes"), ("name", "A-6")].iter().map(|(k, v)| (k.to_string(), Some(v.to_string()))).collect();
        let (implied, often) = wiki_relations(&p, &tags);
        assert_eq!(implied.get("oneway").map(String::as_str), Some("highway=motorway"));
        assert!(!implied.contains_key("foot"), "foot=yes isn't what it implies");
        assert_eq!(often, ["ref", "lanes", "toll=yes", "oneway:bicycle"]);
    }

    #[test]
    fn member_of_counts_the_selected_objects_in_each_relation() {
        let mut b = mapache_core::testkit::Builder::new();
        let n: Vec<NodeIdx> = (0..4).map(|i| b.node(0.0, i as f64 * 0.001, &[])).collect();
        let ways: Vec<Prim> = (0..3).map(|i| Prim::Way(b.way(&[n[i], n[i + 1]], &[]))).collect();
        let route = b.rel(&[(ways[0], ""), (ways[1], ""), (ways[0], "backward")], &[("type", "route")]);
        let area = b.rel(&[(ways[2], "outer")], &[("type", "multipolygon")]);
        let ds = b.done();
        let rows = member_of_rows(&ds, &ways);
        let got: Vec<_> = rows.iter().map(|w| (w.rel, w.indices.clone(), w.count, w.role.map(|x| ds.str(x)), w.first)).collect();
        assert_eq!(got, [(route, vec![0, 1, 2], 2, None, true), (area, vec![0], 1, Some("outer"), true)]);
        let rows = member_of_rows(&ds, &ways[..1]);
        let got: Vec<_> = rows.iter().map(|w| (w.indices.clone(), w.role.map(|x| ds.str(x)), w.first)).collect();
        assert_eq!(got, [(vec![0], Some(""), true), (vec![2], Some("backward"), false)]);
    }

    #[test]
    fn relations_are_found_once_per_text_and_data() {
        use mapache_core::{Edit, LatLon, Member, Meta, Tags};
        let mut ds = DataSet::new();
        let n = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let role = ds.intern("");
        let rels: Vec<_> = ["Línea 1", "Línea 2", "Ronda"]
            .iter()
            .enumerate()
            .map(|(i, name)| {
                let t = ds.make_tags([("type", "route"), ("route", "bus"), ("name", name)]);
                ds.load_relation(Meta { id: i as i64 + 10, version: 1, ..Default::default() }, t, vec![Member { prim: Prim::Node(n), role }])
            })
            .collect();
        ds.finish_load();
        let mut l = mapache_editor::Layer::new("data", ds, None);
        let editor = Editor::new();
        let mut found = None;
        assert_eq!(relations_found(&mut found, &editor, &l, "linea"), &rels[..2], "without accents too");
        let first = found.as_ref().unwrap().1.as_ptr();
        relations_found(&mut found, &editor, &l, "linea");
        assert_eq!(found.as_ref().unwrap().1.as_ptr(), first, "the same text and data: not searched again");
        assert_eq!(relations_found(&mut found, &editor, &l, "ronda"), &rels[2..]);
        let t = l.ds.make_tags([("type", "route"), ("route", "bus"), ("name", "Línea 3")]);
        l.ds.apply_all(vec![Edit::Tags { prim: Prim::Relation(rels[2]), tags: t }]);
        assert_eq!(relations_found(&mut found, &editor, &l, "linea"), &rels[..], "an edit: searched again");
    }

    #[test]
    fn the_type_search_closes_on_another_selection() {
        let mut b = mapache_core::testkit::Builder::new();
        let a = Prim::Node(b.node(0.0, 0.0, &[("amenity", "bench")]));
        let c = Prim::Node(b.node(0.0, 0.001, &[("amenity", "bench")]));
        let mut editor = Editor::new();
        editor.add_layer(mapache_editor::Layer::new("data", b.done(), None));
        editor.set_selection(vec![a]);
        let mut props = Props::default();
        props.open_type_search(&editor);
        props.search = Some("road".into());
        let ctx = egui::Context::default();
        let frame = |props: &mut Props, editor: &Editor| {
            ctx.run_ui(Default::default(), |ui| {
                props.ui(ui, editor);
            })
            .textures_delta
            .clear();
        };
        frame(&mut props, &editor);
        assert_eq!(props.search.as_deref(), Some("road"));
        editor.run(&ActionCall::new("edit.set_tags", json!({ "tags": { "backrest": "yes" } }))).unwrap();
        frame(&mut props, &editor);
        assert_eq!(props.search.as_deref(), Some("road"), "an edit: still open");
        editor.set_selection(vec![c]);
        frame(&mut props, &editor);
        assert_eq!(props.search, None);
    }
}
