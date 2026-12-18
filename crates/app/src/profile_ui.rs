use crate::props::PanelCx;
use eframe::egui::{self, Color32, Sense, Stroke, Vec2};
use mapache_editor::module::{StreetProfile, StreetSide};
use mapache_editor::ActionCall;
use serde_json::json;

use crate::i18n::{tr, trf};
use crate::icons;
use crate::sidewalk_diagram::Focus;

fn surface_label(s: &str) -> String {
    tr(&s.replace([':', '_'], " ")).to_string()
}

use crate::theme::rgb;

fn separate(ui: &mut egui::Ui, ids: &[String], ds: &mapache_core::DataSet, onto: bool, out: &mut Vec<ActionCall>, hover: &mut Vec<mapache_core::Prim>) {
    for id in ids {
        let Some(w) = id.parse().ok().and_then(|i| ds.find(i)) else { continue };
        let expected = if onto { crate::ontology_ui::expected(ds, w) } else { Vec::new() };
        let mut issues = Vec::new();
        mapache_mod_sidewalks::checks::check(ds, w, &mut issues);
        issues.retain(|i| mapache_validator::is_enabled(i.code));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
            let r = ui.button(icons::with("footprints", &trf("Sidewalk {id}", &[("id", id)]))).on_hover_text(tr("Select it"));
            if r.hovered() {
                *hover = vec![w];
            }
            if r.clicked() {
                out.push(crate::map::select(ds, &[w]));
            }
            if onto && expected.is_empty() && issues.is_empty() {
                ui.label(crate::theme::hint(tr("The packs expect nothing more of it")));
            }
        });
        for i in &issues {
            let (icon, color) = crate::theme::severity(ui, i.severity);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = crate::theme::space::XS;
                ui.label(egui::RichText::new(icons::icon(icon)).color(color));
                ui.label(crate::theme::hint(crate::i18n::tr_msg(&i.message)));
            });
        }
        for (pack, what) in &expected {
            ui.label(crate::theme::hint(trf("{pack} expects: {what}", &[("pack", pack), ("what", &what.join(", "))])));
        }
    }
}

fn pick_key(p: &StreetProfile) -> egui::Id {
    egui::Id::unique(("street_profile_side", p.way.as_str()))
}

pub fn show(ui: &mut egui::Ui, p: &StreetProfile, ds: &mapache_core::DataSet, onto: bool, cx: &mut PanelCx) {
    let (out, hover, preview) = (&mut *cx.out, &mut *cx.hover, &mut *cx.preview);
    let key = pick_key(p);
    let mut pick: usize = ui.data(|d| d.get_temp(key)).unwrap_or(2);
    let call = |side: &str, k: &str, v: Option<&str>| ActionCall::new(&p.action, json!({ "way": p.way, "side": side, "key": k, "value": v }));

    ui.label(crate::theme::hint(tr("As seen along the way (its arrows on the map). Click a side, or the road for both.")));
    let w = ui.available_width();
    let h = 78.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);
    let side_w = (w * 0.24).floor();
    let kerb = 3.0;
    let left = egui::Rect::from_min_size(rect.min, Vec2::new(side_w, h));
    let right = egui::Rect::from_min_size(egui::pos2(rect.right() - side_w, rect.top()), Vec2::new(side_w, h));
    let road = egui::Rect::from_min_max(egui::pos2(left.right() + kerb, rect.top()), egui::pos2(right.left() - kerb, rect.bottom()));
    let sel = crate::theme::emphasis(ui);
    let small = egui::FontId::proportional(crate::theme::size::SMALL);
    let icon_font = egui::FontId::proportional(14.0);
    let road_resp = ui.interact(road, ui.scope_id().with("road"), Sense::click()).on_hover_text(tr("Both sides"));
    painter.rect_filled(road, 2.0, crate::ui::diagram::asphalt(ui));
    let lanes = p.lanes.unwrap_or(if p.oneway == 0 { 2 } else { 1 }).clamp(1, 6);
    for i in 1..lanes {
        let x = road.left() + road.width() * i as f32 / lanes as f32;
        let dashes = egui::Shape::dashed_line(&[egui::pos2(x, road.top() + 4.0), egui::pos2(x, road.bottom() - 4.0)], Stroke::new(1.5, Color32::from_gray(210)), 7.0, 6.0);
        painter.extend(dashes);
    }
    let arrow = |x: f32, up: bool| {
        let name = if up { "arrow-up" } else { "arrow-down" };
        painter.text(egui::pos2(x, road.center().y - 8.0), egui::Align2::CENTER_CENTER, icons::icon(name), icon_font.clone(), Color32::from_gray(225));
    };
    match p.oneway {
        1 => arrow(road.center().x, true),
        -1 => arrow(road.center().x, false),
        _ => {
            arrow(road.left() + road.width() * 0.25, false);
            arrow(road.left() + road.width() * 0.75, true);
        }
    }
    let name = crate::theme::ellipsize(&p.label, 26);
    painter.text(egui::pos2(road.center().x, road.bottom() - 14.0), egui::Align2::CENTER_CENTER, name, small.clone(), Color32::from_gray(225));
    if pick == 2 || road_resp.hovered() {
        painter.rect_stroke(road, 2.0, Stroke::new(if pick == 2 { 2.0 } else { 1.0 }, crate::ui::diagram::selection_on_dark()), egui::StrokeKind::Inside);
    }
    if road_resp.clicked() {
        pick = 2;
    }
    for x in [left.right() + kerb / 2.0, right.left() - kerb / 2.0] {
        painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], Stroke::new(kerb, crate::ui::diagram::curb(ui)));
    }
    for (i, r) in [(0usize, left), (1usize, right)] {
        let s = &p.sides[i];
        let resp = ui.interact(r, ui.scope_id().with(("side", i)), Sense::click()).on_hover_text(if i == 0 { tr("Left side") } else { tr("Right side") });
        let weak = ui.visuals().weak_text_color();
        let mut side_sel = sel;
        match s.presence.as_str() {
            "yes" => {
                let c = rgb(mapache_mod_sidewalks::surface_color(s.surface.as_deref()));
                let fill = c.gamma_multiply(0.85);
                let ink = crate::theme::ink_on(fill);
                side_sel = ink;
                painter.rect_filled(r, 2.0, fill);
                let text = s.surface.as_deref().map(surface_label).unwrap_or_else(|| tr("sidewalk").to_string());
                let w_txt = s.width.as_deref().map(|w| format!("\n{w} m")).unwrap_or_default();
                let mut job = egui::text::LayoutJob::simple(format!("{text}{w_txt}"), small.clone(), ink, r.width() - 8.0);
                job.halign = egui::Align::Center;
                let g = painter.layout_job(job);
                painter.galley(egui::pos2(r.center().x, r.center().y - g.size().y / 2.0), g, ink);
            }
            "no" => {
                painter.rect_filled(r, 2.0, ui.visuals().extreme_bg_color);
                painter.text(r.center(), egui::Align2::CENTER_CENTER, format!("{}\n{}", icons::icon("x"), tr("none")), small.clone(), weak);
            }
            "separate" => {
                painter.rect_filled(r, 2.0, ui.visuals().extreme_bg_color);
                let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()].map(|q| q + (r.center() - q) * 0.12);
                painter.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.5, weak), 5.0, 4.0));
                painter.text(r.center(), egui::Align2::CENTER_CENTER, format!("{}\n{}", icons::icon("split"), tr("separate")), small.clone(), weak);
            }
            _ => {
                painter.rect(r, 2.0, ui.visuals().faint_bg_color, ui.visuals().widgets.noninteractive.bg_stroke, egui::StrokeKind::Inside);
                painter.text(r.center(), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(18.0), weak);
            }
        }
        if pick == i || resp.hovered() {
            painter.rect_stroke(r, 2.0, Stroke::new(if pick == i { 2.0 } else { 1.0 }, side_sel), egui::StrokeKind::Inside);
        }
        if resp.clicked() {
            pick = i;
        }
    }
    ui.data_mut(|d| d.insert_temp(key, pick));

    let side_name = ["left", "right", "both"][pick];
    let shown: StreetSide = match pick {
        0 | 1 => p.sides[pick].clone(),
        _ => {
            let [a, b] = [&p.sides[0], &p.sides[1]];
            let same = |x: &Option<String>, y: &Option<String>| if x == y { x.clone() } else { None };
            StreetSide {
                presence: if a.presence == b.presence { a.presence.clone() } else { "mixed".into() },
                surface: same(&a.surface, &b.surface),
                width: same(&a.width, &b.width),
                smoothness: same(&a.smoothness, &b.smoothness),
                separate_nearby: a.separate_nearby && b.separate_nearby,
                separate: a.separate.iter().chain(&b.separate).cloned().collect(),
            }
        }
    };
    ui.add_space(crate::theme::space::S);
    ui.label(crate::theme::strong(
        match pick {
            0 => tr("Left side"),
            1 => tr("Right side"),
            _ => tr("Both sides"),
        },
        crate::theme::size::SECTION,
    ));
    if let Some(v) = crate::ui::segmented_pick(ui, shown.presence.as_str(), &[("", tr("Unknown")), ("no", tr("None")), ("yes", tr("Sidewalk")), ("separate", tr("Drawn apart"))]) {
        out.push(call(side_name, "presence", (!v.is_empty()).then_some(v)));
    }
    if shown.presence != "separate" && (pick < 2 && p.sides[pick].separate_nearby || pick == 2 && shown.separate_nearby) {
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::theme::hint(icons::with("info", tr("A sidewalk drawn as its own way runs along here"))));
            if ui.button(tr("Mark as drawn apart")).clicked() {
                out.push(call(side_name, "presence", Some("separate")));
            }
        });
        separate(ui, &shown.separate, ds, onto, out, hover);
    }
    if shown.presence == "separate" {
        ui.label(crate::theme::hint(tr("Its surface, width and state go on the sidewalk's own way.")));
        separate(ui, &shown.separate, ds, onto, out, hover);
        return;
    }
    if shown.presence == "no" {
        return;
    }
    let label_w = label_width(ui, [tr("Surface"), tr("Width"), tr("State")]);
    crate::ui::FormGrid::new(("sidewalk_attrs", p.way.as_str(), pick)).tight().label_width(label_w).show(ui, |ui| {
        let swatch = |ui: &egui::Ui, s: &str, c: [u8; 3]| {
            let mut job = egui::text::LayoutJob::default();
            let font = egui::FontId::proportional(crate::theme::size::BODY);
            job.append("■ ", 0.0, egui::TextFormat { font_id: font.clone(), color: rgb(c), ..Default::default() });
            job.append(&surface_label(s), 0.0, egui::TextFormat { font_id: font, color: ui.visuals().text_color(), ..Default::default() });
            job
        };
        ui.label(crate::ui::field_label(tr("Surface")));
        let surfaces: Vec<(&str, egui::WidgetText)> = mapache_mod_sidewalks::SURFACES.iter().map(|(s, c)| (*s, swatch(ui, s, *c).into())).collect();
        if let Some(v) = crate::ui::ValueCombo::new(("surface", p.way.as_str(), pick), shown.surface.as_deref()).blank().show(ui, &surfaces) {
            out.push(call(side_name, "surface", v.as_deref()));
        }
        ui.end_row();
        ui.label(crate::ui::field_label(tr("Width")));
        ui.horizontal(|ui| {
            let buf_key = egui::Id::unique(("street_profile_width", p.way.as_str(), pick));
            let now = shown.width.clone().unwrap_or_default();
            if let Some(v) = crate::theme::commit_field(ui, buf_key, &now, |ui, buf| ui.add_sized([METERS_W, crate::theme::ROW], crate::ui::TextEdit::singleline(buf).hint_text("m"))) {
                out.push(call(side_name, "width", Some(v.as_str()).filter(|b| !b.is_empty())));
            }
            ui.label("m");
        });
        ui.end_row();
        ui.label(crate::ui::field_label(tr("State")));
        let states: Vec<(&str, egui::WidgetText)> = mapache_mod_sidewalks::SMOOTHNESS.iter().map(|s| (*s, tr(&s.replace('_', " ")).into())).collect();
        if let Some(v) = crate::ui::ValueCombo::new(("smoothness", p.way.as_str(), pick), shown.smoothness.as_deref()).blank().show(ui, &states) {
            out.push(call(side_name, "smoothness", v.as_deref()));
        }
        ui.end_row();
    });
    if pick == 2 && shown.presence == "mixed" {
        ui.label(crate::theme::hint(trf("The sides differ, so changes here apply to {both}.", &[("both", &tr("both"))])));
    }
    ui.add_space(crate::theme::space::XS);
    ui.separator();
    let dist_key = egui::Id::unique(("street_profile_offset", p.way.as_str()));
    let mut dist: f32 = ui.data(|d| d.get_temp(dist_key)).unwrap_or(p.default_offset);
    let mut with_crossings: bool = crate::theme::pref("sidewalks.draw.crossings").unwrap_or(true);
    let mut c: GenerateChoices = crate::theme::pref(GENERATE_KEY).unwrap_or_default();
    let b = ui
        .add_sized([ui.available_width(), crate::theme::ROW + crate::theme::space::S], egui::Button::new(icons::with("pen-line", tr("Create sidewalk way"))))
        .on_hover_text(tr("A footway=sidewalk along this side, clear of the streets it meets and joined to crossings; the street gets sidewalk:<side>=separate"));
    let mut hot = b.hovered();
    crate::ui::fold(ui, "sidewalks.draw", tr("Options"), |ui| {
        let mut focus = Focus::None;
        let label_w = label_width(ui, [tr("Distance from street"), tr("Distance from buildings")]);
        crate::ui::FormGrid::new(("sidewalk_draw", p.way.as_str())).tight().label_width(label_w).show(ui, |ui| {
            let mut number = |ui: &mut egui::Ui, label: &str, tip: &str, v: &mut f32, default: f32, back: &str, range: std::ops::RangeInclusive<f32>, f: Focus| {
                if meters_cell(ui, label, tip, v, default, back, range) {
                    focus = f;
                    hot = true;
                }
            };
            number(ui, tr("Distance from street"), tr("From the street's axis to the sidewalk's (drag, or type)"), &mut dist, p.default_offset, tr("Back to half the street's width + 1.5 m"), 1.0..=40.0, Focus::Beyond);
            number(ui, tr("Distance from buildings"), tr("Where a building stands closer, the sidewalk moves toward the street"), &mut c.buildings, 0.5, &trf("Back to {v} m", &[("v", &"0.5")]), 0.0..=10.0, Focus::Buildings);
        });
        let cb = ui.checkbox(&mut with_crossings, tr("With crossings over the streets")).on_hover_text(tr("So its pieces join across those streets (their kind left to review)"));
        hot |= cb.hovered();
        ui.add_space(crate::theme::space::XS);
        let road = 2.0 * (p.default_offset - mapache_mod_sidewalks::draw::BEYOND_KERB as f32);
        crate::sidewalk_diagram::show(
            ui,
            &crate::sidewalk_diagram::Params {
                road,
                beyond: (dist - road / 2.0).max(0.3),
                buildings: c.buildings,
                corner: 0.0,
                setback: mapache_mod_sidewalks::crossings::SETBACK as f32,
                crossings: with_crossings,
                caption: trf("This street ({w} m) at a corner with one as wide. Dots are nodes and curbs are orange.", &[("w", &format!("{road:.1}"))]),
            },
            focus,
        );
    });
    crate::theme::set_pref(GENERATE_KEY, &c);
    ui.data_mut(|m| m.insert_temp(dist_key, dist));
    crate::theme::set_pref("sidewalks.draw.crossings", &with_crossings);
    let r = |v: f32| (v * 10.0).round() / 10.0;
    let call = ActionCall::new(
        "tool.sidewalk_draw",
        json!({ "way": p.way, "side": side_name, "offset": r(dist), "crossings": with_crossings, "building_clearance": r(c.buildings) }),
    );
    if hot {
        *preview = Some(call.clone());
    }
    if b.clicked() {
        out.push(call);
    }
}

const METERS_W: f32 = crate::ui::width::NUM_MD;

const GENERATE_KEY: &str = "sidewalks.generate";

#[derive(Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct GenerateChoices {
    beyond: f32,
    crossings: bool,
    unknown_draw: bool,
    buildings: f32,
}

impl Default for GenerateChoices {
    fn default() -> Self {
        GenerateChoices { beyond: 1.5, crossings: true, unknown_draw: true, buildings: 0.5 }
    }
}

fn label_width<'a>(ui: &egui::Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    labels
        .into_iter()
        .map(|t| egui::WidgetText::from(crate::ui::field_label(t)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Body).size().x)
        .fold(0.0, f32::max)
}

#[allow(clippy::too_many_arguments)]
fn meters_cell(ui: &mut egui::Ui, label: &str, tip: &str, v: &mut f32, default: f32, back: &str, range: std::ops::RangeInclusive<f32>) -> bool {
    ui.label(crate::ui::field_label(label));
    let on = ui
        .horizontal(|ui| {
            let d = ui.add_sized([METERS_W, crate::theme::ROW], crate::theme::Number::new(v).step(0.1).range(range).speed(0.1).fixed_decimals(1)).on_hover_text(tip);
            ui.label("m");
            let mut on = d.hovered() || d.dragged() || d.has_focus();
            if (*v - default).abs() > 0.05 {
                let b = ui.small_button(icons::icon("rotate-ccw")).on_hover_text(back);
                on |= b.hovered();
                if b.clicked() {
                    *v = default;
                }
            }
            on
        })
        .inner;
    ui.end_row();
    on
}

pub fn show_generate(ui: &mut egui::Ui, g: &mapache_editor::module::GenerateForm, cx: &mut PanelCx) {
    let out = &mut *cx.out;
    const KEY: &str = GENERATE_KEY;
    let mut c: GenerateChoices = crate::theme::pref(KEY).unwrap_or_default();
    let focus_key = egui::Id::unique("sidewalks_generate_focus");
    let shown_focus: Focus = ui.data(|d| d.get_temp(focus_key)).unwrap_or_default();
    let mut focus = Focus::None;
    let form = ui.scope(|ui| {
        ui.label(crate::theme::hint(tr("Sidewalks drawn apart along each selected street, on both sides, joined at the corners.")));
        let mut hot = false;
        let label_w = label_width(ui, [tr("Distance from curb"), tr("Distance from buildings"), tr("Sides with no sidewalk info")]);
        crate::ui::FormGrid::new("sidewalks_generate").tight().label_width(label_w).show(ui, |ui| {
            if meters_cell(ui, tr("Distance from curb"), tr("From each street's curb (half its width, from width, lanes or else its kind) to the sidewalk's axis"), &mut c.beyond, 1.5, &trf("Back to {v} m", &[("v", &"1.5")]), 0.3..=20.0) {
                focus = Focus::Beyond;
                hot = true;
            }
            if meters_cell(ui, tr("Distance from buildings"), tr("Where a building stands closer, the sidewalk moves toward the street"), &mut c.buildings, 0.5, &trf("Back to {v} m", &[("v", &"0.5")]), 0.0..=10.0) {
                focus = Focus::Buildings;
                hot = true;
            }
            ui.label(crate::theme::hint(tr("Sides with no sidewalk info")));
            hot |= crate::ui::either(ui, &mut c.unknown_draw, tr("Skip"), tr("Draw")).on_hover_text(tr("Skip draws only sides tagged as having one. Draw adds those with no info too.")).hovered();
            ui.end_row();
        });
        let cb = ui.checkbox(&mut c.crossings, tr("With crossings over the streets")).on_hover_text(tr("Over each street at its junctions (their kind left to review)"));
        if cb.hovered() {
            focus = Focus::Crossings;
            hot = true;
        }
        if g.drawn > 0 {
            ui.label(crate::theme::hint(crate::i18n::trn("{n} of them already has both sides drawn apart and is left as it is.", "{n} of them already have both sides drawn apart and are left as they are.", g.drawn)));
        }
        ui.add_space(crate::theme::space::XS);
        crate::sidewalk_diagram::show(
            ui,
            &crate::sidewalk_diagram::Params {
                road: mapache_mod_sidewalks::crossings::kind_width("residential") as f32,
                beyond: c.beyond,
                buildings: c.buildings,
                corner: 0.0,
                setback: mapache_mod_sidewalks::crossings::SETBACK as f32,
                crossings: c.crossings,
                caption: trf("Two example streets {w} m wide (residential, see Settings). Dots are nodes and orange marks curbs.", &[("w", &format!("{:.1}", mapache_mod_sidewalks::crossings::kind_width("residential")))]),
            },
            shown_focus,
        );
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::theme::hint(tr("Street widths by kind are in Settings.")));
            if ui.button(tr("Open")).clicked() {
                out.push(ActionCall::new("app.settings", json!({ "section": "modules" })));
            }
        });
        if 2 * (g.ways.len() - g.drawn) >= crate::review::MANY_AT_ONCE {
            crate::review::automated_edit_hint(ui);
        }
        ui.add_space(crate::theme::space::XS);
        let go = ui
            .add_sized([ui.available_width(), crate::theme::ROW + crate::theme::space::S], egui::Button::new(icons::with("pen-line", tr("Create sidewalk ways"))))
            .on_hover_text(tr("All in one step, so undo takes it all back"));
        hot |= go.hovered();
        (go.clicked(), hot)
    });
    let (go, hot) = form.inner;
    crate::theme::set_pref(KEY, &c);
    ui.data_mut(|d| {
        d.insert_temp(focus_key, focus);
    });
    let r = |v: f32| (v * 10.0).round() / 10.0;
    let call = ActionCall::new(
        &g.action,
        json!({
            "ways": g.ways,
            "beyond_kerb": r(c.beyond),
            "crossings": c.crossings,
            "unknown": if c.unknown_draw { "draw" } else { "skip" },
            "building_clearance": r(c.buildings),
        }),
    );
    if go {
        out.push(call.clone());
    }
    if hot || form.response.hovered() || form.response.contains_pointer() {
        *cx.preview = Some(call);
    }
}
