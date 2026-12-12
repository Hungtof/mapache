use mapache_core::{DataSet, NodeIdx, Prim, WayIdx};
use mapache_editor::module::TurnState;
use mapache_tools::Tool;
use serde_json::json;

use crate::junction;
use crate::tools::SetTurn;

use mapache_core::testkit::Builder as B;

fn cross(ew_tags: &[(&str, &str)]) -> (DataSet, NodeIdx, WayIdx, WayIdx) {
    let mut b = B::new();
    let c = b.point(0.0, 0.0);
    let (n, s) = (b.point(0.001, 0.0), b.point(-0.001, 0.0));
    let (e, w) = (b.point(0.0, 0.001), b.point(0.0, -0.001));
    let ns = b.way(&[n, c, s], &[("highway", "residential"), ("name", "North–South")]);
    let mut t = vec![("highway", "residential"), ("name", "East–West")];
    t.extend_from_slice(ew_tags);
    let ew = b.way(&[w, c, e], &t);
    b.ds.finish_load();
    (b.ds, c, ns, ew)
}

fn arm(_: &DataSet, a: &junction::Analysis, bearing: f64) -> usize {
    a.arms.iter().position(|x| (x.bearing - bearing).abs() < 1.0).unwrap_or_else(|| panic!("no arm at {bearing}: {:?}", a.arms.iter().map(|x| x.bearing).collect::<Vec<_>>()))
}

fn set(ds: &mut DataSet, c: NodeIdx, from: &str, to: &str, state: &str) {
    let out = SetTurn.run(ds, &[], &json!({ "node": ds.osm_id(Prim::Node(c)).to_string(), "from": from, "to": to, "state": state })).unwrap();
    ds.apply_all(out.command.edits);
}

#[test]
fn arms_and_kinds() {
    let (ds, c, _, _) = cross(&[]);
    let a = junction::analyze(&ds, c);
    assert_eq!(a.arms.len(), 4);
    let (north, east, south, west) = (arm(&ds, &a, 0.0), arm(&ds, &a, 90.0), arm(&ds, &a, 180.0), arm(&ds, &a, 270.0));
    assert_eq!(junction::kind(&a.arms, south, east), "right");
    assert_eq!(junction::kind(&a.arms, south, west), "left");
    assert_eq!(junction::kind(&a.arms, south, north), "straight");
    assert_eq!(junction::kind(&a.arms, south, south), "u");
    assert_eq!(a.turns.len(), 16);
    assert!(a.turns.iter().all(|t| t.state == TurnState::Allowed));
}

#[test]
fn one_way_streets() {
    let (ds, c, _, _) = cross(&[("oneway", "yes")]);
    let a = junction::analyze(&ds, c);
    let (east, west, south) = (arm(&ds, &a, 90.0), arm(&ds, &a, 270.0), arm(&ds, &a, 180.0));
    assert!(!a.arms[east].enter && a.arms[east].exit);
    assert!(a.arms[west].enter && !a.arms[west].exit);
    let t = a.turns.iter().find(|t| t.from == south && t.to == west).unwrap();
    assert_eq!(t.state, TurnState::Impossible);
    assert!(!a.turns.iter().any(|t| t.from == east));
}

#[test]
fn forbid_splits_and_creates_a_restriction() {
    let (mut ds, c, ns, ew) = cross(&[]);
    let a = junction::analyze(&ds, c);
    let (south, west) = (a.arms[arm(&ds, &a, 180.0)].id(&ds), a.arms[arm(&ds, &a, 270.0)].id(&ds));
    set(&mut ds, c, &south, &west, "no");
    for w in [ns, ew] {
        let nodes = &ds.way(w).nodes;
        assert!(nodes.first() == Some(&c) || nodes.last() == Some(&c), "{nodes:?}");
    }
    let a = junction::analyze(&ds, c);
    assert_eq!(a.arms.len(), 4);
    assert_eq!(a.restrictions.len(), 1);
    let r = &a.restrictions[0];
    assert_eq!(r.value.as_deref(), Some("no_left_turn"));
    let (s, w) = (arm(&ds, &a, 180.0), arm(&ds, &a, 270.0));
    assert_eq!(r.from, vec![a.arms[s].way]);
    assert_eq!(r.to, vec![a.arms[w].way]);
    let t = a.turns.iter().find(|t| t.from == s && t.to == w).unwrap();
    assert_eq!(t.state, TurnState::No);
    assert_eq!(a.turns.iter().filter(|t| t.state != TurnState::Allowed).count(), 1);
    let mut issues = Vec::new();
    crate::checks::restriction_issues(&ds, r.rel, &mut issues);
    assert!(issues.is_empty(), "{issues:?}");
}

#[test]
fn cycle_no_only_allowed() {
    let (mut ds, c, _, _) = cross(&[]);
    let id = |ds: &DataSet, b: f64| {
        let a = junction::analyze(ds, c);
        a.arms[arm(ds, &a, b)].id(ds)
    };
    let (south, north) = (id(&ds, 180.0), id(&ds, 0.0));
    set(&mut ds, c, &south, &north, "no");
    let (south, north) = (id(&ds, 180.0), id(&ds, 0.0));
    set(&mut ds, c, &south, &north, "only");
    let a = junction::analyze(&ds, c);
    let s = arm(&ds, &a, 180.0);
    assert_eq!(a.restrictions.len(), 1, "the no_ went, only_ came");
    assert_eq!(a.restrictions[0].value.as_deref(), Some("only_straight_on"));
    let from_south: Vec<TurnState> = a.turns.iter().filter(|t| t.from == s).map(|t| t.state).collect();
    assert_eq!(from_south.iter().filter(|&&x| x == TurnState::Only).count(), 1);
    assert_eq!(from_south.iter().filter(|&&x| x == TurnState::NotOnly).count(), 3);
    let east = { let a = junction::analyze(&ds, c); a.arms[arm(&ds, &a, 90.0)].id(&ds) };
    set(&mut ds, c, &south, &east, "allowed");
    let a = junction::analyze(&ds, c);
    let (s, n, e) = (arm(&ds, &a, 180.0), arm(&ds, &a, 0.0), arm(&ds, &a, 90.0));
    let state = |to: usize| a.turns.iter().find(|t| t.from == s && t.to == to).unwrap().state;
    assert_eq!(state(n), TurnState::Allowed, "straight on stays possible");
    assert_eq!(state(e), TurnState::Allowed);
    assert_eq!(state(arm(&ds, &a, 270.0)), TurnState::No);
    assert_eq!(state(s), TurnState::No, "U-turn");
    let west = a.arms[arm(&ds, &a, 270.0)].id(&ds);
    set(&mut ds, c, &south, &west, "allowed");
    let a = junction::analyze(&ds, c);
    assert_eq!(a.restrictions.len(), 1, "only the U-turn left");
}

#[test]
fn checks_find_broken_and_pointless() {
    let mut b = B::new();
    let c = b.point(0.0, 0.0);
    let (n, s, e) = (b.point(0.001, 0.0), b.point(-0.001, 0.0), b.point(0.0, 0.001));
    let ns = b.way(&[n, c, s], &[("highway", "residential")]);
    let ce = b.way(&[c, e], &[("highway", "residential"), ("oneway", "-1")]);
    let r = b.rel(&[(Prim::Way(ns), "from"), (Prim::Node(c), "via"), (Prim::Way(ce), "to")], &[("type", "restriction"), ("restriction", "no_right_turn")]);
    let odd = b.rel(&[(Prim::Way(ns), "from"), (Prim::Node(c), "via"), (Prim::Way(ce), "to")], &[("type", "restriction"), ("restriction", "no_left_turns")]);
    b.ds.finish_load();
    let mut issues = Vec::new();
    crate::checks::restriction_issues(&b.ds, r, &mut issues);
    let codes: Vec<&str> = issues.iter().map(|i| i.code).collect();
    assert!(codes.contains(&"turn_broken"), "{codes:?}");
    assert!(codes.contains(&"turn_pointless"), "{codes:?}: the east arm is one-way towards the junction");
    let mut issues = Vec::new();
    crate::checks::restriction_issues(&b.ds, odd, &mut issues);
    assert!(issues.iter().any(|i| i.code == "turn_value"));
}

#[test]
fn turns_for_some_vehicles_or_hours_only() {
    let mut b = B::new();
    let c = b.point(0.0, 0.0);
    let street = |b: &mut B, lat: f64, lon: f64| {
        let end = b.point(lat, lon);
        b.way(&[end, c], &[("highway", "residential")])
    };
    let (n, s, _east, w) = (street(&mut b, 0.001, 0.0), street(&mut b, -0.001, 0.0), street(&mut b, 0.0, 0.001), street(&mut b, 0.0, -0.001));
    let turn = |from, to| vec![(Prim::Way(from), "from"), (Prim::Node(c), "via"), (Prim::Way(to), "to")];
    b.rel(&turn(s, w), &[("type", "restriction"), ("restriction", "no_left_turn"), ("except", "psv")]);
    b.rel(&turn(s, n), &[("type", "restriction"), ("restriction:hgv", "only_straight_on")]);
    b.ds.finish_load();
    let a = junction::analyze(&b.ds, c);
    let from_south = arm(&b.ds, &a, 180.0);
    let turn = |bearing| a.turns.iter().find(|t| t.from == from_south && t.to == arm(&b.ds, &a, bearing)).unwrap();
    assert!([0.0, 90.0, 180.0, 270.0].iter().all(|&x| turn(x).state == TurnState::Allowed));
    assert_eq!(turn(270.0).partial, ["no_left_turn, except psv", "only_straight_on (hgv)"], "left");
    assert!(turn(0.0).partial.is_empty(), "straight on is the lorries' only way");
    assert_eq!(turn(90.0).partial, ["only_straight_on (hgv)"], "right");
}

#[test]
fn restrictions_limited_in_other_ways() {
    let mut b = B::new();
    let c = b.point(0.0, 0.0);
    let street = |b: &mut B, lat: f64, lon: f64| {
        let end = b.point(lat, lon);
        b.way(&[end, c], &[("highway", "residential")])
    };
    let (n, s, e, w) = (street(&mut b, 0.001, 0.0), street(&mut b, -0.001, 0.0), street(&mut b, 0.0, 0.001), street(&mut b, 0.0, -0.001));
    let turn = |from, to| vec![(Prim::Way(from), "from"), (Prim::Node(c), "via"), (Prim::Way(to), "to")];
    b.rel(&turn(s, w), &[("type", "restriction"), ("restriction", "no_left_turn"), ("restriction:bus", "none")]);
    b.rel(&turn(s, e), &[("type", "restriction"), ("restriction:conditional", "no_entry@(22:00-06:00)")]);
    b.rel(&turn(s, n), &[("type", "restriction")]);
    b.rel(&[(Prim::Way(w), "from"), (Prim::Node(c), "via")], &[("type", "restriction"), ("restriction:hgv", "only_straight_on")]);
    b.ds.finish_load();
    let a = junction::analyze(&b.ds, c);
    let from_south = arm(&b.ds, &a, 180.0);
    let turn = |bearing| a.turns.iter().find(|t| t.from == from_south && t.to == arm(&b.ds, &a, bearing)).unwrap();
    assert_eq!(turn(270.0).partial, ["no_left_turn, none (bus)"], "left: not for everyone");
    assert_eq!(a.restrictions.iter().find(|x| x.value.is_none() && x.detail.is_some()).unwrap().partial_rule, junction::Rule::Other, "no_entry@ isn't a no_ turn");
    assert!(turn(0.0).partial.is_empty(), "a restriction that says nothing limits nothing");
    let from_west = arm(&b.ds, &a, 270.0);
    assert!(a.turns.iter().filter(|t| t.from == from_west).all(|t| t.partial.is_empty()), "an only_ without its to limits nothing");
}
