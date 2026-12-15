mod po;

#[cfg(test)]
mod catalog;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

include!(concat!(env!("OUT_DIR"), "/locales.rs"));

pub struct Language {
    pub code: String,
    pub name: String,
    pub percent: u8,
    msgs: HashMap<String, Vec<String>>,
    others: HashMap<String, String>,
    plural: po::Plural,
    templates: OnceLock<Vec<(String, Vec<Part>)>>,
}

const NAMES: &[(&str, &str)] = &[
    ("ar", "العربية"),
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("da", "Dansk"),
    ("de", "Deutsch"),
    ("el", "Ελληνικά"),
    ("en", "English"),
    ("es", "Español"),
    ("eu", "Euskara"),
    ("fa", "فارسی"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("gl", "Galego"),
    ("he", "עברית"),
    ("hi", "हिन्दी"),
    ("hr", "Hrvatski"),
    ("hu", "Magyar"),
    ("id", "Bahasa Indonesia"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("nb", "Norsk bokmål"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("pt-BR", "Português (Brasil)"),
    ("ro", "Română"),
    ("ru", "Русский"),
    ("sk", "Slovenčina"),
    ("sl", "Slovenščina"),
    ("sr", "Српски"),
    ("sv", "Svenska"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("vi", "Tiếng Việt"),
    ("zh-CN", "简体中文"),
    ("zh-HK", "繁體中文（香港）"),
    ("zh-TW", "繁體中文（台灣）"),
];

fn bcp47(code: &str) -> String {
    code.split(['.', '@']).next().unwrap_or("").replace('_', "-")
}

impl Language {
    fn english() -> Self {
        Language { code: "en".into(), name: "English".into(), percent: 100, msgs: HashMap::new(), others: HashMap::new(), plural: po::Plural::default(), templates: OnceLock::new() }
    }

    fn from_po(code: &str, src: &str) -> Self {
        let entries = po::parse(src).unwrap_or_else(|e| panic!("locales/{code}.po: {e}"));
        let plural = po::header(&entries, "Plural-Forms").and_then(po::Plural::parse).unwrap_or_default();
        let texts: Vec<&po::Entry> = entries.iter().filter(|e| !e.id.is_empty()).collect();
        let msgs: HashMap<String, Vec<String>> = texts.iter().filter(|e| e.translated()).map(|e| (e.key(), e.strs.clone())).collect();
        let others: HashMap<String, String> = texts.iter().filter(|e| e.translated()).filter_map(|e| Some((e.key(), e.plural.clone()?))).collect();
        let percent = if texts.is_empty() { 0 } else { (msgs.len() * 100 / texts.len()) as u8 };
        let code = bcp47(code);
        let name = NAMES.iter().find(|(c, _)| *c == code).map_or_else(|| code.clone(), |(_, n)| n.to_string());
        Language { code, name, percent, msgs, others, plural, templates: OnceLock::new() }
    }

    fn get(&self, key: &str) -> Option<&str> {
        self.msgs.get(key).and_then(|f| f.first()).map(String::as_str)
    }
}

pub fn languages() -> &'static [Language] {
    static ALL: OnceLock<Vec<Language>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v = vec![Language::english()];
        v.extend(LOCALES.iter().map(|(code, src)| Language::from_po(code, src)));
        v[1..].sort_by(|a, b| b.percent.cmp(&a.percent).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        v
    })
}

fn chosen<R>(f: impl FnOnce(&AtomicUsize) -> R) -> R {
    #[cfg(not(test))]
    {
        static CURRENT: AtomicUsize = AtomicUsize::new(0);
        f(&CURRENT)
    }
    #[cfg(test)]
    {
        thread_local!(static CURRENT: AtomicUsize = const { AtomicUsize::new(0) });
        CURRENT.with(f)
    }
}

fn lang() -> &'static Language {
    &languages()[chosen(|c| c.load(Ordering::Relaxed))]
}

fn chinese(code: String) -> String {
    let lower = code.to_lowercase();
    let mut parts = lower.split('-');
    if parts.next() != Some("zh") {
        return code;
    }
    let parts: Vec<&str> = parts.collect();
    let has = |p: &str| parts.contains(&p);
    let region = if has("hans") {
        "CN"
    } else if has("hk") || has("mo") {
        "HK"
    } else if has("hant") || has("tw") {
        "TW"
    } else {
        "CN"
    };
    format!("zh-{region}")
}

fn find(code: &str) -> Option<usize> {
    let mut code = chinese(bcp47(code));
    loop {
        if let Some(i) = languages().iter().position(|l| l.code.eq_ignore_ascii_case(&code)) {
            return Some(i);
        }
        code.truncate(code.rfind('-')?);
    }
}

pub fn set(lang: &str) {
    let i = find(lang).unwrap_or(0);
    chosen(|c| c.store(i, Ordering::Relaxed));
}

pub fn current() -> &'static str {
    &lang().code
}

const AUTO_PERCENT: u8 = 50;

pub fn resolve(setting: &str) -> &'static str {
    resolve_with(setting, system_languages())
}

fn resolve_with(setting: &str, system: Vec<String>) -> &'static str {
    if let Some(i) = Some(setting).filter(|s| !s.is_empty()).and_then(find) {
        return &languages()[i].code;
    }
    for pref in system {
        if let Some(i) = find(&pref).filter(|&i| languages()[i].percent >= AUTO_PERCENT) {
            return &languages()[i].code;
        }
    }
    "en"
}

#[cfg(target_os = "macos")]
fn system_languages() -> Vec<String> {
    objc2_foundation::NSLocale::preferredLanguages().iter().map(|s| s.to_string()).collect()
}

#[cfg(not(target_os = "macos"))]
fn system_languages() -> Vec<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).filter(|v| !v.is_empty() && v != "C" && v != "POSIX").collect()
}

pub struct Search(String);

impl Search {
    pub fn new(typed: &str) -> Search {
        Search(mapache_presets::fold(typed.trim()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn finds(&self, text: &str) -> bool {
        self.0.is_empty() || mapache_presets::fold(text).contains(&self.0)
    }
}

pub fn tr(s: &str) -> &str {
    spelled(lang().get(s).unwrap_or(s))
}

#[allow(dead_code, reason = "no ambiguous text needs it yet")]
pub fn trc<'a>(context: &str, s: &'a str) -> &'a str {
    match lang().get(&po::key(Some(context), s)) {
        Some(t) => spelled(t),
        None => spelled(s),
    }
}

pub fn trn(one: &str, other: &str, n: usize) -> String {
    trnf(one, other, n, &[])
}

pub fn trnf(one: &str, other: &str, n: usize, args: &[(&str, &dyn Display)]) -> String {
    trnf_in(lang(), one, other, n, args)
}

fn trnf_in(l: &Language, one: &str, other: &str, n: usize, args: &[(&str, &dyn Display)]) -> String {
    let form = l.msgs.get(one).filter(|f| f.len() > 1 || l.plural.forms == 1).and_then(|f| f.get(l.plural.index(n as u64)));
    let text = match form {
        Some(t) => t.as_str(),
        None if n == 1 => one,
        None => other,
    };
    let mut out = spelled(text).replace("{n}", &n.to_string());
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), &v.to_string());
    }
    out
}

fn spelled(t: &str) -> &str {
    if cfg!(target_os = "macos") || !t.contains(KEY_SYMBOLS) {
        return t;
    }
    static SPELLED: OnceLock<std::sync::Mutex<HashMap<String, &'static str>>> = OnceLock::new();
    let mut m = SPELLED.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    m.entry(t.to_string()).or_insert_with(|| Box::leak(spell_keys(t).into_boxed_str()))
}

const KEY_SYMBOLS: &[char] = &['⌘', '⌥', '⇧', '⌫'];

pub fn spell_keys(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if !matches!(c, '⌘' | '⌥' | '⇧') {
            out.push_str(if c == '⌫' { "Backspace" } else { "" });
            if c != '⌫' {
                out.push(c);
            }
            continue;
        }
        let mut mods = vec![c];
        while let Some(&n) = chars.peek().filter(|n| matches!(n, '⌘' | '⌥' | '⇧')) {
            mods.push(n);
            chars.next();
        }
        let names: Vec<&str> = [('⌘', "Ctrl"), ('⌥', "Alt"), ('⇧', "Shift")].iter().filter(|(m, _)| mods.contains(m)).map(|(_, n)| *n).collect();
        out.push_str(&names.join("+"));
        if chars.peek().is_some_and(|n| !n.is_whitespace() && !matches!(n, ')' | ',' | '.' | '·')) {
            out.push('+');
        }
    }
    out
}

pub fn tr_msg(s: &str) -> String {
    let t = tr_msg_depth(lang(), s, 3);
    if cfg!(target_os = "macos") || !t.contains(KEY_SYMBOLS) { t } else { spell_keys(&t) }
}

fn tr_msg_depth(l: &Language, s: &str, depth: u8) -> String {
    if l.msgs.is_empty() {
        return s.to_string();
    }
    if let Some(t) = l.get(s) {
        return t.to_string();
    }
    if depth == 0 || s.is_empty() {
        return s.to_string();
    }
    for (template, parts) in templates(l) {
        if let Some(values) = fit(parts, s) {
            let forms = l.msgs.get(template.as_str());
            let n = values.iter().find(|(k, _)| *k == "n").and_then(|(_, v)| v.parse::<u64>().ok());
            let text = match (forms, n) {
                (Some(f), Some(n)) if f.len() > 1 => f.get(l.plural.index(n)).unwrap_or(&f[0]).as_str(),
                (Some(f), _) => f[0].as_str(),
                (None, _) => template.as_str(),
            };
            let mut out = text.to_string();
            for (name, v) in values {
                let v = if name == "each" { v.split(", ").map(|m| tr_msg_depth(l, m, depth - 1)).collect::<Vec<_>>().join(", ") } else { tr_msg_depth(l, v, depth - 1) };
                out = out.replace(&format!("{{{name}}}"), &v);
            }
            return out;
        }
    }
    s.to_string()
}

enum Part {
    Text(String),
    Value(String),
}

fn templates(l: &Language) -> &[(String, Vec<Part>)] {
    l.templates.get_or_init(|| {
        let mut v: Vec<(String, Vec<Part>)> = l.msgs.keys().filter(|k| k.contains('{') && !k.contains('\u{4}')).map(|k| (k.clone(), split(k))).collect();
        v.extend(l.others.iter().filter(|(k, o)| o.contains('{') && !k.contains('\u{4}')).map(|(k, o)| (k.clone(), split(o))));
        v.retain(|(_, parts)| parts.iter().any(|p| matches!(p, Part::Text(t) if t.chars().any(char::is_alphabetic))));
        v.sort_by(|(a, pa), (b, pb)| {
            let fixed = |parts: &[Part]| parts.iter().map(|p| if let Part::Text(t) = p { t.len() } else { 0 }).sum::<usize>();
            fixed(pb).cmp(&fixed(pa)).then_with(|| a.cmp(b))
        });
        v
    })
}

fn split(key: &str) -> Vec<Part> {
    let mut parts = Vec::new();
    let mut rest = key;
    while let Some(i) = rest.find('{') {
        let Some(j) = rest[i..].find('}') else { break };
        if i > 0 {
            parts.push(Part::Text(rest[..i].to_string()));
        }
        parts.push(Part::Value(rest[i + 1..i + j].to_string()));
        rest = &rest[i + j + 1..];
    }
    if !rest.is_empty() {
        parts.push(Part::Text(rest.to_string()));
    }
    parts
}

fn fit<'a>(parts: &'a [Part], s: &'a str) -> Option<Vec<(&'a str, &'a str)>> {
    let mut values = Vec::new();
    let mut pos = 0;
    let mut pending: Option<&str> = None;
    for (i, p) in parts.iter().enumerate() {
        match p {
            Part::Value(name) => pending = Some(name),
            Part::Text(t) => {
                let last = i + 1 == parts.len();
                let at = match (pending, last) {
                    (None, _) if s[pos..].starts_with(t.as_str()) => pos,
                    (None, _) => return None,
                    (Some(_), true) if s[pos..].ends_with(t.as_str()) => s.len() - t.len(),
                    (Some(_), true) => return None,
                    (Some(_), false) => pos + s[pos..].find(t.as_str())?,
                };
                if last && pending.is_none() && at + t.len() != s.len() {
                    return None;
                }
                if let Some(name) = pending.take() {
                    values.push((name, &s[pos..at]));
                }
                pos = at + t.len();
            }
        }
    }
    if let Some(name) = pending {
        values.push((name, &s[pos..]));
    } else if pos != s.len() {
        return None;
    }
    Some(values)
}

pub fn trf(s: &str, args: &[(&str, &dyn Display)]) -> String {
    let mut out = tr(s).to_string();
    for (k, v) in args {
        out = out.replace(&format!("{{{k}}}"), &v.to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn searches_ignore_case_and_accents() {
        let q = Search::new(" anadir ");
        assert!(q.finds("Añadir un paquete") && q.finds("AÑADIR") && !q.finds("Abrir"));
        assert!(Search::new("imagenes").finds("Imágenes") && Search::new("Imágenes").finds("imagenes"));
        assert!(Search::new("").finds("anything") && Search::new("  ").is_empty());
    }

    #[test]
    fn counts_made_by_modules_take_the_languages_own_form() {
        let po = "msgid \"\"\nmsgstr \"Plural-Forms: nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<10 || n%100>=20) ? 1 : 2);\\n\"\n\n\
                  msgid \"{n} wrong role\"\nmsgid_plural \"{n} wrong roles\"\nmsgstr[0] \"{n} zła rola\"\nmsgstr[1] \"{n} złe role\"\nmsgstr[2] \"{n} złych ról\"\n";
        let pl = Language::from_po("pl", po);
        for (n, want) in [(1, "1 zła rola"), (3, "3 złe role"), (5, "5 złych ról"), (22, "22 złe role")] {
            let english = mapache_editor::trn("{n} wrong role", "{n} wrong roles", n);
            assert_eq!(tr_msg_depth(&pl, &english, 3), want, "{english}");
        }
        let es = languages().iter().find(|l| l.code == "es").unwrap();
        assert_eq!(tr_msg_depth(es, &mapache_editor::trn("{n} wrong role", "{n} wrong roles", 1), 3), "1 rol incorrecto");
        assert_eq!(tr_msg_depth(es, &mapache_editor::trn("Fill a route gap", "Fill {n} route gaps", 4), 3), "Rellenar 4 huecos de la ruta");
        let skipped = mapache_core::text::trn("{n} skipped as not orthogonal", "{n} skipped as not orthogonal", 1);
        let name = mapache_core::text::trnf("Orthogonalize {n} way ({skipped})", "Orthogonalize {n} ways ({skipped})", 3, &[("skipped", &skipped)]);
        assert_eq!(tr_msg_depth(es, &name, 3), "Ortogonalizar 3 vías (1 omitida por no ser ortogonal)");
        assert_eq!(tr_msg_depth(es, &mapache_core::text::trn("Rotate {n} node", "Rotate {n} nodes", 1), 3), "Rotar 1 nodo");
    }

    #[test]
    fn a_language_with_one_form_uses_it_for_every_count() {
        let po = "msgid \"\"\nmsgstr \"Plural-Forms: nplurals=1; plural=0;\\n\"\n\n\
                  msgid \"{n} way\"\nmsgid_plural \"{n} ways\"\nmsgstr[0] \"{n} 条路径\"\n";
        let zh = Language::from_po("zh-CN", po);
        for n in [0, 1, 5] {
            assert_eq!(trnf_in(&zh, "{n} way", "{n} ways", n, &[]), format!("{n} 条路径"));
            assert_eq!(tr_msg_depth(&zh, &mapache_editor::trn("{n} way", "{n} ways", n), 3), format!("{n} 条路径"));
        }
    }

    #[test]
    fn keys_spelled_away_from_macos() {
        assert_eq!(spell_keys("Save (⌘S) or upload (⌘⇧U)"), "Save (Ctrl+S) or upload (Ctrl+Shift+U)");
        assert_eq!(spell_keys("Paste  (⌥⌘V)"), "Paste  (Ctrl+Alt+V)");
        assert_eq!(spell_keys("click · ⇧ angle in 15° steps · ⌫ takes back"), "click · Shift angle in 15° steps · Backspace takes back");
        assert_eq!(spell_keys("Join · ⌥ to place freely"), "Join · Alt to place freely");
        assert_eq!(spell_keys("Search…   ⌘K"), "Search…   Ctrl+K");
    }

    fn keys(entries: &[po::Entry]) -> BTreeSet<String> {
        entries.iter().filter(|e| !e.id.is_empty()).map(po::Entry::key).collect()
    }

    fn po_files() -> Vec<std::path::PathBuf> {
        let mut v: Vec<_> = std::fs::read_dir(catalog::locales()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|x| x == "po")).collect();
        v.sort();
        v
    }

    #[test]
    fn translation_template_is_current() {
        let template = catalog::template();
        let pot = catalog::locales().join("mapache.pot");
        if std::env::var_os("MAPACHE_UPDATE_POT").is_some() {
            std::fs::write(&pot, po::write(&template)).unwrap();
            for path in po_files() {
                let old = po::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
                std::fs::write(&path, po::write(&catalog::merge(&old, &template))).unwrap();
            }
            return;
        }
        let fix = "run MAPACHE_UPDATE_POT=1 cargo test -p mapache-app i18n, then translate the new texts in locales/es.po";
        let written = std::fs::read_to_string(&pot).unwrap_or_default();
        let want = keys(&template);
        let have = keys(&po::parse(&written).unwrap());
        let new: Vec<_> = want.difference(&have).collect();
        let gone: Vec<_> = have.difference(&want).collect();
        assert!(new.is_empty() && gone.is_empty(), "locales/mapache.pot is out of date: {fix}\nnew: {new:#?}\ngone: {gone:#?}");
        assert!(written == po::write(&template), "locales/mapache.pot has old notes or file references: {fix}");
        for path in po_files() {
            let entries = po::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
            assert!(keys(&entries) == want, "{} doesn't follow the template: {fix}", path.display());
        }
    }

    #[test]
    fn spanish_is_complete() {
        let (_, src) = LOCALES.iter().find(|(c, _)| *c == "es").expect("locales/es.po");
        let missing: Vec<String> = po::parse(src).unwrap().into_iter().filter(|e| !e.id.is_empty() && !e.translated()).map(|e| e.key()).collect();
        assert!(missing.is_empty(), "untranslated in locales/es.po ({}):\n{}", missing.len(), missing.join("\n"));
    }

    fn placeholders(s: &str) -> BTreeSet<&str> {
        s.split('{').skip(1).filter_map(|p| p.split_once('}').map(|(n, _)| n)).filter(|n| !n.is_empty()).collect()
    }

    #[test]
    fn translations_keep_their_placeholders() {
        let mut broken = Vec::new();
        for (code, src) in LOCALES {
            let entries = po::parse(src).unwrap_or_else(|e| panic!("{code}.po: {e}"));
            assert!(po::header(&entries, "Plural-Forms").and_then(po::Plural::parse).is_some(), "{code}.po: no valid Plural-Forms header");
            for e in entries.iter().filter(|e| !e.id.is_empty() && e.translated()) {
                let mut need = placeholders(&e.id);
                if let Some(p) = &e.plural {
                    need.extend(placeholders(p));
                    need.remove("n");
                }
                for s in &e.strs {
                    let lost: Vec<_> = need.iter().filter(|n| !placeholders(s).contains(*n)).collect();
                    if !lost.is_empty() {
                        broken.push(format!("{code}: {:?} → {s:?} lost {lost:?}", e.id));
                    }
                }
            }
        }
        assert!(broken.is_empty(), "{}", broken.join("\n"));
    }

    #[test]
    fn language_codes() {
        assert_eq!(bcp47("pt_BR"), "pt-BR");
        assert_eq!(bcp47("es_MX.UTF-8"), "es-MX");
        assert_eq!(find("es-MX").map(|i| languages()[i].code.as_str()), Some("es"));
        assert_eq!(find("en-GB"), Some(0));
        assert_eq!(find("xx"), None);
        for (ours, systems) in [
            ("zh-CN", &["zh-Hans-CN", "zh_CN.UTF-8", "zh-Hans", "zh-SG", "zh-Hans-HK", "zh"][..]),
            ("zh-TW", &["zh-Hant-TW", "zh_TW.UTF-8", "zh-Hant"]),
            ("zh-HK", &["zh-Hant-HK", "zh_HK.UTF-8", "zh-Hant-MO"]),
        ] {
            for system in systems {
                assert_eq!(find(system).map(|i| languages()[i].code.as_str()), Some(ours), "{system}");
            }
        }
        assert_eq!(resolve("es"), "es");
        let es = &languages()[find("es").unwrap()];
        assert_eq!((es.name.as_str(), es.percent), ("Español", 100));
    }

    #[test]
    fn languages_most_complete_first_then_by_name() {
        let all = languages();
        assert_eq!(all[0].code, "en");
        for w in all[1..].windows(2) {
            let (a, b) = (&w[0], &w[1]);
            assert!(a.percent > b.percent || (a.percent == b.percent && a.name.to_lowercase() <= b.name.to_lowercase()), "{} before {}", a.name, b.name);
        }
    }

    #[test]
    fn the_offline_wiki_keeps_every_language() {
        let ours: BTreeSet<&str> = languages().iter().map(|l| l.code.as_str()).collect();
        assert_eq!(ours, mapache_io::wiki_pack::LANGS.iter().copied().collect(), "a new language goes in wiki_pack::LANGS too (and its VERSION up)");
    }

    #[test]
    fn the_systems_language_only_when_mostly_translated() {
        let sys = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let de = &languages()[find("de").unwrap()];
        assert!(de.percent < AUTO_PERCENT, "{}", de.percent);
        assert_eq!(resolve_with("de", sys(&["es"])), "de");
        assert_eq!(resolve_with("", sys(&["de-DE", "es-MX"])), "es");
        assert_eq!(resolve_with("", sys(&["de-DE"])), "en");
        assert_eq!(resolve_with("", sys(&["es-ES"])), "es");
    }

    #[test]
    fn switching_language() {
        set("es");
        assert_eq!(tr("Layers"), "Capas");
        assert_eq!(trn("{n} selected", "{n} selected", 3), "3 seleccionados");
        assert_eq!(trn("{n} selected", "{n} selected", 1), "1 seleccionado");
        set("en");
        assert_eq!(tr("Layers"), "Layers");
        assert_eq!(tr("not a key"), "not a key");
    }

    #[test]
    fn counts_and_contexts() {
        let errors = |n| trn("{n} error must be fixed before uploading", "{n} errors must be fixed before uploading", n);
        set("es");
        assert_eq!(errors(1), "Hay que corregir 1 error antes de subir");
        assert_eq!(errors(3), "Hay que corregir 3 errores antes de subir");
        assert_eq!(trc("nobody's context", "Layers"), "Layers");
        set("en");
        assert_eq!(errors(1), "1 error must be fixed before uploading");
        assert_eq!(errors(0), "0 errors must be fixed before uploading");
    }

    #[test]
    fn messages_with_values() {
        set("es");
        assert_eq!(tr_msg("Join 3 crossings"), "Unir 3 cruces");
        assert_eq!(
            tr_msg("Downloaded 261 nodes, 14 ways from the OSM development server into a new layer"),
            "Descargados 261 nodos y 14 vías desde el servidor de desarrollo de OSM en una capa nueva"
        );
        assert_eq!(tr_msg("Downloaded 5 nodes and 1 ways (5 new, 0 updated, 2 changed on the server since you edited them (kept yours))"), "Descargados 5 nodos y 1 vías (5 nuevos, 0 actualizados, 2 cambiaron en el servidor desde que los editaste (se conservan los tuyos))");
        assert_eq!(tr_msg("Select one way"), "Selecciona una vía");
        assert_eq!(tr_msg("Copied: 3 relations · 1 way · 20 nodes"), "Copiado: 3 relaciones · 1 vía · 20 nodos");
        assert_eq!(tr_msg("Copied: 1 way · 20 nodes"), "Copiado: 1 vía · 20 nodos");
        assert_eq!(tr_msg("Copied: 1 node"), "Copiado: 1 nodo");
        assert_eq!(tr_msg("the server refused the sign-in (401): sign in again. Couldn't authenticate you"), "el servidor rechazó la sesión (401): vuelve a iniciar sesión. Couldn't authenticate you");
        assert_eq!(
            tr_msg("no Overpass instance could answer, so try again in a minute (overpass-api.de is busy, maps.mail.ru can't be reached)"),
            "ninguna instancia de Overpass pudo responder, así que vuelve a intentarlo en un minuto (overpass-api.de está saturada, no se puede conectar con maps.mail.ru)"
        );
        assert_eq!(tr_msg("something nobody wrote"), "something nobody wrote");
        set("en");
        assert_eq!(tr_msg("Join 3 crossings"), "Join 3 crossings");
    }
}
