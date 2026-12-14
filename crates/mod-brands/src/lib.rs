pub mod checks;
pub mod data;
pub mod index;
pub mod places;
pub mod tools;

use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use mapache_core::{DataSet, Prim};
use mapache_editor::module::{BrandChange, BrandChoice, BrandForm, BrandKind, Inspector, Module, ModuleInfo};

pub use index::Index;

pub struct Brands;

static INDEX: RwLock<Option<Arc<Index>>> = RwLock::new(None);
static STATUS: RwLock<String> = RwLock::new(String::new());
static LAZY: Mutex<Option<PathBuf>> = Mutex::new(None);

pub fn set_index(index: Arc<Index>) {
    if let Ok(mut i) = INDEX.write() {
        *i = Some(index);
    }
}

pub fn index() -> Option<Arc<Index>> {
    if let Some(i) = INDEX.read().ok().and_then(|i| i.clone()) {
        return Some(i);
    }
    let mut lazy = LAZY.lock().ok()?;
    if let Some(i) = INDEX.read().ok().and_then(|i| i.clone()) {
        return Some(i);
    }
    let dir = lazy.take()?;
    match data::load(&dir) {
        Ok(i) => {
            let i = Arc::new(i);
            set_index(i.clone());
            Some(i)
        }
        Err(e) => {
            set_status(e);
            None
        }
    }
}

pub fn set_status(s: impl Into<String>) {
    if let Ok(mut st) = STATUS.write() {
        *st = s.into();
    }
}

fn status() -> String {
    STATUS.read().map(|s| s.clone()).unwrap_or_default()
}

pub fn load_lazily_from(dir: PathBuf) {
    if data::cached(&dir)
        && let Ok(mut l) = LAZY.lock()
    {
        *l = Some(dir);
    }
}

const LIKELY: &[&str] = &["shop", "amenity", "craft", "office", "healthcare", "tourism", "leisure"];

fn choice(it: &index::Item) -> BrandChoice {
    BrandChoice { id: it.id.clone(), name: it.name.clone(), kind: it.kind.label().into(), wikidata: it.wikidata().map(str::to_string) }
}

pub fn inspect(ds: &DataSet, sel: &[Prim]) -> Option<Inspector> {
    let [p] = sel else { return None };
    let p = *p;
    if !mapache_io::osm_auth::on_earth(ds.server.as_deref()) {
        if !LIKELY.iter().any(|k| ds.tag(p, k).is_some()) {
            return None;
        }
        return Some(Inspector {
            title: "Brand".into(),
            summary: String::new(),
            rows: vec![mapache_editor::module::Row::new("info", "No brands: this map isn't of real places", mapache_editor::module::Status::Info, Vec::new())],
            ..Default::default()
        });
    }
    let form = match index() {
        None => {
            if !LIKELY.iter().any(|k| ds.tag(p, k).is_some()) {
                return None;
            }
            let st = status();
            BrandForm { status: if st.is_empty() { "Loading the brand index…".into() } else { st }, kinds: vec![], action: "tool.brand_set".into() }
        }
        Some(idx) => {
            let (matches, options) = (idx.matches(ds, p), idx.options(ds, p));
            let kinds: Vec<BrandKind> = [index::Kind::Brand, index::Kind::Operator, index::Kind::Network, index::Kind::Flag]
                .into_iter()
                .filter_map(|kind| {
                    let matched = matches.iter().find(|m| m.kind == kind);
                    let options: Vec<BrandChoice> = options.iter().filter(|o| o.kind == kind).map(|o| choice(o)).collect();
                    if matched.is_none() && options.is_empty() {
                        return None;
                    }
                    let changes = matched.map(|m| m.changes(ds, p).into_iter().map(|(key, from, to)| BrandChange { key, from, to }).collect()).unwrap_or_default();
                    Some(BrandKind { kind: kind.label().into(), matched: matched.map(|m| choice(m)), changes, options })
                })
                .collect();
            if kinds.is_empty() {
                return None;
            }
            BrandForm { status: String::new(), kinds, action: "tool.brand_set".into() }
        }
    };
    Some(Inspector {
        title: "Brand".into(),
        summary: String::new(),
        brand: Some(form),
        ..Default::default()
    })
}

impl Module for Brands {
    fn info(&self) -> ModuleInfo {
        ModuleInfo { id: "brands", name: "Brands", description: "Brands, operators and networks of the Name Suggestion Index, offered for places and applied when you choose", opt_in: true, early: false }
    }

    fn earth_only(&self) -> bool {
        true
    }

    fn tools(&self) -> Vec<Box<dyn mapache_tools::Tool>> {
        vec![Box::new(tools::SetBrand)]
    }

    fn checks(&self) -> Vec<mapache_validator::Check> {
        vec![checks::check]
    }

    fn check_catalog(&self) -> Vec<(&'static str, &'static str)> {
        checks::CATALOG.to_vec()
    }

    fn inspect(&self, ds: &DataSet, sel: &[Prim]) -> Option<Inspector> {
        inspect(ds, sel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::tests::{index as test_index, node};
    use mapache_tools::Tool;
    use serde_json::json;

    fn with_index() {
        set_index(Arc::new(test_index()));
    }

    #[test]
    fn no_panel_where_its_kind_has_no_brands() {
        with_index();
        let mut ds = DataSet::new();
        let madrid = node(&mut ds, 40.42, -3.70, &[("office", "government")]);
        let mexico = node(&mut ds, 19.43, -99.13, &[("office", "government")]);
        assert!(inspect(&ds, &[madrid]).is_some());
        assert!(inspect(&ds, &[mexico]).is_none());
    }

    #[test]
    fn no_real_brands_on_a_map_of_other_places() {
        with_index();
        let fic = mapache_io::osm_auth::ServerInfo { on_earth: false, ..mapache_io::osm_auth::ServerInfo::new("fic-brands", "Fictionland", "https://fic-brands.example.org", "fic-brands") };
        mapache_io::osm_auth::set_servers("test-brands", vec![fic]);
        let mut ds = DataSet::new();
        ds.server = Some("https://fic-brands.example.org".into());
        let shop = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("name", "MERCADONA")]);
        let bench = node(&mut ds, 40.42, -3.70, &[("amenity", "bench")]);
        let i = inspect(&ds, &[shop]).unwrap();
        assert!(i.brand.is_none() && i.rows.len() == 1);
        assert!(inspect(&ds, &[bench]).is_some(), "a place that might have one says so too");
        let mut ds2 = DataSet::new();
        ds2.server = ds.server.clone();
        let tree = node(&mut ds2, 40.42, -3.70, &[("natural", "tree")]);
        assert!(inspect(&ds2, &[tree]).is_none());
        let mut issues = Vec::new();
        checks::check(&ds, shop, &mut issues);
        assert!(issues.is_empty());
        mapache_io::osm_auth::set_servers("test-brands", Vec::new());
    }

    #[test]
    fn panel_fix_and_tool() {
        with_index();
        let mut ds = DataSet::new();
        let shop = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("name", "MERCADONA")]);
        let bench = node(&mut ds, 40.42, -3.70, &[("amenity", "bench")]);
        let unnamed = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket")]);
        assert!(inspect(&ds, &[bench]).is_none());
        let f = inspect(&ds, &[shop]).unwrap().brand.unwrap();
        assert_eq!(f.kinds.iter().map(|k| k.kind.as_str()).collect::<Vec<_>>(), ["brand"]);
        assert_eq!(f.kinds[0].matched.as_ref().unwrap().wikidata.as_deref(), Some("Q377705"));
        assert_eq!(f.kinds[0].changes.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(), ["brand", "brand:wikidata", "name"]);
        let f = inspect(&ds, &[unnamed]).unwrap().brand.unwrap();
        assert!(f.kinds[0].matched.is_none() && f.kinds[0].options.len() == 2);

        let mut issues = Vec::new();
        checks::check(&ds, shop, &mut issues);
        assert_eq!(issues.len(), 1);
        let fix = issues[0].fix.clone().unwrap();
        let out = tools::SetBrand.run(&mut ds, &[shop], &fix.params).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.tag(shop, "brand:wikidata"), Some("Q377705"));
        assert_eq!(ds.tag(shop, "name"), Some("MERCADONA"), "the fix doesn't rewrite the name");
        let mut issues = Vec::new();
        checks::check(&ds, shop, &mut issues);
        assert!(issues.is_empty());
        let out = tools::SetBrand.run(&mut ds, &[unnamed], &json!({ "id": "lidl-5866c3" })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.tag(unnamed, "name"), Some("Lidl"));
        assert_eq!(ds.tag(unnamed, "brand"), Some("Lidl"));
        assert!(tools::SetBrand.run(&mut ds, &[unnamed], &json!({ "id": "nope" })).is_err());
        let tags = ds.tags_with(unnamed, [("opening_hours", Some("Mo-Sa 09:00-21:30"))]);
        ds.apply_all(vec![mapache_core::Edit::Tags { prim: unnamed, tags }]);
        assert_eq!(ds.tag(unnamed, "brand:wikipedia"), Some("es:Lidl"));
        let out = tools::SetBrand.run(&mut ds, &[unnamed], &json!({ "id": "mercadona-d9bffc" })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!((ds.tag(unnamed, "brand"), ds.tag(unnamed, "brand:wikidata"), ds.tag(unnamed, "name")), (Some("Mercadona"), Some("Q377705"), Some("Mercadona")));
        assert_eq!(ds.tag(unnamed, "brand:wikipedia"), None);
        assert_eq!(ds.tag(unnamed, "opening_hours"), Some("Mo-Sa 09:00-21:30"));
        let local = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("brand", "Súper Paco"), ("brand:wikidata", "Q1"), ("brand:es", "Súper Paco"), ("opening_hours", "24/7")]);
        let out = tools::SetBrand.run(&mut ds, &[local], &json!({ "id": "mercadona-d9bffc" })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!((ds.tag(local, "brand"), ds.tag(local, "brand:wikidata")), (Some("Mercadona"), Some("Q377705")));
        assert_eq!(ds.tag(local, "brand:es"), None);
        assert_eq!(ds.tag(local, "opening_hours"), Some("24/7"));
        let out = tools::SetBrand.run(&mut ds, &[unnamed], &json!({ "id": "mercadona-d9bffc", "remove": true })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!((ds.tag(unnamed, "brand"), ds.tag(unnamed, "brand:wikidata")), (None, None));
        assert_eq!((ds.tag(unnamed, "name"), ds.tag(unnamed, "shop")), (Some("Mercadona"), Some("supermarket")));
        let f = inspect(&ds, &[unnamed]).unwrap().brand.unwrap();
        assert!(f.kinds[0].matched.is_some(), "its name still says Mercadona: offered again, to set");
    }

    #[test]
    fn one_ruled_out_is_not_offered() {
        with_index();
        let mut ds = DataSet::new();
        let shop = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("name", "Mercadona"), ("not:brand:wikidata", "Q1; Q377705")]);
        let other = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("name", "Mercadona"), ("not:brand:wikidata", "Q3777051"), ("not:operator:wikidata", "Q377705")]);
        let office = node(&mut ds, 40.42, -3.70, &[("office", "tax"), ("operator", "Agencia Tributaria"), ("not:operator:wikidata", "Q2826624")]);
        let matched = |ds: &DataSet, p| inspect(ds, &[p]).is_some_and(|i| i.brand.unwrap().kinds[0].matched.is_some());
        let issues = |ds: &DataSet, p| {
            let mut v = Vec::new();
            checks::check(ds, p, &mut v);
            v.len()
        };
        assert_eq!([shop, other, office].map(|p| (matched(&ds, p), issues(&ds, p))), [(false, 0), (true, 1), (false, 0)]);
        assert!(inspect(&ds, &[shop]).unwrap().brand.unwrap().kinds[0].options.iter().any(|o| o.id == "mercadona-d9bffc"));
        let set = |ds: &mut DataSet, p, params| {
            let out = tools::SetBrand.run(ds, &[p], &params).unwrap();
            ds.apply_all(out.command.edits);
        };
        set(&mut ds, shop, json!({ "id": "mercadona-d9bffc", "only_missing": true }));
        assert_eq!(ds.tag(shop, "brand:wikidata"), None);
        set(&mut ds, shop, json!({ "id": "mercadona-d9bffc" }));
        assert_eq!((ds.tag(shop, "brand:wikidata"), ds.tag(shop, "not:brand:wikidata")), (Some("Q377705"), Some("Q1")));
        for _ in 0..2 {
            set(&mut ds, shop, json!({ "id": "mercadona-d9bffc", "not": true }));
            assert_eq!((ds.tag(shop, "brand:wikidata"), ds.tag(shop, "not:brand:wikidata")), (None, Some("Q1;Q377705")));
            assert_eq!((ds.tag(shop, "brand"), ds.tag(shop, "name")), (Some("Mercadona"), Some("Mercadona")));
            assert!(!matched(&ds, shop) && issues(&ds, shop) == 0);
        }
        let cafe = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("name", "Lidl"), ("brand:wikidata", "Q2"), ("brand:wikipedia", "es:Otro")]);
        set(&mut ds, cafe, json!({ "id": "lidl-5866c3", "not": true }));
        assert_eq!([ds.tag(cafe, "brand:wikidata"), ds.tag(cafe, "brand:wikipedia"), ds.tag(cafe, "not:brand:wikidata")], [Some("Q2"), Some("es:Otro"), Some("Q151954")]);
        set(&mut ds, cafe, json!({ "id": "lidl-5866c3" }));
        assert_eq!((ds.tag(cafe, "brand:wikidata"), ds.tag(cafe, "not:brand:wikidata")), (Some("Q151954"), None));
    }

    #[test]
    fn each_kind_apart() {
        with_index();
        let mut ds = DataSet::new();
        let office = node(&mut ds, 40.42, -3.70, &[("office", "tax"), ("operator", "Agencia Tributaria")]);
        let f = inspect(&ds, &[office]).unwrap().brand.unwrap();
        assert_eq!(f.kinds.iter().map(|k| k.kind.as_str()).collect::<Vec<_>>(), ["operator"]);
        assert_eq!(f.kinds[0].matched.as_ref().unwrap().id, "aeat-1");
        let out = tools::SetBrand.run(&mut ds, &[office], &json!({ "id": "aeat-1", "remove": true })).unwrap();
        ds.apply_all(out.command.edits);
        assert_eq!(ds.tag(office, "operator"), None);
        assert_eq!(ds.tag(office, "office"), Some("tax"));
    }
}
