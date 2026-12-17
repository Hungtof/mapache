use mapache_core::{DataSet, NodeIdx, Prim, RelIdx, WayIdx};
use mapache_editor::module::Module;
use mapache_tools::Tool;
use serde_json::Value;

use crate::route::{self, Dir};

use mapache_core::testkit::Builder as B;

const ROAD: &[(&str, &str)] = &[("highway", "residential")];
const BUS: &[(&str, &str)] = &[("type", "route"), ("route", "bus"), ("public_transport:version", "2"), ("name", "Bus 1: A → B"), ("ref", "1"), ("from", "A"), ("to", "B")];

struct Street {
    b: B,
    n: Vec<NodeIdx>,
    w: Vec<WayIdx>,
    platform: [NodeIdx; 2],
}

fn street() -> Street {
    let mut b = B::new();
    let n: Vec<NodeIdx> = (0..9)
        .map(|i| {
            let tags: &[(&str, &str)] = if i == 2 || i == 6 { &[("public_transport", "stop_position"), ("bus", "yes")] } else { &[] };
            b.node(19.0, -99.0 + i as f64 * 0.001, tags)
        })
        .collect();
    let w = (0..4).map(|k| b.way(&n[k * 2..=k * 2 + 2], ROAD)).collect();
    let pl = [("highway", "bus_stop"), ("public_transport", "platform")];
    let platform = [b.node(19.0001, -98.998, &pl), b.node(19.0001, -98.994, &pl)];
    Street { b, n, w, platform }
}

fn ok_members(s: &Street) -> Vec<(Prim, &'static str)> {
    let mut m = vec![(Prim::Node(s.n[2]), "stop"), (Prim::Node(s.platform[0]), "platform"), (Prim::Node(s.n[6]), "stop"), (Prim::Node(s.platform[1]), "platform")];
    m.extend(s.w.iter().map(|&w| (Prim::Way(w), "")));
    m
}

fn codes(ds: &DataSet, r: RelIdx) -> Vec<&'static str> {
    let mut out = Vec::new();
    crate::checks::check(ds, Prim::Relation(r), &mut out);
    out.into_iter().map(|i| i.code).collect()
}

fn run(t: &dyn Tool, ds: &mut DataSet, r: RelIdx) -> Result<(), String> {
    let out = t.run(ds, &[Prim::Relation(r)], &Value::Null)?;
    ds.apply_all(out.command.edits);
    Ok(())
}

#[test]
fn a_good_route_has_nothing_to_report() {
    let mut s = street();
    let m = ok_members(&s);
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let a = route::analyze(&s.b.ds, r);
    assert!(a.gaps.is_empty() && a.out_of_order.is_empty() && a.wrong_roles.is_empty() && a.stops_off_route.is_empty());
    assert!(a.ways.iter().all(|w| w.2 == Dir::Forward));
    assert!((a.length_m - 840.0).abs() < 10.0, "{}", a.length_m);
    assert_eq!(codes(&s.b.ds, r), ["pt_no_master"]);
    assert!(crate::tools::SortRoute.run(&mut s.b.ds, &[Prim::Relation(r)], &Value::Null).is_err(), "already in order");
}

#[test]
fn a_node_not_downloaded_leaves_its_stretches_out_of_the_length() {
    let mut s = street();
    let missing = s.b.ds.load_node_ref(9999);
    let last = *s.n.last().unwrap();
    let far = s.b.node(19.0, -98.990, &[]);
    let w = s.b.way(&[last, missing, far], ROAD);
    let mut m = ok_members(&s);
    m.push((Prim::Way(w), ""));
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let a = route::analyze(&s.b.ds, r);
    assert!((a.length_m - 840.0).abs() < 10.0, "only the known stretches: {}", a.length_m);
    assert!(a.length_partial);
    assert_eq!(route::km(a.length_m, a.length_partial), "≥ 0.8");
    let (len, partial) = route::way_length(&s.b.ds, w);
    assert!(len == 0.0 && partial);
}

#[test]
fn shuffled_ways_make_gaps_and_sorting_fixes_them() {
    let mut s = street();
    let mut m = ok_members(&s);
    m.swap(4, 6);
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let c = codes(&s.b.ds, r);
    assert!(c.contains(&"pt_gaps"), "{c:?}");
    let mut issues = Vec::new();
    crate::checks::check(&s.b.ds, Prim::Relation(r), &mut issues);
    assert!(issues.iter().find(|i| i.code == "pt_gaps").unwrap().fix.is_some(), "sorting helps");
    run(&crate::tools::SortRoute, &mut s.b.ds, r).unwrap();
    let ways: Vec<Prim> = s.b.ds.relation(r).members[4..].iter().map(|m| m.prim).collect();
    assert_eq!(ways, s.w.iter().map(|&w| Prim::Way(w)).collect::<Vec<_>>());
    assert_eq!(codes(&s.b.ds, r), ["pt_no_master"]);
}

#[test]
fn ways_listed_backwards_are_a_valid_route_the_other_way() {
    let mut s = street();
    let mut m = ok_members(&s);
    m[4..].reverse();
    m.swap(0, 2);
    m.swap(1, 3);
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let a = route::analyze(&s.b.ds, r);
    assert!(a.gaps.is_empty());
    assert!(a.ways.iter().all(|w| w.2 == Dir::Backward));
    assert!(a.out_of_order.is_empty(), "the stops follow the westward route");
}

#[test]
fn stops_out_of_order_and_after_the_ways() {
    let mut s = street();
    let mut m = ok_members(&s);
    m.swap(0, 2);
    let platform = m.remove(3);
    m.push(platform);
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let a = route::analyze(&s.b.ds, r);
    assert!(a.stops_after_ways);
    assert!(!a.out_of_order.is_empty());
    assert!(codes(&s.b.ds, r).contains(&"pt_order"));
    run(&crate::tools::SortRoute, &mut s.b.ds, r).unwrap();
    let ds = &s.b.ds;
    let first: Vec<Prim> = ds.relation(r).members[..4].iter().map(|m| m.prim).collect();
    assert_eq!(first, [Prim::Node(s.n[2]), Prim::Node(s.platform[0]), Prim::Node(s.n[6]), Prim::Node(s.platform[1])]);
    assert_eq!(codes(ds, r), ["pt_no_master"]);
}

#[test]
fn wrong_roles_are_found_and_fixed() {
    let mut s = street();
    let mut m = ok_members(&s);
    m[1].1 = "stop";
    m[2].1 = "";
    m[5].1 = "forward";
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let a = route::analyze(&s.b.ds, r);
    let want: Vec<(usize, &str)> = a.wrong_roles.iter().map(|x| (x.0, x.2)).collect();
    assert_eq!(want, [(1, "platform"), (2, "stop"), (5, "")]);
    run(&crate::tools::FixRoles, &mut s.b.ds, r).unwrap();
    assert_eq!(codes(&s.b.ds, r), ["pt_no_master"]);
}

#[test]
fn oneway_footway_and_stops_off_the_route() {
    let mut s = street();
    let tagged = [("highway", "residential"), ("oneway", "-1")];
    let t = s.b.ds.make_tags(tagged);
    s.b.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Way(s.w[1]), tags: t }]);
    let t = s.b.ds.make_tags([("highway", "footway")]);
    s.b.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Way(s.w[2]), tags: t }]);
    let off = s.b.node(19.01, -99.0, &[("public_transport", "stop_position")]);
    let mut m = ok_members(&s);
    m.insert(0, (Prim::Node(off), "stop"));
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let c = codes(&s.b.ds, r);
    for code in ["pt_oneway", "pt_not_for_bus", "pt_stop_off_route"] {
        assert!(c.contains(&code), "{code} in {c:?}");
    }
    let t = s.b.ds.make_tags([("highway", "residential"), ("oneway", "-1"), ("oneway:bus", "no")]);
    s.b.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Way(s.w[1]), tags: t }]);
    assert!(!codes(&s.b.ds, r).contains(&"pt_oneway"));
    let t = s.b.ds.make_tags([("highway", "primary"), ("oneway", "-1"), ("bus:lanes:forward", "designated")]);
    s.b.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Way(s.w[1]), tags: t }]);
    assert!(!codes(&s.b.ds, r).contains(&"pt_oneway"));
    let t = s.b.ds.make_tags([("highway", "primary"), ("oneway", "-1"), ("bus:lanes:backward", "designated")]);
    s.b.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Way(s.w[1]), tags: t }]);
    assert!(codes(&s.b.ds, r).contains(&"pt_oneway"), "the lane goes the other way");
}

#[test]
fn through_a_roundabout() {
    let mut b = B::new();
    let a0 = b.node(19.0, -99.010, &[]);
    let r_w = b.node(19.0, -99.005, &[]);
    let r_n = b.node(19.0005, -99.0045, &[]);
    let r_e = b.node(19.0, -99.004, &[]);
    let r_s = b.node(18.9995, -99.0045, &[]);
    let e0 = b.node(19.0, -99.000, &[]);
    let west = b.way(&[a0, r_w], ROAD);
    let ring = b.way(&[r_w, r_s, r_e, r_n, r_w], &[("highway", "primary"), ("junction", "roundabout")]);
    let east = b.way(&[r_e, e0], ROAD);
    let r = b.rel(&[(Prim::Way(west), ""), (Prim::Way(ring), ""), (Prim::Way(east), "")], BUS);
    b.ds.finish_load();
    let a = route::analyze(&b.ds, r);
    assert!(a.gaps.is_empty(), "{:?}", a.gaps);
    assert_eq!(a.ways[1].2, Dir::Around);
    assert_eq!(a.chain, [a0, r_w, r_s, r_e, e0]);
    let mut b2 = B::new();
    let ns: Vec<NodeIdx> = [(19.0, -99.010), (19.0, -99.005), (18.9995, -99.0045), (19.0, -99.004), (19.0005, -99.0045), (19.0, -99.000)].iter().map(|&(la, lo)| b2.node(la, lo, &[])).collect();
    let west = b2.way(&[ns[0], ns[1]], ROAD);
    let ring = b2.way(&[ns[1], ns[2], ns[3], ns[4], ns[1]], &[("highway", "primary"), ("junction", "roundabout")]);
    let east = b2.way(&[ns[3], ns[5]], ROAD);
    let r = b2.rel(&[(Prim::Way(east), ""), (Prim::Way(west), ""), (Prim::Way(ring), "")], BUS);
    b2.ds.finish_load();
    assert!(!route::analyze(&b2.ds, r).gaps.is_empty());
    run(&crate::tools::SortRoute, &mut b2.ds, r).unwrap();
    assert!(route::analyze(&b2.ds, r).gaps.is_empty());
}

#[test]
fn route_master_and_inspector() {
    let mut s = street();
    let m = ok_members(&s);
    let r = s.b.rel(&m, &[("type", "route"), ("route", "bus"), ("ref", "1")]);
    let master = s.b.rel(&[(Prim::Relation(r), "")], &[("type", "route_master"), ("route_master", "bus"), ("ref", "2")]);
    s.b.ds.finish_load();
    let c = codes(&s.b.ds, r);
    assert!(c.contains(&"pt_version") && c.contains(&"pt_tags") && !c.contains(&"pt_no_master"), "{c:?}");
    assert_eq!(codes(&s.b.ds, master), ["pt_master_ref"]);
    let i = crate::PublicTransport.inspect(&s.b.ds, &[Prim::Relation(r)]).unwrap();
    assert_eq!(i.title, "Route 1");
    assert!(i.summary.starts_with("2 stops · 2 platforms · 4 ways"), "{}", i.summary);
    assert!(i.rows.iter().any(|r| r.text == "The ways connect"));
    assert!(crate::PublicTransport.inspect(&s.b.ds, &[Prim::Way(s.w[0])]).is_none());
}

#[test]
fn route_master_members_that_are_not_routes() {
    let mut s = street();
    let m = ok_members(&s);
    let r = s.b.rel(&m, &[("type", "route"), ("route", "bus"), ("ref", "2")]);
    let ring = [s.n[0], s.n[1], s.n[0]];
    let station = s.b.way(&ring, &[("public_transport", "station")]);
    let stop = s.platform[0];
    let master = s.b.rel(&[(Prim::Way(station), "station"), (Prim::Relation(r), ""), (Prim::Node(stop), "")], &[("type", "route_master"), ("route_master", "bus"), ("ref", "2")]);
    s.b.ds.finish_load();
    let mut out = Vec::new();
    crate::checks::check(&s.b.ds, Prim::Relation(master), &mut out);
    let i = out.iter().find(|i| i.code == "pt_master_member").expect("issue");
    assert_eq!(out.iter().filter(|i| i.code == "pt_master_member").count(), 1, "one issue for all of them");
    assert_eq!(i.prims, [Prim::Relation(master), Prim::Way(station), Prim::Node(stop)]);
    let fix = i.fix.as_ref().expect("fix");
    assert_eq!((fix.action.as_str(), fix.params["indices"].clone()), ("relation.remove_members", serde_json::json!([0, 2])));
}

#[test]
fn checks_run_in_the_validator() {
    let mut s = street();
    let mut m = ok_members(&s);
    m.swap(4, 6);
    let _r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    mapache_validator::set_checks(crate::PublicTransport.checks(), crate::PublicTransport.check_catalog());
    let issues = mapache_validator::validate(&s.b.ds, mapache_validator::Scope::All);
    assert!(issues.iter().any(|i| i.code == "pt_gaps"));
}

#[test]
fn route_panel_lists_and_buttons() {
    use mapache_editor::module::{List, Mark};
    let mut s = street();
    let mut m = ok_members(&s);
    m.swap(5, 6);
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let mut e = mapache_editor::Editor::new();
    e.add_module(Box::new(crate::PublicTransport), true);
    e.add_layer(mapache_editor::Layer::new("t", s.b.ds, None));
    e.set_selection(vec![Prim::Relation(r)]);
    let ins = e.inspectors().remove(0);
    assert!(ins.replaces_members);
    let list = |id: &str| -> List { ins.lists.iter().find(|l| l.id == id).unwrap().clone() };
    let stops = list("pt.stops");
    assert_eq!(stops.count, 2, "a stop position and its platform are one stop");
    assert_eq!(stops.items[0].badge, "1");
    assert_eq!(stops.items[0].prims, [Prim::Node(s.n[2]), Prim::Node(s.platform[0])]);
    assert_eq!(stops.items[0].detail, "", "every stop has both: nothing to say");
    assert!(!stops.items[0].buttons[0].enabled, "no moving the first stop up");
    let ways = list("pt.ways");
    assert_eq!(ways.count, 4);
    assert_eq!(ways.items.iter().filter(|i| i.text == "Gap").count(), 2);
    assert_eq!(ins.marks.iter().filter(|m| matches!(m, Mark::Gap { .. })).count(), 2);
    assert_eq!(ins.marks.iter().filter(|m| matches!(m, Mark::Spot { .. })).count(), 2);
    let down = stops.items[0].buttons.iter().find(|b| b.icon == "chevron-down").unwrap();
    e.run_id(&down.action, down.params.clone()).unwrap();
    let ds = &e.layer().unwrap().ds;
    let first: Vec<Prim> = ds.relation(r).members[..4].iter().map(|m| m.prim).collect();
    assert_eq!(first, [Prim::Node(s.n[6]), Prim::Node(s.platform[1]), Prim::Node(s.n[2]), Prim::Node(s.platform[0])]);
    let stops = e.inspectors().remove(0).lists.remove(0);
    let up = stops.items[1].buttons.iter().find(|b| b.icon == "chevron-up").unwrap();
    e.run_id(&up.action, up.params.clone()).unwrap();
    let ds = &e.layer().unwrap().ds;
    assert_eq!(ds.relation(r).members[0].prim, Prim::Node(s.n[2]));
    let ways = e.inspectors().remove(0).lists.remove(1);
    let stretch = ways.items.iter().find(|i| i.text != "Gap").unwrap();
    let remove = stretch.buttons.iter().find(|b| b.icon == "x").unwrap();
    e.run_id(&remove.action, remove.params.clone()).unwrap();
    assert_eq!(e.layer().unwrap().ds.relation(r).members.len(), 8 - stretch.prims.len());
    let v = e.run_id("data.inspect", Value::Null).unwrap();
    assert_eq!(v[0]["lists"][0]["items"][0]["ids"][0], s_id(&e, s.n[2]));
}

fn s_id(e: &mapache_editor::Editor, n: NodeIdx) -> String {
    e.layer().unwrap().ds.osm_id(Prim::Node(n)).to_string()
}

#[test]
fn stops_without_platforms_and_platform_routes() {
    let mut s = street();
    let r = s.b.rel(&[(Prim::Node(s.platform[0]), "platform"), (Prim::Node(s.platform[1]), "platform_exit_only"), (Prim::Way(s.w[0]), "")], BUS);
    s.b.ds.finish_load();
    let a = route::analyze(&s.b.ds, r);
    let g = crate::panel::stop_groups(&s.b.ds, &a);
    assert_eq!(g.len(), 2);
    let list = crate::panel::stop_list(&s.b.ds, r, &a);
    assert_eq!(list.items[1].detail, "alighting only");
    assert!(!list.items[0].buttons[0].enabled);
}

struct Grid {
    b: B,
    n: [NodeIdx; 4],
    m1: NodeIdx,
    main: WayIdx,
    west: WayIdx,
    east: WayIdx,
    v1: WayIdx,
    north: WayIdx,
    detour: [WayIdx; 3],
}

fn grid(main_tags: &[(&str, &str)]) -> Grid {
    let mut b = B::new();
    let s = b.node(19.0, -99.010, &[]);
    let n = [b.node(19.0, -99.008, &[]), b.node(19.0, -99.006, &[]), b.node(19.0, -99.004, &[]), b.node(19.0, -99.002, &[])];
    let q = b.node(19.0, -99.000, &[]);
    let m1 = b.node(19.002, -99.006, &[]);
    let t = b.node(19.002, -99.004, &[]);
    let s1 = b.node(18.998, -99.008, &[]);
    let s2 = b.node(18.998, -99.002, &[]);
    let main = b.way(&n, main_tags);
    let west = b.way(&[s, n[0]], ROAD);
    let east = b.way(&[n[3], q], ROAD);
    let v1 = b.way(&[n[1], m1], ROAD);
    let north = b.way(&[m1, t], &[("highway", "residential"), ("name", "Norte")]);
    let detour = [b.way(&[n[0], s1], ROAD), b.way(&[s1, s2], ROAD), b.way(&[s2, n[3]], ROAD)];
    Grid { b, n, m1, main, west, east, v1, north, detour }
}

fn way_members(ds: &DataSet, r: RelIdx) -> Vec<WayIdx> {
    ds.relation(r).members.iter().filter_map(|m| if let Prim::Way(w) = m.prim { Some(w) } else { None }).collect()
}

#[test]
fn filling_a_gap_finds_the_path_and_splits_where_the_route_turns() {
    let mut g = grid(&[("highway", "residential"), ("name", "Main")]);
    let r = g.b.rel(&[(Prim::Way(g.west), ""), (Prim::Way(g.north), "")], BUS);
    let r2 = g.b.rel(&[(Prim::Way(g.east), ""), (Prim::Way(g.main), ""), (Prim::Way(g.west), "")], BUS);
    g.b.ds.finish_load();
    assert_eq!(route::analyze(&g.b.ds, r).gaps.len(), 1);
    run(&crate::tools::FillGaps, &mut g.b.ds, r).unwrap();
    let ds = &g.b.ds;
    let a = route::analyze(ds, r);
    assert!(a.gaps.is_empty(), "{:?}", a.gaps);
    let ws = way_members(ds, r);
    assert_eq!(ws.len(), 4, "west, Main up to the turn, V1, north");
    assert_eq!(ws[1], g.main);
    assert_eq!(ds.way(g.main).nodes, [g.n[0], g.n[1]], "Main was split at the turn");
    assert_eq!(ws[2], g.v1);
    let a2 = route::analyze(ds, r2);
    assert!(a2.gaps.is_empty(), "{:?}", a2.gaps);
    assert_eq!(way_members(ds, r2).len(), 4);
    assert_eq!(way_members(ds, r2)[2], g.main, "the western piece comes last going west");
}

#[test]
fn filling_respects_one_ways() {
    let mut g = grid(&[("highway", "residential"), ("oneway", "-1")]);
    let r = g.b.rel(&[(Prim::Way(g.west), ""), (Prim::Way(g.east), "")], BUS);
    g.b.ds.finish_load();
    run(&crate::tools::FillGaps, &mut g.b.ds, r).unwrap();
    let ws = way_members(&g.b.ds, r);
    assert_eq!(ws, [g.west, g.detour[0], g.detour[1], g.detour[2], g.east]);
    assert!(route::analyze(&g.b.ds, r).against_oneway.is_empty());
    let mut g = grid(&[("highway", "residential"), ("oneway", "-1"), ("oneway:bus", "no")]);
    let r = g.b.rel(&[(Prim::Way(g.west), ""), (Prim::Way(g.east), "")], BUS);
    g.b.ds.finish_load();
    run(&crate::tools::FillGaps, &mut g.b.ds, r).unwrap();
    assert_eq!(way_members(&g.b.ds, r), [g.west, g.main, g.east]);
}

#[test]
fn turning_in_the_middle_of_a_way_splits_it() {
    let mut g = grid(&[("highway", "residential")]);
    let r = g.b.rel(&[(Prim::Way(g.west), ""), (Prim::Way(g.main), ""), (Prim::Way(g.v1), "")], BUS);
    let turn = g.b.rel(&[(Prim::Way(g.main), "from"), (Prim::Node(g.n[3]), "via"), (Prim::Way(g.east), "to")], &[("type", "restriction"), ("restriction", "no_u_turn")]);
    g.b.ds.finish_load();
    assert_eq!(route::analyze(&g.b.ds, r).gaps.len(), 1);
    run(&crate::tools::FillGaps, &mut g.b.ds, r).unwrap();
    let ds = &g.b.ds;
    assert!(route::analyze(ds, r).gaps.is_empty());
    assert_eq!(way_members(ds, r), [g.west, g.main, g.v1]);
    assert_eq!(ds.way(g.main).nodes, [g.n[0], g.n[1]]);
    let from = way_members(ds, turn);
    assert_eq!(from.len(), 2);
    assert_ne!(from[0], g.main);
    assert_eq!(*ds.way(from[0]).nodes.last().unwrap(), g.n[3]);
}

#[test]
fn extending_to_a_clicked_way_and_adding_stops() {
    let mut g = grid(&[("highway", "residential"), ("name", "Main")]);
    let pl = [("highway", "bus_stop"), ("public_transport", "platform"), ("name", "Centro")];
    let platform = g.b.node(19.0001, -99.005, &pl);
    let first = g.b.node(19.0001, -99.009, &[("highway", "bus_stop"), ("name", "Inicio")]);
    let r = g.b.rel(&[(Prim::Node(first), "platform"), (Prim::Way(g.west), "")], BUS);
    g.b.ds.finish_load();
    let sel = [Prim::Relation(r)];
    let id = |ds: &DataSet, p: Prim| ds.osm_id(p).to_string();
    let params = serde_json::json!({ "target": id(&g.b.ds, Prim::Way(g.north)), "at": [19.002, -99.0041] });
    let out = crate::tools::ExtendRoute.run(&mut g.b.ds, &sel, &params).unwrap();
    g.b.ds.apply_all(out.command.edits);
    let ds = &g.b.ds;
    assert_eq!(way_members(ds, r), [g.west, g.main, g.v1, g.north]);
    assert!(route::analyze(ds, r).gaps.is_empty());
    assert_eq!(*route::analyze(ds, r).chain.last().unwrap(), ds.way(g.north).nodes[1]);
    let _ = g.m1;
    let params = serde_json::json!({ "target": id(&g.b.ds, Prim::Node(platform)) });
    let out = crate::tools::ExtendRoute.run(&mut g.b.ds, &sel, &params).unwrap();
    g.b.ds.apply_all(out.command.edits);
    let ms = &g.b.ds.relation(r).members;
    assert_eq!((ms[1].prim, g.b.ds.str(ms[1].role)), (Prim::Node(platform), "platform"));
    assert!(matches!(ms[2].prim, Prim::Way(_)));
    assert!(crate::tools::ExtendRoute.run(&mut g.b.ds, &sel, &params).is_err());
}

#[test]
fn reversing_a_route() {
    let mut s = street();
    let mut m = ok_members(&s);
    m[1].1 = "platform_entry_only";
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let before = s.b.ds.relation(r).members.clone();
    run(&crate::tools::ReverseRoute, &mut s.b.ds, r).unwrap();
    let ds = &s.b.ds;
    let rp = Prim::Relation(r);
    assert_eq!((ds.tag(rp, "from"), ds.tag(rp, "to")), (Some("B"), Some("A")));
    assert_eq!(ds.tag(rp, "name"), Some("Bus 1: B → A"));
    let ms = &ds.relation(r).members;
    assert_eq!(ms[0].prim, Prim::Node(s.n[6]), "the last stop first, before its platform");
    assert_eq!(ds.str(ms[3].role), "platform_exit_only");
    assert_eq!(ms[4].prim, Prim::Way(s.w[3]));
    let a = route::analyze(ds, r);
    assert!(a.gaps.is_empty() && a.out_of_order.is_empty());
    run(&crate::tools::ReverseRoute, &mut s.b.ds, r).unwrap();
    assert_eq!(s.b.ds.relation(r).members, before, "twice: as it was");
}

#[test]
fn route_masters_stop_areas_and_groups_have_panels() {
    let mut s = street();
    let m = ok_members(&s);
    let r = s.b.rel(&m, BUS);
    let r2 = s.b.rel(&m, &[("type", "route"), ("route", "bus"), ("public_transport:version", "2"), ("ref", "9")]);
    let station = s.b.node(19.0002, -98.998, &[("public_transport", "station"), ("name", "Centro")]);
    let area = s.b.rel(&[(Prim::Node(s.platform[0]), "stop"), (Prim::Node(s.n[2]), "stop"), (Prim::Node(station), "")], &[("type", "public_transport"), ("public_transport", "stop_area"), ("name", "Centro")]);
    let group = s.b.rel(&[(Prim::Relation(area), ""), (Prim::Way(s.w[0]), "")], &[("type", "public_transport"), ("public_transport", "stop_area_group")]);
    let master = s.b.rel(&[(Prim::Relation(r), ""), (Prim::Relation(r2), ""), (Prim::Way(s.w[1]), "")], &[("type", "route_master"), ("route_master", "bus"), ("ref", "1"), ("name", "Line 1")]);
    s.b.ds.finish_load();
    let ds = &mut s.b.ds;
    let ins = |ds: &DataSet, p: RelIdx| crate::PublicTransport.inspect(ds, &[Prim::Relation(p)]).expect("a panel");
    let i = ins(ds, master);
    assert_eq!(i.summary, "2 routes");
    assert!(i.rows.iter().any(|r| r.text == "ref differs in some routes" && r.prims == [Prim::Relation(r2)]));
    assert!(i.rows.iter().any(|r| r.text == "Members that aren't routes"));
    assert_eq!(i.lists[0].items[0].detail, "A → B · 2 stops · 0.8 km");
    assert!(!i.marks.is_empty(), "the routes' paths");
    let i = ins(ds, area);
    assert_eq!(i.summary, "1 stop positions · 1 platforms · 1 other");
    assert!(i.rows.iter().any(|r| r.text == "1 wrong role"));
    assert_eq!(i.lists[1].count, 2, "both routes call there");
    let mut out = Vec::new();
    crate::checks::check(ds, Prim::Relation(area), &mut out);
    assert_eq!(out.iter().map(|i| i.code).collect::<Vec<_>>(), ["pt_stop_area_roles"]);
    let fixed = crate::tools::FixRoles.run(ds, &[Prim::Relation(area)], &Value::Null).unwrap();
    ds.apply_all(fixed.command.edits);
    assert_eq!(ds.str(ds.relation(area).members[0].role), "platform");
    assert!(route::stop_area_wrong_roles(ds, area).is_empty());
    let i = ins(ds, group);
    assert_eq!(i.summary, "2 stop areas");
    assert!(i.rows.iter().any(|r| r.text == "Members that aren't stop areas"));
}

#[test]
fn stop_areas_with_a_member_twice() {
    let mut s = street();
    let station = s.b.node(19.0002, -98.998, &[("public_transport", "station"), ("name", "Centro")]);
    let (stop, platform, other) = (Prim::Node(s.n[2]), Prim::Node(s.platform[0]), Prim::Node(s.platform[1]));
    let area_tags = [("type", "public_transport"), ("public_transport", "stop_area"), ("name", "Centro")];
    let area = s.b.rel(&[(stop, "stop"), (platform, ""), (Prim::Node(station), ""), (stop, "stop"), (platform, "platform"), (Prim::Node(station), ""), (Prim::Node(station), "")], &area_tags);
    let mixed = s.b.rel(&[(other, "platform"), (stop, "stop"), (other, "platform_entry_only")], &area_tags);
    let clean = s.b.rel(&[(stop, "stop"), (platform, "platform")], &area_tags);
    let group = s.b.rel(&[(Prim::Relation(clean), ""), (Prim::Relation(mixed), ""), (Prim::Relation(clean), "")], &[("type", "public_transport"), ("public_transport", "stop_area_group")]);
    let (ghost, ghost2) = (Prim::Node(s.b.ds.load_node_ref(9001)), Prim::Node(s.b.ds.load_node_ref(9002)));
    let away = s.b.rel(&[(stop, "stop"), (ghost, "platform"), (ghost, ""), (ghost2, "stop"), (ghost2, "platform")], &area_tags);
    s.b.ds.finish_load();
    let ds = &s.b.ds;
    let d = route::duplicate_members(ds, area);
    assert_eq!(d.extra, [1, 3, 5, 6], "the platform's copy without a role goes, not the first");
    assert!(d.conflicting.is_empty());
    assert_eq!(d.removable(ds, area), [platform, stop, Prim::Node(station)]);
    assert_eq!(route::duplicate_members(ds, mixed), route::Duplicates { extra: vec![], conflicting: vec![other] });
    assert_eq!(route::duplicate_members(ds, clean), route::Duplicates::default());
    let issues = |r: RelIdx| {
        let mut out = Vec::new();
        crate::checks::check(ds, Prim::Relation(r), &mut out);
        out.into_iter().filter(|i| i.code == "pt_stop_area_duplicate").collect::<Vec<_>>()
    };
    let i = issues(area);
    assert_eq!(i.len(), 1);
    assert_eq!((i[0].severity, i[0].message.as_str(), i[0].detail.as_str()), (mapache_validator::Severity::Error, "Stop area has the same member twice", "4 extra copies"));
    let fix = i[0].fix.as_ref().expect("fix");
    assert_eq!((fix.action.as_str(), fix.params["indices"].clone()), ("relation.remove_members", serde_json::json!([1, 3, 5, 6])));
    let i = issues(mixed);
    assert_eq!(i.len(), 1);
    assert_eq!((i[0].message.as_str(), i[0].prims.clone()), ("Stop area has the same member twice with different roles", vec![Prim::Relation(mixed), other]));
    assert!(i[0].fix.is_none());
    assert!(issues(clean).is_empty());
    assert_eq!(route::duplicate_members(ds, away), route::Duplicates { extra: vec![2], conflicting: vec![ghost2] });
    let i = issues(away);
    assert_eq!(i.iter().map(|i| i.prims.clone()).collect::<Vec<_>>(), vec![vec![Prim::Relation(away)], vec![Prim::Relation(away)]], "only what can be selected");
    assert_eq!(i[0].fix.as_ref().unwrap().params["indices"], serde_json::json!([2]));
    let i = issues(group);
    assert_eq!((i.len(), i[0].message.as_str(), i[0].prims.clone()), (1, "Stop area group has the same member twice", vec![Prim::Relation(group), Prim::Relation(clean)]));
    let mut e = mapache_editor::Editor::new();
    e.add_module(Box::new(crate::PublicTransport), true);
    e.add_layer(mapache_editor::Layer::new("t", s.b.ds, None));
    for (r, left) in [(area, vec![(stop, "stop"), (Prim::Node(station), ""), (platform, "platform")]), (group, vec![(Prim::Relation(clean), ""), (Prim::Relation(mixed), "")])] {
        e.set_selection(vec![Prim::Relation(r)]);
        let ins = e.inspectors().remove(0);
        assert!(ins.rows.iter().any(|row| row.status == mapache_editor::module::Status::Error && row.icon == "copy"));
        let b = ins.buttons.iter().find(|b| b.action == "relation.remove_members").expect("the button").clone();
        e.run_id(&b.action, b.params).unwrap();
        let ds = &e.layer().unwrap().ds;
        assert_eq!(ds.relation(r).members.iter().map(|m| (m.prim, ds.str(m.role))).collect::<Vec<_>>(), left);
    }
    e.set_selection(vec![Prim::Relation(mixed)]);
    let ins = e.inspectors().remove(0);
    assert!(ins.rows.iter().any(|row| row.text == "Same member twice with different roles" && row.prims == [other]));
    assert!(!ins.buttons.iter().any(|b| b.action == "relation.remove_members"));
}

#[test]
fn names_the_other_way_round() {
    use crate::edit::swap_name;
    assert_eq!(swap_name("Bus 1: A → B", Some("A"), Some("B")), "Bus 1: B → A");
    assert_eq!(swap_name("Línea 2 Oriente → Poniente", Some("CETRAM Pantitlán"), Some("Metro Chapultepec")), "Línea 2 Poniente → Oriente");
    assert_eq!(swap_name("Línea 8 (Garibaldi/Lagunilla → Constitución de 1917)", None, None), "Línea 8 (Constitución de 1917 → Garibaldi/Lagunilla)");
    assert_eq!(swap_name("Ruta 5: Centro => Norte", None, None), "Ruta 5: Norte => Centro");
    assert_eq!(swap_name("Circuito", None, None), "Circuito");
}

#[test]
fn line_names_from_routes() {
    let mut b = B::new();
    let r1 = b.rel(&[], &[("type", "route"), ("route", "bus"), ("name", "Línea 2 Oriente → Poniente")]);
    let r2 = b.rel(&[], &[("type", "route"), ("route", "bus"), ("name", "Línea 2 Poniente → Oriente")]);
    let r3 = b.rel(&[], &[("type", "route"), ("route", "bus"), ("name", "Bus 1: A → B")]);
    b.ds.finish_load();
    assert_eq!(crate::master::line_name(&b.ds, &[r1, r2]).as_deref(), Some("Línea 2"));
    assert_eq!(crate::master::line_name(&b.ds, &[r3]).as_deref(), Some("Bus 1"));
}

#[test]
fn creating_a_line_and_a_return_route() {
    let mut s = street();
    let m = ok_members(&s);
    let tags = [("type", "route"), ("route", "bus"), ("public_transport:version", "2"), ("name", "Bus 1: A → B"), ("ref", "1"), ("from", "A"), ("to", "B"), ("network", "Red"), ("colour", "#f00")];
    let r = s.b.rel(&m, &tags);
    let other = s.b.rel(&m, &[("type", "route"), ("route", "bus"), ("ref", "1"), ("network", "Red"), ("name", "Bus 1: B → A")]);
    s.b.ds.finish_load();
    let mut e = mapache_editor::Editor::new();
    e.add_module(Box::new(crate::PublicTransport), true);
    e.add_layer(mapache_editor::Layer::new("t", s.b.ds, None));
    e.set_selection(vec![Prim::Relation(r)]);
    e.run_id("tool.pt_create_master", Value::Null).unwrap();
    let ds = &e.layer().unwrap().ds;
    let Prim::Relation(line) = e.selection()[0] else { panic!() };
    let lp = Prim::Relation(line);
    assert_eq!((ds.tag(lp, "type"), ds.tag(lp, "route_master"), ds.tag(lp, "ref"), ds.tag(lp, "name"), ds.tag(lp, "colour")), (Some("route_master"), Some("bus"), Some("1"), Some("Bus 1"), Some("#f00")));
    e.set_selection(vec![Prim::Relation(r)]);
    assert!(e.run_id("tool.pt_create_master", Value::Null).is_err());
    e.set_selection(vec![lp]);
    let ins = e.inspectors().remove(0);
    let back_button = ins.lists[0].items[0].buttons.iter().find(|b| b.action == "tool.pt_create_return").unwrap().clone();
    let join = ins.lists.iter().find(|l| l.id == "pt.candidates").expect("candidates").items[0].clone();
    assert_eq!(join.prims, [Prim::Relation(other)]);
    e.run_id(&back_button.action, back_button.params).unwrap();
    let ds = &e.layer().unwrap().ds;
    let Prim::Relation(back) = e.selection()[0] else { panic!() };
    let bp = Prim::Relation(back);
    assert_eq!((ds.tag(bp, "name"), ds.tag(bp, "from"), ds.tag(bp, "to")), (Some("Bus 1: B → A"), Some("B"), Some("A")));
    assert_eq!(ds.relation(line).members.iter().map(|m| m.prim).collect::<Vec<_>>(), [Prim::Relation(r), bp]);
    let a = route::analyze(ds, back);
    assert!(a.gaps.is_empty() && a.out_of_order.is_empty());
    assert_eq!(a.ways[0].1, s.w[3], "it starts where the other ends");
    e.set_selection(vec![lp]);
    e.run_id(&join.buttons[0].action, join.buttons[0].params.clone()).unwrap();
    assert_eq!(e.layer().unwrap().ds.relation(line).members.len(), 3);
}

fn named_stops() -> (Street, [NodeIdx; 2]) {
    let mut s = street();
    let pl = |name| [("highway", "bus_stop"), ("public_transport", "platform"), ("name", name)];
    let a = s.b.node(19.0001, -98.997, &pl("Uno"));
    let b = s.b.node(19.0001, -98.993, &pl("Dos"));
    s.b.ds.finish_load();
    (s, [a, b])
}

#[test]
fn a_new_route_traced_stop_by_stop() {
    let (s, [a, b]) = named_stops();
    let (n, w) = (s.n.clone(), s.w.clone());
    let mut e = mapache_editor::Editor::new();
    e.add_module(Box::new(crate::PublicTransport), true);
    e.add_layer(mapache_editor::Layer::new("t", s.b.ds, None));
    let id = |e: &mapache_editor::Editor, p: Prim| e.layer().unwrap().ds.osm_id(p).to_string();
    e.set_selection(vec![Prim::Node(a)]);
    assert!(e.check("tool.pt_new_route").is_ok());
    e.run_id("tool.pt_new_route", serde_json::json!({ "ref": " 7 ", "network": "RTP" })).unwrap();
    let Some(&Prim::Relation(r)) = e.selection().first() else { panic!("the route is selected") };
    let rp = Prim::Relation(r);
    let tag = |e: &mapache_editor::Editor, k: &str| e.layer().unwrap().ds.tag(rp, k).map(str::to_string);
    assert_eq!(tag(&e, "type").as_deref(), Some("route"));
    assert_eq!(tag(&e, "route").as_deref(), Some("bus"));
    assert_eq!(tag(&e, "public_transport:version").as_deref(), Some("2"));
    assert_eq!(tag(&e, "ref").as_deref(), Some("7"));
    assert_eq!(tag(&e, "network").as_deref(), Some("RTP"));
    assert_eq!(tag(&e, "operator"), None, "empty fields: no tag");
    assert_eq!(tag(&e, "from").as_deref(), Some("Uno"));
    assert_eq!(tag(&e, "name"), None, "a name is the user's to give");
    let ds = &e.layer().unwrap().ds;
    assert_eq!(ds.relation(r).members.len(), 1);
    assert_eq!(ds.str(ds.relation(r).members[0].role), "platform");
    let ins = e.inspectors().remove(0);
    assert!(ins.map_modes[0].start);
    let target = id(&e, Prim::Node(b));
    e.run_id("tool.pt_extend_route", serde_json::json!({ "target": target })).unwrap();
    let ds = &e.layer().unwrap().ds;
    let ms = &ds.relation(r).members;
    assert_eq!(ms[1].prim, Prim::Node(b), "the stops first");
    let a2 = route::analyze(ds, r);
    assert!(a2.gaps.is_empty() && a2.out_of_order.is_empty());
    assert_eq!((a2.chain[0], *a2.chain.last().unwrap()), (n[3], n[7]));
    assert_eq!(a2.ways.len(), 3, "half of w1, w2, half of w3");
    assert_eq!(a2.ways[1].1, w[2]);
    assert_eq!(ds.way(w[1]).nodes, [n[2], n[3]], "w1 split at the first stop");
    assert_eq!(tag(&e, "to").as_deref(), Some("Dos"));
    assert_eq!(tag(&e, "name"), None, "from and to say it");
    assert!(!e.inspectors().remove(0).map_modes[0].start);
    e.run_id("edit.undo", Value::Null).unwrap();
    assert_eq!(e.layer().unwrap().ds.relation(r).members.len(), 1);
    assert_eq!(tag(&e, "name"), None, "a name is the user's to give");
    e.set_selection(vec![Prim::Way(w[0])]);
    assert!(e.check("tool.pt_new_route").is_err());
}

fn name_with_another_stop(name: &str, to: &str) -> (String, String) {
    let (mut s, [a, b]) = named_stops();
    let tags: Vec<(&str, &str)> = [("type", "route"), ("route", "bus"), ("ref", "3"), ("name", name), ("from", "Uno"), ("to", to)].into_iter().filter(|(_, v)| !v.is_empty()).collect();
    let old = s.b.node(19.0001, -99.0005, &[("highway", "bus_stop"), ("name", if to.is_empty() { "Otra" } else { to })]);
    let r = s.b.rel(&[(Prim::Node(a), "platform"), (Prim::Node(old), "platform")], &tags);
    s.b.ds.finish_load();
    let (was, role) = (s.b.ds.relation(r).members.clone(), s.b.ds.intern("platform"));
    let now = vec![was[0], mapache_core::Member { prim: Prim::Node(b), role }];
    let tags = crate::edit::named(&mut s.b.ds, r, &was, &now).expect("to changes");
    s.b.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Relation(r), tags }]);
    let tag = |k| s.b.ds.tag(Prim::Relation(r), k).unwrap_or_default().to_string();
    (tag("name"), tag("to"))
}

#[test]
fn names_that_say_the_ends_follow_them() {
    let to = |s: &str| (s.to_string(), "Dos".to_string());
    assert_eq!(name_with_another_stop("Bus 3: Uno → Tres", "Tres"), to("Bus 3: Uno → Dos"));
    assert_eq!(name_with_another_stop("Ruta 3: Uno => Tres", "Tres"), to("Ruta 3: Uno => Dos"));
    assert_eq!(name_with_another_stop("Ruta 3 Centro", "Tres"), to("Ruta 3 Centro"));
    assert_eq!(name_with_another_stop("Bus 3", ""), to("Bus 3"));
    assert_eq!(name_with_another_stop("", "Tres"), to(""));
}

#[test]
fn routes_without_a_name() {
    let mut s = street();
    let m = ok_members(&s);
    let tags = |from, to| [("type", "route"), ("route", "bus"), ("public_transport:version", "2"), ("ref", "7"), ("from", from), ("to", to)];
    let (there, back) = (s.b.rel(&m, &tags("A", "B")), s.b.rel(&m, &tags("B", "A")));
    let line = s.b.rel(&[(Prim::Relation(there), ""), (Prim::Relation(back), "")], &[("type", "route_master"), ("route_master", "bus"), ("ref", "7")]);
    let only_number = s.b.rel(&m, &tags("", "")[..4]);
    let nothing = s.b.rel(&m, &tags("A", "B")[..3]);
    s.b.ds.finish_load();
    let ds = &s.b.ds;
    let missing = |r| route::analyze(ds, r).missing_tags;
    assert!(missing(there).is_empty());
    assert_eq!(missing(nothing), ["ref", "name", "from", "to"]);
    let title = |r| crate::PublicTransport.inspect(ds, &[Prim::Relation(r)]).unwrap().title;
    assert_eq!([there, only_number, nothing].map(title), ["7 · A → B", "Route 7", "Route"]);
    let routes = &crate::others::master(ds, line).lists[0].items;
    assert_eq!([&routes[0], &routes[1]].map(|i| i.text.as_str()), ["7 · A → B", "7 · B → A"]);
    assert_eq!(routes[0].detail, "2 stops · 0.8 km", "where it goes isn't said twice");
}

#[test]
fn a_stop_with_no_path_to_it_is_still_added() {
    let (mut s, [a, _]) = named_stops();
    let i0 = s.b.node(19.1, -99.0, &[]);
    let i1 = s.b.node(19.1, -98.999, &[]);
    s.b.way(&[i0, i1], ROAD);
    let far = s.b.node(19.1001, -98.9995, &[("highway", "bus_stop"), ("name", "Isla")]);
    let r = s.b.rel(&[(Prim::Node(a), "platform")], &[("type", "route"), ("route", "bus")]);
    s.b.ds.finish_load();
    let params = serde_json::json!({ "target": s.b.ds.osm_id(Prim::Node(far)).to_string() });
    let out = crate::tools::ExtendRoute.run(&mut s.b.ds, &[Prim::Relation(r)], &params).unwrap();
    s.b.ds.apply_all(out.command.edits);
    let ms = &s.b.ds.relation(r).members;
    assert_eq!(ms.iter().map(|m| m.prim).collect::<Vec<_>>(), [Prim::Node(a), Prim::Node(far)]);
    let tag = |k| s.b.ds.tag(Prim::Relation(r), k);
    assert_eq!((tag("from"), tag("to"), tag("name")), (Some("Uno"), Some("Isla"), None), "a route without a name gets none");
}

#[test]
fn rerouting_between_two_stops_through_a_clicked_street() {
    let mut g = grid(&[("highway", "residential"), ("name", "Main")]);
    let pl = |name| [("highway", "bus_stop"), ("public_transport", "platform"), ("name", name)];
    let first = g.b.node(19.0001, -99.0095, &pl("Inicio"));
    let last = g.b.node(19.0001, -99.0005, &pl("Fin"));
    let r = g.b.rel(&[(Prim::Node(first), "platform"), (Prim::Node(last), "platform"), (Prim::Way(g.west), ""), (Prim::Way(g.main), ""), (Prim::Way(g.east), "")], BUS);
    g.b.ds.finish_load();
    let sel = [Prim::Relation(r)];
    let click = |g: &mut Grid, w: WayIdx, at: [f64; 2]| {
        let params = serde_json::json!({ "target": g.b.ds.osm_id(Prim::Way(w)).to_string(), "at": at });
        let out = crate::tools::ExtendRoute.run(&mut g.b.ds, &sel, &params)?;
        g.b.ds.apply_all(out.command.edits);
        Ok::<_, String>(())
    };
    let (south, main) = (g.detour[1], g.main);
    click(&mut g, south, [18.998, -99.0065]).unwrap();
    let ds = &g.b.ds;
    assert_eq!(way_members(ds, r), [g.west, g.detour[0], g.detour[1], g.detour[2], g.east]);
    let a = route::analyze(ds, r);
    assert!(a.gaps.is_empty() && a.out_of_order.is_empty());
    assert_eq!(ds.relation(r).members[0].prim, Prim::Node(first), "the stops stay");
    click(&mut g, main, [19.0, -99.0055]).unwrap();
    assert_eq!(way_members(&g.b.ds, r), [g.west, g.main, g.east]);
    let v1 = g.v1;
    assert!(click(&mut g, v1, [19.001, -99.006]).is_err());
}

#[test]
fn a_detour_leaving_and_rejoining_mid_way_splits_the_ways_there() {
    let mut s = street();
    let a = s.b.node(19.001, -98.997, &[]);
    let b = s.b.node(19.001, -98.995, &[]);
    let (n3, n5) = (s.n[3], s.n[5]);
    let up = s.b.way(&[n3, a], ROAD);
    let north = s.b.way(&[a, b], ROAD);
    let down = s.b.way(&[b, n5], ROAD);
    let pl = [("highway", "bus_stop"), ("public_transport", "platform")];
    let first = s.b.node(19.0001, -98.9999, &pl);
    let last = s.b.node(19.0001, -98.9921, &pl);
    let mut m = vec![(Prim::Node(first), "platform"), (Prim::Node(last), "platform")];
    m.extend(s.w.iter().map(|&w| (Prim::Way(w), "")));
    let r = s.b.rel(&m, BUS);
    s.b.ds.finish_load();
    let params = serde_json::json!({ "target": s.b.ds.osm_id(Prim::Way(north)).to_string(), "at": [19.001, -98.996] });
    let out = crate::tools::ExtendRoute.run(&mut s.b.ds, &[Prim::Relation(r)], &params).unwrap();
    s.b.ds.apply_all(out.command.edits);
    let ds = &s.b.ds;
    let an = route::analyze(ds, r);
    assert!(an.gaps.is_empty(), "{:?}", an.gaps);
    let ws = way_members(ds, r);
    assert_eq!(ws.len(), 7, "w0, w1 to n3, up, north, down, w2 from n5, w3: {ws:?}");
    assert_eq!(&ws[2..5], [up, north, down]);
    assert_eq!(ds.way(ws[1]).nodes, [s.n[2], n3]);
    assert_eq!(ds.way(ws[5]).nodes, [n5, s.n[6]]);
    assert!(!an.chain.contains(&s.n[4]), "the old stretch is gone");
}

#[test]
fn extending_along_a_one_way_street_the_wrong_way_is_refused() {
    let mut s = street();
    let w3 = s.w[3];
    let t = s.b.ds.make_tags([("highway", "residential"), ("oneway", "-1")]);
    s.b.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Way(w3), tags: t }]);
    let r = s.b.rel(&[(Prim::Way(s.w[0]), ""), (Prim::Way(s.w[1]), ""), (Prim::Way(s.w[2]), "")], BUS);
    s.b.ds.finish_load();
    let params = serde_json::json!({ "target": s.b.ds.osm_id(Prim::Way(w3)).to_string(), "at": [19.0, -98.9915] });
    let e = crate::tools::ExtendRoute.run(&mut s.b.ds, &[Prim::Relation(r)], &params).err();
    assert_eq!(e.as_deref(), Some("The route's vehicles can't go along that street that way"));
}
