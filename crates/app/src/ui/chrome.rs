use eframe::egui::{self, Color32};

use super::buttons::{destructive_button_if, primary_button_if};
use super::style::window_fill;
use super::tokens::{MARGIN, ROW, ROW_RADIUS, Status, color, error, radius, size, space, stroke, strong};

pub fn panel_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::side_top_panel(style).inner_margin(MARGIN)
}

pub fn bar_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::popup(style).inner_margin(space::S + space::XS)
}

pub fn bar_line(ui: &mut egui::Ui) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(space::L, super::tokens::control::BTN_TOOLBAR), egui::Sense::hover());
    let color = ui.visuals().weak_text_color().gamma_multiply(0.6);
    ui.painter().line_segment([egui::pos2(r.center().x, r.top() + 4.0), egui::pos2(r.center().x, r.bottom() - 4.0)], egui::Stroke::new(1.0, color));
}

pub fn strip_line(ui: &mut egui::Ui) {
    let w = super::tokens::control::BTN_TOOLBAR;
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, space::L), egui::Sense::hover());
    let color = ui.visuals().weak_text_color().gamma_multiply(0.6);
    ui.painter().line_segment([egui::pos2(r.left() + 4.0, r.center().y), egui::pos2(r.right() - 4.0, r.center().y)], egui::Stroke::new(1.0, color));
}

pub fn card_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::popup(style).fill(window_fill(&style.visuals)).inner_margin(MARGIN)
}

pub fn window_frame(style: &egui::Style) -> egui::Frame {
    egui::Frame::window(style).fill(window_fill(&style.visuals))
}

fn barred_frame(style: &egui::Style) -> egui::Frame {
    let mut f = window_frame(style);
    f.inner_margin.top = space::S as i8;
    f
}

pub fn dialog_title(ui: &mut egui::Ui, icon: &str, title: &str) {
    ui.label(strong(crate::icons::with(icon, title), size::TITLE));
    ui.add_space(space::S);
    ui.separator();
    ui.add_space(space::M);
}

const MAC_BAR: bool = cfg!(target_os = "macos");

pub fn window<'a>(ctx: &egui::Context, icon: &str, title: impl Into<String>, id: egui::Id) -> Window<'a> {
    let title = crate::icons::with(icon, &title.into());
    Window { w: plain_window(ctx, title.clone(), id), id, title, open: None, mac: MAC_BAR }
}

pub struct Window<'a> {
    w: egui::Window<'a>,
    id: egui::Id,
    title: String,
    open: Option<&'a mut bool>,
    mac: bool,
}

impl<'a> Window<'a> {
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn collapsible(mut self, collapsible: bool) -> Self {
        self.w = self.w.collapsible(collapsible);
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.w = self.w.resizable(resizable);
        self
    }

    pub fn default_width(mut self, width: f32) -> Self {
        self.w = self.w.default_width(width);
        self
    }

    pub fn default_height(mut self, height: f32) -> Self {
        self.w = self.w.default_height(height);
        self
    }

    pub fn default_size(mut self, size: impl Into<egui::Vec2>) -> Self {
        self.w = self.w.default_size(size);
        self
    }

    pub fn min_width(mut self, width: f32) -> Self {
        self.w = self.w.min_width(width);
        self
    }

    pub fn min_size(mut self, size: impl Into<egui::Vec2>) -> Self {
        self.w = self.w.min_size(size);
        self
    }

    #[cfg(test)]
    fn mac(mut self, mac: bool) -> Self {
        self.mac = mac;
        self
    }

    pub fn show<R>(self, ctx: &egui::Context, add: impl FnOnce(&mut egui::Ui) -> R) -> Option<egui::InnerResponse<Option<R>>> {
        let Window { w, id, title, mut open, mac } = self;
        if let Some(open) = open.as_deref_mut() {
            closes_by_escape(ctx, id, open, true);
        }
        if !mac {
            return match open {
                Some(open) => w.open(open),
                None => w,
            }
            .show(ctx, |ui| super::contained(ui, &title, add));
        }
        if open.as_deref() == Some(&false) {
            return None;
        }
        let bar_id = id.with("bar");
        let delta = ctx.input(|i| i.pointer.delta());
        if delta != egui::Vec2::ZERO
            && ctx.read_response(bar_id).is_some_and(|r| r.dragged())
            && let Some(mut s) = egui::AreaState::load(ctx, id)
        {
            s.set_left_top_pos(s.left_top_pos() + delta);
            ctx.memory_mut(|m| m.areas_mut().set_state(egui::LayerId::new(egui::Order::Middle, id), s));
        }
        w.frame(barred_frame(&ctx.global_style())).title_bar(false).collapsible(false).movable(false).show(ctx, |ui| {
            bar(ui, &title, None, open, Some(bar_id), true);
            super::contained(ui, &title, add)
        })
    }
}

pub fn plain_window<'a>(ctx: &egui::Context, title: impl Into<egui::WidgetText>, id: egui::Id) -> egui::Window<'a> {
    let w = egui::Window::new(title).id(id).frame(window_frame(&ctx.global_style()));
    match egui::AreaState::load(ctx, id) {
        None => w.pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center()),
        Some(s) if s.pivot != egui::Align2::LEFT_TOP && s.size.is_none() => w.pivot(s.pivot),
        Some(mut s) if s.pivot != egui::Align2::LEFT_TOP => {
            let left_top = s.rect().min;
            s.pivot = egui::Align2::LEFT_TOP;
            s.set_left_top_pos(left_top);
            ctx.memory_mut(|m| m.areas_mut().set_state(egui::LayerId::new(egui::Order::Middle, id), s));
            w
        }
        Some(_) => w,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn maximizable_window<R>(
    ctx: &egui::Context,
    id: egui::Id,
    title: &str,
    bar_title: &str,
    room: egui::Rect,
    default_size: [f32; 2],
    maximized: &mut bool,
    open: &mut bool,
    escape_closes: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<egui::InnerResponse<Option<R>>> {
    let max = *maximized && room.is_positive();
    closes_by_escape(ctx, if max { id.with("max") } else { id }, open, escape_closes);
    let w = if max {
        egui::Window::new(title).id(id.with("max")).fixed_rect(room)
    } else {
        plain_window(ctx, title, id).default_size(default_size).resizable(true)
    }
    .frame(barred_frame(&ctx.global_style()))
    .title_bar(false)
    .collapsible(false);
    w.show(ctx, |ui| {
        window_bar(ui, bar_title, maximized, open);
        super::contained(ui, title, add)
    })
}

const SHOWN: &str = "windows_shown";
const TO_CLOSE: &str = "window_to_close";

fn closes_by_escape(ctx: &egui::Context, id: egui::Id, open: &mut bool, closes: bool) {
    let key = egui::Id::unique(TO_CLOSE);
    let picked = ctx.data_mut(|d| {
        let picked = d.get_temp::<egui::Id>(key) == Some(id);
        if picked {
            d.remove::<egui::Id>(key);
        }
        picked
    });
    if picked {
        *open = false;
    } else if *open {
        ctx.data_mut(|d| d.get_temp_mut_or_default::<Vec<(egui::Id, bool)>>(egui::Id::unique(SHOWN)).push((id, closes)));
    }
}

pub fn escape_on_top(ctx: &egui::Context, on: bool) -> bool {
    let shown = ctx.data_mut(|d| {
        d.remove::<egui::Id>(egui::Id::unique(TO_CLOSE));
        d.remove_temp::<Vec<(egui::Id, bool)>>(egui::Id::unique(SHOWN)).unwrap_or_default()
    });
    if !on || ctx.memory(|m| m.top_modal_layer().is_some()) || ctx.egui_wants_keyboard_input() || !ctx.input(|i| i.key_pressed(egui::Key::Escape) && !i.modifiers.any()) {
        return false;
    }
    if egui::Popup::is_any_open(ctx) {
        egui::Popup::close_all(ctx);
    } else {
        let Some((top, closes)) = ctx.memory(|m| m.layer_ids().filter_map(|l| shown.iter().find(|w| w.0 == l.id).copied()).last()) else {
            return false;
        };
        if !closes {
            return false;
        }
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique(TO_CLOSE), top));
    }
    ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    true
}

pub fn modal<R>(ctx: &egui::Context, id: impl std::hash::Hash + std::fmt::Debug, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::ModalResponse<R> {
    egui::Modal::new(egui::Id::unique(id)).frame(card_frame(&ctx.global_style())).show(ctx, add)
}

pub fn web_link(ui: &mut egui::Ui, text: &str, url: impl ToString) -> egui::Response {
    ui.hyperlink_to(crate::icons::with("external-link", text), url)
}

pub fn web_link_small(ui: &mut egui::Ui, text: &str, url: impl ToString) -> egui::Response {
    ui.hyperlink_to(egui::RichText::new(crate::icons::with("external-link", text)).size(size::SMALL), url)
}

pub fn link_chip(ui: &mut egui::Ui, value: &str, url: impl ToString) -> egui::Response {
    let url = url.to_string();
    let bare = value.trim();
    let bare = bare.strip_prefix("https://").or_else(|| bare.strip_prefix("http://")).unwrap_or(bare);
    let bare = bare.strip_prefix("www.").unwrap_or(bare).trim_end_matches('/');
    let short: String = if bare.chars().count() > 28 { format!("{}…", bare.chars().take(27).collect::<String>()) } else { bare.to_string() };
    let pad = space::M;
    let line = ui.max_rect().width() - 2.0 * pad;
    let text = egui::WidgetText::from(egui::RichText::new(crate::icons::with("external-link", &short)).size(size::SMALL));
    let galley = text.into_galley(ui, Some(egui::TextWrapMode::Truncate), line, egui::TextStyle::Body);
    let chip = egui::vec2(galley.size().x + 2.0 * pad, ROW - 6.0);
    if ui.layout().main_wrap && ui.cursor().min.x > ui.max_rect().min.x + 1.0 && chip.x > ui.available_size_before_wrap().x {
        ui.end_row();
    }
    let (rect, r) = ui.allocate_exact_size(chip, egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let w = &ui.visuals().widgets;
        let fill = if r.hovered() { w.hovered.weak_bg_fill } else { w.inactive.weak_bg_fill };
        ui.painter().rect_filled(rect, radius::PILL, fill);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ui.visuals().hyperlink_color);
    }
    if r.clicked() {
        let new_tab = ui.input(|i| i.modifiers.any());
        ui.ctx().open_url(egui::OpenUrl { url: url.clone(), new_tab });
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, value));
    r.on_hover_text(format!("{value}\n{url}"))
}

pub fn link_icon(ui: &mut egui::Ui, rect: egui::Rect, id: egui::Id, url: &str) -> egui::Response {
    let r = ui.interact(rect, id, egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.clicked() {
        let new_tab = ui.input(|i| i.modifiers.any());
        ui.ctx().open_url(egui::OpenUrl { url: url.to_string(), new_tab });
    }
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, url));
    r.on_hover_text(url)
}

pub fn user_link(ui: &mut egui::Ui, web: &str, user: &str) -> egui::Response {
    let url = mapache_io::url::user_page(web, user);
    let site = web.trim_start_matches("https://").trim_end_matches('/');
    let color = ui.visuals().hyperlink_color;
    let text = egui::RichText::new(user).color(color);
    let font = egui::TextStyle::Body.resolve(ui.style());
    let fits = ui.painter().layout_no_wrap(user.to_string(), font, color).size().x <= ui.available_width();
    let r = if fits || ui.layout().main_wrap {
        ui.hyperlink_to(text, url)
    } else {
        let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()).truncate()).on_hover_cursor(egui::CursorIcon::PointingHand);
        if r.hovered() {
            ui.painter().hline(r.rect.x_range(), r.rect.bottom(), egui::Stroke::new(stroke::HAIRLINE, color));
        }
        if r.clicked() || r.middle_clicked() {
            let new_tab = r.middle_clicked() || ui.input(|i| i.modifiers.any());
            ui.ctx().open_url(egui::OpenUrl { url, new_tab });
        }
        r
    };
    r.on_hover_text(crate::i18n::trf("See {user}'s edits and notes on {site}, or send a message", &[("user", &user), ("site", &site)]))
}

pub fn confirm(ctx: &egui::Context, id: &str, icon: &str, title: &str, yes: &str, destroys: bool, body: impl FnOnce(&mut egui::Ui)) -> Option<bool> {
    let mut answer = None;
    let modal = modal(ctx, ("confirm", id), |ui| {
        ui.set_width(ROW * 17.5);
        dialog_title(ui, icon, title);
        body(ui);
        if dialog_buttons(
            ui,
            |ui| ui.button(crate::i18n::tr("Cancel")).clicked(),
            |ui| {
                let text = egui::RichText::new(yes);
                if ui.button(if destroys { text.color(error(ui)) } else { text.strong() }).clicked() {
                    answer = Some(true);
                }
            },
        ) {
            answer = Some(false);
        }
    });
    answer.or_else(|| modal.should_close().then_some(false))
}

pub fn dialog_buttons(ui: &mut egui::Ui, cancel: impl FnOnce(&mut egui::Ui) -> bool, actions: impl FnOnce(&mut egui::Ui)) -> bool {
    ui.add_space(space::M);
    ui.separator();
    ui.add_space(space::S);
    egui::containers::Sides::new().show(ui, cancel, actions).0
}

pub fn inline_confirm(ui: &mut egui::Ui, message: &str, yes: &str, enabled: bool, destroys: bool) -> Option<bool> {
    let mut choice = None;
    ui.label(message);
    ui.horizontal(|ui| {
        if ui.button(crate::i18n::tr("Cancel")).clicked() {
            choice = Some(false);
        }
        let resp = if destroys { destructive_button_if(ui, enabled, yes) } else { primary_button_if(ui, enabled, yes) };
        if resp.clicked() {
            choice = Some(true);
        }
    });
    choice
}

pub fn header_card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(ui.visuals().faint_bg_color)
        .corner_radius(radius::L)
        .inner_margin(space::M)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = space::XS;
            add(ui)
        })
        .inner
}

pub fn block_frame(ui: &egui::Ui) -> egui::Frame {
    let fill = if ui.visuals().dark_mode { Color32::from_rgb(20, 20, 23) } else { Color32::from_rgb(241, 241, 243) };
    egui::Frame::new().fill(fill).corner_radius(radius::L).inner_margin(space::M)
}

pub fn block<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let frame = block_frame(ui);
    block_in(ui, frame, add)
}

pub fn block_in<R>(ui: &mut egui::Ui, frame: egui::Frame, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    frame
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !ui.visuals().dark_mode {
                let w = &mut ui.visuals_mut().widgets;
                for (state, fill) in [(&mut w.inactive, Color32::WHITE), (&mut w.open, Color32::WHITE), (&mut w.hovered, Color32::from_rgb(248, 248, 250))] {
                    state.bg_fill = fill;
                    state.weak_bg_fill = fill;
                }
            }
            add(ui)
        })
        .inner
}

pub fn toggle_card(ui: &egui::Ui, on: bool) -> egui::Frame {
    let v = ui.visuals();
    let (stroke, fill) = if on {
        (egui::Stroke::new(stroke::HAIRLINE, color::border_strong(ui)), v.faint_bg_color)
    } else {
        let line = if v.dark_mode { Color32::from_rgb(60, 60, 66) } else { Color32::from_rgb(216, 216, 220) };
        (egui::Stroke::new(stroke::HAIRLINE, line), Color32::TRANSPARENT)
    };
    egui::Frame::new().stroke(stroke).fill(fill).corner_radius(radius::L).inner_margin(egui::Margin::same(space::M as i8))
}

pub fn pill(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    let v = ui.visuals();
    let (fill, ink) = (v.selection.bg_fill, v.selection.stroke.color);
    pill_in(ui, text, fill, ink)
}

pub fn status_pill(ui: &mut egui::Ui, status: Status, text: impl Into<String>) -> egui::Response {
    pill_in(ui, text, color::status_fill(ui, status), color::status_ink(ui, status))
}

pub fn warning_pill(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    status_pill(ui, Status::Warning, text)
}

fn pill_in(ui: &mut egui::Ui, text: impl Into<String>, fill: Color32, ink: Color32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(text.into(), egui::FontId::proportional(size::SMALL), ink);
    let (rect, resp) = ui.allocate_exact_size(galley.size() + egui::vec2(space::M * 2.0, space::XS * 2.0), egui::Sense::hover());
    ui.painter().rect_filled(rect, ROW_RADIUS * 2.0, fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    resp
}

pub fn window_bar(ui: &mut egui::Ui, title: &str, maximized: &mut bool, open: &mut bool) {
    bar(ui, title, Some(maximized), Some(open), None, MAC_BAR);
}

fn bar(ui: &mut egui::Ui, title: &str, maximized: Option<&mut bool>, open: Option<&mut bool>, drag: Option<egui::Id>, mac: bool) {
    let h = ROW - space::S;
    let b = egui::vec2(h, h);
    let galley = ui.painter().layout_no_wrap(title.to_owned(), egui::FontId::proportional(size::BODY), ui.visuals().strong_text_color());
    let side = if mac { MAC_DOT + 2.0 * MAC_DOT_STEP + 1.0 } else { 2.0 * b.x + space::XS };
    let least = galley.size().x + 2.0 * (side + space::M);
    let width = ui.available_width().max(least);
    let (rect, resp) = match drag {
        Some(id) => {
            let rect = ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::hover()).0;
            (rect, ui.interact(rect, id, egui::Sense::click_and_drag()))
        }
        None => ui.allocate_exact_size(egui::vec2(width, h), egui::Sense::click()),
    };
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ui.visuals().strong_text_color());
    let tip = |max: bool| if max { crate::i18n::tr("Restore") } else { crate::i18n::tr("Maximize") };
    let mut toggle = resp.double_clicked();
    if mac {
        let dots = mac_dots(ui, rect, open.is_some(), maximized.as_deref().copied());
        toggle |= dots.1.is_some_and(|r| r.on_hover_text(tip(maximized.as_deref() == Some(&true))).clicked());
        if let Some(open) = open
            && dots.0.is_some_and(|r| r.on_hover_text(crate::i18n::tr("Close")).clicked())
        {
            *open = false;
        }
    } else {
        let icon = |ui: &mut egui::Ui, r: egui::Rect, name: &str, tip: &str| ui.put(r, egui::Button::new(egui::RichText::new(crate::icons::icon(name)).size(size::ICON)).frame(false)).on_hover_text(tip).clicked();
        let mut at = egui::Rect::from_center_size(egui::pos2(rect.right() - b.x / 2.0, rect.center().y), b);
        if let Some(open) = open {
            if icon(ui, at, "x", crate::i18n::tr("Close")) {
                *open = false;
            }
            at = at.translate(egui::vec2(-b.x - space::XS, 0.0));
        }
        if let Some(&max) = maximized.as_deref() {
            toggle |= icon(ui, at, if max { "minimize-2" } else { "maximize-2" }, tip(max));
        }
    }
    if toggle && let Some(max) = maximized {
        *max = !*max;
    }
    ui.add(egui::Separator::default().spacing(space::M));
}

const MAC_DOT: f32 = 12.0;
const MAC_DOT_STEP: f32 = 20.0;

fn mac_dots(ui: &mut egui::Ui, rect: egui::Rect, close: bool, maximized: Option<bool>) -> (Option<egui::Response>, Option<egui::Response>) {
    if !close && maximized.is_none() {
        return (None, None);
    }
    let r = MAC_DOT / 2.0;
    let first = egui::pos2(rect.left() + r + 1.0, rect.center().y);
    let group = egui::Rect::from_min_max(first - egui::vec2(r, r), first + egui::vec2(r + MAC_DOT_STEP * 2.0, r));
    let symbols = ui.rect_contains_pointer(group.expand(2.0));
    let off = if ui.visuals().dark_mode { Color32::from_rgb(74, 74, 80) } else { Color32::from_rgb(214, 214, 219) };
    let centre = |i: usize| first + egui::vec2(MAC_DOT_STEP * i as f32, 0.0);
    let grey = |ui: &egui::Ui, i: usize| ui.painter().circle(centre(i), r, off, egui::Stroke::new(0.5, darker(off, 0.9)));
    let dot = |ui: &mut egui::Ui, i: usize, salt: &str, fill: Color32, ink: Color32, symbol: &dyn Fn(&egui::Painter, egui::Pos2, Color32)| {
        let at = centre(i);
        let resp = ui.interact(egui::Rect::from_center_size(at, egui::Vec2::splat(MAC_DOT + 2.0)), ui.scope_id().with(salt), egui::Sense::click());
        let fill = if resp.is_pointer_button_down_on() { darker(fill, 0.8) } else { fill };
        ui.painter().circle(at, r, fill, egui::Stroke::new(0.5, darker(fill, 0.85)));
        if symbols {
            symbol(ui.painter(), at, ink);
        }
        resp
    };
    let close = if close {
        Some(dot(ui, 0, "mac close", Color32::from_rgb(255, 95, 87), Color32::from_rgb(77, 0, 0), &|p, c, ink| {
            let d = egui::vec2(2.5, 2.5);
            let stroke = egui::Stroke::new(1.2, ink);
            p.line_segment([c - d, c + d], stroke);
            p.line_segment([c + egui::vec2(-d.x, d.y), c + egui::vec2(d.x, -d.y)], stroke);
        }))
    } else {
        grey(ui, 0);
        None
    };
    grey(ui, 1);
    let max = match maximized {
        Some(max) => Some(dot(ui, 2, "mac maximize", Color32::from_rgb(40, 200, 64), Color32::from_rgb(0, 80, 0), &|p, c, ink| {
            for s in [-1.0, 1.0] {
                let (corner, leg) = if max { (c + egui::vec2(0.6, 0.6) * s, 4.0 * s) } else { (c + egui::vec2(3.2, 3.2) * s, -4.6 * s) };
                let points = vec![corner, corner + egui::vec2(leg, 0.0), corner + egui::vec2(0.0, leg)];
                p.add(egui::Shape::convex_polygon(points, ink, egui::Stroke::NONE));
            }
        })),
        None => {
            grey(ui, 2);
            None
        }
    };
    (close, max)
}

fn darker(c: Color32, f: f32) -> Color32 {
    let m = |v: u8| (v as f32 * f) as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, FontId, Modifiers, PointerButton, RawInput, TextStyle, pos2};

    fn window_frame_with(ctx: &egui::Context, open: &mut bool, mac: bool, resizable: bool, title: &str, events: Vec<Event>) -> egui::Rect {
        let input = RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
        let mut rect = egui::Rect::NOTHING;
        let mut out = ctx.run_ui(input, |ui| {
            let w = window(ui.ctx(), "", title, egui::Id::unique("test window")).open(open).resizable(resizable).mac(mac);
            let w = if resizable { w.default_size([300.0, 200.0]) } else { w };
            if let Some(r) = w.show(ui.ctx(), |ui| ui.label("Some text") | ui.allocate_response(egui::vec2(0.0, 100.0), egui::Sense::hover())) {
                rect = r.response.rect;
            }
        });
        out.textures_delta.clear();
        rect
    }

    fn press(at: egui::Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos: at, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE }
    }

    fn click_window(ctx: &egui::Context, open: &mut bool, mac: bool, at: egui::Pos2) -> egui::Rect {
        window_frame_with(ctx, open, mac, true, "Title", vec![Event::PointerMoved(at), press(at, true)]);
        window_frame_with(ctx, open, mac, true, "Title", vec![press(at, false)]);
        window_frame_with(ctx, open, mac, true, "Title", vec![Event::PointerGone])
    }

    fn bar_points(ctx: &egui::Context, rect: egui::Rect, mac: bool) -> (egui::Pos2, egui::Pos2) {
        let style = ctx.global_style();
        let m = window_frame(&style).inner_margin;
        if mac {
            let y = rect.top() + m.top as f32 + (ROW + space::S) / 2.0;
            (pos2(rect.left() + m.left as f32 + MAC_DOT / 2.0 + 1.0, y), pos2(rect.center().x, y))
        } else {
            let heading = ctx.fonts_mut(|f| f.row_height(&TextStyle::Heading.resolve(&style)));
            let y = rect.top() + m.top as f32 + heading / 2.0;
            (pos2(rect.right() - m.right as f32 - heading / 2.0, y), pos2(rect.center().x, y))
        }
    }

    #[test]
    fn on_macos_a_window_closes_from_the_red_dot_at_its_top_left() {
        for mac in [true, false] {
            let ctx = egui::Context::default();
            let mut open = true;
            for _ in 0..3 {
                window_frame_with(&ctx, &mut open, mac, true, "Title", Vec::new());
            }
            let rect = window_frame_with(&ctx, &mut open, mac, true, "Title", Vec::new());
            let (close, _) = bar_points(&ctx, rect, mac);
            let (other, _) = bar_points(&ctx, rect, !mac);
            click_window(&ctx, &mut open, mac, pos2(other.x, close.y));
            assert!(open, "mac {mac}: the other side doesn't close it");
            click_window(&ctx, &mut open, mac, close);
            assert!(!open, "mac {mac}: its close closes it");
        }
    }

    #[test]
    fn macos_bar_moves_the_window_and_the_rest_of_it_doesnt() {
        let ctx = egui::Context::default();
        let mut open = true;
        let mut show = |events| window_frame_with(&ctx, &mut open, true, true, "Title", events);
        for _ in 0..3 {
            show(Vec::new());
        }
        let drag = |show: &mut dyn FnMut(Vec<Event>) -> egui::Rect, from: egui::Pos2| {
            show(vec![Event::PointerMoved(from), press(from, true)]);
            let mut at = from;
            for _ in 0..5 {
                at += egui::vec2(10.0, 6.0);
                show(vec![Event::PointerMoved(at)]);
            }
            show(vec![press(at, false)]);
            show(vec![Event::PointerGone])
        };
        let before = show(Vec::new());
        let (_, middle) = bar_points(&ctx, before, true);
        let after = drag(&mut show, middle);
        let moved = after.min - before.min;
        assert!(moved.x >= 30.0 && moved.y >= 18.0, "dragged by its bar: moved {moved:?}");
        let blank = pos2(after.center().x, after.bottom() - 30.0);
        assert_eq!(drag(&mut show, blank).min, after.min, "dragged by the rest: stays");
    }

    #[test]
    fn macos_bar_leaves_a_window_its_own_size() {
        let settled = |mac: bool, title: &str| {
            let (ctx, mut open) = (egui::Context::default(), true);
            (0..4).map(|_| window_frame_with(&ctx, &mut open, mac, false, title, Vec::new())).last().unwrap()
        };
        assert_eq!(settled(true, "Title").width(), settled(false, "Title").width(), "as wide as with egui's bar");
        let title = "A title much longer than what the window shows";
        let last = settled(true, title);
        let ctx = egui::Context::default();
        ctx.run_ui(RawInput::default(), |_| {}).textures_delta.clear();
        let wide = ctx.fonts_mut(|f| f.layout_no_wrap(title.to_owned(), FontId::proportional(size::BODY), Color32::WHITE).size().x);
        assert!(last.width() > wide + 2.0 * (MAC_DOT + 2.0 * MAC_DOT_STEP), "room for its title and the dots: {last:?}, title {wide}");
    }

    #[test]
    fn macos_green_dot_maximizes_and_restores() {
        let ctx = egui::Context::default();
        let (mut max, mut open) = (false, true);
        let run = |events: Vec<Event>, max: &mut bool, open: &mut bool| {
            let mut top = egui::Pos2::ZERO;
            ctx.run_ui(RawInput { events, ..Default::default() }, |ui| {
                top = ui.cursor().min;
                bar(ui, "Title", Some(max), Some(open), None, true);
            })
            .textures_delta
            .clear();
            top
        };
        let top = run(Vec::new(), &mut max, &mut open);
        let green = top + egui::vec2(MAC_DOT / 2.0 + 1.0 + 2.0 * MAC_DOT_STEP, (ROW + space::S) / 2.0);
        for expected in [true, false] {
            run(vec![Event::PointerMoved(green), press(green, true)], &mut max, &mut open);
            run(vec![press(green, false)], &mut max, &mut open);
            run(vec![Event::PointerGone], &mut max, &mut open);
            assert_eq!(max, expected);
        }
        assert!(open);
    }

    #[test]
    fn escape_closes_the_window_in_front_then_the_other() {
        let ctx = egui::Context::default();
        let (mut a, mut b) = (true, true);
        let escape = Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let frame = |a: &mut bool, b: &mut bool, events: Vec<Event>| {
            let input = RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                escape_on_top(ui.ctx(), true);
                window(ui.ctx(), "", "A", egui::Id::unique("escape a")).open(a).show(ui.ctx(), |ui| ui.label("a"));
                window(ui.ctx(), "", "B", egui::Id::unique("escape b")).open(b).show(ui.ctx(), |ui| ui.label("b"));
            });
            out.textures_delta.clear();
        };
        frame(&mut a, &mut b, vec![]);
        frame(&mut a, &mut b, vec![escape.clone()]);
        assert_eq!((a, b), (true, false), "the one in front first");
        frame(&mut a, &mut b, vec![escape.clone()]);
        assert_eq!((a, b), (false, false));
        frame(&mut a, &mut b, vec![escape]);
        assert_eq!((a, b), (false, false), "none left: Escape goes on to the map");
    }

    #[test]
    fn escape_is_left_to_a_window_that_keeps_it() {
        let ctx = egui::Context::default();
        let (mut a, mut b, mut max) = (true, true, false);
        let escape = Event::Key { key: egui::Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let mut frame = |a: &mut bool, b: &mut bool, events: Vec<Event>| {
            let input = RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0))), ..Default::default() };
            let mut left = false;
            let mut out = ctx.run_ui(input, |ui| {
                escape_on_top(ui.ctx(), true);
                window(ui.ctx(), "", "A", egui::Id::unique("keeps a")).open(a).show(ui.ctx(), |ui| ui.label("a"));
                maximizable_window(ui.ctx(), egui::Id::unique("keeps b"), "B", "B", egui::Rect::NOTHING, [300.0, 200.0], &mut max, b, false, |ui| ui.label("b"));
                left = ui.input(|i| i.key_pressed(egui::Key::Escape));
            });
            out.textures_delta.clear();
            left
        };
        frame(&mut a, &mut b, vec![]);
        let left = frame(&mut a, &mut b, vec![escape]);
        assert_eq!((a, b), (true, true));
        assert!(left, "for the window's own keys");
    }
}
