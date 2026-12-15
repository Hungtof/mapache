use mapache_core::Prim;
use mapache_editor::module::{ActionContext, ActionOutput};
use mapache_editor::ActionSpec;
use serde_json::{json, Map, Value};

use crate::{checks, extend, generate, language, report, Compiled};
use mapache_packs::manage::{installed_pack, installed_packs, packs_param};

fn spec(id: &str, name: &str, desc: &str, params: &[(&str, &str, bool)], access: &[&str]) -> ActionSpec {
    ActionSpec {
        access: access.iter().map(|s| s.to_string()).collect(),
        scripts_only: matches!(id, "ontology.check" | "ontology.classify"),
        ..ActionSpec::new(id, name, "Ontologies", "clipboard-check", desc, params)
    }
}

use mapache_tools::str_param;

fn objects(p: &Value, cx: &ActionContext) -> Result<Vec<Prim>, String> {
    let ds = cx.ds.ok_or("Open or create a layer first")?;
    mapache_tools::prims_param(ds, cx.selection, p, "ids")
}

fn finding_json(f: &checks::Finding, c: &Compiled) -> Value {
    json!({ "code": f.code, "severity": f.severity, "element": f.element, "class": f.class.map(|i| &c.classes[i].id), "rule": f.rule, "key": f.key, "message": f.message, "detail": f.detail, "fix": f.fix })
}

const ISSUES_LIMIT: usize = 1000;

fn check_action(p: &Value, cx: &ActionContext) -> Result<Value, String> {
    let ds = cx.ds.ok_or("Open or create a layer first")?;
    let packs = packs_param(p, "packs")?;
    let objects: Vec<Prim> = match p.get("scope").and_then(Value::as_str) {
        None | Some("all") => report::tagged(ds, ds.prims()),
        Some("changes") => {
            let c = ds.changes();
            report::tagged(ds, c.created.into_iter().chain(c.modified))
        }
        Some("selection") => objects(p, cx)?,
        Some(s) => return Err(format!("unknown scope \"{s}\" (use \"all\", \"changes\" or \"selection\")")),
    };
    let lang = language();
    let r = report::report(ds, &objects, &packs, &lang);
    let limit = p.get("limit").and_then(Value::as_u64).map_or(ISSUES_LIMIT, |n| n as usize);
    let issues: Vec<Value> = r
        .findings
        .iter()
        .take(limit)
        .map(|(pack, q, f)| {
            let c = packs.iter().find(|c| c.id() == pack).expect("a pack of the report");
            let mut v = finding_json(f, c);
            v["pack"] = json!(pack);
            v["ids"] = json!([ds.osm_id(*q).to_string()]);
            v
        })
        .collect();
    let mut out = report_json(ds, &r, limit);
    out.insert("objects".into(), json!(r.objects));
    out.insert("issues".into(), json!(issues));
    out.insert("issues_total".into(), json!(r.findings.len()));
    Ok(Value::Object(out))
}

pub fn report_json(ds: &mapache_core::DataSet, r: &report::Report, limit: usize) -> Map<String, Value> {
    let ids = |v: &[Prim]| ds.id_strings(v.iter().copied());
    let classes: Vec<Value> = r
        .classes
        .iter()
        .map(|c| {
            let keys: Map<String, Value> = c.keys.iter().map(|(k, v)| (k.clone(), json!(v.len()))).collect();
            json!({ "pack": c.pack, "class": c.class, "label": c.label, "objects": c.objects.len(), "fitting": c.objects.len() - c.unfit.len(), "keys": keys })
        })
        .collect();
    let elements: Map<String, Value> = r
        .elements
        .iter()
        .map(|e| (serde_json::to_value(e.element).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default(), json!({ "findings": e.findings, "objects": e.objects.len(), "label": e.element.label(), "ids": ids(&e.objects).into_iter().take(limit).collect::<Vec<_>>() })))
        .collect();
    let ratings: Vec<Value> = r
        .ratings
        .iter()
        .map(|x| json!({ "pack": x.pack, "profile": x.profile, "levels": x.levels.iter().map(|(l, v)| (l.to_string(), json!(v.len()))).collect::<Map<String, Value>>(), "impassable": x.impassable.len() }))
        .collect();
    let mut out = Map::new();
    out.insert("classes".into(), json!(classes));
    out.insert("elements".into(), Value::Object(elements));
    out.insert("ratings".into(), json!(ratings));
    out
}

fn classify_action(p: &Value, cx: &ActionContext) -> Result<Value, String> {
    let ds = cx.ds.ok_or("Open or create a layer first")?;
    let prims = objects(p, cx)?;
    let packs = packs_param(p, "pack")?;
    let lang = language();
    Ok(Value::Array(
        prims
            .iter()
            .map(|&q| {
                let per: Vec<Value> = packs
                    .iter()
                    .filter_map(|c| {
                        let (cl, found) = checks::evaluate(c, ds, q, &lang);
                        let ratings = crate::assess::rate(c, ds, q, &lang);
                        let near = c.near(ds, q, &cl);
                        if cl.all.is_empty() && cl.wrong_geometry.is_empty() && ratings.is_empty() && near.is_empty() {
                            return None;
                        }
                        let profiles = c.assessment.as_ref().map(|a| a.profiles.clone()).unwrap_or_default();
                        let ids = |v: &[usize]| v.iter().map(|&i| c.classes[i].id.clone()).collect::<Vec<_>>();
                        Some(json!({
                            "pack": c.id(),
                            "classes": ids(&cl.all),
                            "best": cl.best.iter().map(|&i| json!({ "id": c.classes[i].id, "chain": c.chain(i, &lang) })).collect::<Vec<_>>(),
                            "wrong_geometry": ids(&cl.wrong_geometry),
                            "near": near.iter().map(|n| json!({ "id": c.classes[n.class].id, "missing": n.failing.iter().map(|&j| c.classes[n.class].conditions[j].to_string()).collect::<Vec<_>>() })).collect::<Vec<_>>(),
                            "findings": found.iter().map(|f| finding_json(f, c)).collect::<Vec<_>>(),
                            "ratings": ratings.iter().map(|r| json!({
                                "profile": profiles[r.profile].id, "level": r.level, "impassable": r.impassable,
                                "said": r.said.iter().map(|x| json!({ "rule": x.rule, "category": x.category, "level": x.level, "impassable": x.impassable, "impact": x.impact, "confidence": x.confidence })).collect::<Vec<_>>(),
                            })).collect::<Vec<_>>(),
                        }))
                    })
                    .collect();
                json!({ "id": ds.osm_id(q).to_string(), "packs": per })
            })
            .collect(),
    ))
}

pub fn specs() -> Vec<ActionSpec> {
    vec![
        spec("ontology.export", "Export a pack as OWL", "An installed pack as OWL + SHACL in Turtle (mapache: terms for what neither says), written to a file or returned; not for packs whose licence forbids derivatives", &[("id", "pack id", true), ("path", "the file to write; default: the text is returned", false), ("merged", "true: a pack that extends another, resolved over its base (else as written, its base imported)", false)], &["files"]),
        spec("ontology.generate", "Make a pack of classes", "Build a pack from the offline OSM wiki (\"wiki\") or the presets in use (\"presets\") and install it", &[("source", "\"wiki\" or \"presets\"", true)], &["files"]),
        spec("ontology.classify", "Classify with packs", "Which classes of each pack the objects belong to, what doesn't fit, and the classes they nearly belong to with the conditions they miss", &[("ids", "list of ids (\"n1\", \"w-2\"); defaults to the selection", false), ("pack", "a pack id; default: the enabled packs", false)], &[]),
        spec("ontology.check", "Check against packs", "Check objects against packs: the issues, and per class how many objects there are, how many fit and the keys at fault", &[("scope", "\"all\" (default), \"changes\" or \"selection\"", false), ("ids", "with scope selection: list of ids; default the selection", false), ("packs", "pack ids; default: the enabled packs", false), ("limit", "issues listed at most (default 1000); the counts take in all", false)], &[]),
    ]
}

pub fn run(id: &str, p: &Value, cx: &ActionContext) -> Result<ActionOutput, String> {
    match id {
        "ontology.export" => {
            let id = str_param(p, "id")?;
            let installed = installed_packs()?;
            let pack = installed_pack(&installed, id)?;
            let ttl = if p.get("merged").and_then(Value::as_bool).unwrap_or(false) {
                crate::export::to_turtle(&extend::resolve(&pack, &installed)?.pack, None)?
            } else {
                crate::export::to_turtle(&pack, extend::base_of(&pack, &installed)?)?
            };
            match p.get("path").and_then(Value::as_str) {
                Some(path) => {
                    mapache_io::atomic::write_bytes(std::path::Path::new(path), mapache_io::atomic::Keep::Durable, ttl.as_bytes())?;
                    Ok(ActionOutput::value(json!({ "path": path })))
                }
                None => Ok(ActionOutput::value(json!({ "text": ttl }))),
            }
        }
        "ontology.generate" => {
            let (pack, report) = match str_param(p, "source")? {
                "wiki" => generate::from_wiki(&mapache_editor::config::load_wiki_pack().ok_or("Download the OSM wiki for offline use first")?),
                "presets" => (generate::from_presets(cx.presets), Vec::new()),
                s => return Err(format!("unknown source \"{s}\" (use \"wiki\" or \"presets\")")),
            };
            let done = mapache_packs::manage::install_made(&pack, &format!("generated:{}", str_param(p, "source")?), report)?;
            Ok(if done.refresh { ActionOutput::refresh(done.value) } else { ActionOutput::value(done.value) })
        }
        "ontology.classify" => classify_action(p, cx).map(ActionOutput::value),
        "ontology.check" => check_action(p, cx).map(ActionOutput::value),
        _ => Err(format!("unknown action: {id}")),
    }
}
