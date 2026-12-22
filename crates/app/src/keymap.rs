use std::collections::{BTreeMap, HashMap};
use std::sync::RwLock;

use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use mapache_editor::Editor;

use crate::palette::APP_COMMANDS;

#[derive(Clone, Debug)]
pub struct Binding {
    pub id: String,
    pub name: String,
    pub category: String,
    pub icon: String,
    pub default: Option<String>,
}

const ALIASES: &[(&str, &str)] = &[("Backspace", "tool.delete"), ("Equals", "view.zoom_in")];

const MENU_ACCELERATORS: &[(&str, &str)] = &[("view.zoom_data", "Cmd+0"), ("view.zoom_selection", "Cmd+E"), ("app.download_area", "Cmd+Shift+D")];

const MENU_COMMANDS: &[(&str, &str, &str, &str, Option<&str>)] = &[
    ("ui.palette", "Command palette", "View", "command", Some("Cmd+K")),
    ("ui.find", "Find with a tag query (the command palette, ? typed)", "Edit", "search", Some("Cmd+F")),
    ("app.review", "Review & upload changes", "File", "cloud-upload", Some("Cmd+Shift+U")),
    ("app.changesets", "Your changesets", "File", "git-commit-horizontal", None),
    ("app.open_session", "Open session", "File", "folder-open", None),
    ("app.save_session", "Save session", "File", "archive", None),
    ("app.export_changes", "Export changes (.osc)", "File", "file-down", None),
    ("app.settings", "Settings", "App", "settings", Some("Cmd+,")),
    ("layer.close", "Close layer", "Layers", "x", Some("Cmd+W")),
];

const MAC: bool = cfg!(target_os = "macos");

const JOSM: &[(&str, &str)] = &[
    ("file.new", "Cmd+N"),
    ("app.open_dialog", "Cmd+O"),
    ("app.save", "Cmd+S"),
    ("app.save_as", "Cmd+Shift+S"),
    ("app.save_session", "Cmd+Alt+S"),
    ("layer.close", "Cmd+F4"),
    ("app.download_area", "Cmd+Shift+Down"),
    ("app.download_along_selected", "Alt+Shift+D"),
    ("app.download_object", "Cmd+Shift+O"),
    ("osm.download_referrers", if MAC { "Control+Alt+D" } else { "Cmd+Alt+D" }),
    ("osm.update_areas", "Cmd+U"),
    ("osm.update", "Cmd+Alt+U"),
    ("app.review", "Cmd+Shift+Up"),
    ("app.changesets", "Cmd+Alt+C"),
    ("app.settings", if MAC { "Cmd+Comma" } else { "F12" }),
    ("edit.undo", "Cmd+Z"),
    ("edit.redo", "Cmd+Y"),
    ("app.paste_tags", "Cmd+Shift+V"),
    ("tool.duplicate", "Cmd+D"),
    ("tool.delete", "Delete"),
    ("tool.purge", "Cmd+Shift+P"),
    ("ui.find", "Cmd+F"),
    ("selection.clear", "Escape"),
    ("ui.palette", if MAC { "Control+Space" } else { "Cmd+Space" }),
    ("view.zoom_in", "Plus"),
    ("view.zoom_out", "Minus"),
    ("view.zoom_data", "1"),
    ("view.zoom_selection", "3"),
    ("view.go_to", "Cmd+J"),
    ("ui.toggle_wireframe", "Cmd+W"),
    ("ui.toggle_panels", "Tab"),
    ("app.history", if MAC { "Control+H" } else { "Cmd+H" }),
    ("data.validate", "Shift+V"),
    ("tool.split_way", "P"),
    ("tool.combine_ways", "C"),
    ("tool.reverse_way", "R"),
    ("tool.simplify_way", "Shift+Y"),
    ("tool.align_circle", "O"),
    ("tool.align_line", "L"),
    ("tool.distribute", "Shift+B"),
    ("tool.orthogonalize", "Q"),
    ("tool.mirror", "Shift+M"),
    ("tool.create_circle", "Shift+O"),
    ("tool.parallel", "Shift+P"),
    ("tool.extrude", "X"),
    ("tool.merge_nodes", "M"),
    ("tool.unglue", "G"),
    ("tool.join_areas", "Shift+J"),
    ("tool.create_multipolygon", "Cmd+B"),
    ("tool.update_multipolygon", "Cmd+Shift+B"),
    ("app.building_mode", "B"),
    ("tool.join_crossings", "Shift+I"),
];

pub fn is_modifier(key: Key) -> bool {
    matches!(key, Key::ShiftLeft | Key::ShiftRight | Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight | Key::SuperLeft | Key::SuperRight)
}

pub fn parse(s: &str) -> Option<KeyboardShortcut> {
    let mut mods = Modifiers::NONE;
    let mut key = None;
    for part in s.split('+') {
        match part {
            "Cmd" | "Ctrl" => mods |= Modifiers::COMMAND,
            "Control" => mods |= Modifiers::CTRL,
            "Shift" => mods |= Modifiers::SHIFT,
            "Alt" => mods |= Modifiers::ALT,
            k => key = Key::from_name(k),
        }
    }
    key.map(|k| KeyboardShortcut::new(mods, k))
}

pub fn format(mods: Modifiers, key: Key) -> String {
    let mut s = String::new();
    if mods.command || mods.mac_cmd || (mods.ctrl && !MAC) {
        s.push_str("Cmd+");
    }
    if mods.ctrl && MAC {
        s.push_str("Control+");
    }
    if mods.alt {
        s.push_str("Alt+");
    }
    if mods.shift {
        s.push_str("Shift+");
    }
    s.push_str(key.name());
    s
}

pub struct Keymap {
    pub bindings: Vec<Binding>,
    overrides: BTreeMap<String, String>,
    josm: bool,
}

static CURRENT: RwLock<Option<HashMap<String, String>>> = RwLock::new(None);

pub fn shown(id: &str, fallback: &str) -> String {
    crate::icons::shortcut(&display(id).unwrap_or_else(|| fallback.to_string()))
}

pub fn with_key(name: &str, id: &str) -> String {
    match display(id) {
        Some(k) => format!("{name}  {}", crate::icons::shortcut(&k)),
        None => name.to_string(),
    }
}

pub fn display(id: &str) -> Option<String> {
    CURRENT.read().ok()?.as_ref()?.get(id).cloned()
}

impl Keymap {
    pub fn new(editor: &Editor, mut overrides: BTreeMap<String, String>, preset: &str) -> Self {
        overrides.retain(|_, s| !parse(s).is_some_and(|k| is_modifier(k.logical_key)));
        let mut bindings: Vec<Binding> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        let mut add = |b: Binding| {
            if seen.insert(b.id.clone()) {
                bindings.push(b);
            }
        };
        for c in APP_COMMANDS {
            let category = if c.id.starts_with("view.") || c.id.starts_with("ui.") {
                "View"
            } else if matches!(c.id, "app.copy" | "app.paste" | "app.paste_in_place" | "app.copy_tags" | "app.paste_tags" | "app.replace_tags") {
                "Edit"
            } else {
                "File"
            };
            add(Binding { id: c.id.into(), name: c.name.into(), category: category.into(), icon: c.icon.into(), default: c.shortcut.map(Into::into) });
        }
        for (id, name, category, icon, default) in MENU_COMMANDS {
            add(Binding { id: (*id).into(), name: (*name).into(), category: (*category).into(), icon: (*icon).into(), default: default.map(Into::into) });
        }
        for a in editor.actions() {
            if a.params.iter().any(|p| p.required) || a.scripts_only || matches!(a.id.as_str(), "file.open" | "file.save" | "layer.close") {
                continue;
            }
            add(Binding { id: a.id.clone(), name: a.name.clone(), category: a.category.clone(), icon: a.icon.clone().unwrap_or_default(), default: a.shortcut.clone() });
        }
        let josm = preset == "josm";
        if josm {
            for b in &mut bindings {
                b.default = JOSM.iter().find(|(id, _)| *id == b.id).map(|(_, k)| k.to_string());
            }
        }
        let k = Keymap { bindings, overrides, josm };
        k.publish();
        k
    }

    fn publish(&self) {
        let map: HashMap<String, String> = self.bindings.iter().filter_map(|b| Some((b.id.clone(), self.get(&b.id)?))).collect();
        if let Ok(mut c) = CURRENT.write() {
            *c = Some(map);
        }
    }

    pub fn overrides(&self) -> &BTreeMap<String, String> {
        &self.overrides
    }

    fn default_of(&self, id: &str) -> Option<String> {
        self.bindings.iter().find(|b| b.id == id).and_then(|b| b.default.clone())
    }

    pub fn get(&self, id: &str) -> Option<String> {
        match self.overrides.get(id) {
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.clone()),
            None => self.default_of(id),
        }
    }

    pub fn is_default(&self, id: &str) -> bool {
        !self.overrides.contains_key(id)
    }

    pub fn owner(&self, shortcut: &str, except: &str) -> Option<&Binding> {
        let k = parse(shortcut)?;
        self.bindings.iter().find(|b| b.id != except && self.get(&b.id).and_then(|s| parse(&s)) == Some(k))
    }

    pub fn set(&mut self, id: &str, shortcut: Option<String>) -> Option<String> {
        let mut taken = None;
        if let Some(s) = &shortcut
            && let Some(other) = self.owner(s, id).map(|b| (b.id.clone(), b.name.clone()))
        {
            self.overrides.insert(other.0, String::new());
            taken = Some(other.1);
        }
        let value = shortcut.unwrap_or_default();
        if Some(&value) == self.default_of(id).as_ref() || (value.is_empty() && self.default_of(id).is_none()) {
            self.overrides.remove(id);
        } else {
            self.overrides.insert(id.into(), value);
        }
        self.publish();
        taken
    }

    pub fn reset(&mut self, id: &str) {
        self.overrides.remove(id);
        self.publish();
    }

    pub fn reset_all(&mut self) {
        self.overrides.clear();
        self.publish();
    }

    pub fn menu_accelerator(&self, id: &str) -> Option<String> {
        match self.get(id) {
            Some(s) if s.contains("Cmd") => Some(s),
            Some(_) if self.is_default(id) && !self.josm => MENU_ACCELERATORS.iter().find(|(i, _)| *i == id).map(|(_, s)| s.to_string()),
            Some(_) => None,
            None => None,
        }
    }

    pub fn key_bindings(&self, menu_ids: &[String]) -> Vec<(KeyboardShortcut, String)> {
        let mut out: Vec<(KeyboardShortcut, String)> = Vec::new();
        for b in &self.bindings {
            let Some(k) = self.get(&b.id).and_then(|s| parse(&s)) else { continue };
            if MAC && k.modifiers.command && menu_ids.contains(&b.id) {
                continue;
            }
            out.push((k, b.id.clone()));
        }
        if !MAC && !self.josm {
            for (id, s) in MENU_ACCELERATORS {
                if self.is_default(id)
                    && let Some(k) = parse(s)
                {
                    out.push((k, id.to_string()));
                }
            }
        }
        for (s, id) in ALIASES {
            if self.is_default(id)
                && let Some(k) = parse(s)
            {
                out.push((k, id.to_string()));
            }
        }
        out.sort_by_key(|(k, _)| std::cmp::Reverse(k.modifiers.shift as u8 + (k.modifiers.command || k.modifiers.ctrl) as u8 + k.modifiers.alt as u8));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_keys_with_equals_too() {
        let ed = Editor::new();
        let mut k = Keymap::new(&ed, BTreeMap::new(), "mapache");
        assert_eq!((k.get("view.zoom_in").as_deref(), k.get("view.zoom_out").as_deref()), (Some("Plus"), Some("Minus")));
        let on = |k: &Keymap, key: Key| k.key_bindings(&[]).into_iter().any(|(s, id)| s.logical_key == key && id == "view.zoom_in");
        assert!(on(&k, Key::Plus) && on(&k, Key::Equals));
        k.set("view.zoom_in", Some("I".into()));
        assert!(!on(&k, Key::Equals));
    }

    #[test]
    fn overrides_conflicts_and_reset() {
        let ed = Editor::new();
        let mut k = Keymap::new(&ed, BTreeMap::new(), "mapache");
        assert_eq!(k.get("view.zoom_selection").as_deref(), Some("F"));
        assert_eq!(k.get("tool.orthogonalize").as_deref(), Some("Q"));
        let taken = k.set("view.zoom_selection", Some("Q".into()));
        assert!(taken.is_some());
        assert_eq!(k.get("tool.orthogonalize"), None);
        assert_eq!(display("view.zoom_selection").as_deref(), Some("Q"));
        k.set("view.zoom_selection", Some("F".into()));
        assert!(k.is_default("view.zoom_selection"));
        k.reset_all();
        assert_eq!(k.get("tool.orthogonalize").as_deref(), Some("Q"));
        assert_eq!(k.menu_accelerator("view.zoom_selection").as_deref(), Some("Cmd+E"));
        assert_eq!(format(Modifiers::COMMAND | Modifiers::SHIFT, Key::K), "Cmd+Shift+K");
        assert_eq!(parse("Cmd+,").map(|s| s.logical_key), Some(Key::Comma));
    }

    #[test]
    fn a_modifier_saved_as_a_key_is_dropped() {
        let ed = Editor::new();
        let saved = BTreeMap::from([("view.zoom_selection".to_string(), "Cmd+ControlLeft".to_string()), ("tool.orthogonalize".to_string(), "Shift+K".to_string())]);
        let k = Keymap::new(&ed, saved, "mapache");
        assert!(k.is_default("view.zoom_selection"));
        assert_eq!(k.get("view.zoom_selection").as_deref(), Some("F"));
        assert_eq!(k.get("tool.orthogonalize").as_deref(), Some("Shift+K"), "a real shortcut stays");
    }

    const PRESETS: &[&str] = &["mapache", "josm"];

    fn all(preset: &str) -> Keymap {
        let mut ed = Editor::new();
        for m in mapache_modules::all() {
            ed.add_module(m, true);
        }
        Keymap::new(&ed, BTreeMap::new(), preset)
    }

    #[test]
    fn the_josm_preset() {
        let k = all("josm");
        for (id, key) in JOSM {
            assert!(k.bindings.iter().any(|b| b.id == *id), "{id} isn't a command");
            assert_eq!(parse(key).map(|s| format(s.modifiers, s.logical_key)).as_deref(), Some(*key), "{id}: written as format writes it");
        }
        for b in &k.bindings {
            let listed = JOSM.iter().find(|(id, _)| *id == b.id).map(|(_, key)| key.to_string());
            assert_eq!(k.get(&b.id), listed, "{}: JOSM's key or none", b.id);
        }
        assert_eq!(k.get("tool.create_multipolygon").as_deref(), Some("Cmd+B"));
        assert_eq!(k.get("ui.toggle_panels").as_deref(), Some("Tab"), "JOSM's Tab hides its panels");
        assert_eq!(k.get("ui.toggle_left"), None, "not JOSM's");
        assert_eq!(k.get("view.zoom_area"), None, "JOSM's zoom mode has no key");
        assert_eq!(k.menu_accelerator("view.zoom_selection"), None);
        assert!(!k.key_bindings(&[]).iter().any(|(s, _)| s.logical_key == Key::E));
        for preset in PRESETS {
            let k = all(preset);
            let mut seen: HashMap<KeyboardShortcut, &str> = HashMap::new();
            for b in &k.bindings {
                if let Some(s) = k.get(&b.id).and_then(|s| parse(&s)) {
                    assert!(seen.insert(s, &b.id).is_none(), "{preset}: {} and {} share a key", b.id, seen[&s]);
                }
            }
        }
        assert_eq!(all("mapache").get("tool.create_multipolygon").as_deref(), Some("Shift+M"));
    }

    #[test]
    fn the_control_key() {
        let k = parse("Control+H").unwrap();
        assert_eq!(k.modifiers, Modifiers::CTRL);
        assert_eq!(format(k.modifiers, k.logical_key), if MAC { "Control+H" } else { "Cmd+H" });
        if MAC {
            let pressed = |m: Modifiers| m.matches_logically(k.modifiers);
            assert!(pressed(Modifiers::CTRL));
            assert!(!pressed(Modifiers::MAC_CMD | Modifiers::COMMAND), "⌘H isn't ⌃H");
        }
    }

    #[test]
    fn defaults_typed_on_any_keyboard() {
        use Key::*;
        let by_layout = [Backslash, Backtick, Slash, Pipe, Colon, Semicolon, Quote, Questionmark, Exclamationmark, OpenBracket, CloseBracket, OpenCurlyBracket, CloseCurlyBracket];
        for preset in PRESETS {
            let k = all(preset);
            for b in &k.bindings {
                let Some(s) = k.get(&b.id) else { continue };
                let key = parse(&s).unwrap_or_else(|| panic!("{preset}: {}'s {s} isn't a key", b.id)).logical_key;
                if b.id == "ui.toggle_panels" && s == "Cmd+\\" {
                    continue;
                }
                assert!(!by_layout.contains(&key), "{preset}: {}'s {s} depends on the keyboard", b.id);
            }
        }
    }
}
