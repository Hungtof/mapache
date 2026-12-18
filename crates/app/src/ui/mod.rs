pub mod buttons;
pub mod chrome;
pub mod feedback;
pub mod forms;
pub mod headers;
pub mod inputs;
pub mod layout;
pub mod lists;
pub mod paint;
pub mod state;
pub mod style;
pub mod tokens;

#[allow(unused_imports)]
pub use buttons::{chip_button, choice_group, select_width, destructive_button, destructive_button_if, icon_button, icon_button_if, menu_with, primary_button, primary_button_if, submit_button, row_icon, row_icon_if, row_icon_button_if, segmented, select, segmented_pick, segments, segments_width, square_icon, square_icon_button, either, stepper, toolbar_button, toolbar_toggle, value_chip, wide_button};
#[allow(unused_imports)]
pub use chrome::{Window, bar_frame, bar_line, block, block_frame, block_in, card_frame, confirm, dialog_buttons, dialog_title, escape_on_top, header_card, inline_confirm, link_chip, link_icon, maximizable_window, modal, panel_frame, pill, plain_window, status_pill, strip_line, web_link, web_link_small, toggle_card, user_link, warning_pill, window, window_bar, window_frame};
#[allow(unused_imports)]
pub use feedback::{ResponseExt, alert_card, empty_state, legend, loading_row, notice, notice_raw, notice_small, notice_with, sign_in_prompt};
#[allow(unused_imports)]
pub use forms::{FormGrid, ValueCombo, form_grid, percent_slider, recent_menu, setting_check, setting_row, setting_toggle};
#[allow(unused_imports)]
pub use headers::{section_rule, collapsible, collapsible_with, fold, group_gap, group_title, indent_marked, info, more, more_text, panel_title, panel_title_with, section_after_rule, section_info_after_rule, section_title, section_title_about, section_title_info, show_more};
#[allow(unused_imports)]
pub use inputs::{Number, TextEdit, commit_field, copy_block, copy_button, ellipsize, flagged, search_field, unflagged, text_viewer};
#[allow(unused_imports)]
pub use layout::{Col, Scroll, ScrollOutputExt, col_width, contained, left_panel, right_panel, scroll, table, virtual_rows, virtual_rows_to};
#[allow(unused_imports)]
pub use lists::{RowOpts, comment_row, drop_line, list_row, list_row_actions, list_row_note, row, row_sized, row_with};
#[allow(unused_imports)]
pub use paint::{turned, turned_origin};
#[allow(unused_imports)]
pub use state::{is_open, load_folds, load_prefs, pref, set_open, set_pref, take_folds, take_prefs};
#[allow(unused_imports)]
pub use style::{apply, set_colors, set_theme, theme_preference};
#[allow(unused_imports)]
pub use tokens::{ACCENT, CHIP, ERROR, GOOD, MARGIN, ROW, ROW_RADIUS, SEMIBOLD, Status, WARNING, color, control, default_link, diagram, emphasis, error, field_label, good, hint, indicator, ink_on, on_accent, parse_hex, radius, rgb, severity, size, space, stroke, strong, text_selection, tint, to_hex, warning, width};

#[cfg(test)]
mod conventions {
    use std::path::{Path, PathBuf};

    fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if path.file_name().is_some_and(|n| n == "ui") {
                    continue;
                }
                collect_rs(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    #[test]
    fn ui_conventions_enforced() {
        let app_src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        collect_rs(&app_src, &mut files);
        files.sort();

        let forbidden: &[(&str, &str)] = &[
            ("egui::Modal::new(", "use crate::ui::modal or crate::ui::confirm"),
            ("egui::DragValue::new(", "use crate::ui::Number"),
            ("egui::TextEdit::singleline(", "use crate::ui::TextEdit"),
            ("egui::TextEdit::multiline(", "use crate::ui::TextEdit"),
            ("egui::Window::new(", "use crate::ui::window, plain_window, or maximizable_window"),
            ("egui::Panel::left(", "use crate::ui::left_panel"),
            ("egui::Panel::right(", "use crate::ui::right_panel"),
            ("hyperlink_to(icons::with(\"external-link\"", "use crate::ui::web_link"),
            ("hyperlink_to(crate::icons::with(\"external-link\"", "use crate::ui::web_link"),
            ("↗", "use crate::ui::web_link or web_link_small"),
            ("egui::ComboBox::from_id_salt(", "use crate::ui::select"),
            ("egui::ComboBox::from_label(", "use crate::ui::select"),
            ("egui::CollapsingHeader::new(", "use crate::ui::fold or crate::ui::collapsible"),
            ("\"clipboard-copy\"", "use the \"copy\" icon"),
            ("egui::ScrollArea::vertical(", "use crate::ui::Scroll::vertical()"),
            ("egui::ScrollArea::both(", "use crate::ui::Scroll::both() or crate::ui::text_viewer"),
            (".color(theme::WARNING)", "use crate::ui::warning(ui) or crate::ui::notice"),
            (".color(crate::theme::WARNING)", "use crate::ui::warning(ui) or crate::ui::notice"),
            (".color(ui::WARNING)", "use crate::ui::warning(ui) or crate::ui::notice"),
            (".color(crate::ui::WARNING)", "use crate::ui::warning(ui) or crate::ui::notice"),
            (".color(theme::ERROR)", "use crate::ui::error(ui) or crate::ui::notice"),
            (".color(crate::theme::ERROR)", "use crate::ui::error(ui) or crate::ui::notice"),
            (".color(ui::ERROR)", "use crate::ui::error(ui) or crate::ui::notice"),
            (".color(crate::ui::ERROR)", "use crate::ui::error(ui) or crate::ui::notice"),
            (".color(theme::GOOD)", "use crate::ui::good(ui) or crate::ui::notice"),
            (".color(crate::theme::GOOD)", "use crate::ui::good(ui) or crate::ui::notice"),
            (".color(ui::GOOD)", "use crate::ui::good(ui) or crate::ui::notice"),
            (".color(crate::ui::GOOD)", "use crate::ui::good(ui) or crate::ui::notice"),
            (".color(ui.visuals().selection.bg_fill)", "use crate::ui::indicator(ui) for foreground marks"),
            ("selection.bg_fill)", "use crate::ui::indicator(ui) for strokes and marks"),
        ];

        let mut violations = Vec::new();
        for path in &files {
            let src = std::fs::read_to_string(path).unwrap();
            let rel = path.strip_prefix(&app_src).unwrap().display().to_string();
            let code = src.split("#[cfg(test)]").next().unwrap_or(&src);
            for (idx, raw) in code.lines().enumerate() {
                let line = raw.split("//").next().unwrap_or("");
                let lineno = idx + 1;
                for &(pat, fix) in forbidden {
                    let stroke = pat != "selection.bg_fill)" || line.contains("Stroke::new(");
                    if stroke && line.contains(pat) {
                        violations.push(format!("{rel}:{lineno}: forbidden `{pat}` ({fix})"));
                    }
                }
                if let Some(pos) = line.find("add_space(") {
                    let arg = line[pos + "add_space(".len()..].trim_start();
                    if arg.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                        violations.push(format!("{rel}:{lineno}: literal spacing in `add_space(...)` (use crate::ui::space::*)"));
                    }
                }
            }
        }
        assert!(violations.is_empty(), "UI convention violations ({}):\n{}", violations.len(), violations.join("\n"));
    }
}
