use super::*;
use crate::map::CrossingPaint;

struct Zebra {
    at: f64,
    paint: CrossingPaint,
    dir: Option<P>,
    width: f64,
}

type Sign = (f64, i8, bool);

struct RoadPaint<'a> {
    ds: &'a DataSet,
    input: &'a Input<'a>,
    road: &'a Road<'a>,
    l: &'a Lanes,
    lane_m: f64,
    fade: f32,
    strips: &'a [Strip],
    edges: &'a [f64],
    x_left: f64,
    x_right: f64,
    cw_left: f64,
    cw_right: f64,
    max_half: f64,
    sh: f64,
    level: i32,
    known: bool,
    white: [u8; 4],
    yellow: [u8; 4],
    centre_col: [u8; 4],
    through_at: &'a FxHashMap<NodeIdx, Vec<WayIdx>>,
    openings: &'a [(f64, f64, usize)],
    facing: &'a [Vec<(f64, f64)>; 2],
    end_flares: &'a [EndFlare],
    guessed_strip: Option<usize>,
    length: f64,
    closed: bool,
    zebras: Vec<Zebra>,
    signs: Vec<Sign>,
}

pub(super) fn draw_road(net: &Network, meshes: &mut Meshes, icons: &mut Vec<Icon>, r: usize) {
    let road = &net.roads[r];
    let (Some((l, default_m, fade)), Some((strips, edges)), Some((pieces, end_flares))) = (road.lanes, &net.layouts[r], net.stretches(r)) else { return };
    let paint = RoadPaint::new(net, road, l, *default_m as f64, *fade, strips, edges, &net.openings[r], &net.facing[r], &end_flares);
    for p in &pieces {
        paint.shadow(meshes, p);
        paint.asphalt(meshes, p);
        let flare_gaps = paint.flares(meshes, p);
        paint.kerbs(meshes, p, &flare_gaps);
        let park_edge_x = paint.colours(meshes, icons, p);
        paint.kerb_rules(meshes, p, park_edge_x);
        paint.rails(meshes, p);
        paint.lines(meshes, p);
        paint.stop_lines(meshes, p);
        paint.picked_lane(meshes, p);
    }
    paint.crossings(meshes, &pieces);
    paint.ends(meshes, &pieces);
    paint.marks(meshes, &pieces);
}

impl<'a> RoadPaint<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(net: &'a Network<'a>, road: &'a Road<'a>, l: &'a Lanes, lane_m: f64, fade: f32, strips: &'a [Strip], edges: &'a [f64], openings: &'a [(f64, f64, usize)], facing: &'a [Vec<(f64, f64)>; 2], end_flares: &'a [EndFlare]) -> RoadPaint<'a> {
        let (x_left, x_right) = (edges.first().copied().unwrap_or(0.0), edges.last().copied().unwrap_or(0.0));
        let white = rgba(Color32::from_gray(235), fade);
        let yellow = rgba(Color32::from_rgb(0xf0, 0xc8, 0x30), fade);
        let lanes: Vec<usize> = strips.iter().enumerate().filter(|(_, s)| matches!(s, Strip::Lane(..))).map(|(i, _)| i).collect();
        let mut paint = RoadPaint {
            ds: net.ds,
            input: net.input,
            road,
            l,
            lane_m,
            fade,
            strips,
            edges,
            x_left,
            x_right,
            cw_left: road.cw_left,
            cw_right: road.cw_right,
            max_half: (-x_left).max(x_right),
            sh: road.shift,
            level: road.level,
            known: l.tagged,
            white,
            yellow,
            centre_col: if l.yellow_centre { yellow } else { white },
            through_at: &net.through_at,
            openings,
            facing,
            end_flares,
            guessed_strip: lanes.get(lanes.len() / 2).copied().filter(|_| l.split_guessed),
            length: *road.s.last().unwrap(),
            closed: road.nodes.len() > 2 && road.nodes.first() == road.nodes.last(),
            zebras: Vec::new(),
            signs: Vec::new(),
        };
        paint.zebras = paint.find_zebras();
        paint.signs = paint.find_signs();
        paint
    }

    fn lane(&self, s: Strip) -> Option<&'a mapache_mod_lanes::tags::Lane> {
        match s {
            Strip::Lane(d, i) if d != "both_ways" => self.l.dir(d).get(i),
            _ => None,
        }
    }

    fn for_bikes(&self, s: Strip) -> bool {
        self.lane(s).map_or(self.l.cycle_path && matches!(s, Strip::Lane(..)), |x| x.cycle)
    }

    fn others(&self, n: NodeIdx) -> bool {
        self.l.cycle_path && road_arms(self.ds, n) > 0
    }

    fn again(&self, s: f64) -> bool {
        self.closed && s >= self.length
    }

    fn find_zebras(&self) -> Vec<Zebra> {
        let &Self { ds, road, .. } = self;
        let mut found = Vec::new();
        if !self.input.zebras {
            return found;
        }
        for (kk, &n) in road.nodes.iter().enumerate().filter(|(_, n)| !self.others(**n)) {
            if let Some(lines) = crate::map::marked_crossing(ds, n) {
                let crossing_ways = mapache_mod_lanes::tools::crossings_at(ds, n, Some(road.way));
                let dir = crossing_ways.iter().copied().find_map(|c| {
                    let cn = &ds.way(c).nodes;
                    let i = cn.iter().position(|&x| x == n)?;
                    let (a, b) = (cn[i.saturating_sub(1)], cn[(i + 1).min(cn.len() - 1)]);
                    let (pa, pb) = (ds.coord(a).project(), ds.coord(b).project());
                    let d = [pb.x - pa.x, pb.y - pa.y];
                    (norm(d) > 1e-9).then(|| unit(d))
                });
                let explicit_w = ds
                    .tag(Prim::Node(n), "width")
                    .and_then(|v| mapache_core::measure::metres(&v.replace(',', ".")))
                    .or_else(|| crossing_ways.iter().find_map(|&c| ds.tag(Prim::Way(c), "width").and_then(|v| mapache_core::measure::metres(&v.replace(',', ".")))))
                    .map(|m| m.clamp(2.0, 10.0))
                    .unwrap_or(lanes_ui::ZEBRA_M as f64);
                found.push(Zebra { at: road.s[kk], paint: lines, dir, width: explicit_w });
            }
        }
        found
    }

    fn find_signs(&self) -> Vec<Sign> {
        let &Self { ds, input, road, l, known, through_at, closed, length, .. } = self;
        let mut found = Vec::new();
        if !known || !input.look.sign_lines {
            return found;
        }
        let junctions: Vec<f64> = road.nodes.iter().enumerate().filter(|(_, n)| through_at.contains_key(n)).map(|(i, _)| road.s[i]).collect();
        for (kk, &n) in road.nodes.iter().enumerate() {
            let node = Prim::Node(n);
            let Some(hw @ ("traffic_signals" | "stop" | "give_way")) = ds.tag(node, "highway") else { continue };
            if through_at.contains_key(&n) || road_arms(ds, n) >= 3 || self.others(n) {
                continue;
            }
            let at = road.s[kk];
            let near = |ahead: bool| junctions.iter().any(|&j| (0.5..=SIGN_JUNCTION_M).contains(&(if ahead { j - at } else { at - j })));
            let toward = match (near(true), near(false)) {
                (true, false) => Some(1),
                (false, true) => Some(-1),
                _ => None,
            };
            let (a, b) = if closed && (kk == 0 || kk + 1 == road.pts.len()) { (road.pts[road.pts.len() - 2], road.pts[1]) } else { (road.pts[kk.saturating_sub(1)], road.pts[(kk + 1).min(road.pts.len() - 1)]) };
            let bearing = (norm(sub(b, a)) > 1e-9).then(|| (b[0] - a[0]).atan2(b[1] - a[1]).to_degrees().rem_euclid(360.0));
            let said = if hw == "traffic_signals" { ds.tag(node, "traffic_signals:direction").or(ds.tag(node, "direction")) } else { ds.tag(node, "direction") };
            for way in stop_ways(said, bearing, l.oneway, toward) {
                if closed && at == (if way > 0 { 0.0 } else { length }) {
                    continue;
                }
                found.push((at, way, hw == "give_way"));
            }
        }
        found
    }

    fn reach(&self, z: &Zebra, t: P) -> f64 {
        let &Self { max_half, .. } = self;
        let right = right_of(t);
        let mut c = z.dir.filter(|d| dot(*d, right).abs() >= 0.35).unwrap_or(right);
        if dot(c, right) < 0.0 {
            c = mul(c, -1.0);
        }
        let kk = dot(c, right);
        z.width / kk / 2.0 + max_half * (dot(c, t) / kk).abs()
    }

    fn back(&self, p: &Piece, at_end: bool) -> f64 {
        let zebras = &self.zebras;
        let e = if at_end { *p.s.last().unwrap() } else { p.s[0] };
        let mut b = 2.0 * LINE_M;
        for z in zebras {
            let d = if at_end { e - z.at } else { z.at - e };
            if (-2.0..lanes_ui::ZEBRA_NEAR_M as f64).contains(&d) {
                let (_, t) = p.at_dir(z.at);
                b = b.max(d + self.reach(z, t) + STOP_BACK_M);
            }
        }
        b
    }

    fn zebra_gaps(&self, p: &Piece) -> Vec<(f64, f64)> {
        let zebras = &self.zebras;
        zebras
            .iter()
            .map(|z| {
                let (_, t) = p.at_dir(z.at);
                let r = self.reach(z, t) + 0.5;
                (z.at - r, z.at + r)
            })
            .collect()
    }

    fn shadow(&self, meshes: &mut Meshes, p: &Piece) {
        let &Self { fade, x_left, x_right, sh, level, .. } = self;
        if level > 0 {
            let end_m = 2.5;
            let sub_pieces = p.without(&[(f64::MIN, end_m), (p.total - end_m, f64::MAX)]);
            for q in sub_pieces {
                for (shift, alpha) in [(1.2, 50u8), (0.7, 70)] {
                    let moved = Piece {
                        pts: q.pts.iter().map(|&v| add(v, [0.6 * shift, -0.8 * shift])).collect(),
                        s: q.s.clone(),
                        cut_start: false,
                        cut_end: false,
                        start_dir: q.start_dir,
                        end_dir: q.end_dir,
                        total: q.total,
                        trans: q.trans,
                    };
                    strip(meshes.at(level, SHADOW), &moved, x_left, x_right, sh, rgba(Color32::from_black_alpha(alpha), fade), [0.0; 2], false);
                }
            }
        }
    }

    fn asphalt(&self, meshes: &mut Meshes, p: &Piece) {
        let &Self { fade, x_left, x_right, sh, level, known, .. } = self;
        if known {
            strip(meshes.at(level, ASPHALT), p, x_left, x_right, sh, rgba(lanes_ui::ASPHALT, fade), [0.0; 2], false);
            strip(meshes.at(level, INNER), p, x_left + EDGE_M, x_right - EDGE_M, sh, rgba(lanes_ui::ASPHALT, fade), [0.0; 2], false);
        }
    }

    fn flares(&self, meshes: &mut Meshes, p: &Piece) -> [Vec<(f64, f64)>; 2] {
        let &Self { fade, strips, x_left, x_right, sh, level, known, white, end_flares, .. } = self;
        let zebras = &self.zebras;
        let p_start = p.s[0];
        let p_end = *p.s.last().unwrap();
        let has_start_flare = end_flares.iter().any(|f| !f.at_end && !p.cut_start && p_start <= 1e-6);
        let has_end_flare = end_flares.iter().any(|f| f.at_end && !p.cut_end && (p.total - p_end) <= 1e-6);
        let max_frac = if has_start_flare && has_end_flare { 0.40 } else { 0.45 };
        let mut flare_gaps: [Vec<(f64, f64)>; 2] = [Vec::new(), Vec::new()];
        if known {
            for fl in end_flares {
                let touches = if fl.at_end { !p.cut_end && (p.total - p_end) <= 1e-6 } else { !p.cut_start && p_start <= 1e-6 };
                if !touches {
                    continue;
                }
                let ideal = (fl.delta * 3.5).clamp(5.0, 16.0);
                let mut max_len = p.len() * max_frac;
                for z in zebras {
                    if fl.at_end && z.at < p_end - 0.5 && z.at > p_start {
                        max_len = max_len.min((p_end - z.at - 2.0).max(0.0));
                    } else if !fl.at_end && z.at > p_start + 0.5 && z.at < p_end {
                        max_len = max_len.min((z.at - p_start - 2.0).max(0.0));
                    }
                }
                let fl_len = ideal.min(max_len);
                if fl_len < 1.5 {
                    continue;
                }
                let (s_lo, s_hi) = if fl.at_end { (p_end - fl_len, p_end) } else { (p_start, p_start + fl_len) };
                flare_gaps[fl.side].push((s_lo, s_hi));
                let outer_strip = if fl.side == 0 { strips.first().copied() } else { strips.last().copied() };
                let x_in = if fl.side == 0 { x_left } else { x_right };
                let open_dash = matches!(outer_strip, Some(Strip::Lane(..))) && fl.delta >= 2.0;
                draw_end_flare(meshes, level, p, s_lo, s_hi, fl.at_end, fl.side, fl.delta, x_in, sh, fade, white, open_dash);
            }
        }
        flare_gaps
    }

    fn kerbs(&self, meshes: &mut Meshes, p: &Piece, flare_gaps: &[Vec<(f64, f64)>; 2]) {
        let &Self { fade, strips, x_left, x_right, sh, level, known, white, openings, facing, .. } = self;
        for (side, x0, x1) in [(0usize, x_left, x_left + EDGE_M), (1, x_right - EDGE_M, x_right)] {
            let (a, b) = if side == 0 { (None, strips.first().copied()) } else { (strips.last().copied(), None) };
            if matches!(lanes_ui::mark(a, b), Mark::None) || (!known && !matches!(b.or(a), Some(Strip::Bike(..) | Strip::Park(..)))) {
                continue;
            }
            let side_open: Vec<(f64, f64)> = openings.iter().filter(|o| o.2 == side).map(|o| (o.0, o.1)).collect();
            let mut skip_curb = side_open.clone();
            skip_curb.extend_from_slice(&flare_gaps[side]);
            if !facing[side].is_empty() {
                let mut off: Vec<(f64, f64)> = skip_curb.clone();
                let mut from = f64::MIN;
                for &(a, b) in &facing[side] {
                    off.push((from, a));
                    from = b;
                }
                off.push((from, f64::MAX));
                for q in p.without(&off) {
                    edge(meshes.at(level, FACING), &q, x0, x1, sh, white);
                }
            }
            if skip_curb.is_empty() {
                edge(meshes.at(level, EDGE), p, x0, x1, sh, white);
            } else {
                for q in p.without(&skip_curb) {
                    edge(meshes.at(level, EDGE), &q, x0, x1, sh, white);
                }
                let x_mid = (x0 + x1) * 0.5;
                let dashed_col = rgba(Color32::from_gray(235), fade * 0.85);
                for &(o0, o1) in &side_open {
                    for q in p.without(&[(f64::MIN, o0), (o1, f64::MAX)]) {
                        line(meshes.at(level, RIM), &q, x_mid, sh, EDGE_M * 1.4, dashed_col, [0.55, 0.45]);
                    }
                }
            }
        }
    }

    fn colours(&self, meshes: &mut Meshes, icons: &mut Vec<Icon>, p: &Piece) -> [Option<f64>; 2] {
        let &Self { input, l, lane_m, fade, strips, edges, x_left, x_right, sh, level, white, guessed_strip, .. } = self;
        let mut park_edge_x: [Option<f64>; 2] = [None, None];
        for (i, s) in strips.iter().enumerate() {
            let (x0, x1) = (edges[i].max(x_left + EDGE_M), edges[i + 1].min(x_right - EDGE_M));
            match *s {
                Strip::Shoulder(_) => {
                    strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(Color32::from_rgb(68, 70, 76), fade), [0.0; 2], false);
                }
                Strip::Park(side, place, how) => {
                    park_edge_x[side] = Some(if side == 0 { x0 + LINE_M * 2.0 } else { x1 - LINE_M * 2.0 });
                    let ground = if place == 3 { Color32::from_rgb(78, 76, 72) } else { Color32::from_rgb(58, 60, 65) };
                    let (step, slant) = match how {
                        2 => (2.6, 0.0),
                        1 => (3.2, 0.6),
                        _ => (6.0, 0.0),
                    };
                    for q in p.without(&self.zebra_gaps(p)) {
                        strip(meshes.at(level, COLOUR), &q, x0, x1, sh, rgba(ground, fade), [0.0; 2], false);
                        let mut a = q.s[0] + step;
                        let end = *q.s.last().unwrap();
                        while a < end - 0.5 {
                            let (at, t) = q.at_dir(a);
                            let right = right_of(t);
                            let pa = add(at, mul(right, q.warp(a, x0) + sh));
                            let pb = add(add(at, mul(right, q.warp(a, x1) + sh)), mul(t, slant * (x1 - x0)));
                            let seg = Piece::plain(vec![pa, pb], vec![0.0, norm(sub(pb, pa))]);
                            strip(meshes.at(level, MARK), &seg, -0.06, 0.06, 0.0, rgba(Color32::from_gray(235), fade * 0.7), [0.0; 2], true);
                            a += step;
                        }
                    }
                    if let Some(rule @ ("loading_only" | "charging_only")) = l.parking[side].restriction.as_deref()
                        && norm(sub(*p.pts.last().unwrap(), p.pts[0])) > 6.0
                    {
                        let (at, t) = p.at_dir((p.s[0] + p.s.last().unwrap()) / 2.0);
                        icons.push(Icon {
                            at: add(at, mul(right_of(t), (x0 + x1) / 2.0 + sh)),
                            up: t,
                            what: if rule == "loading_only" { "truck" } else { "plug-zap" },
                            size: (x1 - x0).min(lane_m) * 0.8,
                            max_pt: 26.0,
                            color: Color32::from_gray(235).gamma_multiply(fade),
                        });
                    }
                }
                Strip::Bike(side, track) => {
                    let kerb = if track { BIKE_KERB_M } else { 0.0 };
                    strip(meshes.at(level, COLOUR), p, x0 + kerb, x1 - kerb, sh, rgba(on_asphalt(input.look.bike, 0.85), fade), [0.0; 2], false);
                    if track {
                        let x = if side == 0 { x1 - kerb / 2.0 } else { x0 + kerb / 2.0 };
                        edge(meshes.at(level, MARK), p, x - LINE_M / 2.0, x + LINE_M / 2.0, sh, white);
                    }
                }
                Strip::Lane(..) => {
                    if l.cycle_path && self.for_bikes(*s) {
                        strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bike, 0.85), fade), [0.0; 2], false);
                    } else if let Some(ln) = self.lane(*s) {
                        if ln.closed_gore {
                            draw_hatch(meshes.at(level, MARK), p, x0 + 0.1, x1 - 0.1, sh, 2.5, 0.16, rgba(Color32::from_gray(235), fade * 0.8));
                        } else if ln.cycle {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bike, 0.85), fade), [0.0; 2], false);
                        } else if ln.is_bus() {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bus, 0.75), fade), [0.0; 2], false);
                        } else if ln.bus_conditional {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(input.look.bus, 0.25), fade), [0.0; 2], false);
                            let band = (x1 - x0).min(1.0) * 0.26;
                            let border = rgba(on_asphalt(input.look.bus, 0.85), fade);
                            strip(meshes.at(level, COLOUR), p, x0, x0 + band, sh, border, [0.0; 2], false);
                            strip(meshes.at(level, COLOUR), p, x1 - band, x1, sh, border, [0.0; 2], false);
                        } else if ln.hov {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(53, 92, 133), 0.72), fade), [0.0; 2], false);
                        } else if ln.taxi {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(160, 128, 42), 0.65), fade), [0.0; 2], false);
                        } else if ln.motorcycle {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(58, 118, 128), 0.65), fade), [0.0; 2], false);
                        } else if ln.hgv_designated {
                            strip(meshes.at(level, COLOUR), p, x0, x1, sh, rgba(on_asphalt(Color32::from_rgb(108, 112, 86), 0.60), fade), [0.0; 2], false);
                        }
                    }
                    if guessed_strip == Some(i) {
                        draw_hatch(meshes.at(level, COLOUR), p, x0 + 0.15, x1 - 0.15, sh, 3.2, 0.12, rgba(Color32::from_rgb(0xe8, 0xc2, 0x52), fade * 0.30));
                    }
                }
            }
        }

        park_edge_x
    }

    fn kerb_rules(&self, meshes: &mut Meshes, p: &Piece, park_edge_x: [Option<f64>; 2]) {
        let &Self { l, cw_left, cw_right, sh, level, yellow, .. } = self;
        for side in 0..2 {
            let Some(rule) = l.parking[side].restriction.as_deref() else { continue };
            let x = park_edge_x[side].unwrap_or(if side == 0 { cw_left + LINE_M * 2.2 } else { cw_right - LINE_M * 2.2 });
            match rule {
                "no_stopping" => {
                    for q in p.without(&self.zebra_gaps(p)) {
                        line(meshes.at(level, MARK), &q, x, sh, LINE_M * 1.4, yellow, [0.0; 2]);
                    }
                }
                "no_parking" | "no_standing" => {
                    for q in p.without(&self.zebra_gaps(p)) {
                        line(meshes.at(level, MARK), &q, x, sh, LINE_M * 1.4, yellow, [1.5, 1.0]);
                    }
                }
                _ => {}
            }
        }
    }

    fn rails(&self, meshes: &mut Meshes, p: &Piece) {
        let &Self { l, fade, strips, edges, cw_left, cw_right, sh, level, known, .. } = self;
        if known && l.embedded_rails {
            let rail_col = rgba(Color32::from_rgb(172, 178, 188), fade * 0.85);
            let half_gauge = 0.7175;
            let rail_centres: Vec<f64> = if l.oneway != 0 {
                vec![(cw_left + cw_right) * 0.5]
            } else {
                let mut cs = Vec::new();
                if let Some(fi) = strips.iter().position(|s| matches!(s, Strip::Lane("forward", 0))) {
                    cs.push((edges[fi] + edges[fi + 1]) * 0.5);
                }
                if let Some(bi) = strips.iter().position(|s| matches!(s, Strip::Lane("backward", 0))) {
                    cs.push((edges[bi] + edges[bi + 1]) * 0.5);
                }
                if cs.is_empty() {
                    cs.push((cw_left + cw_right) * 0.5);
                }
                cs
            };
            for rc in rail_centres {
                line(meshes.at(level, MARK), p, rc - half_gauge, sh, 0.08, rail_col, [0.0; 2]);
                line(meshes.at(level, MARK), p, rc + half_gauge, sh, 0.08, rail_col, [0.0; 2]);
            }
        }
    }

    fn lines(&self, meshes: &mut Meshes, p: &Piece) {
        let &Self { l, fade, strips, edges, sh, level, known, white, centre_col, .. } = self;
        for kk in 1..strips.len() {
            let (a, b) = (strips[kk - 1], strips[kk]);
            if !known && !matches!(a, Strip::Bike(..) | Strip::Park(..)) && !matches!(b, Strip::Bike(..) | Strip::Park(..)) {
                continue;
            }
            let kind = lanes_ui::mark(Some(a), Some(b));
            let x = edges[kk];
            let mut gaps: Vec<(f64, f64)> = Vec::new();
            if p.cut_end {
                let e = *p.s.last().unwrap();
                gaps.push((e - self.back(p, true) - LINE_M, f64::MAX));
            }
            if p.cut_start {
                gaps.push((f64::MIN, p.s[0] + self.back(p, false) + LINE_M));
            }
            if matches!(a, Strip::Park(..)) || matches!(b, Strip::Park(..)) {
                gaps.extend(self.zebra_gaps(p));
            }
            let qs = p.without(&gaps);
            let advisory_bike = match (a, b) {
                (Strip::Bike(side, false), Strip::Lane(..)) | (Strip::Lane(..), Strip::Bike(side, false)) => l.cycle_advisory[side],
                _ => false,
            };
            if kind == Mark::Yellow && l.split_guessed && l.markings != Some(false) {
                let uncertain_col = rgba(Color32::from_rgb(0xe8, 0xc2, 0x52), fade * 0.7);
                for q in &qs {
                    line(meshes.at(level, MARK), q, x, sh, LINE_M * 1.15, uncertain_col, [1.0, 1.2]);
                }
                continue;
            }
            if matches!(kind, Mark::Dashed | Mark::Yellow) && l.reversible && l.markings != Some(false) {
                for q in &qs {
                    line(meshes.at(level, MARK), q, x - LINE_M * 1.1, sh, LINE_M, centre_col, [2.0, 2.0]);
                    line(meshes.at(level, MARK), q, x + LINE_M * 1.1, sh, LINE_M, centre_col, [2.0, 2.0]);
                }
                continue;
            }
            let left_of_centre = matches!(b, Strip::Lane("both_ways", _));
            let shifts: Vec<(f64, bool)> = match kind {
                Mark::Dashed | Mark::Yellow if l.markings == Some(false) => vec![],
                Mark::Dashed => lanes_ui::change_lines(Some(a), Some(b), |d, i| l.dir(d).get(i).map(|x| x.change.as_str()), |d, i| !l.cycle_path && l.dir(d).get(i).is_some_and(|x| x.cycle)).into_iter().map(|(x, d)| (x as f64 * LINE_M * 1.3, d)).collect(),
                Mark::Yellow if l.cycle_path && l.divider.is_none() => vec![(0.0, true)],
                Mark::Yellow => lanes_ui::divider_lines(l.divider.as_deref(), l.both_ways > 0, left_of_centre).into_iter().map(|(x, d)| (x as f64 * LINE_M * 1.3, d)).collect(),
                Mark::White if advisory_bike => vec![(0.0, true)],
                Mark::White => vec![(0.0, false)],
                Mark::None => vec![],
            };
            for q in &qs {
                for &(dx, dashed) in &shifts {
                    let dash = if advisory_bike {
                        [1.0, 1.0]
                    } else if dashed {
                        dash_of(l.cycle_path)
                    } else {
                        [0.0, 0.0]
                    };
                    match kind {
                        Mark::Yellow => line(meshes.at(level, MARK), q, x + dx, sh, LINE_M * 1.3, centre_col, dash),
                        Mark::Dashed | Mark::White if dashed => line(meshes.at(level, MARK), q, x + dx, sh, LINE_M, white, dash),
                        _ => line(meshes.at(level, MARK), q, x + dx, sh, LINE_M, white, [0.0; 2]),
                    }
                }
            }
        }
    }

    fn stop_lines(&self, meshes: &mut Meshes, p: &Piece) {
        let &Self { ds, road, l, strips, edges, sh, level, known, white, through_at, .. } = self;
        let (zebras, signs) = (&self.zebras, &self.signs);
        if known {
            let span = |dir: &str| {
                let way = if dir == "forward" { 1 } else { -1 };
                let xs: Vec<(f64, f64)> = strips
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| match s {
                        Strip::Lane(d, _) => *d == dir,
                        Strip::Bike(side, _) => {
                            let ridden = l.cycle_oneway[*side].unwrap_or_else(|| lanes_ui::usual_cycle_dir(l.oneway, l.left_hand, *side));
                            ridden == way || ridden == 0
                        }
                        Strip::Park(..) | Strip::Shoulder(_) => false,
                    })
                    .map(|(kk, _)| (edges[kk], edges[kk + 1]))
                    .collect();
                (!xs.is_empty()).then(|| (xs.iter().map(|x| x.0).fold(f64::MAX, f64::min), xs.iter().map(|x| x.1).fold(f64::MIN, f64::max)))
            };
            let link = p.cut_start && p.cut_end && p.len() < 20.0;
            let is_ring_way = mapache_mod_lanes::is_ring(ds, road.way);
            let is_link_way = ds.tag(Prim::Way(road.way), "highway").is_some_and(|h| h.ends_with("_link"));
            let self_priority = matches!(ds.tag(Prim::Way(road.way), "priority_road"), Some("designated" | "yes" | "yes_unposted"));
            for (at_end, dir) in [(true, "forward"), (false, "backward")] {
                if link || (at_end && !p.cut_end) || (!at_end && !p.cut_start) {
                    continue;
                }
                let e = if at_end { *p.s.last().unwrap() } else { p.s[0] };
                let way = if at_end { 1 } else { -1 };
                if signs.iter().any(|&(at, w, _)| w == way && (if at_end { e - at } else { at - e }) >= 0.0 && (if at_end { e - at } else { at - e }) <= SIGN_NEAR_M) {
                    continue;
                }
                let Some(node) = road
                    .nodes
                    .iter()
                    .enumerate()
                    .filter(|(_, n)| through_at.contains_key(n))
                    .min_by(|a, b| (road.s[a.0] - e).abs().total_cmp(&(road.s[b.0] - e).abs()))
                    .map(|(_, &n)| n)
                else {
                    continue;
                };
                if self.others(node) {
                    continue;
                }
                let is_through = through_at[&node].contains(&road.way);
                let node_hw = ds.tag(Prim::Node(node), "highway");
                let enters_ring = !is_ring_way && through_at[&node].iter().any(|&m| mapache_mod_lanes::is_ring(ds, m));
                let joins_mainline = is_link_way
                    && ds.tag(Prim::Way(road.way), "highway") != Some("motorway_link")
                    && through_at[&node].iter().any(|&m| ds.tag(Prim::Way(m), "highway").is_some_and(|h| !h.ends_with("_link")));
                let main_priority = !is_through && !self_priority && through_at[&node].iter().any(|&m| matches!(ds.tag(Prim::Way(m), "priority_road"), Some("designated" | "yes" | "yes_unposted")));
                let control = match node_hw {
                    Some("traffic_signals") => Some(false),
                    Some("stop") if !is_through || matches!(ds.tag(Prim::Node(node), "stop"), Some("all" | "all_way")) => Some(false),
                    Some("give_way") if !is_through => Some(true),
                    _ if enters_ring || joins_mainline || main_priority => Some(true),
                    _ => None,
                };
                let Some(gives_way) = control else { continue };
                let Some((x0, x1)) = span(dir) else { continue };
                let b = self.back(p, at_end);
                let s = if at_end { e - b } else { e + b };
                stop_line(meshes.at(level, TOP), p, s, x0, x1, sh, white, gives_way);
            }
            for &(at, way, gives_way) in signs {
                if at < p.s[0] || at > *p.s.last().unwrap() {
                    continue;
                }
                let Some((x0, x1)) = span(if way > 0 { "forward" } else { "backward" }) else { continue };
                let mut s = at;
                for z in zebras {
                    let d = (z.at - at) * way as f64;
                    if (-2.0..lanes_ui::ZEBRA_NEAR_M as f64).contains(&d) {
                        let (_, t) = p.at_dir(z.at);
                        let before = z.at - (self.reach(z, t) + STOP_BACK_M) * way as f64;
                        s = if way > 0 { s.min(before) } else { s.max(before) };
                    }
                }
                stop_line(meshes.at(level, TOP), p, s, x0, x1, sh, white, gives_way);
            }
        }
    }

    fn picked_lane(&self, meshes: &mut Meshes, p: &Piece) {
        let &Self { input, road, strips, edges, sh, level, .. } = self;
        if let Some((w, d, i)) = &input.picked
            && *w == road.way
            && let Some(kk) = strips.iter().position(|s| matches!(*s, Strip::Lane(sd, si) if sd == d && si == *i))
        {
            let c = rgba(Color32::from_rgb(0xff, 0xd0, 0x40), 1.0);
            for x in [edges[kk] + LINE_M, edges[kk + 1] - LINE_M] {
                line(meshes.at(level, TOP), p, x, sh, LINE_M * 1.5, c, [0.0; 2]);
            }
        }
    }

    fn crossings(&self, meshes: &mut Meshes, pieces: &[Piece]) {
        let &Self { road, fade, x_left, x_right, sh, level, .. } = self;
        let zebras = &self.zebras;
        let whole = Piece::plain(road.pts.clone(), road.s.clone());
        let paint = rgba(Color32::from_gray(235), fade * 0.9);
        for z in zebras.iter().filter(|z| !self.again(z.at)) {
            let active = pieces.iter().find(|p| z.at >= p.s[0] - 0.5 && z.at <= *p.s.last().unwrap() + 0.5).unwrap_or(&whole);
            let (at, t) = active.at_dir(z.at);
            let right = right_of(t);
            let mut c = z.dir.filter(|d| dot(*d, right).abs() >= 0.35).unwrap_or(right);
            if dot(c, right) < 0.0 {
                c = mul(c, -1.0);
            }
            let kk = dot(c, right);
            let on = |x: f64| {
                let wx = active.warp(z.at, x);
                add(add(at, mul(right, wx + sh)), mul(t, wx * dot(c, t) / kk))
            };
            let zebra_m = z.width;
            let lz = zebra_m / kk / 2.0;
                    let rails = |meshes: &mut Meshes, dash: Option<(f64, f64)>, w: f64| {
                let side = mul([-c[1], c[0]], zebra_m / 2.0);
                for sgn in [-1.0, 1.0] {
                    let (p0, p1) = (add(on(x_left), mul(side, sgn)), add(on(x_right), mul(side, sgn)));
                    let len = norm(sub(p1, p0));
                    let u = mul(sub(p1, p0), 1.0 / len.max(1e-9));
                    let runs: Vec<(f64, f64)> = match dash {
                        None => vec![(0.0, len)],
                        Some((d, g)) => (0..).map(|kk| kk as f64 * (d + g)).take_while(|&a| a < len).map(|a| (a, (a + d).min(len))).collect(),
                    };
                    for (a, b) in runs {
                        let (q0, q1) = (add(p0, mul(u, a)), add(p0, mul(u, b)));
                        let seg = Piece::plain(vec![q0, q1], vec![0.0, b - a]);
                        strip(meshes.at(level, TOP), &seg, -w / 2.0, w / 2.0, 0.0, paint, [0.0; 2], true);
                    }
                }
            };
            let band = |meshes: &mut Meshes, colour: [u8; 4]| {
                let (p0, p1) = (on(x_left), on(x_right));
                let quad = [f32p(sub(p0, mul(t, lz))), f32p(add(p0, mul(t, lz))), f32p(add(p1, mul(t, lz))), f32p(sub(p1, mul(t, lz)))];
                meshes.at(level, TOP).fan(&quad, colour);
            };
            let stripes = |meshes: &mut Meshes, inset: f64| {
                let l_len = lz - inset / kk;
                let mut x = x_left + 0.25;
                while x + 0.5 <= x_right {
                    let (p0, p1) = (on(x), on(x + 0.5));
                    let quad = [f32p(sub(p0, mul(t, l_len))), f32p(add(p0, mul(t, l_len))), f32p(add(p1, mul(t, l_len))), f32p(sub(p1, mul(t, l_len)))];
                    meshes.at(level, TOP).fan(&quad, paint);
                    x += 1.0;
                }
            };
            match z.paint {
                CrossingPaint::Zebra => stripes(meshes, 0.0),
                CrossingPaint::Ladder => {
                    rails(meshes, None, 0.3);
                    stripes(meshes, 0.3);
                }
                CrossingPaint::Lines => rails(meshes, None, 0.3),
                CrossingPaint::Dashes => rails(meshes, Some((0.6, 0.5)), 0.3),
                CrossingPaint::Dots => rails(meshes, Some((0.3, 0.35)), 0.3),
                CrossingPaint::Surface => band(meshes, rgba(Color32::from_rgb(0xb8, 0x4a, 0x3a), fade * 0.85)),
                CrossingPaint::Other => band(meshes, rgba(Color32::from_gray(235), fade * 0.35)),
            }
        }
    }

    fn ends(&self, meshes: &mut Meshes, pieces: &[Piece]) {
        let &Self { ds, road, l, fade, x_left, x_right, sh, level, white, .. } = self;
        let total = *road.s.last().unwrap();
        for p in pieces {
            let ends = [
                (!p.cut_start && p.start_dir.is_none() && p.s[0] <= 1e-6, 0usize, p.s[0], 1.0),
                (!p.cut_end && p.end_dir.is_none() && (total - p.s.last().unwrap()) <= 1e-6, road.nodes.len() - 1, *p.s.last().unwrap(), -1.0),
            ];
            for (dead, kk, at_s, inward) in ends {
                if !dead {
                    continue;
                }
                let n = road.nodes[kk];
                let path_on = ds.ways_of(n).any(|c| c != road.way && ds.is_live(Prim::Way(c)) && matches!(ds.tag(Prim::Way(c), "highway"), Some("footway" | "path" | "pedestrian" | "steps" | "cycleway" | "bridleway")));
                let barrier = ds.tag(Prim::Node(n), "barrier");
                if (!path_on || l.cycle_path) && barrier.is_none() {
                    continue;
                }
                let (at, t) = p.at_dir(at_s);
                let right = right_of(t);
                let across = |x: f64, back_m: f64| add(add(at, mul(right, p.warp(at_s, x) + sh)), mul(t, back_m * inward));
                let bar = |meshes: &mut Meshes, back_m: f64, w: f64, colour: [u8; 4], dash: Option<(f64, f64)>| {
                    let (p0, p1) = (across(x_left, back_m), across(x_right, back_m));
                    let len = norm(sub(p1, p0));
                    let u = mul(sub(p1, p0), 1.0 / len.max(1e-9));
                    let runs: Vec<(f64, f64)> = match dash {
                        None => vec![(0.0, len)],
                        Some((d, g)) => (0..).map(|i| i as f64 * (d + g)).take_while(|&a| a < len).map(|a| (a, (a + d).min(len))).collect(),
                    };
                    for (a, b) in runs {
                        let (q0, q1) = (add(p0, mul(u, a)), add(p0, mul(u, b)));
                        let seg = Piece::plain(vec![q0, q1], vec![0.0, b - a]);
                        strip(meshes.at(level, TOP), &seg, -w / 2.0, w / 2.0, 0.0, colour, [0.0; 2], true);
                    }
                };
                if path_on && !l.cycle_path {
                    bar(meshes, EDGE_M, 2.0 * EDGE_M, white, None);
                }
                match barrier {
                    None => {}
                    Some("bollard" | "block" | "post" | "planter" | "jersey_barrier" | "kerb" | "rock") => {
                        let r = 0.2;
                        let span_w = (x_right - x_left - 0.8).max(0.1);
                        let gaps = (span_w / 1.3).floor().max(1.0);
                        let step = span_w / gaps;
                        let mut x = x_left + 0.4;
                        while x <= x_right - 0.4 + 1e-6 {
                            let c = across(x, 0.45);
                            let ring: Vec<[f32; 2]> = (0..10)
                                .map(|i| {
                                    let a = i as f64 * std::f64::consts::TAU / 10.0;
                                    f32p(add(c, [r * a.cos(), r * a.sin()]))
                                })
                                .collect();
                            meshes.at(level, TOP).fan(&ring, rgba(Color32::from_gray(225), fade));
                            x += step;
                        }
                    }
                    Some(_) => bar(meshes, 0.45, 0.18, rgba(Color32::from_rgb(0xe0, 0x50, 0x40), fade), Some((0.5, 0.3))),
                }
            }
        }
    }

    fn marks(&self, meshes: &mut Meshes, pieces: &[Piece]) {
        let &Self { ds, road, l, lane_m, fade, strips, edges, sh, level, known, .. } = self;
        let under: Vec<(f64, f64)> = if l.cycle_path {
            road.nodes
                .iter()
                .zip(&road.s)
                .filter_map(|(&n, &s)| {
                    let half = ds.ways_of(n).filter(|&w| mapache_core::highway::is_car_road(ds, w)).map(|w| mapache_core::highway::tagged_width(ds, w).unwrap_or(6.0) / 2.0 + 0.5).reduce(f64::max)?;
                    Some((s - half, s + half))
                })
                .collect()
        } else {
            Vec::new()
        };
        let clear: Vec<Piece> = if under.is_empty() { Vec::new() } else { pieces.iter().flat_map(|p| p.without(&under)).collect() };
        let pieces = if under.is_empty() { pieces } else { &clear };
        let Some(longest) = pieces.iter().max_by(|a, b| a.len().total_cmp(&b.len())) else { return };
        let paint = rgba(Color32::from_gray(235), fade);
        let chevron_col = rgba(Color32::from_gray(235), fade * 0.22);
        let first_lane_idx = strips.iter().position(|s| matches!(s, Strip::Lane(..)));
        let last_lane_idx = strips.iter().rposition(|s| matches!(s, Strip::Lane(..)));

        for (i, s) in strips.iter().enumerate() {
            let centre = (edges[i] + edges[i + 1]) / 2.0;
            let w = edges[i + 1] - edges[i];
            let ridden = match *s {
                Strip::Bike(side, _) => Some(l.cycle_oneway[side].unwrap_or_else(|| lanes_ui::usual_cycle_dir(l.oneway, l.left_hand, side))),
                Strip::Lane(d, _) if self.for_bikes(*s) && self.lane(*s).is_none_or(|x| x.turns.is_empty()) => Some(match d {
                    "backward" => -1,
                    "forward" => 1,
                    _ => 0,
                }),
                _ => None,
            };
            if let Some(dir) = ridden {
                self.bike(meshes, longest, dir, centre, w, paint);
                continue;
            }
            let Strip::Lane(dir, _) = *s else { continue };
            if !known {
                continue;
            }
            let backward = dir == "backward";
            let travel_of = |d: P| if backward { mul(d, -1.0) } else { d };
            let ln_opt = self.lane(*s);
            let turns: Vec<&str> = ln_opt.map(|x| x.turns.iter().map(|t| t.as_str()).collect()).unwrap_or_default();
            let has_turns = turns.iter().any(|t| !matches!(*t, "" | "none"));

            let shared_left = first_lane_idx == Some(i) && matches!(l.cycle[0].as_deref(), Some("shared_lane" | "share_busway"));
            let shared_right = last_lane_idx == Some(i) && matches!(l.cycle[1].as_deref(), Some("shared_lane" | "share_busway"));
            if (shared_left || shared_right) && longest.len() > 8.0 {
                let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
                let (at, d) = longest.at_dir(mid);
                let f = lanes_marks::Frame { at: add(at, mul(right_of(d), longest.warp(mid, centre) + sh)), up: travel_of(d) };
                lanes_marks::sharrow(meshes.at(level, MARK), &f, w, paint);
            }

            if dir != "both_ways" && !has_turns && !l.reversible && !l.split_guessed && !ln_opt.is_some_and(|x| x.closed_gore) && longest.len() > 8.0 {
                let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
                let (at, d) = longest.at_dir(mid);
                let f = lanes_marks::Frame { at: add(at, mul(right_of(d), longest.warp(mid, centre) + sh)), up: travel_of(d) };
                lanes_marks::direction_chevron(meshes.at(level, COLOUR), &f, w, chevron_col);
            }

            if l.reversible && !has_turns && longest.len() > 8.0 {
                let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
                let (at, d) = longest.at_dir(mid);
                let len = (lane_m * 1.4).min(longest.len() / 3.0);
                let f = lanes_marks::Frame { at: add(at, mul(right_of(d), longest.warp(mid, centre) + sh)), up: d };
                lanes_marks::both_ways(meshes.at(level, MARK), &f, len, w, paint);
            }

            self.arrows(meshes, pieces, *s, centre, w, paint);
        }
    }

    fn bike(&self, meshes: &mut Meshes, longest: &Piece, dir: i8, centre: f64, w: f64, paint: [u8; 4]) {
        let &Self { l, sh, level, .. } = self;
        let mid = (longest.s[0] + longest.s.last().unwrap()) / 2.0;
        let (at, d) = longest.at_dir(mid);
        let travel = if dir < 0 { mul(d, -1.0) } else { d };
        let c = add(at, mul(right_of(d), longest.warp(mid, centre) + sh));
        let size = if l.cycle_path { (w * 0.95).min(PATH_MARK_M) } else { w * 0.95 };
        if longest.len() < size * 4.0 {
            return;
        }
        let marks = meshes.at(level, MARK);
        lanes_marks::bike(marks, &lanes_marks::Frame { at: c, up: travel }, size, paint);
        let f = lanes_marks::Frame { at: add(c, mul(travel, size * 1.6)), up: travel };
        if dir == 0 {
            lanes_marks::both_ways(marks, &f, size * 1.4, w, paint);
        } else {
            lanes_marks::turn_arrow(marks, &f, &["through"], size * 1.4, w, paint);
        }
    }

    fn arrows(&self, meshes: &mut Meshes, pieces: &[Piece], s: Strip, centre: f64, w: f64, paint: [u8; 4]) {
        let &Self { input, l, lane_m, sh, level, .. } = self;
        let signs = &self.signs;
        let Strip::Lane(dir, _) = s else { return };
        let backward = dir == "backward";
        let travel_of = |d: P| if backward { mul(d, -1.0) } else { d };
        let ln_opt = self.lane(s);
        let turns: Vec<&str> = ln_opt.map(|x| x.turns.iter().map(|t| t.as_str()).collect()).unwrap_or_default();
        let turning = input.look.repeat_arrows && (dir == "both_ways" || turns.iter().any(|t| !matches!(*t, "" | "none" | "through")));
        let marks = meshes.at(level, MARK);
        let spot = |p: &Piece| -> Option<(f64, f64)> {
            let cut_here = if backward { p.cut_start } else { p.cut_end };
            let len = (lane_m * 1.5).min(p.len() / 3.0);
            if len < lane_m * 0.5 {
                return None;
            }
            let way_dir: i8 = if backward { -1 } else { 1 };
            let sign_stop = signs
                .iter()
                .filter(|&&(at_s, w, _)| w == way_dir && at_s >= p.s[0] && at_s <= *p.s.last().unwrap())
                .map(|&(at_s, _, _)| if backward { at_s - p.s[0] } else { *p.s.last().unwrap() - at_s })
                .filter(|&d| d <= SIGN_NEAR_M)
                .fold(0.0f64, f64::max);
            let stop_at = (if cut_here { self.back(p, !backward) } else { 0.0 }).max(sign_stop);
            let off = (stop_at + 1.5 + len / 2.0).max(len.min(p.len() / 3.0));
            let sa = if backward { p.s[0] + off } else { p.s.last().unwrap() - off };
            (sa >= p.s[0] + 0.5 && sa <= *p.s.last().unwrap() - 0.5).then_some((len, sa))
        };
        let spots: Vec<Option<(f64, f64)>> = pieces.iter().map(spot).collect();
        let last = if backward { spots.iter().position(Option::is_some) } else { spots.iter().rposition(Option::is_some) };
        for (pi, p) in pieces.iter().enumerate() {
            let Some((len, sa)) = spots[pi].filter(|_| turning || last == Some(pi)) else { continue };
            if last == Some(pi)
                && let Some(ln) = ln_opt
            {
                let tall = w * 0.62;
                let gap = len / 2.0 + 2.0 + tall / 2.0;
                let sb = if backward { sa + gap } else { sa - gap };
                if sb > p.s[0] && sb < *p.s.last().unwrap() {
                    let (bat, bd) = p.at_dir(sb);
                    let f = lanes_marks::Frame { at: add(bat, mul(right_of(bd), p.warp(sb, centre) + sh)), up: travel_of(bd) };
                    if ln.is_bus() || ln.bus_conditional {
                        lanes_marks::word(marks, &f, "BUS", w * 0.6, tall, paint);
                    } else if l.cycle_path && ln.cycle {
                        lanes_marks::bike(marks, &f, (w * 0.95).min(PATH_MARK_M), paint);
                    } else if ln.hov {
                        lanes_marks::hov_diamond(marks, &f, w, paint);
                    } else if ln.taxi {
                        lanes_marks::word(marks, &f, "TAXI", w * 0.62, w * 0.52, paint);
                    } else if ln.motorcycle {
                        lanes_marks::word(marks, &f, "MOTO", w * 0.62, w * 0.52, paint);
                    } else if ln.hgv_designated {
                        lanes_marks::word(marks, &f, "HGV", w * 0.60, w * 0.52, paint);
                    }
                }
            }
            let places = if turning {
                let cut_from = if backward { p.cut_end } else { p.cut_start };
                let from_off = if cut_from { self.back(p, backward) } else { 0.0 } + 1.5 + len / 2.0;
                let from = if backward { p.s.last().unwrap() - from_off } else { p.s[0] + from_off };
                let mut gaps: Vec<(f64, f64)> = self.zebra_gaps(p).into_iter().map(|(a, b)| (a - len / 2.0 - 1.5, b + len / 2.0 + 1.5)).collect();
                gaps.extend(signs.iter().map(|&(at, _, _)| (at - len / 2.0 - 2.0, at + len / 2.0 + 2.0)));
                if (from - sa) * (if backward { 1.0 } else { -1.0 }) > 0.0 {
                    arrow_places(sa, from, f64::from(input.look.arrow_every.max(1)), &gaps)
                } else {
                    vec![sa]
                }
            } else {
                vec![sa]
            };
            for sa in places {
                let (at, d) = p.at_dir(sa);
                let f = lanes_marks::Frame { at: add(at, mul(right_of(d), p.warp(sa, centre) + sh)), up: travel_of(d) };
                match ln_opt {
                    _ if dir == "both_ways" => {
                        if l.centre_turns.is_some() {
                            lanes_marks::center_turn_arrows(marks, &f, len, w, paint, l.left_hand);
                        } else {
                            lanes_marks::both_ways(marks, &f, len, w, paint);
                        }
                    }
                    Some(_) => lanes_marks::turn_arrow_handed(marks, &f, &turns, len, w, paint, l.left_hand),
                    None => {}
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_end_flare(
    meshes: &mut Meshes,
    level: i32,
    p: &Piece,
    s_lo: f64,
    s_hi: f64,
    at_end: bool,
    side: usize,
    delta: f64,
    x_in: f64,
    sh: f64,
    fade: f32,
    white: [u8; 4],
    draw_opening_dash: bool,
) {
    let fl_len = (s_hi - s_lo).max(1e-6);
    let steps = 16usize;
    let mut stations: Vec<f64> = (0..=steps).map(|i| s_lo + fl_len * (i as f64 / steps as f64)).collect();
    for &sv in &p.s {
        if sv > s_lo + 1e-4 && sv < s_hi - 1e-4 {
            stations.push(sv);
        }
    }
    stations.sort_by(|a, b| a.total_cmp(b));
    stations.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
    if stations.len() < 2 {
        return;
    }
    let last_idx = stations.len() - 1;
    let mut outer_pts: Vec<P> = Vec::with_capacity(stations.len());
    let mut ov_pts: Vec<[f32; 2]> = Vec::with_capacity(stations.len());
    let x_ov = if side == 0 { x_in + 0.05 } else { x_in - 0.05 };
    for (idx, &si) in stations.iter().enumerate() {
        let u = if at_end { ((si - s_lo) / fl_len).clamp(0.0, 1.0) } else { ((s_hi - si) / fl_len).clamp(0.0, 1.0) };
        let ease = u * u * (3.0 - 2.0 * u);
        let (at, t) = p.at_dir(si);
        let r = if at_end && idx == last_idx {
            p.end_dir.map_or_else(|| right_of(t), |d| mul(right_of(d), 1.0 / dot(d, t).max(0.4)))
        } else if !at_end && idx == 0 {
            p.start_dir.map_or_else(|| right_of(t), |d| mul(right_of(d), 1.0 / dot(d, t).max(0.4)))
        } else {
            right_of(t)
        };
        let x_out = if side == 0 { x_in - delta * ease } else { x_in + delta * ease };
        outer_pts.push(add(at, mul(r, x_out + sh)));
        ov_pts.push(f32p(add(at, mul(r, x_ov + sh))));
    }
    let curb_inner = junction::offset(&outer_pts, if side == 0 { -EDGE_M } else { EDGE_M });
    let out_f: Vec<[f32; 2]> = outer_pts.iter().map(|&q| f32p(q)).collect();
    let in_f: Vec<[f32; 2]> = curb_inner.iter().map(|&q| f32p(q)).collect();
    let zeros = vec![0.0f32; out_f.len()];
    let asphalt = rgba(lanes_ui::ASPHALT, fade);
    if side == 0 {
        meshes.at(level, ASPHALT).strip(&out_f, &ov_pts, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, INNER).strip(&in_f, &ov_pts, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, EDGE).strip_keeping(&out_f, &in_f, &zeros, white, [0.0; 2], true, EDGE_KEEP_PX);
    } else {
        meshes.at(level, ASPHALT).strip(&ov_pts, &out_f, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, INNER).strip(&ov_pts, &in_f, &zeros, asphalt, [0.0; 2], false);
        meshes.at(level, EDGE).strip_keeping(&in_f, &out_f, &zeros, white, [0.0; 2], true, EDGE_KEEP_PX);
    }
    if draw_opening_dash {
        let (d_lo, d_hi) = if at_end { (s_lo + 0.25 * fl_len, s_hi) } else { (s_lo, s_hi - 0.25 * fl_len) };
        if d_hi > d_lo + 0.3 {
            for q in p.without(&[(f64::MIN, d_lo), (d_hi, f64::MAX)]) {
                line(meshes.at(level, MARK), &q, x_in, sh, LINE_M, white, [1.5, 1.5]);
            }
        }
    }
}

pub(super) fn dash_of(paths: bool) -> [f32; 2] {
    if paths { PATH_DASH_M } else { DASH_M }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn stop_line(mesh: &mut LaneMesh, p: &Piece, s: f64, x0: f64, x1: f64, sh: f64, white: [u8; 4], gives_way: bool) {
    let (at, t) = p.at_dir(s);
    let right = right_of(t);
    let p0 = add(at, mul(right, p.warp(s, x0) + sh));
    let p1 = add(at, mul(right, p.warp(s, x1) + sh));
    let half_w = 0.18;
    let lft0 = f32p(sub(p0, mul(t, half_w)));
    let rgt0 = f32p(add(p0, mul(t, half_w)));
    let lft1 = f32p(sub(p1, mul(t, half_w)));
    let rgt1 = f32p(add(p1, mul(t, half_w)));
    let across = norm(sub(p1, p0)) as f32;
    if across < 0.1 {
        return;
    }
    let dash = if gives_way { [0.5f32, 0.4] } else { [0.0, 0.0] };
    mesh.strip(&[lft0, lft1], &[rgt0, rgt1], &[0.0, across], white, dash, true);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_hatch(mesh: &mut LaneMesh, p: &Piece, x0: f64, x1: f64, sh: f64, step: f64, width: f64, color: [u8; 4]) {
    let w = (x1 - x0).abs();
    if w < 0.3 {
        return;
    }
    let slant = w.min(2.2) * 0.7;
    let end = *p.s.last().unwrap();
    let mut a = p.s[0] + step * 0.5;
    while a < end - 0.4 {
        let b = (a + slant).min(end);
        let (at_a, t_a) = p.at_dir(a);
        let (at_b, t_b) = p.at_dir(b);
        let pa = add(at_a, mul(right_of(t_a), p.warp(a, x0) + sh));
        let pb = add(at_b, mul(right_of(t_b), p.warp(b, x1) + sh));
        let len = norm(sub(pb, pa));
        if len > 0.2 {
            let seg = Piece::plain(vec![pa, pb], vec![0.0, len]);
            strip(mesh, &seg, -width * 0.5, width * 0.5, 0.0, color, [0.0; 2], true);
        }
        a += step;
    }
}

pub(super) fn road_arms(ds: &DataSet, n: NodeIdx) -> usize {
    ds.parent_ways(n)
        .into_iter()
        .filter(|&w| mapache_core::highway::is_car_road(ds, w))
        .map(|w| {
            let nodes = &ds.way(w).nodes;
            let closed = nodes.len() > 2 && nodes.first() == nodes.last();
            let ends_here = !closed && (nodes.first() == Some(&n) || nodes.last() == Some(&n));
            if ends_here { 1 } else { 2 }
        })
        .sum()
}

pub(super) fn stop_ways(said: Option<&str>, bearing: Option<f64>, oneway: i8, toward: Option<i8>) -> Vec<i8> {
    let Some(v) = said.map(str::trim).filter(|v| !v.is_empty()) else {
        return if oneway != 0 { vec![oneway] } else { toward.into_iter().collect() };
    };
    let apart = |a: f64, b: f64| {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    };
    let mut out = Vec::new();
    for part in v.split(';').map(|x| x.trim().to_ascii_lowercase()) {
        let ways: &[i8] = match part.as_str() {
            "forward" => &[1],
            "backward" => &[-1],
            "both" | "all" => &[1, -1],
            _ => match (mapache_core::facing::bearing(&part), bearing) {
                (Some(f), Some(w)) if apart(f + 180.0, w) <= 60.0 => &[1],
                (Some(f), Some(w)) if apart(f, w) <= 60.0 => &[-1],
                _ => &[],
            },
        };
        for &w in ways {
            if !out.contains(&w) {
                out.push(w);
            }
        }
    }
    out
}

pub(super) fn arrow_places(end: f64, from: f64, every: f64, gaps: &[(f64, f64)]) -> Vec<f64> {
    let span = from - end;
    let n = (span.abs() / every).round() as usize;
    if n == 0 || span.abs() < every / 2.0 {
        return vec![end];
    }
    let step = span / n as f64;
    (0..=n).map(|i| end + step * i as f64).enumerate().filter(|&(i, s)| i == 0 || !gaps.iter().any(|&(a, b)| (a..=b).contains(&s))).map(|(_, s)| s).collect()
}
