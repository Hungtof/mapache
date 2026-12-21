use crate::dataset::{flags, DataSet, Member, Meta, NodeIdx, OsmId, Prim, RelIdx, WayIdx};
use crate::OsmType;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct MergeStats {
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub conflicts: usize,
}

enum Action {
    Add,
    Replace,
    Keep,
}

fn decide(local: Option<&Meta>, incoming: &Meta, add_deleted: bool, stats: &mut MergeStats) -> Action {
    match local {
        None if !add_deleted && incoming.is_deleted() => Action::Keep,
        None => {
            stats.added += 1;
            Action::Add
        }
        Some(l) if l.is_incomplete() => {
            stats.added += 1;
            Action::Replace
        }
        Some(l) if l.is_modified() => {
            if incoming.version > l.version {
                stats.conflicts += 1;
            } else {
                stats.unchanged += 1;
            }
            Action::Keep
        }
        Some(l) if incoming.version > l.version => {
            stats.updated += 1;
            Action::Replace
        }
        Some(_) => {
            stats.unchanged += 1;
            Action::Keep
        }
    }
}

struct Reindex {
    incremental: bool,
    nodes: Vec<NodeIdx>,
}

impl Reindex {
    fn new(here: &DataSet, other: &DataSet) -> Self {
        let size = |ds: &DataSet| ds.node_count() + ds.way_count() + ds.relation_count();
        Reindex { incremental: size(other) * 4 < size(here), nodes: Vec::new() }
    }
}

impl DataSet {
    pub fn merge(&mut self, other: &DataSet) -> MergeStats {
        self.merge_with(other, true)
    }

    pub fn merge_live(&mut self, other: &DataSet) -> MergeStats {
        self.merge_with(other, false)
    }

    fn merge_with(&mut self, other: &DataSet, add_deleted: bool) -> MergeStats {
        let mut stats = MergeStats::default();
        let user = |ds: &mut DataSet, m: &Meta| {
            let mut m = *m;
            let uid = other.uid(m.user);
            m.user = ds.intern(other.str(m.user));
            if let Some(uid) = uid {
                ds.set_uid(m.user, uid);
            }
            m
        };
        let tags = |ds: &mut DataSet, p: Prim| {
            let pairs: Vec<(&str, &str)> = other.tag_pairs(p).collect();
            ds.make_tags(pairs)
        };

        let mut ix = Reindex::new(self, other);
        let mut touched: Vec<Prim> = Vec::new();
        for on in other.node_indices() {
            let n = other.node(on);
            if n.meta.is_incomplete() {
                continue;
            }
            let local = self.find_node(n.meta.id);
            match decide(local.map(|l| self.node(l).meta.get()).as_ref(), &n.meta.get(), add_deleted, &mut stats) {
                Action::Keep => {}
                Action::Add | Action::Replace => {
                    if let Some(l) = local.filter(|_| ix.incremental) {
                        self.unindex_for_load(Prim::Node(l), &mut ix);
                    }
                    let m = user(self, &n.meta.get());
                    let t = tags(self, Prim::Node(on));
                    let idx = self.load_node(Meta { flags: m.flags & !flags::MODIFIED, ..m }, t, n.coord);
                    touched.push(Prim::Node(idx));
                }
            }
        }
        let node_ref = |ds: &mut DataSet, n: NodeIdx| ds.load_node_ref(other.node(n).meta.id);
        for ow in other.way_indices() {
            let w = other.way(ow);
            if w.meta.is_incomplete() {
                continue;
            }
            let local = self.find_way(w.meta.id);
            match decide(local.map(|l| self.way(l).meta.get()).as_ref(), &w.meta.get(), add_deleted, &mut stats) {
                Action::Keep => {}
                Action::Add | Action::Replace => {
                    if let Some(l) = local.filter(|_| ix.incremental) {
                        self.unindex_for_load(Prim::Way(l), &mut ix);
                    }
                    let m = user(self, &w.meta.get());
                    let t = tags(self, Prim::Way(ow));
                    let nodes: Vec<NodeIdx> = w.nodes.clone().into_iter().map(|n| node_ref(self, n)).collect();
                    let idx = self.load_way(Meta { flags: m.flags & !flags::MODIFIED, ..m }, t, nodes);
                    touched.push(Prim::Way(idx));
                }
            }
        }
        for or in other.relation_indices() {
            let r = other.relation(or);
            if r.meta.is_incomplete() {
                continue;
            }
            let local = self.find_relation(r.meta.id);
            match decide(local.map(|l| self.relation(l).meta.get()).as_ref(), &r.meta.get(), add_deleted, &mut stats) {
                Action::Keep => {}
                Action::Add | Action::Replace => {
                    if let Some(l) = local.filter(|_| ix.incremental) {
                        self.unindex_for_load(Prim::Relation(l), &mut ix);
                    }
                    let m = user(self, &r.meta.get());
                    let t = tags(self, Prim::Relation(or));
                    let members: Vec<Member> = r
                        .members
                        .iter()
                        .map(|mm| {
                            let id = other.osm_id(mm.prim);
                            let prim = match id.kind {
                                OsmType::Node => Prim::Node(self.load_node_ref(id.id)),
                                OsmType::Way => Prim::Way(self.load_way_ref(id.id)),
                                OsmType::Relation => Prim::Relation(self.load_relation_ref(id.id)),
                            };
                            Member { prim, role: self.intern(other.str(mm.role)) }
                        })
                        .collect();
                    let idx = self.load_relation(Meta { flags: m.flags & !flags::MODIFIED, ..m }, t, members);
                    touched.push(Prim::Relation(idx));
                }
            }
        }
        for b in &other.bounds {
            if !self.bounds.contains(b) {
                self.bounds.push(*b);
            }
        }

        self.reindex_loaded(&touched, ix);
        if stats.updated > 0 {
            self.outside_history += 1;
        }
        stats
    }

    pub fn merge_layer(&mut self, other: &DataSet) -> MergeStats {
        let mut stats = MergeStats::default();
        let base = self.next_new_id + 1;
        let id = |i: i64| if i < 0 { base + i } else { i };
        let take = |local: Option<Meta>, incoming: &Meta, stats: &mut MergeStats| match local {
            None => {
                stats.added += 1;
                true
            }
            Some(l) if l.is_incomplete() => {
                stats.added += 1;
                true
            }
            Some(l) if l.is_modified() => {
                if incoming.is_modified() || incoming.version > l.version {
                    stats.conflicts += 1;
                } else {
                    stats.unchanged += 1;
                }
                false
            }
            Some(l) if incoming.is_modified() || incoming.version > l.version => {
                stats.updated += 1;
                true
            }
            Some(_) => {
                stats.unchanged += 1;
                false
            }
        };
        let user = |ds: &mut DataSet, m: &Meta| {
            let mut m = *m;
            let uid = other.uid(m.user);
            m.user = ds.intern(other.str(m.user));
            if let Some(uid) = uid {
                ds.set_uid(m.user, uid);
            }
            m.id = id(m.id);
            m
        };
        let tags = |ds: &mut DataSet, p: Prim| {
            let pairs: Vec<(&str, &str)> = other.tag_pairs(p).collect();
            ds.make_tags(pairs)
        };
        let mut ix = Reindex::new(self, other);
        let mut touched: Vec<Prim> = Vec::new();
        for on in other.node_indices() {
            let n = other.node(on);
            let m = n.meta.get();
            if m.is_incomplete() || (m.is_new() && m.is_deleted()) {
                continue;
            }
            let here = self.find_node(id(m.id));
            let local = here.map(|l| self.node(l).meta.get());
            if take(local, &m, &mut stats) {
                if let Some(l) = here.filter(|_| ix.incremental) {
                    self.unindex_for_load(Prim::Node(l), &mut ix);
                }
                let m = user(self, &m);
                let t = tags(self, Prim::Node(on));
                touched.push(Prim::Node(self.load_node(m, t, n.coord)));
            }
        }
        for ow in other.way_indices() {
            let w = other.way(ow);
            let m = w.meta.get();
            if m.is_incomplete() || (m.is_new() && m.is_deleted()) {
                continue;
            }
            let here = self.find_way(id(m.id));
            let local = here.map(|l| self.way(l).meta.get());
            if take(local, &m, &mut stats) {
                if let Some(l) = here.filter(|_| ix.incremental) {
                    self.unindex_for_load(Prim::Way(l), &mut ix);
                }
                let m = user(self, &m);
                let t = tags(self, Prim::Way(ow));
                let nodes: Vec<NodeIdx> = w.nodes.iter().map(|&n| self.load_node_ref(id(other.node(n).meta.id))).collect();
                touched.push(Prim::Way(self.load_way(m, t, nodes)));
            }
        }
        for or in other.relation_indices() {
            let r = other.relation(or);
            let m = r.meta.get();
            if m.is_incomplete() || (m.is_new() && m.is_deleted()) {
                continue;
            }
            let here = self.find_relation(id(m.id));
            let local = here.map(|l| self.relation(l).meta.get());
            if take(local, &m, &mut stats) {
                if let Some(l) = here.filter(|_| ix.incremental) {
                    self.unindex_for_load(Prim::Relation(l), &mut ix);
                }
                let m = user(self, &m);
                let t = tags(self, Prim::Relation(or));
                let members: Vec<Member> = r
                    .members
                    .iter()
                    .map(|mm| {
                        let mid = other.osm_id(mm.prim);
                        let prim = match mid.kind {
                            OsmType::Node => Prim::Node(self.load_node_ref(id(mid.id))),
                            OsmType::Way => Prim::Way(self.load_way_ref(id(mid.id))),
                            OsmType::Relation => Prim::Relation(self.load_relation_ref(id(mid.id))),
                        };
                        Member { prim, role: self.intern(other.str(mm.role)) }
                    })
                    .collect();
                touched.push(Prim::Relation(self.load_relation(m, t, members)));
            }
        }
        for b in &other.bounds {
            if !self.bounds.contains(b) {
                self.bounds.push(*b);
            }
        }
        if self.server.is_none() {
            self.server = other.server.clone();
        }
        self.reindex_loaded(&touched, ix);
        self.generation = crate::dataset::Generation::next();
        self.outside_history += 1;
        stats
    }

    fn unindex_for_load(&mut self, p: Prim, ix: &mut Reindex) {
        match p {
            Prim::Node(n) => {
                if self.node_in_index(n) {
                    let c = self.coord(n);
                    self.index.remove_node(n, c);
                    self.set_node_in_index(n, false);
                }
            }
            Prim::Way(w) if self.is_live(p) => {
                for k in 0..self.ways[w.0 as usize].nodes.len() {
                    let n = self.ways[w.0 as usize].nodes[k];
                    self.node_ways.remove(n, w);
                    ix.nodes.push(n);
                }
                self.index.set_way(w, None);
            }
            Prim::Relation(r) if self.is_live(p) => {
                for k in 0..self.relations[r.0 as usize].members.len() {
                    let m = self.relations[r.0 as usize].members[k].prim;
                    self.remove_rel_ref(m, r);
                }
            }
            _ => {}
        }
    }

    fn reindex_loaded(&mut self, touched: &[Prim], mut ix: Reindex) {
        if !ix.incremental {
            let pending = std::mem::take(&mut self.changed);
            self.finish_load();
            self.changed = pending;
            self.changed.extend(touched);
            return;
        }
        for &p in touched {
            match p {
                Prim::Node(n) => ix.nodes.push(n),
                Prim::Way(w) if self.is_live(p) => {
                    for k in 0..self.ways[w.0 as usize].nodes.len() {
                        let n = self.ways[w.0 as usize].nodes[k];
                        self.node_ways.add(n, w);
                        ix.nodes.push(n);
                    }
                }
                Prim::Relation(r) if self.is_live(p) => {
                    for k in 0..self.relations[r.0 as usize].members.len() {
                        let m = self.relations[r.0 as usize].members[k].prim;
                        self.rel_refs.entry(m).or_default().push(r);
                    }
                }
                _ => {}
            }
        }
        ix.nodes.sort_unstable();
        ix.nodes.dedup();
        for &n in &ix.nodes {
            self.sync_node_index(n);
        }
        let mut ways: Vec<WayIdx> = Vec::new();
        for &p in touched {
            match p {
                Prim::Way(w) => ways.push(w),
                Prim::Node(n) => ways.extend(self.node_ways.get(n)),
                Prim::Relation(_) => {}
            }
        }
        ways.sort_unstable();
        ways.dedup();
        for w in ways {
            self.reindex_way(w);
        }
        self.changed.extend(touched);
        if self.node_ways.overlay_len() > self.nodes.len() / 8 + 4096 {
            self.build_node_ways();
        }
        self.generation = crate::dataset::Generation::next();
    }

    pub fn forget_deleted_on_server(&mut self, ids: &[OsmId]) -> (Vec<OsmId>, Vec<OsmId>) {
        let (mut forgotten, mut kept) = (Vec::new(), Vec::new());
        let mut ids = ids.to_vec();
        ids.sort_by_key(|i| match i.kind {
            OsmType::Relation => 0,
            OsmType::Way => 1,
            OsmType::Node => 2,
        });
        for id in ids {
            let prim = match id.kind {
                OsmType::Node => self.find_node(id.id).map(Prim::Node),
                OsmType::Way => self.find_way(id.id).map(Prim::Way),
                OsmType::Relation => self.find_relation(id.id).map(Prim::Relation),
            };
            let Some(p) = prim.filter(|&p| self.is_live(p)) else { continue };
            let used = !self.relations_of(p).is_empty() || matches!(p, Prim::Node(n) if self.ways_of(n).next().is_some());
            if self.meta(p).is_modified() || used {
                kept.push(id);
                continue;
            }
            self.apply_all(vec![crate::Edit::Flags { prim: p, flags: (self.meta(p).flags | flags::DELETED) & !flags::MODIFIED }]);
            forgotten.push(id);
        }
        self.generation = crate::dataset::Generation::next();
        if !forgotten.is_empty() {
            self.outside_history += 1;
        }
        (forgotten, kept)
    }

    pub fn absent_from(&self, other: &DataSet, area: &crate::BBox) -> Vec<OsmId> {
        let untouched = |m: Meta| m.id > 0 && m.is_live() && !m.is_modified() && !m.is_incomplete();
        let mut out = Vec::new();
        for n in self.nodes_in(area) {
            let m = self.node(n).meta.get();
            if untouched(m) && other.find_node(m.id).is_none() {
                out.push(OsmId { kind: OsmType::Node, id: m.id });
            }
        }
        for w in self.ways_in(area) {
            let m = self.way(w).meta.get();
            if untouched(m) && other.find_way(m.id).is_none() && self.way(w).nodes.iter().any(|&n| area.contains(self.coord(n))) {
                out.push(OsmId { kind: OsmType::Way, id: m.id });
            }
        }
        out
    }

    pub fn missing_members(&self, r: RelIdx) -> Vec<OsmId> {
        let mut out: Vec<OsmId> = Vec::new();
        let mut seen = rustc_hash::FxHashSet::default();
        for m in &self.relation(r).members {
            let id = self.osm_id(m.prim);
            if self.is_missing(m.prim) && id.id > 0 && seen.insert(id) {
                out.push(id);
            }
        }
        out
    }

    pub fn is_missing(&self, p: Prim) -> bool {
        match p {
            Prim::Way(w) if !self.way(w).meta.is_incomplete() => {
                self.way(w).meta.is_live() && self.way(w).nodes.iter().any(|&n| self.node(n).meta.is_incomplete())
            }
            p => self.meta(p).is_incomplete(),
        }
    }

    pub fn holds_routes(&self, r: RelIdx) -> bool {
        matches!(self.tag(Prim::Relation(r), "type"), Some("route_master" | "superroute"))
    }

    pub fn members_to_download(&self, r: RelIdx) -> (Vec<OsmId>, Vec<OsmId>) {
        let (mut ids, mut then) = (Vec::new(), Vec::new());
        let mut seen = rustc_hash::FxHashSet::default();
        for q in self.with_routes(r) {
            ids.extend(self.missing_members(q).into_iter().filter(|&id| seen.insert(id)));
            if !self.holds_routes(q) {
                continue;
            }
            for m in &self.relation(q).members {
                let id = self.osm_id(m.prim);
                if matches!(m.prim, Prim::Relation(_)) && self.meta(m.prim).is_incomplete() && id.id > 0 && !then.contains(&id) {
                    then.push(id);
                }
            }
        }
        (ids, then)
    }

    pub fn with_routes(&self, r: RelIdx) -> Vec<RelIdx> {
        let mut looked = rustc_hash::FxHashSet::from_iter([r]);
        let mut out = vec![r];
        let mut next = 0;
        while let Some(&q) = out.get(next) {
            next += 1;
            if !self.holds_routes(q) {
                continue;
            }
            for m in &self.relation(q).members {
                if let Prim::Relation(route) = m.prim
                    && self.meta(m.prim).is_live()
                    && looked.insert(route)
                {
                    out.push(route);
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Edit, LatLon, Tags};

    fn node_ds(entries: &[(i64, u32, f64)]) -> DataSet {
        let mut ds = DataSet::new();
        for &(id, version, lat) in entries {
            ds.load_node(Meta { id, version, ..Default::default() }, Tags::default(), LatLon::from_degrees(lat, 0.0));
        }
        ds.finish_load();
        ds
    }

    #[allow(clippy::type_complexity)]
    fn indexes(ds: &DataSet) -> crate::testkit::Derived {
        let boxes = [crate::BBox::from_degrees(-90.0, -180.0, 90.0, 180.0), crate::BBox::from_degrees(0.0, -1.0, 0.035, 1.0), crate::BBox::from_degrees(4.0, -1.0, 6.0, 1.0)];
        crate::testkit::derived(ds, &boxes)
    }

    fn layer_and_download() -> (DataSet, DataSet) {
        let m = |id, version| Meta { id, version, ..Default::default() };
        let mut ds = DataSet::new();
        let mut n: Vec<NodeIdx> = (1..=5).map(|i| ds.load_node(m(i, 1), Tags::default(), LatLon::from_degrees(i as f64 * 0.005, 0.0))).collect();
        let tagged = ds.make_tags([("amenity", "bench")]);
        n.push(ds.load_node(m(6, 1), tagged, LatLon::from_degrees(0.03, 0.0)));
        let ph = ds.load_node_ref(7);
        let w10 = ds.load_way(m(10, 1), Tags::default(), vec![n[0], n[1], n[2]]);
        let w11 = ds.load_way(m(11, 1), Tags::default(), vec![n[2], n[3]]);
        ds.load_way(m(12, 1), Tags::default(), vec![n[4], ph]);
        let role = ds.intern("");
        ds.load_relation(m(20, 1), Tags::default(), vec![Member { prim: Prim::Way(w10), role }, Member { prim: Prim::Node(n[5]), role }]);
        let _ = w11;
        for i in 0..200 {
            ds.load_node(m(1000 + i, 1), Tags::default(), LatLon::from_degrees(10.0, i as f64 * 0.01));
        }
        ds.finish_load();

        let mut dl = DataSet::new();
        let d2 = dl.load_node(m(2, 2), Tags::default(), LatLon::from_degrees(5.0, 0.0));
        let bench = dl.make_tags([("highway", "crossing")]);
        let d3 = dl.load_node(m(3, 2), bench, LatLon::from_degrees(0.015, 0.0));
        dl.load_node(m(4, 1), Tags::default(), LatLon::from_degrees(0.02, 0.0));
        dl.load_node(m(7, 1), Tags::default(), LatLon::from_degrees(0.035, 0.0));
        let d8 = dl.load_node(m(8, 1), Tags::default(), LatLon::from_degrees(0.04, 0.0));
        let d9 = dl.load_node_ref(9);
        let dw11 = dl.load_way(m(11, 2), Tags::default(), vec![d3, d8]);
        let dw13 = dl.load_way(m(13, 1), Tags::default(), vec![d8, d9]);
        let role = dl.intern("");
        dl.load_relation(m(20, 2), Tags::default(), vec![Member { prim: Prim::Way(dw11), role }, Member { prim: Prim::Node(d2), role }]);
        dl.load_relation(m(21, 1), Tags::default(), vec![Member { prim: Prim::Way(dw13), role }]);
        dl.finish_load();
        (ds, dl)
    }

    #[test]
    fn a_small_download_updates_the_indexes_as_a_rebuild_would() {
        for layer in [false, true] {
            let (mut ds, dl) = layer_and_download();
            let n1 = ds.find_node(1).unwrap();
            ds.apply_all(vec![Edit::Coord { node: n1, coord: LatLon::from_degrees(0.001, 0.0) }]);
            assert!(Reindex::new(&ds, &dl).incremental);
            if layer {
                ds.merge_layer(&dl);
            } else {
                ds.merge(&dl);
            }
            assert!(ds.changed.contains(&Prim::Node(n1)), "a merge keeps pending changes for the views");
            let n2 = ds.find_node(2).unwrap();
            assert!(ds.changed.contains(&Prim::Node(n2)));
            let incremental = indexes(&ds);
            ds.finish_load();
            assert_eq!(incremental, indexes(&ds), "merge_layer: {layer}");
        }
    }

    #[test]
    fn a_big_download_rebuilds_and_keeps_pending_changes() {
        let mut local = node_ds(&[(1, 1, 1.0)]);
        let n1 = local.find_node(1).unwrap();
        local.apply_all(vec![Edit::Coord { node: n1, coord: LatLon::from_degrees(1.5, 0.0) }]);
        let server = node_ds(&[(2, 1, 2.0), (3, 1, 3.0)]);
        local.merge(&server);
        assert!(local.changed.contains(&Prim::Node(n1)));
        assert_eq!(local.nodes_in(&crate::BBox::from_degrees(0.0, -1.0, 4.0, 1.0)).len(), 3);
    }

    #[test]
    fn merge_adds_updates_and_keeps_local_edits() {
        let mut local = node_ds(&[(1, 1, 1.0), (2, 1, 2.0), (3, 1, 3.0)]);
        let n3 = local.find_node(3).unwrap();
        local.apply_all(vec![Edit::Coord { node: n3, coord: LatLon::from_degrees(30.0, 0.0) }]);

        let server = node_ds(&[(1, 1, 1.0), (2, 2, 20.0), (3, 2, 3.5), (4, 1, 4.0)]);
        let stats = local.merge(&server);
        assert_eq!(stats, MergeStats { added: 1, updated: 1, unchanged: 1, conflicts: 1 });
        assert_eq!(local.coord(local.find_node(2).unwrap()).lat(), 20.0);
        assert_eq!(local.coord(n3).lat(), 30.0, "local edit kept");
        assert!(local.find_node(4).is_some());
        assert!(!local.meta(Prim::Node(local.find_node(4).unwrap())).is_modified());
    }

    #[test]
    fn merge_live_leaves_out_what_the_server_deleted_unless_here() {
        let mut server = DataSet::new();
        for (id, version, flags) in [(1, 3, flags::DELETED), (2, 2, flags::DELETED), (4, 1, 0)] {
            server.load_node(Meta { id, version, flags, ..Default::default() }, Tags::default(), LatLon::from_degrees(1.0, 0.0));
        }
        server.finish_load();
        let mut fresh = DataSet::new();
        assert_eq!(fresh.merge_live(&server).added, 1);
        assert!(fresh.find_node(1).is_none() && fresh.find_node(2).is_none(), "the deleted ones not added");
        assert!(fresh.find_node(4).is_some());
        let mut local = node_ds(&[(2, 1, 1.0)]);
        local.merge_live(&server);
        assert!(local.meta(Prim::Node(local.find_node(2).unwrap())).is_deleted());
        assert!(local.find_node(1).is_none());
    }

    #[test]
    fn merge_brings_users_uids() {
        let mut local = node_ds(&[(1, 1, 0.0)]);
        let mut server = DataSet::new();
        let ana = server.intern("Ana");
        server.set_uid(ana, 42);
        server.load_node(Meta { id: 2, version: 1, user: ana, ..Default::default() }, Tags::default(), LatLon::from_degrees(1.0, 0.0));
        server.finish_load();
        local.merge(&server);
        let n = local.find_node(2).unwrap();
        let user = local.meta(crate::Prim::Node(n)).user;
        assert_eq!((local.str(user), local.uid(user)), ("Ana", Some(42)));
    }

    #[test]
    fn merge_fills_placeholders_and_links_ways() {
        let mut local = DataSet::new();
        let a = local.load_node(Meta { id: 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = local.load_node_ref(2);
        let w = local.load_way(Meta { id: 10, version: 1, ..Default::default() }, Tags::default(), vec![a, b]);
        local.finish_load();
        assert!(local.node(b).meta.is_incomplete());

        let server = node_ds(&[(2, 1, 0.001)]);
        local.merge(&server);
        assert!(local.node(b).meta.is_live(), "placeholder filled in");
        assert_eq!(local.parent_ways(b), vec![w]);
        assert!(local.way_bbox(w).is_some());
    }

    #[test]
    fn missing_members_lists_placeholders_and_half_ways() {
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node_ref(2);
        let half = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, Tags::default(), vec![a, b]);
        let whole = ds.load_way(Meta { id: 11, version: 1, ..Default::default() }, Tags::default(), vec![a]);
        let gone = ds.load_way_ref(12);
        let child = ds.load_relation_ref(5);
        let members = [Prim::Way(half), Prim::Way(whole), Prim::Way(gone), Prim::Relation(child), Prim::Way(gone), Prim::Node(a)]
            .into_iter()
            .map(|prim| Member { prim, role: ds.intern("") })
            .collect();
        let r = ds.load_relation(Meta { id: 1, version: 1, ..Default::default() }, Tags::default(), members);
        ds.finish_load();
        let ids: Vec<String> = ds.missing_members(r).iter().map(|i| i.to_string()).collect();
        assert_eq!(ids, ["w10", "w12", "r5"]);
    }

    #[test]
    fn a_route_masters_routes_come_whole() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let a = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node_ref(2);
        let half = ds.load_way(m(10), Tags::default(), vec![a, b]);
        let role = ds.intern("");
        let route = ds.make_tags([("type", "route")]);
        let loaded = ds.load_relation(m(20), route, vec![Member { prim: Prim::Way(half), role }, Member { prim: Prim::Node(a), role }]);
        let unloaded = ds.load_relation_ref(21);
        let master = ds.make_tags([("type", "route_master")]);
        let members = vec![Member { prim: Prim::Relation(loaded), role }, Member { prim: Prim::Relation(unloaded), role }];
        let rm = ds.load_relation(m(30), master, members.clone());
        let other = ds.load_relation(m(31), Tags::default(), members);
        ds.finish_load();
        let ids = |v: Vec<OsmId>| v.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        let (now, then) = ds.members_to_download(rm);
        assert_eq!((ids(now), ids(then)), (vec!["r21".to_string(), "w10".into()], vec!["r21".to_string()]));
        let (now, then) = ds.members_to_download(other);
        assert_eq!((ids(now), then.len()), (vec!["r21".to_string()], 0));
    }

    #[test]
    fn a_superroutes_routes_come_whole_all_the_way_down() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let role = ds.intern("");
        let half = ds.load_way_ref(10);
        let route = ds.make_tags([("type", "route")]);
        let loaded = ds.load_relation(m(20), route, vec![Member { prim: Prim::Way(half), role }]);
        let unloaded = ds.load_relation_ref(21);
        let sup = ds.make_tags([("type", "superroute")]);
        let inner = ds.load_relation(m(30), sup.clone(), vec![Member { prim: Prim::Relation(loaded), role }, Member { prim: Prim::Relation(unloaded), role }]);
        let top = ds.load_relation_ref(40);
        ds.load_relation(m(40), sup, vec![Member { prim: Prim::Relation(inner), role }, Member { prim: Prim::Relation(top), role }]);
        ds.finish_load();
        let ids = |v: Vec<OsmId>| v.iter().map(|i| i.to_string()).collect::<Vec<_>>();
        let (now, then) = ds.members_to_download(top);
        assert_eq!((ids(now), ids(then)), (vec!["r21".to_string(), "w10".into()], vec!["r21".to_string()]));
    }

    #[test]
    fn objects_deleted_on_the_server_are_forgotten_unless_edited_or_used() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let lone = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let edited = ds.load_node(m(2), Tags::default(), LatLon::from_degrees(0.0, 0.001));
        let a = ds.load_node(m(3), Tags::default(), LatLon::from_degrees(0.0, 0.002));
        let b = ds.load_node(m(4), Tags::default(), LatLon::from_degrees(0.0, 0.003));
        let w = ds.load_way(m(10), Tags::default(), vec![a, b]);
        ds.finish_load();
        ds.apply_all(vec![Edit::Coord { node: edited, coord: LatLon::from_degrees(0.0, 0.0015) }]);
        let id = |kind, id| OsmId { kind, id };
        let (gone, kept) = ds.forget_deleted_on_server(&[id(OsmType::Node, 1), id(OsmType::Node, 2), id(OsmType::Node, 3), id(OsmType::Way, 10), id(OsmType::Node, 99)]);
        assert_eq!(gone, [id(OsmType::Way, 10), id(OsmType::Node, 1), id(OsmType::Node, 3)], "the way first, which frees its node");
        assert_eq!(kept, [id(OsmType::Node, 2)], "edited here");
        assert!(!ds.is_live(Prim::Node(lone)) && !ds.is_live(Prim::Way(w)));
        let c = ds.load_node(m(5), Tags::default(), LatLon::from_degrees(0.0, 0.004));
        ds.load_way(m(11), Tags::default(), vec![b, c]);
        ds.finish_load();
        let (gone, kept) = ds.forget_deleted_on_server(&[id(OsmType::Node, 5)]);
        assert!(gone.is_empty() && kept == [id(OsmType::Node, 5)], "{gone:?} {kept:?}");
        assert!(ds.changes().deleted.is_empty(), "nothing to upload for them");
        assert_eq!(ds.changes().modified, [Prim::Node(edited)]);
    }

    #[test]
    fn what_a_fresh_download_lacks() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let inside = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(0.5, 0.5));
        let outside = ds.load_node(m(2), Tags::default(), LatLon::from_degrees(5.0, 5.0));
        ds.load_way(m(10), Tags::default(), vec![inside, outside]);
        ds.load_node(m(3), Tags::default(), LatLon::from_degrees(0.6, 0.6));
        ds.finish_load();
        let fresh = node_ds(&[(3, 1, 0.6)]);
        let area = crate::BBox::from_degrees(0.0, 0.0, 1.0, 1.0);
        let mut absent = ds.absent_from(&fresh, &area);
        absent.sort_by_key(|i| (i.kind, i.id));
        assert_eq!(absent, [OsmId { kind: OsmType::Node, id: 1 }, OsmId { kind: OsmType::Way, id: 10 }]);
    }

    #[test]
    fn merging_layers_keeps_edits_and_renumbers_new_objects() {
        let m = |id, version| Meta { id, version, ..Default::default() };
        let mut a = DataSet::new();
        a.load_node(m(1, 1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        a.finish_load();
        let mine = a.alloc_node(LatLon::from_degrees(1.0, 1.0));
        a.apply_all(vec![a.create_edit(Prim::Node(mine))]);
        let mut b = DataSet::new();
        let n1 = b.load_node(m(1, 1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        b.load_node(m(2, 1), Tags::default(), LatLon::from_degrees(0.5, 0.0));
        b.finish_load();
        let (p, q) = (b.alloc_node(LatLon::from_degrees(2.0, 2.0)), b.alloc_node(LatLon::from_degrees(2.0, 2.1)));
        let nw = b.alloc_way();
        b.apply_all(vec![
            Edit::Coord { node: n1, coord: LatLon::from_degrees(0.0, 0.1) },
            b.create_edit(Prim::Node(p)),
            b.create_edit(Prim::Node(q)),
            b.create_edit(Prim::Way(nw)),
            Edit::WayNodes { way: nw, nodes: vec![p, q] },
        ]);
        let st = a.merge_layer(&b);
        assert_eq!((st.added, st.updated, st.conflicts), (4, 1, 0), "{st:?}");
        let c = a.changes();
        assert_eq!((c.created.len(), c.modified.len()), (4, 1), "my node, the two new nodes and the way; node 1 moved");
        assert!((a.coord(a.find_node(1).unwrap()).lon() - 0.1).abs() < 1e-9);
        assert_eq!(a.node(mine).meta.id, -1, "this layer's new node keeps its id");
        let way = a.find_way(-4).expect("the other layer's way, renumbered");
        assert!(a.way(way).nodes.iter().all(|&n| a.node(n).meta.id < -1));
        b.apply_all(vec![Edit::Coord { node: n1, coord: LatLon::from_degrees(0.0, 0.2) }]);
        assert_eq!(a.merge_layer(&b).conflicts, 1);
        assert!((a.coord(a.find_node(1).unwrap()).lon() - 0.1).abs() < 1e-9);
    }
}

#[cfg(test)]
mod props {
    use std::collections::BTreeMap;

    use crate::testkit::props::{command, config, edits, indexes_as_rebuilt, osm_data_and_download};
    use crate::{flags, DataSet, History, LatLon, Meta, OsmType, Prim, Tags};
    use proptest::prelude::*;

    fn objects(ds: &DataSet) -> BTreeMap<(OsmType, i64), (Meta, String)> {
        ds.prims()
            .filter(|&p| !ds.meta(p).is_incomplete())
            .map(|p| {
                let m = ds.meta(p);
                let what = match p {
                    Prim::Node(n) => format!("{:?}", ds.node(n).coord),
                    Prim::Way(w) => format!("{:?}", ds.way(w).nodes.iter().map(|&n| ds.node(n).meta.id).collect::<Vec<_>>()),
                    Prim::Relation(r) => format!("{:?}", ds.relation(r).members.iter().map(|m| (ds.osm_id(m.prim), ds.str(m.role))).collect::<Vec<_>>()),
                };
                let tags: Vec<_> = ds.tag_pairs(p).collect();
                let line = format!(
                    "v{} ts {} cs {} {:?} flags {} {tags:?} {what}",
                    m.version,
                    m.timestamp,
                    m.changeset,
                    ds.str(m.user),
                    m.flags & (flags::MODIFIED | flags::DELETED)
                );
                let id = ds.osm_id(p);
                ((id.kind, id.id), (m, line))
            })
            .collect()
    }

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn a_download_merges_as_the_rules_say(
            (base, download) in osm_data_and_download(),
            big in any::<bool>(),
            commands in edits(),
            undone in any::<usize>(),
            live in any::<bool>(),
        ) {
            let mut ds = base.build();
            if big {
                for i in 0..80 {
                    ds.load_node(Meta { id: 3000 + i, version: 1, ..Default::default() }, Tags::default(), LatLon::from_degrees(19.435, -99.135));
                }
                ds.finish_load();
            }
            let mut history = History::default();
            for ops in &commands {
                let cmd = command(&mut ds, ops);
                history.commit(&mut ds, cmd);
            }
            for _ in 0..undone % (history.len_done() + 1) {
                history.undo(&mut ds);
            }

            let incoming_ds = download.build();
            let (before, incoming) = (objects(&ds), objects(&incoming_ds));
            let mut expected = before.clone();
            let mut replaced = Vec::new();
            for (k, (m, line)) in &incoming {
                let take = match before.get(k) {
                    None => !live || !m.is_deleted(),
                    Some((l, _)) if l.is_modified() => false,
                    Some((l, _)) => {
                        let newer = m.version > l.version;
                        if newer {
                            replaced.push(*k);
                        }
                        newer
                    }
                };
                if take {
                    expected.insert(*k, (*m, line.clone()));
                }
            }
            if live { ds.merge_live(&incoming_ds) } else { ds.merge(&incoming_ds) };
            indexes_as_rebuilt(&mut ds)?;
            let after = objects(&ds);
            let lines = |m: &BTreeMap<_, (Meta, String)>| m.iter().map(|(k, (_, l))| (*k, l.clone())).collect::<BTreeMap<_, _>>();
            prop_assert_eq!(lines(&after), lines(&expected));

            while history.redo(&mut ds).is_some() {}
            indexes_as_rebuilt(&mut ds)?;
            let redone = objects(&ds);
            for k in &replaced {
                prop_assert_eq!(&redone[k].1, &incoming[k].1, "{:?}: the merge's copy, written over by a redo", k);
            }
        }
    }
}
