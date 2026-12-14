use mapache_core::{DataSet, Prim, WayIdx};
use mapache_validator::{Fix, Issue, Severity};
use serde_json::json;

use crate::tags::{self, Presence, LEFT};

pub const CATALOG: &[(&str, &str)] = &[
    ("sw_crossing_kind", "Crossing of unknown kind"),
    ("sw_crossing_kerbs", "Crossing without its curbs"),
    ("sw_crossing_key", "crossing=* on something that isn't a crossing"),
    ("sw_kerb_on_way", "Curb tagged on a way"),
    ("sw_surface", "Sidewalk or crossing without surface"),
    ("sw_separate_missing", "Street says its sidewalk is drawn apart, but none is"),
    ("sw_twice", "Sidewalk mapped twice"),
    ("sw_zebra", "Outdated crossing=zebra"),
    ("sw_crossing_loose", "Crossing end not joined to the sidewalk beside it"),
];

use mapache_validator::{issue, set_tags_fix as set_tags};

pub fn check(ds: &DataSet, p: Prim, out: &mut Vec<Issue>) {
    if !ds.is_live(p) {
        return;
    }
    let footway = ds.tag(p, "footway");
    let is_crossing_way = p.way().is_some_and(|w| mapache_core::highway::is_crossing_way(ds, w));
    if let Some(v) = ds.tag(p, "crossing") {
        let node_ok = matches!(p, Prim::Node(_)) && (ds.tag(p, "highway") == Some("crossing") || ds.tag(p, "railway").is_some_and(|r| r.ends_with("crossing")) || ds.tag(p, "highway") == Some("traffic_signals"));
        if !node_ok && !is_crossing_way {
            out.push(issue(Severity::Warning, "sw_crossing_key", "crossing=* on something that isn't a crossing", "use it alongside highway=crossing or footway=crossing".into(), vec![p], None).on_key("crossing"));
        }
        if v == "zebra" && ds.tag(p, "crossing:markings").is_none() {
            out.push(issue(Severity::Warning, "sw_zebra", "Outdated crossing=zebra", "its markings are now said with crossing:markings=zebra".into(), vec![p], set_tags(json!({ "crossing:markings": "zebra" }), "Add crossing:markings=zebra")));
        }
    }
    let Prim::Way(w) = p else { return };
    let pedestrian = footway == Some("sidewalk") || is_crossing_way;
    if pedestrian && ds.tag(p, "kerb").is_some() {
        out.push(issue(Severity::Warning, "sw_kerb_on_way", "Curb tagged on a way", "curbs are points, barrier=kerb nodes where it meets the curb".into(), vec![p], set_tags(json!({ "kerb": null }), "Remove kerb=*")));
    }
    if pedestrian && ds.tag(p, "surface").is_none() {
        out.push(issue(Severity::Info, "sw_surface", "Sidewalk or crossing without surface", "surface=* tells how accessible it is".into(), vec![p], None).on_key("surface"));
    }
    if is_crossing_way {
        if mapache_core::highway::crossing_kind(ds, p).is_none() && ds.tag(p, "crossing:continuous") != Some("yes") {
            out.push(issue(Severity::Warning, "sw_crossing_kind", "Crossing of unknown kind", "say whether it is marked, unmarked or has traffic lights".into(), vec![p], None).on_key("crossing:markings"));
        }
        loose_ends(ds, w, out);
        let kerbs = ds.way(w).nodes.iter().filter(|&&n| ds.tag(Prim::Node(n), "barrier") == Some("kerb")).count();
        let crosses_road = ds.way(w).nodes.iter().any(|&n| ds.ways_of(n).any(|o| o != w && crate::is_street(ds, o)));
        if kerbs < 2 && crosses_road {
            out.push(issue(Severity::Info, "sw_crossing_kerbs", "Crossing without its curbs", format!("{kerbs} of 2 barrier=kerb nodes"), vec![p], None));
        }
    }
    if crate::is_street(ds, w) && ds.tag_pairs(p).any(|(k, _)| k.starts_with("sidewalk")) {
        street(ds, w, out);
    }
}

fn loose_ends(ds: &DataSet, w: WayIdx, out: &mut Vec<Issue>) {
    let ns = &ds.way(w).nodes;
    let ends = if ns.len() >= 2 { [ns[0], ns[ns.len() - 1]] } else { return };
    for e in ends {
        if ds.ways_of(e).count() > 1 {
            continue;
        }
        let near = ds.nearest_segment(ds.coord(e), 3.0, |s| s != w && ds.tag(Prim::Way(s), "footway") == Some("sidewalk"));
        let Some(mapache_core::SegmentHit { dist: d, way: s, a, b: c, at: p, .. }) = near else { continue };
        let id = |x: Prim| ds.osm_id(x).to_string();
        out.push(issue(
            Severity::Warning,
            "sw_crossing_loose",
            "Crossing end not joined to the sidewalk beside it",
            format!("{d:.1} m from it"),
            vec![Prim::Way(w), Prim::Node(e)],
            Some(Fix::new("Join it", "edit.connect_node", json!({ "node": id(Prim::Node(e)), "to": id(Prim::Way(s)), "between": [id(Prim::Node(a)), id(Prim::Node(c))], "lat": p.lat(), "lon": p.lon() }))),
        ));
    }
}

fn street(ds: &DataSet, w: WayIdx, out: &mut Vec<Issue>) {
    let p = Prim::Way(w);
    let sides = tags::read(ds, w);
    let near = crate::separate_nearby(ds, w);
    for i in 0..2 {
        let name = if i == LEFT { "left" } else { "right" };
        match (sides[i].presence, near[i]) {
            (Presence::Separate, false) => out.push(issue(
                Severity::Warning,
                "sw_separate_missing",
                "Street says its sidewalk is drawn apart, but none is",
                format!("No footway=sidewalk along the {name} side"),
                vec![p],
                Some(Fix::new("Draw it", "tool.sidewalk_draw", json!({ "way": ds.osm_id(p).to_string(), "side": name }))),
            )),
            (Presence::Yes, true) => out.push(issue(
                Severity::Warning,
                "sw_twice",
                "Sidewalk mapped twice",
                format!("{name} side is tagged on the street and also drawn apart"),
                vec![p],
                Some(Fix::new("Say it's drawn apart", "tool.sidewalk_set", json!({ "way": ds.osm_id(p).to_string(), "side": name, "key": "presence", "value": "separate" }))),
            )),
            _ => {}
        }
    }
}
