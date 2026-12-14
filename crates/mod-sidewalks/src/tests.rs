use mapache_core::{DataSet, LatLon, Meta, NodeIdx, Prim, WayIdx};
use mapache_tools::Tool;
use serde_json::json;

use crate::tags::{self, Presence, LEFT, RIGHT};
use crate::tools::SetSidewalk;

fn ds_with(road: &[(&str, &str)], extra: Option<(f64, &[(&str, &str)])>) -> (DataSet, WayIdx) {
    let mut ds = DataSet::new();
    let mut id = 0;
    let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
        id += 1;
        ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
    };
    let a = node(&mut ds, 0.0, 0.0);
    let b = node(&mut ds, 0.0, 0.001);
    let t = ds.make_tags(road.iter().copied());
    let w = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
    if let Some((lat, tags)) = extra {
        let c = node(&mut ds, lat, 0.0001);
        let d = node(&mut ds, lat, 0.0009);
        let t = ds.make_tags(tags.iter().copied());
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![c, d]);
    }
    ds.finish_load();
    (ds, w)
}

fn north_m(p: LatLon) -> f64 {
    mapache_core::geodesy::distance(p, LatLon::from_degrees(0.0, p.lon())).copysign(p.lat())
}

fn set(ds: &mut DataSet, side: &str, key: &str, value: Option<&str>) {
    let out = SetSidewalk.run(ds, &[], &json!({ "way": "w100", "side": side, "key": key, "value": value })).unwrap();
    ds.apply_all(out.command.edits);
}

fn tags_of(ds: &DataSet) -> Vec<String> {
    let mut v: Vec<String> = ds.tag_pairs(Prim::Way(ds.find_way(100).unwrap())).filter(|(k, _)| k.starts_with("sidewalk")).map(|(k, v)| format!("{k}={v}")).collect();
    v.sort();
    v
}

#[test]
fn road_widths_as_tagged() {
    for (v, want) in [("7", 7.0), ("7 m", 7.0), ("7m", 7.0), ("7,5", 7.5), ("24'", 7.3152)] {
        let (ds, w) = ds_with(&[("highway", "residential"), ("width", v)], None);
        assert!((crate::crossings::road_width(&ds, w) - want).abs() < 1e-9, "width={v}");
    }
}

#[test]
fn which_ways_may_have_sidewalks() {
    let cases: &[(&[(&str, &str)], bool, bool)] = &[
        (&[("highway", "residential")], true, true),
        (&[("highway", "trunk")], true, true),
        (&[("highway", "service")], true, false),
        (&[("highway", "service"), ("service", "alley")], true, false),
        (&[("highway", "living_street")], true, false),
        (&[("highway", "service"), ("service", "driveway")], false, false),
        (&[("highway", "service"), ("service", "parking_aisle")], false, false),
        (&[("highway", "service"), ("service", "drive-through")], false, false),
        (&[("highway", "busway")], false, false),
        (&[("highway", "pedestrian")], false, false),
        (&[("highway", "motorway")], false, false),
    ];
    for &(tags, profile, generated) in cases {
        let (ds, w) = ds_with(tags, None);
        assert_eq!((crate::is_street(&ds, w), crate::generate::generates(&ds, w)), (profile, generated), "{tags:?}");
    }
}

#[test]
fn reads_every_form() {
    let (ds, w) = ds_with(&[("highway", "residential"), ("sidewalk", "left"), ("sidewalk:right:surface", "asphalt")], None);
    let s = tags::read(&ds, w);
    assert_eq!((s[LEFT].presence, s[RIGHT].presence), (Presence::Yes, Presence::No));
    let (ds, w) = ds_with(&[("highway", "residential"), ("sidewalk:both", "separate"), ("sidewalk:left", "no"), ("sidewalk:both:surface", "concrete")], None);
    let s = tags::read(&ds, w);
    assert_eq!((s[LEFT].presence, s[RIGHT].presence), (Presence::No, Presence::Separate), "side-specific wins");
    assert_eq!(s[RIGHT].surface.as_deref(), Some("concrete"));
}

#[test]
fn writes_one_tidy_form() {
    let (mut ds, _) = ds_with(&[("highway", "residential"), ("sidewalk", "yes")], None);
    set(&mut ds, "both", "surface", Some("paving_stones"));
    assert_eq!(tags_of(&ds), ["sidewalk:both:surface=paving_stones", "sidewalk:both=yes"], "the plain sidewalk=* replaced");
    set(&mut ds, "right", "presence", Some("no"));
    assert_eq!(tags_of(&ds), ["sidewalk:left:surface=paving_stones", "sidewalk:left=yes", "sidewalk:right=no"], "no attributes where there is none");
    set(&mut ds, "right", "presence", Some("separate"));
    assert_eq!(tags_of(&ds), ["sidewalk:left:surface=paving_stones", "sidewalk:left=yes", "sidewalk:right=separate"]);
    set(&mut ds, "left", "width", Some("2,5 m"));
    assert!(tags_of(&ds).contains(&"sidewalk:left:width=2.5".to_string()));
    set(&mut ds, "both", "presence", Some("no"));
    assert_eq!(tags_of(&ds), ["sidewalk:both=no"]);
    set(&mut ds, "both", "presence", None);
    assert!(tags_of(&ds).is_empty(), "unknown on both sides: nothing left");
}

#[test]
fn describing_a_side_means_it_has_one() {
    let (mut ds, w) = ds_with(&[("highway", "residential")], None);
    set(&mut ds, "left", "surface", Some("concrete"));
    let s = tags::read(&ds, w);
    assert_eq!(s[LEFT].presence, Presence::Yes);
    assert_eq!(s[RIGHT].presence, Presence::Unknown);
    assert_eq!(tags_of(&ds), ["sidewalk:left:surface=concrete", "sidewalk:left=yes"]);
}

#[test]
fn finds_a_separate_sidewalk_alongside() {
    let (ds, w) = ds_with(&[("highway", "residential")], Some((0.000055, &[("highway", "footway"), ("footway", "sidewalk")])));
    assert_eq!(crate::separate_nearby(&ds, w), [true, false]);
    let [left, right] = crate::separate_ways(&ds, w);
    assert!(left.len() == 1 && left[0] != w && right.is_empty(), "the sidewalk way, once: {left:?}");
    let i = crate::inspect(&ds, w);
    let sides = &i.profile.unwrap().sides;
    assert_eq!((sides[0].separate.as_slice(), sides[1].separate.len()), (&[ds.osm_id(Prim::Way(left[0])).to_string()][..], 0));
    let (ds, w) = ds_with(&[("highway", "residential")], Some((-0.000055, &[("highway", "footway"), ("footway", "sidewalk")])));
    assert_eq!(crate::separate_nearby(&ds, w), [false, true]);
    let (ds, w) = ds_with(&[("highway", "residential")], Some((0.000055, &[("highway", "footway")])));
    assert_eq!(crate::separate_nearby(&ds, w), [false, false], "only footway=sidewalk counts");
}

#[test]
fn sidewalks_alongside_far_from_the_equator() {
    let near = |east: f64| {
        let mut ds = DataSet::new();
        let lat: f64 = 60.0;
        let lon_m = 1.0 / (111_320.0 * lat.to_radians().cos());
        let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, 0.0));
        let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat + 0.001, 0.0));
        let t = ds.make_tags([("highway", "residential")]);
        let w = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
        let c = ds.load_node(Meta { id: 3, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat + 0.0001, east * lon_m));
        let d = ds.load_node(Meta { id: 4, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat + 0.0009, east * lon_m));
        let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![c, d]);
        ds.finish_load();
        crate::separate_nearby(&ds, w)
    };
    assert_eq!(near(20.0), [false, true]);
    assert_eq!(near(30.0), [false, false]);
}

#[test]
fn loose_crossing_end_far_from_the_equator() {
    let mut ds = DataSet::new();
    let lat: f64 = 65.0;
    let lon_m = 1.0 / (111_320.0 * lat.to_radians().cos());
    let mut id = 0;
    let mut node = |ds: &mut DataSet, lat: f64, lon: f64| {
        id += 1;
        ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
    };
    let (a, b) = (node(&mut ds, lat, 0.0), node(&mut ds, lat + 0.0005, 0.0));
    let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
    ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
    let (c, d) = (node(&mut ds, lat + 0.0002, -20.0 * lon_m), node(&mut ds, lat + 0.0002, -2.5 * lon_m));
    let t = ds.make_tags([("highway", "footway"), ("footway", "crossing"), ("crossing", "marked"), ("surface", "asphalt")]);
    let x = ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![c, d]);
    ds.finish_load();
    let mut out = Vec::new();
    crate::checks::check(&ds, Prim::Way(x), &mut out);
    assert!(out.iter().any(|i| i.code == "sw_crossing_loose"), "{out:?}");
}

#[test]
fn offset_line_over_a_repeated_node() {
    let pts: Vec<LatLon> = [0.0, 0.0005, 0.0005, 0.001].iter().map(|&lon| LatLon::from_degrees(0.0, lon)).collect();
    let line = crate::draw::offset_line(&pts, 5.0);
    assert_eq!(line.len(), 4);
    for p in line {
        let north = north_m(p);
        assert!((north - 5.0).abs() < 0.01, "{north}");
    }
    let pts: Vec<LatLon> = [0.0, 0.0, 0.001].iter().map(|&lon| LatLon::from_degrees(0.0, lon)).collect();
    for p in crate::draw::offset_line(&pts, 5.0) {
        assert!((north_m(p) - 5.0).abs() < 0.01);
    }
}

#[test]
fn offset_line_at_its_width_on_the_ground() {
    use mapache_core::geodesy::{direct, distance, inverse};
    for lat in [19.4326, 60.17] {
        let a = LatLon::from_degrees(lat, -99.13);
        let b = direct(a, 35.0, 150.0);
        let line = crate::draw::offset_line(&[a, b], 5.0);
        for (p, q) in [(a, line[0]), (b, line[1])] {
            let (d, azi) = inverse(p, q);
            assert!((d - 5.0).abs() < 0.01, "{lat}: {d}");
            let left = (inverse(a, b).1 - 90.0).rem_euclid(360.0);
            assert!((azi.rem_euclid(360.0) - left).abs() < 0.2, "{lat}: {azi} vs {left}");
        }
        assert!((distance(line[0], line[1]) - 150.0).abs() < 0.01);
    }
}

#[test]
fn a_sidewalk_moved_by_metres_far_from_the_equator() {
    use crate::shift::{street_beside, ShiftSidewalk};
    let lat = 60.0;
    let mut ds = DataSet::new();
    let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
    let (a, b) = (node(&mut ds, 1, lat, 0.0), node(&mut ds, 2, lat, 0.002));
    let s: Vec<NodeIdx> = [0.0, 0.001, 0.002].iter().enumerate().map(|(k, &lon)| node(&mut ds, 3 + k as i64, lat + 0.0001, lon)).collect();
    let t = ds.make_tags([("highway", "residential")]);
    ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
    let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
    let sw = ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, s.clone());
    ds.finish_load();
    let before: Vec<LatLon> = s.iter().map(|&n| ds.coord(n)).collect();
    let (_, dist, _) = street_beside(&ds, sw).unwrap();
    let out = ShiftSidewalk.run(&mut ds, &[], &json!({ "way": "w200", "by": 2.0 })).unwrap();
    ds.apply_all(out.command.edits);
    for (k, &n) in s.iter().enumerate() {
        let (d, azi) = mapache_core::geodesy::inverse(before[k], ds.coord(n));
        assert!((d - 2.0).abs() < 0.01 && azi.abs() < 0.5, "node {k}: {d} m at {azi}°");
    }
    let (_, after, _) = street_beside(&ds, sw).unwrap();
    assert!((after - dist - 2.0).abs() < 0.01, "{dist} → {after}");
}

mod crossing_tests {
    use super::*;
    use crate::crossings::{self, SetCrossing};

    fn crossroads(sidewalk: bool) -> (DataSet, NodeIdx) {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let c = node(&mut ds, 0.0, 0.0);
        let (n, s, e, w) = (node(&mut ds, 0.001, 0.0), node(&mut ds, -0.001, 0.0), node(&mut ds, 0.0, 0.001), node(&mut ds, 0.0, -0.001));
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![n, c, s]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![w, c, e]);
        if sidewalk {
            let a = node(&mut ds, 0.0000407, 0.00002);
            let b = node(&mut ds, 0.0000407, 0.0009);
            let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
            ds.load_way(Meta { id: 102, version: 1, ..Default::default() }, t, vec![a, b]);
        }
        ds.finish_load();
        (ds, c)
    }

    #[test]
    fn traffic_signals_on_the_crossing_node_stay() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("marked"));
        let arm = east_arm(&ds, c);
        let a = mapache_mod_turns::junction::arms(&ds, c).into_iter().find(|x| x.id(&ds) == arm).unwrap();
        let node = crossings::find(&ds, c, &a).unwrap().node;
        let p = Prim::Node(node);
        let t = ds.tags_with(p, [("highway", Some("traffic_signals")), ("crossing", Some("traffic_signals"))]);
        ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags: t }]);
        run(&mut ds, c, &arm, "type", Some("marked"));
        assert_eq!((ds.tag(p, "highway"), ds.tag(p, "crossing")), (Some("traffic_signals"), Some("marked")));
        run(&mut ds, c, &arm, "type", None);
        assert!(ds.is_live(p));
        assert_eq!((ds.tag(p, "highway"), ds.tag(p, "crossing")), (Some("traffic_signals"), None));
        let t = ds.tags_with(p, [("crossing", Some("traffic_signals"))]);
        ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags: t }]);
        run(&mut ds, c, &arm, "type", Some("traffic_signals"));
        assert_eq!((ds.tag(p, "highway"), ds.tag(p, "crossing"), ds.tag(p, "crossing:signals")), (Some("traffic_signals"), Some("traffic_signals"), Some("yes")));
        let w = Prim::Way(crossings::crossing_way_at(&ds, node).unwrap());
        assert_eq!((ds.tag(w, "crossing"), ds.tag(w, "crossing:signals")), (None, Some("yes")));
    }

    #[test]
    fn an_old_crossing_tag_stays_unless_it_says_otherwise() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("marked"));
        let arm = east_arm(&ds, c);
        let a = mapache_mod_turns::junction::arms(&ds, c).into_iter().find(|x| x.id(&ds) == arm).unwrap();
        let p = Prim::Node(crossings::find(&ds, c, &a).unwrap().node);
        let cases = [
            ("uncontrolled", "type", "marked", "uncontrolled"),
            ("zebra", "type", "marked", "zebra"),
            ("island", "type", "unmarked", "island"),
            ("toucan", "type", "traffic_signals", "toucan"),
            ("informal", "type", "unmarked", "informal"),
            ("uncontrolled", "type", "traffic_signals", "traffic_signals"),
            ("traffic_signals", "type", "marked", "marked"),
            ("no", "type", "marked", "marked"),
            ("uncontrolled", "markings", "zebra", "uncontrolled"),
            ("uncontrolled", "markings", "no", "unmarked"),
            ("unmarked", "markings", "lines", "marked"),
            ("traffic_signals", "markings", "no", "traffic_signals"),
        ];
        for (old, key, value, want) in cases {
            let t = ds.tags_with(p, [("crossing", Some(old)), ("crossing:markings", None), ("crossing:signals", None)]);
            ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags: t }]);
            run(&mut ds, c, &arm, key, Some(value));
            assert_eq!(ds.tag(p, "crossing"), Some(want), "{old}, {key} {value}");
            if key == "type" {
                assert_eq!(kind_shown(&ds, c, &arm), value, "{old}");
            }
        }
    }

    #[test]
    fn lights_and_markings_are_said_apart() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "crossing", Some("yes"));
        let arm = east_arm(&ds, c);
        let shown = |ds: &DataSet| {
            let a = crossings::panel(ds, c).arms.into_iter().find(|a| a.id == arm).unwrap();
            (a.signals, a.markings)
        };
        let of = |a: &str, b: &str| (a.to_string(), b.to_string());
        let prims = crossings::panel(&ds, c).arms.into_iter().find(|a| a.id == arm).unwrap().prims;
        let keys = ["crossing", "crossing:signals", "crossing:markings"];
        for &p in &prims {
            assert_eq!(keys.map(|k| ds.tag(p, k)), [None; 3], "drawn, nothing said");
        }
        assert_eq!(shown(&ds), of("", ""));
        type Case<'a> = (Option<&'a str>, &'a str, Option<&'a str>, [Option<&'a str>; 3], (&'a str, &'a str));
        let cases: &[Case] = &[
            (None, "signals", Some("no"), [None, Some("no"), None], ("no", "")),
            (None, "markings", Some("zebra"), [None, None, Some("zebra")], ("", "zebra")),
            (None, "signals", None, [None, None, None], ("", "")),
            (Some("marked"), "signals", Some("yes"), [Some("marked"), Some("yes"), None], ("yes", "yes")),
            (Some("marked"), "markings", None, [None, None, None], ("", "")),
            (Some("marked"), "markings", Some("no"), [Some("unmarked"), None, Some("no")], ("", "no")),
            (Some("traffic_signals"), "markings", Some("lines"), [Some("traffic_signals"), None, Some("lines")], ("yes", "lines")),
            (Some("traffic_signals"), "signals", Some("no"), [Some("uncontrolled"), Some("no"), None], ("no", "")),
            (Some("traffic_signals"), "signals", None, [None, None, None], ("", "")),
            (Some("uncontrolled"), "markings", Some("no"), [Some("unmarked"), Some("no"), Some("no")], ("no", "no")),
            (Some("uncontrolled"), "signals", Some("yes"), [Some("traffic_signals"), Some("yes"), None], ("yes", "")),
            (Some("zebra"), "markings", Some("lines"), [Some("marked"), None, Some("lines")], ("", "lines")),
            (Some("zebra"), "signals", Some("no"), [Some("zebra"), Some("no"), None], ("no", "zebra")),
            (Some("island"), "signals", Some("yes"), [Some("island"), Some("yes"), None], ("yes", "")),
            (Some("unknown"), "signals", Some("no"), [Some("uncontrolled"), Some("no"), None], ("no", "")),
        ];
        for &(old, key, value, after, panel) in cases {
            for &p in &prims {
                let t = ds.tags_with(p, [("crossing", old), ("crossing:markings", None), ("crossing:signals", None)]);
                ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags: t }]);
            }
            run(&mut ds, c, &arm, key, value);
            for &p in &prims {
                assert_eq!(keys.map(|k| ds.tag(p, k)), after, "{old:?}, {key} {value:?}");
            }
            assert_eq!(shown(&ds), of(panel.0, panel.1), "{old:?}, {key} {value:?}");
        }
    }

    #[test]
    fn what_differs_shows_as_mixed() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "crossing", Some("yes"));
        let arm = east_arm(&ds, c);
        let shown = |ds: &DataSet| crossings::panel(ds, c).arms.into_iter().find(|a| a.id == arm).unwrap();
        let (node, way) = (shown(&ds).prims[0], shown(&ds).prims[1]);
        let curbs = crossings::kerbs(&ds, way.way().unwrap());
        let tag = |ds: &mut DataSet, p: Prim, k: &str, v: &str| {
            let t = ds.tags_with(p, [(k, Some(v))]);
            ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags: t }]);
        };
        tag(&mut ds, Prim::Node(curbs[0]), "kerb", "lowered");
        tag(&mut ds, way, "crossing:markings", "dashes");
        assert_eq!((shown(&ds).kerbs, shown(&ds).kerb.as_str(), shown(&ds).markings.as_str()), (2, "mixed", "dashes"));
        tag(&mut ds, node, "crossing:markings", "zebra");
        assert_eq!(shown(&ds).markings, "mixed");
        run(&mut ds, c, &arm, "kerb", Some("flush"));
        run(&mut ds, c, &arm, "markings", Some("zebra"));
        assert_eq!((shown(&ds).kerb, shown(&ds).markings), ("flush".to_string(), "zebra".to_string()));
    }

    #[test]
    fn a_crossing_that_is_only_a_node_is_drawn_when_asked() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "crossing", Some("yes"));
        let arm = east_arm(&ds, c);
        let shown = |ds: &DataSet| crossings::panel(ds, c).arms.into_iter().find(|a| a.id == arm).unwrap();
        let (node, way) = (shown(&ds).prims[0], shown(&ds).prims[1]);
        let gone = ds.delete_edit(way);
        let t = ds.tags_with(node, [("crossing", Some("traffic_signals"))]);
        ds.apply_all(vec![gone, mapache_core::Edit::Tags { prim: node, tags: t }]);
        run(&mut ds, c, &arm, "markings", Some("zebra"));
        assert!(!shown(&ds).drawn);
        run(&mut ds, c, &arm, "crossing", Some("yes"));
        assert!(shown(&ds).drawn);
        let w = shown(&ds).prims[1];
        assert_eq!(["crossing", "crossing:signals", "crossing:markings"].map(|k| ds.tag(w, k)), [None, Some("yes"), Some("zebra")]);
        assert_eq!(ds.tag(node, "crossing"), Some("traffic_signals"));
    }

    #[test]
    fn the_presets_write_the_same() {
        let idx = mapache_presets::PresetIndex::new(mapache_packs::manage::bundled_presets("en"));
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("marked"));
        let arm = east_arm(&ds, c);
        let n = crossings::panel(&ds, c).arms.into_iter().find(|a| a.id == arm).unwrap().prims;
        let keys = ["crossing", "crossing:markings", "crossing:signals"];
        let said = |ds: &DataSet, p: Prim| keys.map(|k| ds.tag(p, k).map(str::to_string));
        for markings in [None, Some("no"), Some("yes"), Some("zebra")] {
            for signals in [None, Some("no"), Some("yes")] {
                for (kind, preset) in [("unmarked", "unmarked"), ("marked", "uncontrolled"), ("traffic_signals", "traffic_signals")] {
                    let before = |ds: &mut DataSet| {
                        for &p in &n {
                            let tags = ds.tags_with(p, [("crossing:markings", markings), ("crossing:signals", signals)]);
                            ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags }]);
                        }
                    };
                    before(&mut ds);
                    run(&mut ds, c, &arm, "type", Some(kind));
                    let panel: Vec<_> = n.iter().map(|&p| said(&ds, p)).collect();
                    before(&mut ds);
                    for (&p, panel) in n.iter().zip(&panel) {
                        let base = if matches!(p, Prim::Node(_)) { "highway/crossing" } else { "highway/footway/crossing" };
                        let changes = idx.changes_for(&ds, p, idx.find(&format!("{base}/{preset}")).unwrap());
                        let tags = ds.tags_with(p, changes.iter());
                        ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags }]);
                        assert_eq!(&said(&ds, p), panel, "{markings:?} {signals:?} made {kind}, {base}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_raised_kerb_is_kept() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("marked"));
        run(&mut ds, c, &arm, "kerb", Some("raised"));
        let now = east_arm(&ds, c);
        assert_ne!(now, arm, "the crossing's node is now next along the street");
        let p = crossings::panel(&ds, c);
        let a = p.arms.iter().find(|a| a.id == now).unwrap();
        assert_eq!(a.kerb, "raised");
        run(&mut ds, c, &now, "kerb", Some("lowered"));
        let p = crossings::panel(&ds, c);
        assert_eq!(p.arms.iter().find(|a| a.id == now).unwrap().kerb, "lowered");
    }

    #[test]
    fn a_crossing_tagged_only_with_signals_and_markings() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("traffic_signals"));
        let arm = east_arm(&ds, c);
        let a = mapache_mod_turns::junction::arms(&ds, c).into_iter().find(|x| x.id(&ds) == arm).unwrap();
        let f = crossings::find(&ds, c, &a).unwrap();
        for p in [Prim::Node(f.node), Prim::Way(f.way.unwrap())] {
            let tags = ds.tags_with(p, [("crossing:markings", Some("zebra"))]);
            ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags }]);
            assert_eq!((ds.tag(p, "crossing"), ds.tag(p, "crossing:signals")), (None, Some("yes")));
        }
        let panel = crossings::panel(&ds, c);
        let a = panel.arms.iter().find(|a| a.id == arm).unwrap();
        assert_eq!((a.crossing.as_str(), a.markings.as_str()), ("traffic_signals", "zebra"));
        assert!(!super::check_tests::codes(&ds).contains(&"sw_crossing_kind"));
        run(&mut ds, c, &arm, "markings", Some("lines"));
        let wp = Prim::Way(f.way.unwrap());
        assert_eq!((ds.tag(wp, "crossing"), ds.tag(wp, "crossing:markings")), (None, Some("lines")));
    }

    fn east_arm(ds: &DataSet, c: NodeIdx) -> String {
        mapache_mod_turns::junction::arms(ds, c).into_iter().find(|a| (a.bearing - 90.0).abs() < 1.0).unwrap().id(ds)
    }

    fn kind_shown(ds: &DataSet, c: NodeIdx, arm: &str) -> String {
        crossings::panel(ds, c).arms.into_iter().find(|a| a.id == arm).unwrap().crossing
    }

    fn run(ds: &mut DataSet, c: NodeIdx, arm: &str, key: &str, value: Option<&str>) {
        let node = ds.osm_id(Prim::Node(c)).to_string();
        let out = SetCrossing.run(ds, &[], &json!({ "node": node, "arm": arm, "key": key, "value": value })).unwrap();
        ds.apply_all(out.command.edits);
    }

    #[test]
    fn draws_a_crossing_with_kerbs() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("marked"));
        let arm = east_arm(&ds, c);
        let p = crossings::panel(&ds, c);
        let a = p.arms.iter().find(|a| a.id == arm).unwrap();
        assert_eq!((a.crossing.as_str(), a.drawn), ("marked", true));
        let f = crossings::find(&ds, c, &mapache_mod_turns::junction::arms(&ds, c).into_iter().find(|x| x.id(&ds) == arm).unwrap()).unwrap();
        let w = f.way.unwrap();
        let wp = Prim::Way(w);
        assert_eq!((ds.tag(wp, "footway"), ds.tag(wp, "crossing"), ds.tag(wp, "crossing:markings"), ds.tag(wp, "crossing:signals")), (Some("crossing"), None, Some("yes"), Some("no")));
        let nodes = &ds.way(w).nodes;
        assert_eq!(nodes.len(), 5);
        assert_eq!(nodes[2], f.node, "the road node in the middle");
        assert_eq!(ds.tag(Prim::Node(f.node), "highway"), Some("crossing"));
        assert!(ds.way(ds.find_way(101).unwrap()).nodes.contains(&f.node), "on the road");
        let kerbs = [nodes[1], nodes[3]];
        assert!(kerbs.iter().all(|&k| ds.tag(Prim::Node(k), "barrier") == Some("kerb")), "two kerbs (OpenSidewalkMap: at least 2)");
        let d = crossings::meters(ds.coord(c), ds.coord(f.node));
        assert!((4.5..6.0).contains(&d), "{d}");
        let k = crossings::meters(ds.coord(f.node), ds.coord(nodes[1]));
        assert!((k - 3.0).abs() < 0.1, "{k}");
        run(&mut ds, c, &arm, "kerb", Some("lowered"));
        run(&mut ds, c, &arm, "tactile", Some("yes"));
        assert!(kerbs.iter().all(|&k| ds.tag(Prim::Node(k), "kerb") == Some("lowered") && ds.tag(Prim::Node(k), "tactile_paving") == Some("yes")));
        run(&mut ds, c, &arm, "kerb", Some("no"));
        assert!(kerbs.iter().all(|&k| ds.tag(Prim::Node(k), "kerb") == Some("no")));
        run(&mut ds, c, &arm, "markings", Some("zebra"));
        assert_eq!((ds.tag(wp, "crossing"), ds.tag(wp, "crossing:markings")), (None, Some("zebra")));
        for m in ["lines", "ladder"] {
            for p in [wp, Prim::Node(f.node)] {
                let t = ds.tags_with(p, [("crossing", Some("unknown"))]);
                ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags: t }]);
            }
            run(&mut ds, c, &arm, "markings", Some(m));
            for p in [wp, Prim::Node(f.node)] {
                assert_eq!((ds.tag(p, "crossing"), ds.tag(p, "crossing:markings")), (Some("marked"), Some(m)));
            }
        }
        for p in [wp, Prim::Node(f.node)] {
            let t = ds.tags_with(p, [("crossing", None::<&str>)]);
            ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags: t }]);
        }
        run(&mut ds, c, &arm, "markings", Some("zebra"));
        run(&mut ds, c, &arm, "type", Some("marked"));
        assert_eq!(ds.tag(wp, "crossing:markings"), Some("zebra"), "marked keeps the kind of markings");
        run(&mut ds, c, &arm, "markings", Some("no"));
        assert_eq!(kind_shown(&ds, c, &arm), "unmarked");
        run(&mut ds, c, &arm, "markings", Some("lines"));
        run(&mut ds, c, &arm, "type", Some("traffic_signals"));
        for p in [wp, Prim::Node(f.node)] {
            assert_eq!((ds.tag(p, "crossing"), ds.tag(p, "crossing:signals"), ds.tag(p, "crossing:markings")), (None, Some("yes"), Some("lines")));
        }
        run(&mut ds, c, &arm, "type", Some("unmarked"));
        assert_eq!((ds.tag(wp, "crossing"), ds.tag(wp, "crossing:signals"), ds.tag(wp, "crossing:markings")), (None, Some("no"), Some("no")));
        run(&mut ds, c, &arm, "type", None);
        assert!(!ds.is_live(wp));
        assert!(kerbs.iter().all(|&k| !ds.is_live(Prim::Node(k))));
        assert_eq!(ds.way(ds.find_way(101).unwrap()).nodes.len(), 3, "the node made for it went too");
    }

    #[test]
    fn the_crossing_selected_stays_selected() {
        let (mut ds, c) = crossroads(false);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("marked"));
        let arm = east_arm(&ds, c);
        let f = crossings::find(&ds, c, &mapache_mod_turns::junction::arms(&ds, c).into_iter().find(|x| x.id(&ds) == arm).unwrap()).unwrap();
        let node = ds.osm_id(Prim::Node(c)).to_string();
        let set = |ds: &mut DataSet, sel: &[Prim], value: Option<&str>| {
            let out = SetCrossing.run(ds, sel, &json!({ "node": node, "arm": arm, "key": "type", "value": value })).unwrap();
            ds.apply_all(out.command.edits);
            out.select
        };
        let way = [Prim::Way(f.way.unwrap())];
        assert_eq!(set(&mut ds, &way, Some("unmarked")), None);
        assert_eq!(set(&mut ds, &[Prim::Node(f.node)], Some("marked")), None);
        assert_eq!(set(&mut ds, &[Prim::Node(c)], Some("unmarked")), Some(vec![Prim::Node(c)]));
        assert_eq!(set(&mut ds, &way, None), Some(vec![Prim::Node(c)]));
    }

    #[test]
    fn joins_a_separate_sidewalk() {
        let (mut ds, c) = crossroads(true);
        let arm = east_arm(&ds, c);
        run(&mut ds, c, &arm, "type", Some("unmarked"));
        let arm = east_arm(&ds, c);
        let sidewalk = ds.find_way(102).unwrap();
        let f = crossings::find(&ds, c, &mapache_mod_turns::junction::arms(&ds, c).into_iter().find(|x| x.id(&ds) == arm).unwrap()).unwrap();
        let ends = { let n = &ds.way(f.way.unwrap()).nodes; [n[0], n[4]] };
        assert!(ends.iter().any(|e| ds.way(sidewalk).nodes.contains(e)), "one end is on the sidewalk");
    }
}

mod draw_tests {
    use super::*;
    use crate::crossings;
    use crate::draw::DrawSidewalk;

    #[test]
    fn draws_a_sidewalk_apart_clear_of_the_junction() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let c = node(&mut ds, 0.0, 0.0);
        let e = node(&mut ds, 0.0, 0.001);
        let (n, s) = (node(&mut ds, 0.0005, 0.0), node(&mut ds, -0.0005, 0.0));
        let t = ds.make_tags([("highway", "residential"), ("sidewalk:left:surface", "concrete"), ("sidewalk", "left")]);
        let street = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![c, e]);
        let t = ds.make_tags([("highway", "tertiary")]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![n, c, s]);
        ds.finish_load();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left", "crossings": false })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.tag(Prim::Way(street), "sidewalk:left"), Some("separate"));
        assert_eq!(ds.tag(Prim::Way(street), "sidewalk:left:surface"), None);
        let sidewalk = (0..ds.way_count()).map(|i| mapache_core::WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).unwrap();
        assert_eq!(ds.tag(Prim::Way(sidewalk), "surface"), Some("concrete"));
        let ns = &ds.way(sidewalk).nodes;
        let (a, b) = (ds.coord(ns[0]), ds.coord(*ns.last().unwrap()));
        assert!((crossings::meters(LatLon::from_degrees(0.0, a.lon()), a) - 4.5).abs() < 0.1 && a.lat() > 0.0);
        let start = crossings::meters(LatLon::from_degrees(a.lat(), 0.0), a);
        assert!((start - 5.5).abs() < 0.2, "{start}");
        assert!((b.lon() - 0.001).abs() < 1e-6, "to the dead end");
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left" })).unwrap();
        assert!(out.command.is_empty());
    }

    #[test]
    fn takes_in_a_crossing_end() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let c = node(&mut ds, 0.0, 0.0);
        let (n, s, e, w) = (node(&mut ds, 0.001, 0.0), node(&mut ds, -0.001, 0.0), node(&mut ds, 0.0, 0.001), node(&mut ds, 0.0, -0.001));
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![n, c, s]);
        let east = ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t.clone(), vec![c, e]);
        ds.load_way(Meta { id: 102, version: 1, ..Default::default() }, t, vec![w, c]);
        ds.finish_load();
        let arm = mapache_mod_turns::junction::arms(&ds, c).into_iter().find(|a| (a.bearing - 90.0).abs() < 1.0).unwrap().id(&ds);
        let node = ds.osm_id(Prim::Node(c)).to_string();
        let out = crossings::SetCrossing.run(&mut ds, &[], &json!({ "node": node, "arm": arm, "key": "type", "value": "marked" })).unwrap();
        ds.apply_all(out.command.edits);
        let way = ds.osm_id(Prim::Way(east)).to_string();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": way, "side": "left" })).unwrap();
        ds.apply_all(out.command.edits);
        let sidewalk = (0..ds.way_count()).map(|i| mapache_core::WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).unwrap();
        let crossing = (0..ds.way_count()).map(|i| mapache_core::WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("crossing")).unwrap();
        let cn = &ds.way(crossing).nodes;
        assert!([cn[0], cn[4]].iter().any(|x| ds.way(sidewalk).nodes.contains(x)), "the crossing's north end is on the sidewalk");
    }
}

mod draw_cross_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn leaves_a_gap_for_a_side_street_and_shares_a_node_with_a_driveway() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let a = node(&mut ds, 0.0, 0.0);
        let m = node(&mut ds, 0.0, 0.0005);
        let d = node(&mut ds, 0.0, 0.0008);
        let b = node(&mut ds, 0.0, 0.0012);
        let side_top = node(&mut ds, 0.0006, 0.0005);
        let drive_top = node(&mut ds, 0.0003, 0.0008);
        let t = ds.make_tags([("highway", "residential")]);
        let street = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![a, m, d, b]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![m, side_top]);
        let t = ds.make_tags([("highway", "service"), ("service", "driveway")]);
        let drive = ds.load_way(Meta { id: 102, version: 1, ..Default::default() }, t, vec![d, drive_top]);
        ds.finish_load();
        let _ = street;
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left" })).unwrap();
        ds.apply_all(out.command.edits);
        let sidewalks: Vec<WayIdx> = (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).collect();
        assert_eq!(sidewalks.len(), 2, "split by the side street");
        let dn = &ds.way(drive).nodes;
        assert_eq!(dn.len(), 3);
        assert!(sidewalks.iter().any(|&s| ds.way(s).nodes.contains(&dn[1])));
        let issues = mapache_validator::validate(&ds, mapache_validator::Scope::All);
        assert!(!issues.iter().any(|i| i.code == "crossing_ways"), "{:?}", issues.iter().map(|i| (&i.code, &i.detail)).collect::<Vec<_>>());
    }
}

mod generate_tests {
    use super::*;
    use crate::generate::Generate;

    pub(super) fn grid() -> DataSet {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut nodes = vec![vec![NodeIdx(0); 3]; 3];
        for (r, row) in nodes.iter_mut().enumerate() {
            for (c, n) in row.iter_mut().enumerate() {
                id += 1;
                *n = ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(r as f64 * 0.001, c as f64 * 0.001));
            }
        }
        let t = ds.make_tags([("highway", "residential")]);
        for (i, ns) in nodes[..3].iter().enumerate() {
            id += 1;
            ds.load_way(Meta { id: 100 + id, version: 1, ..Default::default() }, t.clone(), ns.clone());
            id += 1;
            ds.load_way(Meta { id: 100 + id, version: 1, ..Default::default() }, t.clone(), (0..3).map(|r| nodes[r][i]).collect());
        }
        ds.finish_load();
        ds
    }

    #[test]
    fn many_streets_at_once_are_an_automated_edit() {
        let mut e = mapache_editor::Editor::new();
        e.add_module(Box::new(crate::Sidewalks), true);
        e.add_layer(mapache_editor::Layer::new("t", grid(), None));
        let automatic = |e: &mapache_editor::Editor| {
            let l = e.layer().unwrap();
            mapache_editor::review::listed_among(&l.ds, &l.ds.changes(), &l.history.touched_automatically())
        };
        let ways: Vec<String> = e.layer().unwrap().ds.way_indices().map(|w| e.layer().unwrap().ds.osm_id(Prim::Way(w)).to_string()).collect();
        e.run_id("selection.set", json!({ "ids": [ways[0]] })).unwrap();
        e.run_id("tool.sidewalk_draw", json!({ "side": "left" })).unwrap();
        assert_eq!(automatic(&e), 0);
        e.run_id("edit.undo", json!({})).unwrap();
        e.run_id("tool.sidewalks_generate", json!({ "ways": ways })).unwrap();
        let l = e.layer().unwrap();
        let (n, touched) = (automatic(&e), l.history.touched_automatically().len());
        assert_eq!(n, mapache_editor::review::listed_count(&l.ds, &l.ds.changes()));
        assert!(n >= 36 && n < touched, "{n} of {touched}");
        e.run_id("edit.undo", json!({})).unwrap();
        assert_eq!(automatic(&e), 0, "taken back");
    }

    #[test]
    fn a_connected_network_for_a_grid() {
        let mut ds = grid();
        let all: Vec<Prim> = (0..ds.way_count()).map(|i| Prim::Way(WayIdx(i as u32))).collect();
        let out = Generate.run(&mut ds, &all, &json!({})).unwrap();
        assert!(ds.ways_of(NodeIdx(0)).count() <= 2, "the tool leaves the data as it was");
        ds.apply_all(out.command.edits);
        let live = |f: &str| (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some(f)).count();
        assert_eq!(live("crossing"), 16);
        assert!(live("sidewalk") >= 20);
        let issues = mapache_validator::validate(&ds, mapache_validator::Scope::All);
        let bad: Vec<_> = issues
            .iter()
            .filter(|i| i.code == "crossing_ways" || i.code == "disconnected_way")
            .map(|i| {
                (
                    i.code,
                    i.prims
                        .iter()
                        .map(|&p| match p {
                            Prim::Way(w) => format!("{}:{:?}", ds.osm_id(p), ds.way(w).nodes.iter().map(|&n| {
                                let c = ds.coord(n);
                                (((c.lon() * 111_320.0) * 10.0).round() / 10.0, ((c.lat() * 110_540.0) * 10.0).round() / 10.0)
                            }).collect::<Vec<_>>()),
                            _ => String::new(),
                        })
                        .collect::<Vec<_>>(),
                )
            })
            .collect();
        assert!(bad.is_empty(), "{bad:?}");
        for i in 0..ds.way_count() {
            let w = WayIdx(i as u32);
            if ds.tag(Prim::Way(w), "highway") == Some("residential") {
                assert_eq!(ds.tag(Prim::Way(w), "sidewalk:both"), Some("separate"));
            }
        }
    }
}

mod covered_tests {
    use super::*;
    use crate::generate::Generate;

    #[test]
    fn a_corners_crossings_share_their_end() {
        let mut ds = super::generate_tests::grid();
        let all: Vec<Prim> = (0..ds.way_count()).map(|i| Prim::Way(WayIdx(i as u32))).collect();
        let out = Generate.run(&mut ds, &all, &json!({ "beyond_kerb": 2.0 })).unwrap();
        ds.apply_all(out.command.edits);
        let mut ends: Vec<NodeIdx> = (0..ds.way_count())
            .map(|i| WayIdx(i as u32))
            .filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("crossing"))
            .flat_map(|w| [ds.way(w).nodes[0], *ds.way(w).nodes.last().unwrap()])
            .collect();
        ends.sort_unstable();
        ends.dedup();
        for (i, &a) in ends.iter().enumerate() {
            for &b in &ends[i + 1..] {
                let d = crate::crossings::meters(ds.coord(a), ds.coord(b));
                assert!(d > 0.5, "two crossing ends {d:.2} m apart");
            }
        }
    }

    #[test]
    fn a_block_with_its_sidewalk_drawn_leaves_the_others_to_draw() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y / 110_540.0, x / 111_320.0));
            NodeIdx(id as u32 - 1)
        };
        let (a, b, c) = (node(&mut ds, 0.0, 0.0), node(&mut ds, 110.0, 0.0), node(&mut ds, 220.0, 0.0));
        let (s, n) = (node(&mut ds, 110.0, -80.0), node(&mut ds, 110.0, 80.0));
        let (p, q) = (node(&mut ds, 15.0, 8.0), node(&mut ds, 95.0, 8.0));
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![a, b, c]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![s, b, n]);
        let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
        ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, vec![p, q]);
        ds.finish_load();
        let before = ds.way_count();
        let out = Generate.run(&mut ds, &[], &json!({ "ways": ["w100", "w101"] })).unwrap();
        ds.apply_all(out.command.edits);
        let north: Vec<f64> = (before..ds.way_count())
            .map(|i| WayIdx(i as u32))
            .filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("sidewalk"))
            .filter_map(|w| {
                let pts: Vec<(f64, f64)> = ds.way(w).nodes.iter().map(|&n| (ds.coord(n).lon() * 111_320.0, ds.coord(n).lat() * 110_540.0)).collect();
                let (x, y) = pts.iter().fold((0.0, 0.0), |s, p| (s.0 + p.0, s.1 + p.1));
                let (x, y) = (x / pts.len() as f64, y / pts.len() as f64);
                (y > 2.0 && y < 30.0 && (x < 90.0 || x > 130.0)).then_some(x)
            })
            .collect();
        assert!(north.iter().any(|&x| x > 130.0), "the second block's north side: {north:?}");
        assert!(!north.iter().any(|&x| x < 90.0), "none over the one drawn: {north:?}");
    }
}

mod check_tests {
    use super::*;

    pub(super) fn codes(ds: &DataSet) -> Vec<&'static str> {
        let mut out = Vec::new();
        for i in 0..ds.way_count() {
            crate::checks::check(ds, Prim::Way(WayIdx(i as u32)), &mut out);
        }
        for i in 0..ds.node_count() {
            crate::checks::check(ds, Prim::Node(NodeIdx(i as u32)), &mut out);
        }
        let mut c: Vec<&str> = out.iter().map(|i| i.code).collect();
        c.sort();
        c.dedup();
        c
    }

    #[test]
    fn flags_what_opensidewalkmap_flags() {
        let (mut ds, _) = ds_with(&[("highway", "residential"), ("sidewalk", "both")], Some((0.000055, &[("highway", "footway"), ("footway", "sidewalk"), ("kerb", "lowered")])));
        let _ = &mut ds;
        let c = codes(&ds);
        assert!(c.contains(&"sw_kerb_on_way") && c.contains(&"sw_surface"), "{c:?}");
        assert!(c.contains(&"sw_twice"), "left side tagged and drawn apart: {c:?}");
        let (ds, _) = ds_with(&[("highway", "residential"), ("sidewalk:both", "separate")], None);
        assert!(codes(&ds).contains(&"sw_separate_missing"));
    }

    #[test]
    fn zebra_and_continuous_crossings() {
        let mut ds = DataSet::new();
        let mut node = |id: i64, tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(0.0, id as f64 * 0.001))
        };
        let zebra = node(1, &[("highway", "crossing"), ("crossing", "zebra")]);
        node(2, &[("highway", "crossing"), ("crossing", "zebra"), ("crossing:markings", "yes")]);
        let (a, b) = (node(3, &[]), node(4, &[]));
        let t = ds.make_tags([("highway", "footway"), ("footway", "crossing"), ("crossing:continuous", "yes"), ("surface", "asphalt")]);
        ds.load_way(Meta { id: 1, version: 1, ..Default::default() }, t, vec![a, b]);
        ds.finish_load();
        assert_eq!(codes(&ds), ["sw_zebra"], "only the one without markings; a continuous sidewalk isn't of unknown kind");
        let mut out = Vec::new();
        crate::checks::check(&ds, Prim::Node(zebra), &mut out);
        assert_eq!(out[0].fix.as_ref().unwrap().params["tags"], serde_json::json!({ "crossing:markings": "zebra" }), "crossing=* stays");
    }

    #[test]
    fn generated_crossings_ask_for_review() {
        let (mut ds, c) = super::crossing_tests_support::crossroads();
        let arms = mapache_mod_turns::junction::arms(&ds, c);
        let mut cmd = mapache_core::Command::new("");
        crate::crossings::draw_unreviewed(&mut ds, &mut cmd, c, &arms, &arms[0], crate::crossings::SETBACK, &crate::draw::Shape::default());
        ds.apply_all(cmd.edits);
        let k = codes(&ds);
        assert!(k.contains(&"sw_crossing_kind"), "{k:?}");
        assert!(!k.contains(&"sw_crossing_kerbs"), "it has its two kerbs");
    }
}

mod crossing_tests_support {
    use super::*;
    pub fn crossroads() -> (DataSet, NodeIdx) {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let c = node(&mut ds, 0.0, 0.0);
        let (n, s, e, w) = (node(&mut ds, 0.001, 0.0), node(&mut ds, -0.001, 0.0), node(&mut ds, 0.0, 0.001), node(&mut ds, 0.0, -0.001));
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![n, c, s]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![w, c, e]);
        ds.finish_load();
        (ds, c)
    }
}

mod building_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn keeps_out_of_a_building_close_to_the_street() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let a = node(&mut ds, 0.0, 0.0);
        let b = node(&mut ds, 0.0, 0.0009);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
        let y0 = 4.0 / 110_540.0;
        let y1 = 20.0 / 110_540.0;
        let (x0, x1) = (30.0 / 111_320.0, 60.0 / 111_320.0);
        let c: Vec<NodeIdx> = [(y0, x0), (y0, x1), (y1, x1), (y1, x0)].iter().map(|&(la, lo)| node(&mut ds, la, lo)).collect();
        let t = ds.make_tags([("building", "yes")]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![c[0], c[1], c[2], c[3], c[0]]);
        ds.finish_load();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left" })).unwrap();
        ds.apply_all(out.command.edits);
        let sw = (0..ds.way_count()).map(|i| WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).unwrap();
        let ys: Vec<f64> = ds.way(sw).nodes.iter().map(|&n| north_m(ds.coord(n))).collect();
        assert!(ys.iter().all(|&y| (3.49..=3.6).contains(&y)), "{ys:?}");
        assert!(ys.iter().all(|&y| (y - ys[0]).abs() < 0.01), "straight: {ys:?}");
        let issues = mapache_validator::validate(&ds, mapache_validator::Scope::All);
        assert!(!issues.iter().any(|i| i.code == "crossing_ways"));
    }
}

mod straight_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn asked_far_out_it_stays_straight_short_of_the_buildings() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let a = node(&mut ds, 0.0, 0.0);
        let b = node(&mut ds, 0.0, 0.0012);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
        for (k, (front, x0, x1)) in [(9.0, 20.0, 50.0), (11.0, 80.0, 110.0)].into_iter().enumerate() {
            let (y0, y1) = (front / 110_540.0, 30.0 / 110_540.0);
            let (x0, x1) = (x0 / 111_320.0, x1 / 111_320.0);
            let c: Vec<NodeIdx> = [(y0, x0), (y0, x1), (y1, x1), (y1, x0)].iter().map(|&(la, lo)| node(&mut ds, la, lo)).collect();
            let t = ds.make_tags([("building", "yes")]);
            ds.load_way(Meta { id: 1000 + k as i64, version: 1, ..Default::default() }, t, vec![c[0], c[1], c[2], c[3], c[0]]);
        }
        ds.finish_load();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left", "offset": 12.0 })).unwrap();
        ds.apply_all(out.command.edits);
        let sw = (0..ds.way_count()).map(|i| WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).unwrap();
        let ys: Vec<f64> = ds.way(sw).nodes.iter().map(|&n| north_m(ds.coord(n))).collect();
        assert!(ys.iter().all(|&y| (y - ys[0]).abs() < 0.01), "straight: {ys:?}");
        assert!(ys[0] <= 8.51 && ys[0] > 8.2, "{ys:?}");
    }
}

mod per_block_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn crossings_go_where_the_sidewalks_run() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
            NodeIdx(id as u32 - 1)
        };
        let m = 1.0 / 111_320.0;
        let (a, b, c) = (node(&mut ds, 0.0, 0.0), node(&mut ds, 0.0, 60.0 * m), node(&mut ds, 0.0, 120.0 * m));
        let north = node(&mut ds, 60.0 / 110_540.0, 60.0 * m);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![a, b, c]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![b, north]);
        let (y0, y1) = (9.0 / 110_540.0, 40.0 / 110_540.0);
        let r: Vec<NodeIdx> = [(y0, 15.0 * m), (y0, 45.0 * m), (y1, 45.0 * m), (y1, 15.0 * m)].iter().map(|&(la, lo)| node(&mut ds, la, lo)).collect();
        let t = ds.make_tags([("building", "yes")]);
        ds.load_way(Meta { id: 1000, version: 1, ..Default::default() }, t, vec![r[0], r[1], r[2], r[3], r[0]]);
        ds.finish_load();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left", "offset": 12.0 })).unwrap();
        ds.apply_all(out.command.edits);
        let ways: Vec<WayIdx> = (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).collect();
        assert!(!ways.is_empty());
        for w in ways {
            let ys: Vec<f64> = ds.way(w).nodes.iter().map(|&n| north_m(ds.coord(n))).collect();
            assert!(ys.iter().all(|&y| (y - ys[0]).abs() < 0.05), "a bend in {ys:?}");
        }
    }

    #[test]
    fn each_block_straight_at_its_own_distance() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
            NodeIdx(id as u32 - 1)
        };
        let m = 1.0 / 111_320.0;
        let (a, b, c) = (node(&mut ds, 0.0, 0.0), node(&mut ds, 0.0, 60.0 * m), node(&mut ds, 0.0, 120.0 * m));
        let north = node(&mut ds, 60.0 / 110_540.0, 60.0 * m);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![a, b, c]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![b, north]);
        for (k, (front, x0, x1)) in [(9.0, 15.0, 45.0), (14.0, 75.0, 95.0), (13.0, 97.0, 110.0)].into_iter().enumerate() {
            let (y0, y1) = (front / 110_540.0, 40.0 / 110_540.0);
            let r: Vec<NodeIdx> = [(y0, x0 * m), (y0, x1 * m), (y1, x1 * m), (y1, x0 * m)].iter().map(|&(la, lo)| node(&mut ds, la, lo)).collect();
            let t = ds.make_tags([("building", "yes")]);
            ds.load_way(Meta { id: 1000 + k as i64, version: 1, ..Default::default() }, t, vec![r[0], r[1], r[2], r[3], r[0]]);
        }
        ds.finish_load();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left", "offset": 12.0, "crossings": false })).unwrap();
        ds.apply_all(out.command.edits);
        let ways: Vec<WayIdx> = (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).collect();
        assert_eq!(ways.len(), 2, "cut by the street going north");
        let ys = |w: WayIdx| -> Vec<(f64, f64)> { ds.way(w).nodes.iter().map(|&n| (ds.coord(n).lon() / m, north_m(ds.coord(n)))).collect() };
        for w in ways {
            let p = ys(w);
            assert!(p.iter().all(|q| (q.1 - p[0].1).abs() < 0.01), "{p:?}");
            if p[0].0 < 60.0 {
                assert!((8.2..=8.51).contains(&p[0].1), "{p:?}");
            } else {
                assert!((12.0..=12.0).contains(&p[0].1.round()), "{p:?}");
            }
        }
    }

    #[test]
    fn a_step_between_blocks_does_not_widen_the_cut() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
            NodeIdx(id as u32 - 1)
        };
        let m = 1.0 / 111_320.0;
        let (a, b, c) = (node(&mut ds, 0.0, 0.0), node(&mut ds, 0.0, 60.0 * m), node(&mut ds, 0.0, 120.0 * m));
        let north = node(&mut ds, 60.0 / 110_540.0, 60.3 * m);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![a, b, c]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![b, north]);
        let (y0, y1) = (9.0 / 110_540.0, 40.0 / 110_540.0);
        let r: Vec<NodeIdx> = [(y0, 15.0 * m), (y0, 55.0 * m), (y1, 55.0 * m), (y1, 15.0 * m)].iter().map(|&(la, lo)| node(&mut ds, la, lo)).collect();
        let t = ds.make_tags([("building", "yes")]);
        ds.load_way(Meta { id: 1000, version: 1, ..Default::default() }, t, vec![r[0], r[1], r[2], r[3], r[0]]);
        ds.finish_load();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left", "offset": 12.0, "crossings": false })).unwrap();
        ds.apply_all(out.command.edits);
        let xs: Vec<Vec<f64>> = (0..ds.way_count())
            .map(|i| WayIdx(i as u32))
            .filter(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk"))
            .map(|w| ds.way(w).nodes.iter().map(|&n| ds.coord(n).lon() / m).collect())
            .collect();
        assert_eq!(xs.len(), 2, "{xs:?}");
        for p in &xs {
            let near = p.iter().map(|x| (x - 60.0).abs()).fold(f64::MAX, f64::min);
            assert!((3.0..8.0).contains(&near), "{xs:?}");
        }
    }
}

mod bent_block_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn a_bent_block_keeps_its_distance_along_the_bend() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y / 110_574.0, x / 111_320.0));
            NodeIdx(id as u32 - 1)
        };
        let (a, b, c) = (node(&mut ds, 0.0, 0.0), node(&mut ds, 60.0, 0.0), node(&mut ds, 102.4, 42.4));
        let t = ds.make_tags([("highway", "residential")]);
        let street = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b, c]);
        let r: Vec<NodeIdx> = [(15.0, 9.0), (45.0, 9.0), (45.0, 30.0), (15.0, 30.0)].iter().map(|&(x, y)| node(&mut ds, x, y)).collect();
        let t = ds.make_tags([("building", "yes")]);
        ds.load_way(Meta { id: 1000, version: 1, ..Default::default() }, t, vec![r[0], r[1], r[2], r[3], r[0]]);
        ds.finish_load();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left", "offset": 12.0 })).unwrap();
        ds.apply_all(out.command.edits);
        let sw = (0..ds.way_count()).map(|i| WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).unwrap();
        let ground = mapache_core::geodesy::Flat::at(0.0, 0.0);
        let xy = |n: NodeIdx| {
            let [x, y] = ground.to_xy(ds.coord(n));
            (x, y)
        };
        let line: Vec<(f64, f64)> = ds.way(street).nodes.iter().map(|&n| xy(n)).collect();
        let dist = |p: (f64, f64)| {
            line.windows(2)
                .map(|s| {
                    let (dx, dy) = (s[1].0 - s[0].0, s[1].1 - s[0].1);
                    let t = (((p.0 - s[0].0) * dx + (p.1 - s[0].1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    ((p.0 - s[0].0 - dx * t).powi(2) + (p.1 - s[0].1 - dy * t).powi(2)).sqrt()
                })
                .fold(f64::MAX, f64::min)
        };
        let ds_: Vec<f64> = ds.way(sw).nodes.iter().map(|&n| dist(xy(n))).collect();
        assert!(ds.way(sw).nodes.len() >= 3, "it bends: {ds_:?}");
        assert!(ds_.iter().all(|&d| (8.2..=8.55).contains(&d)), "{ds_:?}");
    }
}

mod offset_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn draws_at_the_distance_asked() {
        let (mut ds, _) = ds_with(&[("highway", "residential")], None);
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "right", "offset": 7.0 })).unwrap();
        ds.apply_all(out.command.edits);
        let sw = (0..ds.way_count()).map(|i| WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).unwrap();
        let y = north_m(ds.coord(ds.way(sw).nodes[0]));
        assert!((y + 7.0).abs() < 0.01, "7 m south (right of an eastbound street): {y}");
        let (mut ds, _) = ds_with(&[("highway", "residential")], None);
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w100", "side": "left", "offset": 1.0 })).unwrap();
        ds.apply_all(out.command.edits);
        let sw = (0..ds.way_count()).map(|i| WayIdx(i as u32)).find(|&w| ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).unwrap();
        let y = north_m(ds.coord(ds.way(sw).nodes[0]));
        assert!((y - 3.3).abs() < 0.01, "{y}");
    }
}

mod one_street_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn a_street_drawn_after_another_joins_it_at_the_corner() {
        let (mut ds, c) = super::crossing_tests_support::crossroads();
        let run = |ds: &mut DataSet, way: &str, side: &str| {
            let out = DrawSidewalk.run(ds, &[], &json!({ "way": way, "side": side })).unwrap();
            ds.apply_all(out.command.edits);
        };
        run(&mut ds, "w101", "left");
        run(&mut ds, "w100", "left");
        let sidewalks: Vec<WayIdx> = (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("sidewalk")).collect();
        let cc = ds.coord(c);
        let ne = |w: WayIdx| ds.way(w).nodes.iter().all(|&n| { let p = ds.coord(n); p.lat() > cc.lat() && p.lon() > cc.lon() });
        let pieces: Vec<WayIdx> = sidewalks.iter().copied().filter(|&w| ne(w)).collect();
        assert!(pieces.len() >= 2, "{pieces:?}");
        let ends_of = |w: WayIdx| [ds.way(w).nodes[0], *ds.way(w).nodes.last().unwrap()];
        let linked = |a: WayIdx, b: WayIdx| ends_of(a).iter().any(|e| ds.way(b).nodes.contains(e));
        let connected = pieces.iter().any(|&a| pieces.iter().any(|&b| a != b && linked(a, b)));
        assert!(connected, "the corner is joined");
        let issues = mapache_validator::validate(&ds, mapache_validator::Scope::All);
        assert!(!issues.iter().any(|i| i.code == "crossing_ways"));
    }
}

mod with_crossings_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn a_lone_street_comes_out_connected() {
        let (mut ds, _) = super::crossing_tests_support::crossroads();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w101", "side": "left" })).unwrap();
        ds.apply_all(out.command.edits);
        let live = |f: &str| (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some(f)).collect::<Vec<_>>();
        let (sidewalks, crossings) = (live("sidewalk"), live("crossing"));
        assert_eq!(crossings.len(), 1, "over the north arm only");
        assert_eq!(sidewalks.len(), 2);
        let cn = &ds.way(crossings[0]).nodes;
        for s in &sidewalks {
            assert!([cn[0], *cn.last().unwrap()].iter().any(|e| ds.way(*s).nodes.contains(e)), "each piece meets the crossing");
        }
        assert!(ds.tag(Prim::Way(crossings[0]), "crossing").is_none(), "kind left to review");
    }
}

mod trial_tests {
    use super::*;
    use crate::draw::DrawSidewalk;

    #[test]
    fn computing_a_command_changes_nothing_visible() {
        let (mut ds, _) = super::crossing_tests_support::crossroads();
        let _ = ds.take_changes();
        let g = ds.generation();
        let _ = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w101", "side": "both" })).unwrap();
        let _ = crate::generate::Generate.run(&mut ds, &[], &json!({ "ways": ["w100", "w101"] })).unwrap();
        assert_eq!(ds.generation(), g);
        assert!(ds.take_changes().is_empty());
    }
}

mod pick_tests {
    use super::*;

    #[test]
    fn generated_nodes_are_findable() {
        let (mut ds, _) = super::crossing_tests_support::crossroads();
        let out = crate::generate::Generate.run(&mut ds, &[], &json!({ "ways": ["w100", "w101"] })).unwrap();
        ds.apply_all(out.command.edits);
        let mut missing = Vec::new();
        for i in 0..ds.way_count() {
            let w = WayIdx(i as u32);
            if !ds.is_live(Prim::Way(w)) {
                continue;
            }
            for &n in &ds.way(w).nodes {
                let c = ds.coord(n);
                let b = mapache_core::BBox::from_degrees(c.lat() - 1e-6, c.lon() - 1e-6, c.lat() + 1e-6, c.lon() + 1e-6);
                if !ds.nodes_in(&b).contains(&n) {
                    missing.push((ds.osm_id(Prim::Node(n)).to_string(), ds.tag_pairs(Prim::Node(n)).map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>()));
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }
}

mod spacing_tests {
    use super::*;

    #[test]
    fn generated_nodes_are_apart() {
        let (mut ds, _) = super::crossing_tests_support::crossroads();
        let out = crate::generate::Generate.run(&mut ds, &[], &json!({ "ways": ["w100", "w101"] })).unwrap();
        ds.apply_all(out.command.edits);
        let mut nodes: Vec<NodeIdx> = Vec::new();
        for i in 0..ds.way_count() {
            let w = WayIdx(i as u32);
            if ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "highway") == Some("footway") {
                nodes.extend(ds.way(w).nodes.iter().copied());
            }
        }
        nodes.sort_unstable();
        nodes.dedup();
        for (i, &a) in nodes.iter().enumerate() {
            for &b in &nodes[i + 1..] {
                let d = crate::crossings::meters(ds.coord(a), ds.coord(b));
                assert!(d >= 0.5, "{} and {} {d:.2} m apart", ds.osm_id(Prim::Node(a)), ds.osm_id(Prim::Node(b)));
            }
        }
    }
}

mod advanced_tests {
    use super::*;
    use crate::generate::Generate;

    fn tee(stem: f64) -> DataSet {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
        };
        let (a, j, b) = (node(&mut ds, 0.0, -0.001), node(&mut ds, 0.0, 0.0), node(&mut ds, 0.0, 0.001));
        let s = node(&mut ds, stem, 0.0);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![a, j, b]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![j, s]);
        ds.finish_load();
        ds
    }

    fn count(ds: &DataSet, f: &str) -> usize {
        (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some(f)).count()
    }

    fn generate(stem: f64, params: serde_json::Value) -> DataSet {
        let mut ds = tee(stem);
        let out = Generate.run(&mut ds, &[], &params).unwrap();
        ds.apply_all(out.command.edits);
        ds
    }

    #[test]
    fn short_dead_ends_left_out() {
        let all = generate(0.0002, json!({ "ways": ["w100", "w101"] }));
        let fewer = generate(0.0002, json!({ "ways": ["w100", "w101"], "min_dead_end": 30.0 }));
        assert!(count(&fewer, "sidewalk") < count(&all, "sidewalk"));
        assert_eq!(fewer.tag(Prim::Way(fewer.find_way(101).unwrap()), "sidewalk:both"), None);
    }

    #[test]
    fn no_crossings_over_short_stretches() {
        let all = generate(0.0005, json!({ "ways": ["w100", "w101"] }));
        let some = generate(0.0005, json!({ "ways": ["w100", "w101"], "min_stretch": 60.0 }));
        assert_eq!(count(&all, "crossing"), 3);
        assert_eq!(count(&some, "crossing"), 2);
    }

    #[test]
    fn crossings_set_back_as_asked() {
        let dist = |setback: f64| {
            let ds = generate(0.0005, json!({ "ways": ["w100", "w101"], "crossing_setback": setback }));
            let j = ds.coord(ds.way(ds.find_way(100).unwrap()).nodes[1]);
            (0..ds.way_count())
                .map(|i| WayIdx(i as u32))
                .filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("crossing"))
                .map(|w| ds.way(w).nodes.iter().map(|&n| ds.coord(n)).fold(0.0f64, |m, c| m.max(c.lat() - j.lat())) * 110_540.0)
                .fold(0.0f64, f64::max)
        };
        let (near, far) = (dist(2.0), dist(8.0));
        assert!(far - near > 5.0, "{near} → {far}");
    }

    #[test]
    fn own_widths_by_kind() {
        assert_eq!(crate::crossings::kind_width("motorway"), 22.0);
        crate::crossings::set_road_widths([("motorway".to_string(), 30.0)]);
        assert_eq!(crate::crossings::kind_width("motorway"), 30.0);
        crate::crossings::set_road_widths([]);
        assert_eq!(crate::crossings::kind_width("motorway"), 22.0);
    }
}

mod corner_tests {
    use super::*;
    use crate::generate::Generate;

    fn run() -> DataSet {
        let mut ds = super::generate_tests::grid();
        let all: Vec<Prim> = (0..ds.way_count()).map(|i| Prim::Way(WayIdx(i as u32))).collect();
        let out = Generate.run(&mut ds, &all, &json!({})).unwrap();
        ds.apply_all(out.command.edits);
        ds
    }

    fn near_corner(ds: &DataSet, within: f64) -> usize {
        let c = LatLon::from_degrees(0.001 + 4.5 / 110_540.0, 0.001 + 4.5 / 111_320.0);
        let mut n: Vec<NodeIdx> = (0..ds.way_count())
            .map(|i| WayIdx(i as u32))
            .filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("sidewalk"))
            .flat_map(|w| ds.way(w).nodes.clone())
            .filter(|&x| crate::crossings::meters(ds.coord(x), c) < within)
            .collect();
        n.sort_unstable();
        n.dedup();
        n.len()
    }

    #[test]
    fn sidewalks_meet_in_the_corner_point() {
        let ds = run();
        assert!(near_corner(&ds, 0.5) >= 1);
        let issues = mapache_validator::validate(&ds, mapache_validator::Scope::All);
        let bad: Vec<_> = issues.iter().filter(|i| i.code == "crossing_ways" || i.code == "disconnected_way").map(|i| i.code).collect();
        assert!(bad.is_empty(), "{bad:?}");
    }
}

mod slant_tests {
    use super::*;
    use crate::draw::DrawSidewalk;
    use crate::generate::Generate;

    fn slant() -> DataSet {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, b: f64, d: f64| -> NodeIdx {
            id += 1;
            let r = b.to_radians();
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), crate::crossings::offset(LatLon::from_degrees(-25.5, -49.3), d * r.sin(), d * r.cos()))
        };
        let j = node(&mut ds, 0.0, 0.0);
        let (a, b) = (node(&mut ds, 225.0, 80.0), node(&mut ds, 45.0, 80.0));
        let (c, d) = (node(&mut ds, 337.0, 80.0), node(&mut ds, 157.0, 80.0));
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 1, version: 1, ..Default::default() }, t.clone(), vec![a, j, b]);
        ds.load_way(Meta { id: 2, version: 1, ..Default::default() }, t, vec![c, j, d]);
        ds.finish_load();
        ds
    }

    fn bad(ds: &DataSet) -> Vec<&'static str> {
        mapache_validator::validate(ds, mapache_validator::Scope::All).iter().filter(|i| i.code == "crossing_ways" || i.code == "disconnected_way").map(|i| i.code).collect()
    }

    #[test]
    fn generated_at_a_slant_stays_clear_and_connected() {
        let mut ds = slant();
        let out = Generate.run(&mut ds, &[], &json!({ "ways": ["w1", "w2"] })).unwrap();
        ds.apply_all(out.command.edits);
        assert!(bad(&ds).is_empty(), "{:?}", bad(&ds));
    }

    #[test]
    fn one_street_drawn_at_a_slant_comes_out_connected() {
        let mut ds = slant();
        let out = DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w1", "side": "both" })).unwrap();
        ds.apply_all(out.command.edits);
        assert!(bad(&ds).is_empty(), "{:?}", bad(&ds));
    }
}

mod scenario_tests {
    use super::*;
    use crate::crossings::{local, meters, offset, road_width};
    use crate::draw::DrawSidewalk;
    use crate::generate::Generate;
    use serde_json::Value;

    const RES: &[(&str, &str)] = &[("highway", "residential")];

    fn o() -> LatLon {
        LatLon::from_degrees(40.0, -3.0)
    }

    fn polar(b: f64, d: f64) -> (f64, f64) {
        let r = b.to_radians();
        (d * r.sin(), d * r.cos())
    }

    fn build(ways: &[(i64, &[(&str, &str)], Vec<(f64, f64)>)]) -> DataSet {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut pts: Vec<((f64, f64), NodeIdx)> = Vec::new();
        for (wid, tags, ps) in ways {
            let mut ns = Vec::new();
            for &p in ps {
                let n = match pts.iter().find(|(q, _)| (q.0 - p.0).abs() < 0.01 && (q.1 - p.1).abs() < 0.01) {
                    Some(&(_, n)) => n,
                    None => {
                        id += 1;
                        let n = ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), offset(o(), p.0, p.1));
                        pts.push((p, n));
                        n
                    }
                };
                ns.push(n);
            }
            let t = ds.make_tags(tags.iter().copied());
            ds.load_way(Meta { id: *wid, version: 1, ..Default::default() }, t, ns);
        }
        ds.finish_load();
        ds
    }

    fn generate(ds: &mut DataSet, ways: &[&str], mut p: Value) {
        p["ways"] = json!(ways);
        let out = Generate.run(ds, &[], &p).unwrap();
        ds.apply_all(out.command.edits);
    }

    fn draw(ds: &mut DataSet, way: &str, mut p: Value) {
        p["way"] = json!(way);
        p["side"] = json!("both");
        let out = DrawSidewalk.run(ds, &[], &p).unwrap();
        ds.apply_all(out.command.edits);
    }

    fn ways(ds: &DataSet) -> impl Iterator<Item = WayIdx> + '_ {
        (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)))
    }

    fn footways<'a>(ds: &'a DataSet, f: &'a str) -> impl Iterator<Item = WayIdx> + 'a {
        ways(ds).filter(move |&w| ds.tag(Prim::Way(w), "footway") == Some(f))
    }

    fn off_axis(ds: &DataSet, s: WayIdx, p: LatLon) -> f64 {
        let (px, py) = local(o(), p);
        ds.way(s)
            .nodes
            .windows(2)
            .map(|q| {
                let (a, b) = (local(o(), ds.coord(q[0])), local(o(), ds.coord(q[1])));
                let (dx, dy) = (b.0 - a.0, b.1 - a.1);
                let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy).max(1e-9)).clamp(0.0, 1.0);
                ((px - a.0 - dx * t).powi(2) + (py - a.1 - dy * t).powi(2)).sqrt()
            })
            .fold(f64::MAX, f64::min)
    }

    fn problems(ds: &DataSet) -> Vec<String> {
        problems_with(ds, 0.4)
    }

    fn problems_with(ds: &DataSet, shortest: f64) -> Vec<String> {
        let mut out = Vec::new();
        let streets: Vec<WayIdx> = ways(ds).filter(|&w| crate::cuts(ds, w)).collect();
        for w in ways(ds) {
            let ns = &ds.way(w).nodes;
            if ns.len() < 2 || ns.windows(2).any(|x| x[0] == x[1]) || ns.iter().any(|&n| !ds.is_live(Prim::Node(n))) {
                out.push(format!("broken way {}", ds.osm_id(Prim::Way(w))));
            }
            if ds.osm_id(Prim::Way(w)).id < 0 && ns.windows(2).any(|x| meters(ds.coord(x[0]), ds.coord(x[1])) < shortest) {
                out.push(format!("piece under {shortest} m in {}", ds.osm_id(Prim::Way(w))));
            }
        }
        for w in footways(ds, "sidewalk") {
            for &n in &ds.way(w).nodes {
                for &s in &streets {
                    let d = off_axis(ds, s, ds.coord(n));
                    if d < road_width(ds, s) / 2.0 - 0.05 {
                        out.push(format!("sidewalk node {:?} in the road of {}", local(o(), ds.coord(n)), ds.osm_id(Prim::Way(s))));
                    }
                }
            }
        }
        for c in footways(ds, "crossing") {
            let ns = ds.way(c).nodes.clone();
            let Some(&mid) = ns.iter().find(|&&n| ds.tag(Prim::Node(n), "highway") == Some("crossing")) else { continue };
            let Some(road) = ds.parent_ways(mid).into_iter().find(|&w| crate::is_street(ds, w)) else { continue };
            let hw = road_width(ds, road) / 2.0;
            for &n in &ns {
                let d = off_axis(ds, road, ds.coord(n));
                if ds.tag(Prim::Node(n), "barrier") == Some("kerb") && (d - hw).abs() > 0.3 {
                    out.push(format!("kerb {d:.2} m from the axis (half width {hw})"));
                }
                if (n == ns[0] || n == ns[ns.len() - 1]) && d < hw - 0.05 {
                    out.push(format!("crossing end in the road {:?}", local(o(), ds.coord(n))));
                }
            }
        }
        let junctions: Vec<NodeIdx> = (0..ds.node_count()).map(|i| NodeIdx(i as u32)).filter(|&n| ds.is_live(Prim::Node(n)) && ds.parent_ways(n).into_iter().filter(|&w| crate::cuts(ds, w)).count() >= 2).collect();
        for f in ["sidewalk", "crossing"] {
            for w in footways(ds, f) {
                let ns = &ds.way(w).nodes;
                for e in [ns[0], ns[ns.len() - 1]] {
                    if ds.parent_ways(e).len() == 1 && junctions.iter().any(|&j| meters(ds.coord(j), ds.coord(e)) < 50.0) {
                        out.push(format!("loose {f} end {:?}", local(o(), ds.coord(e))));
                    }
                }
            }
        }
        for i in mapache_validator::validate(ds, mapache_validator::Scope::All) {
            if ["crossing_ways", "disconnected_way", "duplicate_nodes"].contains(&i.code) {
                out.push(i.code.to_string());
            }
        }
        out
    }

    #[test]
    fn a_closed_street_is_refused_with_nothing_left_behind() {
        let mut ds = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (100.0, 0.0)]), (2, RES, vec![(0.0, 0.0), (0.0, 50.0), (50.0, 50.0), (50.0, 0.1), (0.0, 0.0)])]);
        let (g, live) = (ds.generation(), ways(&ds).count());
        assert!(DrawSidewalk.run(&mut ds, &[], &json!({ "way": "w2", "side": "both" })).is_err());
        assert_eq!((ds.generation(), ways(&ds).count()), (g, live));
        let mut ds2 = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (100.0, 0.0)]), (2, RES, vec![(0.0, 0.0), (0.0, 50.0), (50.0, 50.0), (50.0, 0.1), (0.0, 0.0)]), (3, RES, vec![(0.0, 0.0), (0.0, -80.0)])]);
        generate(&mut ds2, &["w1", "w2", "w3"], json!({}));
        assert_eq!(ds2.tag(Prim::Way(ds2.find_way(2).unwrap()), "sidewalk:both"), None);
    }

    #[test]
    fn staggered_junctions_get_no_crossing_on_each_other() {
        for d in [5.0, 6.0, 8.0, 12.0] {
            for setback in [2.0, 8.0] {
                let mut ds = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (d, 0.0), (100.0, 0.0)]), (2, RES, vec![(0.0, 0.0), (0.0, 80.0)]), (3, RES, vec![(d, 0.0), (d, -80.0)])]);
                generate(&mut ds, &["w1", "w2", "w3"], json!({ "crossing_setback": setback }));
                let tagged = ds.way(ds.find_way(1).unwrap()).nodes.iter().filter(|&&n| ds.parent_ways(n).into_iter().filter(|&w| crate::is_street(&ds, w)).count() >= 2 && ds.tag(Prim::Node(n), "highway") == Some("crossing")).count();
                assert_eq!(tagged, 0, "d={d} setback={setback}");
            }
        }
    }

    #[test]
    fn the_outside_of_a_bend_stays_off_the_road() {
        for bend in [0.0, 25.0, 90.0] {
            let mut ds = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0)]), (2, RES, vec![(0.0, 0.0), polar(90.0 - bend, 100.0)])]);
            generate(&mut ds, &["w1", "w2"], json!({}));
            let p: Vec<String> = problems(&ds).into_iter().filter(|p| p != "disconnected_way").collect();
            assert!(p.is_empty(), "bend {bend}: {p:?}");
        }
    }

    #[test]
    fn far_out_at_a_slant_the_sidewalks_reach_their_crossings() {
        for b in [30.0, 45.0, 60.0, 120.0, 135.0, 150.0] {
            for offset in [6.0, 10.0, 14.0] {
                let mut ds = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (100.0, 0.0)]), (2, RES, vec![polar(b + 180.0, 80.0), (0.0, 0.0), polar(b, 80.0)])]);
                draw(&mut ds, "w1", json!({ "offset": offset }));
                let p: Vec<String> = problems(&ds).into_iter().filter(|p| p != "disconnected_way").collect();
                assert!(p.is_empty(), "b={b} offset={offset}: {p:?}");
            }
        }
    }

    #[test]
    fn crossroads_at_any_angle_generated_or_drawn() {
        for b in [30.0, 45.0, 60.0, 75.0, 105.0, 120.0, 135.0, 150.0] {
            let mk = || build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (100.0, 0.0)]), (2, RES, vec![polar(b + 180.0, 80.0), (0.0, 0.0), polar(b, 80.0)])]);
            let mut ds = mk();
            generate(&mut ds, &["w1", "w2"], json!({}));
            assert!(problems(&ds).is_empty(), "generated b={b}: {:?}", problems(&ds));
            let mut ds = mk();
            draw(&mut ds, "w1", json!({}));
            draw(&mut ds, "w2", json!({}));
            assert!(problems(&ds).is_empty(), "drawn b={b}: {:?}", problems(&ds));
        }
    }

    #[test]
    fn generated_far_out_keeps_off_the_corner_buildings() {
        let bld: &[(&str, &str)] = &[("building", "yes")];
        let mut spec: Vec<(i64, &[(&str, &str)], Vec<(f64, f64)>)> = vec![(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (100.0, 0.0)]), (2, RES, vec![(0.0, -100.0), (0.0, 0.0), (0.0, 100.0)])];
        for (k, (sx, sy)) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].into_iter().enumerate() {
            let (a, b) = (7.0, 40.0);
            spec.push((10 + k as i64, bld, vec![(sx * a, sy * a), (sx * b, sy * a), (sx * b, sy * b), (sx * a, sy * b), (sx * a, sy * a)]));
        }
        let mut ds = build(&spec);
        generate(&mut ds, &["w1", "w2"], json!({ "beyond_kerb": 8.0 }));
        assert!(problems(&ds).is_empty(), "{:?}", problems(&ds));
        for f in ["sidewalk", "crossing"] {
            for w in footways(&ds, f) {
                for s in ds.way(w).nodes.windows(2) {
                    let (p, q) = (local(o(), ds.coord(s[0])), local(o(), ds.coord(s[1])));
                    for i in 0..=20 {
                        let t = i as f64 / 20.0;
                        let (x, y) = (p.0 + (q.0 - p.0) * t, p.1 + (q.1 - p.1) * t);
                        assert!(x.abs() < 7.0 || y.abs() < 7.0, "{f} {} inside a building at ({x:.2}, {y:.2})", ds.osm_id(Prim::Way(w)));
                    }
                }
            }
        }
    }

    #[test]
    fn a_grid_joins_every_corner() {
        let mut ds = super::generate_tests::grid();
        let all: Vec<Prim> = (0..ds.way_count()).map(|i| Prim::Way(WayIdx(i as u32))).collect();
        let out = Generate.run(&mut ds, &all, &json!({})).unwrap();
        ds.apply_all(out.command.edits);
        let bad: Vec<_> = mapache_validator::validate(&ds, mapache_validator::Scope::All).into_iter().filter(|i| ["crossing_ways", "disconnected_way"].contains(&i.code)).map(|i| i.code).collect();
        assert!(bad.is_empty(), "{bad:?}");
        let loose = footways(&ds, "sidewalk").flat_map(|w| [ds.way(w).nodes[0], *ds.way(w).nodes.last().unwrap()]).filter(|&e| ds.parent_ways(e).len() == 1).count();
        assert_eq!(loose, 0, "the outer corners too are joined");
    }

    #[test]
    fn a_driveway_at_the_junction() {
        let svc: &[(&str, &str)] = &[("highway", "service"), ("service", "driveway")];
        let mut ds = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (100.0, 0.0)]), (2, RES, vec![(0.0, 80.0), (0.0, 0.0)]), (3, svc, vec![(0.0, 0.0), polar(45.0, 40.0)])]);
        generate(&mut ds, &["w1", "w2"], json!({}));
        let p = problems_with(&ds, 0.3);
        assert!(p.is_empty(), "{p:?}");
    }

    #[test]
    fn a_dual_carriageway_and_close_side_streets() {
        let ow: &[(&str, &str)] = &[("highway", "secondary"), ("oneway", "yes")];
        let mut ds = build(&[(1, ow, vec![(-100.0, 6.0), (0.0, 6.0), (100.0, 6.0)]), (2, ow, vec![(100.0, -6.0), (0.0, -6.0), (-100.0, -6.0)]), (3, RES, vec![(0.0, 80.0), (0.0, 6.0), (0.0, -6.0), (0.0, -80.0)])]);
        generate(&mut ds, &["w1", "w2", "w3"], json!({}));
        assert!(problems(&ds).is_empty(), "dual: {:?}", problems(&ds));
        for d in [8.0, 10.0, 16.0] {
            let mut ds = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (d, 0.0), (100.0, 0.0)]), (2, RES, vec![(0.0, 0.0), (0.0, 80.0)]), (3, RES, vec![(d, 0.0), (d, 80.0)])]);
            generate(&mut ds, &["w1", "w2", "w3"], json!({}));
            assert!(problems(&ds).is_empty(), "two side streets {d} m apart: {:?}", problems(&ds));
        }
    }

    #[test]
    fn driveways_are_not_junctions_for_short_stretches() {
        let svc: &[(&str, &str)] = &[("highway", "service")];
        let mut ds = build(&[(1, RES, vec![(-100.0, 0.0), (0.0, 0.0), (100.0, 0.0)]), (2, RES, vec![(0.0, 0.0), (0.0, 12.0), (0.0, 80.0)]), (3, svc, vec![(0.0, 12.0), (30.0, 12.0)])]);
        generate(&mut ds, &["w1", "w2"], json!({ "min_stretch": 30.0 }));
        assert_eq!(footways(&ds, "crossing").count(), 3);
    }
}

mod crossing_select_tests {
    use super::*;
    use mapache_editor::module::Module;

    #[test]
    fn selecting_a_crossing_shows_its_junction_at_it() {
        let mut ds = super::generate_tests::grid();
        let all: Vec<Prim> = (0..ds.way_count()).map(|i| Prim::Way(WayIdx(i as u32))).collect();
        let out = crate::generate::Generate.run(&mut ds, &all, &json!({})).unwrap();
        ds.apply_all(out.command.edits);
        let crossings: Vec<WayIdx> = (0..ds.way_count()).map(|i| WayIdx(i as u32)).filter(|&w| ds.is_live(Prim::Way(w)) && ds.tag(Prim::Way(w), "footway") == Some("crossing")).collect();
        assert!(!crossings.is_empty());
        for w in crossings {
            let road = ds.way(w).nodes.iter().copied().find(|&n| ds.tag(Prim::Node(n), "highway") == Some("crossing")).unwrap();
            for p in [Prim::Way(w), Prim::Node(road)] {
                let i = crate::Sidewalks.inspect(&ds, &[p]).expect("a panel for a crossing");
                let c = i.crossings.expect("the junction's crossings");
                let arm = c.arms.iter().find(|a| Some(&a.id) == c.pick.as_ref()).expect("opened at an arm");
                assert!(arm.prims.contains(&Prim::Node(road)), "at its own road");
            }
        }
    }
}

mod loose_crossing_tests {
    use super::*;

    #[test]
    fn a_crossing_end_short_of_the_sidewalk_is_flagged_and_fixed() {
        let mut ds = DataSet::new();
        let o = LatLon::from_degrees(0.0, 0.0);
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), crate::crossings::offset(o, x, y))
        };
        let (a, b) = (node(&mut ds, -20.0, 0.0), node(&mut ds, 20.0, 0.0));
        let (c, d) = (node(&mut ds, 0.0, -10.0), node(&mut ds, 0.0, -1.5));
        let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
        ds.load_way(Meta { id: 1, version: 1, ..Default::default() }, t, vec![a, b]);
        let t = ds.make_tags([("highway", "footway"), ("footway", "crossing"), ("crossing", "unmarked")]);
        ds.load_way(Meta { id: 2, version: 1, ..Default::default() }, t, vec![c, d]);
        ds.finish_load();
        let mut issues = Vec::new();
        crate::checks::check(&ds, Prim::Way(ds.find_way(2).unwrap()), &mut issues);
        let i = issues.iter().find(|i| i.code == "sw_crossing_loose").expect("flagged");
        let fix = i.fix.clone().expect("with a fix");
        let mut e = mapache_editor::Editor::new();
        e.add_layer(mapache_editor::Layer::new("t", ds, None));
        e.run_id(&fix.action, fix.params).unwrap();
        let l = e.layer().unwrap();
        let w1 = l.ds.find_way(1).unwrap();
        assert_eq!(l.ds.way(w1).nodes.len(), 3, "the end is now a node of the sidewalk");
        let mut again = Vec::new();
        crate::checks::check(&l.ds, Prim::Way(l.ds.find_way(2).unwrap()), &mut again);
        assert!(again.iter().all(|i| i.code != "sw_crossing_loose"));
    }
}

mod lone_crossing_tests {
    use super::*;
    use mapache_editor::module::Module;

    #[test]
    fn a_crossing_mid_block_gets_its_own_panel() {
        let mut ds = DataSet::new();
        let o = LatLon::from_degrees(0.0, 0.0);
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64, tags: &[(&str, &str)]| {
            id += 1;
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, crate::crossings::offset(o, x, y))
        };
        let a = node(&mut ds, -100.0, 0.0, &[]);
        let m = node(&mut ds, 0.0, 0.0, &[("highway", "crossing")]);
        let b = node(&mut ds, 100.0, 0.0, &[]);
        let s = node(&mut ds, 0.0, -4.5, &[]);
        let k1 = node(&mut ds, 0.0, -3.0, &[("barrier", "kerb")]);
        let k2 = node(&mut ds, 0.0, 3.0, &[("barrier", "kerb")]);
        let n = node(&mut ds, 0.0, 4.5, &[]);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 1, version: 1, ..Default::default() }, t, vec![a, m, b]);
        let t = ds.make_tags([("highway", "footway"), ("footway", "crossing")]);
        ds.load_way(Meta { id: 2, version: 1, ..Default::default() }, t, vec![s, k1, m, k2, n]);
        ds.finish_load();
        let way = ds.find_way(2).unwrap();
        let i = crate::Sidewalks.inspect(&ds, &[Prim::Way(way)]).expect("a panel");
        let c = i.crossings.expect("the crossings' own panel");
        assert!(c.node.is_none(), "no junction to draw");
        assert_eq!((c.arms.len(), c.arms[0].ids.clone()), (1, vec!["n2".to_string(), "w2".to_string()]));
        let set = |key: &str, value: Option<&str>| serde_json::json!({ "ids": c.arms[0].ids, "key": key, "value": value });
        let mut e = mapache_editor::Editor::new();
        e.add_module(Box::new(crate::Sidewalks), true);
        e.add_layer(mapache_editor::Layer::new("t", ds, None));
        e.run_id("edit.set_tags", serde_json::json!({ "ids": ["w2"], "tags": { "crossing": "unmarked" } })).unwrap();
        e.run_id(&c.action, set("type", Some("marked"))).unwrap();
        let l = e.layer().unwrap();
        let tag = |p: Prim, k: &str| l.ds.tag(p, k).map(str::to_string);
        let (node, way) = (Prim::Node(l.ds.find_node(2).unwrap()), Prim::Way(way));
        assert_eq!((tag(way, "crossing"), tag(node, "crossing")), (Some("marked".into()), None));
        for p in [way, node] {
            assert_eq!((tag(p, "crossing:markings"), tag(p, "crossing:signals")), (Some("yes".into()), Some("no".into())));
        }
        let wrong = serde_json::json!({ "ids": ["w1"], "key": "type", "value": "marked" });
        assert!(e.run_id("tool.crossing_set", wrong).unwrap_err().contains("w1"), "a street isn't a crossing");
        e.run_id(&c.action, set("kerb", Some("lowered"))).unwrap();
        let curbs = |e: &mapache_editor::Editor| {
            let ds = &e.layer().unwrap().ds;
            crate::crossings::kerbs(ds, way.way().unwrap()).iter().map(|&k| ds.tag(Prim::Node(k), "kerb").map(str::to_string)).collect::<Vec<_>>()
        };
        assert_eq!(curbs(&e), [Some("lowered".to_string()), Some("lowered".to_string())]);
        e.run_id("selection.set", serde_json::json!({ "ids": ["w2"] })).unwrap();
        e.run_id(&c.action, set("crossing", None)).unwrap();
        let ds = &e.layer().unwrap().ds;
        assert!(!ds.is_live(way) && ds.is_live(Prim::Way(ds.find_way(1).unwrap())));
        assert!(ds.find_node(2).is_none_or(|n| !ds.is_live(Prim::Node(n)) || ds.tag(Prim::Node(n), "highway").is_none()), "no crossing left on the street");
    }
}

#[test]
fn a_sidewalk_moved_sideways_keeps_its_crossing() {
    use crate::shift::{street_beside, ShiftSidewalk};
    let mut ds = DataSet::new();
    let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
    let (a, b) = (node(&mut ds, 1, 0.0, 0.0), node(&mut ds, 2, 0.0, 0.001));
    let (s1, s2, s3) = (node(&mut ds, 3, 0.0001, 0.0), node(&mut ds, 4, 0.0001, 0.0005), node(&mut ds, 5, 0.0001, 0.001));
    let c2 = node(&mut ds, 6, -0.0001, 0.0005);
    let t = ds.make_tags([("highway", "residential")]);
    ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
    let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
    let sw = ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, vec![s1, s2, s3]);
    let t = ds.make_tags([("highway", "footway"), ("footway", "crossing")]);
    ds.load_way(Meta { id: 300, version: 1, ..Default::default() }, t, vec![s2, c2]);
    ds.finish_load();
    let (_, dist, _) = street_beside(&ds, sw).unwrap();
    assert!((dist - 11.1).abs() < 0.2, "{dist}");
    let out = ShiftSidewalk.run(&mut ds, &[], &json!({ "way": "w200", "by": 2.0 })).unwrap();
    ds.apply_all(out.command.edits);
    let (_, after, _) = street_beside(&ds, sw).unwrap();
    assert!((after - dist - 2.0).abs() < 0.01, "{after}");
    assert!((ds.coord(s2).lon() - 0.0005).abs() < 1e-9);
    assert!(ds.way(ds.find_way(300).unwrap()).nodes.contains(&s2));
    let at = ds.coord(s2).lat() - 1.0 / mapache_core::geodesy::degree_lengths(0.0).0;
    let out = ShiftSidewalk.run(&mut ds, &[], &json!({ "way": "w200", "at": [at, 0.0005] })).unwrap();
    ds.apply_all(out.command.edits);
    let (_, last, _) = street_beside(&ds, sw).unwrap();
    assert!((last - after + 1.0).abs() < 0.01, "{last}");
}

#[test]
fn a_sidewalk_made_parallel_to_its_street() {
    use crate::shift::{street_beside, ParallelSidewalk};
    let mut ds = DataSet::new();
    let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
    let (a, b) = (node(&mut ds, 1, 0.0, -0.0002), node(&mut ds, 2, 0.0, 0.0012));
    let (s1, s2, s3) = (node(&mut ds, 3, 0.0001, 0.0), node(&mut ds, 4, 0.000125, 0.0005), node(&mut ds, 5, 0.00015, 0.001));
    let c2 = node(&mut ds, 6, -0.0001, 0.0005);
    let t = ds.make_tags([("highway", "residential")]);
    ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
    let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk")]);
    let sw = ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, vec![s1, s2, s3]);
    let t = ds.make_tags([("highway", "footway"), ("footway", "crossing")]);
    ds.load_way(Meta { id: 300, version: 1, ..Default::default() }, t, vec![s2, c2]);
    ds.finish_load();
    assert!(street_beside(&ds, sw).is_some());
    let out = ParallelSidewalk.run(&mut ds, &[], &json!({ "way": "w200" })).unwrap();
    ds.apply_all(out.command.edits);
    for n in [s1, s2, s3] {
        assert!((ds.coord(n).lat() - 0.0001).abs() < 1e-9, "{}", ds.coord(n).lat());
    }
    assert!((ds.coord(s2).lon() - 0.0005).abs() < 1e-9);
    let out = ParallelSidewalk.run(&mut ds, &[], &json!({ "way": "w200" })).unwrap();
    assert!(out.command.edits.is_empty());
}

mod facade_tests {
    use super::*;
    use crate::facades::{cuts, SplitFacades, MIN_LENGTH, REACH};

    const M_LAT: f64 = 1.0 / 110_574.0;
    const M_LON: f64 = 1.0 / 111_319.490_793;

    fn block() -> DataSet {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| -> NodeIdx {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y * M_LAT, x * M_LON))
        };
        let s: Vec<NodeIdx> = [0.0, 30.0, 44.6, 60.0].iter().map(|&x| node(&mut ds, x, 0.0)).collect();
        let t = ds.make_tags([("highway", "footway"), ("footway", "sidewalk"), ("surface", "paving_stones")]);
        let sw = ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t, s);
        let r: Vec<NodeIdx> = [-10.0, 70.0].iter().map(|&x| node(&mut ds, x, -5.0)).collect();
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, r);
        let wall = [node(&mut ds, 20.0, 2.0), node(&mut ds, 20.0, 12.0)];
        let mut building = |ds: &mut DataSet, wid: i64, x0: f64, x1: f64, y0: f64, y1: f64, shared: Option<(usize, NodeIdx, NodeIdx)>| {
            let mut c = [node(ds, x0, y0), node(ds, x1, y0), node(ds, x1, y1), node(ds, x0, y1)];
            if let Some((k, a, b)) = shared {
                c[k] = a;
                c[if k == 0 { 3 } else { 2 }] = b;
            }
            let t = ds.make_tags([("building", "yes")]);
            ds.load_way(Meta { id: wid, version: 1, ..Default::default() }, t, vec![c[0], c[1], c[2], c[3], c[0]]);
        };
        building(&mut ds, 301, 5.0, 20.0, 2.0, 12.0, Some((1, wall[0], wall[1])));
        building(&mut ds, 302, 20.0, 35.0, 2.0, 12.0, Some((0, wall[0], wall[1])));
        building(&mut ds, 303, 45.0, 55.0, 3.0, 10.0, None);
        building(&mut ds, 304, 22.0, 33.0, 14.0, 20.0, None);
        building(&mut ds, 305, 0.0, 60.0, -9.0, -20.0, None);
        let (t, role) = (ds.make_tags([("type", "route"), ("route", "foot")]), ds.intern(""));
        ds.load_relation(Meta { id: 400, version: 1, ..Default::default() }, t, vec![mapache_core::Member { prim: Prim::Way(sw), role }]);
        ds.finish_load();
        ds
    }

    #[test]
    fn a_sidewalk_is_cut_where_the_facade_it_faces_changes() {
        let mut ds = block();
        let sw = ds.find_way(200).unwrap();
        let c = cuts(&ds, sw, REACH, MIN_LENGTH);
        let at: Vec<f64> = c.iter().map(|c| c.along).collect();
        assert_eq!(at.len(), 5, "{at:?}");
        for (got, want) in at.iter().zip([5.0, 20.0, 35.0, 44.6, 55.0]) {
            assert!((got - want).abs() < 0.05, "{at:?}");
        }
        assert_eq!(c[3].node, Some(ds.way(sw).nodes[2]));
        let xy = |p: LatLon| (p.lon() / M_LON, p.lat() / M_LAT);
        for (k, want) in [(0, (5.0, 2.0)), (1, (20.0, 2.0)), (4, (55.0, 3.0))] {
            let got = xy(c[k].facade.unwrap());
            assert!((got.0 - want.0).abs() < 0.01 && (got.1 - want.1).abs() < 0.01, "cut {k}: {got:?}");
        }
        let out = SplitFacades.run(&mut ds, &[], &json!({ "way": "w200" })).unwrap();
        ds.apply_all(out.command.edits);
        let pieces: Vec<WayIdx> = out.select.unwrap().iter().map(|p| if let Prim::Way(w) = p { *w } else { unreachable!() }).collect();
        assert_eq!(pieces.len(), 6);
        assert_eq!(pieces[0], sw, "the first piece keeps the way");
        for &p in &pieces {
            let tags: Vec<_> = ds.tag_pairs(Prim::Way(p)).map(|(k, v)| format!("{k}={v}")).collect();
            assert_eq!(tags.len(), 3, "the sidewalk's tags, nothing more: {tags:?}");
            assert_eq!(ds.tag(Prim::Way(p), "surface"), Some("paving_stones"));
        }
        for w in pieces.windows(2) {
            assert_eq!(ds.way(w[0]).nodes.last(), ds.way(w[1]).nodes.first());
        }
        let r = ds.find_relation(400).unwrap();
        let members: Vec<Prim> = ds.relation(r).members.iter().map(|m| m.prim).collect();
        assert_eq!(members, pieces.iter().map(|&w| Prim::Way(w)).collect::<Vec<_>>());
        assert!(pieces.iter().all(|&p| cuts(&ds, p, REACH, MIN_LENGTH).is_empty()));
    }

    #[test]
    fn one_facade_all_along_is_nothing_to_split() {
        let mut ds = block();
        let sw = ds.find_way(200).unwrap();
        assert!(cuts(&ds, sw, 1.5, MIN_LENGTH).is_empty());
        assert!(SplitFacades.run(&mut ds, &[], &json!({ "way": "w200", "reach": 1.5 })).err().unwrap().contains("nothing to split"));
        assert!(SplitFacades.run(&mut ds, &[], &json!({ "way": "w100" })).is_err());
    }

    #[test]
    fn short_stretches_go_to_their_neighbours() {
        let ds = block();
        let sw = ds.find_way(200).unwrap();
        let at: Vec<f64> = cuts(&ds, sw, REACH, 11.0).iter().map(|c| c.along).collect();
        assert_eq!(at.len(), 2, "{at:?}");
        assert!((at[0] - 20.0).abs() < 0.05, "{at:?}");
    }

    #[test]
    fn the_panel_shows_the_cuts() {
        let ds = block();
        let ins = crate::sidewalk_inspector(&ds, ds.find_way(200).unwrap());
        let b = ins.buttons.iter().find(|b| b.action == "tool.sidewalk_split_facades").unwrap();
        assert!(b.enabled);
        use mapache_editor::module::Mark;
        assert!(ins.marks.is_empty());
        assert_eq!(b.marks.len(), 5);
        assert!(b.marks.iter().all(|m| matches!(m, Mark::Cut { along, to: Some(_), .. } if along[0] > 0.0 && along[1].abs() < 1e-12)));
    }
}
