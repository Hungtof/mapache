use mapache_core::geodesy::Plane;
use mapache_core::highway::{crossing_kind as kind_of, old_crossing_kind};
use mapache_core::{Command, DataSet, Edit, LatLon, NodeIdx, Prim, WayIdx};
use mapache_editor::module::{CrossingArm, Crossings};
use mapache_tools::{Category, Output, Tool, ToolInfo};
use mapache_mod_turns::junction::{self, Arm};
use serde_json::Value;

pub fn meters(a: LatLon, b: LatLon) -> f64 {
    mapache_core::geodesy::distance(a, b)
}

pub fn offset(o: LatLon, east: f64, north: f64) -> LatLon {
    Plane::new(o).to_map([east, north])
}

pub fn local(o: LatLon, p: LatLon) -> (f64, f64) {
    let [x, y] = Plane::new(o).to_plane(p);
    (x, y)
}

pub const DEFAULT_WIDTHS: &[(&str, f64)] = &[
    ("motorway", 22.0),
    ("trunk", 18.0),
    ("primary", 12.0),
    ("secondary", 10.0),
    ("tertiary", 8.0),
    ("residential", 6.0),
    ("unclassified", 5.0),
    ("living_street", 5.0),
    ("other", 4.0),
];

static WIDTHS: std::sync::RwLock<Vec<(String, f64)>> = std::sync::RwLock::new(Vec::new());

pub fn set_road_widths(widths: impl IntoIterator<Item = (String, f64)>) {
    if let Ok(mut w) = WIDTHS.write() {
        *w = widths.into_iter().filter(|(_, v)| *v > 1.0 && *v < 60.0).collect();
    }
}

pub fn kind_width(kind: &str) -> f64 {
    if let Some(v) = WIDTHS.read().ok().and_then(|w| w.iter().find(|(k, _)| k == kind).map(|(_, v)| *v)) {
        return v;
    }
    DEFAULT_WIDTHS.iter().find(|(k, _)| *k == kind).map_or(4.0, |(_, v)| *v)
}

pub fn road_width(ds: &DataSet, w: WayIdx) -> f64 {
    let p = Prim::Way(w);
    if let Some(v) = mapache_core::highway::tagged_width(ds, w) {
        return v;
    }
    let kind = match ds.tag(p, "highway").unwrap_or("") {
        "road" => "residential",
        h => h.strip_suffix("_link").unwrap_or(h),
    };
    kind_width(if DEFAULT_WIDTHS.iter().any(|(k, _)| *k == kind) { kind } else { "other" })
}

pub use mapache_mod_turns::junction::arm_path;

#[derive(Clone, Debug)]
pub struct Found {
    pub node: NodeIdx,
    pub way: Option<WayIdx>,
}

impl Found {
    fn prims(&self) -> Vec<Prim> {
        std::iter::once(Prim::Node(self.node)).chain(self.way.map(Prim::Way)).collect()
    }
}

const LOOK: f64 = 35.0;

pub fn crossing_way_at(ds: &DataSet, n: NodeIdx) -> Option<WayIdx> {
    mapache_core::highway::crossings_at(ds, n, None).first().copied()
}

pub fn find(ds: &DataSet, n: NodeIdx, a: &Arm) -> Option<Found> {
    let path = arm_path(ds, n, a);
    let mut along = 0.0;
    for k in 1..path.len() {
        along += meters(ds.coord(path[k - 1]), ds.coord(path[k]));
        if along > LOOK {
            break;
        }
        let m = path[k];
        let p = Prim::Node(m);
        if is_crossing(ds, p) {
            return Some(Found { node: m, way: crossing_way_at(ds, m) });
        }
        if ds.parent_ways(m).into_iter().filter(|&w| crate::cuts(ds, w)).count() > 1 {
            break;
        }
    }
    None
}

fn arm_by_id<'a>(ds: &DataSet, junction: NodeIdx, arms: &'a [junction::Arm], id: &str) -> Option<&'a junction::Arm> {
    if let Some(a) = arms.iter().find(|a| a.id(ds) == id) {
        return Some(a);
    }
    let (w, n) = id.split_once('/')?;
    let way = ds.find_way(w.trim_start_matches('w').parse().ok()?)?;
    let node = ds.find_node(n.trim_start_matches('n').parse().ok()?)?;
    let nodes = &ds.way(way).nodes;
    let (j, k) = (nodes.iter().position(|&x| x == junction)?, nodes.iter().position(|&x| x == node)?);
    arms.iter().find(|a| {
        a.way == way && nodes.iter().position(|&x| x == a.next).is_some_and(|i| (i > j) == (k > j))
    })
}

pub fn kerbs(ds: &DataSet, w: WayIdx) -> Vec<NodeIdx> {
    ds.way(w).nodes.iter().copied().filter(|&k| ds.tag(Prim::Node(k), "barrier") == Some("kerb")).collect()
}

fn said(ds: &DataSet, p: Prim) -> (String, String) {
    let old = ds.tag(p, "crossing").unwrap_or("");
    let signals = ds.tag(p, "crossing:signals").unwrap_or(match old {
        "uncontrolled" => "no",
        _ if old_crossing_kind(old) == Some("traffic_signals") => "yes",
        _ => "",
    });
    let markings = ds.tag(p, "crossing:markings").unwrap_or(match old {
        "zebra" => "zebra",
        "marked" | "tiger" => "yes",
        "unmarked" => "no",
        _ => "",
    });
    (signals.to_string(), markings.to_string())
}

fn one(values: impl Iterator<Item = String>) -> String {
    let mut v: Vec<String> = values.collect();
    v.dedup();
    if v.len() > 1 { "mixed".into() } else { v.pop().unwrap_or_default() }
}

pub fn described(ds: &DataSet, id: String, label: String, bearing: f32, node: Option<NodeIdx>, way: Option<WayIdx>) -> CrossingArm {
    let prims: Vec<Prim> = node.map(Prim::Node).into_iter().chain(way.map(Prim::Way)).collect();
    let crossing = prims.iter().find_map(|&p| kind_of(ds, p)).unwrap_or("unknown").to_string();
    let says: Vec<(String, String)> = prims.iter().map(|&p| said(ds, p)).collect();
    let signals = one(says.iter().map(|s| s.0.clone()).filter(|v| !v.is_empty()));
    let markings = one(says.iter().map(|s| s.1.clone()).filter(|v| !v.is_empty()));
    let ks = way.map(|w| kerbs(ds, w)).unwrap_or_default();
    let of_kerbs = |k: &str| one(ks.iter().map(|&x| ds.tag(Prim::Node(x), k).unwrap_or("").to_string()));
    CrossingArm { id, label, bearing, crossing, signals, markings, drawn: way.is_some(), kerbs: ks.len(), kerb: of_kerbs("kerb"), tactile: of_kerbs("tactile_paving"), ids: ds.id_strings(prims.iter().copied()), prims }
}

pub fn panel(ds: &DataSet, n: NodeIdx) -> Crossings {
    let arms = junction::arms(ds, n);
    let node = Some(ds.osm_id(Prim::Node(n)).to_string());
    let arms = arms
        .iter()
        .filter(|a| crate::is_street(ds, a.way))
        .map(|a| {
            let (id, label, bearing) = (a.id(ds), junction::label(ds, a.way), a.bearing as f32);
            match find(ds, n, a) {
                Some(f) => described(ds, id, label, bearing, Some(f.node), f.way),
                None => CrossingArm {
                    id,
                    label,
                    bearing,
                    crossing: String::new(),
                    signals: String::new(),
                    markings: String::new(),
                    drawn: false,
                    kerbs: 0,
                    kerb: String::new(),
                    tactile: String::new(),
                    ids: vec![],
                    prims: vec![Prim::Way(a.way)],
                },
            }
        })
        .collect();
    Crossings { node, arms, action: "tool.crossing_set".into(), pick: None }
}

pub struct SetCrossing;

const TYPES: &[&str] = &["unmarked", "marked", "traffic_signals"];
const KERBS: &[&str] = &["lowered", "raised", "flush", "rolled", "no"];
const MARKINGS: &[&str] = &["yes", "no", "zebra", "lines", "ladder", "dashes", "dots", "surface", "pictograms", "ladder:skewed", "ladder:paired"];

impl Tool for SetCrossing {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "crossing_set",
            icon: "footprints",
            name: "Set a crossing",
            description: "Draw, change or remove the pedestrian crossing over a road at a junction (params: node, arm as \"w12/n34\", key and value: crossing (yes draws it, null removes it), signals (crossing:signals: yes, no), markings (crossing:markings: yes, no, zebra, lines, ladder…), kerb (its curbs: lowered, raised, flush, rolled, no), tactile (its curbs: yes, no), or type, both at once (unmarked, marked, traffic_signals; draws it when there is none). Null clears what isn't known. A crossing=* already there is kept, changed only when it says otherwise). With \"ids\" instead of node and arm, those crossings (their nodes and ways), wherever they are",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, _: &DataSet, _: &[Prim]) -> Result<(), String> {
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let key = mapache_tools::str_param(params, "key")?;
        let value = params.get("value").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty());
        let allowed: &[&str] = match key {
            "crossing" => &["yes"],
            "type" => TYPES,
            "signals" | "tactile" => &["yes", "no"],
            "markings" => MARKINGS,
            "kerb" => KERBS,
            k => return Err(format!("unknown key {k}")),
        };
        if let Some(v) = value.filter(|v| !allowed.contains(v)) {
            return Err(format!("{key} can't be {v}, only {}", allowed.join(", ")));
        }
        let mut cmd = Command::new("Set a crossing");
        if params.get("ids").is_some_and(|v| !v.is_null()) {
            let prims = mapache_tools::prims_param(ds, sel, params, "ids")?;
            if let Some(&p) = prims.iter().find(|&&p| !is_crossing(ds, p)) {
                return Err(format!("{} isn't a crossing", ds.osm_id(p)));
            }
            if key == "crossing" && value.is_some() {
                return Err("Drawing a crossing takes node and arm, not ids".into());
            }
            change(ds, &mut cmd, &prims, key, value)?;
            return Ok(Output { command: cmd, select: None });
        }
        let n = mapache_tools::node_param(ds, sel, params, "node", "Select a junction node")?;
        let arms = junction::arms(ds, n);
        let arm_id = mapache_tools::str_param(params, "arm")?;
        let arm = arm_by_id(ds, n, &arms, arm_id).ok_or_else(|| format!("no road {arm_id} at this junction"))?.clone();
        let found = find(ds, n, &arm);
        let removes = matches!(key, "crossing" | "type") && value.is_none();
        let on_it = found.as_ref().is_some_and(|f| !sel.is_empty() && sel.iter().all(|&p| p == Prim::Node(f.node) || Some(p) == f.way.map(Prim::Way)));
        let select = if on_it && !removes { None } else { Some(vec![Prim::Node(n)]) };
        let why = match (key, value) {
            ("crossing", Some(_)) => Some(Why::Asked),
            ("type", Some(v)) => Some(Why::Kind(v)),
            _ => None,
        };
        match found {
            Some(f) => {
                if key != "crossing" || removes {
                    change(ds, &mut cmd, &f.prims(), key, value)?;
                }
                if let Some(why) = why.filter(|_| f.way.is_none()) {
                    draw(ds, &mut cmd, n, &arms, &arm, Some(f.node), why, SETBACK, &crate::draw::Shape::default(), [None, None], [None, None]);
                    cmd.name = "Draw a crossing".into();
                }
            }
            None => match why {
                Some(why) => {
                    draw(ds, &mut cmd, n, &arms, &arm, None, why, SETBACK, &crate::draw::Shape::default(), [None, None], [None, None]);
                    cmd.name = "Draw a crossing".into();
                }
                None if removes => {}
                None => return Err("Draw the crossing first".into()),
            },
        }
        Ok(Output { command: cmd, select })
    }
}

fn change(ds: &mut DataSet, cmd: &mut Command, prims: &[Prim], key: &str, value: Option<&str>) -> Result<(), String> {
    match (key, value) {
        ("crossing" | "type", None) => {
            for f in founds(ds, prims)? {
                remove(ds, cmd, &f);
            }
            cmd.name = "Remove a crossing".into();
        }
        ("type", Some(v)) => retag_crossing(ds, cmd, prims, v),
        ("signals", _) => {
            say(ds, cmd, prims, "crossing:signals", value);
            cmd.name = "Set a crossing's traffic lights".into();
        }
        ("markings", _) => {
            say(ds, cmd, prims, "crossing:markings", value);
            cmd.name = "Set a crossing's markings".into();
        }
        _ => {
            let k = if key == "kerb" { "kerb" } else { "tactile_paving" };
            let nodes: Vec<NodeIdx> = prims.iter().filter_map(|p| p.way()).flat_map(|w| kerbs(ds, w)).collect();
            if nodes.is_empty() {
                return Err("This crossing has no curb nodes".into());
            }
            for kn in nodes {
                let tags = ds.tags_with(Prim::Node(kn), [(k, value)]);
                cmd.push(Edit::Tags { prim: Prim::Node(kn), tags });
            }
            cmd.name = "Set a crossing's curbs".into();
        }
    }
    Ok(())
}

fn founds(ds: &DataSet, prims: &[Prim]) -> Result<Vec<Found>, String> {
    let mut out: Vec<Found> = Vec::new();
    for &p in prims {
        let f = match p {
            Prim::Node(node) => Found { node, way: crossing_way_at(ds, node) },
            Prim::Way(w) => Found { node: road_node(ds, w).ok_or_else(|| format!("{} crosses no street", ds.osm_id(p)))?, way: Some(w) },
            _ => continue,
        };
        if !out.iter().any(|o| o.node == f.node && o.way == f.way) {
            out.push(f);
        }
    }
    Ok(out)
}

pub fn road_node(ds: &DataSet, w: WayIdx) -> Option<NodeIdx> {
    ds.way(w).nodes.iter().copied().find(|&m| ds.parent_ways(m).into_iter().any(|o| crate::is_street(ds, o)))
}

fn say(ds: &mut DataSet, cmd: &mut Command, prims: &[Prim], key: &str, value: Option<&str>) {
    for &p in prims {
        let (mut signals, mut markings) = said(ds, p);
        *(if key == "crossing:signals" { &mut signals } else { &mut markings }) = value.unwrap_or("").to_string();
        let mut c = vec![(key, value)];
        if ds.tag(p, "crossing").is_some_and(|old| !agrees(old, &signals, &markings)) {
            let now = match (signals.as_str(), markings.as_str()) {
                ("no", "") => Some("uncontrolled"),
                ("" | "no", "no") => Some("unmarked"),
                ("", "") => None,
                ("" | "no", _) => Some("marked"),
                _ => Some("traffic_signals"),
            };
            c.push(("crossing", now));
            let other = if key == "crossing:signals" { ("crossing:markings", markings.as_str()) } else { ("crossing:signals", signals.as_str()) };
            if !other.1.is_empty() {
                c.push((other.0, Some(other.1)));
            }
        }
        if value.is_some() && matches!(p, Prim::Node(_)) {
            c.extend(node_highway(ds, p));
        }
        let tags = ds.tags_with(p, c.iter().copied());
        cmd.push(Edit::Tags { prim: p, tags });
    }
}

fn agrees(old: &str, signals: &str, markings: &str) -> bool {
    match old {
        "no" | "unknown" => signals.is_empty() && markings.is_empty(),
        "marked" => !matches!(markings, "" | "no"),
        "zebra" | "tiger" => markings == "yes" || markings.starts_with("zebra"),
        "unmarked" => markings == "no",
        "uncontrolled" => signals == "no" && markings != "no",
        "informal" => matches!(signals, "" | "no") && matches!(markings, "" | "no"),
        _ => old_crossing_kind(old) != Some("traffic_signals") || !matches!(signals, "" | "no"),
    }
}

fn is_crossing(ds: &DataSet, p: Prim) -> bool {
    match p {
        Prim::Node(n) => ds.tag(p, "highway") == Some("crossing") || kind_of(ds, p).is_some() || crossing_way_at(ds, n).is_some(),
        Prim::Way(w) => mapache_core::highway::is_crossing_way(ds, w),
        _ => false,
    }
}

fn old_value(ds: &DataSet, p: Prim, v: &str) -> Option<String> {
    let old = ds.tag(p, "crossing")?;
    let other = matches!(old, "no" | "unknown") || old_crossing_kind(old).is_some_and(|k| k != v);
    Some(if other { v } else { old }.to_string())
}

fn kind_tags(ds: &DataSet, p: Prim, v: Option<&str>) -> [(&'static str, Option<String>); 3] {
    let now = |k: &str| ds.tag(p, k).map(str::to_string);
    let markings = match v {
        Some("unmarked") => Some("no".to_string()),
        Some("marked") => now("crossing:markings").filter(|m| m != "no").or(Some("yes".to_string())),
        _ => now("crossing:markings"),
    };
    let signals = match v {
        Some("traffic_signals") => now("crossing:signals").filter(|s| s != "no").or(Some("yes".to_string())),
        Some("marked" | "unmarked") => Some("no".to_string()),
        _ => now("crossing:signals"),
    };
    [("crossing", v.map_or_else(|| now("crossing"), |v| old_value(ds, p, v))), ("crossing:markings", markings), ("crossing:signals", signals)]
}

fn changes<'a>(t: &'a [(&'static str, Option<String>)]) -> Vec<(&'static str, Option<&'a str>)> {
    t.iter().map(|(k, v)| (*k, v.as_deref())).collect()
}

fn retag_crossing(ds: &mut DataSet, cmd: &mut Command, prims: &[Prim], v: &str) {
    for &p in prims {
        let kind = kind_tags(ds, p, Some(v));
        let mut c = changes(&kind);
        if matches!(p, Prim::Node(_)) {
            c.extend(node_highway(ds, p));
        }
        let tags = ds.tags_with(p, &c);
        cmd.push(Edit::Tags { prim: p, tags });
    }
}

fn node_highway(ds: &DataSet, p: Prim) -> Option<(&'static str, Option<&'static str>)> {
    ds.tag(p, "highway").is_none().then_some(("highway", Some("crossing")))
}

fn remove(ds: &mut DataSet, cmd: &mut Command, f: &Found) {
    if let Some(w) = f.way {
        cmd.push(ds.delete_edit(Prim::Way(w)));
        for &k in &ds.way(w).nodes.clone() {
            if k == f.node {
                continue;
            }
            let others = ds.ways_of(k).filter(|&o| o != w && ds.is_live(Prim::Way(o))).count();
            if others == 0 {
                cmd.push(ds.delete_edit(Prim::Node(k)));
            }
        }
    }
    let np = Prim::Node(f.node);
    let mut drop: Vec<(&str, Option<&str>)> = vec![("crossing", None), ("crossing:markings", None), ("crossing:signals", None), ("crossing_ref", None)];
    if ds.tag(np, "highway") == Some("crossing") {
        drop.push(("highway", None));
    }
    let tags = ds.tags_with(np, &drop);
    let bare = tags.is_empty();
    cmd.push(Edit::Tags { prim: np, tags });
    let roads: Vec<WayIdx> = ds.ways_of(f.node).filter(|&o| Some(o) != f.way && ds.is_live(Prim::Way(o))).collect();
    if bare && roads.len() == 1 && ds.relations_of(np).is_empty() {
        let w = roads[0];
        let ns = &ds.way(w).nodes;
        if ns.first() != Some(&f.node) && ns.last() != Some(&f.node) {
            let nodes: Vec<NodeIdx> = ns.iter().copied().filter(|&x| x != f.node).collect();
            cmd.push(Edit::WayNodes { way: w, nodes });
            cmd.push(ds.delete_edit(np));
        }
    }
}

pub fn draw_unreviewed(ds: &mut DataSet, cmd: &mut Command, n: NodeIdx, arms: &[Arm], arm: &Arm, setback: f64, shape: &crate::draw::Shape) {
    draw(ds, cmd, n, arms, arm, None, Why::Generated, setback, shape, [None, None], [None, None]);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_unreviewed_at(ds: &mut DataSet, cmd: &mut Command, n: NodeIdx, arms: &[Arm], arm: &Arm, setback: f64, shape: &crate::draw::Shape, ends: [Option<f64>; 2]) {
    draw(ds, cmd, n, arms, arm, None, Why::Generated, setback, shape, ends, [None, None]);
}

#[allow(clippy::too_many_arguments)]
pub fn draw_unreviewed_between(ds: &mut DataSet, cmd: &mut Command, n: NodeIdx, arms: &[Arm], arm: &Arm, setback: f64, shape: &crate::draw::Shape, ends: [Option<f64>; 2], across: [Option<f64>; 2]) {
    draw(ds, cmd, n, arms, arm, None, Why::Generated, setback, shape, ends, across);
}

pub use mapache_core::geodesy::bearing;

pub fn beside(ds: &DataSet, n: NodeIdx, bearing: f64, own: WayIdx, left: bool, shape: &crate::draw::Shape) -> Option<(f64, WayIdx)> {
    junction::arms(ds, n)
        .into_iter()
        .filter(|a| a.way != own && shape.cuts(ds, a.way))
        .map(|a| ((if left { bearing - a.bearing } else { a.bearing - bearing }).rem_euclid(360.0), a.way))
        .filter(|(d, _)| *d > 1.0)
        .min_by(|a, b| a.0.total_cmp(&b.0))
}

pub const WIDE: f64 = 160.0;

pub fn corner_along(angle: f64, own: f64, other: f64) -> Option<f64> {
    if !(10.0..=WIDE).contains(&angle) {
        return None;
    }
    let t = angle.to_radians();
    Some(((other + own * t.cos()) / t.sin()).max(0.0))
}

pub const SETBACK: f64 = 2.0;

pub fn stretch(ds: &DataSet, n: NodeIdx, arm: &Arm) -> f64 {
    let path = arm_path(ds, n, arm);
    let mut len = 0.0;
    for k in 1..path.len() {
        len += meters(ds.coord(path[k - 1]), ds.coord(path[k]));
        if ds.parent_ways(path[k]).into_iter().any(|o| o != arm.way && crate::cuts(ds, o)) {
            break;
        }
    }
    len
}

fn to_next_junction(ds: &DataSet, n: NodeIdx, arm: &Arm) -> Vec<NodeIdx> {
    let mut path = arm_path(ds, n, arm);
    if let Some(k) = path.iter().skip(1).position(|&m| ds.parent_ways(m).into_iter().any(|o| o != arm.way && crate::cuts(ds, o))) {
        path.truncate(k + 2);
    }
    path
}

fn layout(ds: &DataSet, n: NodeIdx, arm: &Arm, setback: f64, shape: &crate::draw::Shape, ends: [Option<f64>; 2]) -> Option<(f64, (f64, f64))> {
    let own = road_width(ds, arm.way) / 2.0 + shape.beyond;
    let end = |left: bool| -> Option<f64> {
        let (angle, x) = beside(ds, n, arm.bearing, arm.way, left, shape)?;
        let hx = road_width(ds, x) / 2.0;
        let from_it = ends[if left { 0 } else { 1 }].unwrap_or_else(|| (hx + setback).max(hx + shape.beyond));
        corner_along(angle, own, from_it).map(|v| v.clamp(1.0, 60.0))
    };
    let (mut tl, mut tr) = match (end(true), end(false)) {
        (Some(l), Some(r)) => (l, r),
        (Some(l), None) => (l, l),
        (None, Some(r)) => (r, r),
        (None, None) => return None,
    };
    let most = 2.0 * own * 50f64.to_radians().tan();
    if tl - tr > most {
        tr = tl - most;
    } else if tr - tl > most {
        tl = tr - most;
    }
    let (ua, un) = (tl - tr, 2.0 * own);
    let l = (ua * ua + un * un).sqrt();
    Some(((tl + tr) / 2.0, (ua / l, un / l)))
}

#[derive(Clone, Copy)]
enum Why<'a> {
    Generated,
    Asked,
    Kind(&'a str),
}

#[allow(clippy::too_many_arguments)]
fn draw(ds: &mut DataSet, cmd: &mut Command, n: NodeIdx, arms: &[Arm], arm: &Arm, at: Option<NodeIdx>, why: Why, setback: f64, shape: &crate::draw::Shape, ends: [Option<f64>; 2], across_at: [Option<f64>; 2]) {
    let start = cmd.edits.len();
    let generated = matches!(why, Why::Generated);
    let v = if let Why::Kind(v) = why { Some(v) } else { None };
    let path = if at.is_some() { arm_path(ds, n, arm) } else { to_next_junction(ds, n, arm) };
    let lay = layout(ds, n, arm, setback, shape, ends);
    let others = arms.iter().filter(|o| o.way != arm.way && shape.cuts(ds, o.way)).map(|o| road_width(ds, o.way) / 2.0).fold(0.0f64, f64::max);
    let known: Vec<f64> = ends.iter().flatten().copied().collect();
    let fallback = if known.is_empty() { others + setback.max(shape.beyond) } else { known.iter().sum::<f64>() / known.len() as f64 };
    let want = lay.map(|l| l.0).unwrap_or(fallback).clamp(3.0, 60.0);
    let (ua, un) = lay.map(|l| l.1).unwrap_or((0.0, 1.0));
    let (on_road, dir) = match at {
        Some(x) => {
            let k = path.iter().position(|&p| p == x).unwrap_or(1).max(1);
            let (a, b) = (ds.coord(path[k - 1]), ds.coord(path[k]));
            (x, local(a, b))
        }
        None => {
            let total = mapache_core::measure::path_length(ds, &path);
            if generated && want > total * 0.5 {
                return;
            }
            let want = want.min(total * 0.5);
            let plain = |m: NodeIdx| ds.parent_ways(m).len() == 1 && ds.node(m).tags.is_empty();
            let mut along = 0.0;
            let mut placed = None;
            for k in 1..path.len() {
                let (a, b) = (ds.coord(path[k - 1]), ds.coord(path[k]));
                let seg = meters(a, b);
                if along + seg >= want {
                    let t = ((want - along) / seg.max(1e-6)).clamp(0.0, 1.0);
                    let (dx, dy) = local(a, b);
                    if (1.0 - t) * seg < 1.5 && plain(path[k]) {
                        placed = Some((path[k], (dx, dy), None));
                    } else if t * seg < 1.5 && plain(path[k - 1]) {
                        placed = Some((path[k - 1], (dx, dy), None));
                    } else {
                        let p = offset(a, dx * t, dy * t);
                        let nn = ds.alloc_node(p);
                        placed = Some((nn, (dx, dy), Some((path[k - 1], path[k]))));
                    }
                    break;
                }
                along += seg;
            }
            let Some((node, d, insert)) = placed else { return };
            if let Some((before, after)) = insert {
                cmd.push(ds.create_edit(Prim::Node(node)));
                let mut nodes = ds.way(arm.way).nodes.clone();
                if mapache_tools::insert_between(&mut nodes, before, after, node) {
                    cmd.push(Edit::WayNodes { way: arm.way, nodes });
                }
            }
            (node, d)
        }
    };
    let kind = kind_tags(ds, Prim::Node(on_road), v);
    let mut c = changes(&kind);
    c.extend(node_highway(ds, Prim::Node(on_road)));
    let tags = ds.tags_with(Prim::Node(on_road), &c);
    cmd.push(Edit::Tags { prim: Prim::Node(on_road), tags });
    let len = (dir.0 * dir.0 + dir.1 * dir.1).sqrt().max(1e-9);
    let d = (dir.0 / len, dir.1 / len);
    let left = (-d.1, d.0);
    let across = (ua * d.0 + un * left.0, ua * d.1 + un * left.1);
    let slant = un.abs().max(0.3);
    let o = ds.coord(on_road);
    let half = road_width(ds, arm.way) / 2.0 / slant;
    let beyond = shape.beyond / slant;
    if generated {
        let k1 = offset(o, -across.0 * half, -across.1 * half);
        let k2 = offset(o, across.0 * half, across.1 * half);
        if crosses_a_street(ds, &[k1, k2], Some(arm.way)) {
            cmd.edits.truncate(start);
            return;
        }
    }
    let mut nodes = Vec::new();
    for s in [-1.0, 1.0] {
        let kerb_at = offset(o, across.0 * half * s, across.1 * half * s);
        let reach = across_at[if s > 0.0 { 0 } else { 1 }].map_or(half + beyond, |d| (d / slant).max(half + 0.3 / slant));
        let end_at = offset(o, across.0 * reach * s, across.1 * reach * s);
        let kerb = cmd.add_node(ds, kerb_at);
        let tags = ds.tags_with(Prim::Node(kerb), [("barrier", Some("kerb"))]);
        cmd.push(Edit::Tags { prim: Prim::Node(kerb), tags });
        let end = if crosses_a_street(ds, &[kerb_at, end_at], Some(arm.way)) {
            kerb
        } else {
            crossing_end_at(ds, end_at).or_else(|| join_sidewalk(ds, cmd, end_at)).unwrap_or_else(|| {
                cmd.add_node(ds, end_at)
            })
        };
        nodes.push((end, kerb));
    }
    let mut list = vec![nodes[0].0, nodes[0].1, on_road, nodes[1].1, nodes[1].0];
    list.dedup();
    let way = cmd.add_way(ds, list);
    let (signals, markings) = said(ds, Prim::Node(on_road));
    let mut c = vec![("highway", Some("footway")), ("footway", Some("crossing"))];
    if v.is_some() {
        c.extend(changes(&kind).into_iter().filter(|(k, _)| *k != "crossing"));
    } else {
        c.extend([("crossing:signals", &signals), ("crossing:markings", &markings)].map(|(k, v)| (k, Some(v.as_str()).filter(|v| !v.is_empty()))));
    }
    let tags = ds.tags_with(Prim::Way(way), &c);
    cmd.push(Edit::Tags { prim: Prim::Way(way), tags });
}

pub fn crosses_a_street(ds: &DataSet, line: &[LatLon], except: Option<WayIdx>) -> bool {
    let b = mapache_core::BBox::around(line.iter().copied());
    let o = line[0];
    let xy: Vec<(f64, f64)> = line.iter().map(|&p| local(o, p)).collect();
    ds.ways_in(&b).into_iter().filter(|&w| crate::is_street(ds, w) && Some(w) != except).any(|w| {
        let s: Vec<(f64, f64)> = ds.way(w).nodes.iter().map(|&n| local(o, ds.coord(n))).collect();
        s.windows(2).any(|q| {
            xy.windows(2).any(|a| {
                mapache_core::plane::line_crossing([a[0].0, a[0].1], [a[1].0, a[1].1], [q[0].0, q[0].1], [q[1].0, q[1].1]).is_some_and(|(t, u)| (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u))
            })
        })
    })
}

fn crossing_end_at(ds: &DataSet, p: LatLon) -> Option<NodeIdx> {
    let b = mapache_core::geodesy::grown(&mapache_core::BBox::point(p), 1.0);
    ds.ways_in(&b)
        .into_iter()
        .filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("crossing"))
        .flat_map(|w| {
            let ns = &ds.way(w).nodes;
            [ns.first().copied(), ns.last().copied()]
        })
        .flatten()
        .map(|e| (meters(ds.coord(e), p), e))
        .filter(|(d, _)| *d < 0.5)
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, e)| e)
}

fn join_sidewalk(ds: &mut DataSet, cmd: &mut Command, p: LatLon) -> Option<NodeIdx> {
    let hit = ds.nearest_segment(p, 4.0, |w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk"))?;
    let (w, i, q) = (hit.way, hit.i, hit.at);
    let ns = ds.way(w).nodes.clone();
    for &k in [ns[i], ns[i + 1]].iter() {
        if meters(ds.coord(k), q) < 1.0 {
            return Some(k);
        }
    }
    let nn = cmd.add_node(ds, q);
    let mut nodes = ns;
    nodes.insert(i + 1, nn);
    cmd.push(Edit::WayNodes { way: w, nodes });
    Some(nn)
}
