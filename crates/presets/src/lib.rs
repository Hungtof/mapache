use std::collections::BTreeMap;

pub use mapache_core::borders::{Here, LocationSet};
use mapache_core::{DataSet, Prim};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Geometry {
    Point,
    Vertex,
    Line,
    Area,
    Relation,
}

impl Geometry {
    pub fn label(self) -> &'static str {
        match self {
            Geometry::Point => "point",
            Geometry::Vertex => "vertex",
            Geometry::Line => "line",
            Geometry::Area => "area",
            Geometry::Relation => "relation",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Text,
    Number,
    Combo,
    Check,
    #[serde(rename = "multicombo")]
    MultiCombo,
    Radio,
    Textarea,
    Url,
    Tel,
    Email,
    Address,
    Structure,
    Checks,
    Localized,
    Wikidata,
    Date,
    Colour,
    Identifier,
    Access,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Field {
    pub key: String,
    #[serde(default)]
    pub keys: Vec<String>,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: FieldKind,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub option_labels: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub option_descriptions: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub key_labels: BTreeMap<String, String>,
    #[serde(default)]
    pub placeholder: String,
    #[serde(default)]
    pub universal: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires: Option<Requires>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub geometry: Vec<Geometry>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "location_set")]
    pub locations: Option<LocationSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub numbered: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Requires {
    #[serde(default)]
    pub key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_not: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_not: Option<String>,
}

pub fn numbered_base(key: &str) -> Option<&str> {
    let (base, n) = key.rsplit_once(':')?;
    (!base.is_empty() && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(base)
}

pub mod location_set {
    use super::LocationSet;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<LocationSet>, s: S) -> Result<S::Ok, S::Error> {
        v.as_ref().map(LocationSet::to_json).serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<LocationSet>, D::Error> {
        Ok(Option::<serde_json::Value>::deserialize(d)?.map(|v| LocationSet::parse(&v)))
    }
}

fn once_per_key(fields: Vec<&Field>, here: bool) -> Vec<&Field> {
    let same = |a: &Field, b: &Field| a.key == b.key && a.keys == b.keys;
    let mut out: Vec<&Field> = Vec::with_capacity(fields.len());
    for f in fields {
        match out.iter().position(|g| same(g, f)) {
            Some(i) if out[i].regional() != f.regional() && f.regional() == here => out[i] = f,
            Some(_) => {}
            None => out.push(f),
        }
    }
    out
}

pub fn phone_extension(part: &str) -> Option<&str> {
    let part = part.trim();
    part.get(..4).is_some_and(|p| p.eq_ignore_ascii_case("ext=")).then(|| part[4..].trim()).filter(|e| !e.is_empty())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhoneParts<'a> {
    pub number: &'a str,
    pub marker: &'a str,
    pub extension: Option<&'a str>,
}

const EXTENSION_MARKERS: &[&str] = &["extension", "ext.", "ext", "poste", "wewn.", "wewn", "wew.", "wew", "w.", "x"];

pub fn phone_parts(value: &str) -> PhoneParts<'_> {
    let value = value.trim();
    let none = PhoneParts { number: value, marker: "", extension: None };
    if let Some((n, e)) = value.split_once(';') {
        let Some(ext) = phone_extension(e) else { return none };
        let number = n.trim_end().trim_end_matches('\\').trim_end();
        return PhoneParts { number, marker: &value[number.len()..value.len() - ext.len()], extension: Some(ext) };
    }
    let (body, closed) = match value.strip_suffix(')') {
        Some(b) => (b, true),
        None => (value, false),
    };
    let digits = body.len() - body.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return none;
    }
    let before = body[..body.len() - digits].trim_end();
    let lower = before.to_ascii_lowercase();
    let Some(m) = EXTENSION_MARKERS.iter().find(|m| lower.ends_with(**m)) else { return none };
    let mut number = before[..before.len() - m.len()].trim_end().trim_end_matches(',').trim_end();
    if closed {
        let Some(n) = number.strip_suffix('(') else { return none };
        number = n.trim_end();
    }
    if !number.ends_with(|c: char| c.is_ascii_digit() || c == ')') {
        return none;
    }
    PhoneParts { number, marker: &value[number.len()..body.len() - digits], extension: Some(&body[body.len() - digits..]) }
}

impl Field {
    pub fn regional(&self) -> bool {
        self.locations.as_ref().is_some_and(|l| !l.worldwide())
    }

    pub fn fits(&self, geometries: &[Geometry], here: Option<&Here>) -> bool {
        (self.geometry.is_empty() || geometries.is_empty() || geometries.iter().any(|g| self.geometry.contains(g))) && fits_place(&self.locations, here)
    }

    pub fn link(&self, value: &str) -> Option<String> {
        let value = value.trim();
        if value.is_empty() {
            return None;
        }
        let url = match (&self.url_format, self.kind) {
            (Some(f), _) => {
                let v: String = value.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~:@/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
                f.replace("{value}", &v)
            }
            (None, FieldKind::Url) => {
                let lower = value.to_ascii_lowercase();
                let after = ["http://", "https://"].iter().find(|s| lower.starts_with(**s)).map(|s| &value[s.len()..]);
                let host = after.unwrap_or(value).split(['/', '?', '#']).next().unwrap_or_default();
                if host.is_empty() || (after.is_none() && (!host.contains('.') || host.contains(':'))) {
                    return None;
                }
                if after.is_some() { value.to_string() } else { format!("https://{value}") }
            }
            (None, FieldKind::Email) => {
                let address = if value.to_ascii_lowercase().starts_with("mailto:") { &value[7..] } else { value };
                let (user, domain) = address.split_once('@')?;
                if user.is_empty() || domain.is_empty() {
                    return None;
                }
                format!("mailto:{address}")
            }
            (None, FieldKind::Tel) => {
                let PhoneParts { number, extension: ext, .. } = phone_parts(value);
                let digits: String = number.chars().filter(char::is_ascii_digit).collect();
                if digits.is_empty() {
                    return None;
                }
                let plus = if number.starts_with('+') { "+" } else { "" };
                let ext: String = ext.unwrap_or_default().chars().filter(char::is_ascii_digit).collect();
                if ext.is_empty() { format!("tel:{plus}{digits}") } else { format!("tel:{plus}{digits};ext={ext}") }
            }
            _ => return None,
        };
        let scheme = url.split(':').next().unwrap_or_default().to_ascii_lowercase();
        (["http", "https", "mailto", "tel"].contains(&scheme.as_str()) && !url.chars().any(char::is_whitespace)).then_some(url)
    }

    pub fn linked(&self) -> bool {
        self.url_format.is_some() || matches!(self.kind, FieldKind::Url | FieldKind::Email | FieldKind::Tel)
    }

    pub fn values<'a>(&self, value: &'a str) -> Vec<&'a str> {
        let address = self.url_format.is_none() && self.linked();
        let Some(sep) = self.separator.as_deref().filter(|s| !s.is_empty()).or(address.then_some(";")) else {
            return vec![value.trim()];
        };
        let mut out: Vec<&'a str> = Vec::new();
        let mut start = None;
        let mut at = 0;
        for part in value.split(sep) {
            let ext = self.kind == FieldKind::Tel && phone_extension(part).is_some();
            if !ext && let Some(s) = start.take() {
                out.push(value[s..at - sep.len()].trim());
            }
            start.get_or_insert(at);
            at += part.len() + sep.len();
        }
        if let Some(s) = start {
            out.push(value[s..].trim());
        }
        out.retain(|v| !v.is_empty());
        out
    }

    pub fn valid(&self, value: &str) -> bool {
        match self.pattern.as_deref().map(regex::Regex::new) {
            Some(Ok(r)) => self.values(value).iter().all(|v| r.is_match(v)),
            _ => true,
        }
    }

    pub fn has_key(&self, key: &str) -> bool {
        key == self.key || (self.numbered && numbered_base(key) == Some(self.key.as_str()))
    }

    pub fn id_in_url(&self, value: &str) -> Option<String> {
        let bare = |s: &str| {
            let s = s.trim();
            let s = s.strip_prefix("https://").or_else(|| s.strip_prefix("http://")).unwrap_or(s);
            s.strip_prefix("www.").unwrap_or(s).to_string()
        };
        let prefix = bare(self.url_format.as_ref()?.strip_suffix("{value}")?);
        let v = bare(value);
        let id = v.strip_prefix(&prefix)?.trim_end_matches('/');
        (!id.is_empty() && !id.contains('/') && id != value.trim()).then(|| id.to_string())
    }

    pub fn check_keys<'a>(&self, present: impl Iterator<Item = &'a str>) -> Vec<(String, String)> {
        if !self.keys.is_empty() {
            return self.keys.iter().map(|k| (k.clone(), k.clone())).collect();
        }
        let mut out: Vec<(String, String)> = self.options.iter().map(|o| (format!("{}{o}", self.key), o.clone())).collect();
        if !self.key.is_empty() {
            for k in present {
                if let Some(rest) = k.strip_prefix(self.key.as_str())
                    && !rest.is_empty()
                    && !out.iter().any(|(ok, _)| ok == k)
                {
                    out.push((k.to_string(), rest.to_string()));
                }
            }
        }
        out
    }

    pub fn in_use<'a>(&self, mut present: impl Iterator<Item = &'a str>) -> bool {
        let prefix = self.kind == FieldKind::Checks && self.keys.is_empty() && !self.key.is_empty();
        let localized = self.kind == FieldKind::Localized && !self.key.is_empty();
        present.any(|k| {
            (!self.key.is_empty() && k == self.key)
                || (self.numbered && self.has_key(k))
                || self.keys.iter().any(|x| x == k)
                || self.address_part(k).is_some()
                || (prefix && k.len() > self.key.len() && k.starts_with(self.key.as_str()))
                || (localized && k.strip_prefix(self.key.as_str()).and_then(|r| r.strip_prefix(':')).is_some_and(languages::is_language_code))
        })
    }

    pub fn applies<'a>(&self, tag: impl Fn(&str) -> Option<&'a str>) -> bool {
        if (!self.key.is_empty() && tag(&self.key).is_some()) || self.keys.iter().any(|k| tag(k).is_some()) {
            return true;
        }
        let Some(r) = &self.requires else { return true };
        if let Some(k) = &r.key_not {
            return tag(k).is_none();
        }
        match tag(&r.key) {
            None => false,
            Some(v) => match (&r.value, &r.value_not) {
                (Some(want), _) => v == want,
                (None, Some(not)) => v != not,
                (None, None) => v != "no",
            },
        }
    }

    pub fn option_label<'a>(&'a self, value: &'a str) -> &'a str {
        self.option_labels.get(value).map(String::as_str).unwrap_or(value)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Role {
    pub role: String,
    pub label: String,
    #[serde(default)]
    pub types: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Preset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub terms: Vec<String>,
    pub geometry: Vec<Geometry>,
    pub tags: BTreeMap<String, String>,
    #[serde(default)]
    pub add_tags: BTreeMap<String, String>,
    #[serde(default)]
    pub fields: Vec<String>,
    #[serde(default)]
    pub more_fields: Vec<String>,
    #[serde(default)]
    pub remove_tags: BTreeMap<String, String>,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default = "yes")]
    pub searchable: bool,
    #[serde(default = "one")]
    pub match_score: f32,
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub icon: Option<String>,
    #[serde(default)]
    pub expected_vertices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "location_set")]
    pub locations: Option<LocationSet>,
}

impl Preset {
    pub fn regional(&self) -> bool {
        self.locations.as_ref().is_some_and(|l| !l.worldwide())
    }

    pub fn is_for(&self, here: Option<&Here>) -> bool {
        fits_place(&self.locations, here)
    }
}

fn fits_place(locations: &Option<LocationSet>, here: Option<&Here>) -> bool {
    match (locations, here) {
        (Some(l), Some(h)) => h.within(l),
        _ => true,
    }
}

fn yes() -> bool {
    true
}

fn one() -> f32 {
    1.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Pack {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub fields: BTreeMap<String, Field>,
    pub presets: Vec<Preset>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deprecated: Vec<Deprecation>,
    #[serde(skip)]
    pub from_packs: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Deprecation {
    pub old: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub replace: BTreeMap<String, String>,
}

impl Deprecation {
    pub fn filled(value: &str, taken: &[&str]) -> String {
        let mut parts = value.split('$');
        let mut out = parts.next().unwrap_or("").to_string();
        for part in parts {
            let digits = part.len() - part.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            match part[..digits].parse::<usize>().ok().and_then(|n| taken.get(n.checked_sub(1)?)) {
                Some(t) => {
                    out.push_str(t);
                    out.push_str(&part[digits..]);
                }
                None => {
                    out.push('$');
                    out.push_str(part);
                }
            }
        }
        out
    }

    pub fn unfilled(&self) -> Option<&str> {
        let any = self.old.values().filter(|v| *v == "*").count();
        let taken = vec![""; any];
        let number = |v: &str| v.split('$').skip(1).any(|p| p.starts_with(|c: char| c.is_ascii_digit()));
        self.replace.values().find(|v| any > 0 && number(&Self::filled(v, &taken))).map(String::as_str)
    }
}

pub const BUILT_IN: &str = "id-tagging-schema";

impl Pack {
    pub fn is_built_in(&self) -> bool {
        self.id == BUILT_IN
    }

    pub fn short_name(&self) -> &str {
        if self.is_built_in() { "iD" } else { &self.name }
    }

    pub fn from_json(s: &str) -> Result<Pack, String> {
        serde_json::from_str(s).map_err(|e| e.to_string())
    }
}

#[cfg(any(test, feature = "bundled-id"))]
pub fn builtin_packs() -> Vec<Pack> {
    builtin_packs_in("en")
}

pub const LANGUAGES: &[&str] = &["en", "es"];

#[cfg(any(test, feature = "bundled-id"))]
pub fn builtin_packs_in(lang: &str) -> Vec<Pack> {
    let local = match lang {
        "es" => Some(include_str!("../data/id-tagging-schema/es.min.json")),
        _ => None,
    };
    let id = idschema::import_localized(
        include_str!("../data/id-tagging-schema/presets.min.json"),
        include_str!("../data/id-tagging-schema/fields.min.json"),
        include_str!("../data/id-tagging-schema/en.min.json"),
        local,
    )
    .expect("bundled iD tagging schema is valid");
    vec![id]
}

pub mod address;
pub mod area;
pub mod idschema;
pub mod languages;
pub mod josm;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PresetRef {
    pub pack: usize,
    pub preset: usize,
}

#[derive(Clone, Default)]
pub struct PresetIndex {
    packs: Vec<(Pack, bool)>,
    by_key: std::collections::HashMap<String, Vec<PresetRef>>,
    value_fields: std::collections::HashMap<String, (usize, String)>,
    generation: u64,
    pub lang: String,
}

pub fn geometry_of(ds: &DataSet, p: Prim) -> Geometry {
    match p {
        Prim::Node(n) => {
            if ds.is_standalone(n) {
                Geometry::Point
            } else {
                Geometry::Vertex
            }
        }
        Prim::Way(w) => {
            if ds.way(w).is_closed() && area::tag_suggesting_area(ds.tag_pairs(p)).is_some() {
                Geometry::Area
            } else {
                Geometry::Line
            }
        }
        Prim::Relation(_) if ds.tag(p, "type") == Some("multipolygon") => Geometry::Area,
        Prim::Relation(_) => Geometry::Relation,
    }
}

pub fn geometries_for(ds: &DataSet, p: Prim) -> Vec<Geometry> {
    let g = geometry_of(ds, p);
    match p {
        Prim::Way(w) if g == Geometry::Line && ds.way(w).is_closed() && ds.tag(p, "area") != Some("no") => vec![Geometry::Line, Geometry::Area],
        _ => vec![g],
    }
}

pub fn selection_geometries(ds: &DataSet, sel: &[Prim]) -> Vec<Vec<Geometry>> {
    let mut sets: Vec<Vec<Geometry>> = Vec::new();
    for &p in sel.iter().take(300) {
        let mut g = geometries_for(ds, p);
        if matches!(p, Prim::Relation(_)) && g == [Geometry::Area] {
            g.push(Geometry::Relation);
        }
        if !sets.contains(&g) {
            sets.push(g);
        }
    }
    sets
}

pub fn fits_all(preset: &[Geometry], sets: &[Vec<Geometry>]) -> bool {
    sets.iter().all(|s| preset.iter().any(|g| s.contains(g)))
}

fn fits(preset: &[Geometry], geom: Geometry, p: Prim) -> bool {
    preset.contains(&geom) || (geom == Geometry::Area && matches!(p, Prim::Relation(_)) && preset.contains(&Geometry::Relation))
}

pub use mapache_core::text::fold;

pub fn is_superroute(ds: &DataSet, p: Prim) -> bool {
    matches!(p, Prim::Relation(_)) && ds.tag(p, "type") == Some("superroute")
}

impl PresetIndex {
    pub fn new(packs: Vec<Pack>) -> Self {
        let mut idx = PresetIndex { packs: packs.into_iter().map(|p| (p, true)).collect(), by_key: Default::default(), value_fields: Default::default(), generation: 0, lang: "en".into() };
        idx.reindex();
        idx
    }

    fn reindex(&mut self) {
        let mut by_key: std::collections::HashMap<String, Vec<PresetRef>> = Default::default();
        for r in self.all() {
            if let Some(k) = self.get(r).tags.keys().next() {
                by_key.entry(k.clone()).or_default().push(r);
            }
        }
        self.by_key = by_key;
        type Rank = (bool, bool, bool, bool);
        let mut value_fields: std::collections::HashMap<String, (usize, String, Rank)> = Default::default();
        for (pi, (p, enabled)) in self.packs.iter().enumerate() {
            if !*enabled {
                continue;
            }
            for (id, f) in &p.fields {
                if f.key.is_empty() || (f.pattern.is_none() && !f.linked()) {
                    continue;
                }
                let rank = (!f.regional(), f.pattern.is_some(), f.url_format.is_some(), !p.presets.is_empty());
                if value_fields.get(&f.key).is_none_or(|(_, _, r)| rank > *r) {
                    value_fields.insert(f.key.clone(), (pi, id.clone(), rank));
                }
            }
        }
        self.value_fields = value_fields.into_iter().map(|(k, (pi, id, _))| (k, (pi, id))).collect();
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        self.generation = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn value_field(&self, key: &str) -> Option<&Field> {
        let get = |k: &str| self.value_fields.get(k).and_then(|(pi, id)| self.packs[*pi].0.fields.get(id));
        get(key).or_else(|| get(numbered_base(key)?).filter(|f| f.numbered))
    }

    pub fn value_fields(&self) -> impl Iterator<Item = &Field> {
        self.value_fields.values().filter_map(|(pi, id)| self.packs[*pi].0.fields.get(id))
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    #[cfg(any(test, feature = "bundled-id"))]
    pub fn builtin() -> Self {
        Self::new(builtin_packs())
    }

    #[cfg(any(test, feature = "bundled-id"))]
    pub fn builtin_in(lang: &str) -> Self {
        let mut idx = Self::new(builtin_packs_in(lang));
        idx.lang = lang.into();
        idx
    }

    pub fn packs(&self) -> impl Iterator<Item = (&Pack, bool)> {
        self.packs.iter().map(|(p, e)| (p, *e))
    }

    pub fn set_enabled(&mut self, pack_id: &str, enabled: bool) {
        for (p, e) in &mut self.packs {
            if p.id == pack_id {
                *e = enabled;
            }
        }
        self.reindex();
    }

    pub fn remove_pack(&mut self, pack_id: &str) -> bool {
        let before = self.packs.len();
        self.packs.retain(|(p, _)| p.id != pack_id);
        self.reindex();
        self.packs.len() != before
    }

    pub fn add_pack(&mut self, pack: Pack) {
        self.packs.retain(|(p, _)| p.id != pack.id);
        self.packs.push((pack, true));
        self.reindex();
    }

    pub fn get(&self, r: PresetRef) -> &Preset {
        &self.packs[r.pack].0.presets[r.preset]
    }

    pub fn pack_of(&self, r: PresetRef) -> &Pack {
        &self.packs[r.pack].0
    }

    pub fn find(&self, id: &str) -> Option<PresetRef> {
        self.all().find(|&r| self.get(r).id == id)
    }

    pub fn expected_vertices(&self, ds: &DataSet, n: mapache_core::NodeIdx) -> (Vec<PresetRef>, Vec<PresetRef>) {
        let mut parents: Vec<PresetRef> = Vec::new();
        for w in ds.parent_ways(n) {
            let way = Prim::Way(w);
            let owner = if ds.tags(way).is_empty() {
                ds.relations_of(way).iter().map(|&r| Prim::Relation(r)).find(|&r| ds.tag(r, "type") == Some("multipolygon"))
            } else {
                Some(way)
            };
            if let Some(r) = owner.and_then(|o| self.match_prim(ds, o)).filter(|r| !parents.contains(r)) {
                parents.push(r);
            }
        }
        let mut found: Vec<(PresetRef, usize, usize)> = Vec::new();
        let mut on = Vec::new();
        for &parent in &parents {
            let pack = &self.packs[parent.pack].0;
            for (place, id) in self.get(parent).expected_vertices.iter().enumerate() {
                let Some(i) = pack.presets.iter().position(|p| &p.id == id) else { continue };
                let (r, p) = (PresetRef { pack: parent.pack, preset: i }, &pack.presets[i]);
                if !p.searchable || !p.geometry.contains(&Geometry::Vertex) {
                    continue;
                }
                if !on.contains(&parent) {
                    on.push(parent);
                }
                match found.iter_mut().find(|e| e.0 == r) {
                    Some(e) => {
                        e.1 += 1;
                        e.2 = e.2.min(place);
                    }
                    None => found.push((r, 1, place)),
                }
            }
        }
        found.sort_by_key(|&(_, parents, place)| (std::cmp::Reverse(parents), place));
        (found.into_iter().map(|e| e.0).collect(), on)
    }

    pub fn fields(&self, r: PresetRef, geometries: &[Geometry], here: Option<&Here>) -> Vec<&Field> {
        once_per_key(self.own_fields(r, geometries, here), here.is_some())
    }

    fn own_fields(&self, r: PresetRef, geometries: &[Geometry], here: Option<&Here>) -> Vec<&Field> {
        let pack = self.pack_of(r);
        self.get(r).fields.iter().filter_map(|f| pack.fields.get(f)).filter(|f| f.fits(geometries, here)).collect()
    }

    pub fn more_fields(&self, r: PresetRef, geometries: &[Geometry], here: Option<&Here>) -> Vec<&Field> {
        let pack = self.pack_of(r);
        let p = self.get(r);
        let mut out: Vec<&Field> = p.more_fields.iter().filter_map(|f| pack.fields.get(f)).collect();
        for (id, f) in &pack.fields {
            if f.universal && !p.fields.contains(id) && !p.more_fields.contains(id) {
                out.push(f);
            }
        }
        out.retain(|f| f.fits(geometries, here));
        let main = self.own_fields(r, geometries, here);
        out.retain(|f| !main.iter().any(|g| g.key == f.key && g.keys == f.keys));
        once_per_key(out, here.is_some())
    }

    pub fn len(&self) -> usize {
        self.all().count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn all(&self) -> impl Iterator<Item = PresetRef> + '_ {
        self.packs
            .iter()
            .enumerate()
            .filter(|(_, (_, enabled))| *enabled)
            .flat_map(|(pi, (p, _))| (0..p.presets.len()).map(move |i| PresetRef { pack: pi, preset: i }))
    }

    pub fn match_prim(&self, ds: &DataSet, p: Prim) -> Option<PresetRef> {
        self.best_match(ds, p, true).map(|(_, r)| r)
    }

    fn best_match(&self, ds: &DataSet, p: Prim, same_geometry: bool) -> Option<(f32, PresetRef)> {
        self.best_match_as(ds, p, same_geometry, false).or_else(|| is_superroute(ds, p).then(|| self.best_match_as(ds, p, same_geometry, true)).flatten())
    }

    fn best_match_as(&self, ds: &DataSet, p: Prim, same_geometry: bool, as_route: bool) -> Option<(f32, PresetRef)> {
        let geom = geometry_of(ds, p);
        let mut best: Option<(f32, PresetRef)> = None;
        let added = |r: PresetRef| {
            let preset = self.get(r);
            preset.add_tags.iter().filter(|(k, v)| !preset.tags.contains_key(*k) && ds.tag(p, k) == Some(v.as_str())).count()
        };
        let mut here: Option<Option<Here>> = None;
        let candidates = ds.tag_pairs(p).filter_map(|(k, _)| self.by_key.get(k)).flatten().copied();
        for r in candidates {
            let preset = self.get(r);
            if (same_geometry && !fits(&preset.geometry, geom, p)) || preset.tags.is_empty() {
                continue;
            }
            let mut score = 0.0;
            let mut ok = true;
            for (k, v) in &preset.tags {
                match ds.tag(p, k) {
                    Some(_) if v == "*" => score += 0.5,
                    Some(val) if val == v || (as_route && k == "type" && v == "route") => score += 1.0,
                    _ => {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok || (preset.locations.is_some() && !preset.is_for(here.get_or_insert_with(|| Here::of_prim(ds, p)).as_ref())) {
                continue;
            }
            score *= preset.match_score;
            let known = matches!(here, Some(Some(_)));
            let before = |b: PresetRef| {
                if self.get(b).regional() != preset.regional() {
                    preset.regional() == known
                } else {
                    added(r) > added(b)
                }
            };
            if best.is_none_or(|(s, b)| score > s || (score == s && before(b))) {
                best = Some((score, r));
            }
        }
        best
    }

    pub fn options_for_key(&self, key: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (pack, on) in &self.packs {
            if !on {
                continue;
            }
            for f in pack.fields.values() {
                if f.key == key {
                    out.extend(f.options.iter().cloned());
                }
            }
        }
        out.sort();
        out.dedup();
        out
    }

    pub fn geometry_mismatch(&self, ds: &DataSet, p: Prim) -> Option<PresetRef> {
        let (any_score, any) = self.best_match(ds, p, false)?;
        let geom = geometry_of(ds, p);
        if fits(&self.get(any).geometry, geom, p) {
            return None;
        }
        match self.best_match(ds, p, true) {
            Some((s, _)) if s >= any_score => None,
            _ => Some(any),
        }
    }

    pub fn search(&self, query: &str, geometry: Option<Geometry>, here: Option<&Here>) -> Vec<PresetRef> {
        let q = fold(query.trim());
        let mut hits: Vec<(u8, PresetRef)> = Vec::new();
        for r in self.all() {
            let p = self.get(r);
            if !p.searchable || geometry.is_some_and(|g| !p.geometry.contains(&g)) || !p.is_for(here) {
                continue;
            }
            let name = fold(&p.name);
            let rank = if q.is_empty() {
                Some(2)
            } else if name.starts_with(&q) {
                Some(0)
            } else if name.contains(&q) || p.terms.iter().chain(&p.aliases).any(|t| fold(t).contains(&q)) {
                Some(1)
            } else if p.tags.iter().any(|(k, v)| fold(&format!("{k}={v}")).contains(&q)) {
                Some(2)
            } else {
                None
            };
            if let Some(rank) = rank {
                hits.push((rank, r));
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| self.get(a.1).name.cmp(&self.get(b.1).name)));
        hits.into_iter().map(|(_, r)| r).collect()
    }

    pub fn changes_for(&self, ds: &DataSet, p: Prim, new: PresetRef) -> Vec<(String, Option<String>)> {
        let mut changes = self.apply_changes(self.match_prim(ds, p), new, |k| ds.tag(p, k));
        if is_superroute(ds, p) {
            changes.retain(|(k, v)| !(k == "type" && v.as_deref() == Some("route")));
        }
        changes
    }

    fn apply_changes<'a>(&self, old: Option<PresetRef>, new: PresetRef, now: impl Fn(&str) -> Option<&'a str>) -> Vec<(String, Option<String>)> {
        let mut changes: Vec<(String, Option<String>)> = Vec::new();
        if let Some(old) = old {
            let o = self.get(old);
            let remove = if o.remove_tags.is_empty() { &o.tags } else { &o.remove_tags };
            for (k, _) in remove.iter().filter(|&(k, v)| !(k == "type" && v == "multipolygon")) {
                changes.push((k.clone(), None));
            }
        }
        let p = self.get(new);
        let add = if p.add_tags.is_empty() { &p.tags } else { &p.add_tags };
        for (k, v) in add {
            if v == "*" && !p.tags.contains_key(k) && now(k).is_some_and(|n| n != "no") && !changes.iter().any(|(kk, _)| kk == k) {
                continue;
            }
            let v = if v == "*" { "yes".to_string() } else { v.clone() };
            changes.retain(|(kk, _)| kk != k);
            changes.push((k.clone(), Some(v)));
        }
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{LatLon, Meta, Tags};

    #[test]
    fn phone_extensions_however_written() {
        let parts = |v| {
            let p = phone_parts(v);
            (p.number, p.marker, p.extension)
        };
        assert_eq!(parts("+34 912 34 56 78"), ("+34 912 34 56 78", "", None));
        assert_eq!(parts("+34 912 34 56 78;ext=100"), ("+34 912 34 56 78", ";ext=", Some("100")));
        assert_eq!(parts("+34 912 34 56 78 ; EXT=100"), ("+34 912 34 56 78", " ; EXT=", Some("100")));
        assert_eq!(parts("+1-978-750-1900 ext. 4309"), ("+1-978-750-1900", " ext. ", Some("4309")));
        assert_eq!(parts("+1-905-688-5550x3369"), ("+1-905-688-5550", "x", Some("3369")));
        assert_eq!(parts("+1 (905) 688-5550 (x 12)"), ("+1 (905) 688-5550", " (x ", Some("12")));
        assert_eq!(parts("+48 22 123 45 67 wewn. 12"), ("+48 22 123 45 67", " wewn. ", Some("12")));
        assert_eq!(parts("+1 514 555 0000 poste 7"), ("+1 514 555 0000", " poste ", Some("7")));
        assert_eq!(parts("+44 20 7946 0000, ext 123"), ("+44 20 7946 0000", ", ext ", Some("123")));
        assert_eq!(parts("+44 20 7946 0000\\;ext=123"), ("+44 20 7946 0000", "\\;ext=", Some("123")));
        assert_eq!(phone_parts("1-800-FLOWERS").extension, None);
        assert_eq!(phone_parts("+34 1;+34 2").extension, None);
        assert_eq!(phone_parts("ext 12").extension, None);
        assert_eq!(phone_parts("+34 912 34 56 78;ext=").extension, None);
        assert_eq!(phone_parts("+34 91 (x 12").extension, None);
    }

    #[test]
    fn usual_presets_on_a_vertex() {
        use mapache_core::testkit::Builder;
        let idx = PresetIndex::builtin();
        let ids = |v: &[PresetRef]| v.iter().map(|&r| idx.get(r).id.clone()).collect::<Vec<_>>();
        let build = |minor_line: bool| {
            let mut b = Builder::new();
            let (x, y, z, m) = (b.point(0.0, 0.0), b.point(0.0, 0.001), b.point(0.0, 0.002), b.point(0.001, 0.001));
            b.way(&[x, y], &[("power", "line")]);
            b.way(&[y, z], &[("power", "line")]);
            if minor_line {
                b.way(&[y, m], &[("power", "minor_line")]);
            }
            let (h1, h2, h3, wall) = (b.point(0.01, 0.0), b.point(0.01, 0.001), b.point(0.011, 0.001), b.point(0.0105, 0.0));
            b.way(&[h1, wall, h2, h3, h1], &[("building", "house")]);
            let (o1, o2, o3, edge) = (b.point(0.02, 0.0), b.point(0.02, 0.001), b.point(0.021, 0.001), b.point(0.0205, 0.0));
            let outer = b.way(&[o1, edge, o2, o3, o1], &[]);
            b.rel(&[(Prim::Way(outer), "outer")], &[("type", "multipolygon"), ("building", "house")]);
            let (lone, end) = (b.point(0.03, 0.0), b.point(0.03, 0.001));
            b.way(&[lone, end], &[("highway", "residential")]);
            (b.done(), y, wall, edge, lone)
        };
        let (ds, y, wall, edge, lone) = build(false);
        let (on_line, by) = idx.expected_vertices(&ds, y);
        assert_eq!(ids(&on_line)[..3], ["power/tower", "power/portal", "power/pole"]);
        assert_eq!(ids(&by), ["power/line"]);
        assert_eq!(ids(&idx.expected_vertices(&ds, wall).0), ["entrance"]);
        assert_eq!(ids(&idx.expected_vertices(&ds, edge).0), ["entrance"]);
        let (none, by) = idx.expected_vertices(&ds, lone);
        assert!(none.is_empty() && by.is_empty());
        let (ds, y, ..) = build(true);
        let (both, by) = idx.expected_vertices(&ds, y);
        let both = ids(&both);
        assert_eq!(by.len(), 2);
        let at = |id: &str| both.iter().position(|x| x == id).unwrap();
        for shared in ["power/tower", "power/pole", "power/transformer", "power/portal"] {
            assert!(at(shared) < at("power/switch") && at(shared) < at("highway/street_lamp"), "{both:?}");
        }
        assert!(at("power/pole") < at("power/portal"), "{both:?}");
        assert_eq!(both.iter().filter(|x| *x == "power/pole").count(), 1, "each once");
    }

    #[test]
    fn builtin_packs_parse_and_reference_valid_fields() {
        let idx = PresetIndex::builtin();
        for (pack, _) in idx.packs() {
            for p in &pack.presets {
                for f in &p.fields {
                    assert!(pack.fields.contains_key(f), "{}: unknown field {f}", p.id);
                }
            }
        }
    }

    #[test]
    fn fields_of_several_yes_no_keys() {
        let idx = PresetIndex::builtin();
        let field = |id: &str| idx.packs().find_map(|(p, _)| p.fields.get(id).cloned()).unwrap();
        let pay = field("payment_multi");
        assert_eq!((pay.kind, pay.key.as_str()), (FieldKind::Checks, "payment:"));
        let keys = pay.check_keys(["payment:cash", "payment:bizum", "name"].into_iter());
        assert!(keys.contains(&("payment:cash".into(), "cash".into())));
        assert!(keys.contains(&("payment:bizum".into(), "bizum".into())));
        assert!(!keys.iter().any(|(k, _)| k == "name"));
        let gender = field("gender");
        assert_eq!(gender.kind, FieldKind::Checks);
        assert_eq!(gender.check_keys(std::iter::empty()).len(), 3);
        assert!(pay.in_use(["payment:bizum"].into_iter()) && !pay.in_use(["name"].into_iter()));
        assert!(gender.in_use(["unisex"].into_iter()));
        let name = field("name");
        assert_eq!(name.kind, FieldKind::Localized);
        let official = field("official_name");
        assert!(official.in_use(["official_name:eu"].into_iter()) && !official.in_use(["official_name:etymology"].into_iter()));
        let insta = field("contact/instagram");
        assert_eq!(insta.kind, FieldKind::Identifier);
        assert_eq!(insta.link("museo guggen").as_deref(), Some("https://instagram.com/museo%20guggen"));
        assert_eq!(insta.id_in_url("https://www.instagram.com/guggenheimbilbao/").as_deref(), Some("guggenheimbilbao"));
        assert_eq!(insta.id_in_url("guggenheimbilbao"), None);
        let fhrs = field("fhrs/id-GB");
        assert!(fhrs.valid("12345") && !fhrs.valid("abc"));
        assert_eq!(field("check_date").kind, FieldKind::Date);
        assert_eq!(field("colour").kind, FieldKind::Colour);
        let wd = field("wikidata");
        assert_eq!((wd.kind, wd.key.as_str()), (FieldKind::Wikidata, "wikidata"));
        assert_eq!(wd.keys, ["wikidata", "wikipedia"]);
        let toilets = idx.find("amenity/toilets").unwrap();
        assert!(idx.fields(toilets, &[], None).iter().chain(idx.more_fields(toilets, &[], None).iter()).any(|f| f.keys.contains(&"unisex".to_string())));
    }

    #[test]
    fn outdated_tags_take_several_values() {
        let f = Deprecation::filled;
        assert_eq!(f("$1", &["a", "b"]), "a");
        assert_eq!(f("$2;$1 x", &["a", "b"]), "b;a x");
        assert_eq!(f("$1", &["$2", "b"]), "$2");
        assert_eq!((f("$5", &["a"]), f("$0 $", &["a"]), f("no", &["a"])), ("$5".into(), "$0 $".into(), "no".into()));
        let d = |json: &str| serde_json::from_str::<Deprecation>(json).unwrap();
        assert_eq!(d(r#"{"old":{"a":"*","b":"*"},"replace":{"c":"$2"}}"#).unfilled(), None);
        assert_eq!(d(r#"{"old":{"a":"*"},"replace":{"c":"$2"}}"#).unfilled(), Some("$2"));
        assert_eq!(d(r#"{"old":{"a":"b"},"replace":{"charge":"$5"}}"#).unfilled(), None, "a price");
    }

    #[test]
    fn spanish_presets_with_english_fallback_and_both_search_terms() {
        let idx = PresetIndex::builtin_in("es");
        let (ds, w) = ds_with(&[("building", "yes")], true);
        let r = idx.match_prim(&ds, w).unwrap();
        assert_eq!(idx.get(r).name, "Edificación");
        let name = &idx.pack_of(r).fields["name"];
        assert_eq!(name.label, "Nombre");
        for q in ["edificio", "building"] {
            assert!(idx.search(q, None, None).iter().any(|&h| idx.get(h).id == "building"), "{q}");
        }
    }

    #[test]
    fn a_closed_way_not_yet_an_area_takes_area_presets_too() {
        let geoms = |tags: &[(&str, &str)], closed: bool| {
            let (ds, p) = ds_with(tags, closed);
            geometries_for(&ds, p)
        };
        assert_eq!(geoms(&[], true), [Geometry::Line, Geometry::Area]);
        assert_eq!(geoms(&[("highway", "pedestrian")], true), [Geometry::Line, Geometry::Area]);
        assert_eq!(geoms(&[], false), [Geometry::Line]);
        assert_eq!(geoms(&[("building", "yes")], true), [Geometry::Area]);
        assert_eq!(geoms(&[("area", "no")], true), [Geometry::Line]);
    }

    #[test]
    fn a_preset_fits_a_selection_when_every_object_takes_it() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let a = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Tags::default(), LatLon::from_degrees(0.0, 0.001));
        let c = ds.load_node(m(3), Tags::default(), LatLon::from_degrees(0.001, 0.0));
        let poi = ds.load_node(m(4), Tags::default(), LatLon::from_degrees(0.002, 0.002));
        let round = ds.load_way(m(10), Tags::default(), vec![a, b, c, a]);
        let open = ds.load_way(m(11), Tags::default(), vec![a, b]);
        ds.finish_load();
        let (poi, round, open) = (Prim::Node(poi), Prim::Way(round), Prim::Way(open));
        let fits = |preset: &[Geometry], sel: &[Prim]| fits_all(preset, &selection_geometries(&ds, sel));
        assert!(!fits(&[Geometry::Area], &[poi]));
        assert!(fits(&[Geometry::Point, Geometry::Area], &[poi]));
        assert!(fits(&[Geometry::Line], &[round, open]));
        assert!(!fits(&[Geometry::Area], &[round, open]));
        assert!(fits(&[Geometry::Area], &[round]));
        assert!(!fits(&[Geometry::Point], &[poi, open]));
        assert!(fits(&[Geometry::Point, Geometry::Line], &[poi, open]));
        assert_eq!(selection_geometries(&ds, &[round, round, open]).len(), 2);
    }

    fn ds_with(tags: &[(&str, &str)], closed: bool) -> (DataSet, Prim) {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let a = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Tags::default(), LatLon::from_degrees(0.0, 0.001));
        let c = ds.load_node(m(3), Tags::default(), LatLon::from_degrees(0.001, 0.0));
        let t = ds.make_tags(tags.iter().copied());
        let nodes = if closed { vec![a, b, c, a] } else { vec![a, b] };
        let w = ds.load_way(m(10), t, nodes);
        ds.finish_load();
        (ds, Prim::Way(w))
    }

    #[test]
    fn matches_most_specific() {
        let idx = PresetIndex::builtin();
        let (ds, w) = ds_with(&[("building", "house")], true);
        assert_eq!(idx.get(idx.match_prim(&ds, w).unwrap()).id, "building/house");
        let (ds, w) = ds_with(&[("building", "yes")], true);
        assert_eq!(idx.get(idx.match_prim(&ds, w).unwrap()).id, "building");
        let (ds, w) = ds_with(&[("highway", "residential")], false);
        assert_eq!(idx.get(idx.match_prim(&ds, w).unwrap()).id, "highway/residential");
    }

    #[test]
    fn building_parts_are_areas() {
        let idx = PresetIndex::builtin();
        let (ds, w) = ds_with(&[("building:part", "yes")], true);
        assert_eq!(geometry_of(&ds, w), Geometry::Area);
        assert_eq!(idx.get(idx.match_prim(&ds, w).unwrap()).id, "building_part");
    }

    #[test]
    fn search_folds_accents() {
        let idx = PresetIndex::builtin();
        let r = idx.search("building", Some(Geometry::Area), None);
        assert!(!r.is_empty());
        let r2 = idx.search("bus stop", None, None);
        assert!(r2.iter().any(|&x| idx.get(x).id == "public_transport/platform/bus_point"));
        assert_eq!(fold("Vía Pública"), "via publica");
        assert_eq!(fold("São Paulo, Łódź, Straße, Œuvre"), "sao paulo, lodz, strasse, oeuvre");
    }

    #[test]
    fn fields_that_need_a_tag_and_structure() {
        let idx = PresetIndex::builtin();
        let fields = idx.fields(idx.find("highway/residential").unwrap(), &[], None);
        let tunnel_name = fields.iter().find(|f| f.key == "tunnel:name").unwrap();
        let tags = |pairs: &'static [(&'static str, &'static str)]| move |k: &str| pairs.iter().find(|(pk, _)| *pk == k).map(|(_, v)| *v);
        assert!(!tunnel_name.applies(tags(&[("highway", "residential")])), "no tunnel, no tunnel name");
        assert!(tunnel_name.applies(tags(&[("tunnel", "yes")])));
        assert!(!tunnel_name.applies(tags(&[("tunnel", "no")])));
        assert!(tunnel_name.applies(tags(&[("tunnel:name", "Túnel")])), "a value shows it anyway");
        let structure = fields.iter().find(|f| f.kind == FieldKind::Structure).unwrap();
        assert!(structure.keys.contains(&"bridge".to_string()) && structure.keys.contains(&"tunnel".to_string()));
        assert_eq!(structure.option_label("bridge"), "Bridge");
        let access = fields.iter().find(|f| f.kind == FieldKind::Access).expect("an access field");
        assert_eq!(access.keys, ["access", "foot", "motor_vehicle", "bicycle", "horse"]);
        assert_eq!(access.key_labels.get("bicycle").map(String::as_str), Some("Bicycles"));
        assert!(access.options.contains(&"dismount".to_string()));
        assert_eq!(access.option_label("dismount"), "Dismount");
        assert!(access.option_descriptions.get("dismount").is_some_and(|d| d.contains("dismount")));
        assert!(access.in_use(["highway", "bicycle"].into_iter()));
    }

    #[test]
    fn id_schema_is_complete() {
        let idx = PresetIndex::builtin();
        assert!(idx.len() > 1500, "{} presets", idx.len());
        let bench = idx.find("amenity/bench").unwrap();
        let labels: Vec<&str> = idx.fields(bench, &[], None).iter().map(|f| f.label.as_str()).collect();
        assert!(labels.contains(&"Backrest"), "{labels:?}");
        let surface = idx.fields(idx.find("highway/residential").unwrap(), &[], None).into_iter().find(|f| f.key == "surface").unwrap();
        assert!(surface.options.contains(&"asphalt".to_string()));
        assert_eq!(surface.option_label("paving_stones"), "Paving Stones");
        let more = idx.more_fields(bench, &[], None);
        assert!(more.iter().any(|f| f.key == "website" || f.key == "wheelchair"));
        let house = idx.find("building/house").unwrap();
        let addr = idx.fields(house, &[], None).into_iter().find(|f| f.kind == FieldKind::Address).unwrap();
        assert!(addr.keys.contains(&"addr:street".to_string()) && addr.keys.contains(&"addr:housenumber".to_string()));
    }

    #[test]
    fn a_key_is_one_field() {
        let idx = PresetIndex::builtin();
        for id in ["highway/crossing/marked", "highway/crossing/zebra"] {
            let r = idx.find(id).unwrap();
            let fields = idx.fields(r, &[], None);
            let markings: Vec<_> = fields.iter().filter(|f| f.key == "crossing:markings").collect();
            assert_eq!(markings.len(), 1, "{id}");
            assert!(!markings[0].regional());
            assert!(markings[0].options.iter().any(|o| o == "ladder"));
            let more = idx.more_fields(r, &[], None);
            let mut keys: Vec<&str> = fields.iter().chain(&more).map(|f| f.key.as_str()).filter(|k| !k.is_empty()).collect();
            let n = keys.len();
            keys.sort();
            keys.dedup();
            assert_eq!(keys.len(), n, "{id}: a key shown twice");
            let markings = |at: LatLon| idx.fields(r, &[], Some(&Here::of(at))).into_iter().filter(|f| f.key == "crossing:markings").map(|f| f.regional()).collect::<Vec<_>>();
            assert_eq!(markings(LatLon::from_degrees(52.52, 13.40)), [true], "{id}");
            assert_eq!(markings(LatLon::from_degrees(40.42, -3.70)), [false], "{id}");
        }
    }

    #[test]
    fn fields_for_the_object_s_geometry_and_place() {
        let idx = PresetIndex::builtin();
        let has = |r: PresetRef, g: Geometry, here: Option<&Here>, key: &str| idx.fields(r, &[g], here).iter().chain(&idx.more_fields(r, &[g], here)).any(|f| f.key == key);
        let hiking = idx.find("type/route/hiking").unwrap();
        assert!(!has(hiking, Geometry::Relation, None, "ele"));
        assert!(has(idx.find("natural/peak").unwrap(), Geometry::Point, None, "ele"));
        let madrid = Here::of(LatLon::from_degrees(40.42, -3.70));
        let wellington = Here::of(LatLon::from_degrees(-41.29, 174.78));
        let rome = Here::of(LatLon::from_degrees(41.90, 12.50));
        let bench = idx.find("amenity/bench").unwrap();
        assert!(!has(bench, Geometry::Point, Some(&madrid), "ref:linz:place_id"));
        assert!(has(bench, Geometry::Point, Some(&wellington), "ref:linz:place_id"));
        assert!(has(hiking, Geometry::Relation, Some(&rome), "cai_scale"));
        assert!(!has(hiking, Geometry::Relation, Some(&madrid), "cai_scale"));
        assert!(has(hiking, Geometry::Relation, None, "cai_scale"));
    }

    #[test]
    fn presets_for_the_object_s_place() {
        mapache_core::borders::set_real_places(|server| server != Some("elsewhere"));
        let idx = PresetIndex::builtin();
        let link_at = |lat: f64, lon: f64, server: Option<&str>| {
            let mut ds = DataSet::new();
            let m = |id| Meta { id, ..Default::default() };
            let a = ds.load_node(m(1), Tags::default(), LatLon::from_degrees(lat, lon));
            let b = ds.load_node(m(2), Tags::default(), LatLon::from_degrees(lat, lon + 0.001));
            let t = ds.make_tags([("highway", "motorway_link")]);
            let w = ds.load_way(m(10), t, vec![a, b]);
            ds.finish_load();
            ds.server = server.map(str::to_string);
            idx.get(idx.match_prim(&ds, Prim::Way(w)).unwrap()).id.clone()
        };
        assert_eq!(link_at(39.0, -98.0, None), "highway/motorway_link-US-CA");
        assert_eq!(link_at(40.42, -3.70, None), "highway/motorway_link");
        assert_eq!(link_at(39.0, -98.0, Some("elsewhere")), "highway/motorway_link");
        for order in [["thing", "thing-IT"], ["thing-IT", "thing"]] {
            let preset = |id: &str| format!(r#"{{"id":"{id}","name":"{id}","geometry":["point"],"tags":{{"amenity":"thing"}}{}}}"#, if id.ends_with("IT") { r#","locations":{"include":["it"]}"# } else { "" });
            let pack = Pack::from_json(&format!(r#"{{"id":"p","name":"P","version":"1","presets":[{},{}]}}"#, preset(order[0]), preset(order[1]))).unwrap();
            let idx = PresetIndex::new(vec![pack]);
            let thing_at = |lat: f64, lon: f64, server: Option<&str>| {
                let mut ds = DataSet::new();
                let t = ds.make_tags([("amenity", "thing")]);
                let n = ds.load_node(Meta { id: 1, ..Default::default() }, t, LatLon::from_degrees(lat, lon));
                ds.finish_load();
                ds.server = server.map(str::to_string);
                idx.get(idx.match_prim(&ds, Prim::Node(n)).unwrap()).id.clone()
            };
            assert_eq!(thing_at(41.90, 12.50, None), "thing-IT", "{order:?}");
            assert_eq!(thing_at(40.42, -3.70, None), "thing", "{order:?}");
            assert_eq!(thing_at(41.90, 12.50, Some("elsewhere")), "thing", "{order:?}");
        }
        let blue_plaque = |at: Option<&Here>| idx.search("blue plaque", None, at).iter().any(|&r| idx.get(r).id == "historic/memorial/blue_plaque-GB-IE");
        assert!(blue_plaque(Some(&Here::of(LatLon::from_degrees(51.50, -0.12)))));
        assert!(!blue_plaque(Some(&Here::of(LatLon::from_degrees(40.42, -3.70)))));
        assert!(blue_plaque(None));
        assert!(idx.search("", None, None).iter().all(|&r| !idx.get(r).id.starts_with('@')));
    }

    #[test]
    fn matches_a_bus_stop_node() {
        let idx = PresetIndex::builtin();
        let mut ds = DataSet::new();
        let t = ds.make_tags([("highway", "bus_stop"), ("public_transport", "platform"), ("bus", "yes")]);
        let n = ds.load_node(Meta { id: 1, ..Default::default() }, t, LatLon::from_degrees(0.0, 0.0));
        ds.finish_load();
        let r = idx.match_prim(&ds, Prim::Node(n)).unwrap();
        assert_eq!(idx.get(r).id, "public_transport/platform/bus_point");
    }

    #[test]
    fn a_superroute_is_the_route_it_says() {
        let idx = PresetIndex::builtin();
        let mut ds = DataSet::new();
        let mut rel = |id: i64, tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            Prim::Relation(ds.load_relation(Meta { id, ..Default::default() }, t, Vec::new()))
        };
        let hiking = rel(1, &[("type", "superroute"), ("route", "hiking")]);
        let bare = rel(2, &[("type", "superroute")]);
        let route = rel(3, &[("type", "route"), ("route", "hiking")]);
        let other = rel(4, &[("type", "collection"), ("route", "hiking")]);
        ds.finish_load();
        let id = |idx: &PresetIndex, p| idx.match_prim(&ds, p).map(|r| idx.get(r).id.clone());
        assert_eq!(id(&idx, hiking).as_deref(), Some("type/route/hiking"));
        assert_eq!(id(&idx, bare).as_deref(), Some("type/route"));
        assert_eq!(id(&idx, other), None);
        let bicycle = idx.find("type/route/bicycle").unwrap();
        let set = |k: &str, v: &str| (k.to_string(), Some(v.to_string()));
        assert_eq!(idx.changes_for(&ds, hiking, bicycle), vec![set("route", "bicycle")]);
        assert_eq!(idx.changes_for(&ds, route, bicycle), vec![set("route", "bicycle"), set("type", "route")]);
        assert!(idx.changes_for(&ds, hiking, idx.find("type/route_master").unwrap()).contains(&set("type", "route_master")));
        let mut packs = builtin_packs();
        packs.push(Pack::from_json(r#"{"id":"mine","name":"Mine","version":"1","presets":[{"id":"super","name":"Super","geometry":["relation"],"tags":{"type":"superroute"}}]}"#).unwrap());
        assert_eq!(id(&PresetIndex::new(packs), hiking).as_deref(), Some("super"));
    }

    #[test]
    fn multipolygons_are_areas() {
        let idx = PresetIndex::builtin();
        let rel = |tags: &[(&str, &str)]| {
            let (mut ds, w) = ds_with(&[], true);
            let t = ds.make_tags(tags.iter().copied());
            let role = ds.intern("outer");
            let r = ds.load_relation(Meta { id: 20, ..Default::default() }, t, vec![mapache_core::Member { prim: w, role }]);
            ds.finish_load();
            (ds, Prim::Relation(r))
        };
        let (ds, forest) = rel(&[("type", "multipolygon"), ("landuse", "forest")]);
        assert_eq!(geometry_of(&ds, forest), Geometry::Area);
        let m = idx.match_prim(&ds, forest).unwrap();
        assert_eq!(idx.get(m).id, "landuse/forest");
        assert!(idx.geometry_mismatch(&ds, forest).is_none());
        let (ds, bare) = rel(&[("type", "multipolygon")]);
        let m = idx.match_prim(&ds, bare).unwrap();
        assert_eq!(idx.get(m).id, "type/multipolygon");
        let ch = idx.apply_changes(Some(m), idx.find("landuse/forest").unwrap(), |_| None);
        assert_eq!(ch, vec![("landuse".to_string(), Some("forest".to_string()))]);
        let (ds, route) = rel(&[("type", "route"), ("route", "bus")]);
        assert_eq!(geometry_of(&ds, route), Geometry::Relation);
    }

    #[test]
    fn apply_changes_replaces_identifying_tags() {
        let idx = PresetIndex::builtin();
        let old = idx.find("building").unwrap();
        let new = idx.find("building/house").unwrap();
        let ch = idx.apply_changes(Some(old), new, |_| None);
        assert_eq!(ch, vec![("building".to_string(), Some("house".to_string()))]);
    }

    #[test]
    fn several_values_and_numbered_keys() {
        let mut packs = builtin_packs();
        for f in packs[0].fields.values_mut().filter(|f| f.key == "panoramax") {
            f.separator = Some(";".into());
            f.numbered = true;
        }
        let idx = PresetIndex::new(packs);
        let f = idx.value_field("panoramax").expect("iD's panoramax field");
        let (a, b) = ("0c5a7f3e-1d2b-4c3a-9e8f-7a6b5c4d3e2f", "1d6b8a4f-2e3c-5d4b-af90-8b7c6d5e4f30");
        assert!(f.valid(&format!("{a};{b}")));
        assert!(f.valid(&format!("{a} ; {b}")));
        assert!(!f.valid(&format!("{a};nope")));
        assert_eq!(f.values(&format!("{a};{b};")), [a, b]);
        assert!(f.link(b).unwrap().ends_with(b));
        assert!(idx.value_field("panoramax:1").is_some_and(|g| g.key == "panoramax"));
        assert!(f.has_key("panoramax:12") && !f.has_key("panoramax:x") && !f.has_key("panoramax:"));
        assert!(idx.value_field("panoramax:x").is_none());
        assert!(f.in_use(["amenity", "panoramax:1"].into_iter()) && !f.in_use(["panoramax:x"].into_iter()));
        let ig = idx.value_field("contact:instagram").unwrap();
        assert_eq!(ig.values("a;b"), ["a;b"]);
        assert!(idx.value_field("contact:instagram:1").is_none());
        assert_eq!(numbered_base("ref:FR:SIRET"), None);
        assert_eq!(numbered_base("name:1"), Some("name"));
    }

    #[test]
    fn addresses_are_their_own_links() {
        let idx = PresetIndex::builtin();
        let web = idx.value_field("website").expect("iD's website field");
        assert_eq!(web.link("https://example.com/a?b=1").as_deref(), Some("https://example.com/a?b=1"));
        assert_eq!(web.link(" www.example.com/menu ").as_deref(), Some("https://www.example.com/menu"));
        assert_eq!(web.link("File:Bench.jpg"), None);
        assert_eq!(web.link("javascript:alert(1)"), None);
        assert_eq!(web.link("ftp://example.com"), None);
        assert_eq!(web.link("https://example.com/a b"), None);
        assert_eq!(web.link("https://"), None);
        assert_eq!(web.link("http:///path"), None);
        assert_eq!(web.link("HTTPS://Example.com").as_deref(), Some("HTTPS://Example.com"));
        assert_eq!(web.values("https://a.org; b.org"), ["https://a.org", "b.org"]);
        let phone = idx.value_field("phone").expect("iD's phone field");
        assert_eq!(phone.link("+34 91 123 45 67").as_deref(), Some("tel:+34911234567"));
        assert_eq!(phone.link("ask inside"), None);
        assert_eq!(phone.link("+34 912 + 5").as_deref(), Some("tel:+349125"));
        assert_eq!(phone.values("+34 91 123 45 67;ext=100;+34 600 000 000"), ["+34 91 123 45 67;ext=100", "+34 600 000 000"]);
        assert_eq!(phone.link("+34 91 123 45 67;ext=100").as_deref(), Some("tel:+34911234567;ext=100"));
        assert_eq!(phone.values("+34 91 123 45 67; Ext=100"), ["+34 91 123 45 67; Ext=100"]);
        assert_eq!(phone.link("+34 91 123 45 67; Ext=100").as_deref(), Some("tel:+34911234567;ext=100"));
        assert_eq!(phone.values(";a;;b;"), ["a", "b"]);
        assert_eq!(phone.link("+1-978-750-1900 ext. 4309").as_deref(), Some("tel:+19787501900;ext=4309"));
        assert_eq!(phone.link("+1-905-688-5550x3369").as_deref(), Some("tel:+19056885550;ext=3369"));
        let email = idx.value_field("email").expect("iD's email field");
        assert_eq!(email.link("info@example.com").as_deref(), Some("mailto:info@example.com"));
        assert_eq!(email.link("mailto:info@example.com").as_deref(), Some("mailto:info@example.com"));
        assert_eq!(email.link("nobody"), None);
        assert_eq!(email.link("@"), None);
        assert_eq!(email.link("a@"), None);
        let mut f = web.clone();
        f.url_format = Some("file:///{value}".into());
        assert_eq!(f.link("etc/passwd"), None);
    }

    #[test]
    fn value_fields_follow_the_enabled_packs() {
        let mut idx = PresetIndex::builtin();
        let g = idx.generation();
        idx.set_enabled(BUILT_IN, false);
        assert!(idx.value_field("panoramax").is_none());
        assert_ne!(idx.generation(), g);
        idx.set_enabled(BUILT_IN, true);
        assert!(idx.value_field("panoramax").is_some());
    }

    #[test]
    fn every_value_pattern_reads() {
        let idx = PresetIndex::builtin();
        for f in idx.value_fields() {
            if let Some(p) = &f.pattern {
                assert!(regex::Regex::new(p).is_ok(), "{}: {p}", f.key);
            }
        }
    }
}
