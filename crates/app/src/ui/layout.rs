use eframe::egui::{self, Color32};

use super::tokens::{ROW, ROW_RADIUS, hint, space};

#[allow(dead_code)]
pub trait ScrollOutputExt {
    fn overflows_y(&self) -> bool;
}

impl<R> ScrollOutputExt for egui::scroll_area::ScrollAreaOutput<R> {
    fn overflows_y(&self) -> bool {
        self.content_size.y > self.inner_rect.height() + 0.5
    }
}

#[allow(dead_code)]
pub struct Scroll {
    area: egui::ScrollArea,
    vertical_shades: bool,
}

#[allow(dead_code)]
impl Scroll {
    pub fn vertical() -> Self {
        Self { area: egui::ScrollArea::vertical().auto_shrink([false, true]), vertical_shades: true }
    }

    pub fn horizontal() -> Self {
        Self { area: egui::ScrollArea::horizontal().auto_shrink([true, false]), vertical_shades: false }
    }

    pub fn both() -> Self {
        Self { area: egui::ScrollArea::both().auto_shrink([false, false]), vertical_shades: true }
    }

    pub fn id_salt(mut self, id: impl egui::AsIdSalt) -> Self {
        self.area = self.area.id_salt(id);
        self
    }

    pub fn max_height(mut self, h: f32) -> Self {
        self.area = self.area.max_height(h);
        self
    }

    pub fn max_width(mut self, w: f32) -> Self {
        self.area = self.area.max_width(w);
        self
    }

    pub fn auto_shrink(mut self, shrink: [bool; 2]) -> Self {
        self.area = self.area.auto_shrink(shrink);
        self
    }

    pub fn back_to_top(mut self, top: bool) -> Self {
        if top {
            self.area = self.area.vertical_scroll_offset(0.0);
        }
        self
    }

    pub fn stick_to_bottom(mut self, stick: bool) -> Self {
        self.area = self.area.stick_to_bottom(stick);
        self
    }

    pub fn show<R>(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        let out = self.area.show(ui, add);
        if self.vertical_shades {
            paint_vertical_shades(ui, out.inner_rect, out.state.clamped_offset().y, out.content_size.y);
        }
        out
    }

    pub fn show_rows<R>(self, ui: &mut egui::Ui, row_height: f32, total_rows: usize, add: impl FnOnce(&mut egui::Ui, std::ops::Range<usize>) -> R) -> egui::scroll_area::ScrollAreaOutput<R> {
        let out = self.area.show_rows(ui, row_height, total_rows, add);
        if self.vertical_shades {
            paint_vertical_shades(ui, out.inner_rect, out.state.clamped_offset().y, out.content_size.y);
        }
        out
    }
}

fn paint_vertical_shades(ui: &egui::Ui, r: egui::Rect, y: f32, content_h: f32) {
    let c = Color32::from_black_alpha(if ui.visuals().dark_mode { 140 } else { 40 });
    let painter = ui.painter_at(r);
    if y > 0.5 {
        shade(&painter, egui::Rect::from_min_size(r.min, egui::vec2(r.width(), space::M)), c, true);
    }
    if y + r.height() < content_h - 0.5 {
        shade(&painter, egui::Rect::from_min_max(egui::pos2(r.left(), r.bottom() - space::M), r.max), c, false);
    }
}

pub fn scroll<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Scroll::vertical().show(ui, add).inner
}

fn shade(painter: &egui::Painter, r: egui::Rect, c: Color32, down: bool) {
    let (a, b) = if down { (c, Color32::TRANSPARENT) } else { (Color32::TRANSPARENT, c) };
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), a);
    m.colored_vertex(r.right_top(), a);
    m.colored_vertex(r.right_bottom(), b);
    m.colored_vertex(r.left_bottom(), b);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    painter.add(m);
}

pub fn virtual_rows(ui: &mut egui::Ui, row_h: f32, n: usize, row: impl FnMut(&mut egui::Ui, usize)) {
    virtual_rows_to(ui, row_h, n, None, row);
}

pub fn virtual_rows_to(ui: &mut egui::Ui, row_h: f32, n: usize, to: Option<usize>, mut row: impl FnMut(&mut egui::Ui, usize)) {
    if n == 0 {
        return;
    }
    let gap = ui.spacing().item_spacing.y;
    let step = row_h + gap;
    let w = ui.available_width();
    let top = ui.cursor().top();
    if let Some(i) = to.filter(|&i| i < n) {
        let at = egui::Rect::from_min_size(egui::pos2(ui.cursor().left(), top + i as f32 * step), egui::vec2(w, row_h));
        ui.scroll_to_rect(at, Some(egui::Align::Center));
    }
    let clip = ui.clip_rect();
    let first = (((clip.top() - top) / step).floor().max(0.0) as usize).min(n);
    let last = ((((clip.bottom() - top) / step).ceil().max(0.0) as usize) + 1).min(n).max(first);
    if first > 0 {
        ui.allocate_space(egui::vec2(w, first as f32 * step - gap));
    }
    for i in first..last {
        ui.allocate_ui_with_layout(egui::vec2(w, row_h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_min_size(egui::vec2(w, row_h));
            row(ui, i);
        });
    }
    if last < n {
        ui.allocate_space(egui::vec2(w, (n - last) as f32 * step - gap));
    }
}

#[derive(Clone, Copy)]
pub enum Col {
    Fixed(f32),
    Share(f32),
}

pub fn col_width(ui: &egui::Ui, texts: &[&str], button: bool) -> f32 {
    let pad = if button { ui.spacing().button_padding.x * 2.0 + ui.visuals().widgets.inactive.bg_stroke.width * 2.0 + space::S } else { 0.0 };
    let font = egui::TextStyle::Body.resolve(ui.style());
    texts.iter().map(|t| ui.painter().layout_no_wrap(t.to_string(), font.clone(), Color32::WHITE).size().x + pad).fold(0.0, f32::max).ceil()
}

pub fn table(ui: &mut egui::Ui, id: &str, cols: &[Col], header: &[String], rows: usize, mut cell: impl FnMut(&mut egui::Ui, usize, usize)) {
    let (gap, pad) = (space::M, space::S);
    let full = ui.available_width();
    let fixed: f32 = cols.iter().map(|c| if let Col::Fixed(w) = c { *w } else { 0.0 }).sum();
    let shares: f32 = cols.iter().map(|c| if let Col::Share(s) = c { *s } else { 0.0 }).sum();
    let left = (full - fixed - gap * cols.len().saturating_sub(1) as f32 - pad * 2.0).max(0.0);
    let widths: Vec<f32> = cols
        .iter()
        .map(|c| match c {
            Col::Fixed(w) => *w,
            Col::Share(s) => left * s / shares.max(f32::EPSILON),
        })
        .collect();
    let line = |ui: &mut egui::Ui, h: f32, fill: Option<Color32>, salt: usize, add: &mut dyn FnMut(&mut egui::Ui, usize)| {
        let rect = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(full, h));
        if let Some(f) = fill {
            ui.painter().rect_filled(rect, ROW_RADIUS, f);
        }
        let mut x = rect.left() + pad;
        for (c, w) in widths.iter().enumerate() {
            let at = egui::Rect::from_min_size(egui::pos2(x, rect.top()), egui::vec2(*w, h));
            let mut cu = ui.new_child(egui::UiBuilder::new().id_salt((id, salt, c)).max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)));
            cu.set_clip_rect(at.intersect(ui.clip_rect()));
            add(&mut cu, c);
            x += w + gap;
        }
        ui.advance_cursor_after_rect(rect);
    };
    line(ui, ROW, None, usize::MAX, &mut |ui, c| {
        if let Some(h) = header.get(c) {
            ui.label(hint(h.as_str()));
        }
    });
    let rule = ui.cursor().top();
    ui.painter().hline(ui.cursor().left()..=ui.cursor().left() + full, rule, ui.visuals().widgets.noninteractive.bg_stroke);
    let stripe = ui.visuals().faint_bg_color;
    for r in 0..rows {
        line(ui, ROW, (r % 2 == 1).then_some(stripe), r, &mut |ui, c| cell(ui, r, c));
    }
}

pub fn contained<R>(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if ui.is_sizing_pass() {
        return add(ui);
    }
    let room = ui.available_rect_before_wrap();
    let id = ui.scope_id().with("contained");
    let (widened, runaway, was): (bool, bool, f32) = ui.data(|d| d.get_temp(id)).unwrap_or_default();
    let mut child = ui.new_child(egui::UiBuilder::new().id_salt("contained").max_rect(room).layout(*ui.layout()));
    if runaway {
        let clip = egui::Rect::from_x_y_ranges(room.x_range(), ui.clip_rect().y_range());
        child.set_clip_rect(clip.intersect(ui.clip_rect()));
    }
    let r = add(&mut child);
    let used = child.min_rect();
    let wider = used.max.x > room.max.x + 0.5;
    let caught = !runaway && wider && widened && room.width() > was + 0.5;
    let runaway = runaway || caught;
    if caught && cfg!(debug_assertions) {
        crate::log::write(&format!("ui: something in {name} wants {:.0} more than its room, whatever the room; cut to it", used.max.x - room.max.x));
    }
    ui.data_mut(|d| d.insert_temp(id, (wider && !runaway, runaway, room.width())));
    let right = if runaway { used.max.x.min(room.max.x).max(used.min.x) } else { used.max.x };
    ui.advance_cursor_after_rect(egui::Rect::from_min_max(used.min, egui::pos2(right, used.max.y)));
    r
}

pub struct SidePanel {
    p: egui::Panel,
    id: &'static str,
    resizable: bool,
}

pub fn left_panel(id: &'static str) -> SidePanel {
    SidePanel { p: egui::Panel::left(id), id, resizable: true }
}

pub fn right_panel(id: &'static str) -> SidePanel {
    SidePanel { p: egui::Panel::right(id), id, resizable: true }
}

impl SidePanel {
    pub fn frame(mut self, frame: egui::Frame) -> Self {
        self.p = self.p.frame(frame);
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.p = self.p.resizable(resizable);
        self.resizable = resizable;
        self
    }

    pub fn default_size(mut self, size: f32) -> Self {
        self.p = self.p.default_size(size);
        self
    }

    pub fn min_size(mut self, size: f32) -> Self {
        self.p = self.p.min_size(size);
        self
    }

    pub fn show<R>(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<R> {
        if self.resizable {
            let name = format!("the {} panel", self.id);
            self.p.show(ui, |ui| contained(ui, &name, add))
        } else {
            self.p.show(ui, add)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_reports_overflow_and_respects_max_height() {
        let ctx = egui::Context::default();
        let mut short_overflows = true;
        let mut tall_overflows = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let a = Scroll::vertical().id_salt("short").max_height(120.0).show(ui, |ui| {
                ui.allocate_space(egui::vec2(100.0, 40.0));
            });
            short_overflows = a.overflows_y();
            let b = Scroll::vertical().id_salt("tall").max_height(80.0).show(ui, |ui| {
                ui.allocate_space(egui::vec2(100.0, 240.0));
            });
            tall_overflows = b.overflows_y();
        });
        out.textures_delta.clear();
        assert!(!short_overflows);
        assert!(tall_overflows);
    }

    fn widths_with_a_wide_row(resizable: bool) -> (Vec<f32>, Vec<f32>) {
        let ctx = egui::Context::default();
        let (mut panel, mut window) = (Vec::new(), Vec::new());
        let wide = |ui: &mut egui::Ui| {
            let w = ui.available_width() + 6.0;
            ui.allocate_exact_size(egui::vec2(w, ROW), egui::Sense::hover());
        };
        for _ in 0..12 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), ..Default::default() };
            let (mut p, mut w) = (0.0, 0.0);
            let mut out = ctx.run_ui(input, |ui| {
                p = right_panel("props").default_size(340.0).min_size(310.0).show(ui, wide).response.rect.width();
                egui::CentralPanel::default().show(ui, |_| {});
                let ctx = ui.ctx().clone();
                w = crate::ui::window(&ctx, "Wide", egui::Id::unique("wide_window")).default_width(300.0).resizable(resizable).show(&ctx, wide).map_or(0.0, |r| r.response.rect.width());
            });
            out.textures_delta.clear();
            panel.push(p);
            window.push(w);
        }
        (panel, window)
    }

    #[test]
    fn a_wide_row_does_not_widen_its_panel_or_window() {
        for resizable in [true, false] {
            let (panel, window) = widths_with_a_wide_row(resizable);
            assert_eq!(panel[2], panel[11], "the panel grew: {panel:?}");
            assert_eq!(window[2], window[11], "the window (resizable: {resizable}) grew: {window:?}");
        }
    }
}
