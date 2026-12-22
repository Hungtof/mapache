use std::collections::BTreeMap;

use mapache_core::{DataSet, Prim, WayIdx};

pub const TURNS: &[&str] = &["reverse", "sharp_left", "left", "slight_left", "through", "slight_right", "right", "sharp_right", "merge_to_left", "merge_to_right", "slide_left", "slide_right"];

pub fn turn_angle(turn: &str) -> Option<f64> {
    Some(match turn {
        "through" => 0.0,
        "slight_left" => -45.0,
        "slight_right" => 45.0,
        "left" => -90.0,
        "right" => 90.0,
        "sharp_left" => -135.0,
        "sharp_right" => 135.0,
        _ => return None,
    })
}

pub fn known_turn(v: &str) -> bool {
    v.is_empty() || v == "none" || TURNS.contains(&v)
}

pub type Turns = Vec<String>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lane {
    pub turns: Turns,
    pub bus: String,
    pub access: [String; MODES.len()],
    pub width: String,
    pub change: String,
    pub other: BTreeMap<String, String>,
    pub uncounted: bool,
    pub no_cars: bool,
    pub cycle: bool,
    pub bus_conditional: bool,
    pub conditional: bool,
    pub hov: bool,
    pub taxi: bool,
    pub motorcycle: bool,
    pub hgv_designated: bool,
    pub hgv_no: bool,
    pub closed_gore: bool,
}

pub const BIKE_M: f32 = 1.5;

impl Lane {
    pub fn metres(&self) -> Option<f32> {
        self.said_metres().or(self.cycle.then_some(BIKE_M))
    }

    pub fn said_metres(&self) -> Option<f32> {
        mapache_core::measure::metres(&self.width).map(|m| m as f32).filter(|m| *m > 0.0)
    }

    fn value(&self, prefix: &str, bus_key: &str) -> &str {
        match prefix {
            "width" => &self.width,
            "change" => &self.change,
            p if p == bus_key => &self.bus,
            p => match MODES.iter().position(|m| *m == p) {
                Some(m) => &self.access[m],
                None => self.other.get(p).map_or("", String::as_str),
            },
        }
    }

    fn set(&mut self, prefix: &str, bus_key: &str, v: &str) {
        match prefix {
            "turn" => self.turns = turns(v),
            "width" => self.width = v.into(),
            "change" => self.change = v.into(),
            p if p == bus_key => self.bus = v.into(),
            p => match MODES.iter().position(|m| *m == p) {
                Some(m) => self.access[m] = v.into(),
                None => {
                    self.other.insert(p.into(), v.into());
                }
            },
        }
    }

    fn judge(&mut self, bus_key: &str) {
        let is = |prefix: &str, values: &[&str]| values.contains(&self.value(prefix, bus_key));
        let open = ["bus", "psv", "motor_vehicle", "motorcar", "taxi", "hgv", "goods", "hov"].iter().any(|m| is(m, &["yes", "designated", "permissive", "destination", "delivery"]));
        let barred = ["access", "vehicle", "motor_vehicle", "motorcar"].iter().any(|m| is(m, &["no"]));
        let painted = is("cycleway", &["lane", "track", "opposite_lane", "opposite_track"]);
        let bikes = painted || is("bicycle", &["designated", "official"]);
        let motorcycles = is("motorcycle", &["designated"]);
        let ridden = bikes || is("bicycle", &["yes"]);
        let hov = is("hov", &["designated", "only"]);
        let taxi = is("taxi", &["designated", "only"]);
        let hgv_designated = is("hgv", &["designated", "only"]);
        let hgv_no = is("hgv", &["no"]);
        let closed_gore = !open && !ridden && !motorcycles && (is("access", &["no"]) || is("vehicle", &["no"]));
        self.no_cars = !open && (barred || bikes);
        self.cycle = !open && !motorcycles && (painted || barred && ridden);
        self.hov = hov;
        self.taxi = taxi;
        self.motorcycle = motorcycles;
        self.hgv_designated = hgv_designated;
        self.hgv_no = hgv_no;
        self.closed_gore = closed_gore;
    }

    fn plain(&self) -> bool {
        self.turns.iter().all(|t| t == "through") && !self.is_bus() && self.access.iter().all(String::is_empty)
    }
}

pub const MODES: [&str; 5] = ["access", "motor_vehicle", "hgv", "taxi", "bicycle"];

const OTHER: &[&str] =
    &["bus", "psv", "vehicle", "motorcar", "motorcycle", "goods", "hov", "foot", "cycleway", "destination", "destination:ref", "maxspeed", "minspeed", "maxweight", "maxheight", "surface"];

fn has_field(prefix: &str, bus_key: &str) -> bool {
    matches!(prefix, "turn" | "width" | "change") || prefix == bus_key || MODES.contains(&prefix)
}

fn by_lane(prefix: &str) -> bool {
    matches!(prefix, "turn" | "width" | "change") || MODES.contains(&prefix) || OTHER.contains(&prefix)
}

pub fn is_access(prefix: &str) -> bool {
    MODES.contains(&prefix) || matches!(prefix, "vehicle" | "motorcar" | "motorcycle" | "goods" | "hov" | "foot")
}

fn not_its_lanes(prefix: &str) -> bool {
    let first = prefix.split(':').next().unwrap_or("");
    matches!(first, "source" | "note" | "fixme" | "description" | "proposed" | "construction" | "planned" | "disused" | "abandoned" | "razed" | "demolished" | "removed" | "was" | "old" | "piste" | "sidewalk" | "footway" | "parking") || prefix.starts_with("cycleway:")
}

pub fn lanes_in(v: &str) -> usize {
    v.split('|').count()
}

fn lane_keys(ds: &DataSet, p: Prim, dirs: &[&str]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for d in dirs {
        let suffix = suffixed(":lanes", d);
        for (k, _) in ds.tag_pairs(p) {
            let Some(prefix) = k.strip_suffix(&suffix).filter(|q| !q.is_empty() && !not_its_lanes(q)) else { continue };
            if !out.iter().any(|(q, _)| q == prefix) {
                out.push((prefix.to_string(), k.to_string()));
            }
        }
    }
    out
}

pub fn counting_keys(ds: &DataSet, p: Prim, dir: &str) -> Vec<(String, String)> {
    lane_keys(ds, p, &[dir]).into_iter().filter(|(q, _)| by_lane(q)).collect()
}

fn suffixed(key: &str, dir: &str) -> String {
    if dir.is_empty() { key.to_string() } else { format!("{key}:{dir}") }
}

pub const ACCESS_VALUES: &[&str] = &["yes", "no", "designated", "permissive", "destination", "delivery"];

impl Lane {
    pub fn is_bus(&self) -> bool {
        self.bus == "designated"
    }
}

pub const CHANGES: &[&str] = &["yes", "no", "not_left", "not_right"];

pub const CYCLEWAYS: &[&str] = &["lane", "track", "shared_lane", "share_busway", "separate", "no"];

pub const PARKINGS: &[&str] = &["lane", "street_side", "on_kerb", "half_on_kerb", "shoulder", "separate", "yes", "no"];

pub const ORIENTATIONS: &[&str] = &["parallel", "diagonal", "perpendicular"];

pub const RESTRICTIONS: &[&str] = &["no_parking", "no_stopping", "no_standing", "loading_only", "charging_only"];

pub const PARKING_ACCESS: &[&str] = &["yes", "private", "no"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Parking {
    pub kind: Option<String>,
    pub orientation: Option<String>,
    pub restriction: Option<String>,
    pub fee: Option<String>,
    pub maxstay: Option<String>,
    pub access: Option<String>,
    pub width: Option<f32>,
}

const PARKING_DETAILS: [&str; 5] = ["orientation", "restriction", "fee", "maxstay", "access"];

impl Parking {
    fn detail(&self, k: &str) -> Option<&String> {
        match k {
            "orientation" => self.orientation.as_ref(),
            "restriction" => self.restriction.as_ref(),
            "fee" => self.fee.as_ref(),
            "maxstay" => self.maxstay.as_ref(),
            _ => self.access.as_ref(),
        }
    }
    fn detail_mut(&mut self, k: &str) -> &mut Option<String> {
        match k {
            "orientation" => &mut self.orientation,
            "restriction" => &mut self.restriction,
            "fee" => &mut self.fee,
            "maxstay" => &mut self.maxstay,
            _ => &mut self.access,
        }
    }
}

impl Parking {
    pub fn parks(&self) -> bool {
        matches!(self.kind.as_deref(), Some("lane" | "street_side" | "on_kerb" | "half_on_kerb" | "shoulder" | "yes"))
    }
    pub fn depth(&self) -> f32 {
        self.width.filter(|&w| w > 0.5 && w < 10.0).unwrap_or_else(|| parking_depth(self.orientation.as_deref()))
    }
}

pub fn parking_depth(orientation: Option<&str>) -> f32 {
    match orientation {
        Some("perpendicular") => 5.0,
        Some("diagonal") => 4.5,
        _ => 2.0,
    }
}

pub fn read_parking(ds: &DataSet, p: Prim) -> [Parking; 2] {
    ["left", "right"].map(|s| {
        let get = |k: &str| ds.tag(p, &format!("parking:{s}{k}")).or(ds.tag(p, &format!("parking:both{k}"))).map(str::to_string);
        if let Some(kind) = get("") {
            let mut park = Parking { kind: Some(kind), ..Default::default() };
            for k in PARKING_DETAILS {
                *park.detail_mut(k) = get(&format!(":{k}"));
            }
            park.width = get(":width").and_then(|v| mapache_core::measure::metres(&v.replace(',', "."))).map(|m| m as f32).filter(|&m| m > 0.5 && m < 10.0);
            return park;
        }
        let mut park = read_old_parking(ds, p, s);
        let cond = |k: &str| ds.tag(p, &format!("parking:condition:{s}{k}")).or(ds.tag(p, &format!("parking:condition:both{k}")));
        match cond("") {
            Some("free") => park.fee = Some("no".into()),
            Some("ticket" | "disc") => park.fee = Some("yes".into()),
            Some("residents" | "customers" | "private") => park.access = Some("private".into()),
            Some("loading") => park.restriction = Some("loading_only".into()),
            Some(r @ ("no_parking" | "no_stopping" | "no_standing")) => park.restriction = Some(r.into()),
            _ => {}
        }
        if let Some(m) = cond(":maxstay") {
            park.maxstay = Some(m.into());
        }
        park
    })
}

fn read_old_parking(ds: &DataSet, p: Prim, s: &str) -> Parking {
    {
        let old = ds.tag(p, &format!("parking:lane:{s}")).or(ds.tag(p, "parking:lane:both"));
        match old {
            Some(o @ ("parallel" | "diagonal" | "perpendicular")) => {
                let place = ds.tag(p, &format!("parking:lane:{s}:{o}")).or(ds.tag(p, &format!("parking:lane:both:{o}")));
                let kind = match place {
                    Some("half_on_kerb") => "half_on_kerb",
                    Some("on_kerb") => "on_kerb",
                    Some("lay_by" | "street_side") => "street_side",
                    Some("shoulder") => "shoulder",
                    _ => "lane",
                };
                Parking { kind: Some(kind.into()), orientation: Some(o.into()), ..Default::default() }
            }
            Some(r @ ("no_parking" | "no_stopping" | "no_standing")) => Parking { kind: Some("no".into()), restriction: Some(r.into()), ..Default::default() },
            Some("no" | "fire_lane") => Parking { kind: Some("no".into()), ..Default::default() },
            Some("separate") => Parking { kind: Some("separate".into()), ..Default::default() },
            _ => Parking::default(),
        }
    }
}

pub fn old_parking_keys(ds: &DataSet, p: Prim) -> Vec<String> {
    ds.tag_pairs(p).filter(|(k, _)| k.starts_with("parking:lane:") || *k == "parking:condition" || k.starts_with("parking:condition:")).map(|(k, _)| k.to_string()).collect()
}

pub fn write_parking(ds: &DataSet, w: WayIdx, park: &[Parking; 2]) -> Vec<(String, Option<String>)> {
    let p = Prim::Way(w);
    let subs: Vec<String> = std::iter::once(String::new()).chain(PARKING_DETAILS.iter().map(|k| format!(":{k}"))).collect();
    let mut want: Vec<(String, Option<String>)> = subs.iter().flat_map(|k| ["both", "left", "right"].map(|s| (format!("parking:{s}{k}"), None))).collect();
    let mut put = |k: String, v: Option<String>| {
        if let Some(e) = want.iter_mut().find(|e| e.0 == k) {
            e.1 = v;
        }
    };
    let details = |pk: &Parking, k: &str| pk.detail(k).cloned().filter(|_| k != "orientation" || pk.parks());
    if park[0] == park[1] {
        put("parking:both".into(), park[0].kind.clone());
        for k in PARKING_DETAILS {
            put(format!("parking:both:{k}"), details(&park[0], k));
        }
    } else {
        for (i, s) in ["left", "right"].iter().enumerate() {
            put(format!("parking:{s}"), park[i].kind.clone());
            for k in PARKING_DETAILS {
                put(format!("parking:{s}:{k}"), details(&park[i], k));
            }
        }
    }
    want.extend(old_parking_keys(ds, p).into_iter().map(|k| (k, None)));
    changed(ds, p, want)
}

pub type CycleOneway = Option<i8>;

pub use mapache_core::highway::oneway;

pub fn contraflow(ds: &DataSet, w: WayIdx) -> bool {
    let ow = oneway(ds, w);
    let other = if ow > 0 { "lanes:backward" } else { "lanes:forward" };
    ow != 0 && count(ds, Prim::Way(w), other).is_some_and(|n| n > 0)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Lanes {
    pub oneway: i8,
    pub forward: Vec<Lane>,
    pub backward: Vec<Lane>,
    pub both_ways: u32,
    pub centre_turns: Option<String>,
    pub tagged: bool,
    pub split_guessed: bool,
    pub bus_key: &'static str,
    pub cycle: [Option<String>; 2],
    pub cycle_oneway: [CycleOneway; 2],
    pub parking: [Parking; 2],
    pub cycle_path: bool,
    pub left_hand: bool,
    pub placement: Option<Placement>,
    pub placement_transition: bool,
    pub yellow_centre: bool,
    pub cycle_width: [Option<f32>; 2],
    pub cycle_advisory: [bool; 2],
    pub cycle_protected_by_parking: [bool; 2],
    pub shoulder: [bool; 2],
    pub shoulder_width: [Option<f32>; 2],
    pub reversible: bool,
    pub embedded_rails: bool,
    pub divider: Option<String>,
    pub markings: Option<bool>,
    pub other_keys: Vec<String>,
    pub sum_off: i32,
}

pub fn counted(lanes: &[Lane]) -> usize {
    lanes.iter().filter(|l| !l.uncounted).count()
}

pub fn drop_guessed(l: &mut Lanes) {
    for lanes in [&mut l.forward, &mut l.backward] {
        lanes.retain(|x| *x != Lane::default());
    }
}

pub fn set_count(lanes: &mut Vec<Lane>, n: usize) {
    if n == 0 {
        lanes.clear();
        return;
    }
    for l in lanes.iter_mut().filter(|l| !l.no_cars) {
        l.uncounted = false;
    }
    while counted(lanes) > n {
        let last = lanes.iter().rposition(|l| !l.uncounted).unwrap_or(0);
        lanes.remove(last);
    }
    while counted(lanes) < n {
        let at = lanes.iter().rposition(|l| !l.uncounted).map_or(0, |i| i + 1);
        lanes.insert(at, Lane::default());
    }
}

pub const PAINTED_DIVIDERS: &[&str] = &["dashed_line", "solid_line", "double_solid_line", "solid_dashed", "dashed_solid"];

pub const DIVIDERS: &[&str] = &["no", "dashed_line", "solid_line", "double_solid_line", "solid_dashed", "dashed_solid"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub dir: &'static str,
    pub lane: usize,
    pub at: i8,
}

fn parse_placement(v: &str) -> Option<(i8, usize)> {
    let (at, n) = v.trim().split_once(':')?;
    let at = match at {
        "left_of" => -1,
        "middle_of" => 0,
        "right_of" => 1,
        _ => return None,
    };
    n.trim().parse().ok().filter(|n| *n >= 1).map(|n| (at, n))
}

pub fn read_placement(ds: &DataSet, p: Prim, oneway: i8, lanes: (usize, usize)) -> Option<Placement> {
    match oneway {
        0 => {
            let f = ds.tag(p, "placement:forward").and_then(parse_placement).map(|(at, n)| Placement { dir: "forward", lane: n - 1, at });
            f.or_else(|| ds.tag(p, "placement:backward").and_then(parse_placement).map(|(at, n)| Placement { dir: "backward", lane: n - 1, at }))
        }
        1 => ds.tag(p, "placement").and_then(parse_placement).map(|(at, n)| Placement { dir: "forward", lane: n - 1, at }),
        _ => ds.tag(p, "placement").and_then(parse_placement).map(|(at, n)| Placement { dir: "backward", lane: lanes.1.saturating_sub(n), at: -at }),
    }
}

pub fn write_placement(ds: &DataSet, w: WayIdx, l: &Lanes, placement: Option<Placement>) -> Vec<(String, Option<String>)> {
    let p = Prim::Way(w);
    let mut want: Vec<(String, Option<String>)> = ["placement", "placement:forward", "placement:backward"].iter().map(|k| (k.to_string(), None)).collect();
    if placement.is_none() && ds.tag(p, "placement") == Some("transition") {
        want[0].1 = Some("transition".into());
    }
    if let Some(pl) = placement {
        let name = |at: i8| match at {
            -1 => "left_of",
            0 => "middle_of",
            _ => "right_of",
        };
        let (k, at, n) = match l.oneway {
            0 => (if pl.dir == "backward" { 2 } else { 1 }, pl.at, pl.lane + 1),
            1 => (0, pl.at, pl.lane + 1),
            _ => (0, -pl.at, l.backward.len().saturating_sub(pl.lane)),
        };
        want[k].1 = Some(format!("{}:{n}", name(at)));
    }
    changed(ds, p, want)
}

impl Lanes {
    pub fn dir(&self, d: &str) -> &Vec<Lane> {
        if d == "backward" { &self.backward } else { &self.forward }
    }
    pub fn dir_mut(&mut self, d: &str) -> &mut Vec<Lane> {
        if d == "backward" { &mut self.backward } else { &mut self.forward }
    }
    pub fn total(&self) -> usize {
        self.forward.len() + self.backward.len() + self.both_ways as usize
    }
    pub fn counted(&self) -> usize {
        counted(&self.forward) + counted(&self.backward) + self.both_ways as usize
    }

    pub fn cycle_beside(&self) -> [Option<String>; 2] {
        let within = self.cycle_within();
        [0, 1].map(|s| self.cycle[s].clone().filter(|_| !within[s]))
    }

    fn cycle_within(&self) -> [bool; 2] {
        let has = |s: usize| matches!(self.cycle[s].as_deref(), Some("lane" | "track"));
        let kerb = if self.left_hand { 0 } else { 1 };
        let mut on = [false; 2];
        if self.oneway == 0 {
            on[kerb] = self.forward.iter().any(|l| l.cycle);
            on[1 - kerb] = self.backward.iter().any(|l| l.cycle);
        } else {
            let lanes = if self.oneway > 0 { &self.forward } else { &self.backward };
            let n = lanes.len();
            for i in (0..n).filter(|&i| lanes[i].cycle) {
                let i = if self.oneway > 0 { i } else { n - 1 - i };
                let side = match (has(0), has(1)) {
                    (true, false) => 0,
                    (false, true) => 1,
                    _ => match (2 * i + 1).cmp(&n) {
                        std::cmp::Ordering::Less => 0,
                        std::cmp::Ordering::Greater => 1,
                        std::cmp::Ordering::Equal => kerb,
                    },
                };
                on[side] = true;
            }
        }
        [on[0] && has(0), on[1] && has(1)]
    }

    pub fn shared(&self) -> bool {
        self.oneway == 0 && self.tagged && self.forward.is_empty() && self.backward.is_empty() && self.both_ways == 1 && self.centre_turns.is_none()
    }

    pub fn centre_x(&self) -> Option<f32> {
        if self.both_ways == 0 {
            return None;
        }
        let (f, b, c) = (if self.oneway >= 0 { self.forward.len() } else { 0 }, if self.oneway <= 0 { self.backward.len() } else { 0 }, self.both_ways as usize);
        let k = if self.left_hand { f } else { b };
        Some(k as f32 + c as f32 / 2.0 - (f + b + c) as f32 / 2.0)
    }

    pub fn lane_x(&self, dir: &str, i: usize) -> f32 {
        let (f, b, c) = (if self.oneway >= 0 { self.forward.len() } else { 0 }, if self.oneway <= 0 { self.backward.len() } else { 0 }, self.both_ways as usize);
        let total = (f + b + c) as f32;
        let k = match (dir, self.left_hand) {
            ("forward", false) => b + c + i,
            ("forward", true) => i,
            (_, false) => b - 1 - i.min(b.saturating_sub(1)),
            (_, true) => f + c + b - 1 - i.min(b.saturating_sub(1)),
        };
        k as f32 + 0.5 - total / 2.0
    }
}

pub fn split(v: &str) -> Vec<Turns> {
    v.split('|').map(turns).collect()
}

fn turns(v: &str) -> Turns {
    v.split(';').map(str::trim).filter(|t| !t.is_empty() && *t != "none").map(str::to_string).collect()
}

pub fn join(lanes: &[Turns]) -> Option<String> {
    if lanes.iter().all(|l| l.is_empty()) {
        return None;
    }
    Some(lanes.iter().map(|l| if l.is_empty() { "none".to_string() } else { l.join(";") }).collect::<Vec<_>>().join("|"))
}

pub(crate) fn count(ds: &DataSet, p: Prim, key: &str) -> Option<usize> {
    ds.tag(p, key).and_then(|v| v.trim().parse().ok())
}

struct Said<'a> {
    ds: &'a DataSet,
    p: Prim,
    bus_key: &'static str,
    keys: Vec<(String, String)>,
    lanes: Vec<Lane>,
}

impl<'a> Said<'a> {
    fn new(ds: &'a DataSet, p: Prim, dirs: &[&str], bus_key: &'static str) -> Said<'a> {
        let keys = lane_keys(ds, p, dirs);
        let n = keys.iter().filter(|(q, _)| by_lane(q)).map(|(_, k)| lanes_in(ds.tag(p, k).unwrap_or(""))).max().unwrap_or(0);
        let mut said = Said { ds, p, bus_key, keys, lanes: vec![Lane::default(); n] };
        said.fill(|_, v, _| v == n);
        for l in &mut said.lanes {
            l.judge(bus_key);
        }
        said
    }

    fn fill(&mut self, take: impl Fn(&str, usize, usize) -> bool) {
        let n = counted(&self.lanes);
        for (prefix, key) in &self.keys {
            let Some(v) = self.ds.tag(self.p, key) else { continue };
            let k = lanes_in(v);
            if !take(prefix, k, n) {
                continue;
            }
            let spread = k == n && k < self.lanes.len();
            let mut lanes = self.lanes.iter_mut().filter(|l| !spread || !l.uncounted);
            for v in v.split('|') {
                if let Some(l) = lanes.next() {
                    l.set(prefix, self.bus_key, v.trim());
                }
            }
        }
    }

    fn count(&self) -> Option<usize> {
        Some(self.lanes.iter().filter(|l| !l.no_cars).count()).filter(|n| *n > 0)
    }

    fn lanes(mut self, n: usize, beside: [bool; 2], buses: Option<usize>, left_hand: bool) -> (Vec<Lane>, Vec<String>) {
        let m = self.lanes.len();
        let mut over = m.saturating_sub(n);
        for l in self.lanes.iter_mut().rev().filter(|l| l.no_cars).take(over) {
            l.uncounted = true;
            l.cycle |= l.access[4] == "designated" || l.access[4] == "official";
            over -= 1;
        }
        if !self.lanes.iter().any(|l| l.cycle) {
            for (i, beside) in [(m.saturating_sub(1), beside[1]), (0, beside[0])] {
                if over > 0 && beside && self.lanes[i].plain() {
                    let l = &mut self.lanes[i];
                    (l.uncounted, l.no_cars, l.cycle) = (true, true, true);
                    over -= 1;
                }
            }
        }
        for l in self.lanes.iter_mut().rev().filter(|l| !l.uncounted).take(over) {
            l.uncounted = true;
        }
        self.lanes.resize(n.max(m), Lane::default());
        let (bk, len) = (self.bus_key, self.lanes.len());
        self.fill(|q, k, _| k < len && has_field(q, bk));
        if !self.keys.iter().any(|(q, _)| q == bk) {
            let by_kerb: Vec<&mut Lane> = self.lanes.iter_mut().filter(|l| !l.uncounted).collect();
            let k = buses.unwrap_or(0).min(by_kerb.len());
            let skip = if left_hand { 0 } else { by_kerb.len() - k };
            by_kerb.into_iter().skip(skip).take(k).for_each(|l| l.bus = "designated".into());
        }
        let taken = |q: &str, k: &str| {
            let v = self.ds.tag(self.p, k).unwrap_or("");
            !has_field(q, bk) && lanes_in(v) == len && (by_lane(q) || v.contains('|'))
        };
        let others: Vec<(String, String)> = self.keys.iter().filter(|(q, k)| taken(q, k)).cloned().collect();
        self.lanes.iter_mut().for_each(|l| l.other.clear());
        self.fill(|q, _, _| others.iter().any(|(o, _)| o == q));
        (self.lanes, others.into_iter().map(|(_, k)| k).collect())
    }
}

fn bus_key(ds: &DataSet, p: Prim) -> &'static str {
    let has = |k: &str| ds.tag_pairs(p).any(|(key, _)| key.starts_with(&format!("{k}:lanes")) || key.starts_with(&format!("lanes:{k}")));
    if !has("bus") && has("psv") { "psv" } else { "bus" }
}

fn contraflow_side(oneway: i8, left_hand: bool) -> Option<usize> {
    (oneway != 0).then_some(if (oneway > 0) != left_hand { 0 } else { 1 })
}

pub fn read_cycle(ds: &DataSet, p: Prim, oneway: i8, left_hand: bool) -> [Option<String>; 2] {
    let both = ds.tag(p, "cycleway:both");
    let plain = ds.tag(p, "cycleway");
    let side = contraflow_side(oneway, left_hand);
    [0, 1].map(|i| {
        let own = ds.tag(p, &format!("cycleway:{}", ["left", "right"][i])).or(both);
        let v = own.or(match plain {
            Some(v) if v.starts_with("opposite_") => v.strip_prefix("opposite_").filter(|_| side.is_none_or(|c| c == i)),
            v => v,
        });
        v.filter(|v| *v != "opposite").map(|v| v.strip_prefix("opposite_").unwrap_or(v).to_string())
    })
}

pub fn read_cycle_oneway(ds: &DataSet, p: Prim, oneway: i8, left_hand: bool) -> [CycleOneway; 2] {
    let parse = |v: &str| match v {
        "yes" | "1" => Some(1),
        "-1" => Some(-1),
        "no" => Some(0),
        _ => None,
    };
    let both = ds.tag(p, "cycleway:both:oneway").and_then(parse);
    let plain = ds.tag(p, "cycleway").is_some_and(|v| v.starts_with("opposite_"));
    let side = contraflow_side(oneway, left_hand);
    let against = if oneway < 0 { 1 } else { -1 };
    [0, 1].map(|i| {
        let s = ["left", "right"][i];
        let own = ds.tag(p, &format!("cycleway:{s}:oneway")).and_then(parse).or(both);
        let old = match ds.tag(p, &format!("cycleway:{s}")).or(ds.tag(p, "cycleway:both")) {
            Some(v) => v.starts_with("opposite_"),
            None => plain && side.is_none_or(|c| c == i),
        };
        own.or(old.then_some(against))
    })
}

fn join_by<'a>(lanes: &'a [Lane], value: impl Fn(&'a Lane) -> &'a str, unsaid: &'a str) -> Option<String> {
    let v: Vec<&str> = lanes.iter().map(|l| Some(value(l)).filter(|x| !x.is_empty()).unwrap_or(unsaid)).collect();
    (!v.iter().all(|x| *x == unsaid)).then(|| v.join("|"))
}

pub fn join_widths(lanes: &[Lane]) -> Option<String> {
    join_by(lanes, |l| &l.width, "")
}

pub fn join_changes(lanes: &[Lane]) -> Option<String> {
    join_by(lanes, |l| &l.change, "yes")
}

pub fn join_access(lanes: &[Lane], m: usize) -> Option<String> {
    join_by(lanes, |l| &l.access[m], "")
}

pub fn read_cycle_width(ds: &DataSet, p: Prim) -> [Option<f32>; 2] {
    let parse = |v: &str| mapache_core::measure::metres(&v.replace(',', ".")).map(|m| m as f32).filter(|m| (0.5..=6.0).contains(m));
    let fallback = ds.tag(p, "cycleway:both:width").or(ds.tag(p, "cycleway:width")).and_then(parse);
    ["left", "right"].map(|s| ds.tag(p, &format!("cycleway:{s}:width")).and_then(parse).or(fallback))
}

pub fn read_cycle_advisory(ds: &DataSet, p: Prim) -> [bool; 2] {
    let fallback = ds.tag(p, "cycleway:both:lane").or(ds.tag(p, "cycleway:lane")) == Some("advisory");
    ["left", "right"].map(|s| match ds.tag(p, &format!("cycleway:{s}:lane")) {
        Some(v) => v == "advisory",
        None => fallback,
    })
}

pub fn read_cycle_protected_by_parking(ds: &DataSet, p: Prim) -> [bool; 2] {
    let has_parking = |v: &str| v.split(';').any(|x| matches!(x.trim(), "parking_lane" | "parked_cars"));
    let plain = ds.tag(p, "cycleway:separation").is_some_and(has_parking);
    [0, 1].map(|i| {
        let s = ["left", "right"][i];
        let traffic_side = if i == 0 { "right" } else { "left" };
        [
            format!("cycleway:{s}:separation:{traffic_side}"),
            format!("cycleway:{s}:separation"),
            format!("cycleway:both:separation:{traffic_side}"),
            "cycleway:both:separation".to_string(),
        ]
        .iter()
        .any(|k| ds.tag(p, k).is_some_and(has_parking))
            || plain
    })
}

pub fn read_shoulder(ds: &DataSet, p: Prim, oneway: i8, left_hand: bool) -> ([bool; 2], [Option<f32>; 2]) {
    let base = match ds.tag(p, "shoulder") {
        Some("both") => [true, true],
        Some("left") => [true, false],
        Some("right") => [false, true],
        Some("yes") => {
            if oneway == 0 {
                [true, true]
            } else {
                let kerb = usize::from((oneway > 0) != left_hand);
                [kerb == 0, kerb == 1]
            }
        }
        _ => [false, false],
    };
    let both = ds.tag(p, "shoulder:both");
    let present = [0, 1].map(|i| {
        let s = ["left", "right"][i];
        match ds.tag(p, &format!("shoulder:{s}")).or(both) {
            Some("yes") => true,
            Some("no") => false,
            _ => base[i],
        }
    });
    let parse_w = |v: &str| mapache_core::measure::metres(&v.replace(',', ".")).map(|m| m as f32).filter(|m| (0.4..=5.0).contains(m));
    let fallback_w = ds.tag(p, "shoulder:both:width").or(ds.tag(p, "shoulder:width")).and_then(parse_w);
    let widths = ["left", "right"].map(|s| ds.tag(p, &format!("shoulder:{s}:width")).and_then(parse_w).or(fallback_w));
    (present, widths)
}

fn apply_conditionals(ds: &DataSet, p: Prim, dirs: &[&str], lanes: &mut [Lane]) {
    if lanes.is_empty() {
        return;
    }
    let n_all = lanes.len();
    let n_counted = counted(lanes);
    for d in dirs {
        let suffix = if d.is_empty() { ":lanes:conditional".to_string() } else { format!(":lanes:{d}:conditional") };
        for (k, raw) in ds.tag_pairs(p) {
            let Some(prefix) = k.strip_suffix(&suffix).filter(|q| !q.is_empty() && !not_its_lanes(q)) else { continue };
            let is_bus_key = matches!(prefix, "bus" | "psv");
            for rule in raw.split(';') {
                let Some((val_part, _)) = rule.split_once('@') else { continue };
                let parts: Vec<&str> = val_part.split('|').map(str::trim).collect();
                let spread = parts.len() == n_counted && n_counted < n_all;
                if parts.len() != n_all && !spread {
                    continue;
                }
                let mut iter = lanes.iter_mut().filter(|l| !spread || !l.uncounted);
                for slot in parts {
                    let Some(lane) = iter.next() else { break };
                    if is_bus_key {
                        if matches!(slot, "designated" | "only") {
                            lane.bus_conditional = true;
                            lane.conditional = true;
                        }
                    } else if !slot.is_empty() && slot != "none" && slot != "yes" {
                        lane.conditional = true;
                    }
                }
            }
        }
    }
}

pub fn read(ds: &DataSet, w: WayIdx) -> Lanes {
    let mut l = read_road(ds, w);
    if crate::is_cycle_path(ds, w) {
        l.cycle_path = true;
        (l.cycle, l.shoulder, l.parking) = Default::default();
        l.tagged |= l.forward.iter().chain(&l.backward).any(|x| *x != Lane::default());
        for x in l.forward.iter_mut().chain(&mut l.backward) {
            x.cycle = x.access[MODES.iter().position(|m| *m == "bicycle").unwrap_or(0)] != "no";
            x.uncounted &= !x.no_cars;
            (x.no_cars, x.closed_gore) = (false, false);
        }
    }
    l
}

fn read_road(ds: &DataSet, w: WayIdx) -> Lanes {
    let p = Prim::Way(w);
    let oneway = oneway(ds, w);
    let total = count(ds, p, "lanes");
    let bk = bus_key(ds, p);
    let lh = crate::side::left_hand(ds, w);
    let yc = crate::side::yellow_centre(ds, w);
    let markings = match ds.tag(p, "lane_markings") {
        Some("yes") => Some(true),
        Some("no") => Some(false),
        _ => None,
    };
    let cycle = read_cycle(ds, p, oneway, lh);
    let bike = |s: usize| matches!(cycle[s].as_deref(), Some("lane" | "track"));
    let (shoulder, shoulder_width) = read_shoulder(ds, p, oneway, lh);
    let placement_transition = ["placement", "placement:forward", "placement:backward"].iter().any(|k| ds.tag(p, k) == Some("transition"));
    let reversible = matches!(ds.tag(p, "oneway"), Some("reversible" | "alternating"));
    let embedded_rails = ds.tag(p, "embedded_rails").is_some_and(|v| v != "no" && !v.is_empty());
    let mut l = Lanes {
        oneway,
        bus_key: bk,
        cycle: cycle.clone(),
        cycle_oneway: read_cycle_oneway(ds, p, oneway, lh),
        parking: read_parking(ds, p),
        left_hand: lh,
        placement_transition,
        yellow_centre: yc,
        cycle_width: read_cycle_width(ds, p),
        cycle_advisory: read_cycle_advisory(ds, p),
        cycle_protected_by_parking: read_cycle_protected_by_parking(ds, p),
        shoulder,
        shoulder_width,
        reversible,
        embedded_rails,
        markings,
        divider: ds.tag(p, "divider").map(str::to_string),
        ..Default::default()
    };
    if oneway != 0 && !contraflow(ds, w) {
        let dir = if oneway > 0 { "forward" } else { "backward" };
        let said = Said::new(ds, p, &["", dir], bk);
        let n = total.or(count(ds, p, &format!("lanes:{dir}"))).or(said.count());
        l.tagged = n.is_some();
        let beside = if oneway > 0 { [bike(0), bike(1)] } else { [bike(1), bike(0)] };
        (*l.dir_mut(dir), l.other_keys) = said.lanes(n.unwrap_or(1), beside, count(ds, p, &format!("lanes:{bk}")), lh);
        apply_conditionals(ds, p, &["", dir], l.dir_mut(dir));
        l.placement = read_placement(ds, p, oneway, (l.forward.len(), l.backward.len()));
        return l;
    }
    let mut both = count(ds, p, "lanes:both_ways").unwrap_or(0);
    let (said_f, said_b) = (Said::new(ds, p, &["forward"], bk), Said::new(ds, p, &["backward"], bk));
    let mut f = count(ds, p, "lanes:forward").or(said_f.count());
    let mut b = count(ds, p, "lanes:backward").or(said_b.count());
    match (f, b, total) {
        (None, None, Some(1)) if both == 0 => {
            (f, b) = (Some(0), Some(0));
            both = 1;
        }
        (Some(x), None, Some(t)) => b = Some(t.saturating_sub(x + both)),
        (None, Some(x), Some(t)) => f = Some(t.saturating_sub(x + both)),
        (None, None, Some(t)) => {
            let rest = t.saturating_sub(both);
            f = Some(rest.div_ceil(2));
            b = Some(rest / 2);
            l.split_guessed = oneway == 0 && rest % 2 == 1;
        }
        _ => {}
    }
    l.tagged = total.is_some() || f.is_some() || b.is_some();
    let buses = |d: &str| count(ds, p, &format!("lanes:{bk}:{d}"));
    let unsaid = if l.tagged { 0 } else { 1 };
    let (along, against) = if lh { ([bike(0), false], [bike(1), false]) } else { ([false, bike(1)], [false, bike(0)]) };
    let (kf, kb);
    (l.forward, kf) = said_f.lanes(f.unwrap_or(unsaid), along, buses("forward"), lh);
    (l.backward, kb) = said_b.lanes(b.unwrap_or(unsaid), against, buses("backward"), lh);
    apply_conditionals(ds, p, &["forward"], &mut l.forward);
    apply_conditionals(ds, p, &["backward"], &mut l.backward);
    l.other_keys = [kf, kb].concat();
    l.both_ways = both as u32;
    l.sum_off = total.map_or(0, |t| t as i32 - l.counted() as i32);
    l.centre_turns = ds.tag(p, "turn:lanes:both_ways").map(str::to_string);
    l.placement = read_placement(ds, p, oneway, (l.forward.len(), l.backward.len()));
    l
}

fn keys_read(ds: &DataSet, w: WayIdx, bk: &str) -> Vec<String> {
    let ow = oneway(ds, w);
    let prefixes = ["turn", bk, "width", "change"].into_iter().chain(MODES);
    if ow != 0 && !contraflow(ds, w) {
        let d = if ow > 0 { "forward" } else { "backward" };
        let mut keys = Vec::new();
        for key in std::iter::once("lanes".to_string()).chain(prefixes.map(|q| format!("{q}:lanes"))) {
            let by_dir = format!("{key}:{d}");
            let plain = ds.tag(Prim::Way(w), &key);
            if plain.is_none() || plain == ds.tag(Prim::Way(w), &by_dir) {
                keys.push(by_dir);
            }
            keys.push(key);
        }
        keys
    } else {
        let mut keys: Vec<String> = ["lanes", "lanes:forward", "lanes:backward", "lanes:both_ways", "turn:lanes:both_ways"].map(String::from).to_vec();
        for prefix in prefixes {
            keys.extend([format!("{prefix}:lanes:forward"), format!("{prefix}:lanes:backward")]);
        }
        keys
    }
}

pub fn join_bus(lanes: &[Lane]) -> Option<String> {
    let v: Vec<&str> = lanes.iter().map(|l| if l.bus.is_empty() && !l.cycle { "yes" } else { &l.bus }).collect();
    (!v.iter().all(|x| x.is_empty() || *x == "yes")).then(|| v.join("|"))
}

fn turns_of(lanes: &[Lane]) -> Vec<Turns> {
    lanes.iter().map(|l| l.turns.clone()).collect()
}

fn others(lanes: &[Lane]) -> Vec<(String, Option<String>)> {
    let keys: std::collections::BTreeSet<&String> = lanes.iter().flat_map(|l| l.other.keys()).collect();
    keys.into_iter().map(|k| (k.clone(), join_by(lanes, |l| l.other.get(k).map_or("", String::as_str), ""))).collect()
}

pub fn write(ds: &DataSet, w: WayIdx, l: &Lanes) -> Vec<(String, Option<String>)> {
    let p = Prim::Way(w);
    let bk = if l.bus_key.is_empty() { "bus" } else { l.bus_key };
    let mut want: Vec<(String, Option<String>)> = keys_read(ds, w, bk).into_iter().chain(l.other_keys.iter().cloned()).map(|k| (k, None)).collect();
    let plain_count = oneway(ds, w) != 0 && !contraflow(ds, w);
    let mut put = |k: &str, v: Option<String>| match want.iter_mut().find(|e| e.0 == k) {
        Some(e) => e.1 = v,
        None => want.push((k.to_string(), v)),
    };
    let buses = |lanes: &[Lane]| lanes.iter().filter(|l| l.is_bus()).count();
    let mut count_of = |k: String, n: usize| {
        if ds.tag(p, &k).is_some() {
            put(&k, (n > 0).then(|| n.to_string()));
        }
    };
    let other = if l.oneway > 0 { &l.backward } else { &l.forward };
    if l.total() > 0 {
        if l.oneway != 0 && other.is_empty() {
            let lanes = if l.oneway > 0 { &l.forward } else { &l.backward };
            count_of(format!("lanes:{bk}"), buses(lanes));
            put("lanes", Some(counted(lanes)).filter(|n| *n > 0).map(|n| n.to_string()));
            put("turn:lanes", join(&turns_of(lanes)));
            put(&format!("{bk}:lanes"), join_bus(lanes));
            for (m, mode) in MODES.iter().enumerate() {
                put(&format!("{mode}:lanes"), join_access(lanes, m));
            }
            put("width:lanes", join_widths(lanes));
            put("change:lanes", join_changes(lanes));
            for (k, v) in others(lanes) {
                put(&format!("{k}:lanes"), v);
            }
        } else {
            if plain_count {
                count_of(format!("lanes:{bk}"), buses(&l.forward) + buses(&l.backward));
            }
            count_of(format!("lanes:{bk}:forward"), buses(&l.forward));
            count_of(format!("lanes:{bk}:backward"), buses(&l.backward));
            let (nf, nb) = (counted(&l.forward), counted(&l.backward));
            let total = (l.counted() as i32 + l.sum_off).max(1);
            let shared = l.shared();
            put("lanes", (nf > 0 && nb > 0 || shared || ds.tag(p, "lanes").is_some()).then(|| total.to_string()));
            let said = ["lanes:forward", "lanes:backward"].iter().any(|k| ds.tag(p, k).is_some());
            let implied = shared || (l.oneway == 0 && !said && (nf == nb || (l.split_guessed && nf == nb + 1)));
            for (k, n) in [("lanes:forward", nf), ("lanes:backward", nb)] {
                let keep_zero = ds.tag(p, k).is_some();
                put(k, (!implied && (n > 0 || keep_zero)).then(|| n.to_string()));
            }
            let both_said = !shared || ds.tag(p, "lanes:both_ways").is_some();
            put("lanes:both_ways", (l.both_ways > 0 && both_said).then(|| l.both_ways.to_string()));
            put("turn:lanes:both_ways", l.centre_turns.clone());
            put("turn:lanes:forward", join(&turns_of(&l.forward)));
            put("turn:lanes:backward", join(&turns_of(&l.backward)));
            put(&format!("{bk}:lanes:forward"), join_bus(&l.forward));
            put(&format!("{bk}:lanes:backward"), join_bus(&l.backward));
            for (m, mode) in MODES.iter().enumerate() {
                put(&format!("{mode}:lanes:forward"), join_access(&l.forward, m));
                put(&format!("{mode}:lanes:backward"), join_access(&l.backward, m));
            }
            put("width:lanes:forward", join_widths(&l.forward));
            put("width:lanes:backward", join_widths(&l.backward));
            put("change:lanes:forward", join_changes(&l.forward));
            put("change:lanes:backward", join_changes(&l.backward));
            for (dir, lanes) in [("forward", &l.forward), ("backward", &l.backward)] {
                for (k, v) in others(lanes) {
                    put(&format!("{k}:lanes:{dir}"), v);
                }
            }
        }
    }
    changed(ds, p, want)
}

pub fn write_cycle(ds: &DataSet, w: WayIdx, cycle: &[Option<String>; 2], oneway: &[CycleOneway; 2]) -> Vec<(String, Option<String>)> {
    let p = Prim::Way(w);
    let ow = |o: CycleOneway| o.map(|v| match v { 1 => "yes", -1 => "-1", _ => "no" }.to_string());
    let mut want: Vec<(&str, Option<String>)> = ["cycleway", "cycleway:both", "cycleway:left", "cycleway:right", "cycleway:both:oneway", "cycleway:left:oneway", "cycleway:right:oneway"].map(|k| (k, None)).to_vec();
    let old_opposite = want[..4].iter().any(|(k, _)| ds.tag(p, k).is_some_and(|v| v.starts_with("opposite")));
    if old_opposite && self::oneway(ds, w) != 0 && ds.tag(p, "oneway:bicycle").is_none() {
        want.push(("oneway:bicycle", Some("no".into())));
    }
    if cycle[0] == cycle[1] {
        want[1].1 = cycle[0].clone();
    } else {
        want[2].1 = cycle[0].clone();
        want[3].1 = cycle[1].clone();
    }
    if oneway[0] == oneway[1] && cycle[0] == cycle[1] {
        want[4].1 = ow(oneway[0]);
    } else {
        want[5].1 = ow(oneway[0]);
        want[6].1 = ow(oneway[1]);
    }
    for s in 0..2 {
        if cycle[s].as_deref().is_none_or(|v| v == "no" || v == "separate") {
            want[5 + s].1 = None;
        }
    }
    changed(ds, p, want)
}

pub fn changed<K: AsRef<str> + Into<String>>(ds: &DataSet, p: Prim, want: Vec<(K, Option<String>)>) -> Vec<(String, Option<String>)> {
    want.into_iter().filter(|(k, v)| ds.tag(p, k.as_ref()) != v.as_deref()).map(|(k, v)| (k.into(), v)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::test_road as road;

    fn turns(v: &[&[&str]]) -> Vec<Turns> {
        v.iter().map(|l| l.iter().map(|s| s.to_string()).collect()).collect()
    }

    fn turns_in(l: &[Lane]) -> Vec<Turns> {
        turns_of(l)
    }

    #[test]
    fn split_and_join() {
        assert_eq!(split("left;through|none|right"), turns(&[&["left", "through"], &[], &["right"]]));
        assert_eq!(join(&turns(&[&["left"], &[], &["right"]])).as_deref(), Some("left|none|right"));
        assert_eq!(join(&turns(&[&[], &[]])), None);
    }

    #[test]
    fn one_way_road() {
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("turn:lanes", "left|through|through;right")]);
        let l = read(&ds, w);
        assert_eq!((l.oneway, l.tagged), (1, true));
        assert_eq!(turns_in(&l.forward), turns(&[&["left"], &["through"], &["through", "right"]]));
        assert!(l.backward.is_empty());
        assert!(write(&ds, w, &l).is_empty());
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "-1"), ("lanes", "2")]);
        assert_eq!(read(&ds, w).backward.len(), 2);
    }

    #[test]
    fn two_way_road_from_its_counts() {
        let (ds, w) = road(&[("highway", "secondary"), ("lanes", "5"), ("lanes:forward", "3"), ("lanes:both_ways", "1"), ("turn:lanes:forward", "left|through|right")]);
        let l = read(&ds, w);
        assert_eq!((l.forward.len(), l.backward.len(), l.both_ways), (3, 1, 1));
        assert_eq!(l.forward[0].turns, vec!["left".to_string()]);
        let ch = write(&ds, w, &l);
        assert_eq!(ch, vec![("lanes:backward".to_string(), Some("1".to_string()))]);
    }

    #[test]
    fn total_alone_is_halved() {
        let (ds, w) = road(&[("highway", "residential"), ("lanes", "3")]);
        let l = read(&ds, w);
        assert_eq!((l.forward.len(), l.backward.len()), (2, 1));
        let (ds, w) = road(&[("highway", "residential")]);
        let l = read(&ds, w);
        assert!(!l.tagged);
        assert_eq!((l.forward.len(), l.backward.len()), (1, 1));
    }

    #[test]
    fn total_alone_written_without_a_split() {
        let (ds, w) = road(&[("highway", "residential"), ("lanes", "1")]);
        let l = read(&ds, w);
        assert!(l.shared());
        assert_eq!((l.forward.len(), l.backward.len(), l.both_ways), (0, 0, 1));
        assert!(write(&ds, w, &l).is_empty());
        let (ds, w) = road(&[("highway", "residential"), ("lanes", "3")]);
        let mut l = read(&ds, w);
        l.forward[0].width = "3".into();
        let ch = write(&ds, w, &l);
        assert!(!ch.iter().any(|(k, _)| k == "lanes:forward" || k == "lanes:backward"), "{ch:?}");
        let (ds, w) = road(&[("highway", "residential"), ("lanes", "1"), ("lanes:forward", "1")]);
        let l = read(&ds, w);
        assert_eq!((l.forward.len(), l.backward.len()), (1, 0));
        assert!(write(&ds, w, &l).is_empty());
    }

    #[test]
    fn directional_keys_on_a_one_way_road_tidied() {
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes:forward", "2"), ("turn:lanes:forward", "left|through")]);
        let l = read(&ds, w);
        assert_eq!(l.forward.len(), 2);
        let mut ch = write(&ds, w, &l);
        ch.sort();
        assert_eq!(
            ch,
            vec![
                ("lanes".to_string(), Some("2".to_string())),
                ("lanes:forward".to_string(), None),
                ("turn:lanes".to_string(), Some("left|through".to_string())),
                ("turn:lanes:forward".to_string(), None),
            ]
        );
    }

    #[test]
    fn bus_lanes() {
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("bus:lanes", "yes|yes|designated")]);
        let l = read(&ds, w);
        assert_eq!(l.forward.iter().map(Lane::is_bus).collect::<Vec<_>>(), [false, false, true]);
        assert!(write(&ds, w, &l).is_empty());
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("lanes:psv", "1")]);
        let l = read(&ds, w);
        assert_eq!((l.bus_key, l.forward[1].is_bus(), l.forward[0].is_bus()), ("psv", true, false));
        assert_eq!(write(&ds, w, &l), vec![("psv:lanes".to_string(), Some("yes|designated".to_string()))]);
        let mut l = l;
        l.forward[1].bus = "yes".into();
        let mut ch = write(&ds, w, &l);
        ch.sort();
        assert_eq!(ch, vec![("lanes:psv".to_string(), None)]);
    }

    #[test]
    fn where_each_lane_is() {
        let l = Lanes { forward: vec![Lane::default(); 2], backward: vec![Lane::default(); 1], both_ways: 1, ..Default::default() };
        assert_eq!((l.lane_x("backward", 0), l.lane_x("forward", 0), l.lane_x("forward", 1)), (-1.5, 0.5, 1.5));
        let l = Lanes { left_hand: true, ..l };
        assert_eq!((l.lane_x("forward", 0), l.lane_x("forward", 1), l.lane_x("backward", 0)), (-1.5, -0.5, 1.5));
    }

    #[test]
    fn bus_lane_by_the_kerb_on_the_left() {
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("lanes:bus", "1"), ("driving_side", "left")]);
        let l = read(&ds, w);
        assert!(l.left_hand);
        assert_eq!(l.forward.iter().map(Lane::is_bus).collect::<Vec<_>>(), [true, false]);
    }

    #[test]
    fn bike_lanes_by_side() {
        let (ds, w) = road(&[("highway", "secondary"), ("cycleway", "lane")]);
        assert_eq!(read(&ds, w).cycle, [Some("lane".to_string()), Some("lane".to_string())]);
        let mut ch = write_cycle(&ds, w, &[None, Some("lane".into())], &[None, None]);
        ch.sort();
        assert_eq!(ch, vec![("cycleway".to_string(), None), ("cycleway:right".to_string(), Some("lane".to_string()))]);
        assert_eq!(write_cycle(&ds, w, &[Some("track".into()), Some("track".into())], &[None, None]), vec![("cycleway".to_string(), None), ("cycleway:both".to_string(), Some("track".to_string()))]);
        let (ds, w) = road(&[("highway", "residential"), ("oneway", "yes"), ("cycleway:left", "opposite_lane")]);
        let l = read(&ds, w);
        assert_eq!((l.cycle[0].as_deref(), l.cycle_oneway[0]), (Some("lane"), Some(-1)));
        let mut ch = write_cycle(&ds, w, &l.cycle, &l.cycle_oneway);
        ch.sort();
        assert_eq!(ch, written(&[("cycleway:left", Some("lane")), ("cycleway:left:oneway", Some("-1")), ("oneway:bicycle", Some("no"))]));
    }

    fn written(v: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
        v.iter().map(|(k, v)| (k.to_string(), v.map(str::to_string))).collect()
    }

    #[test]
    fn old_opposite_bike_lanes() {
        let (ds, w) = road(&[("highway", "residential"), ("oneway", "yes"), ("cycleway", "opposite_lane"), ("driving_side", "right")]);
        let l = read(&ds, w);
        assert_eq!((l.cycle.clone(), l.cycle_oneway), ([Some("lane".to_string()), None], [Some(-1), None]));
        let mut ch = write_cycle(&ds, w, &l.cycle, &l.cycle_oneway);
        ch.sort();
        assert_eq!(ch, written(&[("cycleway", None), ("cycleway:left", Some("lane")), ("cycleway:left:oneway", Some("-1")), ("oneway:bicycle", Some("no"))]));
        let (ds, w) = road(&[("highway", "residential"), ("oneway", "yes"), ("cycleway", "opposite_lane"), ("driving_side", "left")]);
        assert_eq!(read(&ds, w).cycle, [None, Some("lane".to_string())]);
        let (ds, w) = road(&[("highway", "residential"), ("oneway", "-1"), ("cycleway", "opposite_track"), ("driving_side", "right"), ("oneway:bicycle", "no")]);
        let l = read(&ds, w);
        assert_eq!((l.cycle.clone(), l.cycle_oneway), ([None, Some("track".to_string())], [None, Some(1)]));
        let mut ch = write_cycle(&ds, w, &l.cycle, &l.cycle_oneway);
        ch.sort();
        assert_eq!(ch, written(&[("cycleway", None), ("cycleway:right", Some("track")), ("cycleway:right:oneway", Some("yes"))]));
        let (ds, w) = road(&[("highway", "residential"), ("oneway", "yes"), ("cycleway", "opposite")]);
        let l = read(&ds, w);
        assert_eq!((l.cycle.clone(), l.cycle_oneway), ([None, None], [None, None]));
        let mut ch = write_cycle(&ds, w, &l.cycle, &l.cycle_oneway);
        ch.sort();
        assert_eq!(ch, written(&[("cycleway", None), ("oneway:bicycle", Some("no"))]));
    }

    #[test]
    fn parking_read_and_written() {
        let (ds, w) = road(&[("highway", "residential"), ("parking:both", "lane"), ("parking:both:orientation", "parallel")]);
        let p = read_parking(&ds, Prim::Way(w));
        assert_eq!(p[0], Parking { kind: Some("lane".into()), orientation: Some("parallel".into()), ..Default::default() });
        assert!(write_parking(&ds, w, &p).is_empty());
        let (ds, w) = road(&[("highway", "residential"), ("parking:lane:right", "diagonal"), ("parking:lane:right:diagonal", "on_kerb"), ("parking:lane:left", "no_stopping")]);
        let p = read_parking(&ds, Prim::Way(w));
        assert_eq!((p[0].kind.as_deref(), p[1].kind.as_deref(), p[1].orientation.as_deref()), (Some("no"), Some("on_kerb"), Some("diagonal")));
        let mut ch = write_parking(&ds, w, &p);
        ch.sort();
        assert_eq!(
            ch,
            vec![
                ("parking:lane:left".to_string(), None),
                ("parking:lane:right".to_string(), None),
                ("parking:lane:right:diagonal".to_string(), None),
                ("parking:left".to_string(), Some("no".to_string())),
                ("parking:left:restriction".to_string(), Some("no_stopping".to_string())),
                ("parking:right".to_string(), Some("on_kerb".to_string())),
                ("parking:right:orientation".to_string(), Some("diagonal".to_string())),
            ]
        );
    }

    #[test]
    fn parking_restrictions() {
        let (ds, w) = road(&[("highway", "residential"), ("parking:right", "no"), ("parking:right:restriction", "no_stopping"), ("parking:left", "lane"), ("parking:left:fee", "yes"), ("parking:left:maxstay", "2 hours")]);
        let p = read_parking(&ds, Prim::Way(w));
        assert_eq!((p[1].restriction.as_deref(), p[0].fee.as_deref(), p[0].maxstay.as_deref()), (Some("no_stopping"), Some("yes"), Some("2 hours")));
        let (ds, w) = road(&[("highway", "residential"), ("parking:lane:both", "parallel"), ("parking:condition:both", "ticket"), ("parking:condition:both:maxstay", "1 hour")]);
        let p = read_parking(&ds, Prim::Way(w));
        let mut ch = write_parking(&ds, w, &p);
        ch.sort();
        let new: Vec<&str> = ch.iter().filter(|c| c.1.is_some()).map(|c| c.0.as_str()).collect();
        assert_eq!(new, ["parking:both", "parking:both:fee", "parking:both:maxstay", "parking:both:orientation"]);
        assert!(ch.iter().any(|c| c.0 == "parking:condition:both" && c.1.is_none()));
    }

    #[test]
    fn only_an_odd_count_alone_is_a_guess() {
        for (tags, guessed) in [
            (&[("lanes", "1"), ("lanes:both_ways", "1")][..], false),
            (&[("lanes", "2")][..], false),
            (&[("lanes", "3")][..], true),
            (&[("lanes", "4"), ("lanes:both_ways", "1")][..], true),
        ] {
            let (ds, w) = road(tags);
            assert_eq!(read(&ds, w).split_guessed, guessed, "{tags:?}");
        }
    }

    #[test]
    fn access_by_lane() {
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("hgv:lanes", "||no")]);
        let l = read(&ds, w);
        assert_eq!(l.forward[2].access[2], "no");
        assert!(write(&ds, w, &l).is_empty());
        let mut l = l;
        l.forward[2].access[2].clear();
        assert_eq!(write(&ds, w, &l), vec![("hgv:lanes".to_string(), None)]);
    }

    const WITH_BIKE_LANE: &[(&str, &str)] = &[
        ("highway", "primary"),
        ("oneway", "yes"),
        ("lanes", "3"),
        ("turn:lanes", "left|through|through|right"),
        ("vehicle:lanes", "yes|yes|no|yes"),
        ("bicycle:lanes", "yes|no|designated|yes"),
        ("cycleway:lanes", "no|no|lane|no"),
        ("cycleway:right", "lane"),
    ];

    #[test]
    fn a_bike_lane_among_the_lanes_is_kept() {
        let (ds, w) = road(WITH_BIKE_LANE);
        let mut l = read(&ds, w);
        assert_eq!((l.total(), l.counted()), (4, 3));
        assert_eq!(l.forward.iter().map(|x| (x.cycle, x.uncounted)).collect::<Vec<_>>(), [(false, false), (false, false), (true, true), (false, false)]);
        assert_eq!(l.cycle_beside(), [None, None]);
        assert!(write(&ds, w, &l).is_empty());
        l.forward[0].turns.push("through".into());
        assert_eq!(write(&ds, w, &l), written(&[("turn:lanes", Some("left;through|through|through|right"))]));
    }

    #[test]
    fn lanes_added_and_removed_with_all_they_say() {
        let (ds, w) = road(WITH_BIKE_LANE);
        let mut l = read(&ds, w);
        set_count(&mut l.forward, 2);
        let mut ch = write(&ds, w, &l);
        ch.sort();
        assert_eq!(
            ch,
            written(&[("bicycle:lanes", Some("yes|no|designated")), ("cycleway:lanes", Some("no|no|lane")), ("lanes", Some("2")), ("turn:lanes", Some("left|through|through")), ("vehicle:lanes", Some("yes|yes|no"))])
        );
        set_count(&mut l.forward, 3);
        let ch = write(&ds, w, &l);
        assert!(ch.contains(&("bicycle:lanes".to_string(), Some("yes|no||designated".to_string()))), "{ch:?}");
        let (ds, w) = road(&[("highway", "motorway"), ("oneway", "yes"), ("lanes", "3"), ("destination:lanes", "A|B|C"), ("maxspeed:lanes", "50|50|30"), ("destination:symbol:lanes", "|airport|"), ("destination:ref:lanes", "1|2"), ("construction:turn:lanes", "left||")]);
        let mut l = read(&ds, w);
        assert!(write(&ds, w, &l).is_empty());
        set_count(&mut l.forward, 4);
        let mut ch = write(&ds, w, &l);
        ch.sort();
        assert_eq!(ch, written(&[("destination:lanes", Some("A|B|C|")), ("destination:symbol:lanes", Some("|airport||")), ("lanes", Some("4")), ("maxspeed:lanes", Some("50|50|30|"))]));
    }

    #[test]
    fn more_lanes_said_than_counted() {
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("turn:lanes", "through|through|right")]);
        let mut l = read(&ds, w);
        assert_eq!((l.total(), l.counted(), l.forward[2].no_cars), (3, 2, false));
        l.forward[0].width = "3".into();
        assert_eq!(write(&ds, w, &l), written(&[("width:lanes", Some("3||"))]));
        l.forward[0].width.clear();
        set_count(&mut l.forward, 3);
        assert_eq!(write(&ds, w, &l), written(&[("lanes", Some("3"))]));
        let bike = |turns: &str| {
            let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("turn:lanes", turns), ("cycleway:right", "lane")]);
            read(&ds, w).forward[2].cycle
        };
        assert_eq!((bike("left|none|none"), bike("left||right")), (true, false));
    }

    #[test]
    fn a_shorter_key_says_the_counted_lanes() {
        let (ds, w) = road(&[("highway", "primary"), ("lanes", "4"), ("lanes:forward", "2"), ("turn:lanes:forward", "left|right"), ("bicycle:lanes:forward", "no|designated|no"), ("vehicle:lanes:forward", "yes|no|yes")]);
        let l = read(&ds, w);
        assert_eq!((l.forward.len(), l.backward.len(), l.counted()), (3, 2, 4));
        assert_eq!(turns_in(&l.forward), turns(&[&["left"], &[], &["right"]]));
        assert!(l.forward[1].cycle);
    }

    #[test]
    fn a_total_that_does_not_add_up_stays() {
        let (ds, w) = road(&[("highway", "primary"), ("lanes", "4"), ("lanes:forward", "2"), ("lanes:backward", "1")]);
        let mut l = read(&ds, w);
        l.forward[0].turns = vec!["left".into()];
        assert_eq!(write(&ds, w, &l), written(&[("turn:lanes:forward", Some("left|none"))]));
    }

    #[test]
    fn by_direction_on_a_one_way_road_kept_when_it_says_something_else() {
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("lanes:forward", "1"), ("bus:lanes:backward", "designated")]);
        assert!(write(&ds, w, &read(&ds, w)).is_empty());
        let (ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("lanes:forward", "2")]);
        assert_eq!(write(&ds, w, &read(&ds, w)), written(&[("lanes:forward", None)]));
    }

    #[test]
    fn who_uses_a_lane() {
        let lane = |tags: &[(&str, &str)]| {
            let all: Vec<(&str, &str)> = [("highway", "primary"), ("oneway", "yes"), ("lanes", "1")].into_iter().chain(tags.iter().copied()).collect();
            let (ds, w) = road(&all);
            let l = &read(&ds, w).forward[1];
            (l.no_cars, l.cycle)
        };
        assert_eq!(lane(&[("vehicle:lanes", "|no"), ("bicycle:lanes", "|designated")]), (true, true));
        assert_eq!(lane(&[("bicycle:lanes", "|designated")]), (true, true));
        assert_eq!(lane(&[("vehicle:lanes", "|no"), ("bus:lanes", "|designated"), ("bicycle:lanes", "|designated")]), (false, false));
        assert_eq!(lane(&[("motor_vehicle:lanes", "|no"), ("motorcycle:lanes", "|designated")]), (true, false));
    }

    #[test]
    fn a_cycle_paths_lanes_are_for_bikes_and_share_its_width() {
        let of = |tags: &[(&str, &str)]| {
            let tags: Vec<(&str, &str)> = [("highway", "cycleway")].into_iter().chain(tags.iter().copied()).collect();
            let (ds, w) = road(&tags);
            let l = read(&ds, w);
            let m = crate::lane_width_for(&ds, w, &l);
            (crate::is_drawn(&ds, w), l, m)
        };
        for more in [&[("oneway", "no")][..], &[("oneway", "no"), ("lanes:backward", "1")]] {
            let (drawn, l, m) = of(&[&[("lanes", "2")], more].concat());
            assert!(drawn && l.tagged && l.cycle_path);
            assert_eq!((l.forward.len(), l.backward.len(), m), (1, 1, BIKE_M));
            assert!(l.forward[0].cycle && l.backward[0].cycle);
        }
        assert_eq!(of(&[("lanes", "2"), ("width", "4")]).2, 2.0);
        assert_eq!(of(&[("lanes", "2"), ("width", "5"), ("cycleway:width", "2.4")]).2, 1.2, "the bikes' part of it");
        assert!(of(&[("lanes", "1")]).1.shared(), "one both ways share");
        let (_, l, _) = of(&[("oneway", "yes"), ("bicycle:lanes", "no|designated")]);
        assert!(l.tagged);
        assert_eq!(l.forward.iter().map(|x| x.cycle).collect::<Vec<_>>(), [false, true]);
        assert!(!of(&[("width", "3")]).0, "no lanes said: not drawn");
        assert_eq!(counted(&of(&[("oneway", "yes"), ("vehicle:lanes", "no|no"), ("bicycle:lanes", "designated|designated")]).1.forward), 2);
        let (_, l, _) = of(&[("oneway", "yes"), ("lanes", "2"), ("turn:lanes", "left|through|right")]);
        assert_eq!((l.forward.len(), counted(&l.forward)), (3, 2));
        assert_eq!(of(&[("lanes", "2"), ("cycleway", "lane")]).1.cycle, [None, None]);
    }

    #[test]
    fn width_start_and_end_say_the_width_at_each_end() {
        let ends = |tags: &[(&str, &str)]| {
            let tags: Vec<(&str, &str)> = [("highway", "secondary"), ("lanes", "2")].into_iter().chain(tags.iter().copied()).collect();
            let (ds, w) = road(&tags);
            let l = read(&ds, w);
            (crate::lane_width_for(&ds, w, &l), [0, 1].map(|end| crate::lane_width_at_end(&ds, w, &l, end)))
        };
        assert_eq!(ends(&[("width", "7")]), (3.5, [None, None]));
        assert_eq!(ends(&[("width", "7"), ("width:start", "6")]), (3.5, [Some(3.0), None]), "the start's own, the end as the way");
        assert_eq!(ends(&[("width:end", "9")]).1, [None, Some(4.5)], "without width");
        assert_eq!(ends(&[("width:carriageway", "7"), ("width:start", "8")]).1[0], Some(4.0), "over width:carriageway too");
        assert_eq!(ends(&[("width:effective", "7"), ("width:start", "8")]).1, [None, None], "width:effective is for the whole way");
        assert_eq!(ends(&[("width:start", "wide")]).1, [None, None], "not a width");
    }
}

#[cfg(test)]
mod props {
    use super::*;
    use crate::test_road;
    use mapache_core::testkit::props::config;
    use mapache_core::Edit;
    use proptest::prelude::*;

    #[derive(Clone, Debug)]
    struct Road {
        oneway: i8,
        forward: usize,
        backward: usize,
        both: usize,
        say_forward: Option<bool>,
        say_backward: Option<bool>,
    }

    fn road_tags() -> impl Strategy<Value = Road> {
        let say = || prop::option::of(any::<bool>());
        (prop::sample::select(&[0i8, 0, 1, -1][..]), 0usize..4, 0usize..4, prop::bool::weighted(0.2), say(), say()).prop_map(|(oneway, f, b, both, say_forward, say_backward)| {
            if oneway != 0 {
                let n = (f + b).max(1);
                let (forward, backward) = if oneway > 0 { (n, 0) } else { (0, n) };
                Road { oneway, forward, backward, both: 0, say_forward, say_backward: None }
            } else {
                let f = if f + b == 0 && !both { 1 } else { f };
                Road { oneway, forward: f, backward: b, both: both as usize, say_forward, say_backward }
            }
        })
    }

    fn arrows(n: usize) -> String {
        vec!["through"; n].join("|")
    }

    impl Road {
        fn total(&self) -> usize {
            self.forward + self.backward + self.both
        }

        fn tags(&self) -> Vec<(String, String)> {
            let mut t = vec![("highway".to_string(), "primary".to_string()), ("lanes".to_string(), self.total().to_string())];
            match self.oneway {
                1 => t.push(("oneway".into(), "yes".into())),
                -1 => t.push(("oneway".into(), "-1".into())),
                _ => {}
            }
            if self.oneway != 0 {
                if let Some(by_number) = self.say_forward {
                    let (n, dir) = (self.total(), if self.oneway > 0 { "forward" } else { "backward" });
                    t.push(if by_number { (format!("lanes:{dir}"), n.to_string()) } else { ("turn:lanes".into(), arrows(n)) });
                }
                return t;
            }
            if self.both > 0 {
                t.push(("lanes:both_ways".into(), self.both.to_string()));
            }
            for (dir, n, say) in [("forward", self.forward, self.say_forward), ("backward", self.backward, self.say_backward)] {
                match say {
                    Some(true) => t.push((format!("lanes:{dir}"), n.to_string())),
                    Some(false) if n > 0 => t.push((format!("turn:lanes:{dir}"), arrows(n))),
                    _ => {}
                }
            }
            t
        }
    }

    const KEYS: &[&str] = &["turn", "bus", "width", "change", "hgv", "bicycle", "vehicle", "cycleway", "destination", "maxspeed", "destination:symbol"];

    fn value(key: &str, i: usize) -> String {
        match key {
            "turn" => ["left", "through", "right", "slight_left", "slight_right"][i % 5].into(),
            "bus" | "bicycle" | "vehicle" | "hgv" => ["no", "designated"][i % 2].into(),
            "cycleway" => ["no", "lane"][i % 2].into(),
            "change" => ["no", "not_left"][i % 2].into(),
            _ => format!("{}", 2 + i),
        }
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn no_value_is_lost(oneway in any::<bool>(), count in prop::option::of(1usize..5), n in prop::collection::vec(0usize..6, KEYS.len()), at in prop::collection::vec(0usize..4, KEYS.len())) {
            let suffix = if oneway { "" } else { ":forward" };
            let mut tags = vec![("highway".to_string(), "primary".to_string())];
            if oneway {
                tags.push(("oneway".into(), "yes".into()));
            }
            if let Some(c) = count {
                tags.push((format!("lanes{suffix}"), c.to_string()));
            }
            for ((k, &n), &at) in KEYS.iter().zip(&n).zip(&at) {
                if n > 0 {
                    tags.push((format!("{k}:lanes{suffix}"), (0..n).map(|i| value(k, i + at)).collect::<Vec<_>>().join("|")));
                }
            }
            let t: Vec<(&str, &str)> = tags.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let (mut ds, w) = test_road(&t);
            let mut l = read(&ds, w);
            prop_assume!(!l.forward.is_empty());
            l.forward[0].width = "9".into();
            let changes = write(&ds, w, &l);
            let t = ds.tags_with(Prim::Way(w), changes);
            ds.apply_all(vec![Edit::Tags { prim: Prim::Way(w), tags: t }]);
            for (k, v) in &tags {
                let now = ds.tag(Prim::Way(w), k).unwrap_or("");
                if k.starts_with("width") {
                    prop_assert!(now.split('|').count() >= lanes_in(v), "{k}: {v} -> {now}");
                } else if k.contains(":lanes") && !k.starts_with("lanes") {
                    let mut left = now.split('|');
                    prop_assert!(v.split('|').all(|x| left.any(|y| y == x)), "{k}: {v} -> {now}");
                } else {
                    prop_assert_eq!(now, v, "{}", k);
                }
            }
        }

        #[test]
        fn lanes_each_way_add_up_to_the_total(road in road_tags()) {
            let tags = road.tags();
            let tags: Vec<(&str, &str)> = tags.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
            let (mut ds, w) = test_road(&tags);
            let l = read(&ds, w);
            prop_assert_eq!(l.total(), road.total(), "{:?}", l);
            let said = |s: Option<bool>, n: usize| s == Some(true) || (s == Some(false) && n > 0);
            if road.oneway == 0 && (said(road.say_forward, road.forward) || said(road.say_backward, road.backward)) {
                prop_assert_eq!((l.forward.len(), l.backward.len(), l.both_ways as usize), (road.forward, road.backward, road.both));
            }
            let changes = write(&ds, w, &l);
            let t = ds.tags_with(Prim::Way(w), changes);
            ds.apply_all(vec![Edit::Tags { prim: Prim::Way(w), tags: t }]);
            prop_assert_eq!(read(&ds, w), l, "{:?}", ds.tag_vec(Prim::Way(w)));
        }
    }
}
