use eframe::egui;

use super::state::{is_open, set_open};
use super::tokens::{ROW, ROW_RADIUS, hint, size, space, strong};

pub fn panel_title(ui: &mut egui::Ui, title: impl Into<String>, right: impl FnOnce(&mut egui::Ui)) {
    header(ui, strong(title, size::TITLE), None, None, right);
    ui.add_space(space::S);
}

pub fn group_title(ui: &mut egui::Ui, title: impl Into<String>, about: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(strong(title, size::TITLE));
        if let Some(a) = about {
            info(ui, a);
        }
    });
    ui.add_space(space::M);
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
    let open = is_open(id, false);
    if egui::CollapsingHeader::new(title).id_salt(id).open(Some(open)).show(ui, add).header_response.clicked() {
        set_open(id, !open);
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
    ui.add_space(space::L);
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), egui::Sense::hover());
    ui.painter().hline(r.x_range(), r.center().y, ui.visuals().widgets.noninteractive.bg_stroke);
    ui.add_space(space::L);
}

pub fn section_title(ui: &mut egui::Ui, title: impl Into<String>, count: Option<usize>, right: impl FnOnce(&mut egui::Ui)) {
    if ui.min_rect().height() > 0.0 {
        ui.add_space(space::M);
    }
    header(ui, strong(title, size::SECTION), count, None, right);
}

pub fn section_title_about(ui: &mut egui::Ui, title: impl Into<String>, count: Option<usize>, about: &str, right: impl FnOnce(&mut egui::Ui)) {
    if ui.min_rect().height() > 0.0 {
        ui.add_space(space::M);
    }
    header(ui, strong(title, size::SECTION), count, Some(about), right);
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
        ui.label(strong(title, size::SECTION));
        info(ui, about);
    });
}

pub fn section_after_rule(ui: &mut egui::Ui, title: impl Into<String>, count: Option<usize>, right: impl FnOnce(&mut egui::Ui)) {
    group_gap(ui);
    header(ui, strong(title, size::SECTION), count, None, right);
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
        let hot = ui.rect_contains_pointer(ui.max_rect());
        let bg = if hot { ui.visuals().widgets.hovered.weak_bg_fill } else { ui.visuals().faint_bg_color };
        ui.painter().rect_filled(ui.max_rect(), ROW_RADIUS, bg);
        ui.spacing_mut().item_spacing.x = space::S;
        ui.add_space(space::XS);
        right(ui);
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.add_space(space::XS);
            let click = |ui: &mut egui::Ui, label: egui::Label| ui.add(label.sense(egui::Sense::click()).selectable(false)).clicked();
            clicked |= click(ui, egui::Label::new(egui::RichText::new(crate::icons::icon(if open { "chevron-down" } else { "chevron-right" })).size(size::ROW_ICON).weak()));
            clicked |= click(ui, egui::Label::new(strong(title, size::SECTION)).truncate());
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
