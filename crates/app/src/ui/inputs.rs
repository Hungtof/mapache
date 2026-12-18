use eframe::egui::{self, RichText};

use super::tokens::{size, space, text_selection};

fn with_text_selection<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let was = ui.visuals().selection;
    text_selection(ui);
    let out = add(ui);
    ui.visuals_mut().selection = was;
    out
}

#[must_use = "add it to a Ui"]
pub struct TextEdit<'t> {
    edit: egui::TextEdit<'t>,
    corners: Option<egui::CornerRadius>,
    color: Option<egui::Color32>,
    id: Option<egui::Id>,
    elides: bool,
}

macro_rules! forward {
    ($($name:ident($($arg:ident: $kind:ty),*);)*) => {
        $(pub fn $name(mut self, $($arg: $kind),*) -> Self {
            self.edit = self.edit.$name($($arg),*);
            self
        })*
    };
}

impl<'t> TextEdit<'t> {
    fn of(edit: egui::TextEdit<'t>, elides: bool) -> Self {
        TextEdit { edit, corners: None, color: None, id: None, elides }
    }

    pub fn singleline(text: &'t mut dyn egui::TextBuffer) -> Self {
        Self::of(egui::TextEdit::singleline(text), true)
    }

    pub fn multiline(text: &'t mut dyn egui::TextBuffer) -> Self {
        Self::of(egui::TextEdit::multiline(text), false)
    }

    pub fn frame(mut self, frame: egui::Frame) -> Self {
        self.edit = self.edit.frame(frame);
        self.corners = Some(frame.corner_radius);
        self
    }

    pub fn id(mut self, id: egui::Id) -> Self {
        self.edit = self.edit.id(id);
        self.id = Some(id);
        self
    }

    pub fn text_color(mut self, color: egui::Color32) -> Self {
        self.edit = self.edit.text_color(color);
        self.color = Some(color);
        self
    }

    pub fn password(mut self, on: bool) -> Self {
        self.edit = self.edit.password(on);
        self.elides &= !on;
        self
    }

    pub fn code_editor(mut self) -> Self {
        self.edit = self.edit.code_editor();
        self.elides = false;
        self
    }

    pub fn layouter(mut self, layouter: &'t mut dyn FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley>) -> Self {
        self.edit = self.edit.layouter(layouter);
        self.elides = false;
        self
    }

    forward! {
        hint_text(text: impl egui::IntoAtoms<'static>);
        prefix(prefix: impl egui::IntoAtoms<'static>);
        suffix(suffix: impl egui::IntoAtoms<'static>);
        margin(margin: impl Into<egui::Margin>);
        font(font: impl Into<egui::FontSelection>);
        desired_width(width: f32);
        desired_rows(rows: usize);
        align(align: egui::Align2);
    }
}

impl egui::Widget for TextEdit<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let TextEdit { edit, corners, color, id, elides } = self;
        let corners = corners.unwrap_or(ui.visuals().widgets.inactive.corner_radius);
        let id = id.unwrap_or_else(|| ui.next_auto_id());
        let long_id = id.with("longer_than_it");
        let color = color.unwrap_or_else(|| ui.visuals().widgets.inactive.text_color());
        let elide = elides && !ui.memory(|m| m.has_focus(id)) && ui.data(|d| d.get_temp::<bool>(long_id).unwrap_or(false));
        let edit = if elide { edit.text_color(egui::Color32::TRANSPARENT) } else { edit };
        let out = with_text_selection(ui, |ui| edit.show(ui));
        if elides {
            let room = out.text_clip_rect.width();
            let long = out.galley.size().x > room + 0.5;
            if ui.data(|d| d.get_temp::<bool>(long_id)) != Some(long) {
                ui.data_mut(|d| d.insert_temp(long_id, long));
                ui.ctx().request_repaint();
            }
            if elide && long && ui.is_rect_visible(out.text_clip_rect) {
                let mut job = (*out.galley.job).clone();
                job.wrap = egui::text::TextWrapping::truncate_at_width(room);
                for section in &mut job.sections {
                    section.format.color = color;
                }
                let galley = ui.fonts_mut(|f| f.layout_job(job));
                let at = egui::pos2(out.text_clip_rect.left(), out.galley_pos.y);
                ui.painter().with_clip_rect(out.text_clip_rect).galley(at, galley, color);
            }
        }
        let r = out.response.response;
        if r.has_focus() && ui.is_rect_visible(r.rect) {
            let c = if ui.visuals().dark_mode { egui::Color32::from_gray(160) } else { super::tokens::color::ink_tertiary(ui) };
            ui.painter().rect_stroke(r.rect, corners, egui::Stroke::new(1.0, c), egui::StrokeKind::Inside);
        }
        r
    }
}

pub fn flagged<R>(ui: &mut egui::Ui, color: Option<egui::Color32>, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let Some(color) = color else { return add(ui) };
    ui.scope(|ui| {
        let w = &mut ui.visuals_mut().widgets;
        for look in [&mut w.inactive, &mut w.hovered] {
            look.bg_stroke.color = color;
        }
        add(ui)
    })
    .inner
}

pub fn unflagged<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        ui.visuals_mut().widgets = ui.ctx().global_style().visuals.widgets.clone();
        add(ui)
    })
    .inner
}

pub fn search_field(ui: &mut egui::Ui, query: &mut String, placeholder: &str, width: f32) -> egui::Response {
    let avail = ui.available_width().max(40.0);
    let total_w = if width.is_finite() { width.min(avail).max(40.0) } else { avail };
    let glass = RichText::new(crate::icons::icon("search")).size(size::BODY).weak();
    let typed = !query.is_empty();
    let margin = egui::Margin::symmetric(space::M as i8, space::S as i8);
    let mut edit = TextEdit::singleline(query).hint_text(placeholder).desired_width(total_w).margin(margin).prefix(glass);
    if typed {
        edit = edit.suffix(egui::Atom::custom(egui::IdSalt::new("search_clear"), egui::vec2(size::ROW_ICON, size::ROW_ICON)));
    }
    let mut resp = ui.add(edit);
    if (resp.has_focus() || resp.lost_focus()) && !query.is_empty() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        query.clear();
        resp.mark_changed();
    }
    if !query.is_empty() {
        let at = egui::Rect::from_min_max(egui::pos2(resp.rect.right() - resp.rect.height(), resp.rect.top()), resp.rect.right_bottom());
        let x = ui.interact(at, resp.id.with("clear"), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(crate::i18n::tr("Clear"));
        let color = if x.hovered() { ui.visuals().strong_text_color() } else { ui.visuals().weak_text_color() };
        ui.painter().text(at.center(), egui::Align2::CENTER_CENTER, crate::icons::icon("x"), egui::FontId::proportional(size::ROW_ICON), color);
        if x.clicked() {
            query.clear();
            resp.mark_changed();
        }
    }
    resp
}

pub fn commit_field(ui: &mut egui::Ui, id: egui::Id, shown: &str, add: impl FnOnce(&mut egui::Ui, &mut String) -> egui::Response) -> Option<String> {
    let typed: Option<(String, String)> = ui.data(|d| d.get_temp(id)).filter(|(over, _): &(String, String)| over == shown);
    let mut buf = typed.map_or_else(|| shown.to_string(), |(_, b)| b);
    let r = add(ui, &mut buf);
    let focused = r.has_focus();
    let escaped = ui.input(|i| i.key_pressed(egui::Key::Escape));
    let done = r.lost_focus() && !escaped && buf.trim() != shown;
    ui.data_mut(|d| {
        if focused {
            d.insert_temp(id, (shown.to_string(), buf.clone()));
        } else {
            d.remove::<(String, String)>(id);
        }
    });
    done.then(|| buf.trim().to_string())
}

pub fn ellipsize(s: &str, n: usize) -> String {
    if s.chars().count() > n { s.chars().take(n.saturating_sub(1)).chain(['…']).collect() } else { s.to_string() }
}

pub fn copy_button(ui: &mut egui::Ui, id: egui::Id, tip: &str, text: impl FnOnce() -> String, add: impl FnOnce(&mut egui::Ui, &str) -> egui::Response) {
    let now = ui.input(|i| i.time);
    let copied = ui.data(|d| d.get_temp::<f64>(id)).is_some_and(|t| now - t < 1.5);
    let (icon, tip) = if copied { ("check", crate::i18n::tr("Copied")) } else { ("copy", tip) };
    if add(ui, icon).on_hover_text(tip).clicked() {
        ui.ctx().copy_text(text());
        ui.data_mut(|d| d.insert_temp(id, now));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(1600));
    }
}

pub fn copy_block(ui: &mut egui::Ui, name: &str, text: &str) {
    let id = ui.make_persistent_id(("copy_block", name));
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                copy_button(ui, id, crate::i18n::tr("Copy"), || text.to_string(), super::buttons::icon_button);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Min), |ui| {
                    super::layout::Scroll::horizontal().id_salt(id.with("scroll")).show(ui, |ui| {
                        ui.add(egui::Label::new(RichText::new(text).monospace()).extend());
                    });
                });
            });
        });
    });
}

pub fn text_viewer(ui: &mut egui::Ui, lines: &[String], stick_to_bottom: bool) {
    let row = ui.text_style_height(&egui::TextStyle::Monospace);
    super::layout::Scroll::both().auto_shrink([false, false]).stick_to_bottom(stick_to_bottom).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        super::layout::virtual_rows(ui, row, lines.len(), |ui, i| {
            ui.label(RichText::new(&lines[i]).monospace());
        });
    });
}

pub fn input_fill(ui: &mut egui::Ui) {
    let w = &mut ui.visuals_mut().widgets;
    for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
        state.weak_bg_fill = state.bg_fill;
    }
}

const STEP_ARROW: f32 = 14.0;
const STEP_DELAY: f64 = 0.4;
const STEP_EVERY: f64 = 0.06;

pub struct Number<'a, N: egui::emath::Numeric> {
    value: &'a mut N,
    step: f64,
    range: Option<std::ops::RangeInclusive<f64>>,
    speed: Option<f64>,
    shift_faster: bool,
    on_enter: bool,
    suffix: String,
    decimals: Option<usize>,
    formatter: Option<Box<dyn 'a + Fn(f64, std::ops::RangeInclusive<usize>) -> String>>,
    parser: Option<Box<dyn 'a + Fn(&str) -> Option<f64>>>,
    width: Option<f32>,
    arrows: bool,
}

impl<'a, N: egui::emath::Numeric> Number<'a, N> {
    pub fn new(value: &'a mut N) -> Self {
        Number { value, step: 1.0, range: None, speed: None, shift_faster: false, on_enter: false, suffix: String::new(), decimals: None, formatter: None, parser: None, width: None, arrows: true }
    }

    pub fn no_arrows(mut self) -> Self {
        self.arrows = false;
        self
    }
    pub fn range<M: egui::emath::Numeric>(mut self, range: std::ops::RangeInclusive<M>) -> Self {
        self.range = Some(range.start().to_f64()..=range.end().to_f64());
        self
    }
    pub fn speed(mut self, speed: impl Into<f64>) -> Self {
        self.speed = Some(speed.into());
        self
    }
    pub fn shift_faster(mut self) -> Self {
        self.shift_faster = true;
        self
    }
    pub fn on_enter(mut self) -> Self {
        self.on_enter = true;
        self
    }
    pub fn suffix(mut self, suffix: impl ToString) -> Self {
        self.suffix = suffix.to_string();
        self
    }
    pub fn fixed_decimals(mut self, decimals: usize) -> Self {
        self.decimals = Some(decimals);
        self
    }
    pub fn step(mut self, step: f64) -> Self {
        self.step = step;
        self
    }
    pub fn formatter(mut self, f: impl 'a + Fn(f64, std::ops::RangeInclusive<usize>) -> String) -> Self {
        self.formatter = Some(Box::new(f));
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    pub fn width_for(ui: &egui::Ui, text: &str) -> f32 {
        let t = egui::WidgetText::from(text).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button).size().x;
        t + 2.0 * (ui.spacing().button_padding.x + STEP_ARROW)
    }
    pub fn parser(mut self, f: impl 'a + Fn(&str) -> Option<f64>) -> Self {
        self.parser = Some(Box::new(f));
        self
    }
}

impl<N: egui::emath::Numeric> egui::Widget for Number<'_, N> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let Number { value, step, range, speed, shift_faster, on_enter, suffix, decimals, formatter, parser, width, arrows } = self;
        let (lo, hi) = range.as_ref().map_or((f64::NEG_INFINITY, f64::INFINITY), |r| (*r.start(), *r.end()));
        let mut drag = egui::DragValue::new(&mut *value).suffix(suffix).update_while_editing(!on_enter);
        if let Some(r) = range {
            drag = drag.range(r);
        }
        let faster = shift_faster && ui.input(|i| i.modifiers.shift_only());
        drag = drag.speed(speed.unwrap_or(1.0) * if faster { 100.0 } else { 1.0 });
        if let Some(d) = decimals {
            drag = drag.fixed_decimals(d);
        }
        if let Some(f) = formatter {
            drag = drag.custom_formatter(f);
        }
        if let Some(p) = parser {
            drag = drag.custom_parser(p);
        }
        let mut resp = ui
            .scope(|ui| {
                let s = ui.spacing_mut();
                if arrows {
                    s.button_padding.x += STEP_ARROW;
                    s.interact_size.x += 2.0 * STEP_ARROW;
                }
                if let Some(w) = width {
                    s.interact_size.x = s.interact_size.x.max(w);
                }
                input_fill(ui);
                text_selection(ui);
                ui.add(drag)
            })
            .inner;
        if resp.has_focus() {
            if resp.double_clicked() || resp.triple_clicked() {
                select_all(ui.ctx(), resp.id);
            }
            return resp;
        }
        if !arrows {
            return resp;
        }
        let now = value.to_f64();
        let mut steps = 0i32;
        for (dir, side) in [(-1i32, "less"), (1, "more")] {
            let r = resp.rect;
            let rect = if dir < 0 { egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + STEP_ARROW, r.max.y)) } else { egui::Rect::from_min_max(egui::pos2(r.max.x - STEP_ARROW, r.min.y), r.max) };
            let can = if dir < 0 { now > lo } else { now < hi };
            let id = resp.id.with(side);
            let arrow = ui.interact(rect, id, egui::Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::Default);
            if can {
                steps += dir * held_steps(ui, &arrow);
            }
            let v = ui.visuals();
            if can && arrow.hovered() {
                let w = v.widgets.hovered;
                let round = w.corner_radius;
                let corners = if dir < 0 { egui::CornerRadius { nw: round.nw, sw: round.sw, ..Default::default() } } else { egui::CornerRadius { ne: round.ne, se: round.se, ..Default::default() } };
                ui.painter().rect_filled(rect.shrink(w.bg_stroke.width), corners, w.bg_fill);
            }
            if arrow.hovered() {
                let w = v.widgets.hovered;
                ui.painter().rect_stroke(resp.rect, w.corner_radius, w.bg_stroke, egui::StrokeKind::Inside);
            }
            let colour = if !can || !ui.is_enabled() { v.weak_text_color().gamma_multiply(0.4) } else if arrow.hovered() { v.strong_text_color() } else { v.weak_text_color() };
            let (c, h) = (rect.center(), 3.5);
            let tip = egui::pos2(c.x + dir as f32 * h / 2.0, c.y);
            let back = c.x - dir as f32 * h / 2.0;
            ui.painter().add(egui::Shape::line(vec![egui::pos2(back, c.y - h), tip, egui::pos2(back, c.y + h)], egui::Stroke::new(1.5, colour)));
            resp = resp.union(arrow);
        }
        if steps != 0 {
            let times = if ui.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
            let next = ((now + steps as f64 * step * times).clamp(lo, hi) * 1e6).round() / 1e6;
            if next != now {
                *value = N::from_f64(next);
                resp.mark_changed();
            }
        }
        resp
    }
}

fn select_all(ctx: &egui::Context, id: egui::Id) {
    use egui::text::{CCursor, CCursorRange};
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(CCursor::new(0), CCursor::new(u16::MAX as usize))));
    state.store(ctx, id);
}

fn held_steps(ui: &egui::Ui, arrow: &egui::Response) -> i32 {
    let id = arrow.id;
    if !arrow.is_pointer_button_down_on() {
        ui.data_mut(|d| d.remove::<u32>(id));
        return 0;
    }
    let (now, start) = ui.input(|i| (i.time, i.pointer.press_start_time()));
    let held = now - start.unwrap_or(now);
    let due = 1 + if held > STEP_DELAY { ((held - STEP_DELAY) / STEP_EVERY) as u32 + 1 } else { 0 };
    let done = ui.data(|d| d.get_temp::<u32>(id)).unwrap_or(0);
    ui.data_mut(|d| d.insert_temp(id, due));
    ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(STEP_EVERY));
    due.saturating_sub(done) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, Modifiers, PointerButton, RawInput, pos2};

    fn frame(ctx: &egui::Context, v: &mut f64, events: Vec<Event>, modifiers: Modifiers) -> egui::Rect {
        frame_cursor(ctx, v, events, modifiers).0
    }

    fn frame_cursor(ctx: &egui::Context, v: &mut f64, mut events: Vec<Event>, modifiers: Modifiers) -> (egui::Rect, egui::CursorIcon) {
        let mut rect = egui::Rect::NOTHING;
        events.insert(0, Event::ModifiersChanged(modifiers));
        let input = RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
        let mut out = ctx.run_ui(input, |ui| {
            rect = ui.add(Number::new(v).range(0.0..=3.0).step(0.5).suffix(" m")).rect;
        });
        out.textures_delta.clear();
        (rect, out.platform_output.cursor_icon)
    }

    fn click(ctx: &egui::Context, v: &mut f64, at: egui::Pos2, modifiers: Modifiers) {
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers };
        frame(ctx, v, vec![Event::PointerMoved(at), button(true)], modifiers);
        frame(ctx, v, vec![button(false)], modifiers);
        frame(ctx, v, vec![Event::PointerGone], Modifiers::NONE);
    }

    #[test]
    fn the_arrows_step_the_number() {
        let ctx = egui::Context::default();
        let mut v = 1.0;
        let r = frame(&ctx, &mut v, Vec::new(), Modifiers::NONE);
        let (less, more) = (pos2(r.left() + 4.0, r.center().y), pos2(r.right() - 4.0, r.center().y));
        click(&ctx, &mut v, more, Modifiers::NONE);
        assert_eq!(v, 1.5);
        click(&ctx, &mut v, less, Modifiers::NONE);
        click(&ctx, &mut v, less, Modifiers::NONE);
        assert_eq!(v, 0.5);
        click(&ctx, &mut v, more, Modifiers::SHIFT);
        assert_eq!(v, 3.0);
        click(&ctx, &mut v, more, Modifiers::NONE);
        assert_eq!(v, 3.0);
    }

    #[test]
    fn a_double_click_selects_the_whole_number() {
        let ctx = egui::Context::default();
        let mut v = 1.25;
        let mut time = 0.0;
        let mut run = |v: &mut f64, events: Vec<Event>| {
            time += 0.05;
            let input = RawInput { events, time: Some(time), screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(400.0, 300.0))), ..Default::default() };
            let mut rect = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(input, |ui| {
                rect = ui.add(Number::new(v).range(0.0..=3.0).fixed_decimals(2)).rect;
            });
            out.textures_delta.clear();
            rect
        };
        let r = run(&mut v, Vec::new());
        let at = pos2(r.center().x + 4.0, r.center().y);
        let button = |pressed| Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        run(&mut v, vec![Event::PointerMoved(at), button(true)]);
        run(&mut v, vec![button(false)]);
        run(&mut v, vec![button(true)]);
        run(&mut v, vec![button(false)]);
        run(&mut v, vec![Event::Text("2".into())]);
        run(&mut v, vec![Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }]);
        run(&mut v, Vec::new());
        assert_eq!(v, 2.0);
    }

    #[test]
    fn only_the_middle_drags() {
        let ctx = egui::Context::default();
        let mut v = 1.0;
        let r = frame(&ctx, &mut v, Vec::new(), Modifiers::NONE);
        let less = pos2(r.left() + 4.0, r.center().y);
        frame(&ctx, &mut v, vec![Event::PointerMoved(less)], Modifiers::NONE);
        assert_eq!(frame_cursor(&ctx, &mut v, Vec::new(), Modifiers::NONE).1, egui::CursorIcon::Default);
        frame(&ctx, &mut v, vec![Event::PointerMoved(r.center())], Modifiers::NONE);
        assert_ne!(frame_cursor(&ctx, &mut v, Vec::new(), Modifiers::NONE).1, egui::CursorIcon::Default);
        let button = |pos, pressed| Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(&ctx, &mut v, vec![Event::PointerMoved(less), button(less, true)], Modifiers::NONE);
        let far = pos2(less.x + 60.0, less.y);
        frame(&ctx, &mut v, vec![Event::PointerMoved(far)], Modifiers::NONE);
        frame(&ctx, &mut v, vec![button(far, false)], Modifiers::NONE);
        assert_eq!(v, 0.5);
    }

    #[test]
    fn search_field_clears_on_escape_when_focused() {
        let ctx = egui::Context::default();
        let mut query = "highway".to_string();
        let run = |events: Vec<Event>, q: &mut String| {
            let mut changed = false;
            let mut r = egui::Rect::NOTHING;
            let mut out = ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
                let resp = search_field(ui, q, "Search", 200.0);
                r = resp.rect;
                changed = resp.changed();
            });
            out.textures_delta.clear();
            (r, changed)
        };
        let (rect, _) = run(Vec::new(), &mut query);
        let mid = rect.center();
        let btn = |pressed| Event::PointerButton { pos: mid, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        run(vec![Event::PointerMoved(mid), btn(true)], &mut query);
        run(vec![btn(false)], &mut query);
        let (_, changed) = run(
            vec![Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE }],
            &mut query,
        );
        assert!(changed);
        assert!(query.is_empty());
    }

    #[test]
    fn search_field_never_grows_side_panel_across_frames() {
        let ctx = egui::Context::default();
        let mut left_q = String::new();
        let mut right_q = String::new();
        let mut left_widths = Vec::new();
        let mut right_widths = Vec::new();
        for _ in 0..12 {
            let input = RawInput {
                screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))),
                ..Default::default()
            };
            let mut lw = 0.0;
            let mut rw = 0.0;
            let mut out = ctx.run_ui(input, |ui| {
                lw = egui::Panel::left("left").default_size(260.0).min_size(220.0).show(ui, |ui| {
                    crate::ui::scroll(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.add_space(28.0);
                            search_field(ui, &mut left_q, "Filter relations", ui.available_width());
                        });
                    });
                }).response.rect.width();
                rw = egui::Panel::right("props").default_size(340.0).min_size(310.0).show(ui, |ui| {
                    crate::ui::Scroll::vertical().auto_shrink([false, false]).show(ui, |ui| {
                        search_field(ui, &mut right_q, "Search presets", f32::INFINITY);
                    });
                }).response.rect.width();
                egui::CentralPanel::default().show(ui, |_| {});
            });
            out.textures_delta.clear();
            left_widths.push(lw);
            right_widths.push(rw);
        }
        assert!((left_widths[1] - left_widths[11]).abs() < 0.5, "left panel grew across frames: {left_widths:?}");
        assert!((right_widths[1] - right_widths[11]).abs() < 0.5, "right panel grew across frames: {right_widths:?}");
    }
}
