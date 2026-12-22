use std::path::Path;

use mapache_core::{flags, BBox, DataSet, LatLon, Member, Meta, OsmType, Prim, Sym, Tags};
use osmpbf::{BlobDecode, BlobReader, Element, RelMemberType};
use rayon::prelude::*;

use std::sync::Arc;

use crate::osm_xml::{check_version, Ids, ReadStats};
use crate::progress::{CountingReader, Phase, Progress};

const BATCH: usize = 16;

pub fn read_file(path: &Path) -> Result<(DataSet, ReadStats), String> {
    read_file_with(path, &Progress::new(0))
}

pub fn read_file_with(path: &Path, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    guarded(path.display(), || read_unguarded(path, progress))
}

pub fn read<R: std::io::Read + Send>(input: R) -> Result<(DataSet, ReadStats), String> {
    guarded("PBF", || read_from(input, &Progress::new(0)))
}

fn guarded<T>(what: impl std::fmt::Display, read: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(read)).unwrap_or_else(|_| Err(format!("{what}: the file is damaged")))
}

fn read_unguarded(path: &Path, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    let file = std::fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    progress.total.store(file.metadata().map(|m| m.len()).unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    read_from(CountingReader::new(file, progress.clone()), progress)
}

fn read_from<R: std::io::Read + Send>(input: R, progress: &Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    let reader = BlobReader::new(std::io::BufReader::with_capacity(1 << 20, input));
    let t0 = std::time::Instant::now();
    let mut ds = DataSet::new();
    let bytes = progress.total.load(std::sync::atomic::Ordering::Relaxed) as usize;
    let mut nodes = bytes / 8;
    while !ds.reserve(nodes, nodes / 4, nodes / 300) && nodes > 1 << 20 {
        nodes /= 2;
    }
    let mut stats = ReadStats::default();
    let mut ids = Ids::default();
    let mut batch = Vec::with_capacity(BATCH);
    let mut blobs = reader.into_iter();
    loop {
        batch.clear();
        for b in blobs.by_ref().take(BATCH) {
            batch.push(b.map_err(|e| e.to_string())?);
        }
        if batch.is_empty() {
            break;
        }
        progress.check()?;
        let decoded: Vec<_> = batch.par_iter().map(|b| b.decode()).collect();
        for d in decoded {
            match d.map_err(|e| e.to_string())? {
                BlobDecode::OsmHeader(h) => {
                    if let Some(b) = h.bbox() {
                        ds.bounds.push(BBox::from_degrees(
                            b.top.min(b.bottom),
                            b.left,
                            b.top.max(b.bottom),
                            b.right,
                        ));
                    }
                    for f in h.required_features() {
                        if !matches!(f.as_str(), "OsmSchema-V0.6" | "DenseNodes" | "HistoricalInformation") {
                            return Err(format!("PBF uses an unsupported feature: {f}"));
                        }
                    }
                }
                BlobDecode::OsmData(block) => {
                    let ways: Vec<osmpbf::Way<'_>> = block
                        .elements()
                        .filter_map(|e| if let Element::Way(w) = e { Some(w) } else { None })
                        .collect();
                    let resolved: Vec<Vec<Option<mapache_core::NodeIdx>>> = {
                        let ds = &ds;
                        ways.par_iter().map(|w| w.refs().map(|r| ds.find_node(r)).collect()).collect()
                    };
                    let mut resolved = resolved.into_iter();
                    for el in block.elements() {
                        match el {
                            Element::Way(w) => {
                                let refs = resolved.next().unwrap_or_default();
                                insert_way(&mut ds, &mut stats, &mut ids, &w, refs)?;
                            }
                            other => insert(&mut ds, &mut stats, &mut ids, other)?,
                        }
                    }
                }
                BlobDecode::Unknown(_) => {}
            }
        }
    }
    if std::env::var_os("MAPACHE_TIMING").is_some() {
        eprintln!("  read {:?}", t0.elapsed());
    }
    progress.set_phase(Phase::Indexing);
    stats.renumbered = ids.renumbered();
    stats.incomplete = ds.node_indices().filter(|&n| ds.node(n).meta.is_incomplete()).count()
        + ds.way_indices().filter(|&w| ds.way(w).meta.is_incomplete()).count()
        + ds.relation_indices().filter(|&r| ds.relation(r).meta.is_incomplete()).count();
    ds.finish_load();
    Ok((ds, stats))
}

fn tags<'a>(ds: &mut DataSet, it: impl Iterator<Item = (&'a str, &'a str)>) -> Tags {
    it.map(|(k, v)| (ds.intern(k), ds.intern(v))).collect::<Vec<_>>().into_boxed_slice()
}

fn meta(ds: &mut DataSet, id: i64, info: Option<osmpbf::Info<'_>>) -> Result<Meta, String> {
    let mut m = Meta { id, ..Default::default() };
    if let Some(i) = info {
        m.version = check_version(id, i.version().unwrap_or(0).max(0) as u64)?;
        m.changeset = i.changeset().unwrap_or(0).max(0) as u32;
        m.timestamp = i.milli_timestamp().unwrap_or(0) / 1000;
        m.user = match i.user() {
            Some(Ok(u)) if !u.is_empty() => ds.intern(u),
            _ => Sym::EMPTY,
        };
        if let Some(uid) = i.uid().filter(|u| *u > 0) {
            ds.set_uid(m.user, uid as u32);
        }
        if !i.visible() {
            m.flags |= flags::DELETED;
        }
    }
    Ok(m)
}

fn insert(ds: &mut DataSet, stats: &mut ReadStats, ids: &mut Ids, el: Element<'_>) -> Result<(), String> {
    match el {
        Element::DenseNode(n) => {
            let mut m = Meta { id: ids.read(OsmType::Node, n.id())?, ..Default::default() };
            if let Some(i) = n.info() {
                m.version = check_version(n.id(), i.version().max(0) as u64)?;
                m.changeset = i.changeset().max(0) as u32;
                m.timestamp = i.milli_timestamp() / 1000;
                m.user = match i.user() {
                    Ok(u) if !u.is_empty() => ds.intern(u),
                    _ => Sym::EMPTY,
                };
                if i.uid() > 0 {
                    ds.set_uid(m.user, i.uid() as u32);
                }
                if !i.visible() {
                    m.flags |= flags::DELETED;
                }
            }
            let t = tags(ds, n.tags());
            ds.load_node(m, t, LatLon { lat: n.decimicro_lat(), lon: n.decimicro_lon() });
            stats.nodes += 1;
        }
        Element::Node(n) => {
            let m = meta(ds, ids.read(OsmType::Node, n.id())?, Some(n.info()))?;
            let t = tags(ds, n.tags());
            ds.load_node(m, t, LatLon { lat: n.decimicro_lat(), lon: n.decimicro_lon() });
            stats.nodes += 1;
        }
        Element::Way(w) => {
            let refs = w.refs().map(|r| ds.find_node(r)).collect();
            insert_way(ds, stats, ids, &w, refs)?;
        }
        Element::Relation(r) => {
            let m = meta(ds, ids.read(OsmType::Relation, r.id())?, Some(r.info()))?;
            let t = tags(ds, r.tags());
            let members = r
                .members()
                .map(|mm| {
                    let prim = match mm.member_type {
                        RelMemberType::Node => Prim::Node(ds.load_node_ref(ids.read(OsmType::Node, mm.member_id)?)),
                        RelMemberType::Way => Prim::Way(ds.load_way_ref(ids.read(OsmType::Way, mm.member_id)?)),
                        RelMemberType::Relation => Prim::Relation(ds.load_relation_ref(ids.read(OsmType::Relation, mm.member_id)?)),
                    };
                    let role = ds.intern(mm.role().unwrap_or(""));
                    Ok(Member { prim, role })
                })
                .collect::<Result<_, String>>()?;
            ds.load_relation(m, t, members);
            stats.relations += 1;
        }
    }
    Ok(())
}

fn insert_way(ds: &mut DataSet, stats: &mut ReadStats, ids: &mut Ids, w: &osmpbf::Way<'_>, refs: Vec<Option<mapache_core::NodeIdx>>) -> Result<(), String> {
    let m = meta(ds, ids.read(OsmType::Way, w.id())?, Some(w.info()))?;
    let t = tags(ds, w.tags());
    let nodes = w
        .refs()
        .zip(refs)
        .map(|(id, r)| match r {
            Some(n) if Ids::kept(id) => Ok(n),
            _ => Ok(ds.load_node_ref(ids.read(OsmType::Node, id)?)),
        })
        .collect::<Result<_, String>>()?;
    ds.load_way(m, t, nodes);
    stats.ways += 1;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{OsmId, OsmType};

    pub(crate) const FILES: [&[u8]; 2] = [include_bytes!("../tests/data/small-dense.osm.pbf"), include_bytes!("../tests/data/small-plain.osm.pbf")];

    #[test]
    fn reads_as_the_xml_it_was_made_from() {
        let (xml, xs) = crate::osm_xml::read(&include_bytes!("../tests/data/small.osm")[..]).unwrap();
        for file in FILES {
            let (ds, s) = read(file).unwrap();
            assert_eq!((s.nodes, s.ways, s.relations, s.incomplete), (xs.nodes, xs.ways, xs.relations, xs.incomplete));
            for (kind, id, key) in [(OsmType::Node, 1, "name"), (OsmType::Way, 10, "highway"), (OsmType::Relation, 100, "type")] {
                let at = |ds: &DataSet| ds.find(OsmId { kind, id }).map(|p| (ds.tag(p, key).map(str::to_string), ds.meta(p).version));
                assert_eq!(at(&ds), at(&xml), "{kind:?} {id}");
            }
            assert_eq!(ds.bounds.len(), 1);
        }
    }

    #[test]
    fn the_lowest_ids_are_renumbered() {
        let low = crate::osm_xml::LOWEST_ID;
        for file in [&include_bytes!("../tests/data/low-ids-dense.osm.pbf")[..], &include_bytes!("../tests/data/low-ids-plain.osm.pbf")[..]] {
            let (ds, s) = read(file).unwrap();
            assert_eq!((s.nodes, s.ways, s.relations, s.incomplete, s.renumbered), (5, 1, 1, 0, 6));
            let lon = |n: mapache_core::NodeIdx| ((ds.node(n).coord.lon() - 2.0) * 1000.0).round() as i64;
            let w = ds.way_indices().next().unwrap();
            let nodes = &ds.way(w).nodes;
            assert_eq!(nodes.iter().map(|&n| ds.node(n).meta.id).collect::<Vec<_>>(), [low, low + 1, low + 2, low + 3, -1]);
            assert_eq!(nodes.iter().map(|&n| lon(n)).collect::<Vec<_>>(), [0, 1, 1, 0, 0]);
            assert_eq!(ds.tag(Prim::Node(nodes[0]), "name"), Some("lowest"));
            let r = ds.relation_indices().next().unwrap();
            assert_eq!(ds.relation(r).members.iter().map(|m| m.prim).collect::<Vec<_>>(), [Prim::Way(w), Prim::Node(nodes[2])]);
            assert_eq!((ds.meta(Prim::Way(w)).id, ds.meta(Prim::Relation(r)).id), (low, low));
        }
    }

    #[test]
    fn a_member_of_no_type_is_a_damaged_file() {
        let mut b = FILES[1].to_vec();
        let at = b.windows(5).position(|w| w == [82, 3, 1, 0, 2]).unwrap();
        b[at + 2] = 3;
        let Err(err) = read(&b[..]) else { panic!("read") };
        assert!(err.contains("damaged"), "{err}");
        let path = std::env::temp_dir().join(format!("mapache-{}-member-type.osm.pbf", std::process::id()));
        std::fs::write(&path, &b).unwrap();
        let read = read_file(&path);
        std::fs::remove_file(&path).ok();
        assert!(read.is_err_and(|e| e.contains("damaged")));
    }
}

#[cfg(test)]
mod props {
    use super::tests::FILES;
    use super::*;
    use mapache_core::testkit::props::config;
    use proptest::prelude::*;

    fn damaged() -> impl Strategy<Value = Vec<u8>> {
        let changes = prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..4);
        (prop::sample::select(&FILES[..]), changes, prop::option::of(any::<prop::sample::Index>())).prop_map(|(file, changes, cut)| {
            let mut b = file.to_vec();
            for (at, byte) in changes {
                let at = at.index(b.len());
                b[at] = byte;
            }
            if let Some(cut) = cut {
                b.truncate(cut.index(b.len() + 1));
            }
            b
        })
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn any_pbf_reads_without_panicking(b in prop_oneof![prop::collection::vec(any::<u8>(), 0..256), damaged()]) {
            let _ = read(&b[..]);
        }
    }
}
