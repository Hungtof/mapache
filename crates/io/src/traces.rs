use mapache_core::BBox;
use quick_xml::events::Event;
use quick_xml::Reader;

use crate::osm_auth::Server;

#[derive(Clone, Debug, PartialEq)]
pub struct Trace {
    pub id: u64,
    pub name: String,
    pub description: String,
    pub tags: Vec<String>,
    pub visibility: String,
    pub timestamp: String,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub pending: bool,
}

impl Trace {
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "id": self.id, "name": self.name, "description": self.description, "tags": self.tags,
            "visibility": self.visibility, "timestamp": self.timestamp, "lat": self.lat, "lon": self.lon, "pending": self.pending,
        })
    }
}

pub const PAGE: usize = 5000;
pub const MAX_AREA: f64 = 0.25;

const SIGN_IN: (u16, &str) = (401, "the server refused, so sign in again, allowing Mapache to read your GPS traces");
const FORBIDDEN: (u16, &str) = (403, "the server refused, so sign in again, allowing Mapache to read your GPS traces");

fn answer(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>, limit: u64, known: &[(u16, &str)]) -> Result<String, String> {
    crate::http::ok_body(r, limit, "GPS traces", known)
}

pub fn mine(server: &Server, token: &str) -> Result<Vec<Trace>, String> {
    let r = crate::http::status_agent().get(&format!("{}/user/gpx_files", server.api())).header("Authorization", &format!("Bearer {token}")).call();
    let mut list = parse_list(&answer(r, 20 << 20, &[SIGN_IN, FORBIDDEN])?)?;
    list.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    Ok(list)
}

pub fn data(server: &Server, token: &str, id: u64) -> Result<String, String> {
    let r = crate::http::status_agent().get(&format!("{}/gpx/{id}/data.gpx", server.api())).header("Authorization", &format!("Bearer {token}")).call();
    answer(r, 200 << 20, &[SIGN_IN, FORBIDDEN, (404, "no such trace on this server"), (410, "this trace was deleted")])
}

pub fn in_area(server: &Server, token: Option<&str>, bbox: BBox, pages: usize) -> Result<Vec<String>, String> {
    let [s, w, n, e] = bbox.swne();
    if (n - s) * (e - w) > MAX_AREA {
        return Err(format!("the area is too big for GPS traces (at most {MAX_AREA} square degrees): zoom in"));
    }
    let refused = match token {
        Some(_) => (401, "the server refused, so sign in again (Settings → Services)"),
        None => (401, "the server gives GPS traces only to signed-in mappers, so sign in first (Settings → Services)"),
    };
    let mut out = Vec::new();
    for page in 0..pages.max(1) {
        let url = format!("{}/trackpoints?bbox={w},{s},{e},{n}&page={page}", server.api());
        let mut ask = crate::http::status_agent().get(&url);
        if let Some(t) = token {
            ask = ask.header("Authorization", &format!("Bearer {t}"));
        }
        let body = answer(ask.call(), 50 << 20, &[refused, (400, "the server refused this area for GPS traces")])?;
        let full = body.matches("<trkpt").count() >= PAGE;
        out.push(points_apart(&body));
        if !full {
            break;
        }
    }
    Ok(out)
}

fn points_apart(gpx: &str) -> String {
    let mut out = String::with_capacity(gpx.len());
    let mut points = String::new();
    let mut rest = gpx;
    while let Some(a) = rest.find("<trkseg>") {
        let Some(len) = rest[a..].find("</trkseg>") else { break };
        let b = a + len + "</trkseg>".len();
        let seg = &rest[a..b];
        out.push_str(&rest[..a]);
        if seg.contains("<time>") {
            out.push_str(seg);
        } else {
            let mut s = seg;
            while let Some(p) = s.find("<trkpt") {
                let Some(end) = s[p..].find('>') else { break };
                let attrs = s[p + "<trkpt".len()..p + end].trim_end_matches('/');
                points.push_str(&format!("  <wpt{attrs}/>\n"));
                s = &s[p + end..];
            }
        }
        rest = &rest[b..];
    }
    match rest.rfind("</gpx>") {
        Some(g) => {
            out.push_str(&rest[..g]);
            out.push_str(&points);
            out.push_str(&rest[g..]);
        }
        None => out.push_str(rest),
    }
    out
}

fn parse_list(xml: &str) -> Result<Vec<Trace>, String> {
    let mut r = Reader::from_str(xml);
    let mut out = Vec::new();
    let mut cur: Option<Trace> = None;
    let mut text_of: Option<bool> = None;
    let mut text = String::new();
    loop {
        match r.read_event().map_err(|e| format!("GPS traces: {e}"))? {
            Event::Start(e) | Event::Empty(e) if e.name().as_ref() == "gpx_file" => {
                let mut t = Trace { id: 0, name: String::new(), description: String::new(), tags: Vec::new(), visibility: String::new(), timestamp: String::new(), lat: None, lon: None, pending: false };
                for a in e.attributes().flatten() {
                    let v = crate::osm_xml::unescape(&a.value);
                    match a.key.as_ref() {
                        "id" => t.id = v.parse().unwrap_or(0),
                        "name" => t.name = v,
                        "visibility" => t.visibility = v,
                        "timestamp" => t.timestamp = v,
                        "lat" => t.lat = v.parse().ok(),
                        "lon" => t.lon = v.parse().ok(),
                        "pending" => t.pending = v == "true",
                        _ => {}
                    }
                }
                cur = Some(t);
            }
            Event::Start(e) if matches!(e.name().as_ref(), "description" | "tag") => {
                text_of = Some(e.name().as_ref() == "tag");
                text.clear();
            }
            Event::Text(t) if text_of.is_some() => text.push_str(&t),
            Event::GeneralRef(g) if text_of.is_some() => text.push_str(&crate::osm_xml::unescape(&format!("&{};", &*g))),
            Event::End(e) => match e.name().as_ref() {
                "description" | "tag" => {
                    if let (Some(tag), Some(c)) = (text_of.take(), cur.as_mut()) {
                        let v = std::mem::take(&mut text).trim().to_string();
                        if tag {
                            c.tags.push(v);
                        } else {
                            c.description = v;
                        }
                    }
                }
                "gpx_file" => out.extend(cur.take()),
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out.into_iter().filter(|t| t.id != 0).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_reads() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<osm version="0.6" generator="OpenStreetMap server">
  <gpx_file id="11" name="walk.gpx" uid="7" user="ana" visibility="identifiable" pending="false" timestamp="2026-05-17T20:30:00Z" lat="19.42" lon="-99.15">
    <description>Morning walk &amp; bus</description>
    <tag>survey</tag>
    <tag>cdmx</tag>
  </gpx_file>
  <gpx_file id="12" name="ride.gpx" uid="7" user="ana" visibility="private" pending="true" timestamp="2026-06-01T08:00:00Z">
    <description></description>
  </gpx_file>
</osm>"#;
        let l = parse_list(xml).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!((l[0].id, l[0].name.as_str(), l[0].visibility.as_str()), (11, "walk.gpx", "identifiable"));
        assert_eq!(l[0].description, "Morning walk & bus");
        assert_eq!(l[0].tags, ["survey", "cdmx"]);
        assert_eq!((l[0].lat, l[1].lat, l[1].pending), (Some(19.42), None, true));
    }

    #[test]
    fn anonymous_points_stand_apart() {
        let page = r#"<?xml version="1.0" encoding="UTF-8"?>
<gpx version="1.0" creator="OpenStreetMap.org" xmlns="http://www.topografix.com/GPX/1/0">
  <trk><name>walk.gpx</name><trkseg>
    <trkpt lat="1.0" lon="2.0"><time>2026-01-01T00:00:00Z</time></trkpt>
    <trkpt lat="1.1" lon="2.1"><time>2026-01-01T00:00:10Z</time></trkpt>
  </trkseg></trk>
  <trk><trkseg>
    <trkpt lat="3.0" lon="4.0"/>
    <trkpt lat="3.0" lon="4.5"/>
    <trkpt lat="3.1" lon="4.0"/>
  </trkseg></trk>
</gpx>"#;
        let tidy = points_apart(page);
        let l = crate::vector::read_gpx(&tidy).unwrap();
        let lines = l.features.iter().flat_map(|f| &f.parts).filter(|g| matches!(g, crate::vector::Geometry::Line(_))).count();
        let points = l.features.iter().flat_map(|f| &f.parts).filter(|g| matches!(g, crate::vector::Geometry::Point(_))).count();
        assert_eq!((lines, points), (1, 3), "the timed track a line, the anonymous points apart: {tidy}");
    }

    #[test]
    fn a_big_area_is_refused_before_asking() {
        let e = in_area(&Server::dev(), None, BBox::from_degrees(0.0, 0.0, 1.0, 1.0), 1).unwrap_err();
        assert!(e.contains("too big"), "{e}");
    }

    #[test]
    fn an_area_is_asked_for_as_the_account() {
        let area = BBox::from_degrees(0.0, 0.0, 0.1, 0.1);
        let ask = |status: u16, token: Option<&str>| {
            let (server, h) = crate::upload::tests::fake_api(vec![(status, "<gpx></gpx>".into())]);
            let r = in_area(&server, token, area, 1);
            (r, h.join().unwrap().remove(0))
        };
        let (r, seen) = ask(200, Some("t0k"));
        assert!(r.is_ok() && seen.starts_with("GET /api/0.6/trackpoints?bbox=0,0,0.1,0.1&page=0"), "{r:?} {seen}");
        assert!(seen.to_ascii_lowercase().ends_with("authorization: bearer t0k"), "{seen}");
        let (r, seen) = ask(200, None);
        assert!(r.is_ok() && !seen.to_ascii_lowercase().contains("authorization"), "not signed in: still asked, {seen}");
        assert!(ask(401, None).0.unwrap_err().contains("sign in first"));
        assert!(ask(401, Some("old")).0.unwrap_err().contains("sign in again"));
    }
}
