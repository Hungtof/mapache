use crate::{DataSet, Prim, WayIdx};

pub const CAR_ROADS: &[&str] = &[
    "motorway", "motorway_link", "trunk", "trunk_link", "primary", "primary_link", "secondary", "secondary_link", "tertiary", "tertiary_link", "unclassified", "residential",
    "living_street", "service", "road", "busway",
];

pub const NOT_A_WAY: &[&str] = &["proposed", "construction", "platform", "corridor", "elevator", "bus_stop"];

pub fn is_way_value(h: &str) -> bool {
    !NOT_A_WAY.contains(&h)
}

pub fn is_way(ds: &DataSet, w: WayIdx) -> bool {
    ds.tag(Prim::Way(w), "highway").is_some_and(is_way_value)
}

pub fn is_road_of(ds: &DataSet, w: WayIdx, kinds: &[&str]) -> bool {
    let p = Prim::Way(w);
    ds.is_live(p) && ds.tag(p, "highway").is_some_and(|h| kinds.contains(&h)) && ds.tag(p, "area") != Some("yes")
}

pub fn is_car_road(ds: &DataSet, w: WayIdx) -> bool {
    is_road_of(ds, w, CAR_ROADS)
}

pub fn road_label(ds: &DataSet, w: WayIdx) -> String {
    let p = Prim::Way(w);
    ds.name_or_ref(p).map(str::to_string).unwrap_or_else(|| ds.tag(p, "highway").unwrap_or("road").replace('_', " "))
}

pub fn is_crossing_way(ds: &DataSet, w: WayIdx) -> bool {
    let p = Prim::Way(w);
    ["footway", "cycleway", "path"].iter().any(|k| ds.tag(p, k) == Some("crossing"))
}

pub fn old_crossing_kind(v: &str) -> Option<&'static str> {
    Some(match v {
        "marked" | "uncontrolled" | "zebra" | "tiger" => "marked",
        "unmarked" | "informal" => "unmarked",
        "traffic_signals" | "pelican" | "puffin" | "toucan" | "pegasus" => "traffic_signals",
        _ => return None,
    })
}

pub fn crossing_kind(ds: &DataSet, p: Prim) -> Option<&str> {
    let old = ds.tag(p, "crossing");
    let signals = ds.tag(p, "crossing:signals");
    if old == Some("no") {
        return old;
    }
    let old_signals = old.and_then(old_crossing_kind) == Some("traffic_signals");
    if signals.map_or(old_signals, |s| s != "no") {
        return Some("traffic_signals");
    }
    match ds.tag(p, "crossing:markings") {
        Some("no") => return Some("unmarked"),
        Some(_) => return Some("marked"),
        None => {}
    }
    old.filter(|_| !old_signals).or(signals.map(|_| "uncontrolled"))
}

pub fn crossings_at(ds: &DataSet, n: crate::NodeIdx, except: Option<WayIdx>) -> Vec<WayIdx> {
    ds.ways_of(n).filter(|&c| Some(c) != except && ds.is_live(Prim::Way(c)) && is_crossing_way(ds, c)).collect()
}

pub const LANE_WIDTH: f64 = 3.2;

pub fn width_tag(ds: &DataSet, w: WayIdx) -> Option<f64> {
    ds.tag(Prim::Way(w), "width").and_then(|v| crate::measure::metres(&v.replace(',', "."))).filter(|v| *v > 1.0 && *v < 60.0)
}

pub fn tagged_width(ds: &DataSet, w: WayIdx) -> Option<f64> {
    width_tag(ds, w).or_else(|| ds.tag(Prim::Way(w), "lanes").and_then(|l| l.trim().parse::<f64>().ok()).filter(|l| (1.0..12.0).contains(l)).map(|l| l * LANE_WIDTH))
}

pub fn oneway(ds: &DataSet, w: WayIdx) -> i8 {
    let p = Prim::Way(w);
    match ds.tag(p, "oneway") {
        Some("yes" | "1" | "true") => 1,
        Some("-1" | "reverse") => -1,
        Some("no" | "false" | "0") => 0,
        _ if ds.tag(p, "junction").is_some_and(|j| j == "roundabout" || j == "circular") => 1,
        _ if ds.tag(p, "highway").is_some_and(|h| h == "motorway" || h == "motorway_link") => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LatLon, Meta, Tags};

    fn ways(cases: &[&[(&str, &str)]]) -> (DataSet, Vec<WayIdx>) {
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(Meta { id: 2, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.001));
        let ws = cases
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let tags = ds.make_tags(t.iter().copied());
                ds.load_way(Meta { id: 10 + i as i64, ..Default::default() }, tags, vec![a, b])
            })
            .collect();
        ds.finish_load();
        (ds, ws)
    }

    #[test]
    fn one_reading_of_oneway() {
        let cases: &[(&[(&str, &str)], i8)] = &[
            (&[("highway", "residential")], 0),
            (&[("highway", "residential"), ("oneway", "yes")], 1),
            (&[("highway", "residential"), ("oneway", "-1")], -1),
            (&[("highway", "primary"), ("junction", "roundabout")], 1),
            (&[("highway", "primary"), ("junction", "circular")], 1),
            (&[("highway", "motorway")], 1),
            (&[("highway", "motorway_link")], 1),
            (&[("highway", "motorway_link"), ("oneway", "no")], 0),
            (&[("highway", "primary"), ("oneway", "reversible")], 0),
        ];
        let (ds, ws) = ways(&cases.iter().map(|c| c.0).collect::<Vec<_>>());
        for ((tags, want), w) in cases.iter().zip(ws) {
            assert_eq!(oneway(&ds, w), *want, "{tags:?}");
        }
    }

    #[test]
    fn a_crossings_kind_from_either_scheme() {
        type Case = (&'static [(&'static str, &'static str)], Option<&'static str>);
        let cases: &[Case] = &[
            (&[("footway", "crossing")], None),
            (&[("footway", "crossing"), ("crossing", "zebra")], Some("zebra")),
            (&[("footway", "crossing"), ("crossing", "marked"), ("crossing:signals", "yes")], Some("traffic_signals")),
            (&[("footway", "crossing"), ("crossing", "uncontrolled"), ("crossing:markings", "zebra")], Some("marked")),
            (&[("footway", "crossing"), ("crossing", "uncontrolled")], Some("uncontrolled")),
            (&[("footway", "crossing"), ("crossing", "toucan"), ("crossing:markings", "dots")], Some("traffic_signals")),
            (&[("footway", "crossing"), ("crossing", "traffic_signals"), ("crossing:markings", "no")], Some("traffic_signals")),
            (&[("footway", "crossing"), ("crossing", "traffic_signals"), ("crossing:signals", "no")], Some("uncontrolled")),
            (&[("footway", "crossing"), ("crossing", "island"), ("crossing:markings", "no")], Some("unmarked")),
            (&[("footway", "crossing"), ("crossing", "informal")], Some("informal")),
            (&[("footway", "crossing"), ("crossing", "no"), ("crossing:markings", "no")], Some("no")),
            (&[("footway", "crossing"), ("crossing:signals", "yes"), ("crossing:markings", "zebra")], Some("traffic_signals")),
            (&[("footway", "crossing"), ("crossing:signals", "no"), ("crossing:markings", "zebra")], Some("marked")),
            (&[("footway", "crossing"), ("crossing:markings", "no")], Some("unmarked")),
            (&[("footway", "crossing"), ("crossing:signals", "no")], Some("uncontrolled")),
            (&[("footway", "crossing"), ("crossing:island", "yes")], None),
        ];
        let (ds, ws) = ways(&cases.iter().map(|c| c.0).collect::<Vec<_>>());
        for ((tags, want), w) in cases.iter().zip(ws) {
            assert_eq!(crossing_kind(&ds, Prim::Way(w)), *want, "{tags:?}");
        }
    }

    #[test]
    fn car_roads() {
        let cases: &[(&[(&str, &str)], bool)] = &[
            (&[("highway", "residential")], true),
            (&[("highway", "busway")], true),
            (&[("highway", "residential"), ("area", "yes")], false),
            (&[("highway", "track")], false),
            (&[("highway", "footway")], false),
            (&[("highway", "raceway")], false),
            (&[("highway", "residental")], false),
        ];
        let (ds, ws) = ways(&cases.iter().map(|c| c.0).collect::<Vec<_>>());
        for ((tags, want), &w) in cases.iter().zip(&ws) {
            assert_eq!(is_car_road(&ds, w), *want, "{tags:?}");
        }
        assert!(is_road_of(&ds, ws[3], &[CAR_ROADS, &["track"]].concat()), "a list of one's own");
    }
}
