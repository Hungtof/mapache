use std::collections::BTreeMap;

use mapache_presets as mp;
use serde::{Deserialize, Serialize};

use crate::pack::{Pack, Text};

pub type Words = BTreeMap<String, Vec<String>>;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    pub id: String,
    #[serde(default, skip_serializing_if = "Text::is_empty")]
    pub name: Text,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub terms: Words,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub aliases: Words,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub geometry: Vec<mp::Geometry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub tags: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub add_tags: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub remove_tags: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub more_fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub match_score: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub searchable: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<Role>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub expected_vertices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "mp::location_set")]
    pub location_set: Option<mp::LocationSet>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub role: String,
    #[serde(default, skip_serializing_if = "Text::is_empty")]
    pub label: Text,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub types: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub key: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Text::is_empty")]
    pub label: Text,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<mp::FieldKind>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub option_labels: BTreeMap<String, Text>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub option_descriptions: BTreeMap<String, Text>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub key_labels: BTreeMap<String, Text>,
    #[serde(default, skip_serializing_if = "Text::is_empty")]
    pub placeholder: Text,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub universal: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires: Option<mp::Requires>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub geometry: Vec<mp::Geometry>,
    #[serde(default, skip_serializing_if = "Option::is_none", with = "mp::location_set")]
    pub location_set: Option<mp::LocationSet>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url_format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub separator: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numbered: Option<bool>,
}

pub use mp::Deprecation;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PresetsOf {
    pub id: String,
    pub name: Text,
    pub version: String,
}

fn pick<T: Clone>(base: &T, over: &T, says: impl Fn(&T) -> bool) -> T {
    if says(over) { over.clone() } else { base.clone() }
}

fn some<T>(o: &Option<T>) -> bool {
    o.is_some()
}

fn full<K, V>(m: &BTreeMap<K, V>) -> bool {
    !m.is_empty()
}

fn listed<T>(v: &[T]) -> bool {
    !v.is_empty()
}

impl Preset {
    pub fn merged(&self, over: &Preset) -> Preset {
        Preset {
            id: self.id.clone(),
            name: pick(&self.name, &over.name, |t| !t.is_empty()),
            terms: pick(&self.terms, &over.terms, full),
            aliases: pick(&self.aliases, &over.aliases, full),
            geometry: pick(&self.geometry, &over.geometry, |v| listed(v)),
            tags: pick(&self.tags, &over.tags, full),
            add_tags: pick(&self.add_tags, &over.add_tags, full),
            remove_tags: pick(&self.remove_tags, &over.remove_tags, full),
            fields: pick(&self.fields, &over.fields, |v| listed(v)),
            more_fields: pick(&self.more_fields, &over.more_fields, |v| listed(v)),
            match_score: pick(&self.match_score, &over.match_score, some),
            searchable: pick(&self.searchable, &over.searchable, some),
            roles: pick(&self.roles, &over.roles, |v| listed(v)),
            icon: pick(&self.icon, &over.icon, some),
            expected_vertices: pick(&self.expected_vertices, &over.expected_vertices, |v| listed(v)),
            location_set: pick(&self.location_set, &over.location_set, some),
        }
    }

    pub fn in_lang(&self, lang: &str) -> mp::Preset {
        mp::Preset {
            id: self.id.clone(),
            name: self.name.get(lang).map(str::to_string).unwrap_or_else(|| humanize(&self.id)),
            terms: words(&self.terms, lang),
            aliases: words(&self.aliases, lang),
            geometry: self.geometry.clone(),
            tags: self.tags.clone(),
            add_tags: self.add_tags.clone(),
            remove_tags: self.remove_tags.clone(),
            fields: self.fields.clone(),
            more_fields: self.more_fields.clone(),
            match_score: self.match_score.unwrap_or(1.0),
            searchable: self.searchable.unwrap_or(true),
            roles: self.roles.iter().map(|r| mp::Role { role: r.role.clone(), label: r.label.get(lang).unwrap_or(&r.role).to_string(), types: r.types.clone() }).collect(),
            icon: self.icon.clone(),
            expected_vertices: self.expected_vertices.clone(),
            locations: self.location_set.clone(),
        }
    }
}

impl Field {
    pub fn merged(&self, over: &Field) -> Field {
        Field {
            id: self.id.clone(),
            key: pick(&self.key, &over.key, |k| !k.is_empty()),
            keys: pick(&self.keys, &over.keys, |v| listed(v)),
            label: pick(&self.label, &over.label, |t| !t.is_empty()),
            kind: pick(&self.kind, &over.kind, some),
            options: pick(&self.options, &over.options, |v| listed(v)),
            option_labels: pick(&self.option_labels, &over.option_labels, full),
            option_descriptions: pick(&self.option_descriptions, &over.option_descriptions, full),
            key_labels: pick(&self.key_labels, &over.key_labels, full),
            placeholder: pick(&self.placeholder, &over.placeholder, |t| !t.is_empty()),
            universal: pick(&self.universal, &over.universal, some),
            requires: pick(&self.requires, &over.requires, some),
            geometry: pick(&self.geometry, &over.geometry, |v| listed(v)),
            location_set: pick(&self.location_set, &over.location_set, some),
            url_format: pick(&self.url_format, &over.url_format, some),
            pattern: pick(&self.pattern, &over.pattern, some),
            separator: pick(&self.separator, &over.separator, some),
            numbered: pick(&self.numbered, &over.numbered, some),
        }
    }

    pub fn in_lang(&self, lang: &str) -> mp::Field {
        let texts = |m: &BTreeMap<String, Text>| m.iter().filter_map(|(k, t)| Some((k.clone(), t.get(lang)?.to_string()))).collect();
        mp::Field {
            key: self.key.clone(),
            keys: self.keys.clone(),
            label: self.label.get(lang).map(str::to_string).unwrap_or_else(|| humanize(&self.id)),
            kind: self.kind.unwrap_or(mp::FieldKind::Text),
            options: self.options.clone(),
            option_labels: texts(&self.option_labels),
            option_descriptions: texts(&self.option_descriptions),
            key_labels: texts(&self.key_labels),
            placeholder: self.placeholder.get(lang).unwrap_or_default().to_string(),
            universal: self.universal.unwrap_or(false),
            requires: self.requires.clone(),
            geometry: self.geometry.clone(),
            locations: self.location_set.clone(),
            url_format: self.url_format.clone(),
            pattern: self.pattern.clone(),
            separator: self.separator.clone(),
            numbered: self.numbered.unwrap_or(false),
        }
    }
}

fn humanize(id: &str) -> String {
    mapache_core::text::capitalize(&id.rsplit('/').next().unwrap_or(id).replace('_', " "))
}

fn words(w: &Words, lang: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in [lang, "en"] {
        for x in w.get(l).into_iter().flatten() {
            if !out.contains(x) {
                out.push(x.clone());
            }
        }
    }
    out
}

pub fn presets_in(pack: &Pack, lang: &str) -> Option<mp::Pack> {
    if pack.presets.is_empty() && pack.fields.is_empty() && pack.deprecated.is_empty() {
        return None;
    }
    let (id, name, version) = match &pack.presets_of {
        Some(o) => (&o.id, &o.name, &o.version),
        None => (&pack.id, &pack.name, &pack.version),
    };
    Some(mp::Pack {
        id: id.clone(),
        name: name.get(lang).unwrap_or(id).to_string(),
        version: version.clone(),
        description: pack.description.get(lang).unwrap_or_default().to_string(),
        fields: pack.fields.iter().map(|f| (f.id.clone(), f.in_lang(lang))).collect(),
        presets: pack.presets.iter().map(|p| p.in_lang(lang)).collect(),
        deprecated: pack.deprecated.clone(),
        from_packs: true,
    })
}

pub(crate) fn from_languages(en: &mp::Pack, others: &[(&str, mp::Pack)]) -> (Vec<Field>, Vec<Preset>) {
    let text = |en: &str, of: &dyn Fn(&mp::Pack) -> Option<String>| {
        let mut m = BTreeMap::from([("en".to_string(), en.to_string())]);
        for (l, p) in others {
            if let Some(t) = of(p).filter(|t| t != en && !t.is_empty()) {
                m.insert(l.to_string(), t);
            }
        }
        Text(if en.is_empty() && m.len() == 1 { BTreeMap::new() } else { m })
    };
    let words = |en: &[String], of: &dyn Fn(&mp::Pack) -> Vec<String>| {
        let mut w: Words = BTreeMap::new();
        if !en.is_empty() {
            w.insert("en".to_string(), en.to_vec());
        }
        for (l, p) in others {
            let own: Vec<String> = of(p).into_iter().filter(|x| !en.contains(x)).collect();
            if !own.is_empty() {
                w.insert(l.to_string(), own);
            }
        }
        w
    };
    let texts = |en: &BTreeMap<String, String>, of: &dyn Fn(&mp::Pack) -> BTreeMap<String, String>| -> BTreeMap<String, Text> {
        let local: Vec<(&str, BTreeMap<String, String>)> = others.iter().map(|(l, p)| (*l, of(p))).collect();
        en.iter()
            .map(|(k, v)| {
                let mut m = BTreeMap::from([("en".to_string(), v.clone())]);
                for (l, lm) in &local {
                    if let Some(t) = lm.get(k).filter(|t| *t != v) {
                        m.insert(l.to_string(), t.clone());
                    }
                }
                (k.clone(), Text(m))
            })
            .collect()
    };

    let mut fields = Vec::new();
    for (id, f) in &en.fields {
        let at = |p: &mp::Pack| p.fields.get(id).filter(|x| x.key == f.key).cloned();
        fields.push(Field {
            id: id.clone(),
            key: f.key.clone(),
            keys: f.keys.clone(),
            label: text(&f.label, &|p| at(p).map(|x| x.label)),
            kind: Some(f.kind),
            options: f.options.clone(),
            option_labels: texts(&f.option_labels, &|p| at(p).map(|x| x.option_labels).unwrap_or_default()),
            option_descriptions: texts(&f.option_descriptions, &|p| at(p).map(|x| x.option_descriptions).unwrap_or_default()),
            key_labels: texts(&f.key_labels, &|p| at(p).map(|x| x.key_labels).unwrap_or_default()),
            placeholder: text(&f.placeholder, &|p| at(p).map(|x| x.placeholder)),
            universal: f.universal.then_some(true),
            requires: f.requires.clone(),
            geometry: f.geometry.clone(),
            location_set: f.locations.clone(),
            url_format: f.url_format.clone(),
            pattern: f.pattern.clone(),
            separator: f.separator.clone(),
            numbered: f.numbered.then_some(true),
        });
    }
    let mut presets = Vec::new();
    for (i, p) in en.presets.iter().enumerate() {
        let at = |x: &mp::Pack| x.presets.get(i).filter(|q| q.id == p.id).cloned();
        presets.push(Preset {
            id: p.id.clone(),
            name: text(&p.name, &|x| at(x).map(|q| q.name)),
            terms: words(&p.terms, &|x| at(x).map(|q| q.terms).unwrap_or_default()),
            aliases: words(&p.aliases, &|x| at(x).map(|q| q.aliases).unwrap_or_default()),
            geometry: p.geometry.clone(),
            tags: p.tags.clone(),
            add_tags: p.add_tags.clone(),
            remove_tags: p.remove_tags.clone(),
            fields: p.fields.clone(),
            more_fields: p.more_fields.clone(),
            match_score: (p.match_score != 1.0).then_some(p.match_score),
            searchable: (!p.searchable).then_some(false),
            roles: p.roles.iter().map(|r| Role { role: r.role.clone(), label: Text(BTreeMap::from([("en".to_string(), r.label.clone())])), types: r.types.clone() }).collect(),
            icon: p.icon.clone(),
            expected_vertices: p.expected_vertices.clone(),
            location_set: p.locations.clone(),
        });
    }
    (fields, presets)
}

pub fn problems(pack: &Pack, open: bool) -> Vec<String> {
    let mut errs = Vec::new();
    let mut seen = rustc_hash::FxHashSet::default();
    for p in &pack.presets {
        if !seen.insert(("preset", p.id.as_str())) {
            errs.push(format!("preset {} is defined twice", p.id));
        }
        if !open && p.tags.is_empty() && p.id.contains('/') {
            errs.push(format!("preset {}: no tags", p.id));
        }
    }
    for f in &pack.fields {
        if !seen.insert(("field", f.id.as_str())) {
            errs.push(format!("field {} is defined twice", f.id));
        }
        if !open && f.key.is_empty() && f.keys.is_empty() {
            errs.push(format!("field {}: no key", f.id));
        }
        if let Some(p) = &f.pattern
            && regex::Regex::new(p).is_err()
        {
            errs.push(format!("field {}: pattern {p:?} isn't a regular expression", f.id));
        }
    }
    if !open {
        let ids: rustc_hash::FxHashSet<&str> = pack.fields.iter().map(|f| f.id.as_str()).collect();
        for p in &pack.presets {
            if let Some(f) = p.fields.iter().chain(&p.more_fields).find(|f| !ids.contains(f.as_str())) {
                errs.push(format!("preset {}: no field {f}", p.id));
            }
        }
    }
    for d in &pack.deprecated {
        if d.old.is_empty() {
            errs.push("an outdated-tags entry with no old tags".to_string());
        }
        if let Some(v) = d.unfilled() {
            let old: Vec<String> = d.old.iter().map(|(k, v)| format!("{k}={v}")).collect();
            errs.push(format!("outdated tags {}: no * for {v}", old.join(" ")));
        }
    }
    errs
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::testkit::Builder;
    use mapache_core::{DataSet, Prim};

    const MAPACHE_ID: &str = include_str!("../../../packs/mapache-id/pack.json");

    fn crossings(tags: &[(&str, &str)]) -> (DataSet, [(Prim, &'static str); 4]) {
        let mut m = Builder::new();
        let with = |base: &[(&'static str, &'static str)]| -> Vec<(String, String)> {
            base.iter().map(|&(k, v)| (k.to_string(), v.to_string())).chain(tags.iter().map(|&(k, v)| (k.to_string(), v.to_string()))).collect()
        };
        fn refs(t: &[(String, String)]) -> Vec<(&str, &str)> {
            t.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect()
        }
        let a = m.point(0.0, 0.0);
        let n = m.node(0.0, 0.001, &refs(&with(&[("highway", "crossing")])));
        let b = m.point(0.0, 0.002);
        m.way(&[a, n, b], &[("highway", "residential")]);
        let mut way = |base: &[(&'static str, &'static str)]| {
            let (c, d) = (m.point(0.001, 0.0), m.point(0.001, 0.001));
            Prim::Way(m.way(&[c, d], &refs(&with(base))))
        };
        let foot = way(&[("highway", "footway"), ("footway", "crossing")]);
        let cycle = way(&[("highway", "cycleway"), ("cycleway", "crossing")]);
        let path = way(&[("highway", "path"), ("path", "crossing")]);
        (m.done(), [(Prim::Node(n), "highway/crossing"), (foot, "highway/footway/crossing"), (cycle, "highway/cycleway/crossing"), (path, "highway/path/crossing")])
    }

    #[test]
    fn crossings_are_known_by_either_tagging() {
        let idx = mp::PresetIndex::new(crate::manage::bundled_presets("en"));
        for (tags, kind) in [
            (&[][..], ""),
            (&[("crossing:signals", "no")], ""),
            (&[("crossing:signals", "yes")], "/signals"),
            (&[("crossing:signals", "yes"), ("crossing:markings", "zebra")], "/signals"),
            (&[("crossing:signals", "yes"), ("crossing:markings", "no")], "/signals"),
            (&[("crossing:signals", "no"), ("crossing:markings", "no")], "/no_markings"),
            (&[("crossing:signals", "no"), ("crossing:markings", "zebra")], "/markings"),
            (&[("crossing:markings", "yes")], "/markings"),
            (&[("crossing", "uncontrolled")], "/uncontrolled"),
            (&[("crossing", "marked")], "/marked"),
            (&[("crossing", "unmarked")], "/unmarked"),
            (&[("crossing", "traffic_signals")], "/traffic_signals"),
            (&[("crossing", "traffic_signals"), ("crossing:markings", "zebra")], "/traffic_signals"),
            (&[("crossing", "traffic_signals"), ("crossing:markings", "no")], "/traffic_signals"),
            (&[("crossing", "marked"), ("crossing:signals", "yes")], "/signals"),
            (&[("crossing", "marked"), ("crossing:markings", "no")], "/no_markings"),
            (&[("crossing", "unmarked"), ("crossing:markings", "zebra")], "/markings"),
        ] {
            let (ds, all) = crossings(tags);
            for (p, base) in all {
                assert_eq!(idx.get(idx.match_prim(&ds, p).unwrap()).id, format!("{base}{kind}"), "{tags:?}");
            }
        }
        let (ds, all) = crossings(&[("crossing", "informal"), ("crossing:markings", "no")]);
        assert_eq!(idx.get(idx.match_prim(&ds, all[1].0).unwrap()).id, "highway/footway/crossing/informal");
    }

    #[test]
    fn the_preset_adding_more_of_the_tags_wins_in_any_order() {
        let idx = mp::PresetIndex::new(crate::manage::bundled_presets("en"));
        let mut m = Builder::new();
        let (a, b) = (m.point(0.0, 0.0), m.point(0.0, 0.001));
        for (tags, want) in [
            ([("highway", "footway"), ("footway", "sidewalk")], "highway/footway/sidewalk"),
            ([("footway", "sidewalk"), ("highway", "footway")], "highway/footway/sidewalk"),
            ([("highway", "footway"), ("surface", "asphalt")], "highway/footway"),
        ] {
            let t = tags.map(|(k, v)| (m.ds.intern(k), m.ds.intern(v)));
            let w = m.way(&[a, b], &[]);
            m.ds.apply_all(vec![mapache_core::Edit::Tags { prim: Prim::Way(w), tags: Box::new(t) }]);
            assert_eq!(idx.get(idx.match_prim(&m.ds, Prim::Way(w)).unwrap()).id, want, "{tags:?}");
        }
        let n = m.node(0.0, 0.0, &[("man_made", "manhole"), ("manhole", "sewer"), ("utility", "sewerage")]);
        assert_eq!(idx.get(idx.match_prim(&m.ds, Prim::Node(n)).unwrap()).id, "man_made/manhole/sewer");
    }

    #[test]
    fn crossings_are_written_with_the_new_keys() {
        let idx = mp::PresetIndex::new(crate::manage::bundled_presets("en"));
        let keys = ["crossing", "crossing:markings", "crossing:signals"];
        let given = |tags: &[(&str, &str)], kind: &str| -> Vec<[Option<String>; 3]> {
            let (mut ds, all) = crossings(tags);
            all.iter()
                .map(|&(p, base)| {
                    let tags = ds.tags_with(p, idx.changes_for(&ds, p, idx.find(&format!("{base}{kind}")).unwrap()).iter());
                    ds.apply_all(vec![mapache_core::Edit::Tags { prim: p, tags }]);
                    keys.map(|k| ds.tag(p, k).map(str::to_string))
                })
                .collect()
        };
        for (tags, kind, want) in [
            (&[][..], "/uncontrolled", [None, Some("yes"), Some("no")]),
            (&[], "/unmarked", [None, Some("no"), Some("no")]),
            (&[], "/traffic_signals", [None, None, Some("yes")]),
            (&[("crossing", "unmarked")], "/uncontrolled", [None, Some("yes"), Some("no")]),
            (&[("crossing", "marked")], "/traffic_signals", [None, None, Some("yes")]),
            (&[("crossing", "tiger")], "/unmarked", [None, Some("no"), Some("no")]),
            (&[("crossing", "marked"), ("crossing:signals", "yes")], "/unmarked", [None, Some("no"), Some("no")]),
            (&[("crossing", "uncontrolled"), ("crossing:markings", "zebra")], "/uncontrolled", [None, Some("zebra"), Some("no")]),
            (&[("crossing:markings", "zebra"), ("crossing:signals", "yes")], "/uncontrolled", [None, Some("zebra"), Some("no")]),
            (&[("crossing:markings", "zebra"), ("crossing:signals", "no")], "/traffic_signals", [None, Some("zebra"), Some("yes")]),
            (&[("crossing:markings", "no"), ("crossing:signals", "no")], "/uncontrolled", [None, Some("yes"), Some("no")]),
        ] {
            for got in given(tags, kind) {
                assert_eq!(got.each_ref().map(|v| v.as_deref()), want, "{tags:?} made {kind}");
            }
        }
        for (g, name) in [(mp::Geometry::Vertex, "Marked Crossing"), (mp::Geometry::Line, "Marked Cycle Crossing")] {
            let found: Vec<_> = idx.search(name, Some(g), None).into_iter().filter(|&r| idx.get(r).name == name).collect();
            assert_eq!(found.len(), 1, "{name}");
            assert_eq!(idx.pack_of(found[0]).short_name(), "iD");
        }
    }

    #[test]
    fn crossings_and_sidewalks_have_ids_fields() {
        let ours: Pack = serde_json::from_str(MAPACHE_ID).unwrap();
        let ids: Pack = serde_json::from_str(include_str!("../../../packs/id-tagging-schema/pack.json")).unwrap();
        let id = |id: &str| ids.presets.iter().find(|p| p.id == id);
        let markings = ["", "-BG", "-DE-AT-CH", "-PL"].map(|c| format!("crossing/markings{c}"));
        for p in ours.presets.iter().filter(|p| !p.fields.is_empty()) {
            let of = match p.id.rsplit_once('/').unwrap() {
                (b, "signals") => format!("{b}/traffic_signals"),
                (b, "no_markings") => format!("{b}/unmarked"),
                (b, "markings") => format!("{b}/uncontrolled"),
                _ => p.id.clone(),
            };
            let theirs = id(&of).unwrap_or_else(|| panic!("iD has no {of}"));
            let crossing = theirs.fields.iter().any(|f| f == "crossing");
            let mut want: Vec<String> = theirs.fields.iter().chain(&theirs.more_fields).filter(|f| *f != "crossing").cloned().collect();
            if crossing {
                want.push("crossing/signals".into());
            }
            if of.ends_with("/unmarked") {
                want.extend(markings.iter().cloned());
            }
            let mut has: Vec<String> = p.fields.iter().chain(&p.more_fields).cloned().collect();
            want.sort();
            has.sort();
            assert_eq!(has, want, "{}", p.id);
            let mut first: Vec<&str> = p.fields.iter().map(|f| f.split(['-', '_']).next().unwrap()).collect();
            first.dedup();
            let rest: &[&str] = match p.id.as_str() {
                "highway/footway/sidewalk" => &["surface", "width", "smoothness", "lit"],
                i if i.starts_with("highway/crossing") => &["crossing/signals", "crossing/markings", "crossing/island", "tactile"],
                _ => &["crossing/signals", "crossing/markings", "crossing/island", "surface", "lit"],
            };
            assert!(first.starts_with(rest), "{}: {first:?}", p.id);
            assert!(!crossing || p.more_fields[0] == "crossing_raised", "{}", p.id);
            assert!(p.name.is_empty() || p.name == theirs.name, "{}", p.id);
        }
        for p in ids.presets.iter().filter(|p| p.fields.iter().any(|f| f == "crossing")) {
            let left = p.id.ends_with("/informal") || p.id == "railway/crossing";
            assert_eq!(ours.presets.iter().any(|o| o.id == p.id && !o.fields.is_empty()), !left, "{}", p.id);
        }
    }
}
