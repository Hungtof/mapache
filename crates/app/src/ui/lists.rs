use eframe::egui::{self, FontId, RichText, Stroke};

use super::chrome::user_link;
use super::tokens::{ROW, ROW_RADIUS, color, hint, size, space, stroke};

#[derive(Clone, Copy)]
#[allow(dead_code)]
pub struct RowOpts {
    pub height: f32,
    pub width: Option<f32>,
    pub selected: bool,
    pub soft: bool,
    pub draggable: bool,
    pub flash: f32,
}

#[allow(dead_code)]
impl RowOpts {
    pub fn new(height: f32) -> Self {
        Self { height, width: None, selected: false, soft: false, draggable: false, flash: 0.0 }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    pub fn soft(mut self, soft: bool) -> Self {
        self.soft = soft;
        self
    }

    pub fn draggable(mut self, draggable: bool) -> Self {
        self.draggable = draggable;
        self
    }

    pub fn flash(mut self, flash: f32) -> Self {
        self.flash = flash.clamp(0.0, 1.0);
        self
    }
}

pub fn row_with(ui: &mut egui::Ui, opts: RowOpts) -> (egui::Rect, egui::Response) {
    let w = opts.width.unwrap_or_else(|| ui.available_width());
    let sense = if opts.draggable { egui::Sense::click_and_drag() } else { egui::Sense::click() };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, opts.height), sense);
    let v = ui.visuals();
    if opts.selected {
        if opts.soft {
            ui.painter().rect_filled(rect, ROW_RADIUS, color::accent_soft(ui));
        } else {
            ui.painter().rect(rect, ROW_RADIUS, color::accent_fill(ui), color::accent_edge(ui), egui::StrokeKind::Inside);
        }
    } else if opts.flash > 0.0 {
        ui.painter().rect_filled(rect, ROW_RADIUS, color::accent_indicator(ui).gamma_multiply(0.25 * opts.flash));
    } else if ui.rect_contains_pointer(rect) {
        ui.painter().rect_filled(rect, ROW_RADIUS, v.widgets.hovered.weak_bg_fill);
    }
    (rect, resp)
}

pub fn row(ui: &mut egui::Ui, h: f32, selected: bool) -> (egui::Rect, egui::Response) {
    row_with(ui, RowOpts::new(h).selected(selected))
}

pub fn row_sized(ui: &mut egui::Ui, size: egui::Vec2, selected: bool, soft: bool) -> (egui::Rect, egui::Response) {
    row_with(ui, RowOpts::new(size.y).width(size.x).selected(selected).soft(soft))
}

pub fn list_row(ui: &mut egui::Ui, selected: bool, text: &str, weak: bool) -> egui::Response {
    list_row_note(ui, selected, text, "", weak)
}

pub fn list_row_note(ui: &mut egui::Ui, selected: bool, text: &str, note: &str, weak: bool) -> egui::Response {
    list_row_actions(ui, selected, text, note, weak, &[]).0
}

pub fn list_row_actions(ui: &mut egui::Ui, selected: bool, text: &str, note: &str, weak: bool, icons: &[&str]) -> (egui::Response, Vec<egui::Response>) {
    let (rect, resp) = row(ui, ROW, selected);
    let icons = if ui.rect_contains_pointer(rect) { icons } else { &[] };
    let room = icons.len() as f32 * ROW;
    let v = ui.visuals();
    let color = if selected {
        v.selection.stroke.color
    } else if weak {
        v.weak_text_color()
    } else {
        v.text_color()
    };
    let font = FontId::proportional(size::BODY);
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_string(), font.clone(), color);
    if !note.is_empty() {
        job.append(&format!(" · {note}"), 0.0, egui::TextFormat::simple(font, v.weak_text_color()));
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 2.0 * space::M - room);
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let pos = egui::pos2(rect.left() + space::M, rect.center().y - galley.size().y / 2.0);
    ui.painter().galley(pos, galley, color);
    let mut out = Vec::new();
    for (i, icon) in icons.iter().enumerate() {
        let at = egui::Rect::from_min_size(egui::pos2(rect.right() - room + i as f32 * ROW, rect.top()), egui::vec2(ROW, rect.height()));
        out.push(ui.put(at, egui::Button::new(crate::icons::icon(icon)).frame(true).frame_when_inactive(false)));
    }
    (resp, out)
}

pub fn drop_line(ui: &egui::Ui, x_range: egui::Rangef, y: f32) {
    let accent = color::accent_indicator(ui);
    ui.painter().hline(x_range, y, Stroke::new(stroke::STRONG, accent));
    ui.painter().circle_filled(egui::pos2(x_range.min + 4.0, y), 4.0, accent);
}

pub fn comment_row(ui: &mut egui::Ui, web: &str, user: &str, meta: &str, body: &str) {
    ui.horizontal_wrapped(|ui| {
        if user.is_empty() || user == "anonymous" {
            ui.label(RichText::new(crate::i18n::tr("anonymous")).weak());
        } else {
            user_link(ui, web, user);
        }
        if !meta.is_empty() {
            ui.label(hint(meta));
        }
    });
    if !body.is_empty() {
        ui.label(body);
    }
    ui.add_space(space::S);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_with_supports_draggable_and_flash() {
        let ctx = egui::Context::default();
        let mut rect = egui::Rect::NOTHING;
        let mut draggable_sense = false;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            let (r, resp) = row_with(ui, RowOpts::new(ROW).width(200.0).draggable(true).flash(0.5));
            rect = r;
            draggable_sense = resp.sense.senses_drag();
        });
        out.textures_delta.clear();
        assert_eq!(rect.height(), ROW);
        assert_eq!(rect.width(), 200.0);
        assert!(draggable_sense);
    }
}
