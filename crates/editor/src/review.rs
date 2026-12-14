use std::collections::BTreeMap;

use mapache_core::{Changes, DataSet, Prim};
use mapache_presets::PresetIndex;
use rustc_hash::FxHashSet;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Created,
    Modified,
    Deleted,
}

impl ChangeKind {
    pub fn verb(self) -> &'static str {
        match self {
            ChangeKind::Created => "added",
            ChangeKind::Modified => "edited",
            ChangeKind::Deleted => "deleted",
        }
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct ChangeItem {
    #[serde(skip)]
    pub prim: Prim,
    pub id: String,
    pub kind: ChangeKind,
    pub label: String,
    pub name: Option<String>,
    pub geometry_only: bool,
    pub nodes_added: usize,
    pub nodes_moved: usize,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Review {
    pub items: Vec<ChangeItem>,
    pub counts: (usize, usize, usize),
    pub comment: String,
}

impl Review {
    pub fn listed(&self) -> (usize, usize, usize) {
        let n = |k: ChangeKind| self.items.iter().filter(|i| i.kind == k).count();
        (n(ChangeKind::Created), n(ChangeKind::Modified), n(ChangeKind::Deleted))
    }
}

fn label(ds: &DataSet, presets: &PresetIndex, p: Prim) -> String {
    match presets.match_prim(ds, p) {
        Some(r) => presets.get(r).name.clone(),
        None => match p {
            Prim::Node(_) => "Point".into(),
            Prim::Way(w) if ds.way(w).is_closed() => "Area".into(),
            Prim::Way(_) => "Line".into(),
            Prim::Relation(_) => "Relation".into(),
        },
    }
}

fn is_vertex(ds: &DataSet, p: Prim) -> bool {
    match p {
        Prim::Node(n) => ds.tags(p).is_empty() && !ds.parent_ways(n).is_empty(),
        _ => false,
    }
}

fn listed(ds: &DataSet, changes: &Changes) -> Vec<(Prim, ChangeKind, bool)> {
    let mut out = Vec::new();
    let mut seen: FxHashSet<Prim> = FxHashSet::default();
    let mut push = |p: Prim, kind: ChangeKind, geometry_only: bool, out: &mut Vec<(Prim, ChangeKind, bool)>| {
        if seen.insert(p) {
            out.push((p, kind, geometry_only));
        }
    };
    for &p in &changes.created {
        if !is_vertex(ds, p) {
            push(p, ChangeKind::Created, false, &mut out);
        }
    }
    for &p in &changes.modified {
        if !is_vertex(ds, p) {
            push(p, ChangeKind::Modified, false, &mut out);
        }
    }
    for &p in changes.modified.iter().chain(&changes.created) {
        if let Prim::Node(n) = p
            && is_vertex(ds, p)
        {
            for w in ds.parent_ways(n) {
                let wp = Prim::Way(w);
                if !ds.meta(wp).is_new() && ds.is_live(wp) {
                    push(wp, ChangeKind::Modified, true, &mut out);
                }
            }
        }
    }
    for &p in &changes.deleted {
        if !(matches!(p, Prim::Node(_)) && ds.tags(p).is_empty()) {
            push(p, ChangeKind::Deleted, false, &mut out);
        }
    }
    out
}

pub fn listed_count(ds: &DataSet, changes: &Changes) -> usize {
    listed(ds, changes).len()
}

pub fn listed_among(ds: &DataSet, changes: &Changes, touched: &[Prim]) -> usize {
    let of = |v: &[Prim]| v.iter().copied().filter(|p| touched.binary_search(p).is_ok()).collect();
    listed_count(ds, &Changes { created: of(&changes.created), modified: of(&changes.modified), deleted: of(&changes.deleted) })
}

pub fn review(ds: &DataSet, presets: &PresetIndex, changes: &Changes) -> Review {
    let mut nodes: rustc_hash::FxHashMap<Prim, (usize, usize)> = Default::default();
    for (list, added) in [(&changes.created, true), (&changes.modified, false)] {
        for &p in list.iter() {
            if let Prim::Node(n) = p
                && is_vertex(ds, p)
            {
                for w in ds.parent_ways(n) {
                    let e = nodes.entry(Prim::Way(w)).or_default();
                    if added { e.0 += 1 } else { e.1 += 1 }
                }
            }
        }
    }
    let items: Vec<ChangeItem> = listed(ds, changes)
        .into_iter()
        .map(|(p, kind, geometry_only)| {
            let (nodes_added, nodes_moved) = nodes.get(&p).copied().unwrap_or_default();
            ChangeItem { prim: p, id: ds.osm_id(p).to_string(), kind, label: label(ds, presets, p), name: ds.tag(p, "name").map(str::to_string), geometry_only, nodes_added, nodes_moved }
        })
        .collect();
    let comment = suggest_comment_in(&items, &presets.lang);
    Review { items, counts: (changes.created.len(), changes.modified.len(), changes.deleted.len()), comment }
}

fn plural(n: usize, label: &str) -> String {
    let l = label.to_lowercase();
    if n == 1 {
        return format!("1 {l}");
    }
    let p = if l.ends_with('s') || l.ends_with("sh") || l.ends_with("ch") || l.ends_with('x') {
        format!("{l}es")
    } else if l.ends_with('y') && !l.ends_with("ay") && !l.ends_with("ey") && !l.ends_with("oy") {
        format!("{}ies", &l[..l.len() - 1])
    } else {
        format!("{l}s")
    };
    format!("{n} {p}")
}

pub fn suggest_comment_in(items: &[ChangeItem], lang: &str) -> String {
    if lang != "es" {
        return suggest_comment(items);
    }
    let mut parts = Vec::new();
    for (kind, v) in grouped(items) {
        let shown: Vec<String> = v.iter().take(3).map(|(l, n)| if *n == 1 { l.to_lowercase() } else { format!("{} ({n})", l.to_lowercase()) }).collect();
        let rest: usize = v.iter().skip(3).map(|(_, n)| n).sum();
        let verb = match kind {
            ChangeKind::Created => "añadidos",
            ChangeKind::Modified => "editados",
            ChangeKind::Deleted => "eliminados",
        };
        let mut s = format!("{verb}: {}", shown.join(", "));
        if rest > 0 {
            s.push_str(&format!(" y {rest} más"));
        }
        parts.push(s);
    }
    mapache_core::text::capitalize(&parts.join("; "))
}

fn grouped(items: &[ChangeItem]) -> Vec<(ChangeKind, Vec<(String, usize)>)> {
    let mut groups: BTreeMap<ChangeKind, BTreeMap<String, usize>> = BTreeMap::new();
    for i in items {
        *groups.entry(i.kind).or_default().entry(i.label.clone()).or_default() += 1;
    }
    groups
        .into_iter()
        .map(|(kind, labels)| {
            let mut v: Vec<(String, usize)> = labels.into_iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
            (kind, v)
        })
        .collect()
}

pub fn suggest_comment(items: &[ChangeItem]) -> String {
    let mut parts = Vec::new();
    for (kind, v) in grouped(items) {
        let shown: Vec<String> = v.iter().take(3).map(|(l, n)| plural(*n, l)).collect();
        let rest: usize = v.iter().skip(3).map(|(_, n)| n).sum();
        let mut s = format!("{} {}", kind.verb(), shown.join(", "));
        if rest > 0 {
            s.push_str(&format!(" and {rest} more"));
        }
        parts.push(s);
    }
    mapache_core::text::capitalize(&parts.join("; "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nodes_added_to_a_polygon_list_the_polygon() {
        use mapache_core::{DataSet, Edit, LatLon, Meta, Prim};
        let mut ds = DataSet::new();
        let n: Vec<_> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001)].iter().enumerate().map(|(i, &(a, o))| ds.load_node(Meta { id: i as i64 + 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(a, o))).collect();
        let t = ds.make_tags([("landuse", "grass")]);
        let w = ds.load_way(Meta { id: 10, version: 1, ..Default::default() }, t, vec![n[0], n[1], n[2], n[0]]);
        ds.finish_load();
        let a = ds.alloc_node(LatLon::from_degrees(0.0, 0.0005));
        let b = ds.alloc_node(LatLon::from_degrees(0.0005, 0.001));
        let (ca, cb) = (ds.create_edit(Prim::Node(a)), ds.create_edit(Prim::Node(b)));
        ds.apply_all(vec![ca, cb, Edit::WayNodes { way: w, nodes: vec![n[0], a, n[1], b, n[2], n[0]] }, Edit::Coord { node: n[2], coord: LatLon::from_degrees(0.0011, 0.001) }]);
        let r = review(&ds, &PresetIndex::default(), &ds.changes());
        assert_eq!(r.counts, (2, 2, 0), "what is sent: the nodes too");
        assert_eq!(r.listed(), (0, 1, 0), "what is listed: the polygon");
        assert_eq!((r.items[0].nodes_added, r.items[0].nodes_moved), (2, 1));
        assert_eq!(listed_count(&ds, &ds.changes()), 1);
        assert_eq!(listed_among(&ds, &ds.changes(), &[]), 0);
        assert_eq!(listed_among(&ds, &ds.changes(), &[Prim::Node(n[2]), Prim::Node(a), Prim::Node(b)]), 1);
    }

    #[test]
    fn spanish_comment_lists_names_with_counts() {
        let item = |kind, label: &str| ChangeItem {
            prim: mapache_core::Prim::Node(mapache_core::NodeIdx(0)),
            id: "n1".into(),
            kind,
            label: label.into(),
            name: None,
            geometry_only: false,
            nodes_added: 0,
            nodes_moved: 0,
        };
        let items = vec![item(ChangeKind::Created, "Edificio"), item(ChangeKind::Created, "Edificio"), item(ChangeKind::Created, "Banco"), item(ChangeKind::Modified, "Calle urbana")];
        assert_eq!(suggest_comment_in(&items, "es"), "Añadidos: edificio (2), banco; editados: calle urbana");
    }

    #[test]
    fn plurals() {
        assert_eq!(plural(1, "Building"), "1 building");
        assert_eq!(plural(3, "Bench"), "3 benches");
        assert_eq!(plural(2, "Residential Road"), "2 residential roads");
        assert_eq!(plural(2, "Pharmacy"), "2 pharmacies");
        assert_eq!(plural(2, "Driveway"), "2 driveways");
    }
}
