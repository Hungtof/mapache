use std::sync::Arc;

use rustc_hash::FxHashSet;

use crate::query::Query;
use crate::{DataSet, OsmId, Prim};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Visibility {
    Normal,
    Dimmed,
    Hidden,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FilterMode {
    Hide,
    Dim,
}

impl FilterMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "hide" => Some(FilterMode::Hide),
            "dim" => Some(FilterMode::Dim),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            FilterMode::Hide => "hide",
            FilterMode::Dim => "dim",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Filter {
    pub text: String,
    query: Query,
    pub mode: FilterMode,
    pub invert: bool,
    pub enabled: bool,
}

impl Filter {
    pub fn new(text: &str, mode: FilterMode, invert: bool) -> Result<Self, String> {
        Ok(Filter { text: text.trim().to_string(), query: Query::parse(text)?, mode, invert, enabled: true })
    }
}

pub fn is_bridge(ds: &DataSet, p: Prim) -> bool {
    ds.tag(p, "bridge").is_some_and(|v| v != "no")
}

pub fn is_tunnel(ds: &DataSet, p: Prim) -> bool {
    ds.tag(p, "tunnel").is_some_and(|v| v != "no")
}

pub fn is_underground(ds: &DataSet, p: Prim) -> bool {
    is_tunnel(ds, p) && ds.tag(p, "tunnel") != Some("building_passage")
}

pub fn level(ds: &DataSet, p: Prim) -> i32 {
    if let Some(l) = ds.layer(p) {
        return l;
    }
    if !matches!(p, Prim::Way(_)) {
        return 0;
    }
    if is_bridge(ds, p) {
        1
    } else if is_underground(ds, p) {
        -1
    } else {
        0
    }
}

#[derive(Clone, Debug, Default)]
pub struct FilterSet {
    pub filters: Vec<Filter>,
    pub hidden_levels: Vec<i32>,
    pub only: Arc<[OsmId]>,
    pub off: bool,
}

impl FilterSet {
    pub fn is_active(&self) -> bool {
        !self.only.is_empty() || (!self.off && self.any_set())
    }

    pub fn any_set(&self) -> bool {
        !self.hidden_levels.is_empty() || self.filters.iter().any(|f| f.enabled)
    }

    pub fn focus_size(&self, ds: &DataSet) -> usize {
        if self.only.is_empty() {
            return 0;
        }
        ds.focus_set(&self.only, || Self::focus_objects(ds, &self.only)).len()
    }

    fn focus_objects(ds: &DataSet, only: &[OsmId]) -> FxHashSet<Prim> {
        let mut set = FxHashSet::default();
        let add = |set: &mut FxHashSet<Prim>, p: Prim| {
            set.insert(p);
            if let Prim::Way(w) = p {
                set.extend(ds.way(w).nodes.iter().map(|&n| Prim::Node(n)));
            }
        };
        for &id in only {
            let Some(p) = ds.find(id) else { continue };
            add(&mut set, p);
            let Prim::Relation(r) = p else { continue };
            if !ds.is_live(p) {
                continue;
            }
            for m in ds.members_deep(r) {
                add(&mut set, m);
            }
        }
        set
    }

    pub fn visibility(&self, ds: &DataSet, p: Prim) -> Visibility {
        if !self.only.is_empty() && !ds.focus_set(&self.only, || Self::focus_objects(ds, &self.only)).contains(&p) {
            return Visibility::Hidden;
        }
        self.visibility_apart_from_focus(ds, p)
    }

    pub fn visibility_apart_from_focus(&self, ds: &DataSet, p: Prim) -> Visibility {
        if self.off {
            return Visibility::Normal;
        }
        if !self.hidden_levels.is_empty() && self.hidden_levels.contains(&level(ds, p)) {
            return Visibility::Hidden;
        }
        let mut v = Visibility::Normal;
        for f in self.filters.iter().filter(|f| f.enabled) {
            if Self::matches(f, ds, p) != f.invert {
                let e = match f.mode {
                    FilterMode::Hide => Visibility::Hidden,
                    FilterMode::Dim => Visibility::Dimmed,
                };
                v = v.max(e);
                if v == Visibility::Hidden {
                    break;
                }
            }
        }
        v
    }

    fn matches(f: &Filter, ds: &DataSet, p: Prim) -> bool {
        if f.query.matches(ds, p) {
            return true;
        }
        let Prim::Node(n) = p else { return false };
        f.invert && !f.query.asks_edits() && ds.parent_ways(n).into_iter().any(|w| f.query.matches(ds, Prim::Way(w)))
    }

    pub fn shows_edits(&self) -> bool {
        !self.off && self.filters.iter().any(|f| f.enabled && f.invert && f.query.asks_edits())
    }

    pub fn pickable(&self, ds: &DataSet, p: Prim) -> bool {
        if !self.is_active() {
            return true;
        }
        if let Prim::Node(n) = p
            && ds.tags(p).is_empty() && !ds.is_standalone(n)
        {
            return ds.parent_ways(n).into_iter().any(|w| self.visibility(ds, Prim::Way(w)) == Visibility::Normal);
        }
        self.visibility(ds, p) == Visibility::Normal
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{LatLon, Meta};

    #[test]
    fn focus_shows_a_superroute_all_the_way_down() {
        let mut b = crate::testkit::Builder::new();
        let p: Vec<_> = (0..4).map(|i| b.point(0.0, f64::from(i) * 0.001)).collect();
        let way = Prim::Way(b.way(&[p[0], p[1]], &[]));
        let other = Prim::Way(b.way(&[p[2], p[3]], &[]));
        let route = Prim::Relation(b.rel(&[(way, "")], &[("type", "route")]));
        let inner = Prim::Relation(b.rel(&[(route, ""), (way, "")], &[("type", "superroute")]));
        let top = b.rel(&[(inner, "")], &[("type", "superroute")]);
        let mut ds = b.done();
        let mut members = ds.relation(top).members.clone();
        members.push(crate::Member { prim: Prim::Relation(top), role: crate::Sym::EMPTY });
        ds.apply_all(vec![crate::Edit::Members { rel: top, members }]);
        assert_eq!(ds.members_deep(top), [inner, route, way]);
        let f = FilterSet { only: vec![ds.osm_id(Prim::Relation(top))].into(), ..Default::default() };
        assert_eq!(f.visibility(&ds, way), Visibility::Normal);
        assert_eq!(f.visibility(&ds, Prim::Node(p[1])), Visibility::Normal);
        assert_eq!(f.visibility(&ds, other), Visibility::Hidden);
    }

    #[test]
    fn a_building_passage_is_at_ground_level() {
        let mut b = crate::testkit::Builder::new();
        let (x, y) = (b.point(0.0, 0.0), b.point(0.0, 0.001));
        let ways = [("bridge", "yes"), ("tunnel", "yes"), ("tunnel", "building_passage"), ("tunnel", "no")].map(|t| b.way(&[x, y], &[("highway", "service"), t]));
        let ds = b.done();
        let levels = ways.map(|w| level(&ds, Prim::Way(w)));
        assert_eq!(levels, [1, -1, 0, 0]);
        assert!(is_tunnel(&ds, Prim::Way(ways[2])), "still a tunnel: it passes under something");
    }

    #[test]
    fn hide_dim_and_invert() {
        let mut ds = DataSet::new();
        let t = ds.make_tags([("building", "yes")]);
        let a = ds.load_node(Meta { id: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(Meta { id: 2, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.1));
        let house = ds.load_way(Meta { id: 3, ..Default::default() }, t, vec![a, b]);
        let r = ds.make_tags([("highway", "residential")]);
        let road = ds.load_way(Meta { id: 4, ..Default::default() }, r, vec![a, b]);
        ds.finish_load();
        let mut f = FilterSet::default();
        f.filters.push(Filter::new("building", FilterMode::Hide, false).unwrap());
        assert_eq!(f.visibility(&ds, Prim::Way(house)), Visibility::Hidden);
        assert_eq!(f.visibility(&ds, Prim::Way(road)), Visibility::Normal);
        assert!(f.pickable(&ds, Prim::Node(a)));
        f.filters[0] = Filter::new("highway", FilterMode::Dim, true).unwrap();
        assert_eq!(f.visibility(&ds, Prim::Way(house)), Visibility::Dimmed);
        assert_eq!(f.visibility(&ds, Prim::Way(road)), Visibility::Normal);
        f.filters[0].enabled = false;
        assert_eq!(f.visibility(&ds, Prim::Way(house)), Visibility::Normal);
        f.filters[0].enabled = true;
        f.hidden_levels = vec![0];
        f.off = true;
        assert!(!f.is_active() && f.any_set());
        assert_eq!(f.visibility(&ds, Prim::Way(house)), Visibility::Normal);
        f.only = [ds.osm_id(Prim::Way(road))].into();
        assert!(f.is_active());
        assert_eq!(f.visibility(&ds, Prim::Way(house)), Visibility::Hidden);
    }

    #[test]
    fn only_roads_keeps_what_is_on_them() {
        let mut b = crate::testkit::Builder::new();
        let a = b.point(0.0, 0.0);
        let bump = b.node(0.0, 0.001, &[("traffic_calming", "bump")]);
        let fixme = b.node(0.0, 0.002, &[("fixme", "check")]);
        let crossing = b.node(0.0, 0.003, &[("highway", "crossing")]);
        let e = b.point(0.0, 0.004);
        let road = b.way(&[a, bump, fixme, crossing, e], &[("highway", "residential")]);
        let (f1, f2) = (b.point(-0.001, 0.003), b.point(0.001, 0.003));
        let path = b.way(&[f1, crossing, f2], &[("highway", "footway")]);
        let bench = b.node(0.0005, 0.001, &[("amenity", "bench")]);
        let (h1, h2) = (b.point(0.002, 0.0), b.point(0.003, 0.001));
        let corner = b.node(0.002, 0.001, &[("entrance", "yes")]);
        let house = b.way(&[h1, corner, h2, h1], &[("building", "yes")]);
        let mut ds = b.done();
        let mut f = FilterSet::default();
        f.filters.push(Filter::new("highway", FilterMode::Hide, true).unwrap());
        for p in [Prim::Way(road), Prim::Node(bump), Prim::Node(fixme), Prim::Node(crossing)] {
            assert_eq!(f.visibility(&ds, p), Visibility::Normal, "{p:?}");
            assert!(f.pickable(&ds, p), "{p:?}");
        }
        for p in [Prim::Node(bench), Prim::Way(house), Prim::Node(corner)] {
            assert_eq!(f.visibility(&ds, p), Visibility::Hidden, "{p:?}");
        }
        f.filters[0] = Filter::new("highway=footway", FilterMode::Hide, false).unwrap();
        assert_eq!(f.visibility(&ds, Prim::Way(path)), Visibility::Hidden);
        assert_eq!(f.visibility(&ds, Prim::Node(crossing)), Visibility::Normal);
        assert_eq!(f.visibility(&ds, Prim::Node(bump)), Visibility::Normal);
        let tags = ds.tags_with(Prim::Way(road), [("name", Some("Main"))]);
        ds.apply_all(vec![crate::Edit::Tags { prim: Prim::Way(road), tags }]);
        f.filters[0] = Filter::new("modified", FilterMode::Hide, true).unwrap();
        assert_eq!(f.visibility(&ds, Prim::Way(road)), Visibility::Normal);
        assert_eq!(f.visibility(&ds, Prim::Node(bump)), Visibility::Hidden);
    }

    #[test]
    fn only_one_relation() {
        use crate::Member;
        let mut ds = DataSet::new();
        let n = |ds: &mut DataSet, id| ds.load_node(Meta { id, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, id as f64 * 0.001));
        let (a, b, c, d) = (n(&mut ds, 1), n(&mut ds, 2), n(&mut ds, 3), n(&mut ds, 4));
        let inside = ds.load_way(Meta { id: 10, ..Default::default() }, Default::default(), vec![a, b]);
        let outside = ds.load_way(Meta { id: 11, ..Default::default() }, Default::default(), vec![c, d]);
        let role = ds.intern("");
        let r = ds.load_relation(Meta { id: 5, ..Default::default() }, Default::default(), vec![Member { prim: Prim::Way(inside), role }]);
        ds.finish_load();
        let f = FilterSet { filters: Vec::new(), only: vec![ds.osm_id(Prim::Relation(r))].into(), ..Default::default() };
        assert!(f.is_active());
        assert_eq!(f.focus_size(&ds), 4, "one in focus, four shown: it, its way and the way's nodes");
        assert_eq!(FilterSet::default().focus_size(&ds), 0);
        for p in [Prim::Relation(r), Prim::Way(inside), Prim::Node(a), Prim::Node(b)] {
            assert_eq!(f.visibility(&ds, p), Visibility::Normal, "{p:?}");
        }
        for p in [Prim::Way(outside), Prim::Node(c)] {
            assert_eq!(f.visibility(&ds, p), Visibility::Hidden, "{p:?}");
        }
        assert!(f.pickable(&ds, Prim::Node(a)) && !f.pickable(&ds, Prim::Node(d)));
        let f = FilterSet { filters: Vec::new(), only: vec![ds.osm_id(Prim::Way(outside))].into(), ..Default::default() };
        for p in [Prim::Way(outside), Prim::Node(c), Prim::Node(d)] {
            assert_eq!(f.visibility(&ds, p), Visibility::Normal, "{p:?}");
        }
        for p in [Prim::Way(inside), Prim::Node(a), Prim::Relation(r)] {
            assert_eq!(f.visibility(&ds, p), Visibility::Hidden, "{p:?}");
        }
        let f = FilterSet { filters: Vec::new(), only: vec![ds.osm_id(Prim::Node(a))].into(), ..Default::default() };
        assert_eq!(f.visibility(&ds, Prim::Node(a)), Visibility::Normal);
        assert_eq!(f.visibility(&ds, Prim::Way(inside)), Visibility::Hidden);
    }

    #[test]
    fn levels_hidden() {
        use crate::{LatLon, Meta};
        let mut ds = DataSet::new();
        let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, 0.001));
        let way = |ds: &mut DataSet, id, tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            Prim::Way(ds.load_way(Meta { id, version: 1, ..Default::default() }, t, vec![a, b]))
        };
        let metro = way(&mut ds, 10, &[("railway", "subway"), ("tunnel", "yes")]);
        let deep = way(&mut ds, 11, &[("railway", "subway"), ("layer", "-2")]);
        let road = way(&mut ds, 12, &[("highway", "primary")]);
        let bridge = way(&mut ds, 13, &[("highway", "primary"), ("bridge", "yes")]);
        ds.finish_load();
        assert_eq!([metro, deep, road, bridge].map(|p| level(&ds, p)), [-1, -2, 0, 1]);
        let f = FilterSet { hidden_levels: vec![-1, -2], ..Default::default() };
        assert!(f.is_active());
        assert_eq!(f.visibility(&ds, metro), Visibility::Hidden);
        assert_eq!(f.visibility(&ds, deep), Visibility::Hidden);
        assert_eq!(f.visibility(&ds, road), Visibility::Normal);
        assert_eq!(f.visibility(&ds, bridge), Visibility::Normal);
    }
}
