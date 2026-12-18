use std::sync::Arc;

use eframe::egui::{self, Color32, FontData, FontDefinitions, FontFamily, FontId, TextStyle};

use super::tokens::{ACCENT, MARGIN, ROW, SEMIBOLD, default_link, ink_on, radius, size, space};

const DARK_WINDOW: u8 = 35;

pub(crate) fn window_fill(v: &egui::Visuals) -> Color32 {
    if v.dark_mode { DARK.window } else { v.window_fill }
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_string(), Arc::new(FontData::from_static(bytes)));
    };
    add("inter", include_bytes!("../../assets/fonts/Inter-Regular.ttf"));
    add("inter-semibold", include_bytes!("../../assets/fonts/Inter-SemiBold.ttf"));
    add("jetbrains-mono", include_bytes!("../../assets/fonts/JetBrainsMonoNL-Regular.ttf"));
    fonts.font_data.insert(
        "lucide".to_string(),
        Arc::new(FontData::from_static(include_bytes!("../../assets/fonts/lucide.ttf")).tweak(egui::FontTweak {
            scale: 1.1,
            y_offset_factor: 0.08,
            ..Default::default()
        })),
    );

    let fallbacks_prop = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let fallbacks_mono = fonts.families.get(&FontFamily::Monospace).cloned().unwrap_or_default();
    let with = |first: &str, rest: &[String]| -> Vec<String> {
        std::iter::once(first.to_string()).chain(rest.iter().cloned()).collect()
    };
    fonts.families.insert(FontFamily::Proportional, with("inter", &fallbacks_prop));
    fonts.families.insert(FontFamily::Monospace, with("jetbrains-mono", &fallbacks_mono));
    fonts.families.insert(FontFamily::Name(SEMIBOLD.into()), with("inter-semibold", &fallbacks_prop));
    for fam in fonts.families.values_mut() {
        fam.insert(0, "lucide".to_string());
    }
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (TextStyle::Heading, FontId::new(size::TITLE, FontFamily::Name(SEMIBOLD.into()))),
            (TextStyle::Body, FontId::new(size::BODY, FontFamily::Proportional)),
            (TextStyle::Button, FontId::new(size::BODY, FontFamily::Proportional)),
            (TextStyle::Small, FontId::new(size::SMALL, FontFamily::Proportional)),
            (TextStyle::Monospace, FontId::new(size::MONO, FontFamily::Monospace)),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(space::M, space::S);
        style.spacing.button_padding = egui::vec2(space::M, space::S);
        style.spacing.interact_size.y = ROW;
        style.spacing.window_margin = egui::Margin::same(MARGIN as i8);
        style.spacing.menu_margin = egui::Margin::same(space::M as i8);
        style.spacing.indent = space::L + space::XS;
        style.spacing.scroll.floating_allocated_width = style.spacing.scroll.bar_width + space::S;
    });
    set_colors(ctx, None, None);
}

pub fn set_colors(ctx: &egui::Context, accent: Option<Color32>, link: Option<Color32>) {
    let accent = accent.unwrap_or(ACCENT);
    ctx.style_mut_of(egui::Theme::Dark, |s| palette(&mut s.visuals, false, accent, link));
    ctx.style_mut_of(egui::Theme::Light, |s| palette(&mut s.visuals, true, accent, link));
}

pub fn theme_preference(setting: &str) -> egui::ThemePreference {
    match setting {
        "light" => egui::ThemePreference::Light,
        "system" => egui::ThemePreference::System,
        _ => egui::ThemePreference::Dark,
    }
}

pub fn set_theme(ctx: &egui::Context, setting: &str) {
    ctx.set_theme(theme_preference(setting));
}

struct Neutrals {
    panel: Color32,
    window: Color32,
    popup: Color32,
    faint: Color32,
    sunken: Color32,
    button: Color32,
    button_hovered: Color32,
    button_active: Color32,
    input_hovered: Color32,
    input_active: Color32,
    line: Color32,
    edge: Color32,
    edge_hovered: Color32,
    window_edge: Color32,
    ink: Color32,
    ink_secondary: Color32,
}

const DARK: Neutrals = Neutrals {
    panel: Color32::from_rgb(27, 27, 30),
    window: Color32::from_rgb(DARK_WINDOW, DARK_WINDOW, DARK_WINDOW + 4),
    popup: Color32::from_rgb(42, 42, 47),
    faint: Color32::from_rgb(35, 35, 39),
    sunken: Color32::from_rgb(19, 19, 21),
    button: Color32::from_rgb(42, 42, 47),
    button_hovered: Color32::from_rgb(52, 52, 58),
    button_active: Color32::from_rgb(64, 64, 71),
    input_hovered: Color32::from_rgb(26, 26, 29),
    input_active: Color32::from_rgb(32, 32, 36),
    line: Color32::from_rgb(54, 54, 60),
    edge: Color32::from_rgb(48, 48, 54),
    edge_hovered: Color32::from_rgb(78, 78, 86),
    window_edge: Color32::from_rgb(52, 52, 58),
    ink: Color32::from_rgb(236, 236, 238),
    ink_secondary: Color32::from_rgb(163, 163, 171),
};

const LIGHT: Neutrals = Neutrals {
    panel: Color32::from_rgb(250, 250, 250),
    window: Color32::from_rgb(255, 255, 255),
    popup: Color32::from_rgb(255, 255, 255),
    faint: Color32::from_rgb(241, 241, 243),
    sunken: Color32::from_rgb(255, 255, 255),
    button: Color32::from_rgb(236, 236, 239),
    button_hovered: Color32::from_rgb(226, 226, 230),
    button_active: Color32::from_rgb(214, 214, 219),
    input_hovered: Color32::from_rgb(255, 255, 255),
    input_active: Color32::from_rgb(255, 255, 255),
    line: Color32::from_rgb(228, 228, 231),
    edge: Color32::from_rgb(216, 216, 220),
    edge_hovered: Color32::from_rgb(180, 180, 188),
    window_edge: Color32::from_rgb(222, 222, 226),
    ink: Color32::from_rgb(24, 24, 27),
    ink_secondary: Color32::from_rgb(82, 82, 90),
};

fn palette(v: &mut egui::Visuals, light: bool, accent: Color32, link: Option<Color32>) {
    let n = if light { &LIGHT } else { &DARK };
    v.panel_fill = n.panel;
    v.window_fill = n.popup;
    v.faint_bg_color = n.faint;
    v.extreme_bg_color = n.sunken;
    v.code_bg_color = n.sunken;
    v.window_stroke = egui::Stroke::new(1.0, n.window_edge);
    let shade = |a: u8| Color32::from_black_alpha(if light { a / 3 } else { a });
    v.window_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: shade(110) };
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: shade(90) };
    v.window_corner_radius = radius::L.into();
    v.menu_corner_radius = radius::L.into();
    v.selection.bg_fill = accent;
    v.selection.stroke = egui::Stroke::new(1.0, ink_on(accent));
    v.hyperlink_color = link.unwrap_or_else(|| default_link(light));
    v.weak_text_color = Some(n.ink_secondary);
    for (w, fill) in [
        (&mut v.widgets.noninteractive, n.panel),
        (&mut v.widgets.inactive, n.button),
        (&mut v.widgets.hovered, n.button_hovered),
        (&mut v.widgets.active, n.button_active),
        (&mut v.widgets.open, n.button),
    ] {
        w.corner_radius = radius::M.into();
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.fg_stroke = egui::Stroke::new(1.0, n.ink);
    }
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, n.line);
    v.widgets.active.fg_stroke = egui::Stroke::new(1.0, if light { Color32::BLACK } else { Color32::WHITE });
    v.text_edit_bg_color = Some(n.sunken);
    v.widgets.inactive.bg_stroke = egui::Stroke::new(1.0, n.edge);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(1.0, n.edge_hovered);
    v.widgets.inactive.bg_fill = n.sunken;
    v.widgets.open.bg_fill = n.sunken;
    v.widgets.hovered.bg_fill = n.input_hovered;
    v.widgets.active.bg_fill = n.input_active;
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::RawInput;

    #[test]
    fn system_theme_follows_the_computer() {
        let ctx = egui::Context::default();
        let theme_when = |ctx: &egui::Context, system: egui::Theme| {
            ctx.run_ui(RawInput { system_theme: Some(system), ..Default::default() }, |_| {}).textures_delta.clear();
            ctx.theme()
        };
        set_theme(&ctx, "system");
        assert_eq!(theme_when(&ctx, egui::Theme::Light), egui::Theme::Light);
        assert_eq!(theme_when(&ctx, egui::Theme::Dark), egui::Theme::Dark, "changes when the computer does");
        set_theme(&ctx, "dark");
        assert_eq!(theme_when(&ctx, egui::Theme::Light), egui::Theme::Dark, "a theme chosen stays");
        set_theme(&ctx, "");
        assert_eq!(theme_when(&ctx, egui::Theme::Light), egui::Theme::Dark, "dark by default");
    }
}
