use mapache_core::{DataSet, LatLon, Meta, NodeIdx, Prim, WayIdx};
use mapache_tools::Tool;
use serde_json::json;

use crate::*;

fn square(ds: &mut DataSet, next: &mut i64, lat: f64, lon: f64, size: f64, tags: &[(&str, &str)]) -> WayIdx {
    let mut node = |ds: &mut DataSet, la: f64, lo: f64| -> NodeIdx {
        *next += 1;
        ds.load_node(Meta { id: *next, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(la, lo))
    };
    let a = node(ds, lat, lon);
    let b = node(ds, lat, lon + size);
    let c = node(ds, lat + size, lon + size);
    let d = node(ds, lat + size, lon);
    *next += 1;
    let t = ds.make_tags(tags.iter().copied());
    ds.load_way(Meta { id: *next, version: 1, ..Default::default() }, t, vec![a, b, c, d, a])
}

#[test]
fn heights_in_feet_are_valid() {
    let mut ds = DataSet::new();
    let mut next = 0;
    let b = square(&mut ds, &mut next, 0.0, 0.0, 0.0002, &[("building", "yes"), ("height", "40'"), ("min_height", "12'6\"")]);
    ds.finish_load();
    let p = Prim::Way(b);
    assert!(!codes(&ds, p).contains(&"bld_height"), "{:?}", codes(&ds, p));
    assert!(height_of(&ds, p).is_some_and(|h| (h - 12.192).abs() < 1e-9));
    assert_eq!(crate::tools::normalize("height", "40'").as_deref(), Ok("40'"));
    assert_eq!(crate::tools::normalize("height", "12,5").as_deref(), Ok("12.5"));
}

fn codes(ds: &DataSet, p: Prim) -> Vec<&'static str> {
    let mut out = Vec::new();
    checks::check(ds, p, &mut out);
    out.iter().map(|i| i.code).collect()
}

#[test]
fn numbers_heights_and_estimates() {
    assert_eq!((meters("12"), meters("12.5 m"), meters("12m"), meters("tall")), (Some(12.0), Some(12.5), Some(12.0), None));
    assert_eq!(whole("3"), Some(3));
    let close = |v: &str, m: f64| meters(v).is_some_and(|x| (x - m).abs() < 1e-9);
    assert!(close("40'", 12.192) && close("12'6\"", 3.81) && close("0'9\"", 0.2286), "{:?}", meters("12'6\""));
    assert_eq!((meters("11' 4\""), meters("12'13\""), meters("'6\""), meters("12'6")), (None, None, None, None));
    assert_eq!(whole("3.5"), None);
    assert_eq!(estimate(Some("3"), Some("1"), None), Some(12.0));
    assert_eq!(estimate(Some("3"), Some("1"), Some("2")), Some(11.0), "a roof height wins over roof levels");
    assert_eq!(tools::normalize("height", "12,50 m"), Ok("12.5".into()));
    assert_eq!(tools::normalize("building:levels", " 4 "), Ok("4".into()));
    assert!(tools::normalize("building:levels", "4.5").is_err());
    assert_eq!(tools::normalize("roof:colour", "#AA3300"), Ok("#aa3300".into()));
    assert!(tools::normalize("roof:colour", "red!").is_err());
    assert_eq!(tools::normalize("roof:angle", "30,5"), Ok("30.5".into()));
    assert!(tools::normalize("roof:angle", "95").is_err());
    assert_eq!(tools::normalize("roof:direction", "sw"), Ok("SW".into()));
    assert_eq!(tools::normalize("roof:direction", "450"), Ok("90".into()));
    assert!(tools::normalize("roof:orientation", "diagonal").is_err());
    assert_eq!(tools::normalize("roof:shape", "pitched"), Ok("gabled".into()));
}

#[test]
fn checks_on_tags() {
    let mut ds = DataSet::new();
    let mut id = 0;
    let fine = square(&mut ds, &mut id, 0.0, 0.0, 0.0001, &[("building", "yes"), ("building:levels", "3"), ("height", "10")]);
    let bad = square(&mut ds, &mut id, 0.0, 0.001, 0.0001, &[("building", "yes"), ("building:levels", "3.0"), ("height", "12m"), ("roof:levels", "1")]);
    let spaced = square(&mut ds, &mut id, 0.0, 0.004, 0.0001, &[("building", "yes"), ("height", "12 m")]);
    let odd = square(&mut ds, &mut id, 0.0, 0.002, 0.0001, &[("building", "yes"), ("building:levels", "10"), ("height", "8"), ("min_height", "9")]);
    let not_one = square(&mut ds, &mut id, 0.0, 0.003, 0.0001, &[("landuse", "grass"), ("height", "x")]);
    ds.finish_load();
    assert!(codes(&ds, Prim::Way(fine)).is_empty(), "{:?}", codes(&ds, Prim::Way(fine)));
    let c = codes(&ds, Prim::Way(bad));
    for want in ["bld_levels", "bld_height", "bld_roof_shape"] {
        assert!(c.contains(&want), "{want} in {c:?}");
    }
    let mut out = Vec::new();
    checks::check(&ds, Prim::Way(bad), &mut out);
    let levels = out.iter().find(|i| i.code == "bld_levels").unwrap();
    assert_eq!(levels.fix.as_ref().unwrap().params["tags"]["building:levels"], "3");
    let height = out.iter().find(|i| i.code == "bld_height").unwrap();
    assert_eq!(height.fix.as_ref().unwrap().params["tags"]["height"], "12");
    let c = codes(&ds, Prim::Way(odd));
    assert!(c.contains(&"bld_starts_above"), "{c:?}");
    assert!(codes(&ds, Prim::Way(not_one)).is_empty(), "not a building");
    assert!(!codes(&ds, Prim::Way(spaced)).contains(&"bld_height"));
}

#[test]
fn checks_on_values_and_keys() {
    let mut ds = DataSet::new();
    let mut id = 0;
    let fine = square(&mut ds, &mut id, 0.0, 0.0, 0.0001, &[("building", "yes"), ("building:levels", "2"), ("roof:shape", "hipped"), ("roof:direction", "NE"), ("roof:angle", "30"), ("roof:colour", "#a33"), ("building:material", "brick"), ("roof:material", "roof_tiles")]);
    let alias = square(&mut ds, &mut id, 0.0, 0.001, 0.0001, &[("building", "yes"), ("roof:shape", "pitched"), ("roof:type", "x"), ("roof:color", "red")]);
    let odd = square(&mut ds, &mut id, 0.0, 0.002, 0.0001, &[("building", "yes"), ("building:levels", "0"), ("height", "6"), ("roof:height", "8"), ("roof:shape", "gabled"), ("roof:angle", "120"), ("roof:direction", "up"), ("roof:orientation", "diagonal"), ("building:colour", "#12"), ("roof:material", "unobtainium"), ("roof:shape", "gabled")]);
    let wall = square(&mut ds, &mut id, 0.0, 0.003, 0.0001, &[("building", "yes"), ("barrier", "wall"), ("roof:shape", "many")]);
    ds.finish_load();
    assert!(codes(&ds, Prim::Way(fine)).is_empty(), "{:?}", codes(&ds, Prim::Way(fine)));
    let mut out = Vec::new();
    checks::check(&ds, Prim::Way(alias), &mut out);
    let shape = out.iter().find(|i| i.code == "bld_roof_value").unwrap();
    assert_eq!(shape.fix.as_ref().unwrap().params["tags"]["roof:shape"], "gabled");
    let keys: Vec<_> = out.iter().filter(|i| i.code == "bld_key").collect();
    assert_eq!(keys.len(), 2);
    assert!(keys.iter().any(|i| i.fix.is_none() && i.detail.starts_with("roof:type")));
    let colour = keys.iter().find(|i| i.detail.starts_with("roof:color")).unwrap();
    assert_eq!(colour.fix.as_ref().unwrap().params["tags"], serde_json::json!({ "roof:color": null, "roof:colour": "red" }));
    let c = codes(&ds, Prim::Way(odd));
    for want in ["bld_levels_zero", "bld_roof_taller", "bld_roof_both", "bld_value", "bld_colour", "bld_material"] {
        assert!(c.contains(&want), "{want} in {c:?}");
    }
    assert_eq!(c.iter().filter(|c| **c == "bld_value").count(), 3, "{c:?}");
    let c = codes(&ds, Prim::Way(wall));
    assert!(c.contains(&"bld_wall") && c.contains(&"bld_roof_value"), "{c:?}");
}

#[test]
fn colours_anywhere_with_the_hash_fix() {
    let mut ds = DataSet::new();
    let mut id = 0;
    let shelter = square(&mut ds, &mut id, 0.0, 0.0, 0.0001, &[("amenity", "shelter"), ("roof:colour", " 005EBF ")]);
    let odd = square(&mut ds, &mut id, 0.0, 0.001, 0.0001, &[("building", "yes"), ("building:colour", "#005EBX")]);
    ds.finish_load();
    let mut out = Vec::new();
    checks::check(&ds, Prim::Way(shelter), &mut out);
    let c = out.iter().find(|i| i.code == "bld_colour").expect("checked off a building too");
    assert_eq!(c.fix.as_ref().unwrap().params["tags"], serde_json::json!({ "roof:colour": "#005EBF" }));
    let mut out = Vec::new();
    checks::check(&ds, Prim::Way(odd), &mut out);
    assert!(out.iter().any(|i| i.code == "bld_colour" && i.fix.is_none()), "no fix for what isn't six digits");
}

#[test]
fn any_css_colour_name_is_taken() {
    let mut ds = DataSet::new();
    let mut id = 0;
    let w = square(&mut ds, &mut id, 0.0, 0.0, 0.0001, &[("building", "yes"), ("building:colour", "lightyellow"), ("roof:colour", "firebrick")]);
    ds.finish_load();
    assert!(!codes(&ds, Prim::Way(w)).contains(&"bld_colour"));
}

#[test]
fn parts_and_their_building() {
    let mut ds = DataSet::new();
    let mut id = 0;
    let b = square(&mut ds, &mut id, 0.0, 0.0, 0.001, &[("building", "yes"), ("height", "10"), ("name", "Torre")]);
    let low = square(&mut ds, &mut id, 0.0001, 0.0001, 0.0003, &[("building:part", "yes"), ("height", "10")]);
    let high = square(&mut ds, &mut id, 0.0005, 0.0005, 0.0003, &[("building:part", "yes"), ("building:levels", "8")]);
    let stray = square(&mut ds, &mut id, 0.01, 0.01, 0.0003, &[("building:part", "yes")]);
    ds.finish_load();
    assert_eq!(building_of(&ds, low), Some(Prim::Way(b)));
    let mut parts = parts_of(&ds, Prim::Way(b));
    parts.sort();
    assert_eq!(parts, {
        let mut v = vec![low, high];
        v.sort();
        v
    });
    assert!(codes(&ds, Prim::Way(stray)).contains(&"bld_part_outside"));
    assert!(!codes(&ds, Prim::Way(low)).contains(&"bld_part_outside"));
    assert!(codes(&ds, Prim::Way(b)).contains(&"bld_lower_than_parts"));
    let ins = inspect(&ds, &[Prim::Way(b)]).unwrap();
    assert_eq!(ins.title, "Building");
    assert_eq!(ins.lists[0].items.len(), 2);
    let mut ds2 = DataSet::new();
    let mut id2 = 0;
    let b2 = square(&mut ds2, &mut id2, 0.0, 0.0, 0.001, &[("building", "yes")]);
    square(&mut ds2, &mut id2, 0.0001, 0.0001, 0.0002, &[("building:part", "yes"), ("min_height", "6"), ("height", "4")]);
    ds2.finish_load();
    let ins2 = inspect(&ds2, &[Prim::Way(b2)]).unwrap();
    let item = &ins2.lists[0].items[0];
    assert_eq!(item.status, mapache_editor::module::Status::Error);
    assert!(item.detail.starts_with("6 → 4 m · Starts above its top"), "{}", item.detail);
    let ins = inspect(&ds, &[Prim::Way(low)]).unwrap();
    assert!(ins.building.as_ref().unwrap().parts);
    assert_eq!(ins.rows[0].text, "Part of Torre");
}

#[test]
fn the_form_and_setting_several() {
    let mut ds = DataSet::new();
    let mut id = 0;
    let a = square(&mut ds, &mut id, 0.0, 0.0, 0.0001, &[("building", "house"), ("building:levels", "2"), ("roof:shape", "gabled")]);
    let b = square(&mut ds, &mut id, 0.0, 0.001, 0.0001, &[("building", "house"), ("building:levels", "3"), ("roof:shape", "gabled")]);
    ds.finish_load();
    let sel = [Prim::Way(a), Prim::Way(b)];
    let form = inspect(&ds, &sel).unwrap().building.unwrap();
    assert!(form.mixed("building:levels") && !form.mixed("roof:shape"));
    assert_eq!(form.value("roof:shape"), Some("gabled"));
    assert_eq!(form.estimated_height, None, "levels differ");
    let out = tools::SetBuilding.run(&mut ds, &sel, &json!({ "key": "building:levels", "value": "4" })).unwrap();
    ds.apply_all(out.command.edits);
    assert_eq!((ds.tag(Prim::Way(a), "building:levels"), ds.tag(Prim::Way(b), "building:levels")), (Some("4"), Some("4")));
    let form = inspect(&ds, &sel).unwrap().building.unwrap();
    assert_eq!(form.estimated_height, Some(12.0));
    let out = tools::SetBuilding.run(&mut ds, &sel, &json!({ "key": "roof:shape", "value": null })).unwrap();
    ds.apply_all(out.command.edits);
    assert_eq!(ds.tag(Prim::Way(a), "roof:shape"), None);
    assert!(tools::SetBuilding.run(&mut ds, &sel, &json!({ "key": "name", "value": "x" })).is_err(), "only 3D tags");
    assert!(tools::SetBuilding.run(&mut ds, &sel, &json!({ "key": "height", "value": "tall" })).is_err());
}

#[test]
fn the_summary_says_the_height_drawn() {
    let mut ds = DataSet::new();
    let mut id = 0;
    let b = square(&mut ds, &mut id, 0.0, 0.0, 0.0002, &[("building", "apartments"), ("building:levels", "6"), ("roof:shape", "hipped")]);
    ds.finish_load();
    let ins = inspect(&ds, &[Prim::Way(b)]).unwrap();
    let form = ins.building.unwrap();
    let top = form.drawn.unwrap()[2];
    assert!(top > 18.0, "{top}");
    assert_eq!(form.estimated_height, Some(top));
    assert_eq!(ins.summary, format!("Levels: 6 · ≈ {top:.0} m"));
}

mod model_tests {
    use crate::model::{self, Shape, Tri};
    use mapache_core::{Prim, WayIdx};

    fn area2(t: &[[f64; 2]; 3]) -> f64 {
        ((t[1][0] - t[0][0]) * (t[2][1] - t[0][1]) - (t[2][0] - t[0][0]) * (t[1][1] - t[0][1])).abs() / 2.0
    }

    fn roof(tris: &[Tri]) -> (f64, [f32; 3]) {
        let mut area = 0.0;
        let mut top = [0.0f32; 3];
        for t in tris.iter().filter(|t| t.roof) {
            area += area2(&t.p.map(|v| [v[0] as f64, v[1] as f64]));
            for v in t.p {
                if v[2] > top[2] {
                    top = v;
                }
            }
        }
        (area, top)
    }

    fn shape(roof: &str) -> Shape {
        Shape { base: 0.0, eaves: 6.0, top: 9.0, roof: roof.into(), wall: [200; 3], roof_color: [150; 3], ..Default::default() }
    }

    const RECT: [[f64; 2]; 4] = [[-5.0, -3.0], [5.0, -3.0], [5.0, 3.0], [-5.0, 3.0]];

    fn build(ring: &[[f64; 2]], roof: &str) -> Vec<Tri> {
        let mut out = Vec::new();
        model::solid(ring, &[], &[], &shape(roof), Prim::Way(WayIdx(0)), &mut out, &mut Vec::new());
        out
    }

    #[test]
    fn triangulating_a_concave_outline_keeps_its_area() {
        let l = [[0.0, 0.0], [4.0, 0.0], [4.0, 1.0], [1.0, 1.0], [1.0, 3.0], [0.0, 3.0]];
        let a: f64 = model::triangulate(&l).iter().map(area2).sum();
        assert!((a - 6.0).abs() < 1e-9, "{a}");
    }

    #[test]
    fn roofs_cover_the_outline_and_rise_where_they_should() {
        for shape in ["flat", "skillion", "gabled", "hipped", "pyramidal", "gambrel", "round"] {
            let tris = build(&RECT, shape);
            let (area, top) = roof(&tris);
            assert!((area - 60.0).abs() < 1e-3, "{shape}: roof covers {area} m²");
            let want = if shape == "flat" { 6.0 } else { 9.0 };
            assert!((top[2] - want).abs() < 1e-3, "{shape}: top at {}", top[2]);
            match shape {
                "gabled" | "round" | "hipped" => assert!(top[1].abs() < 1e-3, "{shape}: ridge at y {}", top[1]),
                "pyramidal" => assert!(top[0].abs() < 1e-3 && top[1].abs() < 1e-3, "apex at {top:?}"),
                _ => {}
            }
        }
        let tris = build(&RECT, "gabled");
        let wall_top = tris.iter().filter(|t| !t.roof).flat_map(|t| t.p).map(|v| v[2]).fold(0.0f32, f32::max);
        assert!((wall_top - 9.0).abs() < 1e-3);
        let tris = build(&RECT, "hipped");
        assert!(tris.iter().filter(|t| t.roof).flat_map(|t| t.p).all(|v| v[2] < 8.99 || v[0].abs() <= 2.0 + 1e-3));
    }

    #[test]
    fn every_face_turns_outwards() {
        let cw: Vec<[f64; 2]> = RECT.iter().rev().copied().collect();
        for shape in ["flat", "skillion", "gabled", "hipped", "pyramidal", "gambrel", "round", "dome", "half-hipped", "mansard"] {
            for ring in [RECT.to_vec(), cw.clone()] {
                for t in build(&ring, shape) {
                    let [a, b, c] = t.p;
                    let n = mapache_core::space::normal(&t.p);
                    let mid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
                    let out = n[0] * mid[0] + n[1] * mid[1] + if t.roof { n[2] * 10.0 } else { 0.0 };
                    assert!(out > -1e-3, "{shape}: a face turned in: {:?} (normal {n:?})", t.p);
                }
            }
        }
    }

    #[test]
    fn every_shape_covers_its_outline_and_reaches_its_top() {
        for &shape in crate::ROOF_SHAPES {
            if matches!(shape, "dome" | "onion") {
                continue;
            }
            let tris = build(&RECT, shape);
            let (area, top) = roof(&tris);
            assert!((area - 60.0).abs() < 1e-3, "{shape}: roof covers {area} m²");
            let want = if shape == "flat" { 6.0 } else { 9.0 };
            assert!((top[2] - want).abs() < 1e-3, "{shape}: top at {}", top[2]);
            assert!(tris.iter().filter(|t| t.roof).flat_map(|t| t.p).all(|v| v[2] > 6.0 - 1e-3 && v[2] < 9.0 + 1e-3), "{shape}");
            for t in &tris {
                let [a, b, c] = t.p;
                let n = mapache_core::space::normal(&t.p);
                if t.roof {
                    assert!(n[2] > -1e-4, "{shape}: a roof facing down {:?}", t.p);
                } else {
                    let mid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
                    assert!(n[0] * mid[0] + n[1] * mid[1] > -1e-3, "{shape}: a wall turned in {:?}", t.p);
                }
            }
        }
    }

    #[test]
    fn roofs_of_their_own() {
        let at = |tris: &[Tri], x: f32, y: f32| top_where(tris, |px, py| (px - x).abs() < 1e-3 && (py - y).abs() < 1e-3);
        let t = build(&RECT, "saltbox");
        assert!((roof(&t).1[1] - 1.2).abs() < 1e-3, "ridge at y {}", roof(&t).1[1]);
        let t = build(&RECT, "side_hipped");
        let wall_at = |x: f32| t.iter().filter(|t| !t.roof).flat_map(|t| t.p).filter(|v| (v[0] - x).abs() < 1e-3).map(|v| v[2]).fold(0.0f32, f32::max);
        assert!((wall_at(-5.0) - 9.0).abs() < 1e-3 && (wall_at(5.0) - 6.0).abs() < 1e-3);
        let t = build(&RECT, "hipped-and-gabled");
        assert!(t.iter().any(|t| !t.roof && t.p.iter().all(|v| v[0].abs() > 0.5 && v[0].abs() < 4.9) && t.p.iter().any(|v| v[2] > 8.0)), "gables");
        let t = build(&RECT, "crosspitched");
        assert!((at(&t, 5.0, 0.0) - 9.0).abs() < 1e-3 && (at(&t, 0.0, 3.0) - 9.0).abs() < 1e-3);
        assert!((at(&t, 5.0, 3.0) - 6.0).abs() < 1e-3);
        let t = build(&RECT, "butterfly");
        let low = t.iter().filter(|t| t.roof).flat_map(|t| t.p).filter(|v| v[1].abs() < 1e-3).map(|v| v[2]).fold(f32::MAX, f32::min);
        assert!((low - 6.0).abs() < 1e-3 && (at(&t, 5.0, 3.0) - 9.0).abs() < 1e-3);
        let t = build(&RECT, "sawtooth");
        let mut peaks: Vec<i32> = t.iter().filter(|t| t.roof).flat_map(|t| t.p).filter(|v| v[2] > 8.99).map(|v| (v[1] * 10.0).round() as i32).collect();
        peaks.sort();
        peaks.dedup();
        assert!(peaks.len() >= 2, "{peaks:?}");
        let t = build(&RECT, "onion");
        assert!(t.iter().filter(|t| t.roof).flat_map(|t| t.p).any(|v| v[0].abs() > 5.5));
        assert!((roof(&t).1[2] - 9.0).abs() < 1e-3);
        let top = roof(&build(&RECT, "cone")).1;
        assert!(top[0].abs() < 1e-3 && top[1].abs() < 1e-3);
    }

    #[test]
    fn the_ridge_turns_with_direction_and_orientation() {
        let with = |roof: &str, direction: Option<f64>, across: bool| {
            let mut out = Vec::new();
            let s = Shape { direction, across, ..shape(roof) };
            model::solid(&RECT, &[], &[], &s, Prim::Way(WayIdx(0)), &mut out, &mut Vec::new());
            out
        };
        let ridge = |t: &[Tri]| -> Vec<[f32; 3]> { t.iter().filter(|t| t.roof).flat_map(|t| t.p).filter(|v| v[2] > 8.99).collect() };
        assert!(ridge(&with("gabled", None, false)).iter().all(|v| v[1].abs() < 1e-3));
        assert!(ridge(&with("gabled", None, true)).iter().all(|v| v[0].abs() < 1e-3));
        assert!(ridge(&with("gabled", Some(90.0), false)).iter().all(|v| v[0].abs() < 1e-3));
        let sk = with("skillion", Some(90.0), false);
        assert!(ridge(&sk).iter().all(|v| (v[0] + 5.0).abs() < 1e-3), "{:?}", ridge(&sk));
        assert!(ridge(&with("skillion", Some(180.0), false)).iter().all(|v| (v[1] - 3.0).abs() < 1e-3));
        assert_eq!(crate::direction("SW"), Some(225.0));
        assert_eq!(crate::direction("nne"), Some(22.5));
        assert_eq!(crate::direction("-90"), Some(270.0));
        assert_eq!(crate::direction("up"), None);
    }

    #[test]
    fn roof_angle_and_misspelt_shapes() {
        use mapache_core::{DataSet, LatLon, Meta};
        let s = |tags: &[(&str, &str)]| {
            let mut ds = DataSet::new();
            let pts = [(0.0, 0.0), (0.0, 0.0002), (0.0001, 0.0002), (0.0001, 0.0)];
            let n: Vec<_> = pts.iter().enumerate().map(|(i, &(la, lo))| ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(la, lo))).collect();
            let t = ds.make_tags(tags.iter().copied());
            let w = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]]);
            ds.finish_load();
            model::shape_of(&ds, Prim::Way(w))
        };
        let g = s(&[("building", "yes"), ("building:levels", "2"), ("roof:shape", "gabled"), ("roof:angle", "45")]);
        assert!((g.eaves - 6.0).abs() < 1e-6 && (g.top - g.eaves - 5.566).abs() < 0.05, "{g:?}");
        let g = s(&[("building", "yes"), ("height", "12"), ("roof:shape", "gabled"), ("roof:angle", "45")]);
        assert!((g.top - 12.0).abs() < 1e-6 && (g.eaves - 6.43).abs() < 0.05, "{g:?}");
        let g = s(&[("building", "yes"), ("height", "12"), ("roof:shape", "gabled"), ("roof:angle", "45"), ("roof:height", "2")]);
        assert_eq!(g.eaves, 10.0);
        let k = s(&[("building", "yes"), ("building:levels", "1"), ("roof:shape", "skillion"), ("roof:angle", "10")]);
        assert!((k.top - k.eaves - 11.13 * 10f64.to_radians().tan()).abs() < 0.05, "{k:?}");
        assert_eq!(s(&[("building", "yes"), ("building:levels", "1"), ("roof:shape", "pitched")]).roof, "gabled");
        assert_eq!(s(&[("building", "yes"), ("building:levels", "1"), ("roof:shape", "many")]).roof, "flat");
        assert_eq!(s(&[("building", "yes"), ("building:levels", "1"), ("roof:shape", "wavy")]).roof, "flat");
        let m = s(&[("building", "yes"), ("building:levels", "1"), ("building:material", "brick"), ("roof:material", "slate")]);
        assert_eq!((m.wall, m.roof_color), (model::material_colour("brick").unwrap(), model::material_colour("slate").unwrap()));
        assert_eq!(model::colour("#F00"), Some([255, 0, 0]));
        assert_eq!(model::colour("light_grey"), model::colour("lightgrey"));
        assert_eq!(model::colour("moccasin"), Some([0xff, 0xe4, 0xb5]));
        assert_eq!(model::colour("Dim Gray"), Some([0x69, 0x69, 0x69]));
        assert_eq!(model::colour("white"), Some([0xf2, 0xf2, 0xf0]), "the softer shade first");
    }

    #[test]
    fn colour_names_once_and_as_looked_up() {
        let mut seen = std::collections::HashSet::new();
        for &(name, _) in model::COLOURS {
            assert!(seen.insert(name), "{name} twice: only the first is ever used");
            assert!(name.chars().all(|c| c.is_ascii_lowercase()), "{name}: colour() looks up lower case without separators");
        }
    }

    #[test]
    fn edges_of_a_gabled_house() {
        let mut tris = Vec::new();
        let mut edges = Vec::new();
        model::solid(&RECT, &[], &[], &shape("gabled"), Prim::Way(WayIdx(0)), &mut tris, &mut edges);
        let has = |a: [f32; 3], b: [f32; 3]| edges.iter().any(|e| {
            let near = |x: [f32; 3], y: [f32; 3]| (0..3).all(|i| (x[i] - y[i]).abs() < 1e-3);
            (near(e.a, a) && near(e.b, b)) || (near(e.a, b) && near(e.b, a))
        });
        let ridge: f32 = edges.iter().filter(|e| [e.a, e.b].iter().all(|v| v[1].abs() < 1e-3 && (v[2] - 9.0).abs() < 1e-3)).map(|e| (e.b[0] - e.a[0]).abs()).sum();
        assert!((ridge - 10.0).abs() < 1e-3, "ridge {ridge}");
        assert!(has([5.0, -3.0, 0.0], [5.0, -3.0, 6.0]), "corner");
        assert!(has([-5.0, -3.0, 0.0], [5.0, -3.0, 0.0]) || has([5.0, -3.0, 0.0], [-5.0, -3.0, 0.0]), "foot");
        assert!(has([-5.0, -3.0, 6.0], [5.0, -3.0, 6.0]), "eave");
    }

    fn top_where(tris: &[Tri], at: impl Fn(f32, f32) -> bool) -> f32 {
        tris.iter().filter(|t| t.roof).flat_map(|t| t.p).filter(|v| at(v[0], v[1])).map(|v| v[2]).fold(f32::MIN, f32::max)
    }

    #[test]
    fn half_hipped_and_mansard_have_their_own_shapes() {
        let t = build(&RECT, "half-hipped");
        let at_end = top_where(&t, |x, _| (x - 5.0).abs() < 1e-3);
        assert!((at_end - (6.0 + 3.0 * 0.55)).abs() < 1e-3, "gable end at {at_end}");
        let wall_top = t.iter().filter(|t| !t.roof).flat_map(|t| t.p).filter(|v| (v[0] - 5.0).abs() < 1e-3).map(|v| v[2]).fold(0.0f32, f32::max);
        assert!((wall_top - at_end).abs() < 1e-3, "its end wall reaches up there");
        assert!((top_where(&t, |_, _| true) - 9.0).abs() < 1e-3);
        let t = build(&RECT, "mansard");
        let near_edge = top_where(&t, |_, y| (y.abs() - (3.0 - 0.75)).abs() < 1e-3);
        assert!((near_edge - (6.0 + 3.0 * 0.7)).abs() < 0.05, "break at {near_edge}");
        assert!((top_where(&t, |_, _| true) - 9.0).abs() < 1e-3);
    }

    #[test]
    fn hipped_and_pyramids_over_any_outline() {
        let hex: Vec<[f64; 2]> = (0..6).map(|i| {
            let a = std::f64::consts::PI / 3.0 * i as f64;
            [8.0 * a.cos(), 8.0 * a.sin()]
        }).collect();
        for shape in ["hipped", "pyramidal"] {
            let t = build(&hex, shape);
            let (area, top) = roof(&t);
            let want = 3.0 * 3f64.sqrt() / 2.0 * 64.0;
            assert!((area - want).abs() < 0.5, "{shape}: covers {area} of {want}");
            assert!((top[2] - 9.0).abs() < 1e-3 && top[0].hypot(top[1]) < 0.7, "{shape}: top {top:?}");
        }
        let l = [[0.0, 0.0], [20.0, 0.0], [20.0, 8.0], [8.0, 8.0], [8.0, 20.0], [0.0, 20.0]];
        let t = build(&l, "hipped");
        let (area, top) = roof(&t);
        assert!((area - 256.0).abs() < 0.5, "{area}");
        assert!(top[2] <= 9.0 + 1e-3 && top[2] > 8.0, "{top:?}");
        assert!(t.iter().filter(|t| t.roof).flat_map(|t| t.p).all(|v| v[2] >= 6.0 - 1e-3));
    }

    #[test]
    fn courtyards() {
        let outer = [[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
        let hole = vec![[-4.0, -4.0], [4.0, -4.0], [4.0, 4.0], [-4.0, 4.0]];
        let ring = model::bridge(&outer, &[hole.iter().rev().copied().collect()]);
        let a: f64 = model::triangulate(&ring).iter().map(area2).sum();
        assert!((a - 336.0).abs() < 1e-6, "{a}");
        for shape in ["flat", "gabled", "hipped"] {
            let mut tris = Vec::new();
            model::solid(&outer, std::slice::from_ref(&hole), &[], &self::shape(shape), Prim::Way(WayIdx(0)), &mut tris, &mut Vec::new());
            let (area, _) = roof(&tris);
            assert!((area - 336.0).abs() < 1e-3, "{shape}: roof {area} m²");
            let inner: Vec<_> = tris.iter().filter(|t| !t.roof && t.p.iter().all(|v| v[0].abs() <= 4.0 + 1e-4 && v[1].abs() <= 4.0 + 1e-4)).collect();
            assert!(!inner.is_empty(), "{shape}: courtyard walls");
            for t in inner {
                let [a, b, c] = t.p;
                let n = [(b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1]), (b[2] - a[2]) * (c[0] - a[0]) - (b[0] - a[0]) * (c[2] - a[2])];
                let mid = [(a[0] + b[0] + c[0]) / 3.0, (a[1] + b[1] + c[1]) / 3.0];
                assert!(n[0] * mid[0] + n[1] * mid[1] < 1e-3, "{shape}: a courtyard wall faces away from it");
            }
        }
    }

    #[test]
    fn multipolygon_buildings_in_the_scene() {
        use mapache_core::{DataSet, LatLon, Member, Meta};
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut ring = |ds: &mut DataSet, half: f64| {
            let pts = [(-half, -half), (half, -half), (half, half), (-half, half)];
            let n: Vec<_> = pts
                .iter()
                .map(|&(y, x)| {
                    id += 1;
                    ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y * 1e-5, x * 1e-5))
                })
                .collect();
            id += 1;
            ds.load_way(Meta { id, version: 1, ..Default::default() }, Default::default(), vec![n[0], n[1], n[2], n[3], n[0]])
        };
        let outer = ring(&mut ds, 10.0);
        let inner = ring(&mut ds, 4.0);
        let t = ds.make_tags([("type", "multipolygon"), ("building", "yes"), ("building:levels", "3")]);
        let (o, i) = (ds.intern("outer"), ds.intern("inner"));
        ds.load_relation(Meta { id: 500, version: 1, ..Default::default() }, t, vec![Member { prim: Prim::Way(outer), role: o }, Member { prim: Prim::Way(inner), role: i }]);
        ds.finish_load();
        let scene = model::scene(&ds, LatLon::from_degrees(0.0, 0.0), 100.0, 50);
        assert_eq!(scene.solids, 1);
        let (area, top) = roof(&scene.tris);
        assert!(area > 350.0 && area < 420.0, "{area}");
        assert!((top[2] - 9.0).abs() < 1e-3);
    }

    #[test]
    fn a_pillar_is_drawn() {
        use mapache_core::{DataSet, LatLon, Meta};
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, x: f64, y: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y / 1.1 * 1e-5, x / 1.1 * 1e-5));
        let n: Vec<_> = [(0.0, 0.0), (0.3, 0.0), (0.3, 0.3), (0.0, 0.3)].iter().enumerate().map(|(i, &(x, y))| node(&mut ds, i as i64 + 1, x, y)).collect();
        let t = ds.make_tags([("building:part", "yes"), ("height", "2"), ("building:colour", "#303030")]);
        let pillar = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]]);
        ds.finish_load();
        let scene = model::scene(&ds, LatLon::from_degrees(0.0, 0.0), 100.0, 50);
        let of: Vec<_> = scene.tris.iter().filter(|t| t.prim == Prim::Way(pillar)).collect();
        assert!(of.iter().any(|t| !t.roof) && of.iter().any(|t| t.roof), "walls and a top");
        let top = of.iter().flat_map(|t| t.p).map(|v| v[2]).fold(0.0f32, f32::max);
        assert!((top - 2.0).abs() < 1e-3, "{top}");
    }

    #[test]
    fn a_raised_part_has_an_underside() {
        use mapache_core::{DataSet, LatLon, Meta};
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, x: f64, y: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y * 1e-5, x * 1e-5));
        let n: Vec<_> = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (20.0, 0.0), (30.0, 0.0), (30.0, 10.0), (20.0, 10.0)].iter().enumerate().map(|(i, &(x, y))| node(&mut ds, i as i64 + 1, x, y)).collect();
        let raised = ds.make_tags([("building", "yes"), ("min_height", "6"), ("height", "10")]);
        let ground = ds.make_tags([("building", "yes"), ("height", "10")]);
        let r = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, raised, vec![n[0], n[1], n[2], n[3], n[0]]);
        let g = ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, ground, vec![n[4], n[5], n[6], n[7], n[4]]);
        ds.finish_load();
        let scene = model::scene(&ds, LatLon::from_degrees(5e-5, 15e-5), 100.0, 50);
        let under: Vec<(Prim, f64, f32)> = scene
            .tris
            .iter()
            .filter(|t| !t.roof)
            .filter_map(|t| {
                let [p, q, r] = t.p;
                let z = (q[0] - p[0]) as f64 * (r[1] - p[1]) as f64 - (q[1] - p[1]) as f64 * (r[0] - p[0]) as f64;
                (p[2] == q[2] && q[2] == r[2] && z < 0.0).then_some((t.prim, -z / 2.0, p[2]))
            })
            .collect();
        assert!(under.iter().all(|&(p, _, z)| p == Prim::Way(r) && (z - 6.0).abs() < 1e-3), "{under:?}");
        let area: f64 = under.iter().map(|u| u.1).sum();
        assert!((area - 123.0).abs() < 10.0, "about 11 × 11 m: {area}");
        assert!(!under.iter().any(|u| u.0 == Prim::Way(g)), "nothing under one on the ground");
    }

    #[test]
    fn no_walls_between_neighbours() {
        use mapache_core::{DataSet, LatLon, Meta};
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, x: f64, y: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y * 1e-5, x * 1e-5));
        let n: Vec<_> = [(-10.0, 0.0), (0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0), (-10.0, 10.0)].iter().enumerate().map(|(i, &(x, y))| node(&mut ds, i as i64 + 1, x, y)).collect();
        let low = ds.make_tags([("building", "yes"), ("height", "6")]);
        let high = ds.make_tags([("building", "yes"), ("height", "12")]);
        ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, low, vec![n[0], n[1], n[4], n[5], n[0]]);
        ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, high, vec![n[1], n[2], n[3], n[4], n[1]]);
        ds.finish_load();
        let scene = model::scene(&ds, LatLon::from_degrees(5e-5, 0.0), 100.0, 50);
        let on_shared = |t: &Tri| !t.roof && t.p.iter().all(|v| v[0].abs() < 0.01);
        let low_way = Prim::Way(ds.find_way(10).unwrap());
        assert!(!scene.tris.iter().any(|t| on_shared(t) && t.prim == low_way), "the low one's wall is hidden by the tall one");
        assert!(scene.tris.iter().any(|t| on_shared(t) && t.prim != low_way), "the tall one's wall shows above its neighbour");
        assert!(scene.tris.iter().filter(|t| on_shared(t)).all(|t| t.p.iter().all(|v| v[2] >= 6.0 - 1e-3)), "and only above it");
    }

    #[test]
    fn a_dome_alone_sits_on_its_building() {
        use mapache_core::{DataSet, LatLon, Meta};
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut square = |ds: &mut DataSet, half: f64, tags: &[(&str, &str)]| {
            let n: Vec<_> = [(-half, -half), (half, -half), (half, half), (-half, half)]
                .iter()
                .map(|&(y, x)| {
                    id += 1;
                    ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(y * 1e-5, x * 1e-5))
                })
                .collect();
            id += 1;
            let t = ds.make_tags(tags.iter().copied());
            ds.load_way(Meta { id, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]])
        };
        let hall = square(&mut ds, 10.0, &[("building", "pavilion"), ("building:levels", "2")]);
        let dome = square(&mut ds, 8.0, &[("building:part", "roof"), ("roof:shape", "dome"), ("building:material", "glass")]);
        ds.finish_load();
        let scene = model::scene(&ds, LatLon::from_degrees(0.0, 0.0), 100.0, 50);
        assert_eq!(scene.solids, 2, "the hall stays: a roof alone doesn't replace it");
        let of = |w| scene.tris.iter().filter(move |t| t.prim == Prim::Way(w));
        assert!(of(dome).all(|t| t.roof), "a roof alone has no walls");
        let low = of(dome).flat_map(|t| t.p).map(|v| v[2]).fold(f32::MAX, f32::min);
        let high = of(dome).flat_map(|t| t.p).map(|v| v[2]).fold(0.0f32, f32::max);
        assert!((low - 6.0).abs() < 1e-3, "on the hall's 6 m, not the ground ({low})");
        assert!(high - low > 7.0 && high - low < 10.0, "{}", high - low);
        assert!(of(hall).any(|t| !t.roof));
    }

    #[test]
    fn without_a_height_flat_on_the_ground() {
        let mut tris = Vec::new();
        let s = |tags: &[(&str, &str)]| {
            use mapache_core::{DataSet, LatLon, Meta};
            let mut ds = DataSet::new();
            let n: Vec<_> = (0..4).map(|i| ds.load_node(Meta { id: i + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees((i / 2) as f64 * 0.0001, ((i + 1) % 4 / 2) as f64 * 0.0001))).collect();
            let t = ds.make_tags(tags.iter().copied());
            let w = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]]);
            ds.finish_load();
            model::shape_of(&ds, Prim::Way(w))
        };
        let flat = s(&[("building", "yes"), ("roof:shape", "gabled")]);
        assert_eq!((flat.base, flat.eaves, flat.top, flat.roof.as_str()), (0.0, 0.0, 0.0, "flat"));
        model::solid(&RECT, &[], &[], &flat, Prim::Way(WayIdx(0)), &mut tris, &mut Vec::new());
        assert!(tris.iter().all(|t| t.roof && t.p.iter().all(|v| v[2].abs() < 1e-6)), "only its outline, on the ground");
        let roof_only = s(&[("building", "yes"), ("roof:shape", "gabled"), ("roof:height", "3")]);
        assert_eq!((roof_only.eaves, roof_only.top), (0.0, 3.0));
        assert_eq!(s(&[("building", "yes"), ("building:levels", "2")]).top, 6.0);
    }

    #[test]
    fn heights_and_colours_from_tags() {
        use mapache_core::{DataSet, LatLon, Meta};
        let mut ds = DataSet::new();
        let n: Vec<_> = (0..4).map(|i| ds.load_node(Meta { id: i + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees((i / 2) as f64 * 0.0001, ((i + 1) % 4 / 2) as f64 * 0.0001))).collect();
        let t = ds.make_tags([("building", "yes"), ("building:levels", "4"), ("roof:shape", "gabled"), ("roof:levels", "1"), ("roof:colour", "#336699"), ("min_height", "3")]);
        let w = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]]);
        ds.finish_load();
        let s = model::shape_of(&ds, Prim::Way(w));
        assert_eq!((s.base, s.eaves, s.top), (3.0, 12.0, 15.0));
        assert_eq!(s.roof_color, [0x33, 0x66, 0x99]);
        let scene = model::scene(&ds, LatLon::from_degrees(0.00005, 0.00005), 100.0, 50);
        assert_eq!(scene.solids, 1);
        assert!((scene.top - 15.0).abs() < 1e-3);
    }
}

mod draw_tests {
    use crate::draw::{AlignStreet, SplitRow};
    use mapache_core::geodesy::{distance, Plane};
    use mapache_core::{DataSet, Meta, NodeIdx, Prim};
    use mapache_tools::Tool;
    use serde_json::json;

    fn plane() -> Plane {
        Plane::at(40.4168, -3.7038)
    }

    fn nodes(ds: &mut DataSet, first: i64, pts: &[(f64, f64)]) -> Vec<NodeIdx> {
        pts.iter()
            .enumerate()
            .map(|(i, &(x, y))| ds.load_node(Meta { id: first + i as i64, version: 1, ..Default::default() }, Default::default(), plane().to_map([x, y])))
            .collect()
    }

    fn xy(ds: &DataSet, n: NodeIdx) -> [f64; 2] {
        plane().to_plane(ds.coord(n))
    }

    #[test]
    fn a_block_cut_into_houses_that_share_walls() {
        let mut ds = DataSet::new();
        let n = nodes(&mut ds, 1, &[(0.0, 0.0), (30.0, 0.0), (30.0, 10.0), (0.0, 10.0), (40.0, 0.0), (40.0, 10.0)]);
        let t = ds.make_tags([("building", "terrace"), ("name", "Hilera"), ("building:levels", "2")]);
        let block = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]]);
        let t = ds.make_tags([("building", "house")]);
        let next = ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, t, vec![n[1], n[4], n[5], n[2], n[1]]);
        ds.finish_load();
        let out = SplitRow.run(&mut ds, &[Prim::Way(block)], &json!({ "parts": 3 })).unwrap();
        ds.apply_all(out.command.edits);
        let houses: Vec<_> = out.select.unwrap().iter().map(|&p| if let Prim::Way(w) = p { w } else { unreachable!() }).collect();
        assert_eq!(houses.len(), 3);
        for &h in &houses {
            let ns = &ds.way(h).nodes;
            assert_eq!(ns.len(), 5, "four corners each");
            for wall in [true, false] {
                let side: Vec<NodeIdx> = ns[..4].iter().copied().filter(|&k| (xy(&ds, k)[1] < 5.0) == wall).collect();
                let width = distance(ds.coord(side[0]), ds.coord(side[1]));
                assert!((width - 10.0).abs() < 0.01, "10 m each, not {width}");
            }
            let diagonal = distance(ds.coord(ns[0]), ds.coord(ns[2]));
            assert!((diagonal - 200f64.sqrt()).abs() < 0.01, "{diagonal}");
            assert_eq!(ds.tag(Prim::Way(h), "building:levels"), Some("2"));
        }
        let shared = |a: usize, b: usize| ds.way(houses[a]).nodes.iter().filter(|k| ds.way(houses[b]).nodes.contains(k)).count();
        assert_eq!((shared(0, 1), shared(1, 2), shared(0, 2)), (2, 2, 0));
        assert_eq!(houses.iter().filter(|&&h| ds.tag(Prim::Way(h), "name").is_some()).count(), 1);
        assert_eq!(ds.way(next).nodes.len(), 5);
        let mut ds2 = DataSet::new();
        let m = nodes(&mut ds2, 1, &[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0), (20.0, -5.0), (0.0, -5.0)]);
        let t = ds2.make_tags([("building", "yes")]);
        let b = ds2.load_way(Meta { id: 10, version: 1, ..Default::default() }, t.clone(), vec![m[0], m[1], m[2], m[3], m[0]]);
        let below = ds2.load_way(Meta { id: 11, version: 1, ..Default::default() }, t, vec![m[0], m[5], m[4], m[1], m[0]]);
        ds2.finish_load();
        let out = SplitRow.run(&mut ds2, &[Prim::Way(b)], &json!({ "parts": 2 })).unwrap();
        ds2.apply_all(out.command.edits);
        assert_eq!(ds2.way(below).nodes.len(), 6, "the shared south edge got the cut's node");
    }

    #[test]
    fn squared_to_the_street() {
        let mut ds = DataSet::new();
        let st = nodes(&mut ds, 1, &[(-50.0, 0.0), (50.0, 0.0)]);
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, st);
        let a = 20f64.to_radians();
        let corner = |x: f64, y: f64| (x * a.cos() - y * a.sin(), 15.0 + x * a.sin() + y * a.cos());
        let h = nodes(&mut ds, 10, &[corner(-5.0, -3.0), corner(5.0, -3.0), corner(5.0, 3.0), corner(-5.0, 3.0)]);
        let t = ds.make_tags([("building", "house")]);
        let w = ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![h[0], h[1], h[2], h[3], h[0]]);
        ds.finish_load();
        let out = AlignStreet.run(&mut ds, &[Prim::Way(w)], &json!({})).unwrap();
        ds.apply_all(out.command.edits);
        let (p, q) = (xy(&ds, h[0]), xy(&ds, h[1]));
        let angle = (q[1] - p[1]).atan2(q[0] - p[0]).to_degrees();
        assert!(angle.abs() < 0.01, "its long side runs along the street now ({angle}°)");
        let d = |a: usize, b: usize| distance(ds.coord(h[a]), ds.coord(h[b]));
        assert!((d(0, 1) - 10.0).abs() < 0.01 && (d(1, 2) - 6.0).abs() < 0.01, "{} {}", d(0, 1), d(1, 2));
        assert!((d(0, 2) - 136f64.sqrt()).abs() < 0.01, "{}", d(0, 2));
        assert!(AlignStreet.run(&mut ds, &[Prim::Way(w)], &json!({})).is_err(), "already square");
    }
}

mod parts_tests {
    use crate::parts::{CopyFirst, HeightFromParts, MakePart, Relation, RoundPart, SplitParts};
    use crate::{kind, parts_of, Kind};
    use mapache_core::{DataSet, LatLon, Meta, Prim, WayIdx};
    use mapache_tools::Tool;
    use serde_json::json;

    fn building(ds: &mut DataSet, tags: &[(&str, &str)]) -> WayIdx {
        let pts = [(0.0, 0.0), (0.0, 0.0002), (0.0001, 0.0002), (0.0001, 0.0)];
        let n: Vec<_> = pts.iter().enumerate().map(|(i, &(la, lo))| ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(la, lo))).collect();
        let t = ds.make_tags(tags.iter().copied());
        let w = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]]);
        ds.finish_load();
        w
    }

    fn apply(ds: &mut DataSet, out: mapache_tools::Output) -> Option<Vec<Prim>> {
        ds.apply_all(out.command.edits);
        out.select
    }

    #[test]
    fn a_building_split_into_parts_and_a_part_split_again() {
        let mut ds = DataSet::new();
        let b = building(&mut ds, &[("building", "yes"), ("building:levels", "2"), ("name", "Hall")]);
        let sel = [Prim::Way(b)];
        let out = SplitParts.run(&mut ds, &sel, &json!({ "at": [0.00005, 0.00005] })).unwrap();
        assert!(apply(&mut ds, out).is_none(), "the selection stays");
        assert_eq!(ds.way(b).nodes.len(), 7);
        let parts = parts_of(&ds, Prim::Way(b));
        assert_eq!(parts.len(), 2);
        for &p in &parts {
            assert_eq!(ds.tag(Prim::Way(p), "building:levels"), Some("2"));
            assert_eq!(ds.tag(Prim::Way(p), "name"), None);
        }
        let out = SplitParts.run(&mut ds, &sel, &json!({ "at": [0.00005, 0.00015] })).unwrap();
        apply(&mut ds, out);
        assert_eq!(parts_of(&ds, Prim::Way(b)).len(), 3);
        assert_eq!(ds.way(b).nodes.len(), 9, "the outline takes the new nodes on its edges");
        let tall = parts_of(&ds, Prim::Way(b))[0];
        let t = ds.tags_with(Prim::Way(tall), [("height", Some("14"))]);
        let mut c = mapache_core::Command::new("t");
        c.push(mapache_core::Edit::Tags { prim: Prim::Way(tall), tags: t });
        ds.apply_all(c.edits);
        let out = HeightFromParts.run(&mut ds, &sel, &json!({})).unwrap();
        apply(&mut ds, out);
        assert_eq!(ds.tag(Prim::Way(b), "height"), Some("14"));
        assert_eq!(ds.tag(Prim::Way(b), "building:levels"), Some("2"));
    }

    #[test]
    fn a_cut_along_the_long_side() {
        let mut ds = DataSet::new();
        let b = building(&mut ds, &[("building", "yes"), ("building:levels", "2")]);
        let out = SplitParts.run(&mut ds, &[Prim::Way(b)], &json!({ "at": [0.000025, 0.00015], "shift": true })).unwrap();
        apply(&mut ds, out);
        let parts = parts_of(&ds, Prim::Way(b));
        assert_eq!(parts.len(), 2);
        for p in parts {
            let lons: Vec<f64> = ds.way(p).nodes.iter().map(|&n| ds.coord(n).lon()).collect();
            let lats: Vec<f64> = ds.way(p).nodes.iter().map(|&n| ds.coord(n).lat()).collect();
            let span = |v: &[f64]| v.iter().cloned().fold(f64::MIN, f64::max) - v.iter().cloned().fold(f64::MAX, f64::min);
            assert!((span(&lons) - 0.0002).abs() < 1e-7, "each part the whole length");
            assert!(span(&lats) < 0.0001 - 1e-6, "and part of the width");
        }
    }

    #[test]
    fn a_part_of_the_outline_a_round_part_a_relation_and_copied_tags() {
        let mut ds = DataSet::new();
        let b = building(&mut ds, &[("building", "church"), ("building:levels", "3"), ("roof:shape", "gabled")]);
        let sel = vec![Prim::Way(b)];
        let made = { let o = MakePart.run(&mut ds, &sel, &json!({})).unwrap(); apply(&mut ds, o) }.unwrap();
        let Prim::Way(p) = made[0] else { panic!() };
        assert_eq!(ds.way(p).nodes, ds.way(b).nodes);
        assert_eq!((ds.tag(made[0], "building:part"), ds.tag(made[0], "roof:shape")), (Some("yes"), Some("gabled")));
        let tower = { let o = RoundPart.run(&mut ds, &sel, &json!({ "at": [0.00005, 0.00015], "radius": 2.0 })).unwrap(); apply(&mut ds, o) }.unwrap();
        assert_eq!(kind(&ds, tower[0]), Some(Kind::Part));
        assert_eq!(ds.tag(tower[0], "building:levels"), Some("4"));
        let Prim::Way(tw) = tower[0] else { panic!() };
        assert_eq!(ds.way(tw).nodes.len(), 17);
        { let o = CopyFirst.run(&mut ds, &[Prim::Way(b), tower[0]], &json!({})).unwrap(); apply(&mut ds, o) };
        assert_eq!((ds.tag(tower[0], "building:levels"), ds.tag(tower[0], "roof:shape")), (Some("3"), Some("gabled")));
        let rel = { let o = Relation.run(&mut ds, &[Prim::Way(b), made[0]], &json!({})).unwrap(); apply(&mut ds, o) }.unwrap();
        let Prim::Relation(r) = rel[0] else { panic!() };
        assert_eq!(ds.tag(rel[0], "type"), Some("building"));
        let again = { let o = Relation.run(&mut ds, &[Prim::Way(b), tower[0]], &json!({})).unwrap(); apply(&mut ds, o) }.unwrap();
        assert_eq!(again[0], rel[0]);
        let roles: Vec<&str> = ds.relation(r).members.iter().map(|m| ds.str(m.role)).collect();
        assert_eq!(roles, ["outline", "part", "part"]);
    }

    #[test]
    fn a_round_part_measures_its_radius_on_the_ground() {
        let mut ds = DataSet::new();
        let c = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(52.5163, 13.3777));
        ds.finish_load();
        let out = RoundPart.run(&mut ds, &[Prim::Node(c)], &json!({ "radius": 3.0, "sides": 16 })).unwrap();
        let tower = apply(&mut ds, out).unwrap();
        let Prim::Way(tw) = tower[0] else { panic!() };
        let ring = ds.way(tw).nodes.clone();
        assert_eq!(ring.len(), 17);
        for &n in &ring {
            let d = mapache_core::geodesy::distance(ds.coord(c), ds.coord(n));
            assert!((d - 3.0).abs() < 0.01, "{d}");
        }
        let across = |a: usize, b: usize| mapache_core::geodesy::distance(ds.coord(ring[a]), ds.coord(ring[b]));
        assert!((across(0, 8) - 6.0).abs() < 0.01 && (across(4, 12) - 6.0).abs() < 0.01, "{} {}", across(0, 8), across(4, 12));
    }
}

mod relation_tests {
    use crate::{building_of, checks, model, parts_of};
    use mapache_core::{DataSet, LatLon, Member, Meta, Prim, WayIdx};

    fn boxed(ds: &mut DataSet, id: &mut i64, lat: f64, lon: f64, w: f64, h: f64, tags: &[(&str, &str)]) -> WayIdx {
        let pts = [(lat, lon), (lat, lon + w), (lat + h, lon + w), (lat + h, lon)];
        let n: Vec<_> = pts
            .iter()
            .map(|&(la, lo)| {
                *id += 1;
                ds.load_node(Meta { id: *id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(la, lo))
            })
            .collect();
        *id += 1;
        let t = ds.make_tags(tags.iter().copied());
        ds.load_way(Meta { id: *id, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]])
    }

    fn codes(ds: &DataSet, p: Prim) -> Vec<&'static str> {
        let mut out = Vec::new();
        checks::check(ds, p, &mut out);
        out.iter().map(|i| i.code).collect()
    }

    #[test]
    fn a_relation_holds_parts_outside_and_below() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building", "yes"), ("building:levels", "2"), ("building:levels:underground", "1")]);
        let body = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building:part", "yes"), ("building:levels", "2")]);
        let wing = boxed(&mut ds, &mut id, 0.0001, 0.0, 0.0002, 0.00005, &[("building:part", "yes"), ("building:levels", "2"), ("building:min_level", "1")]);
        let cellar = boxed(&mut ds, &mut id, -0.0001, 0.0, 0.0002, 0.0002, &[("building:part", "yes"), ("layer", "-1"), ("building:levels", "2")]);
        let t = ds.make_tags([("type", "building")]);
        let (outline, part) = (ds.intern("outline"), ds.intern("part"));
        let members = vec![Member { prim: Prim::Way(b), role: outline }, Member { prim: Prim::Way(body), role: part }, Member { prim: Prim::Way(wing), role: part }, Member { prim: Prim::Way(cellar), role: part }];
        let r = ds.load_relation(Meta { id: 100, version: 1, ..Default::default() }, t, members);
        ds.finish_load();
        assert_eq!(building_of(&ds, wing), Some(Prim::Way(b)), "outside, but its relation says");
        assert_eq!(parts_of(&ds, Prim::Way(b)).len(), 3);
        assert!(!codes(&ds, Prim::Way(wing)).contains(&"bld_part_outside"));
        assert!(codes(&ds, Prim::Relation(r)).is_empty(), "{:?}", codes(&ds, Prim::Relation(r)));
        let c = LatLon::from_degrees(0.00005, 0.0001);
        let above = model::scene(&ds, c, 100.0, 50);
        assert!(above.tris.iter().all(|t| t.prim != Prim::Way(cellar) && !t.under));
        assert!(above.tris.iter().all(|t| t.p.iter().all(|v| v[2] >= -1e-3)));
        let all = model::scene_with(&ds, c, 100.0, 50, true);
        let copy = model::snapshot(&ds, c, 100.0).scene(c, 100.0, 50, true);
        assert_eq!(copy.tris.len(), all.tris.len());
        assert!(copy.tris.iter().zip(&all.tris).all(|(a, b)| a.prim == b.prim && a.p == b.p));
        let low = |p: Prim| all.tris.iter().filter(|t| t.prim == p && t.under).flat_map(|t| t.p).map(|v| v[2]).fold(0.0f32, f32::min);
        assert!((low(Prim::Way(cellar)) + 6.0).abs() < 1e-3, "{}", low(Prim::Way(cellar)));
        assert!((low(Prim::Way(b)) + 3.0).abs() < 1e-3);
        let high = all.tris.iter().filter(|t| t.under).flat_map(|t| t.p).map(|v| v[2]).fold(f32::MIN, f32::max);
        assert!(high < -0.05, "{high}");
    }

    #[test]
    fn the_3d_view_s_tiles_draw_each_building_once() {
        use mapache_editor::module::Area3d;
        let mut ds = DataSet::new();
        let mut id = 0;
        boxed(&mut ds, &mut id, 0.0, -0.0003, 0.0001, 0.0001, &[("building", "yes"), ("height", "9")]);
        boxed(&mut ds, &mut id, 0.0, 0.0002, 0.0001, 0.0001, &[("building", "yes"), ("height", "9")]);
        boxed(&mut ds, &mut id, 0.0, -0.00005, 0.0001, 0.0001, &[("building", "yes")]);
        ds.finish_load();
        let origin = LatLon::from_degrees(0.0, 0.0);
        let tile = |x0: f64, x1: f64| {
            let area = Area3d { origin, min: [x0, -100.0], max: [x1, 100.0], below: false, far: false, relief: false };
            model::snapshot_in(&ds, &area.bbox(30.0)).mesh(&area, 100)
        };
        let whole = tile(-100.0, 100.0);
        let (w, e) = (tile(-100.0, 0.0), tile(0.0, 100.0));
        assert_eq!(whole.objects, 3);
        assert_eq!(w.objects + e.objects, 3);
        assert_eq!(w.tris.len() + e.tris.len(), whole.tris.len());
        assert!(whole.tris.iter().any(|t| t.guessed) && whole.tris.iter().any(|t| !t.guessed));
    }

    #[test]
    fn a_building_s_parts_in_two_tiles_have_its_whole_footprint() {
        use mapache_editor::module::Area3d;
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = boxed(&mut ds, &mut id, 0.0, -0.0003, 0.0006, 0.0001, &[("building", "yes")]);
        let west = boxed(&mut ds, &mut id, 0.0, -0.0003, 0.0003, 0.0001, &[("building:part", "yes"), ("height", "9")]);
        let east = boxed(&mut ds, &mut id, 0.0, 0.00001, 0.00029, 0.0001, &[("building:part", "yes"), ("height", "20")]);
        ds.finish_load();
        let origin = LatLon::from_degrees(0.0, 0.0);
        let tile = |x0: f64, x1: f64| {
            let area = Area3d { origin, min: [x0, -100.0], max: [x1, 100.0], below: false, far: false, relief: false };
            model::snapshot_in(&ds, &area.bbox(30.0)).mesh(&area, 100)
        };
        let (w, e) = (tile(-100.0, 0.0), tile(0.0, 100.0));
        assert!(w.tris.iter().any(|t| t.prim == Prim::Way(west)) && e.tris.iter().any(|t| t.prim == Prim::Way(east)));
        for (m, part) in [(&w, west), (&e, east)] {
            assert!(m.seat_with.contains(&(Prim::Way(part), Prim::Way(b))));
            let feet = m.feet.iter().find(|f| f.0 == Prim::Way(b)).map(|f| &f.1).expect("the building's footprint");
            let xs = feet.iter().map(|q| q[0]);
            let (lo, hi) = (xs.clone().fold(f32::MAX, f32::min), xs.fold(f32::MIN, f32::max));
            assert!((lo + 33.4).abs() < 0.5 && (hi - 33.4).abs() < 0.5, "{lo} {hi}");
        }
        assert_eq!(w.feet, e.feet);
    }

    #[test]
    fn parts_that_leave_gaps_or_overlap() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building", "yes"), ("building:levels", "2")]);
        boxed(&mut ds, &mut id, 0.0, 0.0, 0.0001, 0.0001, &[("building:part", "yes"), ("building:levels", "2")]);
        boxed(&mut ds, &mut id, 0.00002, 0.00002, 0.00003, 0.00003, &[("building:part", "yes"), ("building:levels", "5")]);
        let empty = ds.make_tags([("type", "building")]);
        let r = ds.load_relation(Meta { id: 100, version: 1, ..Default::default() }, empty, vec![]);
        ds.finish_load();
        let c = codes(&ds, Prim::Way(b));
        assert!(c.contains(&"bld_parts_cover") && c.contains(&"bld_parts_overlap"), "{c:?}");
        assert_eq!(c.iter().filter(|c| **c == "bld_parts_overlap").count(), 1, "once a pair");
        assert_eq!(codes(&ds, Prim::Relation(r)), ["bld_relation", "bld_relation"]);
    }
}

mod review_tests {
    use crate::parts::{HeightFromParts, RoundPart, SplitParts};
    use crate::{building_of, checks, parts_of, tools};
    use mapache_core::{DataSet, LatLon, Member, Meta, Prim, WayIdx};
    use mapache_tools::Tool;
    use serde_json::json;

    fn boxed(ds: &mut DataSet, id: &mut i64, lat: f64, lon: f64, w: f64, h: f64, tags: &[(&str, &str)]) -> WayIdx {
        let pts = [(lat, lon), (lat, lon + w), (lat + h, lon + w), (lat + h, lon)];
        let n: Vec<_> = pts
            .iter()
            .map(|&(la, lo)| {
                *id += 1;
                ds.load_node(Meta { id: *id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(la, lo))
            })
            .collect();
        *id += 1;
        let t = ds.make_tags(tags.iter().copied());
        ds.load_way(Meta { id: *id, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[3], n[0]])
    }

    fn issues(ds: &DataSet, p: Prim) -> Vec<mapache_validator::Issue> {
        let mut out = Vec::new();
        checks::check(ds, p, &mut out);
        out
    }

    fn codes(ds: &DataSet, p: Prim) -> Vec<&'static str> {
        issues(ds, p).iter().map(|i| i.code).collect()
    }

    #[test]
    fn parts_of_a_multipolygon_building_and_of_the_smallest_building() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let outer = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0004, 0.0004, &[]);
        let court = boxed(&mut ds, &mut id, 0.00015, 0.00015, 0.0001, 0.0001, &[]);
        let part = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0004, 0.0001, &[("building:part", "yes"), ("building:levels", "3")]);
        let canopy = boxed(&mut ds, &mut id, 0.001, 0.0, 0.0004, 0.0004, &[("building", "roof"), ("building:levels", "1")]);
        let kiosk = boxed(&mut ds, &mut id, 0.0011, 0.0001, 0.0001, 0.0001, &[("building", "kiosk"), ("building:levels", "1")]);
        let kpart = boxed(&mut ds, &mut id, 0.0011, 0.0001, 0.0001, 0.0001, &[("building:part", "yes"), ("building:levels", "1")]);
        let t = ds.make_tags([("type", "multipolygon"), ("building", "yes")]);
        let (o, i) = (ds.intern("outer"), ds.intern("inner"));
        let mp = ds.load_relation(Meta { id: 100, version: 1, ..Default::default() }, t, vec![Member { prim: Prim::Way(outer), role: o }, Member { prim: Prim::Way(court), role: i }]);
        ds.finish_load();
        assert_eq!(building_of(&ds, part), Some(Prim::Relation(mp)));
        assert!(!codes(&ds, Prim::Way(part)).contains(&"bld_part_outside"));
        assert_eq!(parts_of(&ds, Prim::Relation(mp)), vec![part]);
        assert!(codes(&ds, Prim::Relation(mp)).contains(&"bld_parts_cover"), "a multipolygon's parts are checked too");
        assert_eq!(building_of(&ds, kpart), Some(Prim::Way(kiosk)));
        assert!(parts_of(&ds, Prim::Way(canopy)).is_empty());
    }

    #[test]
    fn height_from_parts_settles_with_a_roof_alone() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building", "yes"), ("height", "10")]);
        boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building:part", "yes"), ("height", "10")]);
        boxed(&mut ds, &mut id, 0.00002, 0.00002, 0.0001, 0.00005, &[("building:part", "roof"), ("roof:shape", "dome"), ("roof:height", "3")]);
        ds.finish_load();
        for _ in 0..3 {
            let out = HeightFromParts.run(&mut ds, &[Prim::Way(b)], &json!({})).unwrap();
            ds.apply_all(out.command.edits);
            assert_eq!(ds.tag(Prim::Way(b), "height"), Some("13"));
        }
    }

    #[test]
    fn checks_without_false_alarms_and_fixes_that_fix_only_what_they_say() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let high = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0001, 0.0001, &[("building", "yes"), ("building:min_level", "10"), ("building:levels", "12"), ("height", "36")]);
        let high2 = boxed(&mut ds, &mut id, 0.0, 0.001, 0.0001, 0.0001, &[("building", "yes"), ("min_height", "30"), ("building:levels", "12"), ("height", "36")]);
        let hall = boxed(&mut ds, &mut id, 0.0, 0.002, 0.0001, 0.0001, &[("building", "yes"), ("building:levels", "1"), ("height", "12")]);
        let tall = boxed(&mut ds, &mut id, 0.0, 0.003, 0.0001, 0.0001, &[("building", "yes"), ("building:levels", "3"), ("height", "40")]);
        let comma = boxed(&mut ds, &mut id, 0.0, 0.004, 0.0001, 0.0001, &[("building", "yes"), ("building:levels", "2,5")]);
        let low = boxed(&mut ds, &mut id, 0.0, 0.005, 0.0001, 0.0001, &[("building", "yes"), ("height", "10")]);
        boxed(&mut ds, &mut id, 0.0, 0.005, 0.0001, 0.0001, &[("building:part", "yes"), ("building:levels", "8")]);
        ds.finish_load();
        for b in [high, high2, hall] {
            assert!(!codes(&ds, Prim::Way(b)).contains(&"bld_height_levels"), "{:?}", issues(&ds, Prim::Way(b)));
        }
        assert!(codes(&ds, Prim::Way(tall)).contains(&"bld_height_levels"));
        let i = issues(&ds, Prim::Way(comma));
        assert!(i.iter().any(|i| i.code == "bld_levels" && i.fix.is_none()), "2,5 doesn't say a number of levels");
        let i = issues(&ds, Prim::Way(low));
        let fix = i.iter().find(|i| i.code == "bld_lower_than_parts").and_then(|i| i.fix.as_ref()).unwrap();
        assert_eq!(fix.params["ids"], json!([ds.osm_id(Prim::Way(low)).to_string()]), "on the building, not its part");
        let out = tools::SetBuilding.run(&mut ds, &[Prim::Way(hall)], &json!({ "key": "height", "value": 9 })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.tag(Prim::Way(hall), "height"), Some("9"));
        assert_eq!(tools::normalize("roof:shape", "Gabled"), Ok("gabled".into()));
    }

    #[test]
    fn parts_tools_keep_the_building_whole() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building", "yes"), ("building:levels", "2")]);
        ds.finish_load();
        let out = RoundPart.run(&mut ds, &[Prim::Way(b)], &json!({ "radius": 2.0 })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(parts_of(&ds, Prim::Way(b)).len(), 2);
        assert!(!codes(&ds, Prim::Way(b)).contains(&"bld_parts_cover"));
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building", "yes")]);
        boxed(&mut ds, &mut id, 0.0, 0.0, 0.0001, 0.0001, &[("building:part", "yes")]);
        ds.finish_load();
        assert!(SplitParts.run(&mut ds, &[Prim::Way(b)], &json!({ "at": [0.00005, 0.00015] })).is_err());
    }

    #[test]
    fn a_split_part_stays_in_its_relation() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = boxed(&mut ds, &mut id, 0.0, 0.0, 0.0002, 0.0001, &[("building", "yes")]);
        let wing = boxed(&mut ds, &mut id, 0.0001, 0.0, 0.0002, 0.00005, &[("building:part", "yes"), ("name", "Wing"), ("building:min_level", "1"), ("building:levels", "3")]);
        let t = ds.make_tags([("type", "building")]);
        let (o, p) = (ds.intern("outline"), ds.intern("part"));
        let r = ds.load_relation(Meta { id: 100, version: 1, ..Default::default() }, t, vec![Member { prim: Prim::Way(b), role: o }, Member { prim: Prim::Way(wing), role: p }]);
        ds.finish_load();
        let out = SplitParts.run(&mut ds, &[Prim::Way(wing)], &json!({ "at": [0.000125, 0.00005] })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.relation(r).members.len(), 3);
        let new = ds.relation(r).members[2].prim;
        assert_eq!((ds.tag(new, "name"), ds.tag(new, "building:levels")), (None, Some("3")));
        assert_eq!(parts_of(&ds, Prim::Way(b)).len(), 2);
    }
}

mod model_review_tests {
    use crate::model::{self, Shape, Tri};
    use mapache_core::{DataSet, LatLon, Meta, Prim, WayIdx};

    fn shape(roof: &str) -> Shape {
        Shape { base: 0.0, eaves: 6.0, top: 9.0, roof: roof.into(), wall: [200; 3], roof_color: [150; 3], ..Default::default() }
    }

    fn build(ring: &[[f64; 2]], s: &Shape) -> Vec<Tri> {
        let mut out = Vec::new();
        model::solid(ring, &[], &[], s, Prim::Way(WayIdx(0)), &mut out, &mut Vec::new());
        out
    }

    use mapache_core::plane::ring_contains as point_in;

    const U: [[f64; 2]; 8] = [[0.0, 0.0], [30.0, 0.0], [30.0, 20.0], [20.0, 20.0], [20.0, 5.0], [10.0, 5.0], [10.0, 20.0], [0.0, 20.0]];

    #[test]
    fn every_roof_over_a_u_stays_over_it() {
        for &roof in crate::ROOF_SHAPES {
            for across in [false, true] {
                let t = build(&U, &Shape { across, ..shape(roof) });
                let mut area = 0.0;
                for t in t.iter().filter(|t| t.roof) {
                    let p = t.p.map(|v| [v[0] as f64, v[1] as f64]);
                    let a = ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])) / 2.0;
                    let mid = [(p[0][0] + p[1][0] + p[2][0]) / 3.0, (p[0][1] + p[1][1] + p[2][1]) / 3.0];
                    if roof != "onion" {
                        assert!(a > -1e-6, "{roof} across={across}: a roof face turned down {:?}", t.p);
                        assert!(a.abs() < 1e-9 || point_in(&U, mid), "{roof} across={across}: a roof over the notch {:?}", t.p);
                    }
                    area += a.abs();
                }
                if roof != "onion" {
                    assert!((area - 450.0).abs() < 0.5, "{roof} across={across}: roof {area} m², the outline 450");
                }
            }
        }
    }

    fn way(ds: &mut DataSet, id: &mut i64, pts: &[[f64; 2]], tags: &[(&str, &str)]) -> WayIdx {
        let n: Vec<_> = pts
            .iter()
            .map(|p| {
                *id += 1;
                ds.load_node(Meta { id: *id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(p[1] / 111_320.0, p[0] / 111_320.0))
            })
            .collect();
        let mut nodes = n.clone();
        nodes.push(n[0]);
        *id += 1;
        let t = ds.make_tags(tags.iter().copied());
        ds.load_way(Meta { id: *id, version: 1, ..Default::default() }, t, nodes)
    }

    fn sq(h: f64) -> Vec<[f64; 2]> {
        vec![[-h, -h], [h, -h], [h, h], [-h, h]]
    }

    #[test]
    fn heights_the_review_found_wrong() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let dome = way(&mut ds, &mut id, &sq(10.0), &[("building", "yes"), ("building:levels", "1"), ("roof:shape", "dome")]);
        let hall = way(&mut ds, &mut id, &[[100.0, 0.0], [120.0, 0.0], [120.0, 20.0], [100.0, 20.0]], &[("building", "yes"), ("building:levels", "2")]);
        let canopy = way(&mut ds, &mut id, &[[105.0, 5.0], [115.0, 5.0], [115.0, 15.0], [105.0, 15.0]], &[("building:part", "roof"), ("roof:shape", "gabled"), ("height", "9")]);
        ds.finish_load();
        let d = model::shape_of(&ds, Prim::Way(dome));
        assert!((d.eaves - 3.0).abs() < 1e-6, "{d:?}");
        let c = model::placed(&ds, Prim::Way(canopy));
        assert_eq!((c.base, c.top), (6.0, 9.0));
        let _ = hall;
        let s = Shape { base: 7.0, eaves: 15.0, top: 15.0, roof: "flat".into(), levels: Some(5), ..Default::default() };
        let mut edges = Vec::new();
        model::solid(&sq(5.0), &[], &[], &s, Prim::Way(WayIdx(0)), &mut Vec::new(), &mut edges);
        let mut floors: Vec<i32> = edges.iter().filter(|e| e.floor).map(|e| e.a[2].round() as i32).collect();
        floors.sort();
        floors.dedup();
        assert_eq!(floors, [9, 12]);
    }

    #[test]
    fn one_basement_under_a_building_and_its_part() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = way(&mut ds, &mut id, &sq(10.0), &[("building", "yes"), ("building:levels", "2"), ("building:levels:underground", "1")]);
        let part = way(&mut ds, &mut id, &sq(10.0), &[("building:part", "yes"), ("building:levels", "2"), ("building:levels:underground", "1")]);
        ds.finish_load();
        let scene = model::scene_with(&ds, LatLon::from_degrees(0.0, 0.0), 100.0, 50, true);
        let under = |p: Prim| scene.tris.iter().any(|t| t.under && t.prim == p);
        assert!(under(Prim::Way(part)) && !under(Prim::Way(b)));
    }

    #[test]
    fn a_tower_along_the_same_facade_keeps_it() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let n: Vec<_> = [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0], [14.0, 0.0], [14.0, 10.0]]
            .iter()
            .map(|p: &[f64; 2]| {
                id += 1;
                ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(p[1] / 111_320.0, p[0] / 111_320.0))
            })
            .collect();
        let tags = ds.make_tags([("building", "yes"), ("building:levels", "3")]);
        ds.load_way(Meta { id: 50, version: 1, ..Default::default() }, tags, vec![n[0], n[4], n[1], n[2], n[5], n[3], n[0]]);
        let tags = ds.make_tags([("building:part", "yes"), ("building:levels", "3")]);
        let main = ds.load_way(Meta { id: 51, version: 1, ..Default::default() }, tags, vec![n[0], n[4], n[1], n[2], n[5], n[3], n[0]]);
        let tags = ds.make_tags([("building:part", "yes"), ("building:levels", "10")]);
        let tower = ds.load_way(Meta { id: 52, version: 1, ..Default::default() }, tags, vec![n[4], n[1], n[2], n[5], n[4]]);
        ds.finish_load();
        let scene = model::scene(&ds, LatLon::from_degrees(5.0 / 111_320.0, 10.0 / 111_320.0), 100.0, 50);
        let low = scene.tris.iter().filter(|t| !t.roof && t.p.iter().all(|v| (v[0] - 10.0).abs() < 0.05)).flat_map(|t| t.p).map(|v| v[2]).fold(f32::MAX, f32::min);
        assert!(low < 0.01, "the facade starts at {low}");
        let _ = (main, tower);
    }

    #[test]
    fn noise_and_big_outlines_stay_cheap() {
        let ring = [[-5.0, -3.0], [0.0, -2.99], [5.0, -3.0], [5.0, 3.0], [-5.0, 3.0]];
        assert!(build(&ring, &shape("hipped")).len() < 60);
        let mut comb = vec![[0.0, 0.0]];
        for i in 0..50 {
            let x = i as f64 * 4.0;
            comb.extend([[x + 2.0, 0.0], [x + 2.0, 10.0], [x + 4.0, 10.0], [x + 4.0, 0.0]]);
        }
        comb.extend([[200.0, -5.0], [0.0, -5.0]]);
        let t0 = std::time::Instant::now();
        let t = build(&comb, &shape("hipped"));
        assert!(t0.elapsed().as_secs_f64() < 3.0 && t.len() < 60_000, "{} triangles in {:?}", t.len(), t0.elapsed());
        let outer = vec![[0.0, 0.0], [300.0, 0.0], [300.0, 100.0], [0.0, 100.0]];
        let holes: Vec<Vec<[f64; 2]>> = (0..150).map(|k| {
            let (x, y) = (5.0 + (k % 30) as f64 * 10.0, 5.0 + (k / 30) as f64 * 19.0);
            vec![[x, y], [x, y + 4.0], [x + 4.0, y + 4.0], [x + 4.0, y]]
        }).collect();
        let t0 = std::time::Instant::now();
        let mut out = Vec::new();
        model::solid(&outer, &holes, &[], &shape("flat"), Prim::Way(WayIdx(0)), &mut out, &mut Vec::new());
        assert!(t0.elapsed().as_secs_f64() < 0.5, "{:?}", t0.elapsed());
        let roof: f64 = out.iter().filter(|t| t.roof).map(|t| {
            let p = t.p.map(|v| [v[0] as f64, v[1] as f64]);
            ((p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1])).abs() / 2.0
        }).sum();
        assert!((roof - (30_000.0 - 150.0 * 16.0)).abs() < 1.0, "{roof}");
    }
}

mod more_parts_tests {
    use crate::parts::{FillParts, MergeParts, PasteTags, SplitAlong, SplitParts};
    use crate::{checks, kind, parts_of, Kind};
    use mapache_core::{DataSet, LatLon, Meta, NodeIdx, Prim, WayIdx};
    use mapache_tools::Tool;
    use serde_json::json;

    fn node(ds: &mut DataSet, id: &mut i64, lat: f64, lon: f64) -> NodeIdx {
        *id += 1;
        ds.load_node(Meta { id: *id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon))
    }

    fn way(ds: &mut DataSet, id: &mut i64, nodes: Vec<NodeIdx>, tags: &[(&str, &str)]) -> WayIdx {
        *id += 1;
        let t = ds.make_tags(tags.iter().copied());
        ds.load_way(Meta { id: *id, version: 1, ..Default::default() }, t, nodes)
    }

    fn apply(ds: &mut DataSet, out: mapache_tools::Output) -> Option<Vec<Prim>> {
        ds.apply_all(out.command.edits);
        out.select
    }

    fn hall(ds: &mut DataSet, id: &mut i64) -> WayIdx {
        let n: Vec<_> = [(0.0, 0.0), (0.0, 0.0002), (0.0001, 0.0002), (0.0001, 0.0)].iter().map(|&(a, o)| node(ds, id, a, o)).collect();
        way(ds, id, vec![n[0], n[1], n[2], n[3], n[0]], &[("building", "yes"), ("building:levels", "2")])
    }

    #[test]
    fn split_along_a_drawn_line_then_merge_back() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = hall(&mut ds, &mut id);
        let l: Vec<_> = [(-0.00002, 0.00005), (0.00005, 0.00008), (0.00012, 0.00006)].iter().map(|&(a, o)| node(&mut ds, &mut id, a, o)).collect();
        let line = way(&mut ds, &mut id, l.clone(), &[]);
        ds.finish_load();
        let out = SplitAlong.run(&mut ds, &[Prim::Way(line)], &json!({})).unwrap();
        apply(&mut ds, out);
        let parts = parts_of(&ds, Prim::Way(b));
        assert_eq!(parts.len(), 2);
        assert!(!ds.is_live(Prim::Way(line)), "the line goes");
        assert!(!ds.is_live(Prim::Node(l[0])) && !ds.is_live(Prim::Node(l[2])), "its ends outside go");
        assert!(ds.is_live(Prim::Node(l[1])) && parts.iter().all(|&p| ds.way(p).nodes.contains(&l[1])), "its bend is the cut's");
        assert_eq!(ds.way(b).nodes.len(), 7, "the outline takes the two crossings");
        let sel: Vec<Prim> = parts.iter().map(|&p| Prim::Way(p)).collect();
        let out = MergeParts.run(&mut ds, &sel, &json!({})).unwrap();
        apply(&mut ds, out);
        let parts = parts_of(&ds, Prim::Way(b));
        assert_eq!(parts.len(), 1);
        assert_eq!(ds.way(parts[0]).nodes.len(), 7, "around the outline, the cut gone");
        assert!(!ds.is_live(Prim::Node(l[1])), "the cut's inner node goes");
    }

    #[test]
    fn split_along_leaves_out_what_the_line_does_not_reach() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = hall(&mut ds, &mut id);
        let n: Vec<_> = [(0.01, 0.01), (0.01, 0.0105), (0.0105, 0.0105), (0.0105, 0.01)].iter().map(|&(a, o)| node(&mut ds, &mut id, a, o)).collect();
        let far = way(&mut ds, &mut id, vec![n[0], n[1], n[2], n[3], n[0]], &[("building", "yes")]);
        let l: Vec<_> = [(-0.00002, 0.00005), (0.00012, 0.00006)].iter().map(|&(a, o)| node(&mut ds, &mut id, a, o)).collect();
        let line = way(&mut ds, &mut id, l, &[]);
        ds.finish_load();
        assert!(SplitAlong.check(&ds, &[Prim::Way(line), Prim::Way(far)]).is_err());
        let sel = [Prim::Way(far), Prim::Way(line), Prim::Way(b)];
        let out = SplitAlong.run(&mut ds, &sel, &json!({})).unwrap();
        apply(&mut ds, out);
        assert_eq!(parts_of(&ds, Prim::Way(b)).len(), 2);
        assert!(parts_of(&ds, Prim::Way(far)).is_empty());
    }

    #[test]
    fn what_parts_leave_becomes_a_part() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = hall(&mut ds, &mut id);
        ds.finish_load();
        let out = SplitParts.run(&mut ds, &[Prim::Way(b)], &json!({ "at": [0.00005, 0.00015] })).unwrap();
        apply(&mut ds, out);
        let parts = parts_of(&ds, Prim::Way(b));
        let east = *parts.iter().max_by(|&&x, &&y| ds.coord(ds.way(x).nodes[0]).lon().total_cmp(&ds.coord(ds.way(y).nodes[0]).lon())).unwrap();
        let e = ds.delete_edit(Prim::Way(east));
        ds.apply_all(vec![e]);
        let mut issues = Vec::new();
        checks::check(&ds, Prim::Way(b), &mut issues);
        let cover = issues.iter().find(|i| i.code == "bld_parts_cover").unwrap();
        assert_eq!(cover.fix.as_ref().unwrap().action, "tool.building_fill_parts");
        let out = FillParts.run(&mut ds, &[Prim::Way(b)], &json!({})).unwrap();
        let made = apply(&mut ds, out).unwrap();
        assert_eq!(made.len(), 1);
        assert_eq!(kind(&ds, made[0]), Some(Kind::Part));
        assert_eq!(ds.tag(made[0], "building:levels"), Some("2"));
        assert!(FillParts.check(&ds, &[Prim::Way(b)]).is_err(), "covered now");
        let mut ds = DataSet::new();
        let mut id = 0;
        let b = hall(&mut ds, &mut id);
        let n: Vec<_> = [(0.00001, 0.00001), (0.00001, 0.00005), (0.00005, 0.00005)].iter().map(|&(a, o)| node(&mut ds, &mut id, a, o)).collect();
        way(&mut ds, &mut id, vec![n[0], n[1], n[2], n[0]], &[("building:part", "yes")]);
        ds.finish_load();
        assert!(FillParts.check(&ds, &[Prim::Way(b)]).is_err());
    }

    #[test]
    fn paste_3d_tags_by_clicking() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let a = hall(&mut ds, &mut id);
        let n: Vec<_> = [(0.001, 0.0), (0.001, 0.0002), (0.0011, 0.0002), (0.0011, 0.0)].iter().map(|&(x, o)| node(&mut ds, &mut id, x, o)).collect();
        let b = way(&mut ds, &mut id, vec![n[0], n[1], n[2], n[3], n[0]], &[("building", "yes"), ("roof:shape", "flat")]);
        ds.finish_load();
        let out = PasteTags.run(&mut ds, &[Prim::Way(a)], &json!({ "at": [0.00105, 0.0001] })).unwrap();
        assert!(apply(&mut ds, out).is_none(), "the selection stays");
        assert_eq!((ds.tag(Prim::Way(b), "building:levels"), ds.tag(Prim::Way(b), "roof:shape")), (Some("2"), None));
        assert!(PasteTags.run(&mut ds, &[Prim::Way(a)], &json!({ "at": [0.01, 0.01] })).is_err(), "nothing there");
    }

    #[test]
    fn a_roof_that_doesnt_suit_the_outline() {
        let mut ds = DataSet::new();
        let mut id = 0;
        let ring: Vec<_> = (0..16).map(|i| {
            let a = std::f64::consts::TAU * i as f64 / 16.0;
            node(&mut ds, &mut id, 0.00005 * a.sin(), 0.00005 * a.cos())
        }).collect();
        let mut nodes = ring.clone();
        nodes.push(ring[0]);
        let tower = way(&mut ds, &mut id, nodes, &[("building", "yes"), ("roof:shape", "gabled")]);
        let n: Vec<_> = [(0.001, 0.0), (0.001, 0.0005), (0.00105, 0.0005), (0.00105, 0.0)].iter().map(|&(a, o)| node(&mut ds, &mut id, a, o)).collect();
        let long = way(&mut ds, &mut id, vec![n[0], n[1], n[2], n[3], n[0]], &[("building", "yes"), ("roof:shape", "dome")]);
        let n: Vec<_> = [(0.002, 0.0), (0.002, 0.0001), (0.0021, 0.0001), (0.0021, 0.0)].iter().map(|&(a, o)| node(&mut ds, &mut id, a, o)).collect();
        let fine = way(&mut ds, &mut id, vec![n[0], n[1], n[2], n[3], n[0]], &[("building", "yes"), ("roof:shape", "gabled")]);
        ds.finish_load();
        let codes = |p| {
            let mut out = Vec::new();
            checks::check(&ds, Prim::Way(p), &mut out);
            out.iter().map(|i| i.code).collect::<Vec<_>>()
        };
        assert!(codes(tower).contains(&"bld_roof_footprint"));
        assert!(codes(long).contains(&"bld_roof_footprint"));
        assert!(!codes(fine).contains(&"bld_roof_footprint"));
    }
}
