use eframe::egui::{self, RichText};

use super::tokens::{Status, color, size, space};

pub fn primary_button(ui: &mut egui::Ui, label: impl Into<String>) -> egui::Response {
    primary_button_if(ui, true, label)
}

pub fn primary_button_if(ui: &mut egui::Ui, on: bool, label: impl Into<String>) -> egui::Response {
    ui.add_enabled(on, egui::Button::new(RichText::new(label.into()).strong()))
}

pub fn submit_button(ui: &mut egui::Ui, on: bool, label: impl Into<String>, field: &egui::Response) -> bool {
    let keys = crate::icons::shortcut("Cmd+Enter");
    let go = primary_button_if(ui, on, label).on_hover_text(crate::i18n::trf("{keys} in the field", &[("keys", &keys)])).clicked();
    go || (on && field.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && i.modifiers.command))
}

#[allow(dead_code)]
pub fn destructive_button(ui: &mut egui::Ui, label: impl Into<String>) -> egui::Response {
    destructive_button_if(ui, true, label)
}

pub fn destructive_button_if(ui: &mut egui::Ui, on: bool, label: impl Into<String>) -> egui::Response {
    let ink = color::status_ink(ui, Status::Error);
    ui.add_enabled(on, egui::Button::new(RichText::new(label.into()).color(ink)))
}

pub fn toolbar_button(icon: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(crate::icons::icon(icon)).size(size::ICON + 1.0)).frame_when_inactive(false).min_size(egui::Vec2::splat(super::tokens::control::BTN_TOOLBAR))
}

pub fn toolbar_toggle(icon: &str, on: bool) -> egui::Button<'static> {
    toolbar_button(icon).selected(on).frame_when_inactive(on)
}

pub fn square_icon_button(ui: &mut egui::Ui, icon: &str, on: bool) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(space::S, 0.0);
        ui.add(egui::Button::new(RichText::new(crate::icons::icon(icon)).size(size::ICON)).selected(on).min_size(egui::Vec2::splat(super::tokens::ROW)))
    })
    .inner
}

pub fn stepper(ui: &mut egui::Ui, less: bool, more: bool, middle: impl FnOnce(&mut egui::Ui)) -> i32 {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = space::XS;
        let side = egui::Vec2::splat(super::tokens::ROW);
        let mut step = 0;
        if ui.add_enabled(less, egui::Button::new(crate::icons::icon("minus")).min_size(side)).clicked() {
            step = -1;
        }
        middle(ui);
        if ui.add_enabled(more, egui::Button::new(crate::icons::icon("plus")).min_size(side)).clicked() {
            step = 1;
        }
        step
    })
    .inner
}

#[allow(dead_code)]
pub fn segmented<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, options: &[(T, &str)]) -> bool {
    if let Some(next) = segmented_pick(ui, *current, options) {
        *current = next;
        true
    } else {
        false
    }
}

pub fn select<'a>(id_salt: impl egui::AsIdSalt) -> Select<'a> {
    Select(egui::ComboBox::from_id_salt(id_salt).icon(|ui, rect, _visuals, _open| {
        let font = egui::FontId::proportional(super::tokens::size::ROW_ICON);
        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, crate::icons::icon("chevron-down"), font, ui.visuals().weak_text_color());
    }))
}

#[must_use = "show it with show_ui"]
pub struct Select<'a>(egui::ComboBox<'a>);

impl<'a> Select<'a> {
    pub fn selected_text(self, text: impl egui::IntoAtoms<'a>) -> Self {
        Self(self.0.selected_text(text))
    }
    pub fn width(self, width: f32) -> Self {
        Self(self.0.width(width))
    }
    pub fn height(self, height: f32) -> Self {
        Self(self.0.height(height))
    }
    pub fn truncate(self) -> Self {
        Self(self.0.truncate())
    }
    pub fn close_behavior(self, behavior: egui::PopupCloseBehavior) -> Self {
        Self(self.0.close_behavior(behavior))
    }
    pub fn show_ui<R>(self, ui: &mut egui::Ui, menu: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<Option<R>> {
        ui.scope(|ui| {
            super::inputs::input_fill(ui);
            let w = &mut ui.visuals_mut().widgets;
            w.open.weak_bg_fill = w.open.bg_fill;
            self.0.show_ui(ui, menu)
        })
        .inner
    }
}

pub fn segmented_pick<T: PartialEq + Copy, S: AsRef<str>>(ui: &mut egui::Ui, current: T, options: &[(T, S)]) -> Option<T> {
    let mut picked = None;
    if options.len() > 3 {
        let w = select_width(ui, options.iter().map(|o| o.1.as_ref()));
        let shown = options.iter().find(|o| o.0 == current).map_or("", |o| o.1.as_ref());
        select(ui.next_auto_id()).selected_text(shown).width(w.min(ui.available_width())).truncate().show_ui(ui, |ui| {
            for (val, label) in options {
                if ui.selectable_label(*val == current, label.as_ref()).clicked() && *val != current {
                    picked = Some(*val);
                }
            }
        });
        return picked;
    }
    segments(ui, |s| {
        for (val, label) in options {
            let on = current == *val;
            if s.add(on, label.as_ref()).clicked() && !on {
                picked = Some(*val);
            }
        }
    });
    picked
}

pub fn select_width<'a>(ui: &egui::Ui, labels: impl IntoIterator<Item = &'a str>) -> f32 {
    let widest = labels.into_iter().map(|l| text_width(ui, l)).fold(0.0, f32::max);
    widest + 2.0 * ui.spacing().button_padding.x + ui.spacing().icon_width + ui.spacing().icon_spacing
}

fn text_width(ui: &egui::Ui, text: &str) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    ui.fonts_mut(|f| f.layout_no_wrap(text.to_string(), font, egui::Color32::WHITE).size().x)
}

pub fn segments<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut Segments<'_>) -> R) -> R {
    let v = ui.visuals();
    let (track, raised) = if v.dark_mode { (v.extreme_bg_color, v.widgets.inactive.weak_bg_fill) } else { (v.faint_bg_color, v.extreme_bg_color) };
    let (rim, edge, weak) = (v.widgets.inactive.bg_stroke, v.widgets.noninteractive.bg_stroke, v.weak_text_color());
    egui::Frame::new()
        .fill(track)
        .stroke(rim)
        .corner_radius(super::tokens::radius::L)
        .inner_margin(SEGMENTS_INSET)
        .show(ui, |ui| {
            let s = ui.spacing_mut();
            s.item_spacing = egui::vec2(space::XS, space::XS);
            s.button_padding.y = 0.0;
            s.interact_size.y = super::tokens::ROW - 2.0 * (SEGMENTS_INSET + rim.width);
            ui.horizontal_wrapped(|ui| {
                let w = &mut ui.visuals_mut().widgets;
                w.inactive.fg_stroke.color = weak;
                w.inactive.bg_stroke.width = edge.width;
                for st in [&mut w.hovered, &mut w.active] {
                    st.weak_bg_fill = track.lerp_to_gamma(raised, 0.5);
                    st.bg_stroke = egui::Stroke::new(edge.width, egui::Color32::TRANSPARENT);
                    st.expansion = 0.0;
                }
                add(&mut Segments { ui, raised, edge })
            })
            .inner
        })
        .inner
}

const SEGMENTS_INSET: f32 = 1.0;

pub fn segments_width(ui: &egui::Ui, labels: &[&str]) -> f32 {
    let pad = 2.0 * ui.spacing().button_padding.x;
    let texts: f32 = labels.iter().map(|l| text_width(ui, l) + pad).sum();
    let rim = ui.visuals().widgets.inactive.bg_stroke.width;
    texts + space::XS * labels.len().saturating_sub(1) as f32 + 2.0 * (SEGMENTS_INSET + rim)
}

pub struct Segments<'u> {
    ui: &'u mut egui::Ui,
    raised: egui::Color32,
    edge: egui::Stroke,
}

impl Segments<'_> {
    pub fn add(&mut self, on: bool, text: impl Into<String>) -> egui::Response {
        let text = RichText::new(text.into());
        let b = if on {
            egui::Button::new(text.color(self.ui.visuals().strong_text_color())).selected(true).fill(self.raised).stroke(self.edge)
        } else {
            egui::Button::new(text).selected(false).frame_when_inactive(false)
        };
        self.ui.add(b)
    }
}

pub fn choice_group(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.add_space(space::S);
    ui.label(super::tokens::hint(label));
    add(ui);
}

#[allow(dead_code)]
pub fn chip_button(ui: &mut egui::Ui, label: impl Into<String>) -> egui::Response {
    ui.small_button(label.into())
}

pub fn value_chip(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let x = RichText::new(crate::icons::icon("x")).size(size::SMALL).color(ui.visuals().weak_text_color());
    let was = ui.spacing().button_padding;
    ui.spacing_mut().button_padding = egui::vec2(space::S + space::XS, 0.0);
    let r = ui.add(egui::Button::new((label, x)).corner_radius(super::tokens::CHIP_RADIUS).min_size(egui::vec2(0.0, super::tokens::CHIP)));
    ui.spacing_mut().button_padding = was;
    r
}

pub fn wide_button(ui: &mut egui::Ui, on: bool, text: impl Into<egui::WidgetText>) -> egui::Response {
    let size = egui::vec2(ui.available_width(), super::tokens::ROW);
    ui.add_enabled_ui(on, |ui| ui.add_sized(size, egui::Button::new(text))).inner
}

pub fn icon_button(ui: &mut egui::Ui, icon: &str) -> egui::Response {
    icon_button_if(ui, true, icon)
}

pub fn icon_button_if(ui: &mut egui::Ui, on: bool, icon: &str) -> egui::Response {
    ui.add_enabled(on, egui::Button::new(crate::icons::icon(icon)).frame(false))
}

pub fn row_icon(ui: &mut egui::Ui, icon: &str) -> egui::Response {
    row_icon_if(ui, true, icon)
}

pub fn row_icon_if(ui: &mut egui::Ui, on: bool, icon: &str) -> egui::Response {
    ui.add_enabled(on, egui::Button::new(RichText::new(crate::icons::icon(icon)).size(size::ROW_ICON)).frame(false))
}

pub fn row_icon_button_if(ui: &mut egui::Ui, on: bool, icon: &str) -> egui::Response {
    ui.scope(|ui| {
        ui.spacing_mut().button_padding = egui::vec2(space::XS + 1.0, 1.0);
        ui.add_enabled(on, egui::Button::new(crate::icons::icon(icon)).frame(true).frame_when_inactive(false))
    })
    .inner
}

pub fn square_icon(ui: &mut egui::Ui, icon: &str) -> egui::Response {
    let text = RichText::new(crate::icons::icon(icon)).size(size::ICON).color(ui.visuals().weak_text_color());
    ui.add(egui::Button::new(text).frame(true).frame_when_inactive(false).min_size(egui::vec2(super::tokens::ROW, super::tokens::ROW)))
}

pub fn either(ui: &mut egui::Ui, on: &mut bool, left: impl Into<String>, right: impl Into<String>) -> egui::Response {
    let (left, right) = (left.into(), right.into());
    let r = ui.scope(|ui| segmented_pick(ui, *on, &[(false, left.as_str()), (true, right.as_str())]));
    let mut resp = r.response;
    if let Some(v) = r.inner {
        *on = v;
        resp.mark_changed();
    }
    resp
}

pub fn menu_with<'a, R>(ui: &mut egui::Ui, button: egui::Button<'a>, stays: bool, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::InnerResponse<Option<R>> {
    use egui::containers::menu::{MenuConfig, SubMenuButton, is_in_menu};
    if is_in_menu(ui) {
        let (r, inner) = SubMenuButton::from_button(button).ui(ui, add);
        return egui::InnerResponse::new(inner.map(|i| i.inner), r);
    }
    let button = ui.add(button);
    let mut config = MenuConfig::find(ui);
    if stays {
        config = config.close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    }
    let inner = egui::Popup::menu(&button)
        .gap(space::XS)
        .close_behavior(config.close_behavior)
        .style(config.style.clone())
        .info(egui::UiStackInfo::new(egui::UiKind::Menu).with_tag_value(MenuConfig::MENU_CONFIG_TAG, config))
        .show(add);
    egui::InnerResponse::new(inner.map(|i| i.inner), button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segmented_keeps_current_when_unclicked() {
        let ctx = egui::Context::default();
        let mut pick = 1u8;
        let mut changed = true;
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            changed = segmented(ui, &mut pick, &[(0, "First"), (1, "Second")]);
        });
        out.textures_delta.clear();
        assert!(!changed);
        assert_eq!(pick, 1);
    }

    #[test]
    fn segments_stay_put_under_the_pointer() {
        let ctx = egui::Context::default();
        super::super::style::apply(&ctx);
        let frame = |pointer: Option<egui::Pos2>| {
            let mut raw = egui::RawInput::default();
            raw.events.extend(pointer.map(egui::Event::PointerMoved));
            let mut rects = Vec::new();
            ctx.run_ui(raw, |ui| {
                segments(ui, |s| {
                    for (i, name) in ["Shaded", "Color", "Wireframe"].into_iter().enumerate() {
                        rects.push(s.add(i == 0, name).rect);
                    }
                });
            })
            .textures_delta
            .clear();
            rects
        };
        let still = frame(None);
        for r in still.clone() {
            frame(Some(r.center()));
            assert_eq!(frame(Some(r.center())), still, "pointing at {r:?}");
        }
    }
}
