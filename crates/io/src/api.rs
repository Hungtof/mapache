use std::io::BufReader;
use std::sync::{Arc, OnceLock};

use mapache_core::{BBox, DataSet, LatLon};

use crate::osm_auth::Server;
use crate::osm_xml::{self, ReadStats};
use crate::progress::{CountingReader, Progress};

pub const DEFAULT_API: &str = "https://api.openstreetmap.org/api/0.6";
static VERSION: OnceLock<&'static str> = OnceLock::new();

pub fn set_version(v: &'static str) {
    let _ = VERSION.set(v);
}

pub fn version() -> &'static str {
    VERSION.get().copied().unwrap_or(env!("CARGO_PKG_VERSION"))
}

pub fn user_agent() -> String {
    format!("Mapache/{} (OpenStreetMap editor{})", version(), env!("MAPACHE_CONTACT_PART"))
}
pub const MAX_AREA: f64 = 0.25;

pub fn bbox_area(b: &BBox) -> f64 {
    (b.max.lat() - b.min.lat()) * (b.max.lon() - b.min.lon())
}

pub fn download(api: &str, bbox: &BBox) -> Result<(DataSet, ReadStats), String> {
    download_with(api, bbox, &Progress::new(0))
}

const TOO_MANY: &str = "the OSM API refused the request: too many nodes in this area";

pub fn download_with(api: &str, bbox: &BBox, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    if bbox.is_empty() {
        return Err("empty area".into());
    }
    let area = bbox_area(bbox);
    if area > MAX_AREA {
        return Err(format!("area too large for the OSM API ({area:.3} > {MAX_AREA} square degrees); zoom in"));
    }
    let url = format!(
        "{api}/map?bbox={:.7},{:.7},{:.7},{:.7}",
        bbox.min.lon(),
        bbox.min.lat(),
        bbox.max.lon(),
        bbox.max.lat()
    );
    let resp = crate::http::slow_agent().get(&url).call().map_err(|e| match e {
        ureq::Error::StatusCode(400) => TOO_MANY.to_string(),
        ureq::Error::StatusCode(509) => "the OSM API limits download volume; try again later".to_string(),
        other => format!("download failed: {other}"),
    })?;
    let counted = CountingReader::new(resp.into_body().into_reader(), progress.clone());
    let reader = BufReader::with_capacity(1 << 16, counted);
    osm_xml::read_with(reader, Some(progress))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Api,
    Overpass,
}

pub fn download_area(server: &Server, bbox: &BBox, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats, Source), String> {
    if bbox_area(bbox) <= MAX_AREA {
        match download_with(&server.api(), bbox, progress) {
            Ok((ds, st)) => return Ok((ds, st, Source::Api)),
            Err(e) if e == TOO_MANY && server.overpass().is_some() => {}
            Err(e) => return Err(e),
        }
    }
    let Some(overpass) = server.overpass() else {
        return Err(no_overpass(server));
    };
    let (ds, st) = crate::overpass::download_boxes(&overpass, &[*bbox], progress)?;
    Ok((ds, st, Source::Overpass))
}

pub fn download_inside(server: &Server, rings: &[&[LatLon]], progress: &Arc<Progress>) -> Result<(DataSet, ReadStats, Source), String> {
    if let Some(overpass) = server.overpass() {
        let each = (crate::cover::MAX_POLYGON_BOXES / rings.len().max(1)).max(1);
        let boxes: Vec<BBox> = rings.iter().flat_map(|r| crate::cover::cover_ring(r, each)).collect();
        if boxes.is_empty() {
            return Err("no polygon to download".into());
        }
        let (ds, st) = crate::overpass::download_boxes(&overpass, &boxes, progress)?;
        return Ok((ds, st, Source::Overpass));
    }
    let b = BBox::around(rings.iter().flat_map(|r| r.iter().copied()));
    if bbox_area(&b) > MAX_AREA {
        return Err(no_overpass(server));
    }
    let (ds, st) = download_with(&server.api(), &b, progress)?;
    Ok((ds, st, Source::Api))
}

pub fn download_along(server: &Server, lines: &[&[LatLon]], width_m: f64, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats, Source), String> {
    let boxes: Vec<BBox> = lines.iter().flat_map(|l| crate::cover::corridor_boxes(l, width_m)).collect();
    if boxes.is_empty() {
        return Err("no line to download along".into());
    }
    if let Some(overpass) = server.overpass() {
        let (ds, st) = crate::overpass::download_boxes(&overpass, &boxes, progress)?;
        return Ok((ds, st, Source::Overpass));
    }
    if boxes.len() > crate::cover::MAX_API_BOXES {
        return Err(format!("too long for the OSM API ({} requests); use a narrower corridor or a shorter line", boxes.len()));
    }
    let mut ds = DataSet::new();
    let mut stats = ReadStats::default();
    for b in &boxes {
        progress.check()?;
        let (part, st) = download_with(&server.api(), b, progress)?;
        ds.merge(&part);
        stats.nodes += st.nodes;
        stats.ways += st.ways;
        stats.relations += st.relations;
    }
    ds.server = Some(server.web.clone());
    Ok((ds, stats, Source::Api))
}

pub struct Objects {
    pub ds: DataSet,
    pub deleted: Vec<(mapache_core::OsmId, u32)>,
    pub missing: Vec<mapache_core::OsmId>,
}

pub fn download_objects(server: &Server, ids: &[mapache_core::OsmId], members: bool, levels: usize, referrers: bool, progress: &Arc<Progress>) -> Result<Objects, String> {
    use mapache_core::OsmType;
    let rels: Vec<mapache_core::OsmId> = if members { ids.iter().filter(|i| i.kind == OsmType::Relation).copied().collect() } else { Vec::new() };
    let (got, gone) = if levels > 0 && !rels.is_empty() { download_down(server, ids, levels, progress)? } else { download_missing(server, ids, &rels, &[], progress)? };
    let missing: Vec<mapache_core::OsmId> = ids.iter().copied().filter(|id| gone.contains(id)).collect();
    let deleted: Vec<(mapache_core::OsmId, u32)> = ids.iter().filter_map(|&id| got.find(id).map(|p| got.meta(p)).filter(|m| m.is_deleted()).map(|m| (id, m.version))).collect();
    let mut ds = DataSet::new();
    ds.merge_live(&got);
    if referrers {
        let found: Vec<mapache_core::OsmId> = ids.iter().copied().filter(|id| !missing.contains(id) && !deleted.iter().any(|(d, _)| d == id)).collect();
        if !found.is_empty() {
            ds.merge(&download_referrers(server, &found, progress)?);
        }
    }
    ds.server = Some(server.web.clone());
    Ok(Objects { ds, deleted, missing })
}

pub fn download_missing(server: &Server, ids: &[mapache_core::OsmId], then: &[mapache_core::OsmId], whole: &[i64], progress: &Arc<Progress>) -> Result<(DataSet, Vec<mapache_core::OsmId>), String> {
    download_missing_within(server, ids, then, whole, MAX_DOWN, progress)?.ok_or_else(|| format!("More than {n} objects down these relations. Download their area instead", n = MAX_DOWN))
}

#[allow(clippy::type_complexity)]
fn download_missing_within(server: &Server, ids: &[mapache_core::OsmId], then: &[mapache_core::OsmId], whole: &[i64], limit: usize, progress: &Arc<Progress>) -> Result<Option<(DataSet, Vec<mapache_core::OsmId>)>, String> {
    use mapache_core::Prim;
    let mut ds = DataSet::new();
    ds.server = Some(server.web.clone());
    let mut gone = fetch_wanted(server, &mut ds, whole, ids.to_vec(), progress)?;
    let mut fetched = ids.len();
    let mut seen = std::collections::HashSet::new();
    let mut then: Vec<mapache_core::OsmId> = then.to_vec();
    while !then.is_empty() {
        let (mut more, mut next): (Vec<mapache_core::OsmId>, Vec<mapache_core::OsmId>) = (Vec::new(), Vec::new());
        let mut wanted = std::collections::HashSet::new();
        let mut rels = Vec::new();
        for r in then.iter().filter(|id| seen.insert(**id)).filter_map(|id| ds.find_relation(id.id)) {
            if !ds.is_live(Prim::Relation(r)) {
                continue;
            }
            rels.push(r);
            more.extend(ds.missing_members(r).into_iter().filter(|id| !gone.contains(id) && wanted.insert(*id)));
            if ds.holds_routes(r) {
                next.extend(ds.relation(r).members.iter().filter(|m| matches!(m.prim, Prim::Relation(_))).map(|m| ds.osm_id(m.prim)).filter(|id| id.id > 0));
            }
        }
        then = next;
        if more.is_empty() {
            continue;
        }
        fetched += more.len();
        if fetched > limit {
            return Ok(None);
        }
        let whole = worth_whole(&ds, rels);
        gone.extend(fetch_wanted(server, &mut ds, &whole, more, progress)?);
    }
    Ok(Some((ds, gone)))
}

const WHOLE_WAYS: usize = 25;

pub fn worth_whole(ds: &DataSet, rels: impl IntoIterator<Item = mapache_core::RelIdx>) -> Vec<i64> {
    let mut brought = std::collections::HashSet::new();
    let mut whole = Vec::new();
    for r in rels {
        let ways: Vec<mapache_core::OsmId> = ds.missing_members(r).into_iter().filter(|id| id.kind == mapache_core::OsmType::Way && !brought.contains(id)).collect();
        let r = ds.relation(r);
        if r.meta.id > 0 && ways.len() >= WHOLE_WAYS && ways.len() * 2 >= r.members.len() {
            brought.extend(ways);
            whole.push(r.meta.id);
        }
    }
    whole
}

fn fetch_wanted(server: &Server, ds: &mut DataSet, whole: &[i64], mut wanted: Vec<mapache_core::OsmId>, progress: &Arc<Progress>) -> Result<Vec<mapache_core::OsmId>, String> {
    for id in whole {
        if let Some(part) = fetch(&format!("{}/relation/{id}/full", server.api()), progress)? {
            ds.merge(&part);
        }
    }
    wanted.retain(|&id| ds.find(id).is_none_or(|p| ds.is_missing(p)));
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let (part, gone) = download_latest(server, &wanted, progress)?;
    ds.merge(&part);
    Ok(gone)
}

pub const MAX_DOWN: usize = 50_000;

pub fn download_down(server: &Server, ids: &[mapache_core::OsmId], levels: usize, progress: &Arc<Progress>) -> Result<(DataSet, Vec<mapache_core::OsmId>), String> {
    use mapache_core::Prim;
    let (mut ds, mut gone) = download_latest(server, ids, progress)?;
    let mut seen: std::collections::HashSet<i64> = std::collections::HashSet::new();
    let mut fetched = 0;
    for _ in 0..=levels {
        let mut more: Vec<mapache_core::OsmId> = Vec::new();
        let mut wanted = std::collections::HashSet::new();
        let mut rels = Vec::new();
        for r in ds.relation_indices().collect::<Vec<_>>() {
            let p = Prim::Relation(r);
            if !ds.is_live(p) || !seen.insert(ds.osm_id(p).id) {
                continue;
            }
            rels.push(r);
            more.extend(ds.missing_members(r).into_iter().filter(|id| !gone.contains(id) && wanted.insert(*id)));
        }
        if more.is_empty() {
            break;
        }
        fetched += more.len();
        if fetched > MAX_DOWN {
            return Err(format!("More than {n} objects down these relations. Download their area instead", n = MAX_DOWN));
        }
        let whole = worth_whole(&ds, rels);
        gone.extend(fetch_wanted(server, &mut ds, &whole, more, progress)?);
    }
    Ok((ds, gone))
}

pub const MAX_COMPLETE: usize = 10_000;

pub fn complete_relations(server: &Server, ds: &mut DataSet, overpass: bool, progress: &Arc<Progress>) -> Result<(usize, usize), String> {
    use mapache_core::Prim;
    type Wanted = (i64, bool, Vec<mapache_core::OsmId>, Vec<mapache_core::OsmId>);
    let mut wanted: Vec<Wanted> = ds
        .relation_indices()
        .filter(|&r| ds.is_live(Prim::Relation(r)) && ds.tag(Prim::Relation(r), "type") != Some("boundary"))
        .map(|r| {
            let p = Prim::Relation(r);
            let (ids, then) = if ds.tag(p, "type") == Some("superroute") { (ds.missing_members(r), Vec::new()) } else { ds.members_to_download(r) };
            (ds.osm_id(p).id, ds.tag(p, "type") == Some("route_master"), ids, then)
        })
        .filter(|(.., ids, _)| !ids.is_empty())
        .collect();
    wanted.sort_by_key(|(.., ids, _)| ids.len());
    let (mut ids, mut then, mut rels, mut deep): (Vec<mapache_core::OsmId>, Vec<mapache_core::OsmId>, Vec<i64>, Vec<i64>) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut seen = std::collections::HashSet::new();
    let (mut done, mut left) = (0, 0);
    for (id, down, want, routes) in wanted {
        if ids.len() + want.len() > MAX_COMPLETE {
            left += 1;
            continue;
        }
        done += 1;
        if id > 0 {
            if down { deep.push(id) } else { rels.push(id) }
        }
        ids.extend(want.into_iter().filter(|id| seen.insert(*id)));
        then.extend(routes);
    }
    if let (true, Some(endpoint), false) = (overpass, server.overpass(), rels.is_empty() && deep.is_empty()) {
        match crate::overpass::download_ql(&endpoint, &complete_ql(&rels, &deep), progress) {
            Ok((part, _)) => {
                ds.merge(&part);
                return Ok((done, left));
            }
            Err(e) if progress.is_cancelled() => return Err(e),
            Err(_) => {}
        }
    }
    progress.check()?;
    if !ids.is_empty() {
        let completed = rels.iter().filter_map(|&id| ds.find_relation(id)).chain(deep.iter().filter_map(|&id| ds.find_relation(id)).flat_map(|r| ds.with_routes(r)));
        let whole = worth_whole(ds, completed);
        let Some((part, _)) = download_missing_within(server, &ids, &then, &whole, MAX_DOWN, progress)? else { return Ok((0, done + left)) };
        ds.merge(&part);
    }
    Ok((done, left))
}

fn complete_ql(rels: &[i64], deep: &[i64]) -> String {
    let list = |ids: &[i64]| {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids.dedup();
        ids.iter().map(i64::to_string).collect::<Vec<_>>().join(",")
    };
    let mut sets = String::new();
    let mut out = String::new();
    if !rels.is_empty() {
        sets += &format!("rel(id:{})->.r;", list(rels));
        out += ".r;.r>;";
    }
    if !deep.is_empty() {
        sets += &format!("rel(id:{})->.d;", list(deep));
        out += ".d;.d>>;";
    }
    format!("[out:xml][timeout:120];{sets}({out});out meta;")
}

pub fn download_latest(server: &Server, ids: &[mapache_core::OsmId], progress: &Arc<Progress>) -> Result<(DataSet, Vec<mapache_core::OsmId>), String> {
    use mapache_core::OsmType;
    let api = server.api();
    let mut ds = DataSet::new();
    let of = |k: OsmType| -> Vec<i64> { ids.iter().filter(|i| i.kind == k).map(|i| i.id).collect() };
    let mut gone = fetch_many(&api, OsmType::Way, &of(OsmType::Way), &mut ds, progress)?;
    let mut nodes = of(OsmType::Node);
    for id in placeholder_nodes(&ds) {
        if !nodes.contains(&id) {
            nodes.push(id);
        }
    }
    gone.extend(fetch_many(&api, OsmType::Relation, &of(OsmType::Relation), &mut ds, progress)?);
    gone.extend(fetch_many(&api, OsmType::Node, &nodes, &mut ds, progress)?);
    ds.server = Some(server.web.clone());
    Ok((ds, gone))
}

pub fn download_referrers(server: &Server, ids: &[mapache_core::OsmId], progress: &Arc<Progress>) -> Result<DataSet, String> {
    use mapache_core::OsmType;
    let api = server.api();
    let mut ds = DataSet::new();
    for id in ids.iter().filter(|i| i.id > 0) {
        let kinds: &[&str] = if id.kind == OsmType::Node { &["ways", "relations"] } else { &["relations"] };
        for k in kinds {
            if let Some(part) = fetch(&format!("{api}/{}/{}/{k}", id.kind.name(), id.id), progress)? {
                ds.merge(&part);
            }
        }
    }
    let nodes = placeholder_nodes(&ds);
    fetch_many(&api, OsmType::Node, &nodes, &mut ds, progress)?;
    ds.server = Some(server.web.clone());
    Ok(ds)
}

pub fn download_versions(server: &Server, wanted: &[(mapache_core::OsmId, u32)]) -> Result<Versions, String> {
    let api = server.api();
    let mut out = Versions::default();
    for kind in [mapache_core::OsmType::Node, mapache_core::OsmType::Way, mapache_core::OsmType::Relation] {
        let of: Vec<(i64, u32)> = wanted.iter().filter(|(i, _)| i.kind == kind).map(|(i, v)| (i.id, *v)).collect();
        for chunk in of.chunks(100) {
            fetch_versions(&api, kind, chunk, &mut out)?;
        }
    }
    Ok(out)
}

#[derive(Default)]
pub struct Versions {
    pub ds: DataSet,
    pub absent: Vec<mapache_core::OsmId>,
    pub hidden: Vec<mapache_core::OsmId>,
    pub unasked: Vec<mapache_core::OsmId>,
}

fn fetch_versions(api: &str, kind: mapache_core::OsmType, items: &[(i64, u32)], out: &mut Versions) -> Result<(), String> {
    if !out.absent.is_empty() {
        out.unasked.extend(items.iter().map(|&(id, _)| mapache_core::OsmId { kind, id }));
        return Ok(());
    }
    let name = kind.name();
    let list: Vec<String> = items.iter().map(|(id, v)| format!("{id}v{v}")).collect();
    let status = match crate::http::slow_agent().get(&format!("{api}/{name}s?{name}s={}", list.join(","))).call() {
        Ok(resp) => {
            out.ds.merge(&osm_xml::read_with(BufReader::new(resp.into_body().into_reader()), None)?.0);
            return Ok(());
        }
        Err(ureq::Error::StatusCode(s @ (403 | 404 | 410))) => s,
        Err(e) => return Err(format!("download failed: {e}")),
    };
    if let [(id, _)] = items {
        let id = mapache_core::OsmId { kind, id: *id };
        if status == 403 { out.hidden.push(id) } else { out.absent.push(id) }
        return Ok(());
    }
    let (a, b) = items.split_at(items.len() / 2);
    fetch_versions(api, kind, a, out)?;
    fetch_versions(api, kind, b, out)
}

fn fetch_many(api: &str, kind: mapache_core::OsmType, ids: &[i64], ds: &mut DataSet, progress: &Arc<Progress>) -> Result<Vec<mapache_core::OsmId>, String> {
    let mut gone = Vec::new();
    for chunk in ids.chunks(200) {
        fetch_list(api, kind, chunk, ds, &mut gone, progress)?;
    }
    Ok(gone)
}

fn fetch_list(api: &str, kind: mapache_core::OsmType, ids: &[i64], ds: &mut DataSet, gone: &mut Vec<mapache_core::OsmId>, progress: &Arc<Progress>) -> Result<(), String> {
    let name = kind.name();
    let list: Vec<String> = ids.iter().map(i64::to_string).collect();
    match fetch(&format!("{api}/{name}s?{name}s={}", list.join(",")), progress)? {
        Some(part) => {
            ds.merge(&part);
        }
        None if ids.len() == 1 => gone.push(mapache_core::OsmId { kind, id: ids[0] }),
        None => {
            let (a, b) = ids.split_at(ids.len() / 2);
            fetch_list(api, kind, a, ds, gone, progress)?;
            fetch_list(api, kind, b, ds, gone, progress)?;
        }
    }
    Ok(())
}

fn fetch(url: &str, progress: &Arc<Progress>) -> Result<Option<DataSet>, String> {
    progress.check()?;
    match crate::http::slow_agent().get(url).call() {
        Ok(resp) => {
            let counted = CountingReader::new(resp.into_body().into_reader(), progress.clone());
            let got = osm_xml::read_with(BufReader::new(counted), None);
            progress.check()?;
            Ok(Some(got?.0))
        }
        Err(ureq::Error::StatusCode(404 | 410)) => Ok(None),
        Err(e) => Err(format!("download failed: {e}")),
    }
}

fn placeholder_nodes(ds: &DataSet) -> Vec<i64> {
    let mut nodes = Vec::new();
    for w in ds.way_indices() {
        for &n in &ds.way(w).nodes {
            let m = &ds.node(n).meta;
            if m.is_incomplete() && !nodes.contains(&m.id) {
                nodes.push(m.id);
            }
        }
    }
    nodes
}

fn no_overpass(server: &Server) -> String {
    format!("area too large for the API of the {} (at most {MAX_AREA} square degrees; it has no Overpass for larger ones); download a smaller area", server.name)
}

#[cfg(test)]
mod tests {
    #[test]
    fn user_agent_says_who_to_reach() {
        let contact = env!("MAPACHE_CONTACT_PART");
        let ua = user_agent();
        assert!(ua.starts_with("Mapache/") && ua.ends_with(&format!("(OpenStreetMap editor{contact})")), "{ua}");
        eprintln!("{ua}");
    }

    use super::*;

    #[test]
    fn only_openstreetmap_org_has_overpass() {
        assert!(Server::live().overpass().is_some());
        assert!(Server::dev().overpass().is_none());
    }

    #[test]
    fn large_areas_fail_on_the_dev_server_without_asking_it() {
        let big = BBox::from_degrees(19.0, -99.5, 20.0, -98.5);
        let Err(e) = download_area(&Server::dev(), &big, &Progress::new(0)) else { panic!("downloaded") };
        assert!(e.contains("development server") && e.contains("no Overpass"), "{e}");
        let ring = [big.min, LatLon::from_degrees(19.0, -98.5), big.max];
        let Err(e) = download_inside(&Server::dev(), &[&ring], &Progress::new(0)) else { panic!("downloaded") };
        assert!(e.contains("no Overpass"), "{e}");
    }

    #[test]
    fn referrers_of_a_node_with_the_ways_nodes() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (200, xml(r#"<way id="10" version="2"><nd ref="1"/><nd ref="2"/><tag k="highway" v="footway"/></way>"#)),
            (200, xml(r#"<relation id="5" version="1"><member type="way" ref="10" role=""/></relation>"#)),
            (200, xml(r#"<node id="1" version="1" lat="1" lon="1"/><node id="2" version="1" lat="2" lon="2"/>"#)),
        ]);
        let ds = download_referrers(&server, &["n1".parse().unwrap()], &Progress::new(0)).unwrap();
        let w = ds.find_way(10).unwrap();
        assert!(ds.way(w).nodes.iter().all(|&n| !ds.node(n).meta.is_incomplete()), "the way comes whole");
        assert!(ds.find_relation(5).is_some());
        let seen = h.join().unwrap();
        assert!(seen[0].starts_with("GET /api/0.6/node/1/ways") && seen[1].starts_with("GET /api/0.6/node/1/relations"), "{seen:?}");
        assert!(seen[2].starts_with("GET /api/0.6/nodes?nodes=1,2"), "{}", seen[2]);
    }

    #[test]
    fn objects_at_versions_stop_at_the_first_absent() {
        let (server, h) = crate::upload::tests::fake_api(vec![(404, String::new()), (404, String::new())]);
        let id = |s: &str| s.parse::<mapache_core::OsmId>().unwrap();
        let got = download_versions(&server, &[(id("n1"), 1), (id("n2"), 1), (id("w5"), 1)]).unwrap();
        assert_eq!((got.absent, got.unasked), (vec![id("n1")], vec![id("n2"), id("w5")]));
        assert_eq!(h.join().unwrap().len(), 2, "the list, then its first half");
    }

    #[test]
    fn objects_at_versions_and_those_the_server_wont_give() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (404, String::new()),
            (200, xml(r#"<node id="1" version="2" lat="1" lon="1"/>"#)),
            (403, String::new()),
            (200, xml(r#"<node id="2" version="1" lat="2" lon="2"/>"#)),
            (403, String::new()),
            (404, String::new()),
        ]);
        let id = |s: &str| s.parse::<mapache_core::OsmId>().unwrap();
        let got = download_versions(&server, &[(id("n1"), 2), (id("n2"), 1), (id("n3"), 4), (id("w10"), 3)]).unwrap();
        assert!(got.ds.find(id("n1")).is_some() && got.ds.find(id("n2")).is_some());
        assert_eq!((got.hidden, got.absent), (vec![id("n3")], vec![id("w10")]));
        let seen: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap_or_default().to_string()).collect();
        let asked: Vec<&str> = seen.iter().map(|l| l.split_whitespace().nth(1).unwrap_or_default()).collect();
        assert_eq!(asked, ["/api/0.6/nodes?nodes=1v2,2v1,3v4", "/api/0.6/nodes?nodes=1v2", "/api/0.6/nodes?nodes=2v1,3v4", "/api/0.6/nodes?nodes=2v1", "/api/0.6/nodes?nodes=3v4", "/api/0.6/ways?ways=10v3"]);
    }

    #[test]
    fn whole_relations_in_one_overpass_query() {
        assert_eq!(complete_ql(&[7, 3, 7], &[]), "[out:xml][timeout:120];rel(id:3,7)->.r;(.r;.r>;);out meta;");
        assert_eq!(complete_ql(&[3], &[9]), "[out:xml][timeout:120];rel(id:3)->.r;rel(id:9)->.d;(.r;.r>;.d;.d>>;);out meta;");
    }

    #[test]
    fn relations_completed_after_an_area_but_not_boundaries() {
        use mapache_core::{Member, Meta, Prim};
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (200, xml(r#"<way id="10" version="1"><nd ref="1"/><nd ref="2"/></way>"#)),
            (200, xml(r#"<node id="1" version="1" lat="0" lon="0"/><node id="2" version="1" lat="1" lon="1"/>"#)),
        ]);
        let mut ds = DataSet::new();
        let w10 = ds.load_way_ref(10);
        let w20 = ds.load_way_ref(20);
        let route = ds.make_tags([("type", "route")]);
        let boundary = ds.make_tags([("type", "boundary")]);
        let role = ds.intern("");
        ds.load_relation(Meta { id: 5, version: 1, ..Default::default() }, route, vec![Member { prim: Prim::Way(w10), role }]);
        ds.load_relation(Meta { id: 6, version: 1, ..Default::default() }, boundary, vec![Member { prim: Prim::Way(w20), role }]);
        ds.finish_load();
        assert_eq!(complete_relations(&server, &mut ds, true, &Progress::new(0)).unwrap(), (1, 0), "no Overpass on this server: the API");
        let r5 = ds.find_relation(5).unwrap();
        assert!(ds.missing_members(r5).is_empty(), "the route came whole");
        let r6 = ds.find_relation(6).unwrap();
        assert_eq!(ds.missing_members(r6).len(), 1, "the boundary stays as it was");
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap().to_string()).collect();
        assert_eq!(urls, ["GET /api/0.6/ways?ways=10 HTTP/1.1", "GET /api/0.6/nodes?nodes=1,2 HTTP/1.1"]);
    }

    #[test]
    fn a_superroute_after_an_area_one_level_only() {
        use mapache_core::{Member, Meta, Prim};
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![(200, xml(r#"<relation id="8" version="1"><member type="way" ref="10" role=""/></relation>"#))]);
        let mut ds = DataSet::new();
        let r8 = ds.load_relation_ref(8);
        let sup = ds.make_tags([("type", "superroute")]);
        let role = ds.intern("");
        ds.load_relation(Meta { id: 7, version: 1, ..Default::default() }, sup, vec![Member { prim: Prim::Relation(r8), role }]);
        ds.finish_load();
        assert_eq!(complete_relations(&server, &mut ds, true, &Progress::new(0)).unwrap(), (1, 0));
        let r8 = ds.find_relation(8).unwrap();
        assert_eq!(ds.missing_members(r8).len(), 1, "the route came, not its ways");
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap().to_string()).collect();
        assert_eq!(urls, ["GET /api/0.6/relations?relations=8 HTTP/1.1"]);
    }

    #[test]
    fn a_route_masters_routes_then_their_members() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (200, xml(r#"<relation id="21" version="1"><member type="way" ref="10" role=""/><member type="node" ref="3" role="stop"/></relation>"#)),
            (200, xml(r#"<way id="10" version="1"><nd ref="1"/><nd ref="2"/></way>"#)),
            (200, xml(r#"<node id="3" version="1" lat="0" lon="0"/><node id="1" version="1" lat="1" lon="1"/><node id="2" version="1" lat="2" lon="2"/>"#)),
        ]);
        let r21: mapache_core::OsmId = "r21".parse().unwrap();
        let (ds, gone) = download_missing(&server, &[r21], &[r21], &[], &Progress::new(0)).unwrap();
        assert!(gone.is_empty());
        let r = ds.find_relation(21).unwrap();
        assert!(ds.missing_members(r).is_empty(), "the route came whole");
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap().to_string()).collect();
        assert_eq!(urls, ["GET /api/0.6/relations?relations=21 HTTP/1.1", "GET /api/0.6/ways?ways=10 HTTP/1.1", "GET /api/0.6/nodes?nodes=3,1,2 HTTP/1.1"]);
    }

    #[test]
    fn a_superroutes_routes_level_by_level() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let sup = r#"<tag k="type" v="superroute"/>"#;
        let (server, h) = crate::upload::tests::fake_api(vec![
            (200, xml(&format!(r#"<relation id="1" version="1"><member type="relation" ref="2" role=""/><member type="relation" ref="3" role=""/>{sup}</relation>"#))),
            (200, xml(&format!(r#"<relation id="2" version="1"><member type="way" ref="10" role=""/></relation><relation id="3" version="1"><member type="relation" ref="4" role=""/>{sup}</relation>"#))),
            (200, xml(r#"<way id="10" version="1"><nd ref="1"/><nd ref="2"/></way>"#)),
            (200, xml(r#"<relation id="4" version="1"><member type="way" ref="11" role=""/></relation>"#)),
            (200, xml(r#"<node id="1" version="1" lat="1" lon="1"/><node id="2" version="1" lat="2" lon="2"/>"#)),
            (200, xml(r#"<way id="11" version="1"><nd ref="2"/><nd ref="3"/></way>"#)),
            (200, xml(r#"<node id="2" version="1" lat="2" lon="2"/><node id="3" version="1" lat="3" lon="3"/>"#)),
        ]);
        let r1: mapache_core::OsmId = "r1".parse().unwrap();
        let (ds, gone) = download_missing(&server, &[r1], &[r1], &[], &Progress::new(0)).unwrap();
        assert!(gone.is_empty());
        for id in [1, 2, 3, 4] {
            assert!(ds.missing_members(ds.find_relation(id).unwrap()).is_empty(), "r{id} came whole");
        }
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.split_whitespace().nth(1).unwrap().to_string()).collect();
        assert_eq!(urls, ["/api/0.6/relations?relations=1", "/api/0.6/relations?relations=2,3", "/api/0.6/ways?ways=10", "/api/0.6/relations?relations=4", "/api/0.6/nodes?nodes=1,2", "/api/0.6/ways?ways=11", "/api/0.6/nodes?nodes=2,3"]);
    }

    #[test]
    fn a_superrelation_whole_down_its_relations_and_a_loop_ends() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (200, xml(r#"<relation id="1" version="1"><member type="relation" ref="2" role=""/><member type="relation" ref="3" role=""/></relation>"#)),
            (200, xml(r#"<relation id="2" version="1"><member type="way" ref="10" role=""/></relation><relation id="3" version="1"><member type="relation" ref="1" role=""/><member type="node" ref="4" role=""/></relation>"#)),
            (200, xml(r#"<way id="10" version="1"><nd ref="1"/><nd ref="2"/></way>"#)),
            (200, xml(r#"<node id="4" version="1" lat="0" lon="0"/><node id="1" version="1" lat="1" lon="1"/><node id="2" version="1" lat="2" lon="2"/>"#)),
        ]);
        let ids: Vec<mapache_core::OsmId> = vec!["r1".parse().unwrap()];
        let got = download_objects(&server, &ids, true, 5, false, &Progress::new(0)).unwrap();
        let ds = &got.ds;
        for id in [1, 2, 3] {
            let r = ds.find_relation(id).unwrap();
            assert!(ds.missing_members(r).is_empty(), "r{id} came whole");
        }
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap().to_string()).collect();
        assert_eq!(urls, ["GET /api/0.6/relations?relations=1 HTTP/1.1", "GET /api/0.6/relations?relations=2,3 HTTP/1.1", "GET /api/0.6/ways?ways=10 HTTP/1.1", "GET /api/0.6/nodes?nodes=4,1,2 HTTP/1.1"]);
    }

    #[test]
    fn sublevels_stop_where_asked() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (200, xml(r#"<relation id="1" version="1"><member type="relation" ref="2" role=""/></relation>"#)),
            (200, xml(r#"<relation id="2" version="1"><member type="relation" ref="3" role=""/></relation>"#)),
            (200, xml(r#"<relation id="3" version="1"><member type="way" ref="10" role=""/></relation>"#)),
        ]);
        let got = download_objects(&server, &["r1".parse().unwrap()], true, 1, false, &Progress::new(0)).unwrap();
        let ds = &got.ds;
        let r = |id| ds.find_relation(id).unwrap();
        assert!(ds.missing_members(r(1)).is_empty() && ds.missing_members(r(2)).is_empty());
        assert_eq!(ds.missing_members(r(3)), ["w10".parse().unwrap()], "one level down only");
        assert_eq!(h.join().unwrap().len(), 3);
    }

    #[test]
    fn objects_by_id_the_deleted_and_missing_said_not_stopping_the_rest() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (404, String::new()),
            (200, xml(r#"<way id="10" version="1"><nd ref="1"/></way>"#)),
            (404, String::new()),
            (200, xml(r#"<relation id="5" version="1"><member type="way" ref="20" role=""/></relation>"#)),
            (200, xml(r#"<node id="3" version="2" visible="false"/><node id="1" version="1" lat="1" lon="1"/>"#)),
            (200, xml(r#"<way id="20" version="1"><nd ref="2"/></way>"#)),
            (200, xml(r#"<node id="2" version="1" lat="2" lon="2"/>"#)),
            (200, xml(r#"<relation id="6" version="1"><member type="way" ref="10" role=""/></relation>"#)),
            (200, xml("")),
        ]);
        let ids: Vec<mapache_core::OsmId> = ["w10", "w11", "r5", "n3"].iter().map(|s| s.parse().unwrap()).collect();
        let got = download_objects(&server, &ids, true, 0, true, &Progress::new(0)).unwrap();
        assert_eq!(got.missing, ["w11".parse().unwrap()], "never there");
        assert_eq!(got.deleted, [("n3".parse().unwrap(), 2)], "deleted there, with its last version");
        let ds = &got.ds;
        assert!(ds.find_node(3).is_none(), "a deleted one isn't added");
        let w20 = ds.find_way(20).unwrap();
        assert!(ds.way(w20).nodes.iter().all(|&n| ds.node(n).meta.is_live()), "the relation's members came");
        assert!(ds.find_relation(6).is_some_and(|r| ds.relation(r).meta.is_live()), "and the way's parent");
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap().to_string()).collect();
        assert_eq!(urls[..3], ["GET /api/0.6/ways?ways=10,11 HTTP/1.1", "GET /api/0.6/ways?ways=10 HTTP/1.1", "GET /api/0.6/ways?ways=11 HTTP/1.1"]);
        assert_eq!(urls[7..], ["GET /api/0.6/way/10/relations HTTP/1.1", "GET /api/0.6/relation/5/relations HTTP/1.1"], "parents only of those found");
    }

    #[test]
    fn a_list_with_a_missing_id_is_asked_again_in_halves() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let nodes = |ids: &[i64]| xml(&ids.iter().map(|i| format!(r#"<node id="{i}" version="1" lat="0" lon="0"/>"#)).collect::<String>());
        let (server, h) = crate::upload::tests::fake_api(vec![(404, String::new()), (200, nodes(&[1, 2, 3, 4])), (404, String::new()), (404, String::new()), (200, nodes(&[5])), (404, String::new()), (200, nodes(&[7, 8]))]);
        let ids: Vec<mapache_core::OsmId> = (1..=8).map(|i| mapache_core::OsmId { kind: mapache_core::OsmType::Node, id: i }).collect();
        let (ds, gone) = download_latest(&server, &ids, &Progress::new(0)).unwrap();
        assert_eq!(gone, ["n6".parse().unwrap()]);
        assert!([1, 2, 3, 4, 5, 7, 8].iter().all(|&i| ds.find_node(i).is_some()));
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap().trim_start_matches("GET /api/0.6/nodes?nodes=").trim_end_matches(" HTTP/1.1").to_string()).collect();
        assert_eq!(urls, ["1,2,3,4,5,6,7,8", "1,2,3,4", "5,6,7,8", "5,6", "5", "6", "7,8"], "7 requests, not 9");
    }

    #[test]
    fn missing_members_in_few_requests() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (404, String::new()),
            (200, xml(r#"<way id="10" version="2"><nd ref="1"/><nd ref="2"/></way>"#)),
            (404, String::new()),
            (200, xml(r#"<relation id="5" version="1"><member type="node" ref="99" role=""/></relation>"#)),
            (200, xml(r#"<node id="3" version="1" lat="0" lon="0"/><node id="1" version="1" lat="1" lon="1"/><node id="2" version="1" lat="2" lon="2"/>"#)),
        ]);
        let ids: Vec<mapache_core::OsmId> = ["w10", "w11", "r5", "n3"].iter().map(|s| s.parse().unwrap()).collect();
        let (ds, gone) = download_missing(&server, &ids, &[], &[], &Progress::new(0)).unwrap();
        assert_eq!(gone, ["w11".parse().unwrap()]);
        let w = ds.find_way(10).unwrap();
        assert!(ds.way(w).nodes.iter().all(|&n| ds.node(n).meta.is_live()), "way nodes downloaded");
        assert!(ds.find_relation(5).is_some_and(|r| ds.relation(r).meta.is_live()));
        assert!(ds.node(ds.find_node(99).unwrap()).meta.is_incomplete(), "child relation members stay placeholders");
        let urls: Vec<String> = h.join().unwrap().iter().map(|r| r.lines().next().unwrap().to_string()).collect();
        assert_eq!(urls, [
            "GET /api/0.6/ways?ways=10,11 HTTP/1.1",
            "GET /api/0.6/ways?ways=10 HTTP/1.1",
            "GET /api/0.6/ways?ways=11 HTTP/1.1",
            "GET /api/0.6/relations?relations=5 HTTP/1.1",
            "GET /api/0.6/nodes?nodes=3,1,2 HTTP/1.1",
        ]);
    }

    fn ways(ids: std::ops::Range<i64>) -> String {
        ids.map(|i| format!(r#"<way id="{i}" version="1"><nd ref="{}"/></way>"#, i + 1000)).collect()
    }
    fn nodes_of(ids: std::ops::Range<i64>) -> String {
        ids.map(|i| format!(r#"<node id="{}" version="1" lat="1" lon="1"/>"#, i + 1000)).collect()
    }
    fn relation_of(id: i64, ids: std::ops::Range<i64>) -> String {
        format!(r#"<relation id="{id}" version="1">{}</relation>"#, ids.map(|i| format!(r#"<member type="way" ref="{i}" role=""/>"#)).collect::<String>())
    }
    fn asked(h: std::thread::JoinHandle<Vec<String>>) -> Vec<String> {
        h.join().unwrap().iter().map(|r| r.split_whitespace().nth(1).unwrap().trim_start_matches("/api/0.6/").to_string()).collect()
    }

    #[test]
    fn relations_of_many_ways_are_asked_for_whole() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let (server, h) = crate::upload::tests::fake_api(vec![
            (200, xml(&format!(r#"<relation id="1" version="1">{}</relation>"#, [2, 3, 4].map(|i| format!(r#"<member type="relation" ref="{i}" role=""/>"#)).concat()))),
            (200, xml(&(relation_of(2, 100..130) + &relation_of(3, 200..230) + &relation_of(4, 300..302)))),
            (200, xml(&(nodes_of(100..130) + &ways(100..130) + &relation_of(2, 100..130)))),
            (410, String::new()),
            (200, xml(&(ways(200..230) + &ways(300..302)))),
            (200, xml(&(nodes_of(200..230) + &nodes_of(300..302)))),
        ]);
        let progress = Progress::new(0);
        let got = download_objects(&server, &["r1".parse().unwrap()], true, 5, false, &progress).unwrap();
        for id in [1, 2, 3, 4] {
            assert!(got.ds.missing_members(got.ds.find_relation(id).unwrap()).is_empty(), "r{id} came whole");
        }
        assert_eq!((got.ds.way_count(), got.ds.node_count()), (62, 62));
        let urls = asked(h);
        assert_eq!(urls[..4], ["relations?relations=1", "relations?relations=2,3,4", "relation/2/full", "relation/3/full"]);
        assert!(urls[4].starts_with("ways?ways=200,201,") && urls[4].ends_with(",300,301"), "{}", urls[4]);
        assert!(progress.read.load(std::sync::atomic::Ordering::Relaxed) > 1000, "what came is counted");
    }

    #[test]
    fn missing_members_of_many_ways_come_with_their_relation() {
        let xml = |body: &str| format!(r#"<osm version="0.6">{body}</osm>"#);
        let whole = |id, r: std::ops::Range<i64>| (200, xml(&(nodes_of(r.clone()) + &ways(r.clone()) + &relation_of(id, r))));
        let (server, h) = crate::upload::tests::fake_api(vec![whole(5, 100..140), (200, xml(&relation_of(6, 200..240))), whole(6, 200..240)]);
        let r6: mapache_core::OsmId = "r6".parse().unwrap();
        let ids: Vec<mapache_core::OsmId> = (100..140).map(|id| mapache_core::OsmId { kind: mapache_core::OsmType::Way, id }).chain([r6]).collect();
        let (ds, gone) = download_missing(&server, &ids, &[r6], &[5], &Progress::new(0)).unwrap();
        assert!(gone.is_empty() && ids.iter().all(|&id| ds.find(id).is_some_and(|p| !ds.is_missing(p))));
        assert_eq!(ds.server.as_deref(), Some(server.web.as_str()));
        assert_eq!(asked(h), ["relation/5/full", "relations?relations=6", "relation/6/full"]);
    }

    #[test]
    fn whole_only_when_it_saves_requests() {
        let body = relation_of(1, 100..130) + &relation_of(2, 100..130) + &relation_of(3, 200..224) + &ways(400..440) + &nodes_of(400..440) + &relation_of(4, 400..470) + &relation_of(5, 500..525);
        let ds = osm_xml::read(format!(r#"<osm version="0.6">{body}</osm>"#).as_bytes()).unwrap().0;
        let of = |id| ds.find_relation(id).unwrap();
        assert_eq!(worth_whole(&ds, [1, 2, 3, 4, 5].map(of)), [1, 5]);
    }

    #[test]
    fn a_download_by_id_cancelled_midway_ends() {
        use std::io::{BufRead, Write};
        use std::sync::atomic::Ordering;
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Server { name: "fake".into(), web: format!("http://{}", l.local_addr().unwrap()) };
        let progress = Progress::new(0);
        let p = progress.clone();
        let h = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            for line in BufReader::new(s.try_clone().unwrap()).lines() {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            let part = nodes_of(1..200);
            write!(s, "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n<osm>{part}", part.len() * 10).unwrap();
            while p.read.load(Ordering::Relaxed) == 0 {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            p.cancel();
            let _ = s.write_all(part.as_bytes());
            l.set_nonblocking(true).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(200));
            l.accept().is_err()
        });
        let ids: Vec<mapache_core::OsmId> = (1..500).map(|id| mapache_core::OsmId { kind: mapache_core::OsmType::Node, id }).collect();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(download_latest(&server, &ids, &progress).map(|_| ())));
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(10)), Ok(Err("cancelled".to_string())));
        assert!(h.join().unwrap(), "no more requests");
    }
}
