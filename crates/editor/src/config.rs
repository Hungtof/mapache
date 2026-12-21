use std::path::{Path, PathBuf};

use crate::Account;
use serde::{Deserialize, Serialize};

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub map_style: String,
    #[serde(default)]
    pub filters: Vec<SavedFilter>,
    #[serde(default)]
    pub ui_theme: String,
    #[serde(default)]
    pub accent_color: String,
    #[serde(default)]
    pub link_color: String,
    #[serde(default)]
    pub mapillary_token: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub panoramax_server: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub panoramax_token: String,
    #[serde(default)]
    pub keymap: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub keymap_preset: String,
    #[serde(default)]
    pub empty_drag: String,
    #[serde(default)]
    pub trackpad_scroll: String,
    #[serde(default)]
    pub scroll_reversed: bool,
    #[serde(default)]
    pub far_drag_m: Option<f64>,
    #[serde(default)]
    pub far_drag_never: bool,
    #[serde(default)]
    pub trackpad_offer_seen: bool,
    #[serde(default)]
    pub remote_control_off: bool,
    #[serde(default)]
    pub agents_off: bool,
    #[serde(default)]
    pub agents_files: bool,
    #[serde(default)]
    pub agents_network: bool,
    #[serde(default)]
    pub agents_no_ask: bool,
    #[serde(default)]
    pub agents_trusted: Vec<String>,
    #[serde(default)]
    pub view3d_reach: u32,
    #[serde(default)]
    pub view3d_window: bool,
    #[serde(default)]
    pub view3d_window_rect: Option<[f32; 4]>,
    #[serde(default)]
    pub tag_hints_off: bool,
    #[serde(default)]
    pub mode_help_off: bool,
    #[serde(default)]
    pub overpass: String,
    #[serde(default)]
    pub overpass_no_fallback: bool,
    #[serde(default)]
    pub open_sections: std::collections::BTreeMap<String, bool>,
    #[serde(default)]
    pub panel_prefs: std::collections::BTreeMap<String, serde_json::Value>,
    #[serde(default)]
    pub hide_download_bounds: bool,
    #[serde(default)]
    pub hide_osm_map_veil: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub osm_map_veil: Option<u8>,
    #[serde(default)]
    pub hide_way_direction: bool,
    #[serde(default)]
    pub hide_right_angles: bool,
    #[serde(default)]
    pub hide_oneway_arrows: bool,
    #[serde(default)]
    pub hide_new_highlight: bool,
    #[serde(default)]
    pub hide_shortcut_tips: bool,
    #[serde(default)]
    pub color_sidewalks: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accessibility_layer: Option<String>,
    #[serde(default)]
    pub hide_lanes: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lanes_opacity: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heatmap_opacity: Option<u8>,
    #[serde(default)]
    pub hide_zebras: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub driving_side: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lanes_centre_colour: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub lanes_zoom: String,
    #[serde(default)]
    pub lanes_one_arrow: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lanes_arrow_every: Option<u16>,
    #[serde(default)]
    pub lanes_no_sign_lines: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lanes_bus_colour: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lanes_bike_colour: Option<[u8; 3]>,
    #[serde(default)]
    pub sidewalk_road_widths: std::collections::BTreeMap<String, f64>,
    #[serde(default)]
    pub favorite_presets: Vec<String>,
    #[serde(default)]
    pub recent_presets: Vec<String>,
    #[serde(default)]
    pub hidden_notes: std::collections::BTreeMap<String, std::collections::BTreeSet<i64>>,
    #[serde(default)]
    pub language: String,
    #[serde(default)]
    pub download_whole_relations: bool,
    #[serde(default)]
    pub disabled_modules: Vec<String>,
    #[serde(default)]
    pub enabled_modules: Vec<String>,
    #[serde(default)]
    pub ignored_issues: Vec<String>,
    #[serde(default)]
    pub poi_icons_off: bool,
    #[serde(default)]
    pub poi_hidden_groups: Vec<String>,
    #[serde(default)]
    pub icon_rules: Vec<IconRule>,
    #[serde(default)]
    pub style_layers: Vec<StyleLayer>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub style_options: std::collections::BTreeMap<String, std::collections::BTreeMap<String, bool>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_imagery: Option<String>,
    #[serde(default)]
    pub start_layer_off: bool,
    #[serde(default)]
    pub start_window_off: bool,
    #[serde(default)]
    pub check_updates: bool,
    #[serde(default)]
    pub recent_files: Vec<Recent>,
    #[serde(default)]
    pub recent_downloads: Vec<RecentDownload>,
    #[serde(default)]
    pub recent_comments: Vec<RecentText>,
    #[serde(default)]
    pub recent_sources: Vec<RecentText>,
    #[serde(default)]
    pub recent_changeset_tags: Vec<RecentText>,
    #[serde(default)]
    pub last_work: Option<LastWork>,
    #[serde(default)]
    pub tip_next: usize,
    #[serde(default)]
    pub seen_version: String,
    #[serde(default)]
    pub imagery_keys: std::collections::BTreeMap<String, String>,
    #[serde(default)]
    pub custom_imagery: Vec<CustomImagery>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub saved_offsets: Vec<SavedOffset>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedOffset {
    pub imagery: String,
    pub name: String,
    pub offset: [f64; 2],
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CustomImagery {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub wms: bool,
    #[serde(default = "default_max_zoom")]
    pub max_zoom: u8,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub headers: std::collections::BTreeMap<String, String>,
}

fn default_max_zoom() -> u8 {
    22
}

pub const DEFAULT_IMAGERY: &str = "osm-carto";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedFilter {
    pub query: String,
    pub mode: String,
    #[serde(default)]
    pub invert: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

pub const LANES_OPACITY: u8 = 100;
pub const OSM_MAP_VEIL: u8 = 60;

impl Settings {
    pub fn lanes_opacity(&self) -> u8 {
        self.lanes_opacity.filter(|v| (20..=100).contains(v)).unwrap_or(LANES_OPACITY)
    }

    pub fn osm_map_veil(&self) -> u8 {
        self.osm_map_veil.filter(|v| (10..=90).contains(v)).unwrap_or(OSM_MAP_VEIL)
    }

    pub fn apply_view(&self, view: &mut crate::View) {
        use mapache_core::filter::{Filter, FilterMode};
        if !self.map_style.is_empty() {
            view.style = self.map_style.clone();
        }
        view.filters.filters = self
            .filters
            .iter()
            .filter_map(|f| {
                let mut x = Filter::new(&f.query, FilterMode::parse(&f.mode).unwrap_or(FilterMode::Hide), f.invert).ok()?;
                x.enabled = f.enabled;
                Some(x)
            })
            .collect();
        view.version += 1;
    }

    pub fn capture_view(&mut self, view: &crate::View) {
        self.map_style = view.style.clone();
        self.filters = view
            .filters
            .filters
            .iter()
            .map(|f| SavedFilter { query: f.text.clone(), mode: f.mode.name().into(), invert: f.invert, enabled: f.enabled })
            .collect();
    }
}

pub fn cache_dir() -> Option<PathBuf> {
    dir().map(|d| d.join("cache"))
}

pub use mapache_io::config_dir as dir;

fn read<T: for<'de> Deserialize<'de>>(name: &str, private: bool) -> Option<T> {
    read_file(&dir()?.join(name), private)
}

pub fn read_file<T: for<'de> Deserialize<'de>>(path: &Path, private: bool) -> Option<T> {
    let s = std::fs::read_to_string(path).ok()?;
    if private {
        make_private(path);
    }
    match serde_json::from_str(&s) {
        Ok(v) => Some(v),
        Err(e) => {
            keep_bad(path, &e.to_string());
            None
        }
    }
}

fn keep_bad(path: &Path, why: &str) {
    let mut bad = path.as_os_str().to_owned();
    bad.push(".bad");
    let bad = PathBuf::from(bad);
    match std::fs::copy(path, &bad) {
        Ok(_) => eprintln!("{}: {why} (a copy is kept in {})", path.display(), bad.display()),
        Err(e) => eprintln!("{}: {why} (no copy kept: {e})", path.display()),
    }
}

fn make_private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = std::fs::metadata(path)
            && m.permissions().mode() & 0o077 != 0
        {
            let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
        }
    }
    let _ = path;
}

fn write<T: Serialize>(name: &str, v: &T, private: bool) -> Result<(), String> {
    let d = dir().ok_or("no config folder")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let s = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    write_file(&d.join(name), &s, private)
}

pub fn write_file(path: &Path, text: &str, private: bool) -> Result<(), String> {
    use mapache_io::atomic::{write_bytes, Keep};
    write_bytes(path, if private { Keep::Private } else { Keep::Durable }, text.as_bytes())
}

pub fn write_json<T: Serialize + ?Sized>(path: &Path, value: &T, private: bool) -> Result<(), String> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    write_file(path, &serde_json::to_string_pretty(value).map_err(|e| e.to_string())?, private)
}

fn load_settings(path: &Path) -> Settings {
    let Ok(text) = std::fs::read_to_string(path) else { return Settings::default() };
    make_private(path);
    let value: serde_json::Value = match serde_json::from_str(&text) {
        Ok(v) => v,
        Err(e) => {
            keep_bad(path, &e.to_string());
            return Settings::default();
        }
    };
    match lenient::<Settings>(value) {
        Ok((s, bad)) => {
            if !bad.is_empty() {
                keep_bad(path, &format!("left at their defaults, as they don't read: {}", bad.join(", ")));
            }
            s
        }
        Err(e) => {
            keep_bad(path, &e);
            Settings::default()
        }
    }
}

fn lenient<T: Default + Serialize + for<'de> Deserialize<'de>>(value: serde_json::Value) -> Result<(T, Vec<String>), String> {
    let whole = match serde_json::from_value::<T>(value.clone()) {
        Ok(t) => return Ok((t, Vec::new())),
        Err(e) => e.to_string(),
    };
    let (serde_json::Value::Object(fields), Ok(serde_json::Value::Object(base))) = (value, serde_json::to_value(T::default())) else { return Err(whole) };
    let (mut good, mut bad) = (serde_json::Map::new(), Vec::new());
    for (k, v) in fields {
        let mut one = base.clone();
        one.insert(k.clone(), v.clone());
        if serde_json::from_value::<T>(serde_json::Value::Object(one)).is_ok() {
            good.insert(k, v);
        } else {
            bad.push(k);
        }
    }
    serde_json::from_value(serde_json::Value::Object(good)).map(|t| (t, bad)).map_err(|e| e.to_string())
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Recent {
    pub path: PathBuf,
    pub at: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecentDownload {
    pub action: String,
    pub params: serde_json::Value,
    pub label: String,
    pub at: u64,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct RecentText {
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct LastWork {
    #[serde(default)]
    pub files: Vec<PathBuf>,
    #[serde(default)]
    pub downloads: Vec<RecentDownload>,
    #[serde(default)]
    pub imagery: Vec<serde_json::Value>,
    #[serde(default)]
    pub view: Option<(f64, f64, f64)>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub server: String,
}

impl LastWork {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.downloads.is_empty()
    }
}

pub const RECENT_FILES: usize = 12;
pub const RECENT_DOWNLOADS: usize = 8;
pub const RECENT_CHANGESET: usize = 10;

pub fn of_server(kept: &str, key: &str) -> bool {
    kept == key || (kept.is_empty() && matches!(key, "dev" | "live"))
}

fn keep_per_server<T>(list: &mut Vec<T>, n: usize, server: impl Fn(&T) -> &str) {
    let mut seen: Vec<(String, usize)> = Vec::new();
    list.retain(|x| {
        let s = server(x).to_string();
        match seen.iter_mut().find(|(k, _)| *k == s) {
            Some((_, c)) => {
                *c += 1;
                *c <= n
            }
            None => {
                seen.push((s, 1));
                true
            }
        }
    });
}

pub fn remember_file(list: &mut Vec<Recent>, path: &Path, at: u64, server: &str) {
    list.retain(|r| !(r.path == path && of_server(&r.server, server)));
    list.insert(0, Recent { path: path.to_path_buf(), at, server: server.to_string() });
    keep_per_server(list, RECENT_FILES, |r| &r.server);
}

pub fn remember_download(list: &mut Vec<RecentDownload>, d: RecentDownload) {
    list.retain(|r| !(r.action == d.action && r.params == d.params && of_server(&r.server, &d.server)));
    list.insert(0, d);
    keep_per_server(list, RECENT_DOWNLOADS, |r| &r.server);
}

pub fn remember_text(list: &mut Vec<RecentText>, text: &str, server: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    list.retain(|r| !(r.text == text && of_server(&r.server, server)));
    list.insert(0, RecentText { text: text.to_string(), server: server.to_string() });
    keep_per_server(list, RECENT_CHANGESET, |r| &r.server);
}

pub fn texts_of(list: &[RecentText], server: &str) -> Vec<String> {
    list.iter().filter(|r| of_server(&r.server, server)).map(|r| r.text.clone()).collect()
}

impl Settings {
    pub fn load() -> Self {
        dir().map(|d| load_settings(&d.join("settings.json"))).unwrap_or_default()
    }
    pub fn save(&self) -> Result<(), String> {
        write("settings.json", self, true)
    }
    pub fn start_imagery(&self) -> Option<String> {
        match self.start_imagery.as_deref() {
            None => Some(self.server().info().background.unwrap_or_else(|| DEFAULT_IMAGERY.to_string())),
            Some("") => None,
            Some(id) => Some(id.to_string()),
        }
    }
    pub fn download_server(&self) -> mapache_io::osm_auth::Server {
        self.server()
    }
    pub fn server(&self) -> mapache_io::osm_auth::Server {
        mapache_io::osm_auth::Server::in_table(&self.server).unwrap_or_else(mapache_io::osm_auth::Server::dev)
    }
}

pub fn unsure_uploads() -> Vec<mapache_io::upload::Unsure> {
    read("upload-unsure.json", false).unwrap_or_default()
}

pub fn keep_unsure(u: mapache_io::upload::Unsure) -> Result<(), String> {
    let mut all = unsure_uploads();
    all.retain(|x| !(x.server == u.server && x.changeset == u.changeset));
    all.push(u);
    write("upload-unsure.json", &all, false)
}

pub fn forget_unsure(web: &str, changeset: u64) -> Result<(), String> {
    let mut all = unsure_uploads();
    all.retain(|x| !(x.server == web && x.changeset == changeset));
    write("upload-unsure.json", &all, false)
}

pub fn load_accounts() -> Vec<Account> {
    read::<Vec<Account>>("accounts.json", true).unwrap_or_else(|| read::<Account>("account.json", true).into_iter().collect())
}

pub fn load_account() -> Option<Account> {
    let web = Settings::load().server().web;
    crate::default_account(&load_accounts(), &web).filter(|a| a.signed_in()).cloned()
}

pub fn add_account(web: &str, user: &str) -> Result<Account, String> {
    let user = user.trim();
    if user.is_empty() {
        return Err("Type the account's user name".into());
    }
    let mut all = load_accounts();
    if all.iter().any(|a| a.server == web && a.is(0, user)) {
        return Err(format!("{user} is already in the list"));
    }
    let a = Account { server: web.to_string(), uid: 0, user: user.to_string(), token: String::new(), permissions: Vec::new(), default: false };
    all.push(a.clone());
    write_accounts(&all)?;
    Ok(a)
}

pub fn sign_out_account(a: &Account) -> Result<(), String> {
    let mut all = load_accounts();
    for x in all.iter_mut().filter(|x| x.same_as(a)) {
        x.token.clear();
        x.permissions.clear();
    }
    write_accounts(&all)
}

pub fn save_account(a: &Account) -> Result<bool, String> {
    let mut all = load_accounts();
    let new = match all.iter_mut().find(|x| x.same_as(a)) {
        Some(x) => {
            let default = x.default;
            *x = a.clone();
            x.default = default;
            false
        }
        None => {
            all.push(a.clone());
            true
        }
    };
    write_accounts(&all)?;
    Ok(new)
}

pub fn remove_account(a: &Account) -> Result<(), String> {
    let mut all = load_accounts();
    all.retain(|x| !x.same_as(a));
    write_accounts(&all)
}

pub fn make_default_account(a: &Account) -> Result<(), String> {
    let mut all = load_accounts();
    if !all.iter().any(|x| x.same_as(a)) {
        return Err(format!("{} isn't in the list", a.user));
    }
    for x in all.iter_mut().filter(|x| x.server == a.server) {
        x.default = x.same_as(a);
    }
    write_accounts(&all)
}

fn write_accounts(all: &[Account]) -> Result<(), String> {
    write("accounts.json", &all, true)?;
    match dir().map(|d| std::fs::remove_file(d.join("account.json"))) {
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
        _ => Ok(()),
    }
}

pub const JOSM_RULES: &[&str] = &[
    "addresses", "combinations", "deprecated", "geometry", "highway", "multiple", "numeric", "relation", "religion", "territories", "unnecessary", "wikipedia",
];
const JOSM_RULES_URL: &str = "https://raw.githubusercontent.com/JOSM/josm/master/resources/data/validator/";

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct StyleLayer {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub url: String,
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub options: std::collections::BTreeMap<String, bool>,
}

pub fn wiki_pack_path() -> Option<PathBuf> {
    dir().map(|d| d.join("wiki-pack.json"))
}

pub fn load_wiki_pack() -> Option<mapache_io::wiki_pack::Pack> {
    let p = mapache_io::wiki_pack::Pack::load(&wiki_pack_path()?).ok()?;
    (p.version >= mapache_io::wiki_pack::VERSION).then_some(p)
}

pub fn use_wiki_pack(pack: Option<std::sync::Arc<mapache_io::wiki_pack::Pack>>) {
    mapache_validator::set_wiki_geometry(pack.map(|p| -> mapache_validator::TagGeometry { std::sync::Arc::new(move |k: &str, v: Option<&str>| p.geometry(k, v)) }));
}

pub fn styles_dir() -> Option<PathBuf> {
    dir().map(|d| d.join("styles"))
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct IconRule {
    pub when: String,
    pub icon: String,
}

pub fn download_josm_rules() -> Result<(usize, usize, bool), String> {
    let mut files = Vec::new();
    for name in JOSM_RULES {
        let body = mapache_io::http::get_text(&format!("{JOSM_RULES_URL}{name}.mapcss"), &format!("{name}.mapcss"))?;
        files.push((name.to_string(), body));
    }
    let day: String = mapache_core::timestamp::format(mapache_core::timestamp::now()).chars().take(10).collect();
    let (pack, report) = mapache_validator::mapcss_pack::josm_pack(&files, &day);
    let as_mapcss = pack.mapcss.iter().map(|m| m.rules.len()).sum();
    let on = mapache_packs::manage::keep_made(&pack, "generated:josm", report, true, true)?;
    Ok((pack.rules.len(), as_mapcss, on))
}

#[cfg(test)]
mod file_tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("mapache-config-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn lanes_drawing_as_usual_until_set() {
        let s: Settings = serde_json::from_str(r#"{"driving_side": "left"}"#).unwrap();
        assert!(s.lanes_zoom.is_empty() && !s.lanes_one_arrow && !s.lanes_no_sign_lines && s.lanes_arrow_every.is_none());
        assert_eq!((s.lanes_bus_colour, s.lanes_bike_colour), (None, None));
        assert!(s.lanes_centre_colour.is_empty() && !serde_json::to_string(&s).unwrap().contains("lanes_centre_colour"));
        let s = Settings { lanes_zoom: "farther".into(), lanes_bus_colour: Some([200, 40, 30]), lanes_centre_colour: "white".into(), ..s };
        let text = serde_json::to_string(&s).unwrap();
        assert!(text.contains(r#""lanes_bus_colour":[200,40,30]"#) && !text.contains("lanes_bike_colour"));
        let back: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!((back.lanes_zoom.as_str(), back.lanes_bus_colour), ("farther", Some([200, 40, 30])));
        assert_eq!(back.lanes_centre_colour, "white");
    }

    #[test]
    fn a_wrongly_typed_setting_keeps_the_rest_and_the_file() {
        let d = temp("lenient");
        let path = d.join("settings.json");
        let text = r#"{"mapillary_token": "abc", "hide_lanes": "yes", "imagery_keys": {"bing": "k"}, "favorite_presets": 3}"#;
        std::fs::write(&path, text).unwrap();
        let s = load_settings(&path);
        assert_eq!(s.mapillary_token, "abc");
        assert_eq!(s.imagery_keys.get("bing").map(String::as_str), Some("k"));
        assert!(!s.hide_lanes && s.favorite_presets.is_empty());
        assert_eq!(std::fs::read_to_string(d.join("settings.json.bad")).unwrap(), text);

        std::fs::write(&path, "{oops").unwrap();
        assert!(load_settings(&path).mapillary_token.is_empty());
        assert_eq!(std::fs::read_to_string(d.join("settings.json.bad")).unwrap(), "{oops");
        assert!(read_file::<Vec<String>>(&path, false).is_none());

        let _ = std::fs::remove_file(d.join("settings.json.bad"));
        std::fs::write(&path, r#"{"hide_lanes": true}"#).unwrap();
        assert!(load_settings(&path).hide_lanes);
        assert!(!d.join("settings.json.bad").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn recent_files_once_latest_first_and_so_many() {
        let mut list = Vec::new();
        for i in 0..20 {
            remember_file(&mut list, Path::new(&format!("/d/{i}.osm")), i, "dev");
        }
        assert_eq!(list.len(), RECENT_FILES);
        assert_eq!(list[0].path, Path::new("/d/19.osm"));
        remember_file(&mut list, Path::new("/d/15.osm"), 99, "dev");
        assert_eq!((list[0].path.as_path(), list[0].at), (Path::new("/d/15.osm"), 99));
        assert_eq!(list.iter().filter(|r| r.path == Path::new("/d/15.osm")).count(), 1);
        assert_eq!(list.len(), RECENT_FILES);
    }

    #[test]
    fn changeset_texts_once_latest_first_per_server_and_never_blank() {
        let mut list = Vec::new();
        for i in 0..15 {
            remember_text(&mut list, &format!("comment {i}"), "dev");
        }
        remember_text(&mut list, "  ", "dev");
        remember_text(&mut list, "comment 12 ", "dev");
        remember_text(&mut list, "on the real map", "live");
        let dev = texts_of(&list, "dev");
        assert_eq!(dev.len(), RECENT_CHANGESET);
        assert_eq!(dev[0], "comment 12");
        assert_eq!(dev.iter().filter(|t| *t == "comment 12").count(), 1);
        assert_eq!(texts_of(&list, "live"), ["on the real map"]);
    }

    #[test]
    fn each_server_has_its_own_recent_lists() {
        let mut list = Vec::new();
        remember_file(&mut list, Path::new("/d/a.osm"), 1, "dev");
        remember_file(&mut list, Path::new("/d/b.osm"), 2, "ogf");
        remember_file(&mut list, Path::new("/d/a.osm"), 3, "ogf");
        assert_eq!(list.iter().filter(|r| of_server(&r.server, "ogf")).map(|r| r.path.to_str().unwrap()).collect::<Vec<_>>(), ["/d/a.osm", "/d/b.osm"]);
        assert_eq!(list.iter().filter(|r| of_server(&r.server, "dev")).count(), 1);
        for i in 0..30 {
            remember_file(&mut list, Path::new(&format!("/d/{i}.osm")), 10 + i, "dev");
        }
        assert_eq!(list.iter().filter(|r| r.server == "dev").count(), RECENT_FILES);
        assert_eq!(list.iter().filter(|r| r.server == "ogf").count(), 2);
        assert!(of_server("", "dev") && of_server("", "live") && !of_server("", "ogf"));
    }

    #[test]
    fn recent_downloads_once_by_what_they_ask() {
        let d = |bbox: &str, at| RecentDownload { action: "osm.download".into(), params: serde_json::json!({ "bbox": bbox }), label: bbox.into(), at, server: "dev".into() };
        let mut list = Vec::new();
        remember_download(&mut list, d("a", 1));
        remember_download(&mut list, d("b", 2));
        remember_download(&mut list, d("a", 3));
        assert_eq!(list.iter().map(|r| (r.label.as_str(), r.at)).collect::<Vec<_>>(), [("a", 3), ("b", 2)]);
        for i in 0..20 {
            remember_download(&mut list, d(&i.to_string(), i));
        }
        assert_eq!(list.len(), RECENT_DOWNLOADS);
    }

    #[test]
    fn slider_values_until_set() {
        let d = temp("sliders");
        let path = d.join("settings.json");
        let s = load_settings(&path);
        assert_eq!((s.lanes_opacity(), s.osm_map_veil()), (LANES_OPACITY, OSM_MAP_VEIL));
        std::fs::write(&path, "{}").unwrap();
        let s = load_settings(&path);
        assert_eq!((s.lanes_opacity(), s.osm_map_veil()), (LANES_OPACITY, OSM_MAP_VEIL));
        std::fs::write(&path, r#"{"lanes_opacity": 0, "osm_map_veil": 95}"#).unwrap();
        let s = load_settings(&path);
        assert_eq!((s.lanes_opacity(), s.osm_map_veil()), (LANES_OPACITY, OSM_MAP_VEIL));
        let s = Settings { lanes_opacity: Some(40), osm_map_veil: Some(30), ..s };
        std::fs::write(&path, serde_json::to_string(&s).unwrap()).unwrap();
        let back = load_settings(&path);
        assert_eq!((back.lanes_opacity(), back.osm_map_veil()), (40, 30));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn mouse_and_trackpad_settings_are_kept() {
        let d = temp("mouse");
        let path = d.join("settings.json");
        std::fs::write(&path, "{}").unwrap();
        let s = load_settings(&path);
        assert_eq!((s.empty_drag.as_str(), s.trackpad_scroll.as_str(), s.scroll_reversed), ("", "", false));
        let s = Settings { empty_drag: "pan".into(), trackpad_scroll: "pan".into(), scroll_reversed: true, ..s };
        std::fs::write(&path, serde_json::to_string(&s).unwrap()).unwrap();
        let back = load_settings(&path);
        assert_eq!((back.empty_drag.as_str(), back.trackpad_scroll.as_str(), back.scroll_reversed), ("pan", "pan", true));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn files_are_replaced_whole() {
        let d = temp("write");
        let path = d.join("off.json");
        write_file(&path, "[\"a\"]", false).unwrap();
        write_file(&path, "[\"b\"]", false).unwrap();
        assert_eq!(read_file::<Vec<String>>(&path, false).unwrap(), ["b"]);
        let left: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(left, ["off.json"]);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[cfg(unix)]
    #[test]
    fn private_files_are_the_owners_alone() {
        use std::os::unix::fs::PermissionsExt;
        let d = temp("private");
        let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        let path = d.join("settings.json");
        std::fs::write(&path, "{}").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        write_file(&path, "{}", true).unwrap();
        assert_eq!(mode(&path), 0o600);
        let accounts = d.join("accounts.json");
        std::fs::write(&accounts, "[]").unwrap();
        std::fs::set_permissions(&accounts, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_file::<Vec<Account>>(&accounts, true).unwrap().is_empty());
        assert_eq!(mode(&accounts), 0o600);
        let _ = std::fs::remove_dir_all(&d);
    }
}
