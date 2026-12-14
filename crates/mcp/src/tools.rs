use serde_json::{json, Value};

use crate::Backend;

struct Tool {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    read_only: bool,
    input: fn() -> Value,
}

fn ids_schema(what: &str) -> Value {
    json!({ "type": "array", "items": { "type": "string", "pattern": "^[nwr]-?[0-9]+$" }, "description": what })
}

fn tags_schema() -> Value {
    json!({ "type": "object", "additionalProperties": { "type": ["string", "null"] }, "description": "{key: value}; null deletes the key" })
}

const TOOLS: &[Tool] = &[
    Tool {
        name: "get_view",
        title: "Where the user is working",
        description: "The open data: the view's box (min_lat, min_lon, max_lat, max_lon), the selection's ids, the layers, how many changes are pending. With Mapache closed (mode \"own\"): the data's box.",
        read_only: true,
        input: || json!({ "type": "object", "properties": {} }),
    },
    Tool {
        name: "search",
        title: "Find objects",
        description: "Ids of the objects matching a search, in Mapache's search syntax: `highway=residential`, `name~Main`, `-oneway` (key absent), `type:way`, `amenity=bench -backrest` (terms are ANDed), `building=*`. The selection stays as it is unless `select` is true.",
        read_only: true,
        input: || json!({ "type": "object", "properties": {
            "query": { "type": "string", "description": "the search" },
            "limit": { "type": "integer", "minimum": 1, "default": 200 },
            "select": { "type": "boolean", "description": "also select them (the user sees them)", "default": false },
        }, "required": ["query"] }),
    },
    Tool {
        name: "get_objects",
        title: "Read objects",
        description: "Objects with their tags and geometry (nodes' coordinates, ways' nodes, relations' members), by id: n123 (node), w45 (way), r6 (relation); negative ids are new, not uploaded yet.",
        read_only: true,
        input: || json!({ "type": "object", "properties": { "ids": ids_schema("ids such as n123, w45, r6") }, "required": ["ids"] }),
    },
    Tool {
        name: "select",
        title: "Select objects",
        description: "Select objects in the open data (an empty list clears the selection), to show them to the user or before run_tool.",
        read_only: false,
        input: || json!({ "type": "object", "properties": { "ids": ids_schema("what to select") }, "required": ["ids"] }),
    },
    Tool {
        name: "frame",
        title: "Show objects on the map",
        description: "Select objects and move the map to them. Only with Mapache open.",
        read_only: false,
        input: || json!({ "type": "object", "properties": { "ids": ids_schema("what to show") }, "required": ["ids"] }),
    },
    Tool {
        name: "find_place",
        title: "Find a place",
        description: "Places matching a name or an address (a neighbourhood, a street, a town…), best first, as the user's ⌘K search finds them: name, kind, lat, lon, bbox [min_lat, min_lon, max_lat, max_lon] and the OSM object it is (id; a boundary relation gives the exact area). Needs the network.",
        read_only: true,
        input: || json!({ "type": "object", "properties": { "query": { "type": "string", "description": "a place's name or an address" } }, "required": ["query"] }),
    },
    Tool {
        name: "download",
        title: "Download an area from OSM",
        description: "Download OSM data into the open data (into a new layer with new_layer): an area (bbox), or a place by name (place: \"Colonia Doctores, Ciudad de México\"), only what is inside its boundary when it has one, else its bounding box. With Mapache open the map moves there. Needs the network.",
        read_only: false,
        input: || json!({ "type": "object", "properties": {
            "bbox": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "min_lat, min_lon, max_lat, max_lon" },
            "place": { "type": "string", "description": "a place's name or address, found as find_place does" },
            "new_layer": { "type": "boolean", "default": false },
        } }),
    },
    Tool {
        name: "go_to",
        title: "Move the map",
        description: "Move the map to an area (bbox, as find_place gives it) or a point (lat, lon). Only with Mapache open.",
        read_only: false,
        input: || json!({ "type": "object", "properties": {
            "bbox": { "type": "array", "items": { "type": "number" }, "minItems": 4, "maxItems": 4, "description": "min_lat, min_lon, max_lat, max_lon" },
            "lat": { "type": "number", "minimum": -90, "maximum": 90 },
            "lon": { "type": "number", "minimum": -180, "maximum": 180 },
        } }),
    },
    Tool {
        name: "find_preset",
        title: "Find the tags for a kind of thing",
        description: "Presets (kinds of features: bench, bus stop, restaurant…) whose name or terms match, with the tags that identify each (and add_tags, those to write, when they are others; `*` is any value, `yes` when not known). Read one with the mapache://preset/{id} resource for its fields.",
        read_only: true,
        input: || json!({ "type": "object", "properties": {
            "query": { "type": "string", "description": "words, in the user's language or English" },
            "geometry": { "type": "string", "enum": ["point", "vertex", "line", "area", "relation"] },
            "limit": { "type": "integer", "minimum": 1, "default": 20 },
        }, "required": ["query"] }),
    },
    Tool {
        name: "set_tags",
        title: "Change tags",
        description: "Change tags: the same `tags` on every object of `ids`, or each object its own with `changes` ({id: {key: value}}). A null value deletes the key. One undo step.",
        read_only: false,
        input: || json!({ "type": "object", "properties": {
            "ids": ids_schema("the objects that get `tags`"),
            "tags": tags_schema(),
            "changes": { "type": "object", "additionalProperties": tags_schema(), "description": "{id: {key: value}}, instead of ids and tags" },
        } }),
    },
    Tool {
        name: "apply_preset",
        title: "Make objects a kind of thing",
        description: "Apply a preset (see find_preset): its tags are added and the previous preset's taken away, as when the user changes the type.",
        read_only: false,
        input: || json!({ "type": "object", "properties": { "preset": { "type": "string", "description": "preset id, such as amenity/bench" }, "ids": ids_schema("the objects") }, "required": ["preset", "ids"] }),
    },
    Tool {
        name: "add_node",
        title: "Add a point",
        description: "Create a node on its own (a point feature) at a place.",
        read_only: false,
        input: || json!({ "type": "object", "properties": {
            "lat": { "type": "number", "minimum": -90, "maximum": 90 },
            "lon": { "type": "number", "minimum": -180, "maximum": 180 },
            "tags": tags_schema(),
        }, "required": ["lat", "lon"] }),
    },
    Tool {
        name: "add_way",
        title: "Add a line or area",
        description: "Create a way through existing nodes (ids) or new points ([lat, lon]), closed for an area.",
        read_only: false,
        input: || json!({ "type": "object", "properties": {
            "nodes": { "type": "array", "minItems": 2, "items": { "oneOf": [
                { "type": "string", "pattern": "^n-?[0-9]+$" },
                { "type": "array", "items": { "type": "number" }, "minItems": 2, "maxItems": 2 },
            ] } },
            "closed": { "type": "boolean", "default": false },
            "tags": tags_schema(),
        }, "required": ["nodes"] }),
    },
    Tool {
        name: "run_tool",
        title: "Use an editing tool",
        description: "Run a tool of the toolbox on objects (selected first when `ids` is given): split_way, combine_ways, merge_nodes, orthogonalize, simplify_way, reverse_way, delete, create_multipolygon, join_areas… list_actions with search \"tool.\" lists them and their params.",
        read_only: false,
        input: || json!({ "type": "object", "properties": {
            "tool": { "type": "string", "description": "the tool's id, without the tool. prefix" },
            "ids": ids_schema("the objects it works on"),
            "params": { "type": "object", "description": "the tool's own params" },
        }, "required": ["tool"] }),
    },
    Tool {
        name: "validate",
        title: "Check for problems",
        description: "Run the validator: the edits made (scope \"changes\", default) or all the data (\"all\"). Each issue has a severity, a message, its objects and, when there is one, a fix (see fix_issue).",
        read_only: true,
        input: || json!({ "type": "object", "properties": { "scope": { "type": "string", "enum": ["changes", "all"], "default": "changes" } } }),
    },
    Tool {
        name: "fix_issue",
        title: "Apply a validator fix",
        description: "Apply the fix of an issue of the last validate, by its index.",
        read_only: false,
        input: || json!({ "type": "object", "properties": { "index": { "type": "integer", "minimum": 0 } }, "required": ["index"] }),
    },
    Tool {
        name: "analyse",
        title: "Measure data quality",
        description: "The analysis module (if on): `summary` (objects, issues by code, completeness per ontology class, untagged, age, editors) or `coverage` (places where something is probably not mapped yet: heuristic empty_residential, buildings_without_address, streets_without_addresses, streets_without_sidewalks, or reference with layer and query). `area`: \"all\", \"selection\", [min_lat, min_lon, max_lat, max_lon] or {\"inside\": id}.",
        read_only: true,
        input: || json!({ "type": "object", "properties": {
            "kind": { "type": "string", "enum": ["summary", "coverage"] },
            "area": {},
            "heuristic": { "type": "string", "enum": ["empty_residential", "buildings_without_address", "streets_without_addresses", "streets_without_sidewalks", "reference"] },
            "within": { "type": "number", "description": "metres" },
            "layer": { "type": "integer", "description": "reference layer index" },
            "query": { "type": "string", "description": "for reference: the OSM objects that answer a feature" },
        }, "required": ["kind"] }),
    },
    Tool {
        name: "changes",
        title: "What would be uploaded",
        description: "The pending changes as the user will review them: each object created, modified or deleted, a suggested changeset comment, and the validator's issues. Uploading is the user's.",
        read_only: true,
        input: || json!({ "type": "object", "properties": {} }),
    },
    Tool {
        name: "undo",
        title: "Undo",
        description: "Undo the last edit. With Mapache open, only an edit you made: the user's own are left alone.",
        read_only: false,
        input: || json!({ "type": "object", "properties": {} }),
    },
    Tool {
        name: "list_actions",
        title: "List every action",
        description: "Every action Mapache has (what menus, keys and scripts run), with its params and what it reaches (files, network). Filter by category (Edit, Data, Geometry, Topology, Panels, Layers, Presets…) or words (search \"tool.\" lists the editing tools). Run one with run_action.",
        read_only: true,
        input: || json!({ "type": "object", "properties": {
            "category": { "type": "string" },
            "search": { "type": "string", "description": "words in the id, name or description" },
        } }),
    },
    Tool {
        name: "describe_action",
        title: "Describe an action",
        description: "One action's params (with a JSON Schema where their types are known), description and access.",
        read_only: true,
        input: || json!({ "type": "object", "properties": { "action": { "type": "string" } }, "required": ["action"] }),
    },
    Tool {
        name: "run_action",
        title: "Run any action",
        description: "Run an action by id with its params (see list_actions). Actions needing files or network run only when the session was granted them; uploading never.",
        read_only: false,
        input: || json!({ "type": "object", "properties": { "action": { "type": "string" }, "params": { "type": "object" } }, "required": ["action"] }),
    },
];

pub fn exists(name: &str) -> bool {
    TOOLS.iter().any(|t| t.name == name)
}

pub fn list() -> Vec<Value> {
    TOOLS
        .iter()
        .map(|t| {
            json!({
                "name": t.name,
                "title": t.title,
                "description": t.description,
                "inputSchema": (t.input)(),
                "annotations": { "title": t.title, "readOnlyHint": t.read_only, "destructiveHint": !t.read_only && matches!(t.name, "run_tool" | "run_action"), "openWorldHint": false },
            })
        })
        .collect()
}

pub fn names() -> Vec<&'static str> {
    TOOLS.iter().map(|t| t.name).collect()
}

pub fn actions_of(name: &str) -> &'static [&'static str] {
    match name {
        "get_view" => &["app.view"],
        "search" => &["data.query", "selection.set"],
        "get_objects" => &["data.get"],
        "select" => &["selection.set", "selection.clear"],
        "frame" => &["selection.set", "view.zoom_selection"],
        "find_preset" => &["preset.search"],
        "find_place" => &["place.search"],
        "download" => &["place.search", "osm.download", "osm.download_polygon", "view.go_to"],
        "go_to" => &["view.go_to"],
        "set_tags" => &["edit.set_tags", "edit.set_tags_each"],
        "apply_preset" => &["preset.apply"],
        "add_node" => &["draw.node"],
        "add_way" => &["draw.way"],
        "run_tool" => &["selection.set"],
        "validate" => &["data.validate"],
        "fix_issue" => &["issue.fix"],
        "analyse" => &["analysis.summary", "analysis.coverage"],
        "changes" => &["data.review"],
        "undo" => &["edit.undo"],
        "list_actions" | "describe_action" => &["app.actions"],
        _ => &[],
    }
}

fn get<'a>(args: &'a Value, key: &str) -> Option<&'a Value> {
    args.get(key).filter(|v| !v.is_null())
}

fn need<'a>(args: &'a Value, key: &str) -> Result<&'a Value, String> {
    get(args, key).ok_or_else(|| format!("missing \"{key}\""))
}

fn pick(args: &Value, keys: &[&str]) -> Value {
    let mut o = serde_json::Map::new();
    for k in keys {
        if let Some(v) = get(args, k) {
            o.insert((*k).to_string(), v.clone());
        }
    }
    Value::Object(o)
}

fn run(name: &str, a: &Value, b: &mut dyn Backend) -> Result<Value, String> {
    match name {
        "get_view" => b.run("app.view", json!({})),
        "search" => {
            let query = need(a, "query")?;
            let limit = get(a, "limit").and_then(Value::as_u64).unwrap_or(200);
            let r = b.run("data.query", json!({ "query": query, "limit": limit }))?;
            if get(a, "select").and_then(Value::as_bool) == Some(true) {
                b.run("selection.set", json!({ "ids": r.get("ids").cloned().unwrap_or(json!([])) }))?;
            }
            Ok(r)
        }
        "get_objects" => {
            let ids = need(a, "ids")?;
            if ids.as_array().is_some_and(|v| v.len() > 1000) {
                return Err("at most 1000 objects at a time".into());
            }
            b.run("data.get", json!({ "ids": ids }))
        }
        "select" => match need(a, "ids")?.as_array() {
            Some(v) if v.is_empty() => b.run("selection.clear", json!({})),
            _ => b.run("selection.set", json!({ "ids": a["ids"] })),
        },
        "frame" => {
            b.run("selection.set", json!({ "ids": need(a, "ids")? }))?;
            b.run("view.zoom_selection", json!({}))
        }
        "find_preset" => b.run("preset.search", pick(a, &["query", "geometry", "limit"])),
        "find_place" => b.run("place.search", pick(a, &["query"])),
        "download" => {
            let new_layer = get(a, "new_layer").cloned().unwrap_or(json!(false));
            let (bbox, how, done) = match (get(a, "bbox"), get(a, "place").and_then(Value::as_str)) {
                (Some(bbox), _) => (bbox.clone(), "the area given", b.run("osm.download", json!({ "bbox": bbox, "new_layer": new_layer }))?),
                (None, Some(place)) => {
                    let found = b.run("place.search", json!({ "query": place, "outline": true }))?;
                    let first = found.as_array().and_then(|v| v.first()).ok_or_else(|| format!("no place found for \"{place}\""))?.clone();
                    let bbox = first["bbox"].clone();
                    match first.get("area").filter(|v| !v.is_null()) {
                        Some(area) => {
                            let name = first["name"].as_str().and_then(|n| n.split(',').next()).unwrap_or(place).trim().to_string();
                            (bbox, "inside its boundary", b.run("osm.download_polygon", json!({ "polygon": area, "new_layer": new_layer, "name": name }))?)
                        }
                        None => (bbox.clone(), "its bounding box", b.run("osm.download", json!({ "bbox": bbox, "new_layer": new_layer }))?),
                    }
                }
                _ => return Err("give bbox, or place".into()),
            };
            let _ = b.run("view.go_to", json!({ "bbox": bbox }));
            Ok(json!({ "downloaded": how, "bbox": bbox, "result": done }))
        }
        "go_to" => b.run("view.go_to", pick(a, &["bbox", "lat", "lon"])),
        "set_tags" => match (get(a, "changes"), get(a, "ids"), get(a, "tags")) {
            (Some(c), None, None) => b.run("edit.set_tags_each", json!({ "changes": c })),
            (None, Some(ids), Some(tags)) => b.run("edit.set_tags", json!({ "ids": ids, "tags": tags })),
            _ => Err("give either ids and tags, or changes".into()),
        },
        "apply_preset" => b.run("preset.apply", pick(a, &["preset", "ids"])),
        "add_node" => b.run("draw.node", pick(a, &["lat", "lon", "tags"])),
        "add_way" => b.run("draw.way", pick(a, &["nodes", "closed", "tags"])),
        "run_tool" => {
            let tool = need(a, "tool")?.as_str().ok_or("\"tool\" is a tool's id")?;
            let tool = tool.strip_prefix("tool.").unwrap_or(tool);
            if let Some(ids) = get(a, "ids") {
                b.run("selection.set", json!({ "ids": ids }))?;
            }
            b.run(&format!("tool.{tool}"), get(a, "params").cloned().unwrap_or(json!({})))
        }
        "validate" => b.run("data.validate", pick(a, &["scope"])),
        "fix_issue" => b.run("issue.fix", pick(a, &["index"])),
        "analyse" => {
            let action = match need(a, "kind")?.as_str() {
                Some("summary") => "analysis.summary",
                Some("coverage") => "analysis.coverage",
                _ => return Err("kind is summary or coverage".into()),
            };
            b.run(action, pick(a, &["area", "heuristic", "within", "layer", "query"]))
        }
        "changes" => b.run("data.review", json!({})),
        "undo" => b.run("edit.undo", json!({})),
        "list_actions" => {
            let all = b.run("app.actions", json!({}))?;
            let category = get(a, "category").and_then(Value::as_str).map(str::to_lowercase);
            let words = get(a, "search").and_then(Value::as_str).map(str::to_lowercase);
            let text = |s: &Value, k: &str| s.get(k).and_then(Value::as_str).unwrap_or("").to_lowercase();
            let list: Vec<Value> = all
                .as_array()
                .into_iter()
                .flatten()
                .filter(|s| category.as_ref().is_none_or(|c| text(s, "category") == *c))
                .filter(|s| words.as_ref().is_none_or(|w| w.split_whitespace().all(|w| [text(s, "id"), text(s, "name"), text(s, "description")].iter().any(|t| t.contains(w)))))
                .map(|s| {
                    let params: Vec<Value> = s["params"].as_array().into_iter().flatten().map(|p| p["name"].clone()).collect();
                    json!({ "id": s["id"], "name": s["name"], "category": s["category"], "params": params, "access": s.get("access").cloned().unwrap_or(json!([])), "access_if": s.get("access_if").cloned().unwrap_or(json!([])) })
                })
                .collect();
            Ok(json!({ "count": list.len(), "actions": list }))
        }
        "describe_action" => {
            let id = need(a, "action")?.as_str().ok_or("\"action\" is an action's id")?;
            let all = b.run("app.actions", json!({}))?;
            let mut spec = all.as_array().into_iter().flatten().find(|s| s["id"] == id).cloned().ok_or_else(|| format!("no action \"{id}\" (list_actions lists them)"))?;
            let mut props = serde_json::Map::new();
            let mut required = Vec::new();
            for p in spec["params"].as_array().into_iter().flatten().filter(|p| p["name"] != "…") {
                let name = p["name"].as_str().unwrap_or("").to_string();
                let mut s = p.get("schema").cloned().unwrap_or_else(|| json!({}));
                if let Some(o) = s.as_object_mut() {
                    o.entry("description").or_insert_with(|| p["description"].clone());
                }
                if p["required"] == true {
                    required.push(json!(name));
                }
                props.insert(name, s);
            }
            spec["inputSchema"] = json!({ "type": "object", "properties": props, "required": required });
            Ok(spec)
        }
        "run_action" => {
            let id = need(a, "action")?.as_str().ok_or("\"action\" is an action's id")?;
            b.run(id, get(a, "params").cloned().unwrap_or(json!({})))
        }
        _ => Err(format!("unknown tool \"{name}\"")),
    }
}

pub fn call(name: &str, args: Value, b: &mut dyn Backend) -> Value {
    match run(name, &args, b) {
        Ok(v) => {
            let out = json!({ "mode": b.mode(), "result": v });
            json!({ "content": [{ "type": "text", "text": out.to_string() }], "structuredContent": out, "isError": false })
        }
        Err(e) => json!({ "content": [{ "type": "text", "text": e }], "isError": true }),
    }
}
