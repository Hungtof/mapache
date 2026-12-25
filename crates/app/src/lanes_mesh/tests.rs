use super::*;
use mapache_render::LaneVert;

fn bike_paint_across(main_eastward: bool) -> bool {
    use mapache_core::{LatLon, Meta};
    let mut ds = DataSet::new();
    let node = |ds: &mut DataSet, id: i64, lat: f64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
    let (w, n, e, north) = (node(&mut ds, 1, 0.0, -0.001), node(&mut ds, 2, 0.0, 0.0), node(&mut ds, 3, 0.0, 0.001), node(&mut ds, 4, 0.0008, 0.0));
    let t = ds.make_tags([("highway", "secondary"), ("oneway", "yes"), ("lanes", "2"), ("cycleway:right", "track")]);
    let main = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, if main_eastward { vec![w, n, e] } else { vec![e, n, w] });
    let t = ds.make_tags([("highway", "residential"), ("oneway", "yes"), ("lanes", "1"), ("cycleway:right", "lane")]);
    let side = ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, t, vec![north, n]);
    ds.finish_load();
    let road = |w: WayIdx| {
        let l = mapache_mod_lanes::tags::read(&ds, w);
        let m = mapache_mod_lanes::lane_width(&ds, w, l.total());
        RoadIn { way: w, lanes: Some((l, m, 1.0)) }
    };
    let memo = std::cell::RefCell::new(Memo::default());
    let built = build(&Input { ds: &ds, origin: ds.coord(n).project(), roads: vec![road(main), road(side)], picked: None, zebras: false, look: Look::default(), own: None, memo: &memo });
    let at = [-1.55f32, -1.0];
    let inside = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
        let side = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]) * (at[1] - p[1]) - (q[1] - p[1]) * (at[0] - p[0]);
        let (x, y, z) = (side(a, b), side(b, c), side(c, a));
        (x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)
    };
    let m = &built.mesh;
    m.groups.iter().filter(|g| g.1 == COLOUR).any(|&(_, _, start, count)| {
        m.idx[start as usize..(start + count) as usize].chunks(3).any(|t| inside(m.verts[t[0] as usize].p, m.verts[t[1] as usize].p, m.verts[t[2] as usize].p))
    })
}

#[test]
fn a_side_roads_bike_lane_does_not_speculatively_cross_main_road() {
    assert!(!bike_paint_across(true));
    assert!(!bike_paint_across(false));
}

#[test]
fn bus_lanes_go_on_only_as_driven_the_same_way() {
    let north = [(4.5, 7.5, 1i8)];
    let south_as_north = [((-10.0, -7.0), -1i8, (-10.0, -7.0))];
    assert!(pair_across(&north, &south_as_north, 0.0).is_empty(), "not one lane crossing the road");
    let south_as_north = [((4.5, 7.5), 1i8, (4.5, 7.5))];
    assert_eq!(pair_across(&north, &south_as_north, 0.0), vec![((4.5, 7.5), (4.5, 7.5))]);
    let turned = [((4.5, 7.5), 1i8, (-7.5, -4.5))];
    assert_eq!(pair_across(&north, &turned, 0.0), vec![((4.5, 7.5), (-7.5, -4.5))]);
    let bikes = [(-8.0, -6.5, -1i8), (6.5, 8.0, 1)];
    let next = [((-8.5, -7.0), -1i8, (-8.5, -7.0)), ((7.0, 8.5), 1, (7.0, 8.5))];
    assert_eq!(pair_across(&bikes, &next, 0.0).len(), 2);
    assert!(pair_across(&bikes[1..], &next[..1], 0.0).is_empty());
}

#[test]
fn lanes_into_a_junction_as_driven() {
    let strips = vec![Strip::Lane("backward", 1), Strip::Lane("backward", 0), Strip::Lane("forward", 0), Strip::Lane("forward", 1)];
    let layout = (strips, vec![-6.0, -3.0, 0.0, 3.0, 6.0]);
    let ins = lanes_at(&layout, ArmRef { r: 0, k: 5, dir: -1 }, true);
    assert_eq!(ins, vec![("forward", 0, 0.0, 3.0), ("forward", 1, 3.0, 6.0)]);
    let ins = lanes_at(&layout, ArmRef { r: 0, k: 0, dir: 1 }, true);
    assert_eq!(ins, vec![("backward", 0, 0.0, -3.0), ("backward", 1, -3.0, -6.0)]);
}

#[test]
fn a_turning_lanes_arrows_along_it() {
    assert_eq!(arrow_places(200.0, 10.0, 50.0, &[]), vec![200.0, 152.5, 105.0, 57.5, 10.0]);
    assert_eq!(arrow_places(10.0, 200.0, 50.0, &[]), vec![10.0, 57.5, 105.0, 152.5, 200.0]);
    assert_eq!(arrow_places(100.0, 80.0, 50.0, &[]), vec![100.0]);
    assert_eq!(arrow_places(200.0, 10.0, 50.0, &[(100.0, 110.0), (195.0, 205.0)]), vec![200.0, 152.5, 57.5, 10.0]);
}

fn one_way_road(more: &[(&str, &str)], look: Look) -> (LaneMesh, f32) {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, deg(-100.0)));
    let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, deg(100.0)));
    let mut tags = vec![("highway", "secondary"), ("oneway", "yes"), ("lanes", "2")];
    tags.extend_from_slice(more);
    let t = ds.make_tags(tags);
    let w = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
    ds.finish_load();
    let l = mapache_mod_lanes::tags::read(&ds, w);
    let m = mapache_mod_lanes::lane_width(&ds, w, l.total());
    let memo = std::cell::RefCell::new(Memo::default());
    let built = build(&Input { ds: &ds, origin: ds.coord(a).project(), roads: vec![RoadIn { way: w, lanes: Some((l, m, 1.0)) }], picked: None, zebras: false, look, own: None, memo: &memo });
    (built.mesh, m)
}

#[test]
fn bus_and_bike_lanes_in_the_colours_set() {
    let has = |mesh: &LaneMesh, c: Color32| mesh.verts.iter().any(|v| v.color == rgba(c, 1.0));
    let blue = Color32::from_rgb(30, 90, 200);
    let tags = [("bus:lanes", "|designated"), ("cycleway:right", "lane")];
    let (usual, _) = one_way_road(&tags, Look::default());
    assert!(has(&usual, on_asphalt(lanes_ui::BUS_RED, 0.75)) && has(&usual, on_asphalt(lanes_ui::BIKE_GREEN, 0.85)));
    let (set, _) = one_way_road(&tags, Look { bus: blue, bike: Color32::from_rgb(200, 40, 30), ..Look::default() });
    assert!(has(&set, on_asphalt(blue, 0.75)) && has(&set, on_asphalt(Color32::from_rgb(200, 40, 30), 0.85)));
    assert!(!has(&set, on_asphalt(lanes_ui::BUS_RED, 0.75)), "not the usual red too");
}

fn path_across_a_road(path: &[(&str, &str)], which: &[i64]) -> LaneMesh {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let signals = ds.make_tags([("highway", "crossing"), ("crossing", "traffic_signals"), ("crossing:markings", "dots")]);
    let mut node = |id: i64, x: f64, y: f64| {
        let t = if id == 3 { signals.clone() } else { Default::default() };
        ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(deg(y), deg(x)))
    };
    let (a, b, j, s, n) = (node(1, -60.0, 0.0), node(2, 60.0, 0.0), node(3, 0.0, 0.0), node(4, 0.0, -40.0), node(5, 0.0, 40.0));
    let road = ds.make_tags([("highway", "secondary"), ("lanes", "2")]);
    ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, road, vec![a, j, b]);
    for (id, nodes) in [(101, vec![s, j]), (102, vec![j, n])] {
        let t = ds.make_tags(path.iter().copied().chain([("highway", "cycleway")]));
        ds.load_way(Meta { id, version: 1, ..Default::default() }, t, nodes);
    }
    ds.finish_load();
    let roads = which
        .iter()
        .map(|&id| ds.find_way(id).unwrap())
        .filter(|&w| mapache_mod_lanes::is_drawn(&ds, w))
        .map(|w| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
            RoadIn { way: w, lanes: Some((l, m, 1.0)) }
        })
        .collect();
    let memo = std::cell::RefCell::new(Memo::default());
    build(&Input { ds: &ds, origin: ds.coord(ds.find_node(3).unwrap()).project(), roads, picked: None, zebras: true, look: Look::default(), own: None, memo: &memo }).mesh
}

fn drawn_in(mesh: &LaneMesh, passes: std::ops::Range<u8>) -> Vec<([f32; 2], [u8; 4])> {
    mesh.groups.iter().filter(|g| passes.contains(&g.1)).flat_map(|&(_, _, start, count)| mesh.idx[start as usize..(start + count) as usize].iter().map(|&i| (mesh.verts[i as usize].p, mesh.verts[i as usize].color))).collect()
}

#[test]
fn a_cycle_paths_lanes_go_under_the_road_they_cross() {
    let both = path_across_a_road(&[("lanes", "2")], &[100, 101, 102]);
    let (path, road) = (drawn_in(&both, 0..PASSES), drawn_in(&both, PASSES..2 * PASSES));
    let half = path.iter().map(|v| v.0[0].abs()).fold(0.0, f32::max);
    assert!((half - 1.5).abs() < 0.05, "{half}");
    assert!(path.iter().any(|v| v.1 == rgba(on_asphalt(lanes_ui::BIKE_GREEN, 0.85), 1.0)));
    assert!(!both.groups.iter().any(|g| g.1 == TOP - PASSES));
    assert_eq!(road, drawn_in(&path_across_a_road(&[("lanes", "2")], &[100]), PASSES..2 * PASSES));
    assert!(!road.is_empty());
    assert!(drawn_in(&path_across_a_road(&[], &[100, 101, 102]), 0..PASSES).is_empty());
}

#[test]
fn a_cycle_paths_middle_is_dashed_unless_it_says() {
    let covers = |tags: &[(&str, &str)]| drawn_in(&path_across_a_road(tags, &[101]), MARK - PASSES..MARK - PASSES + 1).iter().any(|v| v.0[0].abs() < 0.2 && !(-32.0..-12.0).contains(&v.0[1]));
    assert!(covers(&[("lanes", "2")]));
    assert!(!covers(&[("lanes", "2"), ("lane_markings", "no")]) && !covers(&[("lanes", "2"), ("divider", "no")]));
    let marks = drawn_in(&path_across_a_road(&[("lanes", "2"), ("lane_markings", "no")], &[101]), MARK - PASSES..MARK - PASSES + 1);
    assert!(!marks.is_empty() && marks.iter().all(|v| v.0[1] < -3.5));
    let one = path_across_a_road(&[("lanes", "1"), ("oneway", "no")], &[101]);
    assert!(drawn_in(&one, COLOUR - PASSES..COLOUR - PASSES + 1).iter().any(|v| v.1 == rgba(on_asphalt(lanes_ui::BIKE_GREEN, 0.85), 1.0)));
}

fn arrows_in_lanes(turns: Option<&str>, look: Look) -> [usize; 2] {
    let (mesh, m) = one_way_road(&turns.map(|t| vec![("turn:lanes", t)]).unwrap_or_default(), look);
    let half = m;
    [half / 2.0, -half / 2.0].map(|y| {
        let mut xs: Vec<f32> = mesh
            .groups
            .iter()
            .filter(|g| g.1 == MARK)
            .flat_map(|&(_, _, start, count)| mesh.idx[start as usize..(start + count) as usize].chunks(3).map(|t| t.iter().map(|&i| mesh.verts[i as usize].p).fold([0.0, 0.0], |c, p| [c[0] + p[0] / 3.0, c[1] + p[1] / 3.0])).collect::<Vec<_>>())
            .filter(|c| (c[1] - y).abs() < 0.5)
            .map(|c| c[0])
            .collect();
        xs.sort_by(f32::total_cmp);
        xs.windows(2).filter(|p| p[1] - p[0] > 3.0).count() + usize::from(!xs.is_empty())
    })
}

#[test]
fn only_a_lane_that_turns_repeats_its_arrow() {
    let usual = Look::default();
    assert_eq!(arrows_in_lanes(Some("left|through"), usual), [5, 1]);
    assert_eq!(arrows_in_lanes(Some("through|through;right"), usual), [1, 5]);
    assert_eq!(arrows_in_lanes(None, usual), [0, 0]);
    assert_eq!(arrows_in_lanes(Some("left|through"), Look { repeat_arrows: false, ..usual }), [1, 1]);
    assert_eq!(arrows_in_lanes(Some("left|through"), Look { arrow_every: 100, ..usual }), [3, 1]);
}

fn stop_lines_with(sign: &[(&str, &str)], junction_tags: &[(&str, &str)], look: Look) -> impl Fn(f32, f32) -> bool {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let mut id = 0;
    let mut node = |ds: &mut DataSet, x: f64, y: f64, tags: &[(&str, &str)]| {
        id += 1;
        let t = ds.make_tags(tags.iter().copied());
        ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(deg(y), deg(x)))
    };
    let a = node(&mut ds, -60.0, 0.0, &[]);
    let at = node(&mut ds, -15.0, 0.0, sign);
    let j = node(&mut ds, 0.0, 0.0, junction_tags);
    let (n, s) = (node(&mut ds, 0.0, 50.0, &[]), node(&mut ds, 0.0, -50.0, &[]));
    let t = ds.make_tags([("highway", "residential"), ("lanes", "2")]);
    let street = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, at, j]);
    let t = ds.make_tags([("highway", "secondary"), ("lanes", "2")]);
    let cross = ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![n, j, s]);
    ds.finish_load();
    let road = |w: WayIdx| {
        let l = mapache_mod_lanes::tags::read(&ds, w);
        let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
        RoadIn { way: w, lanes: Some((l, m, 1.0)) }
    };
    let memo = std::cell::RefCell::new(Memo::default());
    let built = build(&Input { ds: &ds, origin: ds.coord(j).project(), roads: vec![road(street), road(cross)], picked: None, zebras: false, look, own: None, memo: &memo });
    let m = built.mesh;
    move |x: f32, y: f32| {
        let inside = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| {
            let side = |p: [f32; 2], q: [f32; 2]| (q[0] - p[0]) * (y - p[1]) - (q[1] - p[1]) * (x - p[0]);
            let (u, v, w) = (side(a, b), side(b, c), side(c, a));
            (u >= 0.0 && v >= 0.0 && w >= 0.0) || (u <= 0.0 && v <= 0.0 && w <= 0.0)
        };
        m.groups.iter().filter(|g| g.1 == TOP).any(|&(_, _, start, count)| m.idx[start as usize..(start + count) as usize].chunks(3).any(|t| inside(m.verts[t[0] as usize].p, m.verts[t[1] as usize].p, m.verts[t[2] as usize].p)))
    }
}

#[test]
fn a_stop_line_at_a_sign_along_the_road() {
    let near_junction = |covers: &dyn Fn(f32, f32) -> bool| (-240..=-40).any(|i| covers(i as f32 * 0.05, -1.5));
    let uncontrolled = stop_lines_with(&[], &[], Look::default());
    assert!(!near_junction(&uncontrolled), "no line at the junction without a tag for it");
    assert!(!uncontrolled(-15.0, -1.5));
    let j_stop = &[("highway", "stop")];
    let covers = stop_lines_with(&[], j_stop, Look::default());
    assert!(near_junction(&covers), "a line at a junction with a stop tagged");
    assert!(!covers(-15.0, -1.5));
    let covers = stop_lines_with(&[("highway", "stop"), ("direction", "forward")], j_stop, Look::default());
    assert!(covers(-15.0, -1.5) && !covers(-15.0, 1.5));
    assert!(!near_junction(&covers), "no second line at the junction");
    let covers = stop_lines_with(&[("highway", "traffic_signals")], j_stop, Look::default());
    assert!(covers(-15.0, -1.5) && !covers(-15.0, 1.5));
    assert!(!near_junction(&covers));
    let covers = stop_lines_with(&[("highway", "give_way"), ("direction", "backward")], j_stop, Look::default());
    assert!(covers(-15.0, 1.5) && !covers(-15.0, -1.5));
    assert!(near_junction(&covers));
    let covers = stop_lines_with(&[("highway", "stop"), ("direction", "forward")], j_stop, Look { sign_lines: false, ..Look::default() });
    assert!(!covers(-15.0, -1.5) && near_junction(&covers));
}

#[test]
fn a_signal_at_a_junction_with_a_street_without_lanes_draws_no_line() {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let mut id = 0;
    let mut node = |ds: &mut DataSet, x: f64, y: f64, tags: &[(&str, &str)]| {
        id += 1;
        let t = ds.make_tags(tags.iter().copied());
        ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(deg(y), deg(x)))
    };
    let (w, e) = (node(&mut ds, -60.0, 0.0, &[]), node(&mut ds, 60.0, 0.0, &[]));
    let j = node(&mut ds, 0.0, 0.0, &[("highway", "traffic_signals")]);
    let (s, n) = (node(&mut ds, 0.0, -50.0, &[]), node(&mut ds, 0.0, 50.0, &[]));
    let t = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
    let avenue = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![w, j, e]);
    let t = ds.make_tags([("highway", "residential"), ("oneway", "yes")]);
    ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![s, j, n]);
    ds.finish_load();
    assert_eq!(road_arms(&ds, j), 4);
    let l = mapache_mod_lanes::tags::read(&ds, avenue);
    let m = mapache_mod_lanes::lane_width(&ds, avenue, l.total());
    let memo = std::cell::RefCell::new(Memo::default());
    let built = build(&Input { ds: &ds, origin: ds.coord(j).project(), roads: vec![RoadIn { way: avenue, lanes: Some((l, m, 1.0)) }], picked: None, zebras: false, look: Look::default(), own: None, memo: &memo });
    assert!(!built.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "no stop line");
    let mut ds = DataSet::new();
    let mut id = 0;
    let mut node = |ds: &mut DataSet, x: f64, tags: &[(&str, &str)]| {
        id += 1;
        let t = ds.make_tags(tags.iter().copied());
        ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(0.0, deg(x)))
    };
    let (w, at, e) = (node(&mut ds, -60.0, &[]), node(&mut ds, 0.0, &[("highway", "traffic_signals")]), node(&mut ds, 60.0, &[]));
    let t = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
    ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![w, at]);
    let t = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
    ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![at, e]);
    ds.finish_load();
    assert_eq!(road_arms(&ds, at), 2);
}

#[test]
fn which_way_a_sign_is_for() {
    assert_eq!(stop_ways(Some("forward"), Some(90.0), 0, None), [1]);
    assert_eq!(stop_ways(Some("backward"), Some(90.0), 0, None), [-1]);
    assert_eq!(stop_ways(Some("both"), Some(90.0), 0, None), [1, -1]);
    assert_eq!(stop_ways(Some("270"), Some(90.0), 0, None), [1]);
    assert_eq!(stop_ways(Some("W"), Some(90.0), 0, None), [1]);
    assert_eq!(stop_ways(Some("90"), Some(90.0), 0, None), [-1]);
    assert!(stop_ways(Some("0"), Some(90.0), 0, None).is_empty());
    assert_eq!(stop_ways(None, Some(90.0), -1, None), [-1]);
    assert_eq!(stop_ways(None, Some(90.0), 0, Some(1)), [1]);
    assert!(stop_ways(None, Some(90.0), 0, None).is_empty());
    assert!(stop_ways(Some("clockwise"), Some(90.0), 1, Some(1)).is_empty());
}

#[test]
fn a_kerb_stops_inside_another_junction() {
    let square: Vec<P> = vec![[4.0, 0.0], [6.0, 0.0], [6.0, 2.0], [4.0, 2.0]];
    let runs = outside(&[[0.0, 1.0], [10.0, 1.0]], &[&square]);
    assert_eq!(runs.len(), 2, "{runs:?}");
    assert_eq!(runs[0].len(), 2);
    assert!((runs[0][1][0] - 4.0).abs() < 0.2 && (runs[1][0][0] - 6.0).abs() < 0.2, "{runs:?}");
    assert!(runs[1][1] == [10.0, 1.0]);
    assert_eq!(outside(&[[0.0, 0.0], [10.0, 0.0]], &[&square]).len(), 1);
}

#[test]
fn synthetic_osm_benchmark_preserves_cartographic_invariants() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../mod-lanes/tests/data/lanes_synthetic.osm");
    let (ds, _) = mapache_io::read_file(&path).expect("read the synthetic lanes file");
    let find_way = |name: &str| -> WayIdx {
        ds.way_indices()
            .find(|&w| ds.tag(Prim::Way(w), "name") == Some(name))
            .unwrap_or_else(|| panic!("way missing in the synthetic benchmark: {name}"))
    };
    let build_ways = |ways: &[WayIdx]| -> Built {
        let origin = ds.coord(ds.way(ways[0]).nodes[0]).project();
        let roads: Vec<RoadIn> = ways
            .iter()
            .map(|&w| {
                let l = mapache_mod_lanes::tags::read(&ds, w);
                let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
                let show = l.tagged
                    || l.cycle_beside().iter().any(Option::is_some)
                    || l.cycle.iter().any(|c| matches!(c.as_deref(), Some("shared_lane" | "share_busway")))
                    || l.parking.iter().any(|p| p.kind.is_some() || p.restriction.is_some())
                    || l.shoulder.iter().any(|&s| s);
                RoadIn { way: w, lanes: show.then_some((l, m, 1.0)) }
            })
            .collect();
        let memo = std::cell::RefCell::new(Memo::default());
        let built = build(&Input { ds: &ds, origin, roads, picked: None, zebras: true, look: Look::default(), own: None, memo: &memo });
        for v in &built.mesh.verts {
            assert!(v.p[0].is_finite() && v.p[1].is_finite(), "vertice no finito: {:?}", v.p);
        }
        built
    };

    let w01 = find_way("S01 Presupuesto anchura");
    let l01 = mapache_mod_lanes::tags::read(&ds, w01);
    assert!((mapache_mod_lanes::tools::road_width(&ds, w01, &l01) - 11.0).abs() < 0.05);
    assert!(build_ways(&[w01]).mesh.verts.len() > 20);

    let w02 = find_way("S02 Protegida unilateral");
    let l02 = mapache_mod_lanes::tags::read(&ds, w02);
    assert!(l02.cycle_protected_by_parking[1]);
    let (strips02, edges02) = lanes_ui::laid(&l02, mapache_mod_lanes::lane_width_for(&ds, w02, &l02));
    let park_pos = strips02.iter().position(|s| matches!(s, Strip::Park(1, ..))).unwrap();
    let bike_pos = strips02.iter().position(|s| matches!(s, Strip::Bike(1, true))).unwrap();
    assert!(park_pos < bike_pos, "parking goes between the carriageway and the cycle track");
    let first_lane = strips02.iter().position(|s| matches!(s, Strip::Lane(..))).unwrap();
    let last_lane = strips02.iter().rposition(|s| matches!(s, Strip::Lane(..))).unwrap();
    assert!((edges02[first_lane] + edges02[last_lane + 1]).abs() < 1e-3, "carriageway centred on the axis");

    let w03 = find_way("S03 Prohibido parar sin parking");
    let b03 = build_ways(&[w03]);
    let yellow_col = rgba(Color32::from_rgb(0xf0, 0xc8, 0x30), 1.0);
    assert!(b03.mesh.verts.iter().any(|v| v.color == yellow_col), "kerb restrictions shown with parking=no");

    let w04a = find_way("S04 Sin placement 2");
    let w04b = find_way("S04 Sin placement 3");
    let b04 = build_ways(&[w04a, w04b]);
    assert!(!b04.mesh.verts.is_empty());
    let w05a = find_way("S05 Antes transicion");
    let w05t = find_way("S05 Transicion explicita");
    let w05b = find_way("S05 Despues transicion");
    assert!(mapache_mod_lanes::tags::read(&ds, w05t).placement_transition);
    let b05 = build_ways(&[w05a, w05t, w05b]);
    assert!(!b05.mesh.verts.is_empty());

    let w06a = find_way("S06 Tres carriles ambiguo");
    let w06b = find_way("S06 Reversible");
    assert!(mapache_mod_lanes::tags::read(&ds, w06a).split_guessed);
    assert!(mapache_mod_lanes::tags::read(&ds, w06b).reversible);
    let _ = build_ways(&[w06a, w06b]);

    let s07_ways: Vec<WayIdx> = ds.way_indices().filter(|&w| ds.tag(Prim::Way(w), "name").is_some_and(|n| n.starts_with("S07 "))).collect();
    let b07 = build_ways(&s07_ways);
    let conn_col = rgba(Color32::from_rgb(0x4a, 0x90, 0xd9), 0.85);
    assert!(b07.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "signals in S07 draw stop lines");
    assert!(b07.mesh.verts.iter().any(|v| v.color == conn_col), "connectivity relation through an inner way in blue");

    let s08_ways: Vec<WayIdx> = ds.way_indices().filter(|&w| ds.tag(Prim::Way(w), "name").is_some_and(|n| n.starts_with("S08 "))).collect();
    let b08 = build_ways(&s08_ways);
    assert!(!b08.mesh.verts.is_empty());
    let shoulder_col = rgba(Color32::from_rgb(68, 70, 76), 1.0);
    assert!(b08.mesh.verts.iter().any(|v| v.color == shoulder_col), "right shoulder drawn");

    let s09_ways: Vec<WayIdx> = ds.way_indices().filter(|&w| ds.tag(Prim::Way(w), "name").is_some_and(|n| n.starts_with("S09 "))).collect();
    let b09 = build_ways(&s09_ways);
    assert!(b09.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "roundabout entries draw give-way lines");

    let w10 = find_way("S10 Especializados y condicionales");
    let l10 = mapache_mod_lanes::tags::read(&ds, w10);
    assert!(l10.embedded_rails && l10.forward[0].hov && l10.forward[1].taxi && l10.forward[3].bus_conditional);
    let _ = build_ways(&[w10]);

    let w11_av = find_way("S11 Avenida con acera");
    let w11_res = find_way("S11 Calle sin lanes");
    let w11_srv = find_way("S11 Acceso sin lanes");
    let b11_open = build_ways(&[w11_av, w11_res, w11_srv]);
    assert!(b11_open.mesh.groups.iter().any(|g| g.1 == RIM && g.3 > 0), "dashed openings in the kerb");
    let w11_ew = find_way("S11 Residencial EW");
    let w11_ns = find_way("S11 Residencial NS");
    let b11_cross = build_ways(&[w11_ew, w11_ns]);
    assert!(!b11_cross.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "an uncontrolled junction without a sign makes up no stop");

    let w12 = find_way("S12 Avenida America TWLTL");
    let w13 = find_way("S13 Avenida Reino Unido LHT");
    assert!(mapache_mod_lanes::tags::read(&ds, w12).yellow_centre);
    assert!(!mapache_mod_lanes::tags::read(&ds, w01).yellow_centre);
    assert!(!mapache_mod_lanes::tags::read(&ds, w13).yellow_centre);
    assert!(mapache_mod_lanes::tags::read(&ds, w13).left_hand);
    let _ = build_ways(&[w12]);
    let _ = build_ways(&[w13]);
}

#[test]
fn fork_with_untagged_side_street_stays_fork_with_curb_opening() {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let mut id = 0;
    let mut node = |ds: &mut DataSet, x: f64, y: f64| {
        id += 1;
        ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
    };
    let s0 = node(&mut ds, 0.0, -50.0);
    let j = node(&mut ds, 0.0, 0.0);
    let r1 = node(&mut ds, -4.0, 15.0);
    let r2 = node(&mut ds, -4.0, 60.0);
    let m1 = node(&mut ds, 3.0, 15.0);
    let m2 = node(&mut ds, 3.0, 60.0);
    let side = node(&mut ds, 40.0, 0.0);
    let t3 = ds.make_tags([("highway", "secondary"), ("oneway", "yes"), ("lanes", "3")]);
    let trunk = ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t3, vec![s0, j]);
    let t1 = ds.make_tags([("highway", "motorway_link"), ("oneway", "yes"), ("lanes", "1")]);
    let ramp = ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t1, vec![j, r1, r2]);
    let t2 = ds.make_tags([("highway", "secondary"), ("oneway", "yes"), ("lanes", "2")]);
    let main = ds.load_way(Meta { id: 102, version: 1, ..Default::default() }, t2, vec![j, m1, m2]);
    let tu = ds.make_tags([("highway", "residential")]);
    let untagged = ds.load_way(Meta { id: 103, version: 1, ..Default::default() }, tu, vec![j, side]);
    ds.finish_load();
    let road = |w: WayIdx, has_lanes: bool| {
        let lanes = has_lanes.then(|| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
            (l, m, 1.0)
        });
        RoadIn { way: w, lanes }
    };
    let memo = std::cell::RefCell::new(Memo::default());
    let built = build(&Input {
        ds: &ds,
        origin: ds.coord(j).project(),
        roads: vec![road(trunk, true), road(ramp, true), road(main, true), road(untagged, false)],
        picked: None,
        zebras: false,
        look: Look::default(),
        own: None,
        memo: &memo,
    });
    assert!(built.mesh.groups.iter().any(|g| g.1 == RIM && g.3 > 0), "a dashed opening in the kerb for the street without lanes");
    assert!(!built.mesh.groups.iter().any(|g| g.1 == TOP && g.3 > 0), "no stop line made up at a fork");
}

#[test]
fn split_way_near_junction_keeps_miter_without_gap() {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let mut id = 0;
    let mut node = |ds: &mut DataSet, x: f64, y: f64| {
        id += 1;
        ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
    };
    let j = node(&mut ds, 0.0, 0.0);
    let n_north = node(&mut ds, 0.0, 30.0);
    let n_south = node(&mut ds, 0.0, -30.0);
    let n_split = node(&mut ds, 12.0, -6.0);
    let n_far = node(&mut ds, 60.0, -15.0);
    let t2 = ds.make_tags([("highway", "tertiary"), ("oneway", "yes"), ("lanes", "2")]);
    let w_ns = ds.load_way(Meta { id: 200, version: 1, ..Default::default() }, t2.clone(), vec![n_north, j, n_south]);
    let w_short = ds.load_way(Meta { id: 201, version: 1, ..Default::default() }, t2.clone(), vec![n_split, j]);
    let w_long = ds.load_way(Meta { id: 202, version: 1, ..Default::default() }, t2, vec![n_far, n_split]);
    ds.finish_load();
    let road = |w: WayIdx| {
        let l = mapache_mod_lanes::tags::read(&ds, w);
        let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
        RoadIn { way: w, lanes: Some((l, m, 1.0)) }
    };
    let memo = std::cell::RefCell::new(Memo::default());
    let mut own = FxHashSet::default();
    own.insert(w_long);
    let built = build(&Input {
        ds: &ds,
        origin: ds.coord(n_split).project(),
        roads: vec![road(w_ns), road(w_short), road(w_long)],
        picked: None,
        zebras: false,
        look: Look::default(),
        own: Some((own, [-100.0, -100.0, 100.0, 100.0])),
        memo: &memo,
    });
    let mut min_x_near_split = f32::INFINITY;
    for g in built.mesh.groups.iter().filter(|g| g.1 == ASPHALT) {
        let base = g.2 as usize;
        let count = g.3 as usize;
        for &idx in &built.mesh.idx[base..base + count] {
            let p = built.mesh.verts[idx as usize].p;
            if p[0] < 3.0 && p[1] < -2.0 {
                min_x_near_split = min_x_near_split.min(p[0]);
            }
        }
    }
    assert!(min_x_near_split < -0.75, "the shared end keeps its mitre, no gap: min_x={min_x_near_split}");
}

#[test]
fn aligned_placement_widening_draws_s_curve_flare_only_when_placement_tagged() {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let run_case = |with_placement: bool| -> f32 {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64| {
            id += 1;
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
        };
        let n0 = node(&mut ds, 0.0, 0.0);
        let n1 = node(&mut ds, 0.0, 80.0);
        let n2 = node(&mut ds, 0.0, 140.0);
        let mut tags3 = vec![("highway", "primary"), ("oneway", "yes"), ("lanes", "3")];
        let mut tags4 = vec![("highway", "primary"), ("oneway", "yes"), ("lanes", "4")];
        if with_placement {
            tags3.push(("placement", "middle_of:2"));
            tags4.push(("placement", "middle_of:2"));
        }
        let t3 = ds.make_tags(tags3);
        let t4 = ds.make_tags(tags4);
        let w3 = ds.load_way(Meta { id: 300, version: 1, ..Default::default() }, t3, vec![n0, n1]);
        let w4 = ds.load_way(Meta { id: 301, version: 1, ..Default::default() }, t4, vec![n1, n2]);
        ds.finish_load();
        let road = |w: WayIdx| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
            RoadIn { way: w, lanes: Some((l, m, 1.0)) }
        };
        let memo = std::cell::RefCell::new(Memo::default());
        let mut own = FxHashSet::default();
        own.insert(w3);
        let built = build(&Input {
            ds: &ds,
            origin: ds.coord(n1).project(),
            roads: vec![road(w3), road(w4)],
            picked: None,
            zebras: false,
            look: Look::default(),
            own: Some((own, [-100.0, -100.0, 100.0, 100.0])),
            memo: &memo,
        });
        let mut max_right_x = f32::NEG_INFINITY;
        for g in built.mesh.groups.iter().filter(|g| g.1 == ASPHALT) {
            let base = g.2 as usize;
            let count = g.3 as usize;
            for &idx in &built.mesh.idx[base..base + count] {
                let p = built.mesh.verts[idx as usize].p;
                if p[1] > -15.0 && p[1] <= 0.1 {
                    max_right_x = max_right_x.max(p[0]);
                }
            }
        }
        max_right_x
    };
    let with_pl = run_case(true);
    let without_pl = run_case(false);
    assert!(with_pl > 7.5, "with placement lined up, the narrow way opens in an S to the width of 4 lanes: max_x={with_pl}");
    assert!(without_pl < 6.0, "3->4 without placement, not lined up, keeps its step and doesn't widen: max_x={without_pl}");
}

fn asphalt_before_widening(ramp: bool) -> (f32, f32) {
    use mapache_core::{LatLon, Meta};
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let mut id = 0;
    let mut node = |ds: &mut DataSet, x: f64, y: f64| {
        id += 1;
        ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(y), deg(x)))
    };
    let n0 = node(&mut ds, 0.0, 0.0);
    let n1 = node(&mut ds, 0.0, 80.0);
    let n2 = node(&mut ds, 0.0, 230.0);
    let t3 = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "3")]);
    let t5 = ds.make_tags([("highway", "primary"), ("oneway", "yes"), ("lanes", "5")]);
    let w3 = ds.load_way(Meta { id: 310, version: 1, ..Default::default() }, t3, vec![n0, n1]);
    let w5 = ds.load_way(Meta { id: 311, version: 1, ..Default::default() }, t5, vec![n1, n2]);
    let mut roads = vec![w3, w5];
    if ramp {
        let n3 = node(&mut ds, 15.0, 230.0);
        let t1 = ds.make_tags([("highway", "motorway_link"), ("oneway", "yes"), ("lanes", "1")]);
        roads.push(ds.load_way(Meta { id: 312, version: 1, ..Default::default() }, t1, vec![n1, n3]));
    }
    ds.finish_load();
    let road = |w: WayIdx| {
        let l = mapache_mod_lanes::tags::read(&ds, w);
        let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
        RoadIn { way: w, lanes: Some((l, m, 1.0)) }
    };
    let memo = std::cell::RefCell::new(Memo::default());
    let mut own = FxHashSet::default();
    own.insert(w3);
    let built = build(&Input {
        ds: &ds,
        origin: ds.coord(n1).project(),
        roads: roads.into_iter().map(road).collect(),
        picked: None,
        zebras: false,
        look: Look::default(),
        own: Some((own, [-100.0, -100.0, 100.0, 100.0])),
        memo: &memo,
    });
    let (mut min_x, mut max_x) = (f32::INFINITY, f32::NEG_INFINITY);
    for g in built.mesh.groups.iter().filter(|g| g.1 == ASPHALT) {
        let base = g.2 as usize;
        let count = g.3 as usize;
        for &idx in &built.mesh.idx[base..base + count] {
            let p = built.mesh.verts[idx as usize].p;
            if p[1] > -15.0 && p[1] <= 0.1 {
                min_x = min_x.min(p[0]);
                max_x = max_x.max(p[0]);
            }
        }
    }
    (min_x, max_x)
}

#[test]
fn symmetric_center_aligned_widening_flares_both_sides() {
    let (min_x, max_x) = asphalt_before_widening(false);
    assert!(min_x < -7.5 && max_x > 7.5, "3->5 on the same centre opens in an S on both sides: [{min_x}, {max_x}]");
}

#[test]
fn a_ramp_from_inside_the_wide_way_leaves_the_widening_as_it_was() {
    let (min_x, max_x) = asphalt_before_widening(true);
    assert!(min_x < -7.5 && max_x > 7.5, "3->5 opens in an S with the ramp too: [{min_x}, {max_x}]");
}

fn network(at: &[P], ways: &[(&[usize], &[(&str, &str)])]) -> DataSet {
    use mapache_core::Meta;
    let deg = |m: f64| m / 111_319.49;
    let mut ds = DataSet::new();
    let nodes: Vec<NodeIdx> = at.iter().enumerate().map(|(i, p)| ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(deg(p[1]), deg(p[0])))).collect();
    for (i, (through, tags)) in ways.iter().enumerate() {
        let t = ds.make_tags(tags.iter().copied());
        ds.load_way(Meta { id: 100_000 + i as i64, version: 1, ..Default::default() }, t, through.iter().map(|&n| nodes[n]).collect());
    }
    ds.finish_load();
    ds
}

fn built_from(ds: &DataSet, ways: &[WayIdx], own: Option<(FxHashSet<WayIdx>, [f64; 4])>) -> LaneMesh {
    let roads = ways
        .iter()
        .map(|&w| {
            let l = mapache_mod_lanes::tags::read(ds, w);
            let m = mapache_mod_lanes::lane_width_for(ds, w, &l);
            RoadIn { way: w, lanes: l.tagged.then_some((l, m, 1.0)) }
        })
        .collect();
    let memo = std::cell::RefCell::new(Memo::default());
    build(&Input { ds, origin: EastNorth::new(0.0, 0.0), roads, picked: None, zebras: true, look: Look::default(), own, memo: &memo }).mesh
}

#[test]
fn nodes_in_one_place_dont_pinch_the_road() {
    let tags: &[(&str, &str)] = &[("highway", "secondary"), ("oneway", "yes"), ("lanes", "2")];
    for heading in (0..360).step_by(15) {
        let a = (heading as f64).to_radians();
        let on = |m: f64| [m * a.cos(), m * a.sin()];
        for line in [[-50.0, -50.0, 0.0, 50.0], [-50.0, 0.0, 0.0, 50.0], [-50.0, 0.0, 50.0, 50.0]] {
            let ds = network(&line.map(on), &[(&[0, 1, 2, 3], tags)]);
            let mesh = built_from(&ds, &ds.way_indices().collect::<Vec<_>>(), None);
            let asphalt = drawn_in(&mesh, ASPHALT..ASPHALT + 1);
            assert!(!asphalt.is_empty());
            for (p, _) in asphalt {
                let (x, y) = (p[0] as f64, p[1] as f64);
                let (along, across) = (x * a.cos() + y * a.sin(), y * a.cos() - x * a.sin());
                assert!((across.abs() - 3.2).abs() < 0.02 && (along.abs() < 0.02 || (along.abs() - 50.0).abs() < 0.02), "heading {heading}, {line:?}: {along} along, {across} across");
            }
        }
        let bend = [30.0 * (a + 0.6).cos(), 30.0 * (a + 0.6).sin()];
        let joined = |at: &[P], ways: &[&[usize]]| {
            let ds = network(at, &ways.iter().map(|w| (*w, tags)).collect::<Vec<_>>());
            let mut v: Vec<[i32; 2]> = drawn_in(&built_from(&ds, &ds.way_indices().collect::<Vec<_>>(), None), ASPHALT..ASPHALT + 1).iter().map(|(p, _)| p.map(|c| (c * 20.0).round() as i32)).collect();
            v.sort();
            v.dedup();
            v
        };
        let near = |v: &[[i32; 2]], w: &[[i32; 2]]| v.iter().all(|p| w.iter().any(|q| (p[0] - q[0]).abs() <= 1 && (p[1] - q[1]).abs() <= 1));
        let plain = joined(&[on(-50.0), [0.0, 0.0], bend], &[&[0, 1], &[1, 2]]);
        for twice in [joined(&[on(-50.0), [0.0, 0.0], [0.0, 0.0], bend], &[&[0, 1, 2], &[2, 3]]), joined(&[on(-50.0), [0.0, 0.0], [0.0, 0.0], bend], &[&[0, 1], &[1, 2, 3]])] {
            assert!(near(&twice, &plain) && near(&plain, &twice), "heading {heading}: {twice:?}, not {plain:?}");
        }
    }
}

fn motorway_over_a_grid(n: usize, motorway: &[(&str, &str)]) -> (DataSet, WayIdx) {
    let mut at: Vec<P> = (0..=n).flat_map(|i| (0..=n).map(move |j| [i as f64 * 100.0, j as f64 * 100.0])).collect();
    let node = |i: usize, j: usize| i * (n + 1) + j;
    let pairs: Vec<[usize; 2]> = (0..=n).flat_map(|i| (0..n).flat_map(move |j| [[node(i, j), node(i, j + 1)], [node(j, i), node(j + 1, i)]])).collect();
    let street: &[(&str, &str)] = &[("highway", "residential"), ("lanes", "2")];
    let mut ways: Vec<(&[usize], &[(&str, &str)])> = pairs.iter().map(|p| (&p[..], street)).collect();
    let long = [at.len(), at.len() + 1];
    let side = n as f64 * 100.0;
    at.extend([[3.0, 7.0], [side + 3.0, side + 7.0]]);
    ways.push((&long, motorway));
    let ds = network(&at, &ways);
    let w = ds.way_indices().last().unwrap();
    (ds, w)
}

#[test]
fn a_long_roads_tile_draws_it_from_the_roads_beside_it() {
    let tags = [("highway", "motorway"), ("oneway", "yes"), ("layer", "1"), ("bridge", "yes"), ("lanes", "3")];
    let (ds, motorway) = motorway_over_a_grid(70, &tags);
    let t = owner_tile(way_box(&ds, motorway));
    let lanes = |w: WayIdx| mapache_mod_lanes::tags::read(&ds, w).tagged;
    let (own, ways) = tile_roads(&ds, t, lanes);
    assert!(own.contains(&motorway) && own.iter().all(|w| ways.contains(w)));
    assert!(ways.len() < 2000, "only the streets along it: {}", ways.len());
    assert!(built_from(&ds, &ways, Some((own, tile_area(t)))).groups.iter().any(|g| g.0 == 1 && g.1 == ASPHALT), "the motorway is drawn");
    let (ds, motorway) = motorway_over_a_grid(70, &tags[..4]);
    let (own, ways) = tile_roads(&ds, t, |w| w != motorway);
    assert!(own.contains(&motorway) && ways.contains(&motorway) && ways.len() < 200, "{}", ways.len());
}

#[test]
fn tiles_draw_what_a_whole_build_does() {
    let n = 7;
    let mut at: Vec<P> = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            at.push([i as f64 * 95.0 + ((i * 7 + j * 5) % 11) as f64 - 5.0, j as f64 * 90.0 + ((i * 3 + j * 8) % 13) as f64 - 6.0]);
        }
    }
    let node = |i: usize, j: usize| i * (n + 1) + j;
    let kinds: [&[(&str, &str)]; 3] = [&[("highway", "residential"), ("lanes", "2")], &[("highway", "tertiary"), ("lanes", "3"), ("oneway", "yes")], &[("highway", "residential")]];
    let avenue: Vec<usize> = (0..=n).map(|i| node(i, 3)).collect();
    let mut streets: Vec<([usize; 2], usize)> = Vec::new();
    for i in 0..=n {
        for j in 0..n {
            streets.push(([node(i, j), node(i, j + 1)], (i + 2 * j) % 3));
            if i != 3 {
                streets.push(([node(j, i), node(j + 1, i)], (2 * i + j) % 3));
            }
        }
    }
    let mut ways: Vec<(&[usize], &[(&str, &str)])> = streets.iter().map(|(s, k)| (&s[..], kinds[*k])).collect();
    ways.push((&avenue, &[("highway", "primary"), ("lanes", "4"), ("cycleway:right", "lane")]));
    let ds = network(&at, &ways);
    let triangles = |mesh: &LaneMesh, out: &mut Vec<((i32, u8, [u8; 4]), [f32; 6])>| {
        for &(level, pass, start, count) in &mesh.groups {
            out.extend(mesh.idx[start as usize..(start + count) as usize].chunks(3).map(|t| {
                let [a, b, c] = [0, 1, 2].map(|i| mesh.verts[t[i] as usize].p);
                ((level, pass, mesh.verts[t[0] as usize].color), [a[0], a[1], b[0], b[1], c[0], c[1]])
            }));
        }
    };
    let (mut whole, mut tiled) = (Vec::new(), Vec::new());
    triangles(&built_from(&ds, &ds.way_indices().collect::<Vec<_>>(), None), &mut whole);
    for x in -1..5 {
        for y in -1..5 {
            let (own, ways) = tile_roads(&ds, (x, y), |w| mapache_mod_lanes::tags::read(&ds, w).tagged);
            triangles(&built_from(&ds, &ways, Some((own, tile_area((x, y))))), &mut tiled);
        }
    }
    assert!(whole.len() > 3000 && whole.len() == tiled.len(), "{} triangles whole, {} in tiles", whole.len(), tiled.len());
    for (these, those, which) in [(&tiled, &whole, "tiles"), (&whole, &tiled, "the whole")] {
        for (what, at) in these {
            assert!(those.iter().any(|(w, p)| w == what && p.iter().zip(at).all(|(p, q)| (p - q).abs() < 1e-3)), "only in {which}: {what:?} {at:?}");
        }
    }
}

#[test]
fn a_road_is_the_same_size_at_every_latitude() {
    use mapache_core::Meta;
    let at_latitude = |lat: f64| -> Vec<LaneVert> {
        let mut ds = DataSet::new();
        let mut id = 0;
        let mut node = |ds: &mut DataSet, x: f64, y: f64, tags: &[(&str, &str)]| {
            id += 1;
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(lat + y / 111_319.49, x / (111_319.49 * lat.to_radians().cos())))
        };
        let a = node(&mut ds, -90.0, 0.0, &[]);
        let zebra = node(&mut ds, -40.0, 0.0, &[("highway", "crossing"), ("crossing:markings", "zebra")]);
        let j = node(&mut ds, 0.0, 0.0, &[("highway", "stop")]);
        let (s, n) = (node(&mut ds, 0.0, -80.0, &[]), node(&mut ds, 0.0, 80.0, &[]));
        let t = ds.make_tags([("highway", "residential"), ("lanes", "3"), ("lanes:forward", "2"), ("lanes:backward", "1"), ("turn:lanes:forward", "left|right"), ("bus:lanes:forward", "|designated"), ("cycleway:left", "track"), ("parking:right", "lane"), ("driving_side", "right")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, zebra, j]);
        let t = ds.make_tags([("highway", "secondary"), ("lanes", "2"), ("driving_side", "right")]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![s, j, n]);
        ds.finish_load();
        let roads = ds
            .way_indices()
            .map(|w| {
                let l = mapache_mod_lanes::tags::read(&ds, w);
                let m = mapache_mod_lanes::lane_width_for(&ds, w, &l);
                RoadIn { way: w, lanes: Some((l, m, 1.0)) }
            })
            .collect();
        let memo = std::cell::RefCell::new(Memo::default());
        let mesh = build(&Input { ds: &ds, origin: ds.coord(j).project(), roads, picked: None, zebras: true, look: Look::default(), own: None, memo: &memo }).mesh;
        let g = geo::ground_scale(lat) as f32;
        mesh.verts.into_iter().map(|v| LaneVert { p: v.p.map(|c| c * g), across: v.across * g, half: v.half * g, along: v.along * g, dash: v.dash.map(|d| d * g), ..v }).collect()
    };
    let equator = at_latitude(0.0);
    assert!(equator.iter().any(|v| (v.half as f64 - LINE_M / 2.0).abs() < 1e-3) && equator.iter().any(|v| v.dash == DASH_M));
    for lat in [19.4, -34.6, 40.4, 60.0] {
        let here = at_latitude(lat);
        assert_eq!(here.len(), equator.len(), "at {lat}°");
        for (a, b) in here.iter().zip(&equator) {
            assert!((0..2).all(|i| (a.p[i] - b.p[i]).abs() < 0.04), "at {lat}°: {:?}, not {:?}", a.p, b.p);
            assert!((a.half - b.half).abs() < 1e-3 && (0..2).all(|i| (a.dash[i] - b.dash[i]).abs() < 1e-3), "at {lat}°: {a:?}, not {b:?}");
        }
    }
}

#[test]
fn a_lanes_arrow_goes_where_there_is_room() {
    let straight = |tail: f64, back: bool| {
        let sign = if back { -1.0 } else { 1.0 };
        let tags: &[(&str, &str)] = &[("highway", "secondary"), ("oneway", if back { "-1" } else { "yes" }), ("lanes", "2"), ("turn:lanes", "through|through")];
        let ds = network(&[[-100.0 * sign, 0.0], [0.0, 0.0], [tail * sign, 0.0], [0.0, -60.0]], &[(if back { &[2, 1, 0] } else { &[0, 1, 2] }, tags), (&[3, 1], &[("highway", "residential"), ("lanes", "2")])]);
        let mesh = built_from(&ds, &ds.way_indices().collect::<Vec<_>>(), None);
        let heads: Vec<f32> = mesh.groups.iter().filter(|g| g.1 == MARK).flat_map(|&(_, _, start, count)| mesh.idx[start as usize..(start + count) as usize].chunks(3)).filter(|t| mesh.verts[t[0] as usize].half == 0.0).map(|t| mesh.verts[t[0] as usize].p[0]).collect();
        heads
    };
    for tail in [2.0, 4.0, 5.0, 6.0, 7.0, 8.0, 10.0, 15.0, 40.0] {
        assert_eq!(straight(tail, false).len(), 2, "{tail} m after the junction");
    }
    assert!(straight(6.0, false).iter().all(|&x| x < 0.0) && straight(40.0, false).iter().all(|&x| x > 20.0));
}

#[test]
fn what_is_on_the_node_a_ring_closes_at_is_drawn_once() {
    use mapache_core::Meta;
    let paint = |tags: &[(&str, &str)], first: usize| {
        let mut ds = DataSet::new();
        let deg = |m: f64| m / 111_319.49;
        let mut nodes: Vec<NodeIdx> = (0..24)
            .map(|i| {
                let a = (i as f64 * 15.0).to_radians();
                let t = if i == 0 { ds.make_tags(tags.iter().copied()) } else { Default::default() };
                ds.load_node(Meta { id: i + 1, version: 1, ..Default::default() }, t, LatLon::from_degrees(deg(30.0 * a.sin()), deg(30.0 * a.cos())))
            })
            .collect();
        nodes.rotate_left(first);
        nodes.push(nodes[0]);
        let t = ds.make_tags([("highway", "tertiary"), ("junction", "roundabout"), ("lanes", "2")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, nodes);
        ds.finish_load();
        drawn_in(&built_from(&ds, &ds.way_indices().collect::<Vec<_>>(), None), TOP..TOP + 1).len()
    };
    for tags in [&[("highway", "crossing"), ("crossing:markings", "zebra")][..], &[("highway", "stop")], &[("highway", "traffic_signals"), ("traffic_signals:direction", "forward")]] {
        assert!(paint(tags, 5) > 0, "{tags:?}");
        assert_eq!(paint(tags, 0), paint(tags, 5), "{tags:?}");
    }
}

#[test]
fn a_lane_connection_is_drawn_once_wherever_tiles_meet() {
    use mapache_core::{Member, Meta};
    let oneway: &[(&str, &str)] = &[("highway", "secondary"), ("oneway", "yes"), ("lanes", "2")];
    let blue = [0x4a, 0x90, 0xd9];
    for (apart, west) in [(14.0, false), (14.0, true), (60.0, true), (400.0, false), (400.0, true)] {
        for x in (100..=300).step_by(10).map(f64::from) {
            let s = if west { -1.0 } else { 1.0 };
            let at = [[x - 90.0 * s, 100.0], [x, 100.0], [x + apart * s / 2.0, 100.5], [x + apart * s, 100.0], [x + (apart + 90.0) * s, 100.0], [x, 30.0], [x, 170.0], [x + apart * s, 30.0], [x + apart * s, 170.0]];
            let mut ds = network(&at, &[(&[0, 1], oneway), (&[1, 2, 3], oneway), (&[3, 4], oneway), (&[5, 1], oneway), (&[1, 6], oneway), (&[7, 3], oneway), (&[3, 8], oneway)]);
            let t = ds.make_tags([("type", "connectivity"), ("connectivity", "1:1|2:2")]);
            let members = [(100_000, "from"), (100_001, "via"), (100_002, "to")].map(|(id, role)| Member { prim: Prim::Way(ds.find_way(id).unwrap()), role: ds.intern(role) }).to_vec();
            ds.load_relation(Meta { id: 1, version: 1, ..Default::default() }, t, members);
            ds.finish_load();
            let lines = |mesh: &LaneMesh| drawn_in(mesh, MARK..MARK + 1).iter().filter(|v| v.1[..3] == blue).count();
            let whole = lines(&built_from(&ds, &ds.way_indices().collect::<Vec<_>>(), None));
            let tiled: usize = (-3..5)
                .flat_map(|tx| (-1..2).map(move |ty| (tx, ty)))
                .map(|t| {
                    let (own, ways) = tile_roads(&ds, t, |_| true);
                    lines(&built_from(&ds, &ways, Some((own, tile_area(t)))))
                })
                .sum();
            assert!(whole > 0 && whole == tiled, "{apart} m apart, west {west}, at {x}: {whole} whole, {tiled} in tiles");
        }
    }
}

#[derive(PartialEq)]
struct Drawn {
    content: u64,
    mesh: Vec<u8>,
    icons: Vec<(P, P, &'static str, f64)>,
}

fn drawn_tile(ds: &DataSet, t: (i64, i64)) -> Drawn {
    let laned = |w: WayIdx| {
        let l = mapache_mod_lanes::tags::read(ds, w);
        let m = mapache_mod_lanes::lane_width_for(ds, w, &l);
        l.tagged.then_some((l, m, 1.0))
    };
    let (own, ways) = tile_roads(ds, t, |w| laned(w).is_some());
    let content = tile_content(ds, &ways, |_| Some(1.0));
    let roads = ways.iter().map(|&w| RoadIn { way: w, lanes: laned(w) }).collect();
    let memo = std::cell::RefCell::new(Memo::default());
    let built = build(&Input { ds, origin: EastNorth::new(0.0, 0.0), roads, picked: None, zebras: true, look: Look::default(), own: Some((own, tile_area(t))), memo: &memo });
    let mut mesh: Vec<u8> = Vec::new();
    for &(level, pass, start, count) in &built.mesh.groups {
        mesh.extend(level.to_ne_bytes());
        mesh.push(pass);
        for &i in &built.mesh.idx[start as usize..(start + count) as usize] {
            let v = &built.mesh.verts[i as usize];
            mesh.extend([v.p[0], v.p[1], v.half, v.along, v.dash[0], v.dash[1]].iter().flat_map(|x| x.to_ne_bytes()));
            mesh.extend(v.color);
        }
    }
    Drawn { content, mesh, icons: built.icons.iter().map(|i| (i.at, i.up, i.what, i.size)).collect() }
}

fn town(n: usize) -> DataSet {
    use mapache_core::{Member, Meta};
    let mut at: Vec<P> = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            at.push([i as f64 * 90.0 + ((i * 7 + j * 5) % 9) as f64, j as f64 * 90.0 + ((i * 3 + j * 8) % 11) as f64]);
        }
    }
    let node = |i: usize, j: usize| i * (n + 1) + j;
    let kinds: [&[(&str, &str)]; 6] = [
        &[("highway", "secondary"), ("lanes", "3"), ("oneway", "yes"), ("turn:lanes", "left|through|through;right")],
        &[("highway", "residential"), ("lanes", "2"), ("parking:right", "lane"), ("parking:right:restriction", "loading_only")],
        &[("highway", "residential")],
        &[("highway", "primary"), ("lanes", "4"), ("bus:lanes:forward", "|designated"), ("cycleway:right", "lane")],
        &[("highway", "tertiary"), ("lanes", "2"), ("oneway", "yes")],
        &[("highway", "cycleway"), ("lanes", "2")],
    ];
    let mut ways: Vec<(Vec<usize>, &[(&str, &str)])> = Vec::new();
    for i in 0..=n {
        for j in 0..n {
            for (a, b, k) in [(node(i, j), node(i, j + 1), i * 5 + j), (node(j, i), node(j + 1, i), i * 3 + j * 2 + 1)] {
                let (p, q) = (at[a], at[b]);
                let mid = [(p[0] + q[0]) / 2.0, (p[1] + q[1]) / 2.0];
                let side = mul(right_of(unit(sub(q, p))), 9.0);
                let c = at.len();
                at.extend([mid, add(mid, side), sub(mid, side)]);
                ways.push((vec![a, c, b], kinds[k % kinds.len()]));
                ways.push((vec![c + 1, c, c + 2], if k % 2 == 0 { &[("highway", "footway"), ("footway", "crossing")] } else { &[("highway", "footway")] }));
            }
        }
    }
    let ways: Vec<(&[usize], &[(&str, &str)])> = ways.iter().map(|(n, t)| (&n[..], *t)).collect();
    let mut ds = network(&at, &ways);
    let middles: Vec<NodeIdx> = ds.node_indices().skip((n + 1) * (n + 1)).step_by(3).collect();
    for n in middles.into_iter().enumerate().filter(|(i, _)| i % 3 > 0).map(|x| x.1) {
        let tags = ds.make_tags([("highway", "crossing"), ("crossing:markings", "zebra")]);
        ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Node(n), tags }]);
    }
    let roads: Vec<WayIdx> = ds.way_indices().filter(|&w| mapache_mod_lanes::is_road(&ds, w) && ds.tag(Prim::Way(w), "lanes").is_some()).collect();
    for (i, &w) in roads.iter().enumerate() {
        let via = ds.way(w).nodes.last().copied().unwrap();
        let Some(&to) = roads.iter().find(|&&o| ds.way(o).nodes[0] == via) else { continue };
        let t = ds.make_tags([("type", "connectivity"), ("connectivity", "1:1|2:2")]);
        let m = vec![Member { prim: Prim::Way(w), role: ds.intern("from") }, Member { prim: Prim::Node(via), role: ds.intern("via") }, Member { prim: Prim::Way(to), role: ds.intern("to") }];
        ds.load_relation(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, t, m);
    }
    ds.finish_load();
    ds
}

#[test]
fn a_tile_with_the_same_content_is_drawn_the_same() {
    use mapache_core::{flags, Edit, Member};
    let mut ds = town(4);
    let tiles: Vec<(i64, i64)> = (0..2).flat_map(|x| (0..2).map(move |y| (x, y))).collect();
    let mut now: Vec<Drawn> = tiles.iter().map(|&t| drawn_tile(&ds, t)).collect();
    let mut seed = 88_172_645_463_325_252u64;
    let mut pick = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 20) as usize % n
    };
    let node_tags: [&[(&str, &str)]; 7] = [&[], &[("highway", "crossing"), ("crossing:markings", "zebra")], &[("highway", "traffic_signals")], &[("highway", "stop"), ("direction", "forward")], &[("barrier", "bollard")], &[("highway", "crossing"), ("crossing:markings", "lines"), ("width", "5")], &[("highway", "give_way")]];
    let way_tags = [("lanes", "1"), ("lanes", "5"), ("width", "9"), ("layer", "1"), ("oneway", "yes"), ("oneway", "-1"), ("priority_road", "designated"), ("highway", "motorway_link"), ("highway", "footway"), ("junction", "roundabout"), ("footway", "crossing"), ("driving_side", "left"), ("name", "Other"), ("turn:lanes", "right|right"), ("change:lanes", "no|no")];
    let (mut same, mut other, mut redrawn) = (0, 0, 0);
    for _ in 0..2500 {
        let (n, w, r) = (NodeIdx(pick(ds.node_count()) as u32), WayIdx(pick(ds.way_count()) as u32), ds.relation_indices().nth(pick(ds.relation_indices().count())).unwrap());
        let retag = |ds: &mut DataSet, p: Prim, k: &str, v: &str| {
            let mut t: Vec<(String, String)> = ds.tag_pairs(p).filter(|x| x.0 != k).map(|(k, v)| (k.to_string(), v.to_string())).collect();
            if ds.tag(p, k) != Some(v) {
                t.push((k.to_string(), v.to_string()));
            }
            ds.make_tags(t.iter().map(|(k, v)| (&k[..], &v[..])))
        };
        let edit = match pick(9) {
            0 | 1 => {
                let c = ds.coord(n);
                let far = if pick(6) == 0 { 2e-3 } else { 5e-5 };
                Edit::Coord { node: n, coord: LatLon::from_degrees(c.lat() + far * (pick(3) as f64 - 1.0), c.lon() + far * (pick(3) as f64 - 1.0)) }
            }
            2 => Edit::Tags { prim: Prim::Node(n), tags: ds.make_tags(node_tags[pick(node_tags.len())].iter().copied()) },
            3 | 4 => {
                let (k, v) = way_tags[pick(way_tags.len())];
                Edit::Tags { prim: Prim::Way(w), tags: retag(&mut ds, Prim::Way(w), k, v) }
            }
            5 => {
                let mut nodes = ds.way(w).nodes.clone();
                if nodes.len() > 2 { nodes.remove(pick(nodes.len())) } else { nodes.push(n); n };
                Edit::WayNodes { way: w, nodes }
            }
            6 => {
                let p = if pick(3) == 0 { Prim::Relation(r) } else { Prim::Way(w) };
                Edit::Flags { prim: p, flags: ds.meta(p).flags ^ flags::DELETED }
            }
            7 => Edit::Tags { prim: Prim::Relation(r), tags: retag(&mut ds, Prim::Relation(r), "connectivity", "1:2") },
            _ => {
                let mut members: Vec<Member> = ds.relation(r).members.clone();
                members[2].prim = Prim::Way(w);
                Edit::Members { rel: r, members }
            }
        };
        ds.apply_all(vec![edit]);
        for (t, was) in tiles.iter().zip(&mut now) {
            let is = drawn_tile(&ds, *t);
            if is.content == was.content {
                same += 1;
                assert!(is == *was, "tile {t:?} is drawn otherwise with the same content");
            } else {
                other += 1;
                redrawn += usize::from(is.mesh != was.mesh);
            }
            *was = is;
        }
    }
    assert!(same > 1000 && redrawn > 500, "{same} the same, {other} not, {redrawn} of them drawn otherwise");
}

#[test]
fn an_edit_is_the_matter_of_the_tiles_round_it() {
    use mapache_core::Edit;
    let mut ds = town(16);
    let tiles: Vec<(i64, i64)> = (-1..9).flat_map(|x| (-1..9).map(move |y| (x, y))).collect();
    let contents = |ds: &DataSet| -> Vec<u64> { tiles.iter().map(|&t| tile_content(ds, &tile_roads(ds, t, |w| mapache_mod_lanes::tags::read(ds, w).tagged).1, |_| Some(1.0))).collect() };
    let before = contents(&ds);
    let n = ds.node_indices().find(|&n| in_area(&ds, n, [700.0, 700.0, 800.0, 800.0])).unwrap();
    let c = ds.coord(n);
    let undo = ds.apply_all(vec![Edit::Coord { node: n, coord: LatLon::from_degrees(c.lat() + 1e-5, c.lon()) }]);
    let moved = contents(&ds);
    let changed: Vec<(i64, i64)> = tiles.iter().zip(before.iter().zip(&moved)).filter(|(_, (a, b))| a != b).map(|(t, _)| *t).collect();
    assert!(changed.contains(&owner_tile([700.0, 700.0, 800.0, 800.0])) && changed.len() <= 16, "{changed:?}");
    ds.apply_all(undo);
    assert!(contents(&ds) == before);
    let ways = tile_roads(&ds, (3, 3), |_| true).1;
    assert_ne!(tile_content(&ds, &ways, |_| Some(1.0)), tile_content(&ds, &ways, |w| (w != ways[0]).then_some(1.0)));
}

fn with_network<R>(ways: &[(&[(&str, &str)], &[[f64; 2]])], look: impl FnOnce(&Input, &Network, &dyn Fn(NodeIdx) -> [f64; 2]) -> R) -> R {
    use mapache_core::Meta;
    let mut points: Vec<[f64; 2]> = Vec::new();
    for p in ways.iter().flat_map(|(_, pts)| pts.iter()) {
        if !points.contains(p) {
            points.push(*p);
        }
    }
    let mut ds = DataSet::new();
    let nodes: Vec<NodeIdx> = points
        .iter()
        .enumerate()
        .map(|(i, p)| ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_en(EastNorth::new(p[0], p[1]))))
        .collect();
    let node_at = |p: &[f64; 2]| nodes[points.iter().position(|q| q == p).unwrap()];
    let way_idx: Vec<WayIdx> = ways
        .iter()
        .enumerate()
        .map(|(i, (tags, pts))| {
            let t = ds.make_tags(tags.iter().copied());
            ds.load_way(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, t, pts.iter().map(node_at).collect())
        })
        .collect();
    ds.finish_load();
    let roads = way_idx
        .iter()
        .map(|&w| {
            let l = mapache_mod_lanes::tags::read(&ds, w);
            let m = mapache_mod_lanes::lane_width(&ds, w, l.total());
            RoadIn { way: w, lanes: Some((l, m, 1.0)) }
        })
        .collect();
    let memo = std::cell::RefCell::new(Memo::default());
    let origin = EastNorth::new(0.0, 0.0);
    let input = Input { ds: &ds, origin, roads, picked: None, zebras: false, look: Look::default(), own: None, memo: &memo };
    let refs: Vec<&RoadIn> = input.roads.iter().collect();
    let net = Network::new(&input, Frame::at(origin), &refs);
    look(&input, &net, &|n| points[nodes.iter().position(|&m| m == n).unwrap()])
}

fn crossings_of(ways: &[(&[(&str, &str)], &[[f64; 2]])]) -> (Vec<Vec<[f64; 2]>>, Vec<f64>) {
    with_network(ways, |_, net, point| {
        let groups = net
            .groups()
            .iter()
            .map(|g| {
                let mut at: Vec<[f64; 2]> = g.iter().map(|&n| point(n)).collect();
                at.sort_by(|a, b| a.partial_cmp(b).unwrap());
                at
            })
            .collect();
        (groups, net.holes.iter().map(|h| plane::signed_area(&h.outline)).collect())
    })
}

fn groups_of(ways: &[(&[(&str, &str)], &[[f64; 2]])]) -> Vec<Vec<[f64; 2]>> {
    crossings_of(ways).0
}

const ONE_WAY: &[(&str, &str)] = &[("highway", "primary"), ("oneway", "yes"), ("lanes", "2")];
const TWO_WAY: &[(&str, &str)] = &[("highway", "secondary"), ("lanes", "2")];

fn divided_east_west(h: f64) -> [(&'static [(&'static str, &'static str)], Vec<[f64; 2]>); 2] {
    [(ONE_WAY, vec![[100.0, h], [h, h], [0.0, h], [-h, h], [-100.0, h]]), (ONE_WAY, vec![[-100.0, -h], [-h, -h], [0.0, -h], [h, -h], [100.0, -h]])]
}

fn laid<'a>(ways: &'a [(&'a [(&'a str, &'a str)], Vec<[f64; 2]>)]) -> Vec<(&'a [(&'a str, &'a str)], &'a [[f64; 2]])> {
    ways.iter().map(|(t, p)| (*t, &p[..])).collect()
}

#[test]
fn a_crossing_of_two_divided_roads_is_one_group() {
    let h = 6.0;
    let [north, south] = divided_east_west(h);
    let ways = [
        (north.0, vec![[100.0, h], [h, h], [-h, h], [-100.0, h]]),
        (south.0, vec![[-100.0, -h], [-h, -h], [h, -h], [100.0, -h]]),
        (ONE_WAY, vec![[h, -100.0], [h, -h], [h, h], [h, 100.0]]),
        (ONE_WAY, vec![[-h, 100.0], [-h, h], [-h, -h], [-h, -100.0]]),
    ];
    let (groups, holes) = crossings_of(&laid(&ways));
    assert_eq!(groups, vec![vec![[-h, -h], [-h, h], [h, -h], [h, h]]]);
    assert_eq!(holes.len(), 1);
    assert!((holes[0] - 4.0 * h * h).abs() < 0.5, "{holes:?}");
}

#[test]
fn the_middle_is_paved_where_a_carriageway_begins_at_the_crossing() {
    let h = 6.0;
    let ways = [
        (ONE_WAY, vec![[100.0, h], [h, h], [-h, h], [-100.0, h]]),
        (ONE_WAY, vec![[-100.0, -h], [-h, -h], [h, -h], [100.0, -h]]),
        (ONE_WAY, vec![[h, -100.0], [h, -h], [h, h], [h, 100.0]]),
        (ONE_WAY, vec![[-h, h], [-h, -h], [-h, -100.0]]),
    ];
    let (groups, holes) = crossings_of(&laid(&ways));
    assert_eq!(groups.len(), 1);
    assert_eq!(holes.len(), 1, "{holes:?}");
}

#[test]
fn a_road_across_a_divided_one_is_one_group() {
    for (h, grouped) in [(6.0, true), (9.0, true), (25.0, false)] {
        let [north, south] = divided_east_west(h);
        let ways = [north, south, (TWO_WAY, vec![[0.0, -100.0], [0.0, -h], [0.0, h], [0.0, 100.0]])];
        let want = if grouped { vec![vec![[0.0, -h], [0.0, h]]] } else { Vec::new() };
        let (groups, holes) = crossings_of(&laid(&ways));
        assert_eq!(groups, want, "carriageways {} m apart", 2.0 * h);
        assert!(holes.is_empty());
    }
}

#[test]
fn only_divided_roads_make_groups() {
    let ways = [
        (TWO_WAY, vec![[-100.0, 0.0], [0.0, 0.0], [10.0, 0.0], [100.0, 0.0]]),
        (TWO_WAY, vec![[0.0, 0.0], [0.0, 100.0]]),
        (TWO_WAY, vec![[10.0, 0.0], [10.0, -100.0]]),
    ];
    assert!(groups_of(&laid(&ways)).is_empty());
    let (a, b) = ([0.0, 0.0], [6.0, -4.5]);
    let ways = [
        (ONE_WAY, vec![[25.0, 8.0], [11.0, -6.0], b, a]),
        (ONE_WAY, vec![[37.0, -23.0], [15.0, -18.0], b]),
        (ONE_WAY, vec![a, [0.5, -5.5], [24.0, -40.0]]),
        (TWO_WAY, vec![a, [-27.0, 40.0]]),
    ];
    assert!(groups_of(&laid(&ways)).is_empty());
}

#[test]
fn the_middle_of_a_crossing_across_tiles_is_paved_once_and_hides_every_kerb() {
    let h = 6.0;
    let at: Vec<P> = vec![
        [100.0, h], [h, h], [-h, h], [-100.0, h],
        [-100.0, -h], [-h, -h], [h, -h], [100.0, -h],
        [h, -100.0], [h, 100.0], [-h, 100.0], [-h, -100.0],
    ];
    let one_way: &[(&str, &str)] = &[("highway", "primary"), ("oneway", "yes"), ("lanes", "2")];
    let ds = network(&at, &[(&[0, 1, 2, 3], one_way), (&[4, 5, 6, 7], one_way), (&[8, 6, 1, 9], one_way), (&[10, 2, 5, 11], one_way)]);
    let inside = |p: [f32; 2], t: [[f32; 2]; 3]| {
        let side = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let (x, y, z) = (side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0]));
        (x >= 0.0 && y >= 0.0 && z >= 0.0) || (x <= 0.0 && y <= 0.0 && z <= 0.0)
    };
    let (mut paved, mut kerbs) = (0, 0);
    for t in [(-1, -1), (-1, 0), (0, -1), (0, 0)] {
        let (own, ways) = tile_roads(&ds, t, |w| mapache_mod_lanes::tags::read(&ds, w).tagged);
        let m = built_from(&ds, &ways, Some((own, tile_area(t))));
        let tris = |pass: u8| -> Vec<[[f32; 2]; 3]> {
            m.groups
                .iter()
                .filter(|g| g.1 == pass)
                .flat_map(|&(_, _, start, count)| m.idx[start as usize..(start + count) as usize].chunks(3).map(|c| [m.verts[c[0] as usize].p, m.verts[c[1] as usize].p, m.verts[c[2] as usize].p]).collect::<Vec<_>>())
                .collect()
        };
        paved += usize::from([ASPHALT, INNER].iter().any(|&pass| tris(pass).iter().any(|&t| inside([0.0, 0.0], t))));
        kerbs += tris(RIM).iter().filter(|t| t.iter().all(|p| p[0].abs() < 2.5 && p[1].abs() < 2.5)).count();
    }
    assert_eq!(paved, 1, "the middle paved by one tile");
    assert_eq!(kerbs, 0, "no kerb left in it");
}

fn facing_of(ways: &[(&[(&str, &str)], &[[f64; 2]])]) -> (Vec<[f64; 2]>, bool) {
    with_network(ways, |input, net, _| {
        let lengths = net.facing.iter().map(|sides| sides.clone().map(|runs| runs.iter().map(|r| r.1 - r.0).sum())).collect();
        (lengths, build(input).mesh.groups.iter().any(|g| g.1 == FACING))
    })
}

#[test]
fn carriageways_mapped_closer_than_they_are_wide_keep_both_edges() {
    for (apart, overlapping) in [(5.0, true), (2.0, true), (6.6, false), (12.0, false)] {
        let h = apart / 2.0;
        let ways = [(ONE_WAY, vec![[-100.0, -h], [100.0, -h]]), (ONE_WAY, vec![[100.0, h], [-100.0, h]])];
        let (facing, drawn) = facing_of(&laid(&ways));
        for sides in &facing {
            if overlapping {
                assert!(sides[0] > 190.0, "{apart} m apart: {facing:?}");
            } else {
                assert_eq!(sides[0], 0.0, "{apart} m apart: {facing:?}");
            }
            assert_eq!(sides[1], 0.0, "{apart} m apart: {facing:?}");
        }
        assert_eq!(drawn, overlapping, "{apart} m apart");
    }
}

#[test]
fn only_carriageways_alongside_each_other_keep_both_edges() {
    let h = 2.5;
    let same = [(ONE_WAY, vec![[-100.0, -h], [100.0, -h]]), (ONE_WAY, vec![[-100.0, h], [100.0, h]])];
    let end = [(ONE_WAY, vec![[100.0, h], [20.0, h], [0.0, 0.0]]), (ONE_WAY, vec![[0.0, 0.0], [20.0, -h], [100.0, -h]]), (TWO_WAY, vec![[0.0, 0.0], [-100.0, 0.0]])];
    let slant = [(ONE_WAY, vec![[-100.0, 0.0], [100.0, 0.0]]), (ONE_WAY, vec![[60.0, 30.0], [-60.0, -30.0]])];
    for (name, ways) in [("same way", &same[..]), ("end", &end[..]), ("slant", &slant[..])] {
        let (facing, drawn) = facing_of(&laid(ways));
        assert!(facing.iter().all(|sides| sides == &[0.0, 0.0]), "{name}: {facing:?}");
        assert!(!drawn, "{name}");
    }
}
