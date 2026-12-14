use mapache_core::{DataSet, LatLon, Prim};
use regex::Regex;
use rustc_hash::FxHashMap;
use serde_json::Value;

use crate::places::{Area, Borders, Here, LocationSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Brand,
    Operator,
    Network,
    Flag,
}

impl Kind {
    fn from_tree(t: &str) -> Option<Kind> {
        Some(match t {
            "brands" => Kind::Brand,
            "operators" => Kind::Operator,
            "transit" => Kind::Network,
            "flags" => Kind::Flag,
            _ => return None,
        })
    }

    pub fn name_keys(self) -> &'static [&'static str] {
        match self {
            Kind::Brand => &["name", "brand"],
            Kind::Operator => &["operator"],
            Kind::Network => &["network"],
            Kind::Flag => &["flag:name"],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Brand => "brand",
            Kind::Operator => "operator",
            Kind::Network => "network",
            Kind::Flag => "flag",
        }
    }
}

#[derive(Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub category: (String, String),
    pub match_tags: Vec<(String, String)>,
    pub tags: Vec<(String, String)>,
    preserve: Vec<Regex>,
    pub location: LocationSet,
}

impl Item {
    pub fn wikidata(&self) -> Option<&str> {
        let key = format!("{}:wikidata", self.kind.label());
        self.tags.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str())
    }

    pub fn not_key(&self) -> String {
        format!("not:{}:wikidata", self.kind.label())
    }

    pub fn ruled_out<'a>(&self, ds: &'a DataSet, p: Prim) -> impl Iterator<Item = &'a str> {
        ds.tag(p, &self.not_key()).unwrap_or_default().split(';').map(str::trim).filter(|q| !q.is_empty())
    }

    pub fn is_ruled_out(&self, ds: &DataSet, p: Prim) -> bool {
        self.wikidata().is_some_and(|w| self.ruled_out(ds, p).any(|q| q == w))
    }

    pub fn preserves(&self, key: &str) -> bool {
        self.preserve.iter().any(|r| r.is_match(key))
    }

    fn fits(&self, ds: &DataSet, p: Prim) -> bool {
        std::iter::once(&self.category).chain(&self.match_tags).any(|(k, v)| ds.tag(p, k) == Some(v.as_str()))
    }

    pub fn changes(&self, ds: &DataSet, p: Prim) -> Vec<(String, Option<String>, String)> {
        self.tags
            .iter()
            .filter_map(|(k, v)| match ds.tag(p, k) {
                Some(have) if have == v => None,
                Some(_) if self.preserves(k) => None,
                have => Some((k.clone(), have.map(str::to_string), v.clone())),
            })
            .collect()
    }
}

pub struct Index {
    pub version: String,
    pub items: Vec<Item>,
    by_name: FxHashMap<String, Vec<u32>>,
    by_category: FxHashMap<(String, String), Vec<u32>>,
    by_id: FxHashMap<String, u32>,
    borders: &'static Borders,
    regions: FxHashMap<String, Area>,
}

pub fn simplify(s: &str) -> String {
    mapache_presets::fold(s).chars().filter(|c| c.is_alphanumeric()).collect()
}

impl Index {
    pub fn parse(nsi: &str, regions: &str, borders: &'static Borders) -> Result<Index, String> {
        let v: Value = serde_json::from_str(nsi).map_err(|e| format!("name suggestion index: {e}"))?;
        let version = v["_meta"]["version"].as_str().unwrap_or("").to_string();
        let tags = mapache_core::json::string_pairs;
        let regexes = |o: &Value| -> Vec<Regex> { o.as_array().into_iter().flatten().filter_map(|r| Regex::new(r.as_str()?).ok()).collect() };
        let kv = |s: &str| s.split_once('/').map(|(k, v)| (k.to_string(), v.to_string()));
        let mut items = Vec::new();
        for (path, cat) in v["nsi"].as_object().ok_or("name suggestion index: no \"nsi\"")? {
            let mut parts = path.splitn(3, '/');
            let (Some(kind), Some(k), Some(val)) = (parts.next().and_then(Kind::from_tree), parts.next(), parts.next()) else { continue };
            let cat_preserve = &cat["properties"]["preserveTags"];
            for it in cat["items"].as_array().into_iter().flatten() {
                let (Some(id), Some(name)) = (it["id"].as_str(), it["displayName"].as_str()) else { continue };
                let mut preserve = regexes(&it["preserveTags"]);
                preserve.extend(regexes(cat_preserve));
                items.push(Item {
                    id: id.to_string(),
                    name: name.to_string(),
                    kind,
                    category: (k.to_string(), val.to_string()),
                    match_tags: it["matchTags"].as_array().into_iter().flatten().filter_map(|t| kv(t.as_str()?)).collect(),
                    tags: tags(&it["tags"]),
                    preserve,
                    location: LocationSet::parse(&it["locationSet"]),
                });
            }
        }
        let mut by_name: FxHashMap<String, Vec<u32>> = FxHashMap::default();
        let mut by_category: FxHashMap<(String, String), Vec<u32>> = FxHashMap::default();
        let mut by_id = FxHashMap::default();
        let names_of: FxHashMap<&str, Vec<String>> = v["nsi"]
            .as_object()
            .into_iter()
            .flatten()
            .flat_map(|(_, c)| c["items"].as_array().into_iter().flatten())
            .filter_map(|it| Some((it["id"].as_str()?, it["matchNames"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect())))
            .collect();
        for (i, it) in items.iter().enumerate() {
            let i = i as u32;
            by_id.insert(it.id.clone(), i);
            by_category.entry(it.category.clone()).or_default().push(i);
            let mut names: Vec<String> = vec![simplify(&it.name)];
            names.extend(names_of.get(it.id.as_str()).into_iter().flatten().map(|n| simplify(n)));
            names.extend(it.tags.iter().filter(|(k, _)| it.kind.name_keys().contains(&k.as_str())).map(|(_, v)| simplify(v)));
            names.sort();
            names.dedup();
            for n in names.into_iter().filter(|n| !n.is_empty()) {
                by_name.entry(n).or_default().push(i);
            }
        }
        Ok(Index { version, items, by_name, by_category, by_id, borders, regions: crate::places::parse_regions(regions)? })
    }

    pub fn item(&self, id: &str) -> Option<&Item> {
        self.by_id.get(id).map(|&i| &self.items[i as usize])
    }

    pub fn here(&self, at: LatLon) -> Here<'_> {
        Here::new(at, self.borders, &self.regions)
    }

    pub fn matches(&self, ds: &DataSet, p: Prim) -> Vec<&Item> {
        let mut found: Vec<u32> = Vec::new();
        for kind in [Kind::Brand, Kind::Operator, Kind::Network, Kind::Flag] {
            for key in kind.name_keys() {
                let Some(v) = ds.tag(p, key) else { continue };
                for &i in self.by_name.get(&simplify(v)).into_iter().flatten() {
                    let it = &self.items[i as usize];
                    if it.kind == kind && !found.contains(&i) && it.fits(ds, p) && !it.is_ruled_out(ds, p) {
                        found.push(i);
                    }
                }
            }
        }
        if found.is_empty() {
            return Vec::new();
        }
        let Some(at) = ds.first_point(p) else { return Vec::new() };
        let here = self.here(at);
        found.into_iter().map(|i| &self.items[i as usize]).filter(|it| here.within(&it.location)).collect()
    }

    pub fn options(&self, ds: &DataSet, p: Prim) -> Vec<&Item> {
        let Some(at) = ds.first_point(p) else { return Vec::new() };
        let here = self.here(at);
        let mut out: Vec<&Item> = ds
            .tag_pairs(p)
            .flat_map(|(k, v)| self.by_category.get(&(k.to_string(), v.to_string())).into_iter().flatten())
            .map(|&i| &self.items[i as usize])
            .filter(|it| here.within(&it.location))
            .collect();
        out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then(a.id.cmp(&b.id)));
        out.dedup_by(|a, b| a.id == b.id);
        out
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mapache_core::Meta;

    pub const NSI: &str = r#"{"_meta": {"version": "9.0.test"}, "nsi": {
        "brands/shop/supermarket": {"properties": {"path": "brands/shop/supermarket"}, "items": [
            {"displayName": "Mercadona", "id": "mercadona-d9bffc", "locationSet": {"include": ["es", "pt"]},
             "tags": {"brand": "Mercadona", "brand:wikidata": "Q377705", "name": "Mercadona", "shop": "supermarket"}},
            {"displayName": "Lidl", "id": "lidl-5866c3", "locationSet": {"include": ["001"], "exclude": ["bg", "rs"]},
             "matchNames": ["lidl españa"], "tags": {"brand": "Lidl", "brand:wikidata": "Q151954", "brand:wikipedia": "es:Lidl", "name": "Lidl", "shop": "supermarket"}},
            {"displayName": "Walmart", "id": "walmart-1", "locationSet": {"include": ["us"]},
             "tags": {"brand": "Walmart", "brand:wikidata": "Q483551", "name": "Walmart", "shop": "supermarket"}}]},
        "operators/office/government": {"properties": {"path": "operators/office/government"}, "items": [
            {"displayName": "Agencia Tributaria", "id": "aeat-1", "locationSet": {"include": ["es"]}, "preserveTags": ["^name"],
             "matchTags": ["office/tax"], "tags": {"name": "Agencia Tributaria", "office": "government", "operator": "Agencia Tributaria", "operator:wikidata": "Q2826624"}}]}
    }}"#;

    pub fn index() -> Index {
        Index::parse(NSI, r#"{"features": []}"#, Borders::builtin()).unwrap()
    }

    pub fn node(ds: &mut DataSet, lat: f64, lon: f64, tags: &[(&str, &str)]) -> Prim {
        let id = ds.node_count() as i64 + 1;
        let t = ds.make_tags(tags.iter().copied());
        Prim::Node(ds.load_node(Meta { id, version: 1, ..Default::default() }, t, LatLon::from_degrees(lat, lon)))
    }

    #[test]
    fn names_compare_loosely() {
        assert_eq!(simplify("McDonald's"), simplify("mcdonalds"));
        assert_eq!(simplify("Lidl España"), "lidlespana");
        assert_eq!(simplify("Straße"), "strasse");
    }

    #[test]
    fn a_name_finds_its_brand_where_it_exists() {
        let idx = index();
        let mut ds = DataSet::new();
        let madrid = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("name", "MERCADONA")]);
        let ny = node(&mut ds, 40.71, -74.0, &[("shop", "supermarket"), ("name", "Mercadona")]);
        let cafe = node(&mut ds, 40.42, -3.70, &[("amenity", "cafe"), ("name", "Mercadona")]);
        let lidl = node(&mut ds, 40.42, -3.70, &[("shop", "supermarket"), ("name", "Lidl España")]);
        assert_eq!(idx.matches(&ds, madrid).iter().map(|i| i.id.as_str()).collect::<Vec<_>>(), ["mercadona-d9bffc"]);
        assert!(idx.matches(&ds, ny).is_empty(), "not in the US");
        assert!(idx.matches(&ds, cafe).is_empty(), "not a café brand");
        assert_eq!(idx.matches(&ds, lidl)[0].id, "lidl-5866c3");
        let ch = idx.matches(&ds, madrid)[0].changes(&ds, madrid);
        assert_eq!(ch.iter().map(|c| c.0.as_str()).collect::<Vec<_>>(), ["brand", "brand:wikidata", "name"]);
        assert_eq!(idx.options(&ds, madrid).iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Lidl", "Mercadona"]);
    }

    #[test]
    fn operators_by_their_tag_and_kept_names() {
        let idx = index();
        let mut ds = DataSet::new();
        let office = node(&mut ds, 40.42, -3.70, &[("office", "tax"), ("name", "Delegación Centro"), ("operator", "Agencia Tributaria")]);
        let m = idx.matches(&ds, office);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].wikidata(), Some("Q2826624"));
        let keys: Vec<String> = m[0].changes(&ds, office).into_iter().map(|c| c.0).collect();
        assert_eq!(keys, ["office", "operator:wikidata"]);
    }
}
