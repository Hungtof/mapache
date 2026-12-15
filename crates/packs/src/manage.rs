use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};

use serde_json::{json, Value};

use crate::catalog;
use crate::compile::Compiled;
use crate::extend;
use crate::folder;
use crate::pack::{Pack, FORMAT, OLD_FORMAT};
use crate::store;

pub type Packs = Arc<Vec<Arc<Compiled>>>;

static PACKS: RwLock<Option<Packs>> = RwLock::new(None);
static LOADING: Mutex<()> = Mutex::new(());
static LANG: RwLock<String> = RwLock::new(String::new());
static ROOT: RwLock<Option<PathBuf>> = RwLock::new(None);

pub fn set_language(lang: &str) {
    if let Ok(mut l) = LANG.write() {
        *l = lang.to_string();
    }
    if let Ok(mut l) = LISTED.write() {
        *l = None;
    }
}

pub fn language() -> String {
    LANG.read().map(|l| if l.is_empty() { "en".to_string() } else { l.clone() }).unwrap_or_else(|_| "en".into())
}

pub fn set_root(dir: Option<PathBuf>) {
    if let Ok(mut r) = ROOT.write() {
        *r = dir;
    }
    reload();
}

pub fn root() -> Result<PathBuf, String> {
    ROOT.read().ok().and_then(|r| r.clone()).or_else(|| mapache_io::config_dir().map(|d| d.join("packs"))).ok_or_else(|| "no config folder".to_string())
}

pub fn reload() {
    if let Ok(mut a) = ALL.write() {
        *a = None;
    }
    if let Ok(mut r) = RUN.write() {
        *r = None;
    }
    if let Ok(mut p) = PACKS.write() {
        *p = None;
    }
    if let Ok(mut r) = LOCAL_RULES.write() {
        *r = None;
    }
    if let Ok(mut l) = LISTED.write() {
        *l = None;
    }
}

pub type Converted = (Pack, Vec<String>, &'static str);

pub type Importer = fn(text: &str, at: &str, format: Option<&str>, id: &str, mapping: Option<&str>) -> Result<Converted, String>;

static IMPORTER: RwLock<Option<Importer>> = RwLock::new(None);

pub fn set_importer(f: Option<Importer>) {
    if let Ok(mut i) = IMPORTER.write() {
        *i = f;
    }
}

static MAPCSS_IMPORTER: RwLock<Option<Importer>> = RwLock::new(None);

pub fn set_mapcss_importer(f: Option<Importer>) {
    if let Ok(mut i) = MAPCSS_IMPORTER.write() {
        *i = f;
    }
}

fn is_mapcss(at: &str, format: Option<&str>) -> bool {
    format == Some("mapcss") || (format.is_none() && at.to_ascii_lowercase().ends_with(".mapcss"))
}

pub fn can_convert() -> bool {
    IMPORTER.read().ok().and_then(|i| *i).is_some()
}

pub fn needs_converter(format: &str) -> bool {
    !matches!(format, "native" | "mapcss" | JOSM_PRESETS)
}

pub fn is_native(text: &str) -> bool {
    let t = text.trim_start_matches('\u{feff}').trim_start();
    t.starts_with('{') && (t.contains(&format!("\"{FORMAT}\"")) || t.contains(&format!("\"{OLD_FORMAT}\"")))
}

#[derive(Clone, Debug)]
pub struct Listed {
    pub id: String,
    pub name: String,
    pub version: String,
    pub licence: String,
    pub attribution: String,
    pub source: String,
    pub classes: usize,
    pub rules: usize,
    pub enabled: bool,
    pub catalog: Option<String>,
    pub report: Vec<String>,
    pub extends: Option<String>,
    pub inside: Option<String>,
    pub changes: usize,
    pub problem: Option<String>,
    pub broken: bool,
    pub modified: bool,
    pub watched: bool,
    pub reload_error: Option<String>,
    pub default: bool,
    pub backup: bool,
    pub newer: Option<String>,
}

pub fn default_entries() -> Vec<catalog::Entry> {
    catalog::bundled().entries.into_iter().filter(|e| e.default && e.format == "native").collect()
}

pub fn defaults_base() -> String {
    let v = mapache_io::api::version();
    let at = if v.ends_with(|c: char| c.is_ascii_alphabetic()) { format!("v{v}") } else { "main".to_string() };
    catalog::REMOTE.replace("/main/", &format!("/{at}/"))
}

fn greet_defaults(dir: &Path) {
    let file = dir.join("defaults.json");
    let mut seen: Vec<String> = store::read_json(&file).unwrap_or_default();
    let new: Vec<String> = default_entries().into_iter().map(|e| e.id).filter(|id| !seen.contains(id)).collect();
    if new.is_empty() {
        return;
    }
    for id in &new {
        let _ = store::set_enabled(dir, id, true);
    }
    seen.extend(new);
    let _ = store::write_json(&file, &seen);
}

fn bundled_defaults() -> &'static [Pack] {
    static PACKS: std::sync::OnceLock<Vec<Pack>> = std::sync::OnceLock::new();
    PACKS.get_or_init(|| default_entries().iter().filter_map(|e| catalog::read_bundled(e).ok()).collect())
}

#[cfg(any(test, feature = "testkit"))]
pub fn defaults_off() {
    for e in default_entries() {
        let _ = enable(&e.id, false);
    }
}

pub fn enabled_presets(lang: &str) -> Vec<mapache_presets::Pack> {
    enabled().iter().filter_map(|c| crate::presets::presets_in(&c.pack, lang)).collect()
}

pub fn bundled_presets(lang: &str) -> Vec<mapache_presets::Pack> {
    static RUN: std::sync::OnceLock<Vec<Pack>> = std::sync::OnceLock::new();
    let run = RUN.get_or_init(|| {
        let packs = bundled_defaults();
        let on: Vec<String> = packs.iter().map(|p| p.id.clone()).collect();
        extend::running(packs, &on).packs
    });
    run.iter().filter_map(|p| crate::presets::presets_in(p, lang)).collect()
}

struct All {
    packs: Vec<Pack>,
    metas: Vec<store::Installed>,
    changed: Vec<String>,
    broken: store::Broken,
    backups: Vec<String>,
}

static ALL: RwLock<Option<Arc<All>>> = RwLock::new(None);

fn all(dir: &Path) -> Arc<All> {
    if let Some(a) = ALL.read().ok().and_then(|a| a.clone()) {
        return a;
    }
    greet_defaults(dir);
    let (read, broken) = store::installed(dir);
    let changed = read.iter().filter(|r| r.changed).map(|r| r.pack.id.clone()).collect();
    let (mut packs, mut metas): (Vec<Pack>, Vec<store::Installed>) = read.into_iter().map(|r| (r.pack, r.meta)).unzip();
    let mut backups = Vec::new();
    for e in default_entries() {
        if packs.iter().any(|p| p.id == e.id) {
            continue;
        }
        if let Some(p) = bundled_defaults().iter().find(|p| p.id == e.id).cloned() {
            metas.push(store::Installed { source: "default".into(), version: p.version.clone(), licence: p.licence.clone(), catalog: Some(e.id.clone()), ..Default::default() });
            backups.push(e.id.clone());
            packs.push(p);
        }
    }
    let a = Arc::new(All { packs, metas, changed, broken, backups });
    if let Ok(mut x) = ALL.write() {
        *x = Some(a.clone());
    }
    a
}

static RUN: RwLock<Option<Arc<extend::Running>>> = RwLock::new(None);

fn run(dir: &Path) -> Arc<extend::Running> {
    if let Some(r) = RUN.read().ok().and_then(|r| r.clone()) {
        return r;
    }
    let a = all(dir);
    let mut r = extend::running(&a.packs, &store::enabled(dir));
    let packs: Packs = Arc::new(std::mem::take(&mut r.packs).into_iter().map(|p| Arc::new(Compiled::new(p))).collect());
    if let Ok(mut p) = PACKS.write() {
        *p = Some(packs);
    }
    let r = Arc::new(r);
    if let Ok(mut x) = RUN.write() {
        *x = Some(r.clone());
    }
    r
}

static LISTED: RwLock<Option<Arc<Vec<Listed>>>> = RwLock::new(None);

pub fn listed() -> Arc<Vec<Listed>> {
    if let Some(l) = LISTED.read().ok().and_then(|l| l.clone()) {
        return l;
    }
    let lang = language();
    let mut list: Vec<Listed> = Vec::new();
    if let Ok(dir) = root() {
        let a = all(&dir);
        let on = store::enabled(&dir);
        let defaults = default_entries();
        let run = run(&dir);
        for (p, m) in a.packs.iter().zip(a.metas.iter().cloned()) {
            if extend::is_local(&p.id) {
                continue;
            }
            let changes = a.packs.iter().find(|l| l.id == extend::local_of(&p.id)).map_or(0, |l| l.rules.len() + l.checks.len());
            let default = defaults.iter().find(|e| e.id == p.id);
            let backup = a.backups.contains(&p.id);
            let modified = !backup && a.changed.contains(&p.id);
            list.push(Listed {
                default: default.is_some(),
                backup,
                newer: default.filter(|e| modified && e.version != p.version).map(|e| e.version.clone()),
                watched: m.catalog.is_none() && store::is_local(&m.source),
                modified,
                report: store::report(&dir, &p.id),
                reload_error: m.reload_error,
                extends: run.extends.get(&p.id).cloned(),
                inside: run.inside.get(&p.id).cloned(),
                changes,
                problem: run.problems.get(&p.id).cloned(),
                broken: false,
                name: p.name.get(&lang).unwrap_or(&p.id).to_string(),
                version: p.version.clone(),
                licence: p.licence.clone(),
                attribution: p.attribution.clone(),
                source: m.source,
                catalog: m.catalog,
                classes: p.classes.len(),
                rules: p.rules.len(),
                enabled: on.contains(&p.id),
                id: p.id.clone(),
            });
        }
        for (id, why) in a.broken.iter().cloned() {
            let m = store::meta(&dir, &id).unwrap_or_default();
            if let Some(l) = list.iter_mut().find(|l| l.id == id) {
                l.problem = Some(why);
                l.broken = true;
                continue;
            }
            list.push(Listed {
                default: false,
                backup: false,
                newer: None,
                name: id.clone(),
                version: m.version,
                licence: m.licence,
                attribution: String::new(),
                source: m.source,
                classes: 0,
                rules: 0,
                enabled: on.contains(&id),
                catalog: m.catalog,
                report: Vec::new(),
                extends: None,
                inside: None,
                changes: 0,
                problem: Some(why),
                broken: true,
                modified: true,
                watched: false,
                reload_error: m.reload_error,
                id,
            });
        }
        list.sort_by(|a, b| a.id.cmp(&b.id));
    }
    let list = Arc::new(list);
    if let Ok(mut l) = LISTED.write() {
        *l = Some(list.clone());
    }
    list
}

pub fn enabled() -> Packs {
    if let Some(p) = PACKS.read().ok().and_then(|p| p.clone()) {
        return p;
    }
    let _one = LOADING.lock();
    if let Some(p) = PACKS.read().ok().and_then(|p| p.clone()) {
        return p;
    }
    if let Ok(mut r) = RUN.write() {
        *r = None;
    }
    let _ = root().map(|dir| run(&dir));
    if let Some(p) = PACKS.read().ok().and_then(|p| p.clone()) {
        return p;
    }
    let packs: Packs = Arc::new(Vec::new());
    if let Ok(mut p) = PACKS.write() {
        *p = Some(packs.clone());
    }
    packs
}

pub fn installed_packs() -> Result<Vec<Pack>, String> {
    Ok(all(&root()?).packs.clone())
}

pub fn installed_pack(packs: &[Pack], id: &str) -> Result<Pack, String> {
    packs.iter().find(|p| p.id == id).cloned().ok_or_else(|| format!("no pack {id}"))
}

pub fn packs_param(p: &Value, name: &str) -> Result<Packs, String> {
    let ids: Vec<String> = match p.get(name) {
        None | Some(Value::Null) => return Ok(enabled()),
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        Some(_) => return Err(format!("\"{name}\" is a pack id or a list of them")),
    };
    let installed = installed_packs()?;
    ids.iter()
        .map(|id| {
            let r = extend::resolve(&installed_pack(&installed, id)?, &installed).map_err(|e| format!("{id}: {e}"))?;
            Ok(Arc::new(Compiled::new(r.pack)))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(Arc::new)
}

pub fn list_json() -> Value {
    json!({
        "packs": listed().iter().map(|p| json!({
            "id": p.id, "name": p.name, "version": p.version, "licence": p.licence,
            "attribution": p.attribution, "source": p.source, "catalog": p.catalog, "classes": p.classes, "rules": p.rules,
            "enabled": p.enabled, "report": p.report, "extends": p.extends, "in": p.inside, "problem": p.problem,
            "broken": p.broken, "modified": p.modified, "watched": p.watched, "reload_error": p.reload_error,
            "default": p.default, "backup": p.backup, "newer": p.newer, "changes": p.changes,
        })).collect::<Vec<_>>(),
    })
}

pub fn get_json(id: &str, merged: bool) -> Result<Value, String> {
    let installed = installed_packs()?;
    let pack = installed_pack(&installed, id)?;
    let pack = if merged { extend::resolve(&pack, &installed)?.pack } else { pack };
    serde_json::to_value(&pack).map_err(|e| e.to_string())
}

pub fn catalog_json(refresh: bool) -> Result<Value, String> {
    let error = if refresh { catalog::refresh().err() } else { None };
    let (cat, origin) = catalog::current();
    let dir = root()?;
    let a = all(&dir);
    let installed: Vec<(&Pack, &store::Installed)> = a.packs.iter().zip(&a.metas).collect();
    let on = store::enabled(&dir);
    let lang = language();
    let importer = can_convert();
    let entries: Vec<Value> = cat
        .entries
        .iter()
        .map(|e| {
            let have = installed.iter().find(|(pk, m)| m.catalog.as_deref() == Some(&e.id) || pk.id == e.id);
            json!({
                "id": e.id, "name": e.name.get(&lang).unwrap_or(&e.id), "description": e.description.get(&lang),
                "licence": e.licence, "permissive": catalog::permissive(&e.licence), "attribution": e.attribution,
                "format": e.format, "version": e.version, "homepage": e.homepage,
                "installable": e.format == "native" || importer,
                "installed": have.map(|(pk, _)| pk.version.clone()), "enabled": on.contains(&e.id),
                "update": have.is_some_and(|(pk, _)| pk.version != e.version), "default": e.default,
            })
        })
        .collect();
    Ok(json!({ "origin": origin, "error": error, "entries": entries }))
}

fn absolute(at: &str) -> String {
    if store::is_local(at) { std::fs::canonicalize(at).map_or_else(|_| at.to_string(), |p| p.to_string_lossy().into_owned()) } else { at.to_string() }
}

fn slug(name: &str) -> String {
    let name = std::path::Path::new(name.trim_end_matches(['/', '\\'])).file_name().map_or_else(|| name.to_string(), |f| f.to_string_lossy().into_owned());
    mapache_io::url::file_slug(&name, &[".ttl", ".owl", ".rdf", ".xml", ".json", ".jsonld", ".validator.mapcss", ".mapcss"], "pack")
}

#[derive(Debug)]
pub struct Done {
    pub value: Value,
    pub refresh: bool,
}

struct Got {
    pack: Pack,
    files: Vec<(String, String)>,
    originals: Vec<(String, String)>,
    report: Vec<String>,
    file: bool,
}

fn native(files: Vec<(String, String)>) -> Result<Got, String> {
    let mut pack = folder::from_files(&files)?;
    if pack.format == OLD_FORMAT {
        pack.name_rules();
        pack.validate()?;
        return Ok(Got { pack, files: Vec::new(), originals: Vec::new(), report: Vec::new(), file: false });
    }
    Ok(Got { pack, files, originals: Vec::new(), report: Vec::new(), file: false })
}

fn converted(text: &str, at: &str, format: Option<&str>, id: &str, mapping: Option<&str>) -> Result<Got, String> {
    if format == Some(JOSM_PRESETS) || (format.is_none() && crate::import_josm::is_josm_presets(text)) {
        let (pack, report) = crate::import_josm::import(text, id)?;
        return Ok(Got { pack, files: Vec::new(), originals: vec![("original.xml".to_string(), text.to_string())], report, file: true });
    }
    let file = is_mapcss(at, format);
    let f = if file {
        MAPCSS_IMPORTER.read().ok().and_then(|i| *i).ok_or_else(|| format!("{at}: MapCSS can't be read here"))?
    } else {
        IMPORTER.read().ok().and_then(|i| *i).ok_or_else(|| format!("{at}: not in Mapache's pack format; turn on the Ontologies module to convert OWL + SHACL or JSON Schema"))?
    };
    let (pack, report, ext) = f(text, at, format, id, mapping)?;
    let mut originals = vec![(format!("original.{ext}"), text.to_string())];
    if let Some(m) = mapping {
        originals.push(("mapping.json".to_string(), m.to_string()));
    }
    Ok(Got { pack, files: Vec::new(), originals, report, file })
}

pub const JOSM_PRESETS: &str = "josm-presets";

const NO_LICENCE: &str = "no stated licence";
const ACCEPT: &str = ": pass accept_licence to download it for your own use";

fn needs_acceptance(id: &str, licence: &str) -> String {
    format!("{id} is under {}{ACCEPT}", if licence.is_empty() { NO_LICENCE } else { licence })
}

pub fn needs_acceptance_of(e: &str) -> Option<(String, String)> {
    let (id, l) = e.strip_suffix(ACCEPT)?.split_once(" is under ")?;
    Some((id.to_string(), if l == NO_LICENCE { String::new() } else { l.to_string() }))
}

pub fn install(p: &Value) -> Result<Done, String> {
    if let Some(id) = p.get("restore").and_then(Value::as_str) {
        let mut done = restore(id)?;
        done.value["restored"] = Value::Bool(true);
        return Ok(done);
    }
    let Some(old) = p.get("reload").and_then(Value::as_str) else { return install_now(p) };
    let dir = root()?;
    match install_now(p) {
        Ok(mut out) => {
            let new = out.value["id"].as_str().unwrap_or_default().to_string();
            if new != old && store::metas(&dir).iter().any(|(id, _)| id == old) {
                if store::enabled(&dir).iter().any(|x| x == old) {
                    store::set_enabled(&dir, &new, true)?;
                    out.refresh = true;
                }
                store::remove(&dir, old)?;
                reload();
            }
            out.value["reloaded"] = Value::Bool(true);
            Ok(out)
        }
        Err(e) => {
            let files: Vec<&str> = ["path", "mapping"].iter().filter_map(|k| p.get(*k).and_then(Value::as_str)).collect();
            let at = store::modified(&files);
            store::set_meta(&dir, old, |m| {
                m.reload_error = Some(e.clone());
                m.modified = at.or(m.modified);
            })?;
            reload();
            Err(format!("{old} couldn't be reloaded: {e}"))
        }
    }
}

fn install_now(p: &Value) -> Result<Done, String> {
    let accept = p.get("accept_licence").and_then(Value::as_bool).unwrap_or(false);
    let format = p.get("format").and_then(Value::as_str);
    let read = |at: &str| -> Result<String, String> {
        if at.starts_with("https://") || at.starts_with("http://") { catalog::download(at) } else { std::fs::read_to_string(at).map_err(|e| format!("{at}: {e}")) }
    };
    let (mut got, entry, source, check_licence) = if let Some(id) = p.get("id").and_then(Value::as_str) {
        let (cat, origin) = catalog::current();
        let e = cat.entry(id).cloned().ok_or_else(|| format!("no pack {id} in the catalog"))?;
        if let Some(d) = default_entries().into_iter().find(|d| d.id == e.id) {
            return install_default(&d, &root()?);
        }
        if !catalog::permissive(&e.licence) && !accept {
            return Err(needs_acceptance(&e.id, &e.licence));
        }
        let got = if e.format == "native" && e.mapping.is_none() {
            native(catalog::native_files(&e, origin)?)?
        } else {
            let text = catalog::fetch(&e.url, origin)?;
            let mapping = e.mapping.as_ref().map(|m| catalog::fetch(m, origin)).transpose()?;
            let mut got = converted(&text, &e.url, Some(&e.format), &e.id, mapping.as_deref())?;
            let pk = &mut got.pack;
            pk.id = e.id.clone();
            pk.licence = e.licence.clone();
            pk.version = e.version.clone();
            if pk.name.is_empty() || pk.name.get("en") == Some(&e.id) || e.format == "jsonschema-osw" {
                pk.name = e.name.clone();
            }
            if pk.attribution.is_empty() {
                pk.attribution = e.attribution.clone();
            }
            if pk.homepage.is_empty() {
                pk.homepage = e.homepage.clone();
            }
            got
        };
        let source = if e.url.starts_with("http") { e.url.clone() } else { format!("catalog:{}", e.url) };
        (got, Some(e), source, false)
    } else {
        let (at, remote) = match (p.get("url").and_then(Value::as_str), p.get("path").and_then(Value::as_str)) {
            (Some(u), _) => (u, true),
            (None, Some(path)) => (path, false),
            _ => return Err("missing \"id\", \"url\" or \"path\"".into()),
        };
        let mapping = p.get("mapping").and_then(Value::as_str).map(read).transpose()?;
        let got = if !remote && std::path::Path::new(at).is_dir() {
            native(folder::files(std::path::Path::new(at))?)?
        } else {
            let text = read(at)?;
            if mapping.is_none() && (format == Some("native") || (format.is_none() && is_native(&text))) {
                native(vec![("pack.json".to_string(), text)])?
            } else {
                converted(&text, at, format, &slug(at), mapping.as_deref())?
            }
        };
        (got, None, absolute(at), remote)
    };
    if extend::is_local(&got.pack.id) {
        return Err(format!("{}: pack ids starting with {} hold your changes to a pack", got.pack.id, extend::LOCAL_PREFIX));
    }
    if check_licence && !got.file && !catalog::permissive(&got.pack.licence) && !accept {
        return Err(needs_acceptance(&got.pack.id, &got.pack.licence));
    }
    let mut installed = installed_packs()?;
    if let Some(e) = got.pack.extends.clone()
        && extend::base_of(&got.pack, &installed).is_err()
    {
        if catalog::current().0.entry(&e).is_none() {
            return Err(format!("{} extends {e}: install {e} first", got.pack.id));
        }
        install(&json!({ "id": e, "accept_licence": accept }))?;
        installed = installed_packs()?;
    }
    let new = !installed.iter().any(|x| x.id == got.pack.id);
    installed.retain(|x| x.id != got.pack.id);
    let base = extend::resolve(&got.pack, &installed).map_err(|e| format!("{}: {e}", got.pack.id))?.bases.first().cloned();
    let dir = root()?;
    let mapping_param = p.get("mapping").and_then(Value::as_str).map(absolute);
    let modified = if entry.is_none() && store::is_local(&source) {
        store::modified(&[source.as_str(), mapping_param.as_deref().unwrap_or_default()].into_iter().filter(|f| !f.is_empty()).collect::<Vec<_>>())
    } else {
        None
    };
    let files = std::mem::take(&mut got.files);
    let extra = store::Extra {
        catalog: entry.as_ref().map(|e| e.id.as_str()),
        files,
        originals: got.originals.iter().map(|(n, t)| (n.clone(), t.as_str())).collect(),
        report: got.report.clone(),
        format: format.map(str::to_string),
        mapping: mapping_param,
        modified,
        whole: got.file,
    };
    store::install(&dir, &got.pack, &source, extra)?;
    if p.get("enable").and_then(Value::as_bool) == Some(true) || (got.file && new) {
        store::set_enabled(&dir, &got.pack.id, true)?;
    }
    let on = store::enabled(&dir).contains(&got.pack.id);
    reload();
    let rules = got.pack.rules.len() + got.pack.mapcss.iter().map(|m| m.rules.len()).sum::<usize>();
    let v = json!({ "id": got.pack.id, "classes": got.pack.classes.len(), "rules": rules, "licence": got.pack.licence, "enabled": on, "report": got.report, "base": base });
    Ok(Done { value: v, refresh: on })
}

pub fn install_made(pack: &Pack, source: &str, report: Vec<String>) -> Result<Done, String> {
    let on = keep_made(pack, source, report, false, true)?;
    Ok(Done { value: json!({ "id": pack.id, "classes": pack.classes.len(), "enabled": on }), refresh: on })
}

pub fn keep_made(pack: &Pack, source: &str, report: Vec<String>, turn_on: bool, whole: bool) -> Result<bool, String> {
    let dir = root()?;
    pack.validate()?;
    let first = store::meta(&dir, &pack.id).is_none();
    store::install(&dir, pack, source, store::Extra { report, whole, ..Default::default() })?;
    if first && turn_on {
        store::set_enabled(&dir, &pack.id, true)?;
    }
    reload();
    Ok(store::enabled(&dir).contains(&pack.id))
}

pub fn remove(id: &str, force: bool) -> Result<(), String> {
    if default_entries().iter().any(|e| e.id == id) {
        return Err(format!("{id} is a default pack, which Mapache keeps installed: turn it off instead"));
    }
    if id == LOCAL {
        return Err(format!("{id} holds My rules: turn it off, or delete its rules in Settings → Validation"));
    }
    if !force && let Some(ext) = listed().iter().find(|l| l.extends.as_deref() == Some(id)) {
        return Err(format!("{} extends {id}: it wouldn't run without it (pass force to remove it anyway)", ext.name));
    }
    store::remove(&root()?, id)?;
    discard_changes(id)?;
    reload();
    Ok(())
}

pub fn enable(id: &str, on: bool) -> Result<(), String> {
    let dir = root()?;
    if extend::is_local(id) {
        return Err(format!("{id} holds your changes to a pack: they run with it"));
    }
    if !listed().iter().any(|p| p.id == id) {
        return Err(format!("no pack {id}"));
    }
    store::set_enabled(&dir, id, on)?;
    reload();
    Ok(())
}

fn install_default(e: &catalog::Entry, dir: &Path) -> Result<Done, String> {
    let got = native(catalog::download_files(e, &defaults_base())?)?;
    if got.pack.id != e.id {
        return Err(format!("the default pack {} downloaded as {}", e.id, got.pack.id));
    }
    store::install(dir, &got.pack, "default", store::Extra { catalog: Some(&e.id), files: got.files, ..Default::default() })?;
    let on = store::enabled(dir).contains(&e.id);
    reload();
    Ok(Done { value: json!({ "id": e.id, "classes": got.pack.classes.len(), "rules": got.pack.rules.len(), "licence": got.pack.licence, "enabled": on, "report": [], "base": null }), refresh: on })
}

pub fn keep_defaults() -> Result<Vec<String>, String> {
    let dir = root()?;
    greet_defaults(&dir);
    let mut done = Vec::new();
    for e in default_entries() {
        let due = match store::meta(&dir, &e.id) {
            None => !dir.join(&e.id).join("pack.json").exists(),
            Some(m) => m.source == "default" && m.version != e.version && !store::changed(&dir, &e.id),
        };
        if due {
            install_default(&e, &dir).map_err(|err| format!("{}: {err}", e.id))?;
            done.push(e.id);
        }
    }
    Ok(done)
}

enum Keeping {
    Due(Option<std::time::Instant>),
    Running,
    Done,
}

static KEEPING: Mutex<Keeping> = Mutex::new(Keeping::Due(None));

pub fn defaults_due() -> bool {
    KEEPING.lock().is_ok_and(|k| match *k {
        Keeping::Due(None) => true,
        Keeping::Due(Some(t)) => std::time::Instant::now() >= t,
        _ => false,
    })
}

pub fn keep_defaults_in_background(done: impl FnOnce(Result<Vec<String>, String>) + Send + 'static) {
    if !defaults_due() {
        return;
    }
    if let Ok(mut k) = KEEPING.lock() {
        *k = Keeping::Running;
    }
    std::thread::spawn(move || {
        let r = keep_defaults();
        if let Ok(mut k) = KEEPING.lock() {
            *k = match &r {
                Ok(_) => Keeping::Done,
                Err(_) => Keeping::Due(Some(std::time::Instant::now() + std::time::Duration::from_secs(600))),
            };
        }
        done(r);
    });
}

pub fn restore(id: &str) -> Result<Done, String> {
    let dir = root()?;
    if let Some(e) = default_entries().into_iter().find(|e| e.id == id) {
        return install_default(&e, &dir);
    }
    let m = store::meta(&dir, id).ok_or_else(|| format!("no pack {id}"))?;
    let mut p = if let Some(c) = &m.catalog {
        json!({ "id": c })
    } else if store::is_local(&m.source) {
        json!({ "path": m.source })
    } else if m.source.starts_with("https://") || m.source.starts_with("http://") {
        json!({ "url": m.source })
    } else {
        return Err(format!("{id} was made here ({}): there is nothing to restore it from", m.source));
    };
    p["accept_licence"] = Value::Bool(true);
    if let Some(f) = &m.format {
        p["format"] = Value::String(f.clone());
    }
    if let Some(x) = &m.mapping {
        p["mapping"] = Value::String(x.clone());
    }
    install(&p)
}

fn free_id(dir: &Path, base: &str) -> String {
    let mut id = base.to_string();
    let mut n = 2;
    while dir.join(&id).exists() || default_entries().iter().any(|e| e.id == id) {
        id = format!("{base}-{n}");
        n += 1;
    }
    id
}

fn new_id(dir: &Path, asked: Option<&str>, base: &str) -> Result<String, String> {
    match asked {
        Some(id) if !crate::pack::safe_id(id) => Err(format!("bad pack id {id:?} (letters, digits, - and _ only)")),
        Some(id) if extend::is_local(id) => Err(format!("pack ids starting with {} hold your changes to a pack", extend::LOCAL_PREFIX)),
        Some(id) if dir.join(id).exists() || default_entries().iter().any(|e| e.id == id) => Err(format!("there is a pack {id} already")),
        Some(id) => Ok(id.to_string()),
        None => Ok(free_id(dir, base)),
    }
}

pub fn duplicate(id: &str, asked: Option<&str>, name: Option<&str>) -> Result<Done, String> {
    let dir = root()?;
    let files = if dir.join(id).join("pack.json").is_file() {
        folder::files(&dir.join(id))?
    } else if let Some(e) = default_entries().into_iter().find(|e| e.id == id) {
        catalog::bundled_files(&e)?
    } else {
        return Err(format!("no pack {id}"));
    };
    let new = new_id(&dir, asked, &format!("{id}-copy"))?;
    let mut files = files;
    let manifest = files.iter_mut().find(|(f, _)| f == "pack.json").ok_or_else(|| format!("{id} has no pack.json"))?;
    let mut v: Value = serde_json::from_str(&manifest.1).map_err(|e| format!("{id}'s pack.json: {e}"))?;
    let o = v.as_object_mut().ok_or_else(|| format!("{id}'s pack.json isn't an object"))?;
    o.insert("id".into(), Value::String(new.clone()));
    let name = match (name, o.get("name")) {
        (Some(n), _) => Value::String(n.to_string()),
        (None, Some(Value::Object(m))) => Value::Object(m.iter().map(|(k, t)| (k.clone(), Value::String(format!("{} (copy)", t.as_str().unwrap_or_default())))).collect()),
        (None, Some(Value::String(t))) => Value::String(format!("{t} (copy)")),
        (None, _) => Value::String(new.clone()),
    };
    o.insert("name".into(), name);
    o.remove("iri");
    manifest.1 = serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?;
    let pack = folder::from_files(&files)?;
    store::install(&dir, &pack, &format!("copy:{id}"), store::Extra { files, ..Default::default() })?;
    let was_on = store::enabled(&dir).iter().any(|x| x == id);
    if was_on {
        store::set_enabled(&dir, &new, true)?;
        store::set_enabled(&dir, id, false)?;
    }
    reload();
    Ok(Done { value: json!({ "id": new, "enabled": was_on, "replaces": was_on.then_some(id) }), refresh: was_on })
}

pub fn extend_pack(id: &str, asked: Option<&str>, name: Option<&str>) -> Result<Done, String> {
    let dir = root()?;
    let base = installed_pack(&installed_packs()?, id)?;
    let new = new_id(&dir, asked, &format!("{id}-mine"))?;
    let name = match name {
        Some(n) => crate::pack::Text(std::collections::BTreeMap::from([("en".to_string(), n.to_string())])),
        None => crate::pack::Text(base.name.0.iter().map(|(k, t)| (k.clone(), format!("{t} (mine)"))).collect()),
    };
    let pack = Pack { format: FORMAT.to_string(), id: new.clone(), name, version: "1".to_string(), extends: Some(id.to_string()), ..Default::default() };
    pack.validate()?;
    store::install(&dir, &pack, &format!("extends:{id}"), store::Extra::default())?;
    let on = store::enabled(&dir).iter().any(|x| x == id);
    if on {
        store::set_enabled(&dir, &new, true)?;
    }
    reload();
    Ok(Done { value: json!({ "id": new, "enabled": on, "extends": id }), refresh: on })
}

pub const CHECKS_PACK: &str = "mapache";

#[derive(Clone, Debug, PartialEq)]
pub struct RuleRow {
    pub id: String,
    pub say: String,
    pub file: Option<String>,
    pub severity: Option<crate::pack::Severity>,
    pub off: bool,
    pub set: Option<crate::pack::Severity>,
}

fn described(say: &str, when: Option<&str>) -> String {
    let group = when.and_then(|w| mapache_core::query::Query::parse(w).ok()).and_then(|q| q.groups().first().cloned());
    match (crate::template::Template::parse(say), group) {
        (Ok(t), Some(g)) => t.describe(&g),
        _ => say.to_string(),
    }
}

pub fn pack_rules(id: &str) -> Vec<RuleRow> {
    let Ok(dir) = root() else { return Vec::new() };
    let r = run(&dir);
    let running = enabled();
    let Some(p) = r.unchanged.get(id).or_else(|| running.iter().find(|c| c.id() == id).map(|c| &c.pack)) else { return Vec::new() };
    let a = all(&dir);
    let changes: Vec<&Pack> = r.changes.get(id).into_iter().flatten().filter_map(|l| a.packs.iter().find(|p| &p.id == l)).collect();
    let change = |rule: &str| changes.iter().rev().find_map(|l| l.rules.iter().find(|x| x.id.as_deref() == Some(rule)));
    let lang = language();
    let mut out = Vec::new();
    for rule in p.rules.iter().filter(|x| id == LOCAL || !x.off) {
        let Some(rid) = rule.id.clone() else { continue };
        let say = rule.say.as_ref().and_then(|t| t.get(&lang)).map(|say| described(say, rule.when.as_deref())).or_else(|| rule.when.clone()).unwrap_or_default();
        let c = change(&rid);
        out.push(RuleRow { say, file: None, severity: rule.severity, off: rule.off || c.is_some_and(|c| c.off), set: c.and_then(|c| c.severity), id: rid });
    }
    for m in &p.mapcss {
        for rid in &m.rules {
            let c = change(rid);
            out.push(RuleRow { id: rid.clone(), say: String::new(), file: Some(m.file.clone()), severity: m.severity.get(rid).copied(), off: c.is_some_and(|c| c.off), set: c.and_then(|c| c.severity) });
        }
    }
    out
}

pub fn check_settings() -> BTreeMap<String, crate::pack::CheckSetting> {
    root().map(|d| run(&d).checks.clone()).unwrap_or_default()
}

pub fn pack_check_settings() -> BTreeMap<String, crate::pack::CheckSetting> {
    root().map(|d| run(&d).pack_checks.clone()).unwrap_or_default()
}

pub fn check_changes() -> BTreeMap<String, crate::pack::CheckSetting> {
    let Ok(dir) = root() else { return BTreeMap::new() };
    all(&dir).packs.iter().find(|p| p.id == extend::local_of(CHECKS_PACK)).map(|p| p.checks.clone()).unwrap_or_default()
}

fn changes_of(base: &str) -> Pack {
    let id = extend::local_of(base);
    let a = root().map(|d| all(&d));
    a.ok().and_then(|a| a.packs.iter().find(|p| p.id == id).cloned()).unwrap_or_else(|| Pack {
        format: FORMAT.to_string(),
        name: crate::pack::Text(std::collections::BTreeMap::from([("en".to_string(), format!("My changes to {base}")), ("es".to_string(), format!("Mis cambios a {base}"))])),
        version: "1".to_string(),
        extends: Some(base.to_string()),
        id,
        ..Default::default()
    })
}

fn keep_changes(pack: Pack) -> Result<(), String> {
    let dir = root()?;
    if pack.rules.is_empty() && pack.checks.is_empty() {
        if dir.join(&pack.id).join("pack.json").exists() {
            store::remove(&dir, &pack.id)?;
        }
    } else {
        pack.validate()?;
        store::install(&dir, &pack, "local", store::Extra::default())?;
    }
    reload();
    Ok(())
}

pub fn set_rule(pack: &str, rule: &str, off: bool, severity: Option<crate::pack::Severity>) -> Result<(), String> {
    if !pack_rules(pack).iter().any(|r| r.id == rule) {
        return Err(format!("{pack} has no rule {rule} running"));
    }
    if pack == LOCAL && local_rules().iter().any(|r| r.id.as_deref() == Some(rule)) {
        let mut rules = (*local_rules()).clone();
        if let Some(r) = rules.iter_mut().find(|r| r.id.as_deref() == Some(rule)) {
            r.off = off;
            r.severity = severity;
        }
        return set_local_rules(rules).map(|_| ());
    }
    let dir = root()?;
    let run = run(&dir);
    let holder = run.changes.get(pack).and_then(|ls| ls.iter().rev().find(|l| all(&dir).packs.iter().any(|p| &p.id == *l && p.rules.iter().any(|r| r.id.as_deref() == Some(rule)))));
    let base = holder.and_then(|l| l.strip_prefix(extend::LOCAL_PREFIX)).unwrap_or(pack).to_string();
    let mut p = changes_of(&base);
    p.rules.retain(|r| r.id.as_deref() != Some(rule));
    if off || severity.is_some() {
        let mut r = crate::pack::Rule { id: Some(rule.to_string()), off, ..Default::default() };
        r.severity = severity;
        p.rules.push(r);
    }
    keep_changes(p)
}

pub fn set_check(code: &str, setting: crate::pack::CheckSetting) -> Result<(), String> {
    let mut p = changes_of(CHECKS_PACK);
    p.checks.remove(code);
    if !setting.is_empty() {
        p.checks.insert(code.to_string(), setting);
    }
    keep_changes(p)
}

pub fn discard_changes(id: &str) -> Result<(), String> {
    let dir = root()?;
    let local = extend::local_of(id);
    if dir.join(&local).join("pack.json").exists() {
        store::remove(&dir, &local)?;
        reload();
    }
    Ok(())
}

pub const LOCAL: &str = "local";

static LOCAL_RULES: RwLock<Option<Arc<Vec<crate::pack::Rule>>>> = RwLock::new(None);

pub fn local_rules() -> Arc<Vec<crate::pack::Rule>> {
    if let Some(r) = LOCAL_RULES.read().ok().and_then(|r| r.clone()) {
        return r;
    }
    let rules = Arc::new(local_pack().map(|p| p.rules).unwrap_or_default());
    if let Ok(mut r) = LOCAL_RULES.write() {
        *r = Some(rules.clone());
    }
    rules
}

fn local_pack() -> Option<Pack> {
    root().ok().and_then(|d| folder::read(&d.join(LOCAL)).ok())
}

pub fn local_mapcss() -> String {
    local_pack().and_then(|p| p.mapcss.into_iter().next()).map(|m| m.text).unwrap_or_default()
}

fn keep_local(rules: Vec<crate::pack::Rule>, mapcss: Vec<crate::pack::MapcssFile>) -> Result<Done, String> {
    let name = crate::pack::Text(std::collections::BTreeMap::from([("en".to_string(), "My rules".to_string()), ("es".to_string(), "Mis reglas".to_string())]));
    let pack = Pack { format: FORMAT.to_string(), id: LOCAL.to_string(), name, version: "1".to_string(), rules, mapcss, ..Default::default() };
    let on = keep_made(&pack, "local", Vec::new(), true, false)?;
    Ok(Done { value: json!({ "id": LOCAL, "rules": pack.rules.len() + pack.mapcss.iter().map(|m| m.rules.len()).sum::<usize>(), "enabled": on }), refresh: on })
}

pub fn set_local_mapcss(file: Option<crate::pack::MapcssFile>) -> Result<Done, String> {
    keep_local((*local_rules()).clone(), file.into_iter().collect())
}

fn mine_id(when: &str) -> String {
    let mut h: u32 = 0x811c9dc5;
    for b in when.trim().bytes() {
        h = (h ^ b as u32).wrapping_mul(0x0100_0193);
    }
    format!("mine-{h:08x}")
}

pub fn set_local_rules(mut rules: Vec<crate::pack::Rule>) -> Result<Done, String> {
    let mut taken: Vec<String> = rules.iter().filter_map(|r| r.id.clone()).collect();
    for r in rules.iter_mut().filter(|r| r.id.is_none()) {
        let base = mine_id(r.when.as_deref().unwrap_or_default());
        let mut id = base.clone();
        let mut n = 2;
        while taken.contains(&id) {
            id = format!("{base}-{n}");
            n += 1;
        }
        taken.push(id.clone());
        r.id = Some(id);
    }
    keep_local(rules, local_pack().map(|p| p.mapcss).unwrap_or_default())
}

pub fn rule_pack(mut rule: crate::pack::Rule) -> Result<Compiled, String> {
    rule.off = false;
    rule.id.get_or_insert_with(|| "rule".to_string());
    let pack = Pack { format: FORMAT.to_string(), id: LOCAL.to_string(), name: crate::pack::Text(std::collections::BTreeMap::from([("en".to_string(), "My rules".to_string())])), rules: vec![rule], ..Default::default() };
    pack.validate()?;
    Ok(Compiled::new(pack))
}

pub fn folder_of(id: Option<&str>) -> Result<PathBuf, String> {
    let dir = root()?;
    match id {
        None => {
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            Ok(dir)
        }
        Some(id) if crate::pack::safe_id(id) && dir.join(id).is_dir() => Ok(dir.join(id)),
        Some(id) => Err(format!("{id} has no folder (not installed)")),
    }
}

static INSTALLING: RwLock<Option<String>> = RwLock::new(None);

pub fn installing() -> Option<String> {
    INSTALLING.read().ok().and_then(|i| i.clone())
}

pub fn install_in_background(params: Value, done: impl FnOnce(Result<Done, String>) + Send + 'static) -> Result<(), String> {
    let what = ["id", "url", "path", "restore"].iter().find_map(|k| params.get(*k).and_then(Value::as_str)).unwrap_or("?").to_string();
    {
        let mut i = INSTALLING.write().map_err(|e| e.to_string())?;
        if let Some(other) = i.as_ref() {
            return Err(format!("{other} is still being installed"));
        }
        *i = Some(what);
    }
    std::thread::spawn(move || {
        let r = install(&params);
        if let Ok(mut i) = INSTALLING.write() {
            *i = None;
        }
        done(r);
    });
    Ok(())
}

#[derive(Debug, Default)]
pub struct Sources {
    pub changed: Vec<Value>,
    pub watching: bool,
}

static LOOKED: Mutex<Option<(std::time::Instant, bool)>> = Mutex::new(None);

pub fn changed_sources() -> Sources {
    let now = std::time::Instant::now();
    let Ok(mut last) = LOOKED.lock() else { return Sources::default() };
    if let Some((t, watching)) = *last
        && now.duration_since(t) < std::time::Duration::from_secs(1)
    {
        return Sources { changed: Vec::new(), watching };
    }
    let mut out = Sources::default();
    if let Ok(dir) = root() {
        for (id, m) in store::metas(&dir) {
            if m.catalog.is_some() || !store::is_local(&m.source) {
                continue;
            }
            out.watching = true;
            let files: Vec<&str> = std::iter::once(m.source.as_str()).chain(m.mapping.as_deref()).collect();
            let Some(at) = store::modified(&files) else { continue };
            match m.modified {
                None => {
                    let _ = store::set_meta(&dir, &id, |x| x.modified = Some(at));
                }
                Some(was) if was != at => {
                    let mut p = json!({ "path": m.source, "reload": id });
                    if let Some(f) = &m.format {
                        p["format"] = Value::String(f.clone());
                    }
                    if let Some(x) = &m.mapping {
                        p["mapping"] = Value::String(x.clone());
                    }
                    out.changed.push(p);
                }
                Some(_) => {}
            }
        }
    }
    *last = Some((now, out.watching));
    out
}

pub fn look_again() {
    if let Ok(mut l) = LOOKED.lock() {
        *l = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    static ROOT_TEST: Mutex<()> = Mutex::new(());

    fn own() -> Vec<Listed> {
        listed().iter().filter(|p| !p.default).cloned().collect()
    }

    fn fresh(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("mapache-packs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        set_root(Some(root.join("packs")));
        root
    }

    #[test]
    fn a_default_pack_runs_from_its_backup_until_downloaded() {
        let _one = ROOT_TEST.lock();
        let root = fresh("defaults");
        let dir = root.join("packs");
        assert_eq!(enabled().len(), 3);
        let l = listed();
        let m = l.iter().find(|p| p.id == "mapache").expect("listed");
        assert!(m.default && m.backup && m.enabled && !m.modified);
        let ids = || enabled().iter().map(|c| c.id().to_string()).collect::<Vec<_>>();
        assert_eq!(ids(), ["mapache", "mapache-id", "tag2link"]);
        assert!(remove("mapache", false).unwrap_err().contains("turn it off"));
        enable("mapache", false).unwrap();
        assert_eq!(ids(), ["mapache-id", "tag2link"]);
        reload();
        assert_eq!(ids(), ["mapache-id", "tag2link"], "seen once: stays off");
        enable("mapache", true).unwrap();

        for e in default_entries() {
            let got = native(catalog::bundled_files(&e).unwrap()).unwrap();
            store::install(&dir, &got.pack, "default", store::Extra { catalog: Some(&e.id), files: got.files, ..Default::default() }).unwrap();
        }
        assert!(dir.join("id-tagging-schema/pack.json").exists() && !dir.join("id-tagging-schema/presets").exists());
        reload();
        let m = listed().iter().find(|p| p.id == "mapache").cloned().unwrap();
        assert!(!m.backup && !m.modified && m.enabled);
        assert!(keep_defaults().unwrap().is_empty(), "the same version: nothing to download");
        let manifest = dir.join("mapache/pack.json");
        let text = std::fs::read_to_string(&manifest).unwrap();
        let version = default_entries().into_iter().find(|e| e.id == "mapache").unwrap().version;
        let older = text.replace(&format!("\"version\": \"{version}\""), "\"version\": \"0\"");
        assert_ne!(older, text);
        std::fs::write(&manifest, older).unwrap();
        reload();
        let m = listed().iter().find(|p| p.id == "mapache").cloned().unwrap();
        assert!(m.modified && !m.backup, "{m:?}");
        assert_eq!(m.newer, Some(version), "the version this Mapache brings, to restore");
        assert!(keep_defaults().unwrap().is_empty(), "changed by hand: left as it is");
        std::fs::write(&manifest, "{").unwrap();
        reload();
        let m = listed().iter().find(|p| p.id == "mapache").cloned().unwrap();
        assert!(m.broken && m.backup && m.problem.is_some(), "{m:?}");
        assert_eq!(enabled().len(), 3, "the backup runs in its place");
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn my_rules_are_a_local_pack() {
        let _one = ROOT_TEST.lock();
        let root = fresh("local");
        enable("mapache", false).unwrap();
        let rule = |when: &str| crate::pack::Rule { when: Some(when.into()), say: Some(crate::pack::Text(std::collections::BTreeMap::from([("en".to_string(), "x".to_string())]))), ..Default::default() };
        let mut b = mapache_core::testkit::Builder::new();
        let objs = [b.node(0.0, 0.0, &[("highway", "residential")]), b.node(0.0, 0.1, &[("highway", "residential"), ("surface", "asphalt")]), b.node(0.0, 0.2, &[("amenity", "bench")])];
        let ds = b.done();
        let flags = |when: &str| -> Vec<usize> {
            let c = rule_pack(rule(when)).unwrap();
            objs.iter().enumerate().filter(|(_, n)| !crate::checks::evaluate(&c, &ds, mapache_core::Prim::Node(**n), "en").1.is_empty()).map(|(i, _)| i).collect()
        };
        assert_eq!(flags("highway -surface"), [0], "must have");
        assert_eq!(flags("highway surface"), [1], "must not have");
        assert_eq!(flags("highway surface surface!=paved|gravel"), [1], "one of");
        assert_eq!(flags("highway surface surface!~/^a/"), Vec::<usize>::new(), "match");
        assert_eq!(flags("highway surface | amenity highway"), [1], "not with");
        assert!(rule_pack(rule("surface~/(/")).is_err());

        let done = set_local_rules(vec![rule("highway -surface"), rule("amenity=bench -backrest")]).unwrap();
        assert_eq!((done.value["rules"].as_u64(), done.value["enabled"].as_bool()), (Some(2), Some(true)));
        let mine = local_rules();
        let ids: Vec<String> = mine.iter().map(|r| r.id.clone().unwrap()).collect();
        assert!(ids[0].starts_with("mine-") && ids[0] != ids[1]);
        let mut again = mine.to_vec();
        again[0].say = Some(crate::pack::Text(std::collections::BTreeMap::from([("en".to_string(), "{0.tag} without surface".to_string())])));
        again[1].off = true;
        set_local_rules(again).unwrap();
        assert_eq!(local_rules().iter().map(|r| r.id.clone().unwrap()).collect::<Vec<_>>(), ids);
        let on = enabled();
        let local = on.iter().find(|c| c.id() == LOCAL).unwrap();
        assert_eq!(local.rules.len(), 1);
        assert!(remove(LOCAL, false).unwrap_err().contains("My rules"));
        assert!(set_local_rules(vec![rule("highway~/(/")]).is_err());
        assert_eq!(local_rules().len(), 2, "a bad rule keeps the rules there");
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn acceptance_is_said_and_read() {
        assert_eq!(needs_acceptance_of(&needs_acceptance("x", "CC-BY-NC-4.0")), Some(("x".into(), "CC-BY-NC-4.0".into())));
        assert_eq!(needs_acceptance_of(&needs_acceptance("y", "")), Some(("y".into(), String::new())));
        assert_eq!(needs_acceptance_of("y: not found"), None);
    }

    #[test]
    fn a_made_pack_is_one_file() {
        let _one = ROOT_TEST.lock();
        let root = fresh("whole");
        defaults_off();
        let mut pack = Pack::parse(r#"{"format":"mapache-pack/1","id":"made","name":"Made","version":"1","licence":"CC0-1.0",
          "classes":[{"id":"bench","match":["amenity=bench"]},{"id":"amenity/shelter","match":["amenity=shelter"]}]}"#).unwrap();
        pack.mapcss = vec![crate::pack::MapcssFile { file: "mapcss/m.mapcss".into(), rules: vec!["r1".into()], text: "node[x] { throwWarning: \"x\"; }".into(), ..Default::default() }];
        install_made(&pack, "generated:test", Vec::new()).unwrap();
        let d = root.join("packs/made");
        assert!(d.join("pack.json").is_file() && d.join("mapcss/m.mapcss").is_file() && !d.join("classes").exists());
        let back = installed_packs().unwrap().into_iter().find(|p| p.id == "made").unwrap();
        assert_eq!((back.classes.len(), back.mapcss[0].text.as_str()), (2, pack.mapcss[0].text.as_str()));
        assert!(!listed().iter().find(|p| p.id == "made").unwrap().modified, "not changed since made");
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_josm_presets_file_is_a_pack() {
        let _one = ROOT_TEST.lock();
        let root = fresh("josm_presets");
        defaults_off();
        let file = root.join("Town.xml");
        std::fs::write(&file, r#"<presets xmlns="http://josm.openstreetmap.de/tagging-preset-1.0" shortdescription="Town"><item name="Bench" es.name="Banca"><key key="amenity" value="bench"/></item></presets>"#).unwrap();
        let done = install(&json!({ "path": file })).unwrap();
        assert_eq!(done.value["enabled"], true);
        assert!(root.join("packs/town/pack.json").is_file() && !root.join("packs/town/presets").exists());
        let es = enabled_presets("es");
        assert!(es.iter().any(|p| p.id == "town" && p.presets[0].name == "Banca"));
        enable("town", false).unwrap();
        install(&json!({ "path": file, "reload": "town" })).unwrap();
        assert!(!enabled().iter().any(|c| c.id() == "town"));
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_users_changes_to_a_pack() {
        let _one = ROOT_TEST.lock();
        let root = fresh("changes");
        defaults_off();
        let file = root.join("walks.json");
        let text = |say: &str| format!(r#"{{"format":"mapache-pack/1","id":"walks","name":"Walks","version":"1","licence":"CC0-1.0","attribution":"Me",
          "rules":[{{"id":"named","when":"amenity=bench -name","say":"{say}"}},{{"id":"lit","when":"highway=footway -lit","say":"dark","severity":"info"}}]}}"#);
        std::fs::write(&file, text("no name")).unwrap();
        install(&json!({ "path": file })).unwrap();
        enable("walks", true).unwrap();
        let rules = |id: &str| enabled().iter().find(|c| c.id() == id).map(|c| c.pack.rules.iter().map(|r| (r.id.clone().unwrap(), r.severity)).collect::<Vec<_>>());

        set_rule("walks", "named", true, None).unwrap();
        set_rule("walks", "lit", false, Some(crate::pack::Severity::Error)).unwrap();
        assert_eq!(rules("walks").unwrap(), [("lit".to_string(), Some(crate::pack::Severity::Error))]);
        let row = |id: &str| pack_rules("walks").into_iter().find(|r| r.id == id).unwrap();
        assert!(row("named").off && row("named").say == "no name", "listed as it was, off");
        assert_eq!((row("lit").severity, row("lit").set), (Some(crate::pack::Severity::Info), Some(crate::pack::Severity::Error)));
        let l = listed();
        assert_eq!(l.iter().find(|p| p.id == "walks").unwrap().changes, 2);
        assert!(!l.iter().any(|p| extend::is_local(&p.id)), "not a pack of its own");
        assert!(enable("local-walks", true).is_err());
        assert!(set_rule("walks", "nowhere", true, None).is_err());

        std::fs::write(&file, text("unnamed")).unwrap();
        install(&json!({ "path": file })).unwrap();
        extend_pack("walks", None, None).unwrap();
        assert_eq!(rules("walks-mine").unwrap(), [("lit".to_string(), Some(crate::pack::Severity::Error))]);
        set_rule("walks-mine", "named", false, None).unwrap();
        set_rule("walks-mine", "lit", false, None).unwrap();
        assert!(!root.join("packs/local-walks").exists() && !root.join("packs/local-walks-mine").exists());

        set_check("crossing_ways", crate::pack::CheckSetting { off: Some(true), severity: None }).unwrap();
        assert_eq!(check_settings()["crossing_ways"].off, Some(true));
        assert_eq!(check_changes().len(), 1);
        enable("mapache", true).unwrap();
        assert_eq!(check_settings()["crossing_ways"].off, Some(true));
        discard_changes("mapache").unwrap();
        assert!(check_settings().is_empty());

        set_rule("walks-mine", "named", true, None).unwrap();
        assert!(root.join("packs/local-walks-mine").exists());
        remove("walks-mine", false).unwrap();
        assert!(!root.join("packs/local-walks-mine").exists(), "gone with its pack");
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn duplicate_extend_and_restore() {
        let _one = ROOT_TEST.lock();
        let root = fresh("copies");
        let dir = root.join("packs");
        defaults_off();
        install(&json!({ "id": "analysis-basics" })).unwrap();
        enable("analysis-basics", true).unwrap();

        let d = duplicate("analysis-basics", None, None).unwrap();
        assert_eq!((d.value["id"].as_str(), d.value["enabled"].as_bool()), (Some("analysis-basics-copy"), Some(true)));
        let copy = own().into_iter().find(|p| p.id == "analysis-basics-copy").unwrap();
        assert_eq!((copy.name.as_str(), copy.enabled, copy.classes), ("Mapping basics (copy)", true, 8));
        assert!(!own().iter().find(|p| p.id == "analysis-basics").unwrap().enabled, "the copy took its place");
        assert_eq!(duplicate("analysis-basics", None, Some("Again")).unwrap().value["id"], "analysis-basics-copy-2");
        assert!(duplicate("analysis-basics", Some("analysis-basics-copy"), None).unwrap_err().contains("already"));
        assert!(duplicate("analysis-basics", Some("../x"), None).is_err());

        let x = extend_pack("analysis-basics-copy", None, Some("Mine")).unwrap();
        assert_eq!(x.value["id"], "analysis-basics-copy-mine");
        let on: Vec<String> = enabled().iter().map(|c| c.id().to_string()).collect();
        assert!(on.contains(&"analysis-basics-copy-mine".to_string()) && !on.contains(&"analysis-basics-copy".to_string()), "the base inside: {on:?}");
        assert!(restore("analysis-basics-copy-mine").unwrap_err().contains("made here"));

        std::fs::remove_file(dir.join("analysis-basics/classes/street.json")).unwrap();
        reload();
        assert!(own().iter().find(|p| p.id == "analysis-basics").unwrap().modified);
        let r = install(&json!({ "restore": "analysis-basics" })).unwrap();
        assert_eq!(r.value["restored"], true);
        let b = own().into_iter().find(|p| p.id == "analysis-basics").unwrap();
        assert!(!b.modified && b.classes == 8 && !b.enabled, "{b:?}");
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn installs_in_the_background() {
        let _one = ROOT_TEST.lock();
        let root = std::env::temp_dir().join(format!("mapache-packs-bg-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        set_root(Some(root.join("packs")));
        let file = root.join("example.json");
        std::fs::write(&file, crate::testkit::EXAMPLE).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        install_in_background(json!({ "path": file }), move |r| tx.send(r).unwrap()).unwrap();
        let (tx2, rx2) = std::sync::mpsc::channel();
        let second = install_in_background(json!({ "path": file }), move |r| tx2.send(r).unwrap());
        let r = rx.recv_timeout(std::time::Duration::from_secs(20)).unwrap().unwrap();
        assert_eq!(r.value["id"], "example-pedestrian");
        match second {
            Ok(()) => assert!(rx2.recv_timeout(std::time::Duration::from_secs(20)).unwrap().is_ok()),
            Err(e) => assert!(e.contains("still being installed"), "{e}"),
        }
        assert!(installing().is_none());
        assert!(listed().iter().any(|p| p.id == "example-pedestrian"));
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_pack_follows_its_file() {
        let _one = ROOT_TEST.lock();
        let root = std::env::temp_dir().join(format!("mapache-packs-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        set_root(Some(root.join("packs")));
        defaults_off();
        let dir = root.join("packs");
        let file = root.join("walks.json");
        let pack = |id: &str, classes: &str| format!(r#"{{"format":"mapache-ontology/1","id":"{id}","name":"Walks","classes":[{classes}]}}"#);
        let bench = r#"{"id":"bench","match":["amenity=bench"]}"#;
        let t0 = std::time::SystemTime::now();
        let save = |text: &str, s: u64| {
            std::fs::write(&file, text).unwrap();
            std::fs::File::options().write(true).open(&file).unwrap().set_modified(t0 + std::time::Duration::from_secs(s)).unwrap();
        };
        let look = || {
            look_again();
            changed_sources()
        };
        save(&pack("walks", bench), 1);
        install(&json!({ "path": file })).unwrap();
        store::set_enabled(&dir, "walks", true).unwrap();
        reload();
        let s = look();
        assert!(s.watching && s.changed.is_empty(), "{s:?}");
        assert!(own()[0].watched);

        save("{ not yet", 2);
        let s = look();
        assert_eq!(s.changed.len(), 1);
        assert_eq!(s.changed[0]["reload"], "walks");
        let e = install(&s.changed[0]).err().unwrap();
        assert!(e.starts_with("walks couldn't be reloaded"), "{e}");
        assert!(own()[0].reload_error.is_some());
        assert_eq!(enabled().len(), 1, "still checked as it was");
        assert!(look().changed.is_empty(), "not again until it changes again");

        save(&pack("walks", &format!(r#"{bench},{{"id":"shelter","match":["amenity=shelter"]}}"#)), 3);
        let out = install(&look().changed[0]).unwrap();
        assert_eq!(out.value["reloaded"], true);
        let l = own();
        assert_eq!((l.len(), l[0].classes, l[0].reload_error.is_none()), (1, 2, true));

        save(&pack("strolls", bench), 4);
        install(&look().changed[0]).unwrap();
        assert_eq!(own().iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["strolls"]);
        assert_eq!(enabled()[0].id(), "strolls");
        set_root(None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
