use eframe::egui;

use super::headers::info;
use super::tokens::{ROW, space};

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

pub fn setting_row<R>(ui: &mut egui::Ui, label: impl Into<egui::WidgetText>, about: Option<&str>, control: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let label: egui::WidgetText = label.into();
    let key = label.text().to_string();
    row(ui, &key, about, |ui| ui.add(egui::Label::new(label).truncate()), control).1
}

pub fn setting_toggle(ui: &mut egui::Ui, on: &mut bool, label: impl Into<String>, about: Option<&str>) -> bool {
    setting_check(ui, on, label, about, |_| ()).0
}

pub fn setting_check<R>(ui: &mut egui::Ui, on: &mut bool, label: impl Into<String>, about: Option<&str>, control: impl FnOnce(&mut egui::Ui) -> R) -> (bool, R) {
    let label = label.into();
    let enabled = *on;
    let (flipped, r) = row(ui, &label, about, |ui| ui.checkbox(on, label.as_str()), |ui| ui.add_enabled_ui(enabled, control).inner);
    (flipped.changed(), r)
}

fn row<N, R>(ui: &mut egui::Ui, key: &str, about: Option<&str>, name: impl FnOnce(&mut egui::Ui) -> N, control: impl FnOnce(&mut egui::Ui) -> R) -> (N, R) {
    let id = ui.scope_id().with(("setting_row", key));
    let w = ui.available_width();
    let h = ROW + space::L;
    let known = ui.data(|d| d.get_temp::<f32>(id));
    let gap = space::M;
    let spacing = ui.spacing().item_spacing;
    let r = ui.allocate_ui_with_layout(egui::vec2(w, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_size(egui::vec2(w, h));
        ui.spacing_mut().item_spacing.x = 0.0;
        let lw = (w - known.unwrap_or(w / 2.0) - gap).max(0.0);
        let n = ui
            .allocate_ui_with_layout(egui::vec2(lw, h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.set_min_width(lw);
                ui.set_max_width(lw);
                ui.spacing_mut().item_spacing.x = space::S;
                let n = name(ui);
                if let Some(a) = about {
                    info(ui, a);
                }
                n
            })
            .inner;
        ui.add_space(gap);
        let c = ui.scope(|ui| {
            ui.spacing_mut().item_spacing = spacing;
            control(ui)
        });
        let used = c.response.rect.width();
        if known.is_none_or(|k| (k - used).abs() > 0.5) {
            ui.data_mut(|d| d.insert_temp(id, used));
            ui.ctx().request_discard("a setting's control measured");
        }
        (n, c.inner)
    });
    let rect = r.response.rect;
    let y = rect.bottom() + spacing.y / 2.0;
    ui.painter().hline(rect.x_range(), y, ui.visuals().widgets.noninteractive.bg_stroke);
    r.inner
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
        let mut combo = crate::ui::select(self.id).selected_text(shown);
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
    fn a_setting_row_measures_its_control_once() {
        let ctx = egui::Context::default();
        let mut discards = Vec::new();
        let mut ends = Vec::new();
        for _ in 0..5 {
            let input = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 400.0))), ..Default::default() };
            let mut end = (0.0, 0.0);
            let mut out = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let row = ui.max_rect().right();
                    let r = setting_row(ui, "Theme", Some("About it"), |ui| {
                        super::super::segments(ui, |s| {
                            s.add(true, "Dark");
                            s.add(false, "Light");
                            s.add(false, "System");
                        });
                        ui.min_rect()
                    });
                    end = (row, r.right());
                });
            });
            out.textures_delta.clear();
            discards.push(out.platform_output.request_discard_reasons.len());
            ends.push(end);
        }
        assert_eq!(discards[2..], [0, 0, 0], "frames thrown away: {discards:?}");
        let (row, control) = ends[4];
        assert!((row - control).abs() < 1.0, "the control ends at {control}, the row at {row}");
    }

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
