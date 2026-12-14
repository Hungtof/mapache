use crate::props::PanelCx;
use eframe::egui::{self, pos2, Align2, FontId, Rect, RichText, Sense, Stroke, Vec2};
use mapache_editor::module::{DayHours, HoursField, HoursForm, HoursSeason};
use mapache_editor::ActionCall;
use serde_json::json;

use crate::i18n::{tr, trc, trf};
use crate::icons;
use crate::theme::{self, space};

const SNAP: u16 = 15;
const DAY: u16 = 1440;
const PH: usize = 7;
const TIME_W: f32 = 60.0;
use mapache_mod_hours::syntax::{approx, is_event, parse_period, Period, DAWN, DUSK, OPEN_END, SUNRISE, SUNSET};

fn sun_times() -> [(u16, &'static str, &'static str); 4] {
    [(DAWN, "dawn", tr("dawn")), (SUNRISE, "sunrise", tr("sunrise")), (SUNSET, "sunset", tr("sunset")), (DUSK, "dusk", tr("dusk"))]
}
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

fn month_name(i: usize) -> &'static str {
    // TRANSLATORS: a month's short name (a season's tab: "Jun–Sep").
    [trc("month", "Jan"), trc("month", "Feb"), trc("month", "Mar"), trc("month", "Apr"), trc("month", "May"), trc("month", "Jun"), trc("month", "Jul"), trc("month", "Aug"), trc("month", "Sep"), trc("month", "Oct"), trc("month", "Nov"), trc("month", "Dec")][i]
}

fn months_text(label: &str) -> String {
    if label == "SH" {
        return tr("School holidays").to_string();
    }
    let mut out = String::new();
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if !word.is_empty() {
            let shown = match MONTHS.iter().position(|m| *m == word.as_str()) {
                Some(i) => month_name(i).to_string(),
                None if word == "week" => tr("week").to_string(),
                None => word.clone(),
            };
            out.push_str(&shown);
            word.clear();
        }
    };
    for c in label.chars() {
        match c {
            '-' => {
                flush(&mut word, &mut out);
                out.push('–');
            }
            ',' => {
                flush(&mut word, &mut out);
                out.push_str(", ");
            }
            ' ' => {
                flush(&mut word, &mut out);
                out.push(' ');
            }
            c => word.push(c),
        }
    }
    flush(&mut word, &mut out);
    out
}

fn names() -> [&'static str; 8] {
    [tr("Mon"), tr("Tue"), tr("Wed"), tr("Thu"), tr("Fri"), tr("Sat"), tr("Sun"), tr("Holidays")]
}

#[derive(Clone, Copy)]
enum Drag {
    New { day: usize, from: u16 },
    Edge { day: usize, span: usize, end: usize },
}

fn tab_id(scope: egui::Id) -> egui::Id {
    scope.with("hours_tab")
}

pub fn open_tab(ctx: &egui::Context, f: &HoursForm, key: &str, scope: egui::Id) {
    if let Some(i) = f.fields.iter().position(|x| x.key == key) {
        ctx.data_mut(|d| d.insert_temp(tab_id(scope), i));
    }
}

pub fn show(ui: &mut egui::Ui, f: &HoursForm, cx: &mut PanelCx) {
    let (out, scope) = (&mut *cx.out, cx.scope);
    if f.fields.is_empty() {
        return;
    }
    let tab_id = tab_id(scope);
    let mut tab: usize = ui.data(|d| d.get_temp(tab_id)).unwrap_or(0).min(f.fields.len() - 1);
    if f.fields.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            for (i, field) in f.fields.iter().enumerate() {
                let label = match field.key.strip_prefix("opening_hours:") {
                    None => tr("Main").to_string(),
                    Some(s) => s.replace('_', " "),
                };
                if ui.selectable_label(tab == i, label).on_hover_text(&field.key).clicked() {
                    tab = i;
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(tab_id, tab));
        ui.add_space(space::S);
    }
    if f.count > 1 {
        ui.label(theme::hint(trf("Changes go to all {n} selected", &[("n", &f.count)])));
    }
    field(ui, f, &f.fields[tab], out, scope);
}

fn field(ui: &mut egui::Ui, f: &HoursForm, field: &HoursField, out: &mut Vec<ActionCall>, scope: egui::Id) {
    let key = field.key.as_str();
    let fresh_id = scope.with(("hours_fresh", key));
    let fresh = ui.data(|d| d.get_temp::<(Option<String>, bool)>(fresh_id)).is_some_and(|(over, m)| over == field.value && m == field.mixed);
    let base: Vec<DayHours> = match (&field.week, fresh) {
        (Some(w), _) if w.len() == 8 => w.clone(),
        (_, true) => vec![DayHours::Unset; 8],
        _ => {
            if field.mixed {
                ui.label(theme::hint(tr("The selected places have different hours.")));
                if ui.button(icons::with("calendar", tr("Set the same hours for all"))).clicked() {
                    ui.data_mut(|d| d.insert_temp(fresh_id, (field.value.clone(), field.mixed)));
                }
            } else {
                if let Some(v) = &field.value {
                    ui.add(egui::Label::new(RichText::new(v).monospace()).wrap());
                }
                if field.unreadable {
                    theme::notice_raw(ui, theme::Status::Warning, tr("These aren't opening hours as the OSM wiki writes them. Fix them as text in the tags, or start a new week to replace them."));
                } else {
                    ui.label(theme::hint(tr("These hours say more than weeks can show (school holidays, sunrise, comments…). Edit them as text in the tags, or start a new week to replace them.")));
                }
                if ui.button(icons::with("calendar", tr("Start a new week"))).clicked() {
                    ui.data_mut(|d| d.insert_temp(fresh_id, (field.value.clone(), field.mixed)));
                }
            }
            return;
        }
    };
    let season_id = scope.with(("hours_season", key));
    let pending_id = egui::Id::unique(("hours_pending", key, &f.ids));
    let pending: Vec<String> = ui.data(|d| d.get_temp::<Vec<String>>(pending_id)).unwrap_or_default().into_iter().filter(|m| !field.seasons.iter().any(|s| s.months == *m)).collect();
    let mut seasons: Vec<HoursSeason> = field.seasons.clone();
    seasons.extend(pending.iter().map(|m| HoursSeason { months: m.clone(), week: vec![DayHours::Unset; 8] }));
    let keep_pending = |ui: &mut egui::Ui, seasons: &[HoursSeason]| {
        let p: Vec<String> = seasons[field.seasons.len().min(seasons.len())..].iter().map(|s| s.months.clone()).collect();
        ui.data_mut(|d| d.insert_temp(pending_id, p));
    };
    let hook = ui.data(|d| d.get_temp::<Option<String>>(season_id)).is_none().then(|| std::env::var("MAPACHE_HOURS_SEASON").ok()).flatten();
    if let Some(m) = hook {
        add_season(&mut seasons, &m);
        ui.data_mut(|d| d.insert_temp(season_id, Some(m)));
        keep_pending(ui, &seasons);
    }
    let picked: Option<String> = ui.data(|d| d.get_temp::<Option<String>>(season_id)).flatten();
    let mut season: usize = picked.and_then(|m| seasons.iter().position(|s| s.months == m)).map_or(0, |i| i + 1);
    let mut remove = false;
    let adding_id = scope.with(("hours_adding", key));
    let mut adding: bool = ui.data(|d| d.get_temp(adding_id)).unwrap_or_else(|| std::env::var_os("MAPACHE_HOURS_ADDING").is_some());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        let rest = if seasons.is_empty() { tr("All year") } else { tr("Rest of the year") };
        if ui.selectable_label(season == 0, rest).clicked() {
            season = 0;
        }
        for (i, s) in seasons.iter().enumerate() {
            if ui.selectable_label(season == i + 1, months_text(&s.months)).on_hover_text(&s.months).clicked() {
                season = i + 1;
            }
        }
        if ui.selectable_label(adding, icons::with("plus", tr("Season"))).on_hover_text(tr("Months with hours of their own")).clicked() {
            adding = !adding;
        }
    });
    if adding {
        let range_id = scope.with(("hours_range", key));
        let (mut a, mut b): (usize, usize) = ui.data(|d| d.get_temp(range_id)).unwrap_or((5, 8));
        let days_id = scope.with(("hours_range_days", key));
        let (mut da, mut db): (String, String) = ui.data(|d| d.get_temp(days_id)).unwrap_or_default();
        ui.label(theme::hint(tr("Months with hours of their own; with days, dates (Dec 24–26)")));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let day_w = TIME_W * 0.7;
            ui.add(crate::ui::TextEdit::singleline(&mut da).desired_width(day_w).hint_text(tr("day")));
            egui::ComboBox::from_id_salt(("hours_from_month", key)).width(TIME_W).selected_text(month_name(a)).show_ui(ui, |ui| {
                for m in 0..12 {
                    ui.selectable_value(&mut a, m, month_name(m));
                }
            });
            ui.label("–");
            ui.add(crate::ui::TextEdit::singleline(&mut db).desired_width(day_w).hint_text(tr("day")));
            egui::ComboBox::from_id_salt(("hours_to_month", key)).width(TIME_W).selected_text(month_name(b)).show_ui(ui, |ui| {
                for m in 0..12 {
                    ui.selectable_value(&mut b, m, month_name(m));
                }
            });
            let period = season_period(a, b, &da, &db);
            if ui.add_enabled(period.is_some(), egui::Button::new(tr("Add"))).on_disabled_hover_text(tr("A day is a number from 1 to 31, on both ends or neither")).clicked()
                && let Some(p) = period
            {
                season = add_season(&mut seasons, &p);
                keep_pending(ui, &seasons);
                adding = false;
                da.clear();
                db.clear();
            }
            if ui.button(tr("School holidays")).on_hover_text(tr("Hours of their own during school holidays (SH)")).clicked() {
                season = add_season(&mut seasons, "SH");
                keep_pending(ui, &seasons);
                adding = false;
            }
            if ui.button(tr("Cancel")).clicked() {
                adding = false;
            }
        });
        ui.data_mut(|d| {
            d.insert_temp(range_id, (a, b));
            d.insert_temp(days_id, (da, db));
        });
    }
    ui.data_mut(|d| d.insert_temp(adding_id, adding));
    if season > 0 {
        ui.horizontal_wrapped(|ui| {
            ui.label(theme::hint(tr("Days left out are as the rest of the year.")));
            if ui.small_button(tr("Remove this season")).clicked() {
                remove = true;
            }
        });
    }
    let season = season.min(seasons.len());
    ui.data_mut(|d| d.insert_temp(season_id, (season > 0).then(|| seasons[season - 1].months.clone())));
    let week: Vec<DayHours> = if season == 0 { base.clone() } else { seasons[season - 1].week.clone() };
    let call = |base: &[DayHours], seasons: &[HoursSeason]| {
        let seasons: Vec<&HoursSeason> = seasons.iter().filter(|s| s.week.iter().any(|d| *d != DayHours::Unset)).collect();
        ActionCall::new(&f.action, json!({ "key": key, "week": base, "seasons": seasons }))
    };
    if remove {
        let mut rest = seasons.clone();
        rest.remove(season - 1);
        ui.data_mut(|d| d.insert_temp(season_id, None::<String>));
        let gone = &seasons[season - 1].months;
        let pending: Vec<String> = seasons[field.seasons.len().min(seasons.len())..].iter().map(|s| s.months.clone()).filter(|m| m != gone).collect();
        ui.data_mut(|d| d.insert_temp(pending_id, pending));
        if season <= field.seasons.len() {
            out.push(call(&base, &rest));
        }
        return;
    }
    let set = |w: &[DayHours]| {
        if season == 0 {
            call(w, &seasons)
        } else {
            let mut ss = seasons.clone();
            ss[season - 1].week = w.to_vec();
            call(&base, &ss)
        }
    };
    ui.add_space(space::S);
    let sel_id = scope.with(("hours_days", key));
    let (mut picked, mut anchor): (u8, usize) = ui.data(|d| d.get_temp(sel_id)).unwrap_or_else(|| (std::env::var("MAPACHE_HOURS_PICK").ok().and_then(|s| s.parse().ok()).unwrap_or(0), 0));
    let days_shown = if season > 0 && parse_period(&seasons[season - 1].months) == Some(Period::Sh) { PH } else { PH + 1 };
    picked &= ((1u16 << days_shown) - 1) as u8;

    let names = names();
    let body = FontId::proportional(theme::size::BODY);
    let small = FontId::proportional(theme::size::SMALL);
    let label_w = crate::ui::col_width(ui, &names, false) + space::M;
    let width = ui.available_width();
    let bar_x = |r: Rect| (r.left() + label_w, r.right() - space::S);
    let v = ui.visuals().clone();
    let fill = v.widgets.inactive.weak_bg_fill.lerp_to_gamma(v.strong_text_color(), 0.8);
    let accent = v.selection.bg_fill;
    let (top, _) = ui.allocate_exact_size(Vec2::new(width, theme::size::SMALL + space::XS), Sense::hover());
    let (x0, x1) = bar_x(top);
    for h in [0u16, 6, 12, 18, 24] {
        let x = x0 + (x1 - x0) * h as f32 / 24.0;
        let align = match h {
            0 => Align2::LEFT_BOTTOM,
            24 => Align2::RIGHT_BOTTOM,
            _ => Align2::CENTER_BOTTOM,
        };
        ui.painter().text(pos2(x, top.bottom()), align, h.to_string(), small.clone(), v.weak_text_color());
    }
    let drag_id = scope.with(("hours_drag", key));
    let mut drag: Option<Drag> = ui.data(|d| d.get_temp(drag_id));
    let modifiers = ui.input(|i| i.modifiers);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = space::XS;
        for (day, state) in week.iter().enumerate().take(days_shown) {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, theme::ROW), Sense::click_and_drag());
            let (x0, x1) = bar_x(rect);
            let bar = Rect::from_min_max(pos2(x0, rect.top() + 3.0), pos2(x1, rect.bottom() - 3.0));
            let x_of = |m: u16| x0 + (x1 - x0) * m.min(DAY) as f32 / DAY as f32;
            let minute_at = |x: f32| {
                let m = ((x - x0) / (x1 - x0)).clamp(0.0, 1.0) * DAY as f32;
                ((m / SNAP as f32).round() as u16 * SNAP).min(DAY)
            };
            let on = picked & (1 << day) != 0;
            let p = ui.painter();
            if on {
                p.rect_filled(rect, theme::ROW_RADIUS, accent.gamma_multiply(0.25));
            } else if resp.hovered() {
                p.rect_filled(rect, theme::ROW_RADIUS, v.widgets.hovered.weak_bg_fill);
            }
            p.text(pos2(rect.left() + space::S, rect.center().y), Align2::LEFT_CENTER, names[day], body.clone(), v.text_color());
            p.rect_filled(bar, 2.0, v.widgets.inactive.weak_bg_fill);
            let labelled = matches!(state, DayHours::Closed { .. }) || (*state == DayHours::Unset && (day == PH || season > 0));
            for h in [6u16, 12, 18].into_iter().filter(|_| !labelled) {
                let x = x_of(h * 60);
                p.line_segment([pos2(x, bar.top()), pos2(x, bar.bottom())], Stroke::new(1.0, v.weak_text_color().gamma_multiply(0.35)));
            }
            let spans: &[[u16; 2]] = match state {
                DayHours::Open { spans, .. } => spans,
                _ => &[],
            };
            let span_rect = |s: [u16; 2]| Rect::from_min_max(pos2(x_of(approx(s[0])), bar.top()), pos2(x_of(approx(s[1])), bar.bottom()));
            if day < PH
                && let DayHours::Open { spans: before, .. } = &week[(day + 6) % 7]
            {
                for s in before.iter().filter(|s| s[1] > DAY && !is_event(s[1])) {
                    p.rect_filled(span_rect([0, s[1] - DAY]), 2.0, fill.gamma_multiply(0.4));
                }
            }
            for &s in spans {
                let r = span_rect(s);
                p.rect_filled(r, 2.0, fill);
                if s[1] == OPEN_END {
                    p.text(pos2(r.right() - 1.0, r.center().y), Align2::RIGHT_CENTER, "+", small.clone(), theme::ink_on(fill));
                } else if is_event(s[0]) || is_event(s[1]) {
                    p.text(r.center(), Align2::CENTER_CENTER, "☀", small.clone(), theme::ink_on(fill));
                } else if s[1] > DAY {
                    p.text(pos2(r.right() - 1.0, r.center().y), Align2::RIGHT_CENTER, "›", small.clone(), theme::ink_on(fill));
                }
            }
            match state {
                DayHours::Closed { .. } => {
                    p.text(bar.center(), Align2::CENTER_CENTER, tr("closed"), small.clone(), v.weak_text_color());
                }
                DayHours::Unset if day == PH && season == 0 => {
                    p.text(bar.center(), Align2::CENTER_CENTER, tr("as on other days"), small.clone(), v.weak_text_color());
                }
                DayHours::Unset if season > 0 => {
                    p.text(bar.center(), Align2::CENTER_CENTER, tr("as the rest of the year"), small.clone(), v.weak_text_color());
                }
                _ => {}
            }
            if drag.is_none()
                && let Some(at) = resp.hover_pos().filter(|at| at.x >= x0)
            {
                let m = minute_at(at.x);
                p.line_segment([pos2(x_of(m), bar.top()), pos2(x_of(m), bar.bottom())], Stroke::new(1.0, v.text_color()));
                p.text(pos2(x_of(m) + space::XS, bar.top()), Align2::LEFT_BOTTOM, clock(m), small.clone(), v.text_color());
            }
            let resp = resp.on_hover_text(format!("{}: {}\n{}", names[day], describe(state, day), tr("Drag across the bar to add hours, or a span's end to move it")));
            if resp.drag_started()
                && let Some(at) = ui.input(|i| i.pointer.press_origin()).filter(|at| at.x >= x0)
            {
                let near = |x: f32| (x - at.x).abs() <= 5.0;
                let edge = spans.iter().enumerate().find_map(|(i, s)| {
                    if !is_event(s[0]) && near(x_of(s[0])) {
                        Some((i, 0))
                    } else if s[1] <= DAY && near(x_of(s[1])) {
                        Some((i, 1))
                    } else {
                        None
                    }
                });
                drag = Some(match edge {
                    Some((span, end)) => Drag::Edge { day, span, end },
                    None => Drag::New { day, from: minute_at(at.x) },
                });
            }
            let dragged: Option<Vec<[u16; 2]>> = match drag {
                Some(Drag::New { day: d, from }) if d == day => {
                    let to = ui.input(|i| i.pointer.interact_pos()).map_or(from, |at| minute_at(at.x));
                    let s = [from.min(to), from.max(to)];
                    let mut all = spans.to_vec();
                    if s[1] - s[0] >= SNAP {
                        all.push(s);
                    }
                    Some(all)
                }
                Some(Drag::Edge { day: d, span, end }) if d == day && span < spans.len() => {
                    let to = ui.input(|i| i.pointer.interact_pos()).map_or(spans[span][end], |at| minute_at(at.x));
                    let mut all = spans.to_vec();
                    all[span][end] = to;
                    let s = all[span];
                    all[span] = [s[0].min(s[1]), s[0].max(s[1])];
                    if all[span][1] - all[span][0] < SNAP {
                        all.remove(span);
                    }
                    Some(all)
                }
                _ => None,
            };
            if let Some(all) = &dragged {
                let p = ui.painter();
                p.rect_filled(bar, 2.0, v.widgets.inactive.weak_bg_fill);
                for &s in all {
                    p.rect_filled(span_rect(s), 2.0, fill.gamma_multiply(0.7));
                    p.text(pos2(x_of(s[0]), bar.top()), Align2::LEFT_BOTTOM, format!("{}–{}", clock(s[0]), clock(s[1])), small.clone(), v.text_color());
                }
                if resp.drag_stopped() {
                    let mut w = week.clone();
                    w[day] = if all.is_empty() { DayHours::Unset } else { DayHours::Open { spans: all.clone(), comment: state.comment().map(str::to_string) } };
                    if w != week {
                        out.push(set(&w));
                    }
                    drag = None;
                    picked = 1 << day;
                    anchor = day;
                }
            }
            if resp.clicked() {
                if modifiers.shift {
                    let (a, b) = (anchor.min(day), anchor.max(day));
                    picked = (a..=b).fold(0, |m, d| m | 1 << d);
                } else if modifiers.command {
                    picked ^= 1 << day;
                    anchor = day;
                } else {
                    picked = 1 << day;
                    anchor = day;
                }
            }
        }
    });
    if !ui.input(|i| i.pointer.any_down()) {
        drag = None;
    }
    ui.data_mut(|m| match drag {
        Some(d) => {
            m.insert_temp(drag_id, d);
        }
        None => {
            m.remove::<Drag>(drag_id);
        }
    });

    ui.add_space(space::S);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        for (label, mask) in [(tr("Mon–Fri"), 0b0001_1111u8), (tr("Weekend"), 0b0110_0000), (tr("Every day"), 0b0111_1111)] {
            if ui.selectable_label(picked == mask, label).clicked() {
                picked = mask;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(sel_id, (picked, anchor)));
    if picked != 0 {
        ui.add_space(space::S);
        days_editor(ui, key, &week, picked, out, &set);
    } else {
        ui.label(theme::hint(tr("Pick a day to type its hours")));
    }
    ui.add_space(space::S);
    let shown = field.value.clone().unwrap_or_else(|| "—".into());
    ui.add(egui::Label::new(theme::hint(shown).monospace()).wrap());
}

fn days_editor(ui: &mut egui::Ui, key: &str, week: &[DayHours], picked: u8, out: &mut Vec<ActionCall>, set: &dyn Fn(&[DayHours]) -> ActionCall) {
    let days: Vec<usize> = (0..8).filter(|d| picked & (1 << d) != 0).collect();
    let first = &week[days[0]];
    theme::section_title(ui, days_label(&days, &names()), None, |_| {});
    if days.iter().any(|&d| week[d] != *first) {
        ui.label(theme::hint(tr("These days have different hours, so a change sets them all alike")));
    }
    let with = |state: DayHours| {
        let mut w = week.to_vec();
        for &d in &days {
            w[d] = state.clone();
        }
        w
    };
    let spans: Vec<[u16; 2]> = match first {
        DayHours::Open { spans, .. } => spans.clone(),
        _ => Vec::new(),
    };
    let note = first.comment().map(str::to_string);
    let mut changed: Option<Vec<[u16; 2]>> = None;
    for (i, s) in spans.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            let from = time_edit(ui, egui::Id::unique(("hours_from", key, picked, i)), &clock(s[0]), "");
            ui.label("–");
            let to = time_edit(ui, egui::Id::unique(("hours_to", key, picked, i)), &clock(s[1]), "");
            if s[1] == OPEN_END {
                ui.label(theme::hint(tr("end not said")));
            } else if s[1] > DAY && !is_event(s[1]) {
                ui.label(theme::hint(tr("next day")));
            }
            if crate::theme::icon_button(ui, "x").on_hover_text(tr("Remove these hours")).clicked() {
                let mut all = spans.clone();
                all.remove(i);
                changed = Some(all);
            }
            let start = from.as_deref().map_or(Some(s[0]), parse_start);
            let end = to.as_deref().map_or(Some(if is_event(s[1]) { s[1] } else { s[1] % DAY }), parse_end);
            if (from.is_some() || to.is_some())
                && let (Some(a), Some(b)) = (start, end)
            {
                let mut all = spans.clone();
                all[i] = [a, wrap(a, b)];
                changed = Some(all);
            }
        });
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        let buf_id = egui::Id::unique(("hours_new", key, picked));
        let (mut a, mut b): (String, String) = ui.data(|d| d.get_temp(buf_id)).unwrap_or_default();
        let ra = ui.add(crate::ui::TextEdit::singleline(&mut a).desired_width(TIME_W).hint_text(tr("from")));
        ui.label("–");
        let rb = ui.add(crate::ui::TextEdit::singleline(&mut b).desired_width(TIME_W).hint_text(tr("to")));
        let both = parse_start(&a).zip(parse_end(&b));
        let add = ui.add_enabled(both.is_some(), egui::Button::new(icons::icon("plus"))).on_hover_text(tr("Add these hours")).clicked();
        let done = (ra.lost_focus() || rb.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if let Some((x, y)) = both.filter(|_| add || done) {
            let mut all = spans.clone();
            all.push([x, wrap(x, y)]);
            changed = Some(all);
            a.clear();
            b.clear();
        }
        ui.data_mut(|d| d.insert_temp(buf_id, (a, b)));
    });
    if let Some(all) = changed {
        let state = if all.is_empty() { DayHours::Unset } else { DayHours::Open { spans: all, comment: note.clone() } };
        out.push(set(&with(state)));
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = space::S;
        let all_day = DayHours::Open { spans: vec![[0, DAY]], comment: note.clone() };
        let leave = if days == [PH] { tr("As on other days") } else { tr("Leave out") };
        for (label, state, tip) in [
            (tr("Closed"), DayHours::Closed { comment: note.clone() }, tr("Closed these days (off)")),
            (tr("All day"), all_day, tr("Open from 00:00 to 24:00")),
            (leave, DayHours::Unset, tr("Left out of the hours, so a weekday is closed and a holiday opens as on other days")),
        ] {
            if ui.selectable_label(*first == state, label).on_hover_text(tip).clicked() && days.iter().any(|&d| week[d] != state) {
                out.push(set(&with(state)));
            }
        }
    });
    if *first != DayHours::Unset {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::S;
            ui.label(tr("Note"));
            let shown = note.clone().unwrap_or_default();
            if let Some(typed) = text_edit(ui, egui::Id::unique(("hours_note", key, picked)), &shown, tr("by appointment, except holidays…")) {
                let typed = typed.replace('"', "'");
                let comment = Some(typed.trim().to_string()).filter(|t| !t.is_empty());
                let state = match first.clone() {
                    DayHours::Open { spans, .. } => DayHours::Open { spans, comment },
                    _ => DayHours::Closed { comment },
                };
                out.push(set(&with(state)));
            }
        });
    }
}

fn text_edit(ui: &mut egui::Ui, id: egui::Id, shown: &str, hint: &str) -> Option<String> {
    theme::commit_field(ui, id, shown, |ui, buf| ui.add(crate::ui::TextEdit::singleline(buf).id(id.with("edit")).desired_width(f32::INFINITY).hint_text(hint)))
}

fn wrap(a: u16, b: u16) -> u16 {
    if !is_event(a) && !is_event(b) && b <= a { b + DAY } else { b }
}

fn time_edit(ui: &mut egui::Ui, id: egui::Id, shown: &str, hint: &str) -> Option<String> {
    theme::commit_field(ui, id, shown, |ui, buf| {
        let width = TIME_W.max(ui.fonts_mut(|f| f.layout_no_wrap(buf.clone(), egui::FontId::proportional(theme::size::BODY), egui::Color32::WHITE).size().x) + 3.0 * space::M);
        ui.add(crate::ui::TextEdit::singleline(buf).id(id.with("edit")).desired_width(width).hint_text(hint))
    })
}

pub fn parse_time(s: &str) -> Option<u16> {
    let s = s.trim();
    let (h, m) = match s.split_once([':', '.', 'h']) {
        Some((h, m)) => (h, if m.is_empty() { "0" } else { m }),
        None if s.len() > 2 => s.split_at(s.len() - 2),
        None => (s, "0"),
    };
    if h.is_empty() || !h.chars().all(|c| c.is_ascii_digit()) || !m.chars().all(|c| c.is_ascii_digit()) || m.len() > 2 {
        return None;
    }
    let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 || h == 24 && m == 0).then_some(h * 60 + m)
}

fn season_period(a: usize, b: usize, da: &str, db: &str) -> Option<String> {
    use mapache_mod_hours::syntax::{period_label, Period};
    let day = |s: &str| s.trim().parse::<u8>().ok().filter(|d| (1..=31).contains(d));
    match (da.trim().is_empty(), db.trim().is_empty()) {
        (true, true) => Some(season_months(a, b)),
        (false, false) => Some(period_label(&Period::Dates(vec![[(a as u8, day(da)?), (b as u8, day(db)?)]]))),
        (false, true) if a == b => Some(period_label(&Period::Dates(vec![[(a as u8, day(da)?), (a as u8, day(da)?)]]))),
        _ => None,
    }
}

fn season_months(a: usize, b: usize) -> String {
    let mut mask: u16 = 0;
    let mut m = a;
    loop {
        mask |= 1 << m;
        if m == b {
            break;
        }
        m = (m + 1) % 12;
    }
    mapache_mod_hours::syntax::months_label(mask)
}

fn add_season(seasons: &mut Vec<HoursSeason>, months: &str) -> usize {
    if let Some(i) = seasons.iter().position(|s| s.months == months) {
        return i + 1;
    }
    seasons.push(HoursSeason { months: months.to_string(), week: vec![DayHours::Unset; 8] });
    seasons.len()
}

fn parse_end(s: &str) -> Option<u16> {
    if s.trim() == "+" { Some(OPEN_END) } else { sun(s).or_else(|| parse_time(s)) }
}

fn parse_start(s: &str) -> Option<u16> {
    sun(s).or_else(|| parse_time(s).filter(|m| *m < DAY))
}

fn sun(s: &str) -> Option<u16> {
    let s = s.trim().to_lowercase();
    let (name, off) = match s.find(['+', '-']) {
        Some(at) => {
            let sign: i16 = if &s[at..at + 1] == "-" { -1 } else { 1 };
            let m = parse_time(&s[at + 1..])?;
            (s[..at].trim().to_string(), sign * m as i16)
        }
        None => (s.clone(), 0),
    };
    let which = sun_times().iter().position(|t| t.1 == name || t.2.to_lowercase() == name)?;
    mapache_mod_hours::syntax::sun(which, off)
}

fn clock(m: u16) -> String {
    if m == OPEN_END {
        return "+".into();
    }
    if let Some((which, off)) = mapache_mod_hours::syntax::sun_parts(m) {
        let name = sun_times()[which].2;
        return match off {
            0 => name.to_string(),
            o => format!("{name}{}{}:{:02}", if o < 0 { '-' } else { '+' }, o.abs() / 60, o.abs() % 60),
        };
    }
    let m = if m > DAY { m - DAY } else { m };
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn describe(state: &DayHours, day: usize) -> String {
    match state {
        DayHours::Closed { comment } => with_note(tr("closed").to_string(), comment),
        DayHours::Unset if day == PH => tr("as on other days").to_string(),
        DayHours::Unset => tr("not in the hours (closed)").to_string(),
        DayHours::Open { spans, comment } => with_note(spans.iter().map(|s| if s[1] == OPEN_END { format!("{}+", clock(s[0])) } else { format!("{}–{}", clock(s[0]), clock(s[1])) }).collect::<Vec<_>>().join(", "), comment),
    }
}

fn with_note(text: String, note: &Option<String>) -> String {
    match note {
        Some(n) => format!("{text} “{n}”"),
        None => text,
    }
}

fn days_label(days: &[usize], names: &[&str; 8]) -> String {
    let mut parts = Vec::new();
    let mut i = 0;
    while i < days.len() {
        let mut j = i;
        while j + 1 < days.len() && days[j + 1] == days[j] + 1 && days[j + 1] < PH {
            j += 1;
        }
        if j - i >= 2 {
            parts.push(format!("{}–{}", names[days[i]], names[days[j]]));
        } else {
            parts.extend(days[i..=j].iter().map(|&d| names[d].to_string()));
        }
        i = j + 1;
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_times() {
        assert_eq!(parse_time("9"), Some(540));
        assert_eq!(parse_time("09:30"), Some(570));
        assert_eq!(parse_time("9.30"), Some(570));
        assert_eq!(parse_time("930"), Some(570));
        assert_eq!(parse_time("2130"), Some(1290));
        assert_eq!(parse_time("24:00"), Some(1440));
        assert_eq!(parse_time("18h"), Some(1080));
        for bad in ["", "24:30", "9:75", "abc", "9:3x", "-1"] {
            assert_eq!(parse_time(bad), None, "{bad}");
        }
    }

    #[test]
    fn seasons_from_the_form() {
        assert_eq!(season_period(5, 8, "", "").as_deref(), Some("Jun-Sep"));
        assert_eq!(season_period(11, 11, "24", "26").as_deref(), Some("Dec 24-26"));
        assert_eq!(season_period(11, 0, "24", "6").as_deref(), Some("Dec 24-Jan 06"));
        assert_eq!(season_period(11, 11, "25", "").as_deref(), Some("Dec 25"));
        assert_eq!(season_period(11, 0, "24", ""), None);
        assert_eq!(season_period(11, 11, "40", "41"), None);
        assert_eq!(months_text("week 01-10").matches('–').count(), 1);
    }

    #[test]
    fn seasons_are_named_as_written() {
        assert_eq!(season_months(6, 7), "Jul,Aug");
        assert_eq!(season_months(5, 8), "Jun-Sep");
        assert_eq!(season_months(10, 1), "Nov-Feb");
        assert_eq!(season_months(3, 3), "Apr");
    }

    #[test]
    fn adding_a_season_gives_its_tab() {
        let written = HoursSeason { months: "Jul,Aug".into(), week: vec![DayHours::CLOSED; 8] };
        let mut seasons = vec![written.clone()];
        assert_eq!(add_season(&mut seasons, "Jul,Aug"), 1, "already there");
        assert_eq!(add_season(&mut seasons, "Jun-Sep"), 2);
        assert_eq!(add_season(&mut seasons, "Dec"), 3);
        assert_eq!(seasons.iter().map(|s| s.months.as_str()).collect::<Vec<_>>(), ["Jul,Aug", "Jun-Sep", "Dec"]);
        let mut none = Vec::new();
        let tab = add_season(&mut none, "Jan");
        assert!(tab >= 1 && tab <= none.len());
    }

    #[test]
    fn day_ranges() {
        let n = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su", "PH"];
        assert_eq!(days_label(&[0, 1, 2, 3, 4], &n), "Mo–Fr");
        assert_eq!(days_label(&[5, 6], &n), "Sa, Su");
        assert_eq!(days_label(&[0, 2, 4, 5, 6, 7], &n), "Mo, We, Fr–Su, PH");
        assert_eq!(clock(1560), "02:00");
        assert_eq!(clock(1440), "24:00");
        assert_eq!((clock(OPEN_END), parse_end("+")), ("+".to_string(), Some(OPEN_END)));
        assert_eq!((parse_start("sunrise"), parse_end("Sunset")), (Some(SUNRISE), Some(SUNSET)));
        assert_eq!(parse_start("sunrise+1:00"), mapache_mod_hours::syntax::sun(1, 60));
        assert_eq!(parse_end("sunset-0:30"), mapache_mod_hours::syntax::sun(2, -30));
        let shown = clock(mapache_mod_hours::syntax::sun(2, -30).unwrap());
        let back = parse_end(&shown);
        if shown == clock(mapache_mod_hours::syntax::sun(2, -30).unwrap()) {
            assert!(back == mapache_mod_hours::syntax::sun(2, -30) || sun_times().iter().all(|t| !shown.starts_with(t.2)), "{shown}");
        }
        assert_eq!(wrap(SUNRISE, 600), 600, "the sun's: no next day");
        assert_eq!(wrap(1320, 120), 1560);
        let t = months_text("Jun-Sep,Dec");
        assert_eq!((t.matches('–').count(), t.matches(", ").count()), (1, 1), "{t}");
        assert_eq!(months_text("Xyz"), "Xyz");
    }

    #[test]
    fn the_days_picked_are_the_selections() {
        let field = HoursField { key: "opening_hours".into(), value: None, mixed: false, week: Some(vec![DayHours::Unset; 8]), unreadable: false, seasons: Vec::new() };
        let f = HoursForm { count: 1, ids: vec!["n1".into()], fields: vec![field], action: "tool.hours_set".into() };
        let (one, other) = (egui::Id::unique(("selection", 1)), egui::Id::unique(("selection", 2)));
        let days = |scope: egui::Id| scope.with(("hours_days", "opening_hours"));
        let ctx = egui::Context::default();
        ctx.data_mut(|d| d.insert_temp(days(one), (1u8, 0usize)));
        for scope in [one, other] {
            ctx.run_ui(Default::default(), |ui| show(ui, &f, &mut PanelCx { out: &mut Vec::new(), hover: &mut Vec::new(), preview: &mut None, scope, issues: &[] })).textures_delta.clear();
        }
        let picked = |scope| ctx.data(|d| d.get_temp::<(u8, usize)>(days(scope))).map(|p| p.0);
        assert_eq!(picked(one), Some(1));
        assert_eq!(picked(other), Some(0));
    }
}
