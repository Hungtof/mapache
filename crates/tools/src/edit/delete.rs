use mapache_core::{Command, DataSet, Edit, Prim, WayIdx};
use rustc_hash::FxHashSet;
use serde_json::Value;

use crate::util::remove_nodes_from_way;
use crate::{Category, Output, Tool, ToolInfo};

pub struct Delete;

impl Tool for Delete {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "delete",
            icon: "delete",
            name: "Delete",
            description: "Delete the selection and clean up anything left orphaned",
            category: Category::Edit,
            shortcut: Some("Delete"),
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if sel.iter().any(|&p| ds.is_live(p)) {
            Ok(())
        } else {
            Err("Select something to delete".into())
        }
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        let mut deleted: FxHashSet<Prim> = sel.iter().copied().filter(|&p| ds.is_live(p)).collect();
        let mut cmd = Command::new(mapache_core::text::trn("Delete {n} object", "Delete {n} objects", deleted.len()));

        let mut touched_ways: FxHashSet<WayIdx> = FxHashSet::default();
        for &p in &deleted {
            if let Prim::Node(n) = p {
                touched_ways.extend(ds.parent_ways(n));
            }
        }
        let mut way_edits = Vec::new();
        for w in touched_ways {
            if deleted.contains(&Prim::Way(w)) {
                continue;
            }
            let removed = |n| deleted.contains(&Prim::Node(n));
            match remove_nodes_from_way(&ds.way(w).nodes, &removed) {
                Some(nodes) => way_edits.push(Edit::WayNodes { way: w, nodes }),
                None => {
                    deleted.insert(Prim::Way(w));
                }
            }
        }

        let deleted_ways: Vec<WayIdx> = deleted
            .iter()
            .filter_map(|p| p.way())
            .collect();
        for &w in &deleted_ways {
            for &n in &ds.way(w).nodes {
                let orphan = ds.node_free(n, |pw| deleted.contains(&Prim::Way(pw)));
                if orphan {
                    deleted.insert(Prim::Node(n));
                }
            }
        }

        let mut rels = FxHashSet::default();
        for &p in &deleted {
            rels.extend(ds.relations_of(p).iter().copied());
        }
        for r in rels {
            if deleted.contains(&Prim::Relation(r)) {
                continue;
            }
            let members = ds
                .relation(r)
                .members
                .iter()
                .copied()
                .filter(|m| !deleted.contains(&m.prim))
                .collect();
            cmd.push(Edit::Members { rel: r, members });
        }

        cmd.edits.extend(way_edits);
        let mut order: Vec<Prim> = deleted.into_iter().collect();
        order.sort();
        for p in order {
            cmd.push(ds.delete_edit(p));
        }
        Ok(Output { command: cmd, select: Some(vec![]) })
    }
}

pub struct DropDeleted;

impl DropDeleted {
    fn edits(ds: &DataSet, sel: &[Prim]) -> Vec<Edit> {
        let gone = |p: Prim| ds.meta(p).is_deleted();
        sel.iter()
            .copied()
            .filter(|&p| ds.is_live(p))
            .filter_map(|p| match p {
                Prim::Way(w) => {
                    let nodes = &ds.way(w).nodes;
                    let removed = |n| gone(Prim::Node(n));
                    nodes.iter().any(|&n| removed(n)).then(|| remove_nodes_from_way(nodes, &removed)).flatten().map(|nodes| Edit::WayNodes { way: w, nodes })
                }
                Prim::Relation(r) => {
                    let members = &ds.relation(r).members;
                    members.iter().any(|m| gone(m.prim)).then(|| Edit::Members { rel: r, members: members.iter().copied().filter(|m| !gone(m.prim)).collect() })
                }
                Prim::Node(_) => None,
            })
            .collect()
    }
}

impl Tool for DropDeleted {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "drop_deleted",
            icon: "unlink",
            name: "Remove deleted objects",
            description: "Take the deleted objects out of the selected ways and relations that still list them",
            category: Category::Panel,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        if Self::edits(ds, sel).is_empty() {
            Err("Nothing selected lists deleted objects".into())
        } else {
            Ok(())
        }
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        self.check(ds, sel)?;
        let mut cmd = Command::new("Remove deleted objects");
        cmd.edits.extend(Self::edits(ds, sel));
        let live = sel.iter().copied().filter(|&p| ds.is_live(p)).collect();
        Ok(Output { command: cmd, select: Some(live) })
    }
}

pub struct Purge;

impl Purge {
    fn selected(ds: &DataSet, sel: &[Prim]) -> Result<FxHashSet<Prim>, String> {
        let out: FxHashSet<Prim> = sel.iter().copied().filter(|&p| ds.is_live(p)).collect();
        if out.is_empty() {
            return Err("Select something to purge".into());
        }
        for &p in sel.iter().filter(|&&p| ds.is_live(p)) {
            let ways = p.node().into_iter().flat_map(|n| ds.ways_of(n)).map(Prim::Way);
            let user = ds.relations_of(p).iter().map(|&r| Prim::Relation(r)).chain(ways).find(|u| !out.contains(u));
            if let Some(u) = user {
                return Err(format!("{0} uses {1}. Select it too, or delete instead", ds.osm_id(u), ds.osm_id(p)));
            }
        }
        Ok(out)
    }

    fn targets(ds: &DataSet, sel: &[Prim]) -> Result<FxHashSet<Prim>, String> {
        let mut out = Self::selected(ds, sel)?;
        let ways: Vec<WayIdx> = out.iter().filter_map(|p| p.way()).collect();
        for w in ways {
            for &n in &ds.way(w).nodes {
                if out.contains(&Prim::Node(n)) {
                    continue;
                }
                let only_here = ds.node(n).tags.is_empty()
                    && ds.relations_of(Prim::Node(n)).iter().all(|r| out.contains(&Prim::Relation(*r)))
                    && ds.ways_of(n).all(|pw| out.contains(&Prim::Way(pw)));
                if only_here {
                    out.insert(Prim::Node(n));
                }
            }
        }
        Ok(out)
    }
}

impl Tool for Purge {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            id: "purge",
            icon: "eraser",
            name: "Purge",
            description: "Take the selection out of this layer without deleting it on OSM. Nothing about it is uploaded and your edits to it are dropped",
            category: Category::Edit,
            shortcut: None,
            params: vec![],
        }
    }

    fn check(&self, ds: &DataSet, sel: &[Prim]) -> Result<(), String> {
        Self::selected(ds, sel).map(|_| ())
    }

    fn run(&self, ds: &mut DataSet, sel: &[Prim], _: &Value) -> Result<Output, String> {
        let mut order: Vec<Prim> = Self::targets(ds, sel)?.into_iter().collect();
        order.sort();
        let mut cmd = Command::new(mapache_core::text::trn("Purge {n} object", "Purge {n} objects", order.len()));
        for p in order {
            cmd.push(Edit::Flags { prim: p, flags: (ds.meta(p).flags | mapache_core::flags::DELETED) & !mapache_core::flags::MODIFIED });
        }
        Ok(Output { command: cmd, select: Some(vec![]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::*;
    use mapache_core::History;

    #[test]
    fn deleting_a_way_removes_orphans_but_keeps_shared() {
        let mut b = B::new();
        let (a, c, d, e) = (b.point(0.0, 0.0), b.point(0.0, 0.001), b.point(0.001, 0.001), b.point(0.002, 0.0));
        let w1 = b.way(&[a, c, d], &[("highway", "path")]);
        let w2 = b.way(&[d, e], &[("highway", "path")]);
        let mut ds = b.done();
        let out = Delete.run(&mut ds, &[w(w1)], &Value::Null).unwrap();
        let mut h = History::default();
        h.commit(&mut ds, out.command);
        assert!(!ds.is_live(w(w1)));
        assert!(!ds.is_live(n(a)) && !ds.is_live(n(c)));
        assert!(ds.is_live(n(d)), "shared with w2");
        assert!(ds.is_live(w(w2)));
        h.undo(&mut ds);
        assert!(ds.is_live(w(w1)) && ds.is_live(n(a)));
    }

    #[test]
    fn deleted_nodes_a_way_still_uses_are_taken_out_unless_it_gets_too_short() {
        let mut b = B::new();
        let (a, c, d) = (b.point(0.0, 0.0), b.point(0.0, 0.001), b.point(0.0, 0.002));
        let w1 = b.way(&[a, c, d], &[("highway", "path")]);
        let w2 = b.way(&[a, c], &[("highway", "path")]);
        let mut ds = b.done();
        assert!(DropDeleted.check(&ds, &[w(w1)]).is_err(), "nothing deleted yet");
        let e = ds.delete_edit(n(c));
        ds.apply_all(vec![e]);
        let out = DropDeleted.run(&mut ds, &[w(w1), n(c)], &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.way(w1).nodes, [a, d]);
        assert_eq!(out.select, Some(vec![w(w1)]), "the deleted node isn't selected");
        assert!(DropDeleted.check(&ds, &[w(w2)]).is_err(), "w2 would keep one node: left as it is");
    }

    #[test]
    fn deleting_nodes_degenerates_way() {
        let mut b = B::new();
        let (a, c) = (b.point(0.0, 0.0), b.point(0.0, 0.001));
        let w1 = b.way(&[a, c], &[]);
        let mut ds = b.done();
        let out = Delete.run(&mut ds, &[n(a)], &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        assert!(!ds.is_live(w(w1)));
        assert!(!ds.is_live(n(c)), "orphan of the degenerated way");
    }

    #[test]
    fn purging_drops_edits_and_uploads_nothing() {
        let mut b = B::new();
        let (a, c, d) = (b.point(0.0, 0.0), b.point(0.0, 0.001), b.point(0.001, 0.001));
        let w1 = b.way(&[a, c], &[("highway", "path")]);
        let w2 = b.way(&[c, d], &[("highway", "path")]);
        let mut ds = b.done();
        ds.apply_all(vec![Edit::Coord { node: a, coord: mapache_core::LatLon::from_degrees(0.0, -0.0001) }]);
        assert_eq!(ds.changes().modified.len(), 1);
        assert!(Purge.check(&ds, &[n(c)]).unwrap_err().contains("uses"), "a node a kept way uses");
        let out = Purge.run(&mut ds, &[w(w1)], &Value::Null).unwrap();
        let mut h = History::default();
        h.commit(&mut ds, out.command);
        assert!(!ds.is_live(w(w1)) && !ds.is_live(n(a)));
        assert!(ds.is_live(n(c)) && ds.is_live(w(w2)));
        assert!(ds.changes().is_empty(), "nothing to upload: {:?}", ds.changes());
        h.undo(&mut ds);
        assert!(ds.is_live(w(w1)) && ds.changes().modified.len() == 1, "undo brings the edit back");
    }

    #[test]
    fn purging_what_a_relation_uses() {
        let mut b = B::new();
        let (a, c, d) = (b.point(0.0, 0.0), b.point(0.0, 0.001), b.point(0.001, 0.001));
        let w1 = b.way(&[a, c, d, a], &[]);
        let r = b.rel(&[(w(w1), "outer")], &[("type", "multipolygon"), ("building", "yes")]);
        let mut ds = b.done();
        let rel = Prim::Relation(r);
        assert!(Purge.check(&ds, &[w(w1)]).unwrap_err().contains("uses"));
        assert!(Purge.run(&mut ds, &[w(w1)], &Value::Null).is_err());
        assert!(Purge.check(&ds, &[w(w1), rel]).is_ok());
        let out = Purge.run(&mut ds, &[w(w1), rel], &Value::Null).unwrap();
        ds.apply_all(out.command.edits);
        assert!(!ds.is_live(rel) && !ds.is_live(w(w1)) && !ds.is_live(n(a)) && !ds.is_live(n(d)));
    }
}
