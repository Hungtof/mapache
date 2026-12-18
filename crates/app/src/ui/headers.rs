use eframe::egui;

use super::state::{is_open, set_open};
use super::tokens::{ROW, ROW_RADIUS, hint, size, space, strong};

pub fn panel_title(ui: &mut egui::Ui, title: impl Into<String>, right: impl FnOnce(&mut egui::Ui)) {
    header(ui, strong(title, size::TITLE), None, None, right);
    ui.add_space(space::S);
}

pub fn panel_title_with(ui: &mut egui::Ui, title: impl FnOnce(&mut egui::Ui), right: impl FnOnce(&mut egui::Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(egui::vec2(w, ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.set_min_size(egui::vec2(w, ROW));
        right(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), title);
    });
    ui.add_space(space::S);
}

pub fn group_title(ui: &mut egui::Ui, title: impl Into<String>, about: Option<&str>) {
    ui.horizontal(|ui| {
        let text = section_text(ui, title);
        ui.label(text);
        if let Some(a) = about {
            info(ui, a);
        }
    });
    ui.add_space(space::XS);
}

pub fn info(ui: &mut egui::Ui, text: impl Into<String>) -> egui::Response {
    let text = text.into();
    let i = egui::RichText::new(crate::icons::icon("info")).size(size::ROW_ICON).color(ui.visuals().weak_text_color());
    ui.add(egui::Label::new(i).sense(egui::Sense::hover()).selectable(false)).on_hover_ui(|ui| {
        ui.set_max_width(ROW * 14.0);
        ui.label(text);
    })
}

pub fn fold(ui: &mut egui::Ui, id: &str, title: impl Into<egui::WidgetText>, add: impl FnOnce(&mut egui::Ui)) {
    let mut open = is_open(id, false);
    let clicked = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = space::XS;
            let chevron = egui::RichText::new(crate::icons::icon(if open { "chevron-down" } else { "chevron-right" })).size(size::ROW_ICON).weak();
            let click = |ui: &mut egui::Ui, label: egui::Label| ui.add(label.sense(egui::Sense::click()).selectable(false)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
            click(ui, egui::Label::new(chevron)) | click(ui, egui::Label::new(title))
        })
        .inner;
    if clicked {
        open = !open;
        set_open(id, open);
    }
    if open {
        ui.indent(id, add);
    }
}

pub fn show_more(ui: &mut egui::Ui, id: &str, text: impl Into<String>, open_text: impl Into<String>, add: impl FnOnce(&mut egui::Ui)) {
    let open = is_open(id, false);
    ui.add_space(space::S);
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW), egui::Sense::click());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    if ui.is_rect_visible(rect) {
        let v = ui.visuals();
        if r.hovered() {
            ui.painter().rect_filled(rect, ROW_RADIUS, v.widgets.hovered.weak_bg_fill);
        }
        let edge = rect.shrink(0.5);
        let corners = vec![edge.left_top(), edge.right_top(), edge.right_bottom(), edge.left_bottom(), edge.left_top()];
        ui.painter().extend(egui::Shape::dashed_line(&corners, egui::Stroke::new(1.0, v.widgets.inactive.bg_stroke.color), 4.0, 3.0));
        let ink = if r.hovered() { v.text_color() } else { v.weak_text_color() };
        let words = if open { open_text.into() } else { text.into() };
        let chevron = crate::icons::icon(if open { "chevron-up" } else { "chevron-down" });
        let galley = ui.painter().layout_no_wrap(format!("{words}  {chevron}"), egui::FontId::proportional(size::BODY), ink);
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    }
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, if open { "open" } else { "closed" }));
    let open = if r.clicked() {
        set_open(id, !open);
        !open
    } else {
        open
    };
    if open {
        ui.add_space(space::S);
        add(ui);
    }
}

pub fn more(ui: &mut egui::Ui, id: &str) -> bool {
    let open = is_open(id, false);
    let color = if open { ui.visuals().text_color() } else { ui.visuals().weak_text_color() };
    let i = egui::RichText::new(crate::icons::icon("ellipsis")).size(size::ROW_ICON).color(color);
    let tip = if open { crate::i18n::tr("Show less") } else { crate::i18n::tr("Show more") };
    let r = ui.add(egui::Label::new(i).sense(egui::Sense::click()).selectable(false)).on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(tip);
    if r.clicked() {
        set_open(id, !open);
        return !open;
    }
    open
}

pub fn more_text(ui: &mut egui::Ui, text: impl Into<String>) {
    ui.spacing_mut().indent = space::L;
    ui.indent(ui.next_auto_id(), |ui| {
        ui.add(egui::Label::new(hint(text)).wrap());
    });
}

pub fn indent_marked(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui, &mut Vec<egui::Rect>)) {
    let mut rows = Vec::new();
    let left = ui.indent(id, |ui| {
        add(ui, &mut rows);
        ui.max_rect().left()
    });
    let x = left.inner - 0.5 * ui.spacing().indent;
    for r in rows {
        ui.painter().circle_filled(egui::pos2(x, r.center().y), 3.0, ui.visuals().weak_text_color());
    }
}

pub fn group_gap(ui: &mut egui::Ui) {
    ui.add_space(space::XL + space::S);
}

pub fn section_rule(ui: &mut egui::Ui) {
    let w = 2.0;
    let y = ui.cursor().top() + w / 2.0;
    ui.painter().hline(ui.max_rect().x_range(), y, egui::Stroke::new(w, super::tokens::color::border_default(ui)));
    ui.add_space(w);
}

fn section_text(ui: &egui::Ui, title: impl Into<String>) -> egui::RichText {
    strong(title.into().to_uppercase(), size::CAPS).extra_letter_spacing(0.6).color(ui.visuals().strong_text_color())
}

pub fn section_title(ui: &mut egui::Ui, title: impl Into<String>, count: Option<usize>, right: impl FnOnce(&mut egui::Ui)) {
    if ui.min_rect().height() > 0.0 {
        ui.add_space(space::M);
    }
    let text = section_text(ui, title);
    header(ui, text, count, None, right);
}

pub fn section_title_about(ui: &mut egui::Ui, title: impl Into<String>, count: Option<usize>, about: &str, right: impl FnOnce(&mut egui::Ui)) {
    if ui.min_rect().height() > 0.0 {
        ui.add_space(space::M);
    }
    let text = section_text(ui, title);
    header(ui, text, count, Some(about), right);
}

pub fn section_title_info(ui: &mut egui::Ui, title: impl Into<String>, about: &str) {
    ui.add_space(space::M);
    info_header(ui, title, about);
}

pub fn section_info_after_rule(ui: &mut egui::Ui, title: impl Into<String>, about: &str) {
    group_gap(ui);
    info_header(ui, title, about);
}

fn info_header(ui: &mut egui::Ui, title: impl Into<String>, about: &str) {
    ui.horizontal(|ui| {
        ui.set_min_height(ROW);
        ui.label(section_text(ui, title));
        info(ui, about);
    });
}

pub fn section_after_rule(ui: &mut egui::Ui, title: impl Into<String>, count: Option<usize>, right: impl FnOnce(&mut egui::Ui)) {
    group_gap(ui);
    let text = section_text(ui, title);
    header(ui, text, count, None, right);
}

pub fn collapsible(ui: &mut egui::Ui, id: &str, title: impl Into<String>, count: Option<usize>, right: impl FnOnce(&mut egui::Ui)) -> bool {
    collapsible_with(ui, id, title, count, true, right)
}

pub fn collapsible_with(ui: &mut egui::Ui, id: &str, title: impl Into<String>, count: Option<usize>, open: bool, right: impl FnOnce(&mut egui::Ui)) -> bool {
    let open = is_open(id, open);
    ui.add_space(space::S);
    let w = ui.available_width();
    let mut clicked = false;
    ui.allocate_ui_with_layout(egui::vec2(w, ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.set_min_size(egui::vec2(w, ROW));
        if ui.rect_contains_pointer(ui.max_rect()) {
            ui.painter().rect_filled(ui.max_rect(), ROW_RADIUS, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        ui.spacing_mut().item_spacing.x = space::S;
        ui.add_space(space::XS);
        right(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(space::XS);
            let click = |ui: &mut egui::Ui, label: egui::Label| ui.add(label.sense(egui::Sense::click()).selectable(false)).clicked();
            clicked |= click(ui, egui::Label::new(egui::RichText::new(crate::icons::icon(if open { "chevron-down" } else { "chevron-right" })).size(size::CAPS + 1.0).color(super::tokens::color::ink_tertiary(ui))));
            let text = section_text(ui, title);
            clicked |= click(ui, egui::Label::new(text).truncate());
            if let Some(n) = count {
                clicked |= click(ui, egui::Label::new(hint(n.to_string())));
            }
        });
    });
    let open = if clicked {
        set_open(id, !open);
        !open
    } else {
        open
    };
    if open {
        ui.add_space(space::XS);
    }
    open
}

fn header(ui: &mut egui::Ui, title: egui::RichText, count: Option<usize>, about: Option<&str>, right: impl FnOnce(&mut egui::Ui)) {
    let w = ui.available_width();
    ui.allocate_ui_with_layout(egui::vec2(w, ROW), egui::Layout::right_to_left(egui::Align::Center), |ui| {
        ui.set_min_size(egui::vec2(w, ROW));
        right(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            let full = title.text().to_string();
            ui.add(egui::Label::new(title).truncate()).on_hover_text(full);
            if let Some(n) = count {
                ui.label(hint(n.to_string()));
            }
            if let Some(about) = about {
                info(ui, about);
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_button_and_show_more_keep_their_panels_width() {
        let ctx = egui::Context::default();
        let mut widths = Vec::new();
        for _ in 0..12 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(1200.0, 800.0))), ..Default::default() };
            let mut w = 0.0;
            let mut out = ctx.run_ui(input, |ui| {
                w = crate::ui::right_panel("props")
                    .default_size(340.0)
                    .min_size(310.0)
                    .show(ui, |ui| {
                        let title = |ui: &mut egui::Ui| {
                            let chevron = egui::RichText::new(crate::icons::icon("chevron-down")).size(size::ROW_ICON).weak();
                            ui.add(egui::Button::new(strong("A type with a rather long name to cut", size::TITLE)).right_text(chevron).truncate());
                        };
                        panel_title_with(ui, title, |ui| {
                            ui.add(egui::Button::new(crate::icons::icon("history")).min_size(egui::vec2(ROW, ROW)));
                        });
                        show_more(ui, "test.more", "Show 54 more fields", "Hide 54 fields", |ui| {
                            ui.label("A field");
                        });
                    })
                    .response
                    .rect
                    .width();
                egui::CentralPanel::default().show(ui, |_| {});
            });
            out.textures_delta.clear();
            widths.push(w);
        }
        assert!(widths.iter().all(|w| (*w - widths[0]).abs() < 0.5), "the panel's width changed: {widths:?}");
        assert!(widths[0] <= 341.0, "wider than it starts: {widths:?}");
    }
}
