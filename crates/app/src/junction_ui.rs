use crate::props::PanelCx;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};
use mapache_editor::module::{Junction, Turn, TurnState};
use mapache_editor::ActionCall;

use crate::i18n::{tr, tr_msg, trf};

const GREEN: Color32 = crate::theme::GOOD;
const RED: Color32 = crate::theme::ERROR;
const BLUE: Color32 = Color32::from_rgb(0x4a, 0x90, 0xd9);
const YELLOW: Color32 = crate::theme::WARNING;

fn limited(t: &Turn) -> bool {
    t.state == TurnState::Allowed && !t.detail.is_empty()
}

fn kind_label(kind: &str) -> &'static str {
    match kind {
        "left" => "Left",
        "right" => "Right",
        "straight" => "Straight on",
        _ => "U-turn",
    }
}

pub fn turn_icon(kind_or_value: &str) -> &'static str {
    let v = kind_or_value;
    if v.contains("left") {
        "corner-up-left"
    } else if v.contains("right") {
        "corner-up-right"
    } else if v.contains("straight") {
        "arrow-up"
    } else if v == "u" || v.contains("u_turn") {
        "undo-2"
    } else {
        "ban"
    }
}

fn state_label(t: &Turn) -> &'static str {
    match t.state {
        TurnState::Allowed if limited(t) => "allowed with limits",
        TurnState::Allowed => "allowed",
        TurnState::No => "forbidden",
        TurnState::Only => "the only way to go",
        TurnState::NotOnly => "forbidden: another turn is the only one",
        TurnState::Impossible => "impossible (one-way)",
    }
}

fn state_color(ui: &egui::Ui, t: &Turn) -> Color32 {
    match t.state {
        TurnState::Allowed if limited(t) => YELLOW,
        TurnState::Allowed => GREEN,
        TurnState::No => RED,
        TurnState::Only => BLUE,
        TurnState::NotOnly => RED.gamma_multiply(0.55),
        TurnState::Impossible => Color32::from_gray(if ui.visuals().dark_mode { 130 } else { 145 }),
    }
}

fn state_ink(ui: &egui::Ui, t: &Turn) -> Color32 {
    match t.state {
        TurnState::Allowed if limited(t) => crate::ui::warning(ui),
        TurnState::Allowed => crate::ui::good(ui),
        TurnState::No => crate::ui::error(ui),
        TurnState::Only => crate::ui::diagram::info_accent(ui),
        TurnState::NotOnly => crate::ui::error(ui).gamma_multiply(0.65),
        TurnState::Impossible => ui.visuals().weak_text_color(),
    }
}

fn state_icon(t: &Turn) -> &'static str {
    match t.state {
        TurnState::Allowed | TurnState::Only => turn_icon(t.kind),
        TurnState::No | TurnState::NotOnly => "ban",
        TurnState::Impossible => "minus",
    }
}

fn rotated_icon(p: &egui::Painter, at: egui::Pos2, name: &str, font: egui::FontId, color: Color32, angle: f32) {
    p.add(crate::theme::turned(p.layout_no_wrap(crate::icons::icon(name), font, color), at, angle, color));
}

pub(crate) fn dir(bearing: f32) -> Vec2 {
    let b = bearing.to_radians();
    Vec2::new(b.sin(), -b.cos())
}

pub(crate) struct Arms {
    pub p: egui::Painter,
    pub c: egui::Pos2,
    pub r: f32,
}

pub(crate) fn arms<'a>(ui: &mut egui::Ui, max_h: f32, road_w: f32, arms: impl Iterator<Item = (f32, &'a str)> + Clone) -> Arms {
    let w = ui.available_width();
    let h = w.min(max_h);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    let c = rect.center();
    let r = (h / 2.0 - 24.0).min(w / 2.0 - 40.0).max(40.0);
    let road = crate::ui::diagram::asphalt(ui);
    let edge = crate::ui::diagram::asphalt_edge(ui);
    for (bearing, _) in arms.clone() {
        let end = c + dir(bearing) * r;
        p.line_segment([c, end], Stroke::new(road_w + 2.0, edge));
        p.line_segment([c, end], Stroke::new(road_w, road));
    }
    p.circle_filled(c, road_w / 2.0 + 2.0, road);
    let small = egui::FontId::proportional(crate::theme::size::SMALL);
    let weak = ui.visuals().weak_text_color();
    for (bearing, label) in arms {
        let d = dir(bearing);
        let (at, align) = if d.x.abs() > 0.7 {
            (c + d * (r - 8.0) - Vec2::new(0.0, road_w / 2.0 + 6.0), egui::Align2::CENTER_BOTTOM)
        } else {
            let align = egui::Align2([
                if d.x > 0.35 { egui::Align::Min } else if d.x < -0.35 { egui::Align::Max } else { egui::Align::Center },
                if d.y > 0.0 { egui::Align::Min } else { egui::Align::Max },
            ]);
            (c + d * (r + 4.0), align)
        };
        let galley = p.layout(label.to_string(), small.clone(), weak, rect.width() * 0.45);
        let mut place = align.anchor_size(at, galley.size());
        place = place.translate(Vec2::new((rect.left() - place.left()).max(0.0) + (rect.right() - place.right()).min(0.0), (rect.top() - place.top()).max(0.0) + (rect.bottom() - place.bottom()).min(0.0)));
        p.galley(place.min, galley, weak);
    }
    Arms { p, c, r }
}

fn tooltip(j: &Junction, t: &Turn) -> String {
    let mut s = format!("{} → {}: {}", tr(kind_label(t.kind)), j.arms[t.to].label, tr(state_label(t)));
    if !t.detail.is_empty() {
        s.push_str(&format!("\n{}", tr_msg(&t.detail)));
    }
    if let Some(b) = &t.next {
        s.push_str(&format!("\n{}", trf("Click: {what}", &[("what", &tr(&b.label).to_lowercase())])));
    }
    s
}

pub fn show(ui: &mut egui::Ui, j: &Junction, cx: &mut PanelCx) {
    let (out, hover) = (&mut *cx.out, &mut *cx.hover);
    if j.arms.is_empty() {
        return;
    }
    let key = egui::Id::unique(("junction_from", j.arms.iter().map(|a| a.id.as_str()).collect::<Vec<_>>().join(",")));
    let mut from = ui.data(|d| d.get_temp::<usize>(key)).filter(|&i| i < j.arms.len() && j.arms[i].enter).or_else(|| j.arms.iter().position(|a| a.enter));
    ui.label(crate::theme::hint(tr("Pick where traffic comes from, then click a turn to cycle it through allowed → forbidden → the only one.")));
    let Arms { p, c, r } = arms(ui, 260.0, 12.0, j.arms.iter().map(|a| (a.bearing, a.label.as_str())));
    let edge = crate::ui::diagram::asphalt_edge(ui);
    let icon_font = egui::FontId::new(13.0, egui::FontFamily::Proportional);
    for (i, a) in j.arms.iter().enumerate() {
        if !a.enter {
            continue;
        }
        let at = c + dir(a.bearing) * (r - 12.0);
        let id = ui.scope_id().with(("arm", i));
        let resp = ui.interact(egui::Rect::from_center_size(at, Vec2::splat(20.0)), id, Sense::click()).on_hover_text(trf("Coming from {road}", &[("road", &a.label)]));
        let on = from == Some(i);
        if resp.hovered() {
            *hover = a.prims.clone();
        }
        let ring = if on {
            ui.visuals().selection.stroke.color
        } else if resp.hovered() {
            crate::theme::emphasis(ui)
        } else {
            edge
        };
        p.circle(at, 8.0, if on { ui.visuals().selection.bg_fill } else { ui.visuals().extreme_bg_color }, Stroke::new(1.5, ring));
        if on {
            rotated_icon(&p, at, "arrow-up", icon_font.clone(), ui.visuals().selection.stroke.color, (a.bearing + 180.0).to_radians());
        }
        if resp.clicked() {
            from = Some(i);
        }
    }
    let Some(fi) = from else {
        crate::ui::empty_state(ui, tr("No road leads into this junction"));
        return;
    };
    ui.data_mut(|d| d.insert_temp(key, fi));
    let fd = dir(j.arms[fi].bearing);
    let start = c + fd * (r * 0.45);
    let turns: Vec<&Turn> = j.turns.iter().filter(|t| t.from == fi).collect();
    let mut targets = Vec::new();
    for t in &turns {
        let color = state_color(ui, t);
        let td = dir(j.arms[t.to].bearing);
        let (end, ctrl) = if t.to == fi {
            let side = Vec2::new(-fd.y, fd.x) * 16.0;
            (c + fd * (r * 0.62) + side, c + fd * (r * 0.05) + side * 0.5)
        } else {
            (c + td * (r * 0.62), c)
        };
        let stroke = Stroke::new(if t.state == TurnState::Impossible { 1.5 } else { 3.0 }, color.gamma_multiply(0.85));
        p.add(egui::epaint::QuadraticBezierShape::from_points_stroke([start, ctrl, end], false, Color32::TRANSPARENT, stroke));
        targets.push((t, end, color));
    }
    for (k, (t, at, color)) in targets.into_iter().enumerate() {
        let id = ui.scope_id().with(("turn", fi, k));
        let resp = ui.interact(egui::Rect::from_center_size(at, Vec2::splat(22.0)), id, if t.next.is_some() { Sense::click() } else { Sense::hover() });
        let resp = resp.on_hover_text(tooltip(j, t));
        if resp.hovered() {
            *hover = t.prims.clone();
        }
        let fill = if resp.hovered() && t.next.is_some() { color } else { color.gamma_multiply(0.9) };
        p.circle(at, 10.0, fill, Stroke::new(if resp.hovered() { 2.0 } else { 1.0 }, ui.visuals().extreme_bg_color));
        let angle = if matches!(t.state, TurnState::Allowed | TurnState::Only) { (j.arms[fi].bearing + 180.0).to_radians() } else { 0.0 };
        rotated_icon(&p, at, state_icon(t), icon_font.clone(), crate::theme::ink_on(fill), angle);
        if resp.clicked()
            && let Some(b) = &t.next
        {
            out.push(ActionCall::new(&b.action, b.params.clone()));
        }
    }
    ui.add_space(crate::theme::space::S);
    ui.label(crate::theme::hint(trf("From {road}:", &[("road", &j.arms[fi].label)])));
    let mut sorted = turns.clone();
    let order = |k: &str| ["left", "straight", "right", "u"].iter().position(|x| *x == k).unwrap_or(4);
    sorted.sort_by_key(|t| order(t.kind));
    for t in sorted {
        let color = state_ink(ui, t);
        let wrow = ui.available_width();
        ui.allocate_ui_with_layout(Vec2::new(wrow, crate::theme::ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = crate::theme::space::M;
            if let Some(b) = &t.next {
                let r = ui.add(egui::Button::new(RichText::new(crate::icons::icon(b.icon)).size(crate::theme::size::ROW_ICON)).frame(false)).on_hover_text(tr(&b.label));
                if r.hovered() {
                    *hover = t.prims.clone();
                }
                if r.clicked() {
                    out.push(ActionCall::new(&b.action, b.params.clone()));
                }
            }
            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = crate::theme::space::S;
                ui.label(RichText::new(crate::icons::icon(turn_icon(t.kind))).color(color).size(crate::theme::size::ROW_ICON));
                let text = format!("{} → {} · {}", tr(kind_label(t.kind)), j.arms[t.to].label, tr(state_label(t)));
                let r = ui.add(egui::Label::new(text).truncate().sense(Sense::hover())).on_hover_text(tooltip(j, t));
                if r.hovered() {
                    *hover = t.prims.clone();
                }
            });
        });
    }
}
