use mapache_core::geodesy::Flat;
use mapache_core::{DataSet, LatLon, NodeIdx, Prim, RelIdx, WayIdx};

use crate::{height_of, kind, meters, whole, Kind, LEVEL_HEIGHT};

#[derive(Clone, Debug)]
pub struct Tri {
    pub p: [[f32; 3]; 3],
    pub color: [u8; 3],
    pub prim: Prim,
    pub roof: bool,
    pub under: bool,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub a: [f32; 3],
    pub b: [f32; 3],
    pub prim: Prim,
    pub floor: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub tris: Vec<Tri>,
    pub edges: Vec<Edge>,
    pub solids: usize,
    pub top: f32,
    pub extent: f32,
}

pub const MAX_SOLIDS: usize = 1500;

pub fn mesh(s: Scene) -> mapache_editor::module::Mesh3d {
    use mapache_editor::module::{Edge3d, Face3d, Mesh3d, Tri3d};
    Mesh3d {
        layer: "buildings",
        flat: false,
        order: 0,
        rigid: true,
        tris: s.tris.into_iter().map(|t| Tri3d { p: t.p, color: t.color, prim: t.prim, face: if t.roof { Face3d::Roof } else { Face3d::Wall }, under: t.under, guessed: false }).collect(),
        edges: s.edges.into_iter().map(|e| Edge3d { a: e.a, b: e.b, prim: e.prim, floor: e.floor }).collect(),
        objects: s.solids,
        labels: Vec::new(),
        seat_with: Vec::new(),
        feet: Vec::new(),
        normals: Vec::new(),
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Shape {
    pub base: f64,
    pub eaves: f64,
    pub top: f64,
    pub roof: String,
    pub wall: [u8; 3],
    pub roof_color: [u8; 3],
    pub roof_only: bool,
    pub roof_default: bool,
    pub direction: Option<f64>,
    pub across: bool,
    pub levels: Option<u32>,
}

const WALL: [u8; 3] = [0xd8, 0xd1, 0xc4];
const FLAT_ROOF: [u8; 3] = [0x9c, 0x9a, 0x96];
const SLOPED_ROOF: [u8; 3] = [0xa5, 0x4e, 0x3c];

pub fn colour(v: &str) -> Option<[u8; 3]> {
    let v = v.trim().to_lowercase();
    if v.starts_with('#') {
        return mapache_core::colour::hex(&v).map(|[r, g, b, _]| [r, g, b]);
    }
    let v = v.replace([' ', '_', '-'], "");
    COLOURS.iter().find(|c| c.0 == v).map(|c| c.1)
}

pub const COLOURS: &[(&str, [u8; 3])] = &[
    ("white", [0xf2, 0xf2, 0xf0]),
    ("beige", [0xe3, 0xd5, 0xb0]),
    ("yellow", [0xe8, 0xc8, 0x4a]),
    ("orange", [0xe0, 0x8a, 0x3c]),
    ("red", [0xb8, 0x3a, 0x2e]),
    ("maroon", [0x80, 0x20, 0x20]),
    ("brown", [0x7a, 0x4e, 0x32]),
    ("grey", [0x8a, 0x8a, 0x8a]),
    ("gray", [0x8a, 0x8a, 0x8a]),
    ("lightgrey", [0xc0, 0xc0, 0xc0]),
    ("lightgray", [0xc0, 0xc0, 0xc0]),
    ("silver", [0xc0, 0xc0, 0xc0]),
    ("darkgrey", [0x55, 0x55, 0x55]),
    ("darkgray", [0x55, 0x55, 0x55]),
    ("black", [0x2a, 0x2a, 0x2a]),
    ("green", [0x4f, 0x8a, 0x4a]),
    ("darkgreen", [0x2e, 0x5a, 0x2e]),
    ("lightgreen", [0x9c, 0xd0, 0x8c]),
    ("olive", [0x80, 0x80, 0x30]),
    ("lime", [0x8c, 0xd0, 0x40]),
    ("teal", [0x2a, 0x80, 0x80]),
    ("aqua", [0x5c, 0xc8, 0xd0]),
    ("cyan", [0x5c, 0xc8, 0xd0]),
    ("turquoise", [0x48, 0xc8, 0xb8]),
    ("blue", [0x3a, 0x5f, 0xa8]),
    ("lightblue", [0xa8, 0xc8, 0xe0]),
    ("darkblue", [0x20, 0x30, 0x70]),
    ("navy", [0x20, 0x28, 0x60]),
    ("purple", [0x70, 0x38, 0x80]),
    ("violet", [0xc0, 0x88, 0xd8]),
    ("fuchsia", [0xc8, 0x40, 0xb0]),
    ("magenta", [0xc8, 0x40, 0xb0]),
    ("pink", [0xe8, 0xa0, 0xb0]),
    ("salmon", [0xe8, 0x90, 0x78]),
    ("coral", [0xe8, 0x78, 0x58]),
    ("darkred", [0x7a, 0x1e, 0x1a]),
    ("crimson", [0xb0, 0x20, 0x38]),
    ("tan", [0xd2, 0xb4, 0x8c]),
    ("khaki", [0xd8, 0xcc, 0x90]),
    ("wheat", [0xec, 0xdc, 0xb0]),
    ("ivory", [0xf8, 0xf6, 0xe8]),
    ("cream", [0xf4, 0xec, 0xd0]),
    ("gold", [0xd8, 0xb0, 0x30]),
    ("sienna", [0x98, 0x52, 0x30]),
    ("chocolate", [0x9a, 0x58, 0x28]),
    ("peru", [0xc0, 0x84, 0x48]),
    ("terracotta", [0xc0, 0x60, 0x40]),
    ("ochre", [0xc8, 0x8c, 0x30]),
    ("aliceblue", [0xf0, 0xf8, 0xff]),
    ("antiquewhite", [0xfa, 0xeb, 0xd7]),
    ("aquamarine", [0x7f, 0xff, 0xd4]),
    ("azure", [0xf0, 0xff, 0xff]),
    ("bisque", [0xff, 0xe4, 0xc4]),
    ("blanchedalmond", [0xff, 0xeb, 0xcd]),
    ("blueviolet", [0x8a, 0x2b, 0xe2]),
    ("burlywood", [0xde, 0xb8, 0x87]),
    ("cadetblue", [0x5f, 0x9e, 0xa0]),
    ("chartreuse", [0x7f, 0xff, 0x00]),
    ("cornflowerblue", [0x64, 0x95, 0xed]),
    ("cornsilk", [0xff, 0xf8, 0xdc]),
    ("darkcyan", [0x00, 0x8b, 0x8b]),
    ("darkgoldenrod", [0xb8, 0x86, 0x0b]),
    ("darkkhaki", [0xbd, 0xb7, 0x6b]),
    ("darkmagenta", [0x8b, 0x00, 0x8b]),
    ("darkolivegreen", [0x55, 0x6b, 0x2f]),
    ("darkorange", [0xff, 0x8c, 0x00]),
    ("darkorchid", [0x99, 0x32, 0xcc]),
    ("darksalmon", [0xe9, 0x96, 0x7a]),
    ("darkseagreen", [0x8f, 0xbc, 0x8f]),
    ("darkslateblue", [0x48, 0x3d, 0x8b]),
    ("darkslategray", [0x2f, 0x4f, 0x4f]),
    ("darkslategrey", [0x2f, 0x4f, 0x4f]),
    ("darkturquoise", [0x00, 0xce, 0xd1]),
    ("darkviolet", [0x94, 0x00, 0xd3]),
    ("deeppink", [0xff, 0x14, 0x93]),
    ("deepskyblue", [0x00, 0xbf, 0xff]),
    ("dimgray", [0x69, 0x69, 0x69]),
    ("dimgrey", [0x69, 0x69, 0x69]),
    ("dodgerblue", [0x1e, 0x90, 0xff]),
    ("firebrick", [0xb2, 0x22, 0x22]),
    ("floralwhite", [0xff, 0xfa, 0xf0]),
    ("forestgreen", [0x22, 0x8b, 0x22]),
    ("gainsboro", [0xdc, 0xdc, 0xdc]),
    ("ghostwhite", [0xf8, 0xf8, 0xff]),
    ("goldenrod", [0xda, 0xa5, 0x20]),
    ("greenyellow", [0xad, 0xff, 0x2f]),
    ("honeydew", [0xf0, 0xff, 0xf0]),
    ("hotpink", [0xff, 0x69, 0xb4]),
    ("indianred", [0xcd, 0x5c, 0x5c]),
    ("indigo", [0x4b, 0x00, 0x82]),
    ("lavender", [0xe6, 0xe6, 0xfa]),
    ("lavenderblush", [0xff, 0xf0, 0xf5]),
    ("lawngreen", [0x7c, 0xfc, 0x00]),
    ("lemonchiffon", [0xff, 0xfa, 0xcd]),
    ("lightcoral", [0xf0, 0x80, 0x80]),
    ("lightcyan", [0xe0, 0xff, 0xff]),
    ("lightgoldenrodyellow", [0xfa, 0xfa, 0xd2]),
    ("lightpink", [0xff, 0xb6, 0xc1]),
    ("lightsalmon", [0xff, 0xa0, 0x7a]),
    ("lightseagreen", [0x20, 0xb2, 0xaa]),
    ("lightskyblue", [0x87, 0xce, 0xfa]),
    ("lightslategray", [0x77, 0x88, 0x99]),
    ("lightslategrey", [0x77, 0x88, 0x99]),
    ("lightsteelblue", [0xb0, 0xc4, 0xde]),
    ("lightyellow", [0xff, 0xff, 0xe0]),
    ("limegreen", [0x32, 0xcd, 0x32]),
    ("linen", [0xfa, 0xf0, 0xe6]),
    ("mediumaquamarine", [0x66, 0xcd, 0xaa]),
    ("mediumblue", [0x00, 0x00, 0xcd]),
    ("mediumorchid", [0xba, 0x55, 0xd3]),
    ("mediumpurple", [0x93, 0x70, 0xdb]),
    ("mediumseagreen", [0x3c, 0xb3, 0x71]),
    ("mediumslateblue", [0x7b, 0x68, 0xee]),
    ("mediumspringgreen", [0x00, 0xfa, 0x9a]),
    ("mediumturquoise", [0x48, 0xd1, 0xcc]),
    ("mediumvioletred", [0xc7, 0x15, 0x85]),
    ("midnightblue", [0x19, 0x19, 0x70]),
    ("mintcream", [0xf5, 0xff, 0xfa]),
    ("mistyrose", [0xff, 0xe4, 0xe1]),
    ("moccasin", [0xff, 0xe4, 0xb5]),
    ("navajowhite", [0xff, 0xde, 0xad]),
    ("oldlace", [0xfd, 0xf5, 0xe6]),
    ("olivedrab", [0x6b, 0x8e, 0x23]),
    ("orangered", [0xff, 0x45, 0x00]),
    ("orchid", [0xda, 0x70, 0xd6]),
    ("palegoldenrod", [0xee, 0xe8, 0xaa]),
    ("palegreen", [0x98, 0xfb, 0x98]),
    ("paleturquoise", [0xaf, 0xee, 0xee]),
    ("palevioletred", [0xdb, 0x70, 0x93]),
    ("papayawhip", [0xff, 0xef, 0xd5]),
    ("peachpuff", [0xff, 0xda, 0xb9]),
    ("plum", [0xdd, 0xa0, 0xdd]),
    ("powderblue", [0xb0, 0xe0, 0xe6]),
    ("rebeccapurple", [0x66, 0x33, 0x99]),
    ("rosybrown", [0xbc, 0x8f, 0x8f]),
    ("royalblue", [0x41, 0x69, 0xe1]),
    ("saddlebrown", [0x8b, 0x45, 0x13]),
    ("sandybrown", [0xf4, 0xa4, 0x60]),
    ("seagreen", [0x2e, 0x8b, 0x57]),
    ("seashell", [0xff, 0xf5, 0xee]),
    ("skyblue", [0x87, 0xce, 0xeb]),
    ("slateblue", [0x6a, 0x5a, 0xcd]),
    ("slategray", [0x70, 0x80, 0x90]),
    ("slategrey", [0x70, 0x80, 0x90]),
    ("snow", [0xff, 0xfa, 0xfa]),
    ("springgreen", [0x00, 0xff, 0x7f]),
    ("steelblue", [0x46, 0x82, 0xb4]),
    ("thistle", [0xd8, 0xbf, 0xd8]),
    ("tomato", [0xff, 0x63, 0x47]),
    ("whitesmoke", [0xf5, 0xf5, 0xf5]),
    ("yellowgreen", [0x9a, 0xcd, 0x32]),
];

pub fn material_colour(m: &str) -> Option<[u8; 3]> {
    Some(match m.trim() {
        "brick" | "clay" => [0xa8, 0x58, 0x40],
        "stone" | "masonry" | "limestone" => [0xc4, 0xbc, 0xa8],
        "sandstone" => [0xd8, 0xc0, 0x90],
        "marble" => [0xee, 0xec, 0xe6],
        "concrete" | "cement_block" => [0xb8, 0xb6, 0xb0],
        "plaster" | "pebbledash" => [0xe4, 0xde, 0xd0],
        "wood" | "timber_framing" | "bamboo" => [0xa0, 0x78, 0x50],
        "glass" | "mirror" => GLASS,
        "metal" | "steel" | "metal_plates" | "metal_sheet" | "tin" => [0xa8, 0xac, 0xb0],
        "copper" => [0x6f, 0xa8, 0x8e],
        "mud" | "loam" | "adobe" | "rammed_earth" => [0xb8, 0x90, 0x68],
        "reed" | "thatch" => [0xb8, 0x98, 0x58],
        "slate" => [0x58, 0x5c, 0x64],
        "roof_tiles" | "tiles" => SLOPED_ROOF,
        "tar_paper" | "asphalt" | "bitumen" => [0x48, 0x48, 0x4a],
        "gravel" => [0x9a, 0x96, 0x8e],
        "grass" | "plants" => [0x6a, 0x9a, 0x4a],
        "solar_panels" => [0x2c, 0x38, 0x58],
        "asbestos" | "eternit" => [0x9a, 0x9c, 0x98],
        "plastic" | "vinyl" => [0xe8, 0xe8, 0xe4],
        _ => return None,
    })
}

pub fn shape_of(ds: &DataSet, p: Prim) -> Shape {
    let tag = |k: &str| ds.tag(p, k);
    let roof = tag("roof:shape").and_then(crate::roof_shape).filter(|s| *s != "many").unwrap_or("flat").to_string();
    let direction = tag("roof:direction").and_then(crate::direction);
    let across = tag("roof:orientation").is_some_and(|v| v.trim() == "across");
    let meters = |v: &str| meters(v).map(|m| m.min(1000.0));
    let base = mapache_core::building::base(ds, p);
    let size = (roof != "flat").then(|| roof_size(ds, p, &roof, direction, across)).flatten();
    let roof_given = tag("roof:height")
        .and_then(meters)
        .or_else(|| tag("roof:angle").and_then(crate::angle).zip(size.and_then(|s| s.1)).map(|(deg, run)| deg.min(80.0).to_radians().tan() * run))
        .or_else(|| tag("roof:levels").and_then(whole).map(|l| l as f64 * LEVEL_HEIGHT));
    let guess = match (roof.as_str(), size) {
        ("dome", Some((b, _))) => b,
        ("onion", Some((b, _))) => 2.2 * b,
        ("cone", Some((b, _))) => 2.0 * b,
        _ => LEVEL_HEIGHT,
    };
    let height = tag("height").and_then(meters);
    let levels = tag("building:levels").and_then(whole);
    let floors = levels.filter(|&n| (2..=200).contains(&n));
    let wall = tag("building:colour").and_then(colour).or_else(|| tag("building:material").and_then(material_colour)).unwrap_or(WALL);
    let roof_color = |roof: &str| {
        tag("roof:colour").and_then(colour).or_else(|| tag("roof:material").and_then(material_colour)).or_else(|| (tag("building:material") == Some("glass")).then_some(GLASS)).unwrap_or(if roof == "flat" { FLAT_ROOF } else { SLOPED_ROOF })
    };
    let done = |base: f64, eaves: f64, top: f64, roof: String, roof_only: bool, roof_default: bool| {
        let roof_color = roof_color(&roof);
        Shape { base, eaves, top, roof, wall, roof_color, roof_only, roof_default, direction, across, levels: floors }
    };
    if height.is_none() && levels.is_none() && tag("building:part") != Some("roof") {
        let roof_h = if roof == "flat" { 0.0 } else { roof_given.unwrap_or(0.0) };
        let roof = if roof_h > 0.0 { roof } else { "flat".into() };
        return done(base, base, base + roof_h, roof, false, false);
    }
    if tag("building:part") == Some("roof") {
        let h = roof_given.unwrap_or(guess);
        let top = height.unwrap_or(base + h).max(base + 0.5);
        return done(base, base, top, roof, true, roof_given.is_none() && height.is_none());
    }
    let wanted = if roof == "flat" { 0.0 } else { roof_given.unwrap_or(guess) };
    let top = height.unwrap_or_else(|| levels.unwrap_or(1) as f64 * LEVEL_HEIGHT + wanted);
    let top = top.max(base + 0.5);
    let roof_h = if roof_given.is_some() || height.is_none() { wanted.min(top - base) } else { wanted.min((top - base) * 0.6) };
    done(base, top - roof_h, top, roof, false, roof_given.is_none())
}

fn roof_size(ds: &DataSet, p: Prim, roof: &str, direction: Option<f64>, across: bool) -> Option<(f64, Option<f64>)> {
    let (nodes, inner): (Vec<NodeIdx>, Vec<Vec<NodeIdx>>) = match p {
        Prim::Way(w) => (ds.way(w).nodes.clone(), vec![]),
        Prim::Relation(r) => {
            let rr = mapache_core::multipolygon::rings(ds, r);
            (rr.outer.into_iter().next()?, rr.inner)
        }
        Prim::Node(_) => return None,
    };
    let c = Flat::new(ds.coord(*nodes.first()?));
    let to_local = |r: &[NodeIdx]| straighten(&clean(&r[..r.len().saturating_sub(1)].iter().map(|&n| local(&c, ds.coord(n))).collect::<Vec<_>>()));
    let ring = to_local(&nodes);
    let holes: Vec<Vec<V2>> = inner.iter().map(|h| to_local(h)).filter(|h| h.len() >= 3 && point_in(&ring, h[0])).collect();
    if ring.len() < 3 {
        return None;
    }
    let (_, _, _, half) = frame(&ring);
    let (c, u, a, b) = axes(&ring, direction, across);
    let f = Frame { c, u };
    let to_frame = |r: &Vec<V2>| -> Vec<V2> { r.iter().map(|&p| f.to(p)).collect() };
    let framed: Vec<Vec<V2>> = std::iter::once(&ring).chain(holes.iter()).map(to_frame).collect();
    Some((half, slope_run(roof, &framed, a, b)))
}

fn slope_run(roof: &str, rings: &[Vec<V2>], a: f64, b: f64) -> Option<f64> {
    Some(match roof {
        "skillion" => 2.0 * b,
        "saltbox" | "gabled_height_moved" => b * (1.0 + SALTBOX_RIDGE),
        "gabled" | "half-hipped" | "side_hipped" | "side_half-hipped" | "hipped-and-gabled" | "gambrel" | "bellcast_gable" | "crosspitched" | "butterfly" | "round" => b,
        "hipped" | "pyramidal" | "cone" | "mansard" | "concave" => deepest(rings, a, b).1,
        "sawtooth" => 2.0 * b / teeth(b) as f64,
        _ => return None,
    })
}

const SALTBOX_RIDGE: f64 = 0.4;

fn teeth(b: f64) -> usize {
    ((2.0 * b / 7.0).round() as usize).clamp(2, 30)
}

const GLASS: [u8; 3] = [0x9c, 0xc4, 0xd8];

pub fn host(ds: &DataSet, p: Prim) -> Option<Prim> {
    match p {
        Prim::Way(w) if kind(ds, p) == Some(Kind::Part) => crate::building_of(ds, w),
        _ => None,
    }
}

pub fn placed(ds: &DataSet, p: Prim) -> Shape {
    let mut shape = shape_of(ds, p);
    if shape.roof_only && ds.tag(p, "min_height").is_none() && ds.tag(p, "building:min_level").is_none()
        && let Some(b) = host(ds, p)
    {
        let mid = match p {
            Prim::Way(w) => ds.mean_of(ds.way(w).ring()),
            _ => None,
        };
        let parts = crate::parts_of(ds, b);
        let on_parts = mid.and_then(|m| {
            parts
                .iter()
                .filter(|&&w| Prim::Way(w) != p && ds.tag(Prim::Way(w), "building:part") != Some("roof") && !crate::underground(ds, Prim::Way(w)))
                .filter(|&&w| mapache_core::multipolygon::area_contains(ds, Prim::Way(w), m))
                .map(|&w| shape_of(ds, Prim::Way(w)).eaves)
                .reduce(f64::max)
        });
        let under = shape_of(ds, b);
        let lift = on_parts.unwrap_or(under.eaves.max(under.base)) - shape.base;
        shape.base += lift;
        shape.eaves += lift;
        shape.top = match ds.tag(p, "height").and_then(meters) {
            Some(h) => h.max(shape.base + 0.5),
            None => shape.top + lift,
        };
    }
    shape
}

fn local(f: &Flat, p: LatLon) -> [f64; 2] {
    f.to_xy(p)
}

pub fn scene(ds: &DataSet, center: LatLon, radius: f64, max: usize) -> Scene {
    scene_with(ds, center, radius, max, false)
}

pub struct Snapshot(pub mapache_core::excerpt::Excerpt);

pub fn snapshot(ds: &DataSet, center: LatLon, radius: f64) -> Snapshot {
    snapshot_in(ds, &Flat::bbox_around(center, radius * 1.3))
}

pub fn snapshot_in(ds: &DataSet, bb: &mapache_core::BBox) -> Snapshot {
    let bb = *bb;
    Snapshot(mapache_core::excerpt::Excerpt::new(ds, &bb, |ds, p| match p {
        Prim::Node(_) => false,
        Prim::Way(_) => kind(ds, p).is_some(),
        Prim::Relation(_) => kind(ds, p).is_some() || ds.tag(p, "type") == Some("building"),
    }))
}

impl Snapshot {
    pub fn mesh(&self, area: &mapache_editor::module::Area3d, max: usize) -> mapache_editor::module::Mesh3d {
        let s = scene_where(&self.0.ds, area.origin, &area.bbox(0.0), &|m| area.holds(m), max, area.below, area.far);
        let mut solids: Vec<Prim> = s.tris.iter().map(|t| t.prim).collect();
        solids.sort();
        solids.dedup();
        let guessed: rustc_hash::FxHashSet<Prim> = solids.into_iter().filter(|&p| crate::height_of(&self.0.ds, p).is_none()).collect();
        let mut m = mesh(s);
        let ds = &self.0.ds;
        let buildings = ds.way_indices().map(Prim::Way).chain(ds.relation_indices().map(Prim::Relation)).filter(|&p| ds.is_live(p) && kind(ds, p) == Some(Kind::Building));
        let f = Flat::new(area.origin);
        for b in buildings {
            let parts = crate::parts_of(ds, b);
            if parts.is_empty() {
                continue;
            }
            for w in parts {
                m.seat_with.push((self.0.original(Prim::Way(w)), self.0.original(b)));
            }
            let outline = crate::rings_of(ds, b).0.into_iter().flatten().map(|q| local(&f, q).map(|v| v as f32)).collect();
            m.feet.push((self.0.original(b), outline));
        }
        for t in &mut m.tris {
            t.guessed = guessed.contains(&t.prim);
            t.prim = self.0.original(t.prim);
        }
        m.edges.iter_mut().for_each(|e| e.prim = self.0.original(e.prim));
        m
    }

    pub fn scene(&self, center: LatLon, radius: f64, max: usize, below: bool) -> Scene {
        let mut s = scene_with(&self.0.ds, center, radius, max, below);
        s.tris.iter_mut().for_each(|t| t.prim = self.0.original(t.prim));
        s.edges.iter_mut().for_each(|e| e.prim = self.0.original(e.prim));
        s
    }
}

pub fn depth(ds: &DataSet, p: Prim) -> Option<f64> {
    let under = ds.tag(p, "building:levels:underground").and_then(whole).filter(|&l| l > 0).map(|l| l as f64 * LEVEL_HEIGHT);
    if crate::underground(ds, p) {
        let own = height_of(ds, p).filter(|&h| h > 0.0);
        return Some(under.or(own).unwrap_or(LEVEL_HEIGHT));
    }
    under
}

pub fn scene_with(ds: &DataSet, center: LatLon, radius: f64, max: usize, below: bool) -> Scene {
    let reach = radius * 1.2;
    let bb = Flat::bbox_around(center, radius);
    scene_where(ds, center, &bb, &|m| m[0].hypot(m[1]) <= reach, max, below, false)
}

#[allow(clippy::too_many_arguments)]
pub fn scene_where(ds: &DataSet, center: LatLon, bb: &mapache_core::BBox, keep: &dyn Fn(V2) -> bool, max: usize, below: bool, flat_roofs: bool) -> Scene {
    let bb = *bb;
    let f = Flat::new(center);
    let ways: Vec<(f64, WayIdx)> = ds
        .ways_in(&bb)
        .into_iter()
        .filter(|&w| kind(ds, Prim::Way(w)).is_some())
        .filter_map(|w| {
            let n = &ds.way(w).nodes;
            let m = local(&f, ds.coord(n[0]));
            keep(m).then_some((m[0].hypot(m[1]), w))
        })
        .collect();
    let mut rels: Vec<RelIdx> = Vec::new();
    for w in ds.ways_in(&bb) {
        for &r in ds.relations_of(Prim::Way(w)) {
            if !rels.contains(&r) && kind(ds, Prim::Relation(r)).is_some() {
                rels.push(r);
            }
        }
    }
    let mut found: Vec<(f64, Prim)> = ways.into_iter().map(|(d, w)| (d, Prim::Way(w))).collect();
    for r in rels {
        if let Some(n) = ds.relation(r).members.iter().find_map(|m| if let Prim::Way(w) = m.prim { ds.way(w).nodes.first().copied() } else { None }) {
            let m = local(&f, ds.coord(n));
            if keep(m) {
                found.push((m[0].hypot(m[1]), Prim::Relation(r)));
            }
        }
    }
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.truncate(max);
    type Rings = Vec<(Vec<NodeIdx>, Vec<Vec<NodeIdx>>)>;
    let mut solids: Vec<(Prim, Rings, Shape)> = Vec::new();
    let mut basements: Vec<(Prim, Rings, f64)> = Vec::new();
    for (_, p) in found {
        let rings = mapache_core::multipolygon::area_polygons(ds, p);
        if rings.is_empty() {
            continue;
        }
        if below {
            let by_parts = || kind(ds, p) == Some(Kind::Building) && crate::parts_of(ds, p).into_iter().any(|w| !crate::underground(ds, Prim::Way(w)) && ds.tag(Prim::Way(w), "building:levels:underground").is_some());
            if let Some(d) = depth(ds, p).filter(|_| !by_parts()) {
                basements.push((p, rings.clone(), d));
            }
        }
        if crate::underground(ds, p) {
            continue;
        }
        if kind(ds, p) == Some(Kind::Building) && rings.iter().any(|(o, _)| crate::has_parts(ds, o, p, true)) {
            continue;
        }
        let mut shape = placed(ds, p);
        if flat_roofs {
            shape.roof = "flat".into();
            shape.eaves = shape.top;
        }
        solids.push((p, rings, shape));
    }
    let left = |ring: &[NodeIdx], outer: bool| {
        let pts: Vec<V2> = ring.iter().map(|&n| local(&f, ds.coord(n))).collect();
        (signed_area(&pts) > 0.0) == outer
    };
    let mut by_edge: rustc_hash::FxHashMap<(NodeIdx, NodeIdx), Vec<(usize, bool)>> = Default::default();
    for (i, (_, rings, _)) in solids.iter().enumerate() {
        for (o, holes) in rings {
            for (ring, outer) in std::iter::once((o, true)).chain(holes.iter().map(|h| (h, false))) {
                let ccw = left(ring, outer);
                for e in ring.windows(2) {
                    let up = (e[0] < e[1]) == ccw;
                    by_edge.entry((e[0].min(e[1]), e[0].max(e[1]))).or_default().push((i, up));
                }
            }
        }
    }
    let mut s = Scene::default();
    for (i, (p, rings, shape)) in solids.iter().enumerate() {
        let covered = |e: &[NodeIdx]| -> Option<f64> {
            let list = by_edge.get(&(e[0].min(e[1]), e[0].max(e[1])))?;
            let mine = list.iter().find(|(j, _)| *j == i)?.1;
            list.iter().filter(|&&(j, up)| j != i && up != mine && solids[j].2.base <= shape.base + 0.01).map(|&(j, _)| solids[j].2.eaves).reduce(f64::max).filter(|&h| h > shape.base)
        };
        let to_local = |ring: &[NodeIdx]| -> Vec<[f64; 2]> { ring[..ring.len().saturating_sub(1)].iter().map(|&n| local(&f, ds.coord(n))).collect() };
        let before = s.tris.len();
        for (outer, holes) in rings {
            let hidden: Vec<(V2, V2, f64)> = std::iter::once(outer)
                .chain(holes)
                .flat_map(|r| r.windows(2))
                .filter_map(|e| covered(e).map(|h| (local(&f, ds.coord(e[0])), local(&f, ds.coord(e[1])), h)))
                .collect();
            let outer_l = to_local(outer);
            let holes_l: Vec<Vec<[f64; 2]>> = holes.iter().map(|h| to_local(h)).collect();
            solid(&outer_l, &holes_l, &hidden, shape, *p, &mut s.tris, &mut s.edges);
            s.extent = outer_l.iter().map(|q| q[0].hypot(q[1]) as f32).fold(s.extent, f32::max);
        }
        if s.tris.len() > before {
            s.solids += 1;
            s.top = s.top.max(shape.top as f32);
        }
    }
    for (p, rings, d) in basements {
        let shape = Shape { base: -d, eaves: -BASEMENT_GAP, top: -BASEMENT_GAP, roof: "flat".into(), wall: [0x9a, 0x94, 0x8a], roof_color: [0x9a, 0x94, 0x8a], ..Default::default() };
        let to_local = |ring: &[NodeIdx]| -> Vec<[f64; 2]> { ring[..ring.len().saturating_sub(1)].iter().map(|&n| local(&f, ds.coord(n))).collect() };
        let before = s.tris.len();
        for (outer, holes) in &rings {
            let holes_l: Vec<Vec<[f64; 2]>> = holes.iter().map(|h| to_local(h)).collect();
            solid(&to_local(outer), &holes_l, &[], &shape, p, &mut s.tris, &mut s.edges);
        }
        for t in &mut s.tris[before..] {
            t.under = true;
        }
    }
    s
}

const BASEMENT_GAP: f64 = mapache_core::building::UNDER_GAP;

type V2 = [f64; 2];

use mapache_core::plane::{cross, sub};

use mapache_core::plane::{ring_contains as point_in, signed_area};

fn clean(r: &[V2]) -> Vec<V2> {
    let mut out: Vec<V2> = Vec::new();
    for &p in r {
        if out.last().is_none_or(|q: &V2| (q[0] - p[0]).abs() + (q[1] - p[1]).abs() > 1e-6) {
            out.push(p);
        }
    }
    while out.len() > 1 && (out[0][0] - out[out.len() - 1][0]).abs() + (out[0][1] - out[out.len() - 1][1]).abs() <= 1e-6 {
        out.pop();
    }
    let mut i = 0;
    while out.len() > 3 && i < out.len() {
        let n = out.len();
        let (a, b, c) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n]);
        if cross(sub(b, a), sub(c, b)).abs() < 1e-9 {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

fn straighten(r: &[V2]) -> Vec<V2> {
    let mut out = r.to_vec();
    let mut i = 0;
    while out.len() > 3 && i < out.len() {
        let n = out.len();
        let (a, b, c) = (out[(i + n - 1) % n], out[i], out[(i + 1) % n]);
        let ac = sub(c, a);
        let len = ac[0].hypot(ac[1]);
        let off = if len > 1e-9 { cross(ac, sub(b, a)).abs() / len } else { f64::MAX };
        let ahead = (b[0] - a[0]) * ac[0] + (b[1] - a[1]) * ac[1] > 0.0 && (c[0] - b[0]) * ac[0] + (c[1] - b[1]) * ac[1] > 0.0;
        if off < 0.05 && ahead {
            out.remove(i);
        } else {
            i += 1;
        }
    }
    out
}

pub fn triangulate_rings(rings: &[Vec<V2>]) -> Vec<[V2; 3]> {
    match mapache_core::plane::triangles(rings) {
        t if t.is_empty() && !rings.is_empty() => triangulate(&bridge(&rings[0], &rings[1..])),
        t => t,
    }
}

pub fn triangulate(r: &[V2]) -> Vec<[V2; 3]> {
    let mut pts = clean(r);
    if pts.len() < 3 {
        return Vec::new();
    }
    if signed_area(&pts) < 0.0 {
        pts.reverse();
    }
    let mut out = Vec::new();
    let mut guard = 0;
    while pts.len() > 3 && guard < 10_000 {
        guard += 1;
        let n = pts.len();
        let mut cut = None;
        for i in 0..n {
            let (a, b, c) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
            if cross(sub(b, a), sub(c, b)) <= 1e-12 {
                continue;
            }
            let inside = pts.iter().any(|&p| {
                if p == a || p == b || p == c {
                    return false;
                }
                let (d1, d2, d3) = (cross(sub(b, a), sub(p, a)), cross(sub(c, b), sub(p, b)), cross(sub(a, c), sub(p, c)));
                d1 >= 0.0 && d2 >= 0.0 && d3 >= 0.0
            });
            if !inside {
                cut = Some(i);
                break;
            }
        }
        let i = cut.unwrap_or(1);
        out.push([pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]]);
        pts.remove(i);
    }
    if pts.len() == 3 {
        out.push([pts[0], pts[1], pts[2]]);
    }
    out
}

struct Frame {
    c: V2,
    u: V2,
}

impl Frame {
    fn to(&self, p: V2) -> V2 {
        let (d, v) = (sub(p, self.c), [-self.u[1], self.u[0]]);
        [d[0] * self.u[0] + d[1] * self.u[1], d[0] * v[0] + d[1] * v[1]]
    }

    fn from(&self, q: V2) -> V2 {
        let v = [-self.u[1], self.u[0]];
        [self.c[0] + q[0] * self.u[0] + q[1] * v[0], self.c[1] + q[0] * self.u[1] + q[1] * v[1]]
    }
}

fn extent(r: &[V2], u: V2) -> (V2, V2, f64, f64) {
    let f = Frame { c: [0.0, 0.0], u };
    let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
    for &p in r {
        let [x, y] = f.to(p);
        x0 = x0.min(x);
        x1 = x1.max(x);
        y0 = y0.min(y);
        y1 = y1.max(y);
    }
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    (f.from([cx, cy]), u, (x1 - x0) / 2.0, (y1 - y0) / 2.0)
}

pub(crate) fn frame(r: &[V2]) -> (V2, V2, f64, f64) {
    let mut best = ([0.0, 0.0], [1.0, 0.0], 0.0, 0.0, f64::MAX);
    for i in 0..r.len() {
        let e = sub(r[(i + 1) % r.len()], r[i]);
        let len = e[0].hypot(e[1]);
        if len < 1e-6 {
            continue;
        }
        let (c, u, a, b) = extent(r, [e[0] / len, e[1] / len]);
        let area = a * b;
        if area < best.4 {
            best = if a >= b { (c, u, a, b, area) } else { (c, [-u[1], u[0]], b, a, area) };
        }
    }
    (best.0, best.1, best.2, best.3)
}

pub fn axes(r: &[V2], direction: Option<f64>, across: bool) -> (V2, V2, f64, f64) {
    if let Some(d) = direction {
        let (s, c) = d.to_radians().sin_cos();
        let v = [-s, -c];
        return extent(r, [v[1], -v[0]]);
    }
    let (c, u, a, b) = frame(r);
    if across { (c, [-u[1], u[0]], b, a) } else { (c, u, a, b) }
}

fn clip(poly: &[V2], n: V2, c: f64) -> Vec<V2> {
    mapache_core::plane::clip_half(poly, |p| n[0] * p[0] + n[1] * p[1] - c)
}

struct Facet {
    region: Vec<(V2, f64)>,
    plane: [f64; 3],
}

enum Roof {
    Facets(Vec<Facet>, Vec<[[f64; 3]; 3]>),
    Apex(V2, f64),
    Field(Box<dyn Fn(f64) -> f64>),
}

fn lowest(planes: &[[f64; 3]]) -> Vec<Facet> {
    planes
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let region = planes
                .iter()
                .enumerate()
                .filter(|&(j, _)| j != i)
                .filter_map(|(j, q)| {
                    let n = [p[1] - q[1], p[2] - q[2]];
                    let c = q[0] - p[0];
                    if n[0].abs() + n[1].abs() < 1e-12 {
                        return if c > 1e-9 || (c.abs() <= 1e-9 && i < j) { None } else { Some(([0.0, 0.0], -1.0)) };
                    }
                    Some((n, c))
                })
                .collect();
            Facet { region, plane: *p }
        })
        .collect()
}

fn side_plane(p: V2, q: V2, slope: f64, inset: f64, from: f64) -> [f64; 3] {
    let len = (q[0] - p[0]).hypot(q[1] - p[1]).max(1e-9);
    let n = [-(q[1] - p[1]) / len, (q[0] - p[0]) / len];
    [from - slope * (n[0] * p[0] + n[1] * p[1] + inset), slope * n[0], slope * n[1]]
}

fn sees(r: &[V2], p: V2) -> bool {
    let n = r.len();
    (0..n).all(|i| cross(sub(r[(i + 1) % n], r[i]), sub(p, r[i])) > 1e-9)
}

fn convex(r: &[V2]) -> bool {
    let n = r.len();
    (0..n).all(|i| cross(sub(r[(i + 1) % n], r[i]), sub(r[(i + 2) % n], r[(i + 1) % n])) >= -1e-9)
}

fn to_outline(rings: &[Vec<V2>], p: V2) -> f64 {
    rings
        .iter()
        .flat_map(|r| (0..r.len()).map(move |i| (r[i], r[(i + 1) % r.len()])))
        .map(|(a, b)| mapache_core::plane::segment_distance(p, a, b))
        .fold(f64::MAX, f64::min)
}

fn skeleton(rings: &[Vec<V2>], p: V2) -> (f64, usize) {
    let mut best = (f64::MAX, usize::MAX);
    let mut k = 0;
    for r in rings {
        let n = r.len();
        let normal = |i: usize| {
            let (a, b) = (r[i], r[(i + 1) % n]);
            let len = (b[0] - a[0]).hypot(b[1] - a[1]).max(1e-9);
            [-(b[1] - a[1]) / len, (b[0] - a[0]) / len]
        };
        for i in 0..n {
            let (a, b) = (r[i], r[(i + 1) % n]);
            let nm = normal(i);
            let d = nm[0] * (p[0] - a[0]) + nm[1] * (p[1] - a[1]);
            let (np, nn) = (normal((i + n - 1) % n), normal((i + 1) % n));
            let ba = [np[0] + nm[0], np[1] + nm[1]];
            let bb = [nm[0] + nn[0], nm[1] + nn[1]];
            let ahead = cross(ba, sub(p, a)) * cross(ba, sub(b, a)) >= -1e-9;
            let behind = cross(bb, sub(p, b)) * cross(bb, sub(a, b)) >= -1e-9;
            if d >= -1e-9 && ahead && behind && d < best.0 {
                best = (d, k);
            }
            k += 1;
        }
    }
    if best.1 == usize::MAX { (to_outline(rings, p), usize::MAX) } else { best }
}

fn deepest(rings: &[Vec<V2>], a: f64, b: f64) -> (V2, f64) {
    let n = 24;
    let mut best = ([0.0, 0.0], 0.0);
    for i in 0..=n {
        for j in 0..=n {
            let p = [-a + 2.0 * a * i as f64 / n as f64, -b + 2.0 * b * j as f64 / n as f64];
            let inside = rings.iter().enumerate().all(|(k, r)| point_in(r, p) == (k == 0));
            if inside {
                let d = to_outline(rings, p);
                let mid = |q: V2| q[0].hypot(q[1]);
                if d > best.1 + 1e-6 || ((d - best.1).abs() <= 1e-6 && mid(p) < mid(best.0)) {
                    best = (p, d);
                }
            }
        }
    }
    best
}

const ONION: [(f64, f64); 10] = [(1.0, 0.0), (1.12, 0.1), (1.2, 0.22), (1.16, 0.34), (1.0, 0.46), (0.72, 0.58), (0.45, 0.7), (0.22, 0.82), (0.08, 0.92), (0.0, 1.0)];

fn roof(shape: &str, rings: &[Vec<V2>], a: f64, b: f64, h: f64) -> Roof {
    let facets = |fs: Vec<Facet>| Roof::Facets(fs, Vec::new());
    let one = |plane| facets(vec![Facet { region: vec![], plane }]);
    let strips = |profile: &[(f64, f64)]| -> Roof {
        facets(
            profile
                .windows(2)
                .filter(|w| w[1].0 > w[0].0 + 1e-9)
                .map(|w| {
                    let ((y0, h0), (y1, h1)) = (w[0], w[1]);
                    let hy = (h1 - h0) / (y1 - y0);
                    Facet { region: vec![([0.0, -1.0], -y0), ([0.0, 1.0], y1)], plane: [h0 - hy * y0, 0.0, hy] }
                })
                .collect(),
        )
    };
    let outer = &rings[0];
    let plain = rings.len() == 1 && convex(outer);
    let every_side = matches!(shape, "hipped" | "mansard" | "pyramidal" | "cone" | "concave" | "dome" | "onion");
    let (top_at, reach) = if every_side { deepest(rings, a, b) } else { ([0.0, 0.0], b) };
    let reach = reach.max(0.1);
    let (c, w) = (h * 0.7, reach * 0.25);
    let s = h / b;
    match shape {
        "skillion" => one([h / 2.0, 0.0, h / (2.0 * b)]),
        "gabled" => facets(lowest(&[[h, 0.0, -s], [h, 0.0, s]])),
        "saltbox" | "gabled_height_moved" => {
            let r = b * SALTBOX_RIDGE;
            facets(lowest(&[[h * b / (r + b), 0.0, h / (r + b)], [h * b / (b - r), 0.0, -h / (b - r)]]))
        }
        "gambrel" => {
            let (c, s1, s2) = (h * 0.65, h * 0.65 / (0.4 * b), h * 0.35 / (0.6 * b));
            facets(lowest(&[[s1 * b, 0.0, -s1], [s1 * b, 0.0, s1], [c + s2 * 0.6 * b, 0.0, -s2], [c + s2 * 0.6 * b, 0.0, s2]]))
        }
        "half-hipped" | "side_half-hipped" => {
            let c = h * 0.55;
            let run = (0.5 * b).min(0.4 * a).max(0.1);
            let t = (h - c) / run;
            let mut planes = vec![[h, 0.0, -s], [h, 0.0, s], [c + t * a, -t, 0.0]];
            if shape == "half-hipped" {
                planes.push([c + t * a, t, 0.0]);
            }
            facets(lowest(&planes))
        }
        "side_hipped" => facets(lowest(&[[h, 0.0, -s], [h, 0.0, s], [s * a, -s, 0.0]])),
        "hipped-and-gabled" => {
            let c = (0.5 * h).min(0.8 * s * a);
            let x0 = a - c / s;
            let yc = (h - c) / s;
            let mut fs = Vec::new();
            for sy in [1.0, -1.0] {
                fs.push(Facet { region: vec![([0.0, -sy], 0.0), ([1.0, 0.0], x0), ([-1.0, 0.0], x0)], plane: [h, 0.0, -s * sy] });
            }
            let mut gables = Vec::new();
            for sx in [1.0f64, -1.0] {
                for sy in [1.0, -1.0] {
                    fs.push(Facet { region: vec![([0.0, -sy], 0.0), ([-sx, 0.0], -x0), ([s * sx, -s * sy], s * a - h)], plane: [h, 0.0, -s * sy] });
                }
                fs.push(Facet { region: vec![([-sx, 0.0], -x0), ([-s * sx, s], h - s * a), ([-s * sx, -s], h - s * a)], plane: [s * a, -s * sx, 0.0] });
                let (p, q, top) = ([sx * x0, -yc, c], [sx * x0, yc, c], [sx * x0, 0.0, h]);
                gables.push(if sx > 0.0 { [p, q, top] } else { [q, p, top] });
            }
            Roof::Facets(fs, gables)
        }
        "crosspitched" => {
            let (sy, sx) = (h / b, h / a.max(0.1));
            let mut fs = Vec::new();
            for qx in [1.0, -1.0] {
                for qy in [1.0, -1.0] {
                    let quadrant = [([-qx, 0.0], 0.0), ([0.0, -qy], 0.0)];
                    let mut along = quadrant.to_vec();
                    along.push(([-sx * qx, sy * qy], 0.0));
                    fs.push(Facet { region: along, plane: [h, 0.0, -sy * qy] });
                    let mut cross = quadrant.to_vec();
                    cross.push(([sx * qx, -sy * qy], 0.0));
                    fs.push(Facet { region: cross, plane: [h, -sx * qx, 0.0] });
                }
            }
            facets(fs)
        }
        "sawtooth" => {
            let n = teeth(b);
            let step = 2.0 * b / n as f64;
            let mut profile = Vec::new();
            for i in 0..n {
                let y0 = -b + step * i as f64;
                profile.push((y0, 0.0));
                profile.push((y0 + step * 0.97, h));
            }
            profile.push((b, h));
            strips(&profile)
        }
        "butterfly" => strips(&[(-b, h), (0.0, 0.0), (b, h)]),
        "bellcast_gable" => {
            let n = 6;
            let up = |t: f64| h * (0.3 * t + 0.7 * t * t);
            let profile: Vec<(f64, f64)> = (0..=2 * n)
                .map(|i| {
                    let y = -b + b * i as f64 / n as f64;
                    (y, up(1.0 - y.abs() / b))
                })
                .collect();
            strips(&profile)
        }
        "round" => {
            let n = 8;
            let profile: Vec<(f64, f64)> = (0..=n)
                .map(|i| {
                    let y = -b + 2.0 * b * i as f64 / n as f64;
                    (y, h * (1.0 - (y / b).powi(2)).max(0.0).sqrt())
                })
                .collect();
            strips(&profile)
        }
        "hipped" if plain && outer.len() > 32 => Roof::Apex(top_at, 1.0),
        "mansard" if plain && outer.len() > 32 => Roof::Field(Box::new(move |d| if d < w { c * d / w } else { (c + (h - c) * (d - w) / (reach - w).max(0.1)).min(h) })),
        "hipped" if plain => facets(lowest(&(0..outer.len()).map(|i| side_plane(outer[i], outer[(i + 1) % outer.len()], h / reach, 0.0, 0.0)).collect::<Vec<_>>())),
        "mansard" if plain => {
            let n = outer.len();
            let mut planes: Vec<[f64; 3]> = (0..n).map(|i| side_plane(outer[i], outer[(i + 1) % n], c / w, 0.0, 0.0)).collect();
            planes.extend((0..n).map(|i| side_plane(outer[i], outer[(i + 1) % n], (h - c) / (reach - w).max(0.1), w, c)));
            facets(lowest(&planes))
        }
        "hipped" => Roof::Field(Box::new(move |d| h * (d / reach).min(1.0))),
        "mansard" => Roof::Field(Box::new(move |d| if d < w { c * d / w } else { (c + (h - c) * (d - w) / (reach - w).max(0.1)).min(h) })),
        "pyramidal" | "cone" if rings.len() == 1 && sees(outer, top_at) => Roof::Apex(top_at, 1.0),
        "concave" if rings.len() == 1 && sees(outer, top_at) => Roof::Apex(top_at, 1.8),
        "pyramidal" | "cone" => Roof::Field(Box::new(move |d| h * (d / reach).min(1.0))),
        "concave" => Roof::Field(Box::new(move |d| h * (d / reach).min(1.0).powf(1.8))),
        "dome" | "onion" => Roof::Field(Box::new(move |d| h * (1.0 - (1.0 - (d / reach).min(1.0)).powi(2)).sqrt())),
        _ => one([0.0, 0.0, 0.0]),
    }
}

fn on_outline(rings: &[Vec<V2>], p: V2, q: V2) -> bool {
    let near = |s0: V2, s1: V2, x: V2| {
        let d = sub(s1, s0);
        let len2 = d[0] * d[0] + d[1] * d[1];
        if len2 < 1e-12 {
            return false;
        }
        let t = ((x[0] - s0[0]) * d[0] + (x[1] - s0[1]) * d[1]) / len2;
        let c = [s0[0] + d[0] * t, s0[1] + d[1] * t];
        (-1e-6..=1.0 + 1e-6).contains(&t) && (x[0] - c[0]).hypot(x[1] - c[1]) < 0.02
    };
    rings.iter().any(|ring| {
        (0..ring.len()).any(|i| {
            let (s0, s1) = (ring[i], ring[(i + 1) % ring.len()]);
            near(s0, s1, p) && near(s0, s1, q)
        })
    })
}

fn covered_to(segs: &[(V2, V2, f64)], p: V2, q: V2) -> Option<f64> {
    segs.iter().filter(|s| on_outline(&[vec![s.0, s.1]], p, q)).map(|s| s.2).reduce(f64::max)
}

use mapache_core::plane::segments_cross as crosses;

pub fn bridge(outer: &[V2], holes: &[Vec<V2>]) -> Vec<V2> {
    let mut poly = outer.to_vec();
    let mut holes: Vec<Vec<V2>> = holes.iter().filter(|h| h.len() >= 3).cloned().collect();
    holes.sort_by(|a, b| {
        let mx = |h: &Vec<V2>| h.iter().map(|p| p[0]).fold(f64::MIN, f64::max);
        mx(b).total_cmp(&mx(a))
    });
    for k in 0..holes.len() {
        let hole = &holes[k];
        let m = (0..hole.len()).max_by(|&i, &j| hole[i][0].total_cmp(&hole[j][0])).unwrap();
        let hp = hole[m];
        let edges = |pts: &[V2]| (0..pts.len()).map(|i| (pts[i], pts[(i + 1) % pts.len()])).collect::<Vec<_>>();
        let mut blocking = edges(&poly);
        for h in &holes[k..] {
            blocking.extend(edges(h));
        }
        let visible = |o: V2| blocking.iter().all(|&(a, b)| a == o || b == o || a == hp || b == hp || !crosses(hp, o, a, b));
        let Some(oi) = (0..poly.len()).filter(|&i| visible(poly[i])).min_by(|&i, &j| {
            let d = |i: usize| (poly[i][0] - hp[0]).hypot(poly[i][1] - hp[1]);
            d(i).total_cmp(&d(j))
        }) else {
            continue;
        };
        let mut joined = poly[..=oi].to_vec();
        joined.extend((0..=hole.len()).map(|t| hole[(m + t) % hole.len()]));
        joined.push(poly[oi]);
        joined.extend_from_slice(&poly[oi + 1..]);
        poly = joined;
    }
    poly
}

fn split_where(t: [[f64; 3]; 3], busy: &dyn Fn(&[[f64; 3]; 3]) -> bool, max: f64, min: f64, depth: u8, out: &mut Vec<[[f64; 3]; 3]>) {
    let len = |a: [f64; 3], b: [f64; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let sides = [len(t[0], t[1]), len(t[1], t[2]), len(t[2], t[0])];
    let (i, longest) = sides.iter().copied().enumerate().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    if depth == 0 || (longest <= max && (longest <= min || !busy(&t))) {
        out.push(t);
        return;
    }
    let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
    let m = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0];
    split_where([a, m, c], busy, max, min, depth - 1, out);
    split_where([m, b, c], busy, max, min, depth - 1, out);
}

const MIN_AREA: f64 = 0.01;

pub fn solid(ring: &[V2], holes: &[Vec<V2>], hidden: &[(V2, V2, f64)], shape: &Shape, prim: Prim, out: &mut Vec<Tri>, edges: &mut Vec<Edge>) {
    let mut ring = straighten(&clean(ring));
    if ring.len() < 3 || signed_area(&ring).abs() < MIN_AREA {
        return;
    }
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    let holes: Vec<Vec<V2>> = holes
        .iter()
        .map(|h| {
            let mut h = straighten(&clean(h));
            if signed_area(&h) > 0.0 {
                h.reverse();
            }
            h
        })
        .filter(|h| h.len() >= 3 && signed_area(h).abs() >= MIN_AREA)
        .collect();
    let (base, eaves) = (shape.base, shape.eaves);
    let roof_h = shape.top - eaves;
    let tri = |p: [[f64; 3]; 3], color: [u8; 3], roof: bool| Tri { p: p.map(|v| v.map(|c| c as f32)), color, prim, roof, under: false };
    let edge = |edges: &mut Vec<Edge>, a: [f64; 3], b: [f64; 3]| edges.push(Edge { a: a.map(|c| c as f32), b: b.map(|c| c as f32), prim, floor: false });
    let wall = |out: &mut Vec<Tri>, edges: &mut Vec<Edge>, a: V2, b: V2, ha: f64, hb: f64| {
        let (ta, tb) = (eaves + ha, eaves + hb);
        let base = if shape.roof_only { eaves } else { covered_to(hidden, a, b).map_or(base, |h| h.max(base)) };
        if base >= ta.max(tb) - 0.01 {
            return;
        }
        let (ta, tb) = (ta.max(base), tb.max(base));
        if let Some(n) = shape.levels.filter(|_| !shape.roof_only) {
            let fh = eaves / n as f64;
            for i in 1..n {
                let z = fh * i as f64;
                if z > base + 0.05 && z < ta.min(tb) - 0.05 {
                    edges.push(Edge { a: [a[0], a[1], z].map(|c| c as f32), b: [b[0], b[1], z].map(|c| c as f32), prim, floor: true });
                }
            }
        }
        edge(edges, [a[0], a[1], base], [b[0], b[1], base]);
        edge(edges, [a[0], a[1], base], [a[0], a[1], ta]);
        edge(edges, [b[0], b[1], base], [b[0], b[1], tb]);
        let bands = (((ta.max(tb) - base) / 4.0).ceil() as usize).clamp(1, 40);
        let len = (b[0] - a[0]).hypot(b[1] - a[1]);
        let stretches = ((len / 6.0).ceil() as usize).clamp(1, 60);
        for k in 0..stretches {
            let (s0, s1) = (k as f64 / stretches as f64, (k + 1) as f64 / stretches as f64);
            let at = |t: f64| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
            let top = |t: f64| ta + (tb - ta) * t;
            let (pa, pb, ha, hb) = (at(s0), at(s1), top(s0), top(s1));
            for i in 0..bands {
                let (f0, f1) = (i as f64 / bands as f64, (i + 1) as f64 / bands as f64);
                let z = |top: f64, f: f64| base + (top - base) * f;
                let (a0, b0, a1, b1) = ([pa[0], pa[1], z(ha, f0)], [pb[0], pb[1], z(hb, f0)], [pa[0], pa[1], z(ha, f1)], [pb[0], pb[1], z(hb, f1)]);
                out.push(tri([a0, b0, b1], shape.wall, false));
                out.push(tri([a0, b1, a1], shape.wall, false));
            }
        }
    };

    if base > 0.05 {
        let (color, roof) = if shape.roof_only { (shape.roof_color, true) } else { (shape.wall, false) };
        let rings: Vec<Vec<V2>> = std::iter::once(ring.clone()).chain(holes.iter().cloned()).collect();
        for [p, mut q, mut r] in triangulate_rings(&rings) {
            if (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]) > 0.0 {
                std::mem::swap(&mut q, &mut r);
            }
            out.push(tri([p, q, r].map(|v| [v[0], v[1], base]), color, roof));
        }
    }

    let rings_profile: Option<Vec<(f64, f64)>> = match shape.roof.as_str() {
        "dome" => Some((0..=8).map(|i| (i as f64 * std::f64::consts::FRAC_PI_2 / 8.0).sin_cos()).map(|(s, c)| (c, s)).collect()),
        "onion" => Some(ONION.to_vec()),
        _ => None,
    };
    let n = ring.len() as f64;
    let mid = ring.iter().fold([0.0, 0.0], |s, p| [s[0] + p[0] / n, s[1] + p[1] / n]);
    if let Some(profile) = rings_profile.filter(|_| roof_h > 0.0 && holes.is_empty() && sees(&ring, mid)) {
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            wall(out, edges, p, q, 0.0, 0.0);
            edge(edges, [p[0], p[1], eaves], [q[0], q[1], eaves]);
        }
        let at = |p: V2, (k, z): (f64, f64)| [mid[0] + (p[0] - mid[0]) * k, mid[1] + (p[1] - mid[1]) * k, eaves + roof_h * z];
        for w in profile.windows(2) {
            for i in 0..ring.len() {
                let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                let (p0, q0, p1, q1) = (at(p, w[0]), at(q, w[0]), at(p, w[1]), at(q, w[1]));
                out.push(tri([p0, q0, q1], shape.roof_color, true));
                if w[1].0 > 1e-9 {
                    out.push(tri([p0, q1, p1], shape.roof_color, true));
                }
            }
        }
        return;
    }

    let (c, u, a, b) = axes(&ring, shape.direction, shape.across);
    let frame = Frame { c, u };
    let to_frame = |p: V2| frame.to(p);
    let from_frame = |q: V2| frame.from(q);
    let framed_rings: Vec<Vec<V2>> = std::iter::once(&ring).chain(holes.iter()).map(|r| r.iter().map(|&p| to_frame(p)).collect()).collect();
    let made = if roof_h > 0.0 && b > 0.1 { roof(&shape.roof, &framed_rings, a, b, roof_h) } else { roof("flat", &framed_rings, a, b, 0.0) };
    let fs = match made {
        Roof::Facets(fs, gables) => {
            for g in gables.into_iter().filter(|g| g.iter().all(|q| point_in(&framed_rings[0], [q[0] * 0.999, q[1] * 0.999]))) {
                let p3 = g.map(|q| {
                    let w = from_frame([q[0], q[1]]);
                    [w[0], w[1], eaves + q[2]]
                });
                out.push(tri(p3, shape.wall, false));
            }
            fs
        }
        Roof::Apex(top, k) => {
            let outer = &framed_rings[0];
            let bands = if k == 1.0 { 1 } else { 6 };
            let at = |q: V2, t: f64| {
                let w = from_frame([q[0] + (top[0] - q[0]) * t, q[1] + (top[1] - q[1]) * t]);
                [w[0], w[1], eaves + roof_h * t.powf(k)]
            };
            for i in 0..outer.len() {
                let (p, q) = (outer[i], outer[(i + 1) % outer.len()]);
                for j in 0..bands {
                    let (t0, t1) = (j as f64 / bands as f64, (j + 1) as f64 / bands as f64);
                    let (p0, q0, p1, q1) = (at(p, t0), at(q, t0), at(p, t1), at(q, t1));
                    out.push(tri([p0, q0, q1], shape.roof_color, true));
                    if j + 1 < bands {
                        out.push(tri([p0, q1, p1], shape.roof_color, true));
                    }
                    edge(edges, p0, p1);
                }
                wall(out, edges, from_frame(p), from_frame(q), 0.0, 0.0);
                edge(edges, at(p, 0.0), at(q, 0.0));
            }
            return;
        }
        Roof::Field(profile) => {
            let mut small = Vec::new();
            let corners: usize = framed_rings.iter().map(Vec::len).sum();
            let fine = (signed_area(&framed_rings[0]).abs().sqrt() / 50.0).max(0.25);
            let depth = if corners > 40 { 9 } else { 14 };
            let owner = |q: [f64; 3]| skeleton(&framed_rings, [q[0], q[1]]).1;
            for t in triangulate_rings(&framed_rings) {
                split_where(t.map(|q| [q[0], q[1], 0.0]), &|t: &[[f64; 3]; 3]| {
                    let o = owner(t[0]);
                    o != owner(t[1]) || o != owner(t[2])
                }, 6.0, fine, depth, &mut small);
            }
            let z = |q: V2| eaves + profile(skeleton(&framed_rings, q).0).clamp(0.0, roof_h);
            for t in small {
                out.push(tri(
                    t.map(|v| {
                        let w = from_frame([v[0], v[1]]);
                        [w[0], w[1], z([v[0], v[1]])]
                    }),
                    shape.roof_color,
                    true,
                ));
            }
            for r in &framed_rings {
                for i in 0..r.len() {
                    let (p, q) = (r[i], r[(i + 1) % r.len()]);
                    let (wp, wq) = (from_frame(p), from_frame(q));
                    wall(out, edges, wp, wq, 0.0, 0.0);
                    edge(edges, [wp[0], wp[1], eaves], [wq[0], wq[1], eaves]);
                }
            }
            return;
        }
    };
    let base = triangulate_rings(&framed_rings);
    let mut drawn: rustc_hash::FxHashSet<[i64; 4]> = Default::default();
    let key = |p: V2, q: V2| {
        let k = |v: V2| [(v[0] * 1e4).round() as i64, (v[1] * 1e4).round() as i64];
        let (a, b) = (k(p), k(q));
        if a <= b { [a[0], a[1], b[0], b[1]] } else { [b[0], b[1], a[0], a[1]] }
    };
    for f in &fs {
        let height = |q: V2| (f.plane[0] + f.plane[1] * q[0] + f.plane[2] * q[1]).clamp(0.0, roof_h.max(0.0));
        let on_region = |p: V2, q: V2| f.region.iter().any(|&(n, k)| n[0].abs() + n[1].abs() > 1e-12 && [p, q].iter().all(|v| (n[0] * v[0] + n[1] * v[1] - k).abs() < 1e-6 * (1.0 + k.abs())));
        for t in &base {
            let mut piece = t.to_vec();
            for &(n, k) in &f.region {
                piece = clip(&piece, n, k);
                if piece.len() < 3 {
                    break;
                }
            }
            piece.dedup_by(|a, b| (a[0] - b[0]).abs() + (a[1] - b[1]).abs() < 1e-9);
            while piece.len() > 1 && (piece[0][0] - piece[piece.len() - 1][0]).abs() + (piece[0][1] - piece[piece.len() - 1][1]).abs() < 1e-9 {
                piece.pop();
            }
            if piece.len() < 3 || signed_area(&piece).abs() < 1e-9 {
                continue;
            }
            for i in 1..piece.len() - 1 {
                let p3 = [piece[0], piece[i], piece[i + 1]].map(|q| {
                    let w = from_frame(q);
                    [w[0], w[1], eaves + height(q)]
                });
                out.push(tri(p3, shape.roof_color, true));
            }
            let n = piece.len();
            for i in 0..n {
                let (p, q) = (piece[i], piece[(i + 1) % n]);
                let outline = on_outline(&framed_rings, p, q);
                if outline {
                    wall(out, edges, from_frame(p), from_frame(q), height(p), height(q));
                }
                let curve = matches!(shape.roof.as_str(), "round" | "bellcast_gable");
                if (outline || (!curve && on_region(p, q))) && drawn.insert(key(p, q)) {
                    let (wp, wq) = (from_frame(p), from_frame(q));
                    edge(edges, [wp[0], wp[1], eaves + height(p)], [wq[0], wq[1], eaves + height(q)]);
                }
            }
        }
    }
}
