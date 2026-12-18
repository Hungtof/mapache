use eframe::egui::{self, Color32, FontFamily, FontId};

pub const SEMIBOLD: &str = "semibold";

pub mod space {
    pub const XS: f32 = 2.0;
    pub const S: f32 = 4.0;
    pub const M: f32 = 8.0;
    pub const L: f32 = 12.0;
    pub const XL: f32 = 16.0;
}

pub const MARGIN: f32 = space::L;
pub const ROW: f32 = 24.0;
pub const CHIP: f32 = 22.0;

pub const CHIP_RADIUS: f32 = 4.0;
pub const ROW_RADIUS: f32 = radius::M;

#[allow(dead_code)]
pub mod size {
    pub const MICRO: f32 = 10.0;
    pub const SMALL: f32 = 11.5;
    pub const MONO: f32 = 12.0;
    pub const LABEL: f32 = 12.5;
    pub const BODY: f32 = 13.0;
    pub const SECTION: f32 = 13.0;
    pub const CAPS: f32 = 11.0;
    pub const TITLE: f32 = 15.0;
    pub const ROW_ICON: f32 = 14.0;
    pub const ICON: f32 = 15.0;
}

#[allow(dead_code)]
pub mod radius {
    pub const XS: f32 = 2.0;
    pub const S: f32 = 3.0;
    pub const M: f32 = 5.0;
    pub const L: f32 = 8.0;
    pub const PILL: f32 = 999.0;
}

#[allow(dead_code)]
pub mod control {
    pub const ROW: f32 = 24.0;
    pub const ROW_TALL: f32 = 30.0;
    pub const BTN_TOOLBAR: f32 = 28.0;
}

#[allow(dead_code)]
pub mod width {
    pub const NUM_SM: f32 = 48.0;
    pub const NUM_MD: f32 = 84.0;
    pub const INPUT_SM: f32 = 160.0;
    pub const INPUT_MD: f32 = 260.0;
    pub const INPUT_LG: f32 = 320.0;
    pub const MODAL_SM: f32 = 420.0;
    pub const MODAL_MD: f32 = 480.0;
    pub const MODAL_LG: f32 = 560.0;
}

#[allow(dead_code)]
pub mod stroke {
    pub const HAIRLINE: f32 = 1.0;
    pub const EMPHASIS: f32 = 1.5;
    pub const STRONG: f32 = 2.0;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Status {
    Info,
    Good,
    Warning,
    Error,
}

pub const ACCENT: Color32 = Color32::BLACK;

pub const WARNING: Color32 = Color32::from_rgb(0xe8, 0xb0, 0x3c);
pub const ERROR: Color32 = Color32::from_rgb(0xe0, 0x55, 0x55);
pub const GOOD: Color32 = Color32::from_rgb(0x5c, 0xc8, 0x6e);

#[allow(dead_code)]
pub mod color {
    use super::{Color32, Status, error, good, indicator, ink_on, warning};
    use crate::ui::style::window_fill;
    use eframe::egui;

    pub fn surface_panel(ui: &egui::Ui) -> Color32 {
        ui.visuals().panel_fill
    }

    pub fn surface_window(ui: &egui::Ui) -> Color32 {
        window_fill(ui.visuals())
    }

    pub fn surface_popup(ui: &egui::Ui) -> Color32 {
        ui.visuals().window_fill
    }

    pub fn surface_subtle(ui: &egui::Ui) -> Color32 {
        ui.visuals().faint_bg_color
    }

    pub fn surface_sunken(ui: &egui::Ui) -> Color32 {
        ui.visuals().extreme_bg_color
    }

    pub fn border_subtle(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(54, 54, 60) } else { Color32::from_rgb(228, 228, 231) }
    }

    pub fn border_default(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(78, 78, 86) } else { Color32::from_rgb(180, 180, 188) }
    }

    pub fn border_strong(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(110, 110, 118) } else { Color32::from_rgb(140, 140, 148) }
    }

    pub fn border_emphasis(ui: &egui::Ui) -> Color32 {
        ui.visuals().strong_text_color()
    }

    pub fn ink_primary(ui: &egui::Ui) -> Color32 {
        ui.visuals().text_color()
    }

    pub fn ink_strong(ui: &egui::Ui) -> Color32 {
        ui.visuals().strong_text_color()
    }

    pub fn ink_secondary(ui: &egui::Ui) -> Color32 {
        ui.visuals().weak_text_color()
    }

    pub fn ink_tertiary(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(130, 130, 139) } else { Color32::from_rgb(107, 107, 116) }
    }

    pub fn row_hover(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(31, 31, 35) } else { Color32::from_rgb(244, 244, 246) }
    }

    pub fn ink_on_accent(ui: &egui::Ui) -> Color32 {
        ink_on(ui.visuals().selection.bg_fill)
    }

    pub fn ink_link(ui: &egui::Ui) -> Color32 {
        ui.visuals().hyperlink_color
    }

    pub fn accent_fill(ui: &egui::Ui) -> Color32 {
        ui.visuals().selection.bg_fill
    }

    pub fn accent_edge(ui: &egui::Ui) -> egui::Stroke {
        let fill = ui.visuals().selection.bg_fill;
        let [r, g, b, _] = fill.to_array();
        let dark_fill = (r as u32 + g as u32 + b as u32) < 3 * 48;
        if ui.visuals().dark_mode && dark_fill { egui::Stroke::new(1.0, Color32::from_white_alpha(36)) } else { egui::Stroke::NONE }
    }

    pub fn accent_soft(ui: &egui::Ui) -> Color32 {
        let factor = if ui.visuals().dark_mode { 0.28 } else { 0.16 };
        ui.visuals().selection.bg_fill.gamma_multiply(factor)
    }

    pub fn accent_indicator(ui: &egui::Ui) -> Color32 {
        indicator(ui)
    }

    pub fn status_ink(ui: &egui::Ui, status: Status) -> Color32 {
        match status {
            Status::Info => ui.visuals().weak_text_color(),
            Status::Good => good(ui),
            Status::Warning => warning(ui),
            Status::Error => error(ui),
        }
    }

    pub fn status_fill(ui: &egui::Ui, status: Status) -> Color32 {
        let factor = if ui.visuals().dark_mode { 0.18 } else { 0.14 };
        status_ink(ui, status).gamma_multiply(factor)
    }
}

#[allow(dead_code)]
pub mod diagram {
    use eframe::egui::{self, Color32};

    pub fn asphalt(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_gray(60) } else { Color32::from_gray(76) }
    }

    pub fn asphalt_edge(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_gray(86) } else { Color32::from_gray(44) }
    }

    pub fn curb(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_gray(150) } else { Color32::from_gray(58) }
    }

    pub fn marking_white() -> Color32 {
        Color32::from_gray(235)
    }

    pub fn marking_yellow() -> Color32 {
        Color32::from_rgb(0xe8, 0xc4, 0x3c)
    }

    pub fn sidewalk_path(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(0xe8, 0xd9, 0xb8) } else { Color32::from_rgb(0x8c, 0x6d, 0x32) }
    }

    pub fn selection_on_dark() -> Color32 {
        Color32::WHITE
    }

    pub fn focus_on_dark() -> Color32 {
        Color32::from_rgb(0xff, 0xd0, 0x40)
    }

    pub fn canvas_bg(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_gray(24) } else { Color32::from_gray(246) }
    }

    pub fn grid_minor(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_gray(40) } else { Color32::from_gray(228) }
    }

    pub fn grid_major(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_gray(62) } else { Color32::from_gray(200) }
    }

    pub fn grid_over_imagery(ui: &egui::Ui) -> (Color32, Color32) {
        if ui.visuals().dark_mode {
            (Color32::from_white_alpha(38), Color32::from_white_alpha(88))
        } else {
            (Color32::from_black_alpha(45), Color32::from_black_alpha(105))
        }
    }

    pub fn overlay_pill_bg() -> Color32 {
        Color32::from_black_alpha(150)
    }

    pub fn overlay_pill_ink() -> Color32 {
        Color32::from_gray(235)
    }

    pub fn info_accent(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(0x4a, 0x90, 0xd9) } else { Color32::from_rgb(0x1c, 0x64, 0xb5) }
    }

    pub fn highlight_amber(ui: &egui::Ui) -> Color32 {
        if ui.visuals().dark_mode { Color32::from_rgb(0xff, 0x9f, 0x1c) } else { Color32::from_rgb(0xb8, 0x61, 0x00) }
    }
}

pub fn default_link(light: bool) -> Color32 {
    if light { Color32::from_rgb(0, 59, 255) } else { Color32::from_rgb(0, 194, 255) }
}

pub fn ink_on(fill: Color32) -> Color32 {
    let l = mapache_core::colour::linear;
    let lum = 0.2126 * l(fill.r()) + 0.7152 * l(fill.g()) + 0.0722 * l(fill.b());
    if lum > 0.18 { Color32::from_rgb(0x1d, 0x1d, 0x20) } else { Color32::WHITE }
}

#[cfg(test)]
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let lum = |c: Color32| {
        let l = mapache_core::colour::linear;
        0.2126 * l(c.r()) + 0.7152 * l(c.g()) + 0.0722 * l(c.b())
    };
    let (la, lb) = (lum(a), lum(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn parse_hex(s: &str) -> Option<Color32> {
    mapache_core::colour::hex(s).map(|[r, g, b, _]| Color32::from_rgb(r, g, b))
}

pub fn to_hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

pub fn warning(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode { WARNING } else { Color32::from_rgb(0xa8, 0x6a, 0x00) }
}

pub fn error(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode { ERROR } else { Color32::from_rgb(0xc0, 0x2a, 0x2a) }
}

pub fn good(ui: &egui::Ui) -> Color32 {
    if ui.visuals().dark_mode { GOOD } else { Color32::from_rgb(0x1e, 0x8a, 0x35) }
}

pub fn severity(ui: &egui::Ui, s: mapache_validator::Severity) -> (&'static str, Color32) {
    use mapache_validator::Severity as S;
    match s {
        S::Error => ("circle-x", error(ui)),
        S::Warning => ("triangle-alert", warning(ui)),
        S::Info => ("info", ui.visuals().weak_text_color()),
    }
}

pub fn on_accent(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    let ink = v.selection.stroke.color;
    v.override_text_color = Some(ink);
    for w in [&mut v.widgets.noninteractive, &mut v.widgets.inactive, &mut v.widgets.hovered, &mut v.widgets.active] {
        w.fg_stroke.color = ink;
    }
}

pub fn text_selection(ui: &mut egui::Ui) {
    let v = ui.visuals_mut();
    v.selection.bg_fill = v.hyperlink_color.gamma_multiply(0.45);
    v.selection.stroke.color = v.strong_text_color();
}

pub fn emphasis(ui: &egui::Ui) -> Color32 {
    ui.visuals().strong_text_color()
}

pub fn indicator(ui: &egui::Ui) -> Color32 {
    let accent = ui.visuals().selection.bg_fill;
    if ui.visuals().dark_mode { accent.lerp_to_gamma(Color32::WHITE, 0.6) } else { accent }
}

pub fn strong(text: impl Into<String>, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::new(size, FontFamily::Name(SEMIBOLD.into())))
}

pub fn hint(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).weak().size(size::SMALL)
}

pub fn field_label(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).weak().size(size::LABEL)
}

pub fn rgb(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

pub fn tint(opacity: f32) -> Color32 {
    Color32::from_white_alpha((opacity.clamp(0.0, 1.0) * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::style;

    #[test]
    fn tokens_maintain_contrast_in_both_themes() {
        for setting in ["dark", "light"] {
            let ctx = egui::Context::default();
            style::apply(&ctx);
            style::set_theme(&ctx, setting);
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let panel = color::surface_panel(ui);
                assert!(contrast(color::accent_indicator(ui), panel) >= 4.5, "{setting}: indicator on panel");
                for st in [Status::Good, Status::Warning, Status::Error] {
                    assert!(contrast(color::status_ink(ui, st), panel) >= 3.5, "{setting}: {st:?} ink on panel");
                }
                let field = ui.visuals().text_edit_bg_color();
                ui.scope(|ui| {
                    text_selection(ui);
                    let s = ui.visuals().selection;
                    let fill = field.blend(s.bg_fill);
                    assert!(contrast(fill, field) >= 1.5, "{setting}: selected text's fill on a field");
                    assert!(contrast(s.stroke.color, fill) >= 4.5, "{setting}: selected text on its fill");
                });
                let asphalt = diagram::asphalt(ui);
                assert!(contrast(diagram::marking_white(), asphalt) >= 4.5, "{setting}: white markings on asphalt");
                assert!(contrast(diagram::selection_on_dark(), asphalt) >= 4.5, "{setting}: selection on asphalt");
                assert!(contrast(diagram::focus_on_dark(), asphalt) >= 4.5, "{setting}: focus on asphalt");
                assert!(contrast(diagram::sidewalk_path(ui), color::surface_subtle(ui)) >= 3.5, "{setting}: sidewalk on ground");
                assert!(contrast(diagram::info_accent(ui), diagram::canvas_bg(ui)) >= 4.5, "{setting}: info accent on canvas");
                assert!(contrast(diagram::highlight_amber(ui), diagram::canvas_bg(ui)) >= 3.5, "{setting}: amber on canvas");
            });
            out.textures_delta.clear();
        }
    }
}
