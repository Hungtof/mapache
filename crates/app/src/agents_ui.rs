use std::path::PathBuf;

use eframe::egui::{self, RichText};

use crate::i18n::tr;
use crate::icons;

pub enum Out {
    SetOn(bool),
    Disconnect(u64),
    SetAccess { files: bool, network: bool, ask: bool },
    Untrust(String),
}

pub struct ActivityRow {
    pub at: std::time::SystemTime,
    pub client: String,
    pub label: String,
    pub error: Option<String>,
}

pub struct State {
    pub on: bool,
    pub files: bool,
    pub network: bool,
    pub ask: bool,
    pub elsewhere: bool,
    pub connected: Vec<(u64, String)>,
    pub trusted: Vec<String>,
    pub activity: Vec<ActivityRow>,
}

pub fn cli_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let p = exe.parent()?.join(format!("mapache-cli{}", std::env::consts::EXE_SUFFIX));
    p.is_file().then_some(p)
}

fn allow(files: bool, network: bool) -> &'static str {
    match (files, network) {
        (true, true) => "files,network",
        (true, false) => "files",
        (false, true) => "network",
        (false, false) => "none",
    }
}

fn client_config(command: &str, allow: &str) -> String {
    let q = |s: &str| serde_json::to_string(s).unwrap_or_default();
    format!(
        "{{\n  \"mcpServers\": {{\n    \"mapache\": {{\n      \"command\": {},\n      \"args\": [\"mcp\", \"--allow\", {}]\n    }}\n  }}\n}}",
        q(command),
        q(allow)
    )
}

fn permissions(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    let mut on = st.on;
    if crate::ui::option_row(ui, &mut on, tr("Let AI agents work on the currently open data"), tr("Their edits are marked as theirs, and they never upload.")) {
        out.push(Out::SetOn(on));
    }

    crate::theme::group_gap(ui);
    crate::theme::group_title(ui, tr("What agents may do"), None);
    let (mut files, mut network, mut ask) = (st.files, st.network, st.ask);
    let mut changed = ui.checkbox(&mut files, tr("Also open and save files")).changed();
    changed |= ui.checkbox(&mut network, tr("Also use the network (download data, look things up)")).changed();
    ui.horizontal(|ui| {
        changed |= ui.checkbox(&mut ask, tr("Ask before letting each agent in")).changed();
        crate::theme::info(ui, tr("Any program on this computer that runs mapache-cli mcp gets in, with this access."));
    });
    if changed {
        out.push(Out::SetAccess { files, network, ask });
    }
    if ask && !st.trusted.is_empty() {
        ui.label(crate::theme::hint(tr("Let in without asking:")));
        for c in &st.trusted {
            ui.horizontal(|ui| {
                ui.label(icons::with("bot", c));
                if ui.small_button(icons::icon("x")).on_hover_text(tr("Ask again before letting it in")).clicked() {
                    out.push(Out::Untrust(c.clone()));
                }
            });
        }
    }
}

pub fn section(ui: &mut egui::Ui, st: &State, out: &mut Vec<Out>) {
    let cli = cli_path();
    permissions(ui, st, out);

    crate::theme::group_gap(ui);
    crate::theme::group_title(ui, tr("Connected"), None);
    if st.on && st.elsewhere {
        ui.label(crate::theme::hint(tr("AI agents connect to the other Mapache window; this one takes over when it closes")));
    } else if st.connected.is_empty() {
        crate::ui::empty_state(ui, tr("No AI agent is connected."));
    }
    for (conn, client) in &st.connected {
        ui.horizontal(|ui| {
            ui.label(icons::with("bot", client));
            if ui.button(tr("Disconnect")).on_hover_text(tr("Stop this AI agent (its edits stay, and can be undone)")).clicked() {
                out.push(Out::Disconnect(*conn));
            }
        });
    }

    crate::theme::group_gap(ui);
    if crate::theme::collapsible_with(ui, "settings.agents.activity", tr("Recent activity"), Some(st.activity.len()), false, |_| {}) {
        if st.activity.is_empty() {
            ui.label(crate::theme::hint(tr("Nothing yet. What agents do shows here.")));
        } else {
            crate::ui::Scroll::vertical().id_salt("agent_activity").max_height(180.0).auto_shrink([false, false]).show(ui, |ui| {
                for a in &st.activity {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::theme::hint(crate::history_list::ago(a.at)));
                        ui.label(RichText::new(&a.client).weak());
                        ui.label(&a.label);
                    });
                    if let Some(e) = &a.error {
                        crate::ui::notice_small(ui, crate::ui::Status::Warning, &crate::i18n::tr_msg(e));
                    }
                }
            });
        }
    }

    crate::theme::group_gap(ui);
    let first = st.connected.is_empty() && st.activity.is_empty();
    if crate::theme::collapsible_with(ui, "settings.agents.connect", tr("Connect an MCP client"), None, first, |_| {}) {
        ui.horizontal(|ui| {
            ui.label(tr("Paste this into your MCP client's settings and restart it."));
            crate::theme::info(ui, tr("With the access chosen above. With Mapache closed, the agent works on a session of its own."));
        });
        ui.add_space(crate::theme::space::S);
        let id = egui::Id::unique("agents_config_as_command");
        let mut as_command = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
        if crate::theme::switch(ui, &mut as_command, "JSON", tr("Command and arguments")).changed() {
            ui.ctx().data_mut(|d| d.insert_temp(id, as_command));
        }
        ui.add_space(crate::theme::space::S);
        let command = cli.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "mapache-cli".into());
        if as_command {
            ui.label(crate::theme::hint(tr("Command")));
            crate::ui::copy_block(ui, "mcp_command", &command);
            ui.add_space(crate::theme::space::S);
            ui.label(crate::theme::hint(tr("Arguments")));
            crate::ui::copy_block(ui, "mcp_arguments", &format!("mcp --allow {}", allow(st.files, st.network)));
        } else {
            crate::ui::copy_block(ui, "mcp_json", &client_config(&command, allow(st.files, st.network)));
        }
        ui.add_space(crate::theme::space::S);
        ui.hyperlink_to(icons::with("book-open", tr("Step-by-step setup guide")), crate::start_ui::guide_url("ai-agents"));
    }

    crate::theme::group_gap(ui);
    crate::theme::group_title(ui, tr("For scripts"), Some(tr("mapache-cli runs actions from the command line and your own programs.")));
    match &cli {
        Some(p) => crate::ui::copy_block(ui, "cli_path", &p.display().to_string()),
        None => {
            ui.label(crate::theme::hint(tr("This build has no mapache-cli beside it. Official release builds include one.")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_config_asks_for_the_access_chosen() {
        assert_eq!(allow(true, true), "files,network");
        assert_eq!(allow(false, false), "none");
        let c: serde_json::Value = serde_json::from_str(&client_config("/x/mapache-cli", "files")).unwrap();
        assert_eq!(c["mcpServers"]["mapache"]["command"], "/x/mapache-cli");
        assert_eq!(c["mcpServers"]["mapache"]["args"], serde_json::json!(["mcp", "--allow", "files"]));
    }
}
