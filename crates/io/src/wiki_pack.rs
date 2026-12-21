use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::wiki::{Outdated, TagWiki};

pub const VERSION: u32 = 5;

const SOURCE: &str = "https://taginfo.openstreetmap.org/download/taginfo-wiki.db.bz2";
pub const LANGS: &[&str] = &["en", "es", "de", "fr", "it", "ja", "pt-BR", "zh-CN", "zh-HK", "zh-TW"];

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub desc: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub page: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<[bool; 4]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub implies: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub combination: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status_link: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pack {
    #[serde(default)]
    pub version: u32,
    pub data_until: String,
    pub entries: HashMap<String, Entry>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub requires: BTreeMap<String, Vec<String>>,
}

use crate::wiki::is_outdated as outdated_status;

fn pick(texts: &BTreeMap<String, String>, lang: &str) -> Option<(String, String)> {
    crate::wiki::page_languages(lang).into_iter().find_map(|l| texts.get(&l).cloned().map(|t| (l, t)))
}

impl Entry {
    pub fn description(&self, lang: &str) -> Option<String> {
        pick(&self.desc, lang).map(|(_, d)| d)
    }

    fn serves(&self, lang: &str) -> bool {
        self.status.is_some() || pick(&self.desc, lang).is_some() || pick(&self.page, lang).is_some()
    }
}

impl Pack {
    pub fn load(path: &Path) -> Result<Pack, String> {
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        serde_json::from_slice(&bytes).map_err(|e| format!("bad wiki pack: {e}"))
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        crate::atomic::write_bytes(path, crate::atomic::Keep::Cache, &json)
    }

    fn get(&self, key: &str, value: Option<&str>) -> Option<&Entry> {
        match value {
            Some(v) => self.entries.get(&format!("{key}={v}")),
            None => self.entries.get(key),
        }
    }

    pub fn lookup(&self, key: &str, value: Option<&str>, lang: &str) -> Option<TagWiki> {
        let tag = value.and_then(|v| self.get(key, Some(v))).filter(|e| e.serves(lang));
        let from_key = value.is_some() && tag.is_none();
        let e = tag.or_else(|| self.get(key, None).filter(|e| e.serves(lang)))?;
        let (page_lang, title) = pick(&e.page, lang).unwrap_or(("en".into(), match value { Some(v) if !from_key => format!("Tag:{key}={v}"), _ => format!("Key:{key}") }));
        Some(TagWiki {
            key: key.into(),
            value: value.map(str::to_string),
            description: e.description(lang),
            from_key,
            status: e.status.clone(),
            replaced_by: e.replaced_by.clone(),
            image: e.image.as_deref().map(crate::wiki::image_url),
            page: crate::wiki::page_url(&title),
            page_lang,
            on: e.on,
            implies: e.implies.clone(),
            combination: e.combination.clone(),
            status_link: e.status_link.as_deref().map(crate::wiki::link_url),
            count: None,
        })
    }

    pub fn geometry(&self, key: &str, value: Option<&str>) -> Option<[bool; 4]> {
        value.and_then(|v| self.get(key, Some(v))).and_then(|e| e.on).or_else(|| self.get(key, None).and_then(|e| e.on))
    }

    pub fn implies(&self, key: &str, value: Option<&str>) -> &[String] {
        self.get(key, value).map_or(&[], |e| &e.implies)
    }

    pub fn combination(&self, key: &str, value: Option<&str>) -> &[String] {
        value.and_then(|v| self.get(key, Some(v))).filter(|e| !e.combination.is_empty()).or_else(|| self.get(key, None)).map_or(&[], |e| &e.combination)
    }

    pub fn outdated(&self, key: &str, value: Option<&str>) -> Option<Outdated> {
        let make = |e: &Entry, whole_key| Outdated { status: e.status.clone().unwrap_or_default(), whole_key, replaced_by: e.replaced_by.clone() };
        if let Some(e) = value.and_then(|v| self.get(key, Some(v))).filter(|e| outdated_status(e.status.as_deref())) {
            return Some(make(e, false));
        }
        self.get(key, None).filter(|e| outdated_status(e.status.as_deref())).map(|e| make(e, true))
    }
}

pub fn build(work_dir: &Path, progress: &dyn Fn(u64, Option<u64>)) -> Result<Pack, String> {
    std::fs::create_dir_all(work_dir).map_err(|e| e.to_string())?;
    let db = work_dir.join("taginfo-wiki.db");
    let r = (|| {
        let mut bz = bzip2::read::MultiBzDecoder::new(crate::http::counted(SOURCE, 200 << 20, progress)?);
        crate::atomic::write(&db, crate::atomic::Keep::Cache, |w| std::io::copy(&mut bz, w).map(drop).map_err(|e| format!("download failed: {e}")))?;
        read_db(&db)
    })();
    let _ = std::fs::remove_file(&db);
    let mut pack = r?;
    pack.requires = crate::wiki_items::download_requires(progress).unwrap_or_default();
    Ok(pack)
}

pub fn read_db(path: &Path) -> Result<Pack, String> {
    let c = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| format!("bad wiki database: {e}"))?;
    let err = |e: rusqlite::Error| format!("bad wiki database: {e}");
    let data_until: String = c.query_row("SELECT data_until FROM source LIMIT 1", [], |r| r.get(0)).unwrap_or_default();
    let langs: std::collections::HashSet<String> = LANGS.iter().flat_map(|l| crate::wiki::page_languages(l)).collect();
    let mut pack = Pack { version: VERSION, data_until, entries: HashMap::new(), requires: BTreeMap::new() };
    let mut prefixes: std::collections::HashSet<String> = Default::default();
    let mut q = c
        .prepare(
            "SELECT lang, key, value, title, description, image, approval_status, body, on_node, on_way, on_area, on_relation, tags_implies, tags_combination \
             FROM wikipages WHERE redirect_target IS NULL OR redirect_target = '' ORDER BY lang != 'en'",
        )
        .map_err(err)?;
    let mut rows = q.query([]).map_err(err)?;
    while let Some(r) = rows.next().map_err(err)? {
        let get = |i: usize| r.get::<_, Option<String>>(i).ok().flatten().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let (Some(lang), Some(key)) = (get(0), get(1)) else { continue };
        let id = match get(2) {
            Some(v) => format!("{key}={v}"),
            None => key,
        };
        let id_text = id.clone();
        let e = pack.entries.entry(id).or_default();
        let body = get(7).unwrap_or_default();
        let dep = deprecation_for(&body, &key_of(&id_text), value_of(&id_text));
        if e.status.is_none() {
            e.status = dep.as_ref().map(|(s, _)| s.clone()).or_else(|| get(6).map(|s| s.to_lowercase()).filter(|s| KNOWN.contains(&s.as_str())));
        }
        if e.replaced_by.is_empty()
            && let Some((_, alts)) = dep
        {
            e.replaced_by = alts.into_iter().filter(|a| *a != id_text).collect();
        }
        if e.status_link.is_none() {
            e.status_link = status_link(&body);
        }
        if e.image.is_none() {
            e.image = get(5).filter(|i| i.len() > 5);
        }
        if e.on.is_none() {
            let flag = |i: usize| r.get::<_, Option<i64>>(i).ok().flatten().unwrap_or(0) != 0;
            let on = [flag(8), flag(9), flag(10), flag(11)];
            e.on = on.iter().any(|&b| b).then_some(on);
        }
        if e.implies.is_empty() {
            e.implies = tag_list(&get(12).unwrap_or_default());
        }
        if e.combination.is_empty() {
            e.combination = tag_list(&get(13).unwrap_or_default());
        }
        if let Some(prefix) = key_of(&id_text).strip_suffix(":*") {
            prefixes.insert(prefix.to_string());
        }
        if langs.contains(&lang) {
            if let Some(d) = get(4) {
                e.desc.insert(lang.clone(), d);
            }
            if let Some(t) = get(3) {
                e.page.insert(lang, t);
            }
        }
    }
    pack.entries.retain(|_, e| e.status.is_some() || !e.desc.is_empty() || !e.page.is_empty());
    prefixes.retain(|k| !pack.entries.contains_key(k));
    for e in pack.entries.values_mut() {
        for list in [&mut e.implies, &mut e.combination] {
            list.retain(|t| !prefixes.contains(&key_of(t)));
        }
    }
    Ok(pack)
}

fn tag_list(s: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in s.split(',') {
        let (k, v) = match item.split_once('=') {
            Some((k, v)) => (k.trim(), Some(v.trim_start_matches('=').trim())),
            None => (item.trim(), None),
        };
        if k.is_empty() || k.ends_with(':') || !k.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-')) {
            continue;
        }
        let plain = |v: &&str| !v.is_empty() && v.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | ':' | '.' | '-' | ';'));
        let t = match v.filter(plain) {
            Some(v) => format!("{k}={v}"),
            None => k.to_string(),
        };
        if !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

const KNOWN: &[&str] = &crate::wiki::STATUSES;

fn deprecated_at(body: &str, from: usize) -> Option<usize> {
    let lower = body[from..].to_ascii_lowercase();
    ["{{deprecated", "{{ deprecated"].iter().filter_map(|p| lower.find(p)).min().map(|i| from + i)
}

fn key_of(id: &str) -> String {
    id.split_once('=').map_or(id, |x| x.0).to_string()
}

fn value_of(id: &str) -> Option<&str> {
    id.split_once('=').map(|x| x.1)
}

fn deprecation_for(body: &str, key: &str, value: Option<&str>) -> Option<(String, Vec<String>)> {
    let mut from = 0;
    while let Some(at) = deprecated_at(body, from) {
        from = at + 2;
        let line_start = body[..at].rfind('\n').map_or(0, |i| i + 1);
        if body[line_start..at].trim_start().starts_with('|') {
            continue;
        }
        let Some(inner) = template_at(body, at) else { continue };
        let params: Vec<(String, String)> = split_top(inner).into_iter().skip(1).filter_map(|p| p.split_once('=').map(|(k, v)| (k.trim().to_lowercase(), v.trim().to_string()))).collect();
        let param = |k: &str| params.iter().find(|x| x.0 == k).map(|x| x.1.as_str());
        if param("nocat") == Some("yes") {
            continue;
        }
        if let Some(k) = param("oldkey").filter(|k| !k.is_empty())
            && !k.eq_ignore_ascii_case(key)
        {
            continue;
        }
        let old_value = param("oldvalue").filter(|v| !v.is_empty() && *v != "*");
        if old_value != value {
            if old_value.is_some() || value.is_none() {
                continue;
            }
        }
        return deprecation(&body[at..]);
    }
    None
}

fn deprecation(body: &str) -> Option<(String, Vec<String>)> {
    let start = deprecated_at(body, 0)?;
    let inner = template_at(body, start)?;
    let mut parts = split_top(inner).into_iter();
    let name = parts.next()?.trim().to_lowercase().replace('_', " ");
    if !(name == "deprecated" || name == "deprecated feature") {
        return None;
    }
    let mut status = "deprecated".to_string();
    let mut texts: Vec<String> = Vec::new();
    let (mut newkey, mut newvalue) = (None, None);
    for p in parts {
        match p.split_once('=').map(|(k, v)| (k.trim().to_lowercase(), v.trim())) {
            Some((k, v)) if k == "status" => {
                if KNOWN.contains(&v.to_lowercase().as_str()) {
                    status = v.to_lowercase();
                }
            }
            Some((k, v)) if k == "newtext" => texts.push(v.to_string()),
            Some((k, v)) if k == "newkey" => newkey = Some(v.to_string()),
            Some((k, v)) if k == "newvalue" => newvalue = Some(v.to_string()),
            Some((k, _)) if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.is_empty() => {}
            _ => texts.push(p.to_string()),
        }
    }
    let mut alts = Vec::new();
    if let Some(k) = newkey.filter(|k| !k.is_empty()) {
        alts.push(match newvalue.filter(|v| !v.is_empty()) {
            Some(v) => format!("{k}={v}"),
            None => k,
        });
    }
    for t in texts {
        for a in tag_refs(&t) {
            if !alts.contains(&a) {
                alts.push(a);
            }
        }
    }
    Some((status, alts))
}

pub(crate) fn status_link(body: &str) -> Option<String> {
    let lower = body.to_ascii_lowercase();
    let at = ["keydescription", "valuedescription"].iter().filter_map(|name| {
        lower.match_indices(name).find_map(|(m, _)| {
            let at = lower[..m].rfind("{{")?;
            lower[at + 2..m].trim().chars().all(|c| c.is_ascii_alphabetic() || matches!(c, ':' | '-')).then_some(at)
        })
    }).min()?;
    let inner = template_at(body, at)?;
    split_top(inner).into_iter().skip(1).find_map(|p| {
        let (k, v) = p.split_once('=')?;
        if !k.trim().eq_ignore_ascii_case("statuslink") {
            return None;
        }
        let v = v.trim().trim_start_matches("[[").trim_end_matches("]]");
        let v = v.split('|').next().unwrap_or(v).trim();
        (!v.is_empty()).then(|| v.to_string())
    })
}

fn template_at(s: &str, at: usize) -> Option<&str> {
    let b = s.as_bytes();
    let mut depth = 0;
    let mut i = at;
    while i + 1 < b.len() {
        if b[i] == b'{' && b[i + 1] == b'{' {
            depth += 1;
            i += 2;
        } else if b[i] == b'}' && b[i + 1] == b'}' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return s.get(at + 2..i - 2);
            }
        } else {
            i += 1;
        }
    }
    None
}

fn split_top(s: &str) -> Vec<&str> {
    let b = s.as_bytes();
    let (mut depth, mut from, mut out) = (0i32, 0, Vec::new());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'{' | b'[' if b.get(i + 1) == Some(&b[i]) => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' if b.get(i + 1) == Some(&b[i]) => {
                depth -= 1;
                i += 1;
            }
            b'|' if depth == 0 => {
                out.push(&s[from..i]);
                from = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    out.push(&s[from..]);
    out
}

fn tag_refs(text: &str) -> Vec<String> {
    let mut found: Vec<(usize, usize, String)> = Vec::new();
    let mut i = 0;
    while let Some(off) = text[i..].find("{{") {
        let at = i + off;
        let Some(inner) = template_at(text, at) else { break };
        let end = at + inner.len() + 4;
        let parts: Vec<&str> = split_top(inner).iter().map(|p| p.trim()).collect();
        let name = parts[0].to_lowercase();
        let r = match (name.as_str(), parts.get(1), parts.get(2)) {
            ("tag" | "key" | "tagvalue", Some(k), Some(v)) if !k.is_empty() && !v.is_empty() && !v.contains('=') => Some(format!("{k}={v}")),
            ("tag" | "key", Some(k), _) if !k.is_empty() => Some(k.to_string()),
            _ => None,
        };
        if let Some(r) = r {
            found.push((at, end, r));
        }
        i = end;
    }
    let mut pos = 0;
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, '[' | ']' | '|' | '"' | '\'' | '+')) {
        let at = pos + text[pos..].find(word).unwrap_or(0);
        pos = at + word.len();
        let w = word.split('#').next().unwrap_or(word).trim_end_matches(['.', ',', ';', ')']);
        let wl = w.to_lowercase();
        let r = if wl.starts_with("key:") || (wl.starts_with("tag:") && w.contains('=')) { Some(w[4..].to_string()) } else { None };
        if let Some(r) = r {
            found.push((at, pos, r));
        }
    }
    found.sort();
    let mut out: Vec<String> = Vec::new();
    let mut group: Vec<String> = Vec::new();
    let mut last_end = None;
    for (start, end, r) in found {
        let r = r.trim().to_string();
        if r.is_empty() || r.contains(' ') || r == "*" {
            continue;
        }
        let joined = last_end.is_some_and(|e: usize| text.get(e..start).is_some_and(|between| between.trim() == "+"));
        if !joined && !group.is_empty() {
            out.push(std::mem::take(&mut group).join(" + "));
        }
        if !group.contains(&r) {
            group.push(r);
        }
        last_end = Some(end);
    }
    if !group.is_empty() {
        out.push(group.join(" + "));
    }
    let mut seen = Vec::new();
    out.retain(|a| {
        let new = !seen.contains(a);
        seen.push(a.clone());
        new
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deprecation_boxes() {
        let ford = "{{deprecated|oldkey=highway|oldvalue=ford|newtext=key:ford\n|status=obsolete}}\n\nTo tag a point… use {{Tag|ford}} instead";
        assert_eq!(deprecation(ford), Some(("obsolete".into(), vec!["ford".into()])));
        let office = "{{Deprecated feature\n| {{Tag|office|government}} + {{Tag|government|register_office}}\n}}";
        assert_eq!(deprecation(office), Some(("deprecated".into(), vec!["office=government + government=register_office".into()])));
        let alt = "{{KeyDescription\n|key=altitude\n|status=deprecated\n}}\n{{Deprecated feature|{{key|ele}}}}";
        assert_eq!(deprecation(alt), Some(("deprecated".into(), vec!["ele".into()])));
        let src = "{{Deprecated\n|oldkey=Source\n|newtext=key:source\n|statuslink=Proposed_features/X\n|group=annotations\n}}";
        assert_eq!(deprecation(src), Some(("deprecated".into(), vec!["source".into()])));
        let nk = "{{deprecated|oldkey=a|newkey=b|newvalue=c}}";
        assert_eq!(deprecation(nk), Some(("deprecated".into(), vec!["b=c".into()])));
        assert_eq!(deprecation("{{KeyDescription|key=highway|status=de facto}}"), None);
        let footway = "{{KeyDescription|key=footway}}\n{|\n|-\n| <del>{{Key|footway}}</del>\n| {{Deprecated feature|{{Key|sidewalk}}|nocat=yes}}\n|}";
        assert_eq!(deprecation_for(footway, "footway", None), None);
        assert_eq!(deprecation_for(ford, "highway", None), None);
        assert!(deprecation_for(ford, "highway", Some("ford")).is_some());
        assert!(deprecation_for(src, "Source", None).is_some());
        let turkish = "İİİİ İstanbul\n{{Deprecated|oldkey=a|newkey=b}}";
        assert_eq!(deprecation_for(turkish, "a", None), Some(("deprecated".into(), vec!["b".into()])));
        let tight = "{{deprecated|oldkey=crossing|oldvalue=traffic_signals|newtext=key:crossing:markings+tag:crossing:signals=yes\n|status=deprecated}}";
        assert_eq!(deprecation(tight).unwrap().1, ["crossing:markings + crossing:signals=yes"]);
        assert_eq!(deprecation("{{deprecated|newtext=[[Key:building#Values]]}}").unwrap().1, ["building"]);
        let either = "{{Deprecated feature|Use {{Tag|landuse|orchard}}, {{Tag|landuse|forest}} or {{Tag|landuse|farmland}}}}";
        assert_eq!(deprecation(either).unwrap().1, ["landuse=orchard", "landuse=forest", "landuse=farmland"]);
    }

    #[test]
    fn status_links() {
        assert_eq!(status_link("{{ValueDescription\n|key=highway\n|statuslink=Proposal:Tag:highway=busway\n|status=approved}}").as_deref(), Some("Proposal:Tag:highway=busway"));
        assert_eq!(status_link("{{ES:KeyDescription|key=x|statuslink=[[Simple 3D Buildings|S3DB]]}}").as_deref(), Some("Simple 3D Buildings"));
        assert_eq!(status_link("{{KeyDescription|key=x|status=in use|statuslink=}}"), None);
        assert_eq!(status_link("{{Deprecated|oldkey=x|statuslink=Proposed_features/X}}"), None);
    }

    #[test]
    fn tag_lists() {
        assert_eq!(
            tag_list("armrest==yes/no,covered=yes,name,seats:separated==yes/no,ref==CR *,generator:output:*,layer==1,,stećak:format=,name"),
            ["armrest", "covered=yes", "name", "seats:separated", "ref", "layer=1", "stećak:format"]
        );
    }

    #[test]
    fn pack_answers_like_the_wiki() {
        let mut p = Pack::default();
        p.entries.insert("highway".into(), Entry { status: Some("de facto".into()), desc: [("en".into(), "Roads".into())].into(), page: [("en".into(), "Key:highway".into())].into(), ..Default::default() });
        p.entries.insert(
            "highway=ford".into(),
            Entry { status: Some("obsolete".into()), replaced_by: vec!["ford".into()], page: [("en".into(), "Tag:highway=ford".into())].into(), ..Default::default() },
        );
        p.entries.insert("altitude".into(), Entry { status: Some("deprecated".into()), replaced_by: vec!["ele".into()], ..Default::default() });
        let o = p.outdated("highway", Some("ford")).unwrap();
        assert!(!o.whole_key && o.replaced_by == ["ford"]);
        assert!(p.outdated("highway", Some("residential")).is_none());
        assert!(p.outdated("altitude", Some("12")).unwrap().whole_key);
        let w = p.lookup("highway", Some("nope"), "es").unwrap();
        assert!(w.from_key && w.description.as_deref() == Some("Roads") && w.page.ends_with("Key:highway"), "{w:?}");
        assert!(p.lookup("nokey", None, "en").is_none());
        let texts = |of: &[(&str, &str)]| -> BTreeMap<String, String> { of.iter().map(|(l, t)| (l.to_string(), t.to_string())).collect() };
        p.entries.insert("shop".into(), Entry { desc: texts(&[("en", "Shops"), ("pt", "Lojas"), ("zh-hans", "商店"), ("zh-hant", "店舖")]), page: texts(&[("en", "Key:shop"), ("pt", "Pt:Key:shop")]), ..Default::default() });
        p.entries.insert("shop=kiosk_de".into(), Entry { desc: texts(&[("de", "Büdchen")]), page: texts(&[("de", "DE:Tag:shop=kiosk_de")]), ..Default::default() });
        let w = p.lookup("shop", None, "pt-BR").unwrap();
        assert_eq!((w.description.as_deref(), w.page_lang.as_str()), (Some("Lojas"), "pt"));
        for (lang, text) in [("zh-CN", "商店"), ("zh-TW", "店舖"), ("zh-HK", "店舖"), ("fr", "Shops")] {
            assert_eq!(p.lookup("shop", None, lang).unwrap().description.as_deref(), Some(text), "{lang}");
        }
        let w = p.lookup("shop", Some("kiosk_de"), "de").unwrap();
        assert!(!w.from_key && w.description.as_deref() == Some("Büdchen") && w.page_lang == "de", "{w:?}");
        let w = p.lookup("shop", Some("kiosk_de"), "es").unwrap();
        assert!(w.from_key && w.description.as_deref() == Some("Shops"), "{w:?}");
        p.entries.get_mut("highway").unwrap().on = Some([true, true, true, false]);
        p.entries.insert("highway=motorway".into(), Entry { on: Some([false, true, false, false]), implies: vec!["oneway=yes".into()], combination: vec!["ref".into()], ..Default::default() });
        assert_eq!(p.geometry("highway", Some("motorway")), Some([false, true, false, false]));
        assert_eq!(p.geometry("highway", Some("ford")), Some([true, true, true, false]), "the key's when the tag's page doesn't say");
        assert_eq!(p.implies("highway", Some("motorway")), ["oneway=yes"]);
        assert!(p.implies("highway", Some("residential")).is_empty());
        assert_eq!(p.combination("highway", Some("motorway")), ["ref"]);
    }
}
