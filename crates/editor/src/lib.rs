mod actions;
pub mod clipboard;
pub mod module;
pub mod config;
pub mod conflict;
pub mod download;
pub mod grants;
pub use mapache_core::query;
pub mod replace;
pub mod review;
pub mod selection_history;
pub mod tasking;
pub mod upload;
pub mod wikidata_facts;

use std::path::PathBuf;

use mapache_core::{Command, DataSet, Edit, History, OsmId, Prim};
use mapache_presets::PresetIndex;
use mapache_tools::Tool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub use actions::{tag_wiki, tags_from_text, ActionSpec, Detached, Param};
pub use mapache_tools::{bbox, bbox_param, bool_param, lat_lon_params, latlon, latlon_param, num_param, str_param, u64_param};
pub use grants::Grants;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ActionCall {
    pub action: String,
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub params: Value,
}

impl ActionCall {
    pub fn new(action: impl Into<String>, params: Value) -> Self {
        ActionCall { action: action.into(), params }
    }
}

pub struct Layer {
    pub uid: u64,
    pub name: String,
    pub path: Option<PathBuf>,
    pub ds: DataSet,
    pub history: History,
    selection: Vec<Prim>,
    selection_version: u64,
    selections: selection_history::SelectionHistory,
    pub visible: bool,
    saved_at: Option<usize>,
    pub queries: Vec<(String, mapache_core::BBox)>,
}

fn next_selection_version() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

impl Layer {
    pub fn new(name: impl Into<String>, ds: DataSet, path: Option<PathBuf>) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let saved = path.is_some();
        Layer {
            uid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name: name.into(),
            path,
            ds,
            history: History::default(),
            selection: Vec::new(),
            selection_version: next_selection_version(),
            selections: Default::default(),
            visible: true,
            saved_at: saved.then_some(0),
            queries: Vec::new(),
        }
    }

    pub fn selection(&self) -> &[Prim] {
        &self.selection
    }

    pub fn selection_version(&self) -> u64 {
        self.selection_version
    }

    pub fn select(&mut self, sel: Vec<Prim>) -> bool {
        self.select_as(sel, selection_history::Change::Replace)
    }

    pub fn select_as(&mut self, sel: Vec<Prim>, change: selection_history::Change) -> bool {
        if self.selection == sel {
            return false;
        }
        self.selections.record(&sel, change);
        self.selection = sel;
        self.selection_version = next_selection_version();
        true
    }

    pub fn selection_history(&self) -> &selection_history::SelectionHistory {
        &self.selections
    }

    pub fn set_pins(&mut self, pins: Vec<selection_history::Pin>) {
        self.selections.set_pins(pins);
    }

    pub fn take_left_selection(&mut self) -> bool {
        self.selections.take_left()
    }

    fn select_from_history(&mut self, back: bool, index: Option<usize>) -> Option<usize> {
        let ds = &self.ds;
        let alive = |p: Prim| ds.is_live(p);
        let sel = match index {
            Some(i) => self.selections.restore(i, &alive)?,
            None => self.selections.step(back, &alive)?,
        };
        let n = sel.len();
        if self.selection != sel {
            self.selection = sel;
            self.selection_version = next_selection_version();
        }
        Some(n)
    }

    pub fn revert(&self, p: Prim) -> Option<Vec<Edit>> {
        let (ds, h) = (&self.ds, &self.history);
        let modified = |p: Prim| ds.meta(p).flags & mapache_core::flags::MODIFIED != 0;
        let mut edits = if modified(p) { h.revert(ds, p)? } else { Vec::new() };
        if let Prim::Way(w) = p {
            let mut seen = rustc_hash::FxHashSet::default();
            for &n in &ds.way(w).nodes {
                let np = Prim::Node(n);
                if seen.insert(n) && ds.tags(np).is_empty() && modified(np) {
                    edits.extend(h.revert(ds, np)?);
                }
            }
        }
        (!edits.is_empty()).then_some(edits)
    }

    pub fn prune_selection(&mut self) {
        let (ds, n) = (&self.ds, self.selection.len());
        self.selection.retain(|&p| ds.is_live(p));
        if self.selection.len() != n {
            self.selection_version = next_selection_version();
        }
    }

    pub fn server(&self) -> Option<&str> {
        self.ds.server.as_deref()
    }

    pub fn upload_blocker(&self, target: &mapache_io::osm_auth::Server) -> Option<String> {
        if let Some(u) = config::unsure_uploads().into_iter().find(|u| u.server == target.web) {
            return Some(format!(
                "an earlier upload may have reached changeset {} on {}, and it isn't known whether it did; check it first (Review → Check the changeset again), or new objects may be created twice",
                u.changeset, server_label(&target.web)
            ));
        }
        if self.ds.upload_never {
            return Some("this layer is marked never to be uploaded (reference data, such as a task's boundary)".into());
        }
        if let Some(from) = &self.ds.server
            && !mapache_io::osm_auth::same_world(from, &target.web)
        {
            return Some(format!("this layer's data comes from {0}, another map than {1}, so it can't be uploaded there", server_label(from), server_label(&target.web)));
        }
        if !self.ds.has_server_objects() || self.ds.server.as_deref() == Some(target.web.as_str()) {
            return None;
        }
        if self.ds.server.is_none() && crate::download::to_match(&self.ds).is_empty() {
            return None;
        }
        Some(match &self.ds.server {
            Some(from) => format!(
                "this layer's data comes from {}; it can't be uploaded to {} (its IDs don't exist there)",
                server_label(from),
                server_label(&target.web)
            ),
            None => format!("this layer's data comes from a file that doesn't say its server, so it can't be uploaded to {} until checked against it", server_label(&target.web)),
        })
    }
    pub fn squash_history(&mut self, since: usize, name: &str) -> bool {
        let squashed = self.history.squash(since, name);
        if squashed && self.saved_at.is_some_and(|s| s > since) {
            self.saved_at = None;
        }
        squashed
    }

    pub fn is_dirty(&self) -> bool {
        self.saved_at != Some(self.history.len_done())
    }
    pub fn has_unsaved_edits(&self) -> bool {
        self.is_dirty() && self.ds.has_changes_to_upload()
    }
    pub fn mark_unsaved(&mut self) {
        self.saved_at = None;
    }
}

pub struct ReferenceLayer {
    pub uid: u64,
    pub name: String,
    pub path: std::path::PathBuf,
    pub data: mapache_io::vector::VectorLayer,
    pub visible: bool,
    pub task: Option<tasking::TaskArea>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    LayersChanged,
    DataChanged,
    SelectionChanged,
    Message(String),
    Error(String),
    Show(String, serde_json::Value),
}

pub struct Editor {
    preview_allocs: Option<(u64, mapache_core::AllocMark, mapache_core::AllocMark)>,
    acting: Option<String>,
    layers: Vec<Layer>,
    active: Option<usize>,
    tools: Vec<Box<dyn Tool>>,
    tools_version: u64,
    tool_sections: Vec<(&'static str, Vec<mapache_tools::ToolInfo>)>,
    has_3d: bool,
    modules: Vec<(Box<dyn module::Module>, bool)>,
    pub presets: PresetIndex,
    user_presets: bool,
    events: Vec<Event>,
    journal: Vec<ActionCall>,
    references: Vec<ReferenceLayer>,
    ref_selection: Option<(usize, usize)>,
    issues: Vec<mapache_validator::Issue>,
    issues_for: Option<(u64, u64)>,
    object_issues: std::sync::Mutex<Option<((u64, u64, Prim), Vec<mapache_validator::Issue>)>>,
    pub ignored: std::collections::BTreeSet<String>,
    pub ignored_hidden: usize,
    pub accounts: Vec<Account>,
    pub server: mapache_io::osm_auth::Server,
    pub download_server: mapache_io::osm_auth::Server,
    pub clipboard: Option<clipboard::Clip>,
    pub view: View,
    pub conflicts: Vec<conflict::Conflict>,
    conflicts_layer: Option<u64>,
    batch_closed: Option<Vec<Layer>>,
}

#[derive(Clone, Debug, Default)]
pub struct View {
    pub style: String,
    pub filters: mapache_core::filter::FilterSet,
    pub version: u64,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Account {
    pub server: String,
    #[serde(default)]
    pub uid: u64,
    pub user: String,
    #[serde(default)]
    pub token: String,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub default: bool,
}

pub fn default_account<'a>(all: &'a [Account], web: &str) -> Option<&'a Account> {
    let here = || all.iter().filter(move |a| a.server == web);
    here().find(|a| a.default).or_else(|| here().find(|a| a.signed_in())).or_else(|| here().next())
}

pub fn default_index(all: &[Account], web: &str) -> Option<usize> {
    let d = default_account(all, web)?;
    all.iter().filter(|a| a.server == web && a.signed_in()).position(|a| a.same_as(d))
}

impl Account {
    pub fn from_token(server: &mapache_io::osm_auth::Server, token: String) -> Result<Account, String> {
        let (uid, user) = mapache_io::osm_auth::user_details(server, &token)?;
        let permissions = mapache_io::osm_auth::permissions(server, &token).unwrap_or_default();
        Ok(Account { server: server.web.clone(), uid, user, token, permissions, default: false })
    }

    pub fn same_as(&self, other: &Account) -> bool {
        self.server == other.server && self.is(other.uid, &other.user)
    }

    pub fn is(&self, uid: u64, user: &str) -> bool {
        if self.uid != 0 && uid != 0 { self.uid == uid } else { self.user.to_lowercase() == user.to_lowercase() }
    }

    pub fn signed_in(&self) -> bool {
        !self.token.is_empty()
    }

    pub fn can(&self, permission: &str) -> bool {
        self.permissions.iter().any(|p| p == permission)
    }
}

impl Account {
    pub fn server(&self) -> mapache_io::osm_auth::Server {
        server_by_web(&self.server)
    }
}

fn sections_of(tools: &[Box<dyn Tool>], modules: &[(Box<dyn module::Module>, bool)]) -> Vec<(&'static str, Vec<mapache_tools::ToolInfo>)> {
    use mapache_tools::Category;
    let by_module: Vec<(&'static str, Vec<&'static str>)> = modules
        .iter()
        .filter(|(_, on)| *on)
        .map(|(m, _)| (m.info().name, m.tools().iter().map(|t| t.info().id).collect()))
        .collect();
    let infos: Vec<mapache_tools::ToolInfo> = tools.iter().map(|t| t.info()).filter(|i| i.category != Category::Panel).collect();
    let of_module = |id: &str| by_module.iter().any(|(_, ids)| ids.contains(&id));
    let mut sections: Vec<(&'static str, Vec<mapache_tools::ToolInfo>)> = [Category::Edit, Category::Transform, Category::Geometry, Category::Topology, Category::Relations, Category::Transit]
        .into_iter()
        .map(|c| (c.label(), infos.iter().filter(|i| i.category == c && !of_module(i.id)).cloned().collect()))
        .collect();
    sections.extend(by_module.iter().map(|(name, ids)| (*name, infos.iter().filter(|i| ids.contains(&i.id)).cloned().collect())));
    sections.retain(|(_, list)| !list.is_empty());
    sections
}

impl Editor {
    pub fn account(&self, name: Option<&str>) -> Result<Account, String> {
        let mut here = self.accounts.iter().filter(|a| a.server == self.server.web && a.signed_in());
        match name.map(str::trim).filter(|n| !n.is_empty()) {
            None => match default_account(&self.accounts, &self.server.web) {
                None => Err("sign in to OpenStreetMap first".into()),
                Some(a) if !a.signed_in() => Err(format!("sign in as {} first (Settings → Services)", a.user)),
                Some(a) => Ok(a.clone()),
            },
            Some(n) => here.find(|a| a.is(0, n) || a.uid.to_string() == n).cloned().ok_or_else(|| format!("no account \"{n}\" signed in on the {}", self.server.name)),
        }
    }

    pub fn account_param(&self, p: &serde_json::Value) -> Result<Account, String> {
        let name = p.get("account").filter(|v| !v.is_null()).map(|v| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()));
        self.account(name.as_deref())
    }
}

pub fn upload_errors(ds: &DataSet, changes: &mapache_core::Changes) -> usize {
    let sent: std::collections::HashSet<Prim> = changes.all().collect();
    mapache_validator::validate(ds, mapache_validator::Scope::Changes)
        .iter()
        .filter(|i| i.severity == mapache_validator::Severity::Error && (i.prims.is_empty() || i.prims.iter().any(|p| sent.contains(p))))
        .count()
}

pub fn geojson(ds: &DataSet, prims: &[Prim]) -> serde_json::Value {
    let is_area = |ds: &DataSet, w: mapache_core::WayIdx| mapache_presets::geometry_of(ds, Prim::Way(w)) == mapache_presets::Geometry::Area;
    mapache_io::geojson::features(ds, prims, &is_area)
}

pub fn download_name(ds: &DataSet, area: &mapache_core::BBox) -> String {
    let flat = mapache_core::geodesy::Flat::new(area.center());
    const PLACES: &[&str] = &["neighbourhood", "quarter", "suburb", "hamlet", "village", "town", "city"];
    let place = ds
        .nodes_in(area)
        .into_iter()
        .filter(|&n| ds.tag(Prim::Node(n), "place").is_some_and(|p| PLACES.contains(&p)))
        .filter_map(|n| {
            let name = ds.tag(Prim::Node(n), "name")?;
            let [x, y] = flat.to_xy(ds.coord(n));
            Some((x.hypot(y), name.to_string()))
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, name)) = place {
        return name;
    }
    for key in ["addr:suburb", "addr:city"] {
        let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        let prims = ds.node_indices().map(Prim::Node).chain(ds.way_indices().map(Prim::Way));
        for p in prims.filter(|&p| ds.is_live(p)) {
            if let Some(v) = ds.tag(p, key) {
                *counts.entry(v).or_default() += 1;
            }
        }
        if let Some((v, _)) = counts.into_iter().max_by_key(|&(v, n)| (n, std::cmp::Reverse(v))) {
            return v.to_string();
        }
    }
    format!("Download {:.4}, {:.4}", area.center().lat(), area.center().lon())
}

#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct MergeReport {
    pub collisions: Vec<(String, String, String)>,
    pub kind: Option<(String, String)>,
    pub issues: Vec<(String, String)>,
}

impl MergeReport {
    pub fn is_empty(&self) -> bool {
        self.collisions.is_empty() && self.kind.is_none() && self.issues.is_empty()
    }
}

pub fn issue_key(ds: &DataSet, issue: &mapache_validator::Issue, all: bool) -> String {
    let kind = format!("{}|{}", issue_head(issue), issue.message);
    if all {
        return kind;
    }
    format!("{kind}|{}", issue_ids(ds, issue))
}

fn issue_head(issue: &mapache_validator::Issue) -> String {
    match &issue.source {
        Some(s) => format!("{}@{}/{}", issue.code, s.pack, s.rule),
        None => issue.code.to_string(),
    }
}

fn issue_ids(ds: &DataSet, issue: &mapache_validator::Issue) -> String {
    let mut ids: Vec<String> = ds.id_strings(issue.prims.iter().copied());
    ids.sort();
    ids.join(",")
}

pub fn is_ignored(ds: &DataSet, ignored: &std::collections::BTreeSet<String>, issue: &mapache_validator::Issue) -> bool {
    if ignored.is_empty() {
        return false;
    }
    if issue.source.is_none() {
        return ignored.contains(&issue_key(ds, issue, true)) || ignored.contains(&issue_key(ds, issue, false));
    }
    let head = format!("{}|", issue_head(issue));
    let ids = std::cell::OnceCell::new();
    ignored.range(head.clone()..).take_while(|k| k.starts_with(&head)).any(|k| match ignored_parts(k).1 {
        None => true,
        Some(these) => these == ids.get_or_init(|| issue_ids(ds, issue)).as_str(),
    })
}

pub fn ignored_parts(key: &str) -> (&str, Option<&str>) {
    let rest = key.split_once('|').map_or(key, |(_, r)| r);
    let is_id = |s: &str| s.len() > 1 && matches!(s.as_bytes()[0], b'n' | b'w' | b'r') && s[1..].trim_start_matches('-').parse::<u64>().is_ok();
    match rest.rsplit_once('|') {
        Some((title, ids)) if ids.split(',').all(is_id) => (title, Some(ids)),
        _ => (rest, None),
    }
}

pub use mapache_core::text::{trn, trnf};

pub fn server_label(web: &str) -> String {
    if web == mapache_io::osm_auth::Server::live().web {
        "openstreetmap.org".into()
    } else if web == mapache_io::osm_auth::Server::dev().web {
        "the OSM development server".into()
    } else {
        let s = mapache_io::osm_auth::Server::by_web(web);
        if s.name != s.web { s.name } else { web.trim_start_matches("https://").to_string() }
    }
}

pub fn server_by_web(web: &str) -> mapache_io::osm_auth::Server {
    mapache_io::osm_auth::Server::by_web(web)
}

impl Default for Editor {
    fn default() -> Self {
        Self::new()
    }
}

impl Editor {
    pub fn new() -> Self {
        Self::with_presets(PresetIndex::new(mapache_packs::manage::bundled_presets("en")), false)
    }

    pub fn for_user(lang: &str) -> Self {
        let mut ed = Self::with_presets(PresetIndex::default(), true);
        ed.presets.lang = lang.to_string();
        ed.rebuild_presets();
        ed
    }

    fn with_presets(presets: PresetIndex, user_presets: bool) -> Self {
        let settings = crate::config::Settings::load();
        mapache_io::overpass::set_endpoint(&settings.overpass);
        mapache_io::overpass::set_fallback(!settings.overpass_no_fallback);
        mapache_io::geocode::set_endpoint(settings.server().nominatim());
        mapache_io::osm_auth::set_in_use(&settings.server());
        mapache_mapcss::matching::set_real_places(mapache_io::osm_auth::on_earth);
        Editor {
            preview_allocs: None,
            acting: None,
            layers: Vec::new(),
            active: None,
            tools: mapache_tools::builtin(),
            tools_version: 0,
            tool_sections: sections_of(&mapache_tools::builtin(), &[]),
            has_3d: false,
            modules: Vec::new(),
            presets,
            user_presets,
            events: Vec::new(),
            journal: Vec::new(),
            references: Vec::new(),
            ref_selection: None,
            issues: Vec::new(),
            issues_for: None,
            object_issues: Default::default(),
            ignored: Default::default(),
            ignored_hidden: 0,
            accounts: Vec::new(),
            server: settings.server(),
            download_server: settings.download_server(),
            clipboard: None,
            view: View { style: "dark".into(), ..Default::default() },
            conflicts: Vec::new(),
            conflicts_layer: None,
            batch_closed: None,
        }
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }
    pub fn active_index(&self) -> Option<usize> {
        self.active
    }
    pub fn layer(&self) -> Option<&Layer> {
        self.active.map(|i| &self.layers[i])
    }
    pub fn layers_mut(&mut self) -> &mut [Layer] {
        &mut self.layers
    }
    pub fn layer_mut(&mut self) -> Option<&mut Layer> {
        self.active.map(|i| &mut self.layers[i])
    }
    pub fn with_layer<R>(&mut self, uid: u64, f: impl FnOnce(&mut Editor) -> R) -> Option<R> {
        let i = self.layers.iter().position(|l| l.uid == uid)?;
        let before = self.layer().map(|l| l.uid);
        self.active = Some(i);
        let r = f(self);
        if let Some(j) = before.and_then(|u| self.layers.iter().position(|l| l.uid == u)) {
            self.active = Some(j);
        }
        Some(r)
    }
    pub fn add_layer(&mut self, layer: Layer) -> usize {
        self.layers.push(layer);
        self.active = Some(self.layers.len() - 1);
        self.events.push(Event::LayersChanged);
        self.events.push(Event::DataChanged);
        self.events.push(Event::SelectionChanged);
        self.layers.len() - 1
    }

    pub fn references(&self) -> &[ReferenceLayer] {
        &self.references
    }
    pub fn references_mut(&mut self) -> &mut [ReferenceLayer] {
        &mut self.references
    }
    pub fn reference_selection(&self) -> Option<(usize, usize)> {
        self.ref_selection
    }
    pub fn selected_feature(&self) -> Option<&mapache_io::vector::Feature> {
        let (l, f) = self.ref_selection?;
        self.references.get(l)?.data.features.get(f)
    }

    pub fn add_module(&mut self, m: Box<dyn module::Module>, enabled: bool) {
        self.modules.push((m, enabled));
        self.rebuild_modules();
    }

    pub fn modules(&self) -> impl Iterator<Item = (module::ModuleInfo, bool)> + '_ {
        self.modules.iter().map(|(m, on)| (m.info(), *on))
    }

    pub fn set_module_enabled(&mut self, id: &str, on: bool) -> Result<(), String> {
        let m = self.modules.iter_mut().find(|(m, _)| m.info().id == id).ok_or(format!("no module {id}"))?;
        m.1 = on;
        self.rebuild_modules();
        Ok(())
    }

    pub fn layers_3d(&self) -> Vec<module::Layer3d> {
        let mut out: Vec<module::Layer3d> = Vec::new();
        for l in self.modules.iter().filter(|(_, on)| *on).flat_map(|(m, _)| m.layers_3d()) {
            match out.iter_mut().find(|o| o.id == l.id) {
                Some(o) if o.fallback && !l.fallback => *o = l,
                Some(_) => {}
                None => out.push(l),
            }
        }
        out
    }

    pub fn mesh_jobs(&self, area: &module::Area3d, on: impl Fn(&str) -> bool) -> Vec<module::MeshJob> {
        let Some(l) = self.layer() else { return Vec::new() };
        let chosen = self.layers_3d();
        self.modules
            .iter()
            .filter(|(_, on)| *on)
            .filter_map(|(m, _)| {
                let mine: Vec<&'static str> = m.layers_3d().into_iter().filter(|x| on(x.id) && chosen.contains(x)).map(|x| x.id).collect();
                if mine.is_empty() {
                    return None;
                }
                m.meshes(&l.ds, area, &mine)
            })
            .collect()
    }

    fn module_with_action(&self, id: &str) -> Option<usize> {
        self.modules.iter().position(|(m, on)| *on && m.actions().iter().any(|s| s.id == id))
    }

    fn rebuild_modules(&mut self) {
        for (m, on) in &self.modules {
            let servers = m.servers();
            mapache_io::osm_auth::set_sites(m.info().id, m.info().name, servers.iter().flat_map(|s| s.sites.clone()).collect());
            mapache_io::osm_auth::set_servers(m.info().id, if *on { servers } else { Vec::new() });
        }
        self.tools = mapache_tools::builtin();
        self.tools_version += 1;
        let mut checks = Vec::new();
        let mut catalog = Vec::new();
        let mut quiet = Vec::new();
        for (m, on) in &self.modules {
            m.set_on(*on);
            if *on {
                self.tools.extend(m.tools());
                checks.extend(m.checks());
                catalog.extend(m.check_catalog());
                quiet.extend(m.off_by_default());
            }
        }
        self.tool_sections = sections_of(&self.tools, &self.modules);
        self.has_3d = self.modules.iter().any(|(m, on)| *on && !m.layers_3d().is_empty());
        mapache_validator::set_checks(checks, catalog);
        mapache_validator::set_off_by_default(quiet);
        self.invalidate_issues();
    }

    pub fn module_checks(&self) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
        self.modules.iter().filter(|(_, on)| *on).map(|(m, _)| (m.info().name, m.check_catalog())).filter(|(_, c)| !c.is_empty()).collect()
    }

    pub fn module_server_keys(&self, id: &str) -> Vec<String> {
        self.modules.iter().filter(|(m, _)| m.info().id == id).flat_map(|(m, _)| m.servers()).map(|s| s.key).collect()
    }

    pub fn module_earth_only(&self, id: &str) -> bool {
        self.modules.iter().any(|(m, _)| m.info().id == id && m.earth_only())
    }

    pub fn module_imagery(&self) -> Vec<(module::Imagery, String)> {
        self.modules
            .iter()
            .filter(|(_, on)| *on)
            .flat_map(|(m, _)| {
                let world = m.servers().first().map_or_else(|| mapache_io::osm_auth::OSM_WORLD.to_string(), |s| s.world.clone());
                m.imagery().into_iter().map(move |i| (i, world.clone()))
            })
            .collect()
    }

    pub fn use_server(&mut self, settings: &config::Settings) {
        self.server = settings.server();
        self.download_server = settings.download_server();
        mapache_io::geocode::set_endpoint(self.server.nominatim());
        mapache_io::osm_auth::set_in_use(&self.server);
    }

    pub fn on_earth(&self) -> bool {
        mapache_io::osm_auth::on_earth(self.layer().and_then(|l| l.server()))
    }

    pub fn inspectors(&self) -> Vec<module::Inspector> {
        let Some(l) = self.layer() else { return Vec::new() };
        if l.selection.is_empty() {
            return Vec::new();
        }
        let mut list: Vec<module::Inspector> = self.modules.iter().filter(|(_, on)| *on).filter_map(|(m, _)| m.inspect(&l.ds, &l.selection)).collect();
        list.sort_by_key(|i| !i.first);
        list
    }

    pub fn tools(&self) -> &[Box<dyn Tool>] {
        &self.tools
    }

    pub fn tools_version(&self) -> u64 {
        self.tools_version
    }
    pub fn tool_sections(&self) -> &[(&'static str, Vec<mapache_tools::ToolInfo>)] {
        &self.tool_sections
    }

    pub fn has_3d(&self) -> bool {
        self.has_3d
    }
    pub fn tool(&self, id: &str) -> Option<&dyn Tool> {
        self.tools.iter().find(|t| t.info().id == id).map(|t| t.as_ref())
    }

    pub fn selection(&self) -> &[Prim] {
        self.layer().map_or(&[], |l| l.selection())
    }

    pub fn connected_pieces(&self, from: &[Prim]) -> mapache_core::pieces::Pieces {
        let Some(l) = self.layer() else { return Default::default() };
        let ds = &l.ds;
        let ways: Vec<mapache_core::WayIdx> = from.iter().filter_map(|p| p.way()).collect();
        let kinds: std::cell::RefCell<rustc_hash::FxHashMap<mapache_core::WayIdx, Option<mapache_presets::PresetRef>>> = Default::default();
        let kind = |w| *kinds.borrow_mut().entry(w).or_insert_with(|| self.presets.match_prim(ds, Prim::Way(w)));
        let tags = |w| {
            let mut t = ds.tag_vec(Prim::Way(w));
            t.sort();
            t
        };
        mapache_core::pieces::connected(ds, &ways, |a, b| {
            ds.tag(Prim::Way(a), "name") == ds.tag(Prim::Way(b), "name")
                && match (kind(a), kind(b)) {
                    (Some(x), Some(y)) => x == y,
                    (None, None) => tags(a) == tags(b),
                    _ => false,
                }
        })
    }
    pub fn set_selection(&mut self, sel: Vec<Prim>) {
        self.select_as(sel, selection_history::Change::Replace);
    }

    pub fn refine_selection(&mut self, sel: Vec<Prim>) {
        self.select_as(sel, selection_history::Change::Refine);
    }

    fn select_as(&mut self, sel: Vec<Prim>, change: selection_history::Change) {
        if let Some(l) = self.layer_mut()
            && l.select_as(sel, change)
        {
            self.events.push(Event::SelectionChanged);
        }
    }

    pub(crate) fn select_from_history(&mut self, back: bool, index: Option<usize>) -> Option<usize> {
        let n = self.layer_mut()?.select_from_history(back, index)?;
        self.events.push(Event::SelectionChanged);
        Some(n)
    }

    pub fn commit(&mut self, cmd: Command, select: Option<Vec<Prim>>) -> bool {
        self.preview_allocs = None;
        let by = self.acting.clone();
        let Some(l) = self.layer_mut() else { return false };
        let name = cmd.name.clone();
        if !l.history.commit_by(&mut l.ds, cmd, by) {
            return false;
        }
        if let Some(sel) = select {
            l.select(sel);
        }
        l.prune_selection();
        self.events.push(Event::DataChanged);
        self.events.push(Event::SelectionChanged);
        self.events.push(Event::Message(name));
        true
    }

    pub fn set_language(&mut self, lang: &str) {
        if self.presets.lang != lang {
            self.presets.lang = lang.to_string();
            self.rebuild_presets();
        }
        mapache_packs::manage::set_language(lang);
        for (m, _) in &self.modules {
            m.set_language(lang);
        }
        self.emit(Event::DataChanged);
    }

    pub fn apply_settings(&mut self, s: &config::Settings) {
        for (m, _) in &self.modules {
            m.apply_settings(s);
        }
    }

    pub fn load_user_presets(&mut self) {
        self.user_presets = true;
        self.rebuild_presets();
    }

    pub fn packs_changed(&mut self) {
        if self.user_presets {
            self.rebuild_presets();
        }
    }

    fn rebuild_presets(&mut self) {
        let lang = if self.presets.lang.is_empty() { "en".to_string() } else { self.presets.lang.clone() };
        let packs = if self.user_presets { mapache_packs::manage::enabled_presets(&lang) } else { mapache_packs::manage::bundled_presets(&lang) };
        self.presets = PresetIndex::new(packs);
        self.presets.lang = lang;
        mapache_validator::use_presets(&self.presets);
        mapache_validator::packs::register();
    }

    pub fn preview_tool(&mut self, id: &str, params: &Value) -> Result<(Command, Option<Vec<Prim>>), String> {
        let ti = self.tools.iter().position(|t| t.info().id == id).ok_or("unknown tool")?;
        mapache_tools::check_params(&self.tools[ti].info(), params)?;
        let l = self.active.ok_or("no data open")?;
        if let Some((uid, from, to)) = self.preview_allocs.take()
            && let Some(layer) = self.layers.iter_mut().find(|x| x.uid == uid)
        {
            layer.ds.forget_allocs(&from, &to);
        }
        let sel = self.layers[l].selection.clone();
        let from = self.layers[l].ds.alloc_mark();
        let out = self.tools[ti].run(&mut self.layers[l].ds, &sel, params);
        let to = self.layers[l].ds.alloc_mark();
        self.preview_allocs = Some((self.layers[l].uid, from, to));
        let out = out?;
        Ok((out.command, out.select))
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }
    pub fn journal(&self) -> &[ActionCall] {
        &self.journal
    }
    pub fn record(&mut self, call: ActionCall) {
        self.journal.push(call);
    }
    pub fn take_back_to(&mut self, done: usize) {
        if let Some(l) = self.layer_mut() {
            l.history.go_to(&mut l.ds, done);
            l.history.discard_redo();
            l.prune_selection();
            self.emit(Event::DataChanged);
            self.emit(Event::SelectionChanged);
        }
    }

    pub(crate) fn emit(&mut self, e: Event) {
        self.events.push(e);
    }

    pub fn issues(&self) -> &[mapache_validator::Issue] {
        match (self.layer(), self.issues_for) {
            (Some(l), Some((uid, _))) if l.uid == uid => &self.issues,
            _ => &[],
        }
    }

    pub fn invalidate_issues(&mut self) {
        self.issues_for = None;
        self.object_issues.lock().unwrap_or_else(|e| e.into_inner()).take();
    }

    pub fn object_issues(&self, p: Prim) -> Vec<mapache_validator::Issue> {
        let Some(l) = self.layer() else { return Vec::new() };
        let key = (l.uid, l.ds.generation(), p);
        let mut cache = self.object_issues.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, found)) = cache.as_ref()
            && *k == key
        {
            return found.clone();
        }
        let mut found = mapache_validator::validate_selected(&l.ds, p);
        found.retain(|i| i.severity == mapache_validator::Severity::Error || !is_ignored(&l.ds, &self.ignored, i));
        *cache = Some((key, found.clone()));
        found
    }

    pub fn merge_report(&mut self, source: Prim, target: Prim) -> Result<MergeReport, String> {
        let l = self.active.ok_or("no data open")?;
        let ds = &mut self.layers[l].ds;
        let cmd = mapache_tools::edit::merge::merge_into(ds, source, target)?;
        let collisions = mapache_tools::edit::merge::tag_collisions(ds, source, target);
        let kind = |ds: &DataSet| self.presets.match_prim(ds, target).map(|r| self.presets.get(r).name.clone());
        let around = |ds: &DataSet, also: Prim| {
            let mut v = vec![target];
            v.extend(ds.relations_of(target).iter().chain(ds.relations_of(also)).map(|&r| Prim::Relation(r)));
            v.sort();
            v.dedup();
            v
        };
        let ignored = |ds: &DataSet, i: &mapache_validator::Issue| is_ignored(ds, &self.ignored, i);
        let before_kind = kind(ds);
        let had: std::collections::BTreeSet<String> = mapache_validator::validate_objects(ds, &around(ds, source)).iter().map(|i| issue_key(ds, i, false)).collect();
        let undo = ds.apply_all(cmd.edits);
        let after_kind = kind(ds);
        let mut issues: Vec<(String, String)> = mapache_validator::validate_objects(ds, &around(ds, target))
            .iter()
            .filter(|i| !had.contains(&issue_key(ds, i, false)) && !ignored(ds, i))
            .map(|i| (i.message.clone(), i.detail.clone()))
            .collect();
        ds.apply_all(undo);
        issues.dedup();
        let kind = match (before_kind, after_kind) {
            (Some(a), Some(b)) if a != b && !ds.tags(target).is_empty() => Some((a, b)),
            _ => None,
        };
        Ok(MergeReport { collisions, kind, issues })
    }

    pub fn issues_stale(&self) -> bool {
        match self.layer() {
            Some(l) => self.issues_for != Some((l.uid, l.ds.generation())),
            None => false,
        }
    }

    pub fn validate(&mut self, scope: mapache_validator::Scope) -> &[mapache_validator::Issue] {
        let (issues, hidden, key) = match self.layer() {
            Some(l) => {
                let mut found = mapache_validator::validate_since(&l.ds, scope, Some(&l.history));
                let before = found.len();
                found.retain(|i| i.severity == mapache_validator::Severity::Error || !is_ignored(&l.ds, &self.ignored, i));
                let hidden = before - found.len();
                (found, hidden, Some((l.uid, l.ds.generation())))
            }
            None => (Vec::new(), 0, None),
        };
        self.ignored_hidden = hidden;
        self.issues = issues;
        self.issues_for = key;
        &self.issues
    }

    pub fn finish_upload(&mut self, changesets: &[u64], results: &[mapache_core::UploadResult], user: &str) {
        if results.is_empty() {
            return;
        }
        let Some(l) = self.layer_mut() else { return };
        l.ds.apply_upload(results, user);
        let base = l.history.base_of(&l.ds);
        l.history = mapache_core::History::default();
        l.history.set_base(base);
        l.prune_selection();
        let n = results.len();
        self.invalidate_issues();
        self.emit(Event::DataChanged);
        self.emit(Event::SelectionChanged);
        let msg = match changesets {
            [one] => format!("Uploaded {n} changes in changeset {one}"),
            many => {
                let k = many.len();
                format!("Uploaded {n} changes in {k} changesets")
            }
        };
        self.emit(Event::Message(msg));
    }

    pub fn conflict_query(&self) -> Option<(String, Vec<(mapache_core::OsmType, i64, u32)>)> {
        let l = self.layer()?;
        let api = l.ds.server.as_deref().map(server_by_web).unwrap_or_else(|| self.server.clone()).api();
        let c = l.ds.changes();
        let objs = c
            .modified
            .iter()
            .chain(&c.deleted)
            .map(|&p| (l.ds.osm_id(p), l.ds.meta(p).version))
            .filter(|(id, _)| id.id > 0)
            .map(|(id, v)| (id.kind, id.id, v))
            .collect();
        Some((api, objs))
    }

    pub fn load_conflicts(&mut self, fetched: mapache_io::conflicts::Fetched) -> (usize, usize) {
        let Some(l) = self.layer_mut() else { return (0, 0) };
        let uid = l.uid;
        let found = conflict::find(&mut l.ds, &fetched.current, &fetched.base);
        let (clean, open): (Vec<_>, Vec<_>) = found.into_iter().partition(|c| c.clashes.is_empty());
        let n = clean.len();
        self.apply_resolutions(clean);
        self.conflicts = open;
        self.conflicts_layer = Some(uid);
        self.emit(Event::DataChanged);
        (n, self.conflicts.len())
    }

    fn apply_resolutions(&mut self, done: Vec<conflict::Conflict>) {
        if done.is_empty() {
            return;
        }
        let Some(l) = self.layer_mut() else { return };
        let since = l.history.len_done();
        let mut cmd = mapache_core::Command::new("Merge server changes");
        let mut gone = Vec::new();
        for c in &done {
            let target = conflict::resolved(c);
            if !target.exists {
                gone.push(c.prim);
            }
            let (edits, ours_left) = conflict::edits_for(&mut l.ds, c.prim, &target, &c.theirs);
            let base = edits.iter().rev().find_map(|e| match e {
                Edit::Flags { prim, flags } if *prim == c.prim => Some(*flags),
                _ => None,
            });
            let modified = mapache_core::flags::MODIFIED;
            let base = base.unwrap_or(l.ds.meta(c.prim).flags);
            let flags = if ours_left { base | modified } else { base & !modified };
            cmd.edits.extend(edits);
            cmd.push(Edit::Version { prim: c.prim, version: c.theirs.version });
            cmd.push(Edit::Flags { prim: c.prim, flags });
        }
        self.commit(cmd, None);
        let by = self.acting.clone();
        if let Some(l) = self.layer_mut().filter(|_| !gone.is_empty()) {
            let mut out = mapache_core::Command::new("Merge server changes");
            out.edits = conflict::detach(&l.ds, &gone);
            if l.history.commit_by(&mut l.ds, out, by) {
                l.history.squash(since, "Merge server changes");
            }
        }
        self.invalidate_issues();
    }

    pub fn apply_conflicts(&mut self) -> usize {
        if self.layer().map(|l| l.uid) != self.conflicts_layer {
            self.conflicts.clear();
            return 0;
        }
        let (done, open): (Vec<_>, Vec<_>) = std::mem::take(&mut self.conflicts).into_iter().partition(|c| c.decided());
        let n = done.len();
        self.apply_resolutions(done);
        self.conflicts = open;
        self.emit(Event::DataChanged);
        n
    }

    pub fn osm_id(&self, p: Prim) -> Option<OsmId> {
        self.layer().map(|l| l.ds.osm_id(p))
    }
    pub fn resolve(&self, id: &str) -> Result<Prim, String> {
        let l = self.layer().ok_or("no data open")?;
        let oid: OsmId = id.parse()?;
        l.ds.find(oid).filter(|&p| l.ds.is_live(p)).ok_or_else(|| format!("{id} does not exist"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(xml: &str) -> DataSet {
        mapache_io::osm_xml::read(xml.as_bytes()).unwrap().0
    }

    #[test]
    fn ignore_keys_read_back() {
        assert_eq!(ignored_parts("crossing_ways|Buildings overlap"), ("Buildings overlap", None));
        assert_eq!(ignored_parts("fixme|Marked fixme|w-5,n12"), ("Marked fixme", Some("w-5,n12")));
        assert_eq!(ignored_parts("rule|a|b"), ("a|b", None));
        assert_eq!(ignored_parts("rule|a|b|w3"), ("a|b", Some("w3")));
        assert_eq!(ignored_parts("onto_required@city/street/name|City: name missing|w3"), ("City: name missing", Some("w3")));
    }

    #[test]
    fn a_packs_issue_stays_ignored_whatever_its_message() {
        use mapache_validator::{issue, Severity};
        let ds = data(r#"<osm><way id="3" version="1"/><way id="4" version="1"/></osm>"#);
        let w = |id| ds.find(OsmId { kind: mapache_core::OsmType::Way, id }).unwrap();
        let found = |message: &str, on: i64| issue(Severity::Warning, "onto_required", message, String::new(), vec![w(on)], None).from_rule("city", "street/name");
        let mut ignored = std::collections::BTreeSet::new();
        ignored.insert(issue_key(&ds, &found("City: name missing", 3), false));
        assert_eq!(ignored.first().unwrap(), "onto_required@city/street/name|City: name missing|w3");
        assert!(is_ignored(&ds, &ignored, &found("Ciudad: falta name", 3)));
        assert!(!is_ignored(&ds, &ignored, &found("City: name missing", 4)));
        assert!(!is_ignored(&ds, &ignored, &found("City: name missing", 3).from_rule("city", "street/ref")));
        ignored.insert(issue_key(&ds, &found("City: name missing", 3), true));
        assert!(is_ignored(&ds, &ignored, &found("Ciudad: falta name", 4)));
        let plain = |message: &str| issue(Severity::Warning, "fixme", message, String::new(), vec![w(3)], None);
        ignored.insert(issue_key(&ds, &plain("Marked fixme"), true));
        assert!(is_ignored(&ds, &ignored, &plain("Marked fixme")) && !is_ignored(&ds, &ignored, &plain("Other")));
    }

    #[test]
    fn reverting_puts_back_tags_and_places_only() {
        use serde_json::json;
        let mut ed = Editor::new();
        ed.add_layer(Layer::new("work", data(r#"<osm>
          <node id="1" version="1" lat="1" lon="1"><tag k="name" v="A"/></node>
          <node id="2" version="1" lat="2" lon="2" action="modify"><tag k="name" v="B"/></node>
          <node id="3" version="1" lat="3" lon="3"/>
          <way id="5" version="1"><nd ref="1"/><nd ref="2"/><tag k="highway" v="path"/></way>
          <way id="6" version="1"><nd ref="1"/><nd ref="3"/></way>
          <node id="8" version="1" lat="8" lon="8"/><node id="9" version="1" lat="9" lon="9"/>
          <way id="7" version="1"><nd ref="8"/><nd ref="9"/></way>
        </osm>"#), None));
        let l = ed.layer().unwrap();
        let Some(Prim::Node(n1)) = l.ds.find("n1".parse().unwrap()) else { panic!() };
        let was = l.ds.coord(n1);
        ed.run_id("edit.set_tags", json!({"ids": ["n1", "n2", "w5", "w6"], "tags": {"name": "C"}})).unwrap();
        ed.run_id("edit.set_coords", json!({"coords": {"n1": [1.5, 1.5]}})).unwrap();
        ed.run_id("edit.extend_way", json!({"way": "w5", "nodes": ["n3"]})).unwrap();
        ed.run_id("edit.revert", json!({"ids": ["n1"]})).unwrap();
        let l = ed.layer().unwrap();
        assert_eq!(l.ds.tag(Prim::Node(n1), "name"), Some("A"));
        assert_eq!(l.ds.coord(n1), was);
        assert!(!l.ds.changes().modified.contains(&Prim::Node(n1)));
        assert!(ed.run_id("edit.revert", json!({"ids": ["w5"]})).unwrap_err().contains("w5"));
        ed.run_id("edit.revert", json!({"ids": ["w6"]})).unwrap();
        assert!(ed.layer().unwrap().ds.tag(Prim::Way(ed.resolve("w6").unwrap().way().unwrap()), "name").is_none());
        let n8 = ed.resolve("n8").unwrap();
        let at = ed.layer().unwrap().ds.coord(n8.node().unwrap());
        ed.run_id("edit.set_coords", json!({"coords": {"n8": [8.5, 8.5]}})).unwrap();
        ed.run_id("edit.revert", json!({"ids": ["w7"]})).unwrap();
        let l = ed.layer().unwrap();
        assert_eq!(l.ds.coord(n8.node().unwrap()), at);
        assert!(!l.ds.changes().modified.contains(&n8));
        assert!(l.revert(ed.resolve("w7").unwrap()).is_none(), "nothing left to put back");
        ed.run_id("edit.undo", json!({})).unwrap();
        ed.run_id("edit.undo", json!({})).unwrap();
        assert!(ed.run_id("edit.revert", json!({"ids": ["n2"]})).is_err());
        ed.run_id("edit.undo", json!({})).unwrap();
        ed.run_id("edit.undo", json!({})).unwrap();
        let l = ed.layer().unwrap();
        assert_eq!(l.ds.tag(Prim::Node(n1), "name"), Some("C"));
        assert!(l.ds.changes().modified.contains(&Prim::Node(n1)));
        ed.run_id("edit.revert", json!({"ids": ["n1"]})).unwrap();
        ed.run_id("edit.set_tags", json!({"ids": ["n1"], "tags": {"name": "D"}})).unwrap();
        ed.run_id("edit.revert", json!({"ids": ["n1"]})).unwrap();
        let l = ed.layer().unwrap();
        assert_eq!((l.ds.tag(Prim::Node(n1), "name"), l.ds.coord(n1)), (Some("A"), was));
        assert!(!l.ds.changes().modified.contains(&Prim::Node(n1)));
    }

    #[test]
    fn what_an_upload_left_still_shows_what_changed() {
        use mapache_core::{Edit, LatLon, OsmType, UploadResult};
        let mut ed = Editor::new();
        ed.add_layer(Layer::new("work", data(r#"<osm><node id="1" version="1" lat="1" lon="1"><tag k="name" v="A"/></node><node id="2" version="1" lat="2" lon="2"><tag k="name" v="B"/></node></osm>"#), None));
        let l = ed.layer_mut().unwrap();
        let (Some(Prim::Node(n1)), Some(Prim::Node(n2))) = (l.ds.find("n1".parse().unwrap()), l.ds.find("n2".parse().unwrap())) else { panic!() };
        let was = l.ds.coord(n2);
        let (t1, t2) = (l.ds.tags_with(Prim::Node(n1), [("name", Some("C"))]), l.ds.tags_with(Prim::Node(n2), [("name", Some("D"))]));
        let mut cmd = Command::new("edit");
        cmd.push(Edit::Tags { prim: Prim::Node(n1), tags: t1 });
        cmd.push(Edit::Tags { prim: Prim::Node(n2), tags: t2 });
        cmd.push(Edit::Coord { node: n2, coord: LatLon::from_degrees(2.5, 2.5) });
        ed.commit(cmd, None);
        ed.layer_mut().unwrap().history.mark_mechanical();
        ed.finish_upload(&[7], &[UploadResult { kind: OsmType::Node, old_id: 1, new_id: Some(1), new_version: Some(2), changeset: 7 }], "me");
        let l = ed.layer().unwrap();
        assert!(!l.history.can_undo());
        assert!(l.history.original_tags(Prim::Node(n1)).is_none(), "uploaded: as it is now");
        let tags = l.history.original_tags(Prim::Node(n2)).unwrap();
        assert_eq!(tags.iter().map(|(k, v)| (l.ds.str(*k), l.ds.str(*v))).collect::<Vec<_>>(), [("name", "B")]);
        assert_eq!(l.history.original_coord(n2), Some(was));
        assert!(l.history.original_coord(n1).is_none());
        assert_eq!((l.history.touched_automatically(), l.history.mechanical_names()), (vec![Prim::Node(n2)], vec!["edit"]));
    }

    #[test]
    fn background_results_go_to_the_layer_they_were_asked_for() {
        let mut ed = Editor::new();
        ed.add_layer(Layer::new("asked", data(r#"<osm><node id="1" version="1" lat="1" lon="1"/></osm>"#), None));
        let asked = ed.layer().unwrap().uid;
        ed.add_layer(Layer::new("other", data(r#"<osm><node id="1" version="3" lat="2" lon="2"/></osm>"#), None));
        let other = ed.layer().unwrap().uid;
        let fresh = data(r#"<osm><node id="1" version="2" lat="1" lon="1"><tag k="name" v="New"/></node></osm>"#);
        assert!(ed.with_layer(asked, |ed| ed.apply_update(fresh, &[])).is_some());
        let name = |ed: &Editor, uid: u64| {
            let l = ed.layers().iter().find(|l| l.uid == uid).unwrap();
            l.ds.tag(l.ds.find(OsmId { kind: mapache_core::OsmType::Node, id: 1 }).unwrap(), "name").map(str::to_string)
        };
        assert_eq!(name(&ed, asked).as_deref(), Some("New"));
        assert_eq!(name(&ed, other), None);
        assert_eq!(ed.layer().unwrap().uid, other);
        assert!(ed.with_layer(u64::MAX, |_| unreachable!()).is_none());
    }

    struct Panel(&'static str, bool);
    impl module::Module for Panel {
        fn info(&self) -> module::ModuleInfo {
            module::ModuleInfo { id: self.0, name: self.0, description: "", opt_in: false, early: false }
        }
        fn inspect(&self, _: &DataSet, _: &[Prim]) -> Option<module::Inspector> {
            Some(module::Inspector { title: self.0.into(), first: self.1, ..Default::default() })
        }
    }

    #[test]
    fn a_panel_that_goes_first_comes_before_the_others() {
        let mut ed = Editor::new();
        for (name, first) in [("a", false), ("b", false), ("ontologies", true)] {
            ed.add_module(Box::new(Panel(name, first)), true);
        }
        ed.add_layer(Layer::new("l", data(r#"<osm><node id="1" version="1" lat="1" lon="1"/></osm>"#), None));
        let n = ed.layer().unwrap().ds.find(OsmId { kind: mapache_core::OsmType::Node, id: 1 }).unwrap();
        ed.set_selection(vec![n]);
        let titles: Vec<String> = ed.inspectors().into_iter().map(|i| i.title).collect();
        assert_eq!(titles, ["ontologies", "a", "b"]);
    }
}
