use mapache_core::{DataSet, Prim, RelIdx};
use mapache_editor::module::{Button, Inspector, Item, List, Mark, Row, Status};
use serde_json::json;

use crate::route::{self, Role};

pub(crate) fn named(ds: &DataSet, p: Prim) -> Option<String> {
    ds.tag(p, "name").map(str::to_string).or_else(|| ds.title(p))
}

fn name_of(ds: &DataSet, p: Prim) -> String {
    named(ds, p).unwrap_or_else(|| ds.osm_id(p).to_string())
}

fn inspector(title: String, summary: String, rows: Vec<Row>, buttons: Vec<Button>, lists: Vec<List>, marks: Vec<Mark>) -> Inspector {
    Inspector { title, summary, rows, buttons, lists, marks, replaces_members: true, ..Default::default() }
}

fn duplicate_rows(ds: &DataSet, r: RelIdx, rows: &mut Vec<Row>, buttons: &mut Vec<Button>) {
    let d = route::duplicate_members(ds, r);
    if let Some(fix) = crate::checks::duplicates_fix(ds, r, &d) {
        rows.push(Row::new("copy", mapache_editor::trn("{n} extra copy", "{n} extra copies", d.extra.len()), Status::Error, d.removable(ds, r)));
        buttons.push(Button { label: fix.label, icon: "copy-x", action: fix.action, params: fix.params, enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    if !d.conflicting.is_empty() {
        rows.push(Row::new("copy", "Same member twice with different roles", Status::Error, d.conflicting.into_iter().filter(|&p| ds.is_live(p)).collect()));
    }
}

fn route_item(ds: &DataSet, r: RelIdx) -> Item {
    let p = Prim::Relation(r);
    let a = route::analyze(ds, r);
    let mut parts: Vec<String> = Vec::new();
    parts.extend(ds.from_to(r).filter(|_| ds.tag(p, "name").is_some()));
    let (status, problem) = if a.incomplete {
        (Status::Info, Some("members not downloaded"))
    } else if !a.gaps.is_empty() {
        (Status::Error, Some("has gaps"))
    } else if a.stops_after_ways || !a.out_of_order.is_empty() || !a.wrong_roles.is_empty() || !a.against_oneway.is_empty() {
        (Status::Warning, Some("has problems"))
    } else {
        (Status::Ok, None)
    };
    if !a.incomplete {
        parts.push(format!("{n} stops", n = crate::panel::stop_groups(ds, &a).len()));
        parts.push(format!("{km} km", km = crate::route::km(a.length_m, a.length_partial)));
    }
    if let Some(p) = problem {
        parts.push(p.to_string());
    }
    let icon = if route::is_route(ds, r) { "route" } else { "circle-help" };
    Item { icon, badge: String::new(), text: name_of(ds, p), detail: parts.join(" · "), status, prims: vec![p], buttons: Vec::new() }
}

fn route_paths(ds: &DataSet, routes: &[RelIdx]) -> Vec<Mark> {
    let mut marks = Vec::new();
    for &r in routes {
        let a = route::analyze(ds, r);
        let mut start = 0;
        for &b in a.breaks.iter().chain(std::iter::once(&a.chain.len())) {
            if b > start + 1 {
                marks.push(Mark::Path { points: a.chain[start..b].iter().map(|&n| [ds.coord(n).lat(), ds.coord(n).lon()]).collect() });
            }
            start = b;
        }
    }
    marks
}

pub fn master(ds: &DataSet, m: RelIdx) -> Inspector {
    let mp = Prim::Relation(m);
    let members: Vec<Prim> = ds.relation(m).members.iter().map(|x| x.prim).collect();
    let routes: Vec<RelIdx> = members.iter().filter_map(|&p| if let Prim::Relation(r) = p { (ds.is_live(p) && route::is_route(ds, r)).then_some(r) } else { None }).collect();
    let others: Vec<Prim> = members.iter().copied().filter(|&p| !matches!(p, Prim::Relation(r) if ds.is_live(p) && route::is_route(ds, r))).collect();
    let summary = mapache_editor::trn("{n} route", "{n} routes", routes.len());
    let mut rows = Vec::new();
    if ds.tag(mp, "name").is_none() && ds.tag(mp, "ref").is_none() {
        rows.push(Row::new("tag", "No name or ref", Status::Warning, vec![mp]));
    }
    for key in ["route_master", "ref", "network", "operator", "colour"] {
        let Some(want) = ds.tag(mp, key) else { continue };
        let route_key = if key == "route_master" { "route" } else { key };
        let differ: Vec<Prim> = routes.iter().map(|&r| Prim::Relation(r)).filter(|&p| ds.tag(p, route_key).is_some_and(|v| v != want)).collect();
        if !differ.is_empty() {
            rows.push(Row::new("tag", format!("{route_key} differs in some routes"), Status::Warning, differ));
        }
    }
    let not_downloaded = members.iter().filter(|&&p| !ds.is_live(p)).count();
    if not_downloaded > 0 {
        rows.push(Row::new("cloud-download", "Some routes aren't downloaded", Status::Info, vec![]));
    }
    let wrong: Vec<Prim> = others.iter().copied().filter(|&p| !matches!(p, Prim::Relation(_)) || ds.is_live(p)).collect();
    if !wrong.is_empty() {
        rows.push(Row::new("circle-help", "Members that aren't routes", Status::Warning, wrong));
    }
    match routes.len() {
        0 => rows.push(Row::new("route", "No routes yet", Status::Warning, vec![])),
        1 => rows.push(Row::new("route", "Only one direction", Status::Info, vec![])),
        _ => rows.push(Row::new("route", "The routes agree with the line", Status::Ok, vec![])),
    }
    if rows.iter().any(|r| r.status == Status::Warning) {
        rows.retain(|r| r.text != "The routes agree with the line");
    }
    let mut buttons = Vec::new();
    if not_downloaded > 0 {
        buttons.push(Button { label: "Download members".into(), icon: "cloud-download", action: "relation.download_members".into(), params: json!({ "ids": [ds.osm_id(mp).to_string()] }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    let mid = ds.osm_id(mp).to_string();
    let index_of = |r: RelIdx| ds.relation(m).members.iter().position(|x| x.prim == Prim::Relation(r)).unwrap_or(0);
    let items = routes
        .iter()
        .map(|&r| {
            let mut item = route_item(ds, r);
            let rid = ds.osm_id(Prim::Relation(r)).to_string();
            item.buttons = vec![
                Button {
                    label: if crate::master::has_return(ds, r) { "Create return route (the line has one)".into() } else { "Create return route".into() },
                    icon: "arrow-right-left",
                    action: "tool.pt_create_return".into(),
                    params: json!({ "route": rid }),
                    enabled: item.status != Status::Info && !crate::master::has_return(ds, r),
                    hint: String::new(),
                    new_row: false,
                    marks: Vec::new(),
                    preview: false,
                },
                Button { label: "Remove from the line".into(), icon: "x", action: "relation.remove_members".into(), params: json!({ "relation": mid, "indices": [index_of(r)] }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false },
            ];
            item
        })
        .collect();
    let mut lists = vec![List { id: "pt.routes", title: "Routes".into(), count: routes.len(), items, opens: false }];
    let others = crate::master::candidates(ds, m);
    if !others.is_empty() {
        let items = others
            .iter()
            .map(|&r| {
                let mut item = route_item(ds, r);
                item.buttons = vec![Button { label: "Add to the line".into(), icon: "plus", action: "relation.add_member".into(), params: json!({ "relation": mid, "ids": [ds.osm_id(Prim::Relation(r)).to_string()] }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false }];
                item
            })
            .collect();
        lists.push(List { id: "pt.candidates", title: "Routes that could join".into(), count: others.len(), items, opens: false });
    }
    inspector(name_of(ds, mp), summary, rows, buttons, lists, route_paths(ds, &routes))
}

pub fn stop_area(ds: &DataSet, s: RelIdx) -> Inspector {
    let sp = Prim::Relation(s);
    let members = &ds.relation(s).members;
    let kind = |p: Prim| match route::guess_role(ds, p) {
        Some("stop") => Role::Stop,
        Some("platform") => Role::Platform,
        _ => Role::Other,
    };
    let live: Vec<(usize, Prim)> = members.iter().enumerate().filter(|(_, m)| ds.is_live(m.prim)).map(|(i, m)| (i, m.prim)).collect();
    let count = |k: Role| live.iter().filter(|(_, p)| kind(*p) == k).count();
    let (stops, platforms, other) = (count(Role::Stop), count(Role::Platform), count(Role::Other));
    let summary = format!("{stops} stop positions · {platforms} platforms · {other} other");
    let wrong = route::stop_area_wrong_roles(ds, s);
    let routes = route::routes_at(ds, sp);
    let mut rows = Vec::new();
    if ds.tag(sp, "name").is_none() {
        rows.push(Row::new("tag", "No name", Status::Warning, vec![sp]));
    }
    if platforms == 0 && !live.is_empty() {
        rows.push(Row::new("map-pin", "No platform", Status::Info, vec![]));
    }
    rows.push(if wrong.is_empty() {
        Row::new("tag", "Roles are right", Status::Ok, vec![])
    } else {
        Row::new("tag", mapache_editor::trn("{n} wrong role", "{n} wrong roles", wrong.len()), Status::Warning, wrong.iter().map(|x| x.1).collect())
    });
    if live.len() < members.len() {
        rows.push(Row::new("cloud-download", "Some members aren't downloaded", Status::Info, vec![]));
    }
    let mut buttons = Vec::new();
    duplicate_rows(ds, s, &mut rows, &mut buttons);
    if !wrong.is_empty() {
        buttons.push(Button { label: "Fix roles".into(), icon: "tag", action: "tool.pt_fix_roles".into(), params: json!({}), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    if live.len() < members.len() {
        buttons.push(Button { label: "Download members".into(), icon: "cloud-download", action: "relation.download_members".into(), params: json!({ "ids": [ds.osm_id(sp).to_string()] }), enabled: true, hint: String::new(), new_row: false, marks: Vec::new(), preview: false });
    }
    let bad: rustc_hash::FxHashSet<usize> = wrong.iter().map(|x| x.0).collect();
    let member_items = live
        .iter()
        .map(|&(i, p)| {
            let (icon, what) = match kind(p) {
                Role::Stop => ("circle-dot", "stop position"),
                Role::Platform => ("map-pin", "platform"),
                _ => match ds.tag(p, "railway").or(ds.tag(p, "public_transport")) {
                    Some("station") => ("building", "station"),
                    Some("subway_entrance") | Some("train_station_entrance") => ("door-open", "entrance"),
                    _ => ("circle", "other"),
                },
            };
            let (status, detail) = if bad.contains(&i) { (Status::Warning, format!("{what} · wrong role")) } else { (Status::Info, what.to_string()) };
            Item { icon, badge: String::new(), text: name_of(ds, p), detail, status, prims: vec![p], buttons: Vec::new() }
        })
        .collect();
    let lists = vec![
        List { id: "pt.area.members", title: "Stop area members".into(), count: live.len(), items: member_items, opens: false },
        List { id: "pt.area.routes", title: "Routes calling here".into(), count: routes.len(), items: routes.iter().map(|&r| route_item(ds, r)).collect(), opens: false },
    ];
    inspector(name_of(ds, sp), summary, rows, buttons, lists, Vec::new())
}

pub fn group(ds: &DataSet, g: RelIdx) -> Inspector {
    let gp = Prim::Relation(g);
    let members = &ds.relation(g).members;
    let mut rows = Vec::new();
    let mut items = Vec::new();
    for m in members {
        if !ds.is_live(m.prim) {
            continue;
        }
        let is_area = matches!(m.prim, Prim::Relation(r) if route::is_stop_area(ds, r));
        let routes = route::routes_at(ds, m.prim).len();
        let detail = if is_area { mapache_editor::trn("{n} route", "{n} routes", routes) } else { "not a stop area".to_string() };
        items.push(Item { icon: if is_area { "map-pin" } else { "circle-help" }, badge: String::new(), text: name_of(ds, m.prim), detail, status: if is_area { Status::Info } else { Status::Warning }, prims: vec![m.prim], buttons: Vec::new() });
    }
    if items.iter().any(|i| i.status == Status::Warning) {
        rows.push(Row::new("circle-help", "Members that aren't stop areas", Status::Warning, items.iter().filter(|i| i.status == Status::Warning).flat_map(|i| i.prims.clone()).collect()));
    }
    let mut buttons = Vec::new();
    duplicate_rows(ds, g, &mut rows, &mut buttons);
    let n = items.len();
    let summary = mapache_editor::trn("{n} stop area", "{n} stop areas", n);
    let list = List { id: "pt.group", title: "Stop areas".into(), count: n, items, opens: false };
    inspector(name_of(ds, gp), summary, rows, buttons, vec![list], Vec::new())
}
