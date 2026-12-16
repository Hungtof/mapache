use eframe::egui;

use super::headers::info;
use super::tokens::space;

pub fn form_grid<R>(ui: &mut egui::Ui, id: impl egui::AsIdSalt, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    FormGrid::new(id).show(ui, add)
}

pub struct FormGrid {
    grid: egui::Grid,
    tight: bool,
}

impl FormGrid {
    pub fn new(id: impl egui::AsIdSalt) -> Self {
        FormGrid { grid: egui::Grid::new(id).num_columns(2), tight: false }
    }
    pub fn columns(mut self, n: usize) -> Self {
        self.grid = self.grid.num_columns(n);
        self
    }
    pub fn tight(mut self) -> Self {
        self.tight = true;
        self
    }
    pub fn label_width(mut self, w: f32) -> Self {
        self.grid = self.grid.min_col_width(w);
        self
    }
    pub fn show<R>(self, ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
        let rows = if self.tight { space::XS } else { space::S };
        self.grid.spacing([space::M, rows]).show(ui, add).inner
    }
}

pub fn option_row(ui: &mut egui::Ui, on: &mut bool, label: impl Into<egui::WidgetText>, about: &str) -> bool {
    ui.horizontal(|ui| {
        let changed = ui.checkbox(on, label).changed();
        info(ui, about);
        changed
    })
    .inner
}

pub struct ValueCombo<'a> {
    id: egui::Id,
    now: Option<&'a str>,
    blank: bool,
    mixed: bool,
    width: Option<f32>,
}

impl<'a> ValueCombo<'a> {
    pub fn new(id: impl std::hash::Hash + std::fmt::Debug, now: Option<&'a str>) -> Self {
        ValueCombo { id: egui::Id::unique(id), now, blank: false, mixed: false, width: None }
    }
    pub fn blank(mut self) -> Self {
        self.blank = true;
        self
    }
    pub fn mixed(mut self, mixed: bool) -> Self {
        self.mixed = mixed;
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }
    pub fn show(self, ui: &mut egui::Ui, options: &[(&str, egui::WidgetText)]) -> Option<Option<String>> {
        let shown: egui::WidgetText = if self.mixed {
            crate::i18n::tr("mixed").into()
        } else {
            match self.now {
                None => "—".into(),
                Some(v) => options.iter().find(|o| o.0 == v).map_or_else(|| v.into(), |o| o.1.clone()),
            }
        };
        let now = (!self.mixed).then_some(self.now);
        let mut picked = None;
        let mut combo = egui::ComboBox::from_id_salt(self.id).selected_text(shown);
        if let Some(w) = self.width {
            combo = combo.width(w).truncate();
        }
        combo.show_ui(ui, |ui| {
            if self.blank && ui.selectable_label(now == Some(None), "—").clicked() && now != Some(None) {
                picked = Some(None);
            }
            for (v, name) in options {
                let on = now == Some(Some(*v));
                if ui.selectable_label(on, name.clone()).clicked() && !on {
                    picked = Some(Some(v.to_string()));
                }
            }
        });
        picked
    }
}

pub fn percent_slider(ui: &mut egui::Ui, value: &mut u8, range: std::ops::RangeInclusive<u8>, text: impl Into<egui::WidgetText>) -> egui::Response {
    let font = ui.style().drag_value_text_style.resolve(ui.style());
    let digits = range.end().to_string().len();
    let widest = (0..=9)
        .map(|d| {
            let shown = format!("{} %", d.to_string().repeat(digits));
            ui.painter().layout_no_wrap(shown, font.clone(), egui::Color32::WHITE).size().x
        })
        .fold(0.0, f32::max);
    ui.scope(|ui| {
        let w = widest + 2.0 * ui.spacing().button_padding.x + 1.0;
        ui.spacing_mut().interact_size.x = ui.spacing().interact_size.x.max(w);
        super::inputs::input_fill(ui);
        ui.add(egui::Slider::new(value, range).suffix(" %").text(text))
    })
    .inner
}

pub fn recent_menu(ui: &mut egui::Ui, list: &[String], monospace: bool) -> (Option<usize>, egui::Response) {
    let mut picked = None;
    let button = egui::Button::new(crate::icons::with("history", crate::i18n::tr("Recent")));
    let r = super::menu_with(ui, button, false, |ui| {
        let text = |s: &str| if monospace { egui::RichText::new(s).monospace() } else { egui::RichText::new(s) };
        for (i, t) in list.iter().enumerate() {
            let first = t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
            let shown: String = first.chars().take(60).collect();
            if ui.selectable_label(false, text(&shown)).on_hover_text(text(t)).clicked() {
                picked = Some(i);
                ui.close();
            }
        }
    });
    (picked, r.response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_percent_slider_keeps_its_width_at_every_value() {
        let ctx = egui::Context::default();
        super::super::style::apply(&ctx);
        for (lo, hi) in [(10u8, 90u8), (20, 100)] {
            let mut widths = Vec::new();
            for v in lo..=hi {
                let mut value = v;
                let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                    widths.push(percent_slider(ui, &mut value, lo..=hi, "Strength").rect.width());
                });
                out.textures_delta.clear();
            }
            let (min, max) = widths.iter().fold((f32::MAX, 0.0f32), |(a, b), &w| (a.min(w), b.max(w)));
            assert!(max - min < 0.01, "{lo}..={hi}: from {min} to {max}");
        }
    }
}
