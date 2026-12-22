mod aim;
pub mod edit;
mod geometry;
pub mod members;
mod relations;
mod route_points;
pub mod topology;
mod transform;
mod util;

use mapache_core::{Command, DataSet, Prim};
use serde_json::Value;

pub use geometry::{offset_line, RoundCorners};
pub use relations::{connect_at, ways_in_order, SortMembers};
pub use util::{bbox, bbox_param, bool_param, collect_nodes, insert_between, PendingWays, lat_lon_params, latlon, latlon_param, node_param, num_param, prim_param, prims_param, remove_nodes_from_way, str_param, u64_param, way_param};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Edit,
    Transform,
    Geometry,
    Topology,
    Relations,
    Transit,
    Panel,
}

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::Edit => "Edit",
            Category::Transform => "Transform",
            Category::Geometry => "Geometry",
            Category::Topology => "Topology",
            Category::Relations => "Relations",
            Category::Transit => "Public transport",
            Category::Panel => "Panels",
        }
    }
}

#[derive(Clone, Debug)]
pub enum ParamKind {
    Number { default: f64, min: f64, max: f64, unit: &'static str },
    Count { min: u32, max: u32, step: u32 },
    Bool { default: bool },
    Text { default: &'static str },
    Choice { default: &'static str, options: &'static [(&'static str, &'static str)] },
}

#[derive(Clone, Debug)]
pub struct ParamSpec {
    pub name: &'static str,
    pub label: &'static str,
    pub kind: ParamKind,
}

#[derive(Clone, Debug)]
pub struct ToolInfo {
    pub id: &'static str,
    pub icon: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub category: Category,
    pub shortcut: Option<&'static str>,
    pub params: Vec<ParamSpec>,
}

pub struct Output {
    pub command: Command,
    pub select: Option<Vec<Prim>>,
}

impl Output {
    pub fn new(command: Command) -> Self {
        Output { command, select: None }
    }
}

pub trait Tool: Send + Sync {
    fn info(&self) -> ToolInfo;
    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String>;
    fn run(&self, ds: &mut DataSet, sel: &[Prim], params: &Value) -> Result<Output, String>;
    fn limits(&self, _ds: &DataSet, _sel: &[Prim], _params: &Value) -> Vec<(&'static str, f64)> {
        Vec::new()
    }
    fn arrow_params(&self) -> [Option<&'static str>; 2] {
        [None, None]
    }
    fn mechanical(&self) -> bool {
        false
    }
}

pub fn check_params(info: &ToolInfo, params: &Value) -> Result<(), String> {
    for p in &info.params {
        let Some(v) = params.get(p.name).filter(|v| !v.is_null()) else { continue };
        if let ParamKind::Count { min, max, step } = p.kind {
            let n = v.as_u64().filter(|&n| (min as u64..=max as u64).contains(&n) && (n - min as u64).is_multiple_of(step as u64));
            if n.is_none() {
                return Err(format!("\"{}\" must be left out (automatic) or one of {min}, {}, … {max}", p.name, min + step));
            }
            continue;
        }
        let ParamKind::Number { min, max, unit, .. } = p.kind else { continue };
        let n = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| format!("\"{}\" must be a number", p.name))?;
        if n < min || n > max {
            let unit = if unit.is_empty() { String::new() } else { format!(" {unit}") };
            return Err(format!("\"{}\" must be between {min} and {max}{unit}", p.name));
        }
    }
    Ok(())
}

pub fn param_f64(info: &ToolInfo, params: &Value, name: &str) -> f64 {
    let default = info
        .params
        .iter()
        .find(|p| p.name == name)
        .map(|p| match p.kind {
            ParamKind::Number { default, .. } => default,
            ParamKind::Bool { default } => default as u8 as f64,
            ParamKind::Count { .. } | ParamKind::Text { .. } | ParamKind::Choice { .. } => 0.0,
        })
        .unwrap_or(0.0);
    params.get(name).and_then(Value::as_f64).unwrap_or(default)
}

pub fn step_count(kind: &ParamKind, now: Option<u32>, up: bool) -> Option<u32> {
    let ParamKind::Count { min, max, step } = *kind else { return now };
    match (now, up) {
        (None, true) => Some(min),
        (None, false) => None,
        (Some(n), true) => Some((n + step).min(max)),
        (Some(n), false) => n.checked_sub(step).filter(|&m| m >= min),
    }
}

pub fn param_count(params: &Value, name: &str) -> Option<u32> {
    params.get(name).and_then(Value::as_u64).map(|n| n as u32)
}

pub fn param_str(info: &ToolInfo, params: &Value, name: &str) -> String {
    let default = info
        .params
        .iter()
        .find(|p| p.name == name)
        .map(|p| match p.kind {
            ParamKind::Text { default } | ParamKind::Choice { default, .. } => default,
            _ => "",
        })
        .unwrap_or("");
    params.get(name).and_then(Value::as_str).unwrap_or(default).trim().to_string()
}

pub fn builtin() -> Vec<Box<dyn Tool>> {
    vec![
        Box::new(edit::Delete),
        Box::new(edit::Purge),
        Box::new(edit::DropDeleted),
        Box::new(edit::MergeInto),
        Box::new(edit::Duplicate),
        Box::new(edit::ExtractPoint),
        Box::new(transform::Move),
        Box::new(transform::Rotate),
        Box::new(transform::Scale),
        Box::new(transform::Mirror),
        Box::new(transform::MirrorVertical),
        Box::new(geometry::AlignLine),
        Box::new(geometry::Distribute),
        Box::new(geometry::AlignCircle),
        Box::new(geometry::CreateCircle),
        Box::new(geometry::Orthogonalize),
        Box::new(geometry::RoundCorners),
        Box::new(geometry::Perpendicular),
        Box::new(geometry::Simplify),
        Box::new(geometry::Reverse),
        Box::new(geometry::Parallel),
        Box::new(geometry::Extrude),
        Box::new(aim::AimDirection),
        Box::new(topology::Split),
        Box::new(topology::Combine),
        Box::new(topology::Merge),
        Box::new(topology::Unglue),
        Box::new(topology::JoinAreas),
        Box::new(topology::SplitArea),
        Box::new(topology::JoinCrossings),
        Box::new(topology::Extend),
        Box::new(topology::Trim),
        Box::new(topology::ConnectEnds),
        Box::new(relations::CreateRelation),
        Box::new(relations::CreateMultipolygon),
        Box::new(relations::UpdateMultipolygon),
        Box::new(relations::SortMembers),
    ]
}

#[cfg(test)]
pub(crate) mod testutil {
    use mapache_core::{DataSet, NodeIdx, Prim, WayIdx};

    pub use mapache_core::testkit::Builder as B;
    pub fn w(w: WayIdx) -> Prim {
        Prim::Way(w)
    }
    pub fn n(n: NodeIdx) -> Prim {
        Prim::Node(n)
    }
    pub fn ground(ds: &DataSet, n: NodeIdx) -> mapache_core::EastNorth {
        crate::util::Local::around(ds, &[NodeIdx(0)]).en(ds, n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn numbers_out_of_their_range_are_refused() {
        let info = ToolInfo { id: "t", icon: "", name: "T", description: "", category: Category::Edit, shortcut: None, params: vec![ParamSpec { name: "reach", label: "Reach", kind: ParamKind::Number { default: 10.0, min: 1.0, max: 100.0, unit: "m" } }] };
        assert_eq!(check_params(&info, &json!({ "reach": 5000 })), Err("\"reach\" must be between 1 and 100 m".into()));
        assert!(check_params(&info, &json!({ "reach": "far" })).is_err());
        assert!(check_params(&info, &json!({ "reach": 42.5 })).is_ok() && check_params(&info, &json!({})).is_ok());
        assert_eq!(param_f64(&info, &json!({}), "reach"), 10.0);
    }
}
