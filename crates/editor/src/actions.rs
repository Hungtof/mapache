use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Instant;

use mapache_core::{Command, DataSet, Edit, LatLon, NodeIdx, OsmId, Prim};
use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::query::Query;
use crate::{latlon, ActionCall, Editor, Event, Layer};

#[derive(Clone, Debug, Serialize)]
pub struct Param {
    pub name: String,
    pub description: String,
    pub required: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<Value>,
}

impl Param {
    pub fn new(action: &str, name: &str, description: &str, required: bool) -> Param {
        Param { name: name.into(), description: description.into(), required, schema: param_schema(action, name) }
    }
}

pub fn param_schema(action: &str, name: &str) -> Option<Value> {
    let t = |ty: &str| json!({ "type": ty });
    let one_of = |v: &[&str]| json!({ "type": "string", "enum": v });
    let id = || json!({ "type": "string", "pattern": "^[nwr]-?[0-9]+$" });
    let ids = || json!({ "type": "array", "items": id() });
    let lat_lon = || json!({ "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 });
    let points = || json!({ "type": "array", "items": lat_lon() });
    let tags = || json!({ "type": "object", "additionalProperties": { "type": ["string", "null"] } });
    Some(match (action, name) {
        ("edit.connect_node", "to") => id(),
        ("selection.restore", "pinned") => t("boolean"),
        ("selection.pin", "recent") => json!({ "type": "integer", "minimum": 0 }),
        ("draw.rectangle", "extend") => id(),
        ("edit.connect_node", "between") => json!({ "type": "array", "items": id(), "minItems": 2, "maxItems": 2 }),
        ("shapes.editor", "design") => t("object"),
        ("shapes.edit", "rotation") => t("number"),
        ("view3d.mode", "mode") => one_of(&["shaded", "color", "wireframe"]),
        ("view3d.layers", _) => t("boolean"),
        ("view3d.export", "format") => one_of(&["gltf", "obj"]),
        ("view3d.export", "layers") => json!({ "type": "array", "items": t("string") }),
        ("view3d.export", "below") => t("boolean"),
        ("view3d.export", "terrain") => json!({ "oneOf": [t("boolean"), one_of(&["tiles", "ign"])] }),
        ("view3d.export", "reach") => json!({ "type": "number", "exclusiveMinimum": 0, "maximum": 3000 }),
        ("view3d.options", "terrain_source") => one_of(&["tiles", "ign"]),
        ("view3d.options", "reach") => json!({ "type": "number", "minimum": 500, "maximum": 3000 }),
        ("view3d.options", _) => t("boolean"),
        ("view3d.camera", "yaw" | "pitch" | "dist") => t("number"),
        ("view3d.camera", "target") => json!({ "type": "array", "items": { "type": "number" }, "minItems": 3, "maxItems": 3 }),
        ("changeset.get" | "changeset.close" | "changeset.comment" | "note.comment" | "note.close" | "note.reopen" | "gpx.open", "id") => json!({ "type": "integer", "minimum": 1 }),
        ("validator.set_my_rules", "rules") => json!({ "type": "array", "items": t("object") }),
        ("gpx.area", "pages") => json!({ "type": "integer", "minimum": 1, "maximum": 50 }),
        (_, "ids") => ids(),
        (_, "node" | "way" | "relation" | "a_node" | "b_node") => id(),
        (_, "nodes") => json!({ "type": "array", "items": { "oneOf": [id(), lat_lon()] } }),
        (_, "account") => json!({ "oneOf": [t("string"), { "type": "integer", "minimum": 1 }] }),
        (_, "lat") => json!({ "type": "number", "minimum": -90, "maximum": 90 }),
        (_, "lon") => json!({ "type": "number", "minimum": -180, "maximum": 180 }),
        (_, "a" | "b" | "c" | "at") => lat_lon(),
        (_, "line" | "polygon") => points(),
        (_, "bbox") => json!({ "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "min_lat, min_lon, max_lat, max_lon" }),
        (_, "a_on" | "b_on") => json!({ "type": "object", "properties": { "way": id(), "index": t("integer") } }),
        (_, "tags") => tags(),
        (_, "changes") => json!({ "type": "object", "additionalProperties": tags() }),
        (_, "coords") => json!({ "type": "object", "additionalProperties": lat_lon() }),
        (_, "calls") => json!({ "type": "array", "items": { "type": "object", "properties": { "action": t("string"), "params": t("object") }, "required": ["action"] } }),
        (_, "area") => json!({ "oneOf": [one_of(&["all", "selection"]), { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4 }, { "type": "object", "properties": { "inside": id() }, "required": ["inside"] }] }),
        ("validator.set_enabled" | "validator.set_severity", "rule") => t("string"),
        (_, "rule") => t("object"),
        (_, "hidden") => json!({ "type": "array", "items": { "type": ["number", "string"] } }),
        (_, "indices") => json!({ "type": "array", "items": { "type": "integer", "minimum": 0 } }),
        (_, "packs") => json!({ "type": "array", "items": t("string") }),
        (_, "index" | "feature" | "from" | "into" | "to" | "layer" | "done" | "changeset") => json!({ "type": "integer", "minimum": 0 }),
        (_, "limit") => json!({ "type": "integer", "minimum": 1 }),
        (_, "zoom") => json!({ "type": "integer", "enum": [15, 16, 17] }),
        (_, "within" | "meters" | "width" | "tolerance") => json!({ "type": "number", "minimum": 0 }),
        (_, "scope") => one_of(&["changes", "all"]),
        (_, "mode") => one_of(&["hide", "dim"]),
        (_, "side") => one_of(&["mine", "theirs"]),
        (_, "server") => json!({ "type": "string", "description": "\"live\", \"dev\", or the web address of your account's server" }),
        (_, "relations_via") => one_of(&["api", "overpass"]),
        (_, "geometry") => one_of(&["point", "vertex", "line", "area", "relation"]),
        (_, "measure") => one_of(&["objects", "problems", "incomplete", "unfit", "untagged", "age", "editors", "rating"]),
        (_, "heuristic") => one_of(&["empty_residential", "buildings_without_address", "streets_without_addresses", "streets_without_sidewalks", "reference"]),
        ("pack.install", "format") => one_of(&["native", "turtle", "owl-xml", "jsonschema-osw", "mapcss"]),
        ("validator.set_severity", "severity") => one_of(&["error", "warning", "info", "default"]),
        ("pack.get" | "ontology.export", "merged") => t("boolean"),
        ("pack.duplicate" | "pack.extend", "new_id") => json!({ "type": "string", "description": "letters, digits, - and _" }),
        ("analysis.export", "format") => one_of(&["json", "csv", "geojson"]),
        ("osm.download_object", "members" | "referrers") => t("boolean"),
        ("relation.add_member", "connect") => t("boolean"),
        ("relation.add_member", "roles") => json!({ "type": "array", "items": { "type": "string" } }),
        ("relation.toggle_member" | "edit.merge_into", "target") => id(),
        ("relation.shift_members", "by") => t("integer"),
        ("osm.download_object", "levels") => t("integer"),
        (_, "accept_licence" | "add" | "outline" | "all" | "at_start" | "closed" | "discard" | "enable" | "enabled" | "force" | "invert" | "issues" | "keep_open" | "keys" | "mechanical" | "new_layer" | "oldest" | "on" | "overwrite" | "refresh" | "remove" | "review" | "visible" | "whole_relations") => t("boolean"),
        (_, "class" | "comment" | "compare" | "find" | "id" | "key" | "lang" | "mapcss" | "mapping" | "match" | "name" | "pack" | "part" | "path" | "preset" | "profile" | "property" | "query" | "replace" | "role" | "set" | "site" | "source" | "style" | "task_url" | "text" | "url" | "value") => t("string"),
        _ => return None,
    })
}

fn tool_param_schema(kind: &mapache_tools::ParamKind) -> Value {
    use mapache_tools::ParamKind as K;
    match kind {
        K::Number { default, min, max, unit } => json!({ "type": "number", "default": default, "minimum": min, "maximum": max, "description": unit }),
        K::Count { min, max, step } => json!({ "type": ["integer", "null"], "minimum": min, "maximum": max, "description": format!("in steps of {step} from {min}; left out or null: automatic") }),
        K::Bool { default } => json!({ "type": "boolean", "default": default }),
        K::Text { default } => json!({ "type": "string", "default": default }),
        K::Choice { default, options } => json!({ "type": "string", "default": default, "enum": options.iter().map(|o| o.0).collect::<Vec<_>>() }),
    }
}

impl ActionSpec {
    pub fn new(id: &str, name: &str, category: &str, icon: &str, description: &str, params: &[(&str, &str, bool)]) -> ActionSpec {
        ActionSpec {
            id: id.into(),
            name: name.into(),
            category: category.into(),
            description: description.into(),
            shortcut: None,
            icon: Some(icon.into()),
            params: params.iter().map(|(n, d, r)| Param::new(id, n, d, *r)).collect(),
            mutates: false,
            access: Vec::new(),
            access_if: Vec::new(),
            scripts_only: false,
        }
    }

    pub fn input_schema(&self) -> Value {
        let mut props = serde_json::Map::new();
        for p in self.params.iter().filter(|p| p.name != "…") {
            let mut s = p.schema.clone().unwrap_or_else(|| json!({}));
            if let Some(o) = s.as_object_mut() {
                let d = match o.get("description").and_then(Value::as_str) {
                    Some(unit) if !unit.is_empty() => format!("{} ({unit})", p.description),
                    _ => p.description.clone(),
                };
                o.insert("description".into(), json!(d));
            }
            props.insert(p.name.clone(), s);
        }
        let required: Vec<&str> = self.params.iter().filter(|p| p.required && p.name != "…").map(|p| p.name.as_str()).collect();
        json!({ "type": "object", "properties": props, "required": required })
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ActionSpec {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub shortcut: Option<String>,
    pub icon: Option<String>,
    pub params: Vec<Param>,
    pub mutates: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub access: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub access_if: Vec<(String, String)>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub scripts_only: bool,
}

pub fn access_for(id: &str) -> &'static [&'static str] {
    match id {
        "osm.upload" | "osm.upload_check" | "changeset.close" | "changeset.comment" | "note.create" | "note.comment" | "note.close" | "note.reopen" => &["network", "upload"],
        "changeset.list" | "changeset.get" | "note.list" => &["network"],
        "file.open" | "file.save" | "file.export_changes" | "data.export_geojson" | "reference.open" | "map.style" => &["files"],
        "tag.wiki_offline" | "validator.get_josm_rules" => &["network", "files"],
        "pack.install" | "pack.restore" => &["files", "network"],
        "pack.catalog" => &["network"],
        "pack.remove" | "pack.enable" | "pack.duplicate" | "pack.extend" | "validator.set_my_rules" | "validator.set_my_mapcss" | "validator.set_enabled" | "validator.set_severity" | "validator.discard_changes" => &["files"],
        "osm.download" | "osm.download_query" | "osm.download_polygon" | "osm.download_along" | "relation.download_members" | "osm.update" | "osm.update_areas" | "osm.download_referrers" | "osm.download_object" | "osm.match_server" | "osm.history" | "osm.conflicts" | "tag.wiki" | "place.search" | "gpx.mine" | "gpx.open" | "gpx.area" => &["network"],
        _ => &[],
    }
}

fn spec(id: &str, name: &str, cat: &str, desc: &str, shortcut: Option<&str>, params: &[(&str, &str, bool)], mutates: bool) -> ActionSpec {
    ActionSpec {
        id: id.into(),
        name: name.into(),
        category: cat.into(),
        description: desc.into(),
        shortcut: shortcut.map(Into::into),
        icon: icon_for(id).map(Into::into),
        access: access_for(id).iter().map(|s| s.to_string()).collect(),
        access_if: Vec::new(),
        params: params
            .iter()
            .map(|(n, d, r)| Param::new(id, n, d, *r))
            .collect(),
        mutates,
        scripts_only: SCRIPTS_ONLY.contains(&id),
    }
}

const SCRIPTS_ONLY: &[&str] = &[
    "data.get", "data.changes", "data.info", "data.inspect", "data.review",
    "preset.packs", "pack.list", "pack.get", "pack.catalog", "pack.install", "pack.restore", "pack.duplicate", "pack.extend", "module.list", "app.actions", "filter.list", "conflict.list",
    "validator.catalog", "validator.test_rule", "validator.my_rules", "validator.set_my_rules", "validator.my_mapcss", "validator.set_my_mapcss", "validator.discard_changes", "gpx.mine", "changeset.list",
];

const IDS: &str = "list of ids (\"n1\", \"w-2\", \"r3\"); defaults to the selection";

fn icon_for(id: &str) -> Option<&'static str> {
    Some(match id {
        "file.open" => "folder-open",
        "file.new" => "file-plus",
        "session.reset" => "rotate-ccw",
        "file.save" => "save",
        "osm.download" | "osm.download_polygon" | "osm.download_along" | "relation.download_members" | "osm.download_referrers" | "osm.download_object" => "cloud-download",
        "osm.update" | "osm.update_areas" => "refresh-cw",
        "changeset.list" | "changeset.get" | "changeset.close" | "changeset.comment" => "git-commit-horizontal",
        "note.list" | "note.create" | "note.comment" | "note.close" | "note.reopen" => "message-square",
        "reference.open" | "reference.close" | "reference.select" | "reference.clear" | "reference.rename" | "reference.set_visible" => "map",
        "reference.to_data" => "file-input",
        "layer.rename" => "pencil",
        "layer.set_visible" => "eye",
        "layer.activate" | "layer.close" => "layers",
        "layer.merge" => "merge",
        "edit.undo" => "undo-2",
        "edit.redo" => "redo-2",
        "edit.history_go" => "history",
        "edit.set_tags" | "edit.rename_key" => "tag",
        "edit.set_coords" => "move",
        "edit.revert" => "rotate-ccw",
        "edit.connect_node" => "plug",
        "edit.insert_node" | "edit.extend_way" | "draw.way" => "pencil",
        "draw.rectangle" => "rectangle-horizontal",
        "edit.paste_tags" => "clipboard-paste",
        "edit.merge_into" => "merge",
        "data.copy_tags" | "data.copy" => "clipboard-copy",
        "edit.paste" => "clipboard-paste",
        "draw.node" => "map-pin",
        "selection.clear" => "x",
        "selection.back" => "undo-dot",
        "selection.forward" => "redo-dot",
        "selection.history" | "selection.restore" => "mouse-pointer-click",
        "selection.connected" => "waypoints",
        "selection.pin" | "selection.pins" => "pin",
        "selection.unpin" => "pin-off",
        "selection.rename_pin" => "pencil",
        "selection.query" => "search",
        "selection.set" | "selection.add" | "selection.toggle" => "mouse-pointer-2",
        "selection.polygon" => "lasso-select",
        "selection.box" => "square-dashed",
        "preset.apply" => "shapes",
        "data.get" | "data.info" | "data.changes" => "info",
        "file.export_changes" => "file-diff",
        "data.export_geojson" => "download",
        "data.validate" => "triangle-alert",
        "data.review" | "osm.upload" => "cloud-upload",
        "map.style" => "palette",
        "module.list" | "module.set" | "data.inspect" => "puzzle",
        "osm.history" => "history",
        "validator.get_josm_rules" | "validator.catalog" | "validator.set_enabled" | "validator.set_severity" | "validator.discard_changes" | "validator.test_rule" | "validator.my_rules" | "validator.set_my_rules" | "validator.my_mapcss" | "validator.set_my_mapcss" => "list-checks",
        "relation.add_member" | "relation.toggle_member" | "relation.remove_member" | "relation.set_role" | "relation.set_roles" | "relation.move_member" | "relation.move_members" | "relation.shift_members" | "relation.reverse_members" | "relation.remove_members" => "network",
        "osm.conflicts" | "conflict.choose" | "conflict.apply" | "conflict.list" => "git-merge",
        "filter.add" | "filter.set" | "filter.remove" | "filter.clear" | "filter.list" => "filter",
        "filter.toggle" => "filter-x",
        "filter.levels" => "layers",
        "filter.only" => "focus",
        "tag.wiki" | "tag.wiki_offline" => "book-open",
        "reference.transfer_tag" => "arrow-right-left",
        "issue.fix" => "wrench",
        "issue.ignore" | "issue.unignore" => "eye-off",
        "app.actions" => "command",
        _ => return None,
    })
}

fn tool_spec(t: &dyn mapache_tools::Tool) -> ActionSpec {
    let i = t.info();
    ActionSpec {
        id: format!("tool.{}", i.id),
        name: i.name.into(),
        category: i.category.label().into(),
        description: i.description.into(),
        shortcut: i.shortcut.map(Into::into),
        icon: Some(i.icon.into()),
        params: i
            .params
            .iter()
            .map(|p| Param { name: p.name.into(), description: p.label.into(), required: false, schema: Some(tool_param_schema(&p.kind)) })
            .chain((i.category == mapache_tools::Category::Panel).then(|| Param { name: "…".into(), description: "see the description".into(), required: true, schema: None }))
            .collect(),
        mutates: true,
        access: Vec::new(),
        access_if: Vec::new(),
        scripts_only: false,
    }
}

const ACCOUNT: (&str, &str, bool) = ("account", "which of your accounts on the server: its name or id (default: the default one)", false);

fn core_specs() -> &'static [ActionSpec] {
    static SPECS: std::sync::OnceLock<Vec<ActionSpec>> = std::sync::OnceLock::new();
    SPECS.get_or_init(make_core_specs)
}

fn make_core_specs() -> Vec<ActionSpec> {
    vec![
        spec("file.open", "Open file", "File", "Open an .osm or .osm.bz2 file as a new layer; new objects with ids too low to load are renumbered (answers how many in `renumbered`)", Some("Cmd+O"), &[("path", "file path", true)], true),
        spec("session.reset", "New session", "File", "Start again from nothing: closes every data and reference layer and clears filters, issues and the clipboard. Refuses while a layer has unsaved edits unless \"force\" is true", None, &[("force", "true: discard unsaved edits", false)], true),
        spec("file.new", "New layer", "File", "Create an empty layer to draw on", Some("Cmd+N"), &[("name", "layer name", false)], true),
        spec("file.save", "Save", "File", "Save the active layer as .osm (JOSM compatible)", Some("Cmd+S"), &[("path", "path; defaults to the layer's own", false)], true),
        spec("osm.download", "Download area from OSM", "File", "Downloads an area from the configured server and merges it into the active layer (its API for small areas; on openstreetmap.org, Overpass for large ones)", None, &[("bbox", "[min_lat, min_lon, max_lat, max_lon]", true), ("new_layer", "download into a new layer instead", false), ("server", "\"live\" (openstreetmap.org) or \"dev\"; default: the configured one", false), ("whole_relations", "true: also fetch the missing members of its relations (not boundaries)", false), ("relations_via", "\"api\" (default; batches of 200) or \"overpass\" (one query, openstreetmap.org only; the API if it fails)", false)], true),
        spec("osm.download_query", "Download with a query", "File", "Download the objects matching a query (search syntax like building -addr:housenumber, or Overpass QL with {{bbox}}) in an area, through the Overpass of the active layer's server (else the configured one; openstreetmap.org's for the development server), and select them", None, &[("query", "search syntax or Overpass QL", true), ("bbox", "[min_lat, min_lon, max_lat, max_lon]", true), ("new_layer", "download into a new layer instead", false), ("server", "a server's key (\"live\"…); default: as said", false)], true),
        spec("osm.download_polygon", "Download OSM data inside a polygon", "File", "Downloads everything inside a polygon (via Overpass on openstreetmap.org; the polygon's bounding box from the API on the development server) and merges it into the active layer", None, &[("polygon", "[[lat, lon], ...] ring; default: the selected reference feature", false), ("new_layer", "download into a new layer instead", false), ("name", "the new layer's name", false), ("server", "\"live\" or \"dev\"; default: the configured one", false)], true),
        spec("osm.download_along", "Download OSM data along a line", "File", "Downloads everything within a distance of a line (default: the selected reference feature, e.g. a GPS trace): via Overpass on openstreetmap.org, in small boxes from the API on the development server", None, &[("line", "[[lat, lon], ...]; default: the selected reference feature", false), ("width", "meters on each side; default 100", false), ("new_layer", "download into a new layer instead", false), ("server", "\"live\" or \"dev\"; default: the configured one", false)], true),
        spec("reference.open", "Open reference layer", "Layers", "Opens a GeoJSON, KML, KMZ, Shapefile, GPX or OSM file as a read-only reference layer", None, &[("path", "file path", true), ("name", "the layer's name (default: the file's)", false), ("task_url", "a Tasking Manager task boundary's URL, when it is one", false), ("site", "that Tasking Manager's site", false)], true),
        spec("reference.close", "Close reference layer", "Layers", "Closes a reference layer", None, &[("index", "position of the reference layer", true)], true),
        spec("reference.select", "Select reference feature", "Layers", "Selects a feature of a reference layer (e.g. a polygon to download)", None, &[("layer", "reference layer index", true), ("feature", "feature index", true)], true),
        spec("reference.clear", "Deselect reference feature", "Layers", "Clears the reference selection", None, &[], true),
        spec("layer.activate", "Activate layer", "Layers", "Change the active layer", None, &[("index", "layer position", true)], true),
        spec("layer.merge", "Merge layers", "Layers", "Merges a layer's data, edits included, into the active one (or \"into\") and removes it: its new objects get new ids; an object edited in both keeps the target's version", None, &[("from", "position of the layer to merge", true), ("into", "position of the target; default: the active layer", false)], true),
        spec("layer.close", "Close layer", "Layers", "Removes the active layer (or the given one) from the session; its file stays", None, &[("index", "layer position", false)], true),
        spec("layer.rename", "Rename layer", "Layers", "Renames a data layer", None, &[("index", "layer position; default the active one", false), ("name", "new name", true)], true),
        spec("layer.set_visible", "Show or hide layer", "Layers", "Shows or hides a data layer on the map", None, &[("index", "layer position; default the active one", false), ("visible", "true or false; default toggles", false)], true),
        spec("reference.rename", "Rename reference layer", "Layers", "Renames a reference layer", None, &[("index", "reference layer position", true), ("name", "new name", true)], true),
        spec("reference.set_visible", "Show or hide reference layer", "Layers", "Shows or hides a reference layer", None, &[("index", "reference layer position", true), ("visible", "true or false; default toggles", false)], true),
        spec("edit.undo", "Undo", "Edit", "Undo the last command", Some("Cmd+Z"), &[], true),
        spec("edit.redo", "Redo", "Edit", "Redo the last undone command", Some("Cmd+Shift+Z"), &[], true),
        spec("edit.history_go", "Go to history step", "Edit", "Undo or redo until N commands are applied", None, &[("done", "number of applied commands", true)], true),
        spec("edit.batch", "Run as one step", "Edit", "Run several actions in order as one undo step; if one fails, all are undone (params: name, calls: list of {action, params})", None, &[("calls", "list of {action, params}", true), ("name", "the undo step's name", false), ("mechanical", "true: mark the step as made at once over many objects (a macro), so the upload's review suggests mechanical=yes", false)], true),
        spec("tag.replace", "Find and replace in tags", "Edit", "Regular expressions over tag values (of keys matching \"key\" whole) or, with keys: true, over keys (renaming them); one undo step. Where: ids, else the selection, else all: true for all data; query narrows it down", None, &[("find", "regular expression", true), ("replace", "replacement, $1 for groups (\"\" removes)", true), ("key", "regular expression for the keys (values mode)", false), ("keys", "true: rename keys", false), ("query", "only objects matching it", false), ("ids", IDS, false), ("all", "true: all data instead of the selection", false)], true),
        spec("tag.replace_preview", "Preview a find and replace", "Edit", "What tag.replace would change (same params), without changing anything", None, &[("find", "regular expression", true), ("replace", "replacement", true)], false),
        spec("edit.set_tags_each", "Change each one's tags", "Edit", "Change tags object by object, as one undo step: {changes: {\"n1\": {key: value|null}, \"w2\": {...}}}", None, &[("changes", "object {id: {key: value|null}}", true), ("name", "the undo step's name", false)], true),
        spec("edit.rename_key", "Rename a key", "Edit", "Rename one key (as written, not a pattern) on each object that has it, its own value moving with it; an object that already has the new key with another value keeps both as they are (listed in conflicts). One undo step", None, &[("from", "the key now", true), ("to", "its new name", true), ("ids", IDS, false)], true),
        spec("edit.set_tags", "Change tags", "Edit", "Change tags; a null value deletes the key", None, &[("tags", "object {key: value|null}", true), ("ids", IDS, false)], true),
        spec("edit.set_coords", "Move nodes to coordinates", "Edit", "Place nodes at exact coordinates", None, &[("coords", "object {\"n1\": [lat, lon]}", true)], true),
        spec("edit.revert", "Revert", "Edit", "Put changed objects back as they were loaded (a way with its untagged nodes that moved), in one undo step, so they have nothing left to upload. Only objects whose every change this session's history saw, and only changes of tags or a node's place: refused (saying which) for a way whose nodes or a relation whose members changed, a new or deleted object, or one changed before the history began (a recovered session)", None, &[("ids", IDS, false)], true),
        spec("edit.connect_node", "Connect node", "Edit", "Move a node onto another node (merging them) or onto a way (becoming a junction of it), in one step", None, &[("node", "node id", true), ("to", "node or way id", true), ("between", "[a, b]: the way segment, for a way", false), ("lat", "latitude on the way", false), ("lon", "longitude on the way", false)], true),
        spec("edit.insert_node", "Insert node into way", "Edit", "Insert a new or existing node into a way", None, &[("way", "way id", true), ("index", "position", true), ("node", "existing node id", false), ("lat", "latitude", false), ("lon", "longitude", false)], true),
        spec("edit.remove_node", "Remove node from way", "Edit", "Take a node out of a way: it is deleted unless another way uses it. Refused when the way would be left too short, or when the node would go and has tags of its own or is in a relation", None, &[("way", "way id", true), ("node", "node id", true)], true),
        spec("edit.extend_way", "Extend way", "Edit", "Add nodes to the start or end of a way", None, &[("way", "way id", true), ("nodes", "list of ids or [lat, lon]", true), ("at_start", "add at the start", false)], true),
        spec("draw.node", "Add point", "Draw", "Create a standalone node", None, &[("lat", "latitude", true), ("lon", "longitude", true), ("tags", "object {key: value}", false)], true),
        spec("draw.rectangle", "Add rectangle", "Draw", "A rectangular area: one side from a to b, the opposite side through c (default tags building=yes); a_node / b_node: existing nodes to use as those corners (a wall shared with a neighbour); extend: grow that building by the rectangle instead, one area (a and b side by side on its wall)", None, &[("a", "[lat, lon]", true), ("b", "[lat, lon]", true), ("c", "[lat, lon] on the opposite side", true), ("a_node", "node id for corner a", false), ("b_node", "node id for corner b", false), ("a_on", "{way, index}: put corner a into that way at that position (a neighbour's wall)", false), ("b_on", "{way, index} for corner b", false), ("extend", "way id: the building to grow (a and b on its wall)", false), ("tags", "object {key: value}", false)], true),
        spec("edit.merge_into", "Merge into", "Edit", "Merge an object (default: the one selected; a point or a way) into another: its tags go onto the target (its values win), the target takes its place in its relations, and it is deleted (a point on the server merged into a new way or multipolygon becomes its nearest new vertex instead, without its tags, keeping its history). Refused, saying why, when keys would change value, the target would change feature type, or the active checks would find new issues on the target or around it; \"force\": true merges all the same", None, &[("target", "the object to merge into, e.g. \"w123\"", true), ("ids", "the object to merge; default the selection", false), ("force", "true: merge even with changed values, another type or new issues", false)], true),
        spec("edit.paste_tags", "Paste tags", "Edit", "Set tags from text (key=value per line) on the selection", None, &[("text", "key=value lines", true), ("ids", IDS, false)], true),
        spec("data.copy", "Copy", "Edit", "Copy the selected objects (ways with their nodes, relations with their members) to paste them in any layer", None, &[], true),
        spec("edit.paste", "Paste", "Edit", "Paste the copied objects as new ones into the active layer, centered on a point or where they were", None, &[("at", "[lat, lon] to center them on; default: where they were", false)], true),
        spec("data.copy_tags", "Copy tags", "Edit", "The selection's shared tags as key=value lines", None, &[], false),
        spec("draw.way", "Add way", "Draw", "Create a way from existing nodes or coordinates", None, &[("nodes", "list of ids or [lat, lon]", true), ("closed", "close the way", false), ("tags", "object {key: value}", false)], true),
        spec("selection.set", "Select", "Selection", "Replace the selection", None, &[("ids", "list of ids", true)], true),
        spec("selection.add", "Add to selection", "Selection", "Add to the selection", None, &[("ids", "list of ids", true)], true),
        spec("selection.toggle", "Toggle selection", "Selection", "Add to or remove from the selection", None, &[("ids", "list of ids", true)], true),
        spec("selection.clear", "Deselect", "Selection", "Clear the selection", Some("Escape"), &[], true),
        spec("selection.back", "Previous selection", "Selection", "Select again what was selected before (a selection cleared, or replaced by a stray click); objects deleted since are left out. Adding to a selection or taking from it doesn't make a new one", Some("Cmd+Alt+Z"), &[], true),
        spec("selection.forward", "Next selection", "Selection", "After going back, the selection after it again", Some("Cmd+Alt+Shift+Z"), &[], true),
        spec("selection.connected", "Select connected pieces", "Selection", "Add to the selection the ways that go on end to end from the selected ones (or ids) with the same type and name, as a stream or a road drawn in pieces. Stops where the line forks (forks: those nodes), to go on with the piece chosen there", Some("Shift+L"), &[("ids", IDS, false)], true),
        spec("selection.history", "Recent selections", "Selection", "The active layer's recent selections, newest first (at most 20, kept for the session): index, count, the first ids, seconds since, and which one is selected now", None, &[], false),
        spec("selection.restore", "Select a recent selection", "Selection", "Select one of the recent selections again (index from selection.history, 0 the newest), or with pinned: true a pinned one (index from selection.pins), its objects that still exist; with add: true, added to what is selected", None, &[("index", "position in selection.history or selection.pins", true), ("pinned", "true: index is a pinned selection's", false), ("add", "true: add to the selection", false)], true),
        spec("selection.pin", "Pin selection", "Selection", "Keep the selection (or ids, or recent: a recent selection's index from selection.history) until unpinned, saved with the session, named name if given. Pinned again: stays where it was, renamed if name is given", None, &[("ids", IDS, false), ("recent", "position in selection.history", false), ("name", "its name", false)], true),
        spec("selection.pins", "Pinned selections", "Selection", "The active layer's pinned selections, in the order pinned: index, name, count, the first ids", None, &[], false),
        spec("selection.rename_pin", "Rename pinned selection", "Selection", "Name a pinned selection (index from selection.pins); an empty name takes it away", None, &[("index", "position in selection.pins", true), ("name", "its name", true)], true),
        spec("selection.unpin", "Unpin selection", "Selection", "Stop keeping a pinned selection (index from selection.pins)", None, &[("index", "position in selection.pins", true)], true),
        spec("place.search", "Find a place", "View", "Places matching a name or an address, best first, from OpenStreetMap Nominatim (as ⌘K does): name, kind, lat, lon, bbox [min_lat, min_lon, max_lat, max_lon] and the OSM object it is (id), when it is one", None, &[("query", "a place's name or an address", true), ("outline", "true: also its outline's outer rings (area), when it has one", false)], false),
        spec("view.go_to", "Go to a place", "View", "Move the map to an area (bbox) or a point (lat, lon). Only in the app", None, &[("bbox", "[min_lat, min_lon, max_lat, max_lon]", false), ("lat", "latitude", false), ("lon", "longitude", false)], false),
        spec("data.query", "Find by tags", "Data", "The ids of what matches a query (the selection stays as it is): highway=residential name~main -oneway type:way", None, &[("query", "query", true), ("limit", "at most this many ids", false)], false),
        spec("selection.box", "Select inside a box", "Selection", "Select what lies inside a box (dragged on the map): ways with every node inside, and points inside; hidden objects are left out", None, &[("bbox", "[min_lat, min_lon, max_lat, max_lon]", true), ("add", "true: add to the selection", false)], true),
        spec("selection.polygon", "Select inside a shape", "Selection", "Select what lies inside a polygon (a lasso): ways with every node inside, and points inside; hidden objects are left out", None, &[("polygon", "[[lat, lon], ...]", true), ("add", "true: add to the selection", false)], true),
        spec("selection.query", "Select by tags", "Selection", "Select everything matching a query: highway=residential name~main -oneway type:way", None, &[("query", "query", true)], true),
        spec("preset.packs", "Preset packs", "Presets", "The packs whose presets are offered: id, name, how many presets, iD's or another; packs are added with pack.install (a JOSM presets file too) and turned on and off with pack.enable", None, &[], false),
        spec("pack.list", "Packs", "Packs", "The installed packs: id, name, version, licence, where from, how many classes and rules, on or off, the pack it extends, the extension it runs inside, why it doesn't run (a pack whose files couldn't be read is listed as broken), whether it was changed by hand, whether its file on this computer is followed (installed again when it changes) and why its last change couldn't be", None, &[], false),
        spec("pack.get", "Pack", "Packs", "An installed pack as Mapache reads it (mapache-pack/1): its classes, what matches each, the keys they need or should have, rules", None, &[("id", "pack id", true), ("merged", "true: a pack that extends another, resolved over its base", false)], false),
        spec("pack.catalog", "Pack catalog", "Packs", "The packs Mapache offers (built in, or the repository's newest with refresh), with what is installed of each and whether it can be (other formats than Mapache's need the Ontologies module)", None, &[("refresh", "true: fetch the newest catalog first", false)], false),
        spec("pack.install", "Install a pack", "Packs", "Install a pack from the catalog, an address, a file or a folder; with the Ontologies module on, OWL + SHACL (Turtle, OWL/XML) and OpenSidewalks-style JSON Schema are converted into one, and a JOSM tag-checker MapCSS file (.mapcss) always is. It starts off, unless enable. A pack that extends another is checked over its base, installed with it from the catalog if missing. Returns what a conversion didn't understand", None, &[("id", "a catalog entry", false), ("url", "an address", false), ("path", "a file or a pack's folder", false), ("format", "native, turtle, owl-xml, jsonschema-osw or mapcss (default: from the file)", false), ("mapping", "a mapping file (path or address) for url or path", false), ("accept_licence", "true: accept a license that isn't permissive (no derivatives…)", false), ("enable", "true: turn it on once installed", false)], false),
        spec("pack.remove", "Remove a pack", "Packs", "Remove an installed pack; refused while another extends it, unless forced, and for a default pack (turn it off instead)", None, &[("id", "pack id", true), ("force", "true: remove it though another pack extends it", false)], false),
        spec("pack.restore", "Restore a pack", "Packs", "Install a pack again from where it came from, over whatever was changed in its files: a default pack downloaded at this Mapache's version, a catalog's from the catalog, another from its file or address (not a pack made here: a copy, an extension, one from the wiki)", None, &[("id", "pack id", true)], false),
        spec("pack.duplicate", "Duplicate a pack", "Packs", "Copy a pack's files under a new id, to change freely (updates never reach the copy). When the pack was on, the copy takes its place: the copy on, the pack off", None, &[("id", "pack id", true), ("new_id", "the copy's id (default: <id>-copy)", false), ("name", "the copy's name (default: the pack's, with (copy))", false)], false),
        spec("pack.extend", "Extend a pack", "Packs", "Make an empty pack that extends this one, to add rules and classes or change the pack's (a rule with the id of one of the pack's replaces it, off drops it) while its updates still arrive. On when the pack is", None, &[("id", "pack id", true), ("new_id", "the new pack's id (default: <id>-mine)", false), ("name", "its name (default: the pack's, with (mine))", false)], false),
        spec("pack.enable", "Turn a pack on or off", "Packs", "Check the data against a pack or not (kept for next time)", None, &[("id", "pack id", true), ("on", "true or false", true)], false),
        spec("preset.search", "Find presets", "Presets", "Presets whose name or terms match, best first: id, name, the tags that identify each, those applying it writes when they are others (add_tags), geometries", None, &[("query", "words to look for", true), ("geometry", "point, vertex, line, area or relation", false), ("limit", "at most this many (default 20)", false)], false),
        spec("preset.get", "Preset", "Presets", "A preset: its tags, the tags applying it adds, geometries and fields (key, label, type, options)", None, &[("id", "preset id", true)], false),
        spec("preset.apply", "Apply preset", "Presets", "Change the feature type of objects by applying a preset", None, &[("preset", "preset id", true), ("ids", IDS, false)], true),
        spec("data.get", "Get objects", "Data", "Return objects with their tags and geometry", None, &[("ids", IDS, false)], false),
        spec("data.changes", "Pending changes", "Data", "Counts what an upload would send: created, modified and deleted objects", None, &[], false),
        spec("file.export_changes", "Export changes (osmChange)", "File", "Writes the pending changes as an .osc file, which says the server their objects came from (as a saved .osm does), so it reopens as that server's", None, &[("path", "file path", true)], true),
        spec("data.export_geojson", "Export as GeoJSON", "File", "Writes objects (default: the selection) as a GeoJSON file: a node as a point, a way as a line or an area, a multipolygon as a multipolygon, another relation as its members; tags as properties", None, &[("path", "file path", true), ("ids", "objects, e.g. [\"w12\", \"r3\"]; default: the selection", false)], false),
        spec("relation.add_member", "Add to relation", "Edit", "Add objects (default: the selection) to a relation", None, &[("relation", "relation id, e.g. \"r123\"", true), ("ids", IDS, false), ("role", "member role", false), ("roles", "a role for each of ids, in order (instead of role)", false), ("index", "position; default the end", false), ("connect", "true: in a route or waterway, new ways go where they join its ways (when that is one place), chained among themselves; else at the end", false)], true),
        spec("relation.remove_member", "Remove relation member", "Edit", "Remove the member at a position", None, &[("relation", "relation id", true), ("index", "member position", true)], true),
        spec("relation.set_role", "Set member role", "Edit", "Change the role of the member at a position", None, &[("relation", "relation id", true), ("index", "member position", true), ("role", "new role", true)], true),
        spec("relation.move_member", "Move relation member", "Edit", "Reorder members", None, &[("relation", "relation id", true), ("from", "position", true), ("to", "new position", true)], true),
        spec("relation.set_roles", "Set members' role", "Edit", "Give the members at these positions one role (empty: no role)", None, &[("relation", "relation id", true), ("indices", "member positions", true), ("role", "new role", true)], true),
        spec("relation.shift_members", "Move relation members one place", "Edit", "Move the members at these positions up (negative) or down by places: each block of them swaps with the member next to it, the room between blocks kept", None, &[("relation", "relation id", true), ("indices", "member positions", true), ("by", "places: -1 up, 1 down", true)], true),
        spec("relation.reverse_members", "Reverse relation members", "Edit", "Put the members at these positions (default: all) in the opposite order, each into one of their slots; stops and platforms (PTv2 roles) among their own slots, so a route's stops stay in front, a stop position and its platform as one stop in the order they had. Roles stay as they are", None, &[("relation", "relation id", true), ("indices", "member positions; default all", false)], true),
        spec("relation.move_members", "Move relation members", "Edit", "Move several members (e.g. a stop and its platform) together: taken out, then put back in their order at a position of the remaining list", None, &[("relation", "relation id", true), ("indices", "member positions", true), ("to", "position in the list without them", true)], true),
        spec("relation.toggle_member", "Add to or remove from relation", "Edit", "An object clicked while editing a relation on the map: taken out when it is a member (every time it is in it), else added without a role, at the position given, else where it joins the relation's ways (a route, a waterway), else at the end", None, &[("relation", "relation id", true), ("target", "the object, e.g. \"w123\"", true), ("index", "position for a new member; default where it joins, else the end", false)], true),
        spec("relation.remove_members", "Remove relation members", "Edit", "Remove the members at these positions", None, &[("relation", "relation id", true), ("indices", "member positions", true)], true),
        spec("relation.download_members", "Download missing members", "Data", "Downloads the members of the selected relations that aren't loaded yet, and the nodes of member ways, from the server the layer's data came from; for a route master, its routes come whole (members of other member relations stay as they are)", None, &[("ids", "relations; default: the selected ones", false)], true),
        spec("osm.download_object", "Download objects by id", "Data", "Downloads objects by their ids (ways with their nodes, relations with their members) from the server the layer's data came from, into the active layer; those the server has deleted or never had are said (the result lists downloaded, deleted with their last version, and missing), the others still come", None, &[("ids", "list of ids like \"w123\" (also \"way/123\" or an openstreetmap.org address)", true), ("new_layer", "download into a new layer instead", false), ("members", "relations with their members (default true)", false), ("levels", "with members, how many levels of member relations come with their own members too (1: the children's; -1: all the way down; default 0: member relations as placeholders)", false), ("referrers", "also the ways and relations that use them (default false)", false)], true),
        spec("osm.upload_check", "Check an unsure upload", "File", "When an upload stopped not knowing whether a part reached its changeset, uploads are refused until it is checked: this reads the changeset again. Arrived: the active layer gets the ids (when it holds those objects); not there: uploads can go on; still unknown: look at it on the server, then discard", None, &[("discard", "true: forget it without checking (you looked at the changeset and know)", false), ACCOUNT], false),
        spec("gpx.mine", "Your GPS traces", "Data", "The signed-in mapper's GPS traces on the server (private ones too): id, name, description, tags, visibility, when uploaded, where they start. Needs an account signed in allowing Mapache to read GPS traces", None, &[ACCOUNT], false),
        spec("gpx.open", "Open one of your GPS traces", "Data", "Download one of the mapper's GPS traces (see gpx.mine) and open it as a reference layer", None, &[("id", "the trace's id", true), ("name", "the layer's name (default the trace's)", false), ACCOUNT], true),
        spec("gpx.area", "GPS traces in an area", "Data", "The points of every public GPS trace in an area (at most 0.25 square degrees), together as one reference layer: the tracks of identifiable traces with their order, the rest as loose points. Asked as the account signed in on that server, if any (openstreetmap.org is about to require one)", None, &[("bbox", "[min_lat, min_lon, max_lat, max_lon]", true), ("pages", "at most this many pages of 5000 points (default 10)", false), ("name", "the layer's name", false)], true),
        spec("changeset.list", "Your changesets", "Data", "The signed-in mapper's latest changesets on the upload server, open ones too", None, &[("limit", "how many (default 20, at most 100)", false), ("oldest", "your first ones instead, the oldest first", false), ACCOUNT], false),
        spec("changeset.get", "A changeset and its discussion", "Data", "One changeset: tags, counts, dates and its discussion", None, &[("id", "changeset id", true)], false),
        spec("changeset.close", "Close a changeset", "Data", "Close one of your open changesets", None, &[("id", "changeset id", true), ACCOUNT], false),
        spec("note.list", "Notes in an area", "Data", "The OSM notes of an area on the editing server, open and closed, with their comments", None, &[("bbox", "the area", true)], false),
        spec("note.create", "Open a note", "Data", "Open an OSM note at a place (needs the \"modify notes\" permission)", None, &[("lat", "latitude", true), ("lon", "longitude", true), ("text", "what the note says", true), ACCOUNT], false),
        spec("note.comment", "Comment on a note", "Data", "Add a comment to an OSM note", None, &[("id", "note id", true), ("text", "the comment", true), ACCOUNT], false),
        spec("note.close", "Close a note", "Data", "Close an OSM note as resolved, with an optional comment", None, &[("id", "note id", true), ("text", "a closing comment", false), ACCOUNT], false),
        spec("note.reopen", "Reopen a note", "Data", "Reopen a closed OSM note, with an optional comment", None, &[("id", "note id", true), ("text", "why", false), ACCOUNT], false),
        spec("changeset.comment", "Comment on a changeset", "Data", "Add a comment to a changeset's discussion (needs the \"comment on changesets\" permission)", None, &[("id", "changeset id", true), ("text", "the comment", true), ACCOUNT], false),
        spec("osm.match_server", "Check which server a file's data is from", "File", "For a layer read from a file that doesn't say its server: asks the server (default: the one uploads go to) for the objects an upload would touch (changed, deleted: at the same versions now) or use (those new and changed ways and relations use: there now), and for up to 100 of those the file keeps untouched, with the untouched ones it uses, as they were at the file's versions (the same tags, place, nodes, members); if all match, the layer is taken as that server's (it can be uploaded there, downloads go into it), else nothing changes and the answer lists those that differ. A file without versions (Overpass without metadata) and with nothing to upload can't be checked", None, &[("server", "\"live\", \"dev\" or another server's key", false)], false),
        spec("osm.update", "Update selection", "Data", "Downloads the server's current version of the selected objects (ways with their nodes): newer versions replace untouched objects, edited ones are kept (the upload checks them), and objects deleted on the server since are dropped when untouched and unused", None, &[("ids", "objects; default: the selection", false)], true),
        spec("osm.update_areas", "Update data", "Data", "Downloads the active layer's downloaded areas again, and runs again the queries that brought data into it, and merges them; untouched objects the new download of an area lacks are asked for by id and dropped if the server deleted them", None, &[], true),
        spec("osm.download_referrers", "Download parent ways and relations", "Data", "Downloads the ways and relations that use the selected objects (a node's ways and relations, a way's or relation's relations), ways with their nodes", None, &[("ids", "objects; default: the selection", false)], true),
        spec("issue.ignore", "Ignore an issue", "Data", "Stop showing a warning or note of the last validation: this one (its check, on these objects) or, with all, every one like it. Errors can't be ignored", None, &[("index", "position in the issue list", true), ("all", "true: every issue of this kind", false)], true),
        spec("issue.unignore", "Show ignored issues again", "Data", "Take an ignored issue (by its key) or, without one, every ignored issue off the ignore list", None, &[("key", "the key issue.ignore answered", false)], true),
        spec("validator.catalog", "Validator checks and rules", "Data", "The checks in code (built in, the packs' engine's, the modules'): whether each is on, its severity if set, whether the user changed it, the integrity checks always on; and the packs running, with their rules and the user's changes. With \"pack\", that running pack's rules: message, MapCSS file, the pack's severity, on, the user's severity", None, &[("pack", "a running pack's id, to list its rules", false)], false),
        spec("validator.set_enabled", "Turn a check or rule on or off", "Data", "Turn a check in code (its code) or a running pack's rule (pack and rule) on or off: kept as the user's change to the pack (Mapache's base pack for the checks in code), through updates. Integrity checks can't be turned off", None, &[("id", "a check's code", false), ("pack", "a running pack's id", false), ("rule", "its rule's id", false), ("enabled", "true or false", true)], false),
        spec("validator.set_severity", "Set a check's or rule's severity", "Data", "Give a check in code (its code) or a running pack's rule (pack and rule) a severity, kept as the user's change to the pack; default goes back to its own", None, &[("id", "a check's code", false), ("pack", "a running pack's id", false), ("rule", "its rule's id", false), ("severity", "error, warning, info or default", true)], false),
        spec("validator.discard_changes", "Discard my changes to a pack", "Data", "Forget the user's changes to a pack's rules (mapache: to the checks in code)", None, &[("pack", "the pack's id", true)], false),
        spec("validator.test_rule", "Try a rule on the data", "Data", "Which objects of the active layer a rule would flag: a pack's plain rule (as My rules are: {when, say, severity, fix}) or MapCSS", None, &[("rule", "{when: query, say: message, severity, fix: {tags}}", false), ("mapcss", "rule file text", false)], false),
        spec("validator.my_rules", "My rules", "Data", "The user's own rules (the local pack's plain rules: id, when, say, severity, fix, off)", None, &[], false),
        spec("validator.set_my_rules", "Set my rules", "Data", "Keep these as the user's own rules, replacing them (the local pack, on from the first rule); a rule without an id gets one from its query", None, &[("rules", "[{id?, when: query, say: message, severity?, fix?: {tags}, off?}]", true)], false),
        spec("validator.my_mapcss", "My MapCSS", "Data", "The user's own MapCSS rules (a file of the local pack), as text", None, &[], false),
        spec("validator.set_my_mapcss", "Set my MapCSS", "Data", "Keep this text as the user's own MapCSS rules, in the local pack (empty: none)", None, &[("mapcss", "rule file text", true)], false),
        spec("validator.get_josm_rules", "Get JOSM's validator rules", "Data", "Download JOSM's tag-checker rule files (GPL) and make them a pack on this computer, JOSM's rules (josm): the rules a query says as plain rules, the rest run as MapCSS from the pack", None, &[], false),
        spec("osm.history", "Object history", "Data", "Every version of an object on the active layer's server (or `server`): who, when, in which changeset, what changed", None, &[("id", "e.g. \"w123\"", true), ("server", "where from: \"live\", \"dev\" or another server's key (default: the active layer's server, else the one downloads come from)", false)], false),
        spec("module.list", "List modules", "App", "Optional modules (e.g. public transport) and whether they are on", None, &[], false),
        spec("module.set", "Turn a module on or off", "App", "Enable or disable a module's tools, checks and panels", None, &[("id", "module id", true), ("enabled", "true or false", true)], false),
        spec("data.inspect", "Inspect the selection", "Data", "What the modules report about the selection (e.g. a route's stops and gaps)", None, &[], false),
        spec("map.style", "Map style", "View", "Switch the map style: \"dark\", \"light\" or the path of a MapCSS file", None, &[("style", "dark, light or a .mapcss path", true)], false),
        spec("filter.add", "Add view filter", "View", "Hide or dim objects matching a query (they can't be selected while filtered)", None, &[("query", "e.g. \"building\" or \"landuse | natural\"", true), ("mode", "\"hide\" (default) or \"dim\"", false), ("invert", "apply to what does NOT match (\"only roads\")", false)], false),
        spec("filter.set", "Change view filter", "View", "Turn a filter on or off, or change it", None, &[("index", "filter position", true), ("enabled", "true or false; default toggles", false), ("mode", "hide or dim", false), ("invert", "true or false", false)], false),
        spec("filter.remove", "Remove view filter", "View", "Removes a filter", None, &[("index", "filter position", true)], false),
        spec("filter.clear", "Remove all view filters", "View", "Shows everything again", None, &[], false),
        spec("filter.toggle", "View filters: on/off", "View", "Turn all view filters off for now, or back on: each filter and hidden level stays as it is (focus mode apart)", Some("Shift+F"), &[("on", "true or false; default toggles", false)], false),
        spec("reference.to_data", "Convert to data", "Layers", "Copies a reference layer's lines, areas and points (a GPS trace's tracks and waypoints) into the active layer as new ways and nodes, simplified (one undo step). Only from sources whose license allows it in OSM", None, &[("index", "the reference layer; default: the selected feature's", false), ("feature", "only this feature of it", false), ("tolerance", "meters of simplification (0 keeps every point; default 3)", false)], true),
        spec("reference.transfer_tag", "Copy a property from reference points to ways", "Data", "For each way matching a query (default footway=sidewalk), the most common value of a property among a reference layer's points within some meters, written as a tag where the way has none (e.g. surfaces suggested by an AI classifier such as Deep Pavements)", None, &[("property", "the points' property, e.g. surface", true), ("key", "the tag to write; default the property's name", false), ("layer", "reference layer index; default the selected or first one", false), ("match", "which ways (search syntax); default footway=sidewalk", false), ("meters", "how far points count; default 5", false), ("overwrite", "true: replace existing values too", false)], true),
        spec("tag.wiki_card", "Tag documentation (offline)", "Data", "What the downloaded OSM wiki says about a key or tag: description, status, replacements, where it goes, what it implies and goes with; no network (see tag.wiki_offline)", None, &[("key", "key", true), ("value", "value (optional)", false), ("lang", "language; default the interface's", false)], false),
        spec("tag.wiki_offline", "Download the OSM wiki for offline use", "Data", "Keeps the wiki's tag descriptions, status and replacements on this computer (from taginfo, ≈26 MB download, ≈2 MB kept): wiki cards and outdated tag warnings work offline and send nothing", None, &[("remove", "true: delete the downloaded copy", false)], false),
        spec("tag.wiki", "Look a tag up in the OSM wiki", "Data", "Description, status (approved, deprecated…), image, page in your language and usage of a key or tag, from the OSM wiki and taginfo", None, &[("key", "key", true), ("value", "value (optional)", false), ("lang", "language; default the interface's", false)], false),
        spec("filter.only", "Show only some objects", "View", "Hide everything but these objects: a relation with its members and their nodes, a way with its nodes, a node alone; without ids, show everything again", None, &[("ids", "ids, e.g. [\"w12\", \"r3\"]; omit to show all", false), ("id", "one id", false)], false),
        spec("filter.list", "List view filters", "View", "The filters and whether they are on", None, &[], false),
        spec("filter.levels", "Hide levels", "View", "Hide everything on some levels (layer=*, else bridges 1, tunnels -1, the ground 0): the metro underground, bridges…; without \"hidden\", says which are hidden and which the data has", None, &[("hidden", "levels to hide, e.g. [-1, -2]; [] shows all", false)], false),
        spec("osm.conflicts", "Check upload conflicts", "File", "Asks the server for the current version of everything you changed; merges what doesn't clash and lists what does", None, &[], false),
        spec("conflict.list", "List upload conflicts", "File", "Objects changed both here and on the server, with the clashing parts", None, &[], false),
        spec("conflict.choose", "Choose a side in a conflict", "File", "Keep mine or take theirs for one clashing part (or all parts with \"part\" omitted)", None, &[("index", "conflict position", true), ("side", "\"mine\" or \"theirs\"", true), ("part", "e.g. \"tag:name\", \"position\", \"nodes\", \"members\", \"existence\"", false)], false),
        spec("conflict.apply", "Apply conflict choices", "File", "Applies the decided conflicts; the next upload then goes through", None, &[], false),
        spec("osm.upload", "Upload changes", "File", "Uploads the pending changes of the active layer, in parts of 1000 and changesets of 10000 when there are more (needs a signed-in account; refuses while there are validation errors)", None, &[("comment", "changeset comment", true), ("source", "changeset source", false), ("review", "true: ask for a review of the edits (review_requested=yes)", false), ("tags", "object {key: value}: more changeset tags (hashtags, locale…)", false), ("changeset", "id of one of your open changesets to upload into (its own tags stay)", false), ("keep_open", "true: leave the changeset open afterwards", false), ACCOUNT], false),
        spec("data.review", "Review changes", "Data", "Lists what an upload would send, with preset names, a suggested changeset comment and the validator's issues", None, &[], false),
        spec("data.validate", "Validate", "Data", "Checks the data for problems (crossing roads, deprecated tags, untagged ways…) and lists them with fixes", None, &[("scope", "\"changes\" (default) or \"all\"", false)], false),
        spec("issue.fix", "Fix issue", "Data", "Applies the suggested fix of an issue from the last validation; a fix that asks for a choice (untagged: choose a type) only selects its objects and answers {choose_type, next: \"preset.apply\"}", None, &[("index", "issue position", true)], false),
        spec("data.info", "Data summary", "Data", "Count objects and changes in the active layer", None, &[], false),
        spec("app.actions", "List actions", "App", "Return all actions with their parameters", None, &[], false),
    ]
}

impl Editor {
    pub fn actions(&self) -> Vec<ActionSpec> {
        let mut v = core_specs().to_vec();
        v.extend(self.modules.iter().filter(|(_, on)| *on).flat_map(|(m, _)| m.actions()));
        v.extend(self.tools.iter().map(|t| tool_spec(t.as_ref())));
        v
    }

    pub fn action(&self, id: &str) -> Option<ActionSpec> {
        if let Some(s) = core_specs().iter().find(|s| s.id == id) {
            return Some(s.clone());
        }
        if let Some(t) = id.strip_prefix("tool.") {
            return self.tool(t).map(tool_spec);
        }
        self.modules.iter().filter(|(_, on)| *on).flat_map(|(m, _)| m.actions()).find(|s| s.id == id)
    }

    pub fn open_loaded(&mut self, path: PathBuf, ds: DataSet, stats: mapache_io::ReadStats, millis: u64) -> Result<Value, String> {
        let v = self.add_loaded(path.clone(), ds, stats, millis)?;
        self.journal.push(ActionCall::new("file.open", json!({ "path": path })));
        Ok(v)
    }

    pub fn other_world(&self, ds: &DataSet) -> Option<String> {
        let from = ds.server.as_deref()?;
        if mapache_io::osm_auth::same_world(from, &self.server.web) {
            return None;
        }
        Some(format!("this data comes from {0}, another map than the one in use ({1}), so switch to it to open this", crate::server_label(from), crate::server_label(&self.server.web)))
    }

    fn add_loaded(&mut self, path: PathBuf, ds: DataSet, stats: mapache_io::ReadStats, millis: u64) -> Result<Value, String> {
        if let Some(why) = self.other_world(&ds) {
            return Err(why);
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let idx = self.add_layer(Layer::new(name, ds, Some(path)));
        if stats.renumbered > 0 {
            self.emit(Event::Message(crate::trn("{n} new object renumbered, as its id was too low to load", "{n} new objects renumbered, as their ids were too low to load", stats.renumbered)));
        }
        Ok(json!({
            "layer": idx,
            "nodes": stats.nodes, "ways": stats.ways, "relations": stats.relations,
            "incomplete": stats.incomplete, "renumbered": stats.renumbered,
            "millis": millis,
        }))
    }

    pub fn add_downloaded(&mut self, ds: DataSet, name: &str, new_layer: bool, server: &mapache_io::osm_auth::Server) -> Value {
        let counts = ds.live_counts();
        let web = server.web.clone();
        let other = self.layer().filter(|l| !new_layer && l.server() != Some(web.as_str()) && (l.server().is_some() || l.ds.has_server_objects())).map(|l| l.ds.server.clone());
        match self.layer_mut() {
            Some(l) if !new_layer && other.is_none() => {
                l.ds.server = Some(web);
                let st = l.ds.merge(&ds);
                self.emit(Event::DataChanged);
                self.emit(Event::LayersChanged);
                let kept = if st.conflicts > 0 { format!(", {} changed on the server since you edited them (kept yours)", st.conflicts) } else { String::new() };
                self.emit(Event::Message(format!("Downloaded {0} nodes and {1} ways ({2} new, {3} updated{kept})", counts.0, counts.1, st.added, st.updated)));
                json!({ "merged": true, "added": st.added, "updated": st.updated, "conflicts": st.conflicts })
            }
            _ => {
                let mut ds = ds;
                ds.server = Some(web);
                let mut layer = Layer::new(name, ds, None);
                layer.saved_at = Some(0);
                let checkable = self.layer().is_some_and(|l| !l.ds.upload_never && crate::download::can_check(&l.ds));
                let idx = self.add_layer(layer);
                let why = match other {
                    Some(Some(from)) => format!(" (the active one has data from {})", crate::server_label(&from)),
                    Some(None) if checkable => format!(" (the active one has data from a file that doesn't say its server, so check it against {} first, from its menu in Layers)", crate::server_label(&server.web)),
                    Some(None) => " (the active one has data from a file that doesn't say its server)".to_string(),
                    None => String::new(),
                };
                self.emit(Event::Message(format!("Downloaded {} nodes, {} ways from {} into a new layer{why}", counts.0, counts.1, crate::server_label(&server.web))));
                json!({ "merged": false, "layer": idx, "nodes": counts.0, "ways": counts.1 })
            }
        }
    }

    pub fn missing_members(&self, p: &Value) -> Result<(Vec<OsmId>, Vec<OsmId>, Vec<OsmId>), String> {
        let prims = match p.get("ids") {
            Some(_) => self.ids_param(p, false)?,
            None => self.selection().to_vec(),
        };
        let l = self.layer().ok_or("no layer")?;
        let rels: Vec<_> = prims.iter().filter_map(|&p| p.relation()).collect();
        if rels.is_empty() {
            return Err("Select a relation first".into());
        }
        let (mut missing, mut then): (Vec<OsmId>, Vec<OsmId>) = (Vec::new(), Vec::new());
        for &r in &rels {
            let (ids, routes) = l.ds.members_to_download(r);
            for (from, to) in [(ids, &mut missing), (routes, &mut then)] {
                for id in from {
                    if !to.contains(&id) {
                        to.push(id);
                    }
                }
            }
        }
        if missing.is_empty() {
            return Err("All members are already downloaded".into());
        }
        Ok((rels.into_iter().map(|r| l.ds.osm_id(Prim::Relation(r))).collect(), missing, then))
    }

    pub fn add_members(&mut self, rels: &[OsmId], ds: DataSet, gone: usize) -> Value {
        let Some(l) = self.layer_mut() else { return json!({ "downloaded": 0 }) };
        let lacking = |ds: &DataSet| rels.iter().filter_map(|&id| ds.find_relation(id.id)).map(|r| ds.members_to_download(r).0.len()).sum::<usize>();
        let before = lacking(&l.ds);
        l.ds.merge(&ds);
        let after = lacking(&l.ds);
        self.emit(Event::DataChanged);
        self.emit(Event::LayersChanged);
        let not_found = if gone > 0 { format!(", {gone} not on the server any more") } else { String::new() };
        let downloaded = before.saturating_sub(after);
        self.emit(Event::Message(format!("Downloaded {downloaded} missing members{not_found}")));
        json!({ "downloaded": downloaded, "still_missing": after, "gone": gone })
    }

    pub fn server_objects(&self, p: &Value) -> Result<Vec<OsmId>, String> {
        let prims = match p.get("ids") {
            Some(_) => self.ids_param(p, false)?,
            None => self.selection().to_vec(),
        };
        let l = self.layer().ok_or("no layer")?;
        if prims.is_empty() {
            return Err("Select something first".into());
        }
        if l.server().is_none() {
            return Err("This layer's data came from a file, not from a server".into());
        }
        let ids: Vec<OsmId> = prims.iter().map(|&q| l.ds.osm_id(q)).filter(|i| i.id > 0).collect();
        if ids.is_empty() {
            return Err("The selection is all new, and none of it is on the server yet".into());
        }
        Ok(ids)
    }

    pub fn update_sources(&self) -> Result<(Vec<mapache_core::BBox>, Vec<(String, mapache_core::BBox)>), String> {
        let l = self.layer().ok_or("no layer")?;
        if l.server().is_none() || (l.ds.bounds.is_empty() && l.queries.is_empty()) {
            return Err("This layer has no downloaded areas to update".into());
        }
        let mut v: Vec<mapache_core::BBox> = Vec::new();
        for b in &l.ds.bounds {
            if !v.contains(b) {
                v.push(*b);
            }
        }
        Ok((v, l.queries.clone()))
    }

    pub fn apply_update(&mut self, ds: DataSet, gone: &[OsmId]) -> Value {
        let Some(l) = self.layer_mut() else { return Value::Null };
        let st = l.ds.merge(&ds);
        let (dropped, kept) = l.ds.forget_deleted_on_server(gone);
        l.prune_selection();
        self.invalidate_issues();
        self.emit(Event::DataChanged);
        self.emit(Event::SelectionChanged);
        self.emit(Event::LayersChanged);
        let mut more = String::new();
        if st.conflicts > 0 {
            more.push_str(&format!(", {} changed on the server since you edited them (kept yours)", st.conflicts));
        }
        if !kept.is_empty() {
            more.push_str(&format!(", {} deleted there but edited or still used here (kept)", kept.len()));
        }
        self.emit(Event::Message(format!("Updated from the server: {} newer, {} deleted there{more}", st.updated + st.added, dropped.len())));
        json!({ "updated": st.updated, "added": st.added, "conflicts": st.conflicts, "deleted": dropped.len(), "kept": kept.iter().map(ToString::to_string).collect::<Vec<_>>() })
    }

    pub fn apply_area_update(&mut self, ds: DataSet, areas: &[mapache_core::BBox]) -> (Value, Vec<OsmId>) {
        let Some(l) = self.layer_mut() else { return (Value::Null, Vec::new()) };
        let st = l.ds.merge(&ds);
        let mut absent: Vec<OsmId> = Vec::new();
        for b in areas {
            for id in l.ds.absent_from(&ds, b) {
                if !absent.contains(&id) {
                    absent.push(id);
                }
            }
        }
        self.invalidate_issues();
        self.emit(Event::DataChanged);
        self.emit(Event::LayersChanged);
        let kept = if st.conflicts > 0 { format!(", {} changed on the server since you edited them (kept yours)", st.conflicts) } else { String::new() };
        self.emit(Event::Message(format!("Updated {} areas: {} new, {} updated{kept}", areas.len(), st.added, st.updated)));
        (json!({ "areas": areas.len(), "added": st.added, "updated": st.updated, "conflicts": st.conflicts, "to_check": absent.len() }), absent)
    }

    pub fn add_referrers(&mut self, ds: DataSet) -> Value {
        let whole = |m: &mapache_core::Meta| m.is_live() && !m.is_incomplete();
        let ways = ds.way_indices().filter(|&w| whole(&ds.way(w).meta.get())).count();
        let rels = ds.relation_indices().filter(|&r| whole(&ds.relation(r).meta.get())).count();
        let Some(l) = self.layer_mut() else { return Value::Null };
        let st = l.ds.merge(&ds);
        self.invalidate_issues();
        self.emit(Event::DataChanged);
        self.emit(Event::LayersChanged);
        self.emit(Event::Message(format!("Downloaded {ways} ways and {rels} relations that use the selection ({} new here)", st.added)));
        json!({ "ways": ways, "relations": rels, "added": st.added, "updated": st.updated })
    }

    pub fn add_reference(&mut self, path: PathBuf, data: mapache_io::vector::VectorLayer) -> Value {
        self.add_reference_as(path, data, None, None)
    }

    pub fn add_reference_as(&mut self, path: PathBuf, data: mapache_io::vector::VectorLayer, name: Option<String>, task: Option<crate::tasking::TaskArea>) -> Value {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let name = name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| path.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let features = data.features.len();
        for w in &data.warnings {
            self.emit(Event::Message(format!("{name}: {w}")));
        }
        self.references.push(crate::ReferenceLayer {
            uid: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            name,
            path,
            data,
            visible: true,
            task,
        });
        self.emit(Event::LayersChanged);
        json!({ "index": self.references.len() - 1, "features": features })
    }

    pub fn task_check(&self) -> Option<(crate::tasking::TaskArea, Vec<mapache_core::Prim>)> {
        let tasks: Vec<&crate::ReferenceLayer> = self.references.iter().filter(|r| r.task.is_some()).collect();
        let task = tasks.first()?.task.clone()?;
        let areas: Vec<&[mapache_core::LatLon]> = tasks.iter().flat_map(|r| r.data.features.iter().flat_map(|f| f.outer_rings())).collect();
        let l = self.layer()?;
        Some((task, crate::tasking::outside(&l.ds, &areas)))
    }

    pub fn check(&self, id: &str) -> Result<(), String> {
        if self.module_with_action(id).is_some() {
            return Ok(());
        }
        let needs_layer = !matches!(
            id,
            "file.open" | "file.new" | "session.reset" | "app.actions" | "preset.packs" | "osm.download" | "osm.download_polygon" | "reference.open" | "reference.close" | "reference.select" | "reference.clear" | "reference.rename" | "reference.set_visible" | "reference.to_data"
        );
        if id == "osm.download_polygon" && self.selected_feature().is_none_or(|f| !f.is_area()) {
            return Err("Select a polygon of a reference layer first".into());
        }
        let Some(l) = self.layer() else {
            return if needs_layer { Err("Open or create a layer first".into()) } else { Ok(()) };
        };
        match id {
            "edit.undo" if !l.history.can_undo() => Err("Nothing to undo".into()),
            "edit.redo" if !l.history.can_redo_on(&l.ds) => Err("Nothing to redo".into()),
            "selection.back" if l.selection_history().previous().is_none() => Err("There is no earlier selection".into()),
            "selection.forward" if !l.selection_history().has_next() => Err("There is no later selection".into()),
            "selection.connected" if !l.selection().iter().any(|p| matches!(p, Prim::Way(_))) => Err("Select a way first".into()),
            "selection.pin" if l.selection().is_empty() => Err("Select something first".into()),
            "file.save" if l.path.is_none() => Err("Specify a path with \"path\"".into()),
            "relation.download_members" => self.missing_members(&Value::Null).map(|_| ()),
            "osm.update" | "osm.download_referrers" => self.server_objects(&Value::Null).map(|_| ()),
            "osm.update_areas" => self.update_sources().map(|_| ()),
            "layer.merge" if self.layers.len() < 2 => Err("There is only one layer".into()),
            "filter.toggle" if !self.view.filters.any_set() => Err("No view filters set".into()),
            _ => match id.strip_prefix("tool.") {
                Some(t) => self.tool(t).ok_or("unknown tool")?.check(&l.ds, &l.selection),
                None => Ok(()),
            },
        }
    }

    pub fn run(&mut self, call: &ActionCall) -> Result<Value, String> {
        let r = self.dispatch(&call.action, &call.params);
        let mutates = call.action.starts_with("tool.")
            || core_specs().iter().any(|s| s.id == call.action && s.mutates);
        if r.is_ok() && mutates {
            self.journal.push(call.clone());
        }
        if let Err(e) = &r {
            self.emit(Event::Error(e.clone()));
        }
        r
    }

    pub fn run_id(&mut self, id: &str, params: Value) -> Result<Value, String> {
        self.run(&ActionCall::new(id, params))
    }

    fn dispatch(&mut self, id: &str, p: &Value) -> Result<Value, String> {
        if let Some(tool) = id.strip_prefix("tool.") {
            self.check(id)?;
            let (cmd, select) = self.preview_tool(tool, p)?;
            let summary = cmd.name.clone();
            let mechanical = self.tool(tool).is_some_and(|t| t.mechanical());
            let changed = self.commit(cmd, select);
            if changed && mechanical && let Some(l) = self.layer_mut() {
                l.history.mark_mechanical();
            }
            return Ok(json!({ "changed": changed, "summary": summary }));
        }
        if let Some(work) = self.detached(id, p) {
            return work();
        }
        if let Some(plan) = self.plan_download(id, p) {
            return self.download_here(plan?);
        }
        match id {
            "file.open" => {
                let path = PathBuf::from(str_param(p, "path")?);
                let t = Instant::now();
                let (ds, stats) = mapache_io::read_file(&path)?;
                self.add_loaded(path, ds, stats, t.elapsed().as_millis() as u64)
            }
            "session.reset" => {
                let unsaved: Vec<&str> = self.layers.iter().filter(|l| l.has_unsaved_edits()).map(|l| l.name.as_str()).collect();
                if !unsaved.is_empty() && !p.get("force").and_then(Value::as_bool).unwrap_or(false) {
                    return Err(format!("unsaved edits in {}; pass \"force\": true to discard them", unsaved.join(", ")));
                }
                self.layers.clear();
                self.active = None;
                self.references.clear();
                self.ref_selection = None;
                self.issues.clear();
                self.invalidate_issues();
                self.conflicts.clear();
                self.conflicts_layer = None;
                self.clipboard = None;
                self.view.filters = Default::default();
                self.view.version += 1;
                self.journal.clear();
                self.emit(Event::LayersChanged);
                self.emit(Event::DataChanged);
                self.emit(Event::SelectionChanged);
                Ok(Value::Null)
            }
            "file.new" => {
                let name = p.get("name").and_then(Value::as_str).unwrap_or("New layer");
                let idx = self.add_layer(Layer::new(name, DataSet::new(), None));
                Ok(json!({ "layer": idx }))
            }
            "file.save" => {
                self.check(id).or_else(|e| if p.get("path").is_some() { Ok(()) } else { Err(e) })?;
                let l = self.layer_mut().ok_or("no layer")?;
                let path = match p.get("path").and_then(Value::as_str) {
                    Some(s) => PathBuf::from(s),
                    None => l.path.clone().ok_or("missing \"path\"")?,
                };
                if !mapache_io::is_osm_xml(&path) {
                    return Err(format!("can only save OSM XML (.osm); choose a .osm path instead of {}", path.display()));
                }
                mapache_io::write_file(&l.ds, &path)?;
                l.name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                l.path = Some(path.clone());
                l.saved_at = Some(l.history.len_done());
                self.emit(Event::LayersChanged);
                self.emit(Event::Message(format!("Saved to {}", path.display())));
                Ok(json!({ "path": path }))
            }
            "reference.to_data" => {
                let (index, only) = match (p.get("index").and_then(Value::as_u64), self.ref_selection) {
                    (Some(i), _) => (i as usize, p.get("feature").and_then(Value::as_u64).map(|f| f as usize)),
                    (None, Some((l, f))) => (l, Some(f)),
                    (None, None) => return Err("Select a reference layer's line, or give its \"index\"".into()),
                };
                let layer = self.references.get(index).ok_or("no such reference layer")?;
                let features: Vec<mapache_io::vector::Feature> = match only {
                    Some(f) => vec![layer.data.features.get(f).ok_or("no such feature")?.clone()],
                    None => layer.data.features.clone(),
                };
                let tolerance = p.get("tolerance").and_then(Value::as_f64).unwrap_or(3.0).max(0.0);
                if self.layer().is_none() {
                    self.dispatch("file.new", &json!({}))?;
                }
                let l = self.layer_mut().ok_or("no layer")?;
                let mut cmd = Command::new("Convert to data");
                let (mut ways, mut points) = (0, 0);
                let mut select = Vec::new();
                for f in &features {
                    let name = f.properties.iter().find(|(k, _)| k.eq_ignore_ascii_case("name")).map(|(_, v)| v.clone()).filter(|v| !v.is_empty());
                    for g in &f.parts {
                        match g {
                            mapache_io::vector::Geometry::Point(at) => {
                                let n = cmd.add_node(&mut l.ds, *at);
                                if let Some(nm) = &name {
                                    let t = l.ds.make_tags([("name", nm.as_str())]);
                                    cmd.push(Edit::Tags { prim: Prim::Node(n), tags: t });
                                }
                                select.push(Prim::Node(n));
                                points += 1;
                            }
                            mapache_io::vector::Geometry::Line(pts) => {
                                if let Some(w) = new_way(&mut l.ds, &mut cmd, &simplify_line(pts, tolerance), false) {
                                    select.push(Prim::Way(w));
                                    ways += 1;
                                }
                            }
                            mapache_io::vector::Geometry::Polygon(rings) => {
                                for r in rings {
                                    if let Some(w) = new_way(&mut l.ds, &mut cmd, &simplify_line(r, tolerance), true) {
                                        select.push(Prim::Way(w));
                                        ways += 1;
                                    }
                                }
                            }
                        }
                    }
                }
                if ways + points == 0 {
                    return Err("Nothing to convert (no lines, areas or points)".into());
                }
                cmd.name = format!("Convert to data: {ways} ways, {points} points");
                self.commit(cmd, Some(select));
                self.emit(Event::Message(format!("{ways} ways and {points} points from the reference layer: tag them before uploading")));
                Ok(json!({ "ways": ways, "points": points }))
            }
            "gpx.open" | "gpx.area" => {
                let p = match p.get("text").or(p.get("texts")) {
                    Some(_) => p.clone(),
                    None => self.gpx_fetch(id, p)()?,
                };
                let texts: Vec<&str> = match (p.get("text").and_then(Value::as_str), p.get("texts").and_then(Value::as_array)) {
                    (Some(t), _) => vec![t],
                    (None, Some(a)) => a.iter().filter_map(Value::as_str).collect(),
                    _ => return Err("no GPS trace to open".into()),
                };
                let mut data = mapache_io::vector::VectorLayer { features: Vec::new(), warnings: Vec::new() };
                for t in texts {
                    let page = mapache_io::vector::read_gpx(t)?;
                    data.features.extend(page.features);
                    data.warnings.extend(page.warnings);
                }
                if data.features.is_empty() {
                    return Err(if id == "gpx.area" { "no public GPS traces in this area".into() } else { "the trace has no points (the server may still be processing it)".into() });
                }
                let (file, name) = match id {
                    "gpx.open" => (format!("osm-trace-{}.gpx", u64_param(&p, "id")?), p.get("name").and_then(Value::as_str).map(str::to_string)),
                    _ => ("osm-traces.gpx".to_string(), Some(p.get("name").and_then(Value::as_str).unwrap_or("OSM GPS traces").to_string())),
                };
                Ok(self.add_reference_as(PathBuf::from(file), data, name, None))
            }
            "reference.open" => {
                let path = PathBuf::from(str_param(p, "path")?);
                let data = mapache_io::vector::read_vector(&path)?;
                let name = p.get("name").and_then(Value::as_str).map(str::to_string);
                let task = p.get("task_url").and_then(Value::as_str).and_then(|u| crate::tasking::TaskArea::from_url(u, p.get("site").and_then(Value::as_str)));
                Ok(self.add_reference_as(path, data, name, task))
            }
            "layer.rename" | "layer.set_visible" => {
                let i = match p.get("index").and_then(Value::as_u64) {
                    Some(i) => i as usize,
                    None => self.active.ok_or("no layer")?,
                };
                let l = self.layers.get_mut(i).ok_or("no such layer")?;
                if id == "layer.rename" {
                    let name = str_param(p, "name")?.trim();
                    if name.is_empty() {
                        return Err("the name cannot be empty".into());
                    }
                    l.name = name.to_string();
                } else {
                    l.visible = p.get("visible").and_then(Value::as_bool).unwrap_or(!l.visible);
                }
                self.emit(Event::LayersChanged);
                Ok(Value::Null)
            }
            "reference.rename" | "reference.set_visible" => {
                let i = u64_param(p, "index")? as usize;
                let r = self.references.get_mut(i).ok_or("no such reference layer")?;
                if id == "reference.rename" {
                    let name = str_param(p, "name")?.trim();
                    if name.is_empty() {
                        return Err("the name cannot be empty".into());
                    }
                    r.name = name.to_string();
                } else {
                    r.visible = p.get("visible").and_then(Value::as_bool).unwrap_or(!r.visible);
                }
                self.emit(Event::LayersChanged);
                Ok(Value::Null)
            }
            "reference.close" => {
                let i = u64_param(p, "index")? as usize;
                if i >= self.references.len() {
                    return Err("no such reference layer".into());
                }
                self.references.remove(i);
                self.ref_selection = None;
                self.emit(Event::LayersChanged);
                Ok(Value::Null)
            }
            "reference.select" => {
                let l = u64_param(p, "layer")? as usize;
                let f = u64_param(p, "feature")? as usize;
                let feature = self.references.get(l).and_then(|r| r.data.features.get(f)).ok_or("no such feature")?;
                let label = feature.label();
                self.ref_selection = Some((l, f));
                self.emit(Event::SelectionChanged);
                Ok(json!({ "label": label }))
            }
            "reference.clear" => {
                self.ref_selection = None;
                self.emit(Event::SelectionChanged);
                Ok(Value::Null)
            }
            "layer.activate" => {
                let i = u64_param(p, "index")? as usize;
                if i >= self.layers.len() {
                    return Err("no such layer".into());
                }
                self.active = Some(i);
                self.emit(Event::LayersChanged);
                self.emit(Event::DataChanged);
                self.emit(Event::SelectionChanged);
                Ok(Value::Null)
            }
            "layer.merge" => {
                let from = u64_param(p, "from")? as usize;
                let into = match p.get("into").and_then(Value::as_u64) {
                    Some(i) => i as usize,
                    None => self.active.ok_or("no layer")?,
                };
                if from >= self.layers.len() || into >= self.layers.len() {
                    return Err("no such layer".into());
                }
                if from == into {
                    return Err("a layer can't be merged into itself".into());
                }
                let (a, b) = (&self.layers[into], &self.layers[from]);
                let origins: Vec<Option<&str>> = [a, b].iter().filter(|l| l.ds.has_server_objects()).map(|l| l.server()).collect();
                if let [x, y] = origins[..] {
                    match (x, y) {
                        (Some(x), Some(y)) if x != y => return Err(format!("the layers hold data from two servers ({} and {})", crate::server_label(x), crate::server_label(y))),
                        (Some(s), None) | (None, Some(s)) => return Err(format!("the layers hold data from {} and from a file that doesn't say its server", crate::server_label(s))),
                        _ => {}
                    }
                }
                let origin = origins.first().map(|s| s.map(str::to_string));
                let other = self.layers.remove(from);
                let into = if from < into { into - 1 } else { into };
                let name = other.name.clone();
                let target = &mut self.layers[into];
                let st = target.ds.merge_layer(&other.ds);
                if let Some(server) = origin {
                    target.ds.server = server;
                }
                target.mark_unsaved();
                self.active = Some(into);
                self.emit(Event::LayersChanged);
                self.emit(Event::DataChanged);
                self.emit(Event::SelectionChanged);
                let kept = if st.conflicts > 0 { format!(", {} edited in both (kept the target's)", st.conflicts) } else { String::new() };
                self.emit(Event::Message(format!("Merged {name}: {} added, {} updated{kept}", st.added, st.updated)));
                Ok(json!({ "added": st.added, "updated": st.updated, "conflicts": st.conflicts, "layer": into }))
            }
            "layer.close" => {
                let i = match p.get("index").and_then(Value::as_u64) {
                    Some(i) => i as usize,
                    None => self.active.ok_or("no layer")?,
                };
                if i >= self.layers.len() {
                    return Err("no such layer".into());
                }
                if self.acting.is_some() && self.layers[i].has_unsaved_edits() {
                    return Err("layer.close: that layer has unsaved edits, and only the user closes it".into());
                }
                let closed = self.layers.remove(i);
                if let Some(kept) = &mut self.batch_closed {
                    kept.push(closed);
                }
                self.active = match self.active {
                    _ if self.layers.is_empty() => None,
                    Some(a) if a > i => Some(a - 1),
                    Some(a) if a < i => Some(a),
                    _ => Some(i.min(self.layers.len() - 1)),
                };
                self.emit(Event::LayersChanged);
                self.emit(Event::DataChanged);
                self.emit(Event::SelectionChanged);
                Ok(Value::Null)
            }
            "edit.undo" | "edit.redo" | "edit.history_go" => {
                self.check(id)?;
                let l = self.layer_mut().ok_or("no layer")?;
                let name = match id {
                    "edit.undo" => l.history.undo(&mut l.ds).map(|n| format!("Undone: {n}")),
                    "edit.redo" => l.history.redo(&mut l.ds).map(|n| format!("Redone: {n}")),
                    _ => {
                        let n = u64_param(p, "done")? as usize;
                        l.history.go_to(&mut l.ds, n);
                        Some(format!("History at step {n}"))
                    }
                };
                l.prune_selection();
                self.emit(Event::DataChanged);
                self.emit(Event::SelectionChanged);
                if let Some(n) = name {
                    self.emit(Event::Message(n));
                }
                Ok(Value::Null)
            }
            "selection.set" | "selection.add" | "selection.toggle" => {
                let ids = self.ids_param(p, false)?;
                if id == "selection.set" {
                    self.set_selection(merged_selection(Vec::new(), ids, false));
                } else {
                    self.refine_selection(merged_selection(self.selection().to_vec(), ids, id == "selection.toggle"));
                }
                Ok(json!({ "count": self.selection().len() }))
            }
            "selection.clear" => {
                self.set_selection(Vec::new());
                Ok(Value::Null)
            }
            "selection.back" | "selection.forward" => {
                let back = id == "selection.back";
                match self.select_from_history(back, None) {
                    Some(n) => Ok(json!({ "count": n })),
                    None if back => Err("There is no earlier selection".into()),
                    None => Err("There is no later selection".into()),
                }
            }
            "selection.connected" => {
                let from = self.ids_param(p, true)?;
                let found = self.connected_pieces(&from);
                let n = found.added.len();
                if n == 0 {
                    if found.forks.is_empty() {
                        return Err("No piece of the same type and name goes on from it".into());
                    }
                    return Err("The line forks right there, add the piece to follow to the selection".into());
                }
                let l = self.layer().ok_or("no layer")?;
                let forks: Vec<String> = found.forks.iter().map(|&x| l.ds.osm_id(Prim::Node(x)).to_string()).collect();
                let sel = merged_selection(l.selection.clone(), from.into_iter().chain(found.added.into_iter().map(Prim::Way)), false);
                self.refine_selection(sel);
                self.emit(Event::Message(if forks.is_empty() {
                    crate::trn("{n} connected piece added", "{n} connected pieces added", n)
                } else {
                    crate::trn("{n} connected piece added, up to where the line forks", "{n} connected pieces added, up to where the line forks", n)
                }));
                Ok(json!({ "added": n, "forks": forks }))
            }
            "selection.history" => {
                let l = self.layer().ok_or("no layer")?;
                let h = l.selection_history();
                let now = std::time::SystemTime::now();
                let list: Vec<Value> = h
                    .entries()
                    .enumerate()
                    .map(|(i, e)| {
                        let live: Vec<Prim> = e.prims.iter().copied().filter(|&x| l.ds.is_live(x)).collect();
                        let ids: Vec<String> = live.iter().take(20).map(|&x| l.ds.osm_id(x).to_string()).collect();
                        let seconds = now.duration_since(e.when).map_or(0, |d| d.as_secs());
                        json!({ "index": i, "count": live.len(), "ids": ids, "seconds": seconds, "current": h.current() == Some(i) })
                    })
                    .collect();
                Ok(Value::Array(list))
            }
            "selection.restore" => {
                let index = u64_param(p, "index")? as usize;
                let pinned = p.get("pinned").and_then(Value::as_bool).unwrap_or(false);
                let add = p.get("add").and_then(Value::as_bool).unwrap_or(false);
                let added = if add || pinned {
                    let l = self.layer().ok_or("no layer")?;
                    let h = l.selection_history();
                    let prims = if pinned { h.pins().get(index).map(|x| &x.prims) } else { h.entries().nth(index).map(|e| &e.prims) };
                    let found: Vec<Prim> = prims.map(|ps| ps.iter().copied().filter(|&x| l.ds.is_live(x)).collect()).unwrap_or_default();
                    let n = found.len();
                    if n > 0 {
                        if add {
                            self.refine_selection(merged_selection(l.selection.clone(), found, false));
                        } else {
                            self.set_selection(found);
                        }
                    }
                    n
                } else {
                    self.select_from_history(false, Some(index)).unwrap_or(0)
                };
                if added == 0 {
                    return Err("No such selection, or none of its objects are left".into());
                }
                Ok(json!({ "count": self.selection().len() }))
            }
            "selection.pin" => {
                let name = p.get("name").and_then(Value::as_str).map(|s| s.trim().to_string());
                let prims = match p.get("recent").and_then(Value::as_u64) {
                    Some(i) => {
                        let l = self.layer().ok_or("no layer")?;
                        let e = l.selection_history().entries().nth(i as usize).ok_or("No such selection")?;
                        let live: Vec<Prim> = e.prims.iter().copied().filter(|&x| l.ds.is_live(x)).collect();
                        if live.is_empty() {
                            return Err("No such selection, or none of its objects are left".into());
                        }
                        live
                    }
                    None => self.ids_param(p, true)?,
                };
                if prims.is_empty() {
                    return Err("Select something first".into());
                }
                let n = prims.len();
                let l = self.layer_mut().ok_or("no layer")?;
                let index = l.selections.pin(prims, name);
                self.emit(Event::Message(crate::trn("{n} object pinned, in the list of recent selections", "{n} objects pinned, in the list of recent selections", n)));
                Ok(json!({ "index": index, "count": n }))
            }
            "selection.pins" => {
                let l = self.layer().ok_or("no layer")?;
                let list: Vec<Value> = l
                    .selection_history()
                    .pins()
                    .iter()
                    .enumerate()
                    .map(|(i, x)| {
                        let live: Vec<Prim> = x.prims.iter().copied().filter(|&p| l.ds.is_live(p)).collect();
                        let ids: Vec<String> = live.iter().take(20).map(|&p| l.ds.osm_id(p).to_string()).collect();
                        json!({ "index": i, "name": x.name, "count": live.len(), "ids": ids })
                    })
                    .collect();
                Ok(Value::Array(list))
            }
            "selection.rename_pin" => {
                let index = u64_param(p, "index")? as usize;
                let name = mapache_tools::str_param(p, "name")?.trim().to_string();
                let l = self.layer_mut().ok_or("no layer")?;
                if !l.selections.rename_pin(index, name) {
                    return Err("No such pinned selection".into());
                }
                Ok(Value::Null)
            }
            "selection.unpin" => {
                let index = u64_param(p, "index")? as usize;
                let l = self.layer_mut().ok_or("no layer")?;
                if !l.selections.unpin(index) {
                    return Err("No such pinned selection".into());
                }
                Ok(Value::Null)
            }
            "tag.replace" | "tag.replace_preview" => {
                let r = crate::replace::Replace::from_params(p)?;
                let query = p.get("query").and_then(Value::as_str).filter(|q| !q.trim().is_empty()).map(Query::parse).transpose()?;
                let all = p.get("all").and_then(Value::as_bool).unwrap_or(false);
                let base: Vec<Prim> = if p.get("ids").is_some() || !all { self.ids_param(p, true)? } else {
                    let l = self.layer().ok_or("no layer")?;
                    let ds = &l.ds;
                    (0..ds.node_count()).map(|i| Prim::Node(mapache_core::NodeIdx(i as u32)))
                        .chain((0..ds.way_count()).map(|i| Prim::Way(mapache_core::WayIdx(i as u32))))
                        .chain((0..ds.relation_count()).map(|i| Prim::Relation(mapache_core::RelIdx(i as u32))))
                        .filter(|&x| ds.is_live(x) && !ds.tags(x).is_empty())
                        .collect()
                };
                let l = self.layer().ok_or("no layer")?;
                let prims: Vec<Prim> = match &query {
                    Some(q) => base.into_iter().filter(|&x| q.matches(&l.ds, x)).collect(),
                    None => base,
                };
                let plan = crate::replace::plan(&l.ds, &prims, &r);
                let summary = json!({
                    "objects": plan.objects.len(),
                    "tags": plan.changes.len(),
                    "changes": plan.changes.iter().take(500).collect::<Vec<_>>(),
                    "conflicts": plan.conflicts,
                });
                if id == "tag.replace_preview" || plan.objects.is_empty() {
                    return Ok(summary);
                }
                let name = crate::trn("Replace in tags of {n} object", "Replace in tags of {n} objects", plan.objects.len());
                let l = self.layer_mut().ok_or("no layer")?;
                let mut cmd = Command::new(name);
                for (prim, edits) in &plan.objects {
                    let new = l.ds.tags_with(*prim, edits.iter());
                    cmd.push(Edit::Tags { prim: *prim, tags: new });
                }
                if self.commit(cmd, None) && let Some(l) = self.layer_mut() {
                    l.history.mark_mechanical();
                }
                Ok(summary)
            }
            "pack.list" => Ok(mapache_packs::manage::list_json()),
            "pack.get" => mapache_packs::manage::get_json(str_param(p, "id")?, p.get("merged").and_then(Value::as_bool).unwrap_or(false)),
            "pack.catalog" => mapache_packs::manage::catalog_json(p.get("refresh").and_then(Value::as_bool).unwrap_or(false)),
            "pack.install" => {
                let done = mapache_packs::manage::install(p)?;
                self.packs_changed();
                if done.refresh {
                    self.invalidate_issues();
                    self.emit(Event::DataChanged);
                }
                Ok(done.value)
            }
            "pack.remove" => {
                mapache_packs::manage::remove(str_param(p, "id")?, p.get("force").and_then(Value::as_bool).unwrap_or(false))?;
                self.packs_changed();
                self.invalidate_issues();
                self.emit(Event::DataChanged);
                Ok(Value::Null)
            }
            "pack.enable" => {
                mapache_packs::manage::enable(str_param(p, "id")?, bool_param(p, "on")?)?;
                self.packs_changed();
                self.invalidate_issues();
                self.emit(Event::DataChanged);
                Ok(Value::Null)
            }
            "pack.restore" | "pack.duplicate" | "pack.extend" => {
                use mapache_packs::manage;
                let pack = str_param(p, "id")?;
                let (asked, name) = (p.get("new_id").and_then(Value::as_str), p.get("name").and_then(Value::as_str));
                let done = match id {
                    "pack.restore" => manage::restore(pack)?,
                    "pack.duplicate" => manage::duplicate(pack, asked, name)?,
                    _ => manage::extend_pack(pack, asked, name)?,
                };
                self.packs_changed();
                if done.refresh {
                    self.invalidate_issues();
                    self.emit(Event::DataChanged);
                }
                Ok(done.value)
            }
            "preset.packs" => Ok(Value::Array(
                self.presets.packs().filter(|(_, on)| *on).map(|(pk, _)| json!({ "id": pk.id, "name": pk.name, "presets": pk.presets.len(), "builtin": pk.is_built_in() })).collect(),
            )),
            "data.query" => {
                let q = Query::parse(str_param(p, "query")?)?;
                let l = self.layer().ok_or("no layer")?;
                let found = q.run(&l.ds);
                let limit = p.get("limit").and_then(Value::as_u64).map_or(usize::MAX, |n| n as usize);
                let ids: Vec<String> = l.ds.id_strings(found.iter().take(limit).copied());
                Ok(json!({ "count": found.len(), "ids": ids }))
            }
            "selection.polygon" | "selection.box" => {
                let l = self.layer().ok_or("no layer")?;
                let mut found = if id == "selection.box" {
                    let b = mapache_tools::bbox_param(p, "bbox")?.ok_or("missing \"bbox\": [min_lat, min_lon, max_lat, max_lon]")?;
                    l.ds.in_box(&b)
                } else {
                    let ring: Vec<LatLon> = p.get("polygon").and_then(Value::as_array).ok_or("missing \"polygon\": [[lat, lon], ...]")?.iter().map(latlon).collect::<Result<_, _>>()?;
                    if ring.len() < 3 {
                        return Err("a polygon needs three points or more".into());
                    }
                    l.ds.in_polygon(&ring)
                };
                if self.view.filters.is_active() {
                    found.retain(|&x| self.view.filters.pickable(&l.ds, x));
                }
                let n;
                if p.get("add").and_then(Value::as_bool).unwrap_or(false) {
                    let sel = merged_selection(l.selection.clone(), found, false);
                    n = sel.len();
                    self.refine_selection(sel);
                } else {
                    n = found.len();
                    self.set_selection(found);
                }
                Ok(json!({ "count": n }))
            }
            "selection.query" => {
                let q = Query::parse(str_param(p, "query")?)?;
                let l = self.layer().ok_or("no layer")?;
                let found = q.run(&l.ds);
                let n = found.len();
                self.set_selection(found);
                self.emit(Event::Message(crate::trn("{n} object selected", "{n} objects selected", n)));
                Ok(json!({ "count": n }))
            }
            "edit.batch" => {
                let calls = p.get("calls").and_then(Value::as_array).ok_or("missing \"calls\" (a list of {action, params})")?.clone();
                let name = p.get("name").and_then(Value::as_str).unwrap_or("Batch").to_string();
                let marks: Vec<(u64, usize)> = self.layers.iter().map(|l| (l.uid, l.history.len_done())).collect();
                let before: Vec<(u64, String, bool)> = self.layers.iter().map(|l| (l.uid, l.name.clone(), l.visible)).collect();
                let active = self.active.and_then(|i| self.layers.get(i)).map(|l| l.uid);
                let ids = calls.iter().enumerate().map(|(i, c)| c.get("action").and_then(Value::as_str).ok_or_else(|| format!("call {i}: missing \"action\""))).collect::<Result<Vec<&str>, String>>()?;
                let outer = self.batch_closed.replace(Vec::new());
                let mut results = Vec::new();
                for (i, (c, id)) in calls.iter().zip(ids).enumerate() {
                    let failed = if matches!(id, "edit.undo" | "edit.redo" | "session.reset" | "layer.merge") {
                        Err(format!("{id} can't run inside a batch"))
                    } else {
                        self.dispatch(id, c.get("params").unwrap_or(&Value::Null))
                    };
                    match failed {
                        Ok(v) => results.push(v),
                        Err(e) => {
                            let closed = std::mem::replace(&mut self.batch_closed, outer).unwrap_or_default();
                            let mut all: Vec<Layer> = std::mem::take(&mut self.layers).into_iter().chain(closed).collect();
                            all.retain(|l| before.iter().any(|b| b.0 == l.uid));
                            all.sort_by_key(|l| before.iter().position(|b| b.0 == l.uid));
                            for (l, (_, name, visible)) in all.iter_mut().zip(&before) {
                                l.name = name.clone();
                                l.visible = *visible;
                            }
                            self.layers = all;
                            self.active = active.and_then(|uid| self.layers.iter().position(|l| l.uid == uid));
                            for (uid, mark) in &marks {
                                if let Some(l) = self.layers.iter_mut().find(|l| l.uid == *uid)
                                    && l.history.len_done() > *mark
                                {
                                    l.history.go_to(&mut l.ds, *mark);
                                    l.history.discard_redo();
                                }
                            }
                            self.emit(Event::LayersChanged);
                            self.emit(Event::DataChanged);
                            return Err(format!("call {i} ({id}): {e}; nothing of the batch was kept"));
                        }
                    }
                }
                let closed = std::mem::replace(&mut self.batch_closed, outer).unwrap_or_default();
                if let Some(kept) = &mut self.batch_closed {
                    kept.extend(closed);
                }
                let mechanical = p.get("mechanical").and_then(Value::as_bool).unwrap_or(false);
                for (uid, mark) in marks {
                    if let Some(l) = self.layers.iter_mut().find(|l| l.uid == uid)
                        && l.squash_history(mark, &name)
                        && mechanical
                    {
                        l.history.mark_mechanical();
                    }
                }
                Ok(json!({ "results": results }))
            }
            "edit.set_tags_each" => {
                let changes = p.get("changes").and_then(Value::as_object).ok_or("missing \"changes\" ({id: {key: value|null}})")?;
                let mut each: Vec<(Prim, Vec<(String, Option<String>)>)> = Vec::new();
                for (id, tags) in changes {
                    let prim = self.resolve(id)?;
                    let tags = tags.as_object().ok_or_else(|| format!("{id}: tags must be an object"))?;
                    each.push((prim, tags.iter().map(|(k, v)| (k.clone(), v.as_str().map(str::to_string))).collect()));
                }
                let name = p.get("name").and_then(Value::as_str).map_or_else(|| crate::trn("Change tags of {n} object", "Change tags of {n} objects", each.len()), str::to_string);
                let l = self.layer_mut().ok_or("no layer")?;
                let mut cmd = Command::new(name);
                for (prim, tags) in &each {
                    let new = l.ds.tags_with(*prim, tags.iter());
                    cmd.push(Edit::Tags { prim: *prim, tags: new });
                }
                Ok(json!({ "changed": self.commit(cmd, None) }))
            }
            "edit.rename_key" => {
                let from = str_param(p, "from")?.trim().to_string();
                let to = str_param(p, "to")?.trim().to_string();
                if from.is_empty() || to.is_empty() {
                    return Err("\"from\" and \"to\" can't be empty".into());
                }
                let targets = self.ids_param(p, true)?;
                let l = self.layer().ok_or("no layer")?;
                let plan = crate::replace::plan(&l.ds, &targets, &crate::replace::Replace::key_rename(&from, &to));
                let summary = json!({ "objects": plan.objects.len(), "conflicts": plan.conflicts });
                if !plan.objects.is_empty() {
                    let l = self.layer_mut().ok_or("no layer")?;
                    let mut cmd = Command::new(crate::trn("Change tags of {n} object", "Change tags of {n} objects", plan.objects.len()));
                    for (prim, edits) in &plan.objects {
                        let new = l.ds.tags_with(*prim, edits.iter());
                        cmd.push(Edit::Tags { prim: *prim, tags: new });
                    }
                    self.commit(cmd, None);
                }
                let n = plan.conflicts.len();
                if n > 0 {
                    self.emit(Event::Message(crate::trn("{n} key not renamed because the object already has the new key with another value", "{n} keys not renamed because the objects already have the new key with another value", n)));
                }
                Ok(summary)
            }
            "edit.set_tags" => {
                let targets = self.ids_param(p, true)?;
                let tags = p.get("tags").and_then(Value::as_object).ok_or("missing \"tags\"")?;
                let changes: Vec<(String, Option<String>)> = tags
                    .iter()
                    .map(|(k, v)| (k.clone(), v.as_str().map(str::to_string)))
                    .collect();
                let l = self.layer_mut().ok_or("no layer")?;
                let mut cmd = Command::new(crate::trn("Change tags of {n} object", "Change tags of {n} objects", targets.len()));
                for &t in &targets {
                    let new = l.ds.tags_with(t, changes.iter());
                    cmd.push(Edit::Tags { prim: t, tags: new });
                }
                Ok(json!({ "changed": self.commit(cmd, None) }))
            }
            "reference.transfer_tag" => {
                let property = str_param(p, "property")?.to_string();
                let key = p.get("key").and_then(Value::as_str).unwrap_or(&property).to_string();
                let query = mapache_core::query::Query::parse(p.get("match").and_then(Value::as_str).unwrap_or("footway=sidewalk"))?;
                let meters = p.get("meters").and_then(Value::as_f64).unwrap_or(5.0).clamp(0.5, 100.0);
                let overwrite = p.get("overwrite").and_then(Value::as_bool).unwrap_or(false);
                let li = match p.get("layer").and_then(Value::as_u64) {
                    Some(i) => i as usize,
                    None => self.ref_selection.map(|x| x.0).unwrap_or(0),
                };
                let refl = self.references.get(li).ok_or("no such reference layer")?;
                let points: Vec<(LatLon, String)> = refl
                    .data
                    .features
                    .iter()
                    .filter_map(|f| f.properties.iter().find(|(k, _)| *k == property).map(|(_, v)| (f, v.trim().to_string())))
                    .filter(|(_, v)| !v.is_empty())
                    .flat_map(|(f, v)| f.parts.iter().filter_map(move |g| if let mapache_io::vector::Geometry::Point(p) = g { Some((*p, v.clone())) } else { None }))
                    .collect();
                if points.is_empty() {
                    return Err(format!("no points with \"{property}\" in that layer"));
                }
                let l = self.layer().ok_or("no layer")?;
                let ds = &l.ds;
                let near = |a: LatLon, b: LatLon, p: LatLon| mapache_core::geodesy::segment_distance(p, a, b);
                let mut changes: Vec<(Prim, String)> = Vec::new();
                for w in ds.way_indices() {
                    let wp = Prim::Way(w);
                    if !ds.is_live(wp) || !query.matches(ds, wp) || (!overwrite && ds.tag(wp, &key).is_some()) {
                        continue;
                    }
                    let Some(bb) = ds.way_bbox(w) else { continue };
                    let bb = mapache_core::geodesy::grown(&bb, meters * 1.1);
                    let pts: Vec<LatLon> = ds.way(w).nodes.iter().map(|&n| ds.coord(n)).collect();
                    let mut votes: std::collections::BTreeMap<&str, usize> = Default::default();
                    for (at, v) in &points {
                        if !bb.contains(*at) {
                            continue;
                        }
                        if pts.windows(2).any(|s| near(s[0], s[1], *at) <= meters) {
                            *votes.entry(v.as_str()).or_default() += 1;
                        }
                    }
                    if let Some((v, _)) = votes.into_iter().max_by_key(|x| x.1)
                        && ds.tag(wp, &key) != Some(v)
                    {
                        changes.push((wp, v.to_string()));
                    }
                }
                let n = changes.len();
                let l = self.layer_mut().ok_or("no layer")?;
                let mut cmd = Command::new(crate::trnf("Copy {key} to {n} way from a reference layer", "Copy {key} to {n} ways from a reference layer", n, &[("key", &key)]));
                for (wp, v) in changes {
                    let tags = l.ds.tags_with(wp, [(key.as_str(), Some(v.as_str()))]);
                    cmd.push(Edit::Tags { prim: wp, tags });
                }
                Ok(json!({ "changed": n, "applied": self.commit(cmd, None) }))
            }
            "edit.revert" => {
                let targets = self.ids_param(p, true)?;
                let l = self.layer().ok_or("no layer")?;
                let mut cmd = Command::new(crate::trn("Revert {n} object", "Revert {n} objects", targets.len()));
                for &t in &targets {
                    let edits = l.revert(t).ok_or_else(|| format!("{} can't be reverted: only tags or a node's place, changed in this session", l.ds.osm_id(t)))?;
                    cmd.edits.extend(edits);
                }
                Ok(json!({ "changed": self.commit(cmd, None) }))
            }
            "edit.set_coords" => {
                let coords = p.get("coords").and_then(Value::as_object).ok_or("missing \"coords\"")?;
                let mut cmd = Command::new(crate::trn("Move {n} node", "Move {n} nodes", coords.len()));
                for (k, v) in coords {
                    let Prim::Node(n) = self.resolve(k)? else { return Err(format!("{k} is not a node")) };
                    cmd.push(Edit::Coord { node: n, coord: latlon(v)? });
                }
                Ok(json!({ "changed": self.commit(cmd, None) }))
            }
            "edit.connect_node" => {
                let Prim::Node(n) = self.resolve(str_param(p, "node")?)? else { return Err("\"node\" is not a node".into()) };
                match self.resolve(str_param(p, "to")?)? {
                    Prim::Node(t) => {
                        if t == n {
                            return Err("a node can't connect to itself".into());
                        }
                        let ti = self.tools.iter().position(|x| x.info().id == "merge_nodes").ok_or("no merge tool")?;
                        let l = self.active.ok_or("no layer")?;
                        let out = self.tools[ti].run(&mut self.layers[l].ds, &[Prim::Node(n), Prim::Node(t)], &Value::Null)?;
                        let mut cmd = out.command;
                        cmd.name = "Connect node".into();
                        Ok(json!({ "changed": self.commit(cmd, out.select) }))
                    }
                    Prim::Way(w) => {
                        let between = p.get("between").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("missing \"between\": [a, b]")?;
                        let ends: Vec<NodeIdx> = between
                            .iter()
                            .map(|v| match self.resolve(v.as_str().unwrap_or_default()) {
                                Ok(Prim::Node(x)) => Ok(x),
                                _ => Err("\"between\" must be two node ids".to_string()),
                            })
                            .collect::<Result<_, _>>()?;
                        let ll = mapache_tools::lat_lon_params(p)?;
                        let l = self.layer_mut().ok_or("no layer")?;
                        let mut nodes = l.ds.way(w).nodes.clone();
                        if nodes.contains(&n) {
                            return Err("the node is already on that way".into());
                        }
                        if !mapache_tools::insert_between(&mut nodes, ends[0], ends[1], n) {
                            return Err("those nodes are not a segment of the way".into());
                        }
                        let mut cmd = Command::new("Connect node");
                        cmd.push(Edit::Coord { node: n, coord: ll });
                        cmd.push(Edit::WayNodes { way: w, nodes });
                        Ok(json!({ "changed": self.commit(cmd, Some(vec![Prim::Node(n)])) }))
                    }
                    _ => Err("\"to\" must be a node or a way".into()),
                }
            }
            "draw.node" => {
                let ll = mapache_tools::lat_lon_params(p)?;
                let l = self.layer_mut().ok_or("no layer")?;
                let mut cmd = Command::new("Add point");
                let n = cmd.add_node(&mut l.ds, ll);
                if let Some(t) = tags_param(&mut l.ds, p) {
                    cmd.push(Edit::Tags { prim: Prim::Node(n), tags: t });
                }
                let id = l.ds.osm_id(Prim::Node(n)).to_string();
                self.commit(cmd, Some(vec![Prim::Node(n)]));
                Ok(json!({ "id": id }))
            }
            "draw.rectangle" => {
                let pt = |k: &str| -> Result<mapache_core::EastNorth, String> {
                    Ok(mapache_tools::latlon_param(p, k)?.ok_or(format!("\"{k}\" must be [lat, lon]"))?.project())
                };
                {
                    let at = |k: &str, node: &str| -> Result<mapache_core::EastNorth, String> {
                        let found = p.get(node).and_then(Value::as_str).and_then(|id| id.parse().ok()).and_then(|id| self.layer().and_then(|l| l.ds.find_live(id).map(|q| (l, q))));
                        match found {
                            Some((l, Prim::Node(n))) => Ok(l.ds.coord(n).project()),
                            _ => pt(k),
                        }
                    };
                    across(at("a", "a_node")?, at("b", "b_node")?, pt("c")?)?;
                }
                if let Some(ext) = p.get("extend").and_then(Value::as_str) {
                    const NOT_ON: &str = "To extend a building, a and b go on its wall (a_node or a_on, b_node or b_on)";
                    let Prim::Way(way) = self.resolve(ext)? else { return Err("\"extend\" is not a way".into()) };
                    let l = self.layer().ok_or("no layer")?;
                    if !l.ds.way(way).is_closed() {
                        return Err("\"extend\" must be a closed way (a building's outline)".into());
                    }
                    let nodes = &l.ds.way(way).nodes;
                    enum At {
                        Node(NodeIdx),
                        On(usize),
                    }
                    let at = |k: &str| -> Result<At, String> {
                        if let Some(id) = p.get(format!("{k}_node")).and_then(Value::as_str) {
                            let Prim::Node(n) = self.resolve(id)? else { return Err(format!("{id} is not a node")) };
                            return Ok(At::Node(n));
                        }
                        let on = p.get(format!("{k}_on")).ok_or(NOT_ON)?;
                        let same = on.get("way").and_then(Value::as_str).is_some_and(|w| self.resolve(w).is_ok_and(|x| x == Prim::Way(way)));
                        match on.get("index").and_then(Value::as_u64) {
                            Some(i) if same && i >= 1 && (i as usize) < nodes.len() => Ok(At::On(i as usize)),
                            _ => Err(NOT_ON.into()),
                        }
                    };
                    let pair = |x: NodeIdx, y: NodeIdx| nodes.windows(2).any(|w| (w[0] == x && w[1] == y) || (w[0] == y && w[1] == x));
                    let side_by_side = match (at("a")?, at("b")?) {
                        (At::On(i), At::On(j)) => i == j,
                        (At::Node(x), At::Node(y)) => pair(x, y),
                        (At::On(i), At::Node(x)) | (At::Node(x), At::On(i)) => nodes[i - 1] == x || nodes[i] == x,
                    };
                    if !side_by_side {
                        return Err("a and b aren't side by side on the building's wall, so put both on one wall".into());
                    }
                }
                let mark = self.layer().map(|l| l.history.len_done()).ok_or("no layer")?;
                let mut p = p.clone();
                let mut walls: Vec<(&str, &str, Value)> = ["a", "b"].iter().filter_map(|&k| p.get(format!("{k}_on")).cloned().map(|on| (k, if k == "a" { "a_node" } else { "b_node" }, on))).collect();
                let along = |k: &str, on: &Value| -> f64 {
                    let l = self.layer();
                    let w = on.get("way").and_then(Value::as_str).and_then(|id| id.parse().ok()).and_then(|id| l?.ds.find_live(id));
                    let (Some(l), Some(Prim::Way(w)), Some(i)) = (l, w, on.get("index").and_then(Value::as_u64)) else { return 0.0 };
                    let (Some(&before), Ok(at)) = (l.ds.way(w).nodes.get((i as usize).saturating_sub(1)), pt(k)) else { return 0.0 };
                    let from = l.ds.coord(before).project();
                    (at.x - from.x).hypot(at.y - from.y)
                };
                walls.sort_by(|(ka, _, a), (kb, _, b)| {
                    let index = |on: &Value| on.get("index").and_then(Value::as_u64).unwrap_or(0);
                    index(b).cmp(&index(a)).then(along(kb, b).total_cmp(&along(ka, a)))
                });
                let mut put = 0;
                for (k, key, on) in walls {
                    let at = p.get(k).cloned().ok_or(format!("missing \"{k}\""))?;
                    let r = self.dispatch("edit.insert_node", &json!({ "way": on["way"], "index": on["index"], "lat": at[0], "lon": at[1] }))?;
                    p[key] = r["id"].clone();
                    put += 1;
                }
                let p = &p;
                let node = |k: &str| -> Result<Option<(String, mapache_core::EastNorth)>, String> {
                    let Some(id) = p.get(k).and_then(Value::as_str) else { return Ok(None) };
                    let l = self.layer().ok_or("no layer")?;
                    let n = l.ds.find_live(id.parse().map_err(|_| format!("bad node id {id}"))?).ok_or(format!("no node {id}"))?;
                    let Prim::Node(n) = n else { return Err(format!("{id} is not a node")) };
                    Ok(Some((id.to_string(), l.ds.coord(n).project())))
                };
                let (na, nb) = (node("a_node")?, node("b_node")?);
                let a = na.as_ref().map_or_else(|| pt("a"), |x| Ok(x.1))?;
                let b = nb.as_ref().map_or_else(|| pt("b"), |x| Ok(x.1))?;
                let c = pt("c")?;
                let ([nx, ny], w) = across(a, b, c)?;
                let corners = [a, b, mapache_core::EastNorth::new(b.x + nx * w, b.y + ny * w), mapache_core::EastNorth::new(a.x + nx * w, a.y + ny * w)];
                if let Some(ext) = p.get("extend").and_then(Value::as_str) {
                    let Prim::Way(way) = self.resolve(ext)? else { return Err("\"extend\" is not a way".into()) };
                    let (Some((ida, _)), Some((idb, _))) = (&na, &nb) else { return Err("To extend a building, a and b go on its wall (a_node or a_on, b_node or b_on)".into()) };
                    let (Prim::Node(an), Prim::Node(bn)) = (self.resolve(ida)?, self.resolve(idb)?) else { return Err("a and b must be nodes".into()) };
                    let nodes = self.layer().ok_or("no layer")?.ds.way(way).nodes.clone();
                    let i = (0..nodes.len().saturating_sub(1)).find(|&i| (nodes[i] == an && nodes[i + 1] == bn) || (nodes[i] == bn && nodes[i + 1] == an)).ok_or("a and b aren't side by side on the building's wall, so put both on one wall")?;
                    let far = |e: mapache_core::EastNorth| {
                        let ll = mapache_core::LatLon::from_en(e);
                        json!([ll.lat(), ll.lon()])
                    };
                    let (first, second) = if nodes[i] == an { (corners[3], corners[2]) } else { (corners[2], corners[3]) };
                    let mut cmd = Command::new("Extend building");
                    let new = self.node_specs(&[far(first), far(second)], &mut cmd)?;
                    let mut out = nodes;
                    out.splice(i + 1..i + 1, new);
                    let mut gone = Vec::new();
                    {
                        let l = self.layer().ok_or("no layer")?;
                        let at = |n: NodeIdx| l.ds.coord(n).project().xy();
                        for x in [an, bn] {
                            let ring = &out[..out.len() - 1];
                            let Some(k) = ring.iter().position(|&n| n == x) else { continue };
                            let (prev, next) = (ring[(k + ring.len() - 1) % ring.len()], ring[(k + 1) % ring.len()]);
                            let (u, v) = (mapache_core::plane::sub(at(x), at(prev)), mapache_core::plane::sub(at(next), at(x)));
                            let (lu, lv) = (mapache_core::plane::len(u), mapache_core::plane::len(v));
                            if lu > 0.0 && lv > 0.0 && mapache_core::plane::dot(u, v) / (lu * lv) < -0.999 {
                                out = mapache_core::edit::remove_nodes_from_way(&out, &|n| n == x).ok_or("the building would have nothing left")?;
                                let p = Prim::Node(x);
                                if l.ds.tag_vec(p).is_empty() && l.ds.relations_of(p).is_empty() && l.ds.parent_ways(x).iter().all(|&w| w == way) {
                                    gone.push(l.ds.delete_edit(p));
                                }
                            }
                        }
                    }
                    cmd.push(Edit::WayNodes { way, nodes: out });
                    cmd.edits.extend(gone);
                    self.commit(cmd, Some(vec![Prim::Way(way)]));
                    if put > 0
                        && let Some(l) = self.layer_mut()
                    {
                        l.squash_history(mark, "Extend building");
                    }
                    return Ok(json!({ "id": ext }));
                }
                let between = self.layer().map(|l| corners_along(&l.ds, a, b)).unwrap_or_default();
                let mut nodes: Vec<Value> = corners
                    .iter()
                    .enumerate()
                    .map(|(i, &e)| match (i, &na, &nb) {
                        (0, Some((id, _)), _) | (1, _, Some((id, _))) => json!(id),
                        _ => {
                            let ll = mapache_core::LatLon::from_en(e);
                            json!([ll.lat(), ll.lon()])
                        }
                    })
                    .collect();
                nodes.splice(1..1, between.into_iter().map(Value::String));
                let tags = p.get("tags").cloned().unwrap_or_else(|| json!({ "building": "yes" }));
                let r = self.dispatch("draw.way", &json!({ "nodes": nodes, "closed": true, "tags": tags }))?;
                if put > 0
                    && let Some(l) = self.layer_mut()
                {
                    l.squash_history(mark, "Draw rectangle");
                }
                Ok(r)
            }
            "data.copy" => {
                let l = self.layer().ok_or("no data open")?;
                if l.selection.is_empty() {
                    return Err("nothing selected".into());
                }
                let clip = crate::clipboard::Clip::from_selection(&l.ds, &l.selection);
                let r = json!({ "nodes": clip.nodes.len(), "ways": clip.ways.len(), "relations": clip.relations.len() });
                let message = copied_message(&clip);
                self.emit(message);
                self.clipboard = Some(clip);
                Ok(r)
            }
            "edit.paste" => {
                let clip = self.clipboard.clone().filter(|c| !c.is_empty()).ok_or("nothing copied")?;
                let at = match p.get("at") {
                    Some(v) if !v.is_null() => Some(latlon(v)?),
                    _ => None,
                };
                let l = self.layer_mut().ok_or("Open or create a layer first")?;
                if let Some(from) = &clip.from {
                    match l.ds.server.clone() {
                        Some(to) if !mapache_io::osm_auth::same_world(from, &to) => {
                            return Err(format!("these objects come from {0}, another map than this layer's ({1}), so they can't be pasted here", crate::server_label(from), crate::server_label(&to)));
                        }
                        Some(_) => {}
                        None if !l.ds.has_server_objects() => l.ds.server = Some(from.clone()),
                        None => {}
                    }
                }
                let (cmd, select) = clip.paste(&mut l.ds, at);
                let ids: Vec<String> = l.ds.id_strings(select.iter().copied());
                self.commit(cmd, Some(select));
                Ok(json!({ "pasted": clip.len(), "ids": ids }))
            }
            "data.copy_tags" => {
                let l = self.layer().ok_or("no layer")?;
                let sel = &l.selection;
                let first = sel.first().ok_or("nothing selected")?;
                let lines: Vec<String> = l
                    .ds
                    .tag_pairs(*first)
                    .filter(|(k, v)| sel.iter().all(|&q| l.ds.tag(q, k) == Some(v)))
                    .map(|(k, v)| format!("{k}={v}"))
                    .collect();
                Ok(json!({ "text": lines.join("\n"), "count": lines.len() }))
            }
            "edit.merge_into" => {
                let source = match self.ids_param(p, true)?[..] {
                    [one] => one,
                    _ => return Err("merge one object at a time".into()),
                };
                let target = self.resolve(str_param(p, "target")?)?;
                let report = self.merge_report(source, target)?;
                if !report.is_empty() && p.get("force").and_then(Value::as_bool) != Some(true) {
                    let mut why: Vec<String> = report.collisions.iter().map(|(k, t, s)| format!("{k}: {t} → {s}")).collect();
                    if let Some((a, b)) = &report.kind {
                        why.push(format!("type: {a} → {b}"));
                    }
                    why.extend(report.issues.iter().map(|(m, d)| if d.is_empty() { format!("new issue: {m}") } else { format!("new issue: {m} ({d})") }));
                    return Err(format!("{} (\"force\": true merges all the same)", why.join("; ")));
                }
                let l = self.layer_mut().ok_or("no layer")?;
                let cmd = mapache_tools::edit::merge::merge_into(&mut l.ds, source, target)?;
                let changed = self.commit(cmd, Some(vec![target]));
                Ok(json!({ "changed": changed, "report": report }))
            }
            "edit.paste_tags" => {
                let tags: serde_json::Map<String, Value> = tags_from_text(str_param(p, "text")?)?.into_iter().map(|(k, v)| (k, json!(v))).collect();
                let mut q = json!({ "tags": tags });
                if let Some(ids) = p.get("ids") {
                    q["ids"] = ids.clone();
                }
                self.dispatch("edit.set_tags", &q)
            }
            "draw.way" => {
                let specs = p.get("nodes").and_then(Value::as_array).ok_or("missing \"nodes\"")?.clone();
                let closed = p.get("closed").and_then(Value::as_bool).unwrap_or(false);
                let mut cmd = Command::new("Draw way");
                let mut nodes = self.node_specs(&specs, &mut cmd)?;
                nodes.dedup();
                if closed && nodes.len() > 2 && nodes.first() != nodes.last() {
                    nodes.push(nodes[0]);
                }
                if nodes.len() < 2 {
                    return Err("a way needs at least 2 nodes".into());
                }
                let l = self.layer_mut().ok_or("no layer")?;
                let w = cmd.add_way(&mut l.ds, nodes);
                if let Some(t) = tags_param(&mut l.ds, p) {
                    cmd.push(Edit::Tags { prim: Prim::Way(w), tags: t });
                }
                let id = l.ds.osm_id(Prim::Way(w)).to_string();
                self.commit(cmd, Some(vec![Prim::Way(w)]));
                Ok(json!({ "id": id }))
            }
            "edit.insert_node" => {
                let Prim::Way(w) = self.resolve(str_param(p, "way")?)? else { return Err("\"way\" is not a way".into()) };
                let index = u64_param(p, "index")? as usize;
                let mut cmd = Command::new("Insert node into way");
                let spec = match p.get("node") {
                    Some(id) => id.clone(),
                    None => { let ll = mapache_tools::lat_lon_params(p)?; json!([ll.lat(), ll.lon()]) }
                };
                let n = self.node_specs(&[spec], &mut cmd)?[0];
                let l = self.layer_mut().ok_or("no layer")?;
                let mut nodes = l.ds.way(w).nodes.clone();
                if index > nodes.len() {
                    return Err("\"index\" is out of range for the way".into());
                }
                nodes.insert(index, n);
                cmd.push(Edit::WayNodes { way: w, nodes });
                let id = l.ds.osm_id(Prim::Node(n)).to_string();
                self.commit(cmd, Some(vec![Prim::Node(n)]));
                Ok(json!({ "id": id }))
            }
            "edit.remove_node" => {
                let Prim::Way(w) = self.resolve(str_param(p, "way")?)? else { return Err("\"way\" is not a way".into()) };
                let Prim::Node(n) = self.resolve(str_param(p, "node")?)? else { return Err("\"node\" is not a node".into()) };
                let l = self.layer().ok_or("no layer")?;
                if !l.ds.way(w).nodes.contains(&n) {
                    return Err("the node is not on that way".into());
                }
                let (nodes, goes) = mapache_core::edit::node_removal(&l.ds, w, n)?;
                let mut cmd = Command::new("Remove node from way");
                cmd.push(Edit::WayNodes { way: w, nodes });
                if goes {
                    cmd.push(l.ds.delete_edit(Prim::Node(n)));
                }
                self.commit(cmd, Some(vec![Prim::Way(w)]));
                Ok(json!({ "deleted": goes }))
            }
            "edit.extend_way" => {
                let Prim::Way(w) = self.resolve(str_param(p, "way")?)? else { return Err("\"way\" is not a way".into()) };
                let specs = p.get("nodes").and_then(Value::as_array).ok_or("missing \"nodes\"")?.clone();
                let at_start = p.get("at_start").and_then(Value::as_bool).unwrap_or(false);
                let mut cmd = Command::new("Extend way");
                let mut extra = self.node_specs(&specs, &mut cmd)?;
                let l = self.layer_mut().ok_or("no layer")?;
                let mut nodes = l.ds.way(w).nodes.clone();
                if at_start {
                    extra.reverse();
                    extra.extend(nodes);
                    nodes = extra;
                } else {
                    nodes.extend(extra);
                }
                nodes.dedup();
                cmd.push(Edit::WayNodes { way: w, nodes });
                Ok(json!({ "changed": self.commit(cmd, Some(vec![Prim::Way(w)])) }))
            }
            "preset.search" => {
                let q = str_param(p, "query")?;
                let geometry = match p.get("geometry").and_then(Value::as_str) {
                    None => None,
                    Some(g) => Some(serde_json::from_value::<mapache_presets::Geometry>(json!(g)).map_err(|_| format!("unknown geometry \"{g}\" (point, vertex, line, area, relation)"))?),
                };
                let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
                let found: Vec<Value> = self.presets.search(q, geometry, None).into_iter().take(limit).map(|r| {
                    let pr = self.presets.get(r);
                    let mut j = json!({ "id": pr.id, "name": pr.name, "tags": pr.tags, "geometry": pr.geometry });
                    if !pr.add_tags.is_empty() && pr.add_tags != pr.tags {
                        j["add_tags"] = json!(pr.add_tags);
                    }
                    j
                }).collect();
                Ok(json!(found))
            }
            "preset.get" => {
                let id = str_param(p, "id")?;
                let r = self.presets.find(id).ok_or_else(|| format!("unknown preset: {id}"))?;
                let pr = self.presets.get(r);
                let pack = self.presets.pack_of(r);
                let field = |fid: &String| pack.fields.get(fid).map(|f| json!({ "id": fid, "key": f.key, "keys": f.keys, "label": f.label, "type": f.kind, "options": f.options }));
                Ok(json!({
                    "id": pr.id, "name": pr.name, "terms": pr.terms, "geometry": pr.geometry,
                    "tags": pr.tags, "add_tags": pr.add_tags,
                    "fields": pr.fields.iter().filter_map(field).collect::<Vec<_>>(),
                    "more_fields": pr.more_fields.iter().filter_map(field).collect::<Vec<_>>(),
                }))
            }
            "preset.apply" => {
                let targets = self.ids_param(p, true)?;
                let pid = str_param(p, "preset")?;
                let new = self.presets.find(pid).ok_or_else(|| format!("unknown preset: {pid}"))?;
                let name = self.presets.get(new).name.clone();
                let mut cmd = Command::new(format!("Apply preset \"{name}\""));
                for &t in &targets {
                    let l = self.layer().ok_or("no layer")?;
                    let changes = self.presets.changes_for(&l.ds, t, new);
                    let l = self.layer_mut().ok_or("no layer")?;
                    let tags = l.ds.tags_with(t, changes.iter());
                    cmd.push(Edit::Tags { prim: t, tags });
                }
                Ok(json!({ "changed": self.commit(cmd, None) }))
            }
            "data.get" => {
                let targets = self.ids_param(p, true)?;
                let l = self.layer().ok_or("no layer")?;
                Ok(Value::Array(targets.iter().map(|&t| prim_json(&l.ds, t)).collect()))
            }
            "data.changes" => {
                let l = self.layer().ok_or("no layer")?;
                let c = l.ds.changes();
                let count = |v: &[Prim]| {
                    let (mut n, mut w, mut r) = (0, 0, 0);
                    for p in v {
                        match p {
                            Prim::Node(_) => n += 1,
                            Prim::Way(_) => w += 1,
                            Prim::Relation(_) => r += 1,
                        }
                    }
                    json!({ "nodes": n, "ways": w, "relations": r })
                };
                Ok(json!({ "created": count(&c.created), "modified": count(&c.modified), "deleted": count(&c.deleted), "total": c.len() }))
            }
            "data.export_geojson" => {
                let path = PathBuf::from(str_param(p, "path")?);
                let targets = self.ids_param(p, true)?;
                let l = self.layer().ok_or("no layer")?;
                let fc = crate::geojson(&l.ds, &targets);
                let n = fc["features"].as_array().map_or(0, Vec::len);
                if n == 0 {
                    return Err("nothing to export".into());
                }
                let text = serde_json::to_string_pretty(&fc).map_err(|e| e.to_string())?;
                mapache_io::atomic::write_bytes(&path, mapache_io::atomic::Keep::Durable, text.as_bytes())?;
                self.emit(Event::Message(format!("Exported {} objects to {}", n, path.display())));
                Ok(json!({ "path": path, "features": n }))
            }
            "file.export_changes" => {
                let path = PathBuf::from(str_param(p, "path")?);
                let l = self.layer().ok_or("no layer")?;
                let c = l.ds.changes();
                if c.is_empty() {
                    return Err("there are no changes to export".into());
                }
                mapache_io::atomic::write_bytes(&path, mapache_io::atomic::Keep::Durable, mapache_io::osmchange::to_string(&l.ds, &c, 0).as_bytes())?;
                self.emit(Event::Message(format!("{} changes exported to {}", c.len(), path.display())));
                Ok(json!({ "path": path, "changes": c.len() }))
            }
            "relation.add_member" | "relation.toggle_member" | "relation.remove_member" | "relation.set_role" | "relation.set_roles" | "relation.move_member" | "relation.move_members" | "relation.shift_members" | "relation.reverse_members" | "relation.remove_members" => {
                let Prim::Relation(r) = self.resolve(str_param(p, "relation")?)? else {
                    return Err("\"relation\" must be a relation id like r123".into());
                };
                let idx = |k: &str| p.get(k).and_then(Value::as_u64).map(|v| v as usize);
                let targets = if id == "relation.add_member" { self.members_param(p)? } else { Vec::new() };
                let target = if id == "relation.toggle_member" { Some(self.resolve(str_param(p, "target")?)?) } else { None };
                let indices: Vec<usize> = p.get("indices").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_u64).map(|v| v as usize).collect()).unwrap_or_default();
                let l = self.layer_mut().ok_or("no layer")?;
                let mut members = l.ds.relation(r).members.clone();
                let n = members.len();
                let name = match id {
                    "relation.add_member" => {
                        if targets.contains(&Prim::Relation(r)) {
                            return Err("a relation can't be its own member".into());
                        }
                        let role = l.ds.intern(p.get("role").and_then(Value::as_str).unwrap_or(""));
                        let roles: Vec<mapache_core::Sym> = match p.get("roles").filter(|v| !v.is_null()) {
                            Some(v) => {
                                let list = v.as_array().filter(|l| l.len() == targets.len()).ok_or("\"roles\" is a list with a role for each of \"ids\"")?;
                                list.iter().map(|v| v.as_str().map(|s| l.ds.intern(s.trim())).ok_or("\"roles\" is a list of texts")).collect::<Result<_, _>>()?
                            }
                            None => vec![role; targets.len()],
                        };
                        let mut added: Vec<mapache_core::Member> = targets.iter().zip(roles).map(|(&prim, role)| mapache_core::Member { prim, role }).collect();
                        let fit = match idx("index") {
                            None if p.get("connect").and_then(Value::as_bool) == Some(true) => {
                                let (fit, chained) = mapache_tools::connect_at(&l.ds, r, &targets);
                                added = chained.iter().filter_map(|&prim| added.iter().position(|m| m.prim == prim).map(|k| added.remove(k))).collect();
                                fit
                            }
                            _ => None,
                        };
                        let at = idx("index").or(fit).unwrap_or(n).min(n);
                        let count = added.len();
                        members.splice(at..at, added);
                        crate::trn("Add {n} member", "Add {n} members", count)
                    }
                    "relation.toggle_member" => {
                        let t = target.ok_or("missing \"target\"")?;
                        if t == Prim::Relation(r) {
                            return Err("a relation can't be its own member".into());
                        }
                        if members.iter().any(|m| m.prim == t) {
                            members.retain(|m| m.prim != t);
                            crate::trn("Remove {n} member", "Remove {n} members", n - members.len())
                        } else {
                            let at = idx("index").or_else(|| mapache_tools::connect_at(&l.ds, r, &[t]).0).unwrap_or(n).min(n);
                            members.insert(at, mapache_core::Member { prim: t, role: mapache_core::Sym::EMPTY });
                            crate::trn("Add {n} member", "Add {n} members", 1)
                        }
                    }
                    "relation.remove_member" => {
                        let i = idx("index").filter(|&i| i < n).ok_or("no member at that position")?;
                        members.remove(i);
                        "Remove member".into()
                    }
                    "relation.set_role" => {
                        let i = idx("index").filter(|&i| i < n).ok_or("no member at that position")?;
                        members[i].role = l.ds.intern(str_param(p, "role")?.trim());
                        "Change role".into()
                    }
                    "relation.set_roles" => {
                        if indices.is_empty() || indices.iter().any(|&i| i >= n) {
                            return Err("\"indices\" must be member positions".into());
                        }
                        let role = l.ds.intern(str_param(p, "role")?.trim());
                        for &i in &indices {
                            members[i].role = role;
                        }
                        crate::trn("Set the role of {n} member", "Set the role of {n} members", indices.len())
                    }
                    "relation.shift_members" => {
                        if indices.is_empty() || indices.iter().any(|&i| i >= n) {
                            return Err("\"indices\" must be member positions".into());
                        }
                        let by = p.get("by").and_then(Value::as_i64).filter(|&b| b != 0).ok_or("\"by\" must be how many places, e.g. -1 (up) or 1 (down)")?;
                        let (mut order, mut sel): (Vec<usize>, Vec<usize>) = ((0..n).collect(), indices.clone());
                        for _ in 0..by.unsigned_abs().min(n as u64) {
                            let step = mapache_tools::members::shifted(n, &sel, by < 0).ok_or("They can't move further that way")?;
                            let at = mapache_tools::members::positions(&step);
                            sel = sel.iter().map(|&i| at[i]).collect();
                            order = step.iter().map(|&k| order[k]).collect();
                        }
                        members = mapache_tools::members::apply(&members, &order);
                        if by < 0 {
                            crate::trn("Move {n} member up", "Move {n} members up", indices.len())
                        } else {
                            crate::trn("Move {n} member down", "Move {n} members down", indices.len())
                        }
                    }
                    "relation.reverse_members" => {
                        if indices.iter().any(|&i| i >= n) {
                            return Err("\"indices\" must be member positions".into());
                        }
                        let order = mapache_tools::members::reversed(&l.ds, &members, &indices);
                        if order.iter().enumerate().all(|(k, &i)| k == i) {
                            return Err("Reversing leaves them as they are".into());
                        }
                        let count = order.iter().enumerate().filter(|(k, i)| k != *i).count();
                        members = mapache_tools::members::apply(&members, &order);
                        crate::trn("Reverse the order of {n} member", "Reverse the order of {n} members", count)
                    }
                    "relation.move_members" | "relation.remove_members" => {
                        if indices.is_empty() || indices.iter().any(|&i| i >= n) {
                            return Err("\"indices\" must be member positions".into());
                        }
                        let mut set = indices.clone();
                        set.sort_unstable();
                        set.dedup();
                        if id == "relation.move_members" {
                            let to = idx("to").ok_or("missing \"to\"")?;
                            members = mapache_tools::members::apply(&members, &mapache_tools::members::moved_to(n, &set, to));
                            crate::trn("Move {n} member", "Move {n} members", set.len())
                        } else {
                            members = members.iter().enumerate().filter(|(i, _)| set.binary_search(i).is_err()).map(|(_, m)| *m).collect();
                            crate::trn("Remove {n} member", "Remove {n} members", set.len())
                        }
                    }
                    _ => {
                        let from = idx("from").filter(|&i| i < n).ok_or("no member at \"from\"")?;
                        let to = idx("to").ok_or("missing \"to\"")?.min(n - 1);
                        let m = members.remove(from);
                        members.insert(to, m);
                        "Move member".into()
                    }
                };
                let mut cmd = mapache_core::Command::new(name);
                cmd.push(mapache_core::Edit::Members { rel: r, members });
                let changed = self.commit(cmd, None);
                Ok(json!({ "changed": changed }))
            }
            "validator.catalog" => {
                if let Some(pack) = p.get("pack").and_then(Value::as_str) {
                    let running = mapache_packs::manage::enabled();
                    let c = running.iter().find(|c| c.id() == pack).ok_or_else(|| format!("{pack} isn't running"))?;
                    let said = mapache_validator::packs::mapcss_messages(c);
                    return Ok(Value::Array(
                        mapache_packs::manage::pack_rules(pack)
                            .into_iter()
                            .map(|r| {
                                let message = if r.file.is_some() { said.get(&r.id).cloned().unwrap_or_default() } else { r.say };
                                json!({ "id": r.id, "message": message, "file": r.file, "severity": r.severity, "enabled": !r.off, "set_severity": r.set, "changed": r.off || r.set.is_some() })
                            })
                            .collect(),
                    ));
                }
                let settings = mapache_validator::check_settings();
                let changes = mapache_packs::manage::check_changes();
                let checks = |list: Vec<(&str, &str)>| {
                    list.into_iter()
                        .map(|(c, t)| {
                            let s = settings.get(c).cloned().unwrap_or_default();
                            let integrity = mapache_validator::INTEGRITY.contains(&c);
                            json!({ "id": c, "title": t, "enabled": mapache_validator::is_enabled(c), "integrity": integrity, "severity": if integrity { None } else { s.severity }, "changed": changes.contains_key(c) })
                        })
                        .collect::<Vec<_>>()
                };
                let listed = mapache_packs::manage::listed();
                Ok(json!({
                    "builtin": checks(mapache_validator::BUILTIN.to_vec()),
                    "packs_checks": checks(mapache_packs::checks::CATALOG.to_vec()),
                    "modules": checks(mapache_validator::module_catalog()),
                    "packs": mapache_packs::manage::enabled().iter().map(|c| {
                        let changes = listed.iter().filter(|l| l.id == c.id() || l.inside.as_deref() == Some(c.id())).map(|l| l.changes).sum::<usize>();
                        json!({ "id": c.id(), "name": c.pack.name.get(&mapache_packs::manage::language()).unwrap_or(c.id()), "rules": mapache_packs::manage::pack_rules(c.id()).len(), "changes": changes })
                    }).collect::<Vec<_>>(),
                }))
            }
            "validator.set_enabled" | "validator.set_severity" => {
                let severity = if id == "validator.set_severity" {
                    Some(match p.get("severity").and_then(Value::as_str) {
                        None | Some("default") => None,
                        Some(s) => Some(serde_json::from_value::<mapache_packs::pack::Severity>(json!(s)).map_err(|_| format!("bad severity {s:?} (error, warning, info or default)"))?),
                    })
                } else {
                    None
                };
                let enabled = if id == "validator.set_enabled" { Some(bool_param(p, "enabled")?) } else { None };
                match (p.get("pack").and_then(Value::as_str), p.get("rule").and_then(Value::as_str)) {
                    (Some(pack), Some(rule)) => {
                        let now = mapache_packs::manage::pack_rules(pack).into_iter().find(|r| r.id == rule).ok_or_else(|| format!("{pack} has no rule {rule} running"))?;
                        mapache_packs::manage::set_rule(pack, rule, enabled.map_or(now.off, |e| !e), severity.unwrap_or(now.set))?;
                    }
                    _ => mapache_validator::set_check(str_param(p, "id")?, enabled, severity)?,
                }
                self.invalidate_issues();
                self.emit(Event::DataChanged);
                Ok(json!({ "done": true }))
            }
            "validator.discard_changes" => {
                mapache_packs::manage::discard_changes(str_param(p, "pack")?)?;
                self.invalidate_issues();
                self.emit(Event::DataChanged);
                Ok(json!({ "done": true }))
            }
            "validator.my_rules" => serde_json::to_value(&*mapache_packs::manage::local_rules()).map_err(|e| e.to_string()),
            "validator.set_my_rules" => {
                let rules: Vec<mapache_packs::pack::Rule> = serde_json::from_value(p.get("rules").cloned().ok_or("missing \"rules\"")?).map_err(|e| format!("bad rules: {e}"))?;
                let done = mapache_packs::manage::set_local_rules(rules)?;
                self.invalidate_issues();
                self.emit(Event::DataChanged);
                Ok(done.value)
            }
            "validator.test_rule" if p.get("mapcss").is_none() => {
                let rule: mapache_packs::pack::Rule = serde_json::from_value(p.get("rule").cloned().ok_or("give \"rule\" or \"mapcss\"")?).map_err(|e| format!("bad rule: {e}"))?;
                let pack = [std::sync::Arc::new(mapache_packs::manage::rule_pack(rule)?)];
                let l = self.layer().ok_or("no layer")?;
                let ds = &l.ds;
                let lang = mapache_packs::manage::language();
                use rayon::prelude::*;
                let all: Vec<Prim> = ds.prims().filter(|&q| ds.is_live(q)).collect();
                let hits: Vec<Prim> = all.par_iter().copied().filter(|&q| !mapache_validator::packs::findings_of(ds, q, &pack, &lang).is_empty()).collect();
                Ok(json!({ "count": hits.len(), "ids": ds.id_strings(hits.iter().take(1000).copied()) }))
            }
            "validator.test_rule" => {
                let src = str_param(p, "mapcss")?.to_string();
                let set = mapache_validator::mapcss::RuleSet::parse("test", &src);
                if set.is_empty() {
                    return Err(format!("no usable rule ({} not supported)", set.skipped));
                }
                let l = self.layer().ok_or("no layer")?;
                let ds = &l.ds;
                use rayon::prelude::*;
                let all: Vec<Prim> = ds.prims().filter(|&q| ds.is_live(q) && !ds.tags(q).is_empty()).collect();
                let hits: Vec<Prim> = all.par_iter().copied().filter(|&q| !set.check(ds, q).is_empty()).collect();
                Ok(json!({ "count": hits.len(), "ids": ds.id_strings(hits.iter().take(1000).copied()), "mapcss": src }))
            }
            "validator.my_mapcss" => Ok(json!({ "mapcss": mapache_packs::manage::local_mapcss() })),
            "validator.set_my_mapcss" => {
                let text = str_param(p, "mapcss")?;
                let file = mapache_validator::mapcss_pack::my_mapcss(text);
                if file.as_ref().is_some_and(|f| f.rules.is_empty()) {
                    return Err("no rule Mapache's MapCSS reader understands".into());
                }
                let done = mapache_packs::manage::set_local_mapcss(file)?;
                self.invalidate_issues();
                self.emit(Event::DataChanged);
                Ok(done.value)
            }
            "validator.get_josm_rules" => {
                let (rules, mapcss, on) = crate::config::download_josm_rules()?;
                self.invalidate_issues();
                self.emit(Event::DataChanged);
                Ok(json!({ "pack": "josm", "rules": rules, "as_mapcss": mapcss, "enabled": on }))
            }
            "module.list" => Ok(Value::Array(self.modules().map(|(i, on)| json!({ "id": i.id, "name": i.name, "description": i.description, "enabled": on })).collect())),
            "module.set" => {
                let id = str_param(p, "id")?.to_string();
                let on = bool_param(p, "enabled")?;
                self.set_module_enabled(&id, on)?;
                Ok(json!({ "id": id, "enabled": on }))
            }
            "data.inspect" => {
                let l = self.layer().ok_or("no layer")?;
                let ds = &l.ds;
                Ok(Value::Array(
                    self.inspectors()
                        .into_iter()
                        .map(|i| {
                            let mut v = serde_json::to_value(&i).unwrap_or(Value::Null);
                            let ids = |prims: &[Prim]| json!(ds.id_strings(prims.iter().copied()));
                            if let Some(rows) = v["rows"].as_array_mut() {
                                for (r, row) in rows.iter_mut().zip(&i.rows) {
                                    r["ids"] = ids(&row.prims);
                                }
                            }
                            if let Some(lists) = v["lists"].as_array_mut() {
                                for (lv, list) in lists.iter_mut().zip(&i.lists) {
                                    if let Some(items) = lv["items"].as_array_mut() {
                                        for (iv, item) in items.iter_mut().zip(&list.items) {
                                            iv["ids"] = ids(&item.prims);
                                        }
                                    }
                                }
                            }
                            v
                        })
                        .collect(),
                ))
            }
            "map.style" => {
                let style = str_param(p, "style")?.trim().to_string();
                if !matches!(style.as_str(), "dark" | "light" | "wireframe") && !std::path::Path::new(&style).is_file() {
                    return Err(format!("no such style: {style} (use dark, light or a .mapcss file)"));
                }
                self.view.style = style.clone();
                self.view.version += 1;
                Ok(json!({ "style": style }))
            }
            "filter.add" => {
                use mapache_core::filter::{Filter, FilterMode};
                let q = str_param(p, "query")?;
                let mode = match p.get("mode").and_then(Value::as_str) {
                    None => FilterMode::Hide,
                    Some(m) => FilterMode::parse(m).ok_or("mode is \"hide\" or \"dim\"")?,
                };
                let invert = p.get("invert").and_then(Value::as_bool).unwrap_or(false);
                let f = Filter::new(q, mode, invert)?;
                let i = match self.view.filters.filters.iter().position(|x| x.text == f.text && x.mode == f.mode && x.invert == f.invert) {
                    Some(i) => {
                        self.view.filters.filters[i].enabled = true;
                        i
                    }
                    None => {
                        self.view.filters.filters.push(f);
                        self.view.filters.filters.len() - 1
                    }
                };
                self.view.filters.off = false;
                self.view.version += 1;
                self.drop_filtered_selection();
                Ok(json!({ "index": i }))
            }
            "filter.set" => {
                use mapache_core::filter::FilterMode;
                let i = u64_param(p, "index")? as usize;
                let f = self.view.filters.filters.get_mut(i).ok_or("no such filter")?;
                f.enabled = p.get("enabled").and_then(Value::as_bool).unwrap_or(!f.enabled);
                if let Some(m) = p.get("mode").and_then(Value::as_str) {
                    f.mode = FilterMode::parse(m).ok_or("mode is \"hide\" or \"dim\"")?;
                }
                if let Some(inv) = p.get("invert").and_then(Value::as_bool) {
                    f.invert = inv;
                }
                let enabled = f.enabled;
                self.view.filters.off &= !enabled;
                self.view.version += 1;
                self.drop_filtered_selection();
                Ok(json!({ "enabled": enabled }))
            }
            "filter.remove" => {
                let i = u64_param(p, "index")? as usize;
                if i >= self.view.filters.filters.len() {
                    return Err("no such filter".into());
                }
                self.view.filters.filters.remove(i);
                self.view.version += 1;
                Ok(Value::Null)
            }
            "tag.wiki_card" => {
                let key = str_param(p, "key")?;
                let value = p.get("value").and_then(Value::as_str).filter(|v| !v.is_empty());
                let lang = p.get("lang").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| self.presets.lang.to_string());
                let pack = crate::config::load_wiki_pack().ok_or("the OSM wiki isn't downloaded for offline use (tag.wiki_offline)")?;
                let w = pack.lookup(key, value, &lang).ok_or_else(|| format!("the wiki has no page for {key}{}", value.map(|v| format!("={v}")).unwrap_or_default()))?;
                serde_json::to_value(&w).map_err(|e| e.to_string())
            }
            "filter.only" => {
                let mut texts: Vec<String> = p.get("ids").and_then(Value::as_array).map(|a| a.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default();
                if let Some(s) = p.get("id").and_then(Value::as_str) {
                    texts.push(s.to_string());
                }
                let mut ids = Vec::new();
                for s in &texts {
                    let prim = self.resolve(s)?;
                    ids.push(self.layer().ok_or("no layer")?.ds.osm_id(prim));
                }
                self.view.filters.only = ids.clone().into();
                self.view.version += 1;
                self.drop_filtered_selection();
                Ok(json!({ "only": ids.iter().map(|i| i.to_string()).collect::<Vec<_>>() }))
            }
            "filter.levels" => {
                if let Some(h) = p.get("hidden").and_then(Value::as_array) {
                    let mut levels: Vec<i32> = h.iter().filter_map(|v| v.as_i64()).map(|v| v as i32).collect();
                    levels.sort_unstable();
                    levels.dedup();
                    self.view.filters.off &= levels.iter().all(|l| self.view.filters.hidden_levels.contains(l));
                    self.view.filters.hidden_levels = levels;
                    self.view.version += 1;
                    self.drop_filtered_selection();
                }
                let present: std::collections::BTreeSet<i32> = match self.layer() {
                    Some(l) => l.ds.way_indices().map(|w| mapache_core::filter::level(&l.ds, Prim::Way(w))).collect(),
                    None => Default::default(),
                };
                Ok(json!({ "hidden": self.view.filters.hidden_levels, "present": present.into_iter().collect::<Vec<_>>() }))
            }
            "filter.toggle" => {
                self.check(id)?;
                let f = &mut self.view.filters;
                f.off = !p.get("on").and_then(Value::as_bool).unwrap_or(f.off);
                let on = !f.off;
                self.view.version += 1;
                self.drop_filtered_selection();
                Ok(json!({ "on": on }))
            }
            "filter.clear" => {
                self.view.filters.filters.clear();
                self.view.filters.only = Default::default();
                self.view.filters.hidden_levels.clear();
                self.view.filters.off = false;
                self.view.version += 1;
                Ok(Value::Null)
            }
            "filter.list" => Ok(Value::Array(
                self.view
                    .filters
                    .filters
                    .iter()
                    .map(|f| json!({ "query": f.text, "mode": f.mode.name(), "invert": f.invert, "enabled": f.enabled }))
                    .collect(),
            )),
            "osm.conflicts" => {
                let (api, objs) = self.conflict_query().ok_or("no layer")?;
                let fetched = mapache_io::conflicts::fetch(&api, &objs)?;
                let (merged, open) = self.load_conflicts(fetched);
                Ok(json!({ "checked": objs.len(), "merged": merged, "conflicts": open }))
            }
            "conflict.list" => Ok(Value::Array(
                self.conflicts
                    .iter()
                    .map(|c| json!({ "id": c.id.to_string(), "server_version": c.theirs.version, "clashes": c.clashes.iter().map(|k| json!({ "part": k.part.name(), "mine": k.mine, "theirs": k.theirs, "choice": k.choice })).collect::<Vec<_>>() }))
                    .collect(),
            )),
            "conflict.choose" => {
                use crate::conflict::{Part, Side};
                let i = u64_param(p, "index")? as usize;
                let side = match str_param(p, "side")? {
                    "mine" => Side::Mine,
                    "theirs" => Side::Theirs,
                    _ => return Err("side is \"mine\" or \"theirs\"".into()),
                };
                let part = p.get("part").and_then(Value::as_str).map(|s| Part::parse(s).ok_or(format!("unknown part {s}"))).transpose()?;
                let c = self.conflicts.get_mut(i).ok_or("no such conflict")?;
                let mut n = 0;
                for cl in &mut c.clashes {
                    if part.as_ref().is_none_or(|p| *p == cl.part) {
                        cl.choice = Some(side);
                        n += 1;
                    }
                }
                if n == 0 {
                    return Err("no such part in this conflict".into());
                }
                Ok(json!({ "decided": c.decided() }))
            }
            "conflict.apply" => {
                let n = self.apply_conflicts();
                Ok(json!({ "applied": n, "remaining": self.conflicts.len() }))
            }
            "osm.upload" => {
                let up = self.plan_upload(p)?;
                let server = up.account.server().web;
                let sent = up.send(&mut |_, _| {})?;
                self.upload_done(up.total, sent, &server, &up.account.user).into_result()
            }
            "osm.upload_check" => {
                let server = self.server.clone();
                let Some(u) = crate::config::unsure_uploads().into_iter().find(|u| u.server == server.web) else {
                    return Ok(json!({ "pending": false }));
                };
                if p.get("discard").and_then(Value::as_bool) == Some(true) {
                    crate::config::forget_unsure(&server.web, u.changeset)?;
                    self.emit(Event::Message(format!("Uploads can go on (changeset {0})", u.changeset)));
                    return Ok(json!({ "pending": false, "discarded": true }));
                }
                let (token, user) = self.account_param(p).map(|a| (a.token, a.user)).unwrap_or_default();
                match mapache_io::upload::check(&server, &token, &u)? {
                    mapache_io::osmchange::Recovered::Applied(results) => {
                        let sent = mapache_io::osmchange::read_as_edits(&u.sent).unwrap_or_default();
                        let holds = self.layer().is_some_and(|l| {
                            let pending: rustc_hash::FxHashSet<Prim> = l.ds.changes().all().collect();
                            results.iter().all(|r| {
                                let id = mapache_core::OsmId { kind: r.kind, id: r.old_id };
                                let Some(p) = l.ds.find(id).filter(|p| pending.contains(p)) else { return false };
                                r.old_id > 0 || sent.find(id).is_some_and(|q| same_content(&l.ds, p, &sent, q))
                            })
                        });
                        if holds {
                            self.finish_upload(&[u.changeset], &results, &user);
                        }
                        crate::config::forget_unsure(&server.web, u.changeset)?;
                        Ok(json!({ "pending": false, "arrived": true, "applied": holds, "changes": results.len(), "changeset": u.changeset }))
                    }
                    mapache_io::osmchange::Recovered::NotApplied => {
                        crate::config::forget_unsure(&server.web, u.changeset)?;
                        self.emit(Event::Message(format!("Changeset {0} didn't take that part, so uploads can go on", u.changeset)));
                        Ok(json!({ "pending": false, "arrived": false, "changeset": u.changeset }))
                    }
                    mapache_io::osmchange::Recovered::Unknown => Err(format!(
                        "changeset {} still doesn't tell whether it took that part: look at it ({}), then discard the check (\"discard\": true) once you know",
                        u.changeset, mapache_io::url::changeset_page(&server.web, u.changeset)
                    )),
                }
            }
            "data.review" => {
                let l = self.layer().ok_or("no layer")?;
                let changes = l.ds.changes();
                let r = crate::review::review(&l.ds, &self.presets, &changes);
                let issues = mapache_validator::validate_since(&l.ds, mapache_validator::Scope::Changes, Some(&l.history));
                let mut v = serde_json::to_value(&r).map_err(|e| e.to_string())?;
                v["issues"] = mapache_validator::to_json(&l.ds, &issues);
                if let Some((task, outside)) = self.task_check() {
                    v["task"] = json!({ "project": task.project, "tasks": task.tasks, "page": task.page() });
                    v["outside_task"] = json!(outside.iter().filter_map(|&p| self.osm_id(p)).map(|i| i.to_string()).collect::<Vec<_>>());
                }
                Ok(v)
            }
            "data.validate" => {
                let scope = match p.get("scope").and_then(Value::as_str) {
                    None | Some("changes") => mapache_validator::Scope::Changes,
                    Some("all") => mapache_validator::Scope::All,
                    Some(s) => return Err(format!("unknown scope \"{s}\" (use \"changes\" or \"all\")")),
                };
                self.layer().ok_or("no layer")?;
                self.validate(scope);
                let l = self.layer().ok_or("no layer")?;
                Ok(mapache_validator::to_json(&l.ds, &self.issues))
            }
            "issue.fix" => {
                let i = u64_param(p, "index")? as usize;
                if self.issues_stale() {
                    return Err("the data changed since the last validation; validate again".into());
                }
                let issue = self.issues().get(i).cloned().ok_or("no such issue")?;
                let fix = issue.fix.ok_or("this issue has no automatic fix")?;
                let l = self.layer().ok_or("no layer")?;
                let live: Vec<Prim> = issue.prims.iter().copied().filter(|&p| l.ds.is_live(p)).collect();
                let ids: Vec<String> = live.iter().filter_map(|&p| self.osm_id(p)).map(|i| i.to_string()).collect();
                self.set_selection(live);
                if fix.action == mapache_validator::CHOOSE_TYPE {
                    self.journal.push(ActionCall::new("selection.set", json!({ "ids": ids })));
                    return Ok(json!({ "choose_type": true, "ids": ids, "next": "preset.apply" }));
                }
                let r = self.dispatch(&fix.action, &fix.params)?;
                self.journal.push(ActionCall::new("selection.set", json!({ "ids": ids })));
                self.journal.push(ActionCall::new(fix.action, fix.params));
                self.invalidate_issues();
                Ok(r)
            }
            "issue.ignore" => {
                let i = u64_param(p, "index")? as usize;
                let all = p.get("all").and_then(Value::as_bool).unwrap_or(false);
                let issue = self.issues().get(i).cloned().ok_or("no such issue")?;
                if issue.severity == mapache_validator::Severity::Error {
                    return Err("Errors can't be ignored, so fix them before uploading".into());
                }
                let l = self.layer().ok_or("no layer")?;
                let key = crate::issue_key(&l.ds, &issue, all);
                self.ignored.insert(key.clone());
                self.invalidate_issues();
                self.emit(Event::Message(if all { format!("Ignoring every “{}”", issue.message) } else { format!("Ignoring “{}” here", issue.message) }));
                Ok(json!({ "key": key }))
            }
            "issue.unignore" => {
                let n = match p.get("key").and_then(Value::as_str) {
                    Some(k) => usize::from(self.ignored.remove(k)),
                    None => std::mem::take(&mut self.ignored).len(),
                };
                self.invalidate_issues();
                Ok(json!({ "restored": n }))
            }
            "data.info" => {
                let l = self.layer().ok_or("no layer")?;
                let (n, w, r) = l.ds.live_counts();
                Ok(json!({
                    "layer": l.name, "nodes": n, "ways": w, "relations": r,
                    "selected": l.selection.len(), "dirty": l.is_dirty(),
                    "undo": l.history.len_done(),
                }))
            }
            "app.actions" => serde_json::to_value(self.actions()).map_err(|e| e.to_string()),
            "view.go_to" => Err("view.go_to moves the map, so it only works with Mapache open".into()),
            _ => {
                let i = self.module_with_action(id).ok_or_else(|| format!("unknown action: {id}"))?;
                let l = self.layer();
                let meshes = |a: &crate::module::Area3d, on: &dyn Fn(&str) -> bool| self.mesh_jobs(a, on);
                let cx = crate::module::ActionContext { ds: l.map(|l| &l.ds), selection: l.map_or(&[], |l| l.selection.as_slice()), presets: &self.presets, ignored: &self.ignored, references: &self.references, meshes: Some(&meshes) };
                let out = self.modules[i].0.run_action(id, p, &cx)?;
                if out.refresh {
                    self.invalidate_issues();
                    self.emit(Event::DataChanged);
                }
                if out.show {
                    self.emit(Event::Show(id.to_string(), out.value.clone()));
                }
                Ok(out.value)
            }
        }
    }

    fn drop_filtered_selection(&mut self) {
        let Some(l) = self.layer() else { return };
        let keep: Vec<Prim> = l.selection.iter().copied().filter(|&p| self.view.filters.pickable(&l.ds, p)).collect();
        if keep.len() != l.selection.len() {
            self.refine_selection(keep);
        }
    }

    fn members_param(&self, p: &Value) -> Result<Vec<Prim>, String> {
        let Some(list) = p.get("ids").filter(|v| !v.is_null()) else {
            return self.ids_param(p, true);
        };
        let l = self.layer().ok_or("no data open")?;
        let list = list.as_array().filter(|l| !l.is_empty()).ok_or("\"ids\" is a list of ids like [\"w12\"]")?;
        list.iter()
            .map(|v| {
                let s = v.as_str().ok_or("\"ids\" takes ids like \"w12\"")?;
                l.ds.find(s.parse()?).filter(|&x| !l.ds.meta(x).is_deleted()).ok_or_else(|| format!("{s} isn't on the map"))
            })
            .collect()
    }

    pub(crate) fn ids_param(&self, p: &Value, default_selection: bool) -> Result<Vec<Prim>, String> {
        if !default_selection && p.get("ids").is_none_or(Value::is_null) {
            return Err("missing \"ids\"".into());
        }
        let l = self.layer().ok_or("no data open")?;
        mapache_tools::prims_param(&l.ds, &l.selection, p, "ids")
    }

    fn node_specs(&mut self, specs: &[Value], cmd: &mut Command) -> Result<Vec<NodeIdx>, String> {
        let mut out = Vec::new();
        let mut pending: Vec<(mapache_core::WayIdx, Vec<NodeIdx>)> = Vec::new();
        for s in specs {
            let n = match s {
                Value::String(id) => match self.resolve(id)? {
                    Prim::Node(n) => n,
                    _ => return Err(format!("{id} is not a node")),
                },
                Value::Object(o) => {
                    let wid = o.get("way").and_then(Value::as_str).ok_or("missing \"way\"")?;
                    let Prim::Way(w) = self.resolve(wid)? else { return Err(format!("{wid} is not a way")) };
                    let between = o.get("between").and_then(Value::as_array).filter(|a| a.len() == 2).ok_or("missing \"between\"")?;
                    let mut ends = Vec::new();
                    for b in between {
                        match self.resolve(b.as_str().ok_or("\"between\" must contain ids")?)? {
                            Prim::Node(n) => ends.push(n),
                            _ => return Err("\"between\" must contain nodes".into()),
                        }
                    }
                    let ll = mapache_tools::lat_lon_params(s)?;
                    let l = self.layer_mut().ok_or("no layer")?;
                    let n = cmd.add_node(&mut l.ds, ll);
                    let slot = match pending.iter().position(|(pw, _)| *pw == w) {
                        Some(i) => i,
                        None => {
                            pending.push((w, l.ds.way(w).nodes.clone()));
                            pending.len() - 1
                        }
                    };
                    let list = &mut pending[slot].1;
                    let at = list
                        .windows(2)
                        .position(|p| (p[0] == ends[0] && p[1] == ends[1]) || (p[0] == ends[1] && p[1] == ends[0]))
                        .ok_or("the \"between\" nodes are not adjacent in the way")?;
                    list.insert(at + 1, n);
                    n
                }
                other => {
                    let ll = latlon(other)?;
                    let l = self.layer_mut().ok_or("no layer")?;

                    cmd.add_node(&mut l.ds, ll)
                }
            };
            out.push(n);
        }
        for (way, nodes) in pending {
            cmd.push(Edit::WayNodes { way, nodes });
        }
        Ok(out)
    }
}

pub(crate) use mapache_tools::{bool_param, str_param, u64_param};

pub type Detached = Box<dyn FnOnce() -> Result<Value, String> + Send>;

impl Editor {
    pub fn detached(&self, id: &str, p: &Value) -> Option<Detached> {
        if !matches!(id, "gpx.mine" | "place.search" | "tag.wiki" | "tag.wiki_offline" | "osm.history" | "changeset.list" | "changeset.get" | "changeset.close" | "changeset.comment" | "note.list" | "note.create" | "note.comment" | "note.close" | "note.reopen") {
            return None;
        }
        let p = p.clone();
        Some(match id {
            "gpx.mine" => {
                let account = self.account_param(&p);
                Box::new(move || {
                    let account = account?;
                    let list = mapache_io::traces::mine(&account.server(), &account.token)?;
                    Ok(Value::Array(list.iter().map(mapache_io::traces::Trace::to_json).collect()))
                })
            }
            "place.search" => Box::new(move || {
                let query = str_param(&p, "query")?;
                let outline = p.get("outline").and_then(Value::as_bool).unwrap_or(false);
                let places = mapache_io::geocode::search_with(query, outline)?;
                Ok(Value::Array(places.iter().map(mapache_io::geocode::Place::to_json).collect()))
            }),
            "tag.wiki" => {
                let lang = p.get("lang").and_then(Value::as_str).map(str::to_string).unwrap_or_else(|| self.presets.lang.to_string());
                Box::new(move || tag_wiki(&p, &lang))
            }
            "tag.wiki_offline" => Box::new(move || {
                let path = crate::config::wiki_pack_path().ok_or("no config folder")?;
                if p.get("remove").and_then(Value::as_bool).unwrap_or(false) {
                    let _ = std::fs::remove_file(&path);
                    return Ok(Value::Null);
                }
                let work = std::env::temp_dir().join(format!("mapache-wiki-{}", std::process::id()));
                let pack = mapache_io::wiki_pack::build(&work, &|_, _| {});
                let _ = std::fs::remove_dir_all(&work);
                let pack = pack?;
                pack.save(&path)?;
                Ok(json!({ "entries": pack.entries.len(), "data_until": pack.data_until }))
            }),
            "osm.history" => {
                let server = if p.get("server").is_some() { self.server_param(&p) } else { Ok(self.data_server()) };
                Box::new(move || {
                    let api = server?.api();
                    let id: mapache_core::OsmId = str_param(&p, "id")?.parse().map_err(|_| "id like n123, w123 or r123")?;
                    serde_json::to_value(mapache_io::history::fetch(&api, id.kind, id.id)?).map_err(|e| e.to_string())
                })
            }
            "changeset.list" => {
                let account = self.account_param(&p);
                Box::new(move || {
                    let account = account?;
                    let limit = p.get("limit").and_then(Value::as_u64).unwrap_or(20) as usize;
                    let oldest = p.get("oldest").and_then(Value::as_bool).unwrap_or(false);
                    let list = mapache_io::changesets::mine(&account.server(), account.uid, &account.user, limit, oldest)?;
                    Ok(Value::Array(list.iter().map(mapache_io::changesets::Changeset::to_json).collect()))
                })
            }
            "changeset.get" => {
                let server = self.server.clone();
                Box::new(move || {
                    let id = u64_param(&p, "id")?;
                    let (cs, comments) = mapache_io::changesets::discussion(&server, id)?;
                    let mut v = cs.to_json();
                    v["discussion"] = comments.iter().map(mapache_io::changesets::Comment::to_json).collect();
                    Ok(v)
                })
            }
            "changeset.close" | "changeset.comment" => {
                let (account, close) = (self.account_param(&p), id == "changeset.close");
                Box::new(move || {
                    let id = u64_param(&p, "id")?;
                    let account = account?;
                    if close {
                        mapache_io::changesets::close(&account.server(), &account.token, id)?;
                        return Ok(json!({ "closed": id }));
                    }
                    let text = str_param(&p, "text")?.trim().to_string();
                    if text.is_empty() {
                        return Err("the comment is empty".into());
                    }
                    mapache_io::changesets::comment(&account.server(), &account.token, id, &text)?;
                    Ok(json!({ "commented": id }))
                })
            }
            "note.list" => {
                let api = self.server.api();
                Box::new(move || {
                    let b = crate::download::bbox_param(&p)?;
                    let notes = mapache_io::notes::fetch(&api, &b)?;
                    Ok(Value::Array(notes.iter().map(mapache_io::notes::Note::to_json).collect()))
                })
            }
            "note.create" | "note.comment" | "note.close" | "note.reopen" => {
                let (account, what) = (self.account_param(&p), id.trim_start_matches("note.").to_string());
                Box::new(move || {
                    let account = account?;
                    let api = account.server().api();
                    let text = p.get("text").and_then(Value::as_str).unwrap_or("").trim().to_string();
                    let note = if what == "create" {
                        let at = mapache_tools::lat_lon_params(&p)?;
                        if text.is_empty() {
                            return Err("a note needs a text".into());
                        }
                        mapache_io::notes::create(&api, &account.token, at, &text)?
                    } else {
                        let id = p.get("id").and_then(Value::as_i64).ok_or("missing \"id\"")?;
                        if what == "comment" && text.is_empty() {
                            return Err("the comment is empty".into());
                        }
                        mapache_io::notes::act(&api, &account.token, id, &text, &what)?
                    };
                    Ok(note.to_json())
                })
            }
            _ => return None,
        })
    }
}

impl Editor {
    pub fn prefetch(&self, id: &str, p: &Value) -> Option<Detached> {
        match id {
            "gpx.open" | "gpx.area" if p.get("text").is_none() && p.get("texts").is_none() => Some(self.gpx_fetch(id, p)),
            _ => None,
        }
    }
}

impl Editor {
    fn token_on(&self, server: &mapache_io::osm_auth::Server) -> Option<String> {
        crate::default_account(&self.accounts, &server.web).filter(|a| a.signed_in()).map(|a| a.token.clone())
    }

    fn gpx_fetch(&self, id: &str, p: &Value) -> Detached {
        let p = p.clone();
        if id == "gpx.open" {
            let account = self.account_param(&p);
            Box::new(move || {
                let account = account?;
                let tid = u64_param(&p, "id")?;
                let text = mapache_io::traces::data(&account.server(), &account.token, tid)?;
                let mut then = p.clone();
                then["text"] = json!(text);
                Ok(then)
            })
        } else {
            let server = self.data_server();
            let token = self.token_on(&server);
            Box::new(move || {
                let bbox = mapache_tools::bbox_param(&p, "bbox")?.ok_or("missing \"bbox\": [min_lat, min_lon, max_lat, max_lon]")?;
                let pages = p.get("pages").and_then(Value::as_u64).unwrap_or(10).clamp(1, 50) as usize;
                let texts = mapache_io::traces::in_area(&server, token.as_deref(), bbox, pages)?;
                let mut then = p.clone();
                then["texts"] = json!(texts);
                Ok(then)
            })
        }
    }
}

pub fn tags_from_text(text: &str) -> Result<Vec<(String, String)>, String> {
    let mut tags: Vec<(String, String)> = Vec::new();
    let mut at: HashMap<String, usize> = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (k, v) = line.split_once('=').ok_or(format!("not a tag: \"{line}\" (use key=value)"))?;
        if k.trim().is_empty() {
            return Err(format!("empty key in \"{line}\""));
        }
        let (k, v) = (k.trim().to_string(), v.trim().to_string());
        match at.get(&k) {
            Some(&i) => tags[i].1 = v,
            None => {
                at.insert(k.clone(), tags.len());
                tags.push((k, v));
            }
        }
    }
    if tags.is_empty() {
        return Err("no tags in the text".into());
    }
    Ok(tags)
}

pub fn tag_wiki(p: &Value, lang: &str) -> Result<Value, String> {
    let key = str_param(p, "key")?;
    let value = p.get("value").and_then(Value::as_str).filter(|v| !v.is_empty());
    let offline = crate::config::load_wiki_pack().and_then(|pack| pack.lookup(key, value, lang));
    let w = match offline {
        Some(mut w) => {
            w.count = mapache_io::taginfo::usage(key, value);
            w
        }
        None => mapache_io::wiki::lookup(key, value, lang)?,
    };
    serde_json::to_value(&w).map_err(|e| e.to_string())
}

fn across(a: mapache_core::EastNorth, b: mapache_core::EastNorth, c: mapache_core::EastNorth) -> Result<([f64; 2], f64), String> {
    use mapache_core::plane;
    let side = plane::sub(b.xy(), a.xy());
    if plane::len(side) < 1e-6 {
        return Err("a and b are the same point".into());
    }
    let n = plane::left_of(plane::unit(side).unwrap_or([1.0, 0.0]));
    let w = plane::dot(plane::sub(c.xy(), a.xy()), n);
    if w.abs() < 1e-6 {
        return Err("c is on the line a–b, so the rectangle would be flat".into());
    }
    Ok((n, w))
}

fn corners_along(ds: &DataSet, a: mapache_core::EastNorth, b: mapache_core::EastNorth) -> Vec<String> {
    use mapache_core::{plane, EastNorth};
    let near = 0.05 / mapache_core::geo::ground_scale(LatLon::from_en(a).lat());
    let ll = |x: f64, y: f64| LatLon::from_en(EastNorth::new(x, y));
    let area = mapache_core::BBox::around([ll(a.x.min(b.x) - 2.0 * near, a.y.min(b.y) - 2.0 * near), ll(a.x.max(b.x) + 2.0 * near, a.y.max(b.y) + 2.0 * near)]);
    let side = plane::sub(b.xy(), a.xy());
    let l2 = plane::dot(side, side);
    if l2 <= 0.0 {
        return Vec::new();
    }
    let mut found: Vec<(f64, NodeIdx)> = Vec::new();
    for w in ds.ways_in(&area) {
        let p = Prim::Way(w);
        if !ds.is_live(p) || !(mapache_core::building::is_building(ds, p) || ds.tag(p, "building:part").is_some()) {
            continue;
        }
        for &n in &ds.way(w).nodes {
            let q = ds.coord(n).project();
            let t = plane::dot(plane::sub(q.xy(), a.xy()), side) / l2;
            let on = plane::add(a.xy(), plane::mul(side, t));
            let len = l2.sqrt();
            if t * len > near && (1.0 - t) * len > near && plane::len(plane::sub(q.xy(), on)) < near && !found.iter().any(|f| f.1 == n) {
                found.push((t, n));
            }
        }
    }
    found.sort_by(|x, y| x.0.total_cmp(&y.0));
    found.into_iter().map(|(_, n)| ds.osm_id(Prim::Node(n)).to_string()).collect()
}

fn tags_param(ds: &mut DataSet, p: &Value) -> Option<mapache_core::Tags> {
    let pairs = mapache_core::json::string_pairs(p.get("tags").filter(|t| t.is_object())?);
    Some(ds.make_tags(pairs.iter()))
}

pub fn prim_json(ds: &DataSet, p: Prim) -> Value {
    let m = ds.meta(p);
    let mut o = Map::new();
    o.insert("id".into(), json!(ds.osm_id(p).to_string()));
    o.insert("version".into(), json!(m.version));
    o.insert("modified".into(), json!(m.is_modified()));
    let tags: Map<String, Value> = ds.tag_pairs(p).map(|(k, v)| (k.to_string(), json!(v))).collect();
    o.insert("tags".into(), Value::Object(tags));
    match p {
        Prim::Node(n) => {
            let c = ds.coord(n);
            o.insert("lat".into(), json!(c.lat()));
            o.insert("lon".into(), json!(c.lon()));
        }
        Prim::Way(w) => {
            let ids: Vec<String> = ds.way(w).nodes.iter().map(|&n| ds.osm_id(Prim::Node(n)).to_string()).collect();
            o.insert("nodes".into(), json!(ids));
        }
        Prim::Relation(r) => {
            let ms: Vec<Value> = ds
                .relation(r)
                .members
                .iter()
                .map(|m| json!({ "id": ds.osm_id(m.prim).to_string(), "role": ds.str(m.role) }))
                .collect();
            o.insert("members".into(), json!(ms));
        }
    }
    Value::Object(o)
}

fn merged_selection(mut sel: Vec<Prim>, ids: impl IntoIterator<Item = Prim>, toggle: bool) -> Vec<Prim> {
    let ids = ids.into_iter();
    let room = sel.len() + ids.size_hint().0;
    let mut on: rustc_hash::FxHashSet<Prim> = rustc_hash::FxHashSet::with_capacity_and_hasher(room, Default::default());
    on.extend(sel.iter().copied());
    if !toggle {
        sel.reserve(ids.size_hint().0);
    }
    let mut out = false;
    for x in ids {
        if on.insert(x) {
            sel.push(x);
        } else if toggle {
            on.remove(&x);
            out = true;
        }
    }
    if out {
        sel.retain(|p| on.remove(p));
    }
    sel
}

pub(crate) fn same_content(ds: &mapache_core::DataSet, p: mapache_core::Prim, other: &mapache_core::DataSet, q: mapache_core::Prim) -> bool {
    use mapache_core::Prim;
    let tags = |d: &mapache_core::DataSet, x| {
        let mut t: Vec<(String, String)> = d.tag_pairs(x).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        t.sort();
        t
    };
    let nodes = |d: &mapache_core::DataSet, w| d.way(w).nodes.iter().map(|&n| d.osm_id(Prim::Node(n))).collect::<Vec<_>>();
    let members = |d: &mapache_core::DataSet, r| d.relation(r).members.iter().map(|m| (d.osm_id(m.prim), d.str(m.role).to_string())).collect::<Vec<_>>();
    let shape = match (p, q) {
        (Prim::Node(a), Prim::Node(b)) => {
            let (a, b) = (ds.coord(a), other.coord(b));
            (a.lat() - b.lat()).abs() < 1e-6 && (a.lon() - b.lon()).abs() < 1e-6
        }
        (Prim::Way(a), Prim::Way(b)) => nodes(ds, a) == nodes(other, b),
        (Prim::Relation(a), Prim::Relation(b)) => members(ds, a) == members(other, b),
        _ => false,
    };
    shape && tags(ds, p) == tags(other, q)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ed() -> Editor {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        e
    }

    #[test]
    fn an_unsure_upload_applies_to_the_layer_that_sent_it_only() {
        let point = |lat: f64, name: &str| {
            let mut e = ed();
            let r = e.run_id("draw.node", json!({"lat": lat, "lon": 0.0, "tags": {"name": name}})).unwrap();
            let id: mapache_core::OsmId = r["id"].as_str().unwrap().parse().unwrap();
            (e, id)
        };
        let (e, id) = point(0.001, "A");
        let ds = &e.layer().unwrap().ds;
        let sent = mapache_io::osmchange::read_as_edits(&mapache_io::osmchange::to_string(ds, &ds.changes(), 1)).unwrap();
        let q = sent.find(id).unwrap();
        assert!(same_content(ds, ds.find(id).unwrap(), &sent, q));
        for (lat, name) in [(0.002, "A"), (0.001, "B")] {
            let (other, oid) = point(lat, name);
            assert_eq!(oid, id);
            let ods = &other.layer().unwrap().ds;
            assert!(!same_content(ods, ods.find(oid).unwrap(), &sent, q), "{lat} {name}");
        }
    }

    #[test]
    fn an_unsure_uploads_new_way_is_the_same_with_the_same_nodes() {
        let way = |nodes: Value| {
            let mut e = ed();
            let r = e.run_id("draw.way", json!({"nodes": nodes, "tags": {"highway": "path"}})).unwrap();
            let id: mapache_core::OsmId = r["id"].as_str().unwrap().parse().unwrap();
            (e, id)
        };
        let (e, id) = way(json!([[0.0, 0.0], [0.0, 0.001]]));
        let ds = &e.layer().unwrap().ds;
        let sent = mapache_io::osmchange::read_as_edits(&mapache_io::osmchange::to_string(ds, &ds.changes(), 1)).unwrap();
        let q = sent.find(id).unwrap();
        assert!(same_content(ds, ds.find(id).unwrap(), &sent, q));
        let (mut other, oid) = way(json!([[0.0, 0.0], [0.0, 0.001]]));
        other.run_id("tool.reverse_way", Value::Null).unwrap();
        assert_eq!(oid, id);
        let ods = &other.layer().unwrap().ds;
        assert!(!same_content(ods, ods.find(oid).unwrap(), &sent, q));
    }

    #[test]
    fn a_rectangle_against_a_neighbour_shares_its_corners() {
        let mut e = ed();
        let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.0001], [0.0001, 0.0001], [0.0001, 0.0]], "closed": true, "tags": {"building": "yes"}})).unwrap();
        let first = e.run_id("data.get", json!({"ids": [r["id"]]})).unwrap();
        let nodes: Vec<String> = first[0]["nodes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap().to_string()).collect();
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.0], "c": [0.0, 0.0002], "a_node": nodes[1], "b_node": nodes[2]})).unwrap();
        let next = e.run_id("data.get", json!({"ids": [r["id"]]})).unwrap();
        let next_nodes: Vec<&str> = next[0]["nodes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        assert!(next_nodes.contains(&nodes[1].as_str()) && next_nodes.contains(&nodes[2].as_str()), "{next_nodes:?}");
        assert_eq!(next_nodes.len(), 5);
    }

    #[test]
    fn two_corners_on_one_wall_go_in_their_order_along_it() {
        for (a, b) in [(0.00005, 0.00015), (0.00015, 0.00005)] {
            let mut e = ed();
            let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.0002], [0.0001, 0.0002], [0.0001, 0.0]], "closed": true, "tags": {"building": "yes"}})).unwrap();
            let wid = r["id"].as_str().unwrap().to_string();
            e.run_id("draw.rectangle", json!({"a": [0.0, a], "b": [0.0, b], "c": [-0.0001, b], "a_on": {"way": wid, "index": 1}, "b_on": {"way": wid, "index": 1}})).unwrap();
            let wall = e.run_id("data.get", json!({"ids": [wid]})).unwrap();
            let ids: Vec<Value> = wall[0]["nodes"].as_array().unwrap().clone();
            let nodes = e.run_id("data.get", json!({"ids": ids})).unwrap();
            let lons: Vec<f64> = ids.iter().map(|id| nodes.as_array().unwrap().iter().find(|n| n["id"] == *id).unwrap()["lon"].as_f64().unwrap()).collect();
            assert_eq!(lons.len(), 7, "{lons:?}");
            assert!(lons[..4].windows(2).all(|w| w[0] < w[1]), "west to east along the wall: {lons:?}");
        }
    }

    #[test]
    fn a_rectangle_along_two_neighbours_takes_the_corner_they_share() {
        let mut e = ed();
        let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0001, 0.0], [0.0001, 0.0001], [0.0, 0.0001]], "closed": true, "tags": {"building": "yes"}})).unwrap();
        let first = e.run_id("data.get", json!({"ids": [r["id"]]})).unwrap();
        let corner = first[0]["nodes"][2].as_str().unwrap().to_string();
        e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.0], "c": [0.0, 0.0002], "a_node": corner, "b_node": first[0]["nodes"][3]})).unwrap();
        let r = e.run_id("draw.rectangle", json!({"a": [0.0001, 0.00005], "b": [0.0001, 0.00015], "c": [0.0002, 0.00015]})).unwrap();
        let next = e.run_id("data.get", json!({"ids": [r["id"]]})).unwrap();
        let nodes: Vec<&str> = next[0]["nodes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        assert_eq!(nodes.len(), 6, "{nodes:?}");
        assert_eq!(nodes[1], corner, "between a and b: {nodes:?}");
        let r = e.run_id("draw.rectangle", json!({"a": [0.001, 0.0], "b": [0.001, 0.0001], "c": [0.0011, 0.0001]})).unwrap();
        assert_eq!(e.run_id("data.get", json!({"ids": [r["id"]]})).unwrap()[0]["nodes"].as_array().unwrap().len(), 5);
    }

    fn ring_of(e: &mut Editor, id: &str) -> (Vec<String>, f64) {
        let way = e.run_id("data.get", json!({"ids": [id]})).unwrap();
        let ids: Vec<Value> = way[0]["nodes"].as_array().unwrap().clone();
        let got = e.run_id("data.get", json!({"ids": ids})).unwrap();
        let at = |id: &Value| {
            let n = got.as_array().unwrap().iter().find(|n| n["id"] == *id).unwrap();
            (n["lon"].as_f64().unwrap(), n["lat"].as_f64().unwrap())
        };
        let pts: Vec<(f64, f64)> = ids.iter().map(at).collect();
        let area = pts.windows(2).map(|w| w[0].0 * w[1].1 - w[1].0 * w[0].1).sum::<f64>().abs() / 2.0;
        (ids.iter().map(|v| v.as_str().unwrap().to_string()).collect(), area)
    }

    #[test]
    fn a_rectangle_extends_a_building_from_its_wall() {
        let house = |e: &mut Editor| e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.0002], [0.0001, 0.0002], [0.0001, 0.0]], "closed": true, "tags": {"building": "house"}})).unwrap()["id"].as_str().unwrap().to_string();
        let mut e = ed();
        let id = house(&mut e);
        let (_, before) = ring_of(&mut e, &id);
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.00005], "b": [0.0, 0.00015], "c": [-0.00005, 0.00015], "a_on": {"way": id, "index": 1}, "b_on": {"way": id, "index": 1}, "extend": id})).unwrap();
        assert_eq!(r["id"], json!(id), "the same building");
        let (nodes, after) = ring_of(&mut e, &id);
        assert_eq!(nodes.len(), 9, "4 corners, 2 on the wall, 2 out, closed: {nodes:?}");
        assert!((after / before - 1.25).abs() < 0.01, "a quarter more: {}", after / before);
        assert_eq!(e.run_id("data.info", json!({})).unwrap()["ways"], json!(1), "no other way");
        e.run_id("edit.undo", Value::Null).unwrap();
        assert_eq!(ring_of(&mut e, &id).0.len(), 5);
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.00005], "b": [0.0, 0.00015], "c": [0.00005, 0.00015], "a_on": {"way": id, "index": 1}, "b_on": {"way": id, "index": 1}, "extend": id}));
        assert!(r.is_ok(), "{r:?}");
        assert!((ring_of(&mut e, &id).1 / before - 0.75).abs() < 0.01);

        let mut e = ed();
        let id = house(&mut e);
        let (corners, before) = ring_of(&mut e, &id);
        e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.0], "c": [-0.0001, 0.0], "a_node": corners[0], "b_node": corners[1], "extend": id})).unwrap();
        let (nodes, after) = ring_of(&mut e, &id);
        assert_eq!(nodes.len(), 7);
        assert!((after / before - 2.0).abs() < 0.01, "{}", after / before);
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.0], "c": [0.0, 0.0003], "a_node": corners[0], "b_node": corners[2], "extend": id}));
        assert!(r.unwrap_err().contains("side by side"));
        assert_eq!(ring_of(&mut e, &id).0.len(), 7);

        let mut e = ed();
        let id = house(&mut e);
        let (corners, before) = ring_of(&mut e, &id);
        e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.0], "c": [0.00005, 0.0], "a_node": corners[0], "b_node": corners[1], "extend": id})).unwrap();
        let (nodes, after) = ring_of(&mut e, &id);
        assert_eq!(nodes.len(), 5, "still four corners: {nodes:?}");
        assert!((after / before - 0.5).abs() < 0.01, "{}", after / before);
        assert!(e.run_id("data.get", json!({"ids": [corners[0]]})).is_err(), "the old corners went");
        e.run_id("edit.undo", Value::Null).unwrap();
        assert_eq!(ring_of(&mut e, &id).0, corners, "one undo brings them back");
        e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.00005, 0.0002], "c": [0.00005, 0.0001], "a_node": corners[2], "b_on": {"way": id, "index": 2}, "extend": id})).unwrap();
        let (nodes, after) = ring_of(&mut e, &id);
        assert_eq!(nodes.len(), 7, "an L: {nodes:?}");
        assert!((after / before - 0.75).abs() < 0.01, "{}", after / before);
        assert!(!nodes.contains(&corners[2]));

        let mut e = ed();
        let id = house(&mut e);
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.0001], "b": [0.00005, 0.0002], "c": [0.0, 0.0003], "a_on": {"way": id, "index": 1}, "b_on": {"way": id, "index": 2}, "extend": id}));
        assert!(r.unwrap_err().contains("side by side"));
        let other = house(&mut e);
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.00005], "b": [0.0, 0.00015], "c": [-0.00005, 0.00015], "a_on": {"way": other, "index": 1}, "b_on": {"way": id, "index": 1}, "extend": id}));
        assert!(r.unwrap_err().contains("go on its wall"));
        assert_eq!(ring_of(&mut e, &id).0.len(), 5, "untouched");
        assert_eq!(ring_of(&mut e, &other).0.len(), 5, "untouched");
        let line = e.run_id("draw.way", json!({"nodes": [[0.001, 0.0], [0.001, 0.0002]], "tags": {"building": "yes"}})).unwrap()["id"].as_str().unwrap().to_string();
        let ends = e.run_id("data.get", json!({"ids": [line]})).unwrap()[0]["nodes"].clone();
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.0], "c": [0.0011, 0.0], "a_node": ends[0], "b_node": ends[1], "extend": line}));
        assert!(r.unwrap_err().contains("closed way"));
    }

    #[test]
    fn a_rectangle_on_a_neighbours_wall_puts_a_node_there() {
        let mut e = ed();
        let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.0002], [0.0001, 0.0002], [0.0001, 0.0]], "closed": true, "tags": {"building": "yes"}})).unwrap();
        let wid = r["id"].as_str().unwrap().to_string();
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.0001], "b": [0.0, 0.0002], "c": [-0.0001, 0.0001], "a_on": {"way": wid, "index": 1}})).unwrap();
        let first = e.run_id("data.get", json!({"ids": [wid]})).unwrap();
        let next = e.run_id("data.get", json!({"ids": [r["id"]]})).unwrap();
        let wall: Vec<&str> = first[0]["nodes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        let house: Vec<&str> = next[0]["nodes"].as_array().unwrap().iter().map(|n| n.as_str().unwrap()).collect();
        assert_eq!(wall.len(), 6, "the wall got a node");
        assert!(house.contains(&wall[1]), "the new house starts on it");
        e.run_id("edit.undo", Value::Null).unwrap();
        let first = e.run_id("data.get", json!({"ids": [wid]})).unwrap();
        assert_eq!(first[0]["nodes"].as_array().unwrap().len(), 5);
    }

    #[test]
    fn draw_tag_undo_redo_roundtrip() {
        let mut e = ed();
        let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001], [0.001, 0.001], [0.001, 0.0]], "closed": true, "tags": {"building": "yes"}})).unwrap();
        let wid = r["id"].as_str().unwrap().to_string();
        assert_eq!(e.selection().len(), 1);
        e.run_id("tool.orthogonalize", Value::Null).unwrap();
        e.run_id("preset.apply", json!({"preset": "building/house"})).unwrap();
        let got = e.run_id("data.get", json!({"ids": [wid]})).unwrap();
        assert_eq!(got[0]["tags"]["building"], "house");
        e.run_id("edit.undo", Value::Null).unwrap();
        let got = e.run_id("data.get", json!({"ids": [wid]})).unwrap();
        assert_eq!(got[0]["tags"]["building"], "yes");
        e.run_id("edit.redo", Value::Null).unwrap();
        assert_eq!(e.journal().len(), 6);
        assert!(e.layer().unwrap().is_dirty());
    }

    #[test]
    fn query_select_and_set_tags() {
        let mut e = ed();
        e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001]], "tags": {"highway": "residential", "name": "Main Street"}})).unwrap();
        e.run_id("draw.way", json!({"nodes": [[0.1, 0.0], [0.1, 0.001]], "tags": {"highway": "service"}})).unwrap();
        let r = e.run_id("selection.query", json!({"query": "highway=residential name~main"})).unwrap();
        assert_eq!(r["count"], 1);
        e.run_id("edit.set_tags", json!({"tags": {"maxspeed": "30", "name": null}})).unwrap();
        let got = e.run_id("data.get", Value::Null).unwrap();
        assert_eq!(got[0]["tags"]["maxspeed"], "30");
        assert!(got[0]["tags"].get("name").is_none());
    }

    #[test]
    fn connected_pieces_are_added() {
        let mut e = ed();
        let s = json!({"waterway": "stream", "name": "Arroyo"});
        let draw = |e: &mut Editor, from: Value, to: [f64; 2], tags: &Value| {
            let id = e.run_id("draw.way", json!({"nodes": [from, to], "tags": tags})).unwrap()["id"].as_str().unwrap().to_string();
            let all = e.run_id("data.get", Value::Null).unwrap();
            let end = all.as_array().unwrap().iter().find(|o| o["id"] == id.as_str()).unwrap()["nodes"][1].clone();
            (id, end)
        };
        let (w1, end) = draw(&mut e, json!([0.0, 0.0]), [0.0, 0.001], &s);
        let (_, end) = draw(&mut e, end, [0.0, 0.002], &s);
        draw(&mut e, end.clone(), [0.0, 0.003], &s);
        draw(&mut e, end, [0.001, 0.002], &json!({"highway": "track"}));
        e.run_id("selection.set", json!({"ids": [w1]})).unwrap();
        let r = e.run_id("selection.connected", Value::Null).unwrap();
        assert_eq!(r, json!({"added": 2, "forks": []}));
        assert_eq!(e.selection().len(), 3);
        assert_eq!(e.run_id("selection.history", Value::Null).unwrap()[0]["count"], 3);
        assert!(e.run_id("selection.connected", Value::Null).is_err());
    }

    #[test]
    fn a_lost_selection_comes_back() {
        let mut e = ed();
        for i in 0..4 {
            e.run_id("draw.node", json!({"lat": 0.001 * i as f64, "lon": 0.0, "tags": {"natural": "tree"}})).unwrap();
        }
        e.run_id("selection.set", json!({"ids": ["n-1"]})).unwrap();
        e.run_id("selection.add", json!({"ids": ["n-2"]})).unwrap();
        e.run_id("selection.toggle", json!({"ids": ["n-3"]})).unwrap();
        e.run_id("selection.set", json!({"ids": ["n-4"]})).unwrap();
        e.run_id("selection.clear", Value::Null).unwrap();
        let h = e.run_id("selection.history", Value::Null).unwrap();
        assert_eq!(h[0]["ids"], json!(["n-4"]), "{h}");
        assert_eq!(h[1]["ids"], json!(["n-1", "n-2", "n-3"]), "{h}");
        let three = |e: &mut Editor| e.run_id("selection.history", Value::Null).unwrap().as_array().unwrap().iter().position(|x| x["ids"][0] == "n-1" && x["count"].as_u64() >= Some(2)).unwrap();
        assert_eq!(e.run_id("selection.back", Value::Null).unwrap()["count"], 1);
        assert_eq!(e.run_id("selection.back", Value::Null).unwrap()["count"], 3);
        assert_eq!(e.run_id("selection.forward", Value::Null).unwrap()["count"], 1);
        assert!(e.run_id("selection.forward", Value::Null).is_err());
        e.run_id("selection.set", json!({"ids": ["n-2"]})).unwrap();
        e.run_id("tool.delete", json!({})).unwrap();
        let i = three(&mut e);
        e.run_id("selection.restore", json!({"index": i})).unwrap();
        let ids: Vec<String> = e.selection().iter().map(|&p| e.osm_id(p).unwrap().to_string()).collect();
        assert_eq!(ids, ["n-1", "n-3"]);
        e.run_id("selection.set", json!({"ids": ["n-4"]})).unwrap();
        let i = three(&mut e);
        e.run_id("selection.restore", json!({"index": i, "add": true})).unwrap();
        assert_eq!(e.selection().len(), 3);
    }

    #[test]
    fn a_pinned_selection_stays() {
        let mut e = ed();
        for i in 0..3 {
            e.run_id("draw.node", json!({"lat": 0.001 * i as f64, "lon": 0.0, "tags": {"natural": "tree"}})).unwrap();
        }
        e.run_id("selection.clear", Value::Null).unwrap();
        assert_eq!(e.check("selection.pin").unwrap_err(), "Select something first");
        e.run_id("selection.set", json!({"ids": ["n-1", "n-2"]})).unwrap();
        assert_eq!(e.run_id("selection.pin", json!({"name": " Trees "})).unwrap()["index"], 0);
        for _ in 0..25 {
            e.run_id("selection.set", json!({"ids": ["n-3"]})).unwrap();
            e.run_id("selection.clear", Value::Null).unwrap();
        }
        let pins = e.run_id("selection.pins", Value::Null).unwrap();
        assert_eq!(pins, json!([{"index": 0, "name": "Trees", "count": 2, "ids": ["n-1", "n-2"]}]));
        e.run_id("selection.restore", json!({"index": 0, "pinned": true})).unwrap();
        assert_eq!(e.selection().len(), 2);
        assert_eq!(e.run_id("selection.pin", json!({"recent": 1})).unwrap()["index"], 1);
        assert_eq!(e.run_id("selection.pins", Value::Null).unwrap()[1]["ids"], json!(["n-3"]));
        e.run_id("selection.rename_pin", json!({"index": 1, "name": "One"})).unwrap();
        e.run_id("selection.unpin", json!({"index": 0})).unwrap();
        assert_eq!(e.run_id("selection.pins", Value::Null).unwrap()[0]["name"], "One");
        assert!(e.run_id("selection.unpin", json!({"index": 1})).is_err());
    }

    #[test]
    fn rename_key_keeps_each_value() {
        let mut e = ed();
        for (i, (name, r)) in [(Some("20"), None), (Some("19"), None), (None, None), (Some("7"), Some("A7")), (Some("6"), Some("6"))].into_iter().enumerate() {
            let mut t = json!({"leisure": "fitness_station"});
            if let Some(n) = name {
                t["name"] = json!(n);
            }
            if let Some(r) = r {
                t["ref"] = json!(r);
            }
            e.run_id("draw.node", json!({"lat": 0.001 * i as f64, "lon": 0.0, "tags": t})).unwrap();
        }
        e.run_id("selection.query", json!({"query": "leisure=fitness_station"})).unwrap();
        let r = e.run_id("edit.rename_key", json!({"from": "name", "to": "ref"})).unwrap();
        assert_eq!(r["objects"], 3);
        assert_eq!(r["conflicts"].as_array().unwrap().len(), 1);
        let got = e.run_id("data.get", Value::Null).unwrap();
        let tags = |i: usize| got[i]["tags"].clone();
        assert_eq!(tags(0), json!({"leisure": "fitness_station", "ref": "20"}));
        assert_eq!(tags(1), json!({"leisure": "fitness_station", "ref": "19"}));
        assert_eq!(tags(2), json!({"leisure": "fitness_station"}));
        assert_eq!(tags(3), json!({"leisure": "fitness_station", "name": "7", "ref": "A7"}));
        assert_eq!(tags(4), json!({"leisure": "fitness_station", "ref": "6"}));
        e.run_id("edit.undo", Value::Null).unwrap();
        let got = e.run_id("data.get", Value::Null).unwrap();
        assert_eq!(got[0]["tags"]["name"], "20");
        assert!(e.run_id("edit.rename_key", json!({"from": "name", "to": " "})).is_err());
    }

    #[test]
    fn an_untagged_point_is_fixed_by_choosing_its_type() {
        let mut e = ed();
        e.run_id("draw.node", json!({"lat": 0.01, "lon": 0.01})).unwrap();
        e.run_id("selection.clear", Value::Null).unwrap();
        let issues = e.run_id("data.validate", Value::Null).unwrap();
        let i = issues.as_array().unwrap().iter().position(|i| i["code"] == "untagged_node").expect("untagged_node");
        assert_eq!(issues[i]["fix"]["action"], mapache_validator::CHOOSE_TYPE);
        let history = e.layer().unwrap().history.len_done();
        let r = e.run_id("issue.fix", json!({"index": i})).unwrap();
        assert_eq!(r["choose_type"], true);
        assert_eq!(r["next"], "preset.apply");
        assert_eq!(e.selection().len(), 1);
        assert_eq!(e.layer().unwrap().history.len_done(), history);
        assert_eq!(e.run_id("data.get", Value::Null).unwrap().as_array().unwrap().len(), 1);
    }

    #[test]
    fn validate_and_fix() {
        let mut e = ed();
        e.run_id("draw.way", json!({"nodes": [[0.0, -0.001], [0.0, 0.001]], "tags": {"highway": "residential"}})).unwrap();
        e.run_id("draw.way", json!({"nodes": [[-0.001, 0.0], [0.001, 0.0]], "tags": {"highway": "residential"}})).unwrap();
        e.run_id("draw.node", json!({"lat": 0.01, "lon": 0.01, "tags": {"artwork": "statue", "tourism": "artwork"}})).unwrap();
        let issues = e.run_id("data.validate", Value::Null).unwrap();
        let codes: Vec<&str> = issues.as_array().unwrap().iter().map(|i| i["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"crossing_ways") && codes.contains(&"deprecated_tags"), "{codes:?}");
        let i = codes.iter().position(|c| *c == "deprecated_tags").unwrap();
        e.run_id("issue.fix", json!({"index": i})).unwrap();
        assert!(e.issues_stale());
        assert!(e.run_id("issue.fix", json!({"index": i})).is_err(), "stale issues are refused");
        let got = e.run_id("data.get", Value::Null).unwrap();
        assert_eq!(got[0]["tags"]["artwork_type"], "statue");
        let after = e.run_id("data.validate", Value::Null).unwrap();
        assert!(after.as_array().unwrap().iter().all(|i| i["code"] != "deprecated_tags"));
        let j: Vec<&str> = e.journal().iter().map(|c| c.action.as_str()).collect();
        assert!(j.ends_with(&["selection.set", "edit.set_tags"]), "{j:?}");
    }

    #[test]
    fn a_route_downloaded_after_its_way_was_deleted_is_fixed_by_taking_it_out() {
        use mapache_core::{LatLon, Member, Meta, Sym, Tags};
        let path = |ds: &mut mapache_core::DataSet| {
            let v1 = |id| Meta { id, version: 1, ..Default::default() };
            let ns: Vec<_> = (1..=2).map(|i| ds.load_node(v1(i), Tags::default(), LatLon::from_degrees(1.0, 1.0 + i as f64 * 0.001))).collect();
            let t = ds.make_tags([("highway", "path")]);
            ds.load_way(v1(10), t, ns)
        };
        let mut ds = mapache_core::DataSet::new();
        path(&mut ds);
        ds.finish_load();
        let mut e = Editor::new();
        e.add_layer(crate::Layer::new("t", ds, None));
        e.run_id("selection.set", json!({"ids": ["w10"]})).unwrap();
        e.run_id("tool.delete", Value::Null).unwrap();
        let mut down = mapache_core::DataSet::new();
        let w = path(&mut down);
        let t = down.make_tags([("type", "route"), ("route", "hiking"), ("name", "Chemin de Trèves")]);
        down.load_relation(Meta { id: 20, version: 2, ..Default::default() }, t, vec![Member { prim: mapache_core::Prim::Way(w), role: Sym::EMPTY }]);
        down.finish_load();
        e.layer_mut().unwrap().ds.merge(&down);
        let issues = e.run_id("data.validate", Value::Null).unwrap();
        let issues = issues.as_array().unwrap();
        let i = issues.iter().position(|i| i["code"] == "deleted_reference").expect("the route lists the deleted path");
        assert_eq!(issues[i]["detail"], "r20 (Chemin de Trèves) still lists w10, which is deleted");
        e.run_id("issue.fix", json!({"index": i})).unwrap();
        let l = e.layer().unwrap();
        let r = l.ds.find(mapache_core::OsmId { kind: mapache_core::OsmType::Relation, id: 20 }).unwrap();
        assert!(l.ds.relation(r.relation().unwrap()).members.is_empty(), "taken out of the route");
        assert_eq!(l.selection, [r], "only what is on the map is selected");
        let after = e.run_id("data.validate", Value::Null).unwrap();
        assert!(after.as_array().unwrap().iter().all(|i| i["code"] != "deleted_reference"), "{after}");
    }

    #[test]
    fn review_suggests_a_comment() {
        let mut e = ed();
        for i in 0..3 {
            let o = i as f64 * 0.001;
            e.run_id("draw.way", json!({"nodes": [[o, 0.0], [o, 0.0005], [o + 0.0005, 0.0005], [o + 0.0005, 0.0]], "closed": true, "tags": {"building": "yes"}})).unwrap();
        }
        e.run_id("draw.way", json!({"nodes": [[0.01, 0.0], [0.01, 0.001]], "tags": {"highway": "residential"}})).unwrap();
        let r = e.run_id("data.review", Value::Null).unwrap();
        assert_eq!(r["comment"], "Added 3 buildings, 1 residential road", "{r}");
        assert_eq!(r["items"].as_array().unwrap().len(), 4);
        assert_eq!(r["counts"][0], 3 * 4 + 2 + 4);
    }

    fn server_data() -> DataSet {
        let xml = "<osm version='0.6'><node id='5' lat='1' lon='1' version='1'><tag k='amenity' v='bench'/></node></osm>";
        mapache_io::osm_xml::read(xml.as_bytes()).unwrap().0
    }

    #[test]
    fn data_only_goes_back_to_the_server_it_came_from() {
        use mapache_io::osm_auth::Server;
        let (dev, live) = (Server::dev(), Server::live());
        let mut e = Editor::new();
        e.server = dev.clone();
        e.add_downloaded(server_data(), "live", true, &live);
        let l = e.layer().unwrap();
        assert_eq!(l.server(), Some(live.web.as_str()));
        assert!(l.upload_blocker(&dev).unwrap().contains("openstreetmap.org"));
        assert!(l.upload_blocker(&live).is_none());
        let r = e.add_downloaded(server_data(), "dev", false, &dev);
        assert_eq!(r["merged"], json!(false));
        assert_eq!(e.layers().len(), 2);
        assert!(e.layer().unwrap().upload_blocker(&dev).is_none());
        let mut e = ed();
        e.server = dev.clone();
        e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0})).unwrap();
        assert!(e.layer().unwrap().upload_blocker(&dev).is_none());
        let r = e.add_downloaded(server_data(), "dev", false, &dev);
        assert_eq!(r["merged"], json!(true));
        assert_eq!(e.layer().unwrap().server(), Some(dev.web.as_str()));
        let mut e = ed();
        e.server = dev.clone();
        let r = e.add_downloaded(server_data(), "live", false, &live);
        assert_eq!((r["merged"].clone(), e.layers().len()), (json!(true), 1));
        assert_eq!(e.layer().unwrap().server(), Some(live.web.as_str()));
    }

    fn other_world(key: &str, overpass: bool) -> mapache_io::osm_auth::Server {
        use mapache_io::osm_auth::{set_servers, OverpassAt, Server, ServerInfo};
        let mut info = ServerInfo::new(key, "Fictionland", &format!("https://{key}.example.org"), key);
        info.on_earth = false;
        if overpass {
            info.overpass = OverpassAt::At(format!("https://overpass.{key}.example.org/api/interpreter"));
        }
        set_servers(&format!("test-{key}"), vec![info]);
        Server::in_table(key).unwrap()
    }

    #[test]
    fn a_file_of_another_world_doesnt_open() {
        use mapache_io::osm_auth::Server;
        let fic = other_world("fic-open", false);
        let mut e = Editor::new();
        e.server = Server::dev();
        let theirs = || {
            let mut ds = server_data();
            ds.server = Some(fic.web.clone());
            ds
        };
        let err = e.open_loaded("their.osm".into(), theirs(), Default::default(), 0).unwrap_err();
        assert!(err.contains("another map"), "{err}");
        assert!(e.layers().is_empty() && e.journal().is_empty(), "nothing opened nor journaled");
        let mut ours = server_data();
        ours.server = Some(Server::live().web);
        assert!(e.open_loaded("ours.osm".into(), ours, Default::default(), 0).is_ok());
        assert!(e.open_loaded("plain.osm".into(), server_data(), Default::default(), 0).is_ok());
        e.server = fic.clone();
        assert!(e.open_loaded("their.osm".into(), theirs(), Default::default(), 0).is_ok());
    }

    #[test]
    fn data_never_crosses_between_worlds() {
        use mapache_io::osm_auth::Server;
        let (dev, live) = (Server::dev(), Server::live());
        let fic = other_world("fic-paste", false);
        let mut e = Editor::new();
        e.add_downloaded(server_data(), "live", true, &live);
        let bench = e.layer().unwrap().ds.id_strings([Prim::Node(mapache_core::NodeIdx(0))]);
        e.run_id("selection.set", json!({ "ids": bench })).unwrap();
        e.run_id("data.copy", json!({})).unwrap();
        e.add_downloaded(server_data(), "fic", true, &fic);
        let err = e.run_id("edit.paste", json!({})).unwrap_err();
        assert!(err.contains("another map"), "{err}");
        assert_eq!(e.layer().unwrap().ds.node_count(), 1, "nothing pasted");
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("edit.paste", json!({})).unwrap();
        let l = e.layer().unwrap();
        assert_eq!(l.server(), Some(live.web.as_str()));
        assert!(l.upload_blocker(&fic).unwrap().contains("another map"));
        assert!(l.upload_blocker(&dev).is_none() && l.upload_blocker(&live).is_none());
        let mut e = ed();
        e.add_downloaded(server_data(), "fic", true, &fic);
        e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0})).unwrap();
        assert!(e.layer().unwrap().upload_blocker(&dev).unwrap().contains("another map"));
        assert!(e.layer().unwrap().upload_blocker(&fic).is_none());
    }

    #[test]
    fn queries_go_to_the_overpass_of_the_layers_world() {
        use mapache_io::osm_auth::Server;
        let mut e = Editor::new();
        e.download_server = Server::dev();
        assert_eq!(e.query_server(), Ok(Server::live()));
        let fic = other_world("fic-query", true);
        e.add_downloaded(server_data(), "fic", true, &fic);
        assert_eq!(e.query_server(), Ok(fic.clone()));
        let bare = other_world("fic-bare", false);
        e.add_downloaded(server_data(), "bare", true, &bare);
        assert!(e.query_server().unwrap_err().contains("no Overpass"));
        assert!(e.server_param(&json!({ "server": "fic-query" })).unwrap_err().contains("another map"));
        e.server = fic.clone();
        assert_eq!(e.server_param(&json!({ "server": "fic-query" })), Ok(fic));
        assert!(e.server_param(&json!({ "server": "live" })).is_err(), "nor OpenStreetMap's from there");
        assert!(e.server_param(&json!({ "server": "nowhere" })).is_err());
    }

    struct Fictional;
    impl crate::module::Module for Fictional {
        fn info(&self) -> crate::module::ModuleInfo {
            crate::module::ModuleInfo { id: "test-fictional", name: "Fictional", description: "", opt_in: true, early: false }
        }
        fn servers(&self) -> Vec<mapache_io::osm_auth::ServerInfo> {
            vec![mapache_io::osm_auth::ServerInfo::new("fic-module", "Fictionland", "https://fic-module.example.org", "fic-module")]
        }
    }

    #[test]
    fn a_modules_server_is_there_while_it_is_on() {
        use mapache_io::osm_auth::Server;
        let settings = crate::config::Settings { server: "fic-module".into(), ..Default::default() };
        let mut e = Editor::new();
        e.add_module(Box::new(Fictional), true);
        e.use_server(&settings);
        assert_eq!(e.server.key(), "fic-module");
        assert_eq!(e.download_server.key(), "fic-module");
        e.set_module_enabled("test-fictional", false).unwrap();
        e.use_server(&settings);
        assert_eq!(Server::in_table("fic-module"), None);
        assert_eq!(e.server, Server::dev());
        e.set_module_enabled("test-fictional", true).unwrap();
        e.use_server(&settings);
        assert_eq!(e.server.key(), "fic-module");
    }

    #[test]
    fn connect_node_merges_or_joins_a_way() {
        let mut e = ed();
        let a = e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0})).unwrap()["id"].as_str().unwrap().to_string();
        let way = e.run_id("draw.way", json!({"nodes": [[0.001, -0.001], [0.001, 0.001]]})).unwrap();
        let wid = way["id"].as_str().unwrap().to_string();
        let ends: Vec<String> = {
            let l = e.layer().unwrap();
            let Prim::Way(w) = e.resolve(&wid).unwrap() else { panic!() };
            l.ds.way(w).nodes.iter().map(|&n| l.ds.osm_id(Prim::Node(n)).to_string()).collect()
        };
        e.run_id("edit.connect_node", json!({"node": a, "to": wid, "between": ends, "lat": 0.001, "lon": 0.0})).unwrap();
        let Prim::Way(w) = e.resolve(&wid).unwrap() else { panic!() };
        assert_eq!(e.layer().unwrap().ds.way(w).nodes.len(), 3);
        e.run_id("edit.undo", Value::Null).unwrap();
        assert_eq!(e.layer().unwrap().ds.way(w).nodes.len(), 2);
        let b = e.run_id("draw.node", json!({"lat": 0.0005, "lon": 0.0})).unwrap()["id"].as_str().unwrap().to_string();
        e.run_id("edit.connect_node", json!({"node": b, "to": ends[0]})).unwrap();
        assert!(e.resolve(&b).is_err() || e.resolve(&ends[0]).is_err(), "one of the two is gone");
    }

    #[test]
    fn copy_and_paste_between_layers() {
        let mut e = ed();
        e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001], [0.001, 0.001]], "closed": true})).unwrap();
        e.run_id("edit.set_tags", json!({"tags": {"building": "yes"}})).unwrap();
        e.run_id("draw.node", json!({"lat": 0.002, "lon": 0.002, "tags": {"amenity": "bench"}})).unwrap();
        e.run_id("selection.query", json!({"query": "building | amenity"})).unwrap();
        e.take_events();
        let c = e.run_id("data.copy", Value::Null).unwrap();
        assert_eq!((c["nodes"].as_u64(), c["ways"].as_u64()), (Some(4), Some(1)));
        assert!(e.take_events().contains(&Event::Message("Copied: 1 way · 4 nodes".into())));
        e.run_id("selection.query", json!({"query": "building"})).unwrap();
        e.take_events();
        e.run_id("data.copy", Value::Null).unwrap();
        assert!(e.take_events().contains(&Event::Message("Copied: 1 way · 3 nodes".into())));
        e.run_id("selection.query", json!({"query": "building | amenity"})).unwrap();
        e.run_id("data.copy", Value::Null).unwrap();
        e.run_id("file.new", json!({})).unwrap();
        let r = e.run_id("edit.paste", json!({"at": [10.0, 20.0]})).unwrap();
        assert_eq!(r["pasted"], json!(5));
        let l = e.layer().unwrap();
        let ways: Vec<_> = l.ds.way_indices().filter(|&w| l.ds.is_live(Prim::Way(w))).collect();
        assert_eq!(ways.len(), 1);
        let w = ways[0];
        assert!(l.ds.way(w).is_closed() && l.ds.meta(Prim::Way(w)).is_new());
        assert_eq!(l.ds.tag(Prim::Way(w), "building"), Some("yes"));
        let c = l.ds.coord(l.ds.way(w).nodes[0]);
        assert!((c.lat() - 10.0).abs() < 0.01 && (c.lon() - 20.0).abs() < 0.01, "moved to the point");
        assert_eq!(e.selection().len(), 2, "the way and the bench");
        e.run_id("edit.undo", Value::Null).unwrap();
        assert!(!e.layer().unwrap().ds.is_live(Prim::Way(w)));
    }

    #[test]
    fn data_from_a_file_is_not_uploaded() {
        let dev = mapache_io::osm_auth::Server::dev();
        let file = |xml: &str| Layer::new("file", mapache_io::osm_xml::read(xml.as_bytes()).unwrap().0, None);
        let changed = file("<osm version='0.6'><node id='5' lat='1' lon='1' version='1' action='modify'/></osm>");
        assert!(changed.upload_blocker(&dev).unwrap().contains("file"));
        let uses = file("<osm version='0.6'><node id='5' lat='1' lon='1' version='1'/><node id='-1' lat='2' lon='2'/><way id='-2'><nd ref='5'/><nd ref='-1'/></way></osm>");
        assert!(uses.upload_blocker(&dev).unwrap().contains("file"));
        let apart = file("<osm version='0.6'><node id='5' lat='1' lon='1' version='1'/><node id='-1' lat='2' lon='2'><tag k='amenity' v='bench'/></node></osm>");
        assert!(apart.upload_blocker(&dev).is_none());
        let mut e = Editor::new();
        e.add_layer(changed);
        e.layer_mut().unwrap().ds.upload_never = true;
        assert!(e.layer().unwrap().upload_blocker(&mapache_io::osm_auth::Server::dev()).unwrap().contains("never"));
    }

    #[test]
    fn a_servers_token_goes_to_that_server_only() {
        let mut e = Editor::new();
        let account = |server: &str, user: &str, token: &str, default| crate::Account { server: server.into(), uid: 0, user: user.into(), token: token.into(), permissions: Vec::new(), default };
        let (dev, other) = (mapache_io::osm_auth::Server::dev(), crate::server_by_web("https://osm.example"));
        e.accounts = vec![account(&dev.web, "ana", "a", false), account(&dev.web, "bo", "b", true)];
        assert_eq!(e.token_on(&dev).as_deref(), Some("b"), "the default one");
        assert_eq!(e.token_on(&other), None);
        e.accounts[1].token.clear();
        assert_eq!(e.token_on(&dev), None, "the default signed out: nobody stands for it");
    }

    #[test]
    fn upload_needs_an_account_and_a_comment() {
        let mut e = ed();
        e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0, "tags": {"amenity": "bench"}})).unwrap();
        assert!(e.run_id("osm.upload", json!({"comment": " "})).unwrap_err().contains("comment"));
        assert!(e.run_id("osm.upload", json!({"comment": "Added a bench"})).unwrap_err().contains("sign in"));
        assert!(e.journal().iter().all(|c| c.action != "osm.upload"));
    }

    #[test]
    fn every_param_has_a_type() {
        let e = ed();
        let untyped: Vec<String> = e.actions().iter().flat_map(|a| a.params.iter().filter(|p| p.schema.is_none() && p.name != "…").map(move |p| format!("{}.{}", a.id, p.name))).collect();
        assert!(untyped.is_empty(), "add them to param_schema: {untyped:?}");
        let s = e.actions().into_iter().find(|a| a.id == "draw.node").unwrap().input_schema();
        assert_eq!(s["properties"]["lat"]["type"], "number");
        assert_eq!(s["required"], json!(["lat", "lon"]));
        let t = e.actions().into_iter().find(|a| a.id == "tool.simplify_way").unwrap();
        assert!(t.params.iter().all(|p| p.schema.is_some()), "tools' from their kinds");
    }

    #[test]
    fn actions_say_what_they_reach() {
        let e = ed();
        let acc = |id: &str| e.actions().into_iter().find(|a| a.id == id).map(|a| a.access).unwrap();
        assert_eq!(acc("osm.upload"), ["network", "upload"]);
        assert_eq!(acc("file.save"), ["files"]);
        assert!(acc("edit.set_tags").is_empty());
        assert!(acc("tag.replace").is_empty());
        for a in e.actions() {
            if a.id.starts_with("osm.") {
                assert!(a.access.iter().any(|x| x == "network"), "{}", a.id);
            }
        }
    }

    #[test]
    fn find_and_replace_macros_and_agents_are_automatic() {
        let mut e = ed();
        for lon in [0.0, 0.001] {
            e.run_id("draw.node", json!({"lat": 0.0, "lon": lon, "tags": {"name": "C/ Mayor"}})).unwrap();
        }
        let marked = |e: &Editor| e.layer().unwrap().history.touched_automatically().len();
        assert_eq!(marked(&e), 0);
        e.run_id("tag.replace", json!({"all": true, "key": "name", "find": "^C/\\s*", "replace": "Calle "})).unwrap();
        assert_eq!(marked(&e), 2, "Find and replace");
        e.run_id("edit.undo", Value::Null).unwrap();
        let tag = json!([{"action": "edit.set_tags", "params": {"ids": e.run_id("data.query", json!({"query": "name"})).unwrap()["ids"], "tags": {"x": "1"}}}]);
        e.run_id("edit.batch", json!({"calls": tag})).unwrap();
        assert_eq!(marked(&e), 0);
        e.run_id("edit.batch", json!({"calls": tag, "mechanical": true})).unwrap();
        assert_eq!(marked(&e), 0, "nothing changed: no step to mark");
        e.run_id("edit.undo", Value::Null).unwrap();
        e.run_id("edit.batch", json!({"calls": tag, "mechanical": true})).unwrap();
        assert_eq!(marked(&e), 2, "a macro");
        let call = ActionCall::new("draw.node", json!({"lat": 0.0, "lon": 0.002, "tags": {"amenity": "bench"}}));
        e.run_as(&call, &crate::grants::Grants::NONE, "bot").unwrap();
        assert_eq!(marked(&e), 3, "an agent");
    }

    #[test]
    fn a_batch_is_one_undo_step_and_all_or_nothing() {
        let mut e = ed();
        for lon in [0.0, 0.001, 0.002] {
            e.run_id("draw.node", json!({"lat": 0.0, "lon": lon, "tags": {"amenity": "bench"}})).unwrap();
        }
        let found = e.run_id("data.query", json!({"query": "amenity=bench"})).unwrap();
        assert_eq!(found["count"], 3);
        let ids: Vec<String> = found["ids"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        let before = e.layer().unwrap().history.len_done();
        let changes: serde_json::Map<String, Value> = ids.iter().enumerate().map(|(i, id)| (id.clone(), json!({"name": format!("Bench {i}")}))).collect();
        e.run_id("edit.batch", json!({"name": "Benches", "calls": [
            {"action": "edit.set_tags_each", "params": {"changes": changes}},
            {"action": "edit.set_tags", "params": {"ids": ids, "tags": {"backrest": "yes"}}},
        ]})).unwrap();
        assert_eq!(e.layer().unwrap().history.len_done(), before + 1);
        assert_eq!(e.run_id("data.query", json!({"query": "backrest=yes name~Bench"})).unwrap()["count"], 3);
        e.run_id("edit.undo", Value::Null).unwrap();
        assert_eq!(e.run_id("data.query", json!({"query": "backrest=yes"})).unwrap()["count"], 0);
        let err = e.run_id("edit.batch", json!({"calls": [
            {"action": "edit.set_tags", "params": {"ids": [ids[0]], "tags": {"x": "1"}}},
            {"action": "edit.set_tags", "params": {"ids": ["n999999"], "tags": {"x": "1"}}},
        ]}));
        assert!(err.is_err());
        assert_eq!(e.run_id("data.query", json!({"query": "x=1"})).unwrap()["count"], 0);
        assert!(!e.layer().unwrap().history.can_redo(), "nothing half-done to redo");
        assert!(e.selection().len() <= 1);
    }

    #[test]
    fn a_failed_batch_puts_the_layers_back() {
        let mut e = ed();
        e.run_id("file.new", json!({ "name": "B" })).unwrap();
        e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0, "tags": {"amenity": "bench"}})).unwrap();
        e.run_id("layer.activate", json!({ "index": 0 })).unwrap();
        let names = |e: &Editor| e.layers().iter().map(|l| l.name.clone()).collect::<Vec<_>>();
        let before = names(&e);
        let err = e.run_id("edit.batch", json!({"calls": [
            {"action": "layer.rename", "params": {"index": 0, "name": "Renamed"}},
            {"action": "layer.close", "params": {"index": 1}},
            {"action": "file.new", "params": {"name": "New"}},
            {"action": "draw.node", "params": {"lat": 0.0, "lon": 0.0}},
            {"action": "layer.close", "params": {"index": 0}},
            {"action": "edit.set_tags", "params": {"ids": ["n999999"], "tags": {"x": "1"}}},
        ]}));
        assert!(err.unwrap_err().contains("nothing of the batch was kept"));
        assert_eq!(names(&e), before);
        assert_eq!(e.layer().unwrap().name, before[0], "the active layer too");
        e.run_id("layer.activate", json!({ "index": 1 })).unwrap();
        assert_eq!(e.run_id("data.query", json!({"query": "amenity=bench"})).unwrap()["count"], 1, "a closed layer back with its data");
        assert!(e.run_id("edit.batch", json!({"calls": [{"action": "layer.merge", "params": {"from": 1, "into": 0}}]})).is_err());
        assert_eq!(e.layers().len(), 2);
        e.run_id("edit.batch", json!({"calls": [{"action": "layer.close", "params": {"index": 0}}]})).unwrap();
        assert_eq!(names(&e), [before[1].clone()]);
    }

    #[test]
    fn selections_merged_through_a_set() {
        let n = |i: u32| Prim::Node(mapache_core::NodeIdx(i));
        assert_eq!(merged_selection(vec![n(1), n(2)], [n(2), n(3), n(3)], false), [n(1), n(2), n(3)], "added, each once, in order");
        assert_eq!(merged_selection(vec![n(1), n(2), n(3)], [n(2), n(4)], true), [n(1), n(3), n(4)], "toggled");
        assert_eq!(merged_selection(vec![n(1)], [n(5), n(5)], true), [n(1)], "toggled twice: as it was");
        assert_eq!(merged_selection(Vec::new(), [n(2), n(1), n(2)], false), [n(2), n(1)]);
    }

    #[test]
    fn the_selection_version_follows_the_selection() {
        let mut e = ed();
        e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0})).unwrap();
        let v = |e: &Editor| e.layer().unwrap().selection_version();
        let (one, before) = (e.selection().to_vec(), v(&e));
        e.set_selection(one.clone());
        assert_eq!(v(&e), before, "the same selection");
        e.set_selection(Vec::new());
        assert_ne!(v(&e), before);
        e.set_selection(one);
        let selected = v(&e);
        e.run_id("tool.delete", Value::Null).unwrap();
        assert!(e.selection().is_empty());
        assert_ne!(v(&e), selected, "what was deleted leaves it");
    }

    #[test]
    fn filters_hide_and_deselect() {
        let mut e = ed();
        e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001], [0.001, 0.001], [0.001, 0.0]], "closed": true, "tags": {"building": "yes"}})).unwrap();
        assert_eq!(e.selection().len(), 1);
        e.run_id("filter.add", json!({"query": "building"})).unwrap();
        assert!(e.selection().is_empty(), "a hidden building can't stay selected");
        e.run_id("filter.set", json!({"index": 0})).unwrap();
        assert_eq!(e.run_id("filter.list", Value::Null).unwrap()[0]["enabled"], false);
        assert!(e.run_id("filter.add", json!({"query": "a |"})).is_err());
        assert!(e.run_id("filter.toggle", Value::Null).is_err(), "nothing set: nothing to turn off");
        assert!(!e.view.filters.off);
        e.run_id("filter.set", json!({"index": 0})).unwrap();
        assert_eq!(e.run_id("filter.toggle", Value::Null).unwrap()["on"], false);
        assert!(e.view.filters.off && e.view.filters.filters.len() == 1, "kept while off");
        assert_eq!(e.run_id("filter.toggle", json!({"on": true})).unwrap()["on"], true);
        e.run_id("filter.toggle", Value::Null).unwrap();
        e.run_id("filter.add", json!({"query": "shop"})).unwrap();
        assert!(!e.view.filters.off, "a filter added turns them on");
        assert!(e.run_id("map.style", json!({"style": "light"})).is_ok());
        assert!(e.run_id("map.style", json!({"style": "/nope.mapcss"})).is_err());
    }

    #[test]
    fn deleted_on_the_server_leaves_its_local_parents() {
        use mapache_core::{flags, LatLon, Member, Meta, Prim, Tags};
        let mut ds = mapache_core::DataSet::new();
        let v1 = |id| Meta { id, version: 1, ..Default::default() };
        let ns: Vec<_> = (1..=3).map(|i| ds.load_node(v1(i), Tags::default(), LatLon::from_degrees(1.0, 1.0 + i as f64 * 0.001))).collect();
        let w = ds.load_way(v1(10), Tags::default(), ns.clone());
        let r = ds.load_relation(v1(20), Tags::default(), vec![Member { prim: Prim::Node(ns[1]), role: mapache_core::Sym::EMPTY }, Member { prim: Prim::Way(w), role: mapache_core::Sym::EMPTY }]);
        ds.finish_load();
        let mut e = Editor::new();
        e.add_layer(crate::Layer::new("t", ds, None));
        e.run_id("edit.set_tags", json!({"ids": ["n2"], "tags": {"highway": "crossing"}})).unwrap();
        let server = |ver: u32, gone: bool| {
            let mut s = mapache_core::DataSet::new();
            let meta = Meta { id: 2, version: ver, flags: if gone { flags::DELETED } else { 0 }, ..Default::default() };
            let at = if gone { LatLon::from_degrees(0.0, 0.0) } else { LatLon::from_degrees(1.0, 1.002) };
            s.load_node(meta, Tags::default(), at);
            s.finish_load();
            s
        };
        let (merged, open) = e.load_conflicts(mapache_io::conflicts::Fetched { current: server(2, true), base: server(1, false) });
        assert_eq!((merged, open), (0, 1));
        e.run_id("conflict.choose", json!({"index": 0, "side": "theirs"})).unwrap();
        e.run_id("conflict.apply", Value::Null).unwrap();
        let l = e.layer().unwrap();
        let n2 = Prim::Node(ns[1]);
        assert!(l.ds.meta(n2).is_deleted() && !l.ds.meta(n2).is_modified(), "deleted as on the server, nothing to upload");
        assert_eq!(l.ds.coord(ns[1]), LatLon::from_degrees(1.0, 1.002), "not moved to 0, 0");
        assert_eq!(l.ds.way(w).nodes, [ns[0], ns[2]]);
        assert_eq!(l.ds.relation(r).members.iter().map(|m| m.prim).collect::<Vec<_>>(), [Prim::Way(w)]);
        assert!(l.ds.changes().deleted.is_empty());
        e.run_id("edit.undo", Value::Null).unwrap();
        let l = e.layer().unwrap();
        assert_eq!(l.ds.way(w).nodes, ns);
        assert_eq!(l.ds.relation(r).members.len(), 2);
        assert!(!l.ds.meta(n2).is_deleted());
    }

    #[test]
    fn conflicts_merge_and_choose() {
        use mapache_core::{LatLon, Meta, Prim};
        let mut ds = mapache_core::DataSet::new();
        let t = ds.make_tags([("amenity", "bench"), ("name", "Old")]);
        let n = ds.load_node(Meta { id: 5, version: 1, ..Default::default() }, t, LatLon::from_degrees(1.0, 1.0));
        ds.finish_load();
        let mut e = Editor::new();
        e.add_layer(crate::Layer::new("t", ds, None));
        e.run_id("edit.set_tags", json!({"ids": ["n5"], "tags": {"backrest": "yes", "name": "Mine"}})).unwrap();
        let server = |ver: u32, name: &str| {
            let mut s = mapache_core::DataSet::new();
            let t = s.make_tags([("amenity", "bench"), ("name", name)]);
            s.load_node(Meta { id: 5, version: ver, ..Default::default() }, t, LatLon::from_degrees(1.0, 1.0));
            s.finish_load();
            s
        };
        let (merged, open) = e.load_conflicts(mapache_io::conflicts::Fetched { current: server(2, "Theirs"), base: server(1, "Old") });
        assert_eq!((merged, open), (0, 1));
        assert_eq!(e.conflicts[0].clashes.len(), 1, "only the name clashes; backrest merges");
        let err = e.run_id("osm.upload", json!({"comment": "A bench"})).unwrap_err();
        assert!(err.contains("conflicts"), "no upload while conflicts wait: {err}");
        e.run_id("conflict.choose", json!({"index": 0, "side": "theirs"})).unwrap();
        assert_eq!(e.run_id("conflict.apply", Value::Null).unwrap()["applied"], 1);
        let l = e.layer().unwrap();
        assert_eq!(l.ds.tag(Prim::Node(n), "name"), Some("Theirs"));
        assert_eq!(l.ds.tag(Prim::Node(n), "backrest"), Some("yes"));
        assert_eq!(l.ds.meta(Prim::Node(n)).version, 2);
        assert!(l.ds.meta(Prim::Node(n)).is_modified(), "backrest still to upload");
        e.run_id("edit.undo", Value::Null).unwrap();
        let l = e.layer().unwrap();
        assert_eq!(l.ds.tag(Prim::Node(n), "name"), Some("Mine"));
        assert_eq!(l.ds.meta(Prim::Node(n)).version, 1);
        assert!(l.ds.meta(Prim::Node(n)).is_modified());
        e.run_id("edit.redo", Value::Null).unwrap();
        let l = e.layer().unwrap();
        assert_eq!((l.ds.tag(Prim::Node(n), "name"), l.ds.meta(Prim::Node(n)).version), (Some("Theirs"), 2));
    }

    #[test]
    fn relation_members() {
        let mut e = ed();
        e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0, "tags": {"highway": "bus_stop"}})).unwrap();
        e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001]], "tags": {"highway": "residential"}})).unwrap();
        e.run_id("selection.query", json!({"query": "highway"})).unwrap();
        e.run_id("tool.create_relation", Value::Null).unwrap();
        let rel = e.osm_id(e.selection()[0]).unwrap().to_string();
        e.run_id("edit.set_tags", json!({"tags": {"type": "route", "route": "bus"}})).unwrap();
        e.run_id("relation.set_role", json!({"relation": rel, "index": 0, "role": "stop"})).unwrap();
        e.run_id("relation.move_member", json!({"relation": rel, "from": 0, "to": 1})).unwrap();
        let got = e.run_id("data.get", json!({"ids": [rel]})).unwrap();
        let members = got[0]["members"].as_array().unwrap();
        assert_eq!(members.len(), 2);
        assert_eq!(members[1]["role"], "stop");
        e.run_id("relation.remove_member", json!({"relation": rel, "index": 0})).unwrap();
        let got = e.run_id("data.get", json!({"ids": [rel]})).unwrap();
        assert_eq!(got[0]["members"].as_array().unwrap().len(), 1);
        assert!(e.run_id("relation.add_member", json!({"relation": rel, "ids": [rel]})).is_err());
        let members = |e: &mut Editor| e.run_id("data.get", json!({"ids": [rel]})).unwrap()[0]["members"].as_array().unwrap().iter().map(|m| m["id"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let first = members(&mut e)[0].clone();
        let road = |e: &mut Editor, nodes: Value| {
            e.run_id("draw.way", json!({ "nodes": nodes, "tags": {"highway": "residential"} })).unwrap();
            e.osm_id(e.selection()[0]).unwrap().to_string()
        };
        let a = road(&mut e, json!([[0.0, 0.002], [0.0, 0.003]]));
        let a_end = e.run_id("data.get", json!({"ids": [a]})).unwrap()[0]["nodes"][1].as_str().unwrap().to_string();
        e.run_id("relation.add_member", json!({"relation": rel, "ids": [a]})).unwrap();
        e.run_id("draw.node", json!({"lat": 0.001, "lon": 0.003})).unwrap();
        let post = e.osm_id(e.selection()[0]).unwrap().to_string();
        e.run_id("relation.add_member", json!({"relation": rel, "ids": [post], "role": "guidepost"})).unwrap();
        let b = road(&mut e, json!([a_end, [0.0, 0.004]]));
        e.run_id("relation.add_member", json!({"relation": rel, "ids": [b], "connect": true})).unwrap();
        assert_eq!(members(&mut e), [first.as_str(), a.as_str(), b.as_str(), post.as_str()]);
        e.run_id("relation.shift_members", json!({"relation": rel, "indices": [2, 3], "by": -1})).unwrap();
        assert_eq!(members(&mut e), [first.as_str(), b.as_str(), post.as_str(), a.as_str()]);
        assert!(e.run_id("relation.shift_members", json!({"relation": rel, "indices": [0], "by": -1})).is_err(), "at the top already");
        e.run_id("relation.reverse_members", json!({"relation": rel})).unwrap();
        assert_eq!(members(&mut e), [first.as_str(), a.as_str(), post.as_str(), b.as_str()]);
        e.run_id("relation.set_roles", json!({"relation": rel, "indices": [1, 3], "role": "forward"})).unwrap();
        let roles: Vec<String> = e.run_id("data.get", json!({"ids": [rel]})).unwrap()[0]["members"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap().to_string()).collect();
        assert_eq!(roles, ["stop", "forward", "guidepost", "forward"]);
        e.run_id("edit.undo", Value::Null).unwrap();
        e.run_id("edit.undo", Value::Null).unwrap();
        assert_eq!(members(&mut e), [first.as_str(), b.as_str(), post.as_str(), a.as_str()]);
        let toggle = |e: &mut Editor, t: &str, index: Option<usize>| e.run_id("relation.toggle_member", json!({"relation": rel, "target": t, "index": index})).unwrap();
        toggle(&mut e, &b, None);
        assert_eq!(members(&mut e), [first.as_str(), post.as_str(), a.as_str()]);
        toggle(&mut e, &b, Some(1));
        assert_eq!(members(&mut e), [first.as_str(), b.as_str(), post.as_str(), a.as_str()]);
        toggle(&mut e, &b, None);
        e.run_id("relation.move_member", json!({"relation": rel, "from": 2, "to": 1})).unwrap();
        toggle(&mut e, &b, None);
        assert_eq!(members(&mut e), [first.as_str(), a.as_str(), b.as_str(), post.as_str()], "after the way it goes on from");
        assert!(e.run_id("relation.toggle_member", json!({"relation": rel, "target": rel})).is_err());
        e.run_id("relation.add_member", json!({"relation": rel, "ids": [a, post, a], "roles": ["forward", "guidepost", "backward"], "index": 1})).unwrap();
        let got = e.run_id("data.get", json!({"ids": [rel]})).unwrap();
        let pairs: Vec<(String, String)> = got[0]["members"].as_array().unwrap().iter().map(|m| (m["id"].as_str().unwrap().to_string(), m["role"].as_str().unwrap().to_string())).collect();
        assert_eq!(pairs[1..4], [(a.clone(), "forward".to_string()), (post.clone(), "guidepost".to_string()), (a.clone(), "backward".to_string())]);
        e.run_id("edit.undo", Value::Null).unwrap();
        assert_eq!(members(&mut e), [first.as_str(), a.as_str(), b.as_str(), post.as_str()]);
        assert!(e.run_id("relation.add_member", json!({"relation": rel, "ids": [a], "roles": ["x", "y"]})).is_err(), "a role for each");
    }

    #[test]
    fn merge_into_says_what_changes_first() {
        let mut e = ed();
        let id = |e: &Editor| e.osm_id(e.selection()[0]).unwrap().to_string();
        let node = |e: &mut Editor, lon: f64, tags: Value| {
            e.run_id("draw.node", json!({"lat": 0.0005, "lon": lon, "tags": tags})).unwrap();
            id(e)
        };
        let way = |e: &mut Editor, nodes: Value, tags: Value| {
            e.run_id("draw.way", json!({"nodes": nodes, "tags": tags})).unwrap();
            id(e)
        };
        let merge = |e: &mut Editor, from: &str, into: &str, force: bool| e.run_id("edit.merge_into", json!({"ids": [from], "target": into, "force": force}));
        let shelter = node(&mut e, 0.0005, json!({"amenity": "shelter"}));
        e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001], [0.001, 0.001], [0.001, 0.0]], "closed": true})).unwrap();
        let outline = id(&e);
        merge(&mut e, &shelter, &outline, false).unwrap();
        assert_eq!(e.selection().len(), 1);
        assert_eq!(id(&e), outline);
        assert!(e.run_id("data.get", json!({"ids": [shelter]})).is_err(), "the point is gone");
        let named = node(&mut e, 0.0005, json!({"amenity": "shelter", "name": "Alto"}));
        e.run_id("edit.set_tags", json!({"ids": [outline], "tags": {"name": "Collado"}})).unwrap();
        let err = merge(&mut e, &named, &outline, false).unwrap_err();
        assert!(err.contains("name: Collado → Alto"), "{err}");
        merge(&mut e, &named, &outline, true).unwrap();
        let path = way(&mut e, json!([[0.003, 0.0], [0.003, 0.001]]), json!({"highway": "footway"}));
        let bench = node(&mut e, 0.002, json!({"amenity": "bench"}));
        assert!(merge(&mut e, &bench, &path, false).unwrap_err().contains("type:"));
        way(&mut e, json!([[0.005, 0.0], [0.007, 0.0]]), json!({"highway": "residential"}));
        let line = way(&mut e, json!([[0.006, -0.001], [0.006, 0.001]]), json!({}));
        let road = node(&mut e, 0.003, json!({"highway": "residential"}));
        let err = merge(&mut e, &road, &line, false).unwrap_err();
        assert!(err.contains("new issue"), "{err}");
        assert!(e.run_id("data.get", json!({"ids": [line]})).unwrap()[0]["tags"].as_object().is_some_and(|t| t.is_empty()));
    }

    #[test]
    fn missing_relation_members() {
        use mapache_core::{Member, Meta, Tags};
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node_ref(2);
        let w = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, Tags::default(), vec![a, b]);
        let role = ds.intern("outer");
        ds.load_relation(Meta { id: 5, version: 1, ..Default::default() }, Tags::default(), vec![Member { prim: Prim::Way(w), role }]);
        ds.finish_load();
        let mut e = Editor::new();
        e.open_loaded(PathBuf::from("x.osm"), ds, Default::default(), 0).unwrap();
        assert_eq!(e.check("relation.download_members").unwrap_err(), "Select a relation first");
        e.run_id("selection.set", json!({"ids": ["r5"]})).unwrap();
        let (rels, missing, _) = e.missing_members(&Value::Null).unwrap();
        assert_eq!((rels[0].to_string(), missing[0].to_string()), ("r5".into(), "w10".into()));

        let mut got = DataSet::new();
        let a2 = got.load_node(Meta { id: 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b2 = got.load_node(Meta { id: 2, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.001));
        got.load_way(Meta { id: 10, version: 1, ..Default::default() }, Tags::default(), vec![a2, b2]);
        got.finish_load();
        let v = e.add_members(&rels, got, 0);
        assert_eq!((v["downloaded"].as_u64(), v["still_missing"].as_u64()), (Some(1), Some(0)));
        assert!(e.layer().unwrap().ds.node(b).meta.is_live());
        assert_eq!(e.check("relation.download_members").unwrap_err(), "All members are already downloaded");
    }

    #[test]
    fn update_selection_brings_newer_versions_and_drops_deleted_ones() {
        use mapache_core::{Meta, Tags};
        let m = |id, version| Meta { id, version, ..Default::default() };
        let mut ds = DataSet::new();
        ds.load_node(m(1, 1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        ds.load_node(m(2, 1), Tags::default(), LatLon::from_degrees(0.0, 0.001));
        ds.load_node(m(3, 1), Tags::default(), LatLon::from_degrees(0.0, 0.002));
        ds.finish_load();
        let mut e = Editor::new();
        e.open_loaded(PathBuf::from("x.osm"), ds, Default::default(), 0).unwrap();
        assert_eq!(e.check("osm.update").unwrap_err(), "Select something first");
        e.run_id("selection.set", json!({"ids": ["n1", "n2", "n3"]})).unwrap();
        assert!(e.check("osm.update").unwrap_err().contains("from a file"));
        e.layer_mut().unwrap().ds.server = Some(mapache_io::osm_auth::Server::dev().web);
        assert_eq!(e.server_objects(&Value::Null).unwrap().len(), 3);
        e.run_id("edit.set_coords", json!({"coords": {"n3": [0.0, 0.003]}})).unwrap();
        let mut fresh = DataSet::new();
        fresh.load_node(m(1, 2), Tags::default(), LatLon::from_degrees(0.5, 0.0));
        fresh.finish_load();
        let v = e.apply_update(fresh, &["n2".parse().unwrap()]);
        assert_eq!((v["updated"].as_u64(), v["deleted"].as_u64()), (Some(1), Some(1)), "{v}");
        let l = e.layer().unwrap();
        assert_eq!(l.ds.node(l.ds.find_node(1).unwrap()).meta.version(), 2);
        assert!(!l.ds.is_live(Prim::Node(l.ds.find_node(2).unwrap())));
        assert_eq!(l.selection.len(), 2, "the deleted node leaves the selection");
        assert_eq!(l.ds.changes().modified.len(), 1, "the edit is kept, nothing new to upload");
    }

    #[test]
    fn lasso_selects_inside_and_layers_merge() {
        use mapache_core::{Meta, Tags};
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let mut ds = DataSet::new();
        let a = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Tags::default(), LatLon::from_degrees(0.0, 0.001));
        ds.load_way(m(10), Tags::default(), vec![a, b]);
        ds.load_node(m(3), Tags::default(), LatLon::from_degrees(0.01, 0.01));
        ds.finish_load();
        let mut e = Editor::new();
        e.open_loaded(PathBuf::from("a.osm"), ds, Default::default(), 0).unwrap();
        let v = e.run_id("selection.polygon", json!({"polygon": [[-0.001, -0.001], [-0.001, 0.003], [0.002, 0.001]]})).unwrap();
        assert_eq!(v["count"], 1);
        assert_eq!(e.selection(), [Prim::Way(e.layer().unwrap().ds.find_way(10).unwrap())]);
        let v = e.run_id("selection.polygon", json!({"polygon": [[0.009, 0.009], [0.009, 0.011], [0.011, 0.011], [0.011, 0.009]], "add": true})).unwrap();
        assert_eq!(v["count"], 2);
        let v = e.run_id("selection.box", json!({"bbox": [-0.001, -0.001, 0.0005, 0.002]})).unwrap();
        assert_eq!(v["count"], 1);
        assert_eq!(e.selection(), [Prim::Way(e.layer().unwrap().ds.find_way(10).unwrap())]);
        assert_eq!(e.run_id("selection.box", json!({"bbox": [0.009, 0.009, 0.011, 0.011], "add": true})).unwrap()["count"], 2);
        assert_eq!(e.run_id("selection.box", json!({"bbox": [-0.001, -0.001, 0.0005, 0.0005]})).unwrap()["count"], 0, "a way partly in isn't taken");
        let last = e.journal().last().unwrap();
        assert_eq!((last.action.as_str(), &last.params), ("selection.box", &json!({"bbox": [-0.001, -0.001, 0.0005, 0.0005]})));

        assert_eq!(e.check("layer.merge").unwrap_err(), "There is only one layer");
        e.run_id("file.new", json!({"name": "drawn"})).unwrap();
        e.run_id("draw.node", json!({"lat": 0.5, "lon": 0.5})).unwrap();
        assert!(e.run_id("layer.merge", json!({"from": 1, "into": 1})).is_err());
        let v = e.run_id("layer.merge", json!({"from": 1, "into": 0})).unwrap();
        assert_eq!(v["added"], 1);
        assert_eq!(e.layers().len(), 1);
        let l = e.layer().unwrap();
        assert_eq!(l.ds.changes().created.len(), 1, "the drawn point comes as a new object");
        assert!(l.is_dirty(), "something to save");
    }

    #[test]
    fn a_failed_action_is_an_error_event() {
        let mut e = Editor::new();
        e.take_events();
        let err = e.run_id("layer.close", Value::Null).unwrap_err();
        assert_eq!(e.take_events(), vec![Event::Error(err)], "an error, not a message");
    }

    #[test]
    fn unsaved_edits_are_what_closing_would_lose() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        let l = e.layer().unwrap();
        assert!(l.is_dirty() && !l.has_unsaved_edits(), "a new layer with nothing drawn: no file, nothing to lose");
        e.run_id("draw.node", json!({"lat": 0.5, "lon": 0.5})).unwrap();
        assert!(e.layer().unwrap().has_unsaved_edits());
        e.run_id("edit.undo", Value::Null).unwrap();
        assert!(!e.layer().unwrap().has_unsaved_edits(), "undone: nothing left");
        assert!(e.run_id("session.reset", Value::Null).is_ok());
    }

    #[test]
    fn notes_and_changesets_are_actions_of_servers() {
        let mut e = Editor::new();
        for id in ["note.list", "note.create", "note.comment", "note.close", "note.reopen", "changeset.close", "changeset.comment"] {
            assert!(e.detached(id, &json!({})).is_some(), "{id}");
            let spec = e.actions().into_iter().find(|a| a.id == id).unwrap_or_else(|| panic!("{id} listed"));
            assert!(spec.access.iter().any(|a| a == "network"), "{id} reaches the network");
            assert_eq!(spec.access.iter().any(|a| a == "upload"), id != "note.list", "{id}: writes to OSM are uploads");
        }
        for id in ["note.create", "note.comment", "note.close", "changeset.close"] {
            let err = e.run_id(id, json!({ "id": 1, "lat": 0.0, "lon": 0.0, "text": "x" })).unwrap_err();
            assert!(err.contains("sign in"), "{id}: {err}");
        }
        assert!(e.run_id("note.list", json!({})).unwrap_err().contains("bbox"));
    }

    #[test]
    fn merged_layers_keep_their_objects_server() {
        use mapache_core::Meta;
        let layer = |id: i64, server: Option<&str>| {
            let mut ds = DataSet::new();
            ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
            ds.finish_load();
            ds.server = server.map(str::to_string);
            ds
        };
        let dev = mapache_io::osm_auth::Server::dev().web;
        let mut e = Editor::new();
        e.open_loaded(PathBuf::from("a.osm"), layer(1, None), Default::default(), 0).unwrap();
        e.open_loaded(PathBuf::from("b.osm"), layer(2, Some(&dev)), Default::default(), 0).unwrap();
        let err = e.run_id("layer.merge", json!({"from": 1, "into": 0})).unwrap_err();
        assert!(err.contains("doesn't say its server"), "{err}");
        assert!(e.run_id("layer.merge", json!({"from": 0, "into": 1})).is_err(), "nor the other way");
        let mut e = Editor::new();
        let mut drawn = DataSet::new();
        drawn.server = Some(mapache_io::osm_auth::Server::live().web);
        e.open_loaded(PathBuf::from("drawn.osm"), drawn, Default::default(), 0).unwrap();
        e.open_loaded(PathBuf::from("b.osm"), layer(2, Some(&dev)), Default::default(), 0).unwrap();
        e.run_id("layer.merge", json!({"from": 1, "into": 0})).unwrap();
        assert_eq!(e.layer().unwrap().server(), Some(dev.as_str()));
        let mut e = Editor::new();
        e.open_loaded(PathBuf::from("a.osm"), layer(1, None), Default::default(), 0).unwrap();
        e.open_loaded(PathBuf::from("c.osm"), layer(3, None), Default::default(), 0).unwrap();
        e.run_id("layer.merge", json!({"from": 1, "into": 0})).unwrap();
        assert_eq!(e.layer().unwrap().server(), None);
    }

    #[test]
    fn downloads_are_named_after_the_place() {
        use mapache_core::{BBox, Meta};
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let area = BBox::from_degrees(19.44, -99.17, 19.46, -99.15);
        let mut ds = DataSet::new();
        let t = ds.make_tags([("addr:city", "Ciudad de México")]);
        ds.load_node(m(1), t, LatLon::from_degrees(19.45, -99.16));
        ds.finish_load();
        assert_eq!(crate::download_name(&ds, &area), "Ciudad de México", "from the addresses");
        let far = ds.make_tags([("place", "suburb"), ("name", "Lejos")]);
        let near = ds.make_tags([("place", "neighbourhood"), ("name", "Santa María la Ribera")]);
        ds.load_node(m(2), far, LatLon::from_degrees(19.441, -99.169));
        ds.load_node(m(3), near, LatLon::from_degrees(19.451, -99.161));
        ds.finish_load();
        assert_eq!(crate::download_name(&ds, &area), "Santa María la Ribera", "the place nearest the middle");
        assert!(crate::download_name(&DataSet::new(), &area).starts_with("Download 19.45"));
    }

    #[test]
    fn issues_can_be_ignored_one_or_by_kind() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001]]})).unwrap();
        e.run_id("draw.way", json!({"nodes": [[0.01, 0.0], [0.01, 0.001]]})).unwrap();
        let found = e.validate(mapache_validator::Scope::Changes).to_vec();
        let i = found.iter().position(|x| x.severity != mapache_validator::Severity::Error).expect("a warning");
        let kind = (found[i].code, found[i].message.clone());
        let like = |e: &Editor| e.issues().iter().filter(|x| (x.code, x.message.clone()) == kind).count();
        let before = like(&e);
        assert!(before >= 2, "{found:?}");
        e.run_id("issue.ignore", json!({"index": i})).unwrap();
        e.validate(mapache_validator::Scope::Changes);
        assert_eq!((like(&e), e.ignored_hidden), (before - 1, 1));
        let j = e.issues().iter().position(|x| (x.code, x.message.clone()) == kind).unwrap();
        e.run_id("issue.ignore", json!({"index": j, "all": true})).unwrap();
        e.validate(mapache_validator::Scope::Changes);
        assert_eq!(like(&e), 0);
        e.run_id("issue.unignore", json!({})).unwrap();
        e.validate(mapache_validator::Scope::Changes);
        assert_eq!(like(&e), before);
    }

    #[test]
    fn one_objects_issues_follow_its_edits() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001]]})).unwrap();
        let p = e.selection()[0];
        let codes = |e: &Editor| e.object_issues(p).iter().map(|i| i.code).collect::<Vec<_>>();
        assert!(codes(&e).contains(&"untagged_way"), "{:?}", codes(&e));
        let found = e.validate(mapache_validator::Scope::Changes).to_vec();
        let i = found.iter().position(|x| x.code == "untagged_way").unwrap();
        e.run_id("issue.ignore", json!({"index": i})).unwrap();
        assert!(!codes(&e).contains(&"untagged_way"));
        e.run_id("issue.unignore", json!({})).unwrap();
        assert!(codes(&e).contains(&"untagged_way"));
        e.run_id("edit.set_tags", json!({"tags": {"highway": "residential"}})).unwrap();
        assert!(!codes(&e).contains(&"untagged_way"));
    }

    #[test]
    fn a_file_with_ids_too_low_opens_renumbered() {
        let dir = std::env::temp_dir().join(format!("mapache-low-ids-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("low.osm");
        let min = i64::MIN;
        std::fs::write(&path, format!("<osm version='0.6'><node id='{min}' lat='1' lon='2'/><node id='{}' lat='1.001' lon='2'/><way id='{min}'><nd ref='{min}'/><nd ref='{}'/><tag k='highway' v='path'/></way></osm>", min + 1, min + 1)).unwrap();
        let mut e = Editor::new();
        let v = e.run_id("file.open", json!({"path": path})).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!((v["ways"].as_u64(), v["renumbered"].as_u64()), (Some(1), Some(3)), "{v}");
        let said = e.take_events().into_iter().any(|ev| matches!(ev, Event::Message(m) if m == "3 new objects renumbered, as their ids were too low to load"));
        assert!(said);
        let w = e.layer().unwrap().ds.way_indices().next().unwrap();
        assert_eq!(e.layer().unwrap().ds.way(w).nodes.len(), 2);
    }

    #[test]
    fn a_gps_trace_becomes_ways_and_points() {
        let dir = std::env::temp_dir().join(format!("mapache-gpx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("walk.gpx");
        std::fs::write(&path, r#"<?xml version="1.0"?><gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1">
<wpt lat="0.0005" lon="0.0005"><name>Fuente</name></wpt>
<trk><trkseg><trkpt lat="0" lon="0"/><trkpt lat="0" lon="0.0005"/><trkpt lat="0.000009" lon="0.001"/><trkpt lat="0" lon="0.0015"/><trkpt lat="0" lon="0.002"/></trkseg></trk></gpx>"#).unwrap();
        let mut e = Editor::new();
        e.run_id("reference.open", json!({"path": path})).unwrap();
        let v = e.run_id("reference.to_data", json!({"index": 0})).unwrap();
        assert_eq!((v["ways"].as_u64(), v["points"].as_u64()), (Some(1), Some(1)), "{v}");
        let l = e.layer().expect("a layer made for it");
        let way = l.selection.iter().find_map(|p| p.way()).unwrap();
        assert_eq!(l.ds.way(way).nodes.len(), 2, "3 m of tolerance straightens the 1 m wobble");
        let point = l.selection.iter().find_map(|p| p.node()).unwrap();
        assert_eq!(l.ds.tag(Prim::Node(point), "name"), Some("Fuente"));
        e.run_id("edit.undo", json!({})).unwrap();
        e.run_id("reference.to_data", json!({"index": 0, "tolerance": 0})).unwrap();
        let l = e.layer().unwrap();
        let way = l.selection.iter().find_map(|p| p.way()).unwrap();
        assert_eq!(l.ds.way(way).nodes.len(), 5, "every point kept");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_not_a_list_never_fall_back_to_the_selection() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("draw.node", json!({ "lat": 0.0, "lon": 0.0, "tags": { "amenity": "bench" } })).unwrap();
        assert!(e.run_id("edit.set_tags", json!({ "ids": "n5", "tags": { "name": "x" } })).is_err());
        assert!(e.run_id("edit.set_tags", json!({ "ids": [], "tags": { "name": "x" } })).is_err());
        let l = e.layer().unwrap();
        assert!(l.selection.iter().all(|&p| l.ds.tag(p, "name").is_none()), "the selection wasn't touched");
    }

    #[test]
    fn geojson_areas_as_presets_read_them() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        let square = |e: &mut Editor, lat: f64, tags: Value| {
            let ring = json!([[lat, 0.0], [lat, 0.001], [lat + 0.001, 0.001], [lat + 0.001, 0.0]]);
            e.run_id("draw.way", json!({ "nodes": ring, "closed": true, "tags": tags })).unwrap();
        };
        square(&mut e, 0.0, json!({ "power": "substation" }));
        square(&mut e, 0.01, json!({ "natural": "cliff" }));
        square(&mut e, 0.02, json!({}));
        let dir = std::env::temp_dir().join(format!("mapache-geojson-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("out.geojson");
        let ids: Vec<String> = { let l = e.layer().unwrap(); l.ds.way_indices().map(|w| l.ds.osm_id(Prim::Way(w)).to_string()).collect() };
        e.run_id("data.export_geojson", json!({ "path": path, "ids": ids })).unwrap();
        let v: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let kinds: Vec<&str> = v["features"].as_array().unwrap().iter().map(|f| f["geometry"]["type"].as_str().unwrap()).collect();
        assert_eq!(kinds, ["Polygon", "LineString", "LineString"], "a substation is an area; a cliff and an untagged ring are lines");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_trace_out_and_back_keeps_its_far_end() {
        let dir = std::env::temp_dir().join(format!("mapache-gpx-back-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("dead_end.gpx");
        std::fs::write(&path, r#"<?xml version="1.0"?><gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1">
<trk><trkseg><trkpt lat="0" lon="0"/><trkpt lat="0" lon="0.001"/><trkpt lat="0" lon="0.0001"/></trkseg></trk></gpx>"#).unwrap();
        let mut e = Editor::new();
        e.run_id("reference.open", json!({"path": path})).unwrap();
        e.run_id("reference.to_data", json!({"index": 0})).unwrap();
        let l = e.layer().unwrap();
        let way = l.selection.iter().find_map(|p| p.way()).unwrap();
        assert_eq!(l.ds.way(way).nodes.len(), 3, "the dead end's far end stays");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tags_of_text() {
        let tags = tags_from_text("# copied\nname=A\n\nhighway = residential\nname=B\n").unwrap();
        assert_eq!(tags, [("name".to_string(), "B".to_string()), ("highway".to_string(), "residential".to_string())]);
        assert!(tags_from_text("nonsense").is_err() && tags_from_text("=x").is_err() && tags_from_text("# only\n").is_err());
    }

    #[test]
    fn rectangle_and_tag_clipboard() {
        let mut e = ed();
        let r = e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.0002], "c": [0.0001, 0.0001]})).unwrap();
        let id = r["id"].as_str().unwrap().to_string();
        let got = e.run_id("data.get", json!({"ids": [id]})).unwrap();
        assert_eq!(got[0]["tags"]["building"], "yes");
        assert_eq!(got[0]["nodes"].as_array().unwrap().len(), 5, "closed rectangle");
        assert!(e.run_id("draw.rectangle", json!({"a": [0.0, 0.0], "b": [0.0, 0.001], "c": [0.0, 0.002]})).is_err());
        e.run_id("edit.paste_tags", json!({"text": "building=house\nbuilding:levels=2\n"})).unwrap();
        let copied = e.run_id("data.copy_tags", Value::Null).unwrap();
        assert_eq!(copied["text"], "building=house\nbuilding:levels=2");
        assert!(e.run_id("edit.paste_tags", json!({"text": "nonsense"})).is_err());
    }

    #[test]
    fn tool_check_explains() {
        let e = ed();
        assert!(e.check("tool.orthogonalize").is_err());
        assert!(e.check("edit.undo").is_err());
        assert!(Editor::new().check("edit.undo").is_err());
        assert!(e.actions().iter().any(|a| a.id == "tool.split_way"));
    }

    #[test]
    fn one_action_is_as_listed() {
        let e = ed();
        let all = e.actions();
        assert!(all.iter().any(|a| a.id.starts_with("tool.")) && all.iter().any(|a| a.id == "file.open"));
        for a in &all {
            let one = e.action(&a.id).unwrap_or_else(|| panic!("{} not found alone", a.id));
            assert_eq!(serde_json::to_value(&one).unwrap(), serde_json::to_value(a).unwrap(), "{}", a.id);
        }
        assert!(e.action("tool.nothing").is_none() && e.action("view.nothing").is_none());
    }

    #[test]
    fn draw_with_junction_on_existing_way() {
        let mut e = ed();
        let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.002]]})).unwrap();
        let w = r["id"].as_str().unwrap().to_string();
        let got = e.run_id("data.get", json!({"ids": [w]})).unwrap();
        let ends: Vec<String> = got[0]["nodes"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        e.run_id("draw.way", json!({"nodes": [
            {"way": w, "between": [ends[0], ends[1]], "lat": 0.0, "lon": 0.001},
            [0.001, 0.001]
        ]})).unwrap();
        let got = e.run_id("data.get", json!({"ids": [w]})).unwrap();
        assert_eq!(got[0]["nodes"].as_array().unwrap().len(), 3);
        e.run_id("edit.undo", Value::Null).unwrap();
        let got = e.run_id("data.get", json!({"ids": [w]})).unwrap();
        assert_eq!(got[0]["nodes"].as_array().unwrap().len(), 2, "one undo step");
    }

    #[test]
    fn reference_layer_and_merged_downloads() {
        let dir = std::env::temp_dir().join(format!("mapache-ref-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("zona.geojson");
        std::fs::write(&path, r#"{"type":"Feature","properties":{"name":"Centro"},"geometry":{"type":"Polygon","coordinates":[[[-99.14,19.43],[-99.13,19.43],[-99.13,19.44],[-99.14,19.43]]]}}"#).unwrap();
        let mut e = Editor::new();
        assert!(e.check("osm.download_polygon").is_err(), "needs a selected polygon");
        let r = e.run_id("reference.open", json!({ "path": path })).unwrap();
        assert_eq!(r["features"], 1);
        e.run_id("reference.select", json!({ "layer": 0, "feature": 0 })).unwrap();
        assert!(e.check("osm.download_polygon").is_ok());
        assert_eq!(e.selected_feature().unwrap().label(), "Centro");

        let mk = |ids: &[i64]| {
            let mut ds = DataSet::new();
            for &id in ids {
                ds.load_node(mapache_core::Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(19.435, -99.135));
            }
            ds.finish_load();
            ds
        };
        e.add_downloaded(mk(&[1, 2]), "A", false, &mapache_io::osm_auth::Server::dev());
        let r = e.add_downloaded(mk(&[2, 3]), "B", false, &mapache_io::osm_auth::Server::dev());
        assert_eq!(r["merged"], true);
        assert_eq!(r["added"], 1);
        assert_eq!(e.layers().len(), 1);
        assert_eq!(e.layer().unwrap().ds.live_counts().0, 3);
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn rename_hide_and_delete_layers() {
        let mut e = ed();
        e.run_id("file.new", json!({ "name": "B" })).unwrap();
        e.run_id("layer.rename", json!({ "index": 0, "name": "Roads" })).unwrap();
        assert_eq!(e.layers()[0].name, "Roads");
        assert!(e.run_id("layer.rename", json!({ "index": 0, "name": "  " })).is_err());
        e.run_id("layer.set_visible", json!({ "index": 0 })).unwrap();
        assert!(!e.layers()[0].visible);
        e.run_id("layer.close", json!({ "index": 0 })).unwrap();
        assert_eq!(e.layers().len(), 1);
        assert_eq!(e.layers()[0].name, "B");
    }

    #[test]
    fn closing_another_layer_keeps_the_active_one() {
        let mut e = ed();
        e.run_id("file.new", json!({ "name": "B" })).unwrap();
        e.run_id("file.new", json!({ "name": "C" })).unwrap();
        e.run_id("file.new", json!({ "name": "D" })).unwrap();
        e.run_id("layer.activate", json!({ "index": 2 })).unwrap();
        e.run_id("layer.close", json!({ "index": 0 })).unwrap();
        assert_eq!(e.layer().unwrap().name, "C");
        e.run_id("layer.activate", json!({ "index": 0 })).unwrap();
        e.run_id("layer.close", json!({ "index": 2 })).unwrap();
        assert_eq!(e.layer().unwrap().name, "B");
        e.run_id("layer.close", Value::Null).unwrap();
        assert_eq!(e.layer().unwrap().name, "C");
    }

    #[test]
    fn insert_and_extend() {
        let mut e = ed();
        let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.002]]})).unwrap();
        let w = r["id"].as_str().unwrap().to_string();
        e.run_id("edit.insert_node", json!({"way": w, "index": 1, "lat": 0.0, "lon": 0.001})).unwrap();
        e.run_id("edit.extend_way", json!({"way": w, "nodes": [[0.0, 0.003]]})).unwrap();
        let got = e.run_id("data.get", json!({"ids": [w]})).unwrap();
        assert_eq!(got[0]["nodes"].as_array().unwrap().len(), 4);
    }

    #[test]
    fn a_node_removed_from_its_way_goes_and_the_way_stays_selected() {
        let mut e = ed();
        let r = e.run_id("draw.way", json!({"nodes": [[0.0, 0.0], [0.0, 0.001], [0.0, 0.002]]})).unwrap();
        let w = r["id"].as_str().unwrap().to_string();
        let got = e.run_id("data.get", json!({"ids": [w]})).unwrap();
        let mid = got[0]["nodes"][1].as_str().unwrap().to_string();
        let r = e.run_id("edit.remove_node", json!({"way": w, "node": mid})).unwrap();
        assert_eq!(r["deleted"], true);
        let got = e.run_id("data.get", json!({"ids": [w]})).unwrap();
        assert_eq!(got[0]["nodes"].as_array().unwrap().len(), 2);
        let l = e.layer().unwrap();
        assert_eq!(l.selection, [l.ds.find(w.parse().unwrap()).unwrap()]);
        assert!(e.run_id("edit.remove_node", json!({"way": w, "node": mid})).is_err(), "not on the way any more");
    }

    #[test]
    fn a_node_twice_in_a_row_is_dropped() {
        let mut e = ed();
        let a = e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.0})).unwrap()["id"].as_str().unwrap().to_string();
        let b = e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.001})).unwrap()["id"].as_str().unwrap().to_string();
        let c = e.run_id("draw.node", json!({"lat": 0.0, "lon": 0.002})).unwrap()["id"].as_str().unwrap().to_string();
        let nodes_of = |e: &mut Editor, w: &str| e.run_id("data.get", json!({"ids": [w]})).unwrap()[0]["nodes"].clone();
        let w = e.run_id("draw.way", json!({"nodes": [a, a, b]})).unwrap()["id"].as_str().unwrap().to_string();
        assert_eq!(nodes_of(&mut e, &w), json!([a, b]));
        assert!(e.run_id("draw.way", json!({"nodes": [a, a]})).is_err(), "one node isn't a way");
        e.run_id("edit.extend_way", json!({"way": w, "nodes": [b, c, c]})).unwrap();
        assert_eq!(nodes_of(&mut e, &w), json!([a, b, c]));
        e.run_id("edit.extend_way", json!({"way": w, "nodes": [a], "at_start": true})).unwrap();
        assert_eq!(nodes_of(&mut e, &w), json!([a, b, c]));
    }
}

impl Editor {
    pub(crate) fn server_param(&self, p: &Value) -> Result<mapache_io::osm_auth::Server, String> {
        use mapache_io::osm_auth::Server;
        let Some(k) = p.get("server").and_then(Value::as_str) else { return Ok(self.download_server.clone()) };
        match Server::from_key(k) {
            Some(s) if !mapache_io::osm_auth::same_world(&s.web, &self.server.web) => Err(format!("that's another map ({0}) than the one in use ({1}), so switch to it first", crate::server_label(&s.web), crate::server_label(&self.server.web))),
            Some(s) if Server::in_table(k).is_some() || self.accounts.iter().any(|a| a.server == s.web) || self.download_server.web == s.web => Ok(s),
            _ => Err(format!("unknown server {k:?}: use \"live\", \"dev\", another server's key or your account's server")),
        }
    }

    pub fn query_server(&self) -> Result<mapache_io::osm_auth::Server, String> {
        use mapache_io::osm_auth::{Server, OSM_WORLD};
        let s = self.data_server();
        if s.overpass().is_some() {
            Ok(s)
        } else if s.world() == OSM_WORLD {
            Ok(Server::live())
        } else {
            Err(format!("{} has no Overpass to query", crate::server_label(&s.web)))
        }
    }

    pub fn data_server(&self) -> mapache_io::osm_auth::Server {
        self.layer().and_then(|l| l.server()).map(crate::server_by_web).unwrap_or_else(|| self.download_server.clone())
    }
}

fn copied_message(clip: &crate::clipboard::Clip) -> Event {
    let mut kinds = Vec::new();
    if !clip.relations.is_empty() {
        kinds.push(crate::trn("{n} relation", "{n} relations", clip.relations.len()));
    }
    if !clip.ways.is_empty() {
        kinds.push(crate::trn("{n} way", "{n} ways", clip.ways.len()));
    }
    if !clip.nodes.is_empty() {
        kinds.push(crate::trn("{n} node", "{n} nodes", clip.nodes.len()));
    }
    match kinds.as_slice() {
        [a] => Event::Message(format!("Copied: {a}")),
        [a, b] => Event::Message(format!("Copied: {a} · {b}")),
        [a, b, c] => Event::Message(format!("Copied: {a} · {b} · {c}")),
        _ => Event::Message("Copied".into()),
    }
}

use mapache_io::cover::simplify as simplify_line;

fn new_way(ds: &mut DataSet, cmd: &mut Command, pts: &[LatLon], closed: bool) -> Option<mapache_core::WayIdx> {
    let mut pts = pts.to_vec();
    if closed && pts.len() > 1 && pts.first() == pts.last() {
        pts.pop();
    }
    if pts.len() < 2 || (closed && pts.len() < 3) {
        return None;
    }
    let mut nodes: Vec<mapache_core::NodeIdx> = pts
        .iter()
        .map(|&at| {
            cmd.add_node(ds, at)
        })
        .collect();
    if closed {
        nodes.push(nodes[0]);
    }
    let w = cmd.add_way(ds, nodes);
    Some(w)
}

pub(crate) fn object_ids(p: &Value) -> Result<Vec<OsmId>, String> {
    let ids: Vec<OsmId> = p
        .get("ids")
        .and_then(Value::as_array)
        .ok_or("missing \"ids\"")?
        .iter()
        .map(|v| {
            let s = v.as_str().ok_or_else(|| format!("not an id: {v}"))?;
            match OsmId::parse_list(s) {
                (one, bad) if one.len() == 1 && bad.is_empty() => Ok(one[0]),
                _ => s.parse::<OsmId>().map_err(|_| format!("not an id: {v}")),
            }
        })
        .collect::<Result<_, _>>()?;
    if ids.is_empty() || ids.iter().any(|i| i.id <= 0) {
        return Err("give ids of objects on the server, like \"w123\"".into());
    }
    Ok(ids)
}

#[cfg(test)]
mod session_tests {
    use super::*;

    #[test]
    fn reset_starts_from_nothing() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("draw.node", json!({ "lat": 1.0, "lon": 2.0 })).unwrap();
        assert!(e.run_id("session.reset", json!({})).unwrap_err().contains("unsaved"));
        assert_eq!(e.layers().len(), 1);
        e.run_id("session.reset", json!({ "force": true })).unwrap();
        assert!(e.layers().is_empty() && e.layer().is_none());
        assert_eq!(e.journal().len(), 1, "the reset itself");
        e.run_id("file.new", json!({})).unwrap();
        e.run_id("session.reset", json!({})).unwrap();
        assert!(e.layers().is_empty());
    }
}

#[cfg(test)]
mod transfer_tests {
    use super::*;
    use mapache_io::vector::{Feature, Geometry, VectorLayer};

    #[test]
    fn copies_the_most_common_nearby_value() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        for (lat, lon) in [(0.0, 0.0), (0.0, 0.001), (0.01, 0.0), (0.01, 0.001)] {
            e.run_id("draw.node", json!({ "lat": lat, "lon": lon })).unwrap();
        }
        let ids: Vec<String> = { let l = e.layer().unwrap(); (0..4).map(|i| l.ds.osm_id(Prim::Node(NodeIdx(i))).to_string()).collect() };
        e.run_id("draw.way", json!({ "nodes": [ids[0], ids[1]], "tags": { "highway": "footway", "footway": "sidewalk" } })).unwrap();
        e.run_id("draw.way", json!({ "nodes": [ids[2], ids[3]], "tags": { "highway": "footway", "footway": "sidewalk" } })).unwrap();
        let pt = |lat: f64, lon: f64, s: &str| Feature { parts: vec![Geometry::Point(LatLon::from_degrees(lat, lon))], properties: vec![("surface".into(), s.into())] };
        let layer = VectorLayer { features: vec![pt(0.00002, 0.0002, "paving_stones"), pt(-0.00002, 0.0006, "paving_stones"), pt(0.00001, 0.0009, "asphalt"), pt(0.005, 0.0, "grass")], warnings: vec![] };
        e.add_reference(PathBuf::from("ai.geojson"), layer);
        let r = e.run_id("reference.transfer_tag", json!({ "property": "surface" })).unwrap();
        assert_eq!(r["changed"], 1);
        let l = e.layer().unwrap();
        let ways: Vec<Prim> = l.ds.way_indices().map(Prim::Way).filter(|&p| l.ds.is_live(p)).collect();
        let surfaces: Vec<Option<&str>> = ways.iter().map(|&p| l.ds.tag(p, "surface")).collect();
        assert!(surfaces.contains(&Some("paving_stones")) && surfaces.contains(&None), "{surfaces:?}");
    }

    #[test]
    fn far_north_a_point_beside_the_way_counts() {
        let mut e = Editor::new();
        e.run_id("file.new", json!({})).unwrap();
        for (lat, lon) in [(65.0, 10.0), (65.0005, 10.0)] {
            e.run_id("draw.node", json!({ "lat": lat, "lon": lon })).unwrap();
        }
        let ids: Vec<String> = { let l = e.layer().unwrap(); (0..2).map(|i| l.ds.osm_id(Prim::Node(NodeIdx(i))).to_string()).collect() };
        e.run_id("draw.way", json!({ "nodes": [ids[0], ids[1]], "tags": { "highway": "footway", "footway": "sidewalk" } })).unwrap();
        let east = 4.0 / mapache_core::geodesy::degree_lengths(65.0).1;
        let layer = VectorLayer { features: vec![Feature { parts: vec![Geometry::Point(LatLon::from_degrees(65.00025, 10.0 + east))], properties: vec![("surface".into(), "asphalt".into())] }], warnings: vec![] };
        e.add_reference(PathBuf::from("ai.geojson"), layer);
        let r = e.run_id("reference.transfer_tag", json!({ "property": "surface" })).unwrap();
        assert_eq!(r["changed"], 1);
    }
}
