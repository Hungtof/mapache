use std::collections::HashMap;
use std::time::Duration;

use mapache_core::{Changes, DataSet, UploadResult};

use crate::osm_auth::{authed_agent, Server};
use crate::osm_xml::esc;

pub type Tags = Vec<(String, String)>;

pub fn changeset_xml(tags: &Tags) -> String {
    let mut s = String::from("<osm>\n  <changeset>\n");
    for (k, v) in tags {
        s.push_str(&format!("    <tag k=\"{}\" v=\"{}\"/>\n", esc(k), esc(v)));
    }
    s.push_str("  </changeset>\n</osm>\n");
    s
}

pub fn with_extra(mut base: Tags, extra: &[(String, String)]) -> Tags {
    for (k, v) in extra {
        let (k, v) = (k.trim(), v.trim());
        if k.is_empty() || v.is_empty() {
            continue;
        }
        match base.iter_mut().find(|(bk, _)| bk == k) {
            Some(slot) => slot.1 = v.to_string(),
            None => base.push((k.to_string(), v.to_string())),
        }
    }
    base
}

pub fn default_tags(comment: &str, source: &str, review: bool) -> Tags {
    let mut t = vec![("created_by".to_string(), format!("Mapache {}", crate::api::version())), ("comment".to_string(), comment.trim().to_string())];
    if !source.trim().is_empty() {
        t.push(("source".into(), source.trim().into()));
    }
    if review {
        t.push(("review_requested".into(), "yes".into()));
    }
    t
}

struct Client<'a> {
    server: &'a Server,
    token: &'a str,
    agent: ureq::Agent,
}

fn explain(status: u16, body: &str) -> String {
    let body = body.trim().chars().take(400).collect::<String>();
    match status {
        401 | 403 => format!("the server refused the sign-in ({status}): sign in again. {body}"),
        409 if body.contains("was closed at") => format!("the changeset was closed on the server (open too long, or full); upload again to use a new one. ({body})"),
        409 => format!("conflict: someone else changed these objects since you downloaded them; resolve the conflicts and upload again. ({body})"),
        412 => format!("the data refers to objects that are missing or still used elsewhere: {body}"),
        413 if body.to_lowercase().contains("size limit exceeded") => "these edits cover a larger area than the server allows this account in one changeset, small for new accounts and growing in their first month; upload the edits of one place before moving to another".into(),
        429 if !body.contains("downloaded") => "this account has reached the server's limit of changes per hour, low for new accounts and growing in their first week; upload again in an hour".into(),
        _ => format!("the server answered {status}: {body}"),
    }
}

impl Client<'_> {
    fn send_status(&self, method: &str, path: &str, body: Option<String>) -> Result<(u16, String), String> {
        let url = format!("{}{path}", self.server.api());
        let auth = format!("Bearer {}", self.token);
        let res = match method {
            "PUT" => {
                let r = self.agent.put(&url).header("Authorization", &auth).header("Content-Type", "text/xml; charset=utf-8");
                match body {
                    Some(b) => r.send(b),
                    None => r.send_empty(),
                }
            }
            "POST" => self
                .agent
                .post(&url)
                .header("Authorization", &auth)
                .header("Content-Type", "text/xml; charset=utf-8")
                .send(body.unwrap_or_default()),
            "GET" => self.agent.get(&url).header("Authorization", &auth).call(),
            _ => unreachable!(),
        };
        let mut r = res.map_err(|e| format!("cannot reach {}: {e}", self.server.name))?;
        let status = r.status().as_u16();
        let text = r.body_mut().with_config().limit(256 << 20).read_to_string().map_err(|e| format!("the answer from {} was cut off: {e}", self.server.name))?;
        Ok((status, text))
    }

    fn send(&self, method: &str, path: &str, body: Option<String>) -> Result<String, String> {
        match self.send_status(method, path, body)? {
            (200, text) => Ok(text),
            (status, text) => Err(explain(status, &text)),
        }
    }

    fn upload_part(&self, changeset: u64, xml: String, known: &[(mapache_core::OsmType, i64)]) -> Result<Vec<UploadResult>, PartError> {
        let path = format!("/changeset/{changeset}/upload");
        let lost = match self.send_status("POST", &path, Some(xml.clone())) {
            Ok((200, diff)) => match crate::osmchange::parse_diff_result(&diff) {
                Ok(r) => return Ok(r),
                Err(e) => e,
            },
            Ok((status, text)) => return Err(PartError::Failed(explain(status, &text))),
            Err(e) => e,
        };
        match self.send("GET", &format!("/changeset/{changeset}/download"), None).and_then(|held| crate::osmchange::recover(&xml, &held, known)) {
            Ok(crate::osmchange::Recovered::Applied(r)) => Ok(r),
            Ok(crate::osmchange::Recovered::NotApplied) => Err(PartError::Failed(lost)),
            _ => Err(PartError::Unsure(format!("it isn't known whether changeset {changeset} took this part, so uploading is stopped until it is checked, or new objects may be created twice ({lost})"))),
        }
    }
}

enum PartError {
    Failed(String),
    Unsure(String),
}

#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Unsure {
    pub server: String,
    pub changeset: u64,
    pub sent: String,
    pub known: Vec<String>,
}

pub fn check(server: &Server, token: &str, u: &Unsure) -> Result<crate::osmchange::Recovered, String> {
    let c = Client { server, token, agent: authed_agent() };
    let known: Vec<_> = u.known.iter().filter_map(|s| s.parse::<mapache_core::OsmId>().ok()).map(|o| (o.kind, o.id)).collect();
    let held = c.send("GET", &format!("/changeset/{}/download", u.changeset), None)?;
    Ok(match crate::osmchange::recover(&u.sent, &held, &known)? {
        crate::osmchange::Recovered::Applied(results) => crate::osmchange::Recovered::Applied(results.into_iter().map(|r| UploadResult { changeset: u.changeset, ..r }).collect()),
        other => other,
    })
}

pub const PART: usize = 1000;

pub const MAX_CHANGESET: usize = 10_000;

#[derive(Debug)]
pub struct Uploaded {
    pub changesets: Vec<u64>,
    pub results: Vec<UploadResult>,
    pub error: Option<String>,
    pub unsure: Option<Unsure>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Target {
    pub into: Option<(u64, usize)>,
    pub keep_open: bool,
}

pub fn upload(server: &Server, token: &str, ds: &DataSet, changes: &Changes, tags: &Tags, target: Target) -> Result<Uploaded, String> {
    if changes.is_empty() {
        return Err("nothing to upload".into());
    }
    upload_prepared(server, token, &prepare(ds, changes), tags, target, &mut |_, _| {})
}

pub struct Prepared(Vec<crate::osmchange::Element>);

impl Prepared {
    pub fn len(&self) -> usize {
        self.0.len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub fn prepare(ds: &DataSet, changes: &Changes) -> Prepared {
    Prepared(crate::osmchange::elements(ds, changes))
}

pub fn upload_prepared(server: &Server, token: &str, osc: &Prepared, tags: &Tags, target: Target, progress: &mut dyn FnMut(usize, usize)) -> Result<Uploaded, String> {
    upload_in_parts(server, token, osc, tags, target, PART, MAX_CHANGESET, progress)
}

#[allow(clippy::too_many_arguments)]
fn upload_in_parts(server: &Server, token: &str, osc: &Prepared, tags: &Tags, target: Target, part: usize, max_changeset: usize, progress: &mut dyn FnMut(usize, usize)) -> Result<Uploaded, String> {
    let c = Client { server, token, agent: authed_agent() };
    let elements = &osc.0;
    let total = elements.len();
    let mut up = Uploaded { changesets: Vec::new(), results: Vec::new(), error: None, unsure: None };
    let mut ids: HashMap<(mapache_core::OsmType, i64), i64> = HashMap::new();
    let stop = |mut up: Uploaded, e: String| if up.results.is_empty() && up.unsure.is_none() { Err(e) } else { up.error = Some(e); Ok(up) };
    let mut start = 0;
    let mut into = target.into;
    while start < total {
        let (id, room, created) = match into.take() {
            Some((id, used)) if used < max_changeset => (id, max_changeset - used, false),
            _ => match c.send("PUT", "/changeset/create", Some(changeset_xml(tags))).and_then(|t| t.trim().parse().map_err(|_| "the server did not return a changeset id".to_string())) {
                Ok(id) => (id, max_changeset, true),
                Err(e) => return stop(up, e),
            },
        };
        up.changesets.push(id);
        let end_of_changeset = (start + room.max(1)).min(total);
        while start < end_of_changeset {
            let end = (start + part.max(1)).min(end_of_changeset);
            let mut xml = Vec::new();
            crate::osmchange::write_elements(&mut xml, &elements[start..end], id, &ids, None).expect("writing to memory");
            let known: Vec<_> = ids.iter().map(|(&(kind, _), &new)| (kind, new)).collect();
            let xml = String::from_utf8(xml).expect("utf-8");
            let answer = c.upload_part(id, xml.clone(), &known);
            match answer {
                Ok(results) => {
                    for r in &results {
                        if let Some(new) = r.new_id.filter(|&n| n != r.old_id) {
                            ids.insert((r.kind, r.old_id), new);
                        }
                    }
                    up.results.extend(results.into_iter().map(|r| UploadResult { changeset: id, ..r }));
                    start = end;
                    progress(start, total);
                }
                Err(e) => {
                    let e = match e {
                        PartError::Failed(e) => e,
                        PartError::Unsure(e) => {
                            let known = known.iter().map(|&(kind, id)| mapache_core::OsmId { kind, id }.to_string()).collect();
                            up.unsure = Some(Unsure { server: server.web.clone(), changeset: id, sent: xml, known });
                            e
                        }
                    };
                    if created && !target.keep_open {
                        let _ = c.send("PUT", &format!("/changeset/{id}/close"), None);
                    }
                    return stop(up, e);
                }
            }
        }
        if !(target.keep_open && start >= total) {
            let _ = c.send("PUT", &format!("/changeset/{id}/close"), None);
        }
    }
    Ok(up)
}

pub const TIMEOUT: Duration = Duration::from_secs(600);

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn changeset_document() {
        let x = changeset_xml(&default_tags("Added 2 \"benches\" & a bin", "survey", false));
        assert!(x.contains(r#"<tag k="comment" v="Added 2 &quot;benches&quot; &amp; a bin"/>"#), "{x}");
        assert!(x.contains(r#"<tag k="source" v="survey"/>"#));
        assert!(x.contains(r#"k="created_by" v="Mapache "#));
        assert!(!changeset_xml(&default_tags("x", " ", false)).contains("source"));
        assert!(!changeset_xml(&default_tags("x", "", false)).contains("review_requested"));
        assert!(changeset_xml(&default_tags("x", "", true)).contains(r#"<tag k="review_requested" v="yes"/>"#));
        let t = with_extra(default_tags("x", "survey", false), &[("hashtags".into(), "#maptime".into()), ("source".into(), "Esri".into()), ("".into(), "v".into()), ("k".into(), " ".into())]);
        assert_eq!(t.iter().filter(|(k, _)| k == "source").map(|(_, v)| v.as_str()).collect::<Vec<_>>(), ["Esri"]);
        assert!(t.contains(&("hashtags".into(), "#maptime".into())));
        assert_eq!(t.len(), 4);
    }

    pub(crate) fn fake_api(answers: Vec<(u16, String)>) -> (Server, std::thread::JoinHandle<Vec<String>>) {
        use std::io::{BufRead, BufReader, Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let h = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for (status, body) in answers {
                let (s, _) = l.accept().unwrap();
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut line = String::new();
                r.read_line(&mut line).unwrap();
                let (mut len, mut auth) = (0, String::new());
                loop {
                    let mut h = String::new();
                    r.read_line(&mut h).unwrap();
                    if h.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = h.to_ascii_lowercase().strip_prefix("content-length:") {
                        len = v.trim().parse().unwrap();
                    }
                    if h.to_ascii_lowercase().starts_with("authorization:") {
                        auth = format!("\n{}", h.trim());
                    }
                }
                let mut b = vec![0; len];
                r.read_exact(&mut b).unwrap();
                seen.push(format!("{}\n{}{auth}", line.trim(), String::from_utf8_lossy(&b)));
                if status == 0 {
                    continue;
                }
                let mut s = s;
                write!(s, "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
            seen
        });
        (Server { name: "fake".into(), web: format!("http://127.0.0.1:{port}") }, h)
    }

    #[test]
    fn upload_flow_against_a_fake_server() {
        use mapache_core::{LatLon, Prim};
        let mut ds = DataSet::new();
        let n = ds.alloc_node(LatLon::from_degrees(1.0, 2.0));
        ds.apply_all(vec![ds.create_edit(Prim::Node(n))]);
        let t = ds.make_tags([("amenity", "bench")]);
        ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Node(n), tags: t }]);
        let old = ds.node(n).meta.id;
        let diff = format!(r#"<diffResult version="0.6"><node old_id="{old}" new_id="9001" new_version="1"/></diffResult>"#);
        let (server, h) = fake_api(vec![(200, "42".into()), (200, diff), (200, String::new())]);
        let changes = ds.changes();
        let up = upload(&server, "TOKEN", &ds, &changes, &default_tags("Added 1 bench", "", false), Target::default()).unwrap();
        assert_eq!(up.changesets, [42]);
        assert!(up.error.is_none());
        ds.apply_upload(&up.results, "ana");
        assert_eq!(ds.find_node(9001), Some(n));
        let m = ds.meta(Prim::Node(n));
        assert_eq!((ds.str(m.user), m.changeset), ("ana", 42), "the upload is its last edit");
        assert!(ds.changes().is_empty());
        let seen = h.join().unwrap();
        assert!(seen[0].starts_with("PUT /api/0.6/changeset/create") && seen[0].contains("Added 1 bench"));
        assert!(seen[1].starts_with("POST /api/0.6/changeset/42/upload") && seen[1].contains(r#"changeset="42""#), "{}", seen[1]);
        assert!(seen[2].starts_with("PUT /api/0.6/changeset/42/close"));
    }

    #[test]
    fn a_lost_answer_is_recovered_from_the_changeset() {
        use mapache_core::{LatLon, Prim};
        let mut ds = DataSet::new();
        let five = ds.load_node(mapache_core::Meta { id: 5, version: 3, ..Default::default() }, Default::default(), LatLon::from_degrees(1.0, 2.001));
        ds.finish_load();
        let n = ds.alloc_node(LatLon::from_degrees(1.0, 2.0));
        ds.apply_all(vec![ds.create_edit(Prim::Node(n))]);
        let t = ds.make_tags([("amenity", "bench")]);
        ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Node(n), tags: t }]);
        let w = ds.alloc_way();
        ds.apply_all(vec![ds.create_edit(Prim::Way(w)), mapache_core::Edit::WayNodes { way: w, nodes: vec![n, five] }]);
        ds.apply_all(vec![mapache_core::Edit::Coord { node: five, coord: LatLon::from_degrees(1.0, 2.002) }]);

        let held = r#"<osmChange version="0.6"><create>
            <node id="900" version="1" lat="3" lon="4" changeset="42"><tag k="amenity" v="bench"/></node>
            <node id="901" version="1" lat="1.0000000" lon="2.0000000" changeset="42"><tag k="amenity" v="bench"/></node>
            <way id="77" version="1" changeset="42"><nd ref="901"/><nd ref="5"/></way>
          </create><modify><node id="5" version="4" lat="1" lon="2.002" changeset="42"/></modify></osmChange>"#;
        let (server, h) = fake_api(vec![(200, "42".into()), (0, String::new()), (200, held.into()), (200, String::new())]);
        let up = upload(&server, "T", &ds, &ds.changes(), &default_tags("x", "", false), Target::default()).unwrap();
        assert!(up.error.is_none(), "{:?}", up.error);
        ds.apply_upload(&up.results, "");
        assert_eq!((ds.find_node(901), ds.find_way(77)), (Some(n), Some(w)));
        assert_eq!(ds.node(five).meta.version(), 4);
        assert!(ds.changes().is_empty());

        let seen = h.join().unwrap();
        assert!(seen[2].starts_with("GET /api/0.6/changeset/42/download"), "{}", seen[2]);
        let (server, _h) = fake_api(vec![(200, "43".into()), (0, String::new()), (200, "<osmChange version=\"0.6\"/>".into()), (200, String::new())]);
        let mut ds2 = DataSet::new();
        let m = ds2.alloc_node(LatLon::from_degrees(1.0, 2.0));
        ds2.apply_all(vec![ds2.create_edit(Prim::Node(m))]);
        let err = upload(&server, "T", &ds2, &ds2.changes(), &default_tags("x", "", false), Target::default()).unwrap_err();
        assert!(!err.contains("isn't known"), "{err}");
    }

    #[test]
    fn a_lost_answer_that_cant_be_told_is_kept() {
        use mapache_core::{LatLon, Prim};
        let mut ds = DataSet::new();
        for lon in [2.0, 2.1] {
            let n = ds.alloc_node(LatLon::from_degrees(1.0, lon));
            ds.apply_all(vec![ds.create_edit(Prim::Node(n))]);
        }
        let half = r#"<osmChange version="0.6"><create><node id="901" version="1" lat="1.0000000" lon="2.0000000" changeset="42"/></create></osmChange>"#;
        let (server, h) = fake_api(vec![(200, "42".into()), (0, String::new()), (200, half.into()), (200, String::new())]);
        let up = upload(&server, "T", &ds, &ds.changes(), &default_tags("x", "", false), Target::default()).unwrap();
        assert!(up.results.is_empty() && up.error.as_deref().is_some_and(|e| e.contains("isn't known")), "{:?}", up.error);
        let u = up.unsure.expect("kept");
        assert_eq!((u.changeset, u.server.as_str()), (42, server.web.as_str()));
        assert!(u.sent.contains("<create>"));
        h.join().unwrap();
        let all = r#"<osmChange version="0.6"><create><node id="901" version="1" lat="1.0000000" lon="2.0000000" changeset="42"/><node id="902" version="1" lat="1.0000000" lon="2.1000000" changeset="42"/></create></osmChange>"#;
        let (server2, _h) = fake_api(vec![(200, all.into())]);
        match check(&server2, "T", &u).unwrap() {
            crate::osmchange::Recovered::Applied(r) => assert_eq!(r.len(), 2),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_refused_upload_still_closes_the_changeset() {
        let mut ds = DataSet::new();
        let n = ds.alloc_node(mapache_core::LatLon::from_degrees(1.0, 2.0));
        ds.apply_all(vec![ds.create_edit(mapache_core::Prim::Node(n))]);
        let (server, h) = fake_api(vec![(200, "7".into()), (409, "Version mismatch".into()), (200, String::new())]);
        let err = upload(&server, "T", &ds, &ds.changes(), &default_tags("x", "", false), Target::default()).unwrap_err();
        assert!(err.starts_with("conflict"), "{err}");
        assert!(h.join().unwrap()[2].starts_with("PUT /api/0.6/changeset/7/close"));
        assert!(!ds.changes().is_empty(), "local data untouched");
    }

    #[test]
    fn large_uploads_go_in_parts() {
        use mapache_core::{Edit, LatLon, Prim};
        let mut ds = DataSet::new();
        let nodes: Vec<_> = (0..5).map(|i| ds.alloc_node(LatLon::from_degrees(1.0, 2.0 + i as f64 / 1000.0))).collect();
        let w = ds.alloc_way();
        let mut edits: Vec<Edit> = nodes.iter().map(|&n| ds.create_edit(Prim::Node(n))).collect();
        edits.push(ds.create_edit(Prim::Way(w)));
        edits.push(Edit::WayNodes { way: w, nodes: nodes.clone() });
        ds.apply_all(edits);
        let old: Vec<i64> = nodes.iter().map(|&n| ds.node(n).meta.id).collect();
        let way_old = ds.way(w).meta.id;
        let answer = |items: &[(&str, i64, i64)]| {
            let body: String = items.iter().map(|(k, o, n)| format!(r#"<{k} old_id="{o}" new_id="{n}" new_version="1"/>"#)).collect();
            (200, format!("<diffResult>{body}</diffResult>"))
        };
        let (server, h) = fake_api(vec![
            (200, "1".into()),
            answer(&[("node", old[0], 100), ("node", old[1], 101)]),
            answer(&[("node", old[2], 102), ("node", old[3], 103)]),
            (200, String::new()),
            (200, "2".into()),
            answer(&[("node", old[4], 104), ("way", way_old, 200)]),
            (200, String::new()),
        ]);
        let mut seen = Vec::new();
        let up = upload_in_parts(&server, "T", &prepare(&ds, &ds.changes()), &default_tags("x", "", false), Target::default(), 2, 4, &mut |done, total| seen.push((done, total))).unwrap();
        assert_eq!(up.changesets, [1, 2]);
        assert_eq!(up.results.len(), 6);
        assert_eq!(seen, [(2, 6), (4, 6), (6, 6)]);
        let reqs = h.join().unwrap();
        assert!(reqs[3].starts_with("PUT /api/0.6/changeset/1/close") && reqs[4].starts_with("PUT /api/0.6/changeset/create"));
        let last = &reqs[5];
        assert!(last.starts_with("POST /api/0.6/changeset/2/upload"), "{last}");
        for id in ["100", "101", "102", "103"] {
            assert!(last.contains(&format!(r#"<nd ref="{id}" />"#)), "{last}");
        }
        assert!(last.contains(&format!(r#"<nd ref="{}" />"#, old[4])), "the new node in the same part keeps its id");
        ds.apply_upload(&up.results, "");
        assert!(ds.changes().is_empty());
        assert_eq!(ds.find_way(200), Some(w));
    }

    #[test]
    fn a_failed_part_keeps_what_went_through() {
        use mapache_core::{LatLon, Prim};
        let mut ds = DataSet::new();
        let nodes: Vec<_> = (0..3).map(|i| ds.alloc_node(LatLon::from_degrees(1.0, 2.0 + i as f64 / 1000.0))).collect();
        ds.apply_all(nodes.iter().map(|&n| ds.create_edit(Prim::Node(n))).collect());
        let first = ds.node(nodes[0]).meta.id;
        let (server, h) = fake_api(vec![
            (200, "5".into()),
            (200, format!(r#"<diffResult><node old_id="{first}" new_id="300" new_version="1"/></diffResult>"#)),
            (412, "Precondition failed".into()),
            (200, String::new()),
        ]);
        let up = upload_in_parts(&server, "T", &prepare(&ds, &ds.changes()), &default_tags("x", "", false), Target::default(), 1, 10, &mut |_, _| {}).unwrap();
        assert!(up.error.as_deref().is_some_and(|e| e.contains("missing")), "{:?}", up.error);
        ds.apply_upload(&up.results, "");
        assert_eq!(ds.changes().created.len(), 2, "the other two are still to upload");
        assert!(h.join().unwrap()[3].starts_with("PUT /api/0.6/changeset/5/close"));
    }

    #[test]
    fn into_an_open_changeset_and_left_open() {
        use mapache_core::{LatLon, Prim};
        let mut ds = DataSet::new();
        let nodes: Vec<_> = (0..2).map(|i| ds.alloc_node(LatLon::from_degrees(1.0, 2.0 + i as f64 / 1000.0))).collect();
        ds.apply_all(nodes.iter().map(|&n| ds.create_edit(Prim::Node(n))).collect());
        let ids: Vec<i64> = nodes.iter().map(|&n| ds.node(n).meta.id).collect();
        let (server, h) = fake_api(vec![
            (200, format!(r#"<diffResult><node old_id="{}" new_id="1" new_version="1"/></diffResult>"#, ids[0])),
            (200, String::new()),
            (200, "9".into()),
            (200, format!(r#"<diffResult><node old_id="{}" new_id="2" new_version="1"/></diffResult>"#, ids[1])),
        ]);
        let target = Target { into: Some((8, 3)), keep_open: true };
        let up = upload_in_parts(&server, "T", &prepare(&ds, &ds.changes()), &default_tags("x", "", false), target, 10, 4, &mut |_, _| {}).unwrap();
        assert_eq!(up.changesets, [8, 9]);
        let reqs = h.join().unwrap();
        assert!(reqs[0].starts_with("POST /api/0.6/changeset/8/upload"), "{}", reqs[0]);
        assert!(reqs[1].starts_with("PUT /api/0.6/changeset/8/close"), "the full one closes");
        assert!(reqs[2].starts_with("PUT /api/0.6/changeset/create"));
        assert_eq!(reqs.len(), 4, "the last one stays open: {reqs:?}");
    }

    #[test]
    fn errors_are_explained() {
        assert!(explain(409, "Version mismatch").starts_with("conflict"));
        let closed = explain(409, "The changeset 42 was closed at 2026-11-23 10:00:00 UTC");
        assert!(!closed.starts_with("conflict") && closed.contains("changeset was closed"), "{closed}");
        assert!(explain(401, "").contains("sign in again"));
        for area in ["Changeset bounding box size limit exceeded.", "Size limit exceeded"] {
            assert!(explain(413, area).contains("larger area"), "{area}");
        }
        assert!(explain(413, "Payload exceeds limit of 50000000 bytes").contains("50000000"));
        assert!(explain(429, "Upload has been blocked due to rate limiting. Please try again later.").contains("upload again in an hour"));
        assert!(explain(429, "You have downloaded too much data. Please try again in 30 seconds.").contains("in 30 seconds"));
    }
}
