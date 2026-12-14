use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use mapache_core::{DataSet, Prim};
use mapache_editor::Editor;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};
use crate::i18n::{tr, trf, trn};

fn every() -> Duration {
    Duration::from_secs(std::env::var("MAPACHE_AUTOSAVE_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(60))
}
const MAX_NODES: usize = 3_000_000;

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Meta {
    pub name: String,
    pub source: Option<PathBuf>,
    pub changes: usize,
    pub saved: u64,
    pub pid: u32,
    #[serde(default)]
    pub before: Before,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Before {
    pub tags: Vec<(String, Vec<(String, String)>)>,
    pub coords: Vec<(i64, [i32; 2])>,
    pub nodes: Vec<(i64, Vec<i64>)>,
    #[serde(default)]
    pub steps: Vec<Steps>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Steps {
    pub name: String,
    pub by: Option<String>,
    pub mechanical: bool,
    pub objects: Vec<String>,
}

pub fn before(l: &mapache_editor::Layer) -> Before {
    let ds = &l.ds;
    let base = l.history.base_of(ds);
    let id = |p: Prim| ds.osm_id(p).id;
    Before {
        tags: base.tags.iter().map(|(&p, t)| (ds.osm_id(p).to_string(), t.iter().map(|(k, v)| (ds.str(*k).to_string(), ds.str(*v).to_string())).collect())).collect(),
        coords: base.coords.iter().map(|(&n, c)| (id(Prim::Node(n)), [c.lat, c.lon])).collect(),
        nodes: base.nodes.iter().map(|(&w, nodes)| (id(Prim::Way(w)), nodes.iter().map(|&n| id(Prim::Node(n))).collect())).collect(),
        steps: base.steps.into_iter().map(|s| Steps { name: s.name, by: s.by, mechanical: s.mechanical, objects: s.touched.iter().map(|&p| ds.osm_id(p).to_string()).collect() }).collect(),
    }
}

pub fn restore_before(l: &mut mapache_editor::Layer, before: &Before) {
    let mut base = mapache_core::Base::default();
    let node = |ds: &DataSet, id: i64| match ds.find(mapache_core::OsmId { kind: mapache_core::OsmType::Node, id }) {
        Some(Prim::Node(n)) => Some(n),
        _ => None,
    };
    for (id, pairs) in &before.tags {
        let Some(p) = id.parse().ok().and_then(|id| l.ds.find(id)) else { continue };
        let tags = l.ds.make_tags(pairs);
        base.tags.insert(p, tags);
    }
    for (id, [lat, lon]) in &before.coords {
        if let Some(n) = node(&l.ds, *id) {
            base.coords.insert(n, mapache_core::LatLon { lat: *lat, lon: *lon });
        }
    }
    for (id, nodes) in &before.nodes {
        let Some(Prim::Way(w)) = l.ds.find(mapache_core::OsmId { kind: mapache_core::OsmType::Way, id: *id }) else { continue };
        if let Some(nodes) = nodes.iter().map(|&n| node(&l.ds, n)).collect::<Option<Vec<_>>>() {
            base.nodes.insert(w, nodes);
        }
    }
    for s in &before.steps {
        let mut touched: Vec<Prim> = s.objects.iter().filter_map(|id| l.ds.find(id.parse().ok()?)).collect();
        touched.sort_unstable();
        base.steps.push(mapache_core::PastSteps { name: s.name.clone(), by: s.by.clone(), mechanical: s.mechanical, touched });
    }
    l.history.set_base(base);
}

#[derive(Clone, Debug)]
pub struct Found {
    pub osm: PathBuf,
    pub meta: Meta,
}

struct Snapshot {
    uid: u64,
    generation: u64,
    ds: DataSet,
    meta: Meta,
}

struct Running {
    handle: JoinHandle<Vec<(u64, u64, Result<(), String>)>>,
    forgotten: Vec<u64>,
}

pub struct Autosave {
    last_run: Instant,
    written: FxHashMap<u64, u64>,
    pub disabled: bool,
    dir: Option<PathBuf>,
    running: Option<Running>,
}

fn dir() -> Option<PathBuf> {
    mapache_editor::config::dir().map(|d| d.join("autosave"))
}

fn files_in(dir: &Path, uid: u64) -> (PathBuf, PathBuf) {
    let stem = format!("{}-{uid}", std::process::id());
    (dir.join(format!("{stem}.osm")), dir.join(format!("{stem}.json")))
}

pub fn alive(pid: u32) -> bool {
    if pid == std::process::id() {
        return true;
    }
    alive_elsewhere(pid)
}

#[cfg(unix)]
fn alive_elsewhere(pid: u32) -> bool {
    std::process::Command::new("ps")
        .args(["-p", &pid.to_string()])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(windows)]
fn alive_elsewhere(pid: u32) -> bool {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    match std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"]).creation_flags(CREATE_NO_WINDOW).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).contains(&format!("\"{pid}\"")),
        _ => true,
    }
}

#[cfg(not(any(unix, windows)))]
fn alive_elsewhere(_pid: u32) -> bool {
    false
}

impl Default for Autosave {
    fn default() -> Self {
        Autosave::in_dir(dir(), std::env::var_os("MAPACHE_NO_AUTOSAVE").is_some())
    }
}

impl Autosave {
    fn in_dir(dir: Option<PathBuf>, disabled: bool) -> Self {
        Autosave { last_run: Instant::now(), written: FxHashMap::default(), disabled, dir, running: None }
    }

    pub fn tick(&mut self, editor: &Editor, idle: bool) -> Option<String> {
        let err = self.finish(false);
        if self.disabled || self.running.is_some() || !idle || self.last_run.elapsed() < every() {
            return err;
        }
        self.write(editor, err)
    }

    pub fn flush(&mut self, editor: &Editor) -> Option<String> {
        let err = self.finish(true);
        if self.disabled {
            return err;
        }
        let err = self.write(editor, err);
        self.finish(true).or(err)
    }

    fn write(&mut self, editor: &Editor, err: Option<String>) -> Option<String> {
        self.last_run = Instant::now();
        let live: Vec<u64> = editor.layers().iter().map(|l| l.uid).collect();
        let gone: Vec<u64> = self.written.keys().copied().filter(|u| !live.contains(u)).collect();
        for uid in gone {
            self.forget(uid);
        }
        let mut batch = Vec::new();
        for l in editor.layers() {
            if self.written.get(&l.uid) == Some(&l.ds.generation()) {
                continue;
            }
            if !l.is_dirty() && l.path.as_ref().is_some_and(|p| mapache_io::is_osm_xml(p)) {
                self.forget(l.uid);
                continue;
            }
            let changes = l.ds.changes().len();
            if changes == 0 {
                self.forget(l.uid);
                continue;
            }
            if l.ds.node_count() > MAX_NODES {
                continue;
            }
            let meta = Meta {
                name: l.name.clone(),
                source: l.path.clone(),
                changes,
                saved: crate::cache::now(),
                pid: std::process::id(),
                before: before(l),
            };
            batch.push(Snapshot { uid: l.uid, generation: l.ds.generation(), ds: l.ds.copy_for_writing(), meta });
        }
        if batch.is_empty() {
            return err;
        }
        let dir = self.dir.clone();
        let handle = std::thread::spawn(move || {
            batch
                .into_iter()
                .map(|s| {
                    let r = match &dir {
                        Some(d) => write(d, &s),
                        None => Err("no config folder".to_string()),
                    };
                    (s.uid, s.generation, r)
                })
                .collect()
        });
        self.running = Some(Running { handle, forgotten: Vec::new() });
        err
    }

    fn finish(&mut self, wait: bool) -> Option<String> {
        if !wait && !self.running.as_ref().is_some_and(|r| r.handle.is_finished()) {
            return None;
        }
        let running = self.running.take()?;
        let results = running.handle.join().unwrap_or_default();
        let mut err = None;
        for (uid, generation, r) in results {
            if running.forgotten.contains(&uid) {
                self.remove_files(uid);
                continue;
            }
            match r {
                Ok(()) => {
                    self.written.insert(uid, generation);
                }
                Err(e) => err = Some(format!("autosave failed: {e}")),
            }
        }
        err
    }

    pub fn forget(&mut self, uid: u64) {
        self.written.remove(&uid);
        self.remove_files(uid);
        if let Some(r) = &mut self.running {
            r.forgotten.push(uid);
        }
    }

    fn remove_files(&self, uid: u64) {
        if let Some(d) = &self.dir {
            let (a, b) = files_in(d, uid);
            let _ = std::fs::remove_file(a);
            let _ = std::fs::remove_file(b);
        }
    }

    pub fn clear_own(&mut self) {
        let _ = self.finish(true);
        let uids: Vec<u64> = self.written.keys().copied().collect();
        for uid in uids {
            self.forget(uid);
        }
    }
}

fn write(dir: &Path, s: &Snapshot) -> Result<(), String> {
    let (osm, json) = files_in(dir, s.uid);
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    mapache_io::osm_xml::write_file(&s.ds, &osm)?;
    let meta = serde_json::to_string_pretty(&s.meta).map_err(|e| e.to_string())?;
    mapache_io::atomic::write_bytes(&json, mapache_io::atomic::Keep::Durable, meta.as_bytes())
}

pub fn recoverable() -> Vec<Found> {
    let Some(d) = dir() else { return Vec::new() };
    let Ok(entries) = std::fs::read_dir(&d) else { return Vec::new() };
    let mut out: Vec<Found> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|json| {
            let meta: Meta = serde_json::from_str(&std::fs::read_to_string(&json).ok()?).ok()?;
            let osm = json.with_extension("osm");
            (osm.is_file() && !alive(meta.pid)).then_some(Found { osm, meta })
        })
        .collect();
    out.sort_by_key(|f| std::cmp::Reverse(f.meta.saved));
    out
}

pub fn discard(f: &Found) {
    let _ = std::fs::remove_file(&f.osm);
    let _ = std::fs::remove_file(f.osm.with_extension("json"));
}

pub fn ago(at: u64) -> String {
    since(crate::cache::now().saturating_sub(at))
}

fn since(s: u64) -> String {
    let days = (s / 86400) as usize;
    match s {
        0..=59 => tr("just now").to_string(),
        60..=3599 => trf("{n} min ago", &[("n", &(s / 60))]),
        3600..=86399 => trf("{n} h ago", &[("n", &(s / 3600))]),
        _ => match days {
            0..=13 => trn("{n} day ago", "{n} days ago", days),
            14..=59 => trn("{n} week ago", "{n} weeks ago", days / 7),
            60..=364 => trn("{n} month ago", "{n} months ago", (days / 30).min(11)),
            _ => trn("{n} year ago", "{n} years ago", (days * 4 / 1461).max(1)),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = r#"<osm version="0.6">
      <node id="1" version="2" lat="40.1" lon="-3.7" user="ana" uid="7"><tag k="name" v="A &amp; B"/></node>
      <node id="-1" lat="40.2" lon="-3.8"/>
      <way id="-2"><nd ref="1"/><nd ref="-1"/><tag k="highway" v="path"/></way>
      <relation id="-3"><member type="way" ref="-2" role="outer"/><tag k="type" v="route"/></relation>
    </osm>"#;

    #[test]
    fn how_long_ago() {
        let day = 86400;
        let said = [
            (0, "just now"),
            (59, "just now"),
            (60, "1 min ago"),
            (3600, "1 h ago"),
            (day - 1, "23 h ago"),
            (day, "1 day ago"),
            (13 * day, "13 days ago"),
            (14 * day, "2 weeks ago"),
            (50 * day, "7 weeks ago"),
            (60 * day, "2 months ago"),
            (364 * day, "11 months ago"),
            (365 * day, "1 year ago"),
            (729 * day, "1 year ago"),
            (731 * day, "2 years ago"),
            (4018 * day, "11 years ago"),
        ];
        for (s, text) in said {
            assert_eq!(since(s), text, "{s}");
        }
    }

    fn editor() -> Editor {
        let (ds, _) = mapache_io::osm_xml::read(DATA.as_bytes()).unwrap();
        let mut ed = Editor::new();
        ed.add_layer(mapache_editor::Layer::new("work", ds, None));
        ed
    }

    #[test]
    fn the_copy_writes_the_same_file() {
        let ed = editor();
        let ds = &ed.layer().unwrap().ds;
        let (mut a, mut b) = (Vec::new(), Vec::new());
        mapache_io::osm_xml::write(ds, &mut a).unwrap();
        mapache_io::osm_xml::write(&ds.copy_for_writing(), &mut b).unwrap();
        assert_eq!(String::from_utf8(a).unwrap(), String::from_utf8(b).unwrap());
    }

    #[test]
    fn layers_are_written_in_the_background_one_write_at_a_time() {
        let d = std::env::temp_dir().join(format!("mapache-autosave-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ed = editor();
        let uid = ed.layer().unwrap().uid;
        let mut a = Autosave::in_dir(Some(d.clone()), false);
        let (osm, json) = files_in(&d, uid);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        a.running = Some(Running { handle: std::thread::spawn(move || wait.recv().map_or_else(|_| Vec::new(), |_| Vec::new())), forgotten: Vec::new() });
        a.last_run -= every();
        assert_eq!(a.tick(&ed, true), None);
        assert!(!a.running.as_ref().unwrap().handle.is_finished());
        go.send(()).unwrap();
        assert_eq!(a.finish(true), None);
        assert!(!osm.exists() && a.written.is_empty());
        a.last_run -= every();
        assert_eq!(a.tick(&ed, true), None);
        assert!(a.running.is_some());
        assert_eq!(a.finish(true), None);
        let (back, _) = mapache_io::osm_xml::read_file(&osm).unwrap();
        assert_eq!(back.live_counts(), (2, 1, 1));
        assert!(std::fs::read_to_string(&json).unwrap().contains("\"work\""));
        assert_eq!(a.written.get(&uid), Some(&ed.layer().unwrap().ds.generation()));
        a.last_run -= every();
        let _ = a.tick(&ed, true);
        assert!(a.running.is_none());
        a.written.clear();
        a.last_run -= every();
        let _ = a.tick(&ed, true);
        a.forget(uid);
        assert_eq!(a.finish(true), None);
        assert!(!osm.exists() && !json.exists());
        assert!(a.written.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_recovered_layer_knows_what_its_objects_were() {
        let mut ed = editor();
        let l = ed.layer_mut().unwrap();
        let n = l.ds.find("n1".parse().unwrap()).unwrap();
        let Prim::Node(ni) = n else { panic!() };
        let tags = l.ds.tags_with(n, [("name", Some("C")), ("shop", Some("bakery"))]);
        let was = l.ds.coord(ni);
        let mut cmd = mapache_core::Command::new("edit");
        cmd.push(mapache_core::Edit::Tags { prim: n, tags });
        cmd.push(mapache_core::Edit::Coord { node: ni, coord: mapache_core::LatLon::from_degrees(40.15, -3.75) });
        ed.commit(cmd, None);
        let l = ed.layer().unwrap();
        let b = before(l);
        assert_eq!(b.tags, [("n1".to_string(), vec![("name".to_string(), "A & B".to_string())])]);
        assert_eq!(b.coords, [(1, [was.lat, was.lon])]);
        assert!(b.nodes.is_empty(), "the new way has no before");
        let meta = Meta { name: "work".into(), source: None, changes: 1, saved: 0, pid: 0, before: b };
        let mut out = Vec::new();
        mapache_io::osm_xml::write(&l.ds, &mut out).unwrap();
        let (ds, _) = mapache_io::osm_xml::read(&out[..]).unwrap();
        let mut back = mapache_editor::Layer::new("work", ds, None);
        let n = back.ds.find("n1".parse().unwrap()).unwrap();
        let Prim::Node(ni) = n else { panic!() };
        assert!(back.history.original_tags(n).is_none() && back.history.original_coord(ni).is_none());
        let meta: Meta = serde_json::from_str(&serde_json::to_string(&meta).unwrap()).unwrap();
        restore_before(&mut back, &meta.before);
        let tags = back.history.original_tags(n).unwrap();
        assert_eq!(tags.iter().map(|(k, v)| (back.ds.str(*k), back.ds.str(*v))).collect::<Vec<_>>(), [("name", "A & B")]);
        assert_eq!(back.history.original_coord(ni), Some(was));
    }

    #[test]
    fn a_recovered_layer_knows_who_changed_it() {
        use mapache_editor::ActionCall;
        use serde_json::json;
        let d = std::env::temp_dir().join(format!("mapache-autosave-who-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (ds, _) = mapache_io::osm_xml::read(
            r#"<osm version="0.6"><node id="1" version="1" lat="40.1" lon="-3.7"><tag k="shop" v="yes"/></node><node id="2" version="1" lat="40.2" lon="-3.7"><tag k="shop" v="yes"/></node><node id="3" version="1" lat="40.3" lon="-3.7"><tag k="shop" v="yes"/></node></osm>"#.as_bytes(),
        )
        .unwrap();
        let mut ed = Editor::new();
        ed.add_layer(mapache_editor::Layer::new("work", ds, None));
        let draw = |lat: f64| ActionCall::new("draw.node", json!({ "lat": lat, "lon": -3.7, "tags": { "amenity": "bench" } }));
        ed.run(&draw(40.4)).unwrap();
        let tag = ActionCall::new("edit.set_tags", json!({ "ids": ["n1"], "tags": { "shop": "bakery" } }));
        ed.run_id("edit.batch", json!({ "name": "Shops", "calls": [tag, draw(40.5)], "mechanical": true })).unwrap();
        ed.run_as(&draw(40.6), &mapache_editor::Grants::NONE, "bot").unwrap();
        ed.run_id("selection.set", json!({ "ids": ["n2"] })).unwrap();
        ed.run_as(&ActionCall::new("tool.delete", json!({})), &mapache_editor::Grants::NONE, "bot").unwrap();
        let l = ed.layer().unwrap();
        let says = |l: &mapache_editor::Layer| {
            let ids = |v: Vec<Prim>| {
                let mut v: Vec<String> = v.into_iter().map(|p| l.ds.osm_id(p).to_string()).collect();
                v.sort();
                v
            };
            (ids(l.history.touched_by_user()), ids(l.history.touched_by_agent("bot")), ids(l.history.touched_automatically()), l.history.mechanical_names().join(","), l.history.agents().join(","))
        };
        let want = says(l);
        assert_eq!((want.0.len(), want.1.len(), want.2.len()), (3, 2, 4));
        assert_eq!((want.3.as_str(), want.4.as_str()), ("Shops", "bot"));
        let uid = l.uid;
        let mut a = Autosave::in_dir(Some(d.clone()), false);
        assert_eq!(a.flush(&ed), None);
        let (osm, json) = files_in(&d, uid);
        let meta: Meta = serde_json::from_str(&std::fs::read_to_string(&json).unwrap()).unwrap();
        let (ds, _) = mapache_io::osm_xml::read_file(&osm).unwrap();
        let mut back = mapache_editor::Layer::new("work", ds, None);
        restore_before(&mut back, &meta.before);
        assert_eq!(says(&back), want);
        assert_eq!(before(&back).steps.len(), 3);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_recovered_way_knows_its_nodes_before() {
        let data = r#"<osm version="0.6">
          <node id="1" version="1" lat="40.1" lon="-3.7"/><node id="2" version="1" lat="40.2" lon="-3.7"/><node id="3" version="1" lat="40.3" lon="-3.7"/>
          <way id="5" version="1"><nd ref="1"/><nd ref="2"/></way>
        </osm>"#;
        let (ds, _) = mapache_io::osm_xml::read(data.as_bytes()).unwrap();
        let mut ed = Editor::new();
        ed.add_layer(mapache_editor::Layer::new("work", ds, None));
        let l = ed.layer().unwrap();
        let (Some(Prim::Way(w)), Some(Prim::Node(n1)), Some(Prim::Node(n2)), Some(Prim::Node(n3))) = (l.ds.find("w5".parse().unwrap()), l.ds.find("n1".parse().unwrap()), l.ds.find("n2".parse().unwrap()), l.ds.find("n3".parse().unwrap())) else { panic!() };
        let mut cmd = mapache_core::Command::new("extend");
        cmd.push(mapache_core::Edit::WayNodes { way: w, nodes: vec![n1, n2, n3] });
        ed.commit(cmd, None);
        let l = ed.layer().unwrap();
        let b = before(l);
        assert_eq!(b.nodes, [(5, vec![1, 2])]);
        let meta = Meta { name: "work".into(), source: None, changes: 1, saved: 0, pid: 0, before: b };
        let mut out = Vec::new();
        mapache_io::osm_xml::write(&l.ds, &mut out).unwrap();
        let (ds, _) = mapache_io::osm_xml::read(&out[..]).unwrap();
        let mut back = mapache_editor::Layer::new("work", ds, None);
        let Some(Prim::Way(w)) = back.ds.find("w5".parse().unwrap()) else { panic!() };
        assert!(back.history.original_nodes(w).is_none());
        restore_before(&mut back, &meta.before);
        let ids: Vec<i64> = back.history.original_nodes(w).unwrap().iter().map(|&n| back.ds.osm_id(Prim::Node(n)).id).collect();
        assert_eq!(ids, [1, 2]);
    }
}
