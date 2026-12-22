use eframe::egui::Color32;
use mapache_core::plane::{add, dot, len as norm, mul, right_of, sub};
use mapache_core::{geo, plane, BBox, DataSet, EastNorth, LatLon, NodeIdx, Prim, WayIdx};
use mapache_mod_lanes::junction::{self, Arm, P};
use mapache_mod_lanes::tags::Lanes;
use mapache_render::LaneMesh;
use rustc_hash::{FxHashMap, FxHashSet};

use crate::lanes_marks;
use crate::lanes_ui::{self, Mark, Strip};

mod junction_paint;
mod network;
mod piece;
mod road_paint;
mod tiles;

use junction_paint::*;
use network::*;
use piece::*;
use road_paint::*;
pub(crate) use tiles::*;

const LINE_M: f64 = 0.15;
const EDGE_M: f64 = 0.08;
const EDGE_KEEP_PX: f32 = 0.75;
const BIKE_KERB_M: f64 = 0.25;
const DASH_M: [f32; 2] = [3.0, 5.0];
const PATH_DASH_M: [f32; 2] = [1.0, 2.0];
const PATH_MARK_M: f64 = 1.6;
const STOP_BACK_M: f64 = 1.0;
pub const ARROW_EVERY_M: u16 = 50;
const SIGN_NEAR_M: f64 = 25.0;
const SIGN_JUNCTION_M: f64 = 30.0;

const PASSES: u8 = 10;
const SHADOW: u8 = PASSES;
const ASPHALT: u8 = PASSES + 1;
const EDGE: u8 = PASSES + 2;
const INNER: u8 = PASSES + 3;
const FACING: u8 = PASSES + 4;
const COLOUR: u8 = PASSES + 5;
const BUS_ACROSS: u8 = PASSES + 6;
const MARK: u8 = PASSES + 7;
const RIM: u8 = PASSES + 8;
const TOP: u8 = PASSES + 9;

pub struct RoadIn {
    pub way: WayIdx,
    pub lanes: Option<(Lanes, f32, f32)>,
}

pub struct Input<'a> {
    pub ds: &'a DataSet,
    pub origin: EastNorth,
    pub roads: Vec<RoadIn>,
    pub picked: Option<(WayIdx, String, usize)>,
    pub zebras: bool,
    pub look: Look,
    pub own: Option<(FxHashSet<WayIdx>, [f64; 4])>,
    pub memo: &'a std::cell::RefCell<Memo>,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq)]
pub struct Look {
    pub bus: Color32,
    pub bike: Color32,
    pub repeat_arrows: bool,
    pub arrow_every: u16,
    pub sign_lines: bool,
}

impl Default for Look {
    fn default() -> Self {
        Look { bus: lanes_ui::BUS_RED, bike: lanes_ui::BIKE_GREEN, repeat_arrows: true, arrow_every: ARROW_EVERY_M, sign_lines: true }
    }
}

#[derive(Default)]
pub struct Memo {
    through: FxHashMap<NodeIdx, Vec<WayIdx>>,
}

pub struct Icon {
    pub at: P,
    pub up: P,
    pub what: &'static str,
    pub size: f64,
    pub max_pt: f32,
    pub color: Color32,
}

pub struct Built {
    pub mesh: LaneMesh,
    pub icons: Vec<Icon>,
}

#[derive(Clone, Copy)]
struct Frame {
    centre: EastNorth,
    k: f64,
}

impl Frame {
    fn at(centre: EastNorth) -> Frame {
        Frame { centre, k: 1.0 / geo::ground_scale(LatLon::from_en(centre).lat()) }
    }
    fn of_area(a: [f64; 4]) -> Frame {
        Frame::at(EastNorth::new((a[0] + a[2]) / 2.0, (a[1] + a[3]) / 2.0))
    }
    fn local(&self, ds: &DataSet, n: NodeIdx) -> P {
        let e = ds.coord(n).project();
        [(e.x - self.centre.x) / self.k, (e.y - self.centre.y) / self.k]
    }
    fn project(&self, built: &mut Built, origin: EastNorth) {
        let (dx, dy, k) = (self.centre.x - origin.x, self.centre.y - origin.y, self.k as f32);
        for v in &mut built.mesh.verts {
            v.p = [(v.p[0] as f64 * self.k + dx) as f32, (v.p[1] as f64 * self.k + dy) as f32];
            v.across *= k;
            v.half *= k;
            v.along *= k;
            v.dash = v.dash.map(|d| d * k);
        }
        for i in &mut built.icons {
            i.at = [i.at[0] * self.k + dx, i.at[1] * self.k + dy];
            i.size *= self.k;
        }
    }
}

fn unit(a: P) -> P {
    plane::unit(a).unwrap_or([1.0, 0.0])
}
fn heading(pts: &[P], k: usize, dir: i8) -> Option<P> {
    let to = |j: usize| {
        let v = sub(pts[j], pts[k]);
        (norm(v) > 1e-3).then(|| unit(v))
    };
    if dir > 0 { (k + 1..pts.len()).find_map(to) } else { (0..k).rev().find_map(to) }
}
pub(crate) fn f32p(p: P) -> [f32; 2] {
    [p[0] as f32, p[1] as f32]
}

fn on_asphalt(c: Color32, alpha: f32) -> Color32 {
    let (a, b) = (lanes_ui::ASPHALT.to_srgba_unmultiplied(), c.to_srgba_unmultiplied());
    let mix = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * alpha).round() as u8;
    Color32::from_rgb(mix(0), mix(1), mix(2))
}

fn rgba(c: Color32, fade: f32) -> [u8; 4] {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    [r, g, b, (a as f32 * fade).round() as u8]
}

fn kerb(mesh: &mut LaneMesh, rim: &[P], colour: [u8; 4]) {
    let inner = junction::offset(rim, EDGE_M);
    let a: Vec<[f32; 2]> = rim.iter().map(|&p| f32p(p)).collect();
    let b: Vec<[f32; 2]> = inner.iter().map(|&p| f32p(p)).collect();
    mesh.strip_keeping(&a, &b, &vec![0.0; a.len()], colour, [0.0, 0.0], true, EDGE_KEEP_PX);
}

#[derive(Default)]
struct Meshes {
    of: std::collections::BTreeMap<(i32, u8), LaneMesh>,
    paths: bool,
}

impl Meshes {
    fn at(&mut self, level: i32, pass: u8) -> &mut LaneMesh {
        self.of.entry((level, if self.paths { pass - PASSES } else { pass })).or_default()
    }
    fn join(self) -> LaneMesh {
        let mut out = LaneMesh::default();
        for ((level, pass), m) in self.of {
            if m.idx.is_empty() {
                continue;
            }
            let base = out.verts.len() as u32;
            out.groups.push((level, pass, out.idx.len() as u32, m.idx.len() as u32));
            out.verts.extend(m.verts);
            out.idx.extend(m.idx.into_iter().map(|i| i + base));
        }
        out
    }
}

fn build_ways(input: &Input, frame: Frame, ways: &[&RoadIn], meshes: &mut Meshes, icons: &mut Vec<Icon>) {
    let net = Network::new(input, frame, ways);
    for at in 0..net.shapes.len() {
        draw_junction(&net, meshes, at);
    }
    for at in 0..net.holes.len() {
        draw_hole(&net, meshes, at);
    }
    draw_connections(&net, meshes);
    for (r, road) in net.roads.iter().enumerate() {
        let Some((_, _, fade)) = road.lanes else { continue };
        if road.pts.len() < 2 || input.own.as_ref().is_some_and(|(own, _)| !own.contains(&road.way)) {
            continue;
        }
        draw_tapers(&net, meshes, r, *fade);
        draw_road(&net, meshes, icons, r);
    }
}

pub fn build(input: &Input) -> Built {
    let first = || input.roads.iter().find_map(|r| input.ds.way(r.way).nodes.first()).map(|&n| Frame::at(input.ds.coord(n).project()));
    let Some(frame) = input.own.as_ref().map(|(_, area)| Frame::of_area(*area)).or_else(first) else {
        return Built { mesh: LaneMesh::default(), icons: Vec::new() };
    };
    let mut meshes = Meshes::default();
    let mut icons = Vec::new();
    let (paths, roads): (Vec<&RoadIn>, Vec<&RoadIn>) = input.roads.iter().partition(|r| mapache_mod_lanes::is_cycle_path(input.ds, r.way));
    meshes.paths = true;
    build_ways(input, frame, &paths, &mut meshes, &mut icons);
    meshes.paths = false;
    build_ways(input, frame, &roads, &mut meshes, &mut icons);
    let mut built = Built { mesh: meshes.join(), icons };
    frame.project(&mut built, input.origin);
    built
}

#[cfg(test)]
mod tests;
