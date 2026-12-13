use std::sync::Arc;
use std::time::Instant;

use mapache_core::{BBox, DataSet, LatLon, OsmId, Prim};
use mapache_io::osm_auth::Server;
use mapache_io::Progress;
use serde_json::{json, Value};

use crate::{ActionCall, Editor, Event};

pub const DOWNLOADS: &[&str] = &["osm.download", "osm.download_query", "osm.download_polygon", "osm.download_along", "osm.update", "osm.update_areas", "osm.download_object", "osm.download_referrers", "relation.download_members", "osm.match_server"];

pub type Work = Box<dyn FnOnce(&Arc<Progress>) -> Result<Fetched, String> + Send>;

pub struct Download {
    pub call: ActionCall,
    pub label: String,
    pub count: usize,
    pub server: Server,
    pub journal: bool,
    pub work: Work,
}

#[derive(Default)]
pub struct NotThere {
    pub deleted: Vec<(OsmId, u32)>,
    pub missing: Vec<OsmId>,
}

pub enum Fetched {
    Data { ds: DataSet, name: String, new_layer: bool, server: Server, source: String, millis: u64, select: Option<Vec<OsmId>>, query: Option<(String, BBox)>, by_id: Option<NotThere> },
    Update { ds: DataSet, gone: Vec<OsmId> },
    Areas { ds: DataSet, areas: Vec<BBox> },
    Referrers(DataSet),
    Members { rels: Vec<OsmId>, ds: DataSet, gone: usize },
    ServerMatch { ds: DataSet, gone: Vec<OsmId>, ids: Vec<OsmId>, server: Server },
}

impl Fetched {
    pub fn data(&self) -> &DataSet {
        match self {
            Fetched::Data { ds, .. } | Fetched::Update { ds, .. } | Fetched::Areas { ds, .. } | Fetched::Members { ds, .. } | Fetched::ServerMatch { ds, .. } => ds,
            Fetched::Referrers(ds) => ds,
        }
    }
}

pub struct Applied {
    pub value: Value,
    pub then: Option<Download>,
}

fn source_name(s: mapache_io::api::Source, progress: &Progress) -> String {
    match s {
        mapache_io::api::Source::Api => "OSM API".into(),
        mapache_io::api::Source::Overpass => progress.source().map_or_else(|| "Overpass".into(), |(host, _)| host),
    }
}

fn matched(ds: &DataSet, query: &str) -> Vec<OsmId> {
    let prims: Vec<Prim> = if mapache_io::overpass::looks_ql(query.trim()) {
        let mut child = std::collections::HashSet::new();
        for w in ds.way_indices() {
            child.extend(ds.way(w).nodes.iter().map(|&n| Prim::Node(n)));
        }
        for r in ds.relation_indices() {
            child.extend(ds.relation(r).members.iter().map(|m| m.prim));
        }
        let all = ds.node_indices().map(Prim::Node).chain(ds.way_indices().map(Prim::Way)).chain(ds.relation_indices().map(Prim::Relation));
        all.filter(|p| ds.is_live(*p) && !child.contains(p)).collect()
    } else {
        mapache_core::query::Query::parse(query).map(|q| q.run(ds)).unwrap_or_default()
    };
    prims.into_iter().map(|p| ds.osm_id(p)).collect()
}

fn millis(t: Instant) -> u64 {
    t.elapsed().as_millis() as u64
}

pub(crate) fn bbox_param(p: &Value) -> Result<BBox, String> {
    mapache_tools::bbox_param(p, "bbox")?.ok_or_else(|| "missing \"bbox\": [min_lat, min_lon, max_lat, max_lon]".into())
}

fn lines_param(v: &Value) -> Result<Vec<Vec<LatLon>>, String> {
    let a = v.as_array().ok_or("expected points [[lat, lon], …]")?;
    if a.first().and_then(|f| f.get(0)).is_some_and(Value::is_array) {
        a.iter().map(|l| l.as_array().ok_or_else(|| "expected points".to_string()).and_then(|l| l.iter().map(crate::latlon).collect())).collect()
    } else {
        Ok(vec![a.iter().map(crate::latlon).collect::<Result<_, _>>()?])
    }
}

fn lines_json(lines: &[Vec<LatLon>]) -> Value {
    let one = |l: &Vec<LatLon>| Value::Array(l.iter().map(|p| json!([p.lat(), p.lon()])).collect());
    match lines {
        [l] => one(l),
        _ => Value::Array(lines.iter().map(one).collect()),
    }
}

fn with(p: &Value, k: &str, v: Value) -> Value {
    let mut p = if p.is_object() { p.clone() } else { json!({}) };
    p[k] = v;
    p
}

fn ids_json(ids: &[OsmId]) -> Value {
    Value::Array(ids.iter().map(|i| json!(i.to_string())).collect())
}

fn ids_text(ids: &[OsmId]) -> String {
    let mut t = ids.iter().take(10).map(ToString::to_string).collect::<Vec<_>>().join(", ");
    if ids.len() > 10 {
        t.push_str(&format!(" (+{})", ids.len() - 10));
    }
    t
}

fn to_match(ds: &DataSet) -> Vec<OsmId> {
    let c = ds.changes();
    let mut out: Vec<Prim> = c.modified.iter().chain(&c.deleted).copied().collect();
    for &p in c.created.iter().chain(&c.modified) {
        match p {
            Prim::Way(w) => out.extend(ds.way(w).nodes.iter().map(|&n| Prim::Node(n))),
            Prim::Relation(r) => out.extend(ds.relation(r).members.iter().map(|m| m.prim)),
            Prim::Node(_) => {}
        }
    }
    let mut ids: Vec<OsmId> = out.into_iter().map(|p| ds.osm_id(p)).filter(|i| i.id > 0).collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

impl Editor {
    fn apply_server_match(&mut self, theirs: &DataSet, gone: &[OsmId], ids: &[OsmId], server: &Server) -> Value {
        let Some(l) = self.layer_mut() else { return Value::Null };
        if l.server().is_some() {
            return json!({ "matched": false });
        }
        let differ: Vec<String> = ids
            .iter()
            .filter(|&&id| {
                let ours = l.ds.find(id).map(|p| l.ds.meta(p).version);
                let there = (!gone.contains(&id)).then(|| theirs.find(id).map(|p| theirs.meta(p).version)).flatten();
                ours.is_none() || ours != there
            })
            .map(|id| id.to_string())
            .collect();
        if differ.is_empty() {
            l.ds.server = Some(server.web.clone());
            self.emit(Event::Message(format!("This layer's data is {}'s, so it can be uploaded there", crate::server_label(&server.web))));
            self.emit(Event::LayersChanged);
            return json!({ "matched": true, "checked": ids.len(), "server": server.web });
        }
        let shown: Vec<&str> = differ.iter().take(5).map(String::as_str).collect();
        let list = shown.join(", ") + if differ.len() > shown.len() { "…" } else { "" };
        self.emit(Event::Message(format!("⚠ {} of {} objects aren't on {} as in this layer ({list}), so it still can't be uploaded there", differ.len(), ids.len(), crate::server_label(&server.web))));
        json!({ "matched": false, "checked": ids.len(), "differ": differ })
    }

    pub fn plan_download(&self, id: &str, p: &Value) -> Option<Result<Download, String>> {
        DOWNLOADS.contains(&id).then(|| self.plan(id, p))
    }

    fn plan(&self, id: &str, p: &Value) -> Result<Download, String> {
        let new_layer = p.get("new_layer").and_then(Value::as_bool).unwrap_or(false);
        let plan = |params: Value, label: String, count: usize, server: Server, work: Work| Download { call: ActionCall::new(id, params), label, count, server, journal: true, work };
        Ok(match id {
            "osm.download" => {
                let bbox = bbox_param(p)?;
                let server = self.server_param(p)?;
                let whole = p.get("whole_relations").and_then(Value::as_bool).unwrap_or(false);
                let overpass = p.get("relations_via").and_then(Value::as_str) == Some("overpass");
                let s = server.clone();
                plan(with(p, "server", json!(server.key())), String::new(), 0, server, Box::new(move |progress| {
                    let t = Instant::now();
                    let (mut ds, _, source) = mapache_io::api::download_area(&s, &bbox, progress)?;
                    if whole {
                        mapache_io::api::complete_relations(&s, &mut ds, overpass, progress)?;
                    }
                    let name = crate::download_name(&ds, &bbox);
                    Ok(Fetched::Data { ds, name, new_layer, server: s, source: source_name(source, progress), millis: millis(t), select: None, query: None, by_id: None })
                }))
            }
            "osm.download_query" => {
                let bbox = bbox_param(p)?;
                let query = crate::actions::str_param(p, "query")?.to_string();
                let ql = mapache_io::overpass::ql_for(&query, &bbox)?;
                let server = if p.get("server").is_some() { self.server_param(p)? } else { self.query_server()? };
                let endpoint = server.overpass().ok_or_else(|| format!("{} has no Overpass to query", crate::server_label(&server.web)))?;
                let s = server.clone();
                let mut recorded = p.clone();
                recorded["server"] = json!(server.key());
                let line = query.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with('[') && !l.chars().all(|c| "();".contains(c))).unwrap_or(query.trim());
                let name: String = line.chars().take(40).collect();
                plan(recorded, name.clone(), 0, server, Box::new(move |progress| {
                    let t = Instant::now();
                    let (ds, _) = mapache_io::overpass::download_ql(&endpoint, &ql, progress)?;
                    if ds.node_count() + ds.way_count() + ds.relation_count() == 0 {
                        return Err("Nothing matches the query in this area".into());
                    }
                    let select = Some(matched(&ds, &query));
                    Ok(Fetched::Data { ds, name, new_layer, server: s, source: source_name(mapache_io::api::Source::Overpass, progress), millis: millis(t), select, query: Some((query, bbox)), by_id: None })
                }))
            }
            "osm.download_polygon" | "osm.download_along" => {
                let along = id == "osm.download_along";
                let key = if along { "line" } else { "polygon" };
                let (shapes, label) = match p.get(key) {
                    Some(v) => (lines_param(v)?, String::new()),
                    None => {
                        let f = self.selected_feature().ok_or(if along { "select a line of a reference layer, or pass \"line\"" } else { "select a polygon of a reference layer, or pass \"polygon\"" })?;
                        let shapes: Vec<Vec<LatLon>> = if along { f.lines().into_iter().map(|l| l.to_vec()).collect() } else { f.outer_rings().into_iter().map(|r| r.to_vec()).collect() };
                        (shapes, f.label())
                    }
                };
                if along && shapes.iter().all(|l| l.len() < 2) {
                    return Err("the selected feature has no line".into());
                }
                if !along && shapes.iter().all(|r| r.len() < 3) {
                    return Err("the selected feature is not a polygon".into());
                }
                let width = p.get("width").and_then(Value::as_f64).unwrap_or(100.0).clamp(10.0, 5000.0);
                let server = self.server_param(p)?;
                let name = p.get("name").and_then(Value::as_str).map(str::to_string).or(Some(label.clone())).filter(|l| !l.is_empty()).unwrap_or_else(|| if along { "Download along a line" } else { "Polygon download" }.into());
                let mut params = with(&with(p, key, lines_json(&shapes)), "server", json!(server.key()));
                if along {
                    params["width"] = json!(width);
                }
                let s = server.clone();
                plan(params, label, shapes.len(), server, Box::new(move |progress| {
                    let t = Instant::now();
                    let refs: Vec<&[LatLon]> = shapes.iter().map(|l| l.as_slice()).collect();
                    let (ds, _, source) = if along { mapache_io::api::download_along(&s, &refs, width, progress)? } else { mapache_io::api::download_inside(&s, &refs, progress)? };
                    Ok(Fetched::Data { ds, name, new_layer, server: s, source: source_name(source, progress), millis: millis(t), select: None, query: None, by_id: None })
                }))
            }
            "osm.update" | "osm.download_referrers" => {
                let ids = self.server_objects(p)?;
                let server = self.data_server();
                let (s, list, update) = (server.clone(), ids.clone(), id == "osm.update");
                plan(json!({ "ids": ids_json(&ids) }), String::new(), ids.len(), server, Box::new(move |_| {
                    if update {
                        let (ds, gone) = mapache_io::api::download_latest(&s, &list)?;
                        Ok(Fetched::Update { ds, gone })
                    } else {
                        Ok(Fetched::Referrers(mapache_io::api::download_referrers(&s, &list)?))
                    }
                }))
            }
            "osm.match_server" => {
                let l = self.layer().ok_or("no layer")?;
                if l.server().is_some() {
                    return Err("this layer already says which server its data comes from".into());
                }
                let ids = to_match(&l.ds);
                if ids.is_empty() {
                    return Err("this layer has no objects of a server to check (new objects upload anywhere)".into());
                }
                let server = self.server_param(p)?;
                let (s, list) = (server.clone(), ids.clone());
                plan(json!({ "server": server.key() }), String::new(), ids.len(), server, Box::new(move |_| {
                    let (ds, gone) = mapache_io::api::download_latest(&s, &list)?;
                    Ok(Fetched::ServerMatch { ds, gone, ids: list, server: s })
                }))
            }
            "osm.update_areas" => {
                let (areas, queries) = self.update_sources()?;
                let server = self.data_server();
                let s = server.clone();
                plan(json!({}), String::new(), areas.len() + queries.len(), server, Box::new(move |progress| {
                    let mut ds = DataSet::new();
                    for b in &areas {
                        if progress.is_cancelled() {
                            return Err("cancelled".into());
                        }
                        let (part, _, _) = mapache_io::api::download_area(&s, b, progress)?;
                        ds.merge(&part);
                    }
                    for (q, b) in &queries {
                        progress.check()?;
                        let endpoint = s.overpass().ok_or("no Overpass")?;
                        let (part, _) = mapache_io::overpass::download_ql(&endpoint, &mapache_io::overpass::ql_for(q, b)?, progress)?;
                        ds.merge(&part);
                    }
                    Ok(Fetched::Areas { ds, areas })
                }))
            }
            "osm.download_object" => {
                let ids = crate::actions::object_ids(p)?;
                let server = match p.get("server") {
                    Some(_) => self.server_param(p)?,
                    None => self.data_server(),
                };
                let members = p.get("members").and_then(Value::as_bool).unwrap_or(true);
                let referrers = p.get("referrers").and_then(Value::as_bool).unwrap_or(false);
                let levels = if members { p.get("levels").and_then(Value::as_i64).map_or(0, |n| usize::try_from(n).unwrap_or(usize::MAX)) } else { 0 };
                let label = ids.iter().take(3).map(ToString::to_string).collect::<Vec<_>>().join(", ");
                let (s, list, name) = (server.clone(), ids.clone(), label.clone());
                plan(with(p, "server", json!(server.key())), label, ids.len(), server, Box::new(move |_| {
                    let t = Instant::now();
                    let got = mapache_io::api::download_objects(&s, &list, members, levels, referrers)?;
                    let by_id = NotThere { deleted: got.deleted, missing: got.missing };
                    Ok(Fetched::Data { ds: got.ds, name, new_layer, server: s, source: "OSM API".into(), millis: millis(t), select: Some(list), query: None, by_id: Some(by_id) })
                }))
            }
            "relation.download_members" => {
                let (rels, missing, then) = self.missing_members(p)?;
                let server = self.data_server();
                let s = server.clone();
                plan(json!({ "ids": ids_json(&rels) }), String::new(), missing.len(), server, Box::new(move |_| {
                    let (ds, gone) = mapache_io::api::download_missing(&s, &missing, &then)?;
                    Ok(Fetched::Members { rels, ds, gone: gone.len() })
                }))
            }
            _ => return Err(format!("{id} is not a download")),
        })
    }

    pub fn apply_download(&mut self, f: Fetched) -> Applied {
        let value = match f {
            Fetched::Data { ds, name, new_layer, server, source, millis, select, query, by_id } => {
                let asked = select.as_ref().map_or(0, Vec::len);
                let not_there = |id: &OsmId| by_id.as_ref().is_some_and(|b| b.missing.contains(id) || b.deleted.iter().any(|(d, _)| d == id));
                let came: Vec<OsmId> = select.iter().flatten().copied().filter(|id| !not_there(id)).collect();
                let none_came = by_id.is_some() && came.is_empty();
                let mut r = if none_came { json!({}) } else { self.add_downloaded(ds, &name, new_layer, &server) };
                if let (Some(q), Some(l)) = (query, self.layer_mut())
                    && !l.queries.contains(&q)
                {
                    l.queries.push(q);
                }
                r["millis"] = json!(millis);
                r["source"] = json!(source);
                r["server"] = json!(server.web);
                if select.is_some() && !none_came {
                    let present: Vec<Prim> = came.iter().filter_map(|i| self.resolve(&i.to_string()).ok()).collect();
                    self.set_selection(present);
                }
                if let Some(b) = by_id {
                    r["downloaded"] = ids_json(&came);
                    r["deleted"] = Value::Array(b.deleted.iter().map(|(id, v)| json!({ "id": id.to_string(), "version": v })).collect());
                    r["missing"] = ids_json(&b.missing);
                    let deleted: Vec<OsmId> = b.deleted.iter().map(|(id, _)| *id).collect();
                    let on = crate::server_label(&server.web);
                    let rest = match (deleted.is_empty(), b.missing.is_empty()) {
                        (false, false) => Some(format!("deleted on {on}: {}; never there: {}", ids_text(&deleted), ids_text(&b.missing))),
                        (false, true) => Some(format!("deleted on {on}: {}", ids_text(&deleted))),
                        (true, false) => Some(format!("never on {on}: {}", ids_text(&b.missing))),
                        (true, true) => None,
                    };
                    if let Some(rest) = rest {
                        let n = came.len();
                        if n == 0 {
                            self.emit(Event::Message(format!("Nothing downloaded; {rest}")));
                        } else {
                            self.emit(Event::Message(format!("Downloaded {n} of {asked} objects asked for; {rest}")));
                        }
                    }
                }
                r
            }
            Fetched::Update { ds, gone } => self.apply_update(ds, &gone),
            Fetched::ServerMatch { ds, gone, ids, server } => self.apply_server_match(&ds, &gone, &ids, &server),
            Fetched::Areas { ds, areas } => {
                let (r, absent) = self.apply_area_update(ds, &areas);
                let then = (!absent.is_empty()).then(|| {
                    let server = self.data_server();
                    let (s, list) = (server.clone(), absent.clone());
                    Download {
                        call: ActionCall::new("osm.update", json!({ "ids": ids_json(&absent) })),
                        label: String::new(),
                        count: absent.len(),
                        server,
                        journal: false,
                        work: Box::new(move |_| {
                            let (ds, gone) = mapache_io::api::download_latest(&s, &list)?;
                            Ok(Fetched::Update { ds, gone })
                        }),
                    }
                });
                return Applied { value: r, then };
            }
            Fetched::Referrers(ds) => self.add_referrers(ds),
            Fetched::Members { rels, ds, gone } => self.add_members(&rels, ds, gone),
        };
        Applied { value, then: None }
    }

    pub(crate) fn download_here(&mut self, d: Download) -> Result<Value, String> {
        let f = (d.work)(&Progress::new(0))?;
        let a = self.apply_download(f);
        let mut v = a.value;
        if let Some(then) = a.then {
            v["checked"] = self.download_here(then)?;
        }
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{Meta, Tags};

    fn data(xml: &str) -> DataSet {
        mapache_io::osm_xml::read(xml.as_bytes()).unwrap().0
    }

    #[test]
    fn a_files_data_is_a_servers_when_its_objects_are_there() {
        let file = r#"<osm><node id="1" version="2" lat="1" lon="1" action="modify"/><node id="2" version="1" lat="1" lon="2"/><node id="3" version="5" lat="2" lon="2"/><node id="4" version="1" lat="3" lon="3"/><way id="-1" action="modify"><nd ref="2"/><nd ref="3"/><tag k="highway" v="path"/></way></osm>"#;
        let mut e = Editor::new();
        e.add_layer(crate::Layer::new("file", data(file), None));
        let ids: Vec<String> = to_match(&e.layer().unwrap().ds).iter().map(|i| i.to_string()).collect();
        assert_eq!(ids, ["n1", "n2", "n3"], "changed, and what the new way uses; not node 4");
        let live = Server::live();
        let other = data(r#"<osm><node id="1" version="2" lat="1" lon="1"/><node id="2" version="1" lat="1" lon="2"/><node id="3" version="6" lat="2" lon="2"/></osm>"#);
        let wanted = to_match(&e.layer().unwrap().ds);
        let r = e.apply_server_match(&other, &[], &wanted, &live);
        assert_eq!(r["differ"], json!(["n3"]));
        assert!(e.layer().unwrap().server().is_none());
        let r = e.apply_server_match(&DataSet::new(), &wanted, &wanted, &live);
        assert_eq!(r["matched"], json!(false));
        let same = data(r#"<osm><node id="1" version="2" lat="1" lon="1"/><node id="2" version="1" lat="1" lon="2"/><node id="3" version="5" lat="2" lon="2"/></osm>"#);
        let r = e.apply_server_match(&same, &[], &wanted, &live);
        assert_eq!(r["matched"], json!(true));
        assert_eq!(e.layer().unwrap().server(), Some(live.web.as_str()));
        assert!(e.layer().unwrap().upload_blocker(&live).is_none());
        let mut fresh = Editor::new();
        fresh.add_layer(crate::Layer::new("new", data(r#"<osm><node id="-1" lat="1" lon="1"/></osm>"#), None));
        assert!(fresh.plan_download("osm.match_server", &json!({})).unwrap().is_err());
    }

    #[test]
    fn plans_check_their_params_and_say_what_they_ask() {
        let e = Editor::new();
        assert!(e.plan_download("file.open", &json!({})).is_none(), "not a download");
        assert!(e.plan_download("osm.download", &json!({ "bbox": [1, 2, 3] })).unwrap().is_err(), "a bad bbox is an error");
        assert!(e.plan_download("osm.download_object", &json!({ "ids": ["w12", "nope"] })).unwrap().is_err(), "so is a bad id");
        assert!(e.plan_download("osm.download_object", &json!({ "ids": ["way/12", "https://www.openstreetmap.org/node/3"] })).unwrap().is_ok(), "addresses are ids too");
        assert!(e.plan_download("osm.download_object", &json!({ "ids": ["n-1"] })).unwrap().is_err(), "not a new object");
        let d = e.plan_download("osm.download_along", &json!({ "line": [[0.0, 0.0], [0.0, 0.01]], "server": "dev" })).unwrap().unwrap();
        assert_eq!(d.call.params["server"], "dev");
        assert_eq!(d.call.params["line"], json!([[0.0, 0.0], [0.0, 0.01]]));
        assert_eq!(d.call.params["width"], 100.0);
        let d = e.plan_download("osm.download_polygon", &json!({ "polygon": [[[0.0, 0.0], [0.0, 1.0], [1.0, 1.0]], [[2.0, 2.0], [2.0, 3.0], [3.0, 3.0]]] })).unwrap().unwrap();
        assert_eq!(d.count, 2, "several rings");
        assert!(e.plan_download("osm.download_polygon", &json!({ "polygon": [[0.0, 0.0], [0.0, 1.0]] })).unwrap().is_err(), "two points aren't a polygon");
    }

    #[test]
    fn a_server_of_ones_own_is_journaled_as_itself() {
        let mut e = Editor::new();
        let own = "https://osm.example.org";
        let bbox = json!([0.0, 0.0, 0.001, 0.001]);
        assert!(e.plan_download("osm.download", &json!({ "bbox": bbox, "server": own })).unwrap().is_err(), "an address the user didn't set up");
        e.accounts = vec![crate::Account { server: own.into(), uid: 1, user: "ana".into(), token: "t".into(), permissions: Vec::new(), default: false }];
        assert!(e.plan_download("osm.download", &json!({ "bbox": bbox, "server": own })).unwrap().is_err());
        e.server = Server::by_web(own);
        let d = e.plan_download("osm.download", &json!({ "bbox": bbox, "server": own })).unwrap().unwrap();
        assert_eq!((d.call.params["server"].as_str(), d.server.web.as_str()), (Some(own), own), "replayed from there, not from dev");
    }

    #[test]
    fn what_comes_is_applied_and_objects_selected() {
        let mut e = Editor::new();
        let mut ds = DataSet::new();
        ds.load_node(Meta { id: 7, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(1.0, 1.0));
        ds.finish_load();
        let fetched = Fetched::Data { ds, name: "n7".into(), new_layer: false, server: Server::dev(), source: "OSM API".into(), millis: 5, select: Some(vec!["n7".parse().unwrap()]), query: None, by_id: None };
        let a = e.apply_download(fetched);
        assert!(a.then.is_none());
        assert_eq!(a.value["source"], "OSM API");
        let l = e.layer().unwrap();
        assert_eq!(l.selection, [Prim::Node(l.ds.find_node(7).unwrap())]);
    }

    #[test]
    fn objects_by_id_say_what_didnt_come() {
        let mut e = Editor::new();
        let mut ds = DataSet::new();
        ds.load_node(Meta { id: 7, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(1.0, 1.0));
        ds.finish_load();
        let ids: Vec<OsmId> = ["n7", "w1", "w9"].iter().map(|s| s.parse().unwrap()).collect();
        let by_id = NotThere { deleted: vec![(ids[1], 3)], missing: vec![ids[2]] };
        let fetched = Fetched::Data { ds, name: "n7".into(), new_layer: false, server: Server::dev(), source: "OSM API".into(), millis: 5, select: Some(ids.clone()), query: None, by_id: Some(by_id) };
        let a = e.apply_download(fetched);
        assert_eq!(a.value["downloaded"], json!(["n7"]));
        assert_eq!(a.value["deleted"], json!([{ "id": "w1", "version": 3 }]));
        assert_eq!(a.value["missing"], json!(["w9"]));
        let l = e.layer().unwrap();
        assert_eq!(l.selection, [Prim::Node(l.ds.find_node(7).unwrap())]);

        let layers = e.layers().len();
        let by_id = NotThere { deleted: vec![(ids[1], 3)], missing: vec![ids[2]] };
        let fetched = Fetched::Data { ds: DataSet::new(), name: "w1".into(), new_layer: true, server: Server::dev(), source: "OSM API".into(), millis: 5, select: Some(ids[1..].to_vec()), query: None, by_id: Some(by_id) };
        let a = e.apply_download(fetched);
        assert_eq!((a.value["downloaded"].clone(), e.layers().len()), (json!([]), layers), "no new layer for nothing");
        let l = e.layer().unwrap();
        assert_eq!(l.selection.len(), 1, "the selection as it was");
    }

    #[test]
    fn a_query_is_kept_to_ask_again_and_its_matches_selected() {
        let mut b = mapache_core::testkit::Builder::new();
        let n1 = b.point(1.0, 1.0);
        let n2 = b.point(1.0, 1.001);
        let w = b.way(&[n1, n2], &[("highway", "footway")]);
        let cafe = b.node(1.0005, 1.0005, &[("amenity", "cafe")]);
        let ds = b.done();
        let id = |p| ds.osm_id(p);
        let (w, cafe) = (id(Prim::Way(w)), id(Prim::Node(cafe)));
        let mut both = matched(&ds, "node[amenity];way[highway];(._;>;);out meta;");
        both.sort_by_key(|i| i.to_string());
        let mut want = vec![w, cafe];
        want.sort_by_key(|i| i.to_string());
        assert_eq!(both, want, "Overpass QL: what nothing else needs");
        assert_eq!(matched(&ds, "amenity=cafe"), [cafe], "search syntax: what matches");

        let mut e = Editor::new();
        let area = BBox::from_degrees(0.9, 0.9, 1.1, 1.1);
        let fetched = Fetched::Data { ds, name: "q".into(), new_layer: false, server: Server::live(), source: "overpass.example.org".into(), millis: 5, select: Some(vec![cafe]), query: Some(("amenity=cafe".into(), area)), by_id: None };
        e.apply_download(fetched);
        assert_eq!(e.update_sources().unwrap(), (Vec::new(), vec![("amenity=cafe".to_string(), area)]), "no areas, but the query");
    }
}
