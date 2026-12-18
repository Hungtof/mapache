use crate::props::PanelCx;
use eframe::egui::{self, pos2, Color32, Pos2, RichText, Sense, Shape, Stroke, Vec2};
use mapache_editor::module::BuildingForm;
use mapache_editor::ActionCall;
use serde_json::json;

use crate::i18n::{tr, trf};
use crate::icons;

fn shape_name(s: &str) -> &'static str {
    match s {
        "flat" => tr("Flat"),
        "skillion" => tr("Skillion"),
        "gabled" => tr("Gabled"),
        "half-hipped" => tr("Half-hipped"),
        "hipped" => tr("Hipped"),
        "pyramidal" => tr("Pyramidal"),
        "side_hipped" => tr("Hipped at one end"),
        "side_half-hipped" => tr("Half-hipped at one end"),
        "hipped-and-gabled" => tr("Hipped and gabled"),
        "saltbox" => tr("Saltbox"),
        "gabled_height_moved" => tr("Gabled, ridge off the middle"),
        "gambrel" => tr("Gambrel"),
        "mansard" => tr("Mansard"),
        "bellcast_gable" => tr("Bellcast gable"),
        "crosspitched" => tr("Crosspitched"),
        "sawtooth" => tr("Sawtooth"),
        "butterfly" => tr("Butterfly"),
        "dome" => tr("Dome"),
        "onion" => tr("Onion dome"),
        "round" => tr("Round"),
        "cone" => tr("Cone"),
        "concave" => tr("Concave"),
        _ => tr("Other"),
    }
}

fn group_name(s: &str) -> &'static str {
    match s {
        "Common" => tr("Common"),
        "Gables and hips" => tr("Gables and hips"),
        "Several slopes" => tr("Several slopes"),
        _ => tr("Curved and pointed"),
    }
}

fn has_ridge(s: &str) -> bool {
    !matches!(s, "flat" | "pyramidal" | "dome" | "onion" | "cone" | "concave")
}

const SWATCHES: &[&str] = &["white", "beige", "yellow", "orange", "red", "brown", "grey", "black"];

fn colour(v: Option<&str>) -> Option<Color32> {
    mapache_mod_buildings::model::colour(v?).map(crate::theme::rgb)
}

fn label(s: &str) -> String {
    match s {
        "white" => tr("White"),
        "beige" => tr("Beige"),
        "yellow" => tr("Yellow"),
        "orange" => tr("Orange"),
        "red" => tr("Red"),
        "brown" => tr("Brown"),
        "grey" => tr("Grey"),
        "black" => tr("Black"),
        "brick" => tr("Brick"),
        "concrete" => tr("Concrete"),
        "plaster" => tr("Plaster"),
        "wood" => tr("Wood"),
        "glass" => tr("Glass"),
        "metal" => tr("Metal"),
        "stone" => tr("Stone"),
        "cement_block" => tr("Cement block"),
        "timber_framing" => tr("Timber framing"),
        "steel" => tr("Steel"),
        "mirror" => tr("Mirror glass"),
        "sandstone" => tr("Sandstone"),
        "limestone" => tr("Limestone"),
        "marble" => tr("Marble"),
        "clay" => tr("Clay"),
        "loam" => tr("Loam"),
        "adobe" => tr("Adobe"),
        "mud" => tr("Mud"),
        "rammed_earth" => tr("Rammed earth"),
        "reed" => tr("Reed"),
        "bamboo" => tr("Bamboo"),
        "copper" => tr("Copper"),
        // TRANSLATORS: building wall material (ceramic tiles), not map tiles.
        "tiles" => crate::i18n::trc("building_material", "Tiles"),
        "pebbledash" => tr("Pebbledash"),
        "metal_plates" => tr("Metal plates"),
        "metal_sheet" => tr("Metal sheet"),
        "tin" => tr("Tin"),
        "plastic" => tr("Plastic"),
        "vinyl" => tr("Vinyl"),
        "solar_panels" => tr("Solar panels"),
        "tyres" => tr("Tires"),
        "masonry" => tr("Masonry"),
        "roof_tiles" => tr("Roof tiles"),
        "tar_paper" => tr("Tar paper"),
        "slate" => tr("Slate"),
        "asbestos" => tr("Asbestos"),
        "eternit" => tr("Fiber cement"),
        "gravel" => tr("Gravel"),
        "grass" => tr("Grass"),
        "plants" => tr("Plants"),
        "thatch" => tr("Thatch"),
        other => return other.replace('_', " "),
    }
    .to_string()
}

pub fn show(ui: &mut egui::Ui, f: &BuildingForm, cx: &mut PanelCx) {
    let scope = cx.scope;
    let out = &mut *cx.out;
    let set = |k: &str, v: Option<String>| ActionCall::new(&f.action, json!({ "key": k, "value": v }));
    side_view(ui, f, out);
    ui.add_space(crate::theme::space::S);
    if f.count > 1 {
        ui.label(crate::theme::hint(trf("Changes go to all {n} selected", &[("n", &f.count)])));
    }
    let shape = f.value("roof:shape");
    let sloped = shape.is_some_and(|s| s != "flat") || f.mixed("roof:shape");
    let labels = [tr("Levels"), tr("Height"), tr("Below ground"), tr("Roof"), tr("Roof levels"), tr("Roof size"), tr("Roof faces"), tr("Ridge"), tr("Starts at level"), tr("Starts at height"), tr("Wall color"), tr("Roof color"), tr("Wall material"), tr("Roof material")];
    let label_w = crate::ui::col_width(ui, &labels, false) + crate::theme::space::M;
    let label_w = label_w.min(ui.available_width() * 0.45);
    let row = |ui: &mut egui::Ui, name: &str, content: &mut dyn FnMut(&mut egui::Ui)| {
        ui.horizontal_top(|ui| {
            let (r, _) = ui.allocate_exact_size(Vec2::new(label_w, crate::theme::ROW), Sense::hover());
            ui.painter().text(pos2(r.left(), r.center().y), egui::Align2::LEFT_CENTER, name, egui::FontId::proportional(crate::theme::size::LABEL), ui.visuals().weak_text_color());
            ui.vertical(|ui| content(ui));
        });
    };
    let meters = |ui: &mut egui::Ui, key: &str, hint: Option<&str>, out: &mut Vec<ActionCall>| {
        ui.horizontal(|ui| {
            text(ui, f, key, 60.0, hint, out, &set);
            ui.label(RichText::new("m").weak());
        });
    };
    row(ui, tr("Levels"), &mut |ui| stepper(ui, f, "building:levels", out, &set));
    let estimate = f.estimated_height.map(|h| format!("≈ {h:.0}"));
    row(ui, tr("Height"), &mut |ui| meters(ui, "height", estimate.as_deref(), out));
    row(ui, tr("Below ground"), &mut |ui| stepper(ui, f, "building:levels:underground", out, &set));
    row(ui, tr("Roof"), &mut |ui| roof_picker(ui, f, out, &set));
    if sloped || f.value("roof:levels").is_some() || f.value("roof:height").is_some() || f.value("roof:angle").is_some() {
        row(ui, tr("Roof levels"), &mut |ui| stepper(ui, f, "roof:levels", out, &set));
        row(ui, tr("Roof size"), &mut |ui| roof_size(ui, f, scope, out, &set));
    }
    if shape.is_some_and(has_ridge) || f.value("roof:direction").is_some() || f.value("roof:orientation").is_some() {
        row(ui, tr("Roof faces"), &mut |ui| direction(ui, f, out, &set));
        if f.value("roof:direction").is_none() {
            row(ui, tr("Ridge"), &mut |ui| {
                let mut across = f.value("roof:orientation") == Some("across");
                if crate::ui::either(ui, &mut across, tr("Along"), tr("Across")).on_hover_text(tr("The ridge along the building's long side, or across it")).changed() {
                    out.push(set("roof:orientation", across.then(|| "across".to_string())));
                }
            });
        }
    }
    if f.parts || f.value("building:min_level").is_some() || f.value("min_height").is_some() {
        row(ui, tr("Starts at level"), &mut |ui| stepper(ui, f, "building:min_level", out, &set));
        row(ui, tr("Starts at height"), &mut |ui| meters(ui, "min_height", None, out));
    }
    row(ui, tr("Wall color"), &mut |ui| swatches(ui, f, "building:colour", out, &set));
    row(ui, tr("Roof color"), &mut |ui| swatches(ui, f, "roof:colour", out, &set));
    row(ui, tr("Wall material"), &mut |ui| material(ui, f, "building:material", mapache_mod_buildings::WALL_MATERIALS, out, &set));
    row(ui, tr("Roof material"), &mut |ui| material(ui, f, "roof:material", mapache_mod_buildings::ROOF_MATERIALS, out, &set));
    drawing_helps(ui, f, cx);
}

fn drawing_helps(ui: &mut egui::Ui, f: &BuildingForm, cx: &mut PanelCx) {
    ui.add_space(crate::theme::space::S);
    ui.horizontal_wrapped(|ui| {
        if f.splittable {
            let id = cx.scope.with("building_split_parts");
            let mut parts: u32 = ui.data(|d| d.get_temp(id)).unwrap_or(3);
            let r = ui.button(icons::with("columns-3", &trf("Split into {n} houses", &[("n", &parts)]))).on_hover_text(tr("Equal houses along its long side, sharing their walls"));
            cx.offer(&r, ActionCall::new("tool.building_split_row", json!({ "parts": parts })));
            if ui.add(crate::theme::Number::new(&mut parts).range(2..=40).speed(0.1)).changed() {
                ui.data_mut(|d| d.insert_temp(id, parts));
            }
        }
        let r = ui.button(icons::with("align-horizontal-justify-center", tr("Square to the street"))).on_hover_text(tr("Turn it so its sides run along the nearest street"));
        cx.offer(&r, ActionCall::new("tool.building_align_street", json!({})));
    });
}

fn text(ui: &mut egui::Ui, f: &BuildingForm, key: &str, width: f32, hint: Option<&str>, out: &mut Vec<ActionCall>, set: &dyn Fn(&str, Option<String>) -> ActionCall) {
    let id = egui::Id::unique(("building_field", key));
    let shown = f.value(key).unwrap_or("").to_string();
    let hint = if f.mixed(key) { tr("mixed").to_string() } else { hint.unwrap_or("").to_string() };
    let typed = crate::theme::commit_field(ui, id, &shown, |ui, buf| ui.add(crate::ui::TextEdit::singleline(buf).id(id.with("edit")).desired_width(width).hint_text(hint)));
    if let Some(v) = typed.filter(|v| !(v.is_empty() && f.mixed(key))) {
        out.push(set(key, Some(v).filter(|v| !v.is_empty())));
    }
}

fn stepper(ui: &mut egui::Ui, f: &BuildingForm, key: &str, out: &mut Vec<ActionCall>, set: &dyn Fn(&str, Option<String>) -> ActionCall) {
    let n: Option<u32> = f.value(key).and_then(|v| v.trim().parse().ok());
    let mixed = f.mixed(key);
    match crate::ui::stepper(ui, !mixed && n.is_some_and(|n| n > 0), !mixed, |ui| text(ui, f, key, 40.0, None, out, set)) {
        -1 => out.push(set(key, Some((n.unwrap_or(1) - 1).to_string()))),
        1 => out.push(set(key, Some(n.map_or(1, |n| n + 1).to_string()))),
        _ => {}
    }
}

fn roof_picker(ui: &mut egui::Ui, f: &BuildingForm, out: &mut Vec<ActionCall>, set: &dyn Fn(&str, Option<String>) -> ActionCall) {
    let current = f.value("roof:shape");
    let mut at = 0;
    for &(group, n) in mapache_mod_buildings::ROOF_GROUPS {
        let shapes = &mapache_mod_buildings::ROOF_SHAPES[at..at + n];
        at += n;
        ui.label(crate::theme::hint(group_name(group)));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = Vec2::splat(crate::theme::space::XS);
            for &shape in shapes {
                let on = current == Some(shape);
                let (rect, r) = ui.allocate_exact_size(Vec2::new(34.0, 30.0), Sense::click());
                let v = ui.visuals();
                let bg = if on { v.selection.bg_fill } else if r.hovered() { v.widgets.hovered.weak_bg_fill } else { v.widgets.inactive.weak_bg_fill };
                ui.painter().rect_filled(rect, 4.0, bg);
                let ink = if on { v.selection.stroke.color } else { v.text_color() };
                let body = egui::Rect::from_min_max(pos2(rect.left() + 6.0, rect.top() + 18.0), pos2(rect.right() - 6.0, rect.bottom() - 4.0));
                ui.painter().rect_stroke(body, 0.0, Stroke::new(1.2, ink), egui::StrokeKind::Middle);
                ui.painter().add(Shape::line(roof_points(shape, body.left(), body.right(), body.top(), body.top() - 13.0), Stroke::new(1.3, ink)));
                let r = r.on_hover_text(shape_name(shape));
                if r.clicked() {
                    out.push(set("roof:shape", if on { None } else { Some(shape.to_string()) }));
                }
            }
        });
    }
    ui.horizontal(|ui| {
        if let Some(other) = current.filter(|c| !mapache_mod_buildings::ROOF_SHAPES.contains(c)) {
            ui.label(RichText::new(other).monospace().weak());
        }
        if f.mixed("roof:shape") {
            ui.label(crate::theme::hint(tr("mixed")));
        }
    });
}

fn roof_size(ui: &mut egui::Ui, f: &BuildingForm, scope: egui::Id, out: &mut Vec<ActionCall>, set: &dyn Fn(&str, Option<String>) -> ActionCall) {
    let id = scope.with("building_roof_by_angle");
    let (angle, height) = (f.value("roof:angle").is_some(), f.value("roof:height").is_some());
    let mut by_angle: bool = if height { false } else if angle { true } else { ui.data(|d| d.get_temp(id)).unwrap_or(false) };
    ui.horizontal(|ui| {
        if crate::ui::either(ui, &mut by_angle, tr("Height"), tr("Angle")).changed() {
            ui.data_mut(|d| d.insert_temp(id, by_angle));
            let other = if by_angle { "roof:height" } else { "roof:angle" };
            if f.value(other).is_some() {
                out.push(set(other, None));
            }
        }
    });
    ui.horizontal(|ui| {
        let (key, other, unit) = if by_angle { ("roof:angle", "roof:height", "°") } else { ("roof:height", "roof:angle", "m") };
        let before = out.len();
        text(ui, f, key, 60.0, None, out, set);
        if out.len() > before && f.value(other).is_some() {
            out.push(set(other, None));
        }
        ui.label(RichText::new(unit).weak());
    });
}

fn direction(ui: &mut egui::Ui, f: &BuildingForm, out: &mut Vec<ActionCall>, set: &dyn Fn(&str, Option<String>) -> ActionCall) {
    let current = f.value("roof:direction").and_then(mapache_mod_buildings::direction);
    ui.horizontal(|ui| {
        let size = 34.0;
        let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click_and_drag());
        let c = rect.center();
        let radius = size / 2.0 - 2.0;
        let step = if ui.input(|i| i.modifiers.shift) { 5.0 } else { 15.0 };
        let pointed = r.interact_pointer_pos().map(|p| {
            let d = p - c;
            ((d.x.atan2(-d.y).to_degrees() as f64).rem_euclid(360.0) / step).round() * step % 360.0
        });
        let pressed = r.dragged() || r.is_pointer_button_down_on();
        let shown = if pressed { pointed.or(current) } else { current };
        let v = ui.visuals();
        let hot = r.hovered() || r.dragged();
        p_circle(ui, c, radius, if hot { v.widgets.hovered.weak_bg_fill } else { v.widgets.inactive.weak_bg_fill }, if hot { v.strong_text_color() } else { v.weak_text_color() });
        let weak = v.weak_text_color();
        ui.painter().text(c + Vec2::new(0.0, -radius + 5.0), egui::Align2::CENTER_CENTER, "N", egui::FontId::proportional(crate::theme::size::SMALL - 3.0), weak);
        if let Some(deg) = shown {
            let a = (deg as f32).to_radians();
            let dir = Vec2::new(a.sin(), -a.cos());
            ui.painter().arrow(c - dir * (radius * 0.55), dir * (radius * 1.2), Stroke::new(2.0, crate::ui::indicator(ui)));
        }
        if (r.drag_stopped() || r.clicked())
            && let Some(deg) = pointed.filter(|d| Some(*d) != current)
        {
            out.push(set("roof:direction", Some(format!("{}", deg as i64))));
        }
        r.on_hover_text(crate::i18n::trf("Where the roof's main slope faces. Click or drag ({shift} for small steps)", &[("shift", &crate::icons::shortcut("Shift"))]));
        text(ui, f, "roof:direction", 46.0, Some("—"), out, set);
        if current.is_some()
            && crate::theme::icon_button(ui, "x").on_hover_text(tr("Remove the direction (the ridge goes along the long side)")).clicked()
        {
            out.push(set("roof:direction", None));
        }
    });
}

fn p_circle(ui: &egui::Ui, c: Pos2, r: f32, fill: Color32, ring: Color32) {
    ui.painter().circle(c, r, fill, Stroke::new(1.0, ring));
}

fn roof_points(shape: &str, l: f32, r: f32, base: f32, top: f32) -> Vec<Pos2> {
    let w = r - l;
    let mid = (l + r) / 2.0;
    match shape {
        "skillion" => vec![pos2(l, top), pos2(r, base)],
        "gabled" | "pyramidal" => vec![pos2(l, base), pos2(mid, top), pos2(r, base)],
        "hipped" => vec![pos2(l, base), pos2(l + w * 0.3, top), pos2(r - w * 0.3, top), pos2(r, base)],
        "half-hipped" => vec![pos2(l, base), pos2(l + w * 0.15, base - (base - top) * 0.5), pos2(mid, top), pos2(r - w * 0.15, base - (base - top) * 0.5), pos2(r, base)],
        "gambrel" => vec![pos2(l, base), pos2(l + w * 0.12, base - (base - top) * 0.6), pos2(mid, top), pos2(r - w * 0.12, base - (base - top) * 0.6), pos2(r, base)],
        "mansard" => vec![pos2(l, base), pos2(l + w * 0.1, top + (base - top) * 0.2), pos2(r - w * 0.1, top + (base - top) * 0.2), pos2(r, base)],
        "saltbox" | "gabled_height_moved" => vec![pos2(l, base), pos2(l + w * 0.7, top), pos2(r, base)],
        "side_hipped" => vec![pos2(l, base), pos2(l, top), pos2(r - w * 0.3, top), pos2(r, base)],
        "side_half-hipped" => vec![pos2(l, base), pos2(l, top), pos2(r - w * 0.25, top), pos2(r, base - (base - top) * 0.5), pos2(r, base)],
        "hipped-and-gabled" => vec![pos2(l, base), pos2(l + w * 0.22, base - (base - top) * 0.5), pos2(l + w * 0.22, top), pos2(r - w * 0.22, top), pos2(r - w * 0.22, base - (base - top) * 0.5), pos2(r, base)],
        "crosspitched" => vec![pos2(l, base), pos2(l + w * 0.25, top), pos2(mid, base - (base - top) * 0.45), pos2(r - w * 0.25, top), pos2(r, base)],
        "butterfly" => vec![pos2(l, top), pos2(mid, base), pos2(r, top)],
        "sawtooth" => vec![pos2(l, base), pos2(l + w / 3.0, top), pos2(l + w / 3.0, base), pos2(l + 2.0 * w / 3.0, top), pos2(l + 2.0 * w / 3.0, base), pos2(r, top), pos2(r, base)],
        "cone" => vec![pos2(l + w * 0.15, base), pos2(mid, top), pos2(r - w * 0.15, base)],
        "bellcast_gable" | "concave" => (0..=12)
            .map(|i| {
                let x = l + w * i as f32 / 12.0;
                let t = 1.0 - ((x - mid) / (w / 2.0)).abs();
                let up = if shape == "concave" { t.powf(1.8) } else { 0.3 * t + 0.7 * t * t };
                pos2(x, base - (base - top) * up)
            })
            .collect(),
        "onion" => {
            const ONION: [(f32, f32); 10] = [(1.0, 0.0), (1.12, 0.1), (1.2, 0.22), (1.16, 0.34), (1.0, 0.46), (0.72, 0.58), (0.45, 0.7), (0.22, 0.82), (0.08, 0.92), (0.0, 1.0)];
            let rx = w * 0.32;
            let side = |k: f32, z: f32, s: f32| pos2(mid + s * rx * k, base - (base - top) * z);
            ONION.iter().map(|&(k, z)| side(k, z, -1.0)).chain(ONION.iter().rev().skip(1).map(|&(k, z)| side(k, z, 1.0))).collect()
        }
        "dome" | "round" => (0..=12)
            .map(|i| {
                let a = std::f32::consts::PI * i as f32 / 12.0;
                let rx = if shape == "dome" { w * 0.4 } else { w / 2.0 };
                pos2(mid - rx * a.cos(), base - (base - top) * a.sin())
            })
            .collect(),
        _ => vec![pos2(l, base), pos2(r, base)],
    }
}

fn swatches(ui: &mut egui::Ui, f: &BuildingForm, key: &str, out: &mut Vec<ActionCall>, set: &dyn Fn(&str, Option<String>) -> ActionCall) {
    let current = f.value(key);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(crate::theme::space::XS);
        for &name in SWATCHES {
            let on = current.is_some_and(|c| c == name || (name == "grey" && c == "gray"));
            let (rect, r) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
            ui.painter().circle_filled(rect.center(), 7.0, colour(Some(name)).unwrap_or(Color32::GRAY));
            let hot = r.hovered();
            let ring = if on { crate::ui::indicator(ui) } else if hot { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color().gamma_multiply(0.6) };
            ui.painter().circle_stroke(rect.center(), if on || hot { 8.5 } else { 7.0 }, Stroke::new(if on || hot { 2.0 } else { 1.0 }, ring));
            if r.on_hover_text(label(name)).clicked() {
                out.push(set(key, if on { None } else { Some(name.to_string()) }));
            }
        }
        text(ui, f, key, 70.0, Some("#rrggbb"), out, set);
    });
}

fn material(ui: &mut egui::Ui, f: &BuildingForm, key: &str, options: &[&str], out: &mut Vec<ActionCall>, set: &dyn Fn(&str, Option<String>) -> ActionCall) {
    let names: Vec<(&str, egui::WidgetText)> = options.iter().map(|&m| (m, label(m).into())).collect();
    if let Some(pick) = crate::ui::ValueCombo::new(("building_material", key), f.value(key)).blank().mixed(f.mixed(key)).show(ui, &names) {
        out.push(set(key, pick));
    }
}

fn side_view(ui: &mut egui::Ui, f: &BuildingForm, out: &mut Vec<ActionCall>) {
    let w = ui.available_width();
    let h = 110.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let p = ui.painter_at(rect);
    let v = ui.visuals();
    let ink = v.text_color().gamma_multiply(0.8);
    let weak = v.weak_text_color();
    let small = egui::FontId::proportional(crate::theme::size::SMALL);
    let num = |k: &str| f.value(k).and_then(mapache_mod_buildings::meters).filter(|x| x.is_finite() && *x < 10_000.0);
    let shape = f.value("roof:shape").unwrap_or("flat");
    let [base, eaves, top] = f.drawn.unwrap_or_else(|| {
        let levels = num("building:levels").unwrap_or(1.0);
        let top = num("height").or(f.estimated_height).unwrap_or(levels * 3.0);
        let roof = if shape == "flat" { 0.0 } else { num("roof:height").unwrap_or(3.0).min(top * 0.6) };
        let base = num("min_height").unwrap_or(num("building:min_level").unwrap_or(0.0) * 3.0);
        [base, top - roof, top]
    });
    let drag = current_drag(ui, f);
    let (mut base, mut eaves, mut top) = (base, eaves, top);
    if let Some(d) = drag {
        let m = d.value(ui);
        match d.which {
            Handle::Top => {
                let roof = top - eaves;
                top = m.max(base + 0.5);
                eaves = (top - roof).max(base);
            }
            Handle::Eaves => eaves = m.clamp(base, top),
            Handle::Base => base = m.clamp(0.0, (eaves - 0.5).max(0.0)),
        }
    }
    let under = num("building:levels:underground").filter(|u| *u >= 1.0).unwrap_or(0.0);
    let room = if under > 0.0 { 24.0 } else { 0.0 };
    let highest = top.max(f.host.map_or(0.0, |h| h[2])).max(3.0) as f32;
    let (k, ground) = drag.map_or(((h - 26.0 - room) / highest, rect.bottom() - 10.0 - room), |d| (d.k, d.ground));
    let y = |m: f64| ground - m as f32 * k;
    let bw = (w * 0.3).clamp(60.0, 130.0);
    let (l, r) = (rect.center().x - bw / 2.0, rect.center().x + bw / 2.0);
    if under > 0.0 {
        let deep = (under as f32 * 3.0 * k).min(room + 4.0);
        let body = egui::Rect::from_min_max(pos2(l, ground), pos2(r, ground + deep));
        p.rect_filled(body, 1.0, weak.gamma_multiply(0.15));
        let dash = Shape::dashed_line(&[body.left_top(), body.left_bottom(), body.right_bottom(), body.right_top()], Stroke::new(1.0, weak), 3.0, 2.0);
        p.extend(dash);
        let t = crate::i18n::trn("{n} level below ground", "{n} levels below ground", under as usize);
        p.text(pos2(l - 8.0, ground + deep / 2.0), egui::Align2::RIGHT_CENTER, t, small.clone(), weak);
    }
    p.line_segment([pos2(rect.left() + 8.0, ground), pos2(rect.right() - 8.0, ground)], Stroke::new(1.0, weak));
    if let Some([hb, he, ht]) = f.host {
        let hw = bw * 1.7;
        let (hl, hr) = (rect.center().x - hw / 2.0, rect.center().x + hw / 2.0);
        let body = egui::Rect::from_min_max(pos2(hl, y(he)), pos2(hr, y(hb)));
        p.rect_filled(body, 1.0, weak.gamma_multiply(0.18));
        p.rect_stroke(body, 1.0, Stroke::new(1.0, weak.gamma_multiply(0.7)), egui::StrokeKind::Middle);
        if ht > he + 0.1 {
            p.line_segment([pos2(hl, y(he)), pos2(hr, y(he))], Stroke::new(1.0, weak.gamma_multiply(0.7)));
        }
    }
    let wall = colour(f.value("building:colour")).unwrap_or(v.widgets.inactive.weak_bg_fill);
    let flat = top - base < 0.05;
    if flat {
        p.line_segment([pos2(l, ground - 1.0), pos2(r, ground - 1.0)], Stroke::new(3.0, ink));
        p.text(pos2(rect.center().x, ground - 14.0), egui::Align2::CENTER_CENTER, tr("No height, so drawn flat in 3D"), small.clone(), weak);
        handles(ui, f, (l, r), (k, ground), [base, eaves, top], out);
        return;
    }
    if !f.roof_only && eaves > base + 0.05 {
        let body = egui::Rect::from_min_max(pos2(l, y(eaves)), pos2(r, y(base)));
        p.rect_filled(body, 1.0, wall);
        p.rect_stroke(body, 1.0, Stroke::new(1.2, ink), egui::StrokeKind::Middle);
        let floors = num("building:levels").unwrap_or(0.0) - num("building:min_level").unwrap_or(0.0);
        if (1.0..=40.0).contains(&floors) {
            let n = floors as usize;
            for i in 1..n {
                let fy = y(base) - (y(base) - y(eaves)) * i as f32 / n as f32;
                p.line_segment([pos2(l, fy), pos2(r, fy)], Stroke::new(0.8, ink.gamma_multiply(0.5)));
            }
            let t = crate::i18n::trn("{n} level", "{n} levels", n);
            p.text(pos2(l - 8.0, (y(base) + y(eaves)) / 2.0), egui::Align2::RIGHT_CENTER, t, small.clone(), weak);
        }
    }
    if top > eaves + 0.05 {
        let pts = roof_points(shape, l, r, y(eaves), y(top));
        let fill = colour(f.value("roof:colour")).unwrap_or(v.widgets.inactive.bg_fill);
        let eave = y(eaves);
        for s in pts.windows(2) {
            let quad = vec![s[0], s[1], pos2(s[1].x, eave), pos2(s[0].x, eave)];
            p.add(Shape::convex_polygon(quad, fill, Stroke::NONE));
        }
        p.add(Shape::line(pts, Stroke::new(1.5, ink)));
        if f.roof_only {
            p.line_segment([pos2(l, y(eaves)), pos2(r, y(eaves))], Stroke::new(1.0, ink.gamma_multiply(0.6)));
        }
    } else if !f.roof_only {
        p.line_segment([pos2(l, y(top)), pos2(r, y(top))], Stroke::new(1.5, ink));
    }
    let x = (r + 12.0 + if f.host.is_some() { bw * 0.35 } else { 0.0 }).min(rect.right() - 80.0);
    p.line_segment([pos2(x, ground), pos2(x, y(top))], Stroke::new(1.0, weak));
    for m in [0.0, top] {
        p.line_segment([pos2(x - 3.0, y(m)), pos2(x + 3.0, y(m))], Stroke::new(1.0, weak));
    }
    let measured = f.value("height").is_some() || f.drawn.is_some() && f.estimated_height.is_none();
    let text = if measured { format!("{top:.1} m") } else { format!("≈ {top:.0} m") };
    p.text(pos2(x + 6.0, y(top)), egui::Align2::LEFT_CENTER, text, small.clone(), v.text_color());
    if base > 0.05 {
        p.line_segment([pos2(x - 3.0, y(base)), pos2(x + 3.0, y(base))], Stroke::new(1.0, weak));
        p.text(pos2(x + 6.0, y(base)), egui::Align2::LEFT_CENTER, trf("from {m} m", &[("m", &format!("{base:.1}"))]), small, weak);
    }
    handles(ui, f, (l, r), (k, ground), [base, eaves, top], out);
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Handle {
    Top,
    Eaves,
    Base,
}

#[derive(Clone, Copy)]
struct Drag {
    which: Handle,
    from: f64,
    k: f32,
    ground: f32,
    moved: f32,
    owner: [f64; 3],
}

impl Drag {
    fn value(&self, ui: &egui::Ui) -> f64 {
        let step = if ui.input(|i| i.modifiers.shift) { 0.1 } else { 0.5 };
        self.from + ((-(self.moved / self.k) as f64) / step).round() * step
    }
}

fn drag_id() -> egui::Id {
    egui::Id::unique("building_side_drag")
}

fn current_drag(ui: &egui::Ui, f: &BuildingForm) -> Option<Drag> {
    let d: Drag = ui.data(|m| m.get_temp(drag_id()))?;
    (Some(d.owner) == f.drawn).then_some(d)
}

fn handles(ui: &mut egui::Ui, f: &BuildingForm, (l, r): (f32, f32), (k, ground): (f32, f32), [base, eaves, top]: [f64; 3], out: &mut Vec<ActionCall>) {
    let Some(owner) = f.drawn else { return };
    let fmt = |v: f64| format!("{}", (v * 10.0).round() / 10.0);
    let going = current_drag(ui, f);
    let mut list = vec![(Handle::Top, top, crate::i18n::trf("Drag to change its height ({shift} for finer steps)", &[("shift", &crate::icons::shortcut("Shift"))]))];
    let flat = top - base < 0.05;
    if going.is_some_and(|d| d.which == Handle::Eaves) || (!flat && !f.roof_only && top > eaves + 0.05) {
        list.push((Handle::Eaves, eaves, crate::i18n::trf("Drag to change the roof's height ({shift} for finer steps)", &[("shift", &crate::icons::shortcut("Shift"))])));
    }
    if going.is_some_and(|d| d.which == Handle::Base) || (!flat && (f.parts || base > 0.05)) {
        list.push((Handle::Base, base, crate::i18n::trf("Drag to change where it starts (finer with {shift})", &[("shift", &crate::icons::shortcut("Shift"))])));
    }
    for (which, value, tip) in list {
        let yy = ground - value as f32 * k;
        let band = egui::Rect::from_min_max(pos2(l - 4.0, yy - 4.0), pos2(r + 4.0, yy + 4.0));
        let resp = ui.interact(band, drag_id().with(which as u8), Sense::drag());
        let mut drag = current_drag(ui, f);
        if resp.drag_started() {
            drag = Some(Drag { which, from: value, k, ground, moved: 0.0, owner });
        }
        let mine = drag.filter(|d| d.which == which);
        if let Some(mut d) = mine {
            if resp.dragged() {
                d.moved += resp.drag_delta().y;
                ui.data_mut(|m| m.insert_temp(drag_id(), d));
                ui.ctx().request_repaint();
            }
            if resp.drag_stopped() {
                ui.data_mut(|m| m.remove::<Drag>(drag_id()));
                let m = d.value(ui);
                let mut tags = serde_json::Map::new();
                if (m - d.from).abs() > 1e-9 {
                    match which {
                        Handle::Top => {
                            tags.insert("height".into(), fmt(m.max(base + 0.5)).into());
                        }
                        Handle::Eaves => {
                            tags.insert("roof:height".into(), fmt((top - m.clamp(base, top)).max(0.0)).into());
                            if f.value("roof:angle").is_some() {
                                tags.insert("roof:angle".into(), serde_json::Value::Null);
                            }
                        }
                        Handle::Base => {
                            tags.insert("min_height".into(), fmt(m.clamp(0.0, (eaves - 0.5).max(0.0))).into());
                            if f.value("building:min_level").is_some() {
                                tags.insert("building:min_level".into(), serde_json::Value::Null);
                            }
                        }
                    }
                }
                if !tags.is_empty() {
                    out.push(ActionCall::new("edit.set_tags", json!({ "tags": tags })));
                }
            }
        }
        if resp.hovered() || mine.is_some() {
            let c = crate::theme::emphasis(ui);
            ui.painter().line_segment([pos2(l - 3.0, yy), pos2(r + 3.0, yy)], Stroke::new(2.0, c));
            for x in [l - 3.0, r + 3.0] {
                ui.painter().circle_filled(pos2(x, yy), 3.0, c);
            }
            let text = if mine.is_some() { format!("{value:.1} m") } else { tip.to_string() };
            resp.on_hover_text_at_pointer(text);
        }
    }
    if current_drag(ui, f).is_some() && !ui.input(|i| i.pointer.any_down() || i.pointer.any_released()) {
        ui.data_mut(|m| m.remove::<Drag>(drag_id()));
    }
}
