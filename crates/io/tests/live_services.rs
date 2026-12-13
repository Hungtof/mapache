use mapache_core::OsmType;
use mapache_io::{geocode, history, styles, taginfo, wiki, wikidata};

#[test]
#[ignore]
fn live_search() {
    let r = geocode::search("Zócalo, Ciudad de México").unwrap();
    assert!(!r.is_empty());
    let p = &r[0];
    assert!((p.at.lat() - 19.43).abs() < 0.05 && (p.at.lon() + 99.13).abs() < 0.05, "{p:?}");
    eprintln!("{} ({}) {:?}", p.name, p.kind, p.bbox);
}

#[test]
#[ignore]
fn live_taginfo() {
    let v = taginfo::values("surface", 10).unwrap();
    assert_eq!(v[0].text, "asphalt");
    assert!(v[0].description.is_some());
    let k = taginfo::keys("surf", 5).unwrap();
    assert_eq!(k[0].text, "surface");
}

#[test]
#[ignore]
fn live_wiki_lookup() {
    let w = wiki::lookup("highway", Some("residential"), "es").unwrap();
    assert_eq!(w.status.as_deref(), Some("de facto"));
    assert!(w.description.unwrap().contains("residencial"));
    assert!(w.page.contains("ES:Tag:highway"), "{}", w.page);
    assert!(w.count.unwrap()[2] > 1_000_000);
    let pt = wiki::lookup("building", None, "pt-BR").unwrap();
    assert!(pt.description.as_deref().unwrap().contains("edifício") && pt.page.ends_with("/Pt-br:Key:building"), "{pt:?}");
    for (lang, word, page) in [("zh-CN", "公路", "/Zh-hans:Key:highway"), ("zh-TW", "道路", "/Zh-hant:Key:highway"), ("zh-HK", "道路", "/Zh-hant:Key:highway")] {
        let zh = wiki::lookup("highway", None, lang).unwrap();
        assert!(zh.description.as_deref().unwrap().contains(word) && zh.page.ends_with(page), "{zh:?}");
    }
    let k = wiki::lookup("highway", Some("no_such_value_xyz"), "es").unwrap();
    assert!(k.from_key && k.page.ends_with("Key:highway"), "{k:?}");
    let old = wiki::lookup("highway", Some("ford"), "en").unwrap();
    assert!(old.deprecated(), "{old:?}");
    assert!(old.replaced_by.iter().any(|t| t.contains("ford")), "{old:?}");
    let m = wiki::lookup("highway", Some("motorway"), "en").unwrap();
    assert_eq!(m.on, Some([false, true, false, false]), "{m:?}");
    assert!(m.implies.iter().any(|t| t == "oneway=yes"), "{m:?}");
    assert!(!m.combination.is_empty(), "{m:?}");
}

#[test]
#[ignore]
fn live_wiki_outdated() {
    let tags = [("highway".to_string(), Some("ford".to_string())), ("highway".to_string(), Some("residential".to_string()))];
    let r = wiki::outdated(&tags).unwrap();
    let ford = r[0].as_ref().expect("highway=ford is outdated");
    assert!(!ford.whole_key && ford.replaced_by.iter().any(|t| t.contains("ford")), "{ford:?}");
    assert!(r[1].is_none());
}

#[test]
#[ignore]
fn live_history() {
    let v = history::fetch(mapache_io::api::DEFAULT_API, OsmType::Node, 1).unwrap();
    assert!(!v.is_empty());
}

#[test]
#[ignore]
fn live_catalog_and_install() {
    let c = styles::fetch_catalog().unwrap();
    assert!(c.len() > 50);
    let e = c.iter().find(|e| e.get("title") == Some("Osmic")).unwrap();
    let dir = std::env::temp_dir().join("mapache-style-test");
    let main = styles::install(&e.url, &dir).unwrap();
    assert!(main.to_string_lossy().ends_with(".mapcss"));
    let _ = styles::images(&dir, &main);
}

#[test]
#[ignore]
fn live_wikidata() {
    let found = wikidata::search("Guggenheim Bilbao", "es", 5).unwrap();
    assert!(found.iter().any(|i| i.id == "Q179199"), "{found:?}");
    let it = wikidata::item("Q179199", "es").unwrap();
    assert!(it.label.contains("Guggenheim"), "{it:?}");
    assert!(it.wikipedia_tag().is_some_and(|w| w.starts_with("es:")), "{it:?}");
    let f = mapache_io::wikidata::facts(&["Q179199", "Q42", "Q377705", "Q999999999", "Q19746657"]).unwrap();
    assert!(f["Q179199"].tags.iter().any(|t| t == "tourism=museum"), "{:?}", f["Q179199"]);
    assert!(!f["Q179199"].coords.is_empty());
    assert_eq!(f["Q42"].classes, ["Q5"]);
    assert!(f["Q377705"].exists);
    assert!(!f["Q999999999"].exists);
    assert_eq!(f["Q19746657"].redirect.as_deref(), Some("Q1000"), "merged into Q1000");
}
