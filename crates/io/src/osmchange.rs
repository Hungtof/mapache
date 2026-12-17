use std::collections::HashMap;
use std::io::{self, Write};

use mapache_core::{Changes, DataSet, OsmType, Prim, UploadResult};
use quick_xml::events::Event;
use quick_xml::Reader;

use crate::osm_xml::{coord, esc, write_tags};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Create,
    Modify,
    Delete,
}

impl Section {
    fn name(self) -> &'static str {
        match self {
            Section::Create => "create",
            Section::Modify => "modify",
            Section::Delete => "delete",
        }
    }
}

#[derive(Clone, Debug)]
enum Ref {
    Node(i64),
    Member(OsmType, i64, String),
}

#[derive(Clone, Debug)]
pub struct Element {
    pub section: Section,
    pub kind: OsmType,
    pub id: i64,
    version: Option<u32>,
    lat_lon: Option<(String, String)>,
    refs: Vec<Ref>,
    tags: String,
    body: bool,
}

pub fn elements(ds: &DataSet, changes: &Changes) -> Vec<Element> {
    let sections = [(Section::Create, &changes.created), (Section::Modify, &changes.modified), (Section::Delete, &changes.deleted)];
    let mut out = Vec::with_capacity(changes.len());
    for (section, list) in sections {
        for &p in list {
            let m = ds.meta(p);
            let lat_lon = match p {
                Prim::Node(n) => Some((coord(ds.coord(n).lat), coord(ds.coord(n).lon))),
                _ => None,
            };
            let refs = match p {
                Prim::Way(w) => ds.way(w).nodes.iter().map(|&n| Ref::Node(ds.node(n).meta.id)).collect(),
                Prim::Relation(r) => ds
                    .relation(r)
                    .members
                    .iter()
                    .map(|m| {
                        let id = ds.osm_id(m.prim);
                        Ref::Member(id.kind, id.id, esc(ds.str(m.role)).into_owned())
                    })
                    .collect(),
                Prim::Node(_) => Vec::new(),
            };
            let mut tags = Vec::new();
            write_tags(&mut tags, ds, p).expect("writing to memory");
            let empty_node = matches!(p, Prim::Node(_)) && tags.is_empty();
            out.push(Element {
                section,
                kind: ds.osm_id(p).kind,
                id: m.id,
                version: (!m.is_new()).then_some(m.version),
                lat_lon,
                refs,
                tags: String::from_utf8(tags).expect("utf-8"),
                body: section != Section::Delete && !empty_node,
            });
        }
    }
    out
}

pub fn write_elements<W: Write>(w: &mut W, elements: &[Element], changeset: u64, ids: &HashMap<(OsmType, i64), i64>, server: Option<&str>) -> io::Result<()> {
    let id = |kind: OsmType, id: i64| ids.get(&(kind, id)).copied().unwrap_or(id);
    w.write_all(b"<?xml version='1.0' encoding='UTF-8'?>\n<osmChange version=\"0.6\" generator=\"Mapache\"")?;
    if let Some(s) = server {
        write!(w, " server=\"{}\"", esc(s))?;
    }
    w.write_all(b">\n")?;
    let mut open: Option<Section> = None;
    for e in elements {
        if open != Some(e.section) {
            if let Some(s) = open {
                writeln!(w, "  </{}>", s.name())?;
            }
            writeln!(w, "  <{}>", e.section.name())?;
            open = Some(e.section);
        }
        let name = e.kind.name();
        write!(w, "    <{name} id=\"{}\" changeset=\"{changeset}\"", id(e.kind, e.id))?;
        if let Some(v) = e.version {
            write!(w, " version=\"{v}\"")?;
        }
        if let Some((lat, lon)) = &e.lat_lon {
            write!(w, " lat=\"{lat}\" lon=\"{lon}\"")?;
        }
        if !e.body {
            w.write_all(b" />\n")?;
            continue;
        }
        w.write_all(b">\n")?;
        for r in &e.refs {
            match r {
                Ref::Node(n) => writeln!(w, "      <nd ref=\"{}\" />", id(OsmType::Node, *n))?,
                Ref::Member(kind, m, role) => writeln!(w, "      <member type=\"{}\" ref=\"{}\" role=\"{role}\" />", kind.name(), id(*kind, *m))?,
            }
        }
        w.write_all(e.tags.as_bytes())?;
        writeln!(w, "    </{name}>")?;
    }
    if let Some(s) = open {
        writeln!(w, "  </{}>", s.name())?;
    }
    w.write_all(b"</osmChange>\n")
}

pub fn write<W: Write>(ds: &DataSet, changes: &Changes, changeset: u64, w: &mut W) -> io::Result<()> {
    write_elements(w, &elements(ds, changes), changeset, &HashMap::new(), ds.server.as_deref().filter(|_| changeset == 0))
}

pub fn to_string(ds: &DataSet, changes: &Changes, changeset: u64) -> String {
    let mut v = Vec::new();
    write(ds, changes, changeset, &mut v).expect("writing to memory");
    String::from_utf8(v).expect("utf-8")
}

#[derive(Clone, Debug, PartialEq)]
struct Obj {
    section: Section,
    kind: OsmType,
    id: i64,
    version: Option<u32>,
    at: Option<(i64, i64)>,
    refs: Vec<(Option<OsmType>, i64, String)>,
    tags: Vec<(String, String)>,
}

fn parse_osc(xml: &str) -> Result<Vec<Obj>, String> {
    let mut r = Reader::from_str(xml);
    let mut out: Vec<Obj> = Vec::new();
    let mut section = Section::Create;
    let mut open = false;
    let attr = crate::osm_xml::attr;
    let e7 = |v: Option<String>| v.and_then(|v| v.parse::<f64>().ok()).map(|d| (d * 1e7).round() as i64);
    loop {
        let (e, empty) = match r.read_event().map_err(|e| format!("osmChange: {e}"))? {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => {
                if matches!(e.name().as_ref(), "node" | "way" | "relation") {
                    open = false;
                }
                continue;
            }
            Event::Eof => break,
            _ => continue,
        };
        let name = e.name().as_ref().to_string();
        match name.as_str() {
            "create" => section = Section::Create,
            "modify" => section = Section::Modify,
            "delete" => section = Section::Delete,
            "node" | "way" | "relation" => {
                let kind = OsmType::parse(&name).expect("an element name");
                let id = attr(&e, "id").and_then(|v| v.parse().ok()).ok_or("osmChange element without id")?;
                let at = e7(attr(&e, "lat")).zip(e7(attr(&e, "lon")));
                out.push(Obj { section, kind, id, version: attr(&e, "version").and_then(|v| v.parse().ok()), at, refs: Vec::new(), tags: Vec::new() });
                open = !empty;
            }
            "nd" if open => {
                let id = attr(&e, "ref").and_then(|v| v.parse().ok()).ok_or("nd without ref")?;
                out.last_mut().expect("open").refs.push((None, id, String::new()));
            }
            "member" if open => {
                let kind = attr(&e, "type").as_deref().and_then(OsmType::parse).ok_or("member without type")?;
                let id = attr(&e, "ref").and_then(|v| v.parse().ok()).ok_or("member without ref")?;
                out.last_mut().expect("open").refs.push((Some(kind), id, attr(&e, "role").unwrap_or_default()));
            }
            "tag" if open => {
                let (k, v) = (attr(&e, "k").unwrap_or_default(), attr(&e, "v").unwrap_or_default());
                out.last_mut().expect("open").tags.push((k, v));
            }
            _ => {}
        }
    }
    for o in &mut out {
        o.tags.sort();
    }
    Ok(out)
}

#[derive(Debug, PartialEq)]
pub enum Recovered {
    Applied(Vec<UploadResult>),
    NotApplied,
    Unknown,
}

pub fn recover(sent: &str, changeset: &str, known: &[(OsmType, i64)]) -> Result<Recovered, String> {
    let sent = parse_osc(sent)?;
    let done = parse_osc(changeset)?;
    let mut used: Vec<bool> = done.iter().map(|d| d.section == Section::Create && known.contains(&(d.kind, d.id))).collect();
    let mut new_ids: HashMap<(OsmType, i64), i64> = HashMap::new();
    let mut results = Vec::new();
    let mut found = 0;
    for o in &sent {
        let next = o.version.map(|v| v + 1);
        let hit = match o.section {
            Section::Modify | Section::Delete => done.iter().position(|d| d.section == o.section && d.kind == o.kind && d.id == o.id && d.version == next),
            Section::Create => {
                let refs: Option<Vec<_>> = o
                    .refs
                    .iter()
                    .map(|(k, id, role)| {
                        let kind = k.unwrap_or(OsmType::Node);
                        let id = if *id < 0 { *new_ids.get(&(kind, *id))? } else { *id };
                        Some((*k, id, role.clone()))
                    })
                    .collect();
                refs.and_then(|refs| done.iter().enumerate().position(|(i, d)| !used[i] && d.section == Section::Create && d.kind == o.kind && d.at == o.at && d.tags == o.tags && d.refs == refs))
            }
        };
        let Some(i) = hit else { continue };
        found += 1;
        used[i] = true;
        let d = &done[i];
        results.push(match o.section {
            Section::Delete => UploadResult { kind: o.kind, old_id: o.id, new_id: None, new_version: None, changeset: 0 },
            _ => UploadResult { kind: o.kind, old_id: o.id, new_id: Some(d.id), new_version: d.version, changeset: 0 },
        });
        if o.section == Section::Create {
            new_ids.insert((o.kind, o.id), d.id);
        }
    }
    Ok(if found == sent.len() && !sent.is_empty() {
        Recovered::Applied(results)
    } else if found == 0 {
        Recovered::NotApplied
    } else {
        Recovered::Unknown
    })
}

pub fn parse_diff_result(xml: &str) -> Result<Vec<UploadResult>, String> {
    let mut r = Reader::from_str(xml);
    let mut out = Vec::new();
    loop {
        match r.read_event().map_err(|e| format!("diffResult: {e}"))? {
            Event::Empty(e) | Event::Start(e) => {
                let kind = match e.name().as_ref() {
                    "node" => OsmType::Node,
                    "way" => OsmType::Way,
                    "relation" => OsmType::Relation,
                    _ => continue,
                };
                let mut old_id = None;
                let mut new_id = None;
                let mut new_version = None;
                for a in e.attributes().flatten() {
                    let v = a.value.to_string();
                    match a.key.as_ref() {
                        "old_id" => old_id = v.parse().ok(),
                        "new_id" => new_id = v.parse().ok(),
                        "new_version" => new_version = v.parse().ok(),
                        _ => {}
                    }
                }
                let old_id = old_id.ok_or("diffResult entry without old_id")?;
                out.push(UploadResult { kind, old_id, new_id, new_version, changeset: 0 });
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Ok(out)
}

pub fn read_as_edits(xml: &str) -> Result<mapache_core::DataSet, String> {
    let mut out = String::with_capacity(xml.len() + 1024);
    out.push_str("<osm version=\"0.6\" generator=\"osmChange\"");
    let mut head = true;
    let mut r = Reader::from_str(xml);
    let mut action: Option<&str> = None;
    let mut depth = 0usize;
    loop {
        let ev = r.read_event().map_err(|e| format!("osmChange: XML error at byte {}: {e}", r.buffer_position()))?;
        match &ev {
            Event::Start(e) | Event::Empty(e) => {
                let empty = matches!(ev, Event::Empty(_));
                let name = e.name();
                let name = name.as_ref();
                if depth > 0 {
                    copy_start(&mut out, name, e, None, empty)?;
                    depth += usize::from(!empty);
                    continue;
                }
                if std::mem::take(&mut head) {
                    let server = e.attributes().flatten().find(|a| name == "osmChange" && a.key.as_ref() == "server").map(|a| crate::osm_xml::unescape(&a.value));
                    if let Some(s) = server {
                        out.push_str(&format!(" server=\"{}\"", esc(&s)));
                    }
                    out.push_str(">\n");
                }
                match name {
                    "create" | "modify" => action = (!empty).then_some("modify"),
                    "delete" => action = (!empty).then_some("delete"),
                    "node" | "way" | "relation" => {
                        let a = action.ok_or("object outside create/modify/delete")?;
                        copy_start(&mut out, name, e, Some(a), empty)?;
                        depth = usize::from(!empty);
                    }
                    _ => {}
                }
            }
            Event::End(e) => {
                if depth > 0 {
                    out.push_str(&format!("</{}>\n", e.name().as_ref()));
                    depth -= 1;
                } else if matches!(e.name().as_ref(), "create" | "modify" | "delete") {
                    action = None;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if head {
        out.push_str(">\n");
    }
    out.push_str("</osm>\n");
    let (ds, _) = crate::osm_xml::read(out.as_bytes())?;
    Ok(ds)
}

fn copy_start(out: &mut String, name: &str, e: &quick_xml::events::BytesStart, action: Option<&str>, empty: bool) -> Result<(), String> {
    out.push('<');
    out.push_str(name);
    for a in e.attributes() {
        let a = a.map_err(|e| format!("osmChange: {e}"))?;
        let key = a.key.as_ref();
        if action.is_some() && key == "action" {
            continue;
        }
        out.push_str(&format!(" {key}=\"{}\"", esc(&crate::osm_xml::unescape(&a.value))));
    }
    if let Some(a) = action {
        out.push_str(&format!(" action=\"{a}\""));
    }
    out.push_str(if empty { "/>\n" } else { ">\n" });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{Edit, LatLon, Meta, Tags};

    #[test]
    fn reads_osc_as_edits() {
        let osc = r#"<?xml version="1.0"?><osmChange version="0.6">
<create><node id="-1" lat="1.0" lon="2.0"><tag k="amenity" v="bench"/></node></create>
<modify><node id="5" version="3" lat="1.5" lon="2.5"/></modify>
<delete><way id="9" version="2"><nd ref="5"/><nd ref="6"/></way></delete>
</osmChange>"#;
        let ds = read_as_edits(osc).unwrap();
        let c = ds.changes();
        assert_eq!((c.created.len(), c.modified.len(), c.deleted.len()), (1, 1, 1), "{c:?}");
        let n = ds.find_node(-1).unwrap();
        assert_eq!(ds.tag(mapache_core::Prim::Node(n), "amenity"), Some("bench"));
    }

    #[test]
    fn a_file_says_its_server() {
        let mut ds = read_as_edits(r#"<osmChange version="0.6"><modify><node id="5" version="3" lat="1.5" lon="2.5"/></modify></osmChange>"#).unwrap();
        assert_eq!(ds.server, None);
        ds.server = Some("https://master.apis.dev.openstreetmap.org".into());
        let file = to_string(&ds, &ds.changes(), 0);
        assert!(file.contains(r#"<osmChange version="0.6" generator="Mapache" server="https://master.apis.dev.openstreetmap.org">"#), "{file}");
        let back = read_as_edits(&file).unwrap();
        assert_eq!(back.server, ds.server);
        assert_eq!(back.changes().modified.len(), 1);
        assert!(!to_string(&ds, &ds.changes(), 42).contains("server="), "an upload's");
        let odd = read_as_edits(r#"<osmChange version="0.6" server="file:///x"><modify><node id="5" version="3" lat="1.5" lon="2.5"/></modify></osmChange>"#).unwrap();
        assert_eq!(odd.server, None);
    }

    #[test]
    fn reads_osc_markup_as_xml() {
        let osc = r#"<?xml version="1.0"?>
<osmChange version="0.6" generator="test">
<!-- <create><node id="-9" lat="0" lon="0"/></create> -->
<create>
  <node id="-1" lat="1.0" lon="2.0" action="delete"><tag k="note" v="a > b &amp; c"/><tag k='name' v='say "hi"'/></node>
  <!-- <node id="-8" lat="0" lon="0"/> -->
</create>
<delete if-unused="true"><node id="7" version="2" lat="0" lon="0"/></delete>
</osmChange>"#;
        let ds = read_as_edits(osc).unwrap();
        let c = ds.changes();
        assert_eq!((c.created.len(), c.modified.len(), c.deleted.len()), (1, 0, 1), "{c:?}");
        let n = Prim::Node(ds.find_node(-1).unwrap());
        assert_eq!(ds.tag(n, "note"), Some("a > b & c"));
        assert_eq!(ds.tag(n, "name"), Some("say \"hi\""));
        assert!(!ds.meta(n).is_deleted(), "the section decides, not a stray action");
        assert!(ds.find_node(-8).is_none() && ds.find_node(-9).is_none());
        assert!(read_as_edits("<osmChange><node id='1' lat='0' lon='0'/></osmChange>").is_err());
    }

    #[test]
    fn writes_sections_in_order_and_reads_answers() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 2, ..Default::default() };
        let a = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(19.5, -99.25));
        let gone = ds.load_node(m(3), Tags::default(), LatLon::from_degrees(19.5, -99.0));
        ds.finish_load();
        let c = ds.alloc_node(LatLon::from_degrees(19.25, -99.5));
        let nw = ds.alloc_way();
        let t = ds.make_tags([("highway", "footway"), ("name", "A & B")]);
        ds.apply_all(vec![
            ds.create_edit(Prim::Node(c)),
            ds.create_edit(Prim::Way(nw)),
            Edit::WayNodes { way: nw, nodes: vec![a, c] },
            Edit::Tags { prim: Prim::Way(nw), tags: t },
            Edit::Coord { node: a, coord: LatLon::from_degrees(19.5, -99.3) },
            ds.delete_edit(Prim::Node(gone)),
        ]);
        let xml = to_string(&ds, &ds.changes(), 42);
        let (create, modify, delete) = (xml.find("<create>").unwrap(), xml.find("<modify>").unwrap(), xml.find("<delete>").unwrap());
        assert!(create < modify && modify < delete);
        assert!(xml.contains("<node id=\"-1\" changeset=\"42\" lat=\"19.25\" lon=\"-99.5\""), "{xml}");
        assert!(xml.contains("<nd ref=\"1\" />") && xml.contains("<nd ref=\"-1\" />"));
        assert!(xml.contains("v=\"A &amp; B\""));
        assert!(xml.contains("<node id=\"1\" changeset=\"42\" version=\"2\""));
        assert!(xml.contains("<node id=\"3\" changeset=\"42\" version=\"2\" lat=\"19.5\" lon=\"-99\" />"));

        let answer = r#"<diffResult version="0.6">
            <node old_id="-1" new_id="900" new_version="1"/>
            <way old_id="-2" new_id="901" new_version="1"/>
            <node old_id="1" new_id="1" new_version="3"/>
            <node old_id="3"/>
        </diffResult>"#;
        let res = parse_diff_result(answer).unwrap();
        assert_eq!(res.len(), 4);
        assert_eq!(res[3].new_id, None);
        ds.apply_upload(&res, "");
        assert!(ds.changes().is_empty());
        assert_eq!(ds.find_node(900), Some(c));
    }
}

#[cfg(test)]
mod props {
    use super::*;
    use crate::osm_xml::props::{element, PIECES};
    use mapache_core::testkit::props::{broken, config, text};
    use proptest::prelude::*;

    fn osc() -> impl Strategy<Value = String> {
        let section = (prop::sample::select(&["create", "modify", "delete", "other"][..]), prop::collection::vec(element(), 0..4))
            .prop_map(|(s, e)| format!("<{s}>{}</{s}>", e.concat()));
        let doc = prop::collection::vec(section, 0..4).prop_map(|s| format!("<?xml version='1.0'?><osmChange version='0.6'>{}</osmChange>", s.concat()));
        broken(doc, PIECES)
    }

    fn diff_result() -> impl Strategy<Value = String> {
        const VALUES: &[&str] = &["-1", "1", "0", "", "x", "99999999999999999999"];
        let entry = (
            prop::sample::select(&["node", "way", "relation", "other"][..]),
            prop::collection::vec((prop::sample::select(&["old_id", "new_id", "new_version"][..]), prop::sample::select(VALUES)), 0..4),
        )
            .prop_map(|(k, a)| format!("<{k}{}/>", a.iter().map(|(n, v)| format!(" {n}=\"{v}\"")).collect::<String>()));
        let doc = prop::collection::vec(entry, 0..5).prop_map(|e| format!("<diffResult version='0.6'>{}</diffResult>", e.concat()));
        broken(doc, PIECES)
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn any_osmchange_reads_without_panicking(s in prop_oneof![text(PIECES, 24), osc()]) {
            let _ = read_as_edits(&s);
        }

        #[test]
        fn any_upload_answer_reads_without_panicking(s in prop_oneof![text(PIECES, 24), diff_result()]) {
            let _ = parse_diff_result(&s);
        }

        #[test]
        fn any_upload_recovers_without_panicking(sent in osc(), done in osc()) {
            let _ = recover(&sent, &done, &[]);
        }
    }
}
