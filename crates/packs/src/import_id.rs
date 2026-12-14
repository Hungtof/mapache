use std::collections::BTreeMap;

use mapache_presets as mp;
use serde_json::Value;

use crate::pack::{Pack, Text, FORMAT};
use crate::presets::Deprecation;

pub const ID: &str = mp::BUILT_IN;

const REVISION: u32 = 3;

const PRESET_KEYS: &[&str] = &["tags", "addTags", "removeTags", "geometry", "fields", "moreFields", "matchScore", "searchable", "icon", "related", "locationSet"];
const FIELD_KEYS: &[&str] = &["key", "keys", "type", "options", "universal", "prerequisiteTag", "locationSet", "urlFormat", "pattern", "geometry"];

pub fn import(version: &str, presets_json: &str, fields_json: &str, deprecated_json: &str, translations: &[(&str, &str)]) -> Result<(Pack, Vec<String>), String> {
    let (_, en_json) = translations.first().filter(|(l, _)| *l == "en").ok_or("English comes first")?;
    let en = mp::idschema::import(presets_json, fields_json, en_json)?;
    let others: Vec<(&str, mp::Pack)> = translations[1..].iter().map(|(l, t)| mp::idschema::import_localized(presets_json, fields_json, en_json, Some(t)).map(|p| (*l, p))).collect::<Result<_, _>>()?;
    let (fields, presets) = crate::presets::from_languages(&en, &others);
    let deprecated: Vec<Deprecation> = serde_json::from_str(deprecated_json).map_err(|e| format!("deprecated: {e}"))?;

    let mut report = Vec::new();
    let mut unkept = |what: &str, json: &str, kept: &[&str]| -> Result<(), String> {
        let v: Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let mut n: BTreeMap<&str, usize> = BTreeMap::new();
        for item in v.as_object().into_iter().flat_map(|o| o.values()) {
            for k in item.as_object().into_iter().flat_map(|o| o.keys()) {
                if !kept.contains(&k.as_str()) {
                    *n.entry(k.as_str()).or_default() += 1;
                }
            }
        }
        report.extend(n.into_iter().map(|(k, c)| format!("{what}: `{k}` of {c} isn't kept")));
        Ok(())
    };
    unkept("presets", presets_json, PRESET_KEYS)?;
    unkept("fields", fields_json, FIELD_KEYS)?;
    let all_fields = serde_json::from_str::<Value>(fields_json).map_err(|e| e.to_string())?.as_object().map_or(0, |o| o.len());
    if all_fields > fields.len() {
        report.push(format!("fields: {} with neither `key` nor `keys` aren't kept", all_fields - fields.len()));
    }
    let templates = serde_json::from_str::<Value>(presets_json).map_err(|e| e.to_string())?.as_object().map_or(0, |o| o.keys().filter(|k| k.starts_with('@')).count());
    if templates > 0 {
        report.push(format!("presets: {templates} templates (`@templates/…`) are only read into other presets' fields"));
    }
    report.push("translations: categories aren't kept".to_string());

    let pack = Pack {
        format: FORMAT.to_string(),
        id: ID.to_string(),
        name: Text(BTreeMap::from([("en".to_string(), "iD's presets".to_string()), ("es".to_string(), "Preajustes de iD".to_string())])),
        description: Text(BTreeMap::from([
            ("en".to_string(), "Presets, fields and outdated tags of the iD editor's tagging schema".to_string()),
            ("es".to_string(), "Preajustes, campos y etiquetas obsoletas del esquema de etiquetado del editor iD".to_string()),
        ])),
        version: format!("{version}+{REVISION}"),
        licence: "ISC".to_string(),
        attribution: "iD tagging schema contributors".to_string(),
        source: "https://github.com/openstreetmap/id-tagging-schema".to_string(),
        homepage: "https://github.com/openstreetmap/id-tagging-schema".to_string(),
        fields,
        presets,
        deprecated,
        ..Default::default()
    };
    pack.validate()?;
    Ok((pack, report))
}

pub fn one_file(pack: &Pack) -> Result<String, String> {
    let mut manifest = pack.clone();
    manifest.fields.clear();
    manifest.presets.clear();
    manifest.deprecated.clear();
    let head = serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?;
    let mut out = head.trim_end().strip_suffix('}').ok_or("not an object")?.trim_end().to_string();
    let mut list = |name: &str, items: Vec<String>| {
        if items.is_empty() {
            return;
        }
        out.push_str(&format!(",\n  \"{name}\": [\n"));
        out.push_str(&items.iter().map(|i| format!("    {i}")).collect::<Vec<_>>().join(",\n"));
        out.push_str("\n  ]");
    };
    list("fields", pack.fields.iter().map(line).collect::<Result<_, _>>()?);
    list("presets", pack.presets.iter().map(line).collect::<Result<_, _>>()?);
    list("deprecated", pack.deprecated.iter().map(line).collect::<Result<_, _>>()?);
    out.push_str("\n}\n");
    Ok(out)
}

fn line<T: serde::Serialize>(v: &T) -> Result<String, String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const DATA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../presets/data/id-tagging-schema/");

    fn made() -> (Pack, Vec<String>) {
        let read = |f: &str| std::fs::read_to_string(format!("{DATA}{f}")).unwrap();
        let source = read("SOURCE.txt");
        let version = source.split_whitespace().nth(1).unwrap();
        import(version, &read("presets.min.json"), &read("fields.min.json"), &read("deprecated.min.json"), &[("en", &read("en.min.json")), ("es", &read("es.min.json"))]).unwrap()
    }

    #[test]
    fn id_pack_is_up_to_date() {
        let (pack, report) = made();
        let text = one_file(&pack).unwrap();
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs/id-tagging-schema/pack.json");
        if std::env::var_os("MAPACHE_UPDATE_ID").is_some() {
            std::fs::create_dir_all(std::path::Path::new(path).parent().unwrap()).unwrap();
            std::fs::write(path, &text).unwrap();
            for line in &report {
                eprintln!("{line}");
            }
        }
        assert!(std::fs::read_to_string(path).is_ok_and(|t| t == text), "packs/id-tagging-schema/pack.json is out of date: MAPACHE_UPDATE_ID=1 cargo test -p mapache-packs id_pack");
        let back = Pack::parse(&text).unwrap();
        assert_eq!(back, pack);
    }

    #[test]
    fn the_editor_reads_the_same_presets() {
        let (pack, _) = made();
        for lang in ["en", "es"] {
            let want = &mp::builtin_packs_in(lang)[0];
            let got = crate::presets::presets_in(&pack, lang).unwrap();
            assert_eq!(got.presets.len(), want.presets.len());
            let once = |p: &mp::Preset| {
                let mut p = p.clone();
                for w in [&mut p.terms, &mut p.aliases] {
                    w.sort();
                    w.dedup();
                }
                serde_json::to_value(p).unwrap()
            };
            for (g, w) in got.presets.iter().zip(&want.presets) {
                assert_eq!(once(g), once(w), "{lang}: preset {}", w.id);
            }
            assert_eq!(got.fields.keys().collect::<Vec<_>>(), want.fields.keys().collect::<Vec<_>>());
            for (id, w) in &want.fields {
                let w = mp::Field { separator: None, numbered: false, ..w.clone() };
                assert_eq!(serde_json::to_value(&got.fields[id]).unwrap(), serde_json::to_value(&w).unwrap(), "{lang}: field {id}");
            }
        }
    }

    #[test]
    fn its_files_dont_collide() {
        let (pack, _) = made();
        let mut seen = std::collections::HashSet::new();
        for id in pack.presets.iter().map(|p| format!("p/{}", p.id)).chain(pack.fields.iter().map(|f| format!("f/{}", f.id))) {
            assert!(seen.insert(id.to_lowercase()), "{id}");
        }
    }
}
