use crate::props::{key_issues, PanelCx};
use eframe::egui::{self, Color32, Sense, Stroke, Vec2};
use mapache_editor::module::{CrossingArm, Crossings};
use mapache_editor::ActionCall;
use serde_json::json;

use crate::i18n::{tr, trf};
use crate::icons;
use crate::junction_ui::dir;

pub fn show(ui: &mut egui::Ui, c: &Crossings, cx: &mut PanelCx) {
    if c.arms.is_empty() {
        return;
    }
    let pick = if c.node.is_some() { diagram(ui, c, cx) } else { 0 };
    rows(ui, c, &c.arms[pick], cx);
}

fn diagram(ui: &mut egui::Ui, c: &Crossings, cx: &mut PanelCx) -> usize {
    let hover = &mut *cx.hover;
    let key = egui::Id::unique(("crossings_pick", c.node.as_deref(), c.pick.as_deref()));
    let first = c.pick.as_ref().and_then(|p| c.arms.iter().position(|a| &a.id == p)).unwrap_or(0);
    let mut pick: usize = ui.data(|d| d.get_temp(key)).filter(|&i: &usize| i < c.arms.len()).unwrap_or(first);
    ui.label(crate::theme::hint(tr("Click a road's crossing (or its +) to say what crosses it.")));
    let road_w = 22.0;
    let crate::junction_ui::Arms { p, c: center, r } = crate::junction_ui::arms(ui, 220.0, road_w, c.arms.iter().map(|a| (a.bearing, a.label.as_str())));
    let edge = ui.visuals().widgets.inactive.bg_stroke.color;
    for (i, a) in c.arms.iter().enumerate() {
        let d = dir(a.bearing);
        let n = Vec2::new(-d.y, d.x);
        let at = center + d * (r * 0.58);
        let band = egui::Rect::from_center_size(at, Vec2::splat(road_w + 10.0));
        let resp = ui.interact(band, ui.scope_id().with(("crossing", i)), Sense::click());
        let on = pick == i;
        if resp.hovered() {
            *hover = a.prims.clone();
        }
        let tip = if a.crossing.is_empty() { trf("{road}: no crossing · click to pick", &[("road", &a.label)]) } else { trf("{road}: {kind} crossing · click to pick", &[("road", &a.label), ("kind", &tr(&a.crossing.replace('_', " ")))]) };
        let resp = resp.on_hover_text(tip);
        if resp.clicked() {
            pick = i;
        }
        let white = crate::ui::diagram::marking_white();
        if a.crossing.is_empty() {
            p.circle(at, 8.0, ui.visuals().extreme_bg_color, Stroke::new(1.0, edge));
            p.text(at, egui::Align2::CENTER_CENTER, icons::icon("plus"), egui::FontId::proportional(12.0), ui.visuals().weak_text_color());
        } else {
            let half_across = road_w / 2.0;
            let depth = 4.0;
            use crate::map::CrossingPaint as Cp;
            let paint = if a.crossing == "unknown" { None } else { crate::map::crossing_paint(Some(a.crossing.as_str()), Some(a.markings.as_str()).filter(|m| !m.is_empty())) };
            let rail = |sgn: f32| [at - n * half_across + d * (depth * sgn), at + n * half_across + d * (depth * sgn)];
            let band = [at - n * half_across - d * depth, at + n * half_across - d * depth, at + n * half_across + d * depth, at - n * half_across + d * depth];
            let stripes = |inset: f32| {
                (-2..=2).map(move |k| {
                    let o = at + n * (k as f32 * half_across / 2.5);
                    [o - d * (depth - inset), o + d * (depth - inset)]
                })
            };
            match paint {
                None => {
                    for k in -2..=2 {
                        let o = at + n * (k as f32 * half_across / 2.5);
                        p.extend(egui::Shape::dashed_line(&[o - d * depth, o + d * depth], Stroke::new(1.2, white), 2.0, 2.0));
                    }
                }
                Some(Cp::Zebra) => stripes(0.0).for_each(|s| {
                    p.line_segment(s, Stroke::new(2.6, white));
                }),
                Some(Cp::Ladder) => {
                    for sgn in [-1.0, 1.0] {
                        p.line_segment(rail(sgn), Stroke::new(1.4, white));
                    }
                    stripes(1.6).for_each(|s| {
                        p.line_segment(s, Stroke::new(2.6, white));
                    });
                }
                Some(Cp::Lines) => {
                    for sgn in [-1.0, 1.0] {
                        p.line_segment(rail(sgn), Stroke::new(1.4, white));
                    }
                }
                Some(Cp::Dashes | Cp::Dots) => {
                    let (dash, gap) = if paint == Some(Cp::Dots) { (1.2, 2.0) } else { (3.0, 2.0) };
                    for sgn in [-1.0, 1.0] {
                        p.extend(egui::Shape::dashed_line(&rail(sgn), Stroke::new(1.4, white), dash, gap));
                    }
                }
                Some(Cp::Surface) => {
                    p.add(egui::Shape::convex_polygon(band.to_vec(), Color32::from_rgb(0xb8, 0x4a, 0x3a), Stroke::NONE));
                }
                Some(Cp::Other) => {
                    p.add(egui::Shape::convex_polygon(band.to_vec(), white.gamma_multiply(0.35), Stroke::NONE));
                }
            }
            if a.crossing == "unknown" {
                p.text(at + n * (half_across + 7.0), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(12.0), crate::theme::warning(ui));
            }
            if a.crossing == "traffic_signals" {
                let light = at + n * (half_across + 6.0);
                p.circle_filled(light, 4.0, crate::theme::error(ui));
                p.circle_filled(light + n * 7.0, 4.0, crate::theme::good(ui));
            }
        }
        if on || resp.hovered() {
            p.rect_stroke(band, 3.0, Stroke::new(if on { 2.0 } else { 1.0 }, crate::theme::emphasis(ui)), egui::StrokeKind::Middle);
        }
    }
    ui.data_mut(|d| d.insert_temp(key, pick));
    ui.add_space(crate::theme::space::S);
    pick
}

fn rows(ui: &mut egui::Ui, c: &Crossings, a: &CrossingArm, cx: &mut PanelCx) {
    let call = |key: &str, v: Option<&str>| {
        ActionCall::new(
            &c.action,
            match &c.node {
                Some(node) => json!({ "node": node, "arm": a.id, "key": key, "value": v }),
                None => json!({ "ids": a.ids, "key": key, "value": v }),
            },
        )
    };
    if !a.label.is_empty() {
        ui.label(crate::theme::strong(trf("Crossing over {road}", &[("road", &a.label)]), crate::theme::size::SECTION));
    }
    let draw = |ui: &mut egui::Ui, cx: &mut PanelCx| {
        ui.add_space(crate::theme::space::S);
        let b = ui.button(icons::with("pen-line", tr("Draw crossing")));
        cx.offer(&b, call("crossing", Some("yes")));
    };
    if a.crossing.is_empty() {
        draw(ui, cx);
        return;
    }
    let yes_no = [("", tr("Unknown")), ("no", tr("No")), ("yes", tr("Yes"))];
    choices(ui, tr("Traffic lights"), &yes_no, &a.signals, &mut |v| cx.out.push(call("signals", v)));
    let markings = [("", tr("Unknown")), ("no", tr("None")), ("zebra", tr("Zebra")), ("lines", tr("Lines")), ("ladder", tr("Ladder")), ("dashes", tr("Dashes")), ("yes", tr("Marked"))];
    choices(ui, tr("Markings"), &markings, &a.markings, &mut |v| cx.out.push(call("markings", v)));
    if c.node.is_none() || c.pick.as_deref() == Some(a.id.as_str()) {
        key_issues(ui, cx.issues, &["crossing:signals", "crossing:markings"], cx.out);
    }
    if a.kerbs > 0 {
        let kerbs = [("", tr("Unknown")), ("no", tr("No curb")), ("flush", tr("Flush")), ("lowered", tr("Lowered")), ("rolled", tr("Rolled")), ("raised", tr("Raised"))];
        choices(ui, tr("Curbs"), &kerbs, &a.kerb, &mut |v| cx.out.push(call("kerb", v)));
        choices(ui, tr("Tactile paving at the curbs"), &yes_no, &a.tactile, &mut |v| cx.out.push(call("tactile", v)));
    } else if a.drawn {
        ui.add_space(crate::theme::space::S);
        ui.label(crate::theme::hint(tr("No curb nodes")));
    }
    if !a.drawn && c.node.is_some() {
        ui.add_space(crate::theme::space::S);
        ui.label(crate::theme::hint(tr("Only a node on the road")));
        draw(ui, cx);
    }
    if a.ids.iter().any(|i| i.starts_with('n')) {
        ui.add_space(crate::theme::space::S);
        if crate::ui::destructive_button(ui, icons::with("trash-2", tr("Remove crossing"))).clicked() {
            cx.out.push(call("crossing", None));
        }
    }
}

fn choices(ui: &mut egui::Ui, title: &str, options: &[(&str, &str)], current: &str, pick: &mut dyn FnMut(Option<&str>)) {
    let mut options = options.to_vec();
    if !options.iter().any(|o| o.0 == current) {
        options.push((current, if current == "mixed" { tr("Different") } else { current }));
    }
    crate::ui::choice_group(ui, title, |ui| {
        if let Some(v) = crate::ui::segmented_pick(ui, current, &options) {
            pick((!v.is_empty()).then_some(v));
        }
    });
}
