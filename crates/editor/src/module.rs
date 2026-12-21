use mapache_core::{DataSet, Prim};
use mapache_tools::Tool;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
pub struct ModuleInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub opt_in: bool,
    pub early: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Ok,
    Warning,
    Error,
    Info,
}

#[derive(Clone, Debug, Serialize)]
pub struct Row {
    pub icon: &'static str,
    pub text: String,
    pub detail: String,
    pub status: Status,
    #[serde(skip)]
    pub prims: Vec<Prim>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub indent: bool,
}

impl Row {
    pub fn new(icon: &'static str, text: impl Into<String>, status: Status, prims: Vec<Prim>) -> Row {
        Row { icon, text: text.into(), detail: String::new(), status, prims, indent: false }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Button {
    pub label: String,
    pub icon: &'static str,
    pub action: String,
    pub params: Value,
    pub enabled: bool,
    pub hint: String,
    pub new_row: bool,
    pub marks: Vec<Mark>,
    pub preview: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Item {
    pub icon: &'static str,
    pub badge: String,
    pub text: String,
    pub detail: String,
    pub status: Status,
    #[serde(skip)]
    pub prims: Vec<Prim>,
    pub buttons: Vec<Button>,
}

#[derive(Clone, Debug, Serialize)]
pub struct List {
    pub id: &'static str,
    pub title: String,
    pub count: usize,
    pub items: Vec<Item>,
    pub opens: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Mark {
    Path { points: Vec<[f64; 2]> },
    Spot { at: [f64; 2], label: String, status: Status },
    Gap { from: [f64; 2], to: [f64; 2] },
    Cut { at: [f64; 2], along: [f64; 2], to: Option<[f64; 2]> },
    Join { at: [f64; 2] },
}

#[derive(Clone, Debug, Serialize)]
pub struct MapMode {
    pub label: String,
    pub icon: &'static str,
    pub hint: String,
    pub action: String,
    pub anywhere: bool,
    pub start: bool,
    pub once: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Junction {
    pub arms: Vec<Arm>,
    pub turns: Vec<Turn>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Arm {
    pub id: String,
    pub label: String,
    pub bearing: f32,
    pub enter: bool,
    pub exit: bool,
    #[serde(skip)]
    pub prims: Vec<Prim>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnState {
    Allowed,
    No,
    Only,
    NotOnly,
    Impossible,
}

#[derive(Clone, Debug, Serialize)]
pub struct Turn {
    pub from: usize,
    pub to: usize,
    pub kind: &'static str,
    pub state: TurnState,
    pub detail: String,
    pub next: Option<Button>,
    #[serde(skip)]
    pub prims: Vec<Prim>,
}

#[derive(Clone, Debug, Serialize)]
pub struct StreetProfile {
    pub way: String,
    pub label: String,
    pub oneway: i8,
    pub lanes: Option<u32>,
    pub sides: [StreetSide; 2],
    pub action: String,
    pub default_offset: f32,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct StreetSide {
    pub presence: String,
    pub surface: Option<String>,
    pub width: Option<String>,
    pub smoothness: Option<String>,
    pub separate_nearby: bool,
    pub separate: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct Crossings {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<String>,
    pub arms: Vec<CrossingArm>,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pick: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct CrossingArm {
    pub id: String,
    pub label: String,
    pub bearing: f32,
    pub crossing: String,
    pub signals: String,
    pub markings: String,
    pub drawn: bool,
    pub kerbs: usize,
    pub kerb: String,
    pub tactile: String,
    pub ids: Vec<String>,
    #[serde(skip)]
    pub prims: Vec<Prim>,
}

#[derive(Clone, Debug, Serialize)]
pub struct GenerateForm {
    pub ways: Vec<String>,
    pub drawn: usize,
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BuildingForm {
    pub parts: bool,
    pub splittable: bool,
    pub count: usize,
    pub fields: Vec<BuildingField>,
    pub estimated_height: Option<f64>,
    pub drawn: Option<[f64; 3]>,
    pub roof_only: bool,
    pub host: Option<[f64; 3]>,
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BuildingField {
    pub key: &'static str,
    pub value: Option<String>,
    pub mixed: bool,
}

impl BuildingForm {
    pub fn value(&self, key: &str) -> Option<&str> {
        self.fields.iter().find(|f| f.key == key).and_then(|f| f.value.as_deref())
    }
    pub fn mixed(&self, key: &str) -> bool {
        self.fields.iter().any(|f| f.key == key && f.mixed)
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct LanesPanel {
    pub way: String,
    pub label: String,
    pub cycle_path: bool,
    pub oneway: i8,
    pub forward: Vec<PanelLane>,
    pub backward: Vec<PanelLane>,
    pub both_ways: u32,
    pub tagged: bool,
    pub split_guessed: bool,
    pub cycle: [Option<String>; 2],
    pub cycle_beside: [Option<String>; 2],
    pub cycle_width: [Option<f32>; 2],
    pub cycle_advisory: [bool; 2],
    pub cycle_protected_by_parking: [bool; 2],
    pub cycle_oneway: [Option<i8>; 2],
    pub parking: [PanelParking; 2],
    pub shoulder: [bool; 2],
    pub shoulder_width: [Option<f32>; 2],
    pub left_hand: bool,
    pub yellow_centre: bool,
    pub reversible: bool,
    pub lane_width: f32,
    pub placement: Option<(String, usize, i8)>,
    pub placement_transition: bool,
    pub divider: Option<String>,
    pub markings: Option<bool>,
    pub lanes_zero: bool,
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ConnectivityPanel {
    pub node: String,
    pub arms: Vec<ConnArm>,
    pub through: usize,
    pub links: Vec<(String, String, String)>,
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ConnArm {
    pub way: String,
    pub label: String,
    pub lanes_in: usize,
    pub lanes_out: usize,
    pub bw: bool,
    pub turns_in: Vec<Vec<String>>,
    pub dir: [f32; 2],
    pub width: f32,
    pub x_in: Vec<f32>,
    pub x_out: Vec<f32>,
    pub x_bw: Option<f32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PanelParking {
    pub kind: Option<String>,
    pub orientation: Option<String>,
    pub restriction: Option<String>,
    pub fee: Option<String>,
    pub maxstay: Option<String>,
    pub access: Option<String>,
    pub width: Option<f32>,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct PanelLane {
    pub turns: Vec<String>,
    pub bus: bool,
    pub bus_conditional: bool,
    pub conditional: bool,
    pub hov: bool,
    pub taxi: bool,
    pub motorcycle: bool,
    pub hgv_designated: bool,
    pub hgv_no: bool,
    pub closed_gore: bool,
    pub width: Option<f32>,
    pub change: String,
    pub access: Vec<String>,
    pub cycle: bool,
    pub uncounted: bool,
    pub no_cars: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct HoursForm {
    pub count: usize,
    pub ids: Vec<String>,
    pub fields: Vec<HoursField>,
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct HoursField {
    pub key: String,
    pub value: Option<String>,
    pub mixed: bool,
    pub week: Option<Vec<DayHours>>,
    pub unreadable: bool,
    pub seasons: Vec<HoursSeason>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoursSeason {
    pub months: String,
    pub week: Vec<DayHours>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum DayHours {
    Unset,
    Closed {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment: Option<String>,
    },
    Open {
        spans: Vec<[u16; 2]>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        comment: Option<String>,
    },
}

impl DayHours {
    pub const CLOSED: DayHours = DayHours::Closed { comment: None };

    pub fn open(spans: Vec<[u16; 2]>) -> DayHours {
        DayHours::Open { spans, comment: None }
    }

    pub fn comment(&self) -> Option<&str> {
        match self {
            DayHours::Open { comment, .. } | DayHours::Closed { comment } => comment.as_deref(),
            DayHours::Unset => None,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct BrandForm {
    pub status: String,
    pub kinds: Vec<BrandKind>,
    pub action: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrandKind {
    pub kind: String,
    pub matched: Option<BrandChoice>,
    pub changes: Vec<BrandChange>,
    pub options: Vec<BrandChoice>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrandChoice {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub wikidata: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct BrandChange {
    pub key: String,
    pub from: Option<String>,
    pub to: String,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Inspector {
    pub title: String,
    pub summary: String,
    pub rows: Vec<Row>,
    pub buttons: Vec<Button>,
    pub lists: Vec<List>,
    pub marks: Vec<Mark>,
    pub replaces_members: bool,
    pub map_modes: Vec<MapMode>,
    pub junction: Option<Junction>,
    pub profile: Option<StreetProfile>,
    pub crossings: Option<Crossings>,
    pub generate: Option<GenerateForm>,
    pub building: Option<BuildingForm>,
    pub lanes: Option<LanesPanel>,
    pub connectivity: Option<ConnectivityPanel>,
    pub hours: Option<HoursForm>,
    pub brand: Option<BrandForm>,
    pub corner: Option<Button>,
    pub first: bool,
    pub keys: Vec<&'static str>,
}

pub struct ActionContext<'a> {
    pub ds: Option<&'a DataSet>,
    pub selection: &'a [Prim],
    pub presets: &'a mapache_presets::PresetIndex,
    pub ignored: &'a std::collections::BTreeSet<String>,
    pub references: &'a [crate::ReferenceLayer],
    pub meshes: Option<&'a MeshSource<'a>>,
}

pub type MeshSource<'a> = dyn Fn(&Area3d, &dyn Fn(&str) -> bool) -> Vec<MeshJob> + 'a;

pub struct ActionOutput {
    pub value: Value,
    pub refresh: bool,
    pub show: bool,
}

impl ActionOutput {
    pub fn value(value: Value) -> Self {
        ActionOutput { value, refresh: false, show: false }
    }
    pub fn refresh(value: Value) -> Self {
        ActionOutput { value, refresh: true, show: false }
    }
    pub fn show(value: Value) -> Self {
        ActionOutput { value, refresh: false, show: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Layer3d {
    pub id: &'static str,
    pub name: &'static str,
    pub fallback: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area3d {
    pub origin: mapache_core::LatLon,
    pub min: [f64; 2],
    pub max: [f64; 2],
    pub below: bool,
    pub far: bool,
    pub relief: bool,
}

impl Area3d {
    pub fn around(center: mapache_core::LatLon, half: f64, below: bool) -> Area3d {
        Area3d { origin: center, min: [-half, -half], max: [half, half], below, far: false, relief: false }
    }

    pub fn holds(&self, p: [f64; 2]) -> bool {
        (self.min[0]..self.max[0]).contains(&p[0]) && (self.min[1]..self.max[1]).contains(&p[1])
    }

    pub fn frame(&self) -> mapache_core::geodesy::Flat {
        mapache_core::geodesy::Flat::new(self.origin)
    }

    pub fn bbox(&self, margin: f64) -> mapache_core::BBox {
        let f = self.frame();
        let (s, w) = f.to_deg([self.min[0] - margin, self.min[1] - margin]);
        let (n, e) = f.to_deg([self.max[0] + margin, self.max[1] + margin]);
        mapache_core::BBox::from_degrees(s, w, n, e)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face3d {
    Wall,
    Roof,
    Plain,
}

#[derive(Clone, Debug)]
pub struct Tri3d {
    pub p: [[f32; 3]; 3],
    pub color: [u8; 3],
    pub prim: Prim,
    pub face: Face3d,
    pub under: bool,
    pub guessed: bool,
}

#[derive(Clone, Debug)]
pub struct Edge3d {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub prim: Prim,
    pub floor: bool,
}

#[derive(Clone, Debug)]
pub struct Label3d {
    pub at: [f32; 3],
    pub prim: Prim,
}

#[derive(Clone, Debug, Default)]
pub struct Mesh3d {
    pub layer: &'static str,
    pub flat: bool,
    pub order: i32,
    pub rigid: bool,
    pub tris: Vec<Tri3d>,
    pub edges: Vec<Edge3d>,
    pub objects: usize,
    pub labels: Vec<Label3d>,
    pub seat_with: Vec<(Prim, Prim)>,
    pub feet: Vec<(Prim, Vec<[f32; 2]>)>,
    pub normals: Vec<[[f32; 3]; 3]>,
}

pub type MeshJob = Box<dyn FnOnce() -> Vec<Mesh3d> + Send>;

#[derive(Clone, Debug, PartialEq)]
pub struct Imagery {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    pub max_zoom: u8,
    pub attribution: &'static str,
}

pub trait Module: Send + Sync {
    fn info(&self) -> ModuleInfo;
    fn servers(&self) -> Vec<mapache_io::osm_auth::ServerInfo> {
        Vec::new()
    }
    fn imagery(&self) -> Vec<Imagery> {
        Vec::new()
    }
    fn earth_only(&self) -> bool {
        false
    }
    fn tools(&self) -> Vec<Box<dyn Tool>> {
        Vec::new()
    }
    fn actions(&self) -> Vec<crate::ActionSpec> {
        Vec::new()
    }
    fn run_action(&self, id: &str, _params: &Value, _cx: &ActionContext) -> Result<ActionOutput, String> {
        Err(format!("unknown action: {id}"))
    }
    fn checks(&self) -> Vec<mapache_validator::Check> {
        Vec::new()
    }
    fn check_catalog(&self) -> Vec<(&'static str, &'static str)> {
        Vec::new()
    }
    fn off_by_default(&self) -> Vec<&'static str> {
        Vec::new()
    }
    fn inspect(&self, _ds: &DataSet, _sel: &[Prim]) -> Option<Inspector> {
        None
    }
    fn layers_3d(&self) -> Vec<Layer3d> {
        Vec::new()
    }
    fn meshes(&self, _ds: &DataSet, _area: &Area3d, _layers: &[&'static str]) -> Option<MeshJob> {
        None
    }
    fn apply_settings(&self, _settings: &crate::config::Settings) {}
    fn set_language(&self, _lang: &str) {}

    fn set_on(&self, _on: bool) {}
}
