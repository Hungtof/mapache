#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod autosave;
mod brands_ui;
mod building_ui;
mod cache;
mod servers;
mod leave_ui;
mod start_ui;
mod tips;
mod updates;
mod changesets_ui;
mod continuity;
mod debug;
mod file_dialog;
mod graphics;
mod icons;
mod styles_ui;
mod poi;
mod wiki_ui;
mod wikidata;
mod history_ui;
mod history_list;
mod hours_ui;
mod i18n;
mod imagery;
mod loader;
mod log;
mod log_ui;
#[cfg(target_os = "macos")]
mod macos_open;
mod map;
mod members_list;
mod menus;
mod agents_ui;
mod scripts_ui;
mod traces_ui;
#[cfg(test)]
mod reference_doc;
mod keymap;
mod licenses_ui;
mod query_help;
mod notes_ui;
mod object_menu;
mod ontology_ui;
mod analysis_ui;
mod outliner;
mod panel_order;
mod pictures;
mod photos;
mod query_ui;
mod download_object_ui;
mod remote;
mod agent;

const AGENT_TASKS: &[&str] = &["file.open", "reference.open", "osm.download", "osm.update", "osm.download_referrers", "osm.download_object", "osm.update_areas", "relation.download_members", "osm.download_query", "osm.download_along", "osm.download_polygon", "osm.conflicts", "validator.get_josm_rules", "pack.install", "pack.restore"];
mod review;
mod session;
mod settings_ui;
mod tag_hints;
mod junction_ui;
mod lanes_ui;
mod lanes_marks;
mod lanes_mesh;
mod profile_ui;
mod recent_selections;
mod replace_ui;
mod sidewalk_diagram;
mod crossings_ui;
mod palette;
mod props;
mod radial;
mod theme;
mod ui;
mod terrain;
mod throttle;
mod view3d;
mod shapes_ui;
mod view3d_gpu;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Key, KeyboardShortcut, Modifiers, RichText, Vec2};
use mapache_core::{BBox, Command, LatLon, Prim};
use mapache_editor::{ActionCall, Editor, Event, Grants};
use serde_json::{json, Value};

use map::MapView;
use palette::{Palette, Pick};
use props::Props;
use crate::i18n::{tr, tr_msg, trf, trn, trnf};

const BETA: bool = true;

fn version_label() -> String {
    let v = env!("MAPACHE_VERSION");
    if BETA { trf("{v} (beta)", &[("v", &v)]) } else { v.to_string() }
}

fn main() -> eframe::Result {
    if let Some(api) = graphics::probe_arg() {
        graphics::probe_main(&api);
    }
    mapache_io::api::set_version(env!("MAPACHE_VERSION"));
    log::start(env!("MAPACHE_VERSION"));
    let files: Vec<PathBuf> = std::env::args().skip(1).filter(|a| !a.starts_with("-psn_")).map(PathBuf::from).collect();
    #[cfg(target_os = "macos")]
    {
        macos_open::name_the_app();
        macos_open::install();
    }
    let shot = debug::unattended();
    let viewport = egui::ViewportBuilder::default().with_inner_size([1400.0, 900.0]).with_title("Mapache").with_icon(icons::window_icon());
    let viewport = match debug::window_at().filter(|_| shot) {
        Some(at) => viewport.with_position(at).with_active(false),
        None => viewport,
    };
    let state = mapache_editor::config::dir().map(|d| d.join(if shot { "window-shot.ron" } else { "window.ron" }));
    if let (true, Some(f)) = (shot, &state) {
        let _ = std::fs::remove_file(f);
    }
    let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || eframe::run_native(
        "Mapache",
        eframe::NativeOptions {
            viewport,
            renderer: eframe::Renderer::Wgpu,
            wgpu_options: wgpu_options(graphics::choose(env!("MAPACHE_VERSION"))),
            persist_window: !shot,
            persistence_path: state,
            ..Default::default()
        },
        Box::new(move |cc| {
            if let Some(gpu) = &cc.wgpu_render_state {
                let i = gpu.adapter.get_info();
                log::write(&format!("Graphics: {} ({:?}, {:?}) {} {}", i.name, i.device_type, i.backend, i.driver, i.driver_info));
            }
            cc.egui_ctx.set_theme(egui::Theme::Dark);
            theme::apply(&cc.egui_ctx);
            if std::env::var_os("MAPACHE_SCREENSHOT").is_some() {
                cc.egui_ctx.all_styles_mut(|s| s.animation_time = 0.0);
            }
            let app = App::new(files, cc.egui_ctx.clone());
            Ok(Box::new(app))
        }),
    )));
    let ran = match ran {
        Ok(ran) => ran,
        Err(panic) => {
            if !shot {
                log::ended(log::Ended::Panic);
            }
            std::panic::resume_unwind(panic)
        }
    };
    if let Err(e) = &ran {
        log::write(&format!("Mapache couldn't start: {e}"));
        log::closed();
        if !shot {
            log::ended(log::Ended::NoWindow(e.to_string()));
        }
    }
    ran
}

fn wgpu_options(backends: Option<egui_wgpu::wgpu::Backends>) -> egui_wgpu::WgpuConfiguration {
    let mut options = egui_wgpu::WgpuConfiguration::default();
    if let (Some(backends), egui_wgpu::WgpuSetup::CreateNew(new)) = (backends, &mut options.wgpu_setup) {
        new.instance_descriptor.backends = backends;
    }
    options
}

fn download_line(d: &mapache_editor::download::Download) -> String {
    let size = mapache_tools::bbox_param(&d.call.params, "bbox").ok().flatten().map(|b| {
        let (a, c) = (b.min, b.max);
        let w = mapache_core::geodesy::distance(a, mapache_core::LatLon { lon: c.lon, ..a });
        let h = mapache_core::geodesy::distance(a, mapache_core::LatLon { lat: c.lat, ..a });
        format!(", {w:.0} × {h:.0} m")
    });
    format!("{} from {}{}", d.call.action, d.server.name, size.unwrap_or_default())
}

enum Job {
    Open(PathBuf),
    Reference(PathBuf, loader::RefMeta),
    Download(mapache_editor::download::Download),
    SignIn(mapache_io::osm_auth::Server, String, String, Option<mapache_editor::Account>),
    Upload(mapache_editor::upload::Upload),
    Conflicts(String, Vec<(mapache_core::OsmType, i64, u32)>),
    History(mapache_core::OsmId, Option<String>),
    Import(String),
    ImportReference(String, loader::RefMeta),
    JosmRules,
    InstallStyle(String, String, String),
    Recover(autosave::Found),
}

const REFERENCE_EXTS: &[&str] = &["geojson", "json", "kml", "kmz", "shp", "gpx"];

impl Job {
    fn for_path(p: PathBuf) -> Job {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if REFERENCE_EXTS.contains(&ext.as_str()) {
            Job::Reference(p, Default::default())
        } else {
            Job::Open(p)
        }
    }
}

fn could_be_tag(k: &str, v: &str) -> bool {
    !k.contains(char::is_whitespace) && !k.contains("://") && !v.is_empty() && k.chars().count() <= 255 && v.chars().count() <= 255
}

fn names_objects(text: &str) -> bool {
    if text.len() > 64 * 1024 || text.lines().any(|l| l.split("://").next().is_some_and(|k| k.contains('='))) {
        return false;
    }
    let (ids, bad) = mapache_core::OsmId::parse_list(text);
    !ids.is_empty() && bad.is_empty()
}

fn is_session(p: &std::path::Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("mapache"))
}

struct App {
    timing: bool,
    before_wireframe: Option<String>,
    changesets: changesets_ui::ChangesetsWindow,
    to_upload: throttle::Throttled<(u64, u64), bool>,
    applicable: std::cell::RefCell<Option<(ApplicableKey, Vec<&'static str>)>>,
    shape_areas: std::cell::RefCell<ShapeAreas>,
    view3d: view3d::View3d,
    shapes_win: shapes_ui::ShapesWindow,
    shapes_reopen: bool,
    checks_from_issues: bool,
    room_top: f32,
    room_bottom: f32,
    editor: Editor,
    map: MapView,
    props: Props,
    palette: Palette,
    keymap: Vec<(KeyboardShortcut, String)>,
    keys: keymap::Keymap,
    settings_win: settings_ui::SettingsWindow,
    hovered_tool: Option<String>,
    radial_shown: Option<radial::Shown>,
    preview: Option<((String, u64, u64), Result<Command, String>)>,
    preview_asked: Option<String>,
    had_focus: bool,
    focus_seen: Option<egui::Id>,
    typed_in_field: bool,
    tabs: Vec<egui::Event>,
    map_mode_base: Option<usize>,
    settings_unsaved: bool,
    status: (String, Instant, u64),
    note_pin: bool,
    counts: throttle::Throttled<Option<(u64, u64)>, (usize, usize, usize)>,
    show_left: bool,
    filtered: Option<((u64, u64, u64), (usize, usize))>,
    show_right: bool,
    outliner: outliner::Outliner,
    review: review::ReviewPanel,
    settings: mapache_editor::config::Settings,
    start_layer: Option<u64>,
    start_layer_due: bool,
    zoom_pending: bool,
    keep_view: bool,
    zoom_target: Option<BBox>,
    show_world: bool,
    launch_view: Option<(f64, f64, f64)>,
    debug: debug::Debug,
    menus: Vec<menus::Menu>,
    #[cfg(target_os = "macos")]
    native_menu: menus::native::NativeMenu,
    show_about: bool,
    licenses: licenses_ui::Licenses,
    query_help: query_help::QueryHelp,
    log_window: log_ui::LogWindow,
    script_save: scripts_ui::SaveWindow,
    script_run: scripts_ui::RunWindow,
    traces: traces_ui::TracesWindow,
    fetching: Vec<(String, loader::Pending<Result<Value, String>>)>,
    along_width: f64,
    imagery: imagery::Imagery,
    loading: Option<loader::Loading>,
    loading_for: Option<u64>,
    open_queue: Vec<(Job, Option<u64>)>,
    view_version: u64,
    styles: rustc_hash::FxHashMap<String, std::sync::Arc<mapache_render::mapcss::Style>>,
    style_stats: rustc_hash::FxHashMap<String, (usize, usize)>,
    style_options: rustc_hash::FxHashMap<String, Vec<mapache_render::mapcss::StyleSetting>>,
    autosave: autosave::Autosave,
    imagery_used: std::collections::HashMap<u64, (usize, Vec<String>)>,
    history_win: history_ui::HistoryWindow,
    photos: photos::Photos,
    download_from: Option<String>,
    remote: Option<remote::Remote>,
    agents: Option<agent::Agents>,
    agents_elsewhere: Option<Instant>,
    remote_error: Option<String>,
    remote_after: Option<(Vec<mapache_core::OsmId>, Vec<(String, String)>, bool)>,
    remote_pending: Vec<remote::Command>,
    remote_imagery: Vec<String>,
    brands: Option<loader::Pending<Result<String, String>>>,
    brands_started: bool,
    pack_install: Option<loader::Pending<Result<Value, String>>>,
    pack_install_url: Option<String>,
    tag_clipboard: Option<String>,
    tag_clipboard_read: bool,
    pack_defaults: Option<loader::Pending<Result<Vec<String>, String>>>,
    wikidata_facts: Option<std::sync::mpsc::Receiver<()>>,
    query_win: query_ui::QueryWindow,
    object_win: download_object_ui::ObjectWindow,
    replace_win: replace_ui::ReplaceWindow,
    recent: recent_selections::RecentSelections,
    wiki: wiki_ui::Wiki,
    style_catalog: styles_ui::StyleCatalog,
    tool_params: rustc_hash::FxHashMap<String, Value>,
    last_tool: Option<LastTool>,
    tool_bar_rect: Option<egui::Rect>,
    tool_rects: Vec<(String, egui::Rect)>,
    session_path: Option<PathBuf>,
    session_saved: Vec<(u64, u64)>,
    title: String,
    accounts: Vec<mapache_editor::Account>,
    notes: notes_ui::Notes,
    quit_asking: bool,
    quit_confirmed: bool,
    quit_after_upload: bool,
    reset_asking: bool,
    merge_asking: Option<(u64, ActionCall, mapache_editor::MergeReport)>,
    far_drag_asking: Option<(u64, ActionCall, f64)>,
    mode_change: Option<ModeChange>,
    link_choice: Option<remote::Command>,
    start: start_ui::StartWindow,
    new_version: Option<String>,
    latest_version: Option<String>,
    updates_asked: Option<std::time::Instant>,
    updates_rx: Option<std::sync::mpsc::Receiver<Option<String>>>,
    session_downloads: Vec<mapache_editor::config::RecentDownload>,
    recover: Vec<(autosave::Found, bool)>,
    recovering: Vec<autosave::Found>,
    data_changed_at: Instant,
    ctx: egui::Context,
}

fn menu_ids(menus: &[menus::Menu]) -> Vec<String> {
    menus.iter().flat_map(|m| &m.entries).filter_map(|e| if let menus::Entry::Item { id, .. } = e { Some(id.clone()) } else { None }).chain(["app.settings".to_string()]).collect()
}

type ToolEntry = (String, String, Option<String>, &'static str);
type ApplicableKey = (SelectionKey, u64);

#[derive(Default)]
struct ShapeAreas {
    key: Option<SelectionKey>,
    any: bool,
    ids: Option<Vec<String>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct SelectionKey {
    generation: u64,
    selection: u64,
}

impl SelectionKey {
    fn of(l: &mapache_editor::Layer) -> Self {
        SelectionKey { generation: l.ds.generation(), selection: l.selection_version() }
    }

    fn fits(&self, l: &mapache_editor::Layer, any_data: bool) -> bool {
        self.selection == l.selection_version() && (any_data || self.generation == l.ds.generation())
    }
}

#[derive(Clone, Debug)]
struct ModeChange {
    to: String,
    confirmed: bool,
    then_off: Option<String>,
    then_link: Option<remote::Command>,
}

impl App {
    fn apply_poi_settings(&mut self) {
        let s = &self.settings;
        self.map.poi.on = !s.poi_icons_off;
        self.map.poi.hidden = s.poi_hidden_groups.clone();
        self.map.poi.rules = s.icon_rules.iter().filter_map(|r| mapache_core::query::Query::parse(&r.when).ok().map(|q| (q, r.icon.clone()))).collect();
        self.map.poi.version += 1;
        self.outliner.poi_on = self.map.poi.on;
        self.outliner.poi_hidden = self.map.poi.hidden.clone();
    }

    fn save_settings(&mut self) {
        if let Err(e) = self.settings.save() {
            self.set_status(trf("⚠ settings not saved ({e})", &[("e", &e)]));
        }
    }

    fn after_rules_change(&mut self) {
        self.save_settings();
        self.editor.invalidate_issues();
        self.data_changed_at = Instant::now();
    }

    fn apply_keys(&mut self) {
        self.menus = menus::spec(&self.editor, &self.keys);
        #[cfg(target_os = "macos")]
        {
            self.native_menu = menus::native::NativeMenu::install(&self.menus, self.ctx.clone());
        }
        self.keymap = self.keys.key_bindings(&menu_ids(&self.menus));
        self.settings.keymap = self.keys.overrides().clone();
        self.save_settings();
    }

    fn new(files: Vec<PathBuf>, ctx: egui::Context) -> Self {
        let opened_with_files = !files.is_empty();
        let settings = mapache_editor::config::Settings::load();
        i18n::set(i18n::resolve(&settings.language));
        let mut editor = Editor::for_user(i18n::current());
        mapache_modules::register(&mut editor, &settings, mapache_modules::chosen(&settings));
        imagery::set_from_modules(&editor.module_imagery());
        editor.set_language(i18n::current());
        let keys = keymap::Keymap::new(&editor, settings.keymap.clone(), &settings.keymap_preset);
        let menus = menus::spec(&editor, &keys);
        #[cfg(target_os = "macos")]
        let native_menu = menus::native::NativeMenu::install(&menus, ctx.clone());
        theme::set_theme(&ctx, &settings.ui_theme);
        theme::set_colors(&ctx, None, theme::parse_hex(&settings.link_color));
        let keymap = keys.key_bindings(&menu_ids(&menus));

        let mut app = App {
            timing: std::env::var_os("MAPACHE_TIMING").is_some(),
            before_wireframe: None,
            changesets: Default::default(),
            to_upload: Default::default(),
            applicable: Default::default(),
            shape_areas: Default::default(),
            view3d: Default::default(),
            shapes_win: Default::default(),
            shapes_reopen: false,
            checks_from_issues: false,
            room_top: 0.0,
            room_bottom: 0.0,
            editor,
            map: MapView::default(),
            props: Props::default(),
            palette: Palette::default(),
            keymap,
            keys,
            settings_win: settings_ui::SettingsWindow::default(),
            hovered_tool: None,
            radial_shown: None,
            preview: None,
            preview_asked: None,
            had_focus: false,
            focus_seen: None,
            typed_in_field: false,
            tabs: Vec::new(),
            map_mode_base: None,
            settings_unsaved: false,
            status: (tr("Ready").into(), Instant::now(), 0),
            note_pin: false,
            counts: Default::default(),
            show_left: true,
            filtered: None,
            show_right: true,
            outliner: outliner::Outliner::default(),
            review: review::ReviewPanel::default(),
            settings,
            start_layer: None,
            start_layer_due: false,
            zoom_pending: false,
            keep_view: false,
            zoom_target: None,
            show_world: true,
            launch_view: None,
            debug: debug::Debug::from_env(),
            menus,
            #[cfg(target_os = "macos")]
            native_menu,
            show_about: false,
            licenses: Default::default(),
            query_help: Default::default(),
            log_window: Default::default(),
            script_save: Default::default(),
            script_run: Default::default(),
            traces: Default::default(),
            fetching: Vec::new(),
            along_width: 100.0,
            imagery: imagery::Imagery::new(ctx.clone()),
            loading: None,
            open_queue: files.iter().filter(|p| !is_session(p)).cloned().map(|p| (Job::for_path(p), None)).collect(),
            loading_for: None,
            data_changed_at: Instant::now(),
            autosave: autosave::Autosave::default(),
            imagery_used: Default::default(),
            history_win: history_ui::HistoryWindow::default(),
            photos: photos::Photos::default(),
            download_from: None,
            remote: None,
            agents: None,
            agents_elsewhere: None,
            remote_error: None,
            remote_after: None,
            remote_pending: Vec::new(),
            remote_imagery: Vec::new(),
            brands: None,
            brands_started: false,
            pack_install: None,
            pack_install_url: None,
            tag_clipboard: None,
            tag_clipboard_read: false,
            pack_defaults: None,
            wikidata_facts: None,
            tool_params: Default::default(),
            query_win: Default::default(),
            object_win: Default::default(),
            replace_win: Default::default(),
            recent: Default::default(),
            wiki: Default::default(),
            style_catalog: Default::default(),
            last_tool: None,
            tool_bar_rect: None,
            tool_rects: Vec::new(),
            accounts: Vec::new(),
            session_path: None,
            session_saved: Vec::new(),
            title: String::new(),
            notes: notes_ui::Notes::default(),
            quit_asking: false,
            quit_confirmed: false,
            quit_after_upload: false,
            reset_asking: false,
            merge_asking: None,
            far_drag_asking: None,
            mode_change: None,
            link_choice: None,
            start: start_ui::StartWindow::new(false, 0),
            new_version: None,
            latest_version: None,
            updates_asked: None,
            updates_rx: None,
            session_downloads: Vec::new(),
            recover: Vec::new(),
            recovering: Vec::new(),
            view_version: u64::MAX,
            styles: rustc_hash::FxHashMap::default(),
            style_stats: rustc_hash::FxHashMap::default(),
            style_options: rustc_hash::FxHashMap::default(),
            ctx: ctx.clone(),
        };
        #[cfg(target_os = "macos")]
        macos_open::set_context(&ctx);
        app.update_title();
        app.accounts = mapache_editor::config::load_accounts();
        app.sync_account();
        app.photos.mapillary_token = photos::mapillary_token(&app.settings.mapillary_token);
        app.photos.panoramax = app.settings.panoramax_server.clone();
        app.photos.panoramax_token = app.settings.panoramax_token.clone();
        app.editor.ignored = app.settings.ignored_issues.iter().cloned().collect();
        if !app.autosave.disabled && (app.debug.screenshot.is_none() || std::env::var_os("MAPACHE_SHOW_RECOVERY").is_some()) {
            app.recover = autosave::recoverable().into_iter().map(|f| (f, true)).collect();
        }
        app.settings.apply_view(&mut app.editor.view);
        app.map.show_bounds = !app.settings.hide_download_bounds;
        app.map.veil_osm_maps = !app.settings.hide_osm_map_veil;
        app.map.veil_strength = f32::from(app.settings.osm_map_veil()) / 100.0;
        app.map.show_direction = !app.settings.hide_way_direction;
        app.map.show_right_angles = !app.settings.hide_right_angles;
        app.map.show_oneway = !app.settings.hide_oneway_arrows;
        app.map.color_sidewalks = app.settings.color_sidewalks;
        app.outliner.rating = app.settings.accessibility_layer.as_deref().and_then(|v| v.split_once(':')).map(|(a, b)| (a.to_string(), b.to_string()));
        app.map.show_lanes = !app.settings.hide_lanes;
        app.map.show_zebras = !app.settings.hide_zebras;
        app.apply_lanes_look();
        app.map.lanes_opacity = f32::from(app.settings.lanes_opacity()) / 100.0;
        app.outliner.analysis.heatmap_opacity = app.settings.heatmap_opacity.unwrap_or(crate::analysis_ui::HEATMAP_OPACITY).clamp(10, 90);
        app.map.grid_opacity = f32::from(app.outliner.analysis.heatmap_opacity) / 100.0;
        app.map.drag_pans = app.settings.empty_drag == "pan";
        app.map.pad_pans = app.settings.trackpad_scroll == "pan";
        app.map.scroll_reversed = app.settings.scroll_reversed;
        app.map.far_drag = (!app.settings.far_drag_never).then(|| app.settings.far_drag_m.unwrap_or(map::FAR_DRAG_M));
        app.map.pad_zoomed = std::env::var_os("MAPACHE_PAD_ZOOMED").is_some();
        if let Ok(k) = std::env::var("MAPACHE_MODE_CHANGE")
            && app.changes_mode(&k)
        {
            app.mode_change = Some(ModeChange { to: k, confirmed: false, then_off: None, then_link: None });
        }
        let scripted = debug::unattended() || std::env::var_os("MAPACHE_ACTIONS").is_some();
        let key = app.editor.server.key();
        if !scripted {
            app.launch_view = app.settings.last_work.as_ref().filter(|w| mapache_editor::config::of_server(&w.server, &key)).and_then(|w| w.view);
        }
        let start = std::env::var("MAPACHE_TAB").is_ok_and(|t| t == "start") || (!app.settings.start_window_off && !opened_with_files && !scripted);
        app.start = start_ui::StartWindow::new(start, app.settings.tip_next);
        let version = env!("MAPACHE_VERSION").to_string();
        if app.settings.seen_version != version {
            app.new_version = (!app.settings.seen_version.is_empty()).then(|| version.clone());
        }
        if start || app.settings.seen_version != version {
            app.settings.tip_next = app.settings.tip_next.wrapping_add(usize::from(start));
            app.settings.seen_version = version;
            if !scripted {
                app.save_settings();
            }
        }
        if let Ok(v) = std::env::var("MAPACHE_LATEST") {
            app.latest_version = Some(v);
        } else if start && !scripted && app.settings.check_updates {
            app.ask_updates(&ctx);
        }
        app.apply_poi_settings();
        app.props.favorites = app.settings.favorite_presets.clone();
        app.props.recent = app.settings.recent_presets.clone();
        app.props.hints.on = !app.settings.tag_hints_off;
        tag_hints::load_offline();
        mapache_editor::wikidata_facts::install();
        theme::load_folds(app.settings.open_sections.clone());
        theme::load_prefs(app.settings.panel_prefs.clone());
        if !debug::unattended() || std::env::var_os("MAPACHE_REMOTE").is_some() {
            match remote::Remote::start(ctx.clone()) {
                Ok(r) => {
                    r.set_enabled(!app.settings.remote_control_off);
                    app.remote = Some(r);
                }
                Err(e) => app.remote_error = Some(e),
            }
        }
        if app.settings.view3d_reach > 0 {
            app.view3d.reach = app.settings.view3d_reach.clamp(500, 3000);
        }
        app.view3d.separate = app.settings.view3d_window;
        app.view3d.window_rect = app.settings.view3d_window_rect;
        app.start_agents(&ctx);
        app.imagery.keys = app.settings.imagery_keys.clone();
        app.imagery.custom = app.settings.custom_imagery.clone();
        app.imagery.saved_offsets = app.settings.saved_offsets.clone();
        app.add_start_imagery();
        app.add_start_layer();
        app.sync_look();
        for p in files.into_iter().filter(|p| is_session(p)) {
            app.open_session(p);
        }
        app.start_next_load();
        app
    }

    fn style_layer(&mut self, id: &str) -> Option<std::sync::Arc<mapache_render::mapcss::Style>> {
        let key = format!("layer:{id}");
        if let Some(s) = self.styles.get(&key) {
            return Some(s.clone());
        }
        let dir = mapache_editor::config::styles_dir()?.join(id);
        let main = mapache_io::styles::main_file(&dir)?;
        let src = std::fs::read_to_string(dir.join(&main)).ok()?;
        match mapache_render::mapcss::Style::parse(&src) {
            Ok(s) => {
                let images = mapache_io::styles::images(&dir, &main).into_iter().collect();
                let options = self.settings.style_layers.iter().find(|l| l.id == id).map(|l| l.options.clone()).unwrap_or_default();
                let s = std::sync::Arc::new(s.with_images(images).with_settings(&options));
                self.style_stats.insert(id.to_string(), (s.rule_count(), s.skipped));
                self.style_options.insert(id.to_string(), s.settings.clone());
                self.styles.insert(key, s.clone());
                Some(s)
            }
            Err(e) => {
                self.set_status(format!("⚠ {id}: {e}"));
                None
            }
        }
    }

    fn restyle(&mut self) {
        self.styles.retain(|k, _| !k.contains('|'));
        self.view_version = self.view_version.wrapping_add(1_000_000);
        self.sync_look();
    }

    fn sync_zoom(&mut self) {
        let z = self.map.look.style.uses_zoom.then(|| mapache_render::mapcss::zoom_of(self.map.scale));
        if z != self.map.look.zoom {
            let mut look = self.map.look.clone();
            look.zoom = z;
            self.map.look = look;
        }
    }

    fn sync_look(&mut self) {
        if self.view_version == self.editor.view.version {
            return;
        }
        self.view_version = self.editor.view.version;
        let name = self.editor.view.style.clone();
        let style = match self.styles.get(&name) {
            Some(s) => Ok(s.clone()),
            None => {
                let parsed = match name.as_str() {
                    "dark" => Ok(mapache_render::mapcss::Style::dark()),
                    "light" => Ok(mapache_render::mapcss::Style::light()),
                    "wireframe" => Ok(mapache_render::mapcss::Style::wireframe()),
                    path => std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}")).and_then(|src| mapache_render::mapcss::Style::parse(&src).map_err(|e| format!("{path}: {e}"))).map(|s| {
                        let file = std::path::Path::new(path);
                        let images = match (file.parent(), file.file_name()) {
                            (Some(dir), Some(name)) => mapache_io::styles::images(dir, std::path::Path::new(name)).into_iter().collect(),
                            _ => Default::default(),
                        };
                        let options = self.settings.style_options.get(path).cloned().unwrap_or_default();
                        let s = s.with_images(images).with_settings(&options);
                        self.style_options.insert(format!("main:{path}"), s.settings.clone());
                        s
                    }),
                };
                parsed.map(|s| {
                    let s = std::sync::Arc::new(s);
                    self.styles.insert(name.clone(), s.clone());
                    s
                })
            }
        };
        let style = match style {
            Ok(s) => s,
            Err(e) => {
                self.warn(e);
                self.map.look.style.clone()
            }
        };
        self.map.wireframe = name == "wireframe";
        let layers: Vec<String> = if self.map.wireframe { Vec::new() } else { self.settings.style_layers.iter().filter(|l| l.enabled).map(|l| l.id.clone()).collect() };
        let style = if layers.is_empty() {
            style
        } else {
            let key = format!("{name}|{}", layers.join("|"));
            match self.styles.get(&key) {
                Some(s) => s.clone(),
                None => {
                    let loaded: Vec<std::sync::Arc<mapache_render::mapcss::Style>> = layers.iter().filter_map(|id| self.style_layer(id)).collect();
                    let refs: Vec<&mapache_render::mapcss::Style> = loaded.iter().map(|s| s.as_ref()).collect();
                    let s = std::sync::Arc::new(style.stack(&refs));
                    self.styles.insert(key, s.clone());
                    s
                }
            }
        };
        let zoom = style.uses_zoom.then(|| mapache_render::mapcss::zoom_of(self.map.scale));
        self.map.look = mapache_render::Look { style, filters: std::sync::Arc::new(self.editor.view.filters.clone()), zoom, highlight_new: !self.settings.hide_new_highlight };
        self.settings.capture_view(&self.editor.view);
        self.save_settings();
        self.ctx.request_repaint();
    }

    fn uploading(&self) -> bool {
        self.loading.as_ref().is_some_and(|l| l.is_upload())
    }

    fn sync_account(&mut self) {
        self.editor.accounts = self.accounts.clone();
        for chosen in [&mut self.review.upload_as, &mut self.notes.as_user] {
            if chosen.as_deref().is_some_and(|u| self.editor.account(Some(u)).is_err()) {
                *chosen = None;
            }
        }
    }

    fn sign_in(&mut self, server: mapache_io::osm_auth::Server) {
        self.sign_in_for(server, mapache_io::osm_auth::SCOPES.to_string());
    }

    fn sign_in_for(&mut self, server: mapache_io::osm_auth::Server, scopes: String) {
        self.sign_in_job(server, scopes, None);
    }

    fn sign_in_job(&mut self, server: mapache_io::osm_auth::Server, scopes: String, want: Option<mapache_editor::Account>) {
        let had = want.as_ref().or_else(|| mapache_editor::default_account(&self.accounts, &server.web)).map(|a| a.permissions.as_slice()).unwrap_or_default();
        let scopes = mapache_io::osm_auth::scopes_keeping(had, &scopes);
        match mapache_io::osm_auth::client_id(&server) {
            None => self.set_status(trf("⚠ This build can't sign in to {server}, because it was built without an app registration there", &[("server", &tr(&mapache_editor::server_label(&server.web)))])),
            Some(id) => {
                self.queue_job(Job::SignIn(server, id.to_string(), scopes, want));
                self.set_status(tr("Allow Mapache in the browser").into());
            }
        }
    }

    fn sign_out(&mut self, a: &mapache_editor::Account) {
        match mapache_editor::config::sign_out_account(a) {
            Ok(()) => {
                self.accounts = mapache_editor::config::load_accounts();
                self.set_status(trf("Signed out of {user}", &[("user", &a.user)]));
            }
            Err(e) => self.warn(e),
        }
        self.sync_account();
    }

    fn account_named(&self, web: &str, user: &str) -> Option<mapache_editor::Account> {
        self.accounts.iter().find(|a| a.server == web && a.user == user).cloned()
    }

    fn account(&self) -> Option<mapache_editor::Account> {
        self.editor.account(None).ok()
    }

    fn upload_account(&self) -> Option<mapache_editor::Account> {
        self.editor.account(self.review.upload_as.as_deref()).ok()
    }

    fn check_conflicts(&mut self) {
        self.check_conflicts_of(self.editor.layer().map(|l| l.uid));
    }

    fn check_conflicts_of(&mut self, target: Option<u64>) {
        let Some(uid) = target else { return };
        if let Some((api, objs)) = self.editor.with_layer(uid, |ed| ed.conflict_query()).flatten() {
            if objs.is_empty() {
                self.set_status(tr("Nothing to check, as no existing object was edited").into());
            } else {
                self.queue_job_for(Job::Conflicts(api, objs), target);
            }
        }
    }

    fn on_target<R>(&mut self, target: Option<u64>, f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
        let r = target.and_then(|uid| self.editor.with_layer(uid, f));
        if r.is_none() {
            self.set_status(tr("⚠ The layer this was for is closed, so what came back is left out").into());
        }
        r
    }

    fn start_upload(&mut self) {
        if self.loading.is_some() || !self.open_queue.is_empty() {
            self.set_status(tr("⚠ Wait for the download or task in progress to finish before uploading").into());
            return;
        }
        if self.upload_account().is_none() {
            self.set_status(tr("⚠ Sign in first").into());
            return;
        }
        let mut p = json!({
            "comment": self.review.comment(),
            "source": self.review.source(),
            "review": self.review.review_requested(),
            "tags": self.review.extra_tags().iter().map(|(k, v)| (k.clone(), json!(v))).collect::<serde_json::Map<String, Value>>(),
            "keep_open": self.review.keep_open(),
        });
        if let Some(id) = self.review.upload_into {
            p["changeset"] = json!(id);
        }
        if let Some(u) = &self.review.upload_as {
            p["account"] = json!(u);
        }
        match self.editor.plan_upload(&p) {
            Ok(u) => self.queue_job(Job::Upload(u)),
            Err(e) => self.set_status(trf("⚠ Can't upload: {why}", &[("why", &i18n::tr_msg(&e))])),
        }
    }

    fn run(&mut self, mut call: ActionCall) {
        if self.uploading() {
            self.set_status(tr("⚠ Wait for the upload to finish").into());
            return;
        }
        match call.action.as_str() {
            _ if call.params.get("ask_far").is_some() => {
                let meters = call.params.as_object_mut().and_then(|p| p.remove("ask_far")).and_then(|v| v.as_f64()).unwrap_or_default();
                self.far_drag_asking = self.editor.layer().map(|l| (l.uid, call, meters));
                return;
            }
            "tool.merge_into" => {
                match (self.editor.check("tool.merge_into"), self.editor.selection()) {
                    (Ok(()), [from]) => self.props.start_merge_into(*from),
                    (Err(e), _) => self.set_status(format!("⚠ {}", tr_msg(&e))),
                    _ => {}
                }
                return;
            }
            "edit.merge_into" if call.params.get("ask").is_some() => {
                if let Some(p) = call.params.as_object_mut() {
                    p.remove("ask");
                }
                let ends = |e: &Editor| -> Result<(Prim, Prim), String> {
                    let l = e.layer().ok_or("no data open")?;
                    let from = call.params["ids"].get(0).and_then(Value::as_str).map(|s| e.resolve(s)).transpose()?.or(l.selection().first().copied()).ok_or("nothing selected")?;
                    let to = e.resolve(call.params["target"].as_str().unwrap_or_default())?;
                    Ok((from, to))
                };
                match ends(&self.editor).and_then(|(from, to)| self.editor.merge_report(from, to)) {
                    Ok(r) if r.is_empty() => {}
                    Ok(r) => {
                        self.merge_asking = self.editor.layer().map(|l| (l.uid, call, r));
                        return;
                    }
                    Err(e) => {
                        self.set_status(format!("⚠ {}", tr_msg(&e)));
                        return;
                    }
                }
            }
            "session.reset" => {
                let open = !self.editor.layers().is_empty() || !self.editor.references().is_empty() || !self.photos.layers.is_empty() || self.notes.enabled;
                if !call.params["force"].as_bool().unwrap_or(false) && open {
                    self.reset_asking = true;
                    return;
                }
                self.reset_app_session();
                call.params = json!({ "force": true });
            }
            "layer.close" => {
                let force = call.params.as_object_mut().and_then(|p| p.remove("force")).and_then(|v| v.as_bool()).unwrap_or(false);
                let i = call.params.get("index").and_then(Value::as_u64).map(|i| i as usize).or(self.editor.active_index());
                if let Some(i) = i.filter(|&i| !force && self.editor.layers().get(i).is_some_and(|l| l.has_unsaved_edits())) {
                    self.outliner.ask_close(i);
                    return;
                }
            }
            id if mapache_editor::download::DOWNLOADS.contains(&id) => {
                let mut params = call.params.clone();
                let area = matches!(id, "osm.download" | "osm.download_polygon" | "osm.download_along");
                if area && params.get("server").is_none()
                    && let Some(s) = &self.download_from
                {
                    params["server"] = json!(s);
                }
                if id == "osm.download_along" && params.get("width").is_none() {
                    params["width"] = json!(self.along_width);
                }
                self.remember_download(id, &params);
                match self.editor.plan_download(id, &params) {
                    Some(Ok(d)) => self.queue_job(Job::Download(d)),
                    Some(Err(e)) => self.warn(e),
                    None => {}
                }
                return;
            }
            "file.open" | "reference.open" => {
                if let Some(p) = call.params.get("path").and_then(Value::as_str) {
                    let p = PathBuf::from(p);
                    self.queue_job(if call.action == "reference.open" { Job::Reference(p, loader::RefMeta::from_params(&call.params)) } else { Job::Open(p) });
                }
                return;
            }
            "photos.add_folder" => {
                let dir = call.params.get("path").and_then(Value::as_str).map(PathBuf::from).or_else(|| crate::file_dialog::FileDialog::new().set_title(tr("Folder with geotagged photos")).pick_folder());
                if let Some(d) = dir {
                    self.add_photo_folder(&d);
                }
                return;
            }
            "session.save" | "session.open" => {
                match call.params.get("path").and_then(Value::as_str).map(PathBuf::from) {
                    Some(p) if call.action == "session.save" => self.save_session(p),
                    Some(p) => self.open_session(p),
                    None => self.set_status(tr("⚠ Give the session file's \"path\"").into()),
                }
                return;
            }
            "view.fit" => {
                let mut b = mapache_core::BBox::EMPTY;
                for p in call.params["points"].as_array().into_iter().flatten() {
                    if let Some(q) = p[0].as_f64().zip(p[1].as_f64()).and_then(|(lat, lon)| mapache_core::LatLon::checked(lat, lon)) {
                        b.extend(q);
                    }
                }
                if !b.is_empty() {
                    let meters = call.params["meters"].as_f64().unwrap_or(80.0).max(1.0);
                    self.map.zoom_to(b);
                    let side = self.map.rect.width().min(self.map.rect.height()).max(1.0) as f64;
                    self.map.scale = self.map.scale.max(meters / side);
                    self.view_set();
                }
                return;
            }
            "app.run_script" => {
                let named = call.params.get("path").and_then(Value::as_str).map(PathBuf::from);
                let path = named.clone().or_else(|| crate::file_dialog::FileDialog::new().add_filter("JSON", &["json"]).pick_file());
                if let Some(p) = path {
                    let name = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "script".into());
                    match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<Vec<ActionCall>>(&s).map_err(|e| e.to_string())) {
                        Ok(calls) if named.is_some() => {
                            self.run_script(&name, calls);
                        }
                        Ok(calls) => {
                            let mut access: Vec<String> = calls.iter().flat_map(|c| self.editor.access_of(&c.action, &c.params)).collect();
                            access.sort();
                            access.dedup();
                            self.script_run.show(name, calls, access);
                        }
                        Err(e) => self.set_status(trf("⚠ {name} is not a macro ({e})", &[("name", &name), ("e", &e)])),
                    }
                }
                return;
            }
            "data.validate" if call.params.is_null() => {
                self.outliner.tab = outliner::Tab::Issues;
                self.show_left = true;
                return;
            }
            "view.go_to" => {
                if call.params.get("bbox").is_none() && call.params.get("lat").is_none() {
                    self.palette.open_with("");
                } else if let Err(e) = self.go_to(&call.params) {
                    self.warn(e);
                }
                return;
            }
            "app.settings" => {
                match call.params["section"].as_str() {
                    Some(s) => self.settings_win.show_section(s),
                    None => self.settings_win.show(),
                }
                return;
            }
            "tag.wiki_offline" => {
                let remove = call.params["remove"].as_bool().unwrap_or(false);
                tag_hints::offline_action(&self.ctx, remove);
                if !remove {
                    self.settings_win.show_section("tagging");
                }
                return;
            }
            "tag.wiki" => {
                let key = call.params["key"].as_str().unwrap_or_default().to_string();
                let value = call.params["value"].as_str().map(str::to_string);
                let ctx = self.ctx.clone();
                self.wiki.show(&ctx, &key, value.as_deref());
                return;
            }
            id if id.starts_with("app.") || id.starts_with("ui.") || (id.starts_with("view.") && self.editor.action(id).is_none()) => {
                let id = id.to_string();
                self.run_app_command(&id);
                return;
            }
            _ => {}
        }
        let tool = call.action.strip_prefix("tool.").map(str::to_string).filter(|id| self.editor.tool(id).is_some_and(|t| !t.info().params.is_empty()));
        if let Some(id) = &tool
            && call.params.is_null()
            && let Some(p) = self.tool_params.get(id)
        {
            call.params = p.clone();
        }
        let selection_before: Vec<String> = match self.editor.layer() {
            Some(l) if tool.is_some() => l.ds.id_strings(l.selection().iter().copied()),
            _ => Vec::new(),
        };
        let limits = match (&tool, self.editor.layer()) {
            (Some(id), Some(l)) => self.editor.tool(id).map(|t| t.limits(&l.ds, l.selection(), &call.params)).unwrap_or_default(),
            _ => Vec::new(),
        };
        let is_open = call.action == "file.open";
        let is_goto = call.action == "selection.set" && call.params.get("ids").and_then(Value::as_array).is_some_and(|a| a.len() == 1);
        let preset_used = (call.action == "preset.apply").then(|| call.params["preset"].as_str().map(str::to_string)).flatten();
        match self.editor.run(&call) {
            Ok(v) => {
                if call.action == "tool.shape_apply" {
                    self.shapes_reopen = true;
                }
                if call.action == "issue.fix" && v["choose_type"].as_bool() == Some(true) {
                    self.show_right = true;
                    self.props.open_type_search(&self.editor);
                }
                if call.action == "view3d.export" {
                    let file = std::path::Path::new(v["path"].as_str().unwrap_or("")).file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                    self.set_status(i18n::trnf("Exported {n} triangle to {file}", "Exported {n} triangles to {file}", v["triangles"].as_u64().unwrap_or(0) as usize, &[("file", &file)]));
                }
                if is_open {
                    self.zoom_pending = true;
                    self.keep_view = false;
                    let secs = v["millis"].as_f64().unwrap_or(0.0) / 1000.0;
                    self.set_status(trf("Opened in {s} s", &[("s", &format!("{secs:.1}"))]));
                }
                let _ = is_goto;
                if let Some(id) = preset_used {
                    self.props.note_used(&id);
                    self.settings.recent_presets = self.props.recent.clone();
                    self.save_settings();
                }
                if let (Some(id), Some(l), true) = (tool, self.editor.layer(), v["changed"] == json!(true)) {
                    let params = if call.params.is_null() { json!({}) } else { call.params.clone() };
                    let declared: Vec<&str> = self.editor.tool(&id).map(|t| t.info().params.iter().map(|p| p.name).collect()).unwrap_or_default();
                    let remembered: serde_json::Map<String, Value> = params.as_object().into_iter().flatten().filter(|(k, _)| declared.contains(&k.as_str())).map(|(k, v)| (k.clone(), v.clone())).collect();
                    if id == "round_corners" {
                        self.map.round_nodes = mapache_tools::param_count(&Value::Object(remembered.clone()), "nodes");
                    }
                    self.tool_params.insert(id.clone(), Value::Object(remembered));
                    self.last_tool = Some(LastTool { id, params, limits, selection: selection_before, layer: l.uid, step: l.history.len_done(), version: l.selection_version(), at: None, applied: true });
                }
            }
            Err(e) => self.warn(e),
        }
    }

    fn adjusting(&self) -> Option<&str> {
        self.last_tool.as_ref().filter(|last| self.editor.layer().is_some_and(|l| last.current(l))).map(|last| last.id.as_str())
    }

    fn adjust_panel(&mut self, ctx: &egui::Context) {
        let Some(last) = &self.last_tool else { return };
        let current = self.editor.layer().is_some_and(|l| last.current(l));
        let Some(tool) = self.editor.tool(&last.id).filter(|_| current) else {
            self.last_tool = None;
            return;
        };
        let info = tool.info();
        let mut params = last.params.clone();
        let limits = last.limits.clone();
        let mut changed = false;
        let mut close = false;
        if !ctx.egui_wants_keyboard_input() {
            let [vertical, horizontal] = tool.arrow_params();
            for (name, less, more) in [(vertical, Key::ArrowDown, Key::ArrowUp), (horizontal, Key::ArrowLeft, Key::ArrowRight)] {
                let Some(spec) = name.and_then(|n| info.params.iter().find(|p| p.name == n)) else { continue };
                let (down, up) = ctx.input_mut(|i| (i.consume_key(Modifiers::NONE, less), i.consume_key(Modifiers::NONE, more)));
                if down == up {
                    continue;
                }
                let next = match spec.kind {
                    mapache_tools::ParamKind::Number { default, min, max, .. } => {
                        let top = number_top(spec.name, min, max, &limits);
                        let now = params.get(spec.name).and_then(Value::as_f64).unwrap_or(default).min(top);
                        let step = if up { number_step(min, top) } else { -number_step(min, top) };
                        let v = ((now + step).clamp(min, top) * 1e6).round() / 1e6;
                        (v != now).then(|| json!(v))
                    }
                    mapache_tools::ParamKind::Count { .. } => {
                        let now = mapache_tools::param_count(&params, spec.name);
                        let v = mapache_tools::step_count(&spec.kind, now, up);
                        (v != now).then(|| json!(v))
                    }
                    _ => None,
                };
                if let Some(v) = next {
                    params[spec.name] = v;
                    changed = true;
                }
            }
        }
        let top = self.map_top_left();
        let at = self.tool_rects.iter().find(|(id, _)| *id == last.id).map(|(_, r)| r.top());
        let pos = last.at.unwrap_or(match self.tool_bar_rect {
            Some(r) => egui::pos2(r.right() + theme::space::S, at.unwrap_or(top.y).max(top.y)),
            None => top,
        });
        egui::Area::new(egui::Id::unique("adjust_last")).fixed_pos(pos).pivot(egui::Align2::LEFT_TOP).order(egui::Order::Background).show(ctx, |ui| {
            theme::card_frame(ui.style()).show(ui, |ui| {
                ui.set_width(240.0);
                theme::panel_title(ui, tr(info.name), |ui| {
                    if crate::theme::icon_button(ui, "x").on_hover_text(tr("Close")).clicked() {
                        close = true;
                    }
                });
                crate::ui::form_grid(ui, "adjust_params", |ui| {
                    for spec in &info.params {
                        ui.label(tr(spec.label));
                        match spec.kind {
                            mapache_tools::ParamKind::Number { default, min, max, unit } => {
                                let max = number_top(spec.name, min, max, &limits);
                                let mut v = params.get(spec.name).and_then(Value::as_f64).unwrap_or(default).min(max);
                                let speed = ((max - min) / 400.0).max(0.01);
                                if ui.add(crate::theme::Number::new(&mut v).step(number_step(min, max)).range(min..=max).speed(speed).suffix(format!(" {unit}"))).changed() {
                                    params[spec.name] = json!(v);
                                    changed = true;
                                }
                            }
                            mapache_tools::ParamKind::Count { min, max, step } => {
                                let (min, max, step) = (min as f64, max as f64, step as f64);
                                let auto = min - step;
                                let mut v = params.get(spec.name).and_then(Value::as_f64).unwrap_or(auto);
                                let word = tr("Auto");
                                let number = crate::theme::Number::new(&mut v)
                                    .step(step)
                                    .range(auto..=max)
                                    .speed(0.05)
                                    .formatter(move |x, _| if x < min { word.to_string() } else { format!("{x:.0}") })
                                    .parser(move |t| if t.trim().eq_ignore_ascii_case(word) || t.trim().eq_ignore_ascii_case("auto") { Some(auto) } else { t.trim().parse().ok() });
                                if ui.add(number).changed() {
                                    let n = (min + ((v - min) / step).round() * step).min(max);
                                    params[spec.name] = if v < min { Value::Null } else { json!(n as u64) };
                                    changed = true;
                                }
                            }
                            mapache_tools::ParamKind::Bool { default } => {
                                let mut v = params.get(spec.name).and_then(Value::as_bool).unwrap_or(default);
                                if ui.checkbox(&mut v, "").changed() {
                                    params[spec.name] = json!(v);
                                    changed = true;
                                }
                            }
                            mapache_tools::ParamKind::Text { default } => {
                                let id = egui::Id::unique(("adjust_text", spec.name));
                                let shown = params.get(spec.name).and_then(Value::as_str).unwrap_or(default).to_string();
                                let width = crate::theme::ROW * 6.0;
                                if let Some(v) = crate::theme::commit_field(ui, id, &shown, |ui, buf| ui.add(crate::ui::TextEdit::singleline(buf).desired_width(width))) {
                                    params[spec.name] = json!(v);
                                    changed = true;
                                }
                            }
                            mapache_tools::ParamKind::Choice { default, options } => {
                                let v = params.get(spec.name).and_then(Value::as_str).unwrap_or(default).to_string();
                                let named: Vec<(&str, &str)> = options.iter().map(|(value, name)| (*value, tr(name))).collect();
                                if let Some(value) = crate::ui::segmented_pick(ui, v.as_str(), &named) {
                                    params[spec.name] = json!(value);
                                    changed = true;
                                }
                            }
                        }
                        ui.end_row();
                    }
                });
            });
        });
        if close {
            self.last_tool = None;
        } else if changed {
            let last = self.last_tool.take().unwrap();
            if last.applied {
                self.run(ActionCall::new("edit.undo", Value::Null));
            }
            self.run(ActionCall::new("selection.set", json!({ "ids": last.selection })));
            self.run(ActionCall::new(format!("tool.{}", last.id), params.clone()));
            if let Some(again) = &mut self.last_tool {
                again.at = Some(pos);
            } else if let Some(l) = self.editor.layer() {
                self.last_tool = Some(LastTool { params, step: l.history.len_done(), version: l.selection_version(), at: Some(pos), applied: false, ..last });
            }
        } else if let Some(last) = &mut self.last_tool {
            last.at = Some(pos);
        }
    }

    fn open_file(&mut self, path: PathBuf) {
        self.remember_file(&path);
        self.start.open = false;
        if is_session(&path) {
            return self.open_session(path);
        }
        self.queue_job(Job::for_path(path));
    }

    fn queue_job(&mut self, job: Job) {
        self.queue_job_for(job, self.editor.layer().map(|l| l.uid));
    }

    fn queue_job_for(&mut self, job: Job, target: Option<u64>) {
        self.open_queue.push((job, target));
        self.start_next_load();
    }

    fn start_next_load(&mut self) {
        if self.loading.is_some() || self.open_queue.is_empty() {
            return;
        }
        let ctx = self.ctx.clone();
        let (job, target) = self.open_queue.remove(0);
        self.loading_for = target;
        self.loading = Some(match job {
            Job::Open(p) => loader::Loading::open(p, self.map.look.clone(), ctx),
            Job::Reference(p, meta) => loader::Loading::reference(p, meta, ctx),
            Job::ImportReference(url, meta) => loader::Loading::import_reference(url, meta, ctx),
            Job::Download(d) => {
                log::write(&download_line(&d));
                loader::Loading::download(d, ctx)
            }
            Job::SignIn(server, client_id, scopes, want) => loader::Loading::sign_in(server, client_id, scopes, want, ctx),
            Job::Upload(u) => loader::Loading::upload(u, ctx),
            Job::Conflicts(api, objs) => loader::Loading::conflicts(api, objs, ctx),
            Job::History(id, server) => {
                let mut params = json!({ "id": id.to_string() });
                if let Some(s) = server {
                    params["server"] = json!(s);
                }
                loader::Loading::history(self.editor.detached("osm.history", &params), id, ctx)
            }
            Job::Import(url) => loader::Loading::import(url, ctx),
            Job::JosmRules => loader::Loading::josm_rules(ctx),
            Job::InstallStyle(url, id, title) => loader::Loading::install_style(url, id, title, ctx),
            Job::Recover(found) => {
                let path = found.osm.clone();
                self.recovering.push(found);
                loader::Loading::open(path, self.map.look.clone(), ctx)
            }
        });
    }

    fn cancel_loading(&mut self) {
        let Some(l) = self.loading.take() else { return };
        l.progress.cancel();
        if l.objects.is_some() && l.objects.as_ref() == self.object_win.waiting() {
            self.object_win.failed("cancelled");
        }
        self.remote_after = None;
        self.set_status(trf("Cancelled: {what}", &[("what", &l.name)]));
        self.start_next_load();
    }

    fn poll_loading(&mut self) {
        let Some(l) = &self.loading else { return };
        let Some(result) = l.poll() else { return };
        if let (Some(q), Err(e)) = (&l.query, &result)
            && e != "cancelled"
        {
            self.query_win.show_failed(q, e);
        }
        let for_window = l.objects.is_some() && l.objects.as_ref() == self.object_win.waiting();
        if let (true, Err(e)) = (for_window, &result) {
            self.object_win.failed(&i18n::tr_msg(e));
        }
        self.loading = None;
        let target = self.loading_for.take();
        match result {
            Ok(loader::Done::Opened(done)) => {
                let recovered = self.recovering.iter().position(|f| f.osm == done.path).map(|i| self.recovering.remove(i));
                if let Err(e) = self.editor.open_loaded(done.path, done.ds, done.stats, done.millis) {
                    self.warn(i18n::tr_msg(&e));
                    self.start_next_load();
                    return;
                }
                if let Some(uid) = self.editor.layer().map(|l| l.uid) {
                    self.map.adopt_scene(uid, done.scene, done.updates);
                }
                if let Some(f) = recovered {
                    if let Some(l) = self.editor.layer_mut() {
                        l.name = f.meta.name.clone();
                        l.path = f.meta.source.clone().filter(|p| p.is_file());
                        l.mark_unsaved();
                        autosave::restore_before(l, &f.meta.before);
                    }
                    autosave::discard(&f);
                    self.zoom_pending = true;
                    self.set_status(i18n::trnf("Recovered {name} with {n} unsaved change", "Recovered {name} with {n} unsaved changes", f.meta.changes, &[("name", &f.meta.name)]));
                    self.handle_events();
                    self.start_next_load();
                    return;
                }
                self.zoom_pending = true;
                self.set_status(trf("Opened in {s} s", &[("s", &format!("{:.1}", done.millis as f64 / 1000.0))]));
            }
            Ok(loader::Done::Fetched { call, journal, fetched }) => {
                use mapache_editor::download::Fetched;
                let had_layer = self.editor.layer().is_some();
                let (came, open) = (fetched.data(), self.editor.layers().iter().map(|l| l.ds.node_count()).sum::<usize>());
                log::write(&format!("{}: {} nodes, {} ways, {} relations came; {open} nodes open", call.action, came.node_count(), came.way_count(), came.relation_count()));
                let (data, bounds, source) = match &fetched {
                    Fetched::Data { ds, source, millis, .. } => (true, ds.bounds.first().copied(), Some((source.clone(), *millis))),
                    _ => (false, None, None),
                };
                let applied = if data { Some(self.editor.apply_download(fetched)) } else { self.on_target(target, |ed| ed.apply_download(fetched)) };
                self.handle_events();
                let mut value = serde_json::Value::Null;
                if let Some(a) = applied {
                    if journal {
                        self.editor.record(call.clone());
                    }
                    if let Some(then) = a.then {
                        self.queue_job_for(Job::Download(then), target);
                    }
                    value = a.value;
                }
                log::write(&format!("{}: added", call.action));
                if for_window {
                    self.object_win.finished(&value);
                }
                if !had_layer && bounds.is_some() {
                    self.zoom_target = bounds;
                }
                if let Some((source, millis)) = source {
                    let msg = std::mem::take(&mut self.status.0);
                    self.set_status(trf("{msg} · from {source} in {secs} s", &[("msg", &msg), ("source", &tr(&source)), ("secs", &format!("{:.1}", millis as f64 / 1000.0))]));
                }
                if let Some((ids, tags, frame)) = self.remote_after.take() {
                    self.remote_select(ids, tags, frame);
                } else if call.action == "osm.download_object" && value["downloaded"].as_array().is_none_or(|d| !d.is_empty()) {
                    self.zoom_to_selection();
                }
            }
            Ok(loader::Done::Reference { path, data, meta }) => {
                let bbox = data.bbox();
                let n = data.features.len();
                let name = meta.name.clone().unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
                self.editor.record(ActionCall::new("reference.open", meta.params(&path)));
                let task = meta.task_url.as_deref().and_then(|u| mapache_editor::tasking::TaskArea::from_url(u, meta.site.as_deref()));
                let task_msg = task.as_ref().map(|t| trf("Task {tasks} of Tasking Manager project #{project}. The review points out changes outside it", &[("tasks", &t.task_list()), ("project", &t.project)]));
                self.editor.add_reference_as(path, data, meta.name, task);
                if !self.keep_view {
                    self.outliner.tab = outliner::Tab::Layers;
                }
                if self.editor.layer().is_none() && !self.keep_view {
                    self.zoom_target = Some(bbox);
                }
                match task_msg {
                    Some(m) => self.set_status(m),
                    None => self.set_status(i18n::trnf("{name}: {n} feature · click a line or polygon to download the OSM data along or inside it", "{name}: {n} features · click a line or polygon to download the OSM data along or inside it", n, &[("name", &name)])),
                }
            }
            Ok(loader::Done::SignedIn(account, wanted)) => {
                'signed: {
                    if let Some(want) = wanted.clone().filter(|w| !w.same_as(&account)) {
                        let key = mapache_io::osm_auth::Server::known().into_iter().find(|s| s.web == want.server).map(|s| s.key()).unwrap_or_default();
                        self.set_status(trf("⚠ The browser signed in as {got}, not {user}. Sign out of the site, then sign in again", &[("got", &account.user), ("user", &want.user)]));
                        self.settings_win.sign_in_mismatch = Some((key, want.user, account.user));
                        break 'signed;
                    }
                    let waiting = wanted.is_none() && mapache_editor::default_account(&self.accounts, &account.server).is_some_and(|d| !d.signed_in() && !d.same_as(&account));
                    let msg = if account.can("allow_write_notes") {
                        trf("Signed in as {user} (map and notes)", &[("user", &account.user)])
                    } else {
                        trf("Signed in as {user}", &[("user", &account.user)])
                    };
                    self.notes.error = None;
                    match mapache_editor::config::save_account(&account) {
                        Err(e) => {
                            self.set_status(trf("⚠ signed in, but the account could not be saved: {e}", &[("e", &e)]));
                            self.accounts.retain(|a| !a.same_as(&account));
                            self.accounts.push(account);
                        }
                        Ok(new) => {
                            if waiting && let Err(e) = mapache_editor::config::make_default_account(&account) {
                                self.warn(e);
                            }
                            self.accounts = mapache_editor::config::load_accounts();
                            let default = mapache_editor::default_account(&self.accounts, &account.server).map(|a| a.user.clone()).unwrap_or_default();
                            self.set_status(if !new && wanted.is_none() {
                                trf("Signed in again as {user} (to add another account, sign out of the site in the browser first)", &[("user", &account.user)])
                            } else if default != account.user {
                                trf("Signed in as {user}. Uploads still go as {default} unless you pick {user} in Review & Upload", &[("user", &account.user), ("default", &default)])
                            } else {
                                msg
                            });
                        }
                    }
                    self.sync_account();
                }
            }
            Ok(loader::Done::Uploaded { total, sent, server, user }) => {
                let unsure = sent.unsure.clone();
                let history = self.history_win.shown.as_ref().map(|(id, _)| *id).filter(|id| sent.results.iter().any(|r| r.kind == id.kind && r.old_id == id.id && r.new_id.is_some()));
                let done = self.on_target(target, |ed| {
                    let o = ed.upload_done(total, sent, &server, &user);
                    (o, ed.layer().is_some_and(|l| !l.ds.has_changes_to_upload()))
                });
                if let Some((outcome, clean)) = done {
                    if let (true, Some(uid)) = (clean, target) {
                        self.autosave.forget(uid);
                        self.imagery_used.remove(&uid);
                    }
                    self.review.last_changesets = outcome.changesets.iter().map(|id| (*id, mapache_io::url::changeset_page(&server, id))).collect();
                    if let Some(id) = history {
                        self.queue_job(Job::History(id, None));
                    }
                    if let Some(a) = self.upload_account() {
                        self.changesets.refresh(&self.editor, &self.ctx, &a.server(), &a.user);
                    }
                    let key = self.settings.server().key();
                    if self.review.comment_written() {
                        mapache_editor::config::remember_text(&mut self.settings.recent_comments, self.review.comment(), &key);
                    }
                    mapache_editor::config::remember_text(&mut self.settings.recent_sources, self.review.source(), &key);
                    for (k, v) in self.review.extra_tags().iter().filter(|(k, v)| !k.trim().is_empty() && !v.trim().is_empty()).rev() {
                        mapache_editor::config::remember_text(&mut self.settings.recent_changeset_tags, &format!("{}={}", k.trim(), v.trim()), &key);
                    }
                    self.save_settings();
                    match outcome.error {
                        None => self.review.uploaded(),
                        Some(e) => {
                            self.handle_events();
                            let msg = i18n::trnf("⚠ Uploaded {n} change, then the upload stopped ({e}). The rest is still to upload.", "⚠ Uploaded {n} changes, then the upload stopped ({e}). The rest is still to upload.", outcome.uploaded, &[("e", &i18n::tr_msg(&e))]);
                            if e.starts_with("conflict") {
                                self.check_conflicts_of(target);
                            }
                            self.set_status(msg);
                        }
                    }
                } else if let Some(u) = unsure
                    && let Err(e) = mapache_editor::config::keep_unsure(u)
                {
                    self.set_status(trf("⚠ settings not saved ({e})", &[("e", &e)]));
                }
            }
            Ok(loader::Done::Imported(path)) => self.open_file(path),
            Ok(loader::Done::StyleInstalled { id, title, url }) => {
                self.settings.style_layers.retain(|l| l.id != id);
                self.settings.style_layers.push(mapache_editor::config::StyleLayer { id: id.clone(), title: title.clone(), url, enabled: true, options: Default::default() });
                self.styles.remove(&format!("layer:{id}"));
                self.restyle();
                let (rules, skipped) = self.style_stats.get(&id).copied().unwrap_or_default();
                self.set_status(i18n::trnf("Style {title} draws {n} rule ({skipped} not supported)", "Style {title} draws {n} rules ({skipped} not supported)", rules, &[("title", &title), ("skipped", &skipped)]));
                self.save_settings();
            }
            Ok(loader::Done::JosmRules(rules, mapcss)) => {
                self.set_status(i18n::trnf("JOSM's rules are now a pack of {n} rule, and {mapcss} more run as MapCSS (Settings → Packs)", "JOSM's rules are now a pack of {n} rules, and {mapcss} more run as MapCSS (Settings → Packs)", rules, &[("mapcss", &mapcss)]));
                self.after_rules_change();
                self.editor.validate(mapache_validator::Scope::Changes);
            }
            Ok(loader::Done::History(id, versions)) => {
                self.history_win.shown = Some((id, versions));
            }
            Ok(loader::Done::Conflicts(fetched)) => {
                if let Some((merged, open)) = self.on_target(target, |ed| ed.load_conflicts(*fetched)) {
                    self.set_status(match (merged, open) {
                        (0, 0) => tr("No conflicts, the server has nothing newer than your edits").into(),
                        (m, 0) => i18n::trn("Merged {n} object changed on the server; upload again", "Merged {n} objects changed on the server; upload again", m),
                        (m, o) => format!("{}; {}", i18n::trn("Merged {n} automatically", "Merged {n} automatically", m), i18n::trn("{n} needs your choice (Review panel)", "{n} need your choice (Review panel)", o)),
                    });
                    self.review.open();
                    self.show_right = true;
                }
            }
            Err(e) if e.starts_with("conflict") => {
                self.warn(e);
                self.check_conflicts_of(target);
            }
            Err(e) if e == "cancelled" => self.set_status(tr("Cancelled").into()),
            Err(e) => self.warn(e),
        }
        self.handle_events();
        self.start_next_load();
    }

    fn filter_parts(&self) -> Vec<String> {
        let f = &self.editor.view.filters;
        let mut parts: Vec<String> = f.filters.iter().filter(|x| x.enabled).map(|x| if x.invert { trf("not {query}", &[("query", &x.text)]) } else { x.text.clone() }).collect();
        if !f.hidden_levels.is_empty() {
            let mut levels = f.hidden_levels.clone();
            levels.sort_unstable();
            let names: Vec<String> = levels.into_iter().map(outliner::level_name).collect();
            parts.push(trf("Levels hidden: {levels}", &[("levels", &names.join(", "))]));
        }
        parts
    }

    fn filtered_counts(&mut self) -> (usize, usize) {
        use mapache_core::filter::Visibility;
        let Some(l) = self.editor.layer() else { return (0, 0) };
        let key = (l.uid, l.ds.generation(), self.editor.view.version);
        let held = self.ctx.input(|i| i.pointer.any_down());
        if let Some((k, counts)) = self.filtered
            && (k == key || held && (k.0, k.2) == (key.0, key.2))
        {
            return counts;
        }
        let f = &self.editor.view.filters;
        let ds = &l.ds;
        let (mut hidden, mut dimmed) = (0, 0);
        let nodes = ds.node_indices().filter(|&n| !ds.tags(Prim::Node(n)).is_empty() || ds.is_standalone(n)).map(Prim::Node);
        let prims = nodes.chain(ds.way_indices().map(Prim::Way)).chain(ds.relation_indices().map(Prim::Relation));
        for p in prims.filter(|&p| ds.is_live(p)) {
            match f.visibility_apart_from_focus(ds, p) {
                Visibility::Hidden => hidden += 1,
                Visibility::Dimmed => dimmed += 1,
                Visibility::Normal => {}
            }
        }
        self.filtered = Some((key, (hidden, dimmed)));
        (hidden, dimmed)
    }

    fn download_pending_area(&mut self) {
        if let Some(b) = self.map.pending_bbox() {
            self.map.pending_area = None;
            let server = self.download_server(&Value::Null).key();
            let whole = self.settings.download_whole_relations;
            let via = "api";
            self.run(ActionCall::new("osm.download", json!({ "bbox": b.swne(), "server": server, "whole_relations": whole, "relations_via": via })));
        }
    }

    fn map_top_left(&self) -> egui::Pos2 {
        self.map.rect.left_top() + egui::vec2(theme::MARGIN, theme::MARGIN)
    }

    fn download_server(&self, params: &Value) -> mapache_io::osm_auth::Server {
        params.get("server").and_then(Value::as_str).or(self.download_from.as_deref()).and_then(mapache_io::osm_auth::Server::from_key).unwrap_or_else(|| self.settings.download_server())
    }

    fn remote_command(&mut self, c: remote::Command, ctx: &egui::Context) {
        use remote::Command as C;
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        let tags_json = |tags: &[(String, String)]| Value::Object(tags.iter().map(|(k, v)| (k.clone(), json!(v))).collect());
        if let C::LoadAndZoom { server, .. } | C::LoadObject { server, .. } = &c
            && server.is_empty()
        {
            let here = self.editor.server.clone();
            let others = mapache_io::osm_auth::Server::known().into_iter().any(|s| s.world() != mapache_io::osm_auth::OSM_WORLD);
            if here.world() != mapache_io::osm_auth::OSM_WORLD {
                return self.remote_command(c.with_server(&here.key()), ctx);
            }
            if others {
                self.link_choice = Some(c);
                return;
            }
            return self.remote_command(c.with_server("live"), ctx);
        }
        if let C::LoadAndZoom { server, .. } | C::LoadObject { server, .. } = &c {
            if let Some(module) = server.strip_prefix(remote::MODULE_OFF) {
                let name = self.editor.modules().find(|(m, _)| m.id == module).map(|(m, _)| tr(m.name).to_string()).unwrap_or_default();
                self.warn(trf("This link is from {map}. Turn on its module in Settings → Modules to edit there", &[("map", &name)]));
                return;
            }
            if self.changes_mode(server) {
                let osm = mapache_io::osm_auth::Server::from_key(server).is_some_and(|s| s.world() == mapache_io::osm_auth::OSM_WORLD);
                let to = if osm { "dev".to_string() } else { server.clone() };
                self.mode_change = Some(ModeChange { to, confirmed: false, then_off: None, then_link: Some(c) });
                return;
            }
        }
        match c {
            C::LoadAndZoom { bbox, select, zoom_only, new_layer, add_tags, changeset, server } => {
                self.review.set_hints(changeset.comment);
                self.zoom_target = Some(bbox);
                if zoom_only {
                    self.remote_select(select, add_tags, false);
                } else {
                    self.remote_after = Some((select, add_tags, false));
                    self.run(ActionCall::new("osm.download", json!({ "bbox": bbox.swne(), "new_layer": new_layer, "server": server })));
                }
            }
            C::LoadObject { ids, new_layer, members, referrers, add_tags, changeset, server } => {
                self.review.set_hints(changeset.comment);
                let list: Vec<String> = ids.iter().map(ToString::to_string).collect();
                self.remote_after = Some((ids, add_tags, true));
                self.run(ActionCall::new("osm.download_object", json!({ "ids": list, "new_layer": new_layer, "members": members, "referrers": referrers, "server": server })));
            }
            C::Import { url, read_only: true, name, origin, .. } => {
                let task_url = mapache_editor::tasking::TaskArea::from_url(&url, None).map(|_| url.clone());
                self.queue_job(Job::ImportReference(url, loader::RefMeta { name, task_url, site: origin }));
            }
            C::Import { url, .. } => self.queue_job(Job::Import(url)),
            C::AddNode { at, tags } => {
                self.ensure_layer();
                self.run(ActionCall::new("draw.node", json!({ "lat": at.lat(), "lon": at.lon(), "tags": tags_json(&tags) })));
                self.zoom_target = Some(BBox::point(at));
            }
            C::AddWay { points, tags } => {
                self.ensure_layer();
                let nodes: Vec<Value> = points.iter().map(|p| json!([p.lat(), p.lon()])).collect();
                self.run(ActionCall::new("draw.way", json!({ "nodes": nodes })));
                if !tags.is_empty() {
                    self.run(ActionCall::new("edit.set_tags", json!({ "tags": tags_json(&tags) })));
                }
                self.zoom_to_selection();
            }
            C::Imagery { title, url, kind } => {
                self.imagery.add(std::sync::Arc::new(imagery::Source::remote(&title, &url, kind == "wms")));
                self.set_status(trf("Imagery added: {name}", &[("name", &title)]));
            }
            C::ImageryId { id } => {
                self.remote_imagery.push(id);
                self.poll_remote_imagery(ctx);
            }
            C::OpenFile { path } => self.open_file(PathBuf::from(path)),
        }
    }

    fn install_pack(&mut self, params: Value) {
        self.pack_install_url = params["url"].as_str().map(str::to_string);
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = self.ctx.clone();
        match mapache_packs::manage::install_in_background(params, move |r| {
            let _ = tx.send(r.map(|d| d.value));
            ctx.request_repaint();
        }) {
            Ok(()) => self.pack_install = Some(rx.into()),
            Err(e) => self.warn(e),
        }
    }

    fn follow_pack_files(&mut self, ctx: &egui::Context) {
        if self.pack_install.is_some() || mapache_packs::manage::installing().is_some() {
            return;
        }
        let s = mapache_packs::manage::changed_sources();
        if s.watching {
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }
        if let Some(params) = s.changed.into_iter().next() {
            self.install_pack(params);
        }
    }

    fn keep_default_packs(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.pack_defaults {
            let Some(r) = rx.take() else { return };
            self.pack_defaults = None;
            if r.is_ok_and(|ids| !ids.is_empty()) {
                self.editor.packs_changed();
                self.editor.invalidate_issues();
                self.props.refresh_inspectors();
            }
        }
        if !mapache_packs::manage::defaults_due() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let c = ctx.clone();
        mapache_packs::manage::keep_defaults_in_background(move |r| {
            let _ = tx.send(r);
            c.request_repaint();
        });
        self.pack_defaults = Some(rx.into());
        ctx.request_repaint_after(std::time::Duration::from_secs(601));
    }

    fn poll_pack_install(&mut self) {
        let Some(rx) = &self.pack_install else { return };
        let Some(r) = rx.take() else { return };
        self.pack_install = None;
        match r {
            Ok(v) => {
                let id = v["id"].as_str().unwrap_or_default().to_string();
                let classes = v["classes"].as_u64().unwrap_or(0) as usize;
                let rules = v["rules"].as_u64().unwrap_or(0) as usize;
                let skipped = v["report"].as_array().map_or(0, Vec::len);
                let reloaded = v["reloaded"] == true;
                let mut msg = match (classes, reloaded) {
                    _ if v["restored"] == true => i18n::trf("{id} restored", &[("id", &id)]),
                    (0, true) => i18n::trnf("{id} reloaded, with {n} rule", "{id} reloaded, with {n} rules", rules, &[("id", &id)]),
                    (0, false) => i18n::trnf("{id} installed, with {n} rule", "{id} installed, with {n} rules", rules, &[("id", &id)]),
                    (n, true) => i18n::trnf("{id} reloaded, with {n} class", "{id} reloaded, with {n} classes", n, &[("id", &id)]),
                    (n, false) => i18n::trnf("{id} installed, with {n} class", "{id} installed, with {n} classes", n, &[("id", &id)]),
                };
                if skipped > 0 {
                    msg = format!("{msg} · {}", i18n::trn("{n} note on its conversion", "{n} notes on its conversion", skipped));
                }
                self.set_status(msg);
                self.editor.packs_changed();
                self.editor.invalidate_issues();
                self.props.refresh_inspectors();
            }
            Err(e) => match (self.pack_install_url.take(), mapache_packs::manage::needs_acceptance_of(&e)) {
                (Some(url), Some((id, licence))) => self.settings_win.ask_licence(url, id, licence),
                _ => self.warn(e),
            },
        }
    }

    fn poll_brands(&mut self, ctx: &egui::Context) {
        if !self.brands_started && self.editor.modules().any(|(m, on)| m.id == "brands" && on) {
            self.brands_started = true;
            let Some(dir) = mapache_editor::config::cache_dir() else { return };
            mapache_mod_brands::set_status(tr("Loading the brand index…"));
            self.brands = Some(loader::Pending::spawn(ctx, move || {
                let updated = mapache_mod_brands::data::update(&dir, mapache_mod_brands::data::MAX_AGE);
                match (updated, mapache_mod_brands::data::load(&dir)) {
                    (_, Ok(idx)) => {
                        let v = idx.version.clone();
                        mapache_mod_brands::set_index(std::sync::Arc::new(idx));
                        Ok(v)
                    }
                    (Err(e), Err(_)) | (Ok(()), Err(e)) => Err(e),
                }
            }));
        }
        let Some(rx) = &self.brands else { return };
        let Some(r) = rx.take() else { return };
        self.brands = None;
        match r {
            Ok(v) => {
                self.set_status(trf("Brand index {version} ready", &[("version", &v)]));
                self.editor.invalidate_issues();
                self.props.refresh_inspectors();
            }
            Err(e) => {
                mapache_mod_brands::set_status(trf("The brand index couldn't load: {e}", &[("e", &e)]));
                self.set_status(trf("⚠ The brand index couldn't load: {e}", &[("e", &e)]));
                self.props.refresh_inspectors();
            }
        }
    }

    fn poll_remote_imagery(&mut self, ctx: &egui::Context) {
        for id in std::mem::take(&mut self.remote_imagery) {
            if let Some(l) = self.imagery.layers.iter().find(|l| l.source.id == id) {
                self.set_status(trf("{name} is already shown", &[("name", &l.name)]));
                continue;
            }
            if let Some(s) = self.imagery.offered().into_iter().find(|s| s.id == id) {
                self.set_status(trf("Imagery added: {name}", &[("name", &s.name)]));
                self.imagery.add(s);
                continue;
            }
            let found = match self.imagery.catalog(ctx) {
                None => {
                    self.remote_imagery.push(id);
                    continue;
                }
                Some(Err(e)) => Err(e.clone()),
                Some(Ok(list)) => list.iter().find(|s| s.id == id).cloned().ok_or_else(|| trf("Unknown imagery: {id}", &[("id", &id)])),
            };
            match found.and_then(|s| self.imagery.add_catalog(&s, ctx).map(|_| s)) {
                Ok(s) => self.set_status(trf("Imagery added: {name}", &[("name", &s.name)])),
                Err(e) => self.warn(e),
            }
        }
    }

    fn remote_consent(&mut self, ctx: &egui::Context) {
        let Some(what) = self.remote_pending.first().and_then(remote::Command::needs_consent) else { return };
        let mut choice = None;
        let modal = theme::modal(ctx, "remote-consent", |ui| {
            ui.set_width(460.0);
            theme::dialog_title(ui, "shield-alert", tr("Allow this remote control request?"));
            ui.label(RichText::new(tr("A web page or another program on this computer asks Mapache to:")).weak());
            ui.add_space(theme::space::S);
            ui.label(RichText::new(&what).strong());
            if theme::dialog_buttons(
                ui,
                |ui| ui.button(tr("Refuse")).clicked(),
                |ui| {
                    if ui.button(tr("Allow")).clicked() {
                        choice = Some(true);
                    }
                },
            ) {
                choice = Some(false);
            }
        });
        let choice = choice.or_else(|| modal.should_close().then_some(false));
        if let Some(allow) = choice {
            let c = self.remote_pending.remove(0);
            if allow {
                self.remote_command(c, ctx);
            }
        }
    }

    fn busy(&self) -> bool {
        self.fetching_any() || self.map.preparing > 0 || self.editor.issues_stale() || self.wikidata_facts.is_some() || self.notes.pending() || self.view3d.busy() || self.agent_wait()
    }

    fn fetching_any(&self) -> bool {
        self.loading.is_some() || !self.open_queue.is_empty() || !self.fetching.is_empty() || self.pack_install.is_some() || self.query_win.counting() || self.palette.searching()
    }

    fn agent_wait(&self) -> bool {
        std::env::var("MAPACHE_AGENT_CALLS").ok().and_then(|v| v.parse::<usize>().ok()).is_some_and(|n| self.agents.as_ref().is_none_or(|a| a.ran < n))
    }

    fn run_fetched(&mut self, call: ActionCall) {
        match self.editor.prefetch(&call.action, &call.params) {
            Some(work) => {
                self.set_status(tr("Downloading GPS traces…").into());
                self.fetching.push((call.action, loader::Pending::spawn(&self.ctx, work)));
            }
            None => self.run(call),
        }
    }

    fn fetched(&mut self) {
        let mut done = Vec::new();
        self.fetching.retain(|(action, p)| match p.take() {
            Some(r) => {
                done.push((action.clone(), r));
                false
            }
            None => true,
        });
        for (action, r) in done {
            match r {
                Ok(params) => self.run(ActionCall::new(action, params)),
                Err(e) => self.warn(e),
            }
        }
    }

    fn action_label(&self, id: &str) -> String {
        self.editor.action(id).map(|s| tr(&s.name).to_string()).unwrap_or_else(|| id.to_string())
    }

    fn agent_grants(&self) -> Grants {
        Grants { files: self.settings.agents_files, network: self.settings.agents_network }
    }

    fn set_agents(&mut self, ctx: &egui::Context, on: bool) {
        self.settings.agents_off = !on;
        match self.agents.as_mut() {
            Some(a) => a.set_off(!on),
            None => self.start_agents(ctx),
        }
        self.save_settings();
    }

    fn start_agents(&mut self, ctx: &egui::Context) {
        let Some(dir) = mapache_editor::config::dir() else { return };
        if agent::other_window(&dir) {
            if self.agents_elsewhere.is_none() {
                self.set_status(tr("AI agents connect to the other Mapache window; this one takes over when it closes").into());
            }
            self.agents_elsewhere = Some(Instant::now());
            return;
        }
        self.agents_elsewhere = None;
        match agent::Agents::start(ctx.clone(), &dir) {
            Ok(mut a) => {
                a.preset = self.agent_grants();
                a.choice = a.preset;
                a.off = self.settings.agents_off;
                self.agents = Some(a);
            }
            Err(e) => self.set_status(trf("⚠ AI agents can't connect: {e}", &[("e", &e)])),
        }
    }

    fn agents_frame(&mut self, ctx: &egui::Context) {
        if self.agents.is_none()
            && let Some(at) = self.agents_elsewhere
        {
            if at.elapsed() >= Duration::from_secs(5) {
                self.start_agents(ctx);
            } else {
                ctx.request_repaint_after(Duration::from_secs(5) - at.elapsed());
            }
        }
        let Some(a) = self.agents.as_mut() else { return };
        a.poll();
        if let Some(s) = a.asking() {
            let (conn, client) = (s.conn, s.client.clone());
            let auto = std::env::var("MAPACHE_AGENT_CONSENT").ok().map(|v| match v.split_once(':') {
                _ if v == "refuse" => agent::Consent::Refused,
                Some((_, list)) => agent::Consent::Allowed(Grants::parse(list).unwrap_or_default()),
                None => agent::Consent::Allowed(Grants::NONE),
            });
            let trusted = self.settings.agents_no_ask || self.settings.agents_trusted.contains(&client);
            let auto = auto.or_else(|| trusted.then_some(agent::Consent::Allowed(Grants { files: self.settings.agents_files, network: self.settings.agents_network })));
            let mut decided = auto;
            if decided.is_none() {
                let (choice, remember) = (&mut a.choice, &mut a.remember);
                let modal = theme::modal(ctx, "agent-consent", |ui| {
                    ui.set_width(crate::ui::width::MODAL_MD);
                    theme::dialog_title(ui, "bot", &trf("Let {client} work on your currently open data?", &[("client", &client)]));
                    ui.label(RichText::new(tr("An AI agent asks to read the data you have open and edit it. Each edit shows on the map, is marked as the agent's in the history and the changes, and can be undone. It can never upload. You review and upload.")).weak());
                    ui.add_space(theme::space::M);
                    ui.checkbox(&mut choice.files, tr("Also open and save files"));
                    ui.checkbox(&mut choice.network, tr("Also use the network (download data, look things up)"));
                    ui.add_space(theme::space::S);
                    ui.checkbox(remember, trf("Don't ask again for {client} (with this access)", &[("client", &client)]));
                    if theme::dialog_buttons(
                        ui,
                        |ui| ui.button(tr("Refuse")).clicked(),
                        |ui| {
                            if ui.button(tr("Allow")).clicked() {
                                decided = Some(agent::Consent::Allowed(*choice));
                            }
                        },
                    ) {
                        decided = Some(agent::Consent::Refused);
                    }
                });
                if decided.is_none() && modal.should_close() {
                    decided = Some(agent::Consent::Refused);
                }
            }
            let mut save = false;
            if let (Some(agent::Consent::Allowed(g)), true) = (decided, a.remember) {
                if !self.settings.agents_trusted.contains(&client) {
                    self.settings.agents_trusted.push(client.clone());
                }
                (self.settings.agents_files, self.settings.agents_network) = (g.files, g.network);
                a.preset = g;
                save = true;
            }
            if let Some(d) = decided {
                a.decide(conn, d);
                if let agent::Consent::Allowed(_) = d {
                    self.set_status(trf("{client} is connected, and its edits are marked as its own", &[("client", &client)]));
                }
            }
            if save {
                self.save_settings();
            }
        }
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = rustc_hash::FxHasher::default();
            let b = self.map.view_bbox();
            (b.min.lat, b.min.lon, b.max.lat, b.max.lon).hash(&mut h);
            if let Some(l) = self.editor.layer() {
                l.selection_version().hash(&mut h);
            }
            h.finish()
        };
        if let Some(a) = self.agents.as_mut() {
            a.view_is(key, ctx);
        }
        if let Some((client, grants, action, params)) = self.agents.as_ref().and_then(|a| a.wants.as_ref()).map(|(c, g, call)| (c.clone(), *g, call.action.clone(), call.params.clone())) {
            let missing = self.editor.missing_access(&ActionCall::new(action.clone(), params), &grants);
            let label = self.action_label(&action);
            let what: Vec<&str> = missing.iter().map(|m| if m == "network" { tr("use the network") } else { tr("open and save files") }).collect();
            let mut decided = None;
            let mut always = self.agents.as_ref().is_some_and(|a| a.remember);
            let modal = theme::modal(ctx, "agent-wants", |ui| {
                ui.set_width(crate::ui::width::MODAL_MD);
                theme::dialog_title(ui, "bot", &trf("Let {client} {what}?", &[("client", &client), ("what", &what.join(&format!(" {} ", tr("and"))))]));
                ui.label(RichText::new(trf("It needs it for “{action}”. You gave it access to the currently open data only.", &[("action", &label)])).weak());
                ui.add_space(theme::space::M);
                ui.checkbox(&mut always, tr("From now on, for every agent (Settings → Automation)"));
                if theme::dialog_buttons(
                    ui,
                    |ui| ui.button(tr("Refuse")).clicked(),
                    |ui| {
                        if ui.button(tr("Allow")).clicked() {
                            decided = Some(true);
                        }
                    },
                ) {
                    decided = Some(false);
                }
            });
            let decided = decided.or_else(|| modal.should_close().then_some(false));
            if let Some(a) = self.agents.as_mut() {
                a.remember = always;
            }
            if let Some(allow) = decided {
                let (_, _, call) = self.agents.as_mut().and_then(|a| a.wants.take()).expect("wanted above");
                if let Some(a) = self.agents.as_mut() {
                    a.remember = false;
                }
                if allow {
                    let g = missing.iter().fold(grants, |g, m| g.with(m));
                    if always {
                        self.settings.agents_files |= g.files;
                        self.settings.agents_network |= g.network;
                        let p = self.agent_grants();
                        if let Some(a) = self.agents.as_mut() {
                            a.preset = p;
                            a.choice = p;
                        }
                        self.save_settings();
                    }
                    if let Some(a) = self.agents.as_mut() {
                        a.grant(call.conn, g, call);
                    }
                } else {
                    let why = format!("{} needs {}: the user refused it", call.action, missing.join(" and "));
                    call.answer(Err(why));
                }
            }
        }
        if let Some(h) = self.agents.as_ref().and_then(|a| a.held.as_ref()) {
            let (client, count, name) = (h.client.clone(), h.count, crate::i18n::tr_msg(&h.name));
            let mut decided = match std::env::var("MAPACHE_AGENT_BIG").as_deref() {
                Ok(v) => Some(v == "allow"),
                Err(_) => std::env::var_os("MAPACHE_AGENT_CONSENT").map(|_| true),
            };
            if decided.is_none() {
                let modal = theme::modal(ctx, "agent-big-change", |ui| {
                    ui.set_width(crate::ui::width::MODAL_MD);
                    theme::dialog_title(ui, "bot", &trnf("Let {client} change {n} object?", "Let {client} change {n} objects?", count, &[("client", &client), ("n", &count)]));
                    ui.label(RichText::new(trf("“{step}” changes more than {limit} objects at once. It has been reverted pending your confirmation; if allowed, it will be reapplied and can still be undone.", &[("step", &name), ("limit", &agent::ASK_ABOVE)])).weak());
                    if theme::dialog_buttons(
                        ui,
                        |ui| ui.button(tr("Refuse")).clicked(),
                        |ui| {
                            if ui.button(tr("Allow")).clicked() {
                                decided = Some(true);
                            }
                        },
                    ) {
                        decided = Some(false);
                    }
                });
                if decided.is_none() && modal.should_close() {
                    decided = Some(false);
                }
            }
            if let Some(allow) = decided {
                let h = self.agents.as_mut().and_then(|a| a.held.take()).expect("held above");
                if allow {
                    let r = self.agent_run(&h.client, &h.grants, &h.call.action, h.call.params.clone());
                    h.call.answer(r);
                } else {
                    h.call.answer(Err(format!("the user didn't allow changing {} objects at once: ask for less, or explain why to the user first", h.count)));
                }
            }
        }
        let tasks_idle = self.loading.is_none() && self.open_queue.is_empty() && self.pack_install.is_none();
        let done = match self.agents.as_ref().and_then(|a| a.waiting.as_ref()) {
            Some(agent::Waiting::Task(_)) => tasks_idle,
            Some(agent::Waiting::Thread(rx)) => !matches!(rx.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)),
            Some(agent::Waiting::Then(..)) => true,
            None => false,
        };
        if done && matches!(self.agents.as_ref().and_then(|a| a.waiting.as_ref()), Some(agent::Waiting::Then(..)))
            && let Some(agent::Waiting::Then(rx, call, client, grants)) = self.agents.as_mut().and_then(|a| a.waiting.take())
        {
            match rx.try_recv() {
                Ok(Ok(params)) => {
                    let r = self.agent_run(&client, &grants, &call.action, params);
                    call.answer(r);
                }
                Ok(Err(e)) => call.answer(Err(e)),
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if let Some(a) = self.agents.as_mut() {
                        a.waiting = Some(agent::Waiting::Then(rx, call, client, grants));
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => call.answer(Err("the download stopped".into())),
            }
        }
        match self.agents.as_ref().and_then(|a| a.waiting.as_ref()) {
            Some(agent::Waiting::Task(_)) if done => {
                if let Some(agent::Waiting::Task(call)) = self.agents.as_mut().and_then(|a| a.waiting.take()) {
                    let said = self.status.0.clone();
                    let r = match said.strip_prefix("⚠ ") {
                        Some(e) => Err(e.to_string()),
                        None => Ok(json!({ "done": true, "message": said, "layers": self.editor.layers().iter().map(|l| l.name.clone()).collect::<Vec<_>>(), "active": self.editor.layer().map(|l| l.name.clone()) })),
                    };
                    call.answer(r);
                }
            }
            Some(agent::Waiting::Thread(_)) if done => {
                if let Some(a) = self.agents.as_mut() {
                    a.waiting = None;
                }
            }
            _ => {}
        }
        if self.agents.as_ref().is_some_and(|a| a.waiting.is_some()) {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        while let Some((client, grants, call)) = self.agents.as_mut().and_then(agent::Agents::next_call) {
            let wanted = self.editor.missing_access(&ActionCall::new(call.action.clone(), call.params.clone()), &grants);
            if !wanted.is_empty() && std::env::var_os("MAPACHE_AGENT_CONSENT").is_none() {
                if let Some(a) = self.agents.as_mut() {
                    a.wants = Some((client, grants, call));
                }
                break;
            }
            if AGENT_TASKS.contains(&call.action.as_str()) {
                let c = ActionCall::new(call.action.clone(), call.params.clone());
                match self.editor.refusal(&c, &grants) {
                    Some(why) => call.answer(Err(why)),
                    None => {
                        self.status.0.clear();
                        let before = (self.loading.is_some(), self.open_queue.len(), self.pack_install.is_some());
                        let action = c.action.clone();
                        if let Err(e) = self.agent_task(c) {
                            self.warn(&e);
                            call.answer(Err(e));
                            continue;
                        }
                        let started = (self.loading.is_some() && !before.0) || self.open_queue.len() > before.1 || (self.pack_install.is_some() && !before.2);
                        if !started && self.status.0.is_empty() {
                            call.answer(Err(format!("{action} started nothing: check its params (describe_action)")));
                            continue;
                        }
                        if let Some(a) = self.agents.as_mut() {
                            a.waiting = Some(agent::Waiting::Task(call));
                        }
                        break;
                    }
                }
                continue;
            }
            if let Some(work) = self.editor.prefetch(&call.action, &call.params) {
                let c = ActionCall::new(call.action.clone(), call.params.clone());
                match self.editor.refusal(&c, &grants) {
                    Some(why) => call.answer(Err(why)),
                    None => {
                        let (tx, rx) = std::sync::mpsc::channel();
                        crate::loader::reply(&tx, ctx, work);
                        if let Some(a) = self.agents.as_mut() {
                            a.waiting = Some(agent::Waiting::Then(rx, call, client, grants));
                        }
                        break;
                    }
                }
                continue;
            }
            if let Some(work) = self.editor.detached(&call.action, &call.params) {
                let c = ActionCall::new(call.action.clone(), call.params.clone());
                match self.editor.refusal(&c, &grants) {
                    Some(why) => call.answer(Err(why)),
                    None => {
                        let (tx, rx) = std::sync::mpsc::channel();
                        let ctx = ctx.clone();
                        std::thread::spawn(move || {
                            call.answer(work());
                            let _ = tx.send(());
                            ctx.request_repaint();
                        });
                        if let Some(a) = self.agents.as_mut() {
                            a.waiting = Some(agent::Waiting::Thread(rx));
                        }
                        break;
                    }
                }
                continue;
            }
            let mark = self.editor.layer().map(|l| (l.uid, l.history.len_done()));
            let r = self.agent_run(&client, &grants, &call.action, call.params.clone());
            let big = match (&r, mark) {
                (Ok(_), Some((uid, n))) => self.editor.layer().filter(|l| l.uid == uid).map(|l| (n, l.history.changed_since(n))).filter(|(_, (count, _))| *count > agent::ASK_ABOVE).map(|(n, (count, name))| (n, count, name.unwrap_or("").to_string())),
                _ => None,
            };
            match big {
                Some((n, count, name)) => {
                    self.editor.take_back_to(n);
                    if let Some(a) = self.agents.as_mut() {
                        a.held = Some(agent::Held { client, grants, call, count, name });
                    }
                    break;
                }
                None => call.answer(r),
            }
        }
    }

    fn agent_task(&mut self, c: ActionCall) -> Result<(), String> {
        match c.action.as_str() {
            "osm.conflicts" => {
                let uid = self.editor.layer().map(|l| l.uid).ok_or("no data open")?;
                self.check_conflicts_of(Some(uid));
            }
            "validator.get_josm_rules" => self.queue_job(Job::JosmRules),
            "pack.install" => self.install_pack(c.params.clone()),
            "pack.restore" => self.install_pack(json!({ "restore": c.params.get("id").cloned().unwrap_or(Value::Null) })),
            _ => self.run(c),
        }
        Ok(())
    }

    fn view3d_place(&self) -> LatLon {
        let b = self.editor.layer().map(|l| l.ds.bbox_of(l.selection())).unwrap_or(BBox::EMPTY);
        if b.is_empty() {
            LatLon::from_en(self.map.center)
        } else {
            b.center()
        }
    }

    fn agent_run(&mut self, client: &str, grants: &Grants, action: &str, params: Value) -> Result<Value, String> {
        if self.uploading() {
            return Err("an upload is running in Mapache: try again once it ends".into());
        }
        match action {
            "app.view" => Ok(self.agent_view()),
            "view.zoom_selection" => {
                self.zoom_to_selection();
                Ok(Value::Null)
            }
            "view.go_to" => self.go_to(&params),
            _ => self.editor.run_as(&ActionCall::new(action, params), grants, client),
        }
    }

    fn go_to(&mut self, p: &Value) -> Result<Value, String> {
        let b = match (mapache_tools::bbox_param(p, "bbox")?, p["lat"].as_f64(), p["lon"].as_f64()) {
            (Some(b), _, _) => b,
            (None, Some(lat), Some(lon)) => BBox::from_degrees(lat - 0.002, lon - 0.002, lat + 0.002, lon + 0.002),
            _ => return Err("give \"bbox\" or \"lat\" and \"lon\"".into()),
        };
        self.zoom_target = Some(b);
        Ok(Value::Null)
    }

    fn agent_view(&self) -> Value {
        let b = self.map.view_bbox();
        let layers: Vec<Value> = self.editor.layers().iter().map(|l| json!({ "name": l.name, "changes": l.ds.changes().len(), "visible": l.visible })).collect();
        let selection: Vec<String> = self.selected_ids();
        json!({
            "mode": "app",
            "bbox": b.swne(),
            "layers": layers,
            "active": self.editor.layer().map(|l| l.name.clone()),
            "selection": selection,
        })
    }

    fn remote_select(&mut self, ids: Vec<mapache_core::OsmId>, tags: Vec<(String, String)>, frame: bool) {
        let present: Vec<String> = ids.iter().map(|i| i.to_string()).filter(|i| self.editor.resolve(i).is_ok()).collect();
        if present.is_empty() {
            return;
        }
        self.run(ActionCall::new("selection.set", json!({ "ids": present })));
        if !tags.is_empty() {
            let map: serde_json::Map<String, Value> = tags.into_iter().map(|(k, v)| (k, json!(v))).collect();
            self.run(ActionCall::new("edit.set_tags", json!({ "tags": map })));
        }
        if frame {
            self.zoom_to_selection();
        }
    }

    fn ensure_layer(&mut self) {
        if self.editor.layer().is_none() {
            self.run(ActionCall::new("file.new", json!({ "name": tr("Remote control") })));
        }
    }

    fn copy_selection(&mut self, ctx: &egui::Context) {
        if self.copy_tags(ctx) == 0 {
            self.tag_clipboard = None;
            ctx.copy_text(String::new());
        }
        self.run(ActionCall::new("data.copy", Value::Null));
    }

    fn read_tag_clipboard(&mut self) {
        self.tag_clipboard_read = true;
        if let Some(text) = arboard::Clipboard::new().ok().and_then(|mut c| c.get_text().ok()) {
            self.take_tag_text(text);
        }
    }

    fn take_tag_text(&mut self, text: String) -> bool {
        let tags = text.len() <= 64 * 1024 && mapache_editor::tags_from_text(&text).is_ok_and(|tags| tags.iter().all(|(k, v)| could_be_tag(k, v)));
        if !tags || self.tag_clipboard.as_ref() == Some(&text) {
            return false;
        }
        self.tag_clipboard = Some(text);
        true
    }

    fn copy_tags(&mut self, ctx: &egui::Context) -> usize {
        let Ok(v) = self.editor.run_id("data.copy_tags", Value::Null) else { return 0 };
        let text = v["text"].as_str().unwrap_or("").to_string();
        if text.is_empty() {
            return 0;
        }
        ctx.copy_text(text.clone());
        self.tag_clipboard = Some(text);
        v["count"].as_u64().unwrap_or(0) as usize
    }

    fn paste_objects(&mut self, here: bool) {
        let at = here.then(|| self.map.hover_ll.unwrap_or_else(|| LatLon::from_en(self.map.center)));
        let params = match at {
            Some(p) => json!({ "at": [p.lat(), p.lon()] }),
            None => json!({}),
        };
        self.run(ActionCall::new("edit.paste", params));
    }

    fn toggle_state(&self, id: &str) -> Option<bool> {
        Some(match id {
            "ui.toggle_left" => self.show_left,
            "ui.toggle_right" => self.show_right,
            "ui.toggle_download_bounds" => self.map.show_bounds,
            "ui.toggle_osm_map_veil" => self.map.veil_osm_maps,
            "ui.toggle_way_direction" => self.map.show_direction,
            "ui.toggle_right_angles" => self.map.show_right_angles,
            "ui.toggle_oneway_arrows" => self.map.show_oneway,
            "ui.toggle_new_highlight" => !self.settings.hide_new_highlight,
            "ui.toggle_shortcut_tips" => !self.settings.hide_shortcut_tips,
            "ui.toggle_wireframe" => self.editor.view.style == "wireframe",
            "ui.toggle_sidewalk_colors" => self.map.color_sidewalks,
            "ui.toggle_lanes" => self.map.show_lanes,
            "ui.toggle_zebras" => self.map.show_zebras,
            _ => return None,
        })
    }

    fn add_photo_folder(&mut self, dir: &std::path::Path) {
        self.photos.add_folder(dir, &self.ctx, true);
        self.set_status(tr("Looking for geotagged photos…").into());
    }

    fn photo_folder_read(&mut self, done: photos::FolderDone) {
        if !done.announce {
            return;
        }
        let (placed, unplaced) = (done.placed, done.unplaced);
        if placed > 0 {
            self.zoom_target = self.photos.local_bbox();
        }
        let msg = match (placed, unplaced) {
            (0, 0) => tr("⚠ No JPEG photos in that folder").to_string(),
            (0, u) => i18n::trn("⚠ The photo has no GPS position", "⚠ None of the {n} photos has a GPS position", u),
            (p, 0) => i18n::trn("{n} photo placed by its GPS position", "{n} photos placed by their GPS position", p),
            (p, u) => format!("{}; {}", i18n::trn("{n} photo placed", "{n} photos placed", p), i18n::trn("{n} has no GPS position", "{n} have no GPS position", u)),
        };
        self.set_status(msg);
    }

    fn selected_ids(&self) -> Vec<String> {
        self.editor.layer().map(|l| l.ds.id_strings(l.selection().iter().copied())).unwrap_or_default()
    }

    fn set_view(&mut self, lat: f64, lon: f64, scale: f64) {
        self.map.center = LatLon::from_degrees(lat, lon).project();
        self.map.scale = scale;
        self.view_set();
    }

    fn view_set(&mut self) {
        self.zoom_pending = false;
        self.zoom_target = None;
        self.show_world = false;
    }

    fn selection_version(&self) -> u64 {
        self.editor.layer().map_or(0, |l| l.selection_version())
    }

    fn warn(&mut self, e: impl std::fmt::Display) {
        let e = e.to_string();
        self.set_status(if e.starts_with('⚠') { e } else { format!("⚠ {e}") });
    }

    fn mode_hint(&self) -> Option<String> {
        let m = &self.map;
        Some(if m.placing_note && self.note_pin {
            tr("Click where the note should go · Esc keeps it where it is").to_string()
        } else if m.placing_note {
            tr("New note · click where it should go · Esc cancels").to_string()
        } else if m.placing_shape {
            tr("Click where the design's middle goes · Esc gives up").to_string()
        } else if m.rect_mode.is_some() {
            trf("Buildings · click a corner, the next corner, then the width ({alt} grows the building) · {back} undoes a corner · Esc leaves", &[("alt", &icons::shortcut("Alt")), ("back", &icons::shortcut("Backspace"))])
        } else if m.pending_area.is_some() {
            tr("Adjust the area by its handles · Enter downloads · Esc cancels").to_string()
        } else if m.picking_area {
            tr("Drag a rectangle to download it · Esc cancels").to_string()
        } else if m.zooming_area {
            tr("Drag a rectangle to zoom to it · Esc cancels").to_string()
        } else if m.is_drawing() {
            trf("Drawing · click adds a node · {shift} angle in 15° steps · type a length in m · F follows the way · Enter/Esc finishes · {back} takes back", &[("shift", &icons::shortcut("Shift")), ("back", &icons::shortcut("Backspace"))])
        } else if let Some(l) = self.imagery.layers.iter().find(|l| l.is_moving()) {
            trf("Moving {name} · drag it on the map · the right button moves the map · Enter keeps it there · Esc puts it back", &[("name", &l.name)])
        } else if let Some((_, hint, ..)) = &m.click_action {
            i18n::tr_msg(hint)
        } else {
            return None;
        })
    }

    fn open_with_system(&mut self, path: &std::path::Path) {
        let opener = if cfg!(target_os = "macos") { "open" } else if cfg!(windows) { "explorer" } else { "xdg-open" };
        if let Err(e) = std::process::Command::new(opener).arg(path).spawn() {
            self.warn(format!("{}: {e}", path.display()));
        }
    }

    fn set_status(&mut self, s: String) {
        let s = match s.strip_prefix("⚠ ") {
            Some(rest) => {
                log::write(rest);
                format!("⚠ {}", i18n::tr_msg(rest))
            }
            None => i18n::tr_msg(&s),
        };
        self.status = (s, Instant::now(), self.selection_version());
    }

    fn dispatch(&mut self, id: &str) {
        if (id == "edit.undo" || id == "edit.redo") && self.map.takes_back_drawn() {
            if id == "edit.undo" {
                self.map.take_back_drawn();
            }
            return;
        }
        if id.starts_with("app.") || id.starts_with("view.") || id.starts_with("ui.") {
            self.run_app_command(id);
        } else {
            self.run(ActionCall::new(id, Value::Null));
        }
    }

    fn has_upload(&self) -> bool {
        let Some(l) = self.editor.layer() else { return false };
        self.to_upload.key().is_some_and(|k| k.0 == l.uid) && *self.to_upload.value()
    }

    fn refresh_upload(&mut self, ctx: &egui::Context) {
        let Some(l) = self.editor.layer() else { return };
        let (_, wait) = self.to_upload.get((l.uid, l.ds.generation()), std::time::Instant::now(), throttle::EVERY, || l.ds.has_changes_to_upload());
        if let Some(wait) = wait {
            ctx.request_repaint_after(wait);
        }
    }

    fn can_run(&self, id: &str) -> bool {
        match id {
            "edit.undo" if self.map.takes_back_drawn() => true,
            "edit.redo" if self.map.takes_back_drawn() => false,
            "app.save" | "app.save_as" | "app.export_journal" | "app.replace_tags" | "view.zoom_data" => self.editor.layer().is_some(),
            "app.review" | "app.export_changes" => self.has_upload(),
            "app.download_view" => self.map.scale < 60.0,
            "app.buildings_3d" => self.editor.has_3d(),
            "app.download_selected_polygon" => self.editor.selected_feature().is_some_and(|f| f.is_area()),
            "view.zoom_reference" => self.editor.selected_feature().is_some(),
            "app.download_along_selected" => self.editor.selected_feature().is_some_and(|f| !f.lines().is_empty()),
            "view.zoom_selection" => !self.editor.selection().is_empty() || self.editor.selected_feature().is_some(),
            "app.copy" | "app.copy_tags" => !self.editor.selection().is_empty(),
            "app.paste_tags" => self.tag_clipboard.is_some() && !self.editor.selection().is_empty(),
            "app.cycle_imagery" => self.imagery.layers.iter().filter(|l| !l.source.overlay).count() > 1,
            "app.paste" | "app.paste_in_place" => self.editor.clipboard.is_some() && self.editor.layer().is_some(),
            _ if id.starts_with("app.") || id.starts_with("view.") || id.starts_with("ui.") => true,
            _ if let Some(t) = id.strip_prefix("tool.") => self.tool_applies(t),
            _ => self.editor.check(id).is_ok(),
        }
    }

    fn run_app_command(&mut self, id: &str) {
        match id {
            "app.cycle_imagery" => {
                if let Some(order) = self.imagery.cycle() {
                    self.outliner.imagery_reordered(&order);
                    let top = self.imagery.layers.iter().rev().find(|l| !l.source.overlay).map(|l| l.name.clone()).unwrap_or_default();
                    self.set_status(trf("{name} on top", &[("name", &top)]));
                }
            }
            "ui.palette" => self.palette.toggle(),
            "ui.find" => self.palette.open_with("?"),
            "app.download_view" => {
                let b = self.map.view_bbox();
                self.run(ActionCall::new("osm.download", json!({ "bbox": b.swne() })));
            }
            "app.download_area" => {
                self.map.pending_area = None;
                self.map.picking_area = true;
            }
            "app.open_reference" => {
                if let Some(p) = crate::file_dialog::FileDialog::new()
                    .add_filter(tr("Reference layers (GeoJSON, KML, KMZ, Shapefile, GPX)"), REFERENCE_EXTS)
                    .pick_file()
                {
                    self.queue_job(Job::Reference(p, Default::default()));
                }
            }
            "app.download_selected_polygon" => self.run(ActionCall::new("osm.download_polygon", Value::Null)),
            "app.download_along_selected" => self.run(ActionCall::new("osm.download_along", json!({ "width": self.along_width }))),
            "view.zoom_reference" => {
                if let Some(f) = self.editor.selected_feature() {
                    let b = f.bbox();
                    self.map.zoom_to(b);
                }
            }
            "app.about" => self.show_about = true,
            "app.licenses" => self.licenses.open = true,
            "app.query_help" => query_help::request(&self.ctx),
            "app.start_window" => {
                self.start.open = true;
                if self.settings.check_updates && std::env::var_os("MAPACHE_LATEST").is_none() {
                    let ctx = self.ctx.clone();
                    self.ask_updates(&ctx);
                }
            }
            "app.user_guide" => self.ctx.open_url(egui::OpenUrl::new_tab(start_ui::guide_url("getting-started"))),
            "app.report_problem" => self.ctx.open_url(egui::OpenUrl::new_tab("https://github.com/oxcar/mapache/issues")),
            "app.quit" => self.ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            "app.agents" => self.settings_win.show_section("automation"),
            "app.gpx_mine" => self.traces.show(),
            "app.gpx_area" => {
                let b = self.map.view_bbox();
                self.run_fetched(ActionCall::new("gpx.area", json!({ "bbox": b.swne(), "name": tr("OSM GPS traces") })));
            }
            "app.automation_guide" => self.ctx.open_url(egui::OpenUrl::new_tab(start_ui::guide_url("automation"))),
            "app.save_session" => {
                if let Some(p) = self.ask_session_path() {
                    self.save_session(p);
                }
            }
            "app.open_session" => {
                if let Some(p) = crate::file_dialog::FileDialog::new().add_filter(tr("Mapache session"), &["mapache"]).pick_file() {
                    self.open_session(p);
                }
            }
            "app.open_dialog" => {
                if let Some(p) = crate::file_dialog::FileDialog::new()
                    .add_filter(tr("OSM data, reference layers and sessions"), &["osm", "bz2", "pbf", "osc", "gpx", "geojson", "json", "kml", "kmz", "shp", "mapache"])
                    .pick_file()
                {
                    self.open_file(p);
                }
            }
            "app.save" | "app.save_as" => {
                let Some(l) = self.editor.layer() else { return };
                let path = match (&l.path, id) {
                    (Some(p), "app.save") if mapache_io::is_osm_xml(p) => Some(p.clone()),
                    _ => {
                        let base = mapache_io::base_name(&l.name);
                        crate::file_dialog::FileDialog::new().add_filter("OSM XML", &["osm"]).set_file_name(format!("{base}.osm")).save_file()
                    }
                };
                if let Some(p) = path {
                    self.run(ActionCall::new("file.save", json!({ "path": p })));
                    if p.exists() {
                        self.remember_file(&p);
                    }
                }
            }
            "view.zoom_data" => {
                if let Some(l) = self.editor.layer() {
                    let b = l.ds.focus_bbox();
                    self.map.zoom_to(b);
                }
            }
            "view.zoom_selection" => self.zoom_to_selection(),
            "view.zoom_in" => self.map.zoom_by(2.0),
            "view.zoom_out" => self.map.zoom_by(0.5),
            "view.isolate" => {
                let ids: Vec<String> = self.selected_ids();
                let same = self.editor.layer().is_some_and(|l| {
                    let mut a: Vec<_> = l.selection().iter().map(|&p| l.ds.osm_id(p)).collect();
                    let mut b = self.editor.view.filters.only.to_vec();
                    a.sort();
                    b.sort();
                    a == b
                });
                if ids.is_empty() || same {
                    self.run(ActionCall::new("filter.only", json!({})));
                } else {
                    self.run(ActionCall::new("filter.only", json!({ "ids": ids })));
                }
            }
            "view.zoom_area" => {
                self.map.picking_area = false;
                self.map.zooming_area = true;
            }
            "ui.toggle_panels" => {
                let show = !(self.show_left || self.show_right);
                self.show_left = show;
                self.show_right = show;
            }
            "ui.toggle_left" => self.show_left = !self.show_left,
            "ui.toggle_sidewalk_colors" => {
                self.map.color_sidewalks = !self.map.color_sidewalks;
                self.settings.color_sidewalks = self.map.color_sidewalks;
                self.save_settings();
            }
            "ui.toggle_zebras" => {
                self.map.show_zebras = !self.map.show_zebras;
                self.settings.hide_zebras = !self.map.show_zebras;
                self.save_settings();
            }
            "ui.toggle_lanes" if self.editor.modules().any(|(m, on)| on && m.id == "lanes") => {
                self.map.show_lanes = !self.map.show_lanes;
                self.settings.hide_lanes = !self.map.show_lanes;
                self.save_settings();
            }
            "ui.toggle_wireframe" => {
                let to = if self.editor.view.style == "wireframe" {
                    std::mem::take(&mut self.before_wireframe).filter(|s| s != "wireframe").unwrap_or_else(|| "dark".into())
                } else {
                    self.before_wireframe = Some(self.editor.view.style.clone());
                    "wireframe".into()
                };
                self.run(ActionCall::new("map.style", json!({ "style": to })));
            }
            "ui.toggle_new_highlight" => {
                self.settings.hide_new_highlight = !self.settings.hide_new_highlight;
                self.view_version = self.view_version.wrapping_add(1);
                self.sync_look();
            }
            "ui.toggle_shortcut_tips" => {
                self.settings.hide_shortcut_tips = !self.settings.hide_shortcut_tips;
                self.save_settings();
            }
            "ui.toggle_way_direction" => {
                self.map.show_direction = !self.map.show_direction;
                self.settings.hide_way_direction = !self.map.show_direction;
                self.save_settings();
            }
            "ui.toggle_right_angles" => {
                self.map.show_right_angles = !self.map.show_right_angles;
                self.settings.hide_right_angles = !self.map.show_right_angles;
                self.save_settings();
            }
            "ui.toggle_oneway_arrows" => {
                self.map.show_oneway = !self.map.show_oneway;
                self.settings.hide_oneway_arrows = !self.map.show_oneway;
                self.save_settings();
            }
            "ui.toggle_download_bounds" => {
                self.map.show_bounds = !self.map.show_bounds;
                self.settings.hide_download_bounds = !self.map.show_bounds;
                self.save_settings();
            }
            "ui.toggle_osm_map_veil" => {
                self.map.veil_osm_maps = !self.map.veil_osm_maps;
                self.settings.hide_osm_map_veil = !self.map.veil_osm_maps;
                self.save_settings();
            }
            "ui.toggle_right" => self.show_right = !self.show_right,
            "app.changesets" => self.changesets.open = !self.changesets.open,
            "app.review" => {
                self.review.open();
                self.show_right = true;
                if self.editor.issues_stale() {
                    self.editor.validate(mapache_validator::Scope::Changes);
                }
            }
            "app.sign_in" => self.sign_in(self.settings.server()),
            "app.sign_out" => {
                if let Some(a) = self.account() {
                    self.sign_out(&a);
                }
            }
            "app.upload" => self.start_upload(),
            "app.check_conflicts" => self.check_conflicts(),
            "app.josm_rules" => self.queue_job(Job::JosmRules),
            "app.style_catalog" => {
                let ctx = self.ctx.clone();
                self.style_catalog.show(&ctx);
            }
            "app.query_download" => self.query_win.show(),
            "app.download_object" => self.object_win.show(None),
            "app.add_pack" => {
                if let Some(p) = crate::file_dialog::FileDialog::new().add_filter(tr("Packs, rule files and preset files"), &["json", "ttl", "owl", "xml", "mapcss"]).pick_file() {
                    self.install_pack(json!({ "path": p.to_string_lossy() }));
                }
            }
            "app.run_script" => self.run(ActionCall::new("app.run_script", Value::Null)),
            "app.replace_tags" => {
                let has = !self.editor.selection().is_empty();
                self.replace_win.show(has);
            }
            "app.copy" => {
                let ctx = self.ctx.clone();
                self.copy_selection(&ctx);
            }
            "app.copy_tags" => {
                let ctx = self.ctx.clone();
                match self.copy_tags(&ctx) {
                    0 if self.editor.selection().len() == 1 => self.set_status(tr("The selected object has no tags").into()),
                    0 => self.set_status(tr("The selected objects share no tags").into()),
                    n => self.set_status(i18n::trn("{n} tag copied", "{n} tags copied", n)),
                }
            }
            "app.paste_tags" => {
                if let Some(text) = self.tag_clipboard.clone().filter(|_| !self.editor.selection().is_empty()) {
                    self.run(ActionCall::new("edit.paste_tags", json!({ "text": text })));
                }
            }
            "app.paste" => self.paste_objects(true),
            "app.paste_in_place" => self.paste_objects(false),
            "app.add_notes" => {
                self.notes.added = true;
                self.notes.enabled = true;
                let server = self.settings.server();
                self.set_status(trf("Notes from {server} on. Zoom in to see them", &[("server", &tr(&server.name))]));
            }
            "app.add_panoramax" | "app.add_mapillary" => {
                let source = if id == "app.add_mapillary" { photos::Source::Mapillary } else { photos::Source::Panoramax };
                self.photos.add(source);
                if source == photos::Source::Mapillary && self.photos.mapillary_token.trim().is_empty() {
                    self.settings_win.show_section("services");
                    self.set_status(tr("⚠ Mapillary needs a client token. Paste it in Settings → Services").into());
                } else {
                    self.set_status(trf("{source} photos added. Zoom in (under {scale} m/pt) to see them", &[("source", &source.name()), ("scale", &source.max_scale())]));
                }
            }
            "app.add_photo_folder" => self.run(ActionCall::new("photos.add_folder", json!({}))),
            "app.new_note" => {
                self.notes.added = true;
                self.notes.enabled = true;
                self.map.cancel_drawing();
                self.map.placing_note = true;
                self.note_pin = false;
            }
            "app.history" => {
                let sel = self.editor.selection().to_vec();
                match (sel.as_slice(), self.editor.layer()) {
                    ([p], Some(l)) if l.ds.meta(*p).id > 0 => {
                        let id = l.ds.osm_id(*p);
                        self.queue_job(Job::History(id, None));
                    }
                    _ => self.set_status(tr("⚠ Select one object that exists on OpenStreetMap").into()),
                }
            }
            "app.settings" => self.settings_win.show(),
            "app.buildings_3d" if self.editor.has_3d() => {
                let at = self.view3d_place();
                self.view3d.set_layer("buildings", true);
                self.view3d.show_at(at);
            }
            "app.building_mode" => {
                if self.editor.layer().is_none() {
                    self.run(ActionCall::new("file.new", Value::Null));
                }
                self.map.cancel_drawing();
                self.map.rect_mode = Some(Vec::new());
            }
            "ui.show_view" => {
                self.outliner.tab = outliner::Tab::View;
                self.show_left = true;
            }
            "app.open_style" => {
                if let Some(p) = crate::file_dialog::FileDialog::new().add_filter(tr("MapCSS style"), &["mapcss", "css"]).pick_file() {
                    self.styles.remove(&p.to_string_lossy().into_owned());
                    self.run(ActionCall::new("map.style", json!({ "style": p })));
                }
            }
            "app.review_close" => {
                self.review.close();
                self.map.change_overlay = None;
            }
            "ui.show_issues" => {
                self.outliner.tab = outliner::Tab::Issues;
                self.show_left = true;
            }
            "app.export_changes" => {
                let Some(l) = self.editor.layer() else { return };
                let base = mapache_io::base_name(&l.name);
                if let Some(p) = crate::file_dialog::FileDialog::new().add_filter("osmChange", &["osc"]).set_file_name(format!("{base}.osc")).save_file() {
                    self.run(ActionCall::new("file.export_changes", json!({ "path": p })));
                }
            }
            "app.export_journal" => self.script_save.show(),
            _ => {}
        }
    }

    fn apply_lanes_look(&mut self) {
        let s = &self.settings;
        let colour = |c: Option<[u8; 3]>, usual: egui::Color32| c.map_or(usual, |[r, g, b]| egui::Color32::from_rgb(r, g, b));
        let look = lanes_mesh::Look {
            bus: colour(s.lanes_bus_colour, lanes_ui::BUS_RED),
            bike: colour(s.lanes_bike_colour, lanes_ui::BIKE_GREEN),
            repeat_arrows: !s.lanes_one_arrow,
            arrow_every: s.lanes_arrow_every.map_or(lanes_mesh::ARROW_EVERY_M, |m| m.clamp(*settings_ui::LANES_ARROW_EVERY.start(), *settings_ui::LANES_ARROW_EVERY.end())),
            sign_lines: !s.lanes_no_sign_lines,
        };
        self.map.lanes_look = look;
        self.map.lanes_scale = map::lanes_scale(&s.lanes_zoom);
        lanes_ui::set_colours(look.bus, look.bike);
    }

    fn add_start_imagery(&mut self) {
        self.imagery_world();
        let offered = self.imagery.offered();
        let find = |id: &str| offered.iter().find(|s| s.id == id).cloned();
        let start = self.settings.start_imagery();
        if let Some(src) = start.as_deref().and_then(find) {
            self.imagery.add(src);
        }
        if self.imagery.layers.is_empty()
            && (!self.imagery.refused.is_empty() || start.is_some())
            && let Some(src) = self.editor.server.info().background.and_then(|id| find(&id))
        {
            self.imagery.add(src);
        }
    }

    fn forget_closed_layers(&mut self) {
        let live: Vec<u64> = self.editor.layers().iter().map(|l| l.uid).collect();
        self.imagery_used.retain(|uid, _| live.contains(uid));
        self.outliner.forget_closed(&live);
    }

    fn note_imagery_used(&mut self) {
        let Some(l) = self.editor.layer() else { return };
        let (uid, done) = (l.uid, l.history.len_done());
        let used = self.imagery_used.entry(uid).or_default();
        if used.0 == done {
            return;
        }
        used.0 = done;
        for name in self.imagery.shown_sources() {
            if !used.1.contains(&name) {
                used.1.push(name);
            }
        }
    }

    fn imagery_world(&mut self) {
        let info = self.editor.server.info();
        self.imagery.set_world(&info.world, info.on_earth, info.sites);
    }

    fn server_background(&mut self) {
        if self.settings.start_imagery.is_some() {
            return;
        }
        let defaults: Vec<String> = std::iter::once(mapache_editor::config::DEFAULT_IMAGERY.to_string()).chain(mapache_io::osm_auth::servers().into_iter().filter_map(|s| s.background)).collect();
        let want = self.settings.start_imagery();
        self.imagery.layers.retain(|l| !defaults.contains(&l.source.id) || Some(&l.source.id) == want.as_ref());
        if let Some(src) = want.filter(|id| !self.imagery.layers.iter().any(|l| l.source.id == *id)).and_then(|id| self.imagery.offered().into_iter().find(|s| s.id == id)) {
            self.imagery.add_at(0, src);
        }
    }

    fn run_script(&mut self, name: &str, calls: Vec<ActionCall>) -> usize {
        if calls.iter().any(|c| c.action == "osm.upload") {
            self.set_status(trf("⚠ Macros don't upload, so review what {name} did and upload it yourself", &[("name", &name)]));
            return 0;
        }
        let n = calls.len();
        let structural = |c: &ActionCall| matches!(c.action.as_str(), "file.open" | "file.new" | "file.save" | "reference.open" | "osm.download" | "osm.download_polygon" | "relation.download_members" | "osm.update" | "osm.update_areas" | "osm.download_referrers" | "osm.download_object" | "session.reset" | "layer.close") || c.action.starts_with("app.") || c.action.starts_with("ui.");
        if self.editor.layer().is_some() && !calls.iter().any(structural) {
            let before = self.editor.layer().map_or(0, |l| l.history.len_done());
            let batch = ActionCall::new("edit.batch", json!({ "name": name, "calls": calls, "mechanical": true }));
            let r = self.editor.run(&batch);
            self.handle_events();
            return match r {
                Ok(_) => {
                    self.set_status(i18n::trnf("Macro {name}: {n} action, one undo step", "Macro {name}: {n} actions, one undo step", n, &[("name", &name)]));
                    self.editor.layer().map_or(0, |l| mapache_editor::review::listed_among(&l.ds, &l.ds.changes(), &l.history.touched_since(before)))
                }
                Err(e) => {
                    self.set_status(trf("⚠ {name}: {e}", &[("name", &name), ("e", &i18n::tr_msg(&e))]));
                    0
                }
            };
        }
        for (i, c) in calls.iter().enumerate() {
            if c.action.starts_with("app.") || c.action.starts_with("ui.") {
                continue;
            }
            if let Err(e) = self.editor.run(c) {
                self.set_status(trf("⚠ {name}, action {i} ({action}): {e} — the ones before it stay done", &[("name", &name), ("i", &(i + 1)), ("action", &c.action), ("e", &i18n::tr_msg(&e))]));
                return 0;
            }
            if c.action == "file.open" {
                self.zoom_pending = true;
            }
        }
        self.handle_events();
        self.set_status(i18n::trnf("Macro {name} ran {n} action", "Macro {name} ran {n} actions", n, &[("name", &name)]));
        0
    }

    fn agents_state(&self) -> agents_ui::State {
        let specs = self.editor.actions();
        let label = |id: &str| match id {
            "app.view" => tr("Look at the view").to_string(),
            "view.zoom_selection" => tr("Zoom to selection (frame selected)").to_string(),
            _ => specs.iter().find(|s| s.id == id).map(|s| tr(&s.name).to_string()).unwrap_or_else(|| id.to_string()),
        };
        agents_ui::State {
            on: !self.settings.agents_off,
            files: self.settings.agents_files,
            network: self.settings.agents_network,
            ask: !self.settings.agents_no_ask,
            elsewhere: self.agents.is_none() && self.agents_elsewhere.is_some(),
            connected: self.agents.as_ref().map(agent::Agents::connected).unwrap_or_default(),
            trusted: self.settings.agents_trusted.clone(),
            activity: self.agents.as_ref().map(agent::Agents::activity).unwrap_or_default().into_iter().map(|a| agents_ui::ActivityRow { label: label(&a.action), at: a.at, client: a.client, error: a.error }).collect(),
        }
    }

    fn agents_out(&mut self, ctx: &egui::Context, o: agents_ui::Out) {
        match o {
            agents_ui::Out::SetOn(on) => self.set_agents(ctx, on),
            agents_ui::Out::SetAccess { files, network, ask } => {
                self.settings.agents_files = files;
                self.settings.agents_network = network;
                self.settings.agents_no_ask = !ask;
                let g = self.agent_grants();
                if let Some(a) = self.agents.as_mut() {
                    a.preset = g;
                    a.choice = g;
                }
                self.save_settings();
            }
            agents_ui::Out::Untrust(c) => {
                self.settings.agents_trusted.retain(|t| *t != c);
                self.save_settings();
            }
            agents_ui::Out::Disconnect(conn) => {
                if let Some(a) = self.agents.as_mut() {
                    a.disconnect(conn);
                }
            }
        }
    }

    fn zoom_to_selection(&mut self) {
        let mut b = self.editor.layer().map(|l| l.ds.bbox_of(l.selection())).unwrap_or(BBox::EMPTY);
        if b.is_empty()
            && let Some(f) = self.editor.selected_feature()
        {
            b = f.bbox();
        }
        if b.is_empty() {
            self.set_status(tr("Nothing selected to zoom to").into());
            return;
        }
        let sel = self.editor.layer().map(|l| l.selection().to_vec()).unwrap_or_default();
        self.view3d.look_at(&b, &sel);
        self.frame(b);
    }

    fn frame(&mut self, mut b: BBox) {
        let pad_lat = ((b.max.lat - b.min.lat) / 7).max(2000);
        let pad_lon = ((b.max.lon - b.min.lon) / 7).max(2000);
        b.min.lat -= pad_lat;
        b.min.lon -= pad_lon;
        b.max.lat += pad_lat;
        b.max.lon += pad_lon;
        self.map.zoom_to(b);
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let done = self.editor.layer().map_or(0, |l| l.history.len_done());
        self.map_mode_base = match (self.props.map_mode_on(), self.map_mode_base) {
            (true, Some(b)) => Some(b.min(done)),
            (true, None) => Some(done),
            (false, _) => None,
        };
        if !cfg!(target_os = "macos") && ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::K)) {
            self.palette.toggle();
            return;
        }
        let focused = ctx.memory(|m| m.focused());
        if focused != self.focus_seen {
            self.focus_seen = focused;
            self.typed_in_field = false;
        }
        let typing = focused.is_some() && focused != self.props.members_list;
        if typing && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Text(_) | egui::Event::Paste(_) | egui::Event::Key { key: Key::Backspace | Key::Delete, pressed: true, .. }))) {
            self.typed_in_field = true;
        }
        let field = ctx.egui_wants_keyboard_input();
        let modal = ctx.memory(|m| m.top_modal_layer()).is_some();
        let busy = self.palette.open || self.uploading() || self.settings_win.capturing() || modal;
        if !busy && (!field || !self.typed_in_field) && self.shapes_win.hovered(ctx) && self.shapes_win.keys(ctx) {
            return;
        }
        if !busy && field && !self.typed_in_field {
            let pressed = ctx.input_mut(|i| self.keymap.iter().filter(|(_, id)| id == "edit.undo" || id == "edit.redo").find(|(k, _)| i.consume_shortcut(k)).map(|(_, id)| id.clone()));
            if let Some(id) = pressed {
                self.dispatch(&id);
                return;
            }
        }
        if busy || field {
            return;
        }
        if self.map.is_drawing() {
            if !cfg!(target_os = "macos") {
                let undo = ctx.input_mut(|i| self.keymap.iter().filter(|(_, id)| id == "edit.undo" || id == "edit.redo").find(|(k, _)| i.consume_shortcut(k)).map(|(_, id)| id.clone()));
                if let Some(id) = undo {
                    self.dispatch(&id);
                }
            }
            return;
        }
        if self.map.pending_area.is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            self.download_pending_area();
            return;
        }
        if !self.had_focus && self.imagery.moving().is_some() && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
            self.imagery.stop_moving(true);
            return;
        }
        if self.props.map_mode_on() && !self.had_focus {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)) {
                self.props.stop_map_mode();
                return;
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Backspace) || i.consume_key(Modifiers::NONE, Key::Delete)) {
                if self.map_mode_base.is_some_and(|b| done > b) {
                    self.run(ActionCall::new("edit.undo", Value::Null));
                } else {
                    self.set_status(tr("Nothing to undo in this mode").into());
                }
                return;
            }
        }
        if self.had_focus && ctx.input(|i| i.key_pressed(Key::Escape)) {
            return;
        }
        if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            let area = self.map.pending_area.is_some() || self.map.picking_area || self.map.zooming_area;
            if self.props.cancel_coords_drag() || (!area && self.imagery.stop_moving(false)) || self.props.stop_map_mode() {
                return;
            }
            if self.map.pending_area.take().is_some() {
                self.set_status(tr("Download cancelled").into());
                return;
            }
            if std::mem::take(&mut self.map.picking_area) {
                self.set_status(tr("Download cancelled").into());
                return;
            }
            if self.map.stop_zooming_area() {
                return;
            }
            if self.last_tool.take().is_some() {
                return;
            }
            if self.editor.reference_selection().is_some() && self.editor.selection().is_empty() {
                self.run(ActionCall::new("reference.clear", Value::Null));
                return;
            }
            if self.review.open && self.editor.selection().is_empty() {
                self.run_app_command("app.review_close");
                return;
            }
            if self.map.radial_at.take().is_none() && !self.editor.selection().is_empty() {
                self.run(ActionCall::new("selection.clear", Value::Null));
            }
            return;
        }
        let (copy, paste, alt) = ctx.input(|i| {
            let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
            let paste = i.events.iter().find_map(|e| if let egui::Event::Paste(t) = e { Some(t.clone()) } else { None });
            (copy, paste, i.modifiers.alt)
        });
        if copy && !self.editor.selection().is_empty() {
            self.copy_selection(ctx);
            return;
        }
        if let Some(text) = paste {
            if names_objects(&text) {
                self.object_win.show(Some(text.trim()));
            } else if self.editor.clipboard.is_some() {
                self.paste_objects(!alt);
            } else if !self.editor.selection().is_empty() {
                self.run(ActionCall::new("edit.paste_tags", json!({ "text": text })));
            }
            return;
        }
        let pressed: Option<String> = ctx.input_mut(|i| {
            self.keymap.iter().filter(|(k, _)| !self.view3d.takes_key(k)).find(|(k, _)| i.consume_shortcut(k)).map(|(_, id)| id.clone())
        });
        if let Some(id) = pressed {
            self.dispatch(&id);
        }
    }

    fn update_preview(&mut self) {
        let asked = self.props.preview_call.as_ref().or(self.map.click_preview.as_ref()).and_then(|c| c.action.strip_prefix("tool.").map(|t| (t.to_string(), c.params.clone())));
        self.preview_asked = asked.as_ref().map(|(t, p)| format!("{t}|{p}"));
        let (tool, params) = match (self.hovered_tool.clone(), asked) {
            (Some(t), _) => {
                let p = self.tool_params.get(&t).cloned().unwrap_or(Value::Null);
                (t, p)
            }
            (None, Some(x)) => x,
            (None, None) => {
                self.preview = None;
                return;
            }
        };
        if tool == "merge_into" {
            self.preview = None;
            return;
        }
        let Some(l) = self.editor.layer() else { return };
        let key = (format!("{tool}|{params}"), l.selection_version(), l.ds.generation());
        if self.preview.as_ref().is_some_and(|(k, _)| *k == key) {
            return;
        }
        let r = self.editor.preview_tool(&tool, &params).map(|(c, _)| c);
        self.preview = Some((key, r));
    }

    fn refresh_tool_checks(&self) {
        let Some(l) = self.editor.layer() else {
            *self.applicable.borrow_mut() = None;
            return;
        };
        let tools = self.editor.tools_version();
        let held = self.ctx.input(|i| i.pointer.any_down());
        let fresh = self.applicable.borrow().as_ref().is_some_and(|((k, n), _)| k.fits(l, held) && *n == tools);
        if !fresh {
            let ids = self.editor.tools().iter().map(|t| t.info().id).filter(|id| self.editor.check(&format!("tool.{id}")).is_ok()).collect();
            *self.applicable.borrow_mut() = Some(((SelectionKey::of(l), tools), ids));
        }
    }

    fn has_shape_areas(&self) -> bool {
        let l = self.editor.layer();
        let held = self.ctx.input(|i| i.pointer.any_down());
        let fresh = self.shape_areas.borrow().key.as_ref().is_some_and(|k| l.is_some_and(|l| k.fits(l, held)));
        if !fresh {
            *self.shape_areas.borrow_mut() = match l {
                Some(l) => ShapeAreas { key: Some(SelectionKey::of(l)), any: mapache_mod_shapes::existing::openable(&l.ds, l.selection()), ids: None },
                None => Default::default(),
            };
        }
        self.shape_areas.borrow().any
    }

    fn shape_areas(&self) -> std::cell::Ref<'_, [String]> {
        if self.has_shape_areas() && self.shape_areas.borrow().ids.is_none()
            && let Some(l) = self.editor.layer()
        {
            self.shape_areas.borrow_mut().ids = Some(l.ds.id_strings(mapache_mod_shapes::existing::areas_of(&l.ds, l.selection())));
        }
        std::cell::Ref::map(self.shape_areas.borrow(), |c| c.ids.as_deref().unwrap_or(&[]))
    }

    fn tool_applies(&self, id: &str) -> bool {
        self.refresh_tool_checks();
        self.applicable.borrow().as_ref().is_some_and(|(_, ids)| ids.contains(&id))
    }

    fn tool_groups(&self) -> Vec<Vec<ToolEntry>> {
        if self.editor.layer().is_none_or(|l| l.selection().is_empty()) {
            return Vec::new();
        }
        let mut groups = Vec::new();
        let mut delete = Vec::new();
        for (_, list) in self.editor.tool_sections() {
            let mut group = Vec::new();
            for i in list {
                if matches!(i.id, "move" | "purge") || i.category == mapache_tools::Category::Panel || !self.tool_applies(i.id) {
                    continue;
                }
                let t = (i.id.to_string(), i.name.to_string(), keymap::display(&format!("tool.{}", i.id)), i.icon);
                if i.id == "delete" { delete.push(t) } else { group.push(t) }
            }
            if !group.is_empty() {
                groups.push(group);
            }
        }
        if !delete.is_empty() {
            groups.push(delete);
        }
        groups
    }
}

impl App {
    fn unsaved_layers(&self) -> Vec<String> {
        self.editor.layers().iter().filter(|l| l.has_unsaved_edits() && !self.session_saved.contains(&(l.uid, l.ds.generation()))).map(|l| l.name.clone()).collect()
    }

    fn note_session_saved(&mut self) {
        self.session_saved = self.editor.layers().iter().map(|l| (l.uid, l.ds.generation())).collect();
    }

    fn ask_session_path(&self) -> Option<PathBuf> {
        let name = self.session_path.as_ref().and_then(|p| p.file_name()).map_or_else(|| "session.mapache".to_string(), |n| n.to_string_lossy().into_owned());
        let mut dialog = crate::file_dialog::FileDialog::new().add_filter(tr("Mapache session"), &["mapache"]).set_file_name(name);
        if let Some(dir) = self.session_path.as_ref().and_then(|p| p.parent()) {
            dialog = dialog.set_directory(dir);
        }
        dialog.save_file()
    }

    fn photos_along_selection(&self) -> Vec<(usize, String)> {
        let Some(l) = self.editor.layer() else { return Vec::new() };
        let [mapache_core::Prim::Way(w)] = l.selection()[..] else { return Vec::new() };
        if self.photos.photos.is_empty() || !mapache_mod_sidewalks::is_street(&l.ds, w) {
            return Vec::new();
        }
        let pts: Vec<LatLon> = l.ds.way(w).nodes.iter().map(|&n| l.ds.coord(n)).collect();
        let mut found: Vec<(f64, usize, f64)> = Vec::new();
        for (i, p) in self.photos.photos.iter().enumerate() {
            let plane = mapache_core::geodesy::Plane::new(p.at);
            let line: Vec<[f64; 2]> = pts.iter().map(|&q| plane.to_plane(q)).collect();
            if let Some(on) = mapache_core::plane::nearest_on_line(&line, [0.0, 0.0]).filter(|on| on.dist < 20.0) {
                found.push((on.along, i, on.dist));
            }
        }
        found.sort_by(|a, b| a.0.total_cmp(&b.0));
        found.truncate(16);
        found
            .into_iter()
            .map(|(along, i, d)| {
                let p = &self.photos.photos[i];
                (i, format!("{} · {} · {:.0} m along, {:.0} m away", p.source, p.date, along, d))
            })
            .collect()
    }

    fn update_title(&mut self) {
        let session = self.session_path.as_ref().and_then(|p| p.file_stem()).map_or_else(|| tr("Untitled").to_string(), |s| s.to_string_lossy().into_owned());
        let title = match self.editor.layer() {
            Some(l) => {
                let picked = match l.selection() {
                    [] => String::new(),
                    [p] => match l.ds.name_or_ref(*p) {
                        Some(name) => format!(" | {}: {name}", l.ds.osm_id(*p)),
                        None => format!(" | {}", l.ds.osm_id(*p)),
                    },
                    sel => format!(" | {}", i18n::trnf("{n} object", "{n} objects", sel.len(), &[("n", &sel.len())])),
                };
                format!("{session} — {}{picked}", l.name)
            }
            None => session,
        };
        if title != self.title {
            self.ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn save_session(&mut self, path: PathBuf) {
        let center = LatLon::from_en(self.map.center);
        let file = session::SessionFile {
            version: session::VERSION,
            view: (center.lat(), center.lon(), self.map.scale),
            active: self.editor.active_index(),
            layers: self.editor.layers().iter().map(|l| session::DataEntry { name: l.name.clone(), path: l.path.clone(), visible: l.visible, unsaved: l.is_dirty(), before: autosave::before(l), pins: session::pins(l) }).collect(),
            references: self
                .editor
                .references()
                .iter()
                .map(|r| session::ReferenceEntry { name: r.name.clone(), path: r.path.clone(), visible: r.visible, task_url: r.task.as_ref().map(|t| t.boundary_url()), site: r.task.as_ref().and_then(|t| t.site.clone()) })
                .collect(),
            imagery: self
                .imagery
                .layers
                .iter()
                .map(|l| session::ImageryEntry { source: l.source.entry(&self.imagery.keys), name: l.name.clone(), visible: l.visible, opacity: l.opacity, offset: l.offset, offset_lat: l.offset_lat })
                .collect(),
            photos: self.photos.layers.iter().filter(|(s, _)| *s != photos::Source::Local).map(|(s, _)| s.name().to_string()).chain(self.photos.local_dirs.iter().map(|d| format!("folder:{}", d.display()))).collect(),
            notes: self.notes.enabled,
            windows: session::Windows {
                left: Some(self.show_left),
                right: Some(self.show_right),
                left_tab: Some(self.outliner.tab.name().into()),
                view3d: self.view3d.state(),
                changesets: self.changesets.open,
                review: self.review.open,
            },
        };
        let json = match serde_json::to_string_pretty(&file) {
            Ok(j) => j,
            Err(e) => return self.warn(e),
        };
        let data: Vec<&mapache_core::DataSet> = self.editor.layers().iter().map(|l| &l.ds).collect();
        match mapache_io::session::write(&path, &json, &data) {
            Ok(()) => {
                let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                self.set_status(i18n::trnf("Session saved to {name} with {n} data layer", "Session saved to {name} with {n} data layers", data.len(), &[("name", &name)]));
                self.remember_file(&path);
                self.session_path = Some(path);
                self.note_session_saved();
                self.update_title();
            }
            Err(e) => self.warn(e),
        }
    }

    fn open_session(&mut self, path: PathBuf) {
        let unsaved = self.unsaved_layers();
        if !unsaved.is_empty() {
            return self.set_status(trf("⚠ Save or close the layers with unsaved changes first ({names})", &[("names", &unsaved.join(", "))]));
        }
        let (json, data) = match mapache_io::session::read(&path) {
            Ok(x) => x,
            Err(e) => return self.warn(e),
        };
        let file: session::SessionFile = match serde_json::from_str(&json) {
            Ok(f) => f,
            Err(e) => return self.set_status(trf("⚠ Not a Mapache session: {e}", &[("e", &e.to_string())])),
        };
        if let Some(e) = data.iter().find_map(|ds| self.editor.other_world(ds)) {
            return self.warn(i18n::tr_msg(&e));
        }
        self.run(ActionCall::new("session.reset", json!({ "force": true })));
        self.imagery.layers.clear();
        let mut problems: Vec<String> = Vec::new();
        for (entry, ds) in file.layers.iter().zip(data) {
            let save_to = entry.path.as_deref().and_then(|p| session::save_path(&path, p));
            if entry.path.is_some() && save_to.is_none() {
                problems.push(trf("{name} will ask where to save, because its file isn't in the session's folder", &[("name", &entry.name)]));
            }
            let at = save_to.clone().unwrap_or_else(|| path.with_file_name(&entry.name));
            let _ = self.editor.open_loaded(at, ds, Default::default(), 0);
            if let Some(l) = self.editor.layer_mut() {
                l.name = entry.name.clone();
                l.path = save_to;
                l.visible = entry.visible;
                if entry.unsaved {
                    l.mark_unsaved();
                }
                autosave::restore_before(l, &entry.before);
                session::restore_pins(l, &entry.pins);
            }
        }
        if let Some(i) = file.active.filter(|&i| i < self.editor.layers().len()) {
            self.run(ActionCall::new("layer.activate", json!({ "index": i })));
        }
        for r in &file.references {
            if r.path.is_file() {
                self.queue_job(Job::Reference(r.path.clone(), loader::RefMeta { name: Some(r.name.clone()), task_url: r.task_url.clone(), site: r.site.clone() }));
            } else {
                problems.push(trf("{name} isn't at {path} any more", &[("name", &r.name), ("path", &r.path.display().to_string())]));
            }
        }
        problems.extend(self.restore_imagery(&file.imagery));
        for p in &file.photos {
            match p.as_str() {
                "Panoramax" => self.run_app_command("app.add_panoramax"),
                "Mapillary" => self.run_app_command("app.add_mapillary"),
                p => {
                    if let Some(dir) = p.strip_prefix("folder:") {
                        self.photos.add_folder(std::path::Path::new(dir), &self.ctx, false);
                    }
                }
            }
        }
        if file.notes {
            self.run_app_command("app.add_notes");
        }
        self.handle_events();
        let (lat, lon, scale) = file.view;
        self.set_view(lat, lon, scale);
        self.keep_view = true;
        let w = &file.windows;
        if let Some(v) = w.left {
            self.show_left = v;
        }
        if let Some(v) = w.right {
            self.show_right = v;
        }
        if let Some(t) = w.left_tab.as_deref().and_then(outliner::Tab::from_name) {
            self.outliner.tab = t;
        }
        if let Some(v) = &w.view3d {
            self.view3d.restore(v);
        }
        self.changesets.open = w.changesets;
        if w.review {
            self.review.open();
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let msg = i18n::trnf("Opened session {name} with {n} data layer", "Opened session {name} with {n} data layers", file.layers.len(), &[("name", &name)]);
        self.set_status(if problems.is_empty() { msg } else { format!("{msg} · ⚠ {}", problems.join(" · ")) });
        self.session_path = Some(path);
        self.note_session_saved();
        self.update_title();
    }

    fn remember_file(&mut self, path: &std::path::Path) {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        mapache_editor::config::remember_file(&mut self.settings.recent_files, &path, cache::now(), &self.editor.server.key());
        self.save_settings();
    }

    fn remember_download(&mut self, action: &str, params: &Value) {
        let Ok(Some(b)) = mapache_tools::bbox_param(params, "bbox") else { return };
        let (c, size) = (b.center(), mapache_core::measure::format_box(&b));
        let label = match action {
            "osm.download" => format!("{size} · {:.3}, {:.3}", c.lat(), c.lon()),
            "osm.download_query" => {
                let q = params.get("query").and_then(Value::as_str).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
                let q = if q.chars().count() > 40 { format!("{}…", q.chars().take(40).collect::<String>()) } else { q };
                format!("{q} · {size}")
            }
            _ => return,
        };
        let d = mapache_editor::config::RecentDownload { action: action.to_string(), params: params.clone(), label, at: cache::now(), server: self.editor.server.key() };
        mapache_editor::config::remember_download(&mut self.session_downloads, d.clone());
        mapache_editor::config::remember_download(&mut self.settings.recent_downloads, d);
        self.save_settings();
    }

    fn last_work(&self) -> mapache_editor::config::LastWork {
        let center = LatLon::from_en(self.map.center);
        let mut files: Vec<PathBuf> = Vec::new();
        if let Some(s) = &self.session_path {
            files.push(s.clone());
        } else {
            files.extend(self.editor.layers().iter().filter_map(|l| l.path.clone()));
            files.extend(self.editor.references().iter().map(|r| r.path.clone()));
        }
        let imagery = self
            .imagery
            .layers
            .iter()
            .filter_map(|l| serde_json::to_value(session::ImageryEntry { source: l.source.entry(&self.imagery.keys), name: l.name.clone(), visible: l.visible, opacity: l.opacity, offset: l.offset, offset_lat: l.offset_lat }).ok())
            .collect();
        let downloads = if self.session_path.is_some() { Vec::new() } else { self.session_downloads.clone() };
        mapache_editor::config::LastWork { files, downloads, imagery, view: Some((center.lat(), center.lon(), self.map.scale)), server: self.editor.server.key() }
    }

    fn resume(&mut self) {
        let key = self.editor.server.key();
        let Some(w) = self.settings.last_work.clone().filter(|w| mapache_editor::config::of_server(&w.server, &key)) else { return };
        if !w.imagery.is_empty() && !w.files.iter().any(|f| is_session(f)) {
            let entries: Vec<session::ImageryEntry> = w.imagery.iter().filter_map(|v| serde_json::from_value(v.clone()).ok()).collect();
            self.imagery.layers.clear();
            for p in self.restore_imagery(&entries) {
                self.warn(p);
            }
        }
        for f in &w.files {
            if f.exists() {
                self.open_file(f.clone());
            } else {
                self.warn(trf("{path} isn't there any more", &[("path", &f.display().to_string())]));
            }
        }
        for d in &w.downloads {
            self.run(ActionCall::new(&d.action, d.params.clone()));
        }
        if let Some((lat, lon, scale)) = w.view {
            self.set_view(lat, lon, scale);
            self.zoom_pending = false;
        }
    }

    fn restore_imagery(&mut self, entries: &[session::ImageryEntry]) -> Vec<String> {
        let mut problems = Vec::new();
        for e in entries {
            match imagery::Source::from_entry(&e.source, &self.imagery.keys) {
                Ok(src) => {
                    self.imagery.add(std::sync::Arc::new(src));
                    if let Some(l) = self.imagery.layers.last_mut() {
                        l.name = e.name.clone();
                        l.visible = e.visible;
                        l.opacity = e.opacity;
                        (l.offset, l.offset_lat) = (e.offset, e.offset_lat);
                    }
                }
                Err(err) => problems.push(err),
            }
        }
        problems
    }

    fn ask_updates(&mut self, ctx: &egui::Context) {
        if !updates::fresh(self.updates_asked, std::time::Instant::now()) && self.updates_rx.is_none() {
            self.updates_rx = Some(updates::ask(ctx.clone(), BETA));
        }
    }

    fn poll_updates(&mut self) {
        let Some(got) = self.updates_rx.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.updates_rx = None;
        if let Some(v) = got {
            self.updates_asked = Some(std::time::Instant::now());
            self.latest_version = Some(v);
        }
    }

    fn start_window(&mut self, ctx: &egui::Context) {
        if !self.start.open {
            return;
        }
        self.poll_updates();
        let server = self.editor.server.clone();
        let host = server.web.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string();
        let dev = (!server.is_real()).then(|| host.clone());
        let mode = (!server.on_earth()).then(|| (servers::label(&server), host));
        let key = server.key();
        let recent: Vec<_> = self.settings.recent_files.iter().filter(|r| mapache_editor::config::of_server(&r.server, &key)).cloned().collect();
        let downloads: Vec<_> = self.settings.recent_downloads.iter().filter(|r| mapache_editor::config::of_server(&r.server, &key)).cloned().collect();
        let last = self.settings.last_work.as_ref().filter(|w| mapache_editor::config::of_server(&w.server, &key));
        let st = start_ui::StartState {
            version: version_label(),
            new_version: self.new_version.clone(),
            available: self.latest_version.clone().filter(|v| updates::is_newer(v, env!("MAPACHE_VERSION"))),
            updates_off: !self.settings.check_updates,
            dev_server: dev,
            mode,
            recover: &mut self.recover,
            recent: &recent,
            downloads: &downloads,
            last,
            show_at_start: !self.settings.start_window_off,
        };
        let outs = self.start.ui(ctx, st);
        use start_ui::StartOut;
        for o in outs {
            match o {
                StartOut::Recover => self.apply_recovery("recover"),
                StartOut::Discard => self.apply_recovery("discard"),
                StartOut::Open(p) => self.open_file(p),
                StartOut::Forget(p) => {
                    self.settings.recent_files.retain(|r| !(r.path == p && mapache_editor::config::of_server(&r.server, &key)));
                    self.save_settings();
                }
                StartOut::ClearRecent => {
                    self.settings.recent_files.retain(|r| !mapache_editor::config::of_server(&r.server, &key));
                    self.save_settings();
                }
                StartOut::Download(d) => {
                    let area = mapache_tools::bbox_param(&d.params, "bbox").ok().flatten();
                    self.run(ActionCall::new(&d.action, d.params));
                    if let Some(b) = area {
                        self.map.zoom_to(b);
                        self.zoom_pending = false;
                    }
                }
                StartOut::Resume => self.resume(),
                StartOut::ShowAtStart(on) => {
                    self.settings.start_window_off = !on;
                    self.save_settings();
                }
                StartOut::Settings(section) => self.settings_win.show_section(section),
                StartOut::Url(u) => ctx.open_url(egui::OpenUrl::new_tab(u)),
                StartOut::App(id) => {
                    if id == "app.download_area" {
                        self.start.open = false;
                    }
                    self.run_app_command(id);
                }
            }
        }
    }

    fn reset_app_session(&mut self) {
        self.session_path = None;
        self.session_saved.clear();
        self.session_downloads.clear();
        self.update_title();
        self.open_queue.clear();
        self.autosave.clear_own();
        let old = std::mem::take(&mut self.props);
        self.props.favorites = old.favorites;
        self.props.recent = old.recent;
        self.props.hints = old.hints;
        self.review = Default::default();
        self.history_win = Default::default();
        self.wiki = Default::default();
        self.query_win = Default::default();
        self.object_win = Default::default();
        self.notes = Default::default();
        let token = std::mem::take(&mut self.photos.mapillary_token);
        self.photos = Default::default();
        self.photos.mapillary_token = token;
        self.imagery = imagery::Imagery::new(self.ctx.clone());
        self.imagery.keys = self.settings.imagery_keys.clone();
        self.imagery.custom = self.settings.custom_imagery.clone();
        self.imagery.saved_offsets = self.settings.saved_offsets.clone();
        self.add_start_imagery();
        self.preview = None;
        self.last_tool = None;
        self.remote_after = None;
        self.zoom_target = None;
        self.keep_view = false;
        self.far_drag_asking = None;
        self.merge_asking = None;
        self.start_layer_due = true;
        self.set_status(tr("New session").into());
    }

    fn add_start_layer(&mut self) {
        self.start_layer = None;
        if self.settings.start_layer_off || !self.editor.layers().is_empty() || !self.open_queue.is_empty() {
            return;
        }
        if self.editor.run(&ActionCall::new("file.new", json!({ "name": tr("New layer") }))).is_ok() {
            self.start_layer = self.editor.layer().map(|l| l.uid);
        }
    }

    fn drop_start_layer(&mut self) {
        let Some(uid) = self.start_layer else { return };
        let layers = self.editor.layers();
        let Some(i) = layers.iter().position(|l| l.uid == uid) else {
            self.start_layer = None;
            return;
        };
        let ds = &layers[i].ds;
        if ds.node_count() + ds.way_count() + ds.relation_count() > 0 {
            self.start_layer = None;
        } else if layers.len() > 1 {
            self.start_layer = None;
            let _ = self.editor.run(&ActionCall::new("layer.close", json!({ "index": i })));
        }
    }

    fn set_module(&mut self, id: String, on: bool) {
        match self.editor.set_module_enabled(&id, on) {
            Ok(()) => {
                self.settings.disabled_modules.retain(|d| *d != id);
                self.settings.enabled_modules.retain(|d| *d != id);
                if on {
                    self.settings.enabled_modules.push(id);
                } else {
                    self.settings.disabled_modules.push(id);
                }
                self.save_settings();
                imagery::set_from_modules(&self.editor.module_imagery());
                let before = self.editor.server.clone();
                self.editor.use_server(&self.settings);
                if self.editor.server != before {
                    self.sync_account();
                    self.download_from = None;
                    self.server_background();
                }
                self.keys = keymap::Keymap::new(&self.editor, self.settings.keymap.clone(), &self.settings.keymap_preset);
                self.apply_keys();
            }
            Err(e) => self.warn(e),
        }
    }

    fn changes_mode(&self, key: &str) -> bool {
        mapache_io::osm_auth::Server::from_key(key).is_some_and(|s| !mapache_io::osm_auth::same_world(&s.web, &self.editor.server.web))
    }

    fn mode_guard(&mut self, ctx: &egui::Context) {
        let Some(m) = self.mode_change.clone() else { return };
        let Some(to) = mapache_io::osm_auth::Server::from_key(&m.to) else {
            self.mode_change = None;
            return;
        };
        if !m.confirmed {
            let entering = !to.on_earth();
            let name = servers::label(&to);
            let (title, yes) = if entering {
                (trf("Activate {map} mode?", &[("map", &name)]), trf("Activate {map} mode", &[("map", &name)]))
            } else {
                (tr("Back to normal mode?").to_string(), tr("Back to normal mode").to_string())
            };
            let warning = to.info().warning;
            let choice = theme::confirm(ctx, "mode_change", "globe", &title, &yes, false, |ui| {
                ui.spacing_mut().item_spacing.y = theme::space::M;
                let line = |ui: &mut egui::Ui, mark: RichText, text: RichText| {
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::space::S;
                        ui.label(mark);
                        ui.add(egui::Label::new(text).wrap());
                    });
                };
                let item = |ui: &mut egui::Ui, text: String| line(ui, RichText::new("•"), RichText::new(text));
                if entering {
                    item(ui, trf("Mapache will use {map} for downloads, uploads, notes and search.", &[("map", &name)]));
                } else {
                    item(ui, trf("Mapache will use {map} again.", &[("map", &name)]));
                }
                item(ui, tr("A new session will open.").to_string());
                if entering && let Some(w) = &warning {
                    let ink = theme::warning(ui);
                    line(ui, RichText::new(icons::icon("triangle-alert")).color(ink), RichText::new(tr(w)).color(ink));
                }
                ui.add_space(theme::space::S);
            });
            match choice {
                Some(true) => self.mode_change.as_mut().unwrap().confirmed = true,
                Some(false) => self.mode_change = None,
                None => {}
            }
            return;
        }
        let names = self.unsaved_layers();
        if !names.is_empty() {
            let Some(choice) = leave_ui::ask(ctx, leave_ui::Leaving::NewSession, &names, self.saving_asks_where()) else { return };
            if !self.leave(choice) {
                self.mode_change = None;
                return;
            }
        }
        self.mode_change = None;
        self.change_mode(m, &to, ctx);
    }

    fn link_choice_guard(&mut self, ctx: &egui::Context) {
        if self.link_choice.is_none() {
            return;
        }
        let maps: Vec<mapache_io::osm_auth::Server> = std::iter::once(mapache_io::osm_auth::Server::live())
            .chain(mapache_io::osm_auth::Server::known().into_iter().filter(|s| s.world() != mapache_io::osm_auth::OSM_WORLD))
            .collect();
        let mut picked: Option<Option<String>> = None;
        let modal = theme::modal(ctx, "link_choice", |ui| {
            ui.set_width(theme::ROW * 17.5);
            theme::dialog_title(ui, "link", tr("Which map is this link for?"));
            ui.label(tr("The site that sent it didn't say."));
            if theme::dialog_buttons(
                ui,
                |ui| ui.button(tr("Cancel")).clicked(),
                |ui| {
                    for s in &maps {
                        if ui.button(icons::with(servers::icon(s), &servers::label(s))).clicked() {
                            picked = Some(Some(s.key()));
                        }
                    }
                },
            ) {
                picked = Some(None);
            }
        });
        let picked = picked.or_else(|| modal.should_close().then_some(None));
        if let Some(choice) = picked
            && let Some(c) = self.link_choice.take()
            && let Some(key) = choice
        {
            self.remote_command(c.with_server(&key), ctx);
        }
    }

    fn change_mode(&mut self, m: ModeChange, to: &mapache_io::osm_auth::Server, ctx: &egui::Context) {
        self.settings.server = m.to;
        self.editor.use_server(&self.settings);
        self.sync_account();
        self.download_from = None;
        self.run(ActionCall::new("session.reset", json!({ "force": true })));
        if let Some(id) = m.then_off {
            self.set_module(id, false);
        }
        self.save_settings();
        let name = servers::label(to);
        if to.on_earth() {
            self.set_status(trf("Normal mode: {map}", &[("map", &name)]));
        } else {
            self.set_status(trf("{map} mode", &[("map", &name)]));
        }
        if let Some(link) = m.then_link {
            self.remote_command(link, ctx);
        }
    }

    fn merge_guard(&mut self, ctx: &egui::Context) {
        if self.merge_asking.as_ref().is_some_and(|(uid, ..)| self.editor.layer().map(|l| l.uid) != Some(*uid)) {
            self.merge_asking = None;
        }
        let Some((_, call, report)) = &self.merge_asking else { return };
        let choice = theme::confirm(ctx, "merge_into", "merge", tr("Merge anyway?"), tr("Merge"), false, |ui| {
            if !report.collisions.is_empty() {
                ui.add_space(theme::space::S);
                ui.label(theme::strong(tr("Values that change"), theme::size::BODY));
                crate::ui::FormGrid::new("merge_collisions").tight().show(ui, |ui| {
                    for (k, now, new) in &report.collisions {
                        ui.monospace(k);
                        ui.label(format!("{now} → {new}"));
                        ui.end_row();
                    }
                });
            }
            if let Some((a, b)) = &report.kind {
                ui.add_space(theme::space::S);
                ui.label(theme::strong(tr("Another type"), theme::size::BODY));
                ui.label(trf("{from} becomes {to}", &[("from", a), ("to", b)]));
            }
            if !report.issues.is_empty() {
                ui.add_space(theme::space::S);
                ui.label(theme::strong(tr("New issues"), theme::size::BODY));
                for (m, d) in &report.issues {
                    ui.label(format!("• {}", tr_msg(m)));
                    if !d.is_empty() {
                        ui.label(theme::hint(tr_msg(d)));
                    }
                }
            }
        });
        match choice {
            Some(true) => {
                let mut call = call.clone();
                call.params["force"] = json!(true);
                self.merge_asking = None;
                self.run(call);
            }
            Some(false) => self.merge_asking = None,
            None => {}
        }
    }

    fn far_drag_guard(&mut self, ctx: &egui::Context) {
        if self.far_drag_asking.as_ref().is_some_and(|(uid, ..)| self.editor.layer().map(|l| l.uid) != Some(*uid)) {
            self.far_drag_asking = None;
        }
        let Some((_, call, meters)) = &self.far_drag_asking else { return };
        let title = trf("Move it {distance}?", &[("distance", &mapache_core::measure::format_length(*meters))]);
        let choice = theme::confirm(ctx, "far_drag", "move", &title, tr("Move"), false, |ui| {
            ui.label(tr("That is farther than a drag usually goes: the pointer may have grabbed it instead of the map."));
        });
        match choice {
            Some(true) => {
                let call = call.clone();
                self.far_drag_asking = None;
                self.run(call);
            }
            Some(false) => self.far_drag_asking = None,
            None => {}
        }
    }

    fn reset_guard(&mut self, ctx: &egui::Context) {
        if !self.reset_asking {
            return;
        }
        let names = self.unsaved_layers();
        if !names.is_empty() {
            let Some(choice) = leave_ui::ask(ctx, leave_ui::Leaving::NewSession, &names, self.saving_asks_where()) else { return };
            self.reset_asking = false;
            if self.leave(choice) {
                self.run(ActionCall::new("session.reset", json!({ "force": true })));
            }
            return;
        }
        let choice = theme::confirm(ctx, "reset_session", "rotate-ccw", tr("Start a new session?"), tr("Start over"), false, |ui| {
            ui.label(tr("Every layer closes (data, reference, photos and notes) and the map starts empty. Nothing unsaved is lost."));
        });
        match choice {
            Some(true) => {
                self.reset_asking = false;
                self.run(ActionCall::new("session.reset", json!({ "force": true })));
            }
            Some(false) => self.reset_asking = false,
            None => {}
        }
    }

    fn upload_quit_guard(&mut self, ctx: &egui::Context) -> bool {
        if self.quit_after_upload && !self.uploading() {
            self.quit_after_upload = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return false;
        }
        if !self.uploading() {
            return false;
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quit_after_upload = true;
        }
        if self.quit_after_upload {
            let mut stay = false;
            theme::modal(ctx, "quit-upload", |ui| {
                ui.set_width(crate::ui::width::MODAL_SM);
                theme::dialog_title(ui, "hourglass", tr("Quitting when the upload ends"));
                ui.label(tr("Stopping an upload halfway can leave the server with part of it while this layer doesn't know, and the next upload would create those objects again."));
                ui.add_space(theme::space::L);
                if ui.button(tr("Keep Mapache open")).clicked() {
                    stay = true;
                }
            });
            if stay {
                self.quit_after_upload = false;
            }
        }
        true
    }

    fn quit_guard(&mut self, ctx: &egui::Context) {
        if self.upload_quit_guard(ctx) {
            return;
        }
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit_confirmed && self.debug.screenshot.is_none() && self.debug.shots.is_empty() && !debug::unattended() && !self.unsaved_layers().is_empty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.quit_asking = true;
        }
        if !self.quit_asking {
            return;
        }
        let names = self.unsaved_layers();
        let Some(choice) = leave_ui::ask(ctx, leave_ui::Leaving::Quit, &names, self.saving_asks_where()) else { return };
        self.quit_asking = false;
        if self.leave(choice) {
            self.quit_confirmed = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn leave(&mut self, choice: leave_ui::Leave) -> bool {
        use leave_ui::Leave;
        match choice {
            Leave::Save => self.save_unsaved(),
            Leave::SaveSession => {
                let Some(p) = self.ask_session_path() else { return false };
                self.save_session(p.clone());
                self.session_path.as_ref() == Some(&p)
            }
            Leave::Review => {
                self.run_app_command("app.review");
                false
            }
            Leave::Discard => true,
            Leave::Cancel => false,
        }
    }

    fn saving_asks_where(&self) -> bool {
        self.editor.layers().iter().any(|l| l.has_unsaved_edits() && !l.path.as_ref().is_some_and(|p| mapache_io::is_osm_xml(p)))
    }

    fn save_unsaved(&mut self) -> bool {
        let active = self.editor.active_index();
        let todo: Vec<usize> = self.editor.layers().iter().enumerate().filter(|(_, l)| l.has_unsaved_edits()).map(|(i, _)| i).collect();
        let mut all = true;
        for i in todo {
            self.run(ActionCall::new("layer.activate", json!({ "index": i })));
            let Some(l) = self.editor.layer() else { continue };
            let path = match &l.path {
                Some(p) if mapache_io::is_osm_xml(p) => Some(p.clone()),
                _ => {
                    let base = mapache_io::base_name(&l.name);
                    crate::file_dialog::FileDialog::new().set_title(trf("Save {name}", &[("name", &l.name)])).add_filter("OSM XML", &["osm"]).set_file_name(format!("{base}.osm")).save_file()
                }
            };
            let Some(path) = path else {
                all = false;
                break;
            };
            self.run(ActionCall::new("file.save", json!({ "path": path })));
            if path.exists() {
                self.remember_file(&path);
            }
            if self.editor.layer().is_some_and(|l| l.has_unsaved_edits()) {
                all = false;
                break;
            }
        }
        if let Some(i) = active {
            self.run(ActionCall::new("layer.activate", json!({ "index": i })));
        }
        all
    }

    fn recovery_dialog(&mut self, ctx: &egui::Context) {
        if self.recover.is_empty() || self.start.open {
            return;
        }
        let mut choice = None;
        let shown = theme::modal(ctx, "recover", |ui| {
            ui.set_width(460.0);
            theme::dialog_title(ui, "life-buoy", tr("Recover unsaved edits?"));
            ui.label(RichText::new(tr("Mapache closed without saving these layers. Their last autosave can be reopened.")).weak());
            ui.add_space(theme::space::M);
            for (f, on) in &mut self.recover {
                let source = f.meta.source.as_ref().and_then(|p| p.file_name()).map(|n| trf(" · from {file}", &[("file", &n.to_string_lossy())])).unwrap_or_default();
                ui.checkbox(on, i18n::trnf("{name} — {n} change, {ago}{source}", "{name} — {n} changes, {ago}{source}", f.meta.changes, &[("name", &f.meta.name), ("ago", &autosave::ago(f.meta.saved)), ("source", &source)]));
            }
            let any = self.recover.iter().any(|(_, on)| *on);
            if theme::dialog_buttons(
                ui,
                |ui| ui.button(tr("Not now")).on_hover_text(tr("Ask again next time")).clicked(),
                |ui| {
                    if crate::ui::primary_button_if(ui, any, icons::with("rotate-ccw", tr("Recover"))).clicked() {
                        choice = Some("recover");
                    }
                    if crate::ui::destructive_button_if(ui, any, icons::with("trash-2", tr("Discard"))).on_hover_text(tr("Delete the selected autosaves for good")).clicked() {
                        choice = Some("discard");
                    }
                },
            ) {
                choice = Some("later");
            }
        });
        if choice.is_none() && shown.should_close() {
            choice = Some("later");
        }
        if std::env::var_os("MAPACHE_AUTO_RECOVER").is_some() {
            choice = Some("recover");
        }
        if let Some(c) = choice {
            self.apply_recovery(c);
        }
    }

    fn apply_recovery(&mut self, choice: &str) {
        match Some(choice) {
            Some("recover") => {
                for (f, on) in std::mem::take(&mut self.recover) {
                    if on {
                        self.queue_job(Job::Recover(f));
                    }
                }
            }
            Some("discard") => {
                self.recover.retain(|(f, on)| {
                    if *on {
                        autosave::discard(f);
                    }
                    !*on
                });
            }
            Some(_) => self.recover.clear(),
            None => {}
        }
    }
}

impl eframe::App for App {
    fn persist_egui_memory(&self) -> bool {
        !debug::unattended()
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw: &mut egui::RawInput) {
        self.tabs.extend(raw.events.extract_if(.., |e| matches!(e, egui::Event::Key { key: egui::Key::Tab, .. })));
    }

    fn on_exit(&mut self) {
        if !debug::unattended() {
            self.settings.last_work = Some(self.last_work());
            self.save_settings();
        }
        if self.view3d.window_rect != self.settings.view3d_window_rect && !debug::unattended() {
            self.settings.view3d_window_rect = self.view3d.window_rect;
            self.save_settings();
        }
        if debug::unattended() || ((self.quit_confirmed || self.unsaved_layers().is_empty()) && !self.uploading()) {
            self.autosave.clear_own();
        } else if let Some(e) = self.autosave.flush(&self.editor) {
            eprintln!("autosave at exit: {e}");
        }
        graphics::works();
        log::closed();
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        graphics::frame_drawn(&ctx);
        if !self.tabs.is_empty() {
            let tabs = std::mem::take(&mut self.tabs);
            ctx.input_mut(|i| i.events.extend(tabs));
        }
        let mut calls: Vec<ActionCall> = Vec::new();
        let mut app_cmds: Vec<&'static str> = Vec::new();
        let focused = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::WindowFocused(true))));
        if (focused || !self.tag_clipboard_read) && !debug::unattended() {
            self.read_tag_clipboard();
        }
        if self.settings_unsaved && !ctx.input(|i| i.pointer.any_down()) {
            self.settings_unsaved = false;
            self.save_settings();
        }
        if let Some(values) = theme::take_prefs() {
            self.settings.panel_prefs = values;
            self.settings_unsaved = true;
        }
        if let Some(open) = theme::take_folds() {
            self.settings.open_sections = open;
            self.save_settings();
        }
        #[cfg(target_os = "macos")]
        {
            if macos_open::take_quit() {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            for path in macos_open::take() {
                self.open_file(path);
            }
        }
        let remote_cmds = self.remote.as_ref().map(|r| r.take()).unwrap_or_default();
        for c in remote_cmds {
            if c.needs_consent().is_some() {
                self.remote_pending.push(c);
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            } else {
                self.remote_command(c, &ctx);
            }
        }
        self.remote_consent(&ctx);
        self.agents_frame(&ctx);

        let loading = self.fetching_any() || self.outliner.analysis.busy() || self.agent_wait();
        if self.start_layer_due && self.editor.layers().is_empty() {
            self.start_layer_due = false;
            self.add_start_layer();
        }
        self.drop_start_layer();
        for c in self.debug.later() {
            self.run(c);
        }
        if self.debug.tick(loading) {
            let actions = std::mem::take(&mut self.debug.actions);
            let framed = actions.iter().any(|c| c.action == "view.fit");
            for c in actions {
                self.run(c);
            }
            if let Some((lat, lon, scale)) = self.debug.view {
                self.set_view(lat, lon, scale);
            } else if !self.editor.selection().is_empty() && !framed {
                self.zoom_to_selection();
                self.zoom_pending = false;
            }
            if let Some(q) = self.debug.palette.take() {
                self.palette.open_with(&q);
            }
            if let Some(rows) = self.debug.members_pick.take()
                && let (Some(l), [Prim::Relation(_)]) = (self.editor.layer(), self.editor.selection())
            {
                self.props.pick_members(self.editor.selection()[0], l.ds.generation(), &rows);
            }
            if std::mem::take(&mut self.debug.members_mode)
                && let [rel @ Prim::Relation(_)] = self.editor.selection()
            {
                self.props.edit_members_on_map(*rel);
            }
            if let Some((way, dir, i)) = self.debug.lane_pick.take() {
                lanes_ui::set_picked(ui.ctx(), &way, Some((dir, i)));
            }
            if let Some([a, b, c, d]) = self.debug.area {
                let (p, q) = (mapache_core::geo::project(a, b), mapache_core::geo::project(c, d));
                self.map.pending_area = Some((p, q));
            }
            match self.debug.tab.as_deref() {
                Some("issues") => self.outliner.tab = outliner::Tab::Issues,
                Some("history") => self.outliner.tab = outliner::Tab::History,
                Some("changes") => self.outliner.tab = outliner::Tab::Changes,
                Some("layers") => self.outliner.tab = outliner::Tab::Layers,
                Some("review") => self.run_app_command("app.review"),
                Some("changesets") => self.changesets.open = true,
                Some("log") => self.log_window.open = true,
                Some("agents") => self.settings_win.show_section("automation"),
                Some("imagery-offsets") => self.debug.offsets_pending = true,
                Some("view") => self.outliner.tab = outliner::Tab::View,
                Some("analysis" | "ontologies") => self.outliner.tab = outliner::Tab::Analysis,
                Some("imagery") => self.imagery.browser.open = true,
                Some("photos") => {
                    self.photos.add(photos::Source::Panoramax);
                    self.photos.add(photos::Source::Mapillary);
                }
                Some("notes") => {
                    self.notes.added = true;
                    self.notes.enabled = true;
                }
                Some("object-history") => self.run_app_command("app.history"),
                Some("change-type") => {
                    self.props.open_type_search(&self.editor);
                    if let Ok(q) = std::env::var("MAPACHE_TYPE_SEARCH") {
                        self.props.search = Some(q);
                    }
                }
                Some("imagery-address") => self.imagery.address.open = true,
                Some("query-help") => self.run_app_command("app.query_help"),
                Some("quit") => self.quit_asking = true,
                Some("download-objects") => {
                    self.object_win.show(std::env::var("MAPACHE_OBJECTS").ok().as_deref());
                    self.object_win.press = std::env::var_os("MAPACHE_OBJECTS_RUN").is_some();
                }
                Some("query") => {
                    self.query_win.show();
                    if let Ok(q) = std::env::var("MAPACHE_QUERY") {
                        match std::env::var("MAPACHE_QUERY_ERROR") {
                            Ok(e) => self.query_win.show_failed(&q, &e),
                            Err(_) => self.query_win.text = q,
                        }
                    }
                }
                Some(t) if t.starts_with("settings") => self.settings_win.show_section(t.trim_start_matches("settings").trim_start_matches(':')),
                _ => {}
            }
            if let Some(i) = self.debug.imagery {
                if let Some(src) = self.imagery.offered().get(i) {
                    self.imagery.add(src.clone());
                }
                self.outliner.tab = outliner::Tab::Layers;
            }
        }
        let busy = self.busy();
        self.debug.maybe_screenshot(&ctx, busy);
        if let Some((lat, lon, scale)) = self.debug.next_shot(&ctx, busy || self.map.lanes_left > 0, self.map.rect) {
            self.set_view(lat, lon, scale);
        }
        if let Some(t) = &self.debug.hover_tool {
            self.hovered_tool = Some(t.clone());
        }

        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for p in dropped {
            self.open_file(p);
        }
        self.poll_loading();
        if !self.remote_imagery.is_empty() {
            self.poll_remote_imagery(&ctx);
        }
        self.poll_brands(&ctx);
        self.poll_pack_install();
        self.follow_pack_files(&ctx);
        self.keep_default_packs(&ctx);
        self.poll_wikidata_facts();
        self.map.loading = self.loading.is_some();
        self.refresh_upload(&ctx);
        #[cfg(target_os = "macos")]
        {
            for id in self.native_menu.poll() {
                if debug::menu_log() {
                    eprintln!(
                        "menu: {id} picked up (can run: {}, palette open: {}, asking to reset: {}, loading: {}, uploading: {}, keyboard in a field: {})",
                        self.can_run(&id),
                        self.palette.open,
                        self.reset_asking,
                        self.loading.as_ref().map_or("no".to_string(), |l| l.name.clone()),
                        self.uploading(),
                        ctx.egui_wants_keyboard_input()
                    );
                }
                if self.settings_win.captured_from_menu(&mut self.keys, &id) {
                    self.apply_keys();
                } else {
                    self.dispatch(&id);
                    if debug::menu_log() {
                        eprintln!("menu: {id} done (palette open: {}, asking to reset: {})", self.palette.open, self.reset_asking);
                    }
                }
            }
            let states: rustc_hash::FxHashMap<&str, bool> = self
                .menus
                .iter()
                .flat_map(|m| &m.entries)
                .filter_map(|e| if let menus::Entry::Item { id, .. } = e { Some(id.as_str()) } else { None })
                .map(|id| (id, self.can_run(id)))
                .collect();
            self.native_menu.sync_enabled(|id| states.get(id).is_none_or(|on| *on));
            self.native_menu.sync_checked(|id| self.toggle_state(id));
        }
        ui::escape_on_top(&ctx, !self.palette.open && !self.settings_win.capturing());
        self.handle_keys(&ctx);
        self.update_preview();
        let mut hovered_tool: Option<String> = None;

        let mut menu_click: Option<String> = None;
        let top_panel = egui::Panel::top("top").frame(theme::panel_frame(ui.style()).inner_margin(egui::Margin::symmetric(theme::MARGIN as i8, theme::space::S as i8))).show(ui, |ui| {
            if !cfg!(target_os = "macos") {
                menu_click = menus::egui_bar(ui, &self.menus, |id| self.can_run(id), |id| self.toggle_state(id));
            }
            ui.horizontal(|ui| {
                let key_tip = keymap::with_key;
                let tool_button = |ui: &mut egui::Ui, icon: &str, tip: &str, enabled: bool| {
                    let b = theme::toolbar_button(icon);
                    ui.add_enabled(enabled, b).on_hover_text(tip).on_disabled_hover_text(tip).clicked()
                };
                ui.spacing_mut().item_spacing.x = 4.0;
                let group = theme::bar_line;
                if tool_button(ui, "folder-open", &key_tip(tr("Open…"), "app.open_dialog"), true) {
                    app_cmds.push("app.open_dialog");
                }
                if tool_button(ui, "save", &key_tip(tr("Save"), "app.save"), self.editor.layer().is_some()) {
                    app_cmds.push("app.save");
                }
                group(ui);
                if tool_button(ui, "cloud-download", &key_tip(tr("Download Area…"), "app.download_area"), true) {
                    app_cmds.push("app.download_area");
                }
                if tool_button(ui, "cloud-upload", &key_tip(tr("Review & Upload Changes…"), "app.review"), self.has_upload() || self.review.open) {
                    app_cmds.push(if self.review.open { "app.review_close" } else { "app.review" });
                }
                group(ui);
                let drawing = self.map.takes_back_drawn();
                if tool_button(ui, "undo-2", &key_tip(tr("Undo"), "edit.undo"), drawing || self.editor.check("edit.undo").is_ok()) {
                    if drawing {
                        self.map.take_back_drawn();
                    } else {
                        calls.push(ActionCall::new("edit.undo", Value::Null));
                    }
                }
                if tool_button(ui, "redo-2", &key_tip(tr("Redo"), "edit.redo"), !drawing && self.editor.check("edit.redo").is_ok()) {
                    calls.push(ActionCall::new("edit.redo", Value::Null));
                }
                let shapes_on = self.editor.modules().any(|(m, on)| on && m.id == "shapes");
                if self.editor.has_3d() || shapes_on {
                    group(ui);
                }
                if !self.editor.has_3d() {
                    self.view3d.open = false;
                }
                let open3d = self.view3d.open;
                if self.editor.has_3d() {
                    let tip = key_tip(tr("3D view around the selection (or the map's middle)"), "app.buildings_3d");
                    let b = theme::toolbar_toggle("box", open3d);
                    if ui.add(b).on_hover_text(&tip).clicked() {
                        if open3d {
                            self.view3d.open = false;
                        } else {
                            app_cmds.push("app.buildings_3d");
                        }
                    }
                }
                if shapes_on {
                    let open = self.shapes_win.open;
                    let to_edit = self.has_shape_areas() && !(open && *self.shapes_win.sources() == *self.shape_areas());
                    let tip = if to_edit { tr("Edit the selection precisely") } else { tr("Precision shapes") };
                    let b = theme::toolbar_toggle("drafting-compass", open);
                    if ui.add(b).on_hover_text(tip).clicked() {
                        if to_edit {
                            calls.push(ActionCall::new("shapes.edit", json!({ "ids": *self.shape_areas() })));
                        } else if open {
                            self.shapes_win.close();
                        } else {
                            calls.push(ActionCall::new("shapes.editor", json!({})));
                        }
                    }
                }
                if self.notes.added && self.notes.enabled {
                    group(ui);
                    let placing = self.map.placing_note;
                    let b = theme::toolbar_toggle("message-square-plus", placing);
                    if ui.add(b).on_hover_text(key_tip(tr("New note"), "app.new_note")).clicked() {
                        if placing {
                            self.map.placing_note = false;
                        } else {
                            app_cmds.push("app.new_note");
                        }
                    }
                }
                let bar_w = 340.0_f32.min(ui.available_width() - 80.0).max(160.0);
                let row = ui.max_rect();
                let left = (row.center().x - bar_w / 2.0).max(ui.cursor().left() + theme::space::M);
                ui.add_space(left - ui.cursor().left());
                let search = ui.add(
                    egui::Button::new(RichText::new(icons::with("search", &trf("Search actions, presets, tags…   {keys}", &[("keys", &keymap::shown("ui.palette", "Cmd+K"))]))).weak())
                        .min_size(Vec2::new(bar_w, 28.0)),
                );
                if search.clicked() {
                    self.palette.toggle();
                }
                let mode = (!self.editor.server.on_earth()).then(|| servers::label(&self.editor.server));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let toggle = |ui: &mut egui::Ui, left: bool, tip: &str, on: bool| {
                        let r = ui.add(egui::Button::new("").min_size(Vec2::new(28.0, 28.0))).on_hover_text(tip);
                        let ink = ui.visuals().widgets.style(&r).fg_stroke.color;
                        let frame = egui::Rect::from_center_size(r.rect.center(), Vec2::new(16.0, 14.0));
                        let split = if left { frame.left() + 5.5 } else { frame.right() - 5.5 };
                        let p = ui.painter();
                        if on {
                            let part = if left { egui::Rect::from_x_y_ranges(frame.left()..=split, frame.y_range()) } else { egui::Rect::from_x_y_ranges(split..=frame.right(), frame.y_range()) };
                            let radius = if left { egui::CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 } } else { egui::CornerRadius { nw: 0, sw: 0, ne: 3, se: 3 } };
                            p.rect_filled(part, radius, crate::ui::indicator(ui));
                        }
                        p.rect_stroke(frame, 3.0, egui::Stroke::new(1.5, ink), egui::StrokeKind::Middle);
                        p.line_segment([egui::pos2(split, frame.top()), egui::pos2(split, frame.bottom())], egui::Stroke::new(1.5, ink));
                        r.clicked()
                    };
                    if toggle(ui, false, &key_tip(tr("Right Panel"), "ui.toggle_right"), self.show_right) {
                        app_cmds.push("ui.toggle_right");
                    }
                    if toggle(ui, true, &key_tip(tr("Left Panel"), "ui.toggle_left"), self.show_left) {
                        app_cmds.push("ui.toggle_left");
                    }
                    if let Some(name) = &mode {
                        ui.add_space(theme::space::M);
                        theme::warning_pill(ui, icons::with("map", &trf("{map} mode", &[("map", name)])))
                            .on_hover_text(tr("Data, imagery and links of this map only; what is made for real places is off. Settings → Services goes back to normal mode."));
                    }
                });
            });
        });
        if let Some(id) = menu_click {
            self.dispatch(&id);
        }

        let mut open_log = false;
        self.room_top = top_panel.response.rect.bottom();
        let status_panel = egui::Panel::bottom("status").frame(theme::panel_frame(ui.style()).inner_margin(egui::Margin::symmetric(theme::MARGIN as i8, theme::space::XS as i8))).show(ui, |ui| {
            let row = ui.available_rect_before_wrap();
            let bar = egui::Rect::from_min_size(row.min, egui::vec2(row.width(), ui.spacing().interact_size.y));
            ui.allocate_rect(bar, egui::Sense::hover());
            let gap = 2.0 * theme::space::M;
            let line = |ui: &egui::Ui, x: f32| ui.painter().vline(x, bar.y_range().shrink(theme::space::XS), ui.visuals().widgets.noninteractive.bg_stroke);
            let log_rect = egui::Rect::from_min_size(bar.min, egui::vec2(bar.height(), bar.height()));
            open_log = ui.put(log_rect, egui::Button::new(icons::icon("logs")).frame(false)).on_hover_text(tr("Log")).clicked();
            let recent_rect = log_rect.translate(egui::vec2(log_rect.width(), 0.0));
            calls.extend(self.recent.ui(ui, recent_rect, &self.editor));
            let start = recent_rect.right() + theme::space::S;
            let right = ui
                .scope_builder(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                    let mut cut = None;
                    for (conn, client) in self.agents.as_ref().map(agent::Agents::connected).unwrap_or_default() {
                        if ui.button(tr("Disconnect")).on_hover_text(tr("Stop this AI agent (its edits stay, and can be undone)")).clicked() {
                            cut = Some(conn);
                        }
                        ui.label(RichText::new(icons::with("bot", &trf("{client} connected", &[("client", &client)]))).color(ui.visuals().strong_text_color()));
                        ui.separator();
                    }
                    if let (Some(conn), Some(a)) = (cut, self.agents.as_mut()) {
                        a.disconnect(conn);
                    }
                    if self.map.preparing > 0 {
                        ui.label(i18n::trn("Preparing map… {n} chunk", "Preparing map… {n} chunks", self.map.preparing));
                        ui.separator();
                    }
                    let layer = self.editor.layer();
                    let (&(n, w, r), wait) = self.counts.get(layer.map(|l| (l.uid, l.ds.generation())), Instant::now(), throttle::EVERY, || layer.map_or((0, 0, 0), |l| l.ds.live_counts()));
                    if let Some(wait) = wait {
                        ui.ctx().request_repaint_after(wait);
                    }
                    ui.label(format!("{} · {} · {}", trn("{n} node", "{n} nodes", n), trn("{n} way", "{n} ways", w), trn("{n} relation", "{n} relations", r)));
                    if self.timing {
                        ui.separator();
                        ui.monospace(format!("{:.1} ms", self.map.frame_ms));
                        ui.separator();
                        ui.monospace(format!("{:.2} m/pt", self.map.scale));
                    }
                    if let Some(ll) = self.map.hover_ll {
                        ui.separator();
                        ui.monospace(format!("{:.6}, {:.6}", ll.lat(), ll.lon()));
                    }
                })
                .response
                .rect;
            let mut left_end = right.left() - gap;
            let strong = ui.visuals().strong_text_color();
            let middle: Option<RichText> = self.editor.layer().and_then(|l| {
                let hovered = self.map.hover_ll.and(self.map.hover).map(|h| h.prim()).filter(|&p| l.ds.is_live(p));
                match (hovered, l.selection()) {
                    (Some(p), _) | (None, &[p]) if l.ds.is_live(p) => Some(RichText::new(view3d::pointed_name(&l.ds, p)).color(strong)),
                    (None, sel) if sel.len() > 1 => Some(RichText::new(i18n::trn("{n} selected", "{n} selected", sel.len()))),
                    _ => None,
                }
            });
            let fresh = self.status.1.elapsed().as_secs_f32() < 4.0;
            let shown = !self.status.0.is_empty() && status_shown(&self.status.0, self.status.2, self.selection_version());
            let help: Option<RichText> = shown.then(|| RichText::new(&self.status.0).color(if fresh { strong } else { ui.visuals().weak_text_color() }));
            let status = help.is_some();
            if let Some(text) = middle {
                let font = egui::TextStyle::Body.resolve(ui.style());
                let w = ui.painter().layout_no_wrap(text.text().to_string(), font, strong).size().x;
                let x1 = (bar.center().x + w / 2.0).min(right.left() - gap);
                let x0 = (x1 - w).max(start + if status { bar.width() / 4.0 } else { 0.0 });
                if x1 > x0 + gap {
                    let rect = egui::Rect::from_x_y_ranges(x0..=x1, bar.y_range());
                    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| ui.add(egui::Label::new(text).truncate()));
                    if right.width() > 0.0 {
                        line(ui, x1 + gap / 2.0);
                    }
                    left_end = x0 - gap;
                }
            }
            if let Some(text) = help {
                if left_end < right.left() - gap || right.width() > 0.0 {
                    line(ui, left_end + gap / 2.0);
                }
                let rect = egui::Rect::from_x_y_ranges(start..=left_end.max(start), bar.y_range());
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| ui.add(egui::Label::new(text).truncate()));
            }
        });
        self.room_bottom = status_panel.response.rect.top();
        if open_log {
            self.log_window.open = !self.log_window.open;
        }

        if !self.review.open {
            self.map.change_overlay = None;
        } else if self.review.refresh(&self.editor) {
            self.map.change_overlay = Some(self.review.changes.clone());
        }

        let analysis_on = self.editor.modules().any(|(m, on)| m.id == "analysis" && on);
        if analysis_on {
            crate::analysis_ui::follow(&mut self.outliner.analysis, &self.editor);
        }
        self.map.grid = if analysis_on { self.outliner.analysis.grid.clone() } else { None };
        self.map.gaps = if analysis_on { self.outliner.analysis.gap_marks.clone() } else { None };

        crate::ui::left_panel("left_rail").frame(theme::panel_frame(ui.style())).resizable(false).default_size(0.0).min_size(0.0).show(ui, |ui| {
            if let Some(tab) = self.outliner.rail(ui, &self.editor, self.show_left) {
                (self.show_left, self.outliner.tab) = tab.clicked(self.show_left, self.outliner.tab);
            }
        });
        if self.show_left {
            crate::ui::left_panel("left").frame(theme::panel_frame(ui.style())).default_size(220.0).min_size(180.0).show(ui, |ui| {
                self.outliner.show_bounds = self.map.show_bounds;
                self.outliner.veil_osm_maps = self.map.veil_osm_maps;
                self.outliner.veil_strength = self.settings.osm_map_veil();
                self.outliner.show_direction = self.map.show_direction;
                self.outliner.show_right_angles = self.map.show_right_angles;
                self.outliner.show_oneway = self.map.show_oneway;
                self.outliner.highlight_new = !self.settings.hide_new_highlight;
                self.outliner.color_sidewalks = self.map.color_sidewalks;
                self.map.rating = self.outliner.rating.clone();
                self.outliner.show_lanes = self.map.show_lanes;
                self.outliner.show_zebras = self.map.show_zebras;
                self.outliner.earth = self.editor.server.on_earth();
                self.outliner.lanes_opacity = self.settings.lanes_opacity();
                let me = self.account().map(|a| a.user.clone());
                let overlays = outliner::Overlays { photos: &mut self.photos, notes: &mut self.notes, scale: self.map.scale, notes_server: tr(&self.settings.server().name).to_string(), me };
                self.outliner.view = self.map.view_bbox();
                let (c, cmds) = self.outliner.ui(ui, &self.editor, &mut self.imagery, overlays);
                let layer = self.outliner.rating.as_ref().map(|(a, b)| format!("{a}:{b}"));
                if layer != self.settings.accessibility_layer {
                    self.settings.accessibility_layer = layer;
                    self.save_settings();
                }
                self.checks_from_issues |= c.iter().any(|c| c.action == "validator.set_enabled");
                calls.extend(c);
                app_cmds.extend(cmds);
                if std::mem::take(&mut self.outliner.veil_strength_changed) {
                    self.settings.osm_map_veil = Some(self.outliner.veil_strength);
                    self.map.veil_strength = f32::from(self.outliner.veil_strength) / 100.0;
                }
                if std::mem::take(&mut self.outliner.veil_strength_done) {
                    self.save_settings();
                }
                if std::mem::take(&mut self.outliner.lanes_opacity_changed) {
                    self.settings.lanes_opacity = Some(self.outliner.lanes_opacity);
                    self.map.lanes_opacity = f32::from(self.outliner.lanes_opacity) / 100.0;
                }
                if std::mem::take(&mut self.outliner.lanes_opacity_done) {
                    self.save_settings();
                }
                if std::mem::take(&mut self.outliner.analysis.heatmap_opacity_changed) {
                    self.map.grid_opacity = f32::from(self.outliner.analysis.heatmap_opacity) / 100.0;
                }
                if std::mem::take(&mut self.outliner.analysis.heatmap_opacity_done) {
                    self.settings.heatmap_opacity = Some(self.outliner.analysis.heatmap_opacity);
                    self.save_settings();
                }
                if std::mem::take(&mut self.outliner.poi_changed) {
                    self.settings.poi_icons_off = !self.outliner.poi_on;
                    self.settings.poi_hidden_groups = self.outliner.poi_hidden.clone();
                    self.apply_poi_settings();
                    self.save_settings();
                }
                if let Some(b) = self.outliner.zoom_to.take() {
                    self.map.zoom_to(b);
                }
            });
        }
        self.outliner.confirm_dialog(ui.ctx(), &self.editor, &mut calls);
        self.forget_closed_layers();
        self.map.marks.clear();
        self.map.highlight.clear();
        self.map.picked.clear();
        self.map.click_action = None;
        if self.show_right {
            crate::ui::right_panel("props").frame(theme::panel_frame(ui.style())).default_size(340.0).min_size(310.0).show(ui, |ui| {
                calls.extend(ui.scope(|ui| self.props.isolated(ui, &self.editor)).inner);
                self.props.photo_layers = !self.photos.layers.is_empty();
                self.props.panoramax.clone_from(&self.settings.panoramax_server);
                self.props.photos_near = self.photos_along_selection();
                self.props.drag_pans = self.map.drag_pans;
                self.props.pad_pans = self.map.pad_pans;
                self.props.shortcut_tips = !self.settings.hide_shortcut_tips;
                self.props.tags_copied = self.tag_clipboard.is_some();
                calls.extend(self.props.ui(ui, &self.editor));
                if let Some(c) = std::env::var("MAPACHE_PREVIEW").ok().and_then(|s| serde_json::from_str::<ActionCall>(&s).ok()) {
                    self.props.preview_call = Some(c);
                }
                if let Some(i) = self.props.open_photo.take() {
                    self.photos.open = Some(i);
                }
                if let Some((k, v)) = self.props.wiki_request.take() {
                    self.wiki.show(ui.ctx(), &k, v.as_deref());
                }
                self.map.marks = self.props.marks();
                self.map.highlight = self.props.hover.clone();
                self.map.picked = self.props.picked_prims.clone();
                self.map.click_action = self.props.click.clone();
                if let Some(prims) = self.props.focus.take() {
                    let b = self.editor.layer().map(|l| l.ds.bbox_of(&prims)).unwrap_or(mapache_core::BBox::EMPTY);
                    self.map.show(b);
                }
                if let Some(prims) = self.props.fit.take() {
                    let b = self.editor.layer().map(|l| l.ds.bbox_of(&prims)).unwrap_or(mapache_core::BBox::EMPTY);
                    if !b.is_empty() {
                        self.frame(b);
                    }
                }
                if std::mem::take(&mut self.props.prefs_changed) {
                    self.settings.favorite_presets = self.props.favorites.clone();
                    self.settings.recent_presets = self.props.recent.clone();
                    self.save_settings();
                }
                if std::mem::take(&mut self.props.wants_history) {
                    app_cmds.push("app.history");
                }
                if std::mem::take(&mut self.props.wants_isolate) {
                    app_cmds.push("view.isolate");
                }
            });
        }

        if self.review.open {
            let mut open = true;
            let mut zoom_to: Option<BBox> = None;
            let screen = ctx.content_rect();
            let size = [900.0f32.min(screen.width() - 40.0), 760.0f32.min(screen.height() - 60.0)];
            theme::window(&ctx, "cloud-upload", tr("Review changes"), egui::Id::unique("review_window"))
                .open(&mut open)
                .default_size(size)
                .collapsible(false)
                .show(&ctx, |ui| {
                let server = self.settings.server();
                let user = self.upload_account().map(|a| a.user);
                let names: Vec<String> = self.accounts.iter().filter(|a| a.server == server.web && a.signed_in()).map(|a| a.user.clone()).collect();
                let default = mapache_editor::default_index(&self.accounts, &server.web);
                let key = server.key();
                let recent_comments = mapache_editor::config::texts_of(&self.settings.recent_comments, &key);
                let recent_sources = mapache_editor::config::texts_of(&self.settings.recent_sources, &key);
                let recent_tags = mapache_editor::config::texts_of(&self.settings.recent_changeset_tags, &key);
                let allowance = user.as_ref().and_then(|u| {
                    self.changesets.update(&self.editor, &ctx, &server, u);
                    self.changesets.allowance(&self.editor, &ctx, &server, u, self.review.changes.len())
                });
                let acc = review::AccountView {
                    server: &server.name,
                    web: &server.web,
                    live: server.is_live(),
                    real: server.is_real(),
                    user: user.as_deref(),
                    accounts: names.iter().map(String::as_str).collect(),
                    default,
                    can_sign_in: mapache_io::osm_auth::client_id(&server).is_some(),
                    busy: self.loading.is_some(),
                    blocker: self.editor.layer().and_then(|l| l.upload_blocker(&server)).map(|b| i18n::tr_msg(&b)),
                    can_match: self.editor.layer().filter(|l| l.server().is_none() && l.ds.has_server_objects() && !l.ds.upload_never && !mapache_editor::download::to_match(&l.ds).is_empty()).map(|_| server.key()),
                    open_changesets: self.changesets.open_ones(),
                    allowance,
                    imagery_used: self.editor.layer().and_then(|l| self.imagery_used.get(&l.uid)).map(|u| u.1.as_slice()).unwrap_or_default(),
                    recent_comments: &recent_comments,
                    recent_sources: &recent_sources,
                    recent_tags: &recent_tags,
                };
                let outs = self.review.ui(ui, &self.editor, &acc);
                for o in outs {
                    match o {
                        review::Out::Call(c) => calls.push(c),
                        review::Out::App(id) => app_cmds.push(id),
                        review::Out::Zoom(b) => zoom_to = Some(b),
                        review::Out::Hover(p) => self.outliner.change_hover = Some(p),
                        review::Out::UndoAgent(n) => calls.extend((0..n).map(|_| ActionCall::new("edit.undo", json!({})))),
                    }
                }
                });
            if !open {
                app_cmds.push("app.review_close");
            }
            if let Some(b) = zoom_to {
                self.frame(b);
            }
        }

        let format = frame.wgpu_render_state().map(|rs| rs.target_format);
        let preview = self.preview.as_ref().and_then(|(_, r)| r.as_ref().ok()).cloned();
        let hovered = self.outliner.change_hover.take().or_else(|| self.debug.change_hover.as_deref().and_then(|id| self.editor.resolve(id).ok()));
        self.map.before_after = hovered.and_then(|p| self.editor.layer().and_then(|l| before_after(l, p)));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| {
            if self.map.highlight.is_empty() && self.show_left {
                self.map.highlight = self.outliner.hover.clone();
            }
            if self.map.highlight.is_empty() {
                self.map.highlight.clone_from(&self.recent.hover);
            }
            self.map.keys_elsewhere = self.palette.open;
            self.map.arrows_taken = self.adjusting().and_then(|id| self.editor.tool(id)).map_or([false; 2], |t| t.arrow_params().map(|p| p.is_some()));
            self.map.mode_help = if self.settings.mode_help_off { None } else { self.mode_hint() };
            calls.extend(self.map.ui(ui, &mut self.editor, format, preview.as_ref(), &mut self.imagery));
            if std::mem::take(&mut self.map.click_used) && self.props.click_once {
                self.props.stop_map_mode();
            }
        });
        if self.map.rect.width() > 1.0
            && let Some((lat, lon, scale)) = self.launch_view.take()
        {
            self.set_view(lat, lon, scale);
        }
        if self.show_world && self.map.rect.width() > 1.0 {
            self.show_world = false;
            if self.zoom_target.is_none() {
                self.map.show_world();
            }
        }
        if let Some(b) = self.zoom_target.take() {
            self.map.zoom_to(b);
        }
        if std::mem::take(&mut self.zoom_pending) {
            app_cmds.push("view.zoom_data");
        }

        let groups = self.tool_groups();
        self.tool_bar_rect = None;
        self.tool_rects.clear();
        let mut column_hover = false;
        let mut radial_why = false;
        let adjusting = self.adjusting().map(str::to_string);
        if !groups.is_empty() && !self.map.is_drawing() {
            let pos = self.map_top_left();
            let scale = self.map.scale_rect;
            let bottom = if scale.is_positive() { scale.top() - theme::space::S } else { self.map.rect.bottom() - theme::MARGIN };
            let shown = egui::Area::new(egui::Id::unique("context_bar")).fixed_pos(pos).pivot(egui::Align2::LEFT_TOP).order(egui::Order::Background).constrain_to(self.map.rect).show(&ctx, |ui| {
                let frame = theme::bar_frame(ui.style());
                let tall = (bottom - pos.y - frame.total_margin().sum().y).max(theme::control::BTN_TOOLBAR);
                frame.show(ui, |ui| {
                    let gap = ui.spacing().item_spacing.y;
                    let (button, line) = (theme::control::BTN_TOOLBAR + gap, theme::space::L + gap);
                    let mut columns: Vec<Vec<(usize, usize)>> = vec![Vec::new()];
                    let mut used = 0.0;
                    for (g, group) in groups.iter().enumerate() {
                        for i in 0..group.len() {
                            let col = columns.last_mut().unwrap();
                            let starts_group = i == 0 && !col.is_empty();
                            let need = button + if starts_group { line } else { 0.0 };
                            if !col.is_empty() && used + need > tall + gap {
                                columns.push(vec![(g, i)]);
                                used = button;
                            } else {
                                col.push((g, i));
                                used += need;
                            }
                        }
                    }
                    ui.horizontal_top(|ui| {
                        for col in &columns {
                            ui.vertical(|ui| {
                                let mut last_group = None;
                                for &(g, i) in col {
                                    if last_group.is_some_and(|l| l != g) {
                                        theme::strip_line(ui);
                                    }
                                    last_group = Some(g);
                                    let (id, name, key, icon) = &groups[g][i];
                                    let what = self.editor.tool(id).map(|t| t.info().description).unwrap_or("");
                                    let why = match &self.preview {
                                        Some(((k, _, _), Err(e))) if self.hovered_tool.as_deref() == Some(id.as_str()) && k.split('|').next() == Some(id.as_str()) => Some(i18n::tr_msg(e)),
                                        _ => None,
                                    };
                                    let b = theme::toolbar_toggle(icon, adjusting.as_ref() == Some(id));
                                    let r = ui.add(b).on_hover_ui(|ui| {
                                        ui.set_max_width(crate::ui::width::INPUT_MD);
                                        ui.horizontal(|ui| {
                                            ui.label(RichText::new(tr(name)).strong());
                                            if let Some(k) = key {
                                                ui.label(RichText::new(icons::shortcut(k)).weak());
                                            }
                                        });
                                        if !what.is_empty() {
                                            ui.label(i18n::tr_msg(what));
                                        }
                                        if let Some(why) = &why {
                                            crate::ui::notice(ui, crate::ui::Status::Warning, why);
                                        }
                                    });
                                    self.tool_rects.push((id.clone(), r.rect));
                                    if r.hovered() {
                                        hovered_tool = Some(id.clone());
                                        column_hover = true;
                                    }
                                    if r.clicked() {
                                        calls.push(ActionCall::new(format!("tool.{id}"), Value::Null));
                                    }
                                }
                            });
                        }
                    });
                });
            });
            self.tool_bar_rect = Some(shown.response.rect);
        }
        self.map.covered = self.tool_bar_rect.into_iter().collect();

        let mut download_now = false;
        if let Some(b) = self.map.pending_bbox() {
            let size = mapache_core::measure::format_box(&b);
            let deg2 = mapache_io::api::bbox_area(&b);
            let from = self.download_server(&Value::Null);
            let has_overpass = from.overpass().is_some();
            let warn = if deg2 <= mapache_io::api::MAX_AREA {
                None
            } else if !has_overpass {
                Some(tr("Too large for the development server (it has no Overpass, and its API takes at most 0.25 square degrees)"))
            } else if deg2 <= 1.0 {
                None
            } else {
                Some(tr("Very large area, so the download may take minutes or time out"))
            };
            let pos = egui::pos2(self.map.rect.center().x, self.map.bottom_bars);
            egui::Area::new(egui::Id::unique("pending_area_bar")).fixed_pos(pos).pivot(egui::Align2::CENTER_BOTTOM).order(egui::Order::Background).show(&ctx, |ui| {
                theme::bar_frame(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(icons::with("square-dashed", &size));
                        let configured = self.settings.server();
                        crate::ui::select("download_from").selected_text(icons::with(servers::icon(&from), &servers::label(&from))).show_ui(ui, |ui| {
                            for s in servers::of_mode(&configured) {
                                if ui.selectable_label(from.web == s.web, servers::label(&s)).clicked() {
                                    self.download_from = Some(s.key());
                                }
                            }
                        }).response.on_hover_text(trf("Where the data comes from. Uploads go to {server}; data from elsewhere can be edited but not uploaded there.", &[("server", &tr(&mapache_editor::server_label(&configured.web)))]));
                        if let Some(w) = warn {
                            crate::ui::notice_raw(ui, crate::ui::Status::Warning, w);
                        }
                        let mut whole = self.settings.download_whole_relations;
                        if ui
                            .checkbox(&mut whole, tr("Whole relations"))
                            .on_hover_text(tr("Also download the members the relations in the area lack (routes, multipolygons…; a route master's routes whole). Boundaries stay as they are, since one can span a country."))
                            .changed()
                        {
                            self.settings.download_whole_relations = whole;
                            self.save_settings();
                        }
                        ui.separator();
                        let can = has_overpass || deg2 <= mapache_io::api::MAX_AREA;
                        if ui.add_enabled(can, egui::Button::new(icons::with("cloud-download", tr("Download")))).on_hover_text(tr("Enter")).clicked() {
                            download_now = true;
                        }
                        if ui.button(tr("Cancel")).on_hover_text(tr("Esc")).clicked() {
                            self.map.pending_area = None;
                        }
                    });
                });
            });
        }
        if download_now {
            self.download_pending_area();
        }

        if !self.show_right && !self.editor.view.filters.only.is_empty() {
            let only = &self.editor.view.filters.only;
            let name = match &only[..] {
                [id] => self
                    .editor
                    .layer()
                    .and_then(|l| l.ds.find(*id).map(|p| l.ds.label(p)))
                    .unwrap_or_else(|| id.to_string()),
                ids => trn("{n} object", "{n} objects", ids.len()),
            };
            let id = egui::Id::unique("only_bar");
            let pos = self.map.top_bar_pos(self.map.rect.top() + 12.0, ctx.memory(|m| m.area_rect(id)).map(|r| r.width()));
            egui::Area::new(id).fixed_pos(pos).pivot(egui::Align2::CENTER_TOP).order(egui::Order::Background).show(&ctx, |ui| {
                theme::bar_frame(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(icons::with("focus", &trf("Focus mode: {name}", &[("name", &name)])));
                        if ui.button(tr("Focus mode off")).clicked() {
                            calls.push(ActionCall::new("filter.only", json!({})));
                        }
                    });
                });
            });
        }

        let parts = self.filter_parts();
        if !parts.is_empty() {
            let off = self.editor.view.filters.off;
            let (hidden, dimmed) = if off { (0, 0) } else { self.filtered_counts() };
            let mut tip = if off {
                vec![trf("Filters off: {filters}", &[("filters", &parts.join(" · "))])]
            } else {
                vec![trf("Filters on: {filters}", &[("filters", &parts.join(" · "))])]
            };
            if hidden > 0 {
                tip.push(trn("{n} object hidden", "{n} objects hidden", hidden));
            }
            if dimmed > 0 {
                tip.push(trn("{n} object dimmed", "{n} objects dimmed", dimmed));
            }
            tip.push(keymap::with_key(if off { tr("Turn filters on") } else { tr("Turn filters off") }, "filter.toggle"));
            let id = egui::Id::unique("filters_mark");
            let pos = self.map.top_right_pos(ctx.memory(|m| m.area_rect(id)).map(|r| r.width()));
            egui::Area::new(id).fixed_pos(pos).pivot(egui::Align2::RIGHT_TOP).order(egui::Order::Background).show(&ctx, |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                egui::Frame::popup(ui.style()).inner_margin(egui::Margin::symmetric(theme::space::S as i8, theme::space::XS as i8)).show(ui, |ui| {
                    ui.spacing_mut().button_padding = egui::Vec2::ZERO;
                    let text = if off { RichText::new(icons::icon("filter-x")).color(ui.visuals().weak_text_color()) } else { RichText::new(icons::with("filter", &(hidden + dimmed).to_string())).color(theme::warning(ui)) };
                    let text = text.size(theme::size::SMALL);
                    if ui.add(egui::Button::new(text).frame(false)).on_hover_text(tip.join("\n")).clicked() {
                        app_cmds.push("ui.show_view");
                    }
                });
            });
        }

        if self.map.pad_zoomed && !self.map.pad_pans && !self.settings.trackpad_offer_seen {
            let above = if self.editor.selected_feature().is_some() { 48.0 } else { 0.0 };
            let pos = egui::pos2(self.map.rect.center().x, self.map.bottom_bars - above);
            let cmd = icons::shortcut("Cmd");
            let mut answer = None;
            egui::Area::new(egui::Id::unique("trackpad_offer")).fixed_pos(pos).pivot(egui::Align2::CENTER_BOTTOM).order(egui::Order::Background).show(&ctx, |ui| {
                theme::bar_frame(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(icons::with("move", tr("Two fingers on the trackpad zoom the map")));
                        let tip = trf("Then {cmd} + scrolling zooms. You can change it in Settings → Keyboard and mouse.", &[("cmd", &cmd)]);
                        if ui.button(tr("Move it with two fingers")).on_hover_text(tip).clicked() {
                            answer = Some(true);
                        }
                        if ui.button(icons::icon("x")).on_hover_text(tr("Keep zooming")).clicked() {
                            answer = Some(false);
                        }
                    });
                });
            });
            if let Some(pan) = answer {
                self.settings.trackpad_offer_seen = true;
                if pan {
                    self.map.pad_pans = true;
                    self.settings.trackpad_scroll = "pan".into();
                }
                self.save_settings();
            }
        }

        if groups.is_empty() && !self.map.is_drawing() && self.map.pending_area.is_none()
            && let Some(f) = self.editor.selected_feature()
        {
            let label = Some(f.label()).filter(|l| !l.is_empty()).unwrap_or_else(|| tr("Selected feature").into());
            let is_area = f.is_area();
            let has_lines = !f.lines().is_empty();
            let pos = egui::pos2(self.map.rect.center().x, self.map.bottom_bars);
            egui::Area::new(egui::Id::unique("reference_bar")).fixed_pos(pos).pivot(egui::Align2::CENTER_BOTTOM).order(egui::Order::Background).show(&ctx, |ui| {
                theme::bar_frame(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(icons::with("map", &label));
                        ui.separator();
                        if is_area && ui.button(icons::with("cloud-download", tr("Download OSM data inside"))).clicked() {
                            app_cmds.push("app.download_selected_polygon");
                        }
                        if has_lines {
                            let along = ui.button(icons::with("route", tr("Download along"))).on_hover_text(tr("Everything within this distance of the line (on each side)"));
                            if along.clicked() {
                                app_cmds.push("app.download_along_selected");
                            }
                            crate::ui::select("along_width").width(72.0).selected_text(format!("{} m", self.along_width)).show_ui(ui, |ui| {
                                for w in [25.0, 50.0, 100.0, 250.0, 500.0, 1000.0] {
                                    ui.selectable_value(&mut self.along_width, w, format!("{w} m"));
                                }
                            });
                        }
                        if ui.button(icons::with("square-dashed", tr("Rectangle"))).on_hover_text(tr("Ignore the polygon and drag a rectangle to download")).clicked() {
                            calls.push(ActionCall::new("reference.clear", Value::Null));
                            app_cmds.push("app.download_area");
                        }
                        ui.separator();
                        if ui.button(icons::with("file-input", tr("Convert to data"))).on_hover_text(tr("Copy it into the data layer as new ways or points (simplified), to tag and upload; only from sources whose license allows it in OSM")).clicked() {
                            calls.push(ActionCall::new("reference.to_data", json!({})));
                        }
                        ui.separator();
                        if ui.button(icons::icon("scan")).on_hover_text(tr("Zoom to it")).clicked() {
                            app_cmds.push("view.zoom_reference");
                        }
                        if ui.button(icons::icon("x")).on_hover_text(tr("Deselect")).clicked() {
                            calls.push(ActionCall::new("reference.clear", Value::Null));
                        }
                    });
                });
            });
        }

        if self.debug.radial.is_some() && !self.editor.selection().is_empty() {
            self.map.radial_at = self.debug.radial.take();
        }
        if let Some(center) = self.map.radial_at {
            let groups = self.tool_groups();
            let mut slots: Vec<Option<&ToolEntry>> = Vec::new();
            for g in &groups {
                let tools: Vec<_> = g.iter().filter(|t| !matches!(t.0.as_str(), "create_relation" | "delete")).collect();
                if tools.is_empty() {
                    continue;
                }
                if !slots.is_empty() {
                    slots.push(None);
                }
                slots.extend(tools.into_iter().map(Some));
            }
            if slots.contains(&None) {
                slots.push(None);
            }
            if slots.is_empty() {
                if calls.is_empty() {
                    self.map.radial_at = None;
                }
            } else {
                let now = radial::Shown { selection: self.editor.selection().to_vec(), center: self.map.center, scale: self.map.scale };
                if self.radial_shown.is_none() && calls.is_empty() {
                    self.radial_shown = Some(now.clone());
                }
                let mut on_button = false;
                let n = slots.len() as f32;
                const D: f32 = 40.0;
                let radius = (n * (D + 10.0) / std::f32::consts::TAU).max(72.0);
                let room = self.map.rect.shrink(radius + D / 2.0 + theme::space::M);
                let center = if room.is_positive() { room.clamp(center) } else { self.map.rect.center() };
                let bg = ctx.layer_painter(egui::LayerId::new(egui::Order::Middle, egui::Id::unique("radial_bg")));
                bg.circle_stroke(center, radius, egui::Stroke::new(2.0, Color32::from_white_alpha(140)));
                let mut close = false;
                let mut pointed: Option<(&ToolEntry, egui::Pos2, Vec2)> = None;
                for (k, slot) in slots.iter().enumerate() {
                    let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * k as f32 / n;
                    let dir = Vec2::new(a.cos(), a.sin());
                    let p = center + dir * radius;
                    let Some(tool) = slot else {
                        bg.line_segment([p - dir * 6.0, p + dir * 6.0], egui::Stroke::new(2.0, Color32::from_white_alpha(140)));
                        continue;
                    };
                    let (id, _, _, icon) = tool;
                    egui::Area::new(egui::Id::unique(("radial", k))).fixed_pos(p).pivot(egui::Align2::CENTER_CENTER).order(egui::Order::Foreground).fade_in(false).show(&ctx, |ui| {
                        let shadow = radial::SHADOW;
                        let (rect, r) = ui.allocate_exact_size(Vec2::splat(D), egui::Sense::click());
                        let look = ui.style().interact(&r);
                        let painter = ui.painter();
                        painter.add(shadow.as_shape(rect, egui::CornerRadius::same((D / 2.0) as u8)));
                        painter.circle(rect.center(), D / 2.0, look.bg_fill, look.bg_stroke);
                        painter.text(rect.center(), egui::Align2::CENTER_CENTER, icons::icon(icon), egui::FontId::proportional(theme::size::ICON + 3.0), look.fg_stroke.color);
                        on_button |= r.hovered();
                        if r.hovered() || self.debug.hover_tool.as_deref() == Some(id.as_str()) {
                            hovered_tool = Some(id.clone());
                            pointed = Some((*tool, p, dir));
                        }
                        if r.clicked() {
                            calls.push(ActionCall::new(format!("tool.{id}"), Value::Null));
                            close = true;
                        }
                    });
                }
                bg.circle_filled(center, 3.0, Color32::from_white_alpha(200));
                if let Some(((id, name, key, _), p, dir)) = pointed {
                    let (pivot, out) = radial::label_side(dir);
                    let at = p + out * (D / 2.0 + theme::space::S);
                    let shown = egui::Area::new(egui::Id::unique("radial_name")).fixed_pos(at).pivot(pivot).order(egui::Order::Foreground).interactable(false).fade_in(false).show(&ctx, |ui| {
                        radial::label_frame(ui.style()).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(tr(name)).strong());
                                if let Some(k) = key {
                                    ui.label(RichText::new(icons::shortcut(k)).weak());
                                }
                            });
                        });
                    });
                    if let Some(((k, _, _), Err(e))) = &self.preview
                        && k.split('|').next() == Some(id.as_str())
                    {
                        radial_why = true;
                        let r = shown.response.rect;
                        let gap = Vec2::new(0.0, theme::space::XS);
                        let (at, pivot) = match pivot {
                            egui::Align2::LEFT_CENTER => (r.left_bottom() + gap, egui::Align2::LEFT_TOP),
                            egui::Align2::RIGHT_CENTER => (r.right_bottom() + gap, egui::Align2::RIGHT_TOP),
                            egui::Align2::CENTER_BOTTOM => (r.center_top() - gap, egui::Align2::CENTER_BOTTOM),
                            _ => (r.center_bottom() + gap, egui::Align2::CENTER_TOP),
                        };
                        egui::Area::new(egui::Id::unique("radial_why")).fixed_pos(at).pivot(pivot).order(egui::Order::Foreground).interactable(false).fade_in(false).show(&ctx, |ui| {
                            radial::label_frame(ui.style()).show(ui, |ui| {
                                ui.set_max_width(280.0);
                                crate::ui::notice(ui, crate::ui::Status::Warning, e);
                            });
                        });
                    }
                }
                let pressed = ctx.input(|i| i.pointer.any_pressed());
                if close || self.radial_shown.as_ref().is_some_and(|s| radial::closes(pressed, on_button, s, &now)) {
                    self.map.radial_at = None;
                }
            }
        }
        if self.map.radial_at.is_none() {
            self.radial_shown = None;
        }

        if let Some(l) = &self.loading {
            let mut cancel = l.cancellable() && !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_pressed(Key::Escape));
            let in_window = self.object_win.open && l.objects.is_some() && l.objects.as_ref() == self.object_win.waiting();
            let card = |ui: &mut egui::Ui, cancel: &mut bool| {
                    ui.set_width(360.0);
                    ui.label(theme::strong(l.name.clone(), theme::size::TITLE));
                    ui.add_space(theme::space::M);
                    match l.fraction() {
                        Some(f) => {
                            ui.add(egui::ProgressBar::new(f).show_percentage());
                        }
                        None => {
                            ui.add(egui::Spinner::new());
                        }
                    }
                    ui.add_space(theme::space::S);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("{} · {:.0} s", l.stage(), l.started.elapsed().as_secs_f32())).weak());
                        if l.cancellable() {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button(tr("Cancel")).clicked() {
                                    *cancel = true;
                                }
                            });
                        }
                    });
                    if l.can_skip() {
                        ui.add_space(theme::space::S);
                        ui.horizontal(|ui| {
                            ui.label(theme::hint(tr("It may be busy.")));
                            if ui.button(icons::with("refresh-cw", tr("Try another instance"))).on_hover_text(tr("Ask the next Overpass instance (Settings → Services sets which first)")).clicked() {
                                l.progress.skip();
                            }
                        });
                    }
            };
            if l.is_upload() {
                theme::modal(&ctx, "uploading", |ui| card(ui, &mut cancel));
            } else if !in_window {
                egui::Area::new(egui::Id::unique("loading")).fixed_pos(self.map.rect.center()).pivot(egui::Align2::CENTER_CENTER).order(egui::Order::Foreground).show(&ctx, |ui| {
                    theme::card_frame(ui.style()).show(ui, |ui| card(ui, &mut cancel));
                });
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            if cancel {
                self.cancel_loading();
            }
        }

        if self.show_about {
            crate::theme::window(&ctx, "info", tr("About Mapache"), egui::Id::unique("about_window")).collapsible(false).resizable(false).open(&mut self.show_about).show(&ctx, |ui| {
                ui.label(theme::strong(tr("Mapache"), 18.0));
                ui.label(trf("Version {v}", &[("v", &version_label())]));
                ui.label(tr("An accessible desktop OpenStreetMap editor, focused on data quality and ease of use."));
                ui.add_space(theme::space::M);
                ui.label(theme::hint(tr("Fonts: Inter, JetBrains Mono (SIL OFL 1.1). Icons: Lucide (ISC).")));
                if ui.button(tr("Third-party licenses")).clicked() {
                    self.licenses.open = true;
                }
            });
        }
        self.licenses.ui(&ctx);
        self.query_help.ui(&ctx);
        if let Some(log_ui::Out::ShowFolder(dir)) = self.log_window.ui(&ctx) {
            self.open_with_system(&dir);
        }
        self.fetched();
        let account = self.upload_account();
        for o in self.traces.ui(&ctx, &self.editor, account.as_ref()) {
            match o {
                traces_ui::Out::Fetch(c) => self.run_fetched(c),
                traces_ui::Out::SignIn => {
                    let had = account.as_ref().map(|a| a.permissions.as_slice()).unwrap_or_default();
                    let server = account.as_ref().map_or_else(|| self.settings.server(), |a| a.server());
                    self.sign_in_for(server, mapache_io::osm_auth::scopes_keeping(had, mapache_io::osm_auth::READ_GPX));
                }
            }
        }
        {
            let specs = if self.script_save.open || self.script_run.is_open() { self.editor.actions() } else { Vec::new() };
            let label = |id: &str| specs.iter().find(|s| s.id == id).map(|s| tr(&s.name).to_string()).unwrap_or_else(|| id.to_string());
            if let Some(calls) = self.script_save.ui(&ctx, self.editor.journal(), &label)
                && let Some(p) = crate::file_dialog::FileDialog::new().add_filter("JSON", &["json"]).set_file_name("steps.json").save_file()
            {
                let s = serde_json::to_string_pretty(&calls).unwrap_or_default();
                match mapache_io::atomic::write_bytes(&p, mapache_io::atomic::Keep::Durable, s.as_bytes()) {
                    Ok(()) => self.set_status(trf("Steps saved to {path} (run them with Automation → Run Macro…)", &[("path", &p.display())])),
                    Err(e) => self.warn(e),
                }
            }
            if let Some((name, calls)) = self.script_run.ui(&ctx, &label) {
                let changed = self.run_script(&name, calls);
                let said = self.status.0.clone();
                self.script_run.ran(said, changed);
            }
        }

        self.history_win.ui(&ctx, &self.editor.data_server());
        self.adjust_panel(&ctx);
        let (area, from_rect) = match self.map.pending_bbox() {
            Some(b) => (b, true),
            None => (self.map.view_bbox(), false),
        };
        self.wiki.ui(&ctx);
        let installed: Vec<String> = self.settings.style_layers.iter().map(|l| l.id.clone()).collect();
        let busy = self.loading.is_some();
        if let Some(e) = self.style_catalog.ui(&ctx, &installed, busy) {
            let title = e.title(i18n::current()).to_string();
            self.queue_job(Job::InstallStyle(e.url.clone(), e.id(), title));
        }
        if let Some(c) = self.replace_win.ui(&ctx, &mut self.editor) {
            calls.push(c);
        }
        let query_server = self.editor.query_server();
        if let Some(run) = self.query_win.ui(&ctx, area, from_rect, &query_server) {
            if from_rect {
                self.map.pending_area = None;
            }
            self.run(ActionCall::new("osm.download_query", json!({ "bbox": area.swne(), "query": run.query, "new_layer": run.new_layer })));
        }
        let object_default = self.editor.layer().and_then(|l| l.server()).map(mapache_editor::server_by_web).unwrap_or_else(|| self.download_server(&Value::Null));
        let object_choices = servers::of_mode(&self.settings.server());
        let object_stage = self.loading.as_ref().filter(|l| l.objects.is_some() && l.objects.as_ref() == self.object_win.waiting()).map(|l| format!("{} · {:.0} s", l.stage(), l.started.elapsed().as_secs_f32()));
        match self.object_win.ui(&ctx, &object_default, &object_choices, object_stage.as_deref()) {
            Some(download_object_ui::Ask::Download(run)) => {
                let ids = run.ids_json();
                self.run(ActionCall::new("osm.download_object", json!({ "ids": ids, "new_layer": run.new_layer, "members": run.members, "levels": run.levels, "referrers": run.referrers, "server": run.server })));
                let queued = self.loading.as_ref().is_some_and(|l| l.objects.as_ref() == Some(&ids)) || self.open_queue.iter().any(|(j, _)| matches!(j, Job::Download(d) if d.call.action == "osm.download_object" && d.call.params["ids"] == ids));
                self.object_win.started(queued.then_some(ids));
            }
            Some(download_object_ui::Ask::History(id, server)) => self.queue_job(Job::History(id, Some(server))),
            Some(download_object_ui::Ask::Cancel) => self.cancel_loading(),
            None => {}
        }
        self.imagery_world();
        if !self.imagery.refused.is_empty() {
            let names = std::mem::take(&mut self.imagery.refused).join(", ");
            self.warn(trf("Imagery of real places isn't shown on this map ({names})", &[("names", &names)]));
        }
        self.photos.tick(&ctx, self.map.view_bbox(), self.map.scale, self.editor.on_earth());
        for done in std::mem::take(&mut self.photos.folders_done) {
            self.photo_folder_read(done);
        }
        if let Some(e) = self.photos.error.take() {
            self.warn(trf("Street photos: {error}", &[("error", &e)]));
        }
        self.map.photos = self.photos.photos.iter().map(|p| (p.at, p.azimuth, map::photo_color(p.source), self.photos.is_cached(p))).collect();
        if let Some(i) = self.map.photo_clicked.take() {
            self.photos.open = Some(i);
        }
        if std::env::var_os("MAPACHE_OPEN_PHOTO").is_some() && self.photos.open.is_none() && !self.photos.photos.is_empty() {
            self.photos.open = Some(0);
        }
        self.photos.viewer(&ctx);
        let server = self.settings.server();
        self.notes.tick(&self.editor, &ctx, self.map.view_bbox(), self.map.scale);
        match self.notes.loaded.take() {
            Some(Ok(0)) => self.set_status(trf("No open or recently closed notes here on {server}", &[("server", &tr(&server.name))])),
            Some(Ok(n)) => self.set_status(i18n::trnf("{n} note in this area on {server}", "{n} notes in this area on {server}", n, &[("server", &tr(&server.name))])),
            Some(Err(e)) => self.warn(e),
            None => {}
        }
        if self.notes.enabled && self.map.scale > notes_ui::MAX_SCALE && self.status.1.elapsed().as_secs() > 4 {
            self.set_status(tr("Zoom in to see notes").into());
        }
        if self.status.1.elapsed().as_secs() > 4 {
            let shown: Vec<photos::Source> = self.photos.layers.iter().filter(|(_, on)| *on).map(|(s, _)| *s).collect();
            let no_token = shown.contains(&photos::Source::Mapillary) && self.photos.mapillary_token.trim().is_empty();
            if let Some(s) = shown.iter().find(|s| self.map.scale > s.max_scale() && !(no_token && **s == photos::Source::Mapillary)) {
                self.set_status(trf("Zoom in (under {scale} m/pt) to see {source} photos", &[("scale", &s.max_scale()), ("source", &s.name())]));
            } else if no_token {
                self.set_status(tr("⚠ Mapillary needs a client token. Paste it in Settings → Services").into());
            }
        }
        if self.notes.keep_hidden(&server.web, &mut self.settings.hidden_notes) {
            self.save_settings();
        }
        self.map.note_lit = self.outliner.note_hover;
        self.map.notes = self.notes.on_map(self.map.note_lit).map(|n| (n.id, n.at, n.open)).collect();
        self.map.new_note_at = self.notes.new_at;
        if std::env::var_os("MAPACHE_OPEN_NOTE").is_some() && self.notes.open.is_none() {
            self.notes.open = self.notes.notes.first().map(|n| n.id);
        }
        if let Some(id) = self.map.note_clicked.take() {
            self.notes.open = Some(id);
        }
        if let Some(at) = self.map.note_placed.take() {
            self.notes.new_at = Some(at);
            self.set_status(tr("Write the note; Move pin to put it elsewhere").into());
        }
        let room = egui::Rect::from_min_max(egui::pos2(ctx.content_rect().left(), self.room_top), egui::pos2(ctx.content_rect().right(), self.room_bottom));
        self.view3d.room = room;
        self.shapes_win.room = room;
        calls.extend(self.view3d.ui(&ctx, &self.editor, frame.wgpu_render_state(), &self.map.highlight, LatLon::from_en(self.map.center), &mut self.imagery));
        if let Some(at) = self.view3d.map_to.take() {
            self.map.center = at.project();
        }
        if !self.editor.modules().any(|(m, on)| on && m.id == "shapes") {
            self.shapes_win.open = false;
        }
        calls.extend(self.shapes_win.ui(&ctx, LatLon::from_en(self.map.center), &mut self.imagery));
        if std::mem::take(&mut self.shapes_win.want_click) {
            self.map.placing_shape = true;
        }
        if let Some(at) = self.map.shape_placed.take() {
            calls.push(self.shapes_win.place_call(at));
        }
        let preview = if self.map.placing_shape { self.map.hover_ll.map(|at| self.shapes_win.centred_on_map(at)).unwrap_or_default() } else { std::mem::take(&mut self.shapes_win.map_preview) };
        if preview != self.map.shape_preview {
            self.map.shape_preview = preview;
            ctx.request_repaint();
        }
        if std::mem::take(&mut self.shapes_reopen) {
            let ids: Vec<String> = self.selected_ids();
            let mut params = json!({ "ids": ids });
            if let Some((at, rotation)) = self.shapes_win.axes() {
                params["at"] = json!([at.lat(), at.lon()]);
                params["rotation"] = json!(rotation);
            }
            calls.push(ActionCall::new("shapes.edit", params));
        }
        let reach = if self.view3d.reach == view3d::REACH { 0 } else { self.view3d.reach };
        let moving = self.view3d.open && self.view3d.separate;
        let rect = if moving { self.settings.view3d_window_rect } else { self.view3d.window_rect };
        if reach != self.settings.view3d_reach || self.view3d.separate != self.settings.view3d_window || rect != self.settings.view3d_window_rect {
            self.settings.view3d_reach = reach;
            self.settings.view3d_window = self.view3d.separate;
            self.settings.view3d_window_rect = rect;
            self.save_settings();
        }
        let account = self.upload_account();
        match self.changesets.ui(&self.editor, &ctx, &server, account.as_ref()) {
            Some(changesets_ui::Ask::SignInForComments) => {
                let had = account.as_ref().map(|a| a.permissions.as_slice()).unwrap_or_default();
                self.sign_in_for(server.clone(), mapache_io::osm_auth::scopes_keeping(had, mapache_io::osm_auth::SCOPES_WITH_COMMENTS));
            }
            Some(changesets_ui::Ask::Frame(b)) => self.zoom_target = Some(b),
            Some(changesets_ui::Ask::UploadInto(id)) => {
                self.review.upload_into = Some(id);
                self.run_app_command("app.review");
            }
            None => {}
        }
        let here: Vec<mapache_editor::Account> = self.accounts.iter().filter(|a| a.server == server.web).cloned().collect();
        match self.notes.window(&self.editor, &ctx, &server.web, &here) {
            Some(notes_ui::Ask::SignInForNotes) => {
                self.sign_in_for(server.clone(), mapache_io::osm_auth::SCOPES_WITH_NOTES.to_string());
            }
            Some(notes_ui::Ask::MovePin) => {
                self.map.placing_note = true;
                self.note_pin = true;
            }
            None => {}
        }

        let center = mapache_core::LatLon::from_en(self.map.center);
        self.imagery.browser_ui(&ctx, Some(center));
        self.imagery.address_ui(&ctx);
        self.imagery.view_center = LatLon::from_en(self.map.center);
        if self.debug.offsets_pending
            && let Some(i) = self.imagery.layers.iter().position(|l| l.source.category == "photo")
        {
            self.debug.offsets_pending = false;
            if let Some((lat, lon, _)) = self.debug.view {
                self.imagery.view_center = LatLon::from_degrees(lat, lon);
            }
            self.imagery.ask_offsets(i, &ctx);
        }
        self.imagery.offsets_ui(&ctx);
        if std::mem::take(&mut self.imagery.settings_changed) {
            self.settings.custom_imagery = self.imagery.custom.clone();
            self.settings.saved_offsets = self.imagery.saved_offsets.clone();
            self.save_settings();
        }
        if let Ok(id) = std::env::var("MAPACHE_IMAGERY_ID") {
            if !self.debug.imagery_added && !self.imagery.layers.iter().any(|l| l.source.id == id)
                && let Some(Ok(list)) = self.imagery.catalog(&ctx)
                && let Some(s) = list.iter().find(|s| s.id == id).cloned()
            {
                self.debug.imagery_added = true;
                if let Err(e) = self.imagery.add_catalog(&s, &ctx) {
                    self.warn(e);
                }
            }
        }

        if self.settings_win.open {
            let server = self.settings.server();
            let st = settings_ui::State {
                editor: &self.editor,
                icon_rules: &self.settings.icon_rules,
                style_layers: &self.settings.style_layers,
                style_stats: &self.style_stats,
                style_options: &self.style_options,
                main_style_options: &self.settings.style_options,
                ui_theme: &self.settings.ui_theme,
                accent: theme::parse_hex(&self.settings.accent_color),
                link: theme::parse_hex(&self.settings.link_color),
                servers: mapache_io::osm_auth::Server::known()
                    .into_iter()
                    .map(|s| settings_ui::ServerChoice {
                        key: s.key(),
                        name: if s.is_live() {
                            "OpenStreetMap".to_string()
                        } else if s == mapache_io::osm_auth::Server::dev() {
                            tr("Development server").to_string()
                        } else {
                            tr(&s.name).to_string()
                        },
                        icon: servers::icon(&s),
                        live: s.is_live(),
                        real: s.is_real(),
                        world: s.world(),
                        warning: s.info().warning,
                        can_sign_in: mapache_io::osm_auth::client_id(&s).is_some(),
                        web: s.web,
                    })
                    .collect(),
                accounts: self
                    .accounts
                    .iter()
                    .filter_map(|a| {
                        let key = mapache_io::osm_auth::Server::known().into_iter().find(|s| s.web == a.server)?.key();
                        let default = mapache_editor::default_account(&self.accounts, &a.server).is_some_and(|d| d.same_as(a));
                        Some(settings_ui::AccountRow { server: key, user: a.user.clone(), signed_in: a.signed_in(), default })
                    })
                    .collect(),
                mapillary_token: &self.settings.mapillary_token,
                panoramax_server: &self.settings.panoramax_server,
                panoramax_token: &self.settings.panoramax_token,
                keymap_preset: &self.settings.keymap_preset,
                drag_pans: self.map.drag_pans,
                pad_pans: self.map.pad_pans,
                scroll_reversed: self.map.scroll_reversed,
                far_drag: (!self.settings.far_drag_never, self.settings.far_drag_m.unwrap_or(map::FAR_DRAG_M)),
                overpass: &self.settings.overpass,
                overpass_fallback: !self.settings.overpass_no_fallback,
                start_imagery: self.settings.start_imagery(),
                imagery_offered: self.imagery.offered(),
                start_layer: !self.settings.start_layer_off,
                start_window: !self.settings.start_window_off,
                imagery_keys: &self.settings.imagery_keys,
                server_key: server.key(),
                server_world: server.world(),
                server_earth: server.on_earth(),
                remote_on: !self.settings.remote_control_off,
                tag_hints: !self.settings.tag_hints_off,
                mode_help: !self.settings.mode_help_off,
                check_updates: self.settings.check_updates,
                remote_error: self.remote_error.as_deref(),
                road_widths: &self.settings.sidewalk_road_widths,
                driving_side: &self.settings.driving_side,
                centre_colour: &self.settings.lanes_centre_colour,
                lanes: settings_ui::LanesOptions {
                    zoom: self.settings.lanes_zoom.clone(),
                    repeat_arrows: !self.settings.lanes_one_arrow,
                    arrow_every: self.map.lanes_look.arrow_every,
                    sign_lines: !self.settings.lanes_no_sign_lines,
                    bus: self.settings.lanes_bus_colour,
                    bike: self.settings.lanes_bike_colour,
                },
                agents: self.agents_state(),
            };
            let outs = self.settings_win.ui(&ctx, &mut self.keys, &st);
            for o in outs {
                match o {
                    settings_ui::Out::Call(c) => calls.push(c),
                    settings_ui::Out::Agents(o) => self.agents_out(&ctx, o),
                    settings_ui::Out::InstallPack(params) => self.install_pack(params),
                    settings_ui::Out::OpenFolder(dir) => self.open_with_system(&dir),
                    settings_ui::Out::ExportOntology(id) => {
                        if let Some(path) = crate::file_dialog::FileDialog::new().set_file_name(format!("{id}.ttl")).add_filter(tr("Turtle (.ttl)"), &["ttl"]).save_file() {
                            calls.push(ActionCall::new("ontology.export", json!({ "id": id, "path": path.to_string_lossy() })));
                        }
                    }
                    settings_ui::Out::App(id) => app_cmds.push(id),
                    settings_ui::Out::KeymapChanged => self.apply_keys(),
                    settings_ui::Out::SetDragPans(on) => {
                        self.map.drag_pans = on;
                        self.settings.empty_drag = if on { "pan".into() } else { String::new() };
                        self.save_settings();
                    }
                    settings_ui::Out::SetFarDrag(on, meters) => {
                        self.settings.far_drag_never = !on;
                        self.settings.far_drag_m = (meters != map::FAR_DRAG_M).then_some(meters);
                        self.map.far_drag = on.then_some(meters);
                        self.save_settings();
                    }
                    settings_ui::Out::SetScrollReversed(on) => {
                        self.map.scroll_reversed = on;
                        self.settings.scroll_reversed = on;
                        self.save_settings();
                    }
                    settings_ui::Out::SetPadPans(on) => {
                        self.map.pad_pans = on;
                        self.settings.trackpad_scroll = if on { "pan".into() } else { String::new() };
                        self.save_settings();
                    }
                    settings_ui::Out::SetKeymapPreset(p) => {
                        self.settings.keymap_preset = p.to_string();
                        self.keys = keymap::Keymap::new(&self.editor, self.settings.keymap.clone(), p);
                        self.apply_keys();
                    }
                    settings_ui::Out::SetAccent(c) => {
                        self.settings.accent_color = c.map(theme::to_hex).unwrap_or_default();
                        theme::set_colors(&ctx, c, theme::parse_hex(&self.settings.link_color));
                        self.save_settings();
                    }
                    settings_ui::Out::SetLink(c) => {
                        self.settings.link_color = c.map(theme::to_hex).unwrap_or_default();
                        theme::set_colors(&ctx, None, c);
                        self.save_settings();
                    }
                    settings_ui::Out::SetTheme(t) => {
                        self.settings.ui_theme = t.into();
                        theme::set_theme(&ctx, t);
                        self.save_settings();
                    }
                    settings_ui::Out::SetServer(key) if self.changes_mode(&key) => {
                        self.mode_change = Some(ModeChange { to: key, confirmed: false, then_off: None, then_link: None });
                    }
                    settings_ui::Out::SetServer(key) => {
                        self.settings.server = key;
                        self.editor.use_server(&self.settings);
                        self.sync_account();
                        self.server_background();
                        self.download_from = None;
                        self.save_settings();
                    }
                    settings_ui::Out::SetOverpass(url) => {
                        mapache_io::overpass::set_endpoint(&url);
                        self.settings.overpass = url;
                        self.save_settings();
                    }
                    settings_ui::Out::SetOverpassFallback(on) => {
                        mapache_io::overpass::set_fallback(on);
                        self.settings.overpass_no_fallback = !on;
                        self.save_settings();
                    }
                    settings_ui::Out::SetModeHelp(on) => {
                        self.settings.mode_help_off = !on;
                        self.save_settings();
                    }
                    settings_ui::Out::SetCheckUpdates(on) => {
                        self.settings.check_updates = on;
                        self.save_settings();
                        if on && self.start.open {
                            self.ask_updates(&ctx);
                        }
                    }
                    settings_ui::Out::SetTagHints(on) => {
                        self.settings.tag_hints_off = !on;
                        self.props.hints.on = on;
                        self.save_settings();
                    }
                    settings_ui::Out::SetRemote(on) => {
                        self.settings.remote_control_off = !on;
                        if on && self.remote.is_none() {
                            match remote::Remote::start(ctx.clone()) {
                                Ok(r) => {
                                    self.remote = Some(r);
                                    self.remote_error = None;
                                }
                                Err(e) => self.remote_error = Some(e),
                            }
                        }
                        if let Some(r) = &self.remote {
                            r.set_enabled(on);
                        }
                        self.save_settings();
                    }
                    settings_ui::Out::Validator(call) => {
                        self.run(call);
                        self.after_rules_change();
                    }
                    settings_ui::Out::SetMyRules(rules) => {
                        self.run(ActionCall::new("validator.set_my_rules", json!({ "rules": rules })));
                        self.after_rules_change();
                    }
                    settings_ui::Out::TestRule(rule) => {
                        let r = self.editor.run(&ActionCall::new("validator.test_rule", json!({ "rule": rule })));
                        self.settings_win.rule_test = Some(r.map(|v| {
                            let ids = v["ids"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default();
                            (v["count"].as_u64().unwrap_or(0) as usize, ids)
                        }));
                    }
                    settings_ui::Out::SetStyleOptions(path, options) => {
                        if options.is_empty() {
                            self.settings.style_options.remove(&path);
                        } else {
                            self.settings.style_options.insert(path.clone(), options);
                        }
                        self.styles.remove(&path);
                        self.restyle();
                        self.save_settings();
                    }
                    settings_ui::Out::SetStyleLayers(layers) => {
                        for old in &self.settings.style_layers {
                            if layers.iter().any(|l| l.id == old.id && l.options != old.options) {
                                self.styles.remove(&format!("layer:{}", old.id));
                            }
                            if !layers.iter().any(|l| l.id == old.id) {
                                if let Some(d) = mapache_editor::config::styles_dir() {
                                    let _ = std::fs::remove_dir_all(d.join(&old.id));
                                }
                                self.styles.remove(&format!("layer:{}", old.id));
                            }
                        }
                        self.settings.style_layers = layers;
                        self.restyle();
                        self.save_settings();
                    }
                    settings_ui::Out::SetIconRules(rules) => {
                        self.settings.icon_rules = rules;
                        self.apply_poi_settings();
                        self.save_settings();
                    }
                    settings_ui::Out::SetLanes(o) => {
                        self.settings.lanes_zoom = o.zoom;
                        self.settings.lanes_one_arrow = !o.repeat_arrows;
                        self.settings.lanes_arrow_every = (o.arrow_every != lanes_mesh::ARROW_EVERY_M).then_some(o.arrow_every);
                        self.settings.lanes_no_sign_lines = !o.sign_lines;
                        self.settings.lanes_bus_colour = o.bus;
                        self.settings.lanes_bike_colour = o.bike;
                        self.apply_lanes_look();
                        self.settings_unsaved = true;
                    }
                    settings_ui::Out::SetDrivingSide(side) => {
                        self.settings.driving_side = side;
                        self.editor.apply_settings(&self.settings);
                        self.props.refresh_inspectors();
                        self.map.lanes_read_again();
                        self.settings_unsaved = true;
                    }
                    settings_ui::Out::SetCentreColour(colour) => {
                        self.settings.lanes_centre_colour = colour;
                        self.editor.apply_settings(&self.settings);
                        self.props.refresh_inspectors();
                        self.map.lanes_read_again();
                        self.settings_unsaved = true;
                    }
                    settings_ui::Out::SetRoadWidths(w) => {
                        self.settings.sidewalk_road_widths = w;
                        self.editor.apply_settings(&self.settings);
                        self.preview = None;
                        self.settings_unsaved = true;
                    }
                    settings_ui::Out::SetModule(id, false) if self.editor.module_server_keys(&id).contains(&self.settings.server) => {
                        self.mode_change = Some(ModeChange { to: "dev".into(), confirmed: false, then_off: Some(id), then_link: None });
                    }
                    settings_ui::Out::SetModule(id, on) => self.set_module(id, on),
                    settings_ui::Out::SetLanguage(lang) => {
                        i18n::set(lang);
                        self.editor.set_language(lang);
                        self.settings.language = lang.to_string();
                        self.apply_keys();
                        self.update_title();
                    }
                    settings_ui::Out::SetStartWindow(on) => {
                        self.settings.start_window_off = !on;
                        self.save_settings();
                    }
                    settings_ui::Out::SetStartLayer(on) => {
                        self.settings.start_layer_off = !on;
                        self.save_settings();
                    }
                    settings_ui::Out::SetStartImagery(id) => {
                        self.settings.start_imagery = Some(id.unwrap_or_default());
                        self.save_settings();
                    }
                    settings_ui::Out::SetImageryKey(provider, key) => {
                        if key.is_empty() {
                            self.settings.imagery_keys.remove(&provider);
                        } else {
                            self.settings.imagery_keys.insert(provider, key);
                        }
                        self.imagery.keys = self.settings.imagery_keys.clone();
                        self.save_settings();
                    }
                    settings_ui::Out::SetMapillaryToken(t) => {
                        self.photos.set_mapillary_token(photos::mapillary_token(&t));
                        self.settings.mapillary_token = t;
                        self.save_settings();
                    }
                    settings_ui::Out::SetPanoramaxServer(s) => {
                        self.settings.panoramax_server = s.clone();
                        self.photos.set_panoramax(s);
                        self.save_settings();
                    }
                    settings_ui::Out::SetPanoramaxToken(t) => {
                        self.settings.panoramax_token = t.clone();
                        self.photos.set_panoramax_token(t);
                        self.save_settings();
                    }
                    settings_ui::Out::SignIn(key, user) => {
                        if let Some(s) = mapache_io::osm_auth::Server::in_table(&key) {
                            let want = self.account_named(&s.web, &user);
                            self.sign_in_job(s, mapache_io::osm_auth::SCOPES.to_string(), want);
                        }
                    }
                    settings_ui::Out::SignOut(key, user) => {
                        let web = mapache_io::osm_auth::Server::from_key(&key).map(|s| s.web).unwrap_or_default();
                        if let Some(a) = self.account_named(&web, &user) {
                            self.sign_out(&a);
                        }
                    }
                    settings_ui::Out::AddAccount(key, user) => {
                        let web = mapache_io::osm_auth::Server::from_key(&key).map(|s| s.web).unwrap_or_default();
                        match mapache_editor::config::add_account(&web, &user) {
                            Ok(a) => {
                                self.settings_win.add_error = None;
                                self.accounts = mapache_editor::config::load_accounts();
                                self.sync_account();
                                self.set_status(trf("Added {user}. Sign in with it to upload", &[("user", &a.user)]));
                            }
                            Err(e) => self.settings_win.add_error = Some(e),
                        }
                    }
                    settings_ui::Out::RemoveAccount(key, user) => {
                        let web = mapache_io::osm_auth::Server::from_key(&key).map(|s| s.web).unwrap_or_default();
                        if let Some(a) = self.account_named(&web, &user) {
                            match mapache_editor::config::remove_account(&a) {
                                Ok(()) => {
                                    if self.settings_win.sign_in_mismatch.as_ref().is_some_and(|(k, u, _)| *k == key && a.is(0, u)) {
                                        self.settings_win.sign_in_mismatch = None;
                                    }
                                    self.accounts = mapache_editor::config::load_accounts();
                                    self.sync_account();
                                    self.set_status(trf("{user} taken out of the list", &[("user", &a.user)]));
                                }
                                Err(e) => self.warn(e),
                            }
                        }
                    }
                    settings_ui::Out::MakeDefault(key, user) => {
                        let web = mapache_io::osm_auth::Server::from_key(&key).map(|s| s.web).unwrap_or_default();
                        if let Some(a) = self.account_named(&web, &user) {
                            match mapache_editor::config::make_default_account(&a) {
                                Ok(()) => {
                                    self.accounts = mapache_editor::config::load_accounts();
                                    self.sync_account();
                                }
                                Err(e) => self.warn(e),
                            }
                        }
                    }
                }
            }
        }

        let (pick, palette_tool) = self.palette.ui(&ctx, &self.editor);
        if palette_tool.is_some() {
            hovered_tool = palette_tool;
        }
        let mut goto = false;
        match pick {
            Some(Pick::Action(c)) => {
                goto = c.action == "selection.set";
                calls.push(c);
            }
            Some(Pick::App(id)) => app_cmds.push(id),
            Some(Pick::GoTo(b)) => self.zoom_target = Some(b),
            Some(Pick::Objects(text)) => self.object_win.show(Some(&text)),
            Some(Pick::Query(text)) => {
                self.query_win.text = text;
                self.query_win.show();
            }
            Some(Pick::Refused(why)) => self.set_status(why),
            None => {}
        }

        if let (Some(_), Some((_, Err(e))), false) = (&hovered_tool, &self.preview, column_hover || radial_why) {
            egui::Tooltip::always_open(ctx.clone(), egui::LayerId::background(), egui::Id::unique("preview_err"), egui::PopupAnchor::Pointer).show(|ui| {
                crate::ui::notice(ui, crate::ui::Status::Warning, e);
            });
        }
        if self.debug.hover_tool.is_some() {
            hovered_tool = self.debug.hover_tool.clone();
        }
        if hovered_tool != self.hovered_tool {
            self.hovered_tool = hovered_tool;
            ctx.request_repaint();
        }

        if !calls.is_empty() || !app_cmds.is_empty() {
            ctx.request_repaint();
        }
        for c in calls {
            let drawn = (matches!(c.action.as_str(), "draw.way" | "draw.node") && c.params.get("tags").is_none()).then(|| self.editor.layer().map(|l| l.selection_version()));
            self.run(c);
            if let Some(before) = drawn
                && let Some(l) = self.editor.layer()
                && before != Some(l.selection_version())
                && let [p] = l.selection()[..]
                && l.ds.tags(p).is_empty()
            {
                self.show_right = true;
                self.props.open_type_search(&self.editor);
            }
        }
        for id in app_cmds {
            self.run_app_command(id);
        }
        if goto {
            self.zoom_to_selection();
        }
        self.handle_events();
        self.sync_look();
        self.sync_zoom();
        self.revalidate();
        let idle = self.data_changed_at.elapsed() > std::time::Duration::from_secs(3) && self.loading.is_none();
        if let Some(e) = self.autosave.tick(&self.editor, idle) {
            self.warn(e);
        }
        if self.editor.layers().iter().any(|l| l.is_dirty()) {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
        let asked = self.props.preview_call.as_ref().or(self.map.click_preview.as_ref()).filter(|c| c.action.starts_with("tool.")).map(|c| format!("{}|{}", &c.action[5..], c.params));
        if asked != self.preview_asked {
            ctx.request_repaint();
        }
        self.had_focus = ctx.memory(|m| m.focused().is_some());
        self.start_window(&ctx);
        self.recovery_dialog(&ctx);
        self.quit_guard(&ctx);
        self.reset_guard(&ctx);
        self.merge_guard(&ctx);
        self.far_drag_guard(&ctx);
        self.mode_guard(&ctx);
        self.link_choice_guard(&ctx);
        let copied = ctx.output(|o| o.commands.iter().rev().find_map(|c| if let egui::OutputCommand::CopyText(t) = c { Some(t.clone()) } else { None }));
        if copied.is_some_and(|text| self.take_tag_text(text)) {
            ctx.request_repaint();
        }
    }
}

impl App {
    fn revalidate(&mut self) {
        if self.loading.is_some() || !self.editor.issues_stale() {
            return;
        }
        let quiet = std::time::Duration::from_millis(350);
        let since = self.data_changed_at.elapsed();
        if since < quiet {
            self.ctx.request_repaint_after(quiet - since);
            return;
        }
        let t = Instant::now();
        let n = self.editor.validate(mapache_validator::Scope::Changes).len();
        if std::env::var_os("MAPACHE_TIMING").is_some() {
            eprintln!("validate: {n} issues in {:.1} ms", t.elapsed().as_secs_f64() * 1000.0);
        }
        if self.wikidata_facts.is_none()
            && !self.settings.tag_hints_off
            && let Some(l) = self.editor.layer()
        {
            let ids = mapache_editor::wikidata_facts::wanted(&l.ds);
            if !ids.is_empty() {
                let (tx, rx) = std::sync::mpsc::channel();
                let ctx = self.ctx.clone();
                std::thread::spawn(move || {
                    if let Err(e) = mapache_editor::wikidata_facts::fetch(&ids) {
                        eprintln!("{e}");
                    }
                    let _ = tx.send(());
                    ctx.request_repaint();
                });
                self.wikidata_facts = Some(rx);
            }
        }
    }

    fn poll_wikidata_facts(&mut self) {
        if self.wikidata_facts.as_ref().is_some_and(|rx| rx.try_recv().is_ok()) {
            self.wikidata_facts = None;
            self.editor.invalidate_issues();
        }
    }

    fn handle_events(&mut self) {
        let ctx = self.ctx.clone();
        if self.editor.ignored.len() != self.settings.ignored_issues.len() || !self.settings.ignored_issues.iter().all(|k| self.editor.ignored.contains(k)) {
            self.settings.ignored_issues = self.editor.ignored.iter().cloned().collect();
            self.save_settings();
        }
        if std::mem::take(&mut self.checks_from_issues) {
            self.after_rules_change();
        }
        let mut said = false;
        for e in self.editor.take_events() {
            match e {
                Event::Message(m) => {
                    said = true;
                    self.set_status(m);
                }
                Event::Error(e) => {
                    if !self.status.0.contains(&i18n::tr_msg(&e)) {
                        self.warn(e);
                    }
                }
                Event::Show(action, v) if action.starts_with("view3d.") => {
                    let here = self.view3d_place();
                    self.view3d.apply(&action, &v, here);
                }
                Event::Show(action, v) if action.starts_with("shapes.") => {
                    let frame = v["at"].as_array().and_then(|a| Some((LatLon::checked(a.first()?.as_f64()?, a.get(1)?.as_f64()?)?, v["rotation"].as_f64()?)));
                    self.shapes_win.show_design(serde_json::from_value(v["design"].clone()).ok(), frame);
                }
                Event::Show(..) => {}
                Event::LayersChanged => {
                    self.map.layers_changed();
                    self.update_title();
                }
                Event::DataChanged => {
                    self.data_changed_at = Instant::now();
                    self.note_imagery_used();
                    self.preview = None;
                    self.props.refresh_inspectors();
                    self.update_title();
                    ctx.request_repaint();
                }
                Event::SelectionChanged => {
                    self.preview = None;
                    self.update_title();
                }
            }
        }
        let left = self.editor.layer_mut().is_some_and(mapache_editor::Layer::take_left_selection);
        let n = self.editor.layer().and_then(|l| Some(l.selection_history().previous()?.prims.iter().filter(|&&p| l.ds.is_live(p)).count())).unwrap_or(0);
        if left && !said && n > 1 {
            let how = keymap::display("selection.back").map_or_else(|| tr("Edit → Previous Selection").to_string(), |k| crate::icons::shortcut(&k));
            self.set_status(i18n::trnf("{n} object deselected, {how} selects it again", "{n} objects deselected, {how} selects them again", n, &[("how", &how)]));
        }
    }
}

fn status_shown(text: &str, said_for: u64, now: u64) -> bool {
    said_for == now || text.starts_with('⚠')
}

fn number_top(name: &str, min: f64, max: f64, limits: &[(&'static str, f64)]) -> f64 {
    limits.iter().find(|(n, _)| *n == name).map_or(max, |&(_, most)| ((most * 10.0).floor() / 10.0).clamp(min, max))
}

fn number_step(min: f64, max: f64) -> f64 {
    10f64.powf(((max - min) / 100.0).max(0.1).log10().floor())
}

struct LastTool {
    id: String,
    params: Value,
    limits: Vec<(&'static str, f64)>,
    selection: Vec<String>,
    layer: u64,
    step: usize,
    version: u64,
    at: Option<egui::Pos2>,
    applied: bool,
}

impl LastTool {
    fn current(&self, l: &mapache_editor::Layer) -> bool {
        l.uid == self.layer && l.history.len_done() == self.step && l.selection_version() == self.version
    }
}

fn before_after(l: &mapache_editor::Layer, p: Prim) -> Option<map::BeforeAfter> {
    let (h, ds) = (&l.history, &l.ds);
    let was = |n: mapache_core::NodeIdx| h.original_coord(n).unwrap_or_else(|| ds.coord(n));
    let mut ba = map::BeforeAfter::default();
    match p {
        Prim::Node(n) => ba.moved.push((h.original_coord(n)?, ds.coord(n))),
        Prim::Way(w) => {
            let now = &ds.way(w).nodes;
            let then = h.original_nodes(w).unwrap_or(now);
            ba.before = then.iter().map(|&n| was(n)).collect();
            let mut seen = rustc_hash::FxHashSet::default();
            for &n in now {
                if !seen.insert(n) {
                    continue;
                }
                if !then.contains(&n) {
                    ba.added.push(ds.coord(n));
                } else if let Some(from) = h.original_coord(n).filter(|&c| c != ds.coord(n)) {
                    ba.moved.push((from, ds.coord(n)));
                }
            }
            let mut gone = rustc_hash::FxHashSet::default();
            for &n in then {
                if !now.contains(&n) && gone.insert(n) {
                    ba.removed.push(was(n));
                }
            }
            if ba.added.is_empty() && ba.removed.is_empty() && ba.moved.is_empty() {
                return None;
            }
        }
        Prim::Relation(_) => return None,
    }
    Some(ba)
}

#[cfg(test)]
mod another_selection_tests {
    use super::*;

    #[test]
    fn the_status_goes_with_its_selection() {
        assert!(status_shown("81 objects selected", 4, 4));
        assert!(!status_shown("81 objects selected", 4, 5));
        assert!(status_shown("⚠ no layer", 4, 5));
    }

    #[test]
    fn the_tool_card_goes_with_another_selection() {
        let mut b = mapache_core::testkit::Builder::new();
        let a = Prim::Node(b.node(0.0, 0.0, &[]));
        let c = Prim::Node(b.node(0.0, 0.001, &[]));
        let mut l = mapache_editor::Layer::new("data", b.done(), None);
        l.select(vec![a]);
        let last = LastTool { id: "extend".into(), params: Value::Null, limits: Vec::new(), selection: Vec::new(), layer: l.uid, step: l.history.len_done(), version: l.selection_version(), at: None, applied: true };
        assert!(last.current(&l));
        l.select(vec![a]);
        assert!(last.current(&l), "the same selection");
        l.select(vec![c]);
        assert!(!last.current(&l));
        l.select(Vec::new());
        assert!(!last.current(&l));
    }
}

#[cfg(test)]
mod tag_clipboard_tests {
    use super::*;

    #[test]
    fn only_what_could_be_tags() {
        let tags = |t: &str| mapache_editor::tags_from_text(t).is_ok_and(|tags| tags.iter().all(|(k, v)| could_be_tag(k, v)));
        assert!(tags("highway=residential\nname=Calle 5 de Mayo\n"));
        assert!(!tags("https://www.openstreetmap.org/edit?editor=id#map=18/19.4/-99.1"));
        assert!(!tags("let x = 1;"));
        assert!(!tags(&format!("note={}", "a".repeat(256))));
        assert!(!tags("Calle 5 de Mayo"));
        assert!(!tags("FOO=\nBAR=1"));
    }

    #[test]
    fn what_names_objects() {
        assert!(names_objects("way 76883172"));
        assert!(names_objects("way 76883172\nnode 1\nrelation 2"));
        assert!(names_objects("w1, n2"));
        assert!(names_objects("https://www.openstreetmap.org/node/14478871320"));
        assert!(!names_objects("highway=residential\nref=w12"));
        assert!(!names_objects("source=https://www.openstreetmap.org/way/123"));
        assert!(!names_objects("Calle 5 de Mayo"));
        assert!(!names_objects("https://www.openstreetmap.org/#map=18/19.4/-99.1"));
        assert!(!names_objects(""));
    }
}

#[cfg(test)]
mod before_after_tests {
    use super::*;

    fn editor() -> Editor {
        let data = r#"<osm version="0.6">
          <node id="1" version="1" lat="0" lon="0"/><node id="2" version="1" lat="0" lon="0.001"/>
          <node id="3" version="1" lat="0.001" lon="0.001"/><node id="4" version="1" lat="0.001" lon="0"/>
          <way id="10" version="1"><nd ref="1"/><nd ref="2"/><nd ref="3"/><nd ref="4"/><nd ref="1"/><tag k="building" v="yes"/></way>
        </osm>"#;
        let (ds, _) = mapache_io::osm_xml::read(data.as_bytes()).unwrap();
        let mut ed = Editor::new();
        ed.add_layer(mapache_editor::Layer::new("work", ds, None));
        ed
    }

    #[test]
    fn a_scaled_way_shows_where_its_nodes_were() {
        let mut ed = editor();
        let w = ed.resolve("w10").unwrap();
        assert!(before_after(ed.layer().unwrap(), w).is_none(), "unchanged: nothing to show");
        ed.run(&ActionCall::new("selection.set", json!({ "ids": ["w10"] }))).unwrap();
        ed.run(&ActionCall::new("tool.scale", json!({ "percent": 150 }))).unwrap();
        let ba = before_after(ed.layer().unwrap(), w).expect("scaled: its old shape");
        assert_eq!(ba.moved.len(), 4, "its four corners moved");
        assert!(ba.added.is_empty() && ba.removed.is_empty());
        assert_eq!(ba.before.len(), 5);
        assert!(ba.moved.iter().any(|&(from, _)| from == LatLon::from_degrees(0.0, 0.001)), "from where n2 was");
    }

    #[test]
    fn a_removed_vertex_shows_where_it_was() {
        let mut ed = editor();
        let w = ed.resolve("w10").unwrap();
        ed.run(&ActionCall::new("selection.set", json!({ "ids": ["n4"] }))).unwrap();
        ed.run(&ActionCall::new("tool.delete", json!({}))).unwrap();
        let ba = before_after(ed.layer().unwrap(), w).expect("a vertex went");
        assert_eq!(ba.removed, vec![LatLon::from_degrees(0.001, 0.0)], "where n4 was");
        assert_eq!(ba.before.len(), 5, "the old line keeps it");
    }
}
