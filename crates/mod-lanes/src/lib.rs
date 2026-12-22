pub mod checks;
pub mod connectivity;
pub mod junction;
pub mod side;
pub mod tags;
pub mod tools;

use mapache_core::{DataSet, NodeIdx, Prim, WayIdx};
use mapache_editor::module::{ConnArm, ConnectivityPanel, Inspector, LanesPanel, MapMode, Module, ModuleInfo, PanelLane};

pub struct Lanes;

pub use mapache_core::highway::is_car_road as is_road;

pub fn is_cycle_path(ds: &DataSet, w: WayIdx) -> bool {
    mapache_core::highway::is_road_of(ds, w, &["cycleway"])
}

pub fn has_lanes(ds: &DataSet, w: WayIdx) -> bool {
    is_road(ds, w) || is_cycle_path(ds, w)
}

pub fn is_drawn(ds: &DataSet, w: WayIdx) -> bool {
    is_road(ds, w) || (is_cycle_path(ds, w) && ds.tag_pairs(Prim::Way(w)).any(|(k, _)| k.contains("lanes")))
}

pub fn is_ring(ds: &DataSet, w: WayIdx) -> bool {
    let closed = ds.way(w).is_closed() && ds.way(w).nodes.len() > 3;
    matches!(ds.tag(Prim::Way(w), "junction"), Some("roundabout" | "circular")) || (closed && mapache_core::highway::oneway(ds, w) != 0 && is_road(ds, w))
}

impl Module for Lanes {
    fn info(&self) -> ModuleInfo {
        ModuleInfo { id: "lanes", name: "Lanes", description: "A road seen from above, with its lanes each way and each lane's turn arrows", opt_in: true, early: false }
    }
    fn apply_settings(&self, s: &mapache_editor::config::Settings) {
        side::set_driving_side(&s.driving_side);
        side::set_centre_colour(&s.lanes_centre_colour);
    }

    fn tools(&self) -> Vec<Box<dyn mapache_tools::Tool>> {
        vec![Box::new(tools::SetLanes), Box::new(tools::SplitLanes), Box::new(tools::SnapKerbs), Box::new(connectivity::ConnectLanes), Box::new(connectivity::SplitAtJunction)]
    }

    fn checks(&self) -> Vec<mapache_validator::Check> {
        vec![checks::check, connectivity::check]
    }

    fn check_catalog(&self) -> Vec<(&'static str, &'static str)> {
        checks::CATALOG.iter().chain(connectivity::CATALOG).copied().collect()
    }

    fn inspect(&self, ds: &DataSet, sel: &[Prim]) -> Option<Inspector> {
        match sel {
            [Prim::Way(w)] if has_lanes(ds, *w) => Some(inspect(ds, *w)),
            [Prim::Node(n)] => inspect_junction(ds, *n),
            _ => None,
        }
    }
}

fn panel(lanes: &[tags::Lane]) -> Vec<PanelLane> {
    lanes
        .iter()
        .map(|l| PanelLane {
            turns: l.turns.clone(),
            bus: l.is_bus(),
            bus_conditional: l.bus_conditional,
            conditional: l.conditional,
            hov: l.hov,
            taxi: l.taxi,
            motorcycle: l.motorcycle,
            hgv_designated: l.hgv_designated,
            hgv_no: l.hgv_no,
            closed_gore: l.closed_gore,
            width: l.said_metres(),
            change: l.change.clone(),
            access: l.access.to_vec(),
            cycle: l.cycle,
            uncounted: l.uncounted,
            no_cars: l.no_cars,
        })
        .collect()
}

fn parse_road_width(ds: &DataSet, w: WayIdx, key: &str) -> Option<f32> {
    ds.tag(Prim::Way(w), key)
        .and_then(|v| mapache_core::measure::metres(&v.replace(',', ".")))
        .filter(|v| *v > 1.0 && *v < 60.0)
        .map(|v| v as f32)
}

pub fn carriageway_bike_width(l: &tags::Lanes, side: usize) -> f32 {
    if l.cycle_beside()[side].as_deref() == Some("lane") {
        l.cycle_width[side].unwrap_or(tags::BIKE_M)
    } else {
        0.0
    }
}

pub fn carriageway_parking_width(p: &tags::Parking) -> f32 {
    match p.kind.as_deref() {
        Some("lane" | "yes") => p.depth(),
        Some("half_on_kerb") => p.depth() / 2.0,
        _ => 0.0,
    }
}

pub fn lane_width_for(ds: &DataSet, w: WayIdx, l: &tags::Lanes) -> f32 {
    lane_width_said(ds, w, l, None)
}

/// The keys of a way's width at its first node and at its last.
pub const END_WIDTH_KEYS: [&str; 2] = ["width:start", "width:end"];

/// The usual lane width at one end of a way (0: its first node, 1: its
/// last) when `width:start` or `width:end` gives that end a width of its
/// own, read in place of `width` (and `width:carriageway`). None when the
/// end has none, or when `width:effective` says the width for the whole way.
pub fn lane_width_at_end(ds: &DataSet, w: WayIdx, l: &tags::Lanes, end: usize) -> Option<f32> {
    let key = END_WIDTH_KEYS[end.min(1)];
    if l.cycle_path {
        return cycle_path_width_m(ds, w, &[key]).map(|_| cycle_path_lane_width(ds, w, l, Some(key)));
    }
    if parse_road_width(ds, w, key).is_none() || parse_road_width(ds, w, "width:effective").is_some() {
        return None;
    }
    Some(lane_width_said(ds, w, l, Some(key)))
}

fn lane_width_said(ds: &DataSet, w: WayIdx, l: &tags::Lanes, end_key: Option<&str>) -> f32 {
    if l.cycle_path {
        return cycle_path_lane_width(ds, w, l, end_key);
    }
    let default_w = mapache_core::highway::LANE_WIDTH as f32;
    let all_dir = l.forward.iter().chain(&l.backward);
    let unmeasured_cars = all_dir.clone().filter(|x| !x.cycle && x.said_metres().is_none()).count() + l.both_ways as usize;
    if let Some(eff) = parse_road_width(ds, w, "width:effective") {
        let fixed_cars: f32 = all_dir.clone().filter(|x| !x.cycle).filter_map(tags::Lane::said_metres).sum();
        if unmeasured_cars > 0 {
            return ((eff - fixed_cars) / unmeasured_cars as f32).clamp(2.2, 5.0);
        }
        return (eff / l.total().max(1) as f32).clamp(2.2, 5.0);
    }
    let cw = end_key.and_then(|k| parse_road_width(ds, w, k)).or_else(|| parse_road_width(ds, w, "width:carriageway")).or_else(|| parse_road_width(ds, w, "width"));
    let Some(cw) = cw else {
        return default_w;
    };
    let fixed_in_lanes: f32 = all_dir.filter_map(tags::Lane::metres).sum();
    let fixed_sides = carriageway_bike_width(l, 0) + carriageway_bike_width(l, 1) + carriageway_parking_width(&l.parking[0]) + carriageway_parking_width(&l.parking[1]);
    if unmeasured_cars > 0 {
        ((cw - fixed_in_lanes - fixed_sides) / unmeasured_cars as f32).clamp(2.2, 5.0)
    } else {
        ((cw - fixed_sides) / l.total().max(1) as f32).clamp(2.2, 5.0)
    }
}

fn cycle_path_width_m(ds: &DataSet, w: WayIdx, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| ds.tag(Prim::Way(w), k).and_then(|v| mapache_core::measure::metres(&v.replace(',', "."))).filter(|m| (0.5..20.0).contains(m)))
}

fn cycle_path_lane_width(ds: &DataSet, w: WayIdx, l: &tags::Lanes, end_key: Option<&str>) -> f32 {
    let said: Vec<f32> = l.forward.iter().chain(&l.backward).filter_map(tags::Lane::said_metres).collect();
    let unsaid = l.total().saturating_sub(said.len()).max(1);
    let keys: Vec<&str> = end_key.into_iter().chain(["cycleway:width", "width"]).collect();
    cycle_path_width_m(ds, w, &keys).map_or(tags::BIKE_M, |m| ((m as f32 - said.iter().sum::<f32>()) / unsaid as f32).clamp(0.6, 3.0))
}

pub fn lane_width(ds: &DataSet, w: WayIdx, lanes: usize) -> f32 {
    let width = parse_road_width(ds, w, "width:carriageway").or_else(|| parse_road_width(ds, w, "width"));
    width.map_or(mapache_core::highway::LANE_WIDTH as f32, |m| (m / lanes.max(1) as f32).clamp(2.2, 5.0))
}

pub fn inspect_junction(ds: &DataSet, n: NodeIdx) -> Option<Inspector> {
    let (arms, through) = connectivity::arms(ds, n);
    let links = connectivity::at(ds, n);
    if arms.len() + through < 2 || (links.is_empty() && !arms.iter().any(|a| a.tagged)) {
        return None;
    }
    let id = |w: WayIdx| ds.osm_id(Prim::Way(w)).to_string();
    let label = |w: WayIdx| {
        let p = Prim::Way(w);
        ds.name_or_ref(p).map(str::to_string).unwrap_or_else(|| format!("{} {}", ds.tag(p, "highway").unwrap_or("road").replace('_', " "), id(w)))
    };
    let panel = ConnectivityPanel {
        node: ds.osm_id(Prim::Node(n)).to_string(),
        arms: arms
            .iter()
            .map(|a| ConnArm { way: id(a.way), label: label(a.way), lanes_in: a.lanes_in, lanes_out: a.lanes_out, bw: a.bw, turns_in: a.turns_in.clone(), dir: [a.dir.0 as f32, a.dir.1 as f32], width: a.width, x_in: a.x_in.clone(), x_out: a.x_out.clone(), x_bw: a.x_bw })
            .collect(),
        through,
        links: links.iter().map(|(f, t, v)| (id(*f), id(*t), v.clone())).collect(),
        action: "tool.lanes_connect".into(),
    };
    let summary = if links.is_empty() { "Lanes connect as usual".to_string() } else { format!("Connectivity relations: {}", links.len()) };
    Some(Inspector {
        title: "Lane connections".into(),
        summary,
        marks: connectivity::paths(ds, n).into_iter().map(|points| mapache_editor::module::Mark::Path { points }).collect(),
        connectivity: Some(panel),
        ..Default::default()
    })
}

pub fn inspect(ds: &DataSet, w: WayIdx) -> Inspector {
    let p = Prim::Way(w);
    let l = tags::read(ds, w);
    let label = mapache_core::highway::road_label(ds, w);
    let summary = if !l.tagged {
        "Lanes not mapped yet".to_string()
    } else if l.shared() {
        "One lane, shared by both ways".to_string()
    } else if l.oneway != 0 && l.counted() == 1 {
        "One lane, one way".to_string()
    } else if l.oneway != 0 {
        format!("{} lanes, one way", l.counted())
    } else if l.both_ways > 0 {
        format!("{} lanes: {} + {} and a center lane", l.counted(), tags::counted(&l.forward), tags::counted(&l.backward))
    } else {
        format!("{} lanes: {} + {}", l.counted(), tags::counted(&l.forward), tags::counted(&l.backward))
    };
    let lane_width = lane_width_for(ds, w, &l);
    Inspector {
        title: "Lanes".into(),
        summary,
        buttons: {
            let n = if l.cycle_path { 0 } else { tools::kerbs_to_snap(ds, w).len() };
            if n > 0 {
                vec![mapache_editor::module::Button { label: "Snap curbs to the road's edges".into(), icon: "magnet", action: "tool.lanes_snap_kerbs".into(), params: serde_json::json!({ "way": ds.osm_id(p).to_string() }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false }]
            } else {
                vec![]
            }
        },
        map_modes: if ds.way(w).is_closed() {
            vec![]
        } else {
            vec![MapMode {
                label: "Change lanes from here".into(),
                icon: "scissors",
                hint: if l.cycle_path { "Click the path where its lanes change. It is cut there and the piece after is selected" } else { "Click the road where its lanes change. It is cut there and the piece after is selected" }.into(),
                action: "tool.lanes_split".into(),
                anywhere: true,
                start: false,
            once: true,
            }]
        },
        lanes: Some(LanesPanel {
            way: ds.osm_id(p).to_string(),
            label,
            cycle_path: l.cycle_path,
            oneway: l.oneway,
            forward: panel(&l.forward),
            backward: panel(&l.backward),
            both_ways: l.both_ways,
            tagged: l.tagged,
            split_guessed: l.split_guessed,
            cycle_beside: l.cycle_beside(),
            cycle: l.cycle,
            cycle_width: l.cycle_width,
            cycle_advisory: l.cycle_advisory,
            cycle_protected_by_parking: l.cycle_protected_by_parking,
            cycle_oneway: l.cycle_oneway,
            parking: l.parking.clone().map(|p| mapache_editor::module::PanelParking { kind: p.kind, orientation: p.orientation, restriction: p.restriction, fee: p.fee, maxstay: p.maxstay, access: p.access, width: p.width }),
            shoulder: l.shoulder,
            shoulder_width: l.shoulder_width,
            left_hand: l.left_hand,
            yellow_centre: l.yellow_centre,
            reversible: l.reversible,
            lane_width,
            placement: l.placement.map(|p| (p.dir.to_string(), p.lane, p.at)),
            placement_transition: l.placement_transition,
            divider: l.divider.clone(),
            markings: l.markings,
            lanes_zero: ds.tag(p, "lanes") == Some("0"),
            action: "tool.lanes_set".into(),
        }),
        ..Default::default()
    }
}

#[cfg(test)]
pub(crate) fn test_road(tags: &[(&str, &str)]) -> (DataSet, WayIdx) {
    use mapache_core::{LatLon, Meta};
    let mut ds = DataSet::new();
    let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
    let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.001));
    let t = ds.make_tags(tags.iter().copied());
    let w = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
    ds.finish_load();
    (ds, w)
}
