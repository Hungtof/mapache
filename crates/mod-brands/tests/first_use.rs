#[test]
fn every_thread_waits_for_the_index() {
    let dir = std::env::temp_dir().join(format!("mapache-brands-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("nsi")).unwrap();
    let items: Vec<String> = (0..20_000)
        .map(|i| format!(r#"{{"displayName": "Shop {i}", "id": "shop-{i}", "locationSet": {{"include": ["001"]}}, "tags": {{"brand": "Shop {i}", "brand:wikidata": "Q{i}", "name": "Shop {i}", "shop": "supermarket"}}}}"#))
        .collect();
    std::fs::write(dir.join("nsi/nsi.min.json"), format!(r#"{{"_meta": {{"version": "9"}}, "nsi": {{"brands/shop/supermarket": {{"items": [{}]}}}}}}"#, items.join(","))).unwrap();
    std::fs::write(dir.join("nsi/featureCollection.min.json"), r#"{"features": []}"#).unwrap();
    mapache_mod_brands::load_lazily_from(dir.clone());
    let start = std::sync::Barrier::new(8);
    let got: Vec<bool> = std::thread::scope(|s| {
        let all: Vec<_> = (0..8)
            .map(|_| {
                s.spawn(|| {
                    start.wait();
                    mapache_mod_brands::index().is_some()
                })
            })
            .collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(got, [true; 8]);
}
