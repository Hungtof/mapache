use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

use mapache_core::geodesy::Flat;
use mapache_core::{DataSet, Prim, multipolygon};
use serde::Deserialize;

use crate::{Field, FieldKind};

#[derive(Deserialize)]
struct Format {
    #[serde(default, rename = "countryCodes")]
    countries: Vec<String>,
    format: Vec<Vec<String>>,
    #[serde(default)]
    widths: BTreeMap<String, f32>,
}

const ID_FORMATS: &str = include_str!("../data/id-editor/address_formats.json");

const OWN_FORMATS: &str = r#"[
  {"countryCodes": ["cz", "sk"], "format": [["street", "housenumber"], ["conscriptionnumber", "streetnumber"], ["place"], ["postcode", "city"]]}
]"#;

const ANYWHERE: &[&str] = &["street", "housenumber", "unit", "place", "postcode", "city"];

const ORDER: &[&str] = &[
    "housename", "housenumber", "conscriptionnumber", "streetnumber", "provisionalnumber", "block_number", "unit", "floor", "door", "flats", "street", "place", "hamlet", "neighbourhood", "quarter", "suburb", "town", "city",
    "postcode", "subdistrict", "district", "county", "province", "state", "country",
];

const NOT_PARTS: &[&str] = &["interpolation", "inclusion"];

#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub part: String,
    pub either: bool,
    pub width: f32,
}

fn formats() -> &'static [Format] {
    static F: OnceLock<Vec<Format>> = OnceLock::new();
    F.get_or_init(|| {
        let mut all: Vec<Format> = serde_json::from_str(OWN_FORMATS).expect("own address formats");
        all.extend(serde_json::from_str::<Vec<Format>>(ID_FORMATS).expect("iD's address formats"));
        all
    })
}

fn width(f: &Format, part: &str) -> f32 {
    f.widths.get(part).copied().unwrap_or(match part {
        "housenumber" | "unit" | "floor" => 0.2,
        "city" => 0.67,
        "state" => 0.25,
        "postcode" => 0.33,
        _ => 0.5,
    })
}

impl Field {
    pub fn address_prefix(&self) -> Option<&str> {
        self.keys.first().filter(|_| self.kind == FieldKind::Address)?.rsplit_once(':').map(|(p, _)| p)
    }

    pub fn address_part<'a>(&self, key: &'a str) -> Option<&'a str> {
        let part = key.strip_prefix(self.address_prefix()?)?.strip_prefix(':')?;
        (!part.is_empty() && !part.contains(':') && !NOT_PARTS.contains(&part)).then_some(part)
    }

    pub fn address_rows<'a>(&self, countries: &[String], present: impl Iterator<Item = &'a str>) -> Vec<Vec<Cell>> {
        let mut has: Vec<&str> = present.filter_map(|k| self.address_part(k)).collect();
        let takes = |p: &str| {
            let p = if p == "streetnumber" { "conscriptionnumber" } else { p };
            self.keys.iter().any(|k| self.address_part(k) == Some(p))
        };
        let cell = |part: &str, either: bool, width: f32| Cell { part: part.to_string(), either, width };

        let mut rows: Vec<Vec<Cell>> = Vec::new();
        if countries.is_empty() {
            rows.extend(ANYWHERE.iter().filter(|p| takes(p)).map(|p| vec![cell(p, false, 1.0)]));
        } else {
            let of = |c: &String| formats().iter().find(|f| f.countries.iter().any(|x| x.eq_ignore_ascii_case(c)));
            let f = countries.iter().find_map(of).or_else(|| formats().iter().find(|f| f.countries.is_empty())).expect("a format for anywhere else");
            for row in &f.format {
                let mut cells = Vec::new();
                for p in row {
                    match &p.split('+').filter(|p| takes(p)).collect::<Vec<_>>()[..] {
                        [] => {}
                        [p] => cells.push(cell(p, false, width(f, p))),
                        [first, rest @ ..] => {
                            let with: Vec<&str> = std::iter::once(first).chain(rest).copied().filter(|p| has.contains(p)).collect();
                            cells.push(cell(with.first().unwrap_or(first), with.len() < 2, width(f, first)));
                        }
                    }
                }
                if !cells.is_empty() {
                    rows.push(cells);
                }
            }
        }

        has.retain(|p| !rows.iter().flatten().any(|c| c.part == *p));
        has.sort_by_key(|p| (ORDER.iter().position(|o| o == p).unwrap_or(usize::MAX), *p));
        has.dedup();
        rows.extend(has.chunks(2).map(|two| two.iter().map(|p| cell(p, false, 1.0)).collect()));

        for row in &mut rows {
            let all: f32 = row.iter().map(|c| c.width).sum();
            row.iter_mut().for_each(|c| c.width /= all);
        }
        rows
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Near {
    pub part: &'static str,
    pub value: String,
    pub same_street: bool,
    pub metres: f64,
}

const STREETS_M: f64 = 200.0;
const AROUND_M: f64 = 1000.0;
const WIDEST_M: f64 = 2000.0;

const PLACES: &[&str] = &["town", "village", "hamlet", "isolated_dwelling", "farm", "allotments", "suburb", "quarter", "neighbourhood", "city_block", "island", "islet", "locality"];
const CITIES: &[&str] = &["city", "town", "village"];

const SAYING: &[&str] = &["name", "addr:street", "addr:place", "addr:city", "addr:postcode", "postal_code"];

pub fn near(ds: &DataSet, sel: &[Prim], street: Option<&str>) -> Vec<Near> {
    let b = ds.bbox_of(sel);
    if b.is_empty() {
        return Vec::new();
    }
    let (w, h) = mapache_core::geodesy::bbox_size(&b);
    let (at, half) = (b.center(), w.hypot(h) / 2.0);
    if half > WIDEST_M {
        return Vec::new();
    }
    let flat = Flat::new(at);
    let xy = |n| flat.to_xy(ds.coord(n));
    let mut found: HashMap<(&'static str, &str), Near> = HashMap::new();
    let mut add = |part: &'static str, value, same_street: bool, metres: f64| {
        let value = str::trim(value);
        if value.is_empty() || metres > half + if part == "street" { STREETS_M } else { AROUND_M } {
            return;
        }
        let n = found.entry((part, value)).or_insert_with(|| Near { part, value: value.to_string(), same_street, metres });
        if (!same_street, metres) < (!n.same_street, n.metres) {
            (n.same_street, n.metres) = (same_street, metres);
        }
    };
    let mut says = |p: Prim, metres: f64| {
        let tag = |k: &str| ds.tag(p, k);
        let place = tag("place");
        let is_street = matches!(p, Prim::Way(_)) && tag("highway").is_some_and(|h| mapache_core::highway::is_way_value(h) && !matches!(h, "services" | "rest_area"));
        if let Some(name) = tag("name") {
            if is_street || place == Some("square") {
                add("street", name, false, metres);
            } else if place.is_some_and(|k| PLACES.contains(&k)) {
                add("place", name, false, metres);
            }
            if place.is_some_and(|k| CITIES.contains(&k)) || (metres == 0.0 && tag("boundary") == Some("administrative") && tag("admin_level") == Some("8")) {
                add("city", name, false, metres);
            }
        }
        if let Some(code) = tag("postal_code").filter(|c| !c.contains(';'))
            && (is_street || (metres == 0.0 && (tag("boundary").is_some() || place.is_some())))
        {
            add("postcode", code, is_street && street.is_some() && tag("name") == street, metres);
        }
        if !sel.contains(&p) {
            let (on, in_place) = (tag("addr:street"), tag("addr:place"));
            let same = street.is_some() && (on == street || in_place == street);
            if metres <= half + STREETS_M {
                on.into_iter().for_each(|v| add("street", v, false, metres));
                in_place.into_iter().for_each(|v| add("place", v, false, metres));
            }
            tag("addr:city").into_iter().for_each(|v| add("city", v, same, metres));
            tag("addr:postcode").into_iter().for_each(|v| add("postcode", v, same, metres));
        }
    };

    let around = Flat::bbox_around(at, half + AROUND_M);
    for n in ds.points_in(&around) {
        let [x, y] = xy(n);
        says(Prim::Node(n), x.hypot(y));
    }
    for w in ds.ways_in(&around) {
        let p = Prim::Way(w);
        if !SAYING.iter().any(|k| ds.tag(p, k).is_some()) {
            continue;
        }
        let edge = ds.way(w).nodes.windows(2).filter(|s| s.iter().all(|&n| ds.is_placed(n))).map(|s| {
            let (_, q) = mapache_core::plane::closest_on_segment([0.0; 2], xy(s[0]), xy(s[1]));
            q[0].hypot(q[1])
        });
        let metres = if multipolygon::area_contains(ds, p, at) { 0.0 } else { edge.fold(f64::INFINITY, f64::min) };
        says(p, metres);
    }
    for r in ds.relation_indices() {
        let p = Prim::Relation(r);
        let area = ds.tag(p, "place").is_some() || matches!(ds.tag(p, "boundary"), Some("administrative" | "postal_code"));
        if ds.is_live(p) && area && SAYING.iter().any(|k| ds.tag(p, k).is_some()) && multipolygon::area_contains(ds, p, at) {
            says(p, 0.0);
        }
    }
    let mut out: Vec<Near> = found.into_values().collect();
    out.sort_by(|a, b| a.same_street.cmp(&b.same_street).reverse().then(a.metres.total_cmp(&b.metres)).then_with(|| (&a.value, a.part).cmp(&(&b.value, b.part))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PresetIndex;

    fn field(id: &str) -> Field {
        PresetIndex::builtin().packs().find_map(|(p, _)| p.fields.get(id).cloned()).unwrap_or_else(|| panic!("{id}"))
    }

    fn rows(f: &Field, countries: &[&str], present: &[&str]) -> String {
        let countries: Vec<String> = countries.iter().map(|c| c.to_string()).collect();
        let rows = f.address_rows(&countries, present.iter().copied());
        for r in &rows {
            assert!((r.iter().map(|c| c.width).sum::<f32>() - 1.0).abs() < 1e-5, "{r:?}");
        }
        rows.iter().map(|r| r.iter().map(|c| format!("{}{}", c.part, if c.either { "*" } else { "" })).collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" / ")
    }

    #[test]
    fn rows_as_written_where_the_object_is() {
        let f = field("address");
        assert_eq!(rows(&f, &["ES"], &[]), "street* housenumber unit / postcode city");
        assert_eq!(rows(&f, &["US"], &[]), "housenumber street unit / city state postcode");
        assert_eq!(rows(&f, &["JP"], &[]), "postcode province county / city suburb / quarter neighbourhood / block_number housenumber");
        assert_eq!(rows(&f, &["GP", "FR"], &[]), rows(&f, &["FR"], &[]));
        assert_eq!(rows(&f, &["KE"], &[]), "housenumber street* / city postcode");
        assert_eq!(rows(&f, &[], &[]), "street / housenumber / unit / place / postcode / city");
        for c in ["CZ", "SK"] {
            assert_eq!(rows(&f, &[c], &[]), "street housenumber / conscriptionnumber streetnumber / place / postcode city");
        }
    }

    #[test]
    fn every_format_is_of_known_parts() {
        for f in formats() {
            for p in f.format.iter().flatten().flat_map(|p| p.split('+')) {
                assert!(ORDER.contains(&p), "{p} in {:?}", f.countries);
            }
        }
    }

    #[test]
    fn a_part_it_has_is_never_left_out() {
        let f = field("address");
        assert_eq!(rows(&f, &["DE"], &["addr:country", "addr:suburb", "addr:street", "name"]), "street* housenumber / postcode city / suburb country");
        assert_eq!(rows(&f, &["CZ"], &["addr:zzz", "addr:provisionalnumber", "addr:interpolation", "addr:street:name"]), "street housenumber / conscriptionnumber streetnumber / place / postcode city / provisionalnumber zzz");
        for c in formats().iter().flat_map(|f| &f.countries) {
            let cells = f.address_rows(std::slice::from_ref(c), f.keys.iter().map(String::as_str));
            for k in &f.keys {
                assert_eq!(cells.iter().flatten().filter(|x| Some(x.part.as_str()) == f.address_part(k)).count(), 1, "{k} in {c}");
            }
        }
        assert!(f.in_use(["addr:provisionalnumber"].into_iter()) && !f.in_use(["addr:interpolation"].into_iter()));
    }

    #[test]
    fn street_or_place_is_the_one_it_has() {
        let f = field("address");
        assert_eq!(rows(&f, &["ES"], &["addr:place"]), "place* housenumber unit / postcode city");
        assert_eq!(rows(&f, &["ES"], &["addr:place", "addr:street"]), "street housenumber unit / postcode city / place");
        assert_eq!(rows(&f, &["US"], &["addr:place"]), "housenumber street unit / city state postcode / place");
    }

    #[test]
    fn other_addresses_have_their_own_keys() {
        let post = field("post");
        assert_eq!(post.address_prefix(), Some("post"));
        assert_eq!(rows(&post, &["ES"], &["addr:city", "post:suburb"]), "street* housenumber unit / postcode city / suburb");
        let stone = field("memorial/addr_subtags");
        assert_eq!(stone.address_prefix(), Some("memorial:addr"));
        assert_eq!(rows(&stone, &["DE"], &["memorial:addr:street"]), "street* housenumber / postcode city");
        assert_eq!(rows(&stone, &["CZ"], &[]), "street housenumber / place / postcode city");
    }

    #[test]
    fn streets_and_places_around_the_nearest_first() {
        let mut b = mapache_core::testkit::Builder::new();
        let mut street = |lat: f64, tags: &[(&str, &str)]| {
            let (p, q) = (b.point(lat, -0.01), b.point(lat, 0.01));
            b.way(&[p, q], tags);
        };
        street(0.001, &[("highway", "residential"), ("name", "Far Street")]);
        street(0.0005, &[("highway", "residential"), ("name", "Near Street")]);
        street(0.0015, &[("highway", "residential"), ("name", "Near Street")]);
        street(0.004, &[("highway", "residential"), ("name", "Too Far Street")]);
        street(0.0002, &[("highway", "proposed"), ("name", "Not Yet Street")]);
        street(0.0002, &[("waterway", "stream"), ("name", "A Stream")]);
        street(0.0002, &[("highway", "service")]);
        let mut square = Vec::new();
        for (lat, lon) in [(-0.0005, -0.0005), (-0.0005, 0.0005), (0.0001, 0.0005), (0.0001, -0.0005)] {
            square.push(b.point(lat, lon));
        }
        square.push(square[0]);
        b.way(&square, &[("place", "square"), ("name", "The Square")]);
        b.node(0.005, 0.0, &[("place", "hamlet"), ("name", "The Hamlet")]);
        b.node(0.02, 0.0, &[("place", "hamlet"), ("name", "Another Hamlet")]);
        b.node(0.005, 0.0, &[("place", "city"), ("name", "The City")]);
        let c: Vec<_> = [(-0.1, -0.1), (-0.1, 0.1), (0.1, 0.1), (0.1, -0.1)].iter().map(|&(lat, lon)| b.point(lat, lon)).collect();
        let (w1, w2) = (b.way(&[c[0], c[1], c[2]], &[]), b.way(&[c[2], c[3], c[0]], &[]));
        b.rel(&[(Prim::Way(w1), "outer"), (Prim::Way(w2), "outer")], &[("type", "multipolygon"), ("place", "island"), ("name", "The Island")]);
        b.node(0.0, 0.0003, &[("addr:street", "Neighbour Street")]);
        b.node(0.0, 0.0004, &[("addr:place", "The Square")]);
        let house = Prim::Node(b.node(0.0, 0.0, &[("addr:street", "Own Street")]));
        let ds = b.done();

        let found: Vec<(String, bool, i64)> = near(&ds, &[house], None).into_iter().filter(|n| matches!(n.part, "street" | "place")).map(|n| (n.value, n.part == "place", n.metres.round() as i64)).collect();
        let found: Vec<(&str, bool, i64)> = found.iter().map(|(n, p, m)| (n.as_str(), *p, *m)).collect();
        assert_eq!(
            found,
            [("The Island", true, 0), ("The Square", false, 0), ("Neighbour Street", false, 33), ("The Square", true, 45), ("Near Street", false, 55), ("Far Street", false, 111), ("The Hamlet", true, 553)]
        );
        assert!(near(&ds, &[], None).is_empty());
    }

    #[test]
    fn cities_and_postcodes_of_the_same_street_then_the_nearest() {
        let mut b = mapache_core::testkit::Builder::new();
        b.node(0.0005, 0.0, &[("addr:street", "Other Street"), ("addr:postcode", "2"), ("addr:city", "Town")]);
        b.node(0.002, 0.0, &[("addr:street", "Its Street"), ("addr:postcode", "1")]);
        b.node(0.0001, 0.0, &[("addr:postcode", "1")]);
        b.node(0.0002, 0.0, &[("amenity", "post_office"), ("postal_code", "9")]);
        let (p, q) = (b.point(0.003, -0.001), b.point(0.003, 0.001));
        b.way(&[p, q], &[("highway", "residential"), ("name", "A Street"), ("postal_code", "3")]);
        b.way(&[p, q], &[("highway", "residential"), ("name", "A Border"), ("postal_code", "4;5")]);
        let c: Vec<_> = [(-0.1, -0.1), (-0.1, 0.1), (0.1, 0.1), (0.1, -0.1)].iter().map(|&(lat, lon)| b.point(lat, lon)).collect();
        let edge = Prim::Way(b.way(&[c[0], c[1], c[2], c[3], c[0]], &[]));
        b.rel(&[(edge, "outer")], &[("type", "boundary"), ("boundary", "postal_code"), ("postal_code", "6")]);
        b.rel(&[(edge, "outer")], &[("type", "boundary"), ("boundary", "administrative"), ("admin_level", "8"), ("name", "The Municipality")]);
        b.rel(&[(edge, "outer")], &[("type", "boundary"), ("boundary", "administrative"), ("admin_level", "4"), ("name", "The Region")]);
        let house = Prim::Node(b.node(0.0, 0.0, &[("addr:street", "Its Street"), ("addr:postcode", "8")]));
        let ds = b.done();
        let of = |part: &str, street| near(&ds, &[house], street).into_iter().filter(|n| n.part == part).map(|n| format!("{}{} {:.0}", n.value, if n.same_street { "*" } else { "" }, n.metres)).collect::<Vec<_>>();
        assert_eq!(of("postcode", Some("Its Street")), ["1* 221", "6 0", "2 55", "3 332"]);
        assert_eq!(of("postcode", None), ["6 0", "1 11", "2 55", "3 332"]);
        assert_eq!(of("city", None), ["The Municipality 0", "Town 55"]);
    }

    #[test]
    fn around_what_it_is_in_and_not_around_all_the_map() {
        let mut b = mapache_core::testkit::Builder::new();
        let mut area = |size: f64, tags: &[(&str, &str)]| {
            let mut ring: Vec<_> = [(-size, -size), (-size, size), (size, size), (size, -size)].iter().map(|&(lat, lon)| b.point(lat, lon)).collect();
            ring.push(ring[0]);
            b.way(&ring, tags);
        };
        area(0.0005, &[("building", "yes"), ("addr:street", "Its Street")]);
        area(0.001, &[("highway", "pedestrian"), ("area", "yes"), ("name", "The Square")]);
        let (p, q) = (b.point(0.0001, -0.0004), b.point(0.0001, 0.0004));
        b.way(&[p, q], &[("highway", "corridor"), ("name", "Not a Street")]);
        b.way(&[p, q], &[("highway", "footway"), ("name", "A Passage")]);
        let shop = Prim::Node(b.node(0.0, 0.0, &[("shop", "yes")]));
        let far = Prim::Node(b.node(0.5, 0.0, &[("shop", "yes")]));
        let ds = b.done();
        let names = |sel: &[Prim]| near(&ds, sel, None).into_iter().map(|n| (n.value, n.metres.round() as i64)).collect::<Vec<_>>();
        assert_eq!(names(&[shop]), [("Its Street".to_string(), 0), ("The Square".to_string(), 0), ("A Passage".to_string(), 11)]);
        assert!(names(&[shop, far]).is_empty());
    }
}
