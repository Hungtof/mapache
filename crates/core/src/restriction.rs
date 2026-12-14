use rustc_hash::FxHashSet;

use crate::{DataSet, NodeIdx, Prim, RelIdx};

pub fn is_restriction(ds: &DataSet, r: RelIdx) -> bool {
    ds.tag(Prim::Relation(r), "type").is_some_and(|t| t == "restriction" || t.starts_with("restriction:"))
}

pub fn is_from_via_to(ds: &DataSet, r: RelIdx) -> bool {
    is_restriction(ds, r) || ds.tag(Prim::Relation(r), "type") == Some("connectivity")
}

pub fn via_nodes(ds: &DataSet, r: RelIdx) -> FxHashSet<NodeIdx> {
    let mut out = FxHashSet::default();
    for m in &ds.relation(r).members {
        if ds.str(m.role) != "via" {
            continue;
        }
        match m.prim {
            Prim::Node(n) => {
                out.insert(n);
            }
            Prim::Way(w) => out.extend(ds.way(w).nodes.iter().copied()),
            Prim::Relation(_) => {}
        }
    }
    out
}
