use super::*;

pub(crate) const LANE_TILE_M: f64 = 200.0;
const TILE_REACH_M: f64 = 150.0;
const TILE_ROADS: usize = 8000;

pub(crate) fn way_box(ds: &DataSet, w: WayIdx) -> [f64; 4] {
    let mut r = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for &n in &ds.way(w).nodes {
        let e = ds.coord(n).project();
        r = [r[0].min(e.x), r[1].min(e.y), r[2].max(e.x), r[3].max(e.y)];
    }
    r
}

pub(crate) fn owner_tile(r: [f64; 4]) -> (i64, i64) {
    ((((r[0] + r[2]) / 2.0) / LANE_TILE_M).floor() as i64, (((r[1] + r[3]) / 2.0) / LANE_TILE_M).floor() as i64)
}

pub(crate) fn tile_area(t: (i64, i64)) -> [f64; 4] {
    [t.0 as f64 * LANE_TILE_M, t.1 as f64 * LANE_TILE_M, (t.0 + 1) as f64 * LANE_TILE_M, (t.1 + 1) as f64 * LANE_TILE_M]
}

pub(super) fn in_area(ds: &DataSet, n: NodeIdx, area: [f64; 4]) -> bool {
    let e = ds.coord(n).project();
    e.x >= area[0] && e.y >= area[1] && e.x < area[2] && e.y < area[3]
}

pub(crate) fn tile_roads(ds: &DataSet, t: (i64, i64), mut laned: impl FnMut(WayIdx) -> bool) -> (FxHashSet<WayIdx>, Vec<WayIdx>) {
    let near = |r: [f64; 4], m: f64| {
        let at = |x: f64, y: f64| LatLon::from_en(EastNorth::new(x, y));
        ds.ways_in(&BBox::around([at(r[0] - m, r[1] - m), at(r[2] + m, r[3] + m)]))
    };
    let area = tile_area(t);
    let reach = TILE_REACH_M * Frame::of_area(area).k;
    let own: FxHashSet<WayIdx> = near(area, 0.0).into_iter().filter(|&w| mapache_mod_lanes::is_drawn(ds, w) && owner_tile(way_box(ds, w)) == t).collect();
    let mut found: FxHashSet<WayIdx> = own.clone();
    found.extend(near(area, reach));
    for &w in &own {
        if !laned(w) {
            continue;
        }
        let mut run: Option<[f64; 4]> = None;
        let pts: Vec<P> = ds.way(w).nodes.iter().map(|&n| ds.coord(n).project()).map(|e| [e.x, e.y]).collect();
        for s in pts.windows(2) {
            let n = (norm(sub(s[1], s[0])) / LANE_TILE_M).ceil().max(1.0) as usize;
            for i in 0..n {
                let b = bbox(&[plane::along(s[0], s[1], i as f64 / n as f64), plane::along(s[0], s[1], (i + 1) as f64 / n as f64)]);
                let both = run.map_or(b, |r| [r[0].min(b[0]), r[1].min(b[1]), r[2].max(b[2]), r[3].max(b[3])]);
                if both[2] - both[0] <= LANE_TILE_M && both[3] - both[1] <= LANE_TILE_M {
                    run = Some(both);
                } else {
                    found.extend(run.into_iter().flat_map(|r| near(r, reach)));
                    run = Some(b);
                }
            }
        }
        found.extend(run.into_iter().flat_map(|r| near(r, reach)));
    }
    let mut from: FxHashSet<NodeIdx> = FxHashSet::default();
    for w in near(area, 0.0) {
        from.extend(ds.way(w).nodes.iter().copied().filter(|&n| in_area(ds, n, area)));
    }
    for a in from.iter().flat_map(|&n| mapache_mod_lanes::connectivity::setting_out(ds, n)) {
        let e = ds.coord(a.end).project();
        found.extend(near([e.x, e.y, e.x, e.y], reach));
    }
    let mut ways: Vec<WayIdx> = found.into_iter().filter(|&w| mapache_mod_lanes::is_drawn(ds, w)).collect();
    if ways.len() > TILE_ROADS {
        ways.sort_unstable_by_key(|w| (!own.contains(w), *w));
        ways.truncate(TILE_ROADS.max(own.len()));
    }
    ways.sort_unstable();
    (own, ways)
}

pub(crate) fn tile_content(ds: &DataSet, ways: &[WayIdx], fade: impl Fn(WayIdx) -> Option<f32>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = rustc_hash::FxHasher::default();
    let tags = |p: Prim, h: &mut rustc_hash::FxHasher| {
        for pair in ds.tag_pairs(p) {
            pair.hash(h);
        }
        0xffu8.hash(h);
    };
    let place = |n: NodeIdx, h: &mut rustc_hash::FxHasher| {
        let c = ds.coord(n);
        (n.0, c.lat().to_bits(), c.lon().to_bits()).hash(h);
    };
    ds.server.hash(&mut h);
    let roads: FxHashSet<WayIdx> = ways.iter().copied().collect();
    let (mut nodes, mut relations) = (FxHashSet::default(), FxHashSet::default());
    for &w in ways {
        (w.0, fade(w).map(f32::to_bits)).hash(&mut h);
        tags(Prim::Way(w), &mut h);
        for &n in &ds.way(w).nodes {
            place(n, &mut h);
            if nodes.insert(n) {
                tags(Prim::Node(n), &mut h);
                for o in ds.parent_ways(n).into_iter().filter(|o| !roads.contains(o)) {
                    o.0.hash(&mut h);
                    tags(Prim::Way(o), &mut h);
                    let on = &ds.way(o).nodes;
                    for i in (0..on.len()).filter(|&i| on[i] == n) {
                        place(on[i.saturating_sub(1)], &mut h);
                        place(on[(i + 1).min(on.len() - 1)], &mut h);
                    }
                }
            }
        }
        for &r in ds.relations_of(Prim::Way(w)) {
            if ds.is_live(Prim::Relation(r)) && mapache_mod_lanes::connectivity::is_connectivity(ds, r) && relations.insert(r) {
                r.0.hash(&mut h);
                tags(Prim::Relation(r), &mut h);
                for x in &ds.relation(r).members {
                    (x.prim, ds.str(x.role)).hash(&mut h);
                    if let Prim::Way(v) = x.prim {
                        ds.is_live(x.prim).hash(&mut h);
                        for n in [ds.way(v).nodes.first(), ds.way(v).nodes.last()].into_iter().flatten() {
                            place(*n, &mut h);
                        }
                    }
                }
            }
        }
    }
    h.finish()
}
