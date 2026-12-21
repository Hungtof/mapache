use crate::props::PanelCx;
use eframe::egui::{self, Color32, Pos2, RichText, Sense, Shape, Stroke, Vec2};
use mapache_editor::module::{ConnectivityPanel, LanesPanel, PanelLane};
use mapache_editor::ActionCall;
use serde_json::json;

use crate::i18n::{tr, trc, trf};
use crate::icons;

const TURNS: &[(&str, &str, &str)] = &[
    ("reverse", "undo-2", "U-turn"),
    ("sharp_left", "move-down-left", "Sharp left"),
    ("left", "corner-up-left", "Left"),
    ("slight_left", "arrow-up-left", "Slight left"),
    ("through", "arrow-up", "Through"),
    ("slight_right", "arrow-up-right", "Slight right"),
    ("right", "corner-up-right", "Right"),
    ("sharp_right", "move-down-right", "Sharp right"),
    ("merge_to_left", "move-up-left", "Merge left"),
    ("merge_to_right", "move-up-right", "Merge right"),
    ("slide_left", "corner-left-up", "Shift left"),
    ("slide_right", "corner-right-up", "Shift right"),
];

const TURN_GRID: [[Option<&str>; 3]; 5] = [
    [Some("left"), Some("through"), Some("right")],
    [Some("sharp_left"), Some("reverse"), Some("sharp_right")],
    [Some("slight_left"), None, Some("slight_right")],
    [Some("merge_to_left"), None, Some("merge_to_right")],
    [Some("slide_left"), None, Some("slide_right")],
];

const PARKING: &[(&str, &str)] = &[("no", "None"), ("lane", "Lane"), ("street_side", "Bay"), ("half_on_kerb", "Half on curb"), ("on_kerb", "On curb")];

const RESTRICTION: &[(&str, &str)] = &[("no_parking", "No parking"), ("no_stopping", "No stopping"), ("no_standing", "No standing"), ("loading_only", "Loading only"), ("charging_only", "Charging only")];

const PARK_ACCESS: &[(&str, &str)] = &[("yes", "Anyone"), ("private", "Private"), ("no", "No one")];

const STANDING: &[(&str, &str)] = &[("parallel", "Parallel"), ("diagonal", "Diagonal"), ("perpendicular", "Perpendicular")];

const CYCLE: &[(&str, &str)] = &[("no", "None"), ("lane", "Lane"), ("track", "Track")];

pub fn turn_icon(t: &str) -> &'static str {
    TURNS.iter().find(|x| x.0 == t).map_or("circle-help", |x| x.1)
}

pub const ASPHALT: Color32 = Color32::from_rgb(51, 53, 57);
pub const BUS_RED: Color32 = Color32::from_rgb(0xa8, 0x32, 0x2c);
pub const BIKE_GREEN: Color32 = Color32::from_rgb(0x2f, 0x8a, 0x4a);

static COLOURS: std::sync::RwLock<(Color32, Color32)> = std::sync::RwLock::new((BUS_RED, BIKE_GREEN));

pub fn set_colours(bus: Color32, bike: Color32) {
    *COLOURS.write().unwrap_or_else(|e| e.into_inner()) = (bus, bike);
}

fn colours() -> (Color32, Color32) {
    *COLOURS.read().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Strip {
    Lane(&'static str, usize),
    Bike(usize, bool),
    Park(usize, u8, u8),
    Shoulder(usize),
}

pub(crate) const SHOULDER_M: f32 = 1.5;

pub(crate) fn park_code(kind: Option<&str>, orientation: Option<&str>) -> Option<(u8, u8)> {
    let place = match kind? {
        "lane" | "shoulder" | "yes" => 0,
        "half_on_kerb" => 1,
        "street_side" => 2,
        "on_kerb" => 3,
        _ => return None,
    };
    let how = match orientation {
        Some("diagonal") => 1,
        Some("perpendicular") => 2,
        _ => 0,
    };
    Some((place, how))
}

pub(crate) fn parks_of(l: &mapache_mod_lanes::tags::Lanes) -> [Option<(u8, u8)>; 2] {
    [0, 1].map(|i| park_code(l.parking[i].kind.as_deref(), l.parking[i].orientation.as_deref()))
}

pub(crate) fn park_depth(how: u8) -> f32 {
    mapache_mod_lanes::tags::parking_depth([None, Some("diagonal"), Some("perpendicular")][how.min(2) as usize])
}

pub(crate) use mapache_mod_lanes::tags::BIKE_M;

impl Strip {
    pub(crate) fn width_m(self, metres_of: &dyn Fn(&str, usize) -> Option<f32>, cycle_w: [Option<f32>; 2], park_w: [Option<f32>; 2], shoulder_w: [Option<f32>; 2], default_m: f32) -> f32 {
        match self {
            Strip::Lane(d, i) => metres_of(d, i).unwrap_or(default_m),
            Strip::Bike(s, _) => cycle_w[s].unwrap_or(BIKE_M),
            Strip::Park(s, _, how) => park_w[s].unwrap_or_else(|| park_depth(how)),
            Strip::Shoulder(s) => shoulder_w[s].unwrap_or(SHOULDER_M),
        }
    }
    fn dir(self) -> &'static str {
        match self {
            Strip::Lane(d, _) => d,
            Strip::Bike(..) => "bike",
            Strip::Park(..) => "park",
            Strip::Shoulder(..) => "shoulder",
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn strips(
    oneway: i8,
    forward: usize,
    backward: usize,
    both_ways: u32,
    cycle: &[Option<String>; 2],
    park: [Option<(u8, u8)>; 2],
    protected: [bool; 2],
    shoulder: [bool; 2],
    left_hand: bool,
) -> Vec<Strip> {
    let bike = |s: usize| match cycle[s].as_deref() {
        Some("lane") => Some(Strip::Bike(s, false)),
        Some("track") => Some(Strip::Bike(s, true)),
        _ => None,
    };
    let against: Vec<Strip> = if oneway <= 0 { (0..backward).rev().map(|i| Strip::Lane("backward", i)).collect() } else { vec![] };
    let along: Vec<Strip> = if oneway >= 0 { (0..forward).map(|i| Strip::Lane("forward", i)).collect() } else { vec![] };
    let centre = (0..both_ways).map(|_| Strip::Lane("both_ways", 0));
    let mut v: Vec<Strip> = Vec::new();
    if shoulder[0] {
        v.push(Strip::Shoulder(0));
    }
    if protected[0] {
        v.extend(bike(0));
        v.extend(park[0].map(|(p, h)| Strip::Park(0, p, h)));
    } else {
        v.extend(park[0].map(|(p, h)| Strip::Park(0, p, h)));
        v.extend(bike(0));
    }
    if left_hand {
        v.extend(along);
        v.extend(centre);
        v.extend(against);
    } else {
        v.extend(against);
        v.extend(centre);
        v.extend(along);
    }
    if protected[1] {
        v.extend(park[1].map(|(p, h)| Strip::Park(1, p, h)));
        v.extend(bike(1));
    } else {
        v.extend(bike(1));
        v.extend(park[1].map(|(p, h)| Strip::Park(1, p, h)));
    }
    if shoulder[1] {
        v.push(Strip::Shoulder(1));
    }
    v
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mark {
    None,
    Dashed,
    White,
    Yellow,
}

pub(crate) fn mark(a: Option<Strip>, b: Option<Strip>) -> Mark {
    match (a, b) {
        (None, Some(Strip::Park(_, p, _))) | (Some(Strip::Park(_, p, _)), None) if p >= 2 => Mark::None,
        (None, Some(Strip::Shoulder(..))) | (Some(Strip::Shoulder(..)), None) => Mark::None,
        (Some(Strip::Shoulder(..)), _) | (_, Some(Strip::Shoulder(..))) => Mark::White,
        (Some(Strip::Park(..)), _) | (_, Some(Strip::Park(..))) => Mark::White,
        (Some(Strip::Bike(_, true)), Some(_)) | (Some(_), Some(Strip::Bike(_, true))) => Mark::None,
        (None, _) | (_, None) | (Some(Strip::Bike(..)), _) | (_, Some(Strip::Bike(..))) => Mark::White,
        (Some(x), Some(y)) if x.dir() == y.dir() && x.dir() != "both_ways" => Mark::Dashed,
        _ => Mark::Yellow,
    }
}

pub(crate) fn divider_lines(divider: Option<&str>, centre_lane: bool, left_of_centre: bool) -> Vec<(f32, bool)> {
    if centre_lane {
        return if left_of_centre { vec![(-1.1, false), (1.1, true)] } else { vec![(-1.1, true), (1.1, false)] };
    }
    match divider {
        Some("no") => vec![],
        Some("dashed_line") => vec![(0.0, true)],
        Some("double_solid_line") => vec![(-1.1, false), (1.1, false)],
        Some("solid_dashed") => vec![(-1.1, false), (1.1, true)],
        Some("dashed_solid") => vec![(-1.1, true), (1.1, false)],
        _ => vec![(0.0, false)],
    }
}

fn may_change<'a>(from: Option<Strip>, to: Option<Strip>, change: impl Fn(&str, usize) -> Option<&'a str>) -> bool {
    match (from, to) {
        (Some(Strip::Lane(d, i)), Some(Strip::Lane(_, j))) => {
            let c = change(d, i).unwrap_or("");
            !(c == "no" || (i < j && c == "not_right") || (i > j && c == "not_left"))
        }
        _ => true,
    }
}

pub(crate) fn change_lines<'a>(a: Option<Strip>, b: Option<Strip>, change: impl Fn(&str, usize) -> Option<&'a str> + Copy, cycle: impl Fn(&str, usize) -> bool) -> Vec<(f32, bool)> {
    let is = |s: Option<Strip>, f: &dyn Fn(&str, usize) -> bool| matches!(s, Some(Strip::Lane(d, i)) if f(d, i));
    let said = |d: &str, i: usize| change(d, i).is_some_and(|c| !c.is_empty());
    if (is(a, &cycle) || is(b, &cycle)) && !is(a, &said) && !is(b, &said) {
        return vec![(0.0, false)];
    }
    match (may_change(a, b, change), may_change(b, a, change)) {
        (true, true) => vec![(0.0, true)],
        (false, false) => vec![(0.0, false)],
        (ab, ba) => vec![(-1.1, ab), (1.1, ba)],
    }
}

fn pick_key(way: &str) -> egui::Id {
    egui::Id::unique(("lanes_pick", way))
}

pub fn picked(ctx: &egui::Context, way: &str) -> Option<(String, usize)> {
    ctx.data(|d| d.get_temp(pick_key(way))).flatten()
}

pub fn set_picked(ctx: &egui::Context, way: &str, lane: Option<(String, usize)>) {
    ctx.data_mut(|d| d.insert_temp(pick_key(way), lane));
}

pub(crate) fn metres_in(l: &mapache_mod_lanes::tags::Lanes) -> impl Fn(&str, usize) -> Option<f32> + '_ {
    move |d, i| if d == "both_ways" { None } else { l.dir(d).get(i).and_then(|x| if l.cycle_path { x.said_metres() } else { x.metres() }) }
}

pub fn centre_shift(l: &mapache_mod_lanes::tags::Lanes, default_m: f32) -> f32 {
    let Some(pl) = l.placement else { return 0.0 };
    let (strips, edges) = laid(l, default_m);
    for (i, s) in strips.iter().enumerate() {
        let (x, w) = (edges[i], edges[i + 1] - edges[i]);
        if *s == Strip::Lane(pl.dir, pl.lane) {
            let (left, right) = if pl.dir == "backward" { (x + w, x) } else { (x, x + w) };
            let on = match pl.at {
                -1 => left,
                0 => x + w / 2.0,
                _ => right,
            };
            return -on;
        }
    }
    0.0
}

pub(crate) fn laid(l: &mapache_mod_lanes::tags::Lanes, default_m: f32) -> (Vec<Strip>, Vec<f32>) {
    let strips = strips(l.oneway, l.forward.len(), l.backward.len(), l.both_ways, &l.cycle_beside(), parks_of(l), l.cycle_protected_by_parking, l.shoulder, l.left_hand);
    let m = metres_in(l);
    let park_w = [l.parking[0].width, l.parking[1].width];
    let widths: Vec<f32> = strips.iter().map(|s| s.width_m(&m, l.cycle_width, park_w, l.shoulder_width, default_m)).collect();
    let mut raw = vec![0.0f32];
    for w in &widths {
        raw.push(raw.last().unwrap() + w);
    }
    let mut cw_lo = f32::MAX;
    let mut cw_hi = f32::MIN;
    for (i, s) in strips.iter().enumerate() {
        let (a, b) = (raw[i], raw[i + 1]);
        match *s {
            Strip::Lane(..) | Strip::Bike(_, false) | Strip::Park(_, 0, _) => {
                cw_lo = cw_lo.min(a);
                cw_hi = cw_hi.max(b);
            }
            Strip::Park(side, 1, _) => {
                let mid = (a + b) / 2.0;
                if side == 0 {
                    cw_lo = cw_lo.min(mid);
                    cw_hi = cw_hi.max(b);
                } else {
                    cw_lo = cw_lo.min(a);
                    cw_hi = cw_hi.max(mid);
                }
            }
            _ => {}
        }
    }
    let centre = if cw_lo < cw_hi { (cw_lo + cw_hi) / 2.0 } else { raw.last().copied().unwrap_or(0.0) / 2.0 };
    let edges: Vec<f32> = raw.into_iter().map(|e| e - centre).collect();
    (strips, edges)
}

fn divider_at(strips: &[Strip], edges: &[f32]) -> Option<f32> {
    let span = |dir: &str| {
        strips.iter().enumerate().filter(|(_, s)| matches!(s, Strip::Lane(d, _) if *d == dir)).fold(None, |acc: Option<(f32, f32)>, (i, _)| {
            Some(acc.map_or((edges[i], edges[i + 1]), |(a, b)| (a.min(edges[i]), b.max(edges[i + 1]))))
        })
    };
    let (f, b) = (span("forward")?, span("backward")?);
    Some(if b.1 <= f.0 + 1e-3 { (b.1 + f.0) / 2.0 } else { (f.1 + b.0) / 2.0 })
}

fn centre_line(l: &mapache_mod_lanes::tags::Lanes, default_m: f32) -> Option<f32> {
    let (s, e) = laid(l, default_m);
    Some(divider_at(&s, &e)? + centre_shift(l, default_m))
}

fn placement_for(l: &mapache_mod_lanes::tags::Lanes, default_m: f32, target: f32) -> Option<(&'static str, usize, i8)> {
    let (strips, edges) = laid(l, default_m);
    let div = divider_at(&strips, &edges)?;
    for (k, s) in strips.iter().enumerate() {
        let Strip::Lane(dir, lane) = *s else { continue };
        if dir == "both_ways" {
            continue;
        }
        let (x, w) = (edges[k], edges[k + 1] - edges[k]);
        let (left, right) = if dir == "backward" { (x + w, x) } else { (x, x + w) };
        for (at, on) in [(-1i8, left), (0, x + w / 2.0), (1, right)] {
            if (div - on - target).abs() < 0.05 {
                return Some((dir, lane, at));
            }
        }
    }
    None
}

fn straight_centre(ds: &mapache_core::DataSet, way: &str) -> Option<(&'static str, usize, i8)> {
    use mapache_core::Prim;
    let w = ds.find_way(way.trim_start_matches('w').parse().ok()?)?;
    let mine = mapache_mod_lanes::tags::read(ds, w);
    let my_m = mapache_mod_lanes::lane_width_for(ds, w, &mine);
    let now = centre_line(&mine, my_m)?;
    let nodes = &ds.way(w).nodes;
    for (end, first) in [(nodes[0], true), (*nodes.last()?, false)] {
        let others: Vec<_> = ds.ways_of(end).filter(|&o| o != w && ds.is_live(Prim::Way(o)) && mapache_mod_lanes::is_road(ds, o)).collect();
        let [o] = others[..] else { continue };
        let theirs = mapache_mod_lanes::tags::read(ds, o);
        if !theirs.tagged {
            continue;
        }
        let Some(c) = centre_line(&theirs, mapache_mod_lanes::lane_width_for(ds, o, &theirs)) else { continue };
        let on = &ds.way(o).nodes;
        let same = if first { on.last() == Some(&end) } else { on.first() == Some(&end) };
        let target = if same { c } else { -c };
        if (now - target).abs() < 0.05 {
            continue;
        }
        if let Some(p) = placement_for(&mine, my_m, target) {
            return Some(p);
        }
    }
    None
}

pub(crate) const ZEBRA_M: f32 = 3.0;

pub const ZEBRA_NEAR_M: f32 = 25.0;

pub(crate) fn usual_cycle_dir(oneway: i8, left_hand: bool, side: usize) -> i8 {
    match oneway {
        0 => {
            let along_on_right = !left_hand;
            if (side == 1) == along_on_right { 1 } else { -1 }
        }
        o => o,
    }
}

const MODE_NAMES: [&str; 5] = ["Everyone", "Motor vehicles", "Lorries", "Taxis", "Bicycles"];

fn lane_of<'a>(p: &'a LanesPanel, dir: &str, i: usize) -> Option<&'a PanelLane> {
    match dir {
        "backward" => p.backward.get(i),
        "forward" => p.forward.get(i),
        _ => None,
    }
}

fn sides(ui: &mut egui::Ui, m: f32, label: &str, mut cell: impl FnMut(&mut egui::Ui, usize, f32)) {
    ui.horizontal(|ui| {
        let w = ((ui.available_width() - m - 2.0 * ui.spacing().item_spacing.x) / 2.0).max(ui.spacing().combo_width * 0.75);
        ui.push_id(0, |ui| cell(ui, 0, w));
        let h = ui.spacing().interact_size.y;
        ui.allocate_ui_with_layout(Vec2::new(m, h), egui::Layout::centered_and_justified(egui::Direction::TopDown), |ui| ui.label(crate::ui::field_label(label)));
        ui.push_id(1, |ui| cell(ui, 1, w));
    });
}

fn middle_width(ui: &egui::Ui, labels: &[&str]) -> f32 {
    crate::ui::col_width(ui, labels, false) + 2.0 * crate::theme::space::S
}

fn pick_combo(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, w: f32, blank: bool, now: Option<&str>, options: &[(&str, &str)]) -> Option<Option<String>> {
    let names: Vec<(&str, egui::WidgetText)> = options.iter().map(|(v, n)| (*v, tr(n).into())).collect();
    let combo = crate::ui::ValueCombo::new(id, now).width(w);
    if blank { combo.blank() } else { combo }.show(ui, &names)
}

pub fn show(ui: &mut egui::Ui, p: &LanesPanel, ds: &mapache_core::DataSet, summary: &str, cx: &mut PanelCx) {
    let out = &mut *cx.out;
    let key = pick_key(&p.way);
    let mut pick: Option<(String, usize)> = ui.data(|d| d.get_temp(key)).flatten();
    let call = |dir: &str, k: &str, lane: Option<usize>, v: Option<String>| ActionCall::new(&p.action, json!({ "way": p.way, "direction": dir, "key": k, "lane": lane, "value": v }));

    let (nf, nb, nc) = if p.tagged { (p.forward.len(), p.backward.len(), p.both_ways) } else { (0, 0, 0) };
    let counted = |lanes: &[PanelLane]| if p.tagged { lanes.iter().filter(|l| !l.uncounted).count() } else { 0 };
    let (cf, cb) = (counted(&p.forward), counted(&p.backward));
    let shared = p.tagged && p.oneway == 0 && nf + nb == 0 && nc == 1;
    let park = [0, 1].map(|i| park_code(p.parking[i].kind.as_deref(), p.parking[i].orientation.as_deref()));
    let park_w = [p.parking[0].width, p.parking[1].width];
    let strips = strips(p.oneway, nf, nb, nc, &p.cycle_beside, park, p.cycle_protected_by_parking, p.shoulder, p.left_hand);
    if p.left_hand {
        ui.label(crate::theme::hint(tr("Traffic drives on the left here.")));
    }
    let ats = [(-1i8, "left_of", trc("placement", "Left edge")), (0, "middle_of", trc("placement", "Middle")), (1, "right_of", trc("placement", "Right edge"))];
    let now = p.placement.as_ref().map(|(d, i, at)| (d.clone(), *i, *at));
    let name = |x: &Option<(String, usize, i8)>| match x {
        None => tr("Middle of the road").to_string(),
        Some((d, i, at)) => format!("{}{} · {}", icons::icon(if d == "backward" { "arrow-down" } else { "arrow-up" }), i + 1, ats.iter().find(|a| a.0 == *at).map_or("", |a| a.2)),
    };
    let selected_place_text = if p.placement_transition && now.is_none() { tr("Transition").to_string() } else { name(&now) };
    let put_place = |v: &Option<(String, usize, i8)>| {
        let value = v.as_ref().map(|(_, _, at)| ats.iter().find(|a| a.0 == *at).map_or("middle_of", |a| a.1).to_string());
        let (d, i) = v.as_ref().map_or(("forward".to_string(), None), |(d, i, _)| (d.clone(), Some(*i)));
        call(&d, "placement", i, value)
    };
    let any_lane = p.tagged && !p.cycle_path && nf + nb + nc as usize > 0;
    if any_lane {
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::ui::field_label(tr("The way runs along"))).on_hover_text("placement");
            let mut pick_trans = p.placement_transition && now.is_none();
            let mut pick = now.clone();
            crate::ui::select(("lanes_placement", p.way.as_str())).selected_text(selected_place_text).show_ui(ui, |ui| {
                if ui.selectable_label(!pick_trans && pick.is_none(), name(&None)).clicked() {
                    pick_trans = false;
                    pick = None;
                }
                if ui.selectable_label(pick_trans, tr("Transition")).clicked() {
                    pick_trans = true;
                    pick = None;
                }
                let dirs: &[&str] = match p.oneway {
                    0 => &["forward", "backward"],
                    1 => &["forward"],
                    _ => &["backward"],
                };
                for &d in dirs {
                    for i in 0..if d == "backward" { p.backward.len() } else { p.forward.len() } {
                        for at in [-1i8, 0, 1] {
                            let v = Some((d.to_string(), i, at));
                            let label = name(&v);
                            if ui.selectable_label(!pick_trans && pick == v, label).clicked() {
                                pick_trans = false;
                                pick = v;
                            }
                        }
                    }
                }
            });
            if pick_trans && !(p.placement_transition && now.is_none()) {
                out.push(call("forward", "placement", None, Some("transition".into())));
            } else if !pick_trans && (pick != now || p.placement_transition) {
                out.push(put_place(&pick));
            }
            if !p.placement_transition && now.is_none() {
                ui.label(egui::RichText::new(tr("not tagged")).weak())
                    .on_hover_text(tr("No placement tag is set; the way defaults to the middle of the road."));
            }
        });
        if let Some((d, i, at)) = straight_centre(ds, &p.way) {
            let value = ats.iter().find(|a| a.0 == at).map_or("middle_of", |a| a.1).to_string();
            let tip = trf("Sets where its way runs ({place}) so its center line meets the next road's", &[("place", &name(&Some((d.to_string(), i, at))))]);
            if ui.button(icons::with("align-center-vertical", tr("Keep the center line straight"))).on_hover_text(tip).clicked() {
                out.push(call(d, "placement", Some(i), Some(value)));
            }
        }
    }
    let w = ui.available_width();
    let metres_of = |d: &str, i: usize| lane_of(p, d, i).and_then(|l| l.width.or((l.cycle && !p.cycle_path).then_some(BIKE_M)));
    if any_lane {
        ui.add_space(crate::theme::space::S);
        let total_w: f32 = strips.iter().map(|s| s.width_m(&metres_of, p.cycle_width, park_w, p.shoulder_width, p.lane_width)).sum::<f32>().max(1.0);
        let unit = w / total_w;
        let mut x = ui.available_rect_before_wrap().left();
        let mut lanes: Vec<(&str, usize, f32, f32)> = Vec::new();
        for s in &strips {
            let sw = unit * s.width_m(&metres_of, p.cycle_width, park_w, p.shoulder_width, p.lane_width);
            if let Strip::Lane(d, i) = *s {
                lanes.push((d, i, x, x + sw));
            }
            x += sw;
        }
        let dirs: &[&str] = match p.oneway {
            0 => &["forward", "backward"],
            1 => &["forward"],
            _ => &["backward"],
        };
        let at_x = |v: &Option<(String, usize, i8)>| -> Option<f32> {
            match v {
                None => Some((lanes.iter().map(|l| l.2).fold(f32::MAX, f32::min) + lanes.iter().map(|l| l.3).fold(f32::MIN, f32::max)) / 2.0),
                Some((d, i, at)) => lanes.iter().find(|l| l.0 == d && l.1 == *i).map(|&(_, _, l, r)| match (at, d == "backward") {
                    (0, _) => (l + r) / 2.0,
                    (-1, false) | (1, true) => l,
                    _ => r,
                }),
            }
        };
        let mut places: Vec<(Option<(String, usize, i8)>, f32)> = Vec::new();
        let mut add = |v: Option<(String, usize, i8)>| {
            if let Some(x) = at_x(&v)
                && !places.iter().any(|q| (q.1 - x).abs() < 1.0)
            {
                places.push((v, x));
            }
        };
        add(None);
        for &(d, i, _, _) in &lanes {
            if dirs.contains(&d) {
                for at in [-1i8, 0, 1] {
                    add(Some((d.to_string(), i, at)));
                }
            }
        }
        if places.len() > 1 {
            let (row, resp) = ui.allocate_exact_size(Vec2::new(w, 12.0), Sense::click());
            let now_x = at_x(&now);
            let pointed = resp.hover_pos().and_then(|q| places.iter().filter(|pl| (pl.1 - q.x).abs() <= 8.0).min_by(|a, b| (a.1 - q.x).abs().total_cmp(&(b.1 - q.x).abs())));
            let painter = ui.painter_at(row.expand(1.0));
            let v = ui.visuals();
            for (_, x) in &places {
                let on = now_x.is_some_and(|n| (n - x).abs() < 1.0);
                let hot = pointed.is_some_and(|q| q.1 == *x);
                let x = x.clamp(row.left() + 5.0, row.right() - 5.0);
                let tri = vec![egui::pos2(x - 5.0, row.top() + 1.0), egui::pos2(x + 5.0, row.top() + 1.0), egui::pos2(x, row.bottom() - 1.0)];
                let fill = if on { v.strong_text_color() } else if hot { v.weak_text_color() } else { egui::Color32::TRANSPARENT };
                let edge = if on { v.strong_text_color() } else { v.weak_text_color() };
                painter.add(egui::Shape::convex_polygon(tri, fill, egui::Stroke::new(1.0, edge)));
            }
            if let Some((value, _)) = pointed {
                let resp = resp.on_hover_text(name(value));
                if resp.clicked() && value != &now {
                    out.push(put_place(value));
                }
            }
        }
    }
    let h = 96.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, h), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 3.0, crate::ui::diagram::asphalt(ui));
    if !p.tagged {
        let hatch = egui::Stroke::new(1.0, crate::ui::diagram::marking_white().gamma_multiply(0.15));
        let step = 10.0;
        let mut x = rect.left() - rect.height();
        while x < rect.right() {
            painter.line_segment([egui::pos2(x, rect.bottom()), egui::pos2(x + rect.height(), rect.top())], hatch);
            x += step;
        }
    }
    let total_w: f32 = strips.iter().map(|s| s.width_m(&metres_of, p.cycle_width, park_w, p.shoulder_width, p.lane_width)).sum::<f32>().max(1.0);
    let unit = rect.width() / total_w;
    let white = crate::ui::diagram::marking_white();
    let yellow = crate::ui::diagram::marking_yellow();
    let centre_ink = if p.yellow_centre { yellow } else { white };
    let mut x = rect.left();
    for (k, strip) in strips.iter().enumerate() {
        let r = egui::Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(unit * strip.width_m(&metres_of, p.cycle_width, park_w, p.shoulder_width, p.lane_width), h));
        x = r.right();
        let line = [egui::pos2(r.left(), r.top() + 4.0), egui::pos2(r.left(), r.bottom() - 4.0)];
        match mark(k.checked_sub(1).map(|j| strips[j]), Some(*strip)) {
            _ if k == 0 => {}
            Mark::Dashed | Mark::Yellow if p.markings == Some(false) => {}
            Mark::Dashed => {
                for (dx, dashed) in change_lines(k.checked_sub(1).map(|j| strips[j]), Some(*strip), |d, i| lane_of(p, d, i).map(|l| l.change.as_str()), |d, i| !p.cycle_path && lane_of(p, d, i).is_some_and(|l| l.cycle)) {
                    let line = line.map(|q| q + Vec2::new(dx * 2.0, 0.0));
                    if dashed {
                        painter.extend(Shape::dashed_line(&line, Stroke::new(1.5, white), 8.0, 6.0));
                    } else {
                        painter.line_segment(line, Stroke::new(1.5, white));
                    }
                }
            }
            Mark::White => {
                let bike_side = match (k.checked_sub(1).map(|j| strips[j]), *strip) {
                    (Some(Strip::Bike(s, false)), _) | (_, Strip::Bike(s, false)) => Some(s),
                    _ => None,
                };
                if bike_side.is_some_and(|s| p.cycle_advisory[s]) {
                    painter.extend(Shape::dashed_line(&line, Stroke::new(1.5, white), 6.0, 6.0));
                } else {
                    painter.line_segment(line, Stroke::new(1.5, white));
                }
            }
            Mark::Yellow => {
                if p.split_guessed {
                    painter.extend(Shape::dashed_line(&line, Stroke::new(1.5, centre_ink.gamma_multiply(0.55)), 4.0, 4.0));
                } else {
                    let left_of_centre = matches!(*strip, Strip::Lane("both_ways", _));
                    let divider = p.divider.as_deref().or(p.cycle_path.then_some("dashed_line"));
                    for (dx, dashed) in divider_lines(divider, p.both_ways > 0, left_of_centre) {
                        let line = line.map(|q| q + Vec2::new(dx * 2.0, 0.0));
                        if dashed {
                            painter.extend(Shape::dashed_line(&line, Stroke::new(2.0, centre_ink), 8.0, 6.0));
                        } else {
                            painter.line_segment(line, Stroke::new(2.0, centre_ink));
                        }
                    }
                }
            }
            Mark::None => {}
        }
        if let Strip::Shoulder(side) = *strip {
            painter.rect_filled(r, 0.0, Color32::from_rgb(72, 74, 80));
            let tip = if side == 0 { tr("Shoulder on the left") } else { tr("Shoulder on the right") };
            ui.interact(r, ui.scope_id().with(("shoulder", k)), Sense::hover()).on_hover_text(tip);
            continue;
        }
        if let Strip::Park(side, place, how) = *strip {
            painter.rect_filled(r, 0.0, if place == 3 { Color32::from_gray(88) } else { Color32::from_gray(70) });
            let n = (h / 12.0) as i32;
            for i in 1..n {
                let y = r.top() + h * i as f32 / n as f32;
                let slant = if how == 1 { r.width() * 0.5 } else { 0.0 };
                painter.line_segment([egui::pos2(r.left(), y), egui::pos2(r.right(), y - slant)], Stroke::new(1.0, Color32::from_white_alpha(120)));
            }
            painter.text(r.center(), egui::Align2::CENTER_CENTER, "P", egui::FontId::proportional((r.width() * 0.6).clamp(9.0, 16.0)), white);
            let tip = if side == 0 { tr("Parking on the left") } else { tr("Parking on the right") };
            ui.interact(r, ui.scope_id().with(("park", k)), Sense::hover()).on_hover_text(tip);
            continue;
        }
        let Strip::Lane(dir, index) = *strip else {
            let Strip::Bike(side, track) = *strip else { unreachable!() };
            let g = if track { r.shrink2(Vec2::new(3.0, 0.0)) } else { r };
            painter.rect_filled(g, 2.0, colours().1.gamma_multiply(0.75));
            let font = egui::FontId::proportional((r.width() * 0.7).min(18.0));
            painter.text(r.center(), egui::Align2::CENTER_CENTER, icons::icon("bike"), font, white);
            let tip = match (side, track) {
                (0, false) => tr("Bike lane on the left"),
                (0, true) => tr("Bike track on the left"),
                (_, false) => tr("Bike lane on the right"),
                (_, true) => tr("Bike track on the right"),
            };
            ui.interact(r, ui.scope_id().with(("bike", k)), Sense::hover()).on_hover_text(tip);
            continue;
        };
        let lane = lane_of(p, dir, index);
        if lane.is_some_and(|l| l.bus) {
            painter.rect_filled(r.shrink2(Vec2::new(1.0, 0.0)), 0.0, colours().0.gamma_multiply(0.8));
            painter.text(egui::pos2(r.center().x, r.top() + 10.0), egui::Align2::CENTER_CENTER, "Bus", egui::FontId::proportional(10.0), white);
        } else if lane.is_some_and(|l| l.bus_conditional) {
            let tint = colours().0.gamma_multiply(0.55);
            painter.rect_filled(egui::Rect::from_min_max(r.min, egui::pos2(r.left() + 4.0, r.bottom())), 0.0, tint);
            painter.rect_filled(egui::Rect::from_min_max(egui::pos2(r.right() - 4.0, r.top()), r.max), 0.0, tint);
            painter.text(egui::pos2(r.center().x, r.top() + 10.0), egui::Align2::CENTER_CENTER, "Bus", egui::FontId::proportional(10.0), white);
        } else if lane.is_some_and(|l| l.hov) {
            painter.rect_filled(r.shrink2(Vec2::new(1.0, 0.0)), 0.0, Color32::from_rgb(53, 92, 133).gamma_multiply(0.75));
            painter.text(egui::pos2(r.center().x, r.top() + 10.0), egui::Align2::CENTER_CENTER, icons::icon("diamond"), egui::FontId::proportional(10.0), white);
        } else if lane.is_some_and(|l| l.taxi) {
            painter.rect_filled(r.shrink2(Vec2::new(1.0, 0.0)), 0.0, Color32::from_rgb(160, 128, 42).gamma_multiply(0.75));
            painter.text(egui::pos2(r.center().x, r.top() + 10.0), egui::Align2::CENTER_CENTER, "Taxi", egui::FontId::proportional(10.0), white);
        }
        let cycle = lane.is_some_and(|l| l.cycle);
        if cycle {
            painter.rect_filled(r, 2.0, colours().1.gamma_multiply(0.75));
        }
        let resp = ui.interact(r, ui.scope_id().with(("lane", k)), Sense::click());
        let picked = pick.as_ref().is_some_and(|(d, i)| d == dir && *i == index);
        if picked {
            painter.rect_stroke(r.shrink(2.0), 3.0, Stroke::new(2.0, crate::ui::diagram::selection_on_dark()), egui::StrokeKind::Inside);
        } else if resp.hovered() {
            painter.rect_filled(r.shrink(2.0), 3.0, Color32::from_white_alpha(14));
        }
        let down = dir == "backward";
        let mut names: Vec<&str> = if dir == "both_ways" { vec!["arrow-up-down"] } else { lane.map(|l| l.turns.iter().map(|t| turn_icon(t)).collect()).unwrap_or_default() };
        if down {
            names.reverse();
        }
        let size = if names.len() > 2 { 15.0 } else { 20.0 };
        let font = egui::FontId::proportional(size);
        let total = names.len() as f32 * size;
        for (j, name) in names.iter().enumerate() {
            let g = painter.layout_no_wrap(icons::icon(name), font.clone(), white);
            let c = egui::pos2(r.center().x - total / 2.0 + size * (j as f32 + 0.5), r.center().y);
            if down {
                painter.add(crate::theme::turned(g, c, std::f32::consts::PI, white));
            } else {
                painter.galley(c - g.size() / 2.0, g, white);
            }
        }
        if cycle && names.is_empty() {
            let font = egui::FontId::proportional((r.width() * 0.7).min(18.0));
            painter.text(r.center(), egui::Align2::CENTER_CENTER, icons::icon("bike"), font, white);
        } else if names.is_empty() {
            painter.circle_filled(r.center(), 2.0, Color32::from_white_alpha(90));
        }
        if lane.is_some_and(|l| l.conditional) {
            painter.text(egui::pos2(r.center().x, r.bottom() - 10.0), egui::Align2::CENTER_CENTER, icons::icon("clock"), egui::FontId::proportional(12.0), white);
        } else if lane.is_some_and(|l| l.access.iter().any(|v| !v.is_empty())) {
            painter.text(egui::pos2(r.center().x, r.bottom() - 10.0), egui::Align2::CENTER_CENTER, icons::icon("shield-alert"), egui::FontId::proportional(12.0), white);
        }
        let tip = match dir {
            "both_ways" => tr("Center lane, both ways").to_string(),
            "backward" => trf("Lane {n} against the way", &[("n", &(index + 1))]),
            _ => trf("Lane {n} along the way", &[("n", &(index + 1))]),
        };
        if resp.on_hover_text(tip).clicked() && dir != "both_ways" {
            pick = if picked { None } else { Some((dir.to_string(), index)) };
        }
    }
    if !p.tagged {
        let size = Vec2::new((rect.width() * 0.5).max(ui.spacing().combo_width), ui.spacing().interact_size.y);
        let mut over = ui.new_child(egui::UiBuilder::new().max_rect(egui::Rect::from_center_size(rect.center(), size)).layout(egui::Layout::centered_and_justified(egui::Direction::LeftToRight)));
        let add = over.add(egui::Button::new(icons::with("plus", tr("Add lanes"))));
        if add.clicked() {
            let total = if p.oneway == 0 { "2" } else { "1" };
            out.push(ActionCall::new(&p.action, json!({ "way": p.way, "key": "total", "value": total })));
        }
    }

    let unset = !p.tagged;
    let count = |ui: &mut egui::Ui, dir: &str, n: usize, out: &mut Vec<ActionCall>| -> egui::Response {
        let id = egui::Id::unique(("lanes_count", p.way.as_str(), dir));
        let mut v: i64 = ui.data(|d| d.get_temp(id)).unwrap_or(n as i64);
        let not_set = tr("not set");
        let r = ui.add(crate::theme::Number::new(&mut v).range(0..=mapache_mod_lanes::tools::MAX as i64).speed(0.05).formatter(move |x, _| if unset && x == 0.0 { not_set.to_string() } else { format!("{}", x as i64) }));
        if r.dragged() {
            ui.data_mut(|d| d.insert_temp(id, v));
        } else {
            ui.data_mut(|d| d.remove::<i64>(id));
            if (r.changed() || r.drag_stopped()) && v != n as i64 {
                out.push(call(dir, "count", None, Some(v.to_string())));
            }
        }
        r
    };
    let bike_way = |side: usize| matches!(p.cycle[side].as_deref(), Some("lane" | "track"));
    let bikes = |ui: &mut egui::Ui, m: f32, out: &mut Vec<ActionCall>| {
        let name = |side: usize| if side == 0 { "left" } else { "right" };
        sides(ui, m, tr("Bike lanes"), |ui, side, w| {
            let now = p.cycle[side].as_deref();
            if let Some(pick) = pick_combo(ui, ("lanes_bike", side), w, true, now, CYCLE) {
                out.push(ActionCall::new(&p.action, json!({ "way": p.way, "key": "cycle", "side": name(side), "value": pick })));
            }
        });
        if bike_way(0) || bike_way(1) {
            sides(ui, m, "", |ui, side, w| {
                if !bike_way(side) {
                    ui.add_space(w);
                    return;
                }
                let usual = usual_cycle_dir(p.oneway, p.left_hand, side);
                let now = match p.cycle_oneway[side] {
                    None => "1",
                    Some(0) => "0",
                    Some(v) if v == usual => "1",
                    Some(_) => "-1",
                };
                let ways = [("1", "With traffic"), ("-1", "Against traffic"), ("0", "Both ways")];
                if let Some(Some(pick)) = pick_combo(ui, ("lanes_bike_way", side), w, false, Some(now), &ways) {
                    let value = match pick.as_str() {
                        "-1" => Some((-usual).to_string()),
                        "0" => Some("0".to_string()),
                        _ => None,
                    };
                    out.push(ActionCall::new(&p.action, json!({ "way": p.way, "key": "cycle_oneway", "side": name(side), "value": value })));
                }
            });
        }
    };
    let lane_picked = p.tagged && pick.as_ref().is_some_and(|(d, i)| lane_of(p, d, *i).is_some());
    if !lane_picked {
        ui.add_space(crate::theme::space::S);
        ui.horizontal(|ui| {
            ui.label(crate::ui::field_label(tr("One way")));
            if let Some(on) = crate::ui::segmented_pick(ui, p.oneway != 0, &[(false, tr("No")), (true, tr("Yes"))]) {
                out.push(ActionCall::new(&p.action, json!({ "way": p.way, "key": "oneway", "value": if on { "yes" } else { "no" } })));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(crate::theme::hint(crate::i18n::tr_msg(summary))));
        });
        let m = middle_width(ui, &[tr("Lanes"), tr("Bike lanes"), tr("Parking"), tr("Restriction"), tr("Fee"), tr("Max stay"), tr("Who")]);
        ui.separator();
        match p.oneway {
            1 | -1 => {
                ui.horizontal(|ui| {
                    ui.label(crate::ui::field_label(tr("Lanes")));
                    let (dir, n) = if p.oneway == 1 { ("forward", cf) } else { ("backward", cb) };
                    count(ui, dir, n, out);
                });
            }
            _ => {
                let along = ("forward", "arrow-up", cf, tr("Along the way"));
                let against = ("backward", "arrow-down", cb, tr("Against the way"));
                let order = if p.left_hand { [along, against] } else { [against, along] };
                sides(ui, m, tr("Lanes"), |ui, side, w| {
                    let (dir, icon, n, name) = order[side];
                    let layout = if side == 0 { egui::Layout::left_to_right(egui::Align::Center) } else { egui::Layout::right_to_left(egui::Align::Center) };
                    let (cell, _) = ui.allocate_exact_size(Vec2::new(w, ui.spacing().interact_size.y), Sense::hover());
                    ui.scope_builder(egui::UiBuilder::new().max_rect(cell).layout(layout), |ui| {
                        ui.label(icons::icon(icon)).on_hover_text(name);
                        count(ui, dir, n, out).on_hover_text(name);
                    });
                });
            }
        }
        if p.split_guessed && p.tagged && p.oneway == 0 {
            ui.horizontal_wrapped(|ui| {
                crate::ui::notice(ui, crate::ui::Status::Warning, tr("Odd lane count without directional split"));
                if ui.button(format!("{cf} + {cb}")).clicked() {
                    out.push(call("forward", "count", None, Some(cf.to_string())));
                }
                if ui.button(format!("{cb} + {cf}")).clicked() {
                    out.push(call("forward", "count", None, Some(cb.to_string())));
                }
                if !p.cycle_path && p.both_ways == 0 && cf + cb >= 3 && ui.button(tr("Center turn lane")).clicked() {
                    out.push(call("both_ways", "count", None, Some("1".into())));
                }
            });
        }
        for (dir, lanes, n, way) in [("forward", &p.forward, cf, "lanes:forward"), ("backward", &p.backward, cb, "lanes:backward")] {
            let all = lanes.iter().filter(|l| !l.no_cars || !l.uncounted).count();
            if p.tagged && all > n {
                let key = if p.oneway == 0 { way } else { "lanes" };
                ui.horizontal_wrapped(|ui| {
                    crate::ui::notice(ui, crate::ui::Status::Warning, &trf("The lane tags say {n} lanes, not {count}", &[("n", &all), ("count", &n)]));
                    if ui.button(trf("Use {tag}", &[("tag", &format!("{key}={all}"))])).clicked() {
                        out.push(call(dir, "count", None, Some(all.to_string())));
                    }
                });
            }
        }
        if !p.cycle_path {
            ui.separator();
            bikes(ui, m, out);
            ui.separator();
            let pk = &p.parking;
            let set = |side: usize, key: &str, value: Option<&str>| ActionCall::new(&p.action, json!({ "way": p.way, "key": key, "side": if side == 0 { "left" } else { "right" }, "value": value }));
            let parked = |side: usize| park_code(pk[side].kind.as_deref(), pk[side].orientation.as_deref()).is_some();
            let some = |side: usize| pk[side].kind.is_some();
            sides(ui, m, tr("Parking"), |ui, side, w| {
                if let Some(pick) = pick_combo(ui, ("lanes_park", side), w, true, pk[side].kind.as_deref(), PARKING) {
                    out.push(set(side, "parking", pick.as_deref()));
                }
            });
            let mut row = |ui: &mut egui::Ui, label: &str, has: &dyn Fn(usize) -> bool, cell: &mut dyn FnMut(&mut egui::Ui, usize, f32, &mut Vec<ActionCall>)| {
                if !(has(0) || has(1)) {
                    return;
                }
                sides(ui, m, label, |ui, side, w| if has(side) { cell(ui, side, w, out) } else { ui.add_space(w) });
            };
            row(ui, "", &parked, &mut |ui, side, w, out| {
                let how = Some(pk[side].orientation.as_deref().unwrap_or("parallel"));
                if let Some(Some(pick)) = pick_combo(ui, ("lanes_park_standing", side), w, false, how, STANDING) {
                    out.push(set(side, "parking_orientation", Some(&pick)));
                }
            });
            row(ui, tr("Restriction"), &some, &mut |ui, side, w, out| {
                if let Some(pick) = pick_combo(ui, ("lanes_park_restriction", side), w, true, pk[side].restriction.as_deref(), RESTRICTION) {
                    out.push(set(side, "parking_restriction", pick.as_deref()));
                }
            });
            row(ui, tr("Fee"), &parked, &mut |ui, side, w, out| {
                if let Some(pick) = pick_combo(ui, ("lanes_park_fee", side), w, true, pk[side].fee.as_deref(), &[("no", "Free"), ("yes", "Paid")]) {
                    out.push(set(side, "parking_fee", pick.as_deref()));
                }
            });
            row(ui, tr("Max stay"), &parked, &mut |ui, side, w, out| {
                let key = egui::Id::unique(("lanes_maxstay", p.way.as_str(), side));
                let now = pk[side].maxstay.clone().unwrap_or_default();
                if let Some(v) = crate::theme::commit_field(ui, key, &now, |ui, buf| ui.add(crate::ui::TextEdit::singleline(buf).hint_text(tr("e.g. 2 hours")).desired_width(w))) {
                    out.push(set(side, "parking_maxstay", (!v.is_empty()).then_some(v.as_str())));
                }
            });
            row(ui, tr("Who"), &parked, &mut |ui, side, w, out| {
                if let Some(pick) = pick_combo(ui, ("lanes_park_access", side), w, true, pk[side].access.as_deref(), PARK_ACCESS) {
                    out.push(set(side, "parking_access", pick.as_deref()));
                }
            });
        }
        ui.separator();
        let mut centre = p.both_ways > 0;
        if !p.cycle_path && p.oneway == 0 && p.tagged && !shared && ui.checkbox(&mut centre, tr("Center turn lane")).changed() {
            out.push(call("both_ways", "count", None, Some(if centre { "1" } else { "0" }.into())));
        }
        let unpainted = p.markings == Some(false) || p.lanes_zero;
        let one_lane = p.tagged && p.oneway == 0 && nf + nb + nc as usize == 1;
        let undividable = p.oneway != 0 || one_lane;
        let painted_line = p.divider.as_deref().is_some_and(|d| mapache_mod_lanes::tags::PAINTED_DIVIDERS.contains(&d));
        crate::ui::FormGrid::new(("lanes_paint", p.way.as_str())).tight().show(ui, |ui| {
            ui.label(crate::ui::field_label(tr("Lane markings"))).on_hover_text("lane_markings");
            if let Some(v) = crate::ui::segmented_pick(ui, !unpainted, &[(false, tr("No")), (true, tr("Yes"))]) {
                out.push(call("forward", "markings", None, Some(if v { "yes" } else { "no" }.into())));
            }
            ui.end_row();
            if !undividable && (!centre || p.divider.is_some()) {
                ui.label(crate::ui::field_label(tr("Center line"))).on_hover_text("divider");
                let names = [
                    ("no", tr("None").into()),
                    ("dashed_line", trc("centre line", "Dashed").into()),
                    ("solid_line", trc("centre line", "Solid").into()),
                    ("double_solid_line", trc("centre line", "Double solid").into()),
                    ("solid_dashed", trc("centre line", "Solid / dashed").into()),
                    ("dashed_solid", trc("centre line", "Dashed / solid").into()),
                ];
                if let Some(pick) = crate::ui::ValueCombo::new(("lanes_divider", p.way.as_str()), p.divider.as_deref()).blank().show(ui, &names) {
                    out.push(call("forward", "divider", None, pick));
                }
                ui.end_row();
            }
        });
        if unpainted && painted_line && !undividable {
            ui.horizontal_wrapped(|ui| {
                crate::ui::notice(ui, crate::ui::Status::Warning, tr("A painted center line on a road without lane markings"));
                if ui.button(tr("Remove the center line")).clicked() {
                    out.push(call("forward", "divider", None, None));
                }
                if ui.button(tr("The lanes are marked")).clicked() {
                    out.push(call("forward", "markings", None, Some("yes".into())));
                }
            });
        }
        if undividable && p.divider.is_some() {
            ui.horizontal_wrapped(|ui| {
                let says = if p.oneway != 0 { tr("divider on a one-way road (it is the line between two ways)") } else { tr("divider on a road with one lane (it is the line between two ways)") };
                crate::ui::notice(ui, crate::ui::Status::Warning, says);
                if ui.button(tr("Remove divider")).clicked() {
                    out.push(call("forward", "divider", None, None));
                }
            });
        }
        if p.lanes_zero {
            ui.horizontal_wrapped(|ui| {
                crate::ui::notice(ui, crate::ui::Status::Warning, tr("lanes=0 isn't a count. A road without lane markings says lane_markings=no"));
                if ui.button(tr("Use lane_markings=no")).clicked() {
                    out.push(call("forward", "markings", None, Some("no".into())));
                }
            });
        }
    }

    let lane = pick.as_ref().filter(|_| p.tagged).and_then(|(d, i)| lane_of(p, d, *i).map(|l| (d.clone(), *i, l)));
    match lane {
        Some((dir, i, lane)) => {
            ui.add_space(crate::theme::space::S);
            let mut back = false;
            crate::theme::block(ui, |ui| {
                let (whole, tip) = if p.cycle_path { (tr("Whole path"), tr("Back to what belongs to the whole path")) } else { (tr("Whole road"), tr("Back to what belongs to the whole road")) };
                if ui.button(icons::with("arrow-left", whole)).on_hover_text(tip).clicked() {
                    back = true;
                }
                let which = if dir == "backward" { trf("Lane {n} against the way (from the left as driven)", &[("n", &(i + 1))]) } else { trf("Lane {n} along the way (from the left as driven)", &[("n", &(i + 1))]) };
                ui.label(RichText::new(which).strong());
                let mut bus = lane.bus;
                if !p.cycle_path && ui.checkbox(&mut bus, tr("Bus lane")).changed() {
                    out.push(call(&dir, "bus", Some(i), Some(if bus { "yes" } else { "no" }.into())));
                }
                ui.horizontal(|ui| {
                    ui.label(crate::ui::field_label(tr("Width")));
                    let now = lane.width.unwrap_or(if lane.cycle && !p.cycle_path { BIKE_M } else { p.lane_width });
                    let step = |m: f32| Some(format!("{}", ((m * 4.0).round() / 4.0).clamp(1.0, 8.0)));
                    let text = trf("{m} m", &[("m", &format!("{:.2}", now))]);
                    let by = crate::ui::stepper(ui, now > 1.0, now < 8.0, |ui| {
                        ui.label(if lane.width.is_some() { RichText::new(text).strong() } else { RichText::new(text).weak() });
                    });
                    if by != 0 {
                        out.push(call(&dir, "width", Some(i), step(now + by as f32 * 0.25)));
                    }
                    if lane.width.is_some() && crate::theme::icon_button(ui, "x").on_hover_text(tr("Width not said")).clicked() {
                        out.push(call(&dir, "width", Some(i), None));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(crate::ui::field_label(tr("Change lanes")));
                    let (mut left, mut right) = (!matches!(lane.change.as_str(), "no" | "not_left"), !matches!(lane.change.as_str(), "no" | "not_right"));
                    let before = (left, right);
                    ui.checkbox(&mut left, trc("lane change", "To the left"));
                    ui.checkbox(&mut right, trc("lane change", "To the right"));
                    if (left, right) != before {
                        let v = match (left, right) {
                            (true, true) => "yes",
                            (false, false) => "no",
                            (true, false) => "not_right",
                            (false, true) => "not_left",
                        };
                        out.push(call(&dir, "change", Some(i), Some(v.into())));
                    }
                });
                let turns = &lane.turns;
                egui::Grid::new(("lane_turns", p.way.as_str(), dir.as_str(), i)).num_columns(3).spacing([crate::theme::space::S, crate::theme::space::XS]).show(ui, |ui| {
                    for row in TURN_GRID {
                        for cell in row {
                            let Some((t, icon, name)) = cell.and_then(|v| TURNS.iter().find(|x| x.0 == v)) else {
                                ui.label("");
                                continue;
                            };
                            let on = turns.iter().any(|x| x == t);
                            if ui.add(egui::Button::selectable(on, icons::with(icon, tr(name)))).clicked() {
                                let mut next: Vec<String> = turns.iter().filter(|x| x != t).cloned().collect();
                                if !on {
                                    next.push(t.to_string());
                                }
                                out.push(call(&dir, "turns", Some(i), (!next.is_empty()).then(|| next.join(";"))));
                            }
                        }
                        ui.end_row();
                    }
                });
                if ui.add_enabled(!turns.is_empty(), egui::Button::new(icons::with("x", tr("No arrows")))).clicked() {
                    out.push(call(&dir, "turns", Some(i), None));
                }
                let said = lane.access.iter().filter(|v| !v.is_empty()).count();
                if !p.cycle_path && crate::theme::collapsible_with(ui, "lanes.access", tr("Who can use it"), (said > 0).then_some(said), said > 0, |_| {}) {
                    crate::ui::FormGrid::new(("lanes_access", p.way.as_str(), dir.as_str(), i)).tight().show(ui, |ui| {
                        for (m, mode) in mapache_mod_lanes::tags::MODES.iter().enumerate() {
                            ui.label(tr(MODE_NAMES[m])).on_hover_text(format!("{mode}:lanes"));
                            let now = lane.access.get(m).map(String::as_str).filter(|v| !v.is_empty());
                            let values: Vec<(&str, egui::WidgetText)> = mapache_mod_lanes::tags::ACCESS_VALUES.iter().map(|v| (*v, (*v).into())).collect();
                            if let Some(pick) = crate::ui::ValueCombo::new(("lane_access", m), now).blank().show(ui, &values) {
                                out.push(ActionCall::new(&p.action, json!({ "way": p.way, "direction": dir, "key": "access", "mode": mode, "lane": i, "value": pick })));
                            }
                            ui.end_row();
                        }
                    });
                }
            });
            if back {
                pick = None;
            }
        }
        None => pick = None,
    }
    ui.data_mut(|d| d.insert_temp(key, pick));
}

pub(crate) fn turned(painter: &egui::Painter, text: String, c: Pos2, travel: Vec2, size: f32, color: Color32) -> Shape {
    crate::theme::turned(painter.layout_no_wrap(text, egui::FontId::proportional(size), color), c, travel.x.atan2(-travel.y), color)
}

pub fn show_connectivity(ui: &mut egui::Ui, c: &ConnectivityPanel, cx: &mut PanelCx) {
    let out = &mut *cx.out;
    use mapache_mod_lanes::connectivity::{format, parse, LaneId, Links};
    if c.through > 0 {
        ui.label(crate::theme::hint(tr("A road goes through the junction. Split it here to connect its lanes.")));
        if ui.button(icons::with("scissors", tr("Split the roads here"))).clicked() {
            out.push(ActionCall::new("tool.lanes_split_junction", json!({ "node": c.node })));
        }
    }
    let ins: Vec<usize> = (0..c.arms.len()).filter(|&i| c.arms[i].lanes_in > 0).collect();
    if ins.is_empty() {
        crate::ui::empty_state(ui, tr("No lanes come into this junction."));
        return;
    }
    let key = egui::Id::unique(("lanes_conn_from", c.node.as_str()));
    let lane_key = egui::Id::unique(("lanes_conn_lane", c.node.as_str()));
    let mut from: usize = ui.data(|d| d.get_temp(key)).filter(|i| ins.contains(i)).unwrap_or(ins[0]);
    let mut lane: Option<LaneId> = ui.data(|d| d.get_temp(lane_key)).flatten();
    ui.label(crate::theme::hint(tr("Click the road you come in on, one of its lanes, then the lanes it goes on to.")));

    let w = ui.available_width();
    let h = w.min(300.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
    let p = ui.painter_at(rect);
    let mid = rect.center();
    let big = c.arms.iter().map(|a| a.width).fold(1.0, f32::max);
    let r_out = (h.min(w) / 2.0 - 20.0).max(60.0);
    let lw = (r_out / (big + 4.0)).clamp(9.0, 16.0);
    let r_in = (c.arms.iter().map(|a| a.width * lw / 2.0).fold(0.0, f32::max) + 6.0).min(r_out * 0.6);
    let road = crate::ui::diagram::asphalt(ui);
    let white = crate::ui::diagram::marking_white();
    let yellow = crate::ui::diagram::marking_yellow();
    let blue = Color32::from_rgb(0x4a, 0x90, 0xd9);
    let geo = |a: &mapache_editor::module::ConnArm| {
        let d = Vec2::new(a.dir[0], -a.dir[1]).normalized();
        (d, Vec2::new(-d.y, d.x))
    };
    let mouth = |a: &mapache_editor::module::ConnArm, x: f32| {
        let (d, r) = geo(a);
        mid + d * (r_in + lw * 0.7) + r * x * lw
    };
    p.circle_filled(mid, r_in, road);
    for a in &c.arms {
        let (d, r) = geo(a);
        let half = a.width * lw / 2.0;
        p.add(Shape::convex_polygon(vec![mid + r * half, mid + d * r_out + r * half, mid + d * r_out - r * half, mid - r * half], road, Stroke::NONE));
        let mut lanes: Vec<(f32, bool)> = a.x_in.iter().map(|&x| (x, true)).chain(a.x_out.iter().map(|&x| (x, false))).collect();
        lanes.sort_by(|x, y| x.0.total_cmp(&y.0));
        let line = |x: f32| [mid + d * (r_in + 2.0) + r * x * lw, mid + d * r_out + r * x * lw];
        for e in [-a.width / 2.0, a.width / 2.0] {
            p.line_segment(line(e), Stroke::new(1.0, white));
        }
        for pair in lanes.windows(2) {
            let x = (pair[0].0 + pair[1].0) / 2.0;
            if pair[0].1 == pair[1].1 && (pair[1].0 - pair[0].0 - 1.0).abs() < 0.01 {
                p.extend(Shape::dashed_line(&line(x), Stroke::new(1.0, white), 5.0, 4.0));
            } else {
                p.line_segment(line(x), Stroke::new(1.5, yellow));
            }
        }
        for (i, &x) in a.x_in.iter().enumerate() {
            let names: Vec<&str> = a.turns_in.get(i).map(|t| t.iter().map(|t| turn_icon(t)).collect()).unwrap_or_default();
            let at = mid + d * (r_in + lw * 2.4) + r * x * lw;
            let size = (lw * 0.9 / names.len().max(1) as f32).max(7.0);
            for (j, name) in names.iter().enumerate() {
                let across = (j as f32 + 0.5 - names.len() as f32 / 2.0) * size;
                p.add(turned(&p, icons::icon(name), at - r * across, -d, size, white.gamma_multiply(0.85)));
            }
        }
        let name = crate::theme::ellipsize(&a.label, 22);
        let galley = p.layout_no_wrap(name, egui::FontId::proportional(crate::theme::size::SMALL), ui.visuals().text_color());
        let at = mid + d * (r_out + 6.0);
        let size = galley.size();
        let min = (at - size / 2.0 + d * size.length() * 0.3).clamp(rect.min, rect.max - size);
        p.rect_filled(egui::Rect::from_min_size(min, size).expand(2.0), 3.0, ui.visuals().extreme_bg_color.gamma_multiply(0.85));
        p.galley(min, galley, ui.visuals().text_color());
    }
    let a = &c.arms[from];
    let value_to = |b: &mapache_editor::module::ConnArm| c.links.iter().find(|(f, t, _)| *f == a.way && *t == b.way).map(|x| x.2.clone());
    let x_of = |arm: &mapache_editor::module::ConnArm, id: LaneId, incoming: bool| match id {
        LaneId::Bw => arm.x_bw,
        LaneId::N(k) => if incoming { arm.x_in.get(k as usize - 1).copied() } else { arm.x_out.get(k as usize - 1).copied() },
    };
    let (da, _) = geo(a);
    for b in c.arms.iter().filter(|b| b.way != a.way) {
        let (db, _) = geo(b);
        let links: Links = value_to(b).and_then(|v| parse(&v).ok()).unwrap_or_default();
        for (f, tos) in &links {
            let Some(xf) = x_of(a, *f, true) else { continue };
            for (t, optional) in tos {
                let Some(xt) = x_of(b, *t, false) else { continue };
                let (s, e) = (mouth(a, xf), mouth(b, xt));
                let k = s.distance(e) * 0.45;
                let curve = egui::epaint::CubicBezierShape::from_points_stroke([s, s - da * k, e - db * k, e], false, Color32::TRANSPARENT, Stroke::NONE);
                let pts: Vec<Pos2> = (0..=20).map(|i| curve.sample(i as f32 / 20.0)).collect();
                let on = lane.is_none() || lane == Some(*f);
                let stroke = Stroke::new(if on { 2.5 } else { 1.5 }, blue.gamma_multiply(if on { 1.0 } else { 0.35 }));
                if *optional {
                    p.extend(Shape::dashed_line(&pts, stroke, 5.0, 4.0));
                } else {
                    p.line(pts, stroke);
                }
            }
        }
    }
    let mut spots: Vec<(Pos2, usize, LaneId, bool)> = Vec::new();
    for (i, b) in c.arms.iter().enumerate() {
        let incoming = i == from;
        let ids: Vec<(LaneId, f32)> = if incoming {
            b.x_in.iter().enumerate().map(|(k, &x)| (LaneId::N(k as u32 + 1), x)).chain(b.x_bw.map(|x| (LaneId::Bw, x))).collect()
        } else {
            b.x_out.iter().enumerate().map(|(k, &x)| (LaneId::N(k as u32 + 1), x)).chain(b.x_bw.map(|x| (LaneId::Bw, x))).collect()
        };
        for (id, x) in ids {
            spots.push((mouth(b, x), i, id, incoming));
        }
    }
    let rad = (lw * 0.45).max(6.0);
    let hover = resp.hover_pos();
    let mut order: Vec<&(Pos2, usize, LaneId, bool)> = spots.iter().collect();
    order.sort_by_key(|s| s.3 && lane == Some(s.2));
    for &&(at, i, id, incoming) in &order {
        let picked = incoming && lane == Some(id);
        let linked = !incoming && lane.is_some_and(|f| value_to(&c.arms[i]).and_then(|v| parse(&v).ok()).is_some_and(|l| l.iter().any(|(x, tos)| *x == f && tos.iter().any(|(t, _)| *t == id))));
        let hovered = hover.is_some_and(|h| h.distance(at) <= rad + 2.0);
        let text = match id {
            LaneId::Bw => "↕".to_string(),
            LaneId::N(k) => k.to_string(),
        };
        let r = if picked { rad * 1.2 } else { rad };
        let (fill, ink) = if picked {
            (Color32::from_rgb(0xff, 0xd0, 0x40), Color32::BLACK)
        } else if incoming {
            (white, Color32::BLACK)
        } else if linked {
            (blue, Color32::WHITE)
        } else {
            (Color32::from_gray(40), white)
        };
        if picked {
            p.circle_filled(at, r + 3.0, Color32::from_gray(30));
            p.circle_stroke(at, r + 3.0, Stroke::new(2.0, Color32::from_rgb(0xff, 0xd0, 0x40)));
        }
        p.circle_filled(at, r, fill);
        let ring = if picked || !incoming {
            white
        } else if hovered {
            crate::ui::diagram::focus_on_dark()
        } else {
            Color32::from_gray(30)
        };
        p.circle_stroke(at, r, Stroke::new(if hovered { 2.0 } else { 1.0 }, ring));
        let font = egui::FontId::new((r * 1.35).min(if picked { 17.0 } else { 13.0 }), egui::FontFamily::Proportional);
        p.text(at, egui::Align2::CENTER_CENTER, text, font, ink);
    }
    if let Some(at) = resp.clicked().then(|| resp.interact_pointer_pos()).flatten() {
        match spots.iter().find(|s| s.0.distance(at) <= rad + 3.0) {
            Some(&(_, _, id, true)) => lane = if lane == Some(id) { None } else { Some(id) },
            Some(&(_, i, id, false)) => {
                if let Some(f) = lane {
                    let b = &c.arms[i];
                    let links: Links = value_to(b).and_then(|v| parse(&v).ok()).unwrap_or_default();
                    let now = links.iter().find(|(x, _)| *x == f).and_then(|(_, tos)| tos.iter().find(|(y, _)| *y == id)).map(|(_, o)| *o);
                    let mut next = links.clone();
                    let entry = match next.iter().position(|(x, _)| *x == f) {
                        Some(k) => k,
                        None => {
                            next.push((f, Vec::new()));
                            next.len() - 1
                        }
                    };
                    next[entry].1.retain(|(y, _)| *y != id);
                    match now {
                        None => next[entry].1.push((id, false)),
                        Some(false) => next[entry].1.push((id, true)),
                        Some(true) => {}
                    }
                    let v = format(&next);
                    out.push(ActionCall::new(&c.action, json!({ "node": c.node, "from": a.way, "to": b.way, "value": (!v.is_empty()).then_some(v) })));
                }
            }
            None if at.distance(mid) > r_in => {
                let v = at - mid;
                if let Some(i) = ins.iter().copied().max_by(|&x, &y| geo(&c.arms[x]).0.dot(v).total_cmp(&geo(&c.arms[y]).0.dot(v)))
                    && i != from
                {
                    from = i;
                    lane = None;
                }
            }
            None => {}
        }
    }
    if !ins.contains(&from) {
        from = ins[0];
    }
    ui.data_mut(|d| {
        d.insert_temp(key, from);
        d.insert_temp(lane_key, lane);
    });

    let a = &c.arms[from];
    ui.label(RichText::new(trf("Coming in on {road}", &[("road", &a.label)])).strong());
    match lane {
        Some(LaneId::N(k)) => ui.label(trf("Lane {n} picked. Click the lanes it goes on to.", &[("n", &k)])),
        Some(LaneId::Bw) => ui.label(tr("The center lane is picked. Click the lanes it goes on to.")),
        None => ui.label(crate::theme::hint(tr("Click one of its lanes to connect it."))),
    };
    let mut any = false;
    for b in c.arms.iter().filter(|b| b.way != a.way) {
        let Some(v) = value_to(b) else { continue };
        any = true;
        ui.horizontal(|ui| {
            ui.label(trf("To {road}", &[("road", &b.label)]));
            ui.label(RichText::new(v).monospace().weak());
            if crate::theme::icon_button(ui, "x").on_hover_text(tr("As usual (no relation)")).clicked() {
                out.push(ActionCall::new(&c.action, json!({ "node": c.node, "from": a.way, "to": b.way, "value": null })));
            }
        });
    }
    if !any {
        ui.label(crate::theme::hint(tr("Its lanes connect as usual.")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_turn_has_its_button() {
        assert_eq!(TURNS.iter().map(|t| t.0).collect::<Vec<_>>(), mapache_mod_lanes::tags::TURNS);
        let grid: Vec<&str> = TURN_GRID.iter().flatten().flatten().copied().collect();
        assert!(TURNS.iter().all(|t| grid.contains(&t.0)));
    }

    #[test]
    fn the_centre_line_kept_straight_into_the_next_road() {
        use mapache_core::{DataSet, LatLon, Meta};
        let mut ds = DataSet::new();
        let node = |ds: &mut DataSet, id: i64, lon: f64| ds.load_node(Meta { id, version: 1, ..Default::default() }, Default::default(), LatLon::from_degrees(0.0, lon));
        let (a, b, c) = (node(&mut ds, 1, 0.0), node(&mut ds, 2, 0.001), node(&mut ds, 3, 0.002));
        let t = ds.make_tags([("highway", "primary"), ("lanes", "3"), ("lanes:forward", "2"), ("lanes:backward", "1")]);
        ds.load_way(Meta { id: 100, version: 1, ..Default::default() }, t, vec![a, b]);
        let t = ds.make_tags([("highway", "primary"), ("lanes", "4"), ("lanes:forward", "3"), ("lanes:backward", "1")]);
        ds.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![b, c]);
        ds.finish_load();
        assert_eq!(straight_centre(&ds, "w101"), Some(("forward", 0, 0)));
        assert_eq!(straight_centre(&ds, "w100"), Some(("forward", 0, 1)));
        let mut ds2 = DataSet::new();
        let (a, b, c) = (node(&mut ds2, 1, 0.0), node(&mut ds2, 2, 0.001), node(&mut ds2, 3, 0.002));
        let t = ds2.make_tags([("highway", "primary"), ("lanes", "2")]);
        ds2.load_way(Meta { id: 100, version: 1, ..Default::default() }, t.clone(), vec![a, b]);
        ds2.load_way(Meta { id: 101, version: 1, ..Default::default() }, t, vec![b, c]);
        ds2.finish_load();
        assert_eq!(straight_centre(&ds2, "w101"), None);
    }

    #[test]
    fn bike_lanes_ridden_as_traffic() {
        assert_eq!((usual_cycle_dir(0, false, 0), usual_cycle_dir(0, false, 1)), (-1, 1));
        assert_eq!((usual_cycle_dir(0, true, 0), usual_cycle_dir(0, true, 1)), (1, -1));
        assert_eq!((usual_cycle_dir(-1, false, 0), usual_cycle_dir(-1, false, 1)), (-1, -1));
    }
}
