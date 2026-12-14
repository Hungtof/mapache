use mapache_core::{Command, DataSet, Edit, Member, Prim};
use mapache_tools::{Category, Output, ParamKind, ParamSpec, Tool, ToolInfo};
use serde_json::Value;

use crate::route;

fn route_ready(ds: &DataSet, sel: &[Prim]) -> Result<mapache_core::RelIdx, String> {
    let r = route::selected_route(ds, sel).ok_or("Select a public transport route")?;
    if ds.relation(r).members.iter().any(|m| !ds.is_live(m.prim)) {
        return Err("Download the route's members first".into());
    }
    Ok(r)
}

pub struct SortRoute;

impl Tool for SortRoute {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "pt_sort_route",
            icon: "arrow-down-up",
            name: "Sort route members",
            description: "Stops and platforms first in travel order, then the ways end to end (PTv2)",
            category: Category::Transit,
            shortcut: None,
            params: Vec::new(),
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        route_ready(ds, sel).map(|_| ())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        let r = route_ready(ds, sel)?;
        let members = route::sorted_members(ds, r);
        if members == ds.relation(r).members {
            return Err("The route is already in order".into());
        }
        let mut cmd = Command::new("Sort route members");
        cmd.push(Edit::Members { rel: r, members });
        Ok(Output::new(cmd))
    }
}

fn roles_target(ds: &DataSet, sel: &[Prim]) -> Result<(mapache_core::RelIdx, Vec<(usize, Prim, &'static str)>), String> {
    if let Some(r) = route::selected_route(ds, sel) {
        return Ok((r, route::analyze(ds, r).wrong_roles));
    }
    let area = sel.iter().find_map(|&p| match p {
        Prim::Relation(r) if ds.is_live(p) && route::is_stop_area(ds, r) => Some(r),
        _ => None,
    });
    let r = area.ok_or("Select a public transport route or stop area")?;
    Ok((r, route::stop_area_wrong_roles(ds, r)))
}

pub struct FixRoles;

impl Tool for FixRoles {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "pt_fix_roles",
            icon: "tag",
            name: "Fix route roles",
            description: "Give stops, platforms and ways (in routes and stop areas) the PTv2 roles their tags call for",
            category: Category::Transit,
            shortcut: None,
            params: Vec::new(),
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let (_, wrong) = roles_target(ds, sel)?;
        if wrong.is_empty() {
            return Err("The roles are already right".into());
        }
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        self.check(ds, sel)?;
        let (r, wrong) = roles_target(ds, sel)?;
        let mut members: Vec<Member> = ds.relation(r).members.clone();
        for (i, _, role) in wrong {
            members[i].role = ds.intern(role);
        }
        let mut cmd = Command::new("Fix route roles");
        cmd.push(Edit::Members { rel: r, members });
        Ok(Output::new(cmd))
    }
}

pub struct FillGaps;

impl Tool for FillGaps {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "pt_fill_gaps",
            icon: "wand-sparkles",
            name: "Fill route gaps",
            description: "Close each gap with the shortest path over the downloaded streets (respecting one-ways), splitting ways where the route turns",
            category: Category::Transit,
            shortcut: None,
            params: Vec::new(),
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let r = route_ready(ds, sel)?;
        if route::analyze(ds, r).gaps.is_empty() {
            return Err("The route has no gaps".into());
        }
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let r = route_ready(ds, sel)?;
        let which: Option<Vec<usize>> = params.get("gaps").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect());
        let (cmd, _) = crate::edit::fill_gaps(ds, r, which.as_deref())?;
        Ok(Output::new(cmd))
    }
}

pub struct ExtendRoute;

impl Tool for ExtendRoute {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "pt_extend_route",
            icon: "waypoints",
            name: "Extend route",
            description: "Add a way (with the path to it from the route's end) or a stop or platform (where it goes along the route)",
            category: Category::Transit,
            shortcut: None,
            params: Vec::new(),
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        route_ready(ds, sel).map(|_| ())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let r = route_ready(ds, sel)?;
        let target = mapache_tools::prim_param(ds, params, "target")?.ok_or("Click a way, a stop or a platform")?;
        let at = mapache_tools::latlon_param(params, "at")?;
        let at = at.or_else(|| crate::route::place(ds, target)).ok_or("Click a way, a stop or a platform")?;
        let cmd = crate::edit::extend(ds, r, target, at)?;
        Ok(Output::new(cmd))
    }
}

pub const VEHICLES: &[(&str, &str)] = &[
    ("bus", "Bus"),
    ("trolleybus", "Trolleybus"),
    ("minibus", "Minibus"),
    ("share_taxi", "Share taxi"),
    ("tram", "Tram"),
    ("train", "Train"),
    ("subway", "Subway"),
    ("light_rail", "Light rail"),
    ("monorail", "Monorail"),
    ("ferry", "Ferry"),
];

pub struct NewRoute;

impl NewRoute {
    fn start(ds: &DataSet, sel: &[Prim]) -> Result<Option<(Prim, &'static str)>, String> {
        let live: Vec<Prim> = sel.iter().copied().filter(|&p| ds.is_live(p)).collect();
        match live.as_slice() {
            [] => Ok(None),
            [p] => match route::guess_role(ds, *p) {
                Some(role @ ("stop" | "platform")) => Ok(Some((*p, role))),
                _ => Err("Select nothing, or the stop the route starts at".into()),
            },
            _ => Err("Select nothing, or the stop the route starts at".into()),
        }
    }
}

impl Tool for NewRoute {
    fn info(&self) -> ToolInfo {
        let text = |name, label| ParamSpec { name, label, kind: ParamKind::Text { default: "" } };
        ToolInfo {
            id: "pt_new_route",
            icon: "route",
            name: "New route",
            description: "A public transport route (PTv2) to trace stop by stop on the map",
            category: Category::Transit,
            shortcut: None,
            params: vec![
                ParamSpec { name: "vehicle", label: "Vehicle", kind: ParamKind::Choice { default: "bus", options: VEHICLES } },
                text("ref", "Number (ref)"),
                text("network", "Network"),
                text("operator", "Operator"),
                text("colour", "Color"),
            ],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        Self::start(ds, sel).map(|_| ())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let start = Self::start(ds, sel)?;
        let info = self.info();
        let get = |k| mapache_tools::param_str(&info, params, k);
        let vehicle = get("vehicle");
        if !VEHICLES.iter().any(|v| v.0 == vehicle) {
            return Err(format!("Unknown vehicle: {vehicle}"));
        }
        let (rf, network, operator, colour) = (get("ref"), get("network"), get("operator"), get("colour"));
        let from = start.and_then(|(p, _)| ds.tag(p, "name").map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)).unwrap_or_default();
        let mut tags: Vec<(&str, &str)> = vec![("type", "route"), ("route", &vehicle), ("public_transport:version", "2")];
        for (k, v) in [("ref", &rf), ("network", &network), ("operator", &operator), ("colour", &colour), ("from", &from)] {
            if !v.is_empty() {
                tags.push((k, v));
            }
        }
        let mut cmd = Command::new("New route");
        let t = ds.make_tags(tags);
        let members = start.map(|(p, role)| Member { prim: p, role: ds.intern(role) }).into_iter().collect();
        let r = cmd.add_relation_tagged(ds, t, members);
        Ok(Output { command: cmd, select: Some(vec![Prim::Relation(r)]) })
    }
}

pub struct ReverseRoute;

impl Tool for ReverseRoute {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "pt_reverse_route",
            icon: "arrow-left-right",
            name: "Reverse route",
            description: "Stops and ways in the opposite order, from and to swapped",
            category: Category::Transit,
            shortcut: None,
            params: Vec::new(),
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        route_ready(ds, sel).map(|_| ())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        let r = route_ready(ds, sel)?;
        Ok(Output::new(crate::edit::reverse(ds, r)?))
    }
}

fn routes_for(ds: &DataSet, sel: &[Prim], params: &Value) -> Result<Vec<mapache_core::RelIdx>, String> {
    match mapache_tools::prim_param(ds, params, "route")? {
        Some(Prim::Relation(r)) if route::is_route(ds, r) => return Ok(vec![r]),
        Some(p) => return Err(format!("{} isn't a public transport route", ds.osm_id(p))),
        None => {}
    }
    Ok(
    sel.iter()
        .filter_map(|&p| match p {
            Prim::Relation(r) if ds.is_live(p) && route::is_route(ds, r) => Some(r),
            _ => None,
        })
        .collect())
}

pub struct CreateMaster;

impl Tool for CreateMaster {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "pt_create_master",
            icon: "folder-plus",
            name: "Create line",
            description: "A route master for the selected routes (its directions and variants), with the name, ref, network, operator and color they share",
            category: Category::Transit,
            shortcut: None,
            params: Vec::new(),
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if routes_for(ds, sel, &Value::Null).unwrap_or_default().is_empty() {
            return Err("Select the routes of the line".into());
        }
        Ok(())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let routes = routes_for(ds, sel, params)?;
        let (cmd, m) = crate::master::create_master(ds, &routes)?;
        Ok(Output { command: cmd, select: Some(vec![Prim::Relation(m)]) })
    }
}

pub struct CreateReturn;

impl Tool for CreateReturn {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "pt_create_return",
            icon: "arrow-right-left",
            name: "Create return route",
            description: "A new route that runs this one the other way round (stops and ways reversed, from and to swapped), in the same line",
            category: Category::Transit,
            shortcut: None,
            params: Vec::new(),
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        let line = sel.iter().any(|&p| matches!(p, Prim::Relation(r) if ds.is_live(p) && route::is_route_master(ds, r)));
        if routes_for(ds, sel, &Value::Null).unwrap_or_default().len() == 1 || line {
            Ok(())
        } else {
            Err("Select a public transport route".into())
        }
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String> {
        let r = *routes_for(ds, sel, params)?.first().ok_or("Select a public transport route")?;
        let (cmd, back) = crate::master::create_return(ds, r)?;
        Ok(Output { command: cmd, select: Some(vec![Prim::Relation(back)]) })
    }
}
