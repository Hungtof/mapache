use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::path::Path;

use crate::progress::{CountingReader, Phase, Progress};
use std::sync::Arc;
use mapache_core::{flags, timestamp, BBox, DataSet, LatLon, Member, Meta, OsmType, Prim, Sym, Tags};
use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

#[derive(Debug, Default, Clone)]
pub struct ReadStats {
    pub nodes: usize,
    pub ways: usize,
    pub relations: usize,
    pub incomplete: usize,
    pub remark: Option<String>,
    pub renumbered: usize,
}

pub fn read_file(path: &Path) -> Result<(DataSet, ReadStats), String> {
    read_file_with(path, &Progress::new(0))
}

pub fn read_file_with(path: &Path, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    let file = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    progress.total.store(file.metadata().map(|m| m.len()).unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    let counted = CountingReader::new(file, progress.clone());
    let name = path.to_string_lossy().to_ascii_lowercase();
    let reader: Box<dyn Read> = if name.ends_with(".bz2") {
        Box::new(bzip2::read::MultiBzDecoder::new(counted))
    } else {
        Box::new(counted)
    };
    read_with(BufReader::with_capacity(1 << 20, reader), Some(progress))
}

enum Current {
    None,
    Node(Meta, LatLon),
    Way(Meta, Vec<mapache_core::NodeIdx>),
    Relation(Meta, Vec<(OsmType, i64, Sym)>),
}

type ReadRelation = (Meta, Tags, Vec<(OsmType, i64, Sym)>);

struct Attrs<'a> {
    pairs: Vec<(&'a [u8], Cow<'a, str>)>,
}

impl<'a> Attrs<'a> {
    fn get(&self, k: &str) -> Option<&str> {
        self.pairs.iter().find(|(kk, _)| *kk == k.as_bytes()).map(|(_, v)| v.as_ref())
    }
    fn num<T: std::str::FromStr>(&self, k: &str) -> Option<T> {
        self.get(k)?.parse().ok()
    }
}

fn attrs<'a>(e: &'a BytesStart<'a>, out: &mut Attrs<'a>) -> Result<(), String> {
    out.pairs.clear();
    for a in e.attributes().with_checks(false) {
        let a = a.map_err(|e| e.to_string())?;
        let key: &'a [u8] = a.key.into_inner().as_bytes();
        let v = match a.value {
            Cow::Borrowed(s) if !s.contains('&') => Cow::Borrowed(s),
            other => Cow::Owned(unescape(&other)),
        };
        out.pairs.push((key, v));
    }
    Ok(())
}

pub fn attr(e: &BytesStart, key: &str) -> Option<String> {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == key).map(|a| unescape(&a.value))
}

pub fn general_ref(name: &str) -> String {
    unescape(&format!("&{name};"))
}

pub fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';') else { break };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn meta(a: &Attrs, ds: &mut DataSet, ids: &mut Ids, kind: OsmType) -> Result<Meta, String> {
    let id = ids.read(kind, a.num("id").ok_or("element without id")?)?;
    let mut flags = 0;
    match a.get("action") {
        Some("modify") => flags |= flags::MODIFIED,
        Some("delete") => flags |= flags::MODIFIED | flags::DELETED,
        _ => {}
    }
    if a.get("visible") == Some("false") {
        flags |= flags::DELETED;
    }
    let version = check_version(id, a.num::<u64>("version").unwrap_or(0))?;
    let user = a.get("user").map_or(Sym::EMPTY, |u| ds.intern(u));
    if let Some(uid) = a.num::<u32>("uid") {
        ds.set_uid(user, uid);
    }
    Ok(Meta {
        id,
        timestamp: a.get("timestamp").and_then(timestamp::parse).unwrap_or(0),
        version,
        changeset: a.num("changeset").unwrap_or(0),
        user,
        flags,
    })
}

pub const LOWEST_ID: i64 = -(1 << 53);

const GIVEN_IDS: i64 = 1 << 32;

#[derive(Default)]
pub(crate) struct Ids {
    kinds: [GivenIds; 3],
}

#[derive(Default)]
struct GivenIds {
    given: HashMap<i64, i64>,
    own: HashSet<i64>,
    next: i64,
}

impl Ids {
    pub(crate) fn read(&mut self, kind: OsmType, id: i64) -> Result<i64, String> {
        if Self::kept(id) {
            return Ok(id);
        }
        let k = &mut self.kinds[kind as usize];
        if let Some(&to) = k.given.get(&id) {
            return Ok(to);
        }
        let given_before = !k.given.is_empty() && id < k.next && !k.own.contains(&id);
        if id >= LOWEST_ID && !given_before {
            k.own.insert(id);
            return Ok(id);
        }
        if k.given.is_empty() {
            k.next = LOWEST_ID;
        }
        while k.own.contains(&k.next) {
            k.next += 1;
        }
        if Self::kept(k.next) {
            return Err(format!("object id {id} is out of range"));
        }
        let to = k.next;
        k.next += 1;
        k.given.insert(id, to);
        Ok(to)
    }

    pub(crate) fn kept(id: i64) -> bool {
        id >= LOWEST_ID + GIVEN_IDS
    }

    pub(crate) fn renumbered(&self) -> usize {
        self.kinds.iter().map(|k| k.given.len()).sum()
    }
}

pub(crate) fn check_version(id: i64, version: u64) -> Result<u32, String> {
    if version > Meta::MAX_VERSION as u64 {
        return Err(format!("object {id} has version {version}, more than Mapache can keep ({})", Meta::MAX_VERSION));
    }
    Ok(version as u32)
}

pub fn read<R: BufRead>(input: R) -> Result<(DataSet, ReadStats), String> {
    read_with(input, None)
}

pub fn read_with<R: BufRead>(input: R, progress: Option<&Arc<Progress>>) -> Result<(DataSet, ReadStats), String> {
    let mut events: u32 = 0;
    let mut reader = Reader::from_reader(input);
    let mut buf = Vec::with_capacity(4096);
    let mut ds = DataSet::new();
    let mut stats = ReadStats::default();
    let mut current = Current::None;
    let mut tags: Vec<(Sym, Sym)> = Vec::new();
    let mut in_remark = false;
    let mut relations: Vec<ReadRelation> = Vec::new();
    let mut ids = Ids::default();

    loop {
        events = events.wrapping_add(1);
        if events.is_multiple_of(65_536)
            && let Some(p) = progress
        {
            p.check()?;
        }
        let ev = reader
            .read_event_into(&mut buf)
            .map_err(|e| format!("XML error at byte {}: {e}", reader.buffer_position()))?;
        let (e, empty) = match &ev {
            Event::Start(e) => (e, false),
            Event::Empty(e) => (e, true),
            Event::End(e) => {
                match e.name().as_ref() {
                    "node" | "way" | "relation" => finish(&mut ds, &mut current, &mut tags, &mut stats, &mut relations),
                    "remark" => in_remark = false,
                    _ => {}
                }
                buf.clear();
                continue;
            }
            Event::Text(t) if in_remark => {
                stats.remark.get_or_insert_default().push_str(t);
                buf.clear();
                continue;
            }
            Event::GeneralRef(r) if in_remark => {
                stats.remark.get_or_insert_default().push_str(&format!("&{};", &**r));
                buf.clear();
                continue;
            }
            Event::Eof => break,
            _ => {
                buf.clear();
                continue;
            }
        };
        let mut a = Attrs { pairs: Vec::new() };
        attrs(e, &mut a)?;
        let name = e.name();
        match name.as_ref() {
            "remark" => {
                stats.remark.get_or_insert_default();
                in_remark = !empty;
            }
            "osm" => {
                ds.server = a.get("server").filter(|s| s.starts_with("https://")).map(str::to_string);
                ds.upload_never = matches!(a.get("upload"), Some("never" | "false"));
            }
            "node" => {
                let lat: f64 = a.num("lat").unwrap_or(0.0);
                let lon: f64 = a.num("lon").unwrap_or(0.0);
                current = Current::Node(meta(&a, &mut ds, &mut ids, OsmType::Node)?, LatLon::from_degrees(lat, lon));
            }
            "way" => current = Current::Way(meta(&a, &mut ds, &mut ids, OsmType::Way)?, Vec::new()),
            "relation" => current = Current::Relation(meta(&a, &mut ds, &mut ids, OsmType::Relation)?, Vec::new()),
            "tag" if !matches!(current, Current::None) => {
                if let (Some(k), Some(v)) = (a.get("k"), a.get("v")) {
                    let (k, v) = (ds.intern(k), ds.intern(v));
                    tags.push((k, v));
                }
            }
            "nd" => {
                if let (Current::Way(_, nodes), Some(r)) = (&mut current, a.num::<i64>("ref")) {
                    nodes.push(ds.load_node_ref(ids.read(OsmType::Node, r)?));
                }
            }
            "member" => {
                if let Current::Relation(_, members) = &mut current {
                    let kind = a.get("type").and_then(OsmType::parse).ok_or("bad member type")?;
                    let id = ids.read(kind, a.num("ref").ok_or("member without ref")?)?;
                    let role = ds.intern(a.get("role").unwrap_or(""));
                    members.push((kind, id, role));
                }
            }
            "bounds" => {
                if let (Some(a0), Some(o0), Some(a1), Some(o1)) =
                    (a.num("minlat"), a.num("minlon"), a.num("maxlat"), a.num("maxlon"))
                {
                    ds.bounds.push(BBox::from_degrees(a0, o0, a1, o1));
                }
            }
            _ => {}
        }
        drop(a);
        if empty && matches!(name.as_ref(), "node" | "way" | "relation") {
            finish(&mut ds, &mut current, &mut tags, &mut stats, &mut relations);
        }
        buf.clear();
    }

    load_relations(&mut ds, relations);
    stats.renumbered = ids.renumbered();
    if let Some(r) = &mut stats.remark {
        *r = unescape(r.trim());
    }
    let incomplete = |m: &Meta| m.is_incomplete();
    stats.incomplete = ds.node_indices().filter(|&n| incomplete(&ds.node(n).meta.get())).count()
        + ds.way_indices().filter(|&w| incomplete(&ds.way(w).meta.get())).count()
        + ds.relation_indices().filter(|&r| incomplete(&ds.relation(r).meta.get())).count();
    if let Some(p) = progress {
        p.check()?;
        p.set_phase(Phase::Indexing);
    }
    ds.finish_load();
    Ok((ds, stats))
}

fn finish(
    ds: &mut DataSet,
    current: &mut Current,
    tags: &mut Vec<(Sym, Sym)>,
    stats: &mut ReadStats,
    relations: &mut Vec<ReadRelation>,
) {
    let t: Tags = std::mem::take(tags).into_boxed_slice();
    match std::mem::replace(current, Current::None) {
        Current::Node(m, c) => {
            ds.load_node(m, t, c);
            stats.nodes += 1;
        }
        Current::Way(m, nodes) => {
            ds.load_way(m, t, nodes);
            stats.ways += 1;
        }
        Current::Relation(m, members) => {
            relations.push((m, t, members));
            stats.relations += 1;
        }
        Current::None => {}
    }
}

fn load_relations(ds: &mut DataSet, relations: Vec<ReadRelation>) {
    for (m, _, _) in &relations {
        ds.load_relation_ref(m.id);
    }
    for (m, t, members) in relations {
        let members = members
            .into_iter()
            .map(|(kind, id, role)| {
                let prim = match kind {
                    OsmType::Node => Prim::Node(ds.load_node_ref(id)),
                    OsmType::Way => Prim::Way(ds.load_way_ref(id)),
                    OsmType::Relation => Prim::Relation(ds.load_relation_ref(id)),
                };
                Member { prim, role }
            })
            .collect();
        ds.load_relation(m, t, members);
    }
}

pub fn write_file(ds: &DataSet, path: &Path) -> Result<(), String> {
    crate::atomic::write(path, crate::atomic::Keep::Durable, |w| write(ds, w).map_err(|e| e.to_string()))
}

pub(crate) fn esc(s: &str) -> Cow<'_, str> {
    if !s.contains(|c: char| matches!(c, '&' | '<' | '>' | '"' | '\'') || c.is_ascii_control()) {
        return Cow::Borrowed(s);
    }
    let mut o = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            '\n' => o.push_str("&#10;"),
            '\r' => o.push_str("&#13;"),
            '\t' => o.push_str("&#9;"),
            '\u{7f}' => o.push(c),
            c if c.is_ascii_control() => {}
            c => o.push(c),
        }
    }
    Cow::Owned(o)
}

fn writable(m: &Meta) -> bool {
    !m.is_incomplete() && !(m.is_new() && m.is_deleted())
}

fn write_meta<W: Write>(w: &mut W, ds: &DataSet, m: &Meta) -> io::Result<()> {
    write!(w, " id=\"{}\"", m.id)?;
    if m.is_deleted() && m.is_modified() {
        w.write_all(b" action=\"delete\"")?;
    } else if m.is_deleted() {
        w.write_all(b" visible=\"false\"")?;
    } else if m.is_modified() {
        w.write_all(b" action=\"modify\"")?;
    }
    if m.timestamp != 0 {
        write!(w, " timestamp=\"{}\"", timestamp::format(m.timestamp))?;
    }
    if let Some(uid) = ds.uid(m.user) {
        write!(w, " uid=\"{uid}\"")?;
    }
    if m.user != Sym::EMPTY {
        write!(w, " user=\"{}\"", esc(ds.str(m.user)))?;
    }
    if !(m.is_deleted() && !m.is_modified()) {
        w.write_all(b" visible=\"true\"")?;
    }
    if m.version != 0 {
        write!(w, " version=\"{}\"", m.version)?;
    }
    if m.changeset != 0 {
        write!(w, " changeset=\"{}\"", m.changeset)?;
    }
    Ok(())
}

pub(crate) fn write_tags<W: Write>(w: &mut W, ds: &DataSet, p: Prim) -> io::Result<()> {
    for (k, v) in ds.tag_pairs(p) {
        writeln!(w, "    <tag k=\"{}\" v=\"{}\" />", esc(k), esc(v))?;
    }
    Ok(())
}

pub(crate) fn coord(v: i32) -> String {
    let neg = v < 0;
    let a = (v as i64).abs();
    let mut s = format!("{}{}.{:07}", if neg { "-" } else { "" }, a / 10_000_000, a % 10_000_000);
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    s
}

pub fn write<W: Write>(ds: &DataSet, w: &mut W) -> io::Result<()> {
    w.write_all(b"<?xml version='1.0' encoding='UTF-8'?>\n")?;
    let upload = if ds.upload_never { "never" } else { "true" };
    match &ds.server {
        Some(s) => writeln!(w, "<osm version='0.6' upload='{upload}' generator='Mapache' server='{}'>", esc(s))?,
        None => writeln!(w, "<osm version='0.6' upload='{upload}' generator='Mapache'>")?,
    }
    for b in &ds.bounds {
        writeln!(
            w,
            "  <bounds minlat='{}' minlon='{}' maxlat='{}' maxlon='{}' origin='Mapache' />",
            coord(b.min.lat),
            coord(b.min.lon),
            coord(b.max.lat),
            coord(b.max.lon)
        )?;
    }
    for n in ds.node_indices() {
        let node = ds.node(n);
        if !writable(&node.meta.get()) {
            continue;
        }
        w.write_all(b"  <node")?;
        write_meta(w, ds, &node.meta.get())?;
        write!(w, " lat=\"{}\" lon=\"{}\"", coord(node.coord.lat), coord(node.coord.lon))?;
        if node.tags.is_empty() {
            w.write_all(b" />\n")?;
        } else {
            w.write_all(b">\n")?;
            write_tags(w, ds, Prim::Node(n))?;
            w.write_all(b"  </node>\n")?;
        }
    }
    for wi in ds.way_indices() {
        let way = ds.way(wi);
        if !writable(&way.meta.get()) {
            continue;
        }
        w.write_all(b"  <way")?;
        write_meta(w, ds, &way.meta.get())?;
        w.write_all(b">\n")?;
        for &n in &way.nodes {
            writeln!(w, "    <nd ref=\"{}\" />", ds.node(n).meta.id)?;
        }
        write_tags(w, ds, Prim::Way(wi))?;
        w.write_all(b"  </way>\n")?;
    }
    for r in ds.relation_indices() {
        let rel = ds.relation(r);
        if !writable(&rel.meta.get()) {
            continue;
        }
        w.write_all(b"  <relation")?;
        write_meta(w, ds, &rel.meta.get())?;
        w.write_all(b">\n")?;
        for m in &rel.members {
            let id = ds.osm_id(m.prim);
            writeln!(
                w,
                "    <member type=\"{}\" ref=\"{}\" role=\"{}\" />",
                id.kind.name(),
                id.id,
                esc(ds.str(m.role))
            )?;
        }
        write_tags(w, ds, Prim::Relation(r))?;
        w.write_all(b"  </relation>\n")?;
    }
    w.write_all(b"</osm>\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::OsmId;

    const SAMPLE: &str = r#"<?xml version='1.0'?>
<osm version='0.6'>
  <bounds minlat='1' minlon='2' maxlat='3' maxlon='4'/>
  <node id='1' lat='1.5' lon='2.5' version='1' timestamp='2020-01-02T03:04:05Z' user='a&amp;b'/>
  <node id='2' lat='1.6' lon='2.6' version='1'><tag k='amenity' v='bench'/><tag k='name' v='&lt;x&gt; &#233;'/></node>
  <node id='3' lat='1.7' lon='2.7' action='delete' version='2'/>
  <way id='10' version='3' action='modify'><nd ref='1'/><nd ref='2'/><nd ref='99'/><tag k='highway' v='path'/></way>
  <relation id='20' version='1'><member type='way' ref='10' role='outer'/><member type='relation' ref='77' role=''/></relation>
</osm>"#;

    #[test]
    fn reads_josm_style_file() {
        let (ds, stats) = read(SAMPLE.as_bytes()).unwrap();
        assert_eq!((stats.nodes, stats.ways, stats.relations), (3, 1, 1));
        assert_eq!(stats.incomplete, 2);
        let n2 = ds.find(OsmId { kind: OsmType::Node, id: 2 }).unwrap();
        assert_eq!(ds.tag(n2, "name"), Some("<x> é"));
        let n1 = ds.find(OsmId { kind: OsmType::Node, id: 1 }).unwrap();
        assert_eq!(ds.str(ds.meta(n1).user), "a&b");
        let n3 = ds.find(OsmId { kind: OsmType::Node, id: 3 }).unwrap();
        assert!(ds.meta(n3).is_deleted());
        let w = ds.find(OsmId { kind: OsmType::Way, id: 10 }).unwrap();
        assert!(ds.meta(w).is_modified());
        let Prim::Way(wi) = w else { panic!() };
        assert_eq!(ds.way(wi).nodes.len(), 3);
        assert!(ds.node(ds.way(wi).nodes[2]).meta.is_incomplete());
        assert_eq!(ds.bounds.len(), 1);
    }

    #[test]
    fn relations_naming_each_other_keep_their_order() {
        let xml = r#"<osm version='0.6'>
  <relation id='1' version='1'><member type='relation' ref='2' role=''/></relation>
  <relation id='2' version='1'><member type='relation' ref='1' role=''/></relation>
</osm>"#;
        let (ds, _) = read(xml.as_bytes()).unwrap();
        let mut out = Vec::new();
        write(&ds, &mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        let (one, two) = (text.find("relation id=\"1\"").unwrap(), text.find("relation id=\"2\"").unwrap());
        assert!(one < two, "{text}");
        let r1 = ds.find(OsmId { kind: OsmType::Relation, id: 1 }).unwrap();
        let Prim::Relation(r1) = r1 else { panic!() };
        assert_eq!(ds.osm_id(ds.relation(r1).members[0].prim).id, 2);
    }

    #[test]
    fn tags_outside_objects_are_ignored() {
        let xml = r#"<osm version='0.6'>
  <area id='3600000001'><tag k='name' v='Somewhere'/><tag k='boundary' v='administrative'/></area>
  <count id='0'><tag k='nodes' v='1'/><tag k='total' v='1'/></count>
  <node id='1' lat='1' lon='2' version='1'/>
  <way id='10' version='1'><nd ref='1'/><tag k='highway' v='path'/></way>
</osm>"#;
        let (ds, _) = read(xml.as_bytes()).unwrap();
        let n = ds.find(OsmId { kind: OsmType::Node, id: 1 }).unwrap();
        assert_eq!(ds.tag_pairs(n).count(), 0);
        let w = ds.find(OsmId { kind: OsmType::Way, id: 10 }).unwrap();
        assert_eq!(ds.tag_pairs(w).collect::<Vec<_>>(), vec![("highway", "path")]);
    }

    #[test]
    fn a_new_object_without_action_is_to_upload() {
        let (ds, _) = read(r#"<osm version='0.6'><node id='-1' lat='1' lon='2'/></osm>"#.as_bytes()).unwrap();
        assert_eq!(ds.changes().created.len(), 1);
        assert!(ds.has_changes_to_upload());
        let (ds, _) = read(r#"<osm version='0.6'><node id='3' lat='1' lon='2' version='2'/></osm>"#.as_bytes()).unwrap();
        assert!(ds.changes().is_empty() && !ds.has_changes_to_upload());
    }

    #[test]
    fn objects_gone_from_the_server_are_not_saved_as_deletions() {
        let xml = r#"<osm version='0.6'><node id='3' lat='1' lon='2' version='2'/><node id='4' lat='1' lon='2' version='2' action='delete'/></osm>"#;
        let (mut ds, _) = read(xml.as_bytes()).unwrap();
        ds.apply_upload(&[mapache_core::UploadResult { kind: OsmType::Node, old_id: 3, new_id: None, new_version: None, changeset: 0 }], "");
        let mut out = Vec::new();
        write(&ds, &mut out).unwrap();
        let (again, _) = read(out.as_slice()).unwrap();
        let c = again.changes();
        assert_eq!(c.deleted.len(), 1, "only node 4's deletion is pending: {}", String::from_utf8_lossy(&out));
        assert_eq!(again.osm_id(c.deleted[0]).id, 4);
        let text = String::from_utf8(out).unwrap();
        for line in text.lines().filter(|l| l.contains("<node")) {
            assert_eq!(line.matches("visible=").count(), 1, "{line}");
        }
    }

    #[test]
    fn the_source_server_survives_saving() {
        let (mut ds, _) = read(SAMPLE.as_bytes()).unwrap();
        assert_eq!(ds.server, None);
        ds.server = Some("https://master.apis.dev.openstreetmap.org".into());
        let mut out = Vec::new();
        write(&ds, &mut out).unwrap();
        let (ds2, _) = read(out.as_slice()).unwrap();
        assert_eq!(ds2.server, ds.server);
    }

    #[test]
    fn roundtrip_is_stable() {
        let (mut ds, _) = read(SAMPLE.as_bytes()).unwrap();
        let c = ds.alloc_node(LatLon::from_degrees(-1.25, -0.5));
        ds.apply_all(vec![ds.create_edit(Prim::Node(c))]);
        let mut out = Vec::new();
        write(&ds, &mut out).unwrap();
        let (ds2, _) = read(out.as_slice()).unwrap();
        let mut out2 = Vec::new();
        write(&ds2, &mut out2).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), String::from_utf8(out2).unwrap());
        let n = ds2.find(OsmId { kind: OsmType::Node, id: -1 }).unwrap();
        assert!(ds2.meta(n).is_modified());
        let Prim::Node(ni) = n else { panic!() };
        assert_eq!(ds2.coord(ni), LatLon::from_degrees(-1.25, -0.5));
    }

    #[test]
    fn control_characters_are_not_written() {
        assert_eq!(esc("a\u{1}b\u{8}c\u{b}\u{c}\u{e}\u{1f}d\u{0}"), "abcd");
        assert_eq!(esc("tab\tnl\ncr\r"), "tab&#9;nl&#10;cr&#13;");
        assert_eq!(esc("del\u{7f}"), "del\u{7f}");
        let (mut ds, _) = read(SAMPLE.as_bytes()).unwrap();
        let n = ds.find(OsmId { kind: OsmType::Node, id: 1 }).unwrap();
        let tags = ds.tags_with(n, [("name", Some("Bad\u{3}name"))]);
        ds.apply_all(vec![mapache_core::Edit::Tags { prim: n, tags }]);
        let mut out = Vec::new();
        write(&ds, &mut out).unwrap();
        assert!(!out.contains(&3u8));
        let (again, _) = read(out.as_slice()).unwrap();
        let n = again.find(OsmId { kind: OsmType::Node, id: 1 }).unwrap();
        assert_eq!(again.tag(n, "name"), Some("Badname"));
    }

    #[test]
    fn versions_too_high_to_keep_are_refused() {
        let file = |v: &str| format!("<osm version='0.6'><node id='1' lat='1' lon='2' version='{v}'/></osm>");
        let (ds, _) = read(file("16777215").as_bytes()).unwrap();
        assert_eq!(ds.meta(ds.find(OsmId { kind: OsmType::Node, id: 1 }).unwrap()).version, 16_777_215);
        for v in ["16777216", "4294967295", "99999999999"] {
            let Err(err) = read(file(v).as_bytes()) else { panic!("version {v} read") };
            assert!(err.contains(&format!("version {v}")), "{err}");
        }
    }

    #[test]
    fn the_lowest_ids_are_renumbered() {
        let min = i64::MIN;
        for own_first in [true, false] {
            let own = format!("<node id='{}' lat='1.003' lon='2'/>", LOWEST_ID + 1);
            let (before, after) = if own_first { (own.as_str(), "") } else { ("", own.as_str()) };
            let xml = format!(
                "<osm version='0.6'>{before}<node id='{min}' lat='1' lon='2'><tag k='name' v='lowest'/></node><node id='{}' lat='1.001' lon='2'/><node id='{}' lat='1.002' lon='2'/>{after}\
                 <way id='{min}'><nd ref='{min}'/><nd ref='{}'/><nd ref='{}'/><nd ref='{}'/></way>\
                 <relation id='{min}'><member type='way' ref='{min}' role=''/><member type='node' ref='{}' role='stop'/><member type='relation' ref='{min}' role=''/></relation></osm>",
                min + 1,
                -(1i64 << 60),
                min + 1,
                -(1i64 << 60),
                LOWEST_ID + 1,
                -(1i64 << 60),
            );
            let (mut ds, stats) = read(xml.as_bytes()).unwrap();
            assert_eq!((stats.nodes, stats.ways, stats.relations, stats.incomplete), (4, 1, 1, 0));
            assert_eq!(stats.renumbered, if own_first { 5 } else { 6 }, "own_first {own_first}");
            let lat = |n: mapache_core::NodeIdx| (ds.node(n).coord.lat() * 1000.0).round() as i64 - 1000;
            let ids: Vec<i64> = ds.node_indices().map(|n| ds.node(n).meta.id).collect();
            assert!(ids.iter().all(|&i| i >= LOWEST_ID), "{ids:?}");
            let mut unique = ids.clone();
            unique.sort_unstable();
            unique.dedup();
            assert_eq!(unique.len(), 4, "{ids:?}");
            if own_first {
                assert!(ds.find(OsmId { kind: OsmType::Node, id: LOWEST_ID + 1 }).is_some_and(|p| lat(p.node().unwrap()) == 3), "kept");
            }
            let w = ds.way_indices().next().unwrap();
            assert_eq!(ds.way(w).nodes.iter().map(|&n| lat(n)).collect::<Vec<_>>(), [0, 1, 2, 3]);
            assert_eq!(ds.tag(Prim::Node(ds.way(w).nodes[0]), "name"), Some("lowest"));
            let r = ds.relation_indices().next().unwrap();
            let m = &ds.relation(r).members;
            assert_eq!(m[0].prim, Prim::Way(w));
            assert_eq!(m[1].prim.node().map(lat), Some(2));
            assert_eq!(m[2].prim, Prim::Relation(r));
            let n = ds.alloc_node(mapache_core::LatLon::from_degrees(1.0, 2.0));
            assert!(ds.node(n).meta.id < LOWEST_ID);
            let (layer, _) = read(xml.as_bytes()).unwrap();
            ds.merge_layer(&layer);
            assert!(ds.node_indices().all(|n| ds.node(n).meta.id < 0));
        }
        let (ds, stats) = read(format!("<osm version='0.6'><node id='{LOWEST_ID}' lat='1' lon='2'/><node id='-1' lat='1' lon='2'/></osm>").as_bytes()).unwrap();
        assert_eq!(stats.renumbered, 0);
        assert!(ds.find(OsmId { kind: OsmType::Node, id: LOWEST_ID }).is_some() && ds.find(OsmId { kind: OsmType::Node, id: -1 }).is_some());
    }

    #[test]
    fn new_objects_skip_the_ids_of_objects_not_loaded() {
        let xml = "<osm version='0.6'><way id='-1'><nd ref='-5'/></way><relation id='-2'><member type='relation' ref='-7' role=''/></relation></osm>";
        let (mut ds, _) = read(xml.as_bytes()).unwrap();
        let n = ds.alloc_node(mapache_core::LatLon::from_degrees(1.0, 2.0));
        assert_eq!(ds.node(n).meta.id, -8);
    }

    #[test]
    fn coord_formatting() {
        assert_eq!(coord(15_000_000), "1.5");
        assert_eq!(coord(-5_000_000), "-0.5");
        assert_eq!(coord(0), "0");
        assert_eq!(coord(123), "0.0000123");
    }
}

#[cfg(test)]
pub(crate) mod props {
    use super::*;
    use mapache_core::testkit::props::{broken, config, text};
    use proptest::prelude::*;

    pub(crate) const PIECES: &[&str] = &[
        "<", ">", "/>", "</", "<?xml version='1.0'?>", "<osm version='0.6'>", "</osm>", "<node", "</node>", "<way", "</way>",
        "<relation", "</relation>", "<tag", "<nd", "<member", "<bounds", " id='1'", " lat='1.5'", " lon='2.5'", " ref='1'",
        " k='a'", " v='b'", " type='way'", " role=''", " action='delete'", " version='2'", " visible='false'", "'", "\"", "=", " ",
        "&amp;", "&lt;", "&bogus;", "&#0;", "&#x10FFFF;", "&#xD800;", "<![CDATA[", "]]>", "<!--", "-->", "\u{0}", "é",
    ];

    const VALUES: &[&str] = &[
        "1", "-1", "0", "2.5", "-90", "90.0000001", "180", "-180.5", "1e999", "NaN", "inf", "", "abc", "99999999999999999999",
        "-9223372036854775808", "4294967296", "2020-01-02T03:04:05Z", "2020-13-45", "a&amp;b", "&lt;x&gt;", "&#233;", "true",
    ];

    fn attr(names: &'static [&'static str]) -> impl Strategy<Value = String> {
        prop::collection::vec((prop::sample::select(names), prop::sample::select(VALUES)), 0..names.len() + 1)
            .prop_map(|a| a.iter().map(|(k, v)| format!(" {k}=\"{v}\"")).collect())
    }

    pub(crate) fn element() -> impl Strategy<Value = String> {
        const META: &[&str] = &["id", "version", "timestamp", "changeset", "user", "uid", "action", "visible"];
        const NODE: &[&str] = &["id", "lat", "lon", "version", "timestamp", "changeset", "user", "uid", "action", "visible"];
        let tags = prop::collection::vec(attr(&["k", "v"]).prop_map(|a| format!("<tag{a}/>")), 0..3).prop_map(|t| t.concat()).boxed();
        let nds = prop::collection::vec(attr(&["ref"]).prop_map(|a| format!("<nd{a}/>")), 0..4).prop_map(|t| t.concat());
        let members = prop::collection::vec(
            (prop::sample::select(&["node", "way", "relation", "area", ""][..]), attr(&["ref", "role"]))
                .prop_map(|(t, a)| format!("<member type=\"{t}\"{a}/>")),
            0..4,
        )
        .prop_map(|m| m.concat());
        prop_oneof![
            (attr(NODE), tags.clone()).prop_map(|(a, t)| if t.is_empty() { format!("<node{a}/>") } else { format!("<node{a}>{t}</node>") }),
            (attr(META), nds, tags.clone()).prop_map(|(a, n, t)| format!("<way{a}>{n}{t}</way>")),
            (attr(META), members, tags).prop_map(|(a, m, t)| format!("<relation{a}>{m}{t}</relation>")),
        ]
    }

    fn file() -> impl Strategy<Value = String> {
        let bounds = prop::option::of(attr(&["minlat", "minlon", "maxlat", "maxlon"]).prop_map(|a| format!("<bounds{a}/>")));
        let doc = (bounds, prop::collection::vec(element(), 0..6))
            .prop_map(|(b, e)| format!("<?xml version='1.0'?><osm version='0.6'>{}{}</osm>", b.unwrap_or_default(), e.concat()));
        broken(doc, PIECES)
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn any_osm_file_reads_without_panicking(s in prop_oneof![text(PIECES, 24), file()]) {
            let _ = read(s.as_bytes());
        }

        #[test]
        fn any_bytes_read_without_panicking(b in prop::collection::vec(any::<u8>(), 0..256)) {
            let _ = read(&b[..]);
        }
    }
}
