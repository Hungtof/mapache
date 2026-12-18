use eframe::egui;
use mapache_editor::Editor;
use crate::i18n::tr;

pub enum Entry {
    Item { id: String, label: String, shortcut: Option<String>, icon: Option<String>, toggle: bool },
    Separator,
    Header(String),
}

pub const TOGGLES: &[&str] = &["ui.toggle_left", "ui.toggle_right", "ui.toggle_download_bounds", "ui.toggle_osm_map_veil", "ui.toggle_way_direction", "ui.toggle_right_angles", "ui.toggle_oneway_arrows", "ui.toggle_new_highlight", "ui.toggle_wireframe", "ui.toggle_shortcut_tips"];

pub struct Menu {
    pub title: &'static str,
    pub entries: Vec<Entry>,
}

fn menu_case(name: &str) -> String {
    let t = tr(name);
    if t != name {
        return t.to_string();
    }
    title_case(name)
}

fn title_case(name: &str) -> String {
    const SMALL: &[&str] = &["a", "an", "the", "and", "or", "but", "nor", "at", "by", "for", "in", "of", "on", "to", "up", "as", "via", "into", "onto", "with", "from", "over"];
    name.split(' ')
        .enumerate()
        .map(|(i, w)| {
            if i > 0 && SMALL.contains(&w) {
                return w.to_string();
            }
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn spec(editor: &Editor, keys: &crate::keymap::Keymap) -> Vec<Menu> {
    let shown = |id: &str, label: &str| -> (Option<String>, String) {
        let shortcut = keys.menu_accelerator(id).or_else(|| if cfg!(target_os = "macos") { None } else { keys.get(id) });
        let label = match keys.get(id) {
            Some(k) if shortcut.as_ref() != Some(&k) => format!("{label}  ({})", crate::icons::shortcut(&k)),
            _ => label.to_string(),
        };
        (shortcut, label)
    };
    let item = |id: &str, label: &str, _default: Option<&str>, icon: Option<&str>| {
        let (shortcut, label) = shown(id, label);
        Entry::Item { id: id.into(), label, shortcut, icon: icon.map(Into::into), toggle: TOGGLES.contains(&id) }
    };
    let mut tools = Vec::new();
    for (title, list) in editor.tool_sections() {
        if !tools.is_empty() {
            tools.push(Entry::Separator);
        }
        tools.push(Entry::Header(tr(title).to_uppercase()));
        for i in list {
            let id = format!("tool.{}", i.id);
            let (shortcut, label) = shown(&id, &menu_case(i.name));
            tools.push(Entry::Item { id, label, shortcut, icon: Some(i.icon.into()), toggle: false });
        }
    }
    vec![
        Menu {
            title: tr("File"),
            entries: vec![
                item("app.open_dialog", tr("Open…"), Some("Cmd+O"), Some("folder-open")),
                item("file.new", tr("New Layer"), Some("Cmd+N"), Some("file-plus")),
                item("app.open_reference", tr("Open Reference Layer…"), Some("Cmd+Shift+O"), Some("map")),
                item("layer.close", tr("Close Layer"), Some("Cmd+W"), None),
                Entry::Separator,
                item("app.download_area", tr("Download Area…"), Some("D"), Some("cloud-download")),
                item("app.download_view", tr("Download Visible Area"), Some("Alt+D"), Some("cloud-download")),
                item("app.query_download", tr("Download with a Query…"), None, Some("search")),
                item("app.download_object", tr("Download Objects…"), None, Some("cloud-download")),
                item("app.download_selected_polygon", tr("Download Inside Selected Polygon"), None, Some("cloud-download")),
                item("app.download_along_selected", tr("Download Along Selected Line"), None, Some("route")),
                Entry::Separator,
                item("osm.update_areas", tr("Update Data"), None, Some("refresh-cw")),
                item("osm.update", tr("Update Selection"), None, Some("refresh-cw")),
                item("osm.download_referrers", tr("Download Parent Ways and Relations"), None, Some("cloud-download")),
                Entry::Separator,
                item("app.review", tr("Review & Upload Changes…"), Some("Cmd+Shift+U"), Some("cloud-upload")),
                item("app.changesets", tr("Your Changesets"), None, Some("git-commit-horizontal")),
                item("app.export_changes", tr("Export Changes (.osc)…"), None, Some("file-down")),
                Entry::Separator,
                item("app.save", tr("Save"), Some("Cmd+S"), Some("save")),
                item("app.save_as", tr("Save As…"), Some("Cmd+Shift+S"), None),
                Entry::Separator,
                item("session.reset", tr("New Session"), None, Some("rotate-ccw")),
                item("app.open_session", tr("Open Session…"), None, Some("folder-open")),
                item("app.save_session", tr("Save Session…"), None, Some("archive")),
            ],
        },
        Menu {
            title: tr("Edit"),
            entries: vec![
                item("edit.undo", tr("Undo"), Some("Cmd+Z"), Some("undo-2")),
                item("edit.redo", tr("Redo"), Some("Cmd+Shift+Z"), Some("redo-2")),
                Entry::Separator,
                item("app.copy", &format!("{}  ({})", tr("Copy Objects"), crate::icons::shortcut("Cmd+C")), None, Some("copy")),
                item("app.paste", &format!("{}  ({})", tr("Paste Objects"), crate::icons::shortcut("Cmd+V")), None, Some("clipboard-paste")),
                item("app.paste_in_place", &format!("{}  ({})", tr("Paste at Original Position"), crate::icons::shortcut("Cmd+Alt+V")), None, Some("clipboard-paste")),
                item("app.copy_tags", tr("Copy Tags"), Some("Cmd+Shift+C"), Some("copy")),
                item("app.paste_tags", tr("Paste Tags"), Some("Cmd+Shift+V"), Some("clipboard-paste")),
                Entry::Separator,
                item("tool.delete", tr("Delete"), None, Some("trash-2")),
                item("ui.find", tr("Find…"), Some("Cmd+F"), Some("search")),
                item("app.replace_tags", tr("Find and Replace in Tags…"), Some("Cmd+Shift+F"), Some("replace")),
                item("selection.clear", tr("Deselect All"), None, Some("x")),
                item("selection.back", tr("Previous Selection"), Some("Cmd+Alt+Z"), Some("undo-dot")),
                item("selection.forward", tr("Next Selection"), Some("Cmd+Alt+Shift+Z"), Some("redo-dot")),
                item("selection.connected", tr("Select Connected Pieces"), Some("Shift+L"), Some("waypoints")),
                item("selection.pin", tr("Pin Selection"), None, Some("pin")),
                Entry::Separator,
                item("app.settings", tr("Settings…"), Some("Cmd+,"), Some("settings")),
            ],
        },
        Menu {
            title: tr("View"),
            entries: vec![
                item("ui.palette", tr("Command Palette…"), Some("Cmd+K"), Some("command")),
                Entry::Separator,
                item("view.zoom_data", tr("Zoom to All Data"), Some("Cmd+0"), Some("maximize")),
                item("view.zoom_selection", tr("Zoom to Selection"), Some("Cmd+E"), Some("scan")),
                item("view.zoom_in", tr("Zoom In"), Some("Plus"), Some("zoom-in")),
                item("view.zoom_out", tr("Zoom Out"), Some("Minus"), Some("zoom-out")),
                item("view.zoom_area", tr("Zoom to an Area…"), None, Some("zoom-in")),
                item("view.isolate", tr("Focus on the Selection"), None, Some("focus")),
                Entry::Separator,
                item("ui.toggle_download_bounds", tr("Shade Areas Not Downloaded"), None, Some("square-dashed")),
                item("ui.toggle_osm_map_veil", tr("Dim OSM Maps Under the Data"), None, Some("contrast")),
                item("ui.toggle_way_direction", tr("Direction of Selected Ways"), None, Some("move-right")),
                item("ui.toggle_right_angles", tr("Right Angles of the Selected Way"), None, Some("square-dashed-bottom")),
                item("ui.toggle_oneway_arrows", tr("One-Way Arrows"), None, Some("triangle")),
                item("ui.toggle_new_highlight", tr("Highlight New Objects"), None, Some("sparkles")),
                item("ui.toggle_wireframe", tr("Wireframe"), None, Some("scan")),
                Entry::Separator,
                item("ui.toggle_left", tr("Left Panel"), Some("Cmd+B"), Some("panel-left")),
                item("ui.toggle_right", tr("Right Panel"), Some("Cmd+Alt+B"), Some("panel-right")),
                item("ui.toggle_panels", tr("Show/Hide Both Panels"), Some("Cmd+\\"), Some("columns-3")),
            ],
        },
        Menu { title: tr("Tools"), entries: tools },
        Menu {
            title: tr("Automation"),
            entries: vec![
                item("app.agents", tr("AI Agents"), None, Some("bot")),
                Entry::Separator,
                item("app.export_journal", tr("Save Steps as Macro…"), None, Some("file-code")),
                item("app.run_script", tr("Run Macro…"), None, Some("play")),
                Entry::Separator,
                item("app.automation_guide", tr("Automation Guide"), None, Some("book-open")),
            ],
        },
    ]
}

pub fn egui_bar(ui: &mut egui::Ui, menus: &[Menu], enabled: impl Fn(&str) -> bool, checked: impl Fn(&str) -> Option<bool>) -> Option<String> {
    let mut clicked = None;
    egui::MenuBar::new().ui(ui, |ui| {
        for m in menus {
            ui.menu_button(m.title, |ui| {
                for e in &m.entries {
                    match e {
                        Entry::Separator => {
                            ui.separator();
                        }
                        Entry::Header(title) => {
                            ui.label(crate::theme::strong(title, crate::theme::size::SMALL).weak());
                        }
                        Entry::Item { id, label, shortcut, icon, toggle } => {
                            let icon = match (toggle, checked(id)) {
                                (true, Some(true)) => "check",
                                (true, _) => "",
                                _ => icon.as_deref().unwrap_or(""),
                            };
                            let text = crate::icons::with(icon, label);
                            let mut b = egui::Button::new(text);
                            if let Some(s) = shortcut {
                                b = b.shortcut_text(crate::icons::shortcut(s));
                            }
                            if ui.add_enabled(enabled(id), b).clicked() {
                                clicked = Some(id.clone());
                            }
                        }
                    }
                }
            });
        }
        ui.menu_button(tr("Help"), |ui| {
            for (id, label) in [("app.start_window", tr("Start Window")), ("app.user_guide", tr("User Guide")), ("app.query_help", tr("Tag Query Reference")), ("app.report_problem", tr("Report a Problem"))] {
                if ui.button(label).clicked() {
                    clicked = Some(id.into());
                }
            }
            ui.separator();
            let tips = if checked("ui.toggle_shortcut_tips") == Some(true) { "check" } else { "" };
            if ui.button(crate::icons::with(tips, tr("Shortcut Tips"))).clicked() {
                clicked = Some("ui.toggle_shortcut_tips".into());
            }
            ui.separator();
            if ui.button(tr("About Mapache")).clicked() {
                clicked = Some("app.about".into());
            }
            if ui.button(tr("Third-party licenses")).clicked() {
                clicked = Some("app.licenses".into());
            }
        });
    });
    clicked
}

#[cfg(target_os = "macos")]
pub mod native {
    use std::collections::HashMap;
    use std::sync::mpsc::{channel, Receiver};
    use std::sync::{Mutex, OnceLock};

    use eframe::egui;
    use muda::{AboutMetadata, CheckMenuItem, Menu as NsMenu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    fn section_headers(bar: &NsMenu, headers: &[(usize, String)]) {
        use muda::ContextMenu;
        use objc2::rc::Retained;
        use objc2::runtime::AnyObject;
        use objc2::{class, msg_send, sel};
        use objc2_foundation::NSString;
        if headers.is_empty() {
            return;
        }
        unsafe {
            let cls = class!(NSMenuItem);
            let can: bool = msg_send![cls, respondsToSelector: sel!(sectionHeaderWithTitle:)];
            let Some(menu) = (bar.ns_menu() as *const AnyObject).as_ref() else { return };
            if !can {
                return;
            }
            let n: isize = msg_send![menu, numberOfItems];
            let item: Option<Retained<AnyObject>> = msg_send![menu, itemAtIndex: n - 1];
            let Some(sub) = item.and_then(|i| msg_send![&*i, submenu]) else { return };
            let sub: Retained<AnyObject> = sub;
            for (at, title) in headers {
                let title = NSString::from_str(title);
                let header: Retained<AnyObject> = msg_send![cls, sectionHeaderWithTitle: &*title];
                let at = *at as isize;
                let _: () = msg_send![&*sub, removeItemAtIndex: at];
                let _: () = msg_send![&*sub, insertItem: &*header, atIndex: at];
            }
        }
    }

    enum Item {
        Plain(MenuItem),
        Check(CheckMenuItem),
    }

    impl Item {
        fn set_enabled(&self, on: bool) {
            match self {
                Item::Plain(i) => i.set_enabled(on),
                Item::Check(i) => i.set_enabled(on),
            }
        }
    }

    use super::{Entry, Menu};
    use crate::i18n::tr;

    static EVENTS: OnceLock<Mutex<Receiver<String>>> = OnceLock::new();

    fn events(ctx: &egui::Context) -> &'static Mutex<Receiver<String>> {
        EVENTS.get_or_init(|| {
            let (tx, rx) = channel();
            let tx = Mutex::new(tx);
            let ctx = ctx.clone();
            MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
                if crate::debug::menu_log() {
                    eprintln!("menu: macOS sent {}", e.id.0);
                }
                let _ = tx.lock().unwrap().send(e.id.0);
                ctx.request_repaint();
            }));
            Mutex::new(rx)
        })
    }

    pub struct NativeMenu {
        _menu: NsMenu,
        items: Vec<(String, Item)>,
        enabled: HashMap<String, bool>,
        rx: &'static Mutex<Receiver<String>>,
    }

    impl NativeMenu {
        pub fn install(menus: &[Menu], ctx: egui::Context) -> Self {
            let bar = NsMenu::new();
            let about = AboutMetadata {
                name: Some("Mapache".into()),
                version: Some(crate::version_label()),
                comments: Some(tr("An accessible desktop OpenStreetMap editor, focused on data quality and ease of use.").into()),
                credits: Some("Fonts: Inter, JetBrains Mono (SIL OFL 1.1). Icons: Lucide (ISC).".into()),
                icon: {
                    let (rgba, w, h) = crate::icons::app_icon();
                    muda::Icon::from_rgba(rgba, w, h).ok()
                },
                ..Default::default()
            };
            let app = Submenu::new("Mapache", true);
            let settings_accel = menus
                .iter()
                .flat_map(|m| &m.entries)
                .find_map(|e| match e {
                    Entry::Item { id, shortcut, .. } if id == "app.settings" => shortcut.as_deref().and_then(|s| s.parse().ok()),
                    _ => None,
                });
            let settings = MenuItem::with_id("app.settings", tr("Settings…"), true, settings_accel);
            let licenses = MenuItem::with_id("app.licenses", tr("Third-party licenses"), true, None);
            let quit = MenuItem::with_id("app.quit", tr("Quit Mapache"), true, "Cmd+Q".parse().ok());
            let _ = app.append_items(&[
                &PredefinedMenuItem::about(Some(tr("About Mapache")), Some(about)),
                &licenses,
                &PredefinedMenuItem::separator(),
                &settings,
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::services(Some(tr("Services"))),
                &PredefinedMenuItem::separator(),
                &PredefinedMenuItem::hide(Some(tr("Hide Mapache"))),
                &PredefinedMenuItem::hide_others(Some(tr("Hide Others"))),
                &PredefinedMenuItem::show_all(Some(tr("Show All"))),
                &PredefinedMenuItem::separator(),
                &quit,
            ]);
            let _ = bar.append(&app);
            let mut items = Vec::new();
            for m in menus {
                let sub = Submenu::new(m.title, true);
                let entries: Vec<&Entry> = m
                    .entries
                    .iter()
                    .filter(|e| !matches!(e, Entry::Item { id, .. } if id == "app.settings"))
                    .collect();
                let entries: Vec<&Entry> = match entries.last() {
                    Some(Entry::Separator) => entries[..entries.len() - 1].to_vec(),
                    _ => entries,
                };
                let mut headers = Vec::new();
                for (at, e) in entries.into_iter().enumerate() {
                    match e {
                        Entry::Separator => {
                            let _ = sub.append(&PredefinedMenuItem::separator());
                        }
                        Entry::Header(title) => {
                            let _ = sub.append(&MenuItem::new(title, false, None));
                            headers.push((at, title.clone()));
                        }
                        Entry::Item { id, label, shortcut, toggle, .. } => {
                            let accel = shortcut.as_deref().filter(|s| s.contains("Cmd")).and_then(|s| s.parse().ok());
                            if *toggle {
                                let it = CheckMenuItem::with_id(id.as_str(), label, true, false, accel);
                                let _ = sub.append(&it);
                                items.push((id.clone(), Item::Check(it)));
                            } else {
                                let it = MenuItem::with_id(id.as_str(), label, true, accel);
                                let _ = sub.append(&it);
                                items.push((id.clone(), Item::Plain(it)));
                            }
                        }
                    }
                }
                let _ = bar.append(&sub);
                section_headers(&bar, &headers);
            }
            let window = Submenu::new(tr("Window"), true);
            let _ = window.append_items(&[&PredefinedMenuItem::minimize(Some(tr("Minimize"))), &PredefinedMenuItem::fullscreen(Some(tr("Enter Full Screen")))]);
            let _ = bar.append(&window);
            let help = Submenu::new(tr("Help"), true);
            let _ = help.append_items(&[
                &MenuItem::with_id("app.start_window", tr("Start Window"), true, None),
                &MenuItem::with_id("app.user_guide", tr("User Guide"), true, None),
                &MenuItem::with_id("app.query_help", tr("Tag Query Reference"), true, None),
                &MenuItem::with_id("app.report_problem", tr("Report a Problem"), true, None),
                &PredefinedMenuItem::separator(),
            ]);
            let tips = CheckMenuItem::with_id("ui.toggle_shortcut_tips", tr("Shortcut Tips"), true, false, None);
            let _ = help.append(&tips);
            items.push(("ui.toggle_shortcut_tips".into(), Item::Check(tips)));
            let _ = bar.append(&help);
            bar.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();
            help.set_as_help_menu_for_nsapp();

            NativeMenu { _menu: bar, items, enabled: HashMap::new(), rx: events(&ctx) }
        }

        pub fn poll(&self) -> Vec<String> {
            self.rx.lock().map(|rx| rx.try_iter().collect()).unwrap_or_default()
        }

        pub fn sync_checked(&self, checked: impl Fn(&str) -> Option<bool>) {
            for (id, it) in &self.items {
                if let (Item::Check(c), Some(on)) = (it, checked(id))
                    && c.is_checked() != on
                {
                    c.set_checked(on);
                }
            }
        }

        pub fn sync_enabled(&mut self, enabled: impl Fn(&str) -> bool) {
            for (id, it) in &self.items {
                let on = enabled(id);
                if self.enabled.get(id) != Some(&on) {
                    if crate::debug::menu_log() {
                        eprintln!("menu: {id} {}", if on { "enabled" } else { "greyed out" });
                    }
                    it.set_enabled(on);
                    self.enabled.insert(id.clone(), on);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn a_key_the_menu_cant_show_follows_the_keymap() {
        let ed = Editor::new();
        let mut keys = crate::keymap::Keymap::new(&ed, BTreeMap::new(), "mapache");
        let label = |keys: &crate::keymap::Keymap, id: &str| {
            spec(&ed, keys).into_iter().flat_map(|m| m.entries).find_map(|e| match e {
                Entry::Item { id: i, label, shortcut, .. } if i == id => Some((label, shortcut)),
                _ => None,
            })
        };
        let (l, s) = label(&keys, "view.zoom_selection").unwrap();
        assert_eq!((l.as_str(), s.as_deref()), (format!("{}  (F)", tr("Zoom to Selection")).as_str(), Some("Cmd+E")), "Cmd+E shown, F written");
        keys.set("view.zoom_selection", Some("Shift+Q".into()));
        let (l, s) = label(&keys, "view.zoom_selection").unwrap();
        if cfg!(target_os = "macos") {
            assert_eq!((l, s), (format!("{}  ({})", tr("Zoom to Selection"), crate::icons::shortcut("Shift+Q")), None), "no Cmd: written, the new key");
        } else {
            assert_eq!((l.as_str(), s.as_deref()), (tr("Zoom to Selection"), Some("Shift+Q")), "shown beside it: not written");
        }
        for e in spec(&ed, &keys).into_iter().flat_map(|m| m.entries) {
            if let Entry::Item { label, shortcut: Some(s), .. } = e {
                assert!(!label.ends_with(&format!("({})", crate::icons::shortcut(&s))), "{label}: shown twice");
            }
        }
    }

    #[test]
    fn three_d_only_with_a_module_that_draws_it() {
        let mut ed = Editor::new();
        for m in mapache_modules::all() {
            ed.add_module(m, false);
        }
        assert!(!ed.has_3d());
        for id in ["view3d", "buildings"] {
            ed.set_module_enabled(id, true).unwrap();
            assert!(ed.has_3d(), "{id}");
            ed.set_module_enabled(id, false).unwrap();
            assert!(!ed.has_3d(), "{id} off");
        }
    }

    #[test]
    fn tools_in_sections_with_headers() {
        let mut ed = Editor::new();
        for m in mapache_modules::all() {
            ed.add_module(m, true);
        }
        let keys = crate::keymap::Keymap::new(&ed, BTreeMap::new(), "mapache");
        let menus = spec(&ed, &keys);
        let tools = &menus.iter().find(|m| m.title == tr("Tools")).unwrap().entries;
        assert!(matches!(tools.first(), Some(Entry::Header(_))));
        for (i, e) in tools.iter().enumerate() {
            if matches!(e, Entry::Separator) {
                assert!(matches!(tools.get(i + 1), Some(Entry::Header(_))), "a header after each separator");
            }
        }
        let headers: Vec<&str> = tools.iter().filter_map(|e| if let Entry::Header(h) = e { Some(h.as_str()) } else { None }).collect();
        for h in ["Edit", "Transform", "Geometry", "Topology", "Relations", "Buildings", "Public transport", "Sidewalks"] {
            assert!(headers.contains(&tr(h).to_uppercase().as_str()), "{h} in {headers:?}");
        }
        let mut ids: Vec<&str> = tools.iter().filter_map(|e| if let Entry::Item { id, .. } = e { Some(id.as_str()) } else { None }).collect();
        let shown = ed.tools().iter().filter(|t| t.info().category != mapache_tools::Category::Panel).count();
        assert_eq!(ids.len(), shown);
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), shown, "each tool once");
    }

    #[test]
    fn tool_names_in_title_case() {
        assert_eq!(title_case("Split into parts along a line"), "Split into Parts Along a Line");
        assert_eq!(title_case("Join at crossings"), "Join at Crossings");
        assert_eq!(title_case("Extend to next way"), "Extend to Next Way");
        assert_eq!(title_case("Orthogonalize"), "Orthogonalize");
    }
}
