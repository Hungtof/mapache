use crate::dataset::{DataSet, NodeIdx, Prim};
use crate::geo::LatLon;

pub fn metres(v: &str) -> Option<f64> {
    let t = v.trim();
    if let Some((ft, inches)) = t.split_once('\'') {
        let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        let inches = match inches {
            "" => 0.0,
            i => i.strip_suffix("\"").filter(|i| digits(i)).and_then(|i| i.parse::<f64>().ok()).filter(|i| *i < 12.0)?,
        };
        let ft = Some(ft).filter(|f| digits(f)).and_then(|f| f.parse::<f64>().ok())?;
        return Some((ft * 12.0 + inches) * 0.0254).filter(|x| x.is_finite());
    }
    let t = t.strip_suffix('m').map(str::trim_end).unwrap_or(t);
    t.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0)
}

pub fn metres_any_unit(v: &str) -> Option<f64> {
    let s: String = v.chars().filter(|c| *c != ' ').map(|c| if c == ',' { '.' } else { c }).collect();
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s.as_str()),
    };
    let number = |t: &str| -> Option<(f64, usize)> {
        let end = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
        let n = &t[..end];
        let ok = n.split('.').count() <= 2 && n.split('.').all(|d| !d.is_empty());
        ok.then(|| n.parse().ok().map(|x| (x, end))).flatten()
    };
    let (a, i) = number(s)?;
    let rest = &s[i..];
    let m = match rest.strip_prefix("ft").or_else(|| rest.strip_prefix('\'')).filter(|r| !r.is_empty()) {
        Some(r) => {
            let (b, j) = number(r)?;
            if !matches!(&r[j..], "" | "in" | "\"") {
                return None;
            }
            a * 0.3048 + b * 0.0254
        }
        None => {
            a * match rest {
                "" | "m" => 1.0,
                "cm" => 0.01,
                "mm" => 0.001,
                "km" => 1000.0,
                "mi" => 1609.344,
                "nmi" => 1852.0,
                "ft" | "'" => 0.3048,
                "in" | "\"" => 0.0254,
                _ => return None,
            }
        }
    };
    Some(if neg { -m } else { m })
}

pub fn format_length(m: f64) -> String {
    if m >= 1000.0 { format!("{:.2} km", m / 1000.0) } else { format!("{m:.1} m") }
}

pub fn format_area(m2: f64) -> String {
    if m2 >= 1_000_000.0 {
        format!("{:.2} km²", m2 / 1_000_000.0)
    } else if m2 >= 10_000.0 {
        format!("{:.2} ha", m2 / 10_000.0)
    } else {
        format!("{m2:.0} m²")
    }
}

pub fn format_box(b: &crate::BBox) -> String {
    let (w, h) = crate::geodesy::bbox_size(b);
    format!("{:.2} × {:.2} km", w / 1000.0, h / 1000.0)
}

pub fn distance(a: LatLon, b: LatLon) -> f64 {
    crate::geodesy::distance(a, b)
}

pub fn path_length(ds: &DataSet, nodes: &[NodeIdx]) -> f64 {
    path_length_partial(ds, nodes).0
}

pub fn path_length_partial(ds: &DataSet, nodes: &[NodeIdx]) -> (f64, bool) {
    let mut partial = false;
    let mut m = 0.0;
    for s in nodes.windows(2) {
        if ds.is_placed(s[0]) && ds.is_placed(s[1]) {
            m += distance(ds.coord(s[0]), ds.coord(s[1]));
        } else {
            partial = true;
        }
    }
    (m, partial)
}

pub fn ring_area(ds: &DataSet, ring: &[NodeIdx]) -> f64 {
    crate::geodesy::ring_area(&ds.placed(ring))
}

fn ring_measure(ds: &DataSet, ring: &[NodeIdx]) -> (f64, f64) {
    let open = &ring[..ring.len().saturating_sub(1)];
    if open.len() >= 3 && open.iter().all(|&n| ds.is_placed(n)) {
        crate::geodesy::ring_perimeter_area(open.iter().map(|&n| ds.coord(n)))
    } else {
        (path_length(ds, ring), ring_area(ds, open))
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct Measure {
    pub length: f64,
    pub perimeter: f64,
    pub area: f64,
}

pub fn measure(ds: &DataSet, prims: &[Prim]) -> Measure {
    const ALONE: usize = 4096;
    let parts = std::thread::available_parallelism().map_or(1, |n| n.get());
    if prims.len() < ALONE || parts < 2 {
        return measure_part(ds, prims);
    }
    let size = prims.len().div_ceil(parts);
    std::thread::scope(|s| {
        let handles: Vec<_> = prims.chunks(size).map(|c| s.spawn(move || measure_part(ds, c))).collect();
        handles.into_iter().map(|h| h.join().unwrap_or_default()).fold(Measure::default(), |a, b| Measure { length: a.length + b.length, perimeter: a.perimeter + b.perimeter, area: a.area + b.area })
    })
}

fn measure_part(ds: &DataSet, prims: &[Prim]) -> Measure {
    let mut m = Measure::default();
    for &p in prims {
        if !ds.is_live(p) {
            continue;
        }
        match p {
            Prim::Way(w) => {
                let nodes = &ds.way(w).nodes;
                if ds.way(w).is_ring() {
                    let (perimeter, area) = ring_measure(ds, nodes);
                    m.perimeter += perimeter;
                    m.area += area;
                } else {
                    m.length += path_length(ds, nodes);
                }
            }
            Prim::Relation(r) if crate::multipolygon::is_multipolygon(ds, r) => {
                let rings = crate::multipolygon::rings(ds, r);
                for o in &rings.outer {
                    let (perimeter, area) = ring_measure(ds, o);
                    m.perimeter += perimeter;
                    m.area += area;
                }
                for i in &rings.inner {
                    let (perimeter, area) = ring_measure(ds, i);
                    m.perimeter += perimeter;
                    m.area -= area;
                }
            }
            Prim::Relation(r) => {
                let route = matches!(ds.tag(p, "type"), Some("route" | "superroute"));
                for mm in &ds.relation(r).members {
                    if let Prim::Way(w) = mm.prim
                        && ds.is_live(mm.prim)
                        && !(route && crate::route_roles::place(ds.str(mm.role)))
                    {
                        m.length += path_length(ds, &ds.way(w).nodes);
                    }
                }
            }
            Prim::Node(_) => {}
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Meta, Tags};

    #[test]
    fn lengths_in_any_unit() {
        let near = |v: &str, m: f64| metres_any_unit(v).is_some_and(|x| (x - m).abs() < 1e-9);
        assert!(near("12", 12.0) && near("12 m", 12.0) && near("2,5", 2.5) && near("-3m", -3.0));
        assert!(near("224.22 ft", 68.342256) && near("00.00000 ft", 0.0) && near("1.5 km", 1500.0));
        assert!(near("3 mi", 4828.032) && near("2 nmi", 3704.0) && near("30 cm", 0.3) && near("5mm", 0.005));
        assert!(near("12'6\"", 3.81) && near("12ft6in", 3.81) && near("10'", 3.048) && near("8\"", 0.2032));
        for bad in ["", "abc", "12 meters", "1.", ".5", "1.2.3", "12'x", "12 m 3"] {
            assert_eq!(metres_any_unit(bad), None, "{bad}");
        }
    }

    #[test]
    fn nodes_not_downloaded_do_not_count() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let c: Vec<_> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001), (0.001, 0.0)].iter().enumerate().map(|(i, &(a, b))| ds.load_node(m(i as i64 + 1), Tags::default(), LatLon::from_degrees(a + 50.0, b + 10.0))).collect();
        let gone = ds.load_node_ref(99);
        let sq = ds.load_way(m(10), Tags::default(), vec![c[0], c[1], gone, c[2], c[3], c[0]]);
        let line = ds.load_way(m(11), Tags::default(), vec![c[0], c[1], gone]);
        ds.finish_load();
        let s = measure(&ds, &[Prim::Way(sq)]);
        assert!(s.area > 7_000.0 && s.area < 9_000.0, "{s:?}");
        assert!(s.perimeter < 300.0, "{s:?}");
        let l = measure(&ds, &[Prim::Way(line)]);
        assert!((l.length - 71.5).abs() < 1.0, "{l:?}");
        let b = ds.bbox_of(&[Prim::Way(sq)]);
        assert!(b.min.lat() > 49.0 && b.min.lon() > 9.0, "{b:?}");
    }

    #[test]
    fn lengths_and_areas_on_the_ground() {
        let d = distance(LatLon::from_degrees(0.0, 0.0), LatLon::from_degrees(1.0, 0.0));
        assert!((d - 110_574.389).abs() < 0.01, "{d}");
        let mut ds = DataSet::new();
        let m = |id| Meta { id, version: 1, ..Default::default() };
        let c: Vec<_> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001), (0.001, 0.0)].iter().enumerate().map(|(i, &(a, b))| ds.load_node(m(i as i64 + 1), Tags::default(), LatLon::from_degrees(a, b))).collect();
        let sq = ds.load_way(m(10), Tags::default(), vec![c[0], c[1], c[2], c[3], c[0]]);
        let line = ds.load_way(m(11), Tags::default(), vec![c[0], c[1]]);
        ds.finish_load();
        let s = measure(&ds, &[Prim::Way(sq)]);
        assert!((s.area - 110.574 * 111.319).abs() < 1.0 && (s.perimeter - 443.787).abs() < 0.01, "{s:?}");
        let ring = &ds.way(sq).nodes;
        let (p, a) = ring_measure(&ds, ring);
        assert!((p - path_length(&ds, ring)).abs() < 1e-6 && (a - ring_area(&ds, &ring[..4])).abs() < 1e-6, "{p} {a}");
        let l = measure(&ds, &[Prim::Way(line), Prim::Way(sq)]);
        assert!((l.length - 111.319).abs() < 0.001 && l.area > 0.0, "{l:?}");
        let many: Vec<Prim> = [Prim::Way(line), Prim::Way(sq)].repeat(5000);
        let (all, one) = (measure(&ds, &many), measure_part(&ds, &many));
        let near = |a: f64, b: f64| (a - b).abs() <= b.abs() * 1e-9;
        assert!(near(all.length, one.length) && near(all.perimeter, one.perimeter) && near(all.area, one.area), "{all:?} {one:?}");
        assert!(near(all.length, 5000.0 * l.length), "{all:?}");
    }

    #[test]
    fn a_routes_length_is_its_lines() {
        let mut b = crate::testkit::Builder::new();
        let p: Vec<_> = (0..4).map(|i| b.point(0.0, f64::from(i) * 0.001)).collect();
        let line = Prim::Way(b.way(&[p[0], p[1]], &[]));
        let beside = Prim::Way(b.way(&[p[2], p[3]], &[]));
        let members = [(line, ""), (beside, "platform"), (beside, "parking")];
        let route = b.rel(&members, &[("type", "route")]);
        let top = b.rel(&members, &[("type", "superroute")]);
        let other = b.rel(&members, &[("type", "site")]);
        let ds = b.done();
        let one = measure(&ds, &[line]).length;
        for r in [route, top] {
            assert!((measure(&ds, &[Prim::Relation(r)]).length - one).abs() < 1e-6);
        }
        assert!((measure(&ds, &[Prim::Relation(other)]).length - 3.0 * one).abs() < 1e-3);
    }
}
