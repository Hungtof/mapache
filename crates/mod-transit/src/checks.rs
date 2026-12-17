use mapache_core::{DataSet, Prim, RelIdx};
use mapache_validator::{issue, Fix, Issue, Severity};
use serde_json::json;

use crate::route::{self, Analysis};

pub fn check(ds: &DataSet, p: Prim, out: &mut Vec<Issue>) {
    let Prim::Relation(r) = p else { return };
    if route::is_route(ds, r) && !route::is_ptv1(ds, r) {
        route_checks(ds, r, out);
    } else if route::is_route_master(ds, r) {
        master_checks(ds, r, out);
    } else if route::is_stop_area(ds, r) {
        stop_area_checks(ds, r, out);
    } else if route::is_stop_area_group(ds, r) {
        duplicate_checks(ds, r, out);
    }
}

fn duplicate_checks(ds: &DataSet, r: RelIdx, out: &mut Vec<Issue>) {
    let d = route::duplicate_members(ds, r);
    let group = route::is_stop_area_group(ds, r);
    if !d.extra.is_empty() {
        let message = if group { "Stop area group has the same member twice" } else { "Stop area has the same member twice" };
        let detail = mapache_editor::trn("{n} extra copy", "{n} extra copies", d.extra.len());
        out.push(issue(Severity::Error, "pt_stop_area_duplicate", message, detail, with_route(r, d.removable(ds, r)), duplicates_fix(ds, r, &d)));
    }
    if !d.conflicting.is_empty() {
        let message = if group { "Stop area group has the same member twice with different roles" } else { "Stop area has the same member twice with different roles" };
        out.push(issue(Severity::Error, "pt_stop_area_duplicate", message, "remove the copy with the wrong role".into(), with_route(r, d.conflicting.iter().copied().filter(|&p| ds.is_live(p))), None));
    }
}

pub(crate) fn duplicates_fix(ds: &DataSet, r: RelIdx, d: &route::Duplicates) -> Option<Fix> {
    (!d.extra.is_empty()).then(|| Fix::new("Remove the extra copies", "relation.remove_members", json!({ "relation": ds.osm_id(Prim::Relation(r)).to_string(), "indices": d.extra })))
}

fn stop_area_checks(ds: &DataSet, r: RelIdx, out: &mut Vec<Issue>) {
    duplicate_checks(ds, r, out);
    let p = Prim::Relation(r);
    if ds.tag(p, "name").is_none() {
        out.push(issue(Severity::Warning, "pt_stop_area_name", "Stop area without name", String::new(), vec![p], None).on_key("name"));
    }
    let wrong = route::stop_area_wrong_roles(ds, r);
    if !wrong.is_empty() {
        let n = wrong.len();
        let detail = mapache_editor::trn("{n} wrong role", "{n} wrong roles", n);
        out.push(issue(Severity::Warning, "pt_stop_area_roles", "Wrong roles in stop area", detail, vec![p], roles_fix()));
    }
}

pub(crate) fn sort_fix() -> Option<Fix> {
    Some(Fix::new("Sort members", "tool.pt_sort_route", json!({})))
}

pub(crate) fn roles_fix() -> Option<Fix> {
    Some(Fix::new("Fix roles", "tool.pt_fix_roles", json!({})))
}

pub(crate) fn version_fix() -> Option<Fix> {
    mapache_validator::set_tags_fix(json!({ "public_transport:version": "2" }), "Set version 2")
}

pub(crate) fn sorting_helps(ds: &DataSet, r: RelIdx, a: &Analysis) -> bool {
    !a.incomplete && route::analyze_members(ds, r, &route::sorted_members(ds, r)).gaps.len() < a.gaps.len()
}

fn with_route(r: RelIdx, more: impl IntoIterator<Item = Prim>) -> Vec<Prim> {
    std::iter::once(Prim::Relation(r)).chain(more).collect()
}

fn route_checks(ds: &DataSet, r: RelIdx, out: &mut Vec<Issue>) {
    let rp = Prim::Relation(r);
    let a = route::analyze(ds, r);
    if ds.tag(rp, "public_transport:version") != Some("2") {
        out.push(issue(Severity::Warning, "pt_version", "Route without public_transport:version=2", "PTv2 puts stops and platforms first, then the ways in travel order".into(), vec![rp], version_fix()));
    }
    if !a.missing_tags.is_empty() {
        out.push(issue(Severity::Warning, "pt_tags", "Route missing tags", a.missing_tags.join(", "), vec![rp], None).on_key(a.missing_tags[0]));
    }
    if !a.wrong_roles.is_empty() {
        let n = a.wrong_roles.len();
        out.push(issue(Severity::Warning, "pt_roles", "Wrong member roles", mapache_editor::trn("{n} wrong role", "{n} wrong roles", n), with_route(r, a.wrong_roles.iter().map(|x| x.1)), roles_fix()));
    }
    if !ds.relations_of(rp).iter().any(|&m| route::is_route_master(ds, m)) {
        let fix = Some(Fix::new("Create line", "tool.pt_create_master", json!({})));
        out.push(issue(Severity::Info, "pt_no_master", "Route not in a route master", "a route_master groups the directions and variants of a line".into(), vec![rp], fix));
    }
    if a.incomplete {
        return;
    }
    if a.ways.is_empty() {
        out.push(issue(Severity::Warning, "pt_no_ways", "Route without ways", "add the ways the vehicle drives along".into(), vec![rp], None));
    }
    if a.stops.is_empty() {
        out.push(issue(Severity::Warning, "pt_no_stops", "Route without stops", "add its stops and platforms".into(), vec![rp], None));
    }
    if !a.gaps.is_empty() {
        let n = a.gaps.len();
        let fix = if sorting_helps(ds, r, &a) { sort_fix() } else { Some(Fix::new("Fill gaps", "tool.pt_fill_gaps", json!({}))) };
        out.push(issue(Severity::Warning, "pt_gaps", "Route has gaps", mapache_editor::trn("{n} gap between ways", "{n} gaps between ways", n), with_route(r, a.gaps.iter().flat_map(|&(x, y)| [Prim::Way(x), Prim::Way(y)])), fix));
    }
    if !a.against_oneway.is_empty() {
        let n = a.against_oneway.len();
        out.push(issue(Severity::Warning, "pt_oneway", "Route goes against a one-way street", mapache_editor::trn("{n} way against one-way", "{n} ways against one-way", n), with_route(r, a.against_oneway.iter().map(|&w| Prim::Way(w))), None));
    }
    if !a.not_for_mode.is_empty() {
        let n = a.not_for_mode.len();
        out.push(issue(Severity::Warning, "pt_not_for_bus", "Route uses ways buses can't", mapache_editor::trn("{n} way buses can't use", "{n} ways buses can't use", n), with_route(r, a.not_for_mode.iter().map(|&w| Prim::Way(w))), None));
    }
    if !a.stops_off_route.is_empty() {
        let n = a.stops_off_route.len();
        out.push(issue(Severity::Warning, "pt_stop_off_route", "Stop position not on the route", mapache_editor::trn("{n} stop position off the route", "{n} stop positions off the route", n), with_route(r, a.stops_off_route.iter().copied()), None));
    }
    if a.stops_after_ways || !a.out_of_order.is_empty() {
        out.push(issue(Severity::Warning, "pt_order", "Stops out of order", "stops and platforms go first, in travel order".into(), with_route(r, a.out_of_order.iter().copied()), sort_fix()));
    }
}

fn master_checks(ds: &DataSet, r: RelIdx, out: &mut Vec<Issue>) {
    let mp = Prim::Relation(r);
    let mode = ds.tag(mp, "route_master");
    let members = &ds.relation(r).members;
    let strays: Vec<usize> = members
        .iter()
        .enumerate()
        .filter(|(_, m)| match m.prim {
            Prim::Relation(c) => ds.is_live(m.prim) && !route::is_route(ds, c),
            _ => true,
        })
        .map(|(i, _)| i)
        .collect();
    if !strays.is_empty() {
        let fix = Fix::new("Remove them from the route master", "relation.remove_members", json!({ "relation": ds.osm_id(mp).to_string(), "indices": strays }));
        out.push(issue(Severity::Warning, "pt_master_member", "Route master has members that aren't routes", format!("{} of {} members; stations and stops go in stop areas", strays.len(), members.len()), std::iter::once(mp).chain(strays.iter().map(|&i| members[i].prim)).collect(), Some(fix)));
    }
    for m in members {
        let Prim::Relation(c) = m.prim else { continue };
        if !ds.is_live(m.prim) || !route::is_route(ds, c) {
            continue;
        }
        let cp = Prim::Relation(c);
        if let (Some(a), Some(b)) = (mode, ds.tag(cp, "route"))
            && a != b
        {
            out.push(issue(Severity::Warning, "pt_master_mode", "Route type differs from its route master", format!("route_master={a}, route={b}"), vec![mp, cp], None));
        }
        if let (Some(a), Some(b)) = (ds.tag(mp, "ref"), ds.tag(cp, "ref"))
            && a != b
        {
            out.push(issue(Severity::Warning, "pt_master_ref", "Route ref differs from its route master", format!("route {b}, route master {a}"), vec![mp, cp], None).on_key("ref"));
        }
    }
}
