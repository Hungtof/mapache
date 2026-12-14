use std::collections::BTreeMap;

use crate::pack::{Assessments, CheckSetting, Class, Pack, PropertyRef, FORMAT};

#[derive(Clone, Debug)]
pub struct Resolved {
    pub pack: Pack,
    pub bases: Vec<String>,
}

fn bare(iri: &str) -> &str {
    iri.trim_end_matches(['#', '/'])
}

pub fn base_of<'a>(pack: &Pack, installed: &'a [Pack]) -> Result<Option<&'a Pack>, String> {
    let by_iri = |i: &str| installed.iter().find(|p| !p.iri.is_empty() && bare(&p.iri) == bare(i));
    if let Some(e) = &pack.extends {
        return installed.iter().find(|p| &p.id == e).or_else(|| by_iri(e)).map(Some).ok_or_else(|| format!("it extends {e}, which isn't installed"));
    }
    Ok(pack.imports.iter().find_map(|i| by_iri(i)))
}

pub fn resolve(pack: &Pack, installed: &[Pack]) -> Result<Resolved, String> {
    let mut bases: Vec<String> = Vec::new();
    let mut chain: Vec<&Pack> = vec![pack];
    while let Some(b) = base_of(chain[chain.len() - 1], installed)? {
        if b.id == pack.id || bases.contains(&b.id) {
            return Err(format!("its bases loop ({} again)", b.id));
        }
        bases.push(b.id.clone());
        chain.push(b);
    }
    if bases.is_empty() {
        return Ok(Resolved { pack: pack.clone(), bases });
    }
    let mut out = chain[chain.len() - 1].clone();
    for ext in chain.iter().rev().skip(1) {
        out = merge(out, ext)?;
    }
    out.name_rules();
    out.validate()?;
    Ok(Resolved { pack: out, bases })
}

fn merge(mut out: Pack, ext: &Pack) -> Result<Pack, String> {
    let mut errs: Vec<String> = Vec::new();
    let base_id = out.id.clone();
    let base_presets = out.presets.len();
    let presets_of = (!out.presets.is_empty()).then(|| out.presets_of.clone().unwrap_or_else(|| crate::presets::PresetsOf { id: out.id.clone(), name: out.name.clone(), version: out.version.clone() }));
    let local = is_local(&ext.id);
    out.format = FORMAT.to_string();
    out.extends = None;
    out.imports = Vec::new();
    if !local {
        out.id = ext.id.clone();
        out.name = ext.name.clone();
        out.version = ext.version.clone();
        out.licence = ext.licence.clone();
        out.iri = ext.iri.clone();
        if !ext.description.is_empty() {
            out.description = ext.description.clone();
        }
        out.attribution = [ext.attribution.as_str(), out.attribution.as_str()].into_iter().filter(|a| !a.is_empty()).collect::<Vec<_>>().join("; ");
        out.source = ext.source.clone();
        out.homepage = ext.homepage.clone();
        out.other.extend(ext.other.clone());
    }

    for (id, c) in &ext.properties {
        let merged = out.properties.get(id).map_or_else(|| c.clone(), |b| b.merged(c));
        out.properties.insert(id.clone(), merged);
    }
    for c in &ext.classes {
        match out.classes.iter().position(|b| b.id == c.id) {
            Some(i) => {
                let shared = out.properties.clone();
                refine(&mut out.classes[i], c, &shared, &mut errs);
            }
            None => {
                if c.conditions.is_empty() && c.parent.is_none() && !c.is_abstract {
                    errs.push(format!("class {}: not in {}, and no match or parent of its own", c.id, base_id));
                }
                out.classes.push(c.clone());
            }
        }
    }

    for p in &ext.presets {
        match out.presets.iter_mut().find(|b| b.id == p.id) {
            Some(b) => *b = b.merged(p),
            None => out.presets.push(p.clone()),
        }
    }
    for f in &ext.fields {
        match out.fields.iter_mut().find(|b| b.id == f.id) {
            Some(b) => *b = b.merged(f),
            None => out.fields.push(f.clone()),
        }
    }
    out.deprecated.extend(ext.deprecated.iter().cloned());
    out.presets_of = presets_of.filter(|_| out.presets.len() < 2 * base_presets);
    out.mapcss.extend(ext.mapcss.iter().cloned());
    merge_checks(&mut out.checks, &ext.checks);
    for r in &ext.rules {
        let at = r.id.as_ref().and_then(|id| out.rules.iter().position(|b| b.id.as_ref() == Some(id)));
        if r.is_refinement() {
            let id = r.id.as_deref().unwrap_or_default();
            match at {
                Some(i) => out.rules[i].severity = r.severity,
                None => match out.mapcss.iter_mut().find(|m| m.rules.iter().any(|x| x == id)) {
                    Some(m) => {
                        m.severity.insert(id.to_string(), r.severity.unwrap_or(crate::pack::Severity::Warning));
                    }
                    None => errs.push(format!("rule {id}: {} has no rule with that id", base_id)),
                },
            }
            continue;
        }
        match (at, r.off) {
            (Some(i), true) => {
                out.rules.remove(i);
            }
            (None, true) => {
                let id = r.id.as_deref().unwrap_or_default();
                let file = out.mapcss.iter_mut().find(|m| m.rules.iter().any(|x| x == id));
                match file {
                    Some(m) => m.rules.retain(|x| x != id),
                    None => errs.push(format!("rule {id}: {} has no rule with that id to drop", base_id)),
                }
            }
            (Some(i), false) => out.rules[i] = r.clone(),
            (None, false) => out.rules.push(r.clone()),
        }
    }

    match (&mut out.assessments, &ext.assessments) {
        (_, None) => {}
        (None, Some(a)) => {
            if let Some(r) = a.rules.iter().find(|r| r.off) {
                errs.push(format!("assessment rule {}: {} has no assessments", r.id, base_id));
            }
            let mut a = a.clone();
            a.rules.retain(|r| !r.off);
            out.assessments = Some(a);
        }
        (Some(b), Some(a)) => assessments(b, a, &base_id, &mut errs),
    }
    if errs.is_empty() || local { Ok(out) } else { Err(errs.join("; ")) }
}

pub const LOCAL_PREFIX: &str = "local-";

pub fn is_local(id: &str) -> bool {
    id.starts_with(LOCAL_PREFIX)
}

pub fn local_of(id: &str) -> String {
    format!("{LOCAL_PREFIX}{id}")
}

fn refine(b: &mut Class, c: &Class, shared: &BTreeMap<String, crate::pack::Constraint>, errs: &mut Vec<String>) {
    let changed = (!c.conditions.is_empty() && c.conditions != b.conditions) || (!c.geometry.is_empty() && c.geometry != b.geometry) || (c.parent.is_some() && c.parent != b.parent) || (c.is_abstract && !b.is_abstract);
    if changed {
        errs.push(format!("class {}: refining a base class can't change its match, geometry, parent or abstract; define a child class instead", c.id));
        return;
    }
    if !c.label.is_empty() {
        b.label = c.label.clone();
    }
    if !c.description.is_empty() {
        b.description = c.description.clone();
    }
    b.closed |= c.closed;
    if c.same_as.is_some() {
        b.same_as = c.same_as.clone();
    }
    for (k, p) in &c.properties {
        let merged = match (b.properties.get(k), p) {
            (_, PropertyRef::Shared(_)) | (None, _) => p.clone(),
            (Some(PropertyRef::Own(base)), PropertyRef::Own(own)) => PropertyRef::Own(base.merged(own)),
            (Some(PropertyRef::Shared(id)), PropertyRef::Own(own)) => PropertyRef::Own(shared.get(id).map_or_else(|| own.clone(), |base| base.merged(own))),
        };
        b.properties.insert(k.clone(), merged);
    }
}

fn assessments(b: &mut Assessments, a: &Assessments, base: &str, errs: &mut Vec<String>) {
    for l in &a.levels {
        match b.levels.iter_mut().find(|x| x.level == l.level) {
            Some(x) => *x = l.clone(),
            None => b.levels.push(l.clone()),
        }
    }
    b.levels.sort_by_key(|l| l.level);
    for p in &a.profiles {
        match b.profiles.iter_mut().find(|x| x.id == p.id) {
            Some(x) => *x = p.clone(),
            None => b.profiles.push(p.clone()),
        }
    }
    for c in &a.categories {
        match b.categories.iter_mut().find(|x| x.id == c.id) {
            Some(x) => *x = c.clone(),
            None => b.categories.push(c.clone()),
        }
    }
    for r in &a.rules {
        match (b.rules.iter().position(|x| x.id == r.id), r.off) {
            (Some(i), true) => {
                b.rules.remove(i);
            }
            (None, true) => errs.push(format!("assessment rule {}: {base} has no rule with that id to drop", r.id)),
            (Some(i), false) => b.rules[i] = r.clone(),
            (None, false) => b.rules.push(r.clone()),
        }
    }
}

#[derive(Debug, Default)]
pub struct Running {
    pub packs: Vec<Pack>,
    pub inside: BTreeMap<String, String>,
    pub problems: BTreeMap<String, String>,
    pub extends: BTreeMap<String, String>,
    pub unchanged: BTreeMap<String, Pack>,
    pub changes: BTreeMap<String, Vec<String>>,
    pub checks: BTreeMap<String, CheckSetting>,
    pub pack_checks: BTreeMap<String, CheckSetting>,
}

impl Running {
    pub fn runs_as<'a>(&'a self, id: &'a str) -> &'a str {
        let mut at = id;
        while let Some(next) = self.inside.get(at) {
            at = next;
        }
        at
    }
}

pub fn running(installed: &[Pack], on: &[String]) -> Running {
    let mut out = Running::default();
    let mut resolved: BTreeMap<String, Pack> = BTreeMap::new();
    for p in installed.iter().filter(|p| !is_local(&p.id)) {
        if let Ok(Some(b)) = base_of(p, installed) {
            out.extends.insert(p.id.clone(), b.id.clone());
        }
        if p.extends.is_none() && p.imports.is_empty() {
            continue;
        }
        match resolve(p, installed) {
            Ok(r) => {
                if on.contains(&p.id) {
                    for b in &r.bases {
                        out.inside.entry(b.clone()).or_insert_with(|| p.id.clone());
                    }
                }
                resolved.insert(p.id.clone(), r.pack);
            }
            Err(e) => {
                out.problems.insert(p.id.clone(), e);
            }
        }
    }
    out.packs = installed
        .iter()
        .filter(|p| !is_local(&p.id) && on.contains(&p.id) && !out.inside.contains_key(&p.id) && !out.problems.contains_key(&p.id))
        .map(|p| resolved.remove(&p.id).unwrap_or_else(|| p.clone()))
        .collect();
    for p in &out.packs {
        merge_checks(&mut out.pack_checks, &p.checks);
    }
    let mut locals: Vec<&Pack> = installed.iter().filter(|p| is_local(&p.id) && p.extends.is_some()).collect();
    let depth = |l: &Pack| {
        let mut at = l.extends.as_deref().unwrap_or_default();
        let mut n = 0;
        while let Some(next) = out.inside.get(at) {
            at = next;
            n += 1;
        }
        std::cmp::Reverse(n)
    };
    locals.sort_by_key(|l| depth(l));
    let mut aside = Vec::new();
    for l in locals {
        let target = out.runs_as(l.extends.as_deref().unwrap_or_default()).to_string();
        match out.packs.iter_mut().find(|p| p.id == target) {
            Some(p) => {
                out.unchanged.entry(target.clone()).or_insert_with(|| p.clone());
                if let Ok(m) = merge(std::mem::take(p), l) {
                    *p = m;
                }
                out.changes.entry(target).or_default().push(l.id.clone());
            }
            None => aside.push(l),
        }
    }
    let mut checks = BTreeMap::new();
    for c in out.packs.iter().chain(aside).map(|p| &p.checks) {
        merge_checks(&mut checks, c);
    }
    out.checks = checks;
    out
}

fn merge_checks(into: &mut BTreeMap<String, CheckSetting>, over: &BTreeMap<String, CheckSetting>) {
    for (code, c) in over {
        let merged = into.get(code).map_or_else(|| c.clone(), |b| b.merged(c));
        into.insert(code.clone(), merged);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::Need;

    const BASE: &str = r#"{
      "format": "mapache-ontology/1", "id": "base", "name": "Base", "version": "2", "licence": "CC0-1.0",
      "attribution": "Base people", "iri": "https://example.org/base#",
      "classes": [
        { "id": "path", "abstract": true, "geometry": ["line"], "properties": { "surface": { "need": "expected" } } },
        { "id": "sidewalk", "parent": "path", "match": ["highway=footway", "footway=sidewalk"],
          "properties": { "width": { "need": "expected", "type": "number", "unit": "m" }, "lit": "lit" } },
        { "id": "kerb", "match": ["barrier=kerb"], "geometry": ["vertex"] }
      ],
      "properties": { "lit": { "need": "optional", "values": ["yes", "no"] } },
      "rules": [
        { "id": "old", "older_than": { "class": "sidewalk", "years": 5 } },
        { "disjoint": ["sidewalk", "kerb"] }
      ]
    }"#;

    fn base() -> Pack {
        Pack::parse(BASE).unwrap()
    }

    fn ext(body: &str) -> Pack {
        Pack::parse(&format!(r#"{{"format":"mapache-ontology/1","id":"mine","name":"Mine","version":"1","licence":"CC0-1.0","attribution":"Me",{body}}}"#)).unwrap()
    }

    fn own(p: &Pack, class: &str, key: &str) -> crate::pack::Constraint {
        match &p.classes.iter().find(|c| c.id == class).unwrap().properties[key] {
            PropertyRef::Own(c) => c.clone(),
            PropertyRef::Shared(s) => panic!("{key} still shared ({s})"),
        }
    }

    #[test]
    fn an_extension_adds_classes_and_refines_the_bases() {
        let e = ext(r#""extends":"base","classes":[
            {"id":"bench","match":["amenity=bench"],"properties":{"backrest":{"need":"expected"}}},
            {"id":"lowered","parent":"kerb","match":["kerb=lowered"]},
            {"id":"sidewalk","label":"My sidewalk","properties":{"width":{"need":"required","min":1.2},"lit":{"need":"required"},"smoothness":{"need":"expected"}}}],
          "rules":[{"near":{"class":"bench","of":"sidewalk","within":10}}]"#);
        let r = resolve(&e, &[base(), e.clone()]).unwrap();
        assert_eq!(r.bases, ["base"]);
        let p = r.pack;
        assert_eq!((p.id.as_str(), p.version.as_str(), p.attribution.as_str()), ("mine", "1", "Me; Base people"));
        assert!(p.extends.is_none());
        assert_eq!(p.classes.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["path", "sidewalk", "kerb", "bench", "lowered"], "the base's first, then the new ones");
        let s = p.classes.iter().find(|c| c.id == "sidewalk").unwrap();
        assert_eq!(s.label.get("en"), Some("My sidewalk"));
        assert_eq!(s.conditions, ["highway=footway", "footway=sidewalk"], "its match stays");
        let w = own(&p, "sidewalk", "width");
        assert_eq!((w.need, w.min, w.unit.as_deref()), (Some(Need::Required), Some(1.2), Some("m")), "tightened, the base's unit kept");
        let lit = own(&p, "sidewalk", "lit");
        assert_eq!((lit.need, lit.values.as_ref().map(Vec::len)), (Some(Need::Required), Some(2)), "over the shared property");
        assert!(s.properties.contains_key("smoothness"));
        assert_eq!(p.rules.len(), 3);
        let c = crate::Compiled::new(p);
        let lowered = c.classes.iter().position(|k| k.id == "lowered").unwrap();
        assert_eq!(c.chain(lowered, "en"), "lowered ⊂ kerb");
    }

    #[test]
    fn a_requirement_loosened_and_a_rule_replaced_or_dropped() {
        let e = ext(r#""extends":"base","classes":[{"id":"sidewalk","properties":{"width":{"need":"optional"}}}],
          "rules":[{"id":"old","older_than":{"class":"sidewalk","years":10}}]"#);
        let p = resolve(&e, &[base()]).unwrap().pack;
        assert_eq!(own(&p, "sidewalk", "width").need, Some(Need::Optional));
        assert_eq!(p.rules.iter().find(|r| r.id.as_deref() == Some("old")).unwrap().older_than.as_ref().unwrap().years, 10.0);
        let e = ext(r#""extends":"base","rules":[{"id":"old","off":true}]"#);
        let p = resolve(&e, &[base()]).unwrap().pack;
        assert!(p.rules.iter().all(|r| r.id.as_deref() != Some("old")) && p.rules.len() == 1);
    }

    #[test]
    fn a_field_refined_a_preset_added() {
        let mut b = base();
        b.fields = vec![serde_json::from_str(r#"{"id":"panoramax","key":"panoramax","type":"identifier","label":{"en":"Panoramax","es":"Panoramax"},"pattern":"^[a-z0-9-]{36,}$"}"#).unwrap()];
        b.presets = vec![serde_json::from_str(r#"{"id":"amenity/bench","name":"Bench","geometry":["point"],"tags":{"amenity":"bench"},"fields":["panoramax"]}"#).unwrap()];
        let e = ext(r#""extends":"base","fields":[{"id":"panoramax","separator":";","numbered":true}],"presets":[{"id":"amenity/seat","name":"Seat","geometry":["point"],"tags":{"amenity":"seat"}}]"#);
        let p = resolve(&e, &[b.clone()]).unwrap().pack;
        let f = &p.fields[0];
        assert_eq!((f.key.as_str(), f.pattern.as_deref(), f.separator.as_deref(), f.numbered), ("panoramax", Some("^[a-z0-9-]{36,}$"), Some(";"), Some(true)));
        assert_eq!(f.label.get("es"), Some("Panoramax"));
        assert_eq!(p.presets.iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["amenity/bench", "amenity/seat"]);
        let read = crate::presets::presets_in(&p, "es").unwrap();
        assert!(read.fields["panoramax"].numbered && read.presets[0].name == "Bench");
        let e = ext(r#""extends":"base","fields":[{"id":"panoramax","separator":";","numbered":true}]"#);
        let p = merge(b.clone(), &e).unwrap();
        let read = crate::presets::presets_in(&p, "en").unwrap();
        assert_eq!((read.id.as_str(), read.name.as_str()), ("base", "Base"));
    }

    #[test]
    fn a_mapcss_rule_dropped() {
        let mut b = base();
        b.mapcss = vec![crate::pack::MapcssFile { file: "mapcss/t.mapcss".into(), rules: vec!["a1".into(), "b2".into()], text: "*[x] { throwWarning: \"x\"; }".into(), ..Default::default() }];
        let e = ext(r#""extends":"base","rules":[{"id":"a1","off":true}]"#);
        let p = resolve(&e, &[b]).unwrap().pack;
        assert_eq!((p.mapcss[0].rules.as_slice(), p.mapcss[0].text.is_empty()), (["b2".to_string()].as_slice(), false));
    }

    #[test]
    fn severities_and_checks_refined() {
        let mut b = base();
        b.mapcss = vec![crate::pack::MapcssFile { file: "mapcss/t.mapcss".into(), rules: vec!["a1".into()], ..Default::default() }];
        b.rules.push(serde_json::from_str(r#"{"id":"named","when":"amenity=bench -name","say":"x"}"#).unwrap());
        b.checks.insert("fixme".into(), crate::pack::CheckSetting { off: Some(true), severity: None });
        let e = ext(r#""extends":"base","rules":[{"id":"named","severity":"error"},{"id":"a1","severity":"info"}],
          "checks":{"fixme":{"severity":"warning"},"crossing_ways":{"off":true}}"#);
        let p = resolve(&e, &[b.clone()]).unwrap().pack;
        let named = p.rules.iter().find(|r| r.id.as_deref() == Some("named")).unwrap();
        assert_eq!((named.severity, named.when.as_deref()), (Some(crate::pack::Severity::Error), Some("amenity=bench -name")));
        assert_eq!(p.mapcss[0].severity["a1"], crate::pack::Severity::Info);
        assert_eq!(p.checks["fixme"], crate::pack::CheckSetting { off: Some(true), severity: Some(crate::pack::Severity::Warning) });
        assert_eq!(p.checks["crossing_ways"].off, Some(true));
        let e = ext(r#""extends":"base","rules":[{"id":"nowhere","severity":"error"}]"#);
        assert!(resolve(&e, &[b]).unwrap_err().contains("no rule with that id"));
    }

    #[test]
    fn the_users_changes_keep_the_pack() {
        let mut b = base();
        b.rules.push(serde_json::from_str(r#"{"id":"named","when":"amenity=bench -name","say":"x"}"#).unwrap());
        let mut e = ext(r#""extends":"base","rules":[{"id":"named","severity":"error"},{"id":"gone","off":true}],"checks":{"fixme":{"off":true}}"#);
        e.id = local_of("base");
        assert!(is_local(&e.id));
        let p = resolve(&e, &[b.clone()]).unwrap().pack;
        assert_eq!((p.id.as_str(), p.name.clone(), p.version.as_str()), (b.id.as_str(), b.name.clone(), b.version.as_str()));
        assert_eq!(p.checks["fixme"].off, Some(true));
        assert_eq!(p.rules.iter().find(|r| r.id.as_deref() == Some("named")).unwrap().severity, Some(crate::pack::Severity::Error));
    }

    #[test]
    fn what_an_extension_cant_do() {
        let fails = |body: &str, want: &str| {
            let e = ext(body);
            let err = resolve(&e, &[base()]).unwrap_err();
            assert!(err.contains(want), "{want} not in: {err}");
        };
        fails(r#""extends":"base","classes":[{"id":"sidewalk","match":["highway=path"]}]"#, "define a child class instead");
        fails(r#""extends":"base","classes":[{"id":"sidewalk","geometry":["area"]}]"#, "define a child class instead");
        fails(r#""extends":"base","classes":[{"id":"sidwalk","properties":{"width":{"need":"required"}}}]"#, "not in base, and no match or parent");
        fails(r#""extends":"base","rules":[{"id":"gone","off":true}]"#, "no rule with that id");
        fails(r#""extends":"base","classes":[{"id":"x","parent":"nowhere"}]"#, "no parent class nowhere");
        fails(r#""extends":"elsewhere""#, "isn't installed");
        let e = ext(r#""extends":"base","classes":[{"id":"kerb","match":["barrier=kerb"],"properties":{"kerb":{"need":"expected"}}}]"#);
        assert!(resolve(&e, &[base()]).is_ok());
        assert!(Pack::parse(r#"{"format":"mapache-ontology/1","id":"m","name":"M","classes":[{"id":"x","parent":"kerb"}]}"#).is_err());
        assert!(Pack::parse(r#"{"format":"mapache-ontology/1","id":"m","name":"M","rules":[{"off":true}]}"#).unwrap_err().contains("off needs the id"));
    }

    #[test]
    fn bases_chain_by_id_or_iri_and_cant_loop() {
        let mid = ext(r#""extends":"https://example.org/base","classes":[{"id":"bench","match":["amenity=bench"]}]"#);
        let mut top = ext(r#""extends":"mine","classes":[{"id":"bench","properties":{"backrest":{"need":"required"}}}]"#);
        top.id = "top".into();
        let all = [base(), mid.clone(), top.clone()];
        let r = resolve(&top, &all).unwrap();
        assert_eq!(r.bases, ["mine", "base"], "by id, then by the base's IRI");
        assert!(r.pack.classes.iter().any(|c| c.id == "sidewalk") && own(&r.pack, "bench", "backrest").need == Some(Need::Required));
        let mut imp = ext(r#""classes":[{"id":"bench","match":["amenity=bench"]}]"#);
        imp.imports = vec!["http://www.w3.org/ns/shacl#".into(), "https://example.org/base".into()];
        assert_eq!(resolve(&imp, &all).unwrap().bases, ["base"]);
        imp.imports.truncate(1);
        assert!(resolve(&imp, &all).unwrap().bases.is_empty(), "imports of nothing installed: a pack of its own");
        let mut b = base();
        b.extends = Some("mine".into());
        assert!(resolve(&mid, &[b, mid.clone()]).unwrap_err().contains("loop"));
    }

    #[test]
    fn a_base_runs_inside_its_extension_not_beside_it() {
        let e = ext(r#""extends":"base","classes":[{"id":"bench","match":["amenity=bench"]}]"#);
        let installed = [base(), e.clone()];
        let on = |ids: &[&str]| ids.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let r = running(&installed, &on(&["base", "mine"]));
        assert_eq!(r.packs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["mine"]);
        assert_eq!(r.inside.get("base").map(String::as_str), Some("mine"));
        assert_eq!(r.extends.get("mine").map(String::as_str), Some("base"));
        assert!(r.packs[0].classes.iter().any(|c| c.id == "sidewalk"), "the base's classes inside");
        let r = running(&installed, &on(&["base"]));
        assert_eq!(r.packs.iter().map(|p| p.id.as_str()).collect::<Vec<_>>(), ["base"]);
        let r = running(&[e], &on(&["mine"]));
        assert!(r.packs.is_empty());
        assert!(r.problems["mine"].contains("isn't installed"));
    }

    #[test]
    fn assessments_extend_by_id() {
        let mut b = base();
        b.assessments = Some(serde_json::from_str(r#"{"profiles":[{"id":"walker","label":"Walker"}],
          "rules":[{"id":"steep","when":["incline>10%"],"effects":{"walker":{"level":2}}},{"id":"dark","when":["lit=no"],"effects":{"walker":{"level":1}}}]}"#).unwrap());
        let e = ext(r#""extends":"base","assessments":{"profiles":[{"id":"wheelchair","label":"Wheelchair"}],
          "rules":[{"id":"steep","when":["incline>6%"],"effects":{"walker":{"level":2},"wheelchair":{"level":3}}},{"id":"dark","off":true}]}"#);
        let a = resolve(&e, &[b]).unwrap().pack.assessments.unwrap();
        assert_eq!(a.profiles.len(), 2);
        assert_eq!(a.rules.len(), 1);
        assert_eq!(a.rules[0].conditions, ["incline>6%"]);
    }
}
