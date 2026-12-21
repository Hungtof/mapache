use mapache_core::{DataSet, Prim, WayIdx};
use mapache_validator::{Fix, Issue, Severity};
use serde_json::json;

use crate::tags;

pub const CATALOG: &[(&str, &str)] = &[
    ("ln_turn_count", "Turn arrows for another number of lanes"),
    ("ln_bus_count", "Bus lanes said for another number of lanes"),
    ("ln_access_count", "Access said for another number of lanes"),
    ("ln_values_count", "Values by lane for another number of lanes"),
    ("ln_lanes_differ", "Lane tags that disagree on how many lanes there are"),
    ("ln_sum", "Lanes each way don't add up to lanes"),
    ("ln_turn_value", "Unknown turn arrow"),
    ("ln_oneway_directional", "Lanes said by direction on a one-way road"),
    ("ln_twoway_turns", "turn:lanes on a two-way road"),
    ("ln_kerbs_line", "Curbs of a crossing not in line with it"),
    ("ln_parking_old", "Parking tagged the old way (parking:lane)"),
    ("ln_parking_orientation", "Parking orientation without parking"),
];

fn issue(severity: Severity, code: &'static str, message: &str, detail: String, p: Prim, fix: Option<Fix>) -> Issue {
    mapache_validator::issue(severity, code, message, detail, vec![p], fix)
}

use crate::tags::count;

pub fn check(ds: &DataSet, p: Prim, out: &mut Vec<Issue>) {
    let Prim::Way(w) = p else { return };
    if !ds.is_live(p) || !crate::has_lanes(ds, w) {
        return;
    }
    let road = crate::is_road(ds, w);
    if road {
        check_parking(ds, w, out);
    }
    if ds.tag_pairs(p).any(|(k, _)| k.contains("lanes")) {
        if road {
            check_kerbs(ds, w, out);
        }
        check_lanes(ds, w, out);
    }
}

fn check_parking(ds: &DataSet, w: WayIdx, out: &mut Vec<Issue>) {
    let p = Prim::Way(w);
    let id = ds.osm_id(p).to_string();
    let old = tags::old_parking_keys(ds, p);
    if !old.is_empty() {
        let fix = Fix::new("Tag it as parking:*", "tool.lanes_set", json!({ "way": id, "key": "parking_tidy" }));
        out.push(issue(Severity::Warning, "ln_parking_old", "Parking tagged the old way (parking:lane)", old.join(", "), p, Some(fix)).on_key(&old[0]));
    }
    let park = tags::read_parking(ds, p);
    for (i, s) in ["left", "right"].iter().enumerate() {
        if park[i].orientation.is_some() && !park[i].parks() && old.is_empty() {
            out.push(issue(Severity::Warning, "ln_parking_orientation", "Parking orientation without parking", format!("parking:{s}"), p, None).on_key(&format!("parking:{s}:orientation")));
            break;
        }
    }
}

fn check_kerbs(ds: &DataSet, w: WayIdx, out: &mut Vec<Issue>) {
    let p = Prim::Way(w);
    let id = ds.osm_id(p).to_string();
    let off = crate::tools::kerbs_out_of_line(ds, w);
    if !off.is_empty() {
        let fix = Fix::new("Snap curbs to the road's edges", "tool.lanes_snap_kerbs", json!({ "way": id }));
        let detail = off.iter().map(|&n| ds.osm_id(Prim::Node(n)).to_string()).collect::<Vec<_>>().join(", ");
        out.push(mapache_validator::issue(Severity::Warning, "ln_kerbs_line", "Curbs of a crossing not in line with it", detail, vec![p], Some(fix)));
    }
}

fn check_lanes(ds: &DataSet, w: WayIdx, out: &mut Vec<Issue>) {
    let p = Prim::Way(w);
    let id = ds.osm_id(p).to_string();
    let oneway = if tags::contraflow(ds, w) { 0 } else { tags::oneway(ds, w) };

    let lanes = tags::read(ds, w);
    let dirs: &[(&str, &str, &str)] = if oneway != 0 { &[("", "lanes", if oneway > 0 { "forward" } else { "backward" })] } else { &[("forward", "lanes:forward", "forward"), ("backward", "lanes:backward", "backward")] };
    for (suffix, count_key, dir) in dirs {
        let lanes = lanes.dir(dir);
        let explained = lanes.iter().all(|l| !l.uncounted || l.no_cars);
        let n = count(ds, p, count_key);
        let mut agree: Vec<(String, usize)> = Vec::new();
        for (prefix, key) in tags::counting_keys(ds, p, suffix) {
            let k = tags::lanes_in(ds.tag(p, &key).unwrap_or(""));
            let Some(n) = n.filter(|&n| k != n && !(k > n && k == lanes.len() && explained)) else {
                agree.push((key, k));
                continue;
            };
            let (code, message) = match prefix.as_str() {
                "turn" => ("ln_turn_count", "Turn arrows for another number of lanes"),
                "bus" | "psv" => ("ln_bus_count", "Bus lanes said for another number of lanes"),
                q if tags::is_access(q) => ("ln_access_count", "Access said for another number of lanes"),
                _ => ("ln_values_count", "Values by lane for another number of lanes"),
            };
            out.push(issue(Severity::Warning, code, message, format!("{key} has {k}, {count_key}={n}"), p, None).on_key(&key));
        }
        if let Some((key, _)) = agree.iter().find(|(_, k)| *k != agree[0].1) {
            let detail = agree.iter().map(|(key, k)| format!("{key} has {k}")).collect::<Vec<_>>().join(", ");
            out.push(issue(Severity::Warning, "ln_lanes_differ", "Lane tags that disagree on how many lanes there are", detail, p, None).on_key(key));
        }
    }
    for (k, v) in ds.tag_pairs(p).filter(|(k, _)| k.starts_with("turn:lanes")) {
        if let Some(bad) = v.split(['|', ';']).map(str::trim).find(|t| !tags::known_turn(t)) {
            out.push(issue(Severity::Warning, "ln_turn_value", "Unknown turn arrow", format!("{k}: {bad}"), p, None).on_key(k));
        }
    }
    if oneway != 0 {
        let directional = ["lanes:forward", "lanes:backward", "turn:lanes:forward", "turn:lanes:backward"].into_iter().filter(|k| ds.tag(p, k).is_some()).collect::<Vec<_>>();
        if !directional.is_empty() {
            let changes = tags::write(ds, w, &lanes);
            let fix = directional.iter().all(|d| changes.iter().any(|(k, v)| k == d && v.is_none())).then(|| Fix::new("Use lanes and turn:lanes", "tool.lanes_set", json!({ "way": id, "key": "tidy" })));
            out.push(issue(Severity::Warning, "ln_oneway_directional", "Lanes said by direction on a one-way road", directional.join(", "), p, fix).on_key(directional[0]));
        }
        return;
    }
    if let (Some(total), Some(f), Some(b)) = (count(ds, p, "lanes"), count(ds, p, "lanes:forward"), count(ds, p, "lanes:backward")) {
        let both = count(ds, p, "lanes:both_ways").unwrap_or(0);
        if f + b + both != total {
            out.push(issue(Severity::Warning, "ln_sum", "Lanes each way don't add up to lanes", format!("{f} + {b} + {both} ≠ {total}"), p, None).on_key("lanes"));
        }
    }
    if ds.tag(p, "turn:lanes").is_some() {
        out.push(issue(Severity::Warning, "ln_twoway_turns", "turn:lanes on a two-way road", "say which way: turn:lanes:forward, turn:lanes:backward".into(), p, None).on_key("turn:lanes"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn codes(tags: &[(&str, &str)]) -> Vec<&'static str> {
        let (ds, w) = crate::test_road(tags);
        let mut out = Vec::new();
        check(&ds, Prim::Way(w), &mut out);
        out.iter().map(|i| i.code).collect()
    }

    #[test]
    fn lane_tags_checked() {
        assert!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("turn:lanes", "left|through")]).is_empty());
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("turn:lanes", "left|through")]), ["ln_turn_count"]);
        assert_eq!(codes(&[("highway", "primary"), ("lanes", "4"), ("lanes:forward", "2"), ("lanes:backward", "1")]), ["ln_sum"]);
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("bus:lanes", "yes|designated")]), ["ln_bus_count"]);
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("hgv:lanes", "|no")]), ["ln_access_count"]);
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("turn:lanes", "left|up")]), ["ln_turn_value"]);
        assert!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "4"), ("turn:lanes", "reverse;left|slide_left|slide_right;through|merge_to_left;none")]).is_empty());
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes:forward", "2")]), ["ln_oneway_directional"]);
        assert_eq!(codes(&[("highway", "primary"), ("lanes", "2"), ("turn:lanes", "left|right")]), ["ln_twoway_turns"]);
        assert_eq!(codes(&[("highway", "residential"), ("parking:lane:both", "parallel")]), ["ln_parking_old"]);
        assert_eq!(codes(&[("highway", "residential"), ("parking:both", "no"), ("parking:both:orientation", "parallel")]), ["ln_parking_orientation"]);
        let wiki = [("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("turn:lanes", "left|through|through|right"), ("vehicle:lanes", "yes|yes|no|yes"), ("bicycle:lanes", "yes|no|designated|yes")];
        assert!(codes(&wiki).is_empty());
        assert_eq!(codes(&wiki[..4]), ["ln_turn_count"]);
        assert_eq!(codes(&[("highway", "primary"), ("lanes", "3"), ("lanes:forward", "1"), ("turn:lanes:forward", "through|right"), ("vehicle:lanes:forward", "yes|no")]), [] as [&str; 0]);
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("change:lanes", "yes|no"), ("destination:lanes", "A|B|C"), ("construction:turn:lanes", "left|")]), ["ln_values_count"]);
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "3"), ("vehicle:lanes", "yes|no")]), ["ln_access_count"]);
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("turn:lanes", "left|"), ("maxspeed:lanes", "50|50|30")]), ["ln_lanes_differ"]);
        assert_eq!(codes(&[("highway", "primary"), ("oneway", "yes"), ("lanes", "2"), ("turn:lanes", "left|through"), ("vehicle:lanes", "yes|yes|no")]), ["ln_lanes_differ"]);
        assert!(codes(&[("highway", "cycleway"), ("lanes", "2"), ("oneway", "yes"), ("turn:lanes", "left|through"), ("parking:lane:both", "parallel")]).is_empty());
        assert_eq!(codes(&[("highway", "cycleway"), ("lanes", "2"), ("oneway", "yes"), ("turn:lanes", "left|through|right")]), ["ln_turn_count"]);
        assert_eq!(codes(&[("highway", "cycleway"), ("lanes", "3"), ("lanes:forward", "1"), ("lanes:backward", "1")]), ["ln_sum"]);
        assert!(codes(&[("highway", "footway"), ("lanes", "2"), ("turn:lanes", "x")]).is_empty());
    }
}
