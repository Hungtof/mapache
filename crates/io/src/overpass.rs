use std::io::{BufReader, Read};
use std::sync::Arc;

use mapache_core::{BBox, DataSet};

use crate::osm_xml::{self, ReadStats};
use crate::progress::{CountingReader, Progress};

pub const PUBLIC: &[(&str, &str)] = &[
    ("overpass-api.de", "https://overpass-api.de/api/interpreter"),
    ("overpass.openstreetmap.fr", "https://overpass.openstreetmap.fr/api/interpreter"),
    ("overpass.private.coffee", "https://overpass.private.coffee/api/interpreter"),
    ("maps.mail.ru (VK)", "https://maps.mail.ru/osm/tools/overpass/api/interpreter"),
];

const PAUSE_AFTER_429: std::time::Duration = std::time::Duration::from_secs(30);

const PAUSE_AFTER_REFUSAL: std::time::Duration = std::time::Duration::from_secs(3600);

static TOLD_TO_WAIT: std::sync::Mutex<Vec<(String, std::time::Instant, u16)>> = std::sync::Mutex::new(Vec::new());

fn wait_left(endpoint: &str) -> Option<(std::time::Duration, u16)> {
    let told = TOLD_TO_WAIT.lock().unwrap_or_else(|e| e.into_inner());
    let (_, until, status) = told.iter().find(|(e, ..)| e == endpoint)?;
    let left = until.saturating_duration_since(std::time::Instant::now());
    (!left.is_zero()).then_some((left, *status))
}

fn told_to_wait(endpoint: &str, status: u16) {
    let pause = if status == 429 { PAUSE_AFTER_429 } else { PAUSE_AFTER_REFUSAL };
    let mut told = TOLD_TO_WAIT.lock().unwrap_or_else(|e| e.into_inner());
    told.retain(|(e, ..)| e != endpoint);
    told.push((endpoint.to_string(), std::time::Instant::now() + pause, status));
}

fn refuses(name: &str, status: u16) -> String {
    format!("{name} refuses requests from Mapache (HTTP {status}); try another Overpass instance (Settings → Services)")
}

static CHOSEN: std::sync::RwLock<String> = std::sync::RwLock::new(String::new());
static NO_FALLBACK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_fallback(on: bool) {
    NO_FALLBACK.store(!on, std::sync::atomic::Ordering::Relaxed);
}

pub fn set_endpoint(url: &str) {
    let url = url.trim();
    let url = if (url.starts_with("https://") || url.starts_with("http://")) && !other_worlds(url) { url } else { "" };
    *CHOSEN.write().unwrap_or_else(|e| e.into_inner()) = url.to_string();
}

fn other_worlds(url: &str) -> bool {
    let url = url.trim_end_matches('/');
    crate::osm_auth::servers().iter().any(|s| s.world != crate::osm_auth::OSM_WORLD && matches!(&s.overpass, crate::osm_auth::OverpassAt::At(u) if u.trim_end_matches('/') == url))
}

fn fallbacks(endpoint: &str) -> Vec<String> {
    let osm = PUBLIC.iter().any(|(_, e)| *e == endpoint) || endpoint == self::endpoint();
    if !osm {
        return Vec::new();
    }
    PUBLIC.iter().map(|(_, e)| e.to_string()).filter(|e| e != endpoint).collect()
}

pub fn endpoint() -> String {
    let chosen = CHOSEN.read().unwrap_or_else(|e| e.into_inner());
    if chosen.is_empty() { PUBLIC[0].1.to_string() } else { chosen.clone() }
}

struct Answer {
    status: u16,
    head: Vec<u8>,
    rest: ureq::BodyReader<'static>,
}

impl Answer {
    const HEAD: u64 = 4096;

    fn new(r: ureq::http::Response<ureq::Body>) -> Result<Answer, ureq::Error> {
        let status = r.status().as_u16();
        let mut a = Answer { status, head: Vec::new(), rest: r.into_body().into_reader() };
        a.rest.by_ref().take(if status == 200 { Self::HEAD } else { 1 << 20 }).read_to_end(&mut a.head)?;
        Ok(a)
    }

    fn start(&self) -> std::borrow::Cow<'_, str> {
        String::from_utf8_lossy(&self.head)
    }

    fn into_reader(self) -> impl Read {
        std::io::Cursor::new(self.head).chain(self.rest)
    }
}

fn failure(start: &str) -> Option<String> {
    if !start.contains("<osm") {
        let said = errors(start);
        return Some(if said.is_empty() { "not an Overpass answer".into() } else { said.join("; ") });
    }
    let (_, why) = start.split_once("<remark>")?.1.split_once("runtime error:")?;
    let why = why.split('<').next().unwrap_or(why).trim();
    ["open64", "Dispatcher_Client"].iter().any(|s| why.contains(s)).then(|| osm_xml::unescape(why))
}

fn post(endpoint: &str, query: &str, progress: &Arc<Progress>) -> Result<Answer, String> {
    let mut endpoints = vec![endpoint.to_string()];
    endpoints.extend(fallbacks(endpoint));
    post_to(endpoints, query, progress)
}

fn post_to(endpoints: Vec<String>, query: &str, progress: &Arc<Progress>) -> Result<Answer, String> {
    let mut failed: Vec<Failed> = Vec::new();
    let alone = NO_FALLBACK.load(std::sync::atomic::Ordering::Relaxed);
    for ep in endpoints {
        progress.check()?;
        let name = crate::http::host(&ep).to_string();
        let (why, said) = match ask(&ep, &name, query, progress)? {
            Ok(answer) => return Ok(answer),
            Err(e) => e,
        };
        if alone && why != Why::Left {
            return Err(said);
        }
        failed.push(Failed { name, why, said });
    }
    Err(none_answered(&failed))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Why {
    Busy,
    TimedOut,
    Unreachable,
    Refuses,
    Broken,
    Left,
}

struct Failed {
    name: String,
    why: Why,
    said: String,
}

fn none_answered(failed: &[Failed]) -> String {
    let asked: Vec<&Failed> = failed.iter().filter(|f| f.why != Why::Left).collect();
    match asked[..] {
        [] => return failed.last().map(|f| f.said.clone()).unwrap_or_default(),
        [one] => return one.said.clone(),
        _ => {}
    }
    let any = |w: Why| asked.iter().any(|f| f.why == w);
    if asked.iter().all(|f| f.why == Why::Unreachable) {
        return "no Overpass instance could be reached, so check your internet connection".into();
    }
    let each: Vec<String> = asked
        .iter()
        .map(|Failed { name, why, .. }| match why {
            Why::Busy => format!("{name} is busy"),
            Why::TimedOut => format!("{name} timed out"),
            Why::Unreachable => format!("{name} can't be reached"),
            Why::Refuses => format!("{name} refuses Mapache"),
            Why::Broken | Why::Left => format!("{name} isn't working"),
        })
        .collect();
    let each = each.join(", ");
    if any(Why::TimedOut) {
        format!("no Overpass instance could answer, so try a smaller area or wait a minute ({each})")
    } else if any(Why::Busy) {
        format!("no Overpass instance could answer, so try again in a minute ({each})")
    } else {
        format!("no Overpass instance could answer, so try again later ({each})")
    }
}

fn ask(ep: &str, name: &str, query: &str, progress: &Arc<Progress>) -> Result<Result<Answer, (Why, String)>, String> {
    if let Some((wait, status)) = wait_left(ep) {
        return Ok(Err(match status {
            429 => (Why::Busy, format!("{name} asked to wait; try again in {} s", wait.as_secs() + 1)),
            _ => (Why::Refuses, refuses(name, status)),
        }));
    }
    progress.set_source(name);
    let (tx, rx) = std::sync::mpsc::channel();
    let (to, q) = (ep.to_string(), query.to_string());
    std::thread::spawn(move || {
        let _ = tx.send(crate::http::slow_status_agent().post(&to).send_form([("data", q.as_str())]).and_then(Answer::new));
    });
    let answer = loop {
        match rx.recv_timeout(std::time::Duration::from_millis(100)) {
            Ok(a) => break a,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return Ok(Err((Why::Broken, "Overpass request failed: no answer".into()))),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                progress.check()?;
                if progress.take_skip() {
                    return Ok(Err((Why::Left, format!("{name} was left for another instance"))));
                }
            }
        }
    };
    let answer = match answer {
        Ok(a) => a,
        Err(ureq::Error::Timeout(t)) if !matches!(t, ureq::Timeout::Resolve | ureq::Timeout::Connect) => return Err(format!("{name} didn't answer in time; try another Overpass instance (Settings → Services)")),
        Err(e) => return Ok(Err((Why::Unreachable, format!("Overpass request failed: {e}")))),
    };
    Ok(Err(match answer.status {
        200 => match failure(&answer.start()) {
            None => return Ok(Ok(answer)),
            Some(why) => (Why::Broken, format!("{name} isn't working right now ({why}); try again later")),
        },
        400 => return Err(rejected(&answer.start())),
        code @ (403 | 406) => {
            told_to_wait(ep, code);
            (Why::Refuses, refuses(name, code))
        }
        429 => {
            told_to_wait(ep, 429);
            (Why::Busy, "Overpass is busy (too many requests); try again in a minute".into())
        }
        504 => (Why::TimedOut, "Overpass timed out; try a smaller area".into()),
        code @ (502 | 503) => (Why::Broken, format!("Overpass is unavailable right now (HTTP {code}); try again later")),
        code => (Why::Broken, crate::http::refused("Overpass", code, &answer.start(), &[])),
    }))
}

fn run(endpoint: &str, query: &str, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    let answer = post(endpoint, query, progress)?;
    let counted = CountingReader::new(answer.into_reader(), progress.clone());
    osm_xml::read_with(BufReader::with_capacity(1 << 16, counted), Some(progress)).and_then(failed_partway)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Count {
    pub nodes: u64,
    pub ways: u64,
    pub relations: u64,
}

impl Count {
    pub fn total(&self) -> u64 {
        self.nodes + self.ways + self.relations
    }
}

pub fn count(endpoint: &str, ql: &str, progress: &Arc<Progress>) -> Result<Count, String> {
    let ql = resolve_places(ql)?;
    let counting: Vec<String> = ql
        .split(';')
        .map(|s| {
            let words: Vec<&str> = s.split_whitespace().collect();
            match words.iter().position(|w| !w.starts_with('.')) {
                Some(i) if words[i] == "out" => format!("{} out count", words[..i].join(" ")),
                _ => s.to_string(),
            }
        })
        .collect();
    let mut body = String::new();
    post(endpoint, &counting.join(";"), progress)?.into_reader().take(1 << 20).read_to_string(&mut body).map_err(|e| format!("Overpass request failed: {e}"))?;
    if let Some(r) = body.split("runtime error:").nth(1) {
        return Err(format!("Overpass stopped partway: {}; try a smaller area", r.split('<').next().unwrap_or("").trim()));
    }
    let mut c = Count::default();
    for (k, v) in body.split("<tag ").skip(1).filter_map(|t| Some((attr(t, "k")?, attr(t, "v")?.parse::<u64>().ok()?))) {
        match k.as_str() {
            "nodes" => c.nodes += v,
            "ways" => c.ways += v,
            "relations" => c.relations += v,
            _ => {}
        }
    }
    Ok(c)
}

fn attr(element: &str, name: &str) -> Option<String> {
    let start = element.find(&format!("{name}=\""))? + name.len() + 2;
    let len = element[start..].find('"')?;
    Some(osm_xml::unescape(&element[start..start + len]))
}

pub type Probe = Result<(std::time::Duration, Option<i64>), String>;

pub fn probe(endpoint: &str) -> Probe {
    let agent: ureq::Agent = crate::http::config(std::time::Duration::from_secs(20)).timeout_global(Some(std::time::Duration::from_secs(20))).build().into();
    let started = std::time::Instant::now();
    let r = agent.post(endpoint).send_form([("data", "[out:xml][timeout:15];node(0,0,0.00001,0.00001);out meta;")]);
    let body = match r {
        Ok(mut r) => r.body_mut().with_config().limit(1 << 16).read_to_string().map_err(|e| e.to_string())?,
        Err(ureq::Error::Timeout(_)) => return Err("no answer in 20 s".into()),
        Err(ureq::Error::StatusCode(429 | 502 | 503 | 504)) => return Err("busy".into()),
        Err(e) => return Err(e.to_string()),
    };
    let took = started.elapsed();
    let base = body.split("<meta ").nth(1).and_then(|m| attr(m, "osm_base")).and_then(|t| mapache_core::timestamp::parse(&t));
    if let Some(why) = failure(&body) {
        return Err(why);
    }
    Ok((took, base))
}

fn rejected(page: &str) -> String {
    let reasons = errors(page);
    if reasons.is_empty() { "Overpass rejected the query (HTTP 400)".into() } else { format!("Overpass rejected the query: {}", reasons.join("; ")) }
}

fn errors(page: &str) -> Vec<String> {
    page.split("Error</strong>:")
        .skip(1)
        .map(|part| {
            let line = part.split("</p>").next().unwrap_or(part);
            let mut text = String::new();
            let mut in_tag = false;
            for c in line.chars() {
                match c {
                    '<' => in_tag = true,
                    '>' => in_tag = false,
                    _ if !in_tag => text.push(c),
                    _ => {}
                }
            }
            osm_xml::unescape(text.split_whitespace().collect::<Vec<_>>().join(" ").as_str())
        })
        .filter(|r| !r.is_empty())
        .take(3)
        .collect()
}

fn failed_partway((ds, stats): (DataSet, ReadStats)) -> Result<(DataSet, ReadStats), String> {
    match &stats.remark {
        Some(r) if r.contains("runtime error") => {
            let why = r.split_once("runtime error:").map_or(r.as_str(), |(_, w)| w).trim();
            Err(format!("Overpass stopped partway: {why}; try a smaller area"))
        }
        _ => Ok((ds, stats)),
    }
}

fn map_like_query(boxes: &[BBox]) -> String {
    let nodes: String = boxes.iter().map(|b| format!("node({});", b.overpass())).collect();
    format!("[out:xml][timeout:300];({nodes})->.n;way(bn.n)->.w;(.w;>;)->.wn;(rel(bn.n);rel(bw.w);)->.r;(.n;.w;.wn;.r;);out meta;")
}

pub fn download_boxes(endpoint: &str, boxes: &[BBox], progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    if boxes.is_empty() {
        return Err("nothing to download".into());
    }
    let (mut ds, stats) = run(endpoint, &map_like_query(boxes), progress)?;
    ds.bounds = boxes.to_vec();
    Ok((ds, stats))
}

pub fn download_ql(endpoint: &str, ql: &str, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    let (mut ds, stats) = run(endpoint, &resolve_places(ql)?, progress)?;
    ds.bounds.clear();
    Ok((ds, stats))
}

pub fn ql_text(query: &str) -> Result<String, String> {
    let q = query.trim();
    if looks_ql(q) {
        return Ok(q.to_string());
    }
    let parsed = mapache_core::query::Query::parse(q)?;
    if parsed.asks_local() {
        return Err("modified and new are about edits in Mapache, not on the server; leave them out".into());
    }
    parsed.to_overpass("{{bbox}}")
}

pub fn ql_for(query: &str, bbox: &BBox) -> Result<String, String> {
    let q = ql_text(query)?;
    let c = bbox.center();
    let ql = q.replace("{{bbox}}", &bbox.overpass()).replace("{{center}}", &format!("{:.7},{:.7}", c.lat(), c.lon()));
    if let Some(shortcut) = shortcuts(&ql).find(|s| place_shortcut(s).is_none()) {
        let shortcut = ["{{", shortcut, "}}"].concat();
        return Err(format!("Mapache doesn't fill in {}; it fills in {}", shortcut, "{{bbox}}, {{center}}, {{geocodeArea:…}}, {{geocodeId:…}}, {{geocodeBbox:…}}, {{geocodeCoords:…}}"));
    }
    let compact: String = ql.chars().filter(|c| !c.is_whitespace()).collect();
    if compact.contains("[out:") && !compact.contains("[out:xml]") {
        return Err("Mapache reads Overpass's XML, so write [out:xml] or leave the output format out".into());
    }
    let outs: Vec<Vec<&str>> = out_statements(&ql).collect();
    if outs.is_empty() {
        return Err("the query prints nothing, so end it with out meta;".into());
    }
    if !outs.iter().all(|o| o.contains(&"meta")) {
        return Err("write out meta (not just out), because without versions objects can't be edited and uploaded".into());
    }
    Ok(ql)
}

fn shortcuts(ql: &str) -> impl Iterator<Item = &str> {
    ql.split("{{").skip(1).map(|s| s.split("}}").next().unwrap_or(s))
}

fn place_shortcut(s: &str) -> Option<(&str, &str)> {
    let (kind, name) = s.split_once(':')?;
    ["geocodeArea", "geocodeId", "geocodeBbox", "geocodeCoords"].contains(&kind).then_some((kind, name.trim()))
}

pub fn resolve_places(ql: &str) -> Result<String, String> {
    let mut out = ql.to_string();
    let wanted: Vec<String> = shortcuts(ql).filter(|s| place_shortcut(s).is_some()).map(str::to_string).collect();
    for shortcut in wanted {
        let (kind, name) = place_shortcut(&shortcut).unwrap();
        let places = crate::geocode::search(name)?;
        let id = |p: &crate::geocode::Place| p.osm.as_deref().and_then(|o| Some((o.chars().next()?, o[1..].parse::<u64>().ok()?)));
        let filled = match kind {
            "geocodeArea" => {
                let area = places.iter().filter_map(id).find_map(|(t, n)| match t {
                    'r' => Some(3_600_000_000 + n),
                    'w' => Some(2_400_000_000 + n),
                    _ => None,
                });
                format!("area(id:{})", area.ok_or_else(|| format!("no area called {name} (Nominatim)"))?)
            }
            "geocodeId" => {
                let (t, n) = places.first().and_then(id).ok_or_else(|| format!("no place called {name} (Nominatim)"))?;
                format!("{}(id:{n})", match t {
                    'n' => "node",
                    'w' => "way",
                    _ => "relation",
                })
            }
            "geocodeBbox" => places.iter().find_map(|p| p.bbox).ok_or_else(|| format!("no place called {name} (Nominatim)"))?.overpass(),
            _ => {
                let at = places.first().ok_or_else(|| format!("no place called {name} (Nominatim)"))?.at;
                format!("{:.7},{:.7}", at.lat(), at.lon())
            }
        };
        out = out.replace(&format!("{{{{{shortcut}}}}}"), &filled);
    }
    Ok(out)
}

pub fn looks_ql(q: &str) -> bool {
    const TYPES: &[&str] = &["node", "way", "rel", "relation", "nwr", "nw", "nr", "wr", "area"];
    let starts_statement = TYPES.iter().any(|t| q.strip_prefix(t).is_some_and(|rest| rest.starts_with(['[', '(', '.'])));
    q.starts_with('[') || q.starts_with('(') || q.contains("{{") || starts_statement || out_statements(q).next().is_some()
}

fn out_statements(ql: &str) -> impl Iterator<Item = Vec<&str>> {
    ql.split(';').map(|s| s.split_whitespace().filter(|w| !w.starts_with('.')).collect::<Vec<_>>()).filter(|w| w.first() == Some(&"out"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_busy_instance_falls_back_within_its_world() {
        use crate::osm_auth::{set_servers, OverpassAt, ServerInfo};
        let theirs = "https://overpass.fic-o.example.org/api/interpreter";
        let mut fic = ServerInfo::new("fic-o", "Fictionland", "https://fic-o.example.org", "fic-o");
        fic.overpass = OverpassAt::At(theirs.into());
        set_servers("test-overpass", vec![fic]);
        assert!(fallbacks(theirs).is_empty());
        for (_, e) in PUBLIC {
            let f = fallbacks(e);
            assert_eq!(f.len(), PUBLIC.len() - 1);
            assert!(!f.iter().any(|x| x == theirs || x == e));
        }
        assert!(fallbacks("https://example.org/api/interpreter").is_empty());
        assert!(other_worlds(theirs) && !other_worlds(PUBLIC[1].1));
        set_servers("test-overpass", Vec::new());
    }

    #[test]
    fn a_runtime_error_is_an_error() {
        let partial = r#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6" generator="Overpass API">
<note>The data included in this document is from www.openstreetmap.org.</note>
<meta osm_base="2026-11-23T10:00:00Z"/>
  <node id="1" lat="1" lon="2" version="1"/>
<remark> runtime error: Query timed out in &quot;query&quot; at line 1 after 301 seconds. </remark>
</osm>"#;
        let fine = r#"<osm version="0.6"><node id="1" lat="1" lon="2" version="1"/><remark> runtime remark: Timeout is 300 and maxsize is 536870912. </remark></osm>"#;
        let (server, h) = crate::upload::tests::fake_api(vec![(200, partial.into()), (200, fine.into())]);
        let endpoint = format!("{}/api/interpreter", server.web);
        let b = BBox::from_degrees(0.0, 1.0, 2.0, 3.0);
        let Err(e) = download_boxes(&endpoint, &[b], &Progress::new(0)) else { panic!("a timed-out answer was taken") };
        assert_eq!(e, r#"Overpass stopped partway: Query timed out in "query" at line 1 after 301 seconds.; try a smaller area"#);
        let (ds, stats) = download_boxes(&endpoint, &[b], &Progress::new(0)).unwrap();
        assert_eq!((stats.nodes, ds.bounds.len()), (1, 1), "a remark that isn't an error changes nothing");
        assert!(h.join().unwrap()[0].starts_with("POST /api/interpreter"));
    }

    #[test]
    fn a_refused_query_says_why() {
        let page = r#"<!DOCTYPE html><html><body>
<p>The data included in this document is from www.openstreetmap.org.</p>
<p><strong style="color:#FF0000">Error</strong>: line 1: parse error: Unknown type &quot;nod&quot; </p>
<p><strong style="color:#FF0000">Error</strong>: line 1: parse error: An empty query is not allowed </p>
</body></html>"#;
        let (server, h) = crate::upload::tests::fake_api(vec![(400, page.into())]);
        let endpoint = format!("{}/api/interpreter", server.web);
        let Err(e) = download_ql(&endpoint, "nod(1);out meta;", &Progress::new(0)) else { panic!("a refused query was taken") };
        assert_eq!(e, r#"Overpass rejected the query: line 1: parse error: Unknown type "nod"; line 1: parse error: An empty query is not allowed"#);
        assert_eq!(h.join().unwrap().len(), 1);
        assert_eq!(rejected("<html>busy</html>"), "Overpass rejected the query (HTTP 400)");
    }

    #[test]
    fn search_syntax_or_overpass_ql() {
        let b = BBox::from_degrees(19.0, -99.0, 19.5, -98.5);
        let ql = ql_for("cuisine=pizza;burger", &b).unwrap();
        assert!(ql.contains(r#"  nwr["cuisine"="pizza;burger"](19.0000000,-99.0000000,19.5000000,-98.5000000);"#), "{ql}");
        assert!(ql_text("cuisine=pizza;burger").unwrap().contains(r#"nwr["cuisine"="pizza;burger"]({{bbox}});"#));
        let edited = ql_text("amenity=cafe").unwrap().replace("out meta;", "out meta qt;");
        assert_eq!(ql_for(&edited, &b).map(|_| ()), Ok(()));
        assert!(ql_for("amenity=cafe new", &b).unwrap_err().contains("modified and new"));
        assert_eq!(ql_for("node[amenity=cafe]({{bbox}});\nout meta;", &b).unwrap(), "node[amenity=cafe](19.0000000,-99.0000000,19.5000000,-98.5000000);\nout meta;");
        assert_eq!(ql_for("[timeout:60];way(123);(._;>;);.x out meta qt;", &b).map(|_| ()), Ok(()));
        for (bad, says) in [
            ("node[amenity=cafe]({{bbox}});out;", "out meta"),
            ("node[amenity=cafe]({{bbox}});out geom;", "out meta"),
            ("[out:json];node(1);out meta;", "[out:xml]"),
            ("node[amenity=cafe]({{bbox}});", "prints nothing"),
            ("node({{bbox}})[amenity];out meta;{{date}}", "doesn't fill in {{date}}"),
        ] {
            let e = ql_for(bad, &b).unwrap_err();
            assert!(e.contains(says), "{bad}: {e}");
        }
        assert_eq!(ql_for("[out:xml];node(1);out meta;", &b).map(|_| ()), Ok(()));
        assert_eq!(ql_for("node(around:100,{{center}});out meta;", &b).unwrap(), "node(around:100,19.2500000,-98.7500000);out meta;");
        let q = ql_for("{{geocodeArea:Ciudad de México}}->.a;node(area.a)[shop];out meta;", &b).unwrap();
        assert!(q.contains("{{geocodeArea:Ciudad de México}}"), "{q}");
        assert_eq!(resolve_places("node(1);out meta;").unwrap(), "node(1);out meta;", "nothing to look up: no request");
    }

    #[test]
    fn the_chosen_instance_is_asked_first() {
        set_endpoint("ftp://example.org/api/interpreter");
        assert_eq!(endpoint(), PUBLIC[0].1, "not an address: the default");
        set_endpoint(" https://overpass.example.org/api/interpreter ");
        assert_eq!(endpoint(), "https://overpass.example.org/api/interpreter");
        assert_eq!(crate::http::host(&endpoint()), "overpass.example.org");
        set_endpoint("");
        assert_eq!(endpoint(), PUBLIC[0].1);
    }

    #[test]
    #[ignore]
    fn live_overpass_count_probe_and_places() {
        let (ep, took, base) = PUBLIC.iter().find_map(|(_, e)| probe(e).ok().map(|(t, b)| (*e, t, b))).expect("no public instance answers");
        assert!(base.is_some(), "its data's date");
        eprintln!("{ep}: {took:?}, data from {:?}", base.map(mapache_core::timestamp::format));
        let b = BBox::from_degrees(19.43, -99.14, 19.44, -99.13);
        let c = count(ep, &ql_for("amenity=cafe", &b).unwrap(), &Progress::new(0)).unwrap();
        assert!(c.nodes > 0, "{c:?}");
        let q = resolve_places("{{geocodeArea:Zócalo, Ciudad de México}}->.a;{{geocodeArea:Ciudad de México}}->.b;").unwrap();
        assert!(q.contains("area(id:36"), "{q}");
    }

    static ALONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[test]
    fn without_fallback_only_the_chosen_instance_is_asked() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let (server, h) = crate::upload::tests::fake_api(vec![(503, String::new())]);
        let endpoint = format!("{}/api/interpreter", server.web);
        set_fallback(false);
        let r = download_ql(&endpoint, "node(1);out meta;", &Progress::new(0));
        set_fallback(true);
        assert_eq!(r.map(|_| ()), Err("Overpass is unavailable right now (HTTP 503); try again later".to_string()));
        assert_eq!(h.join().unwrap().len(), 1);
    }

    #[test]
    fn a_failing_instance_is_followed_by_the_next() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let page = r##"<?xml version="1.0" encoding="UTF-8"?><html><body>
<p>The data included in this document is from www.openstreetmap.org.</p>
<p><strong style="color:#FF0000">Error</strong>: runtime error: open64: 2 No such file or directory /opt/osm/db//osm3s_osm_base Unix_Socket::7 </p>
</body></html>"##;
        let busy = r#"<osm version="0.6"><note>From www.openstreetmap.org.</note><remark> runtime error: open64: 0 Success /osm3s_osm_base Dispatcher_Client::request_read_and_idx::timeout. The server is probably too busy to handle your request. </remark></osm>"#;
        let nodes: String = (1..=200).map(|i| format!(r#"<node id="{i}" lat="1" lon="2" version="1"/>"#)).collect();
        let good = format!(r#"<osm version="0.6">{nodes}</osm>"#);
        assert!(good.len() as u64 > Answer::HEAD);
        let (servers, asked): (Vec<_>, Vec<_>) = [page.to_string(), busy.to_string(), "Down for maintenance".to_string(), good.clone()].into_iter().map(|b| crate::upload::tests::fake_api(vec![(200, b)])).unzip();
        let endpoints: Vec<String> = servers.iter().map(|s| format!("{}/api/interpreter", s.web)).collect();
        let mut got = String::new();
        post_to(endpoints, "node(1);out meta;", &Progress::new(0)).unwrap().into_reader().read_to_string(&mut got).unwrap();
        assert_eq!(got, good);
        for h in asked {
            assert_eq!(h.join().unwrap().len(), 1);
        }
        assert_eq!(failure(page).unwrap(), "runtime error: open64: 2 No such file or directory /opt/osm/db//osm3s_osm_base Unix_Socket::7");
        assert_eq!(failure("Down for maintenance").unwrap(), "not an Overpass answer");
        assert_eq!(failure(r#"<osm version="0.6"><remark> runtime error: Query timed out in "query" at line 1 after 2 seconds. </remark></osm>"#), None);
    }

    #[test]
    fn when_every_instance_fails_the_message_is_about_all() {
        let ask_all = |answers: &[(u16, &str)]| {
            let (servers, asked): (Vec<_>, Vec<_>) = answers.iter().map(|(s, b)| crate::upload::tests::fake_api(vec![(*s, b.to_string())])).unzip();
            let endpoints = servers.iter().map(|s| format!("{}/api/interpreter", s.web)).collect();
            let Err(e) = post_to(endpoints, "node(1);out meta;", &Progress::new(0)) else { panic!("a failure was taken") };
            for h in asked {
                h.join().unwrap();
            }
            servers.iter().zip(["a", "b", "c"]).fold(e, |e, (s, name)| e.replace(crate::http::host(&s.web), name))
        };
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        assert_eq!(ask_all(&[(504, ""), (429, ""), (200, "Down")]), "no Overpass instance could answer, so try a smaller area or wait a minute (a timed out, b is busy, c isn't working)");
        assert_eq!(ask_all(&[(429, ""), (503, "")]), "no Overpass instance could answer, so try again in a minute (a is busy, b isn't working)");
        assert_eq!(ask_all(&[(406, ""), (500, "")]), "no Overpass instance could answer, so try again later (a refuses Mapache, b isn't working)");
        assert_eq!(ask_all(&[(504, "")]), "Overpass timed out; try a smaller area");
        let gone = || format!("http://{}/api/interpreter", std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap());
        let Err(e) = post_to(vec![gone(), gone()], "node(1);out meta;", &Progress::new(0)) else { panic!("no one answered") };
        assert_eq!(e, "no Overpass instance could be reached, so check your internet connection");
        let f = |name: &str, why| Failed { name: name.into(), why, said: format!("{name}'s own") };
        assert_eq!(none_answered(&[f("a", Why::Left), f("b", Why::Busy)]), "b's own");
        assert_eq!(none_answered(&[f("a", Why::Busy), f("b", Why::Left)]), "a's own");
        assert_eq!(none_answered(&[f("a", Why::Left)]), "a's own");
    }

    #[test]
    fn an_instance_that_refuses_mapache_is_left_alone() {
        let (server, h) = crate::upload::tests::fake_api(vec![(406, "Not Acceptable".into())]);
        let endpoint = format!("{}/api/interpreter", server.web);
        for _ in 0..2 {
            let Err(e) = post_to(vec![endpoint.clone()], "node(1);out meta;", &Progress::new(0)) else { panic!("a refusal was taken") };
            assert!(e.contains("127.0.0.1") && e.contains("refuses requests from Mapache (HTTP 406)"), "{e}");
        }
        assert_eq!(h.join().unwrap().len(), 1, "not asked the second time");
    }

    #[test]
    fn an_instance_that_says_wait_is_left_alone() {
        let _one = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let (server, h) = crate::upload::tests::fake_api(vec![(429, String::new())]);
        let endpoint = format!("{}/api/interpreter", server.web);
        set_fallback(false);
        let first = download_ql(&endpoint, "node(1);out meta;", &Progress::new(0)).map(|_| ());
        let again = download_ql(&endpoint, "node(1);out meta;", &Progress::new(0)).map(|_| ());
        set_fallback(true);
        assert!(first.unwrap_err().contains("too many requests"));
        let e = again.unwrap_err();
        assert!(e.contains("asked to wait") && e.contains("try again in"), "{e}");
        assert_eq!(h.join().unwrap().len(), 1, "not asked the second time");
    }
}
