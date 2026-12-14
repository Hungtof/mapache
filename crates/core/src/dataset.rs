use std::fmt;
use std::str::FromStr;

use rustc_hash::{FxHashMap, FxHashSet};

use crate::geo::{BBox, LatLon};
use crate::interner::{Interner, Sym};
use crate::spatial::SpatialIndex;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NodeIdx(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct WayIdx(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RelIdx(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Prim {
    Node(NodeIdx),
    Way(WayIdx),
    Relation(RelIdx),
}

impl Prim {
    pub fn node(self) -> Option<NodeIdx> {
        if let Prim::Node(n) = self { Some(n) } else { None }
    }
    pub fn way(self) -> Option<WayIdx> {
        if let Prim::Way(w) = self { Some(w) } else { None }
    }
    pub fn relation(self) -> Option<RelIdx> {
        if let Prim::Relation(r) = self { Some(r) } else { None }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum OsmType {
    Node,
    Way,
    Relation,
}

impl OsmType {
    pub fn name(self) -> &'static str {
        match self {
            OsmType::Node => "node",
            OsmType::Way => "way",
            OsmType::Relation => "relation",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "node" | "n" => Some(OsmType::Node),
            "way" | "w" => Some(OsmType::Way),
            "relation" | "r" => Some(OsmType::Relation),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OsmId {
    pub kind: OsmType,
    pub id: i64,
}

impl fmt::Display for OsmId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let c = match self.kind {
            OsmType::Node => 'n',
            OsmType::Way => 'w',
            OsmType::Relation => 'r',
        };
        write!(f, "{c}{}", self.id)
    }
}

impl FromStr for OsmId {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        let (kind, rest) = s.split_at_checked(1).ok_or_else(|| format!("bad id {s:?}"))?;
        let kind = OsmType::parse(kind).ok_or_else(|| format!("bad id {s:?}"))?;
        let id = rest.parse().map_err(|_| format!("bad id {s:?}"))?;
        Ok(OsmId { kind, id })
    }
}

impl OsmId {
    pub fn parse_list(text: &str) -> (Vec<OsmId>, Vec<String>) {
        let tokens: Vec<&str> = text.split(|c: char| c == ',' || c == ';' || c.is_whitespace()).filter(|t| !t.is_empty()).collect();
        let positive = |s: &str| s.parse::<i64>().ok().filter(|&n| n > 0);
        let (mut ids, mut bad) = (Vec::new(), Vec::new());
        let mut i = 0;
        while i < tokens.len() {
            let t = tokens[i].to_ascii_lowercase();
            i += 1;
            if let (Some(kind), Some(id)) = (OsmType::parse(&t), tokens.get(i).and_then(|n| positive(n))) {
                ids.push(OsmId { kind, id });
                i += 1;
                continue;
            }
            let parts: Vec<&str> = t.split(['/', '?', '#']).collect();
            let in_path = parts.windows(2).find_map(|w| Some(OsmId { kind: OsmType::parse(w[0])?, id: positive(w[1])? }));
            let glued = || {
                let digits = t.find(|c: char| c.is_ascii_digit())?;
                Some(OsmId { kind: OsmType::parse(&t[..digits])?, id: positive(&t[digits..])? })
            };
            match in_path.or_else(glued) {
                Some(id) => ids.push(id),
                None => bad.push(tokens[i - 1].to_string()),
            }
        }
        let mut seen = std::collections::HashSet::new();
        ids.retain(|id| seen.insert(*id));
        (ids, bad)
    }
}

pub mod flags {
    pub const MODIFIED: u8 = 1;
    pub const DELETED: u8 = 2;
    pub const INCOMPLETE: u8 = 4;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub id: i64,
    pub timestamp: i64,
    pub version: u32,
    pub changeset: u32,
    pub user: Sym,
    pub flags: u8,
}

impl Meta {
    pub const MAX_VERSION: u32 = (1 << 24) - 1;

    pub fn is_new(&self) -> bool {
        self.id < 0
    }
    pub fn is_edited(&self) -> bool {
        self.is_new() || self.is_modified()
    }
    pub fn is_deleted(&self) -> bool {
        self.flags & flags::DELETED != 0
    }
    pub fn is_incomplete(&self) -> bool {
        self.flags & flags::INCOMPLETE != 0
    }
    pub fn is_modified(&self) -> bool {
        self.flags & flags::MODIFIED != 0
    }
    pub fn is_live(&self) -> bool {
        self.flags & (flags::DELETED | flags::INCOMPLETE) == 0
    }
    pub fn is_to_upload(&self) -> bool {
        !self.is_incomplete() && if self.is_new() { !self.is_deleted() } else { self.is_modified() }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoredMeta {
    pub id: i64,
    timestamp: u32,
    changeset: u32,
    user: Sym,
    version_flags: u32,
}

impl From<Meta> for StoredMeta {
    fn from(m: Meta) -> Self {
        StoredMeta {
            id: m.id,
            timestamp: m.timestamp.clamp(0, u32::MAX as i64) as u32,
            changeset: m.changeset,
            user: m.user,
            version_flags: (m.version.min(Meta::MAX_VERSION) << 8) | m.flags as u32,
        }
    }
}

impl StoredMeta {
    pub fn get(&self) -> Meta {
        Meta { id: self.id, timestamp: self.timestamp as i64, version: self.version(), changeset: self.changeset, user: self.user, flags: self.flags() }
    }
    pub fn version(&self) -> u32 {
        self.version_flags >> 8
    }
    pub fn flags(&self) -> u8 {
        self.version_flags as u8
    }
    pub fn is_new(&self) -> bool {
        self.id < 0
    }
    pub fn is_deleted(&self) -> bool {
        self.flags() & flags::DELETED != 0
    }
    pub fn is_incomplete(&self) -> bool {
        self.flags() & flags::INCOMPLETE != 0
    }
    pub fn is_modified(&self) -> bool {
        self.flags() & flags::MODIFIED != 0
    }
    pub fn is_live(&self) -> bool {
        self.flags() & (flags::DELETED | flags::INCOMPLETE) == 0
    }
}

pub type Tags = Box<[(Sym, Sym)]>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TagSpan {
    start: u32,
    len: u32,
}

impl TagSpan {
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
    pub fn len(&self) -> usize {
        self.len as usize
    }
    fn range(&self) -> std::ops::Range<usize> {
        self.start as usize..(self.start + self.len) as usize
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub meta: StoredMeta,
    pub tags: TagSpan,
    pub coord: LatLon,
}

#[derive(Clone, Debug)]
pub struct Way {
    pub meta: StoredMeta,
    pub tags: TagSpan,
    pub nodes: Vec<NodeIdx>,
}

pub fn is_ring<T: PartialEq>(pts: &[T]) -> bool {
    pts.len() >= 4 && pts.first() == pts.last()
}

impl Way {
    pub fn is_closed(&self) -> bool {
        self.nodes.len() > 2 && self.nodes.first() == self.nodes.last()
    }

    pub fn is_ring(&self) -> bool {
        is_ring(&self.nodes)
    }

    pub fn ring(&self) -> &[NodeIdx] {
        if self.is_closed() { &self.nodes[..self.nodes.len() - 1] } else { &self.nodes }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    pub prim: Prim,
    pub role: Sym,
}

#[derive(Clone, Debug)]
pub struct Relation {
    pub meta: StoredMeta,
    pub tags: TagSpan,
    pub members: Vec<Member>,
}

pub type DownloadBounds = Vec<BBox>;

#[derive(Clone, Default)]
pub(crate) struct NodeWays {
    offsets: Vec<u32>,
    refs: Vec<WayIdx>,
    overlay: FxHashMap<u32, Vec<WayIdx>>,
}

impl NodeWays {
    pub(crate) fn build(n_nodes: usize, each: impl Fn(&mut dyn FnMut(NodeIdx, WayIdx))) -> Self {
        let mut offsets = vec![0u32; n_nodes + 1];
        each(&mut |n, _| offsets[n.0 as usize + 1] += 1);
        for i in 1..offsets.len() {
            offsets[i] += offsets[i - 1];
        }
        let mut refs = vec![WayIdx(0); offsets[n_nodes] as usize];
        let mut fill = offsets.clone();
        each(&mut |n, w| {
            let slot = &mut fill[n.0 as usize];
            refs[*slot as usize] = w;
            *slot += 1;
        });
        NodeWays { offsets, refs, overlay: FxHashMap::default() }
    }

    fn base(&self, n: NodeIdx) -> &[WayIdx] {
        let i = n.0 as usize;
        match (self.offsets.get(i), self.offsets.get(i + 1)) {
            (Some(&a), Some(&b)) => &self.refs[a as usize..b as usize],
            _ => &[],
        }
    }

    fn entry(&mut self, n: NodeIdx) -> &mut Vec<WayIdx> {
        if !self.overlay.contains_key(&n.0) {
            let base = self.base(n).to_vec();
            self.overlay.insert(n.0, base);
        }
        self.overlay.get_mut(&n.0).unwrap()
    }

    pub(crate) fn add(&mut self, n: NodeIdx, w: WayIdx) {
        self.entry(n).push(w);
    }

    pub(crate) fn remove(&mut self, n: NodeIdx, w: WayIdx) {
        let v = self.entry(n);
        if let Some(i) = v.iter().position(|&x| x == w) {
            v.swap_remove(i);
        }
    }

    pub(crate) fn get(&self, n: NodeIdx) -> impl Iterator<Item = WayIdx> + '_ {
        match self.overlay.get(&n.0) {
            Some(v) => v.as_slice(),
            None => self.base(n),
        }
        .iter()
        .copied()
    }

    pub(crate) fn heap_bytes(&self) -> usize {
        self.offsets.capacity() * 4 + self.refs.capacity() * 4 + self.overlay.len() * 64
    }

    pub(crate) fn overlay_len(&self) -> usize {
        self.overlay.len()
    }
}

#[derive(Clone, Default)]
pub(crate) struct IdIndex {
    sorted: u32,
    last: i64,
    extra: FxHashMap<i64, u32>,
}

impl IdIndex {
    fn insert(&mut self, id: i64, idx: u32) {
        if idx == self.sorted && (self.sorted == 0 || id > self.last) {
            self.sorted += 1;
            self.last = id;
        } else {
            self.extra.insert(id, idx);
        }
    }

    pub(crate) fn rekey(&mut self, old: i64, new: i64, idx: u32, id_at: impl Fn(u32) -> i64) {
        self.extra.remove(&old);
        if idx < self.sorted {
            let last = idx + 1 == self.sorted;
            if (idx == 0 || id_at(idx - 1) < new) && (last || new < id_at(idx + 1)) {
                if last {
                    self.last = new;
                }
                return;
            }
            self.extra.reserve((self.sorted - idx - 1) as usize);
            for i in idx + 1..self.sorted {
                self.extra.insert(id_at(i), i);
            }
            self.sorted = idx;
            if idx > 0 {
                self.last = id_at(idx - 1);
            }
        }
        self.extra.insert(new, idx);
    }

    fn truncate(&mut self, len: u32, ids: impl Iterator<Item = i64>) {
        for id in ids {
            self.extra.remove(&id);
        }
        self.sorted = self.sorted.min(len);
    }

    fn can_append(&self, id: i64, len: usize) -> bool {
        self.sorted as usize == len && (self.sorted == 0 || id > self.last) && !self.extra.contains_key(&id)
    }

    fn get(&self, id: i64, id_at: impl Fn(u32) -> i64) -> Option<u32> {
        let (mut lo, mut hi) = (0u32, self.sorted);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            match id_at(mid).cmp(&id) {
                std::cmp::Ordering::Less => lo = mid + 1,
                std::cmp::Ordering::Greater => hi = mid,
                std::cmp::Ordering::Equal => return Some(mid),
            }
        }
        self.extra.get(&id).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AllocMark {
    nodes: usize,
    ways: usize,
    relations: usize,
    next_id: i64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Generation(u64);

impl Generation {
    pub(crate) fn next() -> Generation {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Generation(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl Default for Generation {
    fn default() -> Generation {
        Generation::next()
    }
}

pub struct Trial {
    generation: Generation,
    changed: FxHashSet<Prim>,
}

#[derive(Default)]
pub struct DataSet {
    pub(crate) nodes: Vec<Node>,
    pub(crate) tag_store: Vec<(Sym, Sym)>,
    pub(crate) tag_garbage: usize,
    pub(crate) ways: Vec<Way>,
    pub(crate) relations: Vec<Relation>,
    pub(crate) node_ids: IdIndex,
    pub(crate) way_ids: IdIndex,
    pub(crate) rel_ids: IdIndex,
    pub(crate) strings: Interner,
    pub(crate) user_uids: FxHashMap<Sym, u32>,
    pub(crate) node_ways: NodeWays,
    pub(crate) rel_refs: FxHashMap<Prim, Vec<RelIdx>>,
    pub(crate) index: SpatialIndex,
    pub(crate) node_indexed: Vec<u64>,
    pub(crate) next_new_id: i64,
    pub bounds: DownloadBounds,
    pub server: Option<String>,
    pub upload_never: bool,
    pub(crate) changed: FxHashSet<Prim>,
    pub(crate) generation: Generation,
    pub(crate) outside_history: u64,
    pub(crate) changes_cache: std::sync::Mutex<Option<(u64, crate::Changes)>>,
    relation_boxes: std::sync::Mutex<Option<(u64, std::sync::Arc<Vec<BBox>>)>>,
    focus_cache: std::sync::Mutex<Option<FocusCache>>,
}

type FocusCache = (u64, std::sync::Arc<[OsmId]>, std::sync::Arc<FxHashSet<Prim>>);

#[derive(Clone, Copy, Debug)]
pub struct SegmentHit {
    pub way: WayIdx,
    pub i: usize,
    pub a: NodeIdx,
    pub b: NodeIdx,
    pub at: LatLon,
    pub dist: f64,
}

pub trait TagPair {
    fn kv(&self) -> (&str, &str);
}

impl<K: AsRef<str>, V: AsRef<str>> TagPair for (K, V) {
    fn kv(&self) -> (&str, &str) {
        (self.0.as_ref(), self.1.as_ref())
    }
}

impl<T: TagPair + ?Sized> TagPair for &T {
    fn kv(&self) -> (&str, &str) {
        (**self).kv()
    }
}

pub trait TagChange {
    fn change(&self) -> (&str, Option<&str>);
}

impl<K: AsRef<str>, V: AsRef<str>> TagChange for (K, Option<V>) {
    fn change(&self) -> (&str, Option<&str>) {
        (self.0.as_ref(), self.1.as_ref().map(|v| v.as_ref()))
    }
}

impl<T: TagChange + ?Sized> TagChange for &T {
    fn change(&self) -> (&str, Option<&str>) {
        (**self).change()
    }
}

impl DataSet {
    pub fn new() -> Self {
        DataSet {
            next_new_id: -1,
            ..Default::default()
        }
    }

    pub fn copy_for_writing(&self) -> DataSet {
        DataSet {
            nodes: self.nodes.clone(),
            tag_store: self.tag_store.clone(),
            tag_garbage: self.tag_garbage,
            ways: self.ways.clone(),
            relations: self.relations.clone(),
            strings: self.strings.clone(),
            user_uids: self.user_uids.clone(),
            next_new_id: self.next_new_id,
            bounds: self.bounds.clone(),
            server: self.server.clone(),
            generation: self.generation,
            ..Default::default()
        }
    }

    pub fn copy_for_reading(&self) -> DataSet {
        DataSet {
            nodes: self.nodes.clone(),
            tag_store: self.tag_store.clone(),
            tag_garbage: self.tag_garbage,
            ways: self.ways.clone(),
            relations: self.relations.clone(),
            node_ids: self.node_ids.clone(),
            way_ids: self.way_ids.clone(),
            rel_ids: self.rel_ids.clone(),
            strings: self.strings.clone(),
            user_uids: self.user_uids.clone(),
            node_ways: self.node_ways.clone(),
            rel_refs: self.rel_refs.clone(),
            index: self.index.clone(),
            node_indexed: self.node_indexed.clone(),
            next_new_id: self.next_new_id,
            bounds: self.bounds.clone(),
            server: self.server.clone(),
            upload_never: self.upload_never,
            changed: self.changed.clone(),
            generation: self.generation,
            outside_history: self.outside_history,
            changes_cache: Default::default(),
            relation_boxes: Default::default(),
            focus_cache: Default::default(),
        }
    }

    pub fn intern(&mut self, s: &str) -> Sym {
        self.strings.intern(s)
    }
    pub fn sym(&self, s: &str) -> Option<Sym> {
        self.strings.get(s)
    }
    pub fn str(&self, s: Sym) -> &str {
        self.strings.resolve(s)
    }
    pub fn make_tags(&mut self, kv: impl IntoIterator<Item = impl TagPair>) -> Tags {
        let mut v: Vec<(Sym, Sym)> = kv
            .into_iter()
            .map(|p| {
                let (k, v) = p.kv();
                (self.strings.intern(k), self.strings.intern(v))
            })
            .collect();
        v.sort_by(|a, b| self.strings.resolve(a.0).cmp(self.strings.resolve(b.0)));
        v.dedup_by_key(|p| p.0);
        v.into_boxed_slice()
    }

    pub fn set_uid(&mut self, user: Sym, uid: u32) {
        if user != Sym::EMPTY && uid != 0 {
            self.user_uids.insert(user, uid);
        }
    }

    pub fn uid(&self, user: Sym) -> Option<u32> {
        self.user_uids.get(&user).copied()
    }

    pub fn tags(&self, p: Prim) -> &[(Sym, Sym)] {
        &self.tag_store[self.span(p).range()]
    }

    fn span(&self, p: Prim) -> TagSpan {
        match p {
            Prim::Node(n) => self.nodes[n.0 as usize].tags,
            Prim::Way(w) => self.ways[w.0 as usize].tags,
            Prim::Relation(r) => self.relations[r.0 as usize].tags,
        }
    }

    pub(crate) fn store_tags(&mut self, t: &[(Sym, Sym)]) -> TagSpan {
        if t.is_empty() {
            return TagSpan::default();
        }
        let start = self.tag_store.len() as u32;
        self.tag_store.extend_from_slice(t);
        TagSpan { start, len: t.len() as u32 }
    }

    pub(crate) fn replace_tags(&mut self, p: Prim, t: &[(Sym, Sym)]) -> Tags {
        let old = self.span(p);
        let previous: Tags = self.tag_store[old.range()].into();
        let new = self.store_tags(t);
        match p {
            Prim::Node(n) => self.nodes[n.0 as usize].tags = new,
            Prim::Way(w) => self.ways[w.0 as usize].tags = new,
            Prim::Relation(r) => self.relations[r.0 as usize].tags = new,
        }
        self.tag_garbage += old.len();
        if self.tag_garbage > 4096 && self.tag_garbage * 2 > self.tag_store.len() {
            self.compact_tags();
        }
        previous
    }

    fn compact_tags(&mut self) {
        let mut store = Vec::with_capacity(self.tag_store.len() - self.tag_garbage);
        let mut keep = |span: &mut TagSpan| {
            if !span.is_empty() {
                let start = store.len() as u32;
                store.extend_from_slice(&self.tag_store[span.range()]);
                span.start = start;
            }
        };
        self.nodes.iter_mut().for_each(|n| keep(&mut n.tags));
        self.ways.iter_mut().for_each(|w| keep(&mut w.tags));
        self.relations.iter_mut().for_each(|r| keep(&mut r.tags));
        self.tag_store = store;
        self.tag_garbage = 0;
    }
    pub fn tag(&self, p: Prim, key: &str) -> Option<&str> {
        let k = self.strings.get(key)?;
        self.tags(p).iter().find(|(kk, _)| *kk == k).map(|(_, v)| self.str(*v))
    }
    pub fn layer(&self, p: Prim) -> Option<i32> {
        self.tag(p, "layer").and_then(|v| v.trim().parse().ok())
    }
    pub fn tag_pairs(&self, p: Prim) -> impl Iterator<Item = (&str, &str)> {
        self.tags(p).iter().map(|(k, v)| (self.str(*k), self.str(*v)))
    }

    pub fn prims(&self) -> impl Iterator<Item = Prim> + '_ {
        self.node_indices().map(Prim::Node).chain(self.way_indices().map(Prim::Way)).chain(self.relation_indices().map(Prim::Relation))
    }

    pub fn tag_vec(&self, p: Prim) -> Vec<(String, String)> {
        self.tag_pairs(p).map(|(k, v)| (k.to_string(), v.to_string())).collect()
    }

    pub fn value_counts(&self, key: &str) -> Vec<(String, usize)> {
        let Some(k) = self.sym(key) else { return Vec::new() };
        let mut counts: rustc_hash::FxHashMap<Sym, usize> = rustc_hash::FxHashMap::default();
        let mut add = |tags: &[(Sym, Sym)]| {
            for &(tk, tv) in tags.iter() {
                if tk == k {
                    *counts.entry(tv).or_default() += 1;
                }
            }
        };
        self.nodes.iter().filter(|n| !n.tags.is_empty() && n.meta.is_live()).for_each(|n| add(&self.tag_store[n.tags.range()]));
        self.ways.iter().filter(|w| w.meta.is_live()).for_each(|w| add(&self.tag_store[w.tags.range()]));
        self.relations.iter().filter(|r| r.meta.is_live()).for_each(|r| add(&self.tag_store[r.tags.range()]));
        let mut v: Vec<(String, usize)> = counts.into_iter().map(|(s, n)| (self.str(s).to_string(), n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v
    }

    pub fn key_counts(&self) -> Vec<(String, usize)> {
        let mut counts: rustc_hash::FxHashMap<Sym, usize> = rustc_hash::FxHashMap::default();
        let mut add = |tags: &[(Sym, Sym)]| {
            for &(tk, _) in tags.iter() {
                *counts.entry(tk).or_default() += 1;
            }
        };
        self.nodes.iter().filter(|n| !n.tags.is_empty() && n.meta.is_live()).for_each(|n| add(&self.tag_store[n.tags.range()]));
        self.ways.iter().filter(|w| w.meta.is_live()).for_each(|w| add(&self.tag_store[w.tags.range()]));
        self.relations.iter().filter(|r| r.meta.is_live()).for_each(|r| add(&self.tag_store[r.tags.range()]));
        let mut v: Vec<(String, usize)> = counts.into_iter().map(|(s, n)| (self.str(s).to_string(), n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v
    }

    pub fn node(&self, n: NodeIdx) -> &Node {
        &self.nodes[n.0 as usize]
    }
    pub fn way(&self, w: WayIdx) -> &Way {
        &self.ways[w.0 as usize]
    }
    pub fn relation(&self, r: RelIdx) -> &Relation {
        &self.relations[r.0 as usize]
    }
    pub fn coord(&self, n: NodeIdx) -> LatLon {
        self.nodes[n.0 as usize].coord
    }
    pub fn meta(&self, p: Prim) -> Meta {
        self.stored_meta(p).get()
    }
    fn stored_meta(&self, p: Prim) -> &StoredMeta {
        match p {
            Prim::Node(n) => &self.nodes[n.0 as usize].meta,
            Prim::Way(w) => &self.ways[w.0 as usize].meta,
            Prim::Relation(r) => &self.relations[r.0 as usize].meta,
        }
    }
    pub(crate) fn set_meta(&mut self, p: Prim, m: Meta) {
        let m = StoredMeta::from(m);
        match p {
            Prim::Node(n) => self.nodes[n.0 as usize].meta = m,
            Prim::Way(w) => self.ways[w.0 as usize].meta = m,
            Prim::Relation(r) => self.relations[r.0 as usize].meta = m,
        }
    }
    pub(crate) fn update_meta<R>(&mut self, p: Prim, f: impl FnOnce(&mut Meta) -> R) -> R {
        let mut m = self.meta(p);
        let r = f(&mut m);
        self.set_meta(p, m);
        r
    }
    pub fn is_live(&self, p: Prim) -> bool {
        self.stored_meta(p).is_live()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn way_count(&self) -> usize {
        self.ways.len()
    }
    pub fn relation_count(&self) -> usize {
        self.relations.len()
    }
    pub fn node_indices(&self) -> impl Iterator<Item = NodeIdx> {
        (0..self.nodes.len() as u32).map(NodeIdx)
    }
    pub fn way_indices(&self) -> impl Iterator<Item = WayIdx> {
        (0..self.ways.len() as u32).map(WayIdx)
    }
    pub fn relation_indices(&self) -> impl Iterator<Item = RelIdx> {
        (0..self.relations.len() as u32).map(RelIdx)
    }
    pub fn has_server_objects(&self) -> bool {
        self.nodes.iter().any(|n| n.meta.id > 0) || self.ways.iter().any(|w| w.meta.id > 0) || self.relations.iter().any(|r| r.meta.id > 0)
    }

    pub fn has_live(&self) -> bool {
        self.nodes.iter().any(|n| n.meta.is_live()) || self.ways.iter().any(|w| w.meta.is_live()) || self.relations.iter().any(|r| r.meta.is_live())
    }

    pub fn live_counts(&self) -> (usize, usize, usize) {
        (
            self.nodes.iter().filter(|n| n.meta.is_live()).count(),
            self.ways.iter().filter(|w| w.meta.is_live()).count(),
            self.relations.iter().filter(|r| r.meta.is_live()).count(),
        )
    }

    pub fn osm_id(&self, p: Prim) -> OsmId {
        let kind = match p {
            Prim::Node(_) => OsmType::Node,
            Prim::Way(_) => OsmType::Way,
            Prim::Relation(_) => OsmType::Relation,
        };
        OsmId { kind, id: self.meta(p).id }
    }
    pub fn name_or_ref(&self, p: Prim) -> Option<&str> {
        self.tag(p, "name").or_else(|| self.tag(p, "ref"))
    }
    pub fn label(&self, p: Prim) -> String {
        self.name_or_ref(p).map_or_else(|| self.osm_id(p).to_string(), str::to_string)
    }
    pub fn from_to(&self, r: RelIdx) -> Option<String> {
        let tag = |k: &str| self.tag(Prim::Relation(r), k).map(str::trim).filter(|v| !v.is_empty());
        Some(format!("{} → {}", tag("from")?, tag("to")?))
    }
    pub fn title(&self, p: Prim) -> Option<String> {
        let tag = |k: &str| self.tag(p, k).map(str::trim).filter(|v| !v.is_empty());
        let called = match p {
            Prim::Relation(r) => tag("name").map(str::to_string).or_else(|| self.from_to(r)),
            _ => tag("name").map(str::to_string),
        };
        match (tag("ref"), called) {
            (Some(r), Some(n)) if !matches!(p, Prim::Way(_)) && !crate::text::says(&n, r) => Some(format!("{r} · {n}")),
            (_, Some(n)) => Some(n),
            (r, None) => r.map(str::to_string),
        }
    }
    pub fn id_strings(&self, prims: impl IntoIterator<Item = Prim>) -> Vec<String> {
        prims.into_iter().map(|p| self.osm_id(p).to_string()).collect()
    }
    pub fn find(&self, id: OsmId) -> Option<Prim> {
        match id.kind {
            OsmType::Node => self.find_node(id.id).map(Prim::Node),
            OsmType::Way => self.find_way(id.id).map(Prim::Way),
            OsmType::Relation => self.find_relation(id.id).map(Prim::Relation),
        }
    }

    pub fn find_live(&self, id: OsmId) -> Option<Prim> {
        self.find(id).filter(|&p| self.is_live(p))
    }

    pub fn find_node(&self, id: i64) -> Option<NodeIdx> {
        self.node_ids.get(id, |i| self.nodes[i as usize].meta.id).map(NodeIdx)
    }
    pub fn find_way(&self, id: i64) -> Option<WayIdx> {
        self.way_ids.get(id, |i| self.ways[i as usize].meta.id).map(WayIdx)
    }
    pub fn find_relation(&self, id: i64) -> Option<RelIdx> {
        self.rel_ids.get(id, |i| self.relations[i as usize].meta.id).map(RelIdx)
    }

    pub fn ways_of(&self, n: NodeIdx) -> impl Iterator<Item = WayIdx> + '_ {
        self.node_ways.get(n)
    }
    pub fn parent_ways(&self, n: NodeIdx) -> Vec<WayIdx> {
        let mut v: Vec<WayIdx> = self.node_ways.get(n).collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    pub fn relations_of(&self, p: Prim) -> &[RelIdx] {
        self.rel_refs.get(&p).map_or(&[], |v| v.as_slice())
    }
    pub fn is_standalone(&self, n: NodeIdx) -> bool {
        self.node_ways.get(n).next().is_none()
    }

    pub fn way_bbox(&self, w: WayIdx) -> Option<BBox> {
        self.index.way_bbox(w)
    }

    pub(crate) fn focus_set(&self, only: &std::sync::Arc<[OsmId]>, make: impl FnOnce() -> FxHashSet<Prim>) -> std::sync::Arc<FxHashSet<Prim>> {
        let mut cache = self.focus_cache.lock().unwrap_or_else(|e| e.into_inner());
        match cache.as_ref() {
            Some((g, list, set)) if *g == self.generation() && std::sync::Arc::ptr_eq(list, only) => set.clone(),
            _ => {
                let set = std::sync::Arc::new(make());
                *cache = Some((self.generation(), only.clone(), set.clone()));
                set
            }
        }
    }

    pub fn relations_around(&self, b: &BBox) -> Vec<RelIdx> {
        let boxes = {
            let mut cache = self.relation_boxes.lock().unwrap_or_else(|e| e.into_inner());
            match cache.as_ref() {
                Some((g, boxes)) if *g == self.generation() => boxes.clone(),
                _ => {
                    let boxes = std::sync::Arc::new(self.relation_indices().map(|r| self.member_ways_box(r)).collect::<Vec<_>>());
                    *cache = Some((self.generation(), boxes.clone()));
                    boxes
                }
            }
        };
        boxes
            .iter()
            .enumerate()
            .filter(|(_, rb)| !rb.is_empty() && rb.intersects(b))
            .map(|(i, _)| RelIdx(i as u32))
            .filter(|&r| self.is_live(Prim::Relation(r)))
            .collect()
    }

    fn member_ways_box(&self, r: RelIdx) -> BBox {
        let mut b = BBox::EMPTY;
        for m in &self.relation(r).members {
            if let Prim::Way(w) = m.prim
                && let Some(wb) = self.way_bbox(w).filter(|_| self.is_live(m.prim))
            {
                b.union(&wb);
            }
        }
        b
    }

    pub fn bbox_of(&self, prims: &[Prim]) -> BBox {
        self.bbox_with(prims, false)
    }

    pub fn place_of(&self, p: Prim) -> Option<LatLon> {
        match p {
            Prim::Node(n) => self.is_placed(n).then(|| self.coord(n)),
            _ => Some(self.bbox_of(&[p])).filter(|b| !b.is_empty()).map(|b| b.center()),
        }
    }

    pub fn bbox_of_any(&self, prims: &[Prim]) -> BBox {
        self.bbox_with(prims, true)
    }

    fn bbox_with(&self, prims: &[Prim], deleted: bool) -> BBox {
        fn add(ds: &DataSet, p: Prim, depth: u8, deleted: bool, b: &mut BBox) {
            let m = ds.stored_meta(p);
            if m.is_incomplete() || (!deleted && !m.is_live()) {
                return;
            }
            match p {
                Prim::Node(n) => b.extend(ds.coord(n)),
                Prim::Way(w) => {
                    for &n in &ds.way(w).nodes {
                        add(ds, Prim::Node(n), depth, deleted, b);
                    }
                }
                Prim::Relation(r) if depth > 0 => {
                    for m in &ds.relation(r).members {
                        add(ds, m.prim, depth - 1, deleted, b);
                    }
                }
                Prim::Relation(_) => {}
            }
        }
        let mut b = BBox::EMPTY;
        for &p in prims {
            add(self, p, 3, deleted, &mut b);
        }
        b
    }

    pub fn nodes_in(&self, b: &BBox) -> Vec<NodeIdx> {
        let mut v = self.points_in(b);
        for w in self.ways_in(b) {
            for &n in &self.ways[w.0 as usize].nodes {
                if !self.node_in_index(n) && self.nodes[n.0 as usize].meta.is_live() && b.contains(self.coord(n)) {
                    v.push(n);
                }
            }
        }
        v.sort_unstable();
        v.dedup();
        v
    }

    pub fn points_in(&self, b: &BBox) -> Vec<NodeIdx> {
        let mut v = Vec::new();
        self.index.nodes_near(b, &mut v);
        v.retain(|&n| b.contains(self.coord(n)));
        v
    }

    pub(crate) fn node_in_index(&self, n: NodeIdx) -> bool {
        let i = n.0 as usize;
        self.node_indexed.get(i / 64).is_some_and(|w| w >> (i % 64) & 1 == 1)
    }

    pub(crate) fn set_node_in_index(&mut self, n: NodeIdx, on: bool) {
        let i = n.0 as usize;
        if self.node_indexed.len() <= i / 64 {
            self.node_indexed.resize(i / 64 + 1, 0);
        }
        if on {
            self.node_indexed[i / 64] |= 1 << (i % 64);
        } else {
            self.node_indexed[i / 64] &= !(1 << (i % 64));
        }
    }

    fn wants_index(&self, n: NodeIdx) -> bool {
        let node = &self.nodes[n.0 as usize];
        node.meta.is_live() && (!node.tags.is_empty() || self.is_standalone(n))
    }

    pub(crate) fn sync_node_index(&mut self, n: NodeIdx) {
        let (want, have) = (self.wants_index(n), self.node_in_index(n));
        if want != have {
            let c = self.coord(n);
            if want {
                self.index.insert_node(n, c);
            } else {
                self.index.remove_node(n, c);
            }
            self.set_node_in_index(n, want);
        }
    }
    pub fn in_polygon(&self, ring: &[crate::LatLon]) -> Vec<Prim> {
        let mut b = BBox::EMPTY;
        ring.iter().for_each(|&p| b.extend(p));
        if ring.len() < 3 {
            return Vec::new();
        }
        self.inside(&b, |p| crate::geo::ring_contains(ring, p))
    }

    pub fn in_box(&self, b: &BBox) -> Vec<Prim> {
        self.inside(b, |p| b.contains(p))
    }

    fn inside(&self, b: &BBox, inside: impl Fn(crate::LatLon) -> bool) -> Vec<Prim> {
        if b.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<Prim> = self.ways_in(b).into_iter().filter(|&w| self.way(w).nodes.iter().all(|&n| inside(self.coord(n)))).map(Prim::Way).collect();
        out.extend(self.points_in(b).into_iter().filter(|&n| inside(self.coord(n))).map(Prim::Node));
        out
    }

    pub fn nodes_near_count(&self, b: &BBox) -> usize {
        self.index.nodes_near_count(b)
    }

    pub fn ways_in(&self, b: &BBox) -> Vec<WayIdx> {
        let mut v = Vec::new();
        self.index.ways_in(b, &mut v);
        v
    }

    pub fn nearest_segment(&self, p: LatLon, r: f64, keep: impl Fn(WayIdx) -> bool) -> Option<SegmentHit> {
        let flat = crate::geodesy::Flat::new(p);
        let mut best: Option<SegmentHit> = None;
        for w in self.ways_in(&crate::geodesy::Flat::bbox_around(p, r)) {
            if !self.is_live(Prim::Way(w)) || !keep(w) {
                continue;
            }
            for (i, s) in self.way(w).nodes.windows(2).enumerate() {
                let (_, q) = crate::plane::closest_on_segment([0.0; 2], flat.to_xy(self.coord(s[0])), flat.to_xy(self.coord(s[1])));
                let dist = q[0].hypot(q[1]);
                if dist <= r && best.as_ref().is_none_or(|b| dist < b.dist) {
                    best = Some(SegmentHit { way: w, i, a: s[0], b: s[1], at: flat.to_map(q), dist });
                }
            }
        }
        best
    }

    pub fn node_free(&self, n: NodeIdx, owned: impl Fn(WayIdx) -> bool) -> bool {
        self.node(n).tags.is_empty() && self.relations_of(Prim::Node(n)).is_empty() && self.ways_of(n).all(owned)
    }

    pub fn members_deep(&self, r: RelIdx) -> Vec<Prim> {
        let mut seen = rustc_hash::FxHashSet::from_iter([Prim::Relation(r)]);
        let mut out: Vec<Prim> = Vec::new();
        let mut todo = vec![r];
        while let Some(q) = todo.pop() {
            for m in &self.relation(q).members {
                if !seen.insert(m.prim) {
                    continue;
                }
                out.push(m.prim);
                if let Prim::Relation(sub) = m.prim
                    && self.is_live(m.prim)
                {
                    todo.push(sub);
                }
            }
        }
        out
    }

    pub fn way_members(&self, r: RelIdx, role: &str) -> Vec<WayIdx> {
        self.relation(r).members.iter().filter(|m| self.str(m.role) == role && self.is_live(m.prim)).filter_map(|m| m.prim.way()).collect()
    }

    pub fn is_placed(&self, n: NodeIdx) -> bool {
        !self.node(n).meta.is_incomplete()
    }

    pub fn placed(&self, nodes: &[NodeIdx]) -> Vec<LatLon> {
        nodes.iter().filter(|&&n| self.is_placed(n)).map(|&n| self.coord(n)).collect()
    }

    pub fn point_of(&self, p: Prim) -> Option<LatLon> {
        match p {
            Prim::Node(n) => Some(self.coord(n)),
            Prim::Way(w) if !self.way(w).is_closed() => self.way(w).nodes.get(self.way(w).nodes.len() / 2).map(|&n| self.coord(n)),
            Prim::Way(w) => self.mean_of(self.way(w).ring()),
            Prim::Relation(_) => crate::geo::mean(self.points_of(p)),
        }
    }

    pub fn points_of(&self, p: Prim) -> Vec<LatLon> {
        match p {
            Prim::Node(n) => self.placed(&[n]),
            Prim::Way(w) => self.placed(&self.way(w).nodes),
            Prim::Relation(r) => self.relation(r).members.iter().filter(|m| self.is_live(m.prim) && !matches!(m.prim, Prim::Relation(_))).flat_map(|m| self.points_of(m.prim)).collect(),
        }
    }

    pub fn segments_of(&self, p: Prim) -> Vec<(LatLon, LatLon)> {
        match p {
            Prim::Way(w) => self.way(w).nodes.windows(2).filter(|s| self.is_placed(s[0]) && self.is_placed(s[1])).map(|s| (self.coord(s[0]), self.coord(s[1]))).collect(),
            Prim::Relation(r) => self.relation(r).members.iter().filter(|m| self.is_live(m.prim) && !matches!(m.prim, Prim::Relation(_))).flat_map(|m| self.segments_of(m.prim)).collect(),
            Prim::Node(_) => self.points_of(p).into_iter().map(|q| (q, q)).collect(),
        }
    }

    pub fn projected(&self, nodes: &[NodeIdx]) -> Vec<[f64; 2]> {
        nodes.iter().map(|&n| self.coord(n).project().xy()).collect()
    }

    pub fn mean_of(&self, nodes: &[NodeIdx]) -> Option<LatLon> {
        crate::geo::mean(self.placed(nodes))
    }

    pub fn first_point(&self, p: Prim) -> Option<LatLon> {
        match p {
            Prim::Node(n) => Some(self.coord(n)),
            Prim::Way(w) => self.way(w).nodes.first().map(|&n| self.coord(n)),
            Prim::Relation(r) => self.relation(r).members.iter().filter(|m| self.is_live(m.prim) && !matches!(m.prim, Prim::Relation(_))).find_map(|m| self.first_point(m.prim)),
        }
    }

    pub fn data_bbox(&self) -> BBox {
        let mut b = BBox::EMPTY;
        for n in &self.nodes {
            if n.meta.is_live() {
                b.extend(n.coord);
            }
        }
        b
    }

    pub fn focus_bbox(&self) -> BBox {
        let step = (self.nodes.len() / 200_000).max(1);
        let mut lats = Vec::new();
        let mut lons = Vec::new();
        for n in self.nodes.iter().step_by(step) {
            if n.meta.is_live() {
                lats.push(n.coord.lat);
                lons.push(n.coord.lon);
            }
        }
        if lats.len() < 20 {
            return self.data_bbox();
        }
        lats.sort_unstable();
        lons.sort_unstable();
        let (lo, hi) = (lats.len() / 50, lats.len() - 1 - lats.len() / 50);
        let pad = |v: &[i32]| (v[hi] as i64 - v[lo] as i64) / 10;
        let (pad_lat, pad_lon) = (pad(&lats), pad(&lons));
        let clamp = |x: i64| x.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
        BBox {
            min: LatLon { lat: clamp(lats[lo] as i64 - pad_lat), lon: clamp(lons[lo] as i64 - pad_lon) },
            max: LatLon { lat: clamp(lats[hi] as i64 + pad_lat), lon: clamp(lons[hi] as i64 + pad_lon) },
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.0
    }

    pub fn outside_history(&self) -> u64 {
        self.outside_history
    }

    pub fn trial_start(&self) -> Trial {
        Trial { generation: self.generation, changed: self.changed.clone() }
    }

    pub fn trial_end(&mut self, t: Trial) {
        self.generation = t.generation;
        self.changed = t.changed;
        *self.changes_cache.get_mut().unwrap_or_else(|e| e.into_inner()) = None;
        *self.relation_boxes.get_mut().unwrap_or_else(|e| e.into_inner()) = None;
        *self.focus_cache.get_mut().unwrap_or_else(|e| e.into_inner()) = None;
    }
    pub fn take_changes(&mut self) -> FxHashSet<Prim> {
        std::mem::take(&mut self.changed)
    }

    pub fn has_changes_to_upload(&self) -> bool {
        self.with_changes(|c| !c.is_empty())
    }

    pub fn load_node_ref(&mut self, id: i64) -> NodeIdx {
        if let Some(n) = self.find_node(id) {
            return n;
        }
        let n = NodeIdx(self.nodes.len() as u32);
        self.nodes.push(Node {
            meta: Meta { id, flags: flags::INCOMPLETE, ..Default::default() }.into(),
            tags: TagSpan::default(),
            coord: LatLon::default(),
        });
        self.node_ids.insert(id, n.0);
        self.note_loaded_id(id);
        n
    }
    pub fn load_way_ref(&mut self, id: i64) -> WayIdx {
        if let Some(w) = self.find_way(id) {
            return w;
        }
        let w = WayIdx(self.ways.len() as u32);
        self.ways.push(Way {
            meta: Meta { id, flags: flags::INCOMPLETE, ..Default::default() }.into(),
            tags: TagSpan::default(),
            nodes: Vec::new(),
        });
        self.way_ids.insert(id, w.0);
        self.note_loaded_id(id);
        w
    }
    pub fn load_relation_ref(&mut self, id: i64) -> RelIdx {
        if let Some(r) = self.find_relation(id) {
            return r;
        }
        let r = RelIdx(self.relations.len() as u32);
        self.relations.push(Relation {
            meta: Meta { id, flags: flags::INCOMPLETE, ..Default::default() }.into(),
            tags: TagSpan::default(),
            members: Vec::new(),
        });
        self.rel_ids.insert(id, r.0);
        self.note_loaded_id(id);
        r
    }
    pub fn load_node(&mut self, meta: Meta, tags: Tags, coord: LatLon) -> NodeIdx {
        let tags = self.store_tags(&tags);
        if self.node_ids.can_append(meta.id, self.nodes.len()) {
            let n = NodeIdx(self.nodes.len() as u32);
            self.nodes.push(Node { meta: meta.into(), tags, coord });
            self.node_ids.insert(meta.id, n.0);
            self.note_loaded_id(meta.id);
            return n;
        }
        let n = self.load_node_ref(meta.id);
        self.nodes[n.0 as usize] = Node { meta: meta.into(), tags, coord };
        self.note_loaded_id(meta.id);
        n
    }
    pub fn load_way(&mut self, meta: Meta, tags: Tags, nodes: Vec<NodeIdx>) -> WayIdx {
        let tags = self.store_tags(&tags);
        if self.way_ids.can_append(meta.id, self.ways.len()) {
            let w = WayIdx(self.ways.len() as u32);
            self.ways.push(Way { meta: meta.into(), tags, nodes });
            self.way_ids.insert(meta.id, w.0);
            self.note_loaded_id(meta.id);
            return w;
        }
        let w = self.load_way_ref(meta.id);
        self.ways[w.0 as usize] = Way { meta: meta.into(), tags, nodes };
        self.note_loaded_id(meta.id);
        w
    }
    pub fn load_relation(&mut self, meta: Meta, tags: Tags, members: Vec<Member>) -> RelIdx {
        let tags = self.store_tags(&tags);
        let r = self.load_relation_ref(meta.id);
        self.relations[r.0 as usize] = Relation { meta: meta.into(), tags, members };
        self.note_loaded_id(meta.id);
        r
    }
    fn note_loaded_id(&mut self, id: i64) {
        if id <= self.next_new_id {
            self.next_new_id = id - 1;
        }
    }

    pub fn memory_report(&self) -> Vec<(&'static str, usize)> {
        use std::mem::size_of;
        let mut v = vec![
            ("nodes", self.nodes.len() * size_of::<Node>()),
            ("tags (one store)", self.tag_store.capacity() * size_of::<(Sym, Sym)>()),
            ("ways", self.ways.len() * size_of::<Way>()),
            ("way node lists", self.ways.iter().map(|w| w.nodes.capacity() * 4).sum()),
            ("relations", self.relations.capacity() * size_of::<Relation>()
                + self.relations.iter().map(|r| r.members.capacity() * size_of::<Member>()).sum::<usize>()),
            ("strings", self.strings.heap_bytes()),
            ("node referrers", self.node_ways.heap_bytes()),
            ("spatial index", self.index.heap_bytes()),
            ("id index (out of order)", (self.node_ids.extra.capacity() + self.way_ids.extra.capacity() + self.rel_ids.extra.capacity()) * 13),
        ];
        v.sort_by_key(|a| std::cmp::Reverse(a.1));
        v
    }

    pub fn reserve(&mut self, nodes: usize, ways: usize, relations: usize) -> bool {
        self.nodes.try_reserve(nodes).is_ok() & self.ways.try_reserve(ways).is_ok() & self.relations.try_reserve(relations).is_ok()
    }

    pub fn finish_load(&mut self) {
        let t = std::time::Instant::now();
        let timing = std::env::var_os("MAPACHE_TIMING").is_some();
        self.build_node_ways();
        if timing { eprintln!("  referrers {:?}", t.elapsed()); }
        self.rel_refs.clear();
        self.index.clear();
        self.node_indexed = vec![0; self.nodes.len().div_ceil(64)];
        for i in 0..self.nodes.len() {
            let n = NodeIdx(i as u32);
            if self.wants_index(n) {
                self.index.insert_node(n, self.nodes[i].coord);
                self.set_node_in_index(n, true);
            }
        }
        if timing { eprintln!("  node index {:?}", t.elapsed()); }
        for i in 0..self.ways.len() {
            let w = WayIdx(i as u32);
            if self.ways[i].meta.is_live() {
                let b = self.compute_way_bbox(w);
                self.index.set_way(w, Some(b));
            }
        }
        for i in 0..self.relations.len() {
            if self.relations[i].meta.is_live() {
                for m in self.relations[i].members.clone() {
                    self.rel_refs.entry(m.prim).or_default().push(RelIdx(i as u32));
                }
            }
        }
        self.changed.clear();
        self.generation = Generation::next();
    }

    pub(crate) fn build_node_ways(&mut self) {
        let ways = &self.ways;
        self.node_ways = NodeWays::build(self.nodes.len(), |emit| {
            for (i, w) in ways.iter().enumerate() {
                if w.meta.is_live() {
                    for &n in &w.nodes {
                        emit(n, WayIdx(i as u32));
                    }
                }
            }
        });
    }

    pub(crate) fn compute_way_bbox(&self, w: WayIdx) -> BBox {
        let mut b = BBox::EMPTY;
        for &n in &self.ways[w.0 as usize].nodes {
            let node = &self.nodes[n.0 as usize];
            if node.meta.is_live() {
                b.extend(node.coord);
            }
        }
        b
    }

    fn new_meta(&mut self) -> Meta {
        let id = self.next_new_id;
        self.next_new_id -= 1;
        Meta {
            id,
            flags: flags::DELETED | flags::MODIFIED,
            ..Default::default()
        }
    }
    pub fn alloc_node(&mut self, coord: LatLon) -> NodeIdx {
        let meta = self.new_meta();
        let n = NodeIdx(self.nodes.len() as u32);
        self.nodes.push(Node { meta: meta.into(), tags: TagSpan::default(), coord });
        self.node_ids.insert(meta.id, n.0);
        n
    }
    pub fn alloc_way(&mut self) -> WayIdx {
        let meta = self.new_meta();
        let w = WayIdx(self.ways.len() as u32);
        self.ways.push(Way { meta: meta.into(), tags: TagSpan::default(), nodes: Vec::new() });
        self.way_ids.insert(meta.id, w.0);
        w
    }
    pub fn alloc_mark(&self) -> AllocMark {
        AllocMark { nodes: self.nodes.len(), ways: self.ways.len(), relations: self.relations.len(), next_id: self.next_new_id }
    }

    pub fn forget_allocs(&mut self, from: &AllocMark, to: &AllocMark) -> bool {
        if self.alloc_mark() != *to {
            return false;
        }
        let made = |m: &StoredMeta| m.get().flags & flags::DELETED == 0;
        if self.nodes[from.nodes..].iter().any(|n| made(&n.meta)) || self.ways[from.ways..].iter().any(|w| made(&w.meta)) || self.relations[from.relations..].iter().any(|r| made(&r.meta)) {
            return false;
        }
        let ids = |v: Vec<i64>| v.into_iter();
        let node_ids: Vec<i64> = self.nodes[from.nodes..].iter().map(|n| n.meta.get().id).collect();
        let way_ids: Vec<i64> = self.ways[from.ways..].iter().map(|w| w.meta.get().id).collect();
        let rel_ids: Vec<i64> = self.relations[from.relations..].iter().map(|r| r.meta.get().id).collect();
        self.node_ids.truncate(from.nodes as u32, ids(node_ids));
        self.way_ids.truncate(from.ways as u32, ids(way_ids));
        self.rel_ids.truncate(from.relations as u32, ids(rel_ids));
        self.nodes.truncate(from.nodes);
        self.ways.truncate(from.ways);
        self.relations.truncate(from.relations);
        self.next_new_id = from.next_id;
        true
    }

    pub fn alloc_relation(&mut self) -> RelIdx {
        let meta = self.new_meta();
        let r = RelIdx(self.relations.len() as u32);
        self.relations.push(Relation { meta: meta.into(), tags: TagSpan::default(), members: Vec::new() });
        self.rel_ids.insert(meta.id, r.0);
        r
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn object_lists_as_people_paste_them() {
        let (ids, bad) = super::OsmId::parse_list("n1, W2;r3 node4\nway/5 relation 6 https://www.openstreetmap.org/way/7/history https://osm.org/node/8#map=19/1/2 w2 12 x9 n-3");
        let ids: Vec<String> = ids.iter().map(ToString::to_string).collect();
        assert_eq!(ids, ["n1", "w2", "r3", "n4", "w5", "r6", "w7", "n8"], "each once, in order");
        assert_eq!(bad, ["12", "x9", "n-3"], "a number alone, another letter, a new object");
        assert_eq!(super::OsmId::parse_list("  "), (vec![], vec![]));
    }

    use super::*;

    #[test]
    fn two_data_sets_never_share_a_generation() {
        let load = || {
            let mut ds = DataSet::new();
            ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
            ds
        };
        let (mut a, mut b) = (load(), load());
        assert_ne!(a.generation(), b.generation(), "new");
        a.finish_load();
        b.finish_load();
        assert_ne!(a.generation(), b.generation(), "loaded alike");
        let t = a.trial_start();
        let g = a.generation();
        a.finish_load();
        assert_ne!(a.generation(), g);
        a.trial_end(t);
        assert_eq!(a.generation(), g, "a trial puts it back");
    }

    #[test]
    fn shapes_leave_out_nodes_not_downloaded() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let a = ds.load_node(m(1), Default::default(), LatLon::from_degrees(10.0, 10.0));
        let b = ds.load_node(m(2), Default::default(), LatLon::from_degrees(12.0, 12.0));
        let gone = ds.load_node_ref(3);
        let w = ds.load_way(m(4), Default::default(), vec![a, gone, b, a]);
        ds.finish_load();
        let p = Prim::Way(w);
        assert_eq!(ds.points_of(p).len(), 3);
        assert!(ds.segments_of(p).iter().all(|(x, y)| x.lat() >= 10.0 && y.lat() >= 10.0));
        assert_eq!(ds.segments_of(p).len(), 1);
        assert_eq!(ds.mean_of(&[a, gone, b]), Some(LatLon::from_degrees(11.0, 11.0)));
    }

    #[test]
    fn boxes_skip_nodes_not_downloaded_and_deleted_on_request() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let a = ds.load_node(m(1), Default::default(), LatLon::from_degrees(10.0, 10.0));
        let b = ds.load_node(m(2), Default::default(), LatLon::from_degrees(11.0, 11.0));
        let gone = ds.load_node_ref(3);
        let w = ds.load_way(m(10), Default::default(), vec![a, gone, b]);
        ds.finish_load();
        let wb = ds.bbox_of(&[Prim::Way(w)]);
        assert!((wb.min.lat() - 10.0).abs() < 1e-9 && (wb.max.lat() - 11.0).abs() < 1e-9, "not stretched to 0°, 0°: {wb:?}");
        let del = ds.delete_edit(Prim::Node(b));
        ds.apply_all(vec![del]);
        assert!(ds.bbox_of(&[Prim::Node(b)]).is_empty());
        assert!(ds.bbox_of_any(&[Prim::Node(b)]).contains(LatLon::from_degrees(11.0, 11.0)), "where the deleted node was");
    }

    #[test]
    fn an_object_as_one_point() {
        let mut b = crate::testkit::Builder::new();
        let [a, c, d, e] = [(0.0, 0.0), (0.0, 2.0), (2.0, 2.0), (2.0, 0.0)].map(|(la, lo)| b.point(la, lo));
        let open = b.way(&[a, c, d], &[]);
        let square = b.way(&[a, c, d, e, a], &[]);
        let r = b.rel(&[(Prim::Way(square), "outer")], &[]);
        let ds = b.done();
        let ll = |p: Option<LatLon>| p.map(|q| ((q.lat() * 1e6).round() / 1e6, (q.lon() * 1e6).round() / 1e6));
        assert_eq!(ll(ds.point_of(Prim::Way(open))), Some((0.0, 2.0)), "an open way's middle node");
        assert_eq!(ll(ds.point_of(Prim::Way(square))), Some((1.0, 1.0)), "a closed way's average, its first node once");
        assert_eq!(ll(ds.first_point(Prim::Relation(r))), Some((0.0, 0.0)));
        assert!(ds.point_of(Prim::Relation(r)).is_some());
    }

    #[test]
    fn ids_renumbered_by_an_upload_are_all_found() {
        let mut ds = DataSet::new();
        let ids = [-3, -2, -1, 5, 6, 7, 8];
        let nodes: Vec<NodeIdx> = ids
            .iter()
            .map(|&id| ds.load_node(Meta { id, version: (id > 0) as u32, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0)))
            .collect();
        ds.finish_load();
        ds.apply_upload(&[-3, -2, -1].map(|old| crate::UploadResult { kind: OsmType::Node, old_id: old, new_id: Some(1000 - old), new_version: Some(1), changeset: 0 }), "");
        let now = [1003, 1002, 1001, 5, 6, 7, 8];
        for (n, id) in nodes.iter().zip(now) {
            assert_eq!(ds.find_node(id), Some(*n), "node {id}");
        }
        for old in [-3, -2, -1] {
            assert_eq!(ds.find_node(old), None);
        }
        let mut ds = DataSet::new();
        let nodes: Vec<NodeIdx> = [1, 2, 3].iter().map(|&id| ds.load_node(Meta { id, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0))).collect();
        ds.finish_load();
        ds.apply_upload(&[crate::UploadResult { kind: OsmType::Node, old_id: 3, new_id: Some(30), new_version: Some(2), changeset: 0 }], "");
        assert!(ds.node_ids.extra.is_empty());
        assert_eq!(ds.find_node(30), Some(nodes[2]));
        let added = ds.load_node(Meta { id: 20, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0));
        assert_eq!(ds.find_node(20), Some(added), "not appended to the prefix past 30");
    }

    #[test]
    fn ids_parse_and_text_isnt_one() {
        assert_eq!("w12".parse::<OsmId>(), Ok(OsmId { kind: OsmType::Way, id: 12 }));
        assert_eq!("n-3".parse::<OsmId>().map(|i| i.id), Ok(-3));
        for s in ["", "Ávila", "ñandú", "é1", "🦝", "n", "x12"] {
            assert!(s.parse::<OsmId>().is_err(), "{s}");
        }
    }

    #[test]
    fn reserving_more_than_there_is_is_not_an_abort() {
        let mut ds = DataSet::new();
        assert!(ds.reserve(10, 10, 10));
        assert!(!ds.reserve(usize::MAX / 64, 0, 0));
        assert!(ds.nodes.capacity() >= 10);
    }

    #[test]
    fn versions_past_24_bits_are_kept_at_the_highest() {
        let m = Meta { id: 1, version: u32::MAX, flags: flags::MODIFIED, ..Default::default() };
        let s = StoredMeta::from(m);
        assert_eq!(s.version(), Meta::MAX_VERSION);
        assert!(s.is_modified(), "the flags are untouched");
        assert_eq!(StoredMeta::from(Meta { version: Meta::MAX_VERSION, ..m }).version(), Meta::MAX_VERSION);
    }

    #[test]
    fn focus_bbox_spans_the_antimeridian_without_overflow() {
        let mut ds = DataSet::new();
        for i in 0..100 {
            let lon = -179.9 + 359.8 * i as f64 / 99.0;
            ds.load_node(Meta { id: i + 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, lon));
        }
        ds.finish_load();
        let b = ds.focus_bbox();
        assert!(b.min.lon < LatLon::from_degrees(0.0, -170.0).lon && b.max.lon > LatLon::from_degrees(0.0, 170.0).lon, "{b:?}");
        assert!(b.min.lon <= b.max.lon);
    }

    #[test]
    fn a_preview_s_allocations_are_forgotten_unless_used() {
        let mut ds = DataSet::new();
        let kept = ds.alloc_node(LatLon::from_degrees(0.0, 0.0));
        let from = ds.alloc_mark();
        let n = ds.alloc_node(LatLon::from_degrees(1.0, 1.0));
        let w = ds.alloc_way();
        let to = ds.alloc_mark();
        let id = ds.meta(Prim::Node(n)).id;
        assert!(ds.forget_allocs(&from, &to));
        assert_eq!(ds.alloc_mark(), from);
        assert!(ds.find_node(id).is_none());
        let _ = (kept, w);
        let again = ds.alloc_node(LatLon::from_degrees(2.0, 2.0));
        assert_eq!(ds.meta(Prim::Node(again)).id, id);
        assert_eq!(ds.find_node(id), Some(again));
        let to = ds.alloc_mark();
        let e = ds.create_edit(Prim::Node(again));
        ds.apply_all(vec![e]);
        assert!(!ds.forget_allocs(&from, &to));
        let from = ds.alloc_mark();
        ds.alloc_node(LatLon::from_degrees(3.0, 3.0));
        let to = ds.alloc_mark();
        ds.alloc_node(LatLon::from_degrees(4.0, 4.0));
        assert!(!ds.forget_allocs(&from, &to));
    }

    #[test]
    fn tag_store_survives_many_edits_and_compaction() {
        use crate::edit::Edit;
        use crate::history::History;
        use crate::Command;
        let mut ds = DataSet::new();
        let t = ds.make_tags([("amenity", "bench")]);
        let nodes: Vec<NodeIdx> = (0..100).map(|i| ds.load_node(Meta { id: i + 1, ..Default::default() }, t.clone(), LatLon::default())).collect();
        ds.finish_load();
        let mut h = History::default();
        for round in 0..20 {
            let mut cmd = Command::new("rename");
            for &n in &nodes {
                let name = format!("bench {round}");
                let new = ds.tags_with(Prim::Node(n), [("name", Some(name.as_str()))]);
                cmd.push(Edit::Tags { prim: Prim::Node(n), tags: new });
            }
            h.commit(&mut ds, cmd);
        }
        assert!(ds.tag_garbage * 2 <= ds.tag_store.len().max(4096 * 2), "compacted along the way");
        assert_eq!(ds.tag(Prim::Node(nodes[42]), "name"), Some("bench 19"));
        assert_eq!(ds.tag(Prim::Node(nodes[42]), "amenity"), Some("bench"));
        for _ in 0..20 {
            h.undo(&mut ds);
        }
        assert!(nodes.iter().all(|&n| ds.tag(Prim::Node(n), "name").is_none() && ds.tag(Prim::Node(n), "amenity") == Some("bench")));
        for _ in 0..20 {
            h.redo(&mut ds);
        }
        assert_eq!(ds.tag(Prim::Node(nodes[0]), "name"), Some("bench 19"));
    }

    #[test]
    fn id_index_sorted_prefix_and_extras() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        for id in [5, 7, 9, 20] {
            ds.load_node(m(id), Tags::default(), LatLon::default());
        }
        let placeholder = ds.load_node_ref(3);
        ds.load_node(m(21), Tags::default(), LatLon::default());
        let new = ds.alloc_node(LatLon::default());
        for id in [5, 7, 9, 20, 21, 3] {
            assert_eq!(ds.find_node(id).map(|n| ds.node(n).meta.id), Some(id));
        }
        assert_eq!(ds.find_node(3), Some(placeholder));
        assert_eq!(ds.find_node(ds.node(new).meta.id), Some(new));
        assert_eq!(ds.find_node(8), None);
        assert_eq!(ds.node_ids.sorted, 4);
    }

    #[test]
    fn a_copy_for_reading_finds_and_indexes_as_the_original() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let t = ds.make_tags([("highway", "residential")]);
        let a = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(40.0, -3.0));
        let b = ds.load_node(m(2), Tags::default(), LatLon::from_degrees(40.001, -3.001));
        let w = ds.load_way(m(10), t, vec![a, b]);
        ds.finish_load();
        let c = ds.copy_for_reading();
        assert_eq!(c.find_way(10), Some(w));
        assert_eq!(c.parent_ways(a), vec![w]);
        assert_eq!(c.ways_in(&BBox::from_degrees(39.9, -3.1, 40.1, -2.9)), vec![w]);
        assert_eq!(c.tag(Prim::Way(w), "highway"), Some("residential"));
        assert_eq!(c.generation(), ds.generation());
    }
}
