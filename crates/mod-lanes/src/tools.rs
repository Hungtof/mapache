use mapache_core::{Command, DataSet, Edit, Prim};
use mapache_tools::{Category, Output, Tool, ToolInfo};
use serde_json::Value;

use crate::tags::{self, ACCESS_VALUES, CHANGES, CYCLEWAYS, MODES, ORIENTATIONS, PARKINGS, PARKING_ACCESS, RESTRICTIONS, TURNS};

pub struct SetLanes;

const ROAD_KEYS: [&str; 5] = ["bus", "access", "placement", "cycle", "cycle_oneway"];

pub const MAX: usize = 8;

impl Tool for SetLanes {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "lanes_set",
            icon: "arrow-up-down",
            name: "Set a road's lanes",
            description: "How many lanes a road has each way, each lane's turn arrows, bus lanes and access, its bike lanes and parking (params: way, direction: forward, backward or both_ways, key: count, total (a road not mapped yet), turns, bus, access, width, change, placement, divider, markings, oneway, cycle, cycle_oneway, parking, parking_orientation, parking_tidy or tidy, lane: index from the left as driven, mode: for access, side: left or right (both for parking), value)",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, _: &DataSet, _: &[Prim]) -> Result<(), String> {
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let w = mapache_tools::way_param(ds, sel, params, "way", "Select a road")?;
        if !crate::has_lanes(ds, w) {
            return Err("Not a road with lanes".into());
        }
        let mut l = tags::read(ds, w);
        let key = mapache_tools::str_param(params, "key")?;
        let centre = params.get("direction").and_then(Value::as_str) == Some("both_ways");
        if l.cycle_path && (ROAD_KEYS.contains(&key) || key.starts_with("parking") || (key == "count" && centre)) {
            return Err("Only roads have this, not cycle paths".into());
        }
        let value = params.get("value").and_then(Value::as_str).map(str::trim).filter(|v| !v.is_empty());
        let dir = match (l.oneway, params.get("direction").and_then(Value::as_str).unwrap_or("forward")) {
            (1, "forward" | "backward") => "forward",
            (-1, "forward" | "backward") => "backward",
            (_, d @ ("forward" | "backward" | "both_ways")) => d,
            (_, d) => return Err(format!("direction must be forward, backward or both_ways, not {d}")),
        };
        match key {
            "total" => {
                if l.tagged {
                    return Err("The road's lanes are mapped: set them each way".into());
                }
                let n: usize = value.ok_or("missing \"value\"")?.parse().map_err(|_| "the count must be a number".to_string())?;
                if n == 0 || n > MAX {
                    return Err(format!("from 1 to {MAX} lanes"));
                }
                tags::drop_guessed(&mut l);
                l.both_ways = 0;
                l.sum_off = 0;
                if l.oneway != 0 {
                    tags::set_count(l.dir_mut(dir), n);
                } else if n == 1 {
                    l.forward.clear();
                    l.backward.clear();
                    l.both_ways = 1;
                } else {
                    tags::set_count(&mut l.forward, n.div_ceil(2));
                    tags::set_count(&mut l.backward, n / 2);
                    l.split_guessed = n % 2 == 1;
                }
                l.tagged = true;
            }
            "count" => {
                l.sum_off = 0;
                let n: usize = value.ok_or("missing \"value\"")?.parse().map_err(|_| "the count must be a number".to_string())?;
                if dir == "both_ways" {
                    if n > 1 || l.oneway != 0 {
                        return Err("A two-way road can have one center lane".into());
                    }
                    if n == 0 {
                        l.centre_turns = None;
                    } else if l.both_ways == 0 && l.centre_turns.is_none() {
                        l.centre_turns = Some(if l.left_hand { "right" } else { "left" }.to_string());
                    }
                    l.both_ways = n as u32;
                } else {
                    if n > MAX {
                        return Err(format!("from 0 to {MAX} lanes each way"));
                    }
                    if !l.tagged {
                        tags::drop_guessed(&mut l);
                    }
                    if l.shared() && n > 0 {
                        l.both_ways = 0;
                        let other = if dir == "forward" { "backward" } else { "forward" };
                        l.dir_mut(other).resize(1, tags::Lane::default());
                    }
                    tags::set_count(l.dir_mut(dir), n);
                    l.split_guessed = false;
                    if l.oneway == 0 && l.both_ways == 0 && l.forward.len() + l.backward.len() == 1 {
                        l.forward.clear();
                        l.backward.clear();
                        l.both_ways = 1;
                        l.centre_turns = None;
                    }
                }
            }
            "turns" | "bus" | "access" | "width" | "change" if !l.tagged => {
                return Err("Add the road's lanes first".into());
            }
            "turns" => {
                if dir == "both_ways" {
                    return Err("Arrows go on lanes forward or backward".into());
                }
                let i = mapache_tools::u64_param(params, "lane")? as usize;
                let lanes = l.dir_mut(dir);
                let lane = lanes.get_mut(i).ok_or_else(|| format!("no lane {i}"))?;
                let turns: Vec<String> = value.unwrap_or("").split(';').map(str::trim).filter(|t| !t.is_empty() && *t != "none").map(str::to_string).collect();
                if let Some(bad) = turns.iter().find(|t| !TURNS.contains(&t.as_str())) {
                    return Err(format!("unknown turn {bad}"));
                }
                let mut turns = turns;
                turns.sort_by_key(|t| TURNS.iter().position(|x| x == t));
                turns.dedup();
                lane.turns = turns;
            }
            "bus" => {
                if dir == "both_ways" {
                    return Err("Bus lanes go forward or backward".into());
                }
                let i = mapache_tools::u64_param(params, "lane")? as usize;
                let lane = l.dir_mut(dir).get_mut(i).ok_or_else(|| format!("no lane {i}"))?;
                let on = matches!(value, Some("yes" | "true" | "designated"));
                if on {
                    lane.bus = "designated".into();
                } else if lane.is_bus() {
                    lane.bus = "yes".into();
                }
            }
            "access" => {
                if dir == "both_ways" {
                    return Err("Access goes on lanes forward or backward".into());
                }
                let mode = params.get("mode").and_then(Value::as_str).unwrap_or("access");
                let m = MODES.iter().position(|x| *x == mode).ok_or_else(|| format!("unknown mode {mode}"))?;
                if let Some(v) = value.filter(|v| !ACCESS_VALUES.contains(v)) {
                    return Err(format!("unknown access {v}"));
                }
                let i = mapache_tools::u64_param(params, "lane")? as usize;
                let lane = l.dir_mut(dir).get_mut(i).ok_or_else(|| format!("no lane {i}"))?;
                lane.access[m] = value.unwrap_or("").to_string();
            }
            "width" => {
                if dir == "both_ways" {
                    return Err("Widths go on lanes forward or backward".into());
                }
                let i = mapache_tools::u64_param(params, "lane")? as usize;
                let width = match value {
                    None => String::new(),
                    Some(v) => {
                        let m = mapache_core::measure::metres(&v.replace(',', ".")).ok_or_else(|| format!("not a width: {v}"))? as f32;
                        if !(0.5..=10.0).contains(&m) {
                            return Err("A lane is 0.5 to 10 m wide".into());
                        }
                        format!("{}", (m * 100.0).round() / 100.0)
                    }
                };
                l.dir_mut(dir).get_mut(i).ok_or_else(|| format!("no lane {i}"))?.width = width;
            }
            "change" => {
                if dir == "both_ways" {
                    return Err("Lane changes go on lanes forward or backward".into());
                }
                if let Some(v) = value.filter(|v| !CHANGES.contains(v)) {
                    return Err(format!("unknown lane change {v}"));
                }
                let i = mapache_tools::u64_param(params, "lane")? as usize;
                l.dir_mut(dir).get_mut(i).ok_or_else(|| format!("no lane {i}"))?.change = value.unwrap_or("").to_string();
            }
            "parking" | "parking_orientation" | "parking_restriction" | "parking_fee" | "parking_maxstay" | "parking_access" | "parking_tidy" => {
                let mut park = l.parking.clone();
                if key != "parking_tidy" {
                    let side = match params.get("side").and_then(Value::as_str) {
                        Some("left") => 0,
                        Some("right") => 1,
                        Some("both") => 2,
                        _ => return Err("side must be left, right or both".into()),
                    };
                    let known: Option<&[&str]> = match key {
                        "parking" => Some(PARKINGS),
                        "parking_orientation" => Some(ORIENTATIONS),
                        "parking_restriction" => Some(RESTRICTIONS),
                        "parking_fee" => Some(&["yes", "no"]),
                        "parking_access" => Some(PARKING_ACCESS),
                        _ => None,
                    };
                    if let (Some(known), Some(v)) = (known, value)
                        && !known.contains(&v)
                    {
                        return Err(format!("unknown {key} {v}"));
                    }
                    for i in if side == 2 { vec![0, 1] } else { vec![side] } {
                        let v = value.map(str::to_string);
                        match key {
                            "parking" => {
                                park[i].kind = v;
                                if park[i].parks() && park[i].orientation.is_none() {
                                    park[i].orientation = Some("parallel".into());
                                }
                            }
                            "parking_orientation" => park[i].orientation = v,
                            "parking_restriction" => park[i].restriction = v,
                            "parking_fee" => park[i].fee = v,
                            "parking_maxstay" => park[i].maxstay = v,
                            _ => park[i].access = v,
                        }
                    }
                }
                let changes = tags::write_parking(ds, w, &park);
                return Ok(lanes_output(ds, w, &changes));
            }
            "oneway" => return oneway(ds, w, l, value),
            "divider" => {
                if let Some(v) = value.filter(|v| !tags::DIVIDERS.contains(v)) {
                    return Err(format!("unknown divider {v}"));
                }
                if value.is_some() && l.oneway != 0 {
                    return Err("A one-way road has no line between two ways".into());
                }
                if value.is_some() && l.tagged && l.total() == 1 {
                    return Err("A road with one lane has no line between two ways".into());
                }
                let changes = tags::changed(ds, Prim::Way(w), vec![("divider".to_string(), value.map(str::to_string))]);
                return Ok(lanes_output(ds, w, &changes));
            }
            "markings" => return markings(ds, w, &l, value),
            "placement" => {
                if value == Some("transition") {
                    let want = vec![("placement".to_string(), Some("transition".to_string())), ("placement:forward".to_string(), None), ("placement:backward".to_string(), None)];
                    let changes = tags::changed(ds, Prim::Way(w), want);
                    return Ok(lanes_output(ds, w, &changes));
                }
                let placement = match value {
                    None => None,
                    Some(v) => {
                        let at = match v {
                            "left_of" => -1,
                            "middle_of" => 0,
                            "right_of" => 1,
                            v => return Err(format!("placement must be left_of, middle_of, right_of or transition, not {v}")),
                        };
                        if dir == "both_ways" {
                            return Err("The way runs along lanes forward or backward".into());
                        }
                        let i = mapache_tools::u64_param(params, "lane")? as usize;
                        if i >= l.dir(dir).len() {
                            return Err(format!("no lane {i}"));
                        }
                        Some(tags::Placement { dir: if dir == "backward" { "backward" } else { "forward" }, lane: i, at })
                    }
                };
                let mut changes = tags::write_placement(ds, w, &l, placement);
                if placement.is_none() && ds.tag(Prim::Way(w), "placement") == Some("transition") {
                    changes.push(("placement".to_string(), None));
                }
                return Ok(lanes_output(ds, w, &changes));
            }
            "cycle" | "cycle_oneway" => {
                let side = match params.get("side").and_then(Value::as_str) {
                    Some("left") => 0,
                    Some("right") => 1,
                    _ => return Err("side must be left or right".into()),
                };
                let (mut cycle, mut oneway) = (l.cycle.clone(), l.cycle_oneway);
                if key == "cycle" {
                    if let Some(v) = value.filter(|v| !CYCLEWAYS.contains(v)) {
                        return Err(format!("unknown bike lane {v}"));
                    }
                    cycle[side] = value.map(str::to_string);
                } else {
                    oneway[side] = match value {
                        None => None,
                        Some("1" | "yes") => Some(1),
                        Some("-1") => Some(-1),
                        Some("0" | "no") => Some(0),
                        Some(v) => return Err(format!("bike lane direction must be 1, -1 or 0, not {v}")),
                    };
                }
                let changes = tags::write_cycle(ds, w, &cycle, &oneway);
                return Ok(lanes_output(ds, w, &changes));
            }
            "tidy" if !l.tagged => return Ok(Output { command: Command::new("Set a road's lanes"), select: None }),
            "tidy" => {}
            k => return Err(format!("unknown key {k}")),
        }
        l.tagged = true;
        let changes = tags::write(ds, w, &l);
        Ok(lanes_output(ds, w, &changes))
    }
}

pub struct SplitLanes;

const SAME_NODE_M: f64 = 2.0;

impl Tool for SplitLanes {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "lanes_split",
            icon: "scissors",
            name: "Change lanes from here",
            description: "Split a road where its lanes change, on a node there or a new one, and select the piece after (params: way or target, at: [lat, lon])",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, _: &DataSet, _: &[Prim]) -> Result<(), String> {
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        use mapache_core::{EastNorth, LatLon};
        let clicked = match mapache_tools::prim_param(ds, params, "target")? {
            Some(Prim::Way(w)) if crate::is_drawn(ds, w) => Some(w),
            _ => None,
        };
        let w = match clicked.filter(|_| params.get("way").is_none()) {
            Some(w) => w,
            None => mapache_tools::way_param(ds, sel, params, "way", "Select a road")?,
        };
        if !crate::has_lanes(ds, w) || ds.way(w).is_closed() {
            return Err("Not a road with lanes".into());
        }
        let at = mapache_tools::latlon_param(params, "at")?.ok_or("missing \"at\": [lat, lon]")?.project();
        let nodes = ds.way(w).nodes.clone();
        let en: Vec<EastNorth> = nodes.iter().map(|&n| ds.coord(n).project()).collect();
        let line: Vec<[f64; 2]> = en.iter().map(|q| [q.x, q.y]).collect();
        let n = mapache_core::plane::nearest_on_line(&line, [at.x, at.y]).ok_or("Not a road with lanes")?;
        let (seg, on) = (n.seg, EastNorth::new(n.at[0], n.at[1]));
        let near = |k: usize| mapache_core::geodesy::distance(ds.coord(nodes[k]), LatLon::from_en(on)) <= SAME_NODE_M;
        let mut cmd = Command::new("Change lanes from here");
        let mut put: Vec<Edit> = Vec::new();
        let cut = if near(seg) {
            nodes[seg]
        } else if near(seg + 1) {
            nodes[seg + 1]
        } else {
            let n = ds.alloc_node(LatLon::from_en(on));
            put.push(ds.create_edit(Prim::Node(n)));
            let mut list = nodes.clone();
            list.insert(seg + 1, n);
            put.push(Edit::WayNodes { way: w, nodes: list });
            n
        };
        let ns = if put.is_empty() { nodes.clone() } else { let mut l = nodes.clone(); l.insert(seg + 1, cut); l };
        if cut == ns[0] || cut == ns[ns.len() - 1] {
            return Err("That is the road's end, so its lanes can change there already".into());
        }
        let undo = ds.apply_all(put.clone());
        let mut split = Command::new("");
        let mut sp = mapache_tools::topology::split::Splitter::new();
        let pieces = sp.split(ds, &mut split, w, &std::iter::once(cut).collect());
        sp.finish(ds, &mut split);
        ds.apply_all(undo);
        cmd.edits.extend(put);
        cmd.edits.extend(split.edits);
        let after = pieces.iter().find(|(_, ns)| ns.first() == Some(&cut)).map(|(p, _)| Prim::Way(*p));
        Ok(Output { command: cmd, select: after.map(|p| vec![p]) })
    }
}

fn lanes_output(ds: &mut DataSet, w: mapache_core::WayIdx, changes: &[(String, Option<String>)]) -> Output {
    let mut cmd = Command::new("Set a road's lanes");
    if !changes.is_empty() {
        cmd.push(Edit::Tags { prim: Prim::Way(w), tags: ds.tags_with(Prim::Way(w), changes.iter()) });
    }
    Output { command: cmd, select: None }
}

fn markings(ds: &mut DataSet, w: mapache_core::WayIdx, l: &tags::Lanes, value: Option<&str>) -> Result<Output, String> {
    let p = Prim::Way(w);
    let mut changes = Vec::new();
    match value {
        Some("no") => changes.push(("lane_markings".to_string(), Some("no".to_string()))),
        Some("yes") => {
            if l.markings == Some(false) {
                changes.push(("lane_markings".to_string(), None));
            }
        }
        _ => return Err("markings must be yes or no".into()),
    }
    if ds.tag(p, "lanes") == Some("0") {
        changes.push(("lanes".to_string(), None));
    }
    let changes = tags::changed(ds, p, changes);
    Ok(lanes_output(ds, w, &changes))
}

fn oneway(ds: &mut DataSet, w: mapache_core::WayIdx, mut l: tags::Lanes, value: Option<&str>) -> Result<Output, String> {
    let on = match value {
        Some("yes") => true,
        Some("no") => false,
        _ => return Err("oneway must be yes or no".into()),
    };
    if (l.oneway != 0) == on {
        return Ok(Output { command: Command::new("Set a road's lanes"), select: None });
    }
    let mut changes = vec![("oneway".to_string(), Some(value.unwrap_or_default().to_string()))];
    if l.tagged {
        let (nf, nb, both) = (l.forward.len(), l.backward.len(), l.both_ways as usize);
        let mut placement = l.placement;
        if on {
            let turned = |x: &tags::Lane| if x.cycle { tags::Lane { turns: Vec::new(), ..x.clone() } } else { tags::Lane::default() };
            let centre = vec![tags::Lane::default(); both];
            let against: Vec<tags::Lane> = l.backward.iter().rev().map(turned).collect();
            let plain = if l.left_hand { [centre, against].concat() } else { [against, centre].concat() };
            let before = if l.left_hand { 0 } else { nb + both };
            if l.left_hand {
                l.forward.extend(plain);
            } else {
                l.forward.splice(0..0, plain);
            }
            l.backward.clear();
            l.both_ways = 0;
            l.centre_turns = None;
            if ds.tag(Prim::Way(w), "divider").is_some() {
                changes.push(("divider".to_string(), None));
            }
            placement = placement.map(|pl| match pl.dir {
                "backward" => {
                    let from_left = nb.saturating_sub(1 + pl.lane);
                    tags::Placement { dir: "forward", lane: if l.left_hand { nf + both + from_left } else { from_left }, at: -pl.at }
                }
                _ => tags::Placement { lane: pl.lane + before, ..pl },
            });
        }
        l.oneway = i8::from(on);
        l.sum_off = 0;
        l.split_guessed = false;
        changes.extend(tags::write(ds, w, &l));
        changes.extend(tags::write_placement(ds, w, &l, placement));
    }
    Ok(lanes_output(ds, w, &changes))
}

pub fn road_width(ds: &DataSet, w: mapache_core::WayIdx, l: &tags::Lanes) -> f64 {
    let usual = crate::lane_width_for(ds, w, l) as f64;
    let lanes: f64 = l.forward.iter().chain(&l.backward).map(|x| x.metres().map_or(usual, f64::from)).sum::<f64>() + l.both_ways as f64 * usual;
    let bikes = f64::from(crate::carriageway_bike_width(l, 0) + crate::carriageway_bike_width(l, 1));
    let parks = f64::from(crate::carriageway_parking_width(&l.parking[0]) + crate::carriageway_parking_width(&l.parking[1]));
    lanes + bikes + parks
}

pub fn parking_width(p: &tags::Parking) -> f32 {
    crate::carriageway_parking_width(p)
}

pub use mapache_core::highway::crossings_at;

fn kerb_along(ds: &DataSet, cn: &[mapache_core::NodeIdx], k: usize, step: i64, stop: impl Fn(mapache_core::NodeIdx) -> bool) -> Option<mapache_core::NodeIdx> {
    let mut j = k as i64 + step;
    while j >= 0 && (j as usize) < cn.len() {
        let m = cn[j as usize];
        if stop(m) {
            return None;
        }
        if ds.tag(Prim::Node(m), "barrier") == Some("kerb") {
            return Some(m);
        }
        j += step;
    }
    None
}

fn kerb_snap(dir: [f64; 2], road: [f64; 2], half: f64) -> Option<[f64; 2]> {
    let v = mapache_core::plane::unit(dir)?;
    let sin = mapache_core::plane::cross(road, v).abs();
    (sin > 0.3).then(|| [v[0] * half / sin, v[1] * half / sin])
}

pub fn kerbs_to_snap(ds: &DataSet, w: mapache_core::WayIdx) -> Vec<(mapache_core::NodeIdx, mapache_core::LatLon)> {
    use mapache_core::geodesy::{self, Plane};
    use mapache_core::NodeIdx;
    let l = tags::read(ds, w);
    if !l.tagged {
        return vec![];
    }
    let half = road_width(ds, w, &l) / 2.0;
    let nodes = &ds.way(w).nodes;
    let mut out = Vec::new();
    for (i, &n) in nodes.iter().enumerate() {
        let crossings = crossings_at(ds, n, Some(w));
        if crossings.is_empty() {
            continue;
        }
        let plane = Plane::new(ds.coord(n));
        let at = |m: NodeIdx| plane.to_plane(ds.coord(m));
        let (a, b) = (at(nodes[i.saturating_sub(1)]), at(nodes[(i + 1).min(nodes.len() - 1)]));
        let Some(road) = mapache_core::plane::unit([b[0] - a[0], b[1] - a[1]]) else { continue };
        for c in crossings {
            let cn = &ds.way(c).nodes;
            for k in (0..cn.len()).filter(|&k| cn[k] == n) {
                let far = |m: NodeIdx| mapache_core::plane::len(at(m)) > 20.0;
                let (a, b) = (kerb_along(ds, cn, k, -1, far), kerb_along(ds, cn, k, 1, far));
                let dir = match (a, b) {
                    (Some(a), Some(b)) => mapache_core::plane::sub(at(b), at(a)),
                    (Some(a), None) => mapache_core::plane::mul(at(a), -1.0),
                    (None, Some(b)) => at(b),
                    (None, None) => continue,
                };
                let Some([ox, oy]) = kerb_snap(dir, road, half) else { continue };
                for (kerb, sign) in [(a, -1.0), (b, 1.0)] {
                    if let Some(m) = kerb {
                        out.push((m, plane.to_map([ox * sign, oy * sign])));
                    }
                }
            }
        }
    }
    out.retain(|(m, to)| geodesy::distance(ds.coord(*m), *to) > 0.1);
    out.sort_by_key(|x| x.0);
    out.dedup_by_key(|x| x.0);
    out
}

pub fn kerbs_out_of_line(ds: &DataSet, w: mapache_core::WayIdx) -> Vec<mapache_core::NodeIdx> {
    use mapache_core::NodeIdx;
    let snapped: Vec<NodeIdx> = kerbs_to_snap(ds, w).into_iter().map(|(m, _)| m).collect();
    let mut out = Vec::new();
    for &n in &ds.way(w).nodes {
        let flat = mapache_core::geodesy::Flat::new(ds.coord(n));
        let en = |m: NodeIdx| {
            let [x, y] = flat.to_xy(ds.coord(m));
            mapache_core::EastNorth::new(x, y)
        };
        let o = en(n);
        for c in crossings_at(ds, n, Some(w)) {
            let cn = &ds.way(c).nodes;
            for k in (0..cn.len()).filter(|&k| cn[k] == n) {
                let (Some(ka), Some(kb)) = (kerb_along(ds, cn, k, -1, |_| false), kerb_along(ds, cn, k, 1, |_| false)) else { continue };
                if !snapped.contains(&ka) && !snapped.contains(&kb) {
                    continue;
                }
                let (a, b) = (en(ka), en(kb));
                let (dx, dy) = (b.x - a.x, b.y - a.y);
                let l = (dx * dx + dy * dy).sqrt();
                if l > 0.0 && ((dx * (o.y - a.y) - dy * (o.x - a.x)) / l).abs() > 0.5 {
                    out.push(n);
                }
            }
        }
    }
    out
}

pub struct SnapKerbs;

impl Tool for SnapKerbs {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "lanes_snap_kerbs",
            icon: "magnet",
            name: "Snap curbs to the road's edges",
            description: "Move the curbs of a road's crossings along them to its edges, as wide as its lanes (params: way)",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, _: &DataSet, _: &[Prim]) -> Result<(), String> {
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let w = mapache_tools::way_param(ds, sel, params, "way", "Select a road")?;
        let moves = kerbs_to_snap(ds, w);
        if moves.is_empty() {
            return Err("No curbs to move on this road's crossings".into());
        }
        let mut cmd = Command::new("Snap curbs to the road's edges");
        for (n, to) in moves {
            cmd.push(Edit::Coord { node: n, coord: to });
        }
        Ok(Output { command: cmd, select: None })
    }
}

pub fn kerb_drag(ds: &DataSet, k: mapache_core::NodeIdx, to: mapache_core::EastNorth) -> Option<(mapache_core::EastNorth, Option<(mapache_core::NodeIdx, mapache_core::EastNorth)>)> {
    use mapache_core::{EastNorth, NodeIdx};
    if ds.tag(Prim::Node(k), "barrier") != Some("kerb") {
        return None;
    }
    let en = |n: NodeIdx| ds.coord(n).project();
    for c in crossings_at(ds, k, None) {
        let cn = &ds.way(c).nodes;
        let Some(i) = cn.iter().position(|&x| x == k) else { continue };
        for step in [-1i64, 1] {
            let mut j = i as i64 + step;
            while j >= 0 && (j as usize) < cn.len() {
                let n = cn[j as usize];
                let road = ds.ways_of(n).find(|&r| r != c && crate::is_road(ds, r));
                if let Some(r) = road {
                    let rn = &ds.way(r).nodes;
                    let ri = rn.iter().position(|&x| x == n)?;
                    let (a, b) = (en(rn[ri.saturating_sub(1)]), en(rn[(ri + 1).min(rn.len() - 1)]));
                    let [ux, uy] = mapache_core::plane::unit(mapache_core::plane::sub(b.xy(), a.xy()))?;
                    let (p, k0) = (en(n), en(k));
                    let s = (to.x - k0.x) * ux + (to.y - k0.y) * uy;
                    let k1 = EastNorth::new(k0.x + ux * s, k0.y + uy * s);
                    let across = |q: EastNorth| ux * (q.y - p.y) - uy * (q.x - p.x);
                    let hk = across(k0);
                    let other = kerb_along(ds, cn, j as usize, step, |_| false).filter(|_| hk.abs() > 1e-9).map(|o| {
                        let ratio = across(en(o)).abs() / hk.abs();
                        (o, EastNorth::new(p.x - (k1.x - p.x) * ratio, p.y - (k1.y - p.y) * ratio))
                    });
                    return Some((k1, other));
                }
                j += step;
            }
        }
    }
    None
}

pub fn crossing_drag(ds: &DataSet, n: mapache_core::NodeIdx, to: mapache_core::EastNorth) -> Option<(mapache_core::EastNorth, Vec<(mapache_core::NodeIdx, mapache_core::EastNorth)>)> {
    use mapache_core::{EastNorth, NodeIdx};
    let plane = mapache_core::geodesy::Plane::new(ds.coord(n));
    let en = |m: NodeIdx| {
        let [x, y] = plane.to_plane(ds.coord(m));
        EastNorth::new(x, y)
    };
    let back = |p: EastNorth| plane.to_en([p.x, p.y]);
    let to = {
        let [x, y] = plane.to_plane_en(to);
        EastNorth::new(x, y)
    };
    let crossings = crossings_at(ds, n, None);
    if crossings.is_empty() {
        return None;
    }
    let r = ds.ways_of(n).find(|&r| crate::is_road(ds, r))?;
    let rn = &ds.way(r).nodes;
    let i = rn.iter().position(|&x| x == n)?;
    if i == 0 || i + 1 >= rn.len() {
        return None;
    }
    let (p0, a, b) = (en(n), en(rn[i - 1]), en(rn[i + 1]));
    let (ux, uy) = (b.x - a.x, b.y - a.y);
    let ul = (ux * ux + uy * uy).sqrt();
    if ul <= 0.0 {
        return None;
    }
    let (ux, uy) = (ux / ul, uy / ul);
    let along = |q: EastNorth| (q.x - p0.x) * ux + (q.y - p0.y) * uy;
    let s = along(to).clamp(along(a) * 0.98, along(b) * 0.98);
    let (dx, dy) = (ux * s, uy * s);
    let n1 = EastNorth::new(p0.x + dx, p0.y + dy);
    let l = tags::read(ds, r);
    let half = l.tagged.then(|| road_width(ds, r, &l) / 2.0);
    let mut kerbs = Vec::new();
    for c in crossings {
        let cn = &ds.way(c).nodes;
        for k in (0..cn.len()).filter(|&k| cn[k] == n) {
            let (a, b) = (kerb_along(ds, cn, k, -1, |_| false), kerb_along(ds, cn, k, 1, |_| false));
            let dir = match (a, b) {
                (Some(a), Some(b)) => Some((en(b).x - en(a).x, en(b).y - en(a).y)),
                (Some(a), None) => Some((p0.x - en(a).x, p0.y - en(a).y)),
                (None, Some(b)) => Some((en(b).x - p0.x, en(b).y - p0.y)),
                (None, None) => None,
            };
            let snap = half.zip(dir).and_then(|(h, (vx, vy))| kerb_snap([vx, vy], [ux, uy], h)).map(|[x, y]| (x, y));
            for (kerb, sign) in [(a, -1.0), (b, 1.0)] {
                let Some(m) = kerb else { continue };
                let at = match snap {
                    Some((ox, oy)) => EastNorth::new(n1.x + ox * sign, n1.y + oy * sign),
                    None => {
                        let q = en(m);
                        EastNorth::new(q.x + dx, q.y + dy)
                    }
                };
                kerbs.push((m, back(at)));
            }
        }
    }
    kerbs.sort_by_key(|k| k.0);
    kerbs.dedup_by_key(|k| k.0);
    Some((back(n1), kerbs))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{LatLon, Meta, WayIdx};
    use serde_json::json;

    use crate::test_road as road;

    #[test]
    fn a_cycle_paths_lanes_are_set() {
        let set = |tags: &[(&str, &str)], params: Value| {
            let (mut ds, w) = road(tags);
            let out = SetLanes.run(&mut ds, &[Prim::Way(w)], &params)?;
            ds.apply_all(out.command.edits);
            let mut t: Vec<String> = ds.tag_pairs(Prim::Way(w)).filter(|(k, _)| *k != "highway").map(|(k, v)| format!("{k}={v}")).collect();
            t.sort();
            Ok::<_, String>(t.join(" "))
        };
        let path = ("highway", "cycleway");
        assert_eq!(set(&[path], json!({ "key": "total", "value": "2" })).unwrap(), "lanes=2");
        assert_eq!(set(&[path, ("lanes", "2")], json!({ "key": "count", "direction": "forward", "value": "2" })).unwrap(), "lanes:backward=1 lanes:forward=2 lanes=3");
        assert_eq!(set(&[path, ("lanes", "2")], json!({ "key": "oneway", "value": "yes" })).unwrap(), "lanes=2 oneway=yes");
        let one_way = [path, ("lanes", "2"), ("oneway", "yes")];
        assert_eq!(set(&one_way, json!({ "key": "turns", "direction": "forward", "lane": 0, "value": "left" })).unwrap(), "lanes=2 oneway=yes turn:lanes=left|none");
        assert_eq!(set(&[path, ("lanes", "2"), ("oneway", "yes"), ("turn:lanes", "left|through|right")], json!({ "key": "turns", "direction": "forward", "lane": 0, "value": "through" })).unwrap(), "lanes=2 oneway=yes turn:lanes=through|through|right");
        for only_roads in [
            json!({ "key": "bus", "direction": "forward", "lane": 0, "value": "yes" }),
            json!({ "key": "access", "direction": "forward", "lane": 0, "mode": "hgv", "value": "no" }),
            json!({ "key": "parking", "side": "left", "value": "lane" }),
            json!({ "key": "cycle", "side": "left", "value": "lane" }),
            json!({ "key": "placement", "direction": "forward", "lane": 0, "value": "left_of" }),
            json!({ "key": "count", "direction": "both_ways", "value": "1" }),
        ] {
            assert_eq!(set(&one_way, only_roads).unwrap_err(), "Only roads have this, not cycle paths");
        }
        assert!(set(&[("highway", "footway")], json!({ "key": "total", "value": "2" })).is_err());
    }

    #[test]
    fn a_cycle_path_has_the_panel() {
        use mapache_editor::module::Module;
        for tags in [&[("highway", "cycleway")][..], &[("highway", "cycleway"), ("lanes", "2")]] {
            let (mut ds, w) = road(tags);
            let ins = crate::Lanes.inspect(&ds, &[Prim::Way(w)]).unwrap();
            let panel = ins.lanes.unwrap();
            assert!(panel.cycle_path && panel.tagged == (tags.len() > 1));
            let out = SplitLanes.run(&mut ds, &[Prim::Way(w)], &json!({ "at": [0.0, 0.0005] })).unwrap();
            assert!(out.select.is_some());
        }
        let (ds, w) = road(&[("highway", "footway")]);
        assert!(crate::Lanes.inspect(&ds, &[Prim::Way(w)]).is_none());
    }

    fn crossing(out: f64, skew: f64) -> (DataSet, mapache_core::WayIdx) {
        use mapache_core::{LatLon, Meta};
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let d = out / 111_000.0;
        let a = ds.load_node(m(1), Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Default::default(), LatLon::from_degrees(0.0, 0.001));
        let kerb = ds.make_tags([("barrier", "kerb")]);
        let n = ds.load_node(m(3), kerb.clone(), LatLon::from_degrees(d, 0.001 + skew / 111_000.0));
        let s = ds.load_node(m(4), kerb, LatLon::from_degrees(-d, 0.001));
        let t = ds.make_tags([("highway", "secondary"), ("lanes", "2")]);
        let w = ds.load_way(m(100), t, vec![a, b]);
        let c = ds.make_tags([("highway", "footway"), ("footway", "crossing")]);
        ds.load_way(m(101), c, vec![n, b, s]);
        ds.finish_load();
        (ds, w)
    }

    #[test]
    fn kerbs_out_of_line_only_when_the_fix_moves_them() {
        let (ds, w) = crossing(4.0, 2.0);
        assert!(!kerbs_out_of_line(&ds, w).is_empty(), "near and askew: warned and snapped");
        assert!(!kerbs_to_snap(&ds, w).is_empty());
        let (ds, w) = crossing(30.0, 4.0);
        assert!(kerbs_to_snap(&ds, w).is_empty(), "kerbs past 20 m aren't moved");
        assert!(kerbs_out_of_line(&ds, w).is_empty(), "so they aren't warned about");
    }

    fn set(ds: &mut DataSet, params: Value) -> Result<(), String> {
        let out = SetLanes.run(ds, &[], &params)?;
        ds.apply_all(out.command.edits);
        Ok(())
    }

    fn lane_tags(ds: &DataSet, w: WayIdx) -> Vec<String> {
        let mut v: Vec<String> = ds.tag_pairs(Prim::Way(w)).filter(|(k, _)| k.contains("lanes")).map(|(k, v)| format!("{k}={v}")).collect();
        v.sort();
        v
    }

    #[test]
    fn counts_and_arrows_on_a_two_way_road() {
        let (mut ds, w) = road(&[("highway", "secondary")]);
        assert!(set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "turns", "lane": 0, "value": "left" })).is_err());
        set(&mut ds, json!({ "way": "w100", "key": "tidy" })).unwrap();
        assert!(lane_tags(&ds, w).is_empty(), "tidy doesn't map lanes");
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "count", "value": "2" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes:forward=2"]);
        assert_eq!(tags::read(&ds, w).backward.len(), 0);
        set(&mut ds, json!({ "way": "w100", "direction": "backward", "key": "count", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes:backward=1", "lanes:forward=2", "lanes=3"]);
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "turns", "lane": 0, "value": "through;left" })).unwrap();
        set(&mut ds, json!({ "way": "w100", "direction": "both_ways", "key": "count", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes:backward=1", "lanes:both_ways=1", "lanes:forward=2", "lanes=4", "turn:lanes:both_ways=left", "turn:lanes:forward=left;through|none"]);
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "turns", "lane": 0, "value": null })).unwrap();
        assert!(!lane_tags(&ds, w).iter().any(|t| t.starts_with("turn:lanes:forward")));
        assert!(lane_tags(&ds, w).contains(&"turn:lanes:both_ways=left".to_string()));
    }

    #[test]
    fn total_for_a_road_not_mapped() {
        let (mut ds, w) = road(&[("highway", "residential")]);
        set(&mut ds, json!({ "way": "w100", "key": "total", "value": "2" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2"]);
        let l = tags::read(&ds, w);
        assert_eq!((l.forward.len(), l.backward.len()), (1, 1));
        assert!(set(&mut ds, json!({ "way": "w100", "key": "total", "value": "3" })).is_err());
        let (mut ds, w) = road(&[("highway", "residential"), ("oneway", "yes")]);
        set(&mut ds, json!({ "way": "w100", "key": "total", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=1"]);
        let (mut ds, w) = road(&[("highway", "residential")]);
        set(&mut ds, json!({ "way": "w100", "key": "total", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=1"]);
        assert!(tags::read(&ds, w).shared());
    }

    #[test]
    fn one_lane_both_ways_share() {
        let tag = |ds: &DataSet, w, k: &str| ds.tag(Prim::Way(w), k).map(str::to_string);
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "1")]);
        set(&mut ds, json!({ "way": "w100", "direction": "backward", "key": "count", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2"]);
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "1")]);
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "count", "value": "2" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes:backward=1", "lanes:forward=2", "lanes=3"]);
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "2"), ("lanes:forward", "1"), ("lanes:backward", "1")]);
        set(&mut ds, json!({ "way": "w100", "direction": "backward", "key": "count", "value": "0" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=1"]);
        assert!(tags::read(&ds, w).shared());
        let (mut ds, w) = road(&[("highway", "residential")]);
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "count", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=1"]);
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "1"), ("lanes:both_ways", "1")]);
        set(&mut ds, json!({ "way": "w100", "key": "divider", "value": null })).unwrap();
        assert_eq!(tag(&ds, w, "lanes:both_ways").as_deref(), Some("1"));
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "1")]);
        set(&mut ds, json!({ "way": "w100", "key": "oneway", "value": "yes" })).unwrap();
        assert_eq!((tag(&ds, w, "lanes").as_deref(), tag(&ds, w, "oneway").as_deref()), (Some("1"), Some("yes")));
    }

    #[test]
    fn down_to_no_lanes() {
        let (mut ds, w) = road(&[("highway", "residential"), ("oneway", "yes"), ("lanes", "1")]);
        set(&mut ds, json!({ "way": "w100", "key": "count", "value": "0" })).unwrap();
        assert!(lane_tags(&ds, w).is_empty());
        assert!(!tags::read(&ds, w).tagged);
        set(&mut ds, json!({ "way": "w100", "key": "count", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=1"]);
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "2")]);
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "count", "value": "0" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=1"]);
        set(&mut ds, json!({ "way": "w100", "direction": "both_ways", "key": "count", "value": "0" })).unwrap();
        assert!(lane_tags(&ds, w).is_empty());
        let mut issues = Vec::new();
        crate::checks::check(&ds, Prim::Way(w), &mut issues);
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn a_one_way_road_uses_the_plain_keys() {
        let (mut ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2")]);
        set(&mut ds, json!({ "way": "w100", "direction": "backward", "key": "turns", "lane": 1, "value": "right" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2", "turn:lanes=none|right"]);
        assert!(set(&mut ds, json!({ "way": "w100", "direction": "both_ways", "key": "count", "value": "1" })).is_err());
        assert!(set(&mut ds, json!({ "way": "w100", "key": "turns", "lane": 0, "value": "up" })).is_err());
        set(&mut ds, json!({ "way": "w100", "key": "turns", "lane": 0, "value": "slide_left" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2", "turn:lanes=slide_left|right"]);
    }

    #[test]
    fn a_contraflow_bus_lane_stays() {
        let (mut ds, w) = road(&[
            ("highway", "primary"),
            ("oneway", "yes"),
            ("oneway:bus", "no"),
            ("lanes", "3"),
            ("lanes:forward", "2"),
            ("lanes:backward", "1"),
            ("bus:lanes:backward", "designated"),
        ]);
        let l = tags::read(&ds, w);
        assert_eq!((l.forward.len(), l.backward.len()), (2, 1));
        assert!(l.backward[0].is_bus());
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "turns", "lane": 0, "value": "left" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["bus:lanes:backward=designated", "lanes:backward=1", "lanes:forward=2", "lanes=3", "turn:lanes:forward=left|none"]);
        let mut issues = Vec::new();
        crate::checks::check(&ds, Prim::Way(w), &mut issues);
        assert!(!issues.iter().any(|i| i.code == "ln_oneway_directional"), "{issues:?}");
    }

    #[test]
    fn keys_not_understood_stay() {
        let (mut ds, w) = road(&[("highway", "secondary"), ("lanes", "2"), ("width:lanes", "3.25|3.25"), ("change:lanes", "no|no"), ("lanes:bus", "1")]);
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "turns", "lane": 0, "value": "left" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "width:lanes"), Some("3.25|3.25"));
        assert_eq!(ds.tag(Prim::Way(w), "change:lanes"), Some("no|no"));
        assert_eq!(ds.tag(Prim::Way(w), "lanes:bus"), Some("1"));
        let (mut ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("width:lanes:forward", "3|3.5")]);
        assert_eq!(tags::read(&ds, w).forward[1].width, "3.5");
        set(&mut ds, json!({ "way": "w100", "key": "tidy" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2", "width:lanes=3|3.5"]);
    }

    #[test]
    fn bus_and_bike_lanes() {
        let (mut ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2")]);
        set(&mut ds, json!({ "way": "w100", "key": "bus", "lane": 1, "value": "yes" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["bus:lanes=yes|designated", "lanes=2"]);
        set(&mut ds, json!({ "way": "w100", "key": "bus", "lane": 1, "value": "no" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2"]);
        set(&mut ds, json!({ "way": "w100", "key": "cycle", "side": "right", "value": "lane" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "cycleway:right"), Some("lane"));
        assert!(set(&mut ds, json!({ "way": "w100", "key": "cycle", "side": "right", "value": "wide" })).is_err());
        assert_eq!(lane_tags(&ds, w), ["lanes=2"]);
        set(&mut ds, json!({ "way": "w100", "key": "cycle_oneway", "side": "right", "value": "-1" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "cycleway:right:oneway"), Some("-1"));
        set(&mut ds, json!({ "way": "w100", "key": "access", "mode": "hgv", "lane": 1, "value": "no" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "hgv:lanes"), Some("|no"));
        set(&mut ds, json!({ "way": "w100", "key": "width", "lane": 0, "value": "3.5" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "width:lanes"), Some("3.5|"));
        assert!(set(&mut ds, json!({ "way": "w100", "key": "width", "lane": 0, "value": "30" })).is_err());
        set(&mut ds, json!({ "way": "w100", "key": "change", "lane": 0, "value": "not_right" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "change:lanes"), Some("not_right|yes"));
        set(&mut ds, json!({ "way": "w100", "key": "change", "lane": 0, "value": "yes" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "change:lanes"), None);
        assert!(set(&mut ds, json!({ "way": "w100", "key": "change", "lane": 0, "value": "maybe" })).is_err());
        set(&mut ds, json!({ "way": "w100", "key": "placement", "lane": 0, "value": "right_of" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "placement"), Some("right_of:1"));
        assert_eq!(tags::read(&ds, w).placement, Some(tags::Placement { dir: "forward", lane: 0, at: 1 }));
        set(&mut ds, json!({ "way": "w100", "key": "placement", "value": null })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "placement"), None);
        assert!(set(&mut ds, json!({ "way": "w100", "key": "placement", "lane": 5, "value": "left_of" })).is_err());
    }

    #[test]
    fn a_centre_turn_lane_says_it_is_for_turning() {
        let (mut ds, w) = road(&[("highway", "secondary"), ("lanes", "2")]);
        set(&mut ds, json!({ "way": "w100", "direction": "both_ways", "key": "count", "value": "1" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes:both_ways=1", "lanes=3", "turn:lanes:both_ways=left"]);
        set(&mut ds, json!({ "way": "w100", "direction": "both_ways", "key": "count", "value": "0" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2"]);
        let (mut ds, w) = road(&[("highway", "secondary"), ("lanes", "2"), ("driving_side", "left")]);
        set(&mut ds, json!({ "way": "w100", "direction": "both_ways", "key": "count", "value": "1" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "turn:lanes:both_ways"), Some("right"));
        let (mut ds, w) = road(&[("highway", "secondary"), ("lanes", "3"), ("lanes:both_ways", "1"), ("turn:lanes:both_ways", "left;through")]);
        set(&mut ds, json!({ "way": "w100", "direction": "both_ways", "key": "count", "value": "1" })).unwrap();
        set(&mut ds, json!({ "way": "w100", "direction": "forward", "key": "count", "value": "2" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "turn:lanes:both_ways"), Some("left;through"));
    }

    #[test]
    fn oneway_switched_keeps_the_lanes() {
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "3"), ("lanes:forward", "2"), ("turn:lanes:forward", "left|through"), ("turn:lanes:backward", "left"), ("divider", "solid_line"), ("placement:forward", "middle_of:1")]);
        set(&mut ds, json!({ "way": "w100", "key": "oneway", "value": "yes" })).unwrap();
        let tag = |ds: &DataSet, k: &str| ds.tag(Prim::Way(w), k).map(str::to_string);
        assert_eq!((tag(&ds, "oneway").as_deref(), tag(&ds, "lanes").as_deref()), (Some("yes"), Some("3")));
        assert_eq!(tag(&ds, "turn:lanes").as_deref(), Some("none|left|through"));
        assert_eq!(tag(&ds, "placement").as_deref(), Some("middle_of:2"));
        for k in ["lanes:forward", "lanes:backward", "turn:lanes:forward", "turn:lanes:backward", "divider", "placement:forward"] {
            assert_eq!(tag(&ds, k), None, "{k}");
        }
        set(&mut ds, json!({ "way": "w100", "key": "oneway", "value": "no" })).unwrap();
        assert_eq!((tag(&ds, "oneway").as_deref(), tag(&ds, "lanes").as_deref(), tag(&ds, "lanes:forward").as_deref()), (Some("no"), Some("3"), Some("3")));
        assert_eq!(tag(&ds, "turn:lanes:forward").as_deref(), Some("none|left|through"));
        let l = tags::read(&ds, w);
        assert_eq!((l.forward.len(), l.backward.len()), (3, 0));
        let (mut ds, w) = road(&[("highway", "residential")]);
        set(&mut ds, json!({ "way": "w100", "key": "oneway", "value": "yes" })).unwrap();
        assert_eq!(ds.tags(Prim::Way(w)).len(), 2);
        let (mut ds, w) = road(&[("highway", "residential"), ("oneway", "-1"), ("lanes", "2")]);
        set(&mut ds, json!({ "way": "w100", "key": "oneway", "value": "yes" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "oneway"), Some("-1"));
        set(&mut ds, json!({ "way": "w100", "key": "oneway", "value": "no" })).unwrap();
        let l = tags::read(&ds, w);
        assert_eq!((ds.tag(Prim::Way(w), "oneway"), l.forward.len(), l.backward.len()), (Some("no"), 0, 2));
        assert!(set(&mut ds, json!({ "way": "w100", "key": "oneway", "value": "-1" })).is_err());
    }

    #[test]
    fn lane_markings_with_the_centre_line() {
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "2"), ("divider", "solid_line")]);
        let tag = |ds: &DataSet, k: &str| ds.tag(Prim::Way(w), k).map(str::to_string);
        set(&mut ds, json!({ "way": "w100", "key": "markings", "value": "no" })).unwrap();
        assert_eq!((tag(&ds, "lane_markings").as_deref(), tag(&ds, "divider").as_deref(), tag(&ds, "lanes").as_deref()), (Some("no"), Some("solid_line"), Some("2")));
        assert_eq!(tags::read(&ds, w).markings, Some(false));
        set(&mut ds, json!({ "way": "w100", "key": "divider", "value": "no" })).unwrap();
        assert_eq!((tag(&ds, "lane_markings").as_deref(), tag(&ds, "divider").as_deref()), (Some("no"), Some("no")));
        set(&mut ds, json!({ "way": "w100", "key": "markings", "value": "yes" })).unwrap();
        assert_eq!(tag(&ds, "lane_markings"), None);
        let (mut ds, w) = road(&[("highway", "residential"), ("oneway", "yes"), ("lanes", "0")]);
        set(&mut ds, json!({ "way": "w100", "key": "markings", "value": "no" })).unwrap();
        assert_eq!(lane_tags(&ds, w), Vec::<String>::new());
        assert_eq!(ds.tag(Prim::Way(w), "lane_markings"), Some("no"));
        assert!(set(&mut ds, json!({ "way": "w100", "key": "markings", "value": "maybe" })).is_err());
    }

    #[test]
    fn divider_between_ways() {
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "2")]);
        set(&mut ds, json!({ "way": "w100", "key": "divider", "value": "double_solid_line" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "divider"), Some("double_solid_line"));
        assert_eq!(tags::read(&ds, w).divider.as_deref(), Some("double_solid_line"));
        set(&mut ds, json!({ "way": "w100", "key": "divider", "value": null })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "divider"), None);
        assert!(set(&mut ds, json!({ "way": "w100", "key": "divider", "value": "hedge" })).is_err());
        let (mut ds, w) = road(&[("highway", "residential"), ("oneway", "yes"), ("divider", "solid_line")]);
        assert!(set(&mut ds, json!({ "way": "w100", "key": "divider", "value": "no" })).is_err());
        set(&mut ds, json!({ "way": "w100", "key": "divider", "value": null })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "divider"), None);
        let (mut ds, _) = road(&[("highway", "residential"), ("lanes", "1")]);
        assert!(set(&mut ds, json!({ "way": "w100", "key": "divider", "value": "dashed_line" })).is_err());
    }

    #[test]
    fn parking_by_side() {
        let (mut ds, w) = road(&[("highway", "residential"), ("lanes", "2"), ("parking:lane:both", "parallel")]);
        set(&mut ds, json!({ "way": "w100", "key": "parking_tidy" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "parking:both"), Some("lane"));
        assert_eq!(ds.tag(Prim::Way(w), "parking:lane:both"), None);
        set(&mut ds, json!({ "way": "w100", "key": "parking", "side": "left", "value": "no" })).unwrap();
        set(&mut ds, json!({ "way": "w100", "key": "parking_orientation", "side": "right", "value": "diagonal" })).unwrap();
        let tags: Vec<String> = { let mut v: Vec<String> = ds.tag_pairs(Prim::Way(w)).filter(|(k, _)| k.starts_with("parking")).map(|(k, v)| format!("{k}={v}")).collect(); v.sort(); v };
        assert_eq!(tags, ["parking:left=no", "parking:right:orientation=diagonal", "parking:right=lane"]);
        assert!(set(&mut ds, json!({ "way": "w100", "key": "parking", "side": "left", "value": "garage" })).is_err());
        set(&mut ds, json!({ "way": "w100", "key": "parking_restriction", "side": "left", "value": "no_stopping" })).unwrap();
        set(&mut ds, json!({ "way": "w100", "key": "parking_maxstay", "side": "right", "value": "2 hours" })).unwrap();
        assert_eq!(ds.tag(Prim::Way(w), "parking:left:restriction"), Some("no_stopping"));
        assert_eq!(ds.tag(Prim::Way(w), "parking:right:maxstay"), Some("2 hours"));
        assert!(set(&mut ds, json!({ "way": "w100", "key": "parking_restriction", "side": "left", "value": "never" })).is_err());
    }

    #[test]
    fn split_where_the_lanes_change() {
        let (mut ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2")]);
        let (t, role) = (ds.make_tags([("type", "route"), ("route", "bus")]), ds.intern(""));
        let route = ds.load_relation(Meta { id: 300, version: 1, ..Default::default() }, t, vec![mapache_core::Member { prim: Prim::Way(w), role }]);
        ds.finish_load();
        let out = SplitLanes.run(&mut ds, &[], &json!({ "way": "w100", "at": [0.00001, 0.0005] })).unwrap();
        let after = out.select.clone().unwrap();
        ds.apply_all(out.command.edits);
        let Prim::Way(b) = after[0] else { panic!() };
        assert_ne!(b, w);
        assert_eq!((ds.way(w).nodes.len(), ds.way(b).nodes.len()), (2, 2));
        assert_eq!(ds.way(w).nodes[1], ds.way(b).nodes[0]);
        assert_eq!(ds.tag(Prim::Way(b), "lanes"), Some("2"));
        assert_eq!(ds.relation(route).members.iter().map(|m| m.prim).collect::<Vec<_>>(), vec![Prim::Way(w), Prim::Way(b)]);
        assert!(SplitLanes.run(&mut ds, &[], &json!({ "way": "w100", "at": [0.0, 0.0] })).is_err());
    }

    #[test]
    fn kerbs_snapped_to_the_edges() {
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
        let (a, m, b) = (node(&mut ds, 1, 0.0, 0.0), node(&mut ds, 2, 0.0, 0.0005), node(&mut ds, 3, 0.0, 0.001));
        let kerb = ds.make_tags([("barrier", "kerb")]);
        let k1 = ds.load_node(Meta { id: 4, version: 1, ..Default::default() }, kerb.clone(), LatLon::from_degrees(0.00005, 0.0005));
        let k2 = ds.load_node(Meta { id: 5, version: 1, ..Default::default() }, kerb, LatLon::from_degrees(-0.00005, 0.0005));
        let t = ds.make_tags([("highway", "primary"), ("lanes", "2")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, m, b]);
        let t = ds.make_tags([("highway", "footway"), ("footway", "crossing")]);
        ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, vec![k1, m, k2]);
        ds.finish_load();
        let out = SnapKerbs.run(&mut ds, &[], &json!({ "way": "w100" })).unwrap();
        ds.apply_all(out.command.edits);
        for k in [k1, k2] {
            let d = mapache_core::geodesy::distance(ds.coord(k), ds.coord(m));
            assert!((d - 3.2).abs() < 0.01, "{d}");
        }
        assert!(SnapKerbs.run(&mut ds, &[], &json!({ "way": "w100" })).is_err());
        ds.apply_all(vec![Edit::Coord { node: k1, coord: LatLon::from_degrees(0.00003, 0.00056) }]);
        let road = ds.find_way(100).unwrap();
        assert_eq!(kerbs_out_of_line(&ds, road), vec![m]);
        let out = SnapKerbs.run(&mut ds, &[], &json!({ "way": "w100" })).unwrap();
        ds.apply_all(out.command.edits);
        let (p1, pm, p2) = (ds.coord(k1).project(), ds.coord(m).project(), ds.coord(k2).project());
        let cross = (p1.x - pm.x) * (p2.y - pm.y) - (p1.y - pm.y) * (p2.x - pm.x);
        assert!(cross.abs() < 1e-3, "{cross}");
        assert!(kerbs_out_of_line(&ds, road).is_empty());
        let (p1, pm) = (ds.coord(k1).project(), ds.coord(m).project());
        let to = mapache_core::EastNorth::new(p1.x + 4.0, p1.y + 3.0);
        let (k_new, other) = kerb_drag(&ds, k1, to).unwrap();
        assert!((k_new.y - p1.y).abs() < 1e-6 && (k_new.x - p1.x - 4.0).abs() < 1e-6);
        let (o, o_new) = other.unwrap();
        assert_eq!(o, k2);
        let cross = (k_new.x - pm.x) * (o_new.y - pm.y) - (k_new.y - pm.y) * (o_new.x - pm.x);
        assert!(cross.abs() < 1e-6, "{cross}");
        assert!(((o_new.y - pm.y).abs() - (p1.y - pm.y).abs()).abs() < 1e-6);
        assert!(kerb_drag(&ds, m, to).is_none());
        let (q1, q2) = (ds.coord(k1).project(), ds.coord(k2).project());
        let (m_new, kerbs) = crossing_drag(&ds, m, mapache_core::EastNorth::new(pm.x + 5.0, pm.y + 2.0)).unwrap();
        assert!((m_new.x - pm.x - 5.0).abs() < 1e-6 && (m_new.y - pm.y).abs() < 1e-6);
        assert_eq!(kerbs.len(), 2);
        for (k, at) in kerbs {
            let q = if k == k1 { q1 } else { q2 };
            assert!((at.x - q.x - 5.0).abs() < 0.05 && (at.y - q.y).abs() < 0.05, "{at:?} {q:?}");
            let (lat, lon) = mapache_core::geo::unproject(at);
            let d = mapache_core::geodesy::distance_deg((lat, lon), (0.0, lon));
            assert!((d - 3.2).abs() < 0.01, "{d}");
        }
        let (far, _) = crossing_drag(&ds, m, mapache_core::EastNorth::new(pm.x + 1000.0, pm.y)).unwrap();
        assert!(far.x < ds.coord(b).project().x);
    }

    #[test]
    fn kerbs_on_the_ground_away_from_the_equator() {
        let plane = mapache_core::geodesy::Plane::at(19.4326, -99.1332);
        let (s, c) = 80f64.to_radians().sin_cos();
        let at = |along: f64, across: f64| plane.to_map([along * s + across * c, along * c - across * s]);
        let mut ds = DataSet::new();
        let mut node = |id: i64, p: LatLon, tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, p)
        };
        let (a, m, b) = (node(1, at(-60.0, 0.0), &[]), node(2, at(0.0, 0.0), &[]), node(3, at(60.0, 0.0), &[]));
        let (k1, k2) = (node(4, at(0.0, -5.0), &[("barrier", "kerb")]), node(5, at(0.0, 5.0), &[("barrier", "kerb")]));
        let t = ds.make_tags([("highway", "primary"), ("lanes", "2")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, m, b]);
        let t = ds.make_tags([("highway", "footway"), ("footway", "crossing")]);
        ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, vec![k1, m, k2]);
        ds.finish_load();
        let out = SnapKerbs.run(&mut ds, &[], &json!({ "way": "w100" })).unwrap();
        ds.apply_all(out.command.edits);
        for k in [k1, k2] {
            let d = mapache_core::geodesy::distance(ds.coord(k), ds.coord(m));
            assert!((d - 3.2).abs() < 0.01, "{d}");
        }
        assert!((mapache_core::geodesy::distance(ds.coord(k1), ds.coord(k2)) - 6.4).abs() < 0.01);
    }

    #[test]
    fn tidy_rewrites_the_directional_keys() {
        let (mut ds, w) = road(&[("highway", "primary"), ("oneway", "yes"), ("lanes:forward", "2"), ("turn:lanes:forward", "left|through")]);
        set(&mut ds, json!({ "way": "w100", "key": "tidy" })).unwrap();
        assert_eq!(lane_tags(&ds, w), ["lanes=2", "turn:lanes=left|through"]);
    }
}
