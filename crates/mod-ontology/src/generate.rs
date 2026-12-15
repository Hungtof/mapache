use std::collections::BTreeMap;

use mapache_io::wiki_pack;
use mapache_presets::{FieldKind, PresetIndex};

use crate::compile::Condition;
use crate::pack::{Class, Constraint, Element, Geometry, Implies, Need, Pack, PropertyRef, Rule, Severity, Text, ValueType, FORMAT};

pub const WIKI_ID: &str = "osm-wiki";
pub const PRESETS_ID: &str = "presets";

pub fn from_wiki(w: &wiki_pack::Pack) -> (Pack, Vec<String>) {
    let mut entries: Vec<(&String, &wiki_pack::Entry)> = w.entries.iter().filter(|(_, e)| e.on.is_some() || !e.implies.is_empty()).collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    let mut classes: BTreeMap<String, Class> = BTreeMap::new();
    let mut rules = Vec::new();
    let class_of = |tag: &str, e: Option<&wiki_pack::Entry>| -> Class {
        let parent = tag.split_once('=').map(|(k, _)| k.to_string());
        let mut c = Class { id: tag.to_string(), label: Text(BTreeMap::from([("en".to_string(), tag.to_string())])), conditions: vec![condition(tag)], parent, same_as: Some("wiki_geometry".into()), ..Default::default() };
        if let Some(e) = e {
            let en = e.description("en");
            c.description = Text(wiki_pack::LANGS.iter().filter_map(|l| e.description(l).filter(|d| *l == "en" || Some(d) != en.as_ref()).map(|d| (l.to_string(), d))).collect());
            if let Some([node, way, area, relation]) = e.on {
                for (on, gs) in [(node, &[Geometry::Point, Geometry::Vertex][..]), (way, &[Geometry::Line, Geometry::Area][..]), (area, &[Geometry::Area][..]), (relation, &[Geometry::Relation][..])] {
                    for g in gs {
                        if on && !c.geometry.contains(g) {
                            c.geometry.push(*g);
                        }
                    }
                }
            }
        }
        c
    };
    for (tag, e) in &entries {
        if tag.is_empty() || tag.starts_with('=') {
            continue;
        }
        classes.insert(tag.to_string(), class_of(tag, Some(e)));
        let implied: Vec<String> = e.implies.iter().filter(|t| t.contains('=') && !t.starts_with('=')).cloned().collect();
        if !implied.is_empty() {
            rules.push(Rule { implies: Some(Implies { class: tag.to_string(), tags: implied }), ..Default::default() });
        }
    }
    let (needed, report) = required(&w.requires);
    rules.extend(needed);
    let keys: Vec<String> = classes.keys().filter_map(|t| t.split_once('=').map(|(k, _)| k.to_string())).collect();
    for k in keys {
        classes.entry(k.clone()).or_insert_with(|| class_of(&k, None));
    }
    let mut pack = Pack {
        format: FORMAT.into(),
        id: WIKI_ID.into(),
        name: Text(BTreeMap::from([("en".to_string(), "OSM wiki".to_string()), ("es".to_string(), "Wiki de OSM".to_string())])),
        version: w.data_until.split(' ').next().unwrap_or_default().to_string(),
        description: Text(BTreeMap::from([("en".to_string(), "Where tags go, what they imply and what they need, as the OSM wiki says (built from its offline copy)".to_string())])),
        licence: "CC-BY-SA-2.0".into(),
        attribution: "OpenStreetMap wiki contributors, through taginfo and the wiki's data items".into(),
        source: "https://wiki.openstreetmap.org".into(),
        classes: classes.into_values().collect(),
        rules,
        ..Default::default()
    };
    pack.name_rules();
    (pack, report)
}

fn condition(tag: &str) -> String {
    let quoted = match tag.split_once('=') {
        Some((k, v)) => format!("\"{k}\"=\"{v}\""),
        None => format!("\"{tag}\""),
    };
    let same = || !tag.contains(char::is_whitespace) && matches!((Condition::parse(tag), Condition::parse(&quoted)), (Ok(a), Ok(b)) if a == b);
    if tag.contains(['*', '"']) || same() { tag.to_string() } else { quoted }
}

const NOT_NEEDED: &[&str] = &[
    "name:etymology:wikidata",
    "traffic_signals:sound",
    "traffic_signals:vibration",
    "traffic_signals:countdown",
    "abandoned:railway",
    "razed:railway",
    "crossing:barrier",
    "crossing:chicane",
    "crossing:bell",
    "crossing:light",
    "crossing=zebra",
    "toilets:handwashing",
    "toilets:hands_drying",
    "structure",
    "transformer=distribution",
    "mineshaft_type",
    "content",
    "industrial",
    "reservation",
    "guest_house",
    "room",
    "surveillance:zone",
    "gate:type",
    "memorial:conflict",
    "protection_title",
    "payment:apple_pay",
    "website:booking",
    "advertising=board",
    "construction=apartments",
    "healthcare:speciality=humanistic",
    "military=range",
    "military=training_area",
    "shop=agrarian",
    "sport=motocross",
    "sport=orienteering",
];

fn required(requires: &BTreeMap<String, Vec<String>>) -> (Vec<Rule>, Vec<String>) {
    if requires.is_empty() {
        return (Vec::new(), vec!["The offline wiki has no tags that need others: update it (Settings > Tagging > Tagging help) and make this again to have them".into()]);
    }
    let plain = |t: &str| !t.is_empty() && !t.contains(['"', '{', '}', '*']) && !t.contains("!=");
    let mut rules = Vec::new();
    let mut left_out = Vec::new();
    for (tag, needs) in requires {
        let key = tag.split_once('=').map(|(k, _)| k);
        if NOT_NEEDED.contains(&tag.as_str()) || key.is_some_and(|k| NOT_NEEDED.contains(&k)) {
            left_out.push(tag.as_str());
            continue;
        }
        let by_key = key.and_then(|k| requires.get(k)).is_some_and(|k| k.iter().all(|t| needs.contains(t)));
        let only_source = !tag.starts_with("source:") && needs.iter().all(|t| t == "source");
        if by_key || tag.ends_with(":conditional") || only_source || !plain(tag) || !needs.iter().all(|t| plain(t)) {
            continue;
        }
        let mut needs = needs.clone();
        if needs.iter().any(|t| t == "building") && !needs.iter().any(|t| t == "building:part") {
            needs.push("building:part".into());
        }
        let when = std::iter::once(condition(tag))
            .chain(needs.iter().map(|t| match t.split_once('=') {
                Some((k, v)) => format!("\"{k}\"!=\"{v}\""),
                None => format!("-\"{t}\""),
            }))
            .collect::<Vec<_>>()
            .join(" ");
        let text = |en: String, es: String| Text(BTreeMap::from([("en".to_string(), en), ("es".to_string(), es)]));
        let any = |or: &str| match needs.split_last() {
            Some((last, rest)) if !rest.is_empty() => format!("{} {or} {last}", rest.join(", ")),
            _ => needs.join(""),
        };
        rules.push(Rule {
            id: Some(format!("needs-{tag}")),
            when: Some(when),
            say: Some(text(format!("{tag} without {}", any("or")), format!("{tag} sin {}", any("o")))),
            reason: Some(text("The OSM wiki says it goes with it; its lists may miss some".into(), "La wiki de OSM dice que va con ello; a sus listas puede faltarles algo".into())),
            severity: Some(Severity::Info),
            element: Some(Element::Omission),
            ..Default::default()
        });
    }
    let report = if left_out.is_empty() { Vec::new() } else { vec![format!("Needs of {} tags left out, as much good data doesn't follow them: {}", left_out.len(), left_out.join(", "))] };
    (rules, report)
}

pub fn from_presets(idx: &PresetIndex) -> Pack {
    let mut classes: Vec<Class> = Vec::new();
    let mut ids = std::collections::BTreeSet::new();
    for (pi, (pack, on)) in idx.packs().enumerate() {
        if !on {
            continue;
        }
        for (i, p) in pack.presets.iter().enumerate() {
            if p.tags.is_empty() || !ids.insert(p.id.clone()) {
                continue;
            }
            let r = mapache_presets::PresetRef { pack: pi, preset: i };
            let mut props = BTreeMap::new();
            for f in idx.fields(r, &p.geometry, None) {
                if !f.keys.is_empty() || f.key.is_empty() {
                    continue;
                }
                let kind = match f.kind {
                    FieldKind::Number => Some(ValueType::Number),
                    FieldKind::Check => Some(ValueType::Boolean),
                    FieldKind::MultiCombo => Some(ValueType::List),
                    FieldKind::Url => Some(ValueType::Url),
                    FieldKind::Date => Some(ValueType::Date),
                    FieldKind::Wikidata => Some(ValueType::Wikidata),
                    _ => None,
                };
                let options = matches!(f.kind, FieldKind::Combo | FieldKind::Radio | FieldKind::MultiCombo) && !f.options.is_empty();
                let c = Constraint {
                    need: Some(Need::Optional),
                    kind: if f.kind == FieldKind::Check { None } else { kind },
                    values: options.then(|| f.options.clone()),
                    open: options.then_some(true),
                    pattern: f.pattern.clone(),
                    ..Default::default()
                };
                props.insert(f.key.clone(), PropertyRef::Own(c));
            }
            classes.push(Class {
                id: p.id.clone(),
                label: Text(BTreeMap::from([("en".to_string(), p.name.clone()), (idx.lang.clone(), p.name.clone())])),
                conditions: p.tags.iter().map(|(k, v)| if v == "*" { k.clone() } else { format!("{k}={v}") }).collect(),
                geometry: p.geometry.iter().map(|g| match g {
                    mapache_presets::Geometry::Point => Geometry::Point,
                    mapache_presets::Geometry::Vertex => Geometry::Vertex,
                    mapache_presets::Geometry::Line => Geometry::Line,
                    mapache_presets::Geometry::Area => Geometry::Area,
                    mapache_presets::Geometry::Relation => Geometry::Relation,
                }).collect(),
                properties: props,
                same_as: Some("mismatched_geometry".into()),
                ..Default::default()
            });
        }
    }
    let known: std::collections::BTreeSet<String> = classes.iter().map(|c| c.id.clone()).collect();
    for c in &mut classes {
        let mut id = c.id.as_str();
        while let Some((up, _)) = id.rsplit_once('/') {
            if known.contains(up) {
                c.parent = Some(up.to_string());
                break;
            }
            id = up;
        }
    }
    Pack {
        format: FORMAT.into(),
        id: PRESETS_ID.into(),
        name: Text(BTreeMap::from([("en".to_string(), "Presets".to_string()), ("es".to_string(), "Presets".to_string())])),
        version: idx.packs().filter(|(_, on)| *on).map(|(p, _)| format!("{} {}", p.id, p.version)).collect::<Vec<_>>().join(", "),
        description: Text(BTreeMap::from([("en".to_string(), "The presets in use as classes: their tags, geometry and fields (built from them)".to_string())])),
        licence: "ISC".into(),
        attribution: "iD tagging schema contributors, and the authors of added preset packs".into(),
        classes,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_packs::testkit::B;
    use crate::compile::Compiled;
    use mapache_core::Prim;

    #[test]
    fn wiki_pack() {
        let mut w = wiki_pack::Pack::default();
        let e = |on: Option<[bool; 4]>, implies: &[&str], combination: &[&str]| wiki_pack::Entry { on, implies: implies.iter().map(|s| s.to_string()).collect(), combination: combination.iter().map(|s| s.to_string()).collect(), ..Default::default() };
        w.entries.insert("oneway".into(), e(Some([false, true, false, false]), &[], &[]));
        w.entries.insert("natural=tree".into(), e(Some([true, false, false, false]), &[], &["leaf_type", "species=*"]));
        w.entries.insert("highway=motorway".into(), e(None, &["oneway=yes"], &[]));
        let (p, report) = from_wiki(&w);
        assert!(report[0].contains("update it"), "no tags that need others: {report:?}");
        p.validate().unwrap();
        let c = Compiled::new(p);
        let mut b = B::new();
        let tree = b.node(&[("natural", "tree")]);
        let (classes, found) = crate::checks::evaluate(&c, &b.0.ds, Prim::Node(tree), "en");
        assert_eq!(classes.best.len(), 1);
        assert!(found.is_empty(), "\"often used with\" isn't expected: {found:?}");
        let line = b.way(&[("natural", "tree")]);
        let point = b.node(&[("oneway", "yes")]);
        let geometry = |q: Prim| crate::checks::evaluate(&c, &b.0.ds, q, "en").1.iter().any(|f| f.code == "onto_geometry");
        mapache_packs::checks::set_stands_in(mapache_validator::stands_in);
        assert!(!geometry(line) && !geometry(Prim::Node(point)));
        mapache_validator::set_check_settings(Some([("wiki_geometry".to_string(), mapache_validator::CheckSetting { off: Some(true), severity: None })].into()));
        assert!(geometry(line), "a tree as a line");
        assert!(geometry(Prim::Node(point)), "oneway on a point");
        mapache_validator::set_check_settings(None);
        let road = b.way(&[("highway", "motorway"), ("oneway", "yes")]);
        let (_, found) = crate::checks::evaluate(&c, &b.0.ds, road, "en");
        assert!(found.iter().any(|f| f.code == "onto_implied" && f.key.as_deref() == Some("oneway")));
    }

    #[test]
    fn names_the_query_language_reads_otherwise() {
        for (tag, written) in [("highway", "highway"), ("oneway=yes", "oneway=yes"), ("diet:*", "diet:*"), ("closed", "\"closed\""), ("type:FR:FINESS", "\"type:FR:FINESS\""), ("shop=a b", "\"shop\"=\"a b\"")] {
            assert_eq!(condition(tag), written);
        }
        let mut w = wiki_pack::Pack::default();
        w.entries.insert("type:FR:FINESS".into(), wiki_pack::Entry { on: Some([true, false, true, true]), ..Default::default() });
        let p = from_wiki(&w).0;
        p.validate().unwrap();
        let c = Compiled::new(p);
        let mut b = B::new();
        let n = b.node(&[("type:FR:FINESS", "355")]);
        assert_eq!(crate::checks::evaluate(&c, &b.0.ds, Prim::Node(n), "en").0.best.len(), 1);
    }

    #[test]
    fn tags_that_need_others() {
        let mut w = wiki_pack::Pack::default();
        for (tag, needs) in [
            ("backrest", &["amenity=bench"][..]),
            ("crossing", &["highway=crossing", "railway=crossing"]),
            ("crossing=marked", &["highway=crossing", "railway=crossing"]),
            ("building:colour", &["building"]),
            ("closed", &["shop"]),
            ("access:conditional", &["access"]),
            ("location=underground", &["source"]),
            ("source:date", &["source"]),
            ("name:etymology:wikidata", &["name:etymology"]),
        ] {
            w.requires.insert(tag.into(), needs.iter().map(|t| t.to_string()).collect());
        }
        let (p, report) = from_wiki(&w);
        p.validate().unwrap();
        let ids: Vec<&str> = p.rules.iter().filter_map(|r| r.id.as_deref()).collect();
        assert_eq!(ids, ["needs-backrest", "needs-building:colour", "needs-closed", "needs-crossing", "needs-source:date"]);
        assert!(report.len() == 1 && report[0].contains("name:etymology:wikidata"), "{report:?}");
        let c = Compiled::new(p);
        let mut b = B::new();
        let mut found = |tags: &[(&str, &str)]| -> Vec<String> {
            let n = b.node(tags);
            let found = crate::checks::evaluate(&c, &b.0.ds, Prim::Node(n), "en").1;
            assert!(found.iter().all(|f| f.severity == mapache_validator::Severity::Info && f.fix.is_none()), "only says it");
            found.into_iter().map(|f| f.message).collect()
        };
        assert_eq!(found(&[("backrest", "yes")]), ["OSM wiki: backrest without amenity=bench"]);
        assert!(found(&[("backrest", "yes"), ("amenity", "bench")]).is_empty());
        assert_eq!(found(&[("crossing", "marked"), ("highway", "footway")]), ["OSM wiki: crossing without highway=crossing or railway=crossing"]);
        assert!(found(&[("crossing", "marked"), ("railway", "crossing")]).is_empty(), "any one is enough");
        assert!(found(&[("building:colour", "red"), ("building:part", "yes")]).is_empty());
        assert_eq!(found(&[("closed", "yes")]).len(), 1, "a key that is a word of the query language");
    }

    #[test]
    fn presets_pack() {
        let idx = PresetIndex::new(mapache_packs::manage::bundled_presets("en"));
        let p = from_presets(&idx);
        p.validate().unwrap();
        assert!(p.classes.len() > 500);
        let sidewalk = p.classes.iter().find(|c| c.id == "highway/footway/sidewalk").unwrap();
        assert_eq!(sidewalk.parent.as_deref(), Some("highway/footway"));
        let c = Compiled::new(p);
        let mut b = B::new();
        let w = b.way(&[("highway", "footway"), ("footway", "sidewalk"), ("surface", "asphalt")]);
        let (classes, found) = crate::checks::evaluate(&c, &b.0.ds, w, "en");
        assert_eq!(c.classes[classes.best[0]].id, "highway/footway/sidewalk");
        assert!(found.iter().all(|f| f.severity == mapache_validator::Severity::Info), "{found:?}");
    }
}
