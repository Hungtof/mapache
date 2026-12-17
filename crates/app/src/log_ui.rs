use eframe::egui;

use crate::i18n::tr;
use crate::icons;

#[derive(Default)]
pub struct LogWindow {
    pub open: bool,
    lines: Vec<String>,
    error: Option<String>,
    read: Option<Option<u64>>,
}

pub enum Out {
    ShowFolder(std::path::PathBuf),
}

impl LogWindow {
    pub fn ui(&mut self, ctx: &egui::Context) -> Option<Out> {
        if !self.open {
            self.read = None;
            return None;
        }
        let path = crate::log::path();
        let size = path.as_ref().and_then(|p| std::fs::metadata(p).ok()).map(|m| m.len());
        if self.read != Some(size) {
            let read = match &path {
                Some(p) => std::fs::read_to_string(p).map(|t| t.lines().map(str::to_string).collect()).map_err(|e| e.to_string()),
                None => Err(tr("There is no config folder for the log").to_string()),
            };
            (self.lines, self.error) = match read {
                Ok(l) => (l, None),
                Err(e) => (Vec::new(), Some(e)),
            };
            self.read = Some(size);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(1));
        let mut out = None;
        crate::theme::window(ctx, "scroll-text", tr("Log"), egui::Id::unique("log_window")).open(&mut self.open).default_size([720.0, 420.0]).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.add_enabled(!self.lines.is_empty(), egui::Button::new(icons::with("copy", tr("Copy")))).clicked() {
                    ui.ctx().copy_text(self.lines.join("\n"));
                }
                if let Some(dir) = path.as_ref().and_then(|p| p.parent())
                    && ui.button(icons::with("folder-open", tr("Show in folder"))).on_hover_text(dir.display().to_string()).clicked()
                {
                    out = Some(Out::ShowFolder(dir.to_path_buf()));
                }
            });
            ui.add_space(crate::theme::space::S);
            match &self.error {
                Some(e) => {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                }
                None => {
                    crate::ui::text_viewer(ui, &self.lines, true);
                }
            }
        });
        out
    }
}
