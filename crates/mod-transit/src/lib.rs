pub mod checks;
pub mod edit;
pub mod master;
pub mod others;
pub mod routing;
pub mod panel;
pub mod route;
pub mod tools;

use mapache_core::{DataSet, Prim, RelIdx};
use mapache_editor::module::{Button, Inspector, MapMode, Module, ModuleInfo, Row, Status};
use serde_json::json;

pub struct PublicTransport;

impl Module for PublicTransport {
    fn info(&self) -> ModuleInfo {
        ModuleInfo { id: "pt", name: "Public transport", description: "Checks, member sorting and a route summary for bus routes (PTv2)", opt_in: true, early: true }
    }

    fn tools(&self) -> Vec<Box<dyn mapache_tools::Tool>> {
        vec![Box::new(tools::NewRoute), Box::new(tools::SortRoute), Box::new(tools::FixRoles), Box::new(tools::FillGaps), Box::new(tools::ExtendRoute), Box::new(tools::ReverseRoute), Box::new(tools::CreateMaster), Box::new(tools::CreateReturn)]
    }

    fn checks(&self) -> Vec<mapache_validator::Check> {
        vec![checks::check]
    }

    fn check_catalog(&self) -> Vec<(&'static str, &'static str)> {
        vec![
            ("pt_version", "Route without public_transport:version=2"),
            ("pt_tags", "Route missing tags"),
            ("pt_roles", "Wrong member roles"),
            ("pt_no_master", "Route not in a route master"),
            ("pt_no_ways", "Route without ways"),
            ("pt_no_stops", "Route without stops"),
            ("pt_gaps", "Route has gaps"),
            ("pt_oneway", "Route goes against a one-way street"),
            ("pt_not_for_bus", "Route uses ways buses can't"),
            ("pt_stop_off_route", "Stop position not on the route"),
            ("pt_order", "Stops out of order"),
            ("pt_stop_area_name", "Stop area without name"),
            ("pt_stop_area_roles", "Wrong roles in stop area"),
            ("pt_stop_area_duplicate", "Same member twice in a stop area or group"),
            ("pt_master_member", "Route master member is not a route"),
            ("pt_master_mode", "Route type differs from its route master"),
            ("pt_master_ref", "Route ref differs from its route master"),
        ]
    }

    fn inspect(&self, ds: &DataSet, sel: &[Prim]) -> Option<Inspector> {
        sel.iter().find_map(|&p| {
            let Prim::Relation(r) = p else { return None };
            if !ds.is_live(p) {
                return None;
            }
            if route::is_route(ds, r) {
                Some(inspect_route(ds, r))
            } else if route::is_route_master(ds, r) {
                Some(others::master(ds, r))
            } else if route::is_stop_area(ds, r) {
                Some(others::stop_area(ds, r))
            } else if route::is_stop_area_group(ds, r) {
                Some(others::group(ds, r))
            } else {
                None
            }
        })
    }
}

fn inspect_route(ds: &DataSet, r: RelIdx) -> Inspector {
    let rp = Prim::Relation(r);
    let title = match (ds.tag(rp, "ref"), ds.tag(rp, "name")) {
        (Some(rf), None) if ds.from_to(r).is_none() => format!("Route {rf}"),
        _ => others::named(ds, rp).unwrap_or_else(|| "Route".into()),
    };
    if route::is_ptv1(ds, r) {
        return Inspector { title, summary: String::new(), rows: vec![Row::new("info", "PTv1 route: not checked", Status::Info, vec![])], ..Default::default() };
    }
    let a = route::analyze(ds, r);
    let stops = a.stops.iter().filter(|s| s.2 == route::Role::Stop).count();
    let platforms = a.stops.len() - stops;
    let summary = format!("{stops} stops · {platforms} platforms · {ways} ways · {km} km", ways = a.ways.len(), km = route::km(a.length_m, a.length_partial));
    let ways = |v: &[mapache_core::WayIdx]| v.iter().map(|&w| Prim::Way(w)).collect::<Vec<_>>();
    let mut rows = Vec::new();
    if a.incomplete {
        rows.push(Row::new("cloud-download", "Some members aren't downloaded, so checks are partial", Status::Info, vec![]));
    }
    if ds.tag(rp, "public_transport:version") != Some("2") {
        rows.push(Row::new("tag", "Not marked public_transport:version=2", Status::Warning, vec![rp]));
    }
    if !a.missing_tags.is_empty() {
        rows.push(Row::new("tag", format!("Missing tags: {tags}", tags = a.missing_tags.join(", ")), Status::Warning, vec![rp]));
    }
    if !a.incomplete {
        rows.push(match (a.ways.is_empty(), a.gaps.len()) {
            (true, _) => Row::new("route", "No ways yet", Status::Warning, vec![]),
            (false, 0) => Row::new("route", "The ways connect", Status::Ok, vec![]),
            (false, n) => Row::new("route", mapache_editor::trn("{n} gap between ways", "{n} gaps between ways", n), Status::Error, a.gaps.iter().flat_map(|&(x, y)| [Prim::Way(x), Prim::Way(y)]).collect()),
        });
        rows.push(if a.stops.is_empty() {
            Row::new("map-pin", "No stops yet", Status::Warning, vec![])
        } else if a.stops_after_ways || !a.out_of_order.is_empty() {
            Row::new("map-pin", "Stops out of order", Status::Warning, a.out_of_order.clone())
        } else {
            Row::new("map-pin", "Stops in order", Status::Ok, vec![])
        });
        if !a.against_oneway.is_empty() {
            let n = a.against_oneway.len();
            rows.push(Row::new("arrow-right", mapache_editor::trn("{n} way against one-way", "{n} ways against one-way", n), Status::Warning, ways(&a.against_oneway)));
        }
        if !a.not_for_mode.is_empty() {
            let n = a.not_for_mode.len();
            rows.push(Row::new("ban", mapache_editor::trn("{n} way buses can't use", "{n} ways buses can't use", n), Status::Warning, ways(&a.not_for_mode)));
        }
        if !a.stops_off_route.is_empty() {
            let n = a.stops_off_route.len();
            rows.push(Row::new("map-pin-off", mapache_editor::trn("{n} stop position off the route", "{n} stop positions off the route", n), Status::Warning, a.stops_off_route.clone()));
        }
    }
    rows.push(if a.wrong_roles.is_empty() {
        Row::new("tag", "Roles are right", Status::Ok, vec![])
    } else {
        let n = a.wrong_roles.len();
        Row::new("tag", mapache_editor::trn("{n} wrong role", "{n} wrong roles", n), Status::Warning, a.wrong_roles.iter().map(|x| x.1).collect())
    });
    let masters: Vec<RelIdx> = ds.relations_of(rp).iter().copied().filter(|&m| route::is_route_master(ds, m)).collect();
    rows.push(match masters.first() {
        Some(&m) => {
            let name = ds.name_or_ref(Prim::Relation(m)).unwrap_or("?");
            Row::new("folder-tree", format!("In route master {name}"), Status::Ok, vec![Prim::Relation(m)])
        }
        None => Row::new("folder-tree", "Not in a route master", Status::Info, vec![]),
    });
    let mut buttons = Vec::new();
    if a.incomplete {
        let rid = ds.osm_id(rp).to_string();
        buttons.push(Button { label: "Download members".into(), icon: "cloud-download", action: "relation.download_members".into(), params: json!({ "ids": [rid] }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    if !a.incomplete && (a.stops_after_ways || !a.out_of_order.is_empty() || checks::sorting_helps(ds, r, &a)) {
        buttons.push(Button { label: "Sort members".into(), icon: "arrow-down-up", action: "tool.pt_sort_route".into(), params: json!({}), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    if !a.incomplete && !a.gaps.is_empty() {
        buttons.push(Button { label: "Fill gaps".into(), icon: "wand-sparkles", action: "tool.pt_fill_gaps".into(), params: json!({}), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    if !a.wrong_roles.is_empty() {
        buttons.push(Button { label: "Fix roles".into(), icon: "tag", action: "tool.pt_fix_roles".into(), params: json!({}), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    let stops = panel::stop_list(ds, r, &a);
    let ways = panel::way_list(ds, r, &a);
    let marks = panel::marks(ds, &a, &stops);
    if !a.incomplete && !(a.ways.is_empty() && a.stops.is_empty()) {
        buttons.push(Button { label: "Reverse".into(), icon: "arrow-left-right", action: "tool.pt_reverse_route".into(), params: json!({}), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
        if !master::has_return(ds, r) {
            buttons.push(Button { label: "Create return route".into(), icon: "arrow-right-left", action: "tool.pt_create_return".into(), params: json!({}), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
        }
    }
    if masters.is_empty() {
        buttons.push(Button { label: "Create line".into(), icon: "folder-plus", action: "tool.pt_create_master".into(), params: json!({}), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    let map_mode = (!a.incomplete).then(|| MapMode {
        label: "Edit on the map".into(),
        icon: "mouse-pointer-click",
        hint: "Click stops in order, or a street to go along · Backspace undoes · Enter finishes".into(),
        action: "tool.pt_extend_route".into(),
        anywhere: false,
        start: a.ways.is_empty() && a.stops.len() <= 1,
        once: false,
    });
    Inspector { title, summary, rows, buttons, lists: vec![stops, ways], marks, replaces_members: true, map_modes: map_mode.into_iter().collect(), ..Default::default() }
}

#[cfg(test)]
mod tests;
