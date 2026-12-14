use std::time::SystemTime;

use crate::dataset::{flags, DataSet};
use crate::edit::{Command, Edit};
use crate::Prim;

struct Entry {
    name: String,
    edits: Vec<Edit>,
    at: SystemTime,
    summary: Summary,
    by: Option<String>,
    mechanical: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub created: usize,
    pub deleted: usize,
    pub moved: usize,
    pub retagged: usize,
    pub reshaped: usize,
    pub members: usize,
    pub touched: Vec<Prim>,
    pub tags: Vec<TagChange>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TagChange {
    pub key: String,
    pub old: Option<String>,
    pub new: Option<String>,
}

impl Summary {
    pub const MAX_TOUCHED: usize = 2000;
    pub const MAX_TAG_CHANGES: usize = 6;

    fn of(ds: &DataSet, undo: &[Edit]) -> Self {
        let mut s = Summary::default();
        let mut seen = rustc_hash::FxHashSet::default();
        let mut created = rustc_hash::FxHashSet::default();
        for e in undo {
            if let Edit::Flags { prim, flags: old } = *e {
                let now = ds.meta(prim).flags;
                let (was, is) = (old & flags::DELETED != 0, now & flags::DELETED != 0);
                if was && !is {
                    created.insert(prim);
                    s.created += 1;
                } else if !was && is {
                    s.deleted += 1;
                }
            }
        }
        let mut counted = rustc_hash::FxHashSet::default();
        for e in undo {
            let prim = match e {
                Edit::Coord { node, .. } => Prim::Node(*node),
                Edit::Tags { prim, .. } | Edit::Flags { prim, .. } | Edit::Version { prim, .. } => *prim,
                Edit::WayNodes { way, .. } => Prim::Way(*way),
                Edit::Members { rel, .. } => Prim::Relation(*rel),
            };
            if seen.insert(prim) && s.touched.len() < Self::MAX_TOUCHED {
                s.touched.push(prim);
            }
            if !counted.insert((std::mem::discriminant(e), prim)) {
                continue;
            }
            let new = created.contains(&prim);
            match e {
                Edit::Coord { .. } if !new => s.moved += 1,
                Edit::WayNodes { .. } if !new => s.reshaped += 1,
                Edit::Members { .. } if !new => s.members += 1,
                Edit::Tags { prim, tags: old } => {
                    if !new {
                        s.retagged += 1;
                    }
                    if s.tags.len() < Self::MAX_TAG_CHANGES && !ds.meta(*prim).is_deleted() {
                        let now = ds.tags(*prim);
                        let get = |t: &[(crate::Sym, crate::Sym)], k: crate::Sym| t.iter().find(|(x, _)| *x == k).map(|(_, v)| ds.str(*v).to_string());
                        let mut keys: Vec<crate::Sym> = old.iter().chain(now.iter()).map(|(k, _)| *k).collect();
                        keys.dedup();
                        let mut done = Vec::new();
                        for k in keys {
                            if done.contains(&k) {
                                continue;
                            }
                            done.push(k);
                            let (o, n) = (get(old, k), get(now, k));
                            if o != n && s.tags.len() < Self::MAX_TAG_CHANGES {
                                s.tags.push(TagChange { key: ds.str(k).to_string(), old: o, new: n });
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        s
    }

    fn add(&mut self, o: &Summary) {
        self.created += o.created;
        self.deleted += o.deleted;
        self.moved += o.moved;
        self.retagged += o.retagged;
        self.reshaped += o.reshaped;
        self.members += o.members;
        for &p in &o.touched {
            if self.touched.len() < Self::MAX_TOUCHED && !self.touched.contains(&p) {
                self.touched.push(p);
            }
        }
        for t in &o.tags {
            if self.tags.len() < Self::MAX_TAG_CHANGES {
                self.tags.push(t.clone());
            }
        }
    }
}

pub struct Step<'a> {
    pub name: &'a str,
    pub at: SystemTime,
    pub summary: &'a Summary,
    pub by: Option<&'a str>,
    pub mechanical: bool,
}

#[derive(Default)]
pub struct Originals<'a> {
    pub way_nodes: rustc_hash::FxHashMap<crate::WayIdx, &'a [crate::NodeIdx]>,
    pub members: rustc_hash::FxHashMap<crate::RelIdx, &'a [crate::Member]>,
    pub flags: rustc_hash::FxHashMap<Prim, u8>,
}

impl Originals<'_> {
    pub fn is_empty(&self) -> bool {
        self.way_nodes.is_empty() && self.members.is_empty() && self.flags.is_empty()
    }
}

#[derive(Default)]
pub struct History {
    undo: Vec<Entry>,
    redo: Vec<Entry>,
    redo_basis: u64,
    base: Base,
}

#[derive(Default, Clone)]
pub struct Base {
    pub steps: Vec<PastSteps>,
    pub tags: rustc_hash::FxHashMap<Prim, crate::dataset::Tags>,
    pub coords: rustc_hash::FxHashMap<crate::NodeIdx, crate::LatLon>,
    pub nodes: rustc_hash::FxHashMap<crate::WayIdx, Vec<crate::NodeIdx>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PastSteps {
    pub name: String,
    pub by: Option<String>,
    pub mechanical: bool,
    pub touched: Vec<Prim>,
}

impl History {
    pub fn commit(&mut self, ds: &mut DataSet, cmd: Command) -> bool {
        self.commit_by(ds, cmd, None)
    }

    pub fn commit_by(&mut self, ds: &mut DataSet, cmd: Command, by: Option<String>) -> bool {
        if cmd.is_empty() {
            return false;
        }
        let inv = ds.apply_all(cmd.edits);
        if inv.is_empty() {
            return false;
        }
        let summary = Summary::of(ds, &inv);
        self.undo.push(Entry { name: cmd.name, edits: inv, at: SystemTime::now(), summary, by, mechanical: false });
        self.redo.clear();
        true
    }

    pub fn undo(&mut self, ds: &mut DataSet) -> Option<String> {
        self.drop_stale_redo(ds);
        let e = self.undo.pop()?;
        let fwd = ds.apply_all(e.edits);
        let name = e.name.clone();
        self.redo.push(Entry { edits: fwd, ..e });
        Some(name)
    }

    pub fn redo(&mut self, ds: &mut DataSet) -> Option<String> {
        self.drop_stale_redo(ds);
        let e = self.redo.pop()?;
        let inv = ds.apply_all(e.edits);
        let name = e.name.clone();
        self.undo.push(Entry { edits: inv, ..e });
        Some(name)
    }

    pub fn go_to(&mut self, ds: &mut DataSet, n: usize) {
        while self.undo.len() > n && self.undo(ds).is_some() {}
        while self.undo.len() < n && self.redo(ds).is_some() {}
    }

    pub fn original_tags(&self, p: Prim) -> Option<&crate::dataset::Tags> {
        self.base.tags.get(&p).or_else(|| {
            self.original(|x| match x {
                Edit::Tags { prim, tags } if *prim == p => Some(tags),
                _ => None,
            })
        })
    }

    pub fn set_base(&mut self, base: Base) {
        self.base = base;
    }

    pub fn revert(&self, ds: &DataSet, p: Prim) -> Option<Vec<Edit>> {
        let meta = ds.meta(p);
        if meta.is_new() || meta.flags & (flags::MODIFIED | flags::DELETED) != flags::MODIFIED {
            return None;
        }
        let first = |pick: &dyn Fn(&Edit) -> bool| self.undo.iter().find_map(|e| e.edits.iter().rev().find(|&x| pick(x)));
        let Some(&Edit::Flags { flags: before, .. }) = first(&|x| matches!(x, Edit::Flags { prim, .. } if *prim == p)) else { return None };
        if before & flags::MODIFIED != 0 {
            return None;
        }
        for x in [
            first(&|x| matches!(x, Edit::WayNodes { way, .. } if p == Prim::Way(*way))),
            first(&|x| matches!(x, Edit::Members { rel, .. } if p == Prim::Relation(*rel))),
            first(&|x| matches!(x, Edit::Version { prim, .. } if *prim == p)),
        ]
        .into_iter()
        .flatten()
        {
            let same = match x {
                Edit::WayNodes { way, nodes } => ds.way(*way).nodes == *nodes,
                Edit::Members { rel, members } => ds.relation(*rel).members == *members,
                _ => false,
            };
            if !same {
                return None;
            }
        }
        let mut edits = Vec::new();
        if let Some(Edit::Tags { tags, .. }) = first(&|x| matches!(x, Edit::Tags { prim, .. } if *prim == p)) {
            edits.push(Edit::Tags { prim: p, tags: tags.clone() });
        }
        if let Prim::Node(n) = p
            && let Some(&Edit::Coord { coord, .. }) = first(&|x| matches!(x, Edit::Coord { node, .. } if *node == n))
        {
            edits.push(Edit::Coord { node: n, coord });
        }
        edits.push(Edit::Flags { prim: p, flags: meta.flags & !flags::MODIFIED });
        Some(edits)
    }

    pub fn base_of(&self, ds: &DataSet) -> Base {
        let mut all = self.base.clone();
        for e in &self.undo {
            for x in e.edits.iter().rev() {
                match x {
                    Edit::Tags { prim, tags } => {
                        all.tags.entry(*prim).or_insert_with(|| tags.clone());
                    }
                    Edit::Coord { node, coord } => {
                        all.coords.entry(*node).or_insert(*coord);
                    }
                    Edit::WayNodes { way, nodes } => {
                        all.nodes.entry(*way).or_insert_with(|| nodes.clone());
                    }
                    _ => {}
                }
            }
        }
        let changes = ds.changes();
        let mut b = Base { steps: self.past_steps(&changes), ..Default::default() };
        for p in changes.modified {
            if let Some(t) = all.tags.remove(&p) {
                b.tags.insert(p, t);
            }
            match p {
                Prim::Node(n) => {
                    if let Some(c) = all.coords.remove(&n).filter(|&c| c != ds.coord(n)) {
                        b.coords.insert(n, c);
                    }
                }
                Prim::Way(w) => {
                    if let Some(nodes) = all.nodes.remove(&w) {
                        b.nodes.insert(w, nodes);
                    }
                }
                Prim::Relation(_) => {}
            }
        }
        b
    }

    fn past_steps(&self, changes: &crate::Changes) -> Vec<PastSteps> {
        let entries = self.undo.iter().filter(|e| e.mechanical || e.by.is_some());
        if self.base.steps.is_empty() && entries.count() == 0 {
            return Vec::new();
        }
        let pending: rustc_hash::FxHashSet<Prim> = changes.created.iter().chain(&changes.modified).chain(&changes.deleted).copied().collect();
        let mut out: Vec<PastSteps> = Vec::new();
        let mut add = |name: &str, by: Option<&str>, mechanical: bool, touched: &mut dyn Iterator<Item = Prim>| {
            let name = if mechanical && by.is_none() { name } else { "" };
            let i = out.iter().position(|s| s.name == name && s.by.as_deref() == by && s.mechanical == mechanical).unwrap_or_else(|| {
                out.push(PastSteps { name: name.to_string(), by: by.map(str::to_string), mechanical, touched: Vec::new() });
                out.len() - 1
            });
            out[i].touched.extend(touched.filter(|p| pending.contains(p)));
        };
        for s in &self.base.steps {
            add(&s.name, s.by.as_deref(), s.mechanical, &mut s.touched.iter().copied());
        }
        for e in &self.undo {
            add(&e.name, e.by.as_deref(), e.mechanical, &mut e.edits.iter().map(Edit::prim));
        }
        for s in &mut out {
            s.touched.sort_unstable();
            s.touched.dedup();
        }
        out.retain(|s| !s.touched.is_empty());
        out
    }

    pub fn original_coord(&self, n: crate::NodeIdx) -> Option<crate::LatLon> {
        self.base.coords.get(&n).copied().or_else(|| {
            self.original(|x| match x {
                Edit::Coord { node, coord } if *node == n => Some(*coord),
                _ => None,
            })
        })
    }

    pub fn original_nodes(&self, w: crate::WayIdx) -> Option<&[crate::NodeIdx]> {
        self.base.nodes.get(&w).map(Vec::as_slice).or_else(|| {
            self.original(|x| match x {
                Edit::WayNodes { way, nodes } if *way == w => Some(nodes.as_slice()),
                _ => None,
            })
        })
    }

    pub fn originals(&self) -> Originals<'_> {
        let mut o = Originals::default();
        for e in &self.undo {
            for x in e.edits.iter().rev() {
                match x {
                    Edit::WayNodes { way, nodes } => {
                        o.way_nodes.entry(*way).or_insert(nodes.as_slice());
                    }
                    Edit::Members { rel, members } => {
                        o.members.entry(*rel).or_insert(members.as_slice());
                    }
                    Edit::Flags { prim, flags } => {
                        o.flags.entry(*prim).or_insert(*flags);
                    }
                    _ => {}
                }
            }
        }
        o
    }

    fn original<'a, T>(&'a self, pick: impl Fn(&'a Edit) -> Option<T>) -> Option<T> {
        self.undo.iter().find_map(|e| e.edits.iter().rev().find_map(&pick))
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn drop_stale_redo(&mut self, ds: &DataSet) {
        if self.redo_basis != ds.outside_history() {
            self.redo.clear();
            self.redo_basis = ds.outside_history();
        }
    }

    pub fn can_redo_on(&self, ds: &DataSet) -> bool {
        !self.redo.is_empty() && self.redo_basis == ds.outside_history()
    }
    pub fn done(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.undo.iter().map(|e| e.name.as_str())
    }
    pub fn undone(&self) -> impl Iterator<Item = &str> {
        self.redo.iter().rev().map(|e| e.name.as_str())
    }
    pub fn done_steps(&self) -> impl DoubleEndedIterator<Item = Step<'_>> {
        self.undo.iter().map(Entry::step)
    }
    pub fn undone_steps(&self) -> impl Iterator<Item = Step<'_>> {
        self.redo.iter().rev().map(Entry::step)
    }
    pub fn len_done(&self) -> usize {
        self.undo.len()
    }

    pub fn last_by(&self) -> (Option<&str>, Option<&str>) {
        (self.undo.last().and_then(|e| e.by.as_deref()), self.redo.last().and_then(|e| e.by.as_deref()))
    }

    pub fn changed_since(&self, n: usize) -> (usize, Option<&str>) {
        let last = self.undo.get(n..).and_then(|tail| tail.last());
        (self.touched_since(n).len(), last.map(|e| e.name.as_str()))
    }

    pub fn touched_since(&self, n: usize) -> Vec<crate::Prim> {
        touched(self.undo.get(n..).unwrap_or(&[]).iter())
    }

    pub fn recent_changes(&self, k: usize, done: bool) -> (Vec<crate::Prim>, Vec<crate::LatLon>) {
        let stack = if done { &self.undo } else { &self.redo };
        let mut prims = Vec::new();
        let mut places = Vec::new();
        for e in stack[stack.len().saturating_sub(k)..].iter().flat_map(|e| &e.edits) {
            prims.push(e.prim());
            match e {
                Edit::Coord { coord, .. } => places.push(*coord),
                Edit::WayNodes { nodes, .. } => prims.extend(nodes.iter().map(|&n| crate::Prim::Node(n))),
                Edit::Members { members, .. } => prims.extend(members.iter().map(|m| m.prim)),
                _ => {}
            }
        }
        prims.sort_unstable();
        prims.dedup();
        (prims, places)
    }

    pub fn agents(&self) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        for b in self.base.steps.iter().filter_map(|s| s.by.as_deref()).chain(self.undo.iter().filter_map(|e| e.by.as_deref())) {
            if !v.contains(&b) {
                v.push(b);
            }
        }
        v
    }

    pub fn mechanical_names(&self) -> Vec<&str> {
        let mut v: Vec<&str> = Vec::new();
        let base = self.base.steps.iter().filter(|s| s.mechanical && s.by.is_none()).map(|s| s.name.as_str());
        for n in base.chain(self.undo.iter().filter(|e| e.mechanical && e.by.is_none()).map(|e| e.name.as_str())) {
            if !v.contains(&n) {
                v.push(n);
            }
        }
        v
    }

    pub fn touched_by_agents(&self) -> Vec<crate::Prim> {
        self.touched_by(true)
    }

    pub fn touched_by_user(&self) -> Vec<crate::Prim> {
        self.touched_by(false)
    }

    pub fn touched_by_agent(&self, name: &str) -> Vec<crate::Prim> {
        self.touched_where(|by, _| by == Some(name))
    }

    pub fn agent_steps(&self, name: &str) -> (usize, usize) {
        let all = self.undo.iter().filter(|e| e.by.as_deref() == Some(name)).count();
        let on_top = self.undo.iter().rev().take_while(|e| e.by.as_deref() == Some(name)).count();
        (all, on_top)
    }

    pub fn agent_has_past_steps(&self, name: &str) -> bool {
        self.base.steps.iter().any(|s| s.by.as_deref() == Some(name))
    }

    fn touched_by(&self, agents: bool) -> Vec<crate::Prim> {
        self.touched_where(|by, _| by.is_some() == agents)
    }

    fn touched_where(&self, pick: impl Fn(Option<&str>, bool) -> bool) -> Vec<crate::Prim> {
        let mut v = touched(self.undo.iter().filter(|e| pick(e.by.as_deref(), e.mechanical)));
        let before = v.len();
        v.extend(self.base.steps.iter().filter(|s| pick(s.by.as_deref(), s.mechanical)).flat_map(|s| &s.touched));
        if v.len() > before {
            v.sort_unstable();
            v.dedup();
        }
        v
    }

    pub fn mark_mechanical(&mut self) {
        if let Some(e) = self.undo.last_mut() {
            e.mechanical = true;
        }
    }

    pub fn touched_automatically(&self) -> Vec<crate::Prim> {
        self.touched_where(|by, mechanical| mechanical || by.is_some())
    }

    pub fn squash(&mut self, since: usize, name: &str) -> bool {
        if self.undo.len() <= since {
            return false;
        }
        let tail = self.undo.split_off(since);
        let at = tail.last().map_or_else(SystemTime::now, |e| e.at);
        let by = tail.first().and_then(|e| e.by.clone()).filter(|b| tail.iter().all(|e| e.by.as_ref() == Some(b)));
        let mechanical = tail.iter().any(|e| e.mechanical);
        let mut summary = Summary::default();
        for e in &tail {
            summary.add(&e.summary);
        }
        let mut edits = Vec::new();
        for e in tail.into_iter().rev() {
            edits.extend(e.edits);
        }
        self.undo.push(Entry { name: name.to_string(), edits, at, summary, by, mechanical });
        true
    }

    pub fn discard_redo(&mut self) {
        self.redo.clear();
    }
}

fn touched<'a>(steps: impl Iterator<Item = &'a Entry>) -> Vec<crate::Prim> {
    let mut v: Vec<crate::Prim> = steps.flat_map(|e| e.edits.iter().map(Edit::prim)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

impl Entry {
    fn step(&self) -> Step<'_> {
        Step { name: &self.name, at: self.at, summary: &self.summary, by: self.by.as_deref(), mechanical: self.mechanical }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LatLon, Meta, Prim};

    #[test]
    fn each_step_says_what_it_did() {
        let mut ds = DataSet::new();
        let n = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let mut h = History::default();
        let new = ds.alloc_node(LatLon::from_degrees(0.0, 0.001));
        let mut c = Command::new("Add a bench");
        c.push(Edit::Flags { prim: Prim::Node(new), flags: crate::flags::MODIFIED });
        c.push(Edit::Tags { prim: Prim::Node(new), tags: ds.tags_with(Prim::Node(new), [("amenity", Some("bench"))]) });
        h.commit(&mut ds, c);
        let mut c = Command::new("Edit");
        c.push(Edit::Coord { node: n, coord: LatLon::from_degrees(0.0, 0.0001) });
        c.push(Edit::Tags { prim: Prim::Node(n), tags: ds.tags_with(Prim::Node(n), [("name", Some("Plaza"))]) });
        h.commit(&mut ds, c);
        let steps: Vec<_> = h.done_steps().collect();
        let (a, b) = (steps[0].summary, steps[1].summary);
        assert_eq!((a.created, a.moved, a.retagged), (1, 0, 0), "a new node isn't moved or retagged");
        assert_eq!(a.tags, [TagChange { key: "amenity".into(), old: None, new: Some("bench".into()) }]);
        assert_eq!((b.created, b.moved, b.retagged, b.touched.len()), (0, 1, 1, 1));
        assert_eq!(b.tags[0].new.as_deref(), Some("Plaza"));
        let at = steps[1].at;
        h.undo(&mut ds);
        assert_eq!(h.undone_steps().next().map(|s| (s.at, s.summary.moved)), Some((at, 1)));
        h.redo(&mut ds);
        assert_eq!(h.done_steps().last().map(|s| s.at), Some(at));
    }

    #[test]
    fn the_original_tags_are_before_the_first_change() {
        let mut ds = DataSet::new();
        let n = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let p = Prim::Node(n);
        let mut h = History::default();
        assert!(h.original_tags(p).is_none(), "nothing changed it");
        let mut c = Command::new("Tag");
        c.push(Edit::Tags { prim: p, tags: ds.tags_with(p, [("amenity", Some("bench"))]) });
        h.commit(&mut ds, c);
        let mut c = Command::new("Name");
        c.push(Edit::Tags { prim: p, tags: ds.tags_with(p, [("name", Some("Plaza"))]) });
        c.push(Edit::Tags { prim: p, tags: ds.tags_with(p, [("name", Some("Plaza Mayor"))]) });
        h.commit(&mut ds, c);
        assert!(h.original_tags(p).is_some_and(|t| t.is_empty()), "as loaded: no tags");
        h.undo(&mut ds);
        h.undo(&mut ds);
        assert!(h.original_tags(p).is_none(), "undone, it is as loaded");
        let start = ds.coord(n);
        for lon in [0.001, 0.002] {
            let mut c = Command::new("Move");
            c.push(Edit::Coord { node: n, coord: LatLon::from_degrees(0.0, lon) });
            h.commit(&mut ds, c);
        }
        assert_eq!(h.original_coord(n), Some(start));
    }

    #[test]
    fn recent_changes_give_both_sides_of_a_move() {
        let mut ds = DataSet::new();
        let n = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let mut h = History::default();
        let mut c = Command::new("Move");
        c.push(Edit::Coord { node: n, coord: LatLon::from_degrees(0.0, 0.001) });
        h.commit(&mut ds, c);
        assert_eq!(h.recent_changes(1, true), (vec![Prim::Node(n)], vec![LatLon::from_degrees(0.0, 0.0)]));
        h.undo(&mut ds);
        assert_eq!(h.recent_changes(1, false), (vec![Prim::Node(n)], vec![LatLon::from_degrees(0.0, 0.001)]));
        assert_eq!(h.recent_changes(1, true), (vec![], vec![]));
    }

    #[test]
    fn steps_say_who_made_them() {
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let mut h = History::default();
        let tag = |ds: &mut DataSet, n, v| {
            let mut c = Command::new("Tag");
            c.push(Edit::Tags { prim: Prim::Node(n), tags: ds.tags_with(Prim::Node(n), [("name", Some(v))]) });
            c
        };
        let c = tag(&mut ds, a, "x");
        h.commit(&mut ds, c);
        let c = tag(&mut ds, b, "y");
        h.commit_by(&mut ds, c, Some("agent".into()));
        assert_eq!(h.done_steps().map(|s| s.by).collect::<Vec<_>>(), [None, Some("agent")]);
        assert_eq!(h.agents(), ["agent"]);
        assert_eq!(h.last_by(), (Some("agent"), None));
        assert_eq!(h.touched_by_agents(), [Prim::Node(b)]);
        assert_eq!((h.touched_by_user(), h.touched_by_agent("agent")), (vec![Prim::Node(a)], vec![Prim::Node(b)]));
        assert_eq!(h.agent_steps("agent"), (1, 1), "its one step is the last");
        let c = tag(&mut ds, a, "w");
        h.commit(&mut ds, c);
        assert_eq!(h.agent_steps("agent"), (1, 0), "the user's came after it");
        h.undo(&mut ds);
        h.undo(&mut ds);
        assert_eq!(h.last_by(), (None, Some("agent")));
        assert!(h.touched_by_agents().is_empty(), "only applied steps count");
        h.redo(&mut ds);
        let c = tag(&mut ds, b, "z");
        h.commit_by(&mut ds, c, Some("agent".into()));
        h.squash(1, "batch");
        assert_eq!(h.last_by().0, Some("agent"));
        h.squash(0, "all");
        assert_eq!(h.last_by().0, None, "mixed with the user's");
        assert_eq!(h.changed_since(0), (2, Some("all")));
        assert_eq!(h.changed_since(1).0, 0);
    }

    #[test]
    fn steps_made_at_once_are_marked() {
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let mut h = History::default();
        let tag = |ds: &mut DataSet, n, v| {
            let mut c = Command::new("Tag");
            c.push(Edit::Tags { prim: Prim::Node(n), tags: ds.tags_with(Prim::Node(n), [("name", Some(v))]) });
            c
        };
        let c = tag(&mut ds, a, "x");
        h.commit(&mut ds, c);
        assert!(h.touched_automatically().is_empty(), "a step is the user's own by default");
        let c = tag(&mut ds, b, "y");
        h.commit(&mut ds, c);
        h.mark_mechanical();
        assert_eq!(h.touched_automatically(), [Prim::Node(b)], "only the marked step");
        h.undo(&mut ds);
        assert!(h.touched_automatically().is_empty());
        h.redo(&mut ds);
        assert_eq!(h.touched_automatically(), [Prim::Node(b)]);
        h.squash(0, "batch");
        assert_eq!(h.touched_automatically(), [Prim::Node(a), Prim::Node(b)]);
    }

    #[test]
    fn a_base_keeps_who_made_the_steps() {
        let mut ds = DataSet::new();
        let [a, b, c, d] = [1, 2, 3, 4].map(|id| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0)));
        ds.finish_load();
        let mut h = History::default();
        let tag = |ds: &mut DataSet, name: &str, n, v| {
            let mut c = Command::new(name);
            c.push(Edit::Tags { prim: Prim::Node(n), tags: ds.tags_with(Prim::Node(n), [("name", Some(v))]) });
            c.push(Edit::Flags { prim: Prim::Node(n), flags: crate::flags::MODIFIED });
            c
        };
        let cmd = tag(&mut ds, "Tag", a, "x");
        h.commit(&mut ds, cmd);
        assert!(h.base_of(&ds).steps.is_empty(), "all the user's: nothing to say");
        let cmd = tag(&mut ds, "Replace", b, "y");
        h.commit(&mut ds, cmd);
        h.mark_mechanical();
        let cmd = tag(&mut ds, "Tag", c, "z");
        h.commit_by(&mut ds, cmd, Some("agent".into()));
        let cmd = tag(&mut ds, "Replace", d, "w");
        h.commit(&mut ds, cmd);
        h.mark_mechanical();
        h.undo(&mut ds);
        let mut next = History::default();
        next.set_base(h.base_of(&ds));
        let says = |h: &History| (h.touched_by_user(), h.touched_by_agents(), h.touched_automatically(), h.mechanical_names().join(","), h.agents().join(","));
        assert_eq!(says(&next), says(&h));
        assert_eq!(says(&next), (vec![Prim::Node(a), Prim::Node(b)], vec![Prim::Node(c)], vec![Prim::Node(b), Prim::Node(c)], "Replace".into(), "agent".into()));
        assert!(!next.can_undo() && next.touched_since(0).is_empty());
        assert!(next.agent_steps("agent") == (0, 0) && next.agent_has_past_steps("agent") && !h.agent_has_past_steps("agent"));
        let cmd = tag(&mut ds, "Replace", d, "w");
        next.commit(&mut ds, cmd);
        next.mark_mechanical();
        assert_eq!(next.touched_automatically(), [b, c, d].map(Prim::Node));
        assert_eq!(next.base_of(&ds).steps.len(), 3, "the user's, the replacements, the agent's");
        let m = ds.meta(Prim::Node(c)).flags & !crate::flags::MODIFIED;
        ds.apply_all(vec![Edit::Flags { prim: Prim::Node(c), flags: m }]);
        assert!(next.base_of(&ds).steps.iter().all(|s| s.by.is_none()));
    }

    #[test]
    fn a_download_after_undo_drops_the_redo_steps() {
        let load = |ver: u32, name: &str| {
            let mut ds = DataSet::new();
            let t = ds.make_tags([("name", name)]);
            ds.load_node(Meta { id: 1, version: ver, ..Default::default() }, t, LatLon::from_degrees(0.0, 0.0));
            ds.finish_load();
            ds
        };
        let mut ds = load(1, "A");
        let n = Prim::Node(ds.find_node(1).unwrap());
        let mut h = History::default();
        let mut c = Command::new("Rename");
        c.push(Edit::Tags { prim: n, tags: ds.tags_with(n, [("name", Some("Mine"))]) });
        h.commit(&mut ds, c);
        h.undo(&mut ds);
        assert!(h.can_redo_on(&ds));
        ds.merge(&load(2, "Theirs"));
        assert_eq!(ds.tag(n, "name"), Some("Theirs"));
        assert!(!h.can_redo_on(&ds));
        assert_eq!(h.redo(&mut ds), None);
        assert_eq!((ds.tag(n, "name"), ds.meta(n).is_modified()), (Some("Theirs"), false));
        let mut c = Command::new("Rename");
        c.push(Edit::Tags { prim: n, tags: ds.tags_with(n, [("name", Some("Mine"))]) });
        h.commit(&mut ds, c);
        h.undo(&mut ds);
        ds.merge(&load(2, "Theirs"));
        assert_eq!(h.redo(&mut ds).as_deref(), Some("Rename"));
    }

    #[test]
    fn squashed_steps_undo_and_redo_as_one() {
        let mut ds = DataSet::new();
        let n = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let mut h = History::default();
        let set = |ds: &mut DataSet, v: &str| {
            let mut c = Command::new(v);
            c.push(Edit::Tags { prim: Prim::Node(n), tags: ds.tags_with(Prim::Node(n), [("name", Some(v))]) });
            c
        };
        let c = set(&mut ds, "a");
        h.commit(&mut ds, c);
        let mark = h.len_done();
        for v in ["b", "c", "d"] {
            let c = set(&mut ds, v);
            h.commit(&mut ds, c);
        }
        assert!(h.squash(mark, "batch"));
        assert_eq!(h.done().collect::<Vec<_>>(), ["a", "batch"]);
        assert_eq!(ds.tag(Prim::Node(n), "name"), Some("d"));
        h.undo(&mut ds);
        assert_eq!(ds.tag(Prim::Node(n), "name"), Some("a"));
        h.redo(&mut ds);
        assert_eq!(ds.tag(Prim::Node(n), "name"), Some("d"));
        assert!(!h.squash(h.len_done(), "nothing"));
    }
}

#[cfg(test)]
mod props {
    use crate::testkit::props::{command, config, edits, osm_data, walk_history};
    use crate::{Command, DataSet};
    use proptest::prelude::*;

    type Make = Box<dyn FnOnce(&mut DataSet) -> Option<Command>>;

    proptest! {
        #![proptest_config(config())]

        #[test]
        fn edits_undone_and_redone_give_each_state_back(data in osm_data(), commands in edits(), stops in prop::collection::vec(any::<usize>(), 0..6)) {
            let mut ds = data.build();
            let makes = commands.into_iter().map(|ops| Box::new(move |ds: &mut DataSet| Some(command(ds, &ops))) as Make);
            walk_history(&mut ds, makes, &stops)?;
        }
    }
}
