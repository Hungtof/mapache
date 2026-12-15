use std::sync::atomic::{AtomicU8, Ordering};

static FORCED: AtomicU8 = AtomicU8::new(0);

static FORCED_CENTRE: AtomicU8 = AtomicU8::new(0);

pub fn set_driving_side(side: &str) {
    FORCED.store(
        match side {
            "right" => 1,
            "left" => 2,
            _ => 0,
        },
        Ordering::Relaxed,
    );
}

pub fn set_centre_colour(colour: &str) {
    FORCED_CENTRE.store(
        match colour {
            "white" => 1,
            "yellow" => 2,
            _ => 0,
        },
        Ordering::Relaxed,
    );
}

use mapache_core::{DataSet, Prim, WayIdx};

pub fn left_hand_at(lat: f64, lon: f64) -> bool {
    mapache_core::borders::Borders::builtin().left_hand_at(lon, lat)
}

pub fn yellow_centre_at(lat: f64, lon: f64, no_overtaking: bool) -> bool {
    let codes = mapache_core::borders::Borders::builtin().codes_at(lon, lat);
    const NOT_IN_AMERICAS: &[&str] = &[
        "ar", "bo", "cl", "py", "uy", "ve", "sr", "gf", "bs", "jm", "ky", "tt", "aw", "cw", "bq", "mf", "gp", "mq", "gl", "fk",
    ];
    const ELSEWHERE: &[&str] = &[
        "no", "sj", "cn", "tw", "kr", "vn", "la", "kh", "th", "ph", "tl", "jo", "lb", "ae", "ke", "as", "gu", "mp", "pw", "fm", "mh",
    ];
    const BOTH: &[&str] = &["ar", "bo", "cl", "py", "uy", "jp", "kp", "au", "nz"];
    let any = |list: &[&str]| list.iter().any(|c| codes.contains(*c));
    (codes.contains("019") && !any(NOT_IN_AMERICAS)) || any(ELSEWHERE) || (no_overtaking && any(BOTH))
}

pub fn yellow_centre(ds: &DataSet, w: WayIdx) -> bool {
    match FORCED_CENTRE.load(Ordering::Relaxed) {
        1 => false,
        2 => true,
        _ if !mapache_io::osm_auth::on_earth(ds.server.as_deref()) => false,
        _ => {
            let no_overtaking = ["overtaking", "overtaking:forward", "overtaking:backward"].iter().any(|k| ds.tag(Prim::Way(w), k) == Some("no"));
            let nodes = &ds.way(w).nodes;
            nodes.get(nodes.len() / 2).is_some_and(|&n| {
                let c = ds.coord(n);
                yellow_centre_at(c.lat(), c.lon(), no_overtaking)
            })
        }
    }
}

pub fn left_hand(ds: &DataSet, w: WayIdx) -> bool {
    match ds.tag(Prim::Way(w), "driving_side") {
        Some("left") => true,
        Some("right") => false,
        _ if FORCED.load(Ordering::Relaxed) != 0 => FORCED.load(Ordering::Relaxed) == 2,
        _ if !mapache_io::osm_auth::on_earth(ds.server.as_deref()) => false,
        _ => {
            let nodes = &ds.way(w).nodes;
            nodes.get(nodes.len() / 2).is_some_and(|&n| {
                let c = ds.coord(n);
                left_hand_at(c.lat(), c.lon())
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_a_map_of_other_places_no_real_country_says() {
        use mapache_core::{LatLon, Meta};
        let fic = mapache_io::osm_auth::ServerInfo { on_earth: false, ..mapache_io::osm_auth::ServerInfo::new("fic-side", "Fictionland", "https://fic-side.example.org", "fic-side") };
        mapache_io::osm_auth::set_servers("test-side", vec![fic]);
        let road = |server: Option<&str>, tags: &[(&str, &str)]| {
            let mut ds = DataSet::new();
            ds.server = server.map(str::to_string);
            let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(51.5074, -0.1278));
            let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(51.5075, -0.1278));
            let t = ds.make_tags(tags.iter().copied());
            let w = ds.load_way(Meta { id: 3, version: 1, ..Default::default() }, t, vec![a, b]);
            left_hand(&ds, w)
        };
        assert!(road(Some("https://www.openstreetmap.org"), &[("highway", "primary")]));
        assert!(!road(Some("https://fic-side.example.org"), &[("highway", "primary")]));
        assert!(road(Some("https://fic-side.example.org"), &[("highway", "primary"), ("driving_side", "left")]));
        mapache_io::osm_auth::set_servers("test-side", Vec::new());
    }

    #[test]
    fn yellow_centre_lines_where_the_place_paints_them() {
        for (place, lat, lon) in [
            ("Mexico City", 19.43, -99.13),
            ("Toronto", 43.65, -79.38),
            ("Bogotá", 4.71, -74.07),
            ("Oslo", 59.91, 10.75),
            ("Seoul", 37.57, 126.98),
            ("Bangkok", 13.75, 100.50),
            ("Hanoi", 21.03, 105.85),
            ("Nairobi", -1.29, 36.82),
        ] {
            assert!(yellow_centre_at(lat, lon, false), "{place}");
        }
        for (place, lat, lon) in [
            ("Madrid", 40.42, -3.70),
            ("London", 51.51, -0.13),
            ("Sydney", -33.87, 151.21),
            ("Auckland", -36.85, 174.76),
            ("Tokyo", 35.68, 139.69),
            ("Buenos Aires", -34.60, -58.38),
            ("Santiago", -33.45, -70.67),
            ("Caracas", 10.49, -66.88),
            ("Kingston", 17.97, -76.79),
            ("Johannesburg", -26.20, 28.05),
            ("Jakarta", -6.21, 106.85),
            ("Kuala Lumpur", 3.139, 101.69),
            ("Riyadh", 24.71, 46.68),
            ("Tel Aviv", 32.08, 34.78),
        ] {
            assert!(!yellow_centre_at(lat, lon, false), "{place}");
        }
    }

    #[test]
    fn where_both_are_used_yellow_bars_overtaking() {
        use mapache_core::{LatLon, Meta};
        let yellow = |lat: f64, lon: f64, tags: &[(&str, &str)]| {
            let mut ds = DataSet::new();
            ds.server = Some("https://www.openstreetmap.org".into());
            let a = ds.load_node(Meta { id: 1, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat, lon));
            let b = ds.load_node(Meta { id: 2, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(lat + 0.0001, lon));
            let t = ds.make_tags(tags.iter().copied());
            let w = ds.load_way(Meta { id: 3, version: 1, ..Default::default() }, t, vec![a, b]);
            yellow_centre(&ds, w)
        };
        let (tokyo, buenos_aires, madrid) = ((35.68, 139.69), (-34.60, -58.38), (40.42, -3.70));
        for (lat, lon) in [tokyo, buenos_aires] {
            assert!(!yellow(lat, lon, &[("highway", "primary")]));
            assert!(yellow(lat, lon, &[("highway", "primary"), ("overtaking", "no")]));
            assert!(yellow(lat, lon, &[("highway", "primary"), ("overtaking:backward", "no")]));
            assert!(!yellow(lat, lon, &[("highway", "primary"), ("overtaking", "yes")]));
        }
        assert!(!yellow(madrid.0, madrid.1, &[("highway", "primary"), ("overtaking", "no")]), "white in Europe all the same");
    }
}
