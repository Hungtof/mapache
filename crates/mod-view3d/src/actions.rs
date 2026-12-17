use mapache_editor::module::{ActionContext, ActionOutput};
use mapache_editor::ActionSpec;
use serde_json::{json, Map, Value};

fn spec(id: &str, name: &str, desc: &str, params: &[(&str, &str, bool)]) -> ActionSpec {
    let export = id == "view3d.export";
    ActionSpec {
        access: if export { vec!["files".into()] } else { Vec::new() },
        access_if: if export { vec![("terrain".into(), "network".into())] } else { Vec::new() },
        scripts_only: matches!(id, "view3d.open" | "view3d.camera" | "view3d.layers" | "view3d.options"),
        ..ActionSpec::new(id, name, "3D view", "box", desc, params)
    }
}

pub fn specs() -> Vec<ActionSpec> {
    let mut layers: Vec<(&str, &str, bool)> = crate::LAYERS.iter().map(|l| (l.id, "show this layer (true) or hide it (false)", false)).collect();
    layers.sort();
    vec![
        spec("view3d.open", "Open the 3D view", "Open the 3D view around a place: at [lat, lon], else the selection, else the map's middle", &[("at", "[lat, lon] to look at", false)]),
        spec(
            "view3d.camera",
            "Move the 3D view's camera",
            "Set the camera (any of): yaw and pitch in radians, distance in metres, the point looked at in metres east, north and up from where the view was opened",
            &[("yaw", "turn around the point looked at, radians (0 looks north)", false), ("pitch", "height of the eye, radians above the ground (0.05 to 1.5)", false), ("dist", "metres from the point looked at (10 to 3000)", false), ("target", "[east, north, up] in metres", false)],
        ),
        spec("view3d.layers", "Show or hide 3D layers", "Show or hide layers of the 3D view by id", &layers),
        spec(
            "view3d.export",
            "Export the 3D view",
            "Write the 3D layers of an area as glTF (.glb) or OBJ, for 3D software and viewers: a square reaching `reach` metres around `at` (else the selection, else the data's middle)",
            &[("path", "the file to write (.glb or .obj)", true), ("format", "gltf or obj (else from the file's extension)", false), ("at", "[lat, lon] in the middle", false), ("reach", "metres each way (default 500, at most 3000)", false), ("layers", "layer ids to write (default: every one)", false), ("below", "with what is below ground", false), ("terrain", "laid on the ground's elevation, downloaded: true or tiles (AWS Terrain Tiles), ign (Spain's IGN MDT)", false)],
        ),
        spec("view3d.mode", "Set how the 3D view draws", "Draw shaded (one clay colour), in colour (as tagged) or as wireframe", &[("mode", "shaded, color or wireframe", true)]),
        spec(
            "view3d.options",
            "Set the 3D view's options",
            "Set (any of): follow the map (the view goes where the 2D map's middle goes), show untagged (tint what is drawn with a usual value because it isn't tagged), below ground (show what is under it), walk (at eye height where the view looks), reach (how far it reaches), imagery (the map's imagery on the ground), terrain (the ground's elevation), terrain_source (tiles or ign), select (pointing and clicking select things) and maximized (filling Mapache's window, inside it)",
            &[("below", "show levels below ground, parts underground and tunnels", false), ("follow", "follow the map's middle", false), ("guessed", "tint what isn't tagged and is drawn with a usual value", false), ("walk", "walk at eye height", false), ("reach", "how far the view reaches around where it looks, metres (500 to 3000)", false), ("imagery", "the map's imagery on the ground", false), ("terrain", "the ground's elevation (downloaded)", false), ("terrain_source", "where elevation comes from: tiles (AWS Terrain Tiles, worldwide) or ign (Spain's IGN MDT, 5 m)", false), ("select", "pointing lights and names things, a click selects them (false: the pointer only moves the view)", false), ("maximized", "inside Mapache's window, filling it below the top bar", false)],
        ),
    ]
}

fn number(p: &Value, k: &str) -> Result<Option<f64>, String> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_f64().filter(|x| x.is_finite()).map(Some).ok_or_else(|| format!("\"{k}\" is a number")),
    }
}

pub fn run(id: &str, p: &Value, cx: &ActionContext) -> Result<ActionOutput, String> {
    let value = match id {
        "view3d.open" => {
            let at = match mapache_editor::latlon_param(p, "at")? {
                None => selection_middle(cx),
                Some(a) => Some([a.lat(), a.lon()]),
            };
            json!({ "at": at })
        }
        "view3d.camera" => {
            let mut out = Map::new();
            if let Some(y) = number(p, "yaw")? {
                out.insert("yaw".into(), json!(y));
            }
            if let Some(v) = number(p, "pitch")? {
                out.insert("pitch".into(), json!(v.clamp(0.05, 1.5)));
            }
            if let Some(v) = number(p, "dist")? {
                out.insert("dist".into(), json!(v.clamp(10.0, 3000.0)));
            }
            match p.get("target") {
                None | Some(Value::Null) => {}
                Some(v) => {
                    let t: Vec<f64> = v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
                    if t.len() != 3 || v.as_array().is_some_and(|a| a.len() != 3) {
                        return Err("\"target\" is [east, north, up] in metres".into());
                    }
                    out.insert("target".into(), json!(t));
                }
            }
            if out.is_empty() {
                return Err("nothing to set: give yaw, pitch, dist or target".into());
            }
            Value::Object(out)
        }
        "view3d.layers" => {
            let o = p.as_object().filter(|o| !o.is_empty()).ok_or("give layers to show or hide, as {\"roads\": true, \"trees\": false}")?;
            let mut out = Map::new();
            for (k, v) in o {
                if !crate::LAYERS.iter().any(|l| l.id == k) {
                    let known: Vec<&str> = crate::LAYERS.iter().map(|l| l.id).collect();
                    return Err(format!("unknown layer \"{k}\" ({})", known.join(", ")));
                }
                out.insert(k.clone(), json!(v.as_bool().ok_or_else(|| format!("\"{k}\" is true or false"))?));
            }
            Value::Object(out)
        }
        "view3d.options" => {
            let mut out = Map::new();
            for k in ["below", "follow", "guessed", "walk", "imagery", "terrain", "select", "maximized"] {
                match p.get(k) {
                    None | Some(Value::Null) => {}
                    Some(v) => {
                        out.insert(k.into(), json!(v.as_bool().ok_or_else(|| format!("\"{k}\" is true or false"))?));
                    }
                }
            }
            match p.get("terrain_source") {
                None | Some(Value::Null) => {}
                Some(v) => {
                    let s = v.as_str().filter(|s| matches!(*s, "tiles" | "ign")).ok_or("\"terrain_source\" is tiles or ign")?;
                    out.insert("terrain_source".into(), json!(s));
                }
            }
            match p.get("reach") {
                None | Some(Value::Null) => {}
                Some(v) => {
                    let r = v.as_f64().filter(|r| r.is_finite()).ok_or("\"reach\" is a number of metres")?;
                    out.insert("reach".into(), json!(r.clamp(500.0, 3000.0).round() as u64));
                }
            }
            if out.is_empty() {
                return Err("nothing to set: give below, follow, guessed, walk, reach, imagery, terrain, terrain_source or select".into());
            }
            Value::Object(out)
        }
        "view3d.export" => return export(p, cx).map(ActionOutput::value),
        "view3d.mode" => {
            let m = mapache_editor::str_param(p, "mode")?;
            if !matches!(m, "shaded" | "color" | "wireframe") {
                return Err(format!("unknown mode \"{m}\" (shaded, color or wireframe)"));
            }
            json!({ "mode": m })
        }
        _ => return Err(format!("unknown action: {id}")),
    };
    Ok(ActionOutput::show(value))
}

fn export(p: &Value, cx: &ActionContext) -> Result<Value, String> {
    use crate::export::{self, Format};
    let path = mapache_editor::str_param(p, "path")?;
    let format = match p.get("format").and_then(Value::as_str) {
        Some("gltf" | "glb") => Format::Gltf,
        Some("obj") => Format::Obj,
        Some(f) => return Err(format!("unknown format \"{f}\" (gltf or obj)")),
        None if path.to_lowercase().ends_with(".obj") => Format::Obj,
        None => Format::Gltf,
    };
    let ds = cx.ds.ok_or("no data to export: open or download some first")?;
    let at = match mapache_editor::latlon_param(p, "at")? {
        None => selection_middle(cx).or_else(|| {
            let b = ds.data_bbox();
            (!b.is_empty()).then(|| [b.center().lat(), b.center().lon()])
        }),
        Some(a) => Some([a.lat(), a.lon()]),
    }
    .ok_or("no data to export")?;
    let reach = match p.get("reach") {
        None | Some(Value::Null) => 500.0,
        Some(v) => v.as_f64().filter(|r| r.is_finite() && *r > 0.0).ok_or("\"reach\" is a number of metres")?.min(3000.0),
    };
    let layers: Option<Vec<String>> = match p.get("layers") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_array().and_then(|a| a.iter().map(|x| x.as_str().map(str::to_string)).collect()).ok_or("\"layers\" is a list of layer ids")?),
    };
    let below = p.get("below").and_then(Value::as_bool).unwrap_or(false);
    let terrain = match p.get("terrain") {
        None | Some(Value::Null) | Some(Value::Bool(false)) => None,
        Some(Value::Bool(true)) => Some(crate::terrain::Source::Tiles),
        Some(v) => Some(v.as_str().and_then(crate::terrain::Source::parse).ok_or("\"terrain\" is true, tiles or ign")?),
    };
    if terrain.is_some() && !mapache_io::osm_auth::on_earth(cx.ds.and_then(|d| d.server.as_deref())) {
        return Err("the terrain is of real places, and this map's aren't: export without it".into());
    }
    let source = cx.meshes.ok_or("the 3D layers can't be reached here")?;
    let origin = mapache_core::LatLon::from_degrees(at[0], at[1]);
    let tile = 200.0;
    let n = (reach / tile).ceil() as i32;
    let mut jobs = Vec::new();
    for i in -n..n {
        for j in -n..n {
            let min = [(i as f64 * tile).max(-reach), (j as f64 * tile).max(-reach)];
            let max = [((i + 1) as f64 * tile).min(reach), ((j + 1) as f64 * tile).min(reach)];
            let area = mapache_editor::module::Area3d { origin, min, max, below, far: false, relief: terrain.is_some() };
            jobs.extend(source(&area, &|l| layers.as_ref().is_none_or(|ls| ls.iter().any(|x| x == l))));
        }
    }
    use rayon::prelude::*;
    let mut meshes: Vec<mapache_editor::module::Mesh3d> = jobs.into_par_iter().filter_map(|j| std::panic::catch_unwind(std::panic::AssertUnwindSafe(j)).ok()).flatten().collect();
    if let Some(source) = terrain {
        use crate::terrain::{apply, load, surface, Ground};
        let whole = mapache_editor::module::Area3d { origin, min: [-reach, -reach], max: [reach, reach], below, far: false, relief: true };
        let sampler = load(&whole.bbox(200.0), source)?;
        let datum = sampler.elevation(origin).ok_or("elevation: none where the export is")?;
        let g = Ground { sampler, origin, datum };
        let step = if reach <= 1000.0 { 10.0 } else if reach <= 2000.0 { 20.0 } else { 40.0 };
        apply(&mut meshes, &g, step);
        if layers.as_ref().is_none_or(|ls| ls.iter().any(|x| x == "terrain")) {
            meshes.push(surface(&whole, &g, step));
        }
    }
    let mut out = export::write(&meshes, std::path::Path::new(path), format)?;
    if let Some(s) = terrain {
        out["terrain"] = json!(s.name());
    }
    out["at"] = json!(at);
    out["reach"] = json!(reach);
    Ok(out)
}

fn selection_middle(cx: &ActionContext) -> Option<[f64; 2]> {
    let b = cx.ds?.bbox_of(cx.selection);
    (!b.is_empty()).then(|| [b.center().lat(), b.center().lon()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_are_checked_and_the_reach_kept_within_bounds() {
        let presets = mapache_presets::PresetIndex::default();
        let ignored = Default::default();
        let cx = ActionContext { ds: None, selection: &[], presets: &presets, ignored: &ignored, references: &[], meshes: None };
        let out = run("view3d.options", &json!({ "reach": 10000, "walk": true }), &cx).unwrap();
        assert!(out.show);
        assert_eq!(out.value, json!({ "reach": 3000, "walk": true }));
        assert_eq!(run("view3d.options", &json!({ "reach": 1500 }), &cx).unwrap().value, json!({ "reach": 1500 }));
        assert!(run("view3d.options", &json!({ "reach": "far" }), &cx).is_err());
        assert!(run("view3d.options", &json!({}), &cx).is_err());
        assert!(run("view3d.layers", &json!({ "road": true }), &cx).is_err());
    }
}
