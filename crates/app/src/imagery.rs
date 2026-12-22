use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};

use eframe::egui::{self, ColorImage, Pos2, Rect, RichText, TextureHandle};
use mapache_core::{BBox, EastNorth, LatLon};
use mapache_editor::config::SavedOffset;
use crate::i18n::{tr, trf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Tms,
    Wms,
    Bing,
}

#[derive(Clone, Debug)]
pub struct Source {
    pub id: String,
    pub name: String,
    pub url: String,
    pub kind: SourceKind,
    pub min_zoom: u8,
    pub max_zoom: u8,
    pub attribution: String,
    pub category: String,
    pub best: bool,
    pub overlay: bool,
    pub bbox: Option<BBox>,
    rings: Vec<Vec<LatLon>>,
    pub needs_key: Option<String>,
    pub headers: Vec<(String, String)>,
    pub crs: Option<(String, Arc<mapache_io::proj::Crs>)>,
}

pub const KEY_PROVIDERS: &[(&str, &str, &str)] = &[
    ("mapbox", "Mapbox access token", "https://account.mapbox.com/access-tokens/"),
    ("bing", "Bing Maps key", "https://www.bingmapsportal.com/"),
    ("thunderforest", "Thunderforest API key", "https://manage.thunderforest.com/"),
    ("azure", "Azure Maps key", "https://portal.azure.com/#create/Microsoft.Maps"),
];

fn keyed_sources() -> Vec<Source> {
    let azure = |id: &str, name: &str, tileset: &str, max_zoom: u8, category: &str| {
        let url = format!("https://atlas.microsoft.com/map/tile?api-version=2024-04-01&tilesetId={tileset}&zoom={{zoom}}&x={{x}}&y={{y}}&tileSize=256&subscription-key={{apikey}}");
        Source { needs_key: Some("azure".into()), ..Source::simple(id, name, &url, max_zoom, "© Microsoft", category) }
    };
    vec![azure("AzureMapsImagery", "Azure Maps Imagery", "microsoft.imagery", 19, "photo"), azure("AzureMapsRoad", "Azure Maps Road", "microsoft.base.road", 22, "map")]
}

fn key_provider(url: &str) -> String {
    let authority = url.split("://").nth(1).unwrap_or(url).split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    let host = match host.rsplit_once(':') {
        Some((h, port)) if port.chars().all(|c| c.is_ascii_digit()) => h,
        _ => host,
    };
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    for (id, _, _) in KEY_PROVIDERS {
        let domain = format!("{id}.com");
        if host == domain || host.ends_with(&format!(".{domain}")) {
            return id.to_string();
        }
    }
    host.trim_start_matches(|c| c != '.').trim_start_matches('.').to_string()
}

pub fn parse_address(text: &str) -> (String, bool, Option<u8>) {
    let t = text.trim();
    for (prefix, wms) in [("tms", false), ("wms", true)] {
        if let Some(rest) = t.strip_prefix(prefix) {
            let (zoom, rest) = match rest.strip_prefix('[').and_then(|r| r.split_once("]:")) {
                Some((z, r)) => (z.rsplit(',').next().and_then(|z| z.trim().parse().ok()), r),
                None => match rest.strip_prefix(':') {
                    Some(r) => (None, r),
                    None => continue,
                },
            };
            return (rest.trim().to_string(), wms, zoom);
        }
    }
    let wms = t.contains("{bbox}") || t.to_ascii_lowercase().contains("service=wms");
    (t.to_string(), wms, None)
}

pub fn address_problem(url: &str, wms: bool) -> Option<&'static str> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Some("The address starts with https://");
    }
    if wms {
        if !url.contains("{bbox}") {
            return Some("A WMS address has {bbox} (and {width}, {height})");
        }
        wms_crs(url, &[]).is_err().then_some("Mapache can't reproject from this WMS's projection (SRS/CRS). Try EPSG:3857, EPSG:4326 or a UTM zone")
    } else {
        let xyz = (url.contains("{z}") || url.contains("{zoom}")) && url.contains("{x}") && (url.contains("{y}") || url.contains("{-y}"));
        (!xyz && !url.contains("{quadkey}")).then_some("A tile address has {zoom}, {x} and {y} (or {quadkey})")
    }
}

impl Source {
    pub fn custom(c: &mapache_editor::config::CustomImagery) -> Source {
        let mut s = Source::simple(&format!("custom:{}", c.url), &c.name, &c.url, c.max_zoom.min(24), "", "other");
        if c.wms {
            s.kind = SourceKind::Wms;
            s.crs = wms_crs(&c.url, &[]).unwrap_or(None);
        }
        s.headers = c.headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        s
    }

    pub fn remote(name: &str, url: &str, wms: bool) -> Source {
        let mut s = Source::simple(&format!("remote:{url}"), name, url, 22, "", "other");
        if wms {
            s.kind = SourceKind::Wms;
            s.crs = wms_crs(url, &[]).unwrap_or(None);
        }
        s
    }

    fn simple(id: &str, name: &str, url: &str, max_zoom: u8, attribution: &str, category: &str) -> Source {
        Source {
            id: id.into(),
            name: name.into(),
            url: without_blank_tiles(url),
            kind: SourceKind::Tms,
            min_zoom: 0,
            max_zoom,
            attribution: attribution.into(),
            category: category.into(),
            best: false,
            overlay: false,
            bbox: None,
            rings: Vec::new(),
            needs_key: None,
            headers: Vec::new(),
            crs: None,
        }
    }

    fn with_key(&self, key: &str) -> Source {
        Source { url: self.url.replace("{apikey}", key), needs_key: None, ..self.clone() }
    }

    pub fn covers(&self, p: LatLon) -> bool {
        let Some(b) = self.bbox else { return true };
        if !b.contains(p) {
            return false;
        }
        let (x, y) = (p.lon(), p.lat());
        let mut inside = false;
        for ring in &self.rings {
            let mut j = ring.len().wrapping_sub(1);
            for i in 0..ring.len() {
                let (xi, yi, xj, yj) = (ring[i].lon(), ring[i].lat(), ring[j].lon(), ring[j].lat());
                if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
                    inside = !inside;
                }
                j = i;
            }
        }
        inside
    }

    fn key(&self) -> u64 {
        crate::cache::hash_of(&(&self.id, &self.url))
    }

    pub fn tile_url(&self, z: u8, x: u32, y: u32) -> String {
        let n = 1u32 << z;
        let mut u = self.url.clone();
        if let Some(i) = u.find("{switch:")
            && let Some(j) = u[i..].find('}')
        {
            let opts: Vec<&str> = u[i + 8..i + j].split(',').collect();
            let pick = opts[((x + y) as usize) % opts.len().max(1)].to_string();
            u.replace_range(i..i + j + 1, &pick);
        }
        match self.kind {
            SourceKind::Tms | SourceKind::Bing => u
                .replace("{quadkey}", &quadkey(z, x, y))
                .replace("{zoom}", &z.to_string())
                .replace("{z}", &z.to_string())
                .replace("{x}", &x.to_string())
                .replace("{-y}", &(n - 1 - y).to_string())
                .replace("{y}", &y.to_string()),
            SourceKind::Wms => {
                let (nw, se) = (tile_en(x as f64, y as f64, z), tile_en((x + 1) as f64, (y + 1) as f64, z));
                let (minx, maxx, miny, maxy) = (nw.x, se.x, se.y, nw.y);
                match self.warp(z, x, y) {
                    Some(w) => {
                        let [a, b, c, d] = w.bbox;
                        let bbox = if self.lat_first() { format!("{b:.9},{a:.9},{d:.9},{c:.9}") } else if matches!(*w.crs, mapache_io::proj::Crs::Geographic) { format!("{a:.9},{b:.9},{c:.9},{d:.9}") } else { format!("{a:.3},{b:.3},{c:.3},{d:.3}") };
                        let code = self.crs.as_ref().map(|c| c.0.clone()).unwrap_or_default();
                        u.replace("{proj}", &code).replace("{width}", "256").replace("{height}", "256").replace("{bbox}", &bbox)
                    }
                    None => u
                        .replace("{proj}", "EPSG:3857")
                        .replace("{width}", "256")
                        .replace("{height}", "256")
                        .replace("{bbox}", &format!("{minx:.3},{miny:.3},{maxx:.3},{maxy:.3}")),
                }
            }
        }
    }
}

impl Source {
    fn lat_first(&self) -> bool {
        let Some((code, crs)) = &self.crs else { return false };
        matches!(**crs, mapache_io::proj::Crs::Geographic) && code.to_ascii_uppercase().starts_with("EPSG:") && self.url.to_ascii_uppercase().contains("VERSION=1.3")
    }

    pub fn warp(&self, z: u8, x: u32, y: u32) -> Option<Warp> {
        let (_, crs) = self.crs.as_ref()?;
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        const STEPS: usize = 8;
        for i in 0..=STEPS {
            let t = i as f64 / STEPS as f64;
            for (ex, ey) in [(t, 0.0), (t, 1.0), (0.0, t), (1.0, t)] {
                let (lat, lon) = mapache_core::geo::unproject(tile_en(x as f64 + ex, y as f64 + ey, z));
                let (sx, sy) = crs.from_latlon(lat, lon);
                b = [b[0].min(sx), b[1].min(sy), b[2].max(sx), b[3].max(sy)];
            }
        }
        Some(Warp { crs: crs.clone(), bbox: b, z, x, y })
    }
}

#[derive(Clone)]
pub struct Warp {
    crs: Arc<mapache_io::proj::Crs>,
    bbox: [f64; 4],
    z: u8,
    x: u32,
    y: u32,
}

impl Warp {
    fn apply(&self, img: &image::RgbaImage) -> ColorImage {
        const SIZE: usize = 256;
        let (w, h) = (img.width() as f64, img.height() as f64);
        let [minx, miny, maxx, maxy] = self.bbox;
        let mut out = vec![0u8; SIZE * SIZE * 4];
        let px = |u: i64, v: i64| -> [f64; 4] {
            let p = img.get_pixel(u.clamp(0, w as i64 - 1) as u32, v.clamp(0, h as i64 - 1) as u32).0;
            [p[0] as f64, p[1] as f64, p[2] as f64, p[3] as f64]
        };
        for j in 0..SIZE {
            for i in 0..SIZE {
                let e = tile_en(self.x as f64 + (i as f64 + 0.5) / SIZE as f64, self.y as f64 + (j as f64 + 0.5) / SIZE as f64, self.z);
                let (lat, lon) = mapache_core::geo::unproject(e);
                let (sx, sy) = self.crs.from_latlon(lat, lon);
                let u = (sx - minx) / (maxx - minx) * w - 0.5;
                let v = (maxy - sy) / (maxy - miny) * h - 0.5;
                if !(-0.5..=w - 0.5).contains(&u) || !(-0.5..=h - 0.5).contains(&v) {
                    continue;
                }
                let (u0, v0) = (u.floor() as i64, v.floor() as i64);
                let (fu, fv) = (u - u0 as f64, v - v0 as f64);
                let (a, b, c, d) = (px(u0, v0), px(u0 + 1, v0), px(u0, v0 + 1), px(u0 + 1, v0 + 1));
                let k = (j * SIZE + i) * 4;
                for ch in 0..4 {
                    let top = a[ch] * (1.0 - fu) + b[ch] * fu;
                    let bottom = c[ch] * (1.0 - fu) + d[ch] * fu;
                    out[k + ch] = (top * (1.0 - fv) + bottom * fv).round() as u8;
                }
            }
        }
        ColorImage::from_rgba_unmultiplied([SIZE, SIZE], &out)
    }
}

fn wms_crs(url: &str, offered: &[String]) -> Result<Option<(String, Arc<mapache_io::proj::Crs>)>, ()> {
    let mercator = |c: &str| matches!(mapache_io::proj::from_epsg(c), Some(mapache_io::proj::Crs::WebMercator));
    let upper = url.to_ascii_uppercase();
    let written = ["SRS=", "CRS="].iter().find_map(|k| {
        let i = upper.find(k)?;
        let v: String = url[i + k.len()..].chars().take_while(|c| *c != '&').collect();
        (!v.contains('{')).then_some(v)
    });
    if let Some(code) = written {
        let code = code.replace("%3A", ":").replace("%3a", ":");
        return match mapache_io::proj::from_epsg(&code) {
            _ if mercator(&code) => Ok(None),
            Some(c) => Ok(Some((code, Arc::new(c)))),
            None => Err(()),
        };
    }
    if offered.is_empty() || offered.iter().any(|c| mercator(c)) {
        return Ok(None);
    }
    let mut sorted: Vec<&String> = offered.iter().collect();
    sorted.sort_by_key(|c| !matches!(mapache_io::proj::from_epsg(c), Some(mapache_io::proj::Crs::Geographic)));
    sorted.into_iter().find_map(|c| mapache_io::proj::from_epsg(c).map(|crs| Some((c.clone(), Arc::new(crs))))).ok_or(())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct SourceEntry {
    pub id: String,
    pub name: String,
    pub url: String,
    pub kind: String,
    pub min_zoom: u8,
    pub max_zoom: u8,
    #[serde(default)]
    pub attribution: String,
    #[serde(default)]
    pub category: String,
    #[serde(default)]
    pub headers: Vec<(String, String)>,
    #[serde(default)]
    pub crs: Option<String>,
    #[serde(default)]
    pub overlay: bool,
}

impl Source {
    pub fn entry(&self, keys: &std::collections::BTreeMap<String, String>) -> SourceEntry {
        let mut url = self.url.clone();
        for k in keys.values().filter(|k| k.len() >= 8) {
            url = url.replace(k.as_str(), "{apikey}");
        }
        SourceEntry {
            id: self.id.clone(),
            name: self.name.clone(),
            url,
            kind: match self.kind {
                SourceKind::Tms => "tms",
                SourceKind::Wms => "wms",
                SourceKind::Bing => "bing",
            }
            .into(),
            min_zoom: self.min_zoom,
            max_zoom: self.max_zoom,
            attribution: self.attribution.clone(),
            category: self.category.clone(),
            headers: self.headers.clone(),
            crs: self.crs.as_ref().map(|c| c.0.clone()),
            overlay: self.overlay,
        }
    }

    pub fn from_entry(e: &SourceEntry, keys: &std::collections::BTreeMap<String, String>) -> Result<Source, String> {
        let mut s = Source::simple(&e.id, &e.name, &e.url, e.max_zoom, &e.attribution, &e.category);
        s.min_zoom = e.min_zoom;
        s.overlay = e.overlay;
        s.kind = match e.kind.as_str() {
            "wms" => SourceKind::Wms,
            "bing" => SourceKind::Bing,
            _ => SourceKind::Tms,
        };
        s.headers = e.headers.clone();
        if let Some(code) = &e.crs {
            let crs = mapache_io::proj::from_epsg(code).ok_or_else(|| format!("{}: projection {code} unknown", e.name))?;
            s.crs = Some((code.clone(), Arc::new(crs)));
        }
        if s.url.contains("{apikey}") {
            let provider = key_provider(&s.url);
            match keys.get(&provider).filter(|k| !k.trim().is_empty()) {
                Some(k) => s = s.with_key(k),
                None => return Err(format!("{}: needs your {provider} key (Settings → Services)", e.name)),
            }
        }
        Ok(s)
    }
}

fn without_blank_tiles(url: &str) -> String {
    if !url.contains("/MapServer/tile/") || url.contains("blankTile") {
        return url.into();
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    format!("{url}{sep}blankTile=false")
}

fn quadkey(z: u8, x: u32, y: u32) -> String {
    (1..=z)
        .rev()
        .map(|i| {
            let m = 1u32 << (i - 1);
            char::from(b'0' + u8::from(x & m != 0) + 2 * u8::from(y & m != 0))
        })
        .collect()
}

const BING_METADATA: &str = "https://dev.virtualearth.net/REST/v1/Imagery/Metadata/Aerial?include=ImageryProviders&uriScheme=https&key=";

pub fn parse_bing_metadata(json: &str) -> Result<(String, u8), String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("Bing: {e}"))?;
    let r = &v["resourceSets"][0]["resources"][0];
    let url = r["imageUrl"].as_str().ok_or_else(|| {
        let why = v["errorDetails"][0].as_str().or(v["statusDescription"].as_str()).unwrap_or("no tile address");
        format!("Bing: {why}")
    })?;
    let subs: Vec<&str> = r["imageUrlSubdomains"].as_array().into_iter().flatten().filter_map(|s| s.as_str()).collect();
    let url = if subs.is_empty() { url.to_string() } else { url.replace("{subdomain}", &format!("{{switch:{}}}", subs.join(","))) };
    let max = r["zoomMax"].as_u64().unwrap_or(21).min(22) as u8;
    Ok((url.replace("http://", "https://"), max))
}

fn bing_source(base: &Source, key: &str) -> Result<Source, String> {
    let mut r = mapache_io::http::agent().get(&format!("{BING_METADATA}{key}"))
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| format!("Bing: {e}"))?;
    let body = r.body_mut().read_to_string().map_err(|e| format!("Bing: {e}"))?;
    let (url, max_zoom) = parse_bing_metadata(&body)?;
    Ok(Source { url, kind: SourceKind::Tms, max_zoom, needs_key: None, attribution: "© Microsoft".into(), ..base.clone() })
}

static FROM_MODULES: std::sync::RwLock<Vec<(Arc<Source>, String)>> = std::sync::RwLock::new(Vec::new());

pub fn set_from_modules(list: &[(mapache_editor::module::Imagery, String)]) {
    let sources = list.iter().map(|(m, world)| (Arc::new(Source::simple(m.id, m.name, m.url, m.max_zoom, m.attribution, "osmbasedmap")), world.clone())).collect();
    *FROM_MODULES.write().unwrap_or_else(|e| e.into_inner()) = sources;
}

fn module_world(id: &str) -> Option<String> {
    FROM_MODULES.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(s, _)| s.id == id).map(|(_, w)| w.clone())
}

pub fn offered(world: &str, earth: bool) -> Vec<Arc<Source>> {
    let mut all = if earth { own() } else { Vec::new() };
    all.extend(FROM_MODULES.read().unwrap_or_else(|e| e.into_inner()).iter().filter(|(_, w)| w == world).map(|(s, _)| s.clone()));
    all
}

fn own() -> Vec<Arc<Source>> {
    vec![
        Arc::new(Source::simple("osm-carto", "OpenStreetMap Carto", "https://tile.openstreetmap.org/{z}/{x}/{y}.png", 19, "© OpenStreetMap contributors", "osmbasedmap")),
        Arc::new(Source::simple(
            "EsriWorldImagery",
            "Esri World Imagery",
            "https://server.arcgisonline.com/ArcGIS/rest/services/World_Imagery/MapServer/tile/{z}/{y}/{x}",
            19,
            "Esri, Maxar, Earthstar Geographics, and the GIS User Community",
            "photo",
        )),
    ]
}

pub const CATALOG_URL: &str = "https://osmlab.github.io/editor-layer-index/imagery.geojson";

pub fn parse_catalog(json: &str) -> Result<Vec<Source>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| format!("imagery catalog: {e}"))?;
    let num = |x: &serde_json::Value| x.as_u64().or_else(|| x.as_str().and_then(|s| s.parse().ok()));
    let mut out = Vec::new();
    for f in v["features"].as_array().ok_or("imagery catalog: no features")? {
        let p = &f["properties"];
        let url = p["url"].as_str().unwrap_or("");
        if url.is_empty() {
            continue;
        }
        let mut needs_key = url.contains("{apikey}").then(|| key_provider(url));
        let kind = match p["type"].as_str() {
            Some("tms" | "wmts") => SourceKind::Tms,
            Some("bing") => {
                needs_key = Some("bing".into());
                SourceKind::Bing
            }
            Some("wms") => SourceKind::Wms,
            _ => continue,
        };
        let offered: Vec<String> = p["available_projections"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(str::to_string)).collect();
        let crs = match kind {
            SourceKind::Wms => match wms_crs(url, &offered) {
                Ok(c) => c,
                Err(()) => continue,
            },
            _ => None,
        };
        let mut rings: Vec<Vec<LatLon>> = Vec::new();
        let ring = |r: &serde_json::Value| -> Vec<LatLon> {
            r.as_array().into_iter().flatten().filter_map(|pt| Some(LatLon::from_degrees(pt[1].as_f64()?, pt[0].as_f64()?))).collect()
        };
        match f["geometry"]["type"].as_str() {
            Some("Polygon") => rings.extend(f["geometry"]["coordinates"].as_array().into_iter().flatten().map(ring)),
            Some("MultiPolygon") => {
                for poly in f["geometry"]["coordinates"].as_array().into_iter().flatten() {
                    rings.extend(poly.as_array().into_iter().flatten().map(ring));
                }
            }
            _ => {}
        }
        let bbox = (!rings.is_empty()).then(|| {
            let mut b = BBox::EMPTY;
            rings.iter().flatten().for_each(|&p| b.extend(p));
            b
        });
        out.push(Source {
            id: p["id"].as_str().unwrap_or(url).to_string(),
            name: p["name"].as_str().unwrap_or("Unnamed").to_string(),
            url: without_blank_tiles(url),
            kind,
            min_zoom: num(&p["min_zoom"]).unwrap_or(0).min(24) as u8,
            max_zoom: num(&p["max_zoom"]).unwrap_or(20).min(24) as u8,
            attribution: p["attribution"]["text"].as_str().unwrap_or("").to_string(),
            category: p["category"].as_str().unwrap_or("other").to_string(),
            best: p["best"].as_bool().unwrap_or(false) || p["best"].as_str() == Some("True"),
            overlay: p["overlay"].as_bool().unwrap_or(false),
            bbox,
            rings,
            needs_key,
            headers: Vec::new(),
            crs,
        });
    }
    Ok(out)
}

use mapache_editor::config::cache_dir;

fn load_catalog() -> Result<Vec<Source>, String> {
    let mut v = load_index()?;
    v.extend(keyed_sources());
    Ok(v)
}

fn load_index() -> Result<Vec<Source>, String> {
    let path = cache_dir().map(|d| d.join("imagery.geojson"));
    let fresh = path.as_deref().and_then(mapache_io::atomic::age).is_some_and(|age| age.as_secs() < 7 * 86400);
    if let (true, Some(p)) = (fresh, &path)
        && let Ok(s) = std::fs::read_to_string(p)
        && let Ok(v) = parse_catalog(&s)
    {
        return Ok(v);
    }
    let downloaded = mapache_io::http::get_text_with(mapache_io::http::agent(), CATALOG_URL, 64 << 20, "imagery catalog");
    match downloaded {
        Ok(s) => {
            let v = parse_catalog(&s)?;
            if let Some(p) = &path {
                mapache_io::atomic::write_cache(p, s.as_bytes());
            }
            Ok(v)
        }
        Err(e) => path.and_then(|p| std::fs::read_to_string(p).ok()).map(|s| parse_catalog(&s)).unwrap_or(Err(e)),
    }
}

use mapache_core::geo::{tile_en, tile_xy};
const MAX_TEXTURES: usize = 600;
const MAX_IN_FLIGHT: usize = 12;
const WORKERS: usize = 4;

type Key = (u64, u8, u32, u32);
const DISK_CACHE_BYTES: u64 = 1 << 30;

enum Tile {
    Loading,
    Ready(TextureHandle),
    Empty,
    Failed,
}

#[derive(Default)]
struct Lru {
    clock: u64,
    seen: HashMap<Key, u64>,
    order: BTreeMap<u64, Key>,
}

impl Lru {
    fn touch(&mut self, key: Key) {
        self.clock += 1;
        if let Some(old) = self.seen.insert(key, self.clock) {
            self.order.remove(&old);
        }
        self.order.insert(self.clock, key);
    }

    fn remove(&mut self, key: &Key) {
        if let Some(t) = self.seen.remove(key) {
            self.order.remove(&t);
        }
    }

    fn pop_oldest(&mut self) -> Option<Key> {
        let (_, key) = self.order.pop_first()?;
        self.seen.remove(&key);
        Some(key)
    }

    fn len(&self) -> usize {
        self.seen.len()
    }
}

const RETRY_AFTER: std::time::Duration = std::time::Duration::from_secs(20);

struct Job {
    key: Key,
    url: String,
    headers: Vec<(String, String)>,
    cache: Option<PathBuf>,
    warp: Option<Warp>,
}

pub struct ImageryLayer {
    pub source: Arc<Source>,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub offset: [f64; 2],
    pub offset_lat: Option<f64>,
    moving: Option<([f64; 2], Option<f64>)>,
}

pub const MAX_OFFSET: f64 = 100_000.0;

impl ImageryLayer {
    pub fn is_moving(&self) -> bool {
        self.moving.is_some()
    }

    pub fn set_offset(&mut self, offset: [f64; 2], lat: f64) {
        self.offset = offset.map(|m| m.clamp(-MAX_OFFSET, MAX_OFFSET));
        self.offset_lat = Some(lat);
    }

    pub fn clear_offset(&mut self) {
        self.offset = [0.0, 0.0];
        self.offset_lat = None;
    }

    pub fn world_offset(&self, view_lat: f64) -> [f64; 2] {
        let (east, north) = mapache_core::geodesy::mercator_scales(self.offset_lat.unwrap_or(view_lat));
        [self.offset[0] / east.max(1e-6), self.offset[1] / north.max(1e-6)]
    }

    pub fn offset_at(&self, lat: f64) -> [f64; 2] {
        let (east, north) = mapache_core::geodesy::mercator_scales(lat);
        let w = self.world_offset(lat);
        [w[0] * east, w[1] * north]
    }

    fn place_offset(&mut self, view_lat: f64) {
        if self.offset == [0.0, 0.0] {
            self.offset_lat = None;
        } else if self.offset_lat.is_none() {
            self.offset_lat = Some(view_lat);
        }
    }

    pub fn shift(&mut self, [east, north]: [f64; 2], lat: f64) {
        let at = self.offset_lat.unwrap_or(lat);
        let (e0, n0) = mapache_core::geodesy::mercator_scales(lat);
        let (e1, n1) = mapache_core::geodesy::mercator_scales(at);
        let (east, north) = (east / e0.max(1e-6) * e1, north / n0.max(1e-6) * n1);
        self.offset = [(self.offset[0] + east).clamp(-MAX_OFFSET, MAX_OFFSET), (self.offset[1] + north).clamp(-MAX_OFFSET, MAX_OFFSET)];
        self.offset_lat = Some(at);
    }

    pub fn settle(&mut self) {
        self.offset = self.offset.map(|m| (m * 100.0).round() / 100.0);
    }

    pub fn toggle_visible(&mut self) {
        self.visible = !self.visible;
        self.moving = None;
    }
}

pub fn offset_text(m: f64) -> String {
    let text = format!("{:.2}", (m * 100.0).round() / 100.0 + 0.0);
    text.strip_suffix('0').unwrap_or(&text).to_string()
}

fn saved_near(saved: &[SavedOffset], imagery: &str, at: LatLon) -> Vec<(usize, f64)> {
    let far = |o: &SavedOffset| mapache_core::measure::distance(at, LatLon::from_degrees(o.lat, o.lon));
    let mut near: Vec<(usize, f64)> = saved.iter().enumerate().filter(|(_, o)| o.imagery == imagery).map(|(i, o)| (i, far(o))).collect();
    near.sort_by(|a, b| a.1.total_cmp(&b.1));
    near
}

fn save_offset(saved: &mut Vec<SavedOffset>, new: SavedOffset) {
    saved.retain(|o| (&o.imagery, &o.name) != (&new.imagery, &new.name));
    saved.push(new);
}

pub fn saved_offsets_menu(ui: &mut egui::Ui, layer: &mut ImageryLayer, saved: &mut Vec<SavedOffset>, name: &mut String, at: LatLon) -> bool {
    let mut changed = false;
    let button = egui::Button::new(crate::icons::icon("bookmark")).frame(false);
    let shifted = layer.offset != [0.0, 0.0];
    let any = shifted || saved.iter().any(|o| o.imagery == layer.source.id);
    let menu = ui.add_enabled_ui(any, |ui| crate::ui::menu_with(ui, button, true, |ui| {
        ui.reset_style();
        ui.set_width(crate::ui::width::INPUT_LG);
        let near = saved_near(saved, &layer.source.id, at);
        let mut delete = None;
        crate::ui::Scroll::vertical().max_height(280.0).show(ui, |ui| {
            for &(i, far) in &near {
                let o = &saved[i];
                ui.horizontal(|ui| {
                    if ui.button(tr("Use")).clicked() {
                        layer.set_offset(o.offset, o.lat);
                        ui.close();
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if crate::theme::icon_button(ui, "trash-2").on_hover_text(tr("Delete this offset")).clicked() {
                            delete = Some(i);
                        }
                        ui.vertical(|ui| {
                            ui.add(egui::Label::new(&o.name).truncate());
                            let [e, n] = o.offset.map(offset_text);
                            let far = mapache_core::measure::format_length(far);
                            ui.label(crate::theme::hint(trf("{e} m E, {n} m N · saved {distance} away", &[("e", &e), ("n", &n), ("distance", &far)])));
                        });
                    });
                });
            }
        });
        if let Some(i) = delete {
            saved.remove(i);
            changed = true;
            if near.len() == 1 && !shifted {
                ui.close();
            }
        }
        if !near.is_empty() {
            ui.separator();
        }
        ui.add_enabled_ui(shifted, |ui| {
            ui.horizontal(|ui| {
                let field = ui.add(crate::ui::TextEdit::singleline(name).hint_text(tr("Name")).desired_width(ui.available_width() - crate::theme::ROW * 4.0));
                let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                let typed = name.trim();
                let taken = near.iter().any(|&(i, _)| saved.get(i).is_some_and(|o| o.name == typed));
                let save = ui.add_enabled(!typed.is_empty(), egui::Button::new(if taken { tr("Replace") } else { tr("Save") }));
                if !typed.is_empty() && (save.clicked() || enter) {
                    save_offset(saved, SavedOffset { imagery: layer.source.id.clone(), name: typed.to_string(), offset: layer.offset_at(at.lat()), lat: at.lat(), lon: at.lon() });
                    name.clear();
                    changed = true;
                    ui.close();
                }
            });
        });
    }));
    menu.inner.response.on_hover_text(tr("Offsets you saved for this imagery"));
    changed
}

type CatalogResult = Result<Arc<Vec<Arc<Source>>>, String>;

#[derive(Default)]
pub struct Browser {
    pub open: bool,
    search: String,
    category: Option<&'static str>,
    note: Option<String>,
}

struct OffsetsWindow {
    layer: usize,
    imagery: String,
    at: LatLon,
    list: Option<Result<Vec<mapache_io::offsets::Offset>, String>>,
    rx: Option<crate::loader::Pending<Result<Vec<mapache_io::offsets::Offset>, String>>>,
}

pub struct AddressForm {
    pub open: bool,
    name: String,
    url: String,
    wms: bool,
    max_zoom: u8,
    headers: String,
    editing: Option<usize>,
}

impl Default for AddressForm {
    fn default() -> Self {
        AddressForm { open: false, name: String::new(), url: String::new(), wms: false, max_zoom: 22, headers: String::new(), editing: None }
    }
}

impl AddressForm {
    fn editing(c: &mapache_editor::config::CustomImagery, i: usize) -> Self {
        AddressForm {
            open: true,
            name: c.name.clone(),
            url: c.url.clone(),
            wms: c.wms,
            max_zoom: c.max_zoom,
            headers: c.headers.iter().map(|(k, v)| format!("{k} = {v}")).collect::<Vec<_>>().join("\n"),
            editing: Some(i),
        }
    }
}

const NO_TILE: &str = "no-tile";
const SKIPPED: &str = "skipped";
const CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(10);
const TILE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

fn run_job(agent: &ureq::Agent, job: &Job, unwanted: &Mutex<HashSet<Key>>) -> Result<ColorImage, String> {
    if unwanted.lock().unwrap_or_else(|e| e.into_inner()).remove(&job.key) {
        return Err(SKIPPED.into());
    }
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| fetch(agent, &job.url, &job.headers, job.cache.as_deref(), job.warp.as_ref())))
        .unwrap_or_else(|_| Err("imagery: the tile could not be read".into()))
}

pub fn moved(order: &[usize], i: usize) -> usize {
    order.iter().position(|&o| o == i).unwrap_or(i)
}

pub struct Imagery {
    pub layers: Vec<ImageryLayer>,
    tiles: HashMap<Key, Tile>,
    lru: Lru,
    in_flight: usize,
    backoff: HashMap<u64, (u32, std::time::Instant)>,
    jobs: Sender<Job>,
    done: Receiver<(Key, Result<ColorImage, String>)>,
    unwanted: Arc<Mutex<HashSet<Key>>>,
    seen: HashSet<Key>,
    seen_3d: HashSet<Key>,
    pub last_error: Option<String>,
    catalog: Option<CatalogResult>,
    catalog_rx: Option<crate::loader::Pending<CatalogResult>>,
    pub browser: Browser,
    pub address: AddressForm,
    pub view_center: LatLon,
    offsets: Option<OffsetsWindow>,
    pub keys: std::collections::BTreeMap<String, String>,
    pub custom: Vec<mapache_editor::config::CustomImagery>,
    pub saved_offsets: Vec<SavedOffset>,
    pub settings_changed: bool,
    pending: Vec<crate::loader::Pending<Result<Source, String>>>,
    world: String,
    earth: bool,
    sites: Vec<String>,
    pub refused: Vec<String>,
}

impl Imagery {
    pub fn new(ctx: egui::Context) -> Self {
        let unwanted: Arc<Mutex<HashSet<Key>>> = Default::default();
        let agent = mapache_io::http::timed(CONNECT_TIMEOUT, TILE_TIMEOUT);
        let un = unwanted.clone();
        let (jobs, done) = crate::loader::workers(&ctx, WORKERS, move |job: Job| {
            let result = run_job(&agent, &job, &un);
            (job.key, result)
        });
        Imagery {
            layers: Vec::new(),
            tiles: HashMap::new(),
            lru: Lru::default(),
            in_flight: 0,
            backoff: HashMap::new(),
            jobs,
            done,
            unwanted,
            seen: HashSet::new(),
            seen_3d: HashSet::new(),
            last_error: None,
            catalog: None,
            catalog_rx: None,
            browser: Browser::default(),
            address: AddressForm::default(),
            view_center: LatLon::default(),
            offsets: None,
            keys: Default::default(),
            custom: Vec::new(),
            saved_offsets: Vec::new(),
            settings_changed: false,
            pending: Vec::new(),
            world: mapache_io::osm_auth::OSM_WORLD.into(),
            earth: true,
            sites: Vec::new(),
            refused: Vec::new(),
        }
    }

    pub fn set_world(&mut self, world: &str, earth: bool, sites: Vec<String>) {
        self.sites = sites;
        if world == self.world && earth == self.earth {
            return;
        }
        self.world = world.to_string();
        self.earth = earth;
        let (keep, gone): (Vec<ImageryLayer>, Vec<ImageryLayer>) = std::mem::take(&mut self.layers).into_iter().partition(|l| self.of_this_map(&l.source));
        self.layers = keep;
        self.refused.extend(gone.into_iter().filter(|l| module_world(&l.source.id).is_none()).map(|l| l.name));
    }

    pub fn shown_sources(&self) -> Vec<String> {
        self.layers.iter().filter(|l| l.visible && l.opacity > 0.0 && l.source.category != "osmbasedmap").map(|l| l.name.clone()).collect()
    }

    pub fn offered(&self) -> Vec<Arc<Source>> {
        offered(&self.world, self.earth)
    }

    fn of_this_map(&self, s: &Source) -> bool {
        if let Some(world) = module_world(&s.id) {
            return world == self.world;
        }
        if self.earth || s.id.starts_with("custom:") {
            return true;
        }
        let host = |u: &str| u.split("://").nth(1).unwrap_or("").split(['/', ':', '?']).next().unwrap_or("").to_ascii_lowercase();
        s.id.starts_with("remote:") && {
            let h = host(&s.url);
            self.sites.iter().any(|site| h == *site || h.ends_with(&format!(".{site}")))
        }
    }

    pub fn catalog(&mut self, ctx: &egui::Context) -> Option<&CatalogResult> {
        if let Some(rx) = &self.catalog_rx
            && let Some(r) = rx.take()
        {
            self.catalog = Some(r);
            self.catalog_rx = None;
        }
        if self.catalog.is_none() && self.catalog_rx.is_none() {
            self.catalog_rx = Some(crate::loader::Pending::spawn(ctx, || load_catalog().map(|v| Arc::new(v.into_iter().map(Arc::new).collect::<Vec<_>>()))));
            std::thread::spawn(prune_disk_cache);
        }
        self.catalog.as_ref()
    }

    fn receive(&mut self, ctx: &egui::Context) {
        while let Ok((key, result)) = self.done.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            if result.as_ref().is_err_and(|e| e == SKIPPED) {
                self.tiles.remove(&key);
                continue;
            }
            let tile = match result {
                Ok(img) => {
                    let name = format!("tile-{:x}-{}-{}-{}", key.0, key.1, key.2, key.3);
                    Tile::Ready(ctx.load_texture(name, img, egui::TextureOptions::LINEAR))
                }
                Err(e) if e == NO_TILE => Tile::Empty,
                Err(e) => {
                    self.last_error = Some(e);
                    let now = std::time::Instant::now();
                    let b = self.backoff.entry(key.0).or_insert((0, now));
                    if now >= b.1 {
                        b.0 += 1;
                        b.1 = now + (RETRY_AFTER * 2u32.pow(b.0.min(6) - 1)).min(std::time::Duration::from_secs(600));
                    }
                    ctx.request_repaint_after(b.1 - now);
                    Tile::Failed
                }
            };
            if matches!(tile, Tile::Ready(_)) {
                self.last_error = None;
                self.backoff.remove(&key.0);
            }
            self.tiles.insert(key, tile);
            self.lru.touch(key);
        }
        let mut found = Vec::new();
        self.pending.retain(|p| match p.take() {
            Some(r) => {
                found.push(r);
                false
            }
            None => true,
        });
        for r in found {
            match r {
                Ok(src) => self.add(Arc::new(src)),
                Err(e) => {
                    crate::log::write(&format!("imagery: {e}"));
                    self.last_error = Some(e);
                }
            }
        }
        while self.lru.len() > MAX_TEXTURES {
            let Some(k) = self.lru.pop_oldest() else { break };
            self.tiles.remove(&k);
        }
    }

    fn request(&mut self, src: &Source, key: Key) {
        if self.backoff.get(&key.0).is_some_and(|b| std::time::Instant::now() < b.1) {
            return;
        }
        let again = matches!(self.tiles.get(&key), Some(Tile::Failed));
        if (self.tiles.contains_key(&key) && !again) || self.in_flight >= MAX_IN_FLIGHT {
            return;
        }
        let url = src.tile_url(key.1, key.2, key.3);
        let cache = cache_dir().map(|d| d.join("tiles").join(format!("{:x}", key.0)).join(key.1.to_string()).join(key.2.to_string()).join(key.3.to_string()));
        let warp = src.warp(key.1, key.2, key.3);
        if self.jobs.send(Job { key, url, headers: src.headers.clone(), cache, warp }).is_ok() {
            self.tiles.insert(key, Tile::Loading);
            self.lru.remove(&key);
            self.in_flight += 1;
        }
    }

    fn stand_in(&mut self, src: &Source, key: Key) -> Option<(egui::TextureId, [[f32; 2]; 2])> {
        self.request(src, key);
        let (si, z, x, y) = key;
        let mut up = 0;
        while matches!(self.tiles.get(&(si, z - up, x >> up, y >> up)), Some(Tile::Empty)) && up < MAX_STRETCH && z - up > src.min_zoom {
            up += 1;
            self.request(src, (si, z - up, x >> up, y >> up));
        }
        self.ancestor(key)
    }

    fn with_finer(&self, si: u64, z: u8) -> HashSet<Key> {
        let mut out = HashSet::new();
        for (&(s, fz, x, y), t) in &self.tiles {
            if s == si && fz > z && fz - z <= MAX_STRETCH && matches!(t, Tile::Ready(_)) {
                out.extend((1..=fz - z).map(|up| (si, fz - up, x >> up, y >> up)));
            }
        }
        out
    }

    fn stand_ins(&mut self, src: &Source, key: Key, finer: &HashSet<Key>) -> Vec<Patch> {
        let coarse = self.stand_in(src, key).map(|(texture, uv)| Patch { place: key, texture, uv });
        let mut out = Vec::new();
        if matches!(self.tiles.get(&key), Some(Tile::Empty)) {
            out.extend(coarse);
        } else {
            self.cover(key, coarse, finer, &mut out);
        }
        out
    }

    fn cover(&mut self, key: Key, coarse: Option<Patch>, finer: &HashSet<Key>, out: &mut Vec<Patch>) {
        if !finer.contains(&key) {
            out.extend(coarse);
            return;
        }
        let (si, z, x, y) = key;
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let place = (si, z + 1, 2 * x + dx, 2 * y + dy);
            if let Some(texture) = self.texture(place) {
                self.lru.touch(place);
                out.push(Patch { place, texture, uv: [[0.0, 0.0], [1.0, 1.0]] });
                continue;
            }
            let quarter = coarse.as_ref().map(|c| {
                let [[u0, v0], [u1, v1]] = c.uv;
                let (w, h) = ((u1 - u0) / 2.0, (v1 - v0) / 2.0);
                let (u, v) = (u0 + w * dx as f32, v0 + h * dy as f32);
                Patch { place, texture: c.texture, uv: [[u, v], [u + w, v + h]] }
            });
            self.cover(place, quarter, finer, out);
        }
    }

    fn ancestor(&mut self, key: Key) -> Option<(egui::TextureId, [[f32; 2]; 2])> {
        let (si, z, x, y) = key;
        for up in 1..=MAX_STRETCH.min(z) {
            let up_key = (si, z - up, x >> up, y >> up);
            if let Some(t) = self.texture(up_key) {
                self.lru.touch(up_key);
                let k = (1u32 << up) as f32;
                let (ox, oy) = ((x - (up_key.2 << up)) as f32 / k, (y - (up_key.3 << up)) as f32 / k);
                return Some((t, [[ox, oy], [ox + 1.0 / k, oy + 1.0 / k]]));
            }
        }
        None
    }

    fn texture(&self, key: Key) -> Option<egui::TextureId> {
        match self.tiles.get(&key) {
            Some(Tile::Ready(t)) => Some(t.id()),
            _ => None,
        }
    }

    pub fn add(&mut self, source: Arc<Source>) {
        self.add_at(self.layers.len(), source);
    }

    pub fn add_at(&mut self, i: usize, source: Arc<Source>) {
        if !self.of_this_map(&source) {
            if module_world(&source.id).is_none() {
                self.refused.push(source.name.clone());
            }
            return;
        }
        self.layers.insert(i.min(self.layers.len()), ImageryLayer { name: source.name.clone(), source, visible: true, opacity: 1.0, offset: [0.0, 0.0], offset_lat: None, moving: None });
    }

    pub fn moving(&mut self) -> Option<&mut ImageryLayer> {
        self.layers.iter_mut().find(|l| l.moving.is_some())
    }

    pub fn start_moving(&mut self, i: usize) {
        self.stop_moving(true);
        if let Some(l) = self.layers.get_mut(i) {
            l.visible = true;
            l.moving = Some((l.offset, l.offset_lat));
        }
    }

    pub fn stop_moving(&mut self, keep: bool) -> bool {
        let Some(l) = self.moving() else { return false };
        if let Some((offset, lat)) = l.moving.take().filter(|_| !keep) {
            (l.offset, l.offset_lat) = (offset, lat);
        }
        true
    }

    pub fn move_layer(&mut self, from: usize, to: usize) -> Option<Vec<usize>> {
        let n = self.layers.len();
        if from >= n || to >= n || from == to {
            return None;
        }
        let mut order: Vec<usize> = (0..n).collect();
        let i = order.remove(from);
        order.insert(to, i);
        self.reorder(&order);
        Some(order)
    }

    pub fn cycle(&mut self) -> Option<Vec<usize>> {
        let slots: Vec<usize> = (0..self.layers.len()).filter(|&i| !self.layers[i].source.overlay).collect();
        if slots.len() < 2 {
            return None;
        }
        let mut order: Vec<usize> = (0..self.layers.len()).collect();
        for (k, &slot) in slots.iter().enumerate() {
            order[slot] = slots[(k + slots.len() - 1) % slots.len()];
        }
        self.reorder(&order);
        Some(order)
    }

    fn reorder(&mut self, order: &[usize]) {
        let mut old: Vec<Option<ImageryLayer>> = std::mem::take(&mut self.layers).into_iter().map(Some).collect();
        self.layers = order.iter().filter_map(|&i| old[i].take()).collect();
        if let Some(w) = &mut self.offsets {
            w.layer = moved(order, w.layer);
        }
    }

    pub fn add_catalog(&mut self, s: &Arc<Source>, ctx: &egui::Context) -> Result<(), String> {
        let Some(provider) = &s.needs_key else {
            self.add(s.clone());
            return Ok(());
        };
        let Some(key) = self.keys.get(provider).map(|k| k.trim().to_string()).filter(|k| !k.is_empty()) else {
            let name = KEY_PROVIDERS.iter().find(|p| p.0 == provider).map_or(provider.as_str(), |p| p.1);
            return Err(trf("{source} needs a key (Settings → Services → {key})", &[("source", &s.name), ("key", &tr(name))]));
        };
        if s.kind == SourceKind::Bing {
            let base = (**s).clone();
            self.pending.push(crate::loader::Pending::spawn(ctx, move || bing_source(&base, &key)));
        } else {
            self.add(Arc::new(s.with_key(&key)));
        }
        Ok(())
    }

    pub fn add_custom(&mut self, c: mapache_editor::config::CustomImagery) {
        self.custom.retain(|o| o.url != c.url);
        self.add(Arc::new(Source::custom(&c)));
        self.custom.push(c);
        self.settings_changed = true;
    }

    pub fn edit_custom(&mut self, i: usize) {
        if let Some(c) = self.custom.get(i) {
            self.address = AddressForm::editing(c, i);
        }
    }

    pub fn replace_custom(&mut self, i: usize, c: mapache_editor::config::CustomImagery) {
        let Some(old) = self.custom.get(i).cloned() else { return };
        let old_id = Source::custom(&old).id;
        let new = Arc::new(Source::custom(&c));
        let key = new.key();
        for l in self.layers.iter_mut().filter(|l| l.source.id == old_id) {
            if l.name == old.name {
                l.name = c.name.clone();
            }
            l.source = new.clone();
        }
        self.backoff.remove(&key);
        let lru = &mut self.lru;
        self.tiles.retain(|k, t| {
            let keep = !(k.0 == key && matches!(t, Tile::Failed));
            if !keep {
                lru.remove(k);
            }
            keep
        });
        self.last_error = None;
        for o in self.saved_offsets.iter_mut().filter(|o| o.imagery == old_id) {
            o.imagery = new.id.clone();
        }
        self.custom[i] = c;
        self.settings_changed = true;
    }

    pub fn forget_custom(&mut self, i: usize) {
        if i < self.custom.len() {
            self.custom.remove(i);
            self.settings_changed = true;
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paint_all(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        scale: f64,
        ppp: f32,
        to_world: impl Fn(Pos2) -> EastNorth,
        to_screen: impl Fn(EastNorth) -> Pos2,
        after: impl Fn(&egui::Painter, &Source),
    ) {
        self.receive(painter.ctx());
        self.seen.clear();
        let view_lat = mapache_core::geo::unproject(to_world(rect.center())).0;
        for l in &mut self.layers {
            l.place_offset(view_lat);
        }
        let visible: Vec<(Arc<Source>, f32, [f64; 2])> = self.layers.iter().filter(|l| l.visible).map(|l| (l.source.clone(), l.opacity, l.world_offset(view_lat))).collect();
        for (source, opacity, off) in &visible {
            let tw = |p: Pos2| {
                let e = to_world(p);
                EastNorth::new(e.x - off[0], e.y - off[1])
            };
            let ts = |e: EastNorth| to_screen(EastNorth::new(e.x + off[0], e.y + off[1]));
            self.paint(painter, rect, scale, ppp, source, *opacity, &tw, &ts);
            after(painter, source);
        }
        let unwanted: HashSet<Key> = self.tiles.iter().filter(|(k, t)| matches!(t, Tile::Loading) && !self.seen.contains(k) && !self.seen_3d.contains(k)).map(|(k, _)| *k).collect();
        *self.unwanted.lock().unwrap_or_else(|e| e.into_inner()) = unwanted;
        self.seen_3d.clear();
    }

    pub fn ground(&mut self, tl: EastNorth, br: EastNorth, mpp: f64, lat: f64) -> Option<(Vec<GroundTile>, [f64; 2])> {
        let layer = self.layers.iter().rev().find(|l| l.visible)?;
        let (src, offset) = (layer.source.clone(), layer.offset_at(lat));
        let w = layer.world_offset(lat);
        let (tl, br) = (EastNorth::new(tl.x - w[0], tl.y - w[1]), EastNorth::new(br.x - w[0], br.y - w[1]));
        let si = src.key();
        let z_ideal = mapache_core::geo::zoom_at(mpp).round();
        let (z, x0, x1, y0, y1) = tile_range(src.min_zoom, src.max_zoom, z_ideal, tl, br)?;
        let mut out = Vec::new();
        for y in y0..=y1 {
            for x in x0..=x1 {
                let key = (si, z, x, y);
                let world = [tile_en(x as f64, (y + 1) as f64, z), tile_en((x + 1) as f64, y as f64, z)];
                self.seen_3d.insert(key);
                if let Some(t) = self.texture(key) {
                    self.lru.touch(key);
                    out.push(GroundTile { world, texture: t, uv: [[0.0, 0.0], [1.0, 1.0]] });
                    continue;
                }
                if let Some((texture, uv)) = self.stand_in(&src, key) {
                    out.push(GroundTile { world, texture, uv });
                }
            }
        }
        Some((out, offset))
    }

    pub fn has_visible(&self) -> bool {
        self.layers.iter().any(|l| l.visible)
    }

    pub fn credits(&self) -> String {
        let mut names: Vec<&str> = self.layers.iter().filter(|l| l.visible).map(|l| l.source.attribution.as_str()).filter(|a| !a.is_empty()).collect();
        names.dedup();
        names.join(" · ")
    }

    #[allow(clippy::too_many_arguments)]
    fn paint(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        scale: f64,
        ppp: f32,
        src: &Source,
        opacity: f32,
        to_world: &impl Fn(Pos2) -> EastNorth,
        to_screen: &impl Fn(EastNorth) -> Pos2,
    ) {
        let si = src.key();
        let mpp = scale / ppp as f64;
        let z_ideal = mapache_core::geo::zoom_at(mpp).round();
        let Some((z, x0, x1, y0, y1)) = tile_range(src.min_zoom, src.max_zoom, z_ideal, to_world(rect.left_top()), to_world(rect.right_bottom())) else {
            return;
        };
        let tint = crate::theme::tint(opacity);
        let mut finer = None;
        let mut answered = Vec::new();
        for (x, y) in from_middle(x0..=x1, y0..=y1, tile_xy(to_world(rect.center()), z)) {
            let key = (si, z, x, y);
            let tile_rect = |zz: u8, xx: u32, yy: u32| {
                Rect::from_two_pos(to_screen(tile_en(xx as f64, yy as f64, zz)), to_screen(tile_en((xx + 1) as f64, (yy + 1) as f64, zz)))
            };
            self.seen.insert(key);
            if self.tiles.get(&key).is_some_and(|t| !matches!(t, Tile::Loading)) {
                answered.push(key);
            }
            if let Some(t) = self.texture(key) {
                painter.image(t, tile_rect(z, x, y), Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)), tint);
                continue;
            }
            let finer = finer.get_or_insert_with(|| self.with_finer(si, z));
            for Patch { place: (_, pz, px, py), texture, uv: [a, b] } in self.stand_ins(src, key, finer) {
                painter.image(texture, tile_rect(pz, px, py), Rect::from_min_max(Pos2::new(a[0], a[1]), Pos2::new(b[0], b[1])), tint);
            }
        }
        for key in answered {
            self.lru.touch(key);
        }
    }
}

struct Patch {
    place: Key,
    texture: egui::TextureId,
    uv: [[f32; 2]; 2],
}

pub struct GroundTile {
    pub world: [EastNorth; 2],
    pub texture: egui::TextureId,
    pub uv: [[f32; 2]; 2],
}

const MAX_ZOOM: u8 = 30;
const MAX_STRETCH: u8 = 6;
const MAX_TILES: u64 = 400;

fn tile_range(min_zoom: u8, max_zoom: u8, z_ideal: f64, tl: EastNorth, br: EastNorth) -> Option<(u8, u32, u32, u32, u32)> {
    let hi = max_zoom.min(MAX_ZOOM);
    let lo = min_zoom.min(hi);
    let z = if z_ideal.is_nan() { lo } else { z_ideal.clamp(lo as f64, hi as f64) as u8 };
    let n = 1u32 << z;
    let t = |v: f64| v.floor().clamp(0.0, (n - 1) as f64) as u32;
    let (a, b) = (tile_xy(tl, z), tile_xy(br, z));
    let (x0, x1, y0, y1) = (t(a[0].min(b[0])), t(a[0].max(b[0])), t(a[1].min(b[1])), t(a[1].max(b[1])));
    let count = (x1 - x0 + 1) as u64 * (y1 - y0 + 1) as u64;
    (count <= MAX_TILES).then_some((z, x0, x1, y0, y1))
}

fn from_middle(xs: RangeInclusive<u32>, ys: RangeInclusive<u32>, middle: [f64; 2]) -> Vec<(u32, u32)> {
    let mut tiles: Vec<(u32, u32)> = ys.flat_map(|y| xs.clone().map(move |x| (x, y))).collect();
    let far = |&(x, y): &(u32, u32)| (x as f64 + 0.5 - middle[0]).powi(2) + (y as f64 + 0.5 - middle[1]).powi(2);
    tiles.sort_by(|a, b| far(a).total_cmp(&far(b)));
    tiles
}

fn explain_fetch(e: ureq::Error) -> String {
    let text = e.to_string();
    if text.contains("lookup address") || text.contains("nodename nor servname") || text.contains("Name or service not known") || text.contains("No such host") {
        "imagery: the server's name can't be found (no internet connection, or a wrong address). Tiles are asked for again shortly".into()
    } else if text.contains("close_notify") || text.contains("peer closed") || text.contains("connection reset") {
        "imagery: the server closed the connection. It may want an HTTP header such as Referer (set in the imagery's address window), or be rate-limiting requests (retrying later with increasing delays)".into()
    } else if matches!(e, ureq::Error::Timeout(_)) {
        "imagery: the server took too long to answer (asked again later, waiting longer each time)".into()
    } else if matches!(e, ureq::Error::StatusCode(401 | 403)) {
        format!("the imagery server refused the request ({text}); it may need a key or an HTTP header such as Referer")
    } else {
        format!("imagery: {text}")
    }
}

pub fn parse_headers(text: &str) -> std::collections::BTreeMap<String, String> {
    text.lines()
        .filter_map(|l| {
            let (k, v) = l.split_once('=').or_else(|| l.split_once(':')).filter(|(k, _)| !k.trim().contains(' '))?;
            let (k, v) = (k.trim(), v.trim());
            (!k.is_empty() && !v.is_empty()).then(|| (k.to_string(), v.to_string()))
        })
        .collect()
}

fn fetch(agent: &ureq::Agent, url: &str, headers: &[(String, String)], cache: Option<&std::path::Path>, warp: Option<&Warp>) -> Result<ColorImage, String> {
    fetch_with(cache, warp, || {
        let mut req = agent.get(url);
        for (k, v) in headers {
            req = req.header(k.as_str(), v.as_str());
        }
        let mut resp = match req.call() {
            Ok(r) => r,
            Err(ureq::Error::StatusCode(404)) => return Err(NO_TILE.into()),
            Err(e) => {
                crate::log::write(&format!("imagery: {}: {e}", mapache_io::http::host(url)));
                return Err(explain_fetch(e));
            }
        };
        if resp.status().as_u16() == 204 {
            return Err(NO_TILE.into());
        }
        if resp.headers().get("X-VE-Tile-Info").is_some_and(|v| v == "no-tile") {
            return Err(NO_TILE.into());
        }
        resp.body_mut().read_to_vec().map_err(|e| format!("imagery: {e}"))
    })
}

fn fetch_with(cache: Option<&std::path::Path>, warp: Option<&Warp>, download: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<ColorImage, String> {
    mapache_io::atomic::cached(cache, Some(std::time::Duration::from_secs(30 * 86400)), |b| decode(b, warp), download)
}

fn decode(bytes: &[u8], warp: Option<&Warp>) -> Result<ColorImage, String> {
    let img = crate::pictures::decode(bytes).map_err(|e| format!("imagery: {e}"))?.to_rgba8();
    Ok(match warp {
        Some(w) => w.apply(&img),
        None => crate::pictures::color_image(&img),
    })
}

fn prune_disk_cache() {
    if let Some(root) = cache_dir().map(|d| d.join("tiles")) {
        mapache_io::atomic::prune(&root, DISK_CACHE_BYTES);
    }
}

const CATEGORIES: &[(&str, &str, &[&str])] = &[
    ("Photos", "image", &["photo"]),
    ("Maps", "map", &["map", "osmbasedmap"]),
    ("Historic", "history", &["historicphoto", "historicmap"]),
    ("Other", "layers", &["elevation", "other", "qa"]),
];

impl Imagery {
    pub fn browser_ui(&mut self, ctx: &egui::Context, center: Option<LatLon>) {
        if !self.browser.open {
            return;
        }
        let catalog = self.catalog(ctx).cloned();
        let mut open = true;
        let mut add = None;
        crate::theme::window(ctx, "layers", tr("Imagery for this area"), egui::Id::unique("imagery_browser_window")).open(&mut open).default_size([480.0, 520.0]).collapsible(false).show(ctx, |ui| {
            ui.horizontal(|ui| {
                crate::ui::search_field(ui, &mut self.browser.search, tr("Search"), 180.0);
                for (label, icon, _) in CATEGORIES {
                    let on = self.browser.category == Some(*label);
                    if ui.add(egui::Button::new(crate::icons::with(icon, tr(label))).selected(on)).clicked() {
                        self.browser.category = if on { None } else { Some(label) };
                    }
                }
            });
            ui.add_space(crate::theme::space::S);
            let list = match &catalog {
                None => {
                    crate::ui::loading_row(ui, tr("Loading the imagery index…"));
                    return;
                }
                Some(Err(e)) => {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                    return;
                }
                Some(Ok(l)) => l.clone(),
            };
            let q = crate::i18n::Search::new(&self.browser.search);
            let cats: Option<&[&str]> = self.browser.category.and_then(|c| CATEGORIES.iter().find(|x| x.0 == c)).map(|x| x.2);
            let mut here: Vec<&Arc<Source>> = list
                .iter()
                .filter(|s| center.is_none_or(|c| s.covers(c)))
                .filter(|s| q.finds(&s.name))
                .filter(|s| cats.is_none_or(|c| c.contains(&s.category.as_str())))
                .collect();
            here.sort_by_key(|s| (!s.best, s.bbox.is_none(), s.category != "photo", s.name.to_lowercase()));
            ui.label(crate::theme::hint(crate::i18n::trn("{n} source covers this place · from the editor-layer-index", "{n} sources cover this place · from the editor-layer-index", here.len())));
            if let Some(n) = &self.browser.note {
                crate::ui::notice_small(ui, crate::ui::Status::Warning, n);
            }
            crate::ui::Scroll::vertical().auto_shrink([false, false]).show_rows(ui, 30.0, here.len(), |ui, range| {
                for s in &here[range] {
                    ui.horizontal(|ui| {
                        ui.set_min_height(26.0);
                        let keyed = s.needs_key.as_ref().is_none_or(|p| self.keys.get(p).is_some_and(|k| !k.trim().is_empty()));
                        let tip = if keyed { tr("Add as a background layer") } else { tr("Needs a key of yours, in Settings → Services") };
                        if ui.button(crate::icons::icon(if keyed { "plus" } else { "key-round" })).on_hover_text(tip).clicked() {
                            add = Some((*s).clone());
                        }
                        if s.best {
                            ui.label(RichText::new(crate::icons::icon("star")).color(crate::theme::warning(ui))).on_hover_text(tr("Best imagery for this area"));
                        }
                        ui.label(&s.name);
                        ui.label(crate::theme::hint(format!("{} · z{}–{}", s.category, s.min_zoom, s.max_zoom)));
                    });
                }
            });
        });
        if let Some(s) = add {
            self.browser.note = self.add_catalog(&s, ctx).err();
        }
        self.browser.open = open;
    }

    pub fn ask_offsets(&mut self, i: usize, ctx: &egui::Context) {
        let Some(l) = self.layers.get(i) else { return };
        let at = self.view_center;
        let rx = crate::loader::Pending::spawn(ctx, move || mapache_io::offsets::near(at.lat(), at.lon(), 10));
        let id = mapache_io::offsets::imagery_id(&l.source.url, l.source.kind == SourceKind::Bing);
        self.offsets = Some(OffsetsWindow { layer: i, imagery: id, at, list: None, rx: Some(rx) });
    }

    pub fn offsets_ui(&mut self, ctx: &egui::Context) {
        let Some(w) = &mut self.offsets else { return };
        if let Some(r) = w.rx.as_ref().and_then(|rx| rx.take()) {
            w.list = Some(r);
            w.rx = None;
        }
        let mut open = true;
        let mut apply = None;
        let name = self.layers.get(w.layer).map(|l| l.name.clone()).unwrap_or_default();
        crate::theme::window(ctx, "move", tr("Offsets others measured"), egui::Id::unique("imagery_offsets")).open(&mut open).default_width(crate::ui::width::MODAL_SM).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(crate::theme::strong(&name, crate::theme::size::SECTION));
                crate::theme::info(ui, trf("For {name}, within 10 km of the map's middle, from the Imagery Offset Database (offsets.textual.ru, as JOSM's plugin)", &[("name", &name)]));
            });
            ui.add_space(crate::theme::space::S);
            match &w.list {
                None => {
                    crate::ui::loading_row(ui, tr("Loading…"));
                }
                Some(Err(e)) => {
                    crate::ui::notice(ui, crate::ui::Status::Warning, e);
                }
                Some(Ok(all)) => {
                    let dist = |o: &mapache_io::offsets::Offset| mapache_core::measure::distance(w.at, LatLon::from_degrees(o.lat, o.lon));
                    let mut mine: Vec<&mapache_io::offsets::Offset> = all.iter().filter(|o| mapache_io::offsets::same_imagery(o, &w.imagery)).collect();
                    mine.sort_by(|a, b| a.deprecated.is_some().cmp(&b.deprecated.is_some()).then(dist(a).total_cmp(&dist(b))));
                    if mine.is_empty() {
                        crate::ui::empty_state(ui, tr("No offsets for this imagery here."));
                    }
                    crate::ui::Scroll::vertical().max_height(360.0).auto_shrink([false, false]).show(ui, |ui| {
                        for o in mine {
                            let (e, n) = o.meters();
                            ui.horizontal(|ui| {
                                let fits = e.abs().max(n.abs()) <= MAX_OFFSET;
                                let shift = trf("Shift this imagery {e} m east, {n} m north", &[("e", &format!("{e:.1}")), ("n", &format!("{n:.1}"))]);
                                let too_far = trf("Farther than an offset can be ({n} m)", &[("n", &MAX_OFFSET)]);
                                if ui.add_enabled(fits, egui::Button::new(tr("Use"))).on_hover_text(shift).on_disabled_hover_text(too_far).clicked() {
                                    apply = Some(([e, n], o.lat));
                                }
                                ui.vertical(|ui| {
                                    let title = if o.description.is_empty() { tr("(no description)").to_string() } else { o.description.clone() };
                                    ui.label(title);
                                    let km = dist(o) / 1000.0;
                                    ui.label(crate::theme::hint(trf("{e} m E, {n} m N · {km} km away · {author}, {date}", &[("e", &format!("{e:.1}")), ("n", &format!("{n:.1}")), ("km", &format!("{km:.1}")), ("author", &o.author), ("date", &o.date)])));
                                    if let Some(why) = &o.deprecated {
                                        ui.label(RichText::new(trf("Withdrawn: {why}", &[("why", why)])).color(crate::theme::warning(ui)).size(crate::theme::size::SMALL));
                                    }
                                });
                            });
                            ui.add_space(crate::theme::space::XS);
                        }
                    });
                    let others = all.len() - all.iter().filter(|o| mapache_io::offsets::same_imagery(o, &w.imagery)).count();
                    if others > 0 {
                        ui.label(crate::theme::hint(crate::i18n::trn("{n} more for other imagery", "{n} more for other imagery", others)));
                    }
                }
            }
        });
        if let (Some((off, lat)), Some(l)) = (apply, self.layers.get_mut(w.layer)) {
            l.set_offset(off, lat);
        }
        if !open || apply.is_some() {
            self.offsets = None;
        }
    }

    pub fn address_ui(&mut self, ctx: &egui::Context) {
        if !self.address.open {
            return;
        }
        let mut open = true;
        let mut cancelled = false;
        let mut add = None;
        let title = if self.address.editing.is_some() { tr("Edit imagery") } else { tr("Imagery from an address") };
        crate::theme::window(ctx, "layers", title, egui::Id::unique("imagery_address_window")).open(&mut open).default_width(460.0).collapsible(false).show(ctx, |ui| {
            let f = &mut self.address;

            crate::ui::form_grid(ui, "imagery_address", |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Address"));
                    crate::theme::info(ui, tr("A tile address with {zoom}, {x} and {y} (or {quadkey}), or a WMS one with {bbox}. JOSM's form (tms[22]:https://…) works too. Use only imagery whose terms allow mapping for OSM."));
                });
                if ui.add(crate::ui::TextEdit::singleline(&mut f.url).hint_text("https://…/{zoom}/{x}/{y}.png").desired_width(crate::ui::width::INPUT_LG).font(egui::TextStyle::Monospace)).changed() {
                    let (url, wms, zoom) = parse_address(&f.url);
                    if url != f.url.trim() || wms {
                        f.wms = wms;
                    }
                    if let Some(z) = zoom {
                        f.max_zoom = z.min(24);
                    }
                    f.url = url;
                }
                ui.end_row();
                ui.label(tr("Name"));
                let host = f.url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_string();
                ui.add(crate::ui::TextEdit::singleline(&mut f.name).hint_text(host).desired_width(crate::ui::width::INPUT_LG));
                ui.end_row();
                ui.label(tr("Kind"));
                crate::ui::either(ui, &mut f.wms, tr("Tiles"), tr("WMS"));
                ui.end_row();
                ui.label(tr("Up to zoom"));
                ui.add(crate::theme::Number::new(&mut f.max_zoom).range(1..=24));
                ui.end_row();
                ui.label(tr("HTTP headers"));
                ui.add(crate::ui::TextEdit::multiline(&mut f.headers).hint_text("referer = https://…").desired_rows(2).desired_width(crate::ui::width::INPUT_LG).font(egui::TextStyle::Monospace))
                    .on_hover_text(tr("Some servers only answer with these (one key = value per line), as JOSM's custom HTTP headers"));
                ui.end_row();
            });
            ui.add_space(crate::theme::space::S);
            let problem = (!f.url.trim().is_empty()).then(|| address_problem(f.url.trim(), f.wms)).flatten();
            if let Some(p) = problem {
                crate::ui::notice_small(ui, crate::ui::Status::Warning, tr(p));
            }
            let button = if f.editing.is_some() { crate::icons::with("check", tr("Save")) } else { crate::icons::with("plus", tr("Add")) };
            let cancel = crate::theme::dialog_buttons(
                ui,
                |ui| ui.button(tr("Cancel")).clicked(),
                |ui| {
                    if crate::ui::primary_button_if(ui, !f.url.trim().is_empty() && problem.is_none(), button).clicked() {
                        let url = f.url.trim().to_string();
                        let name = Some(f.name.trim()).filter(|n| !n.is_empty()).map(str::to_string).unwrap_or_else(|| url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or(&url).to_string());
                        add = Some(mapache_editor::config::CustomImagery { name, url, wms: f.wms, max_zoom: f.max_zoom, headers: parse_headers(&f.headers) });
                    }
                },
            );
            cancelled = cancel;
        });
        if cancelled {
            open = false;
        }
        if let Some(c) = add {
            match self.address.editing {
                Some(i) => self.replace_custom(i, c),
                None => self.add_custom(c),
            }
            self.address = AddressForm::default();
            open = false;
        }
        self.address.open = open;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esri_answers_404_where_it_has_no_imagery() {
        let esri = own().into_iter().find(|s| s.id == "EsriWorldImagery").unwrap();
        assert!(esri.tile_url(19, 1, 2).ends_with("/tile/19/2/1?blankTile=false"));
        assert_eq!(without_blank_tiles("https://x/MapServer/tile/{z}/{y}/{x}?token=a"), "https://x/MapServer/tile/{z}/{y}/{x}?token=a&blankTile=false");
        assert_eq!(without_blank_tiles("https://x/MapServer/tile/{z}/{y}/{x}?blankTile=true"), "https://x/MapServer/tile/{z}/{y}/{x}?blankTile=true");
        assert_eq!(without_blank_tiles("https://tile.openstreetmap.org/{z}/{x}/{y}.png"), "https://tile.openstreetmap.org/{z}/{x}/{y}.png");
    }

    #[test]
    fn layers_move_and_cycle_past_the_overlays() {
        let mut im = Imagery::new(egui::Context::default());
        let names = |im: &Imagery| im.layers.iter().map(|l| l.name.clone()).collect::<Vec<_>>().join(" ");
        for (name, overlay) in [("A", false), ("B", false), ("Labels", true), ("C", false)] {
            let mut s = Source::remote(name, &format!("http://127.0.0.1:9/{name}/{{z}}/{{x}}/{{y}}.png"), false);
            s.overlay = overlay;
            im.add(Arc::new(s));
        }
        assert_eq!(names(&im), "A B Labels C");
        let order = im.cycle().unwrap();
        assert_eq!(names(&im), "C A Labels B");
        assert_eq!(moved(&order, 3), 0, "C was on top, now at the bottom");
        im.cycle();
        im.cycle();
        assert_eq!(names(&im), "A B Labels C", "three cycles: back as it was");
        let order = im.move_layer(3, 1).unwrap();
        assert_eq!(names(&im), "A C B Labels");
        assert_eq!((moved(&order, 1), moved(&order, 3)), (2, 1));
        assert!(im.move_layer(0, 0).is_none() && im.move_layer(0, 9).is_none());
        let e = im.layers[3].source.entry(&Default::default());
        assert!(Source::from_entry(&e, &Default::default()).unwrap().overlay);
    }

    #[test]
    fn an_offset_shifts_the_imagery_as_much_wherever_the_view_is() {
        let mut im = Imagery::new(egui::Context::default());
        im.add(Arc::new(Source::simple("a", "a", "https://example.org/{zoom}/{x}/{y}.png", 19, "", "other")));
        let l = &mut im.layers[0];
        l.set_offset([50_000.0, -20_000.0], 40.0);
        let (here, north) = (l.world_offset(40.0), l.world_offset(40.45));
        assert!((here[0] - north[0]).abs() < 1e-6 && (here[1] - north[1]).abs() < 1e-6, "{here:?} {north:?}");
        assert!((l.offset_at(40.0)[0] - 50_000.0).abs() < 1e-6);
        let east = |lat: f64| mapache_core::geodesy::mercator_scales(lat).0;
        let there = l.offset_at(60.0);
        assert!((there[0] - 50_000.0 * east(60.0) / east(40.0)).abs() < 1e-6, "{there:?}");
        l.shift([100.0, 0.0], 60.0);
        let moved = l.offset[0] - 50_000.0;
        assert!((moved - 100.0 * east(40.0) / east(60.0)).abs() < 1e-6, "{moved}");
        assert_eq!(l.offset_lat, Some(40.0));
        l.clear_offset();
        l.offset = [10.0, 0.0];
        l.place_offset(12.0);
        assert_eq!(l.offset_lat, Some(12.0));
        l.place_offset(30.0);
        assert_eq!(l.offset_lat, Some(12.0), "placed once");
        l.offset = [0.0, 0.0];
        l.place_offset(30.0);
        assert_eq!(l.offset_lat, None);
    }

    #[test]
    fn the_ground_asks_for_the_tiles_the_offset_brings() {
        let mut im = Imagery::new(egui::Context::default());
        im.add(Arc::new(Source::simple("a", "a", "https://example.org/{zoom}/{x}/{y}.png", 19, "", "other")));
        im.layers[0].set_offset([50_000.0, 0.0], 0.0);
        let (tl, br) = (EastNorth::new(-500.0, 500.0), EastNorth::new(500.0, -500.0));
        im.ground(tl, br, 10.0, 0.0);
        let x_mid = |im: &Imagery| {
            let xs: Vec<u32> = im.seen_3d.iter().map(|k| k.2).collect();
            let z = im.seen_3d.iter().next().unwrap().1;
            (xs.iter().min().copied().unwrap() + xs.iter().max().copied().unwrap()) as f64 / 2.0 * (2.0 * 20_037_508.34 / f64::from(1u32 << z)) - 20_037_508.34
        };
        assert!((x_mid(&im) + 50_000.0).abs() < 3_000.0, "tiles 50 km west: {}", x_mid(&im));
    }

    #[test]
    fn a_layer_dragged_keeps_its_offset_or_gets_it_back() {
        let mut im = Imagery::new(egui::Context::default());
        for id in ["a", "b"] {
            im.add(Arc::new(Source::simple(id, id, "https://example.org/{zoom}/{x}/{y}.png", 19, "", "other")));
        }
        assert!(im.moving().is_none() && !im.stop_moving(false));
        im.layers[0].offset = [3.0, -2.0];
        im.start_moving(0);
        im.moving().unwrap().shift([10.004, 700.0], 0.0);
        im.moving().unwrap().settle();
        assert_eq!(im.layers[0].offset, [13.0, 698.0]);
        assert!(im.stop_moving(false));
        assert_eq!(im.layers[0].offset, [3.0, -2.0]);
        im.start_moving(0);
        im.moving().unwrap().shift([-200_000.0, 1.0], 0.0);
        im.start_moving(1);
        assert_eq!(im.layers[0].offset, [-MAX_OFFSET, -1.0]);
        im.move_layer(1, 0);
        assert_eq!(im.moving().unwrap().name, "b");
        im.layers[0].toggle_visible();
        assert!(im.moving().is_none());
    }

    #[test]
    fn offsets_shown_to_the_centimetre() {
        let shown = [0.0, -0.001, 45.7531, -1000.0, 12.5].map(offset_text);
        assert_eq!(shown, ["0.0", "0.0", "45.75", "-1000.0", "12.5"]);
    }

    #[test]
    fn zoomed_out_the_finer_tiles_stay_until_theirs_comes() {
        let ctx = egui::Context::default();
        let mut im = Imagery::new(ctx.clone());
        let src = Source::remote("Slow", "http://127.0.0.1:9/{z}/{x}/{y}.png", false);
        let si = src.key();
        let ready = |im: &mut Imagery, z: u8, x: u32, y: u32| {
            let picture = egui::ColorImage::new([1, 1], vec![egui::Color32::WHITE]);
            im.tiles.insert((si, z, x, y), Tile::Ready(ctx.load_texture("t", picture, egui::TextureOptions::LINEAR)));
            im.lru.touch((si, z, x, y));
            im.texture((si, z, x, y)).unwrap()
        };
        let key = (si, 10, 500, 300);
        let places = |v: &[Patch]| v.iter().map(|p| (p.place.1, p.place.2, p.place.3)).collect::<Vec<_>>();
        let quarter = ready(&mut im, 11, 1000, 600);
        let sixteenth = ready(&mut im, 12, 2003, 1203);
        ready(&mut im, 17, 500 << 7 | 64, 300 << 7);
        ready(&mut im, 11, 1002, 600);
        im.tiles.insert((si ^ 1, 11, 1001, 600), Tile::Empty);
        let finer = im.with_finer(si, 10);
        let drawn = im.stand_ins(&src, key, &finer);
        assert_eq!(places(&drawn), [(11, 1000, 600), (12, 2003, 1203)]);
        assert_eq!((drawn[0].texture, drawn[1].texture), (quarter, sixteenth));
        assert!(matches!(im.tiles.get(&key), Some(Tile::Loading)), "asked for");
        assert_eq!(im.lru.order.last_key_value().unwrap().1, &(si, 12, 2003, 1203), "in use: not the next to be let go");

        let coarse = ready(&mut im, 9, 250, 150);
        let drawn = im.stand_ins(&src, key, &finer);
        assert_eq!(drawn.len(), 7);
        let area: f64 = drawn.iter().map(|p| 0.25f64.powi(p.place.1 as i32 - 10)).sum();
        assert_eq!(area, 1.0);
        let east = drawn.iter().find(|p| p.place == (si, 11, 1001, 600)).unwrap();
        assert_eq!((east.texture, east.uv), (coarse, [[0.25, 0.0], [0.5, 0.25]]));

        im.tiles.insert(key, Tile::Empty);
        assert_eq!(places(&im.stand_ins(&src, key, &finer)), [(10, 500, 300)]);
    }

    #[test]
    fn a_view_s_tiles_go_from_its_middle_outwards() {
        let tiles = from_middle(4..=6, 7..=9, [5.6, 8.5]);
        assert_eq!(tiles.len(), 9);
        assert_eq!(tiles[..2], [(5, 8), (6, 8)]);
        assert_eq!(tiles[7..], [(4, 7), (4, 9)]);
    }

    #[test]
    fn saved_offsets_are_by_imagery_and_name_nearest_first() {
        let offset = |imagery: &str, name: &str, east: f64, lat: f64| SavedOffset { imagery: imagery.into(), name: name.into(), offset: [east, 0.0], lat, lon: 0.0 };
        let mut saved = Vec::new();
        for o in [offset("a", "far", 1.0, 5.0), offset("b", "near", 2.0, 0.0), offset("a", "near", 3.0, 1.0), offset("a", "far", 4.0, 6.0)] {
            save_offset(&mut saved, o);
        }
        let near = |saved: &[SavedOffset], at: f64| saved_near(saved, "a", LatLon::from_degrees(at, 0.0)).iter().map(|&(i, _)| saved[i].offset[0]).collect::<Vec<_>>();
        assert_eq!(saved.len(), 3, "the second \"far\" took the first one's place, b's \"near\" stays");
        assert_eq!(near(&saved, 0.0), [3.0, 4.0]);
        assert_eq!(near(&saved, 7.0), [4.0, 3.0]);
    }

    #[test]
    fn past_the_imagery_the_last_zoom_with_some_is_stretched() {
        let ctx = egui::Context::default();
        let mut im = Imagery::new(ctx.clone());
        let src = Source::remote("Gaps", "http://127.0.0.1:9/{z}/{x}/{y}.png", false);
        let si = src.key();
        let (x, y) = (1000 << 4, 2000 << 4);
        im.tiles.insert((si, 20, x, y), Tile::Empty);
        im.tiles.insert((si, 19, x >> 1, y >> 1), Tile::Empty);
        assert!(im.stand_in(&src, (si, 20, x, y)).is_none());
        assert!(matches!(im.tiles.get(&(si, 18, x >> 2, y >> 2)), Some(Tile::Loading)));
        im.tiles.insert((si, 18, x >> 2, y >> 2), Tile::Empty);
        let picture = egui::ColorImage::new([1, 1], vec![egui::Color32::WHITE]);
        im.tiles.insert((si, 17, x >> 3, y >> 3), Tile::Ready(ctx.load_texture("t", picture, egui::TextureOptions::LINEAR)));
        let (_, uv) = im.stand_in(&src, (si, 20, x, y)).unwrap();
        assert_eq!(uv, [[0.0, 0.0], [0.125, 0.125]]);
    }

    #[test]
    fn only_the_maps_own_imagery_where_it_isnt_of_real_places() {
        set_from_modules(&[(mapache_editor::module::Imagery { id: "fic-carto", name: "Fiction Carto", url: "https://tile.fic.example.org/{z}/{x}/{y}.png", max_zoom: 19, attribution: "© Fiction" }, "fic".into())]);
        let mut im = Imagery::new(egui::Context::default());
        let esri = own().into_iter().find(|s| s.id == "EsriWorldImagery").unwrap();
        let mine = Arc::new(Source::custom(&mapache_editor::config::CustomImagery { name: "Mine".into(), url: "https://mine.example/{z}/{x}/{y}.png".into(), wms: false, max_zoom: 19, headers: Default::default() }));
        im.add(esri.clone());
        im.add(mine.clone());
        assert_eq!(im.layers.len(), 2);
        im.set_world("fic", false, vec!["fic.example.org".into()]);
        assert_eq!(im.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Mine"]);
        assert_eq!(std::mem::take(&mut im.refused), ["Esri World Imagery"]);
        im.add(esri.clone());
        im.add(Arc::new(Source::remote("Other", "https://tiles.example.com/{z}/{x}/{y}.png", false)));
        assert_eq!(std::mem::take(&mut im.refused).len(), 2);
        assert_eq!(im.offered().iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["fic-carto"]);
        im.add(im.offered().into_iter().next().unwrap());
        im.add(Arc::new(Source::remote("Theirs", "https://tiles.fic.example.org/{z}/{x}/{y}.png", false)));
        assert_eq!(im.layers.len(), 3);
        assert!(im.refused.is_empty());
        im.set_world(mapache_io::osm_auth::OSM_WORLD, true, Vec::new());
        assert_eq!(im.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Mine", "Theirs"]);
        assert!(!im.offered().iter().any(|s| s.id == "fic-carto"));
        im.add(Arc::new(Source::simple("fic-carto", "Fiction Carto", "https://tile.fic.example.org/{z}/{x}/{y}.png", 19, "", "osmbasedmap")));
        assert!(im.refused.is_empty());
        im.add(esri);
        assert_eq!(im.layers.len(), 3);
        set_from_modules(&[]);
    }

    #[test]
    fn sources_with_http_headers() {
        let h = parse_headers("referer = https://nakarte.me/\nUser-Agent: X/1\n\nnot a header\nbad key = 1");
        assert_eq!(h.get("referer").map(String::as_str), Some("https://nakarte.me/"));
        assert_eq!(h.get("User-Agent").map(String::as_str), Some("X/1"));
        assert_eq!(h.len(), 2, "{h:?}");
        let c = mapache_editor::config::CustomImagery { name: "Heat".into(), url: "https://proxy.example/{z}/{x}/{y}.png".into(), wms: false, max_zoom: 16, headers: h };
        let s = Source::custom(&c);
        assert!(s.headers.contains(&("referer".to_string(), "https://nakarte.me/".to_string())));
        let back: mapache_editor::config::CustomImagery = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back.headers, c.headers);
    }

    #[test]
    #[ignore]
    fn live_imagery_headers() {
        let url = "https://proxy.nakarte.me/https/content-a.strava.com/identified/globalheat/all/hot/12/919/1822.png?px=256";
        let e = fetch(&mapache_io::http::timed(CONNECT_TIMEOUT, TILE_TIMEOUT), url, &[], None, None).expect_err("refused without the header");
        assert!(e.contains("Referer"), "{e}");
        let img = fetch(&mapache_io::http::timed(CONNECT_TIMEOUT, TILE_TIMEOUT), url, &[("referer".into(), "https://nakarte.me/".into())], None, None).unwrap();
        assert_eq!(img.size, [256, 256]);
    }

    #[test]
    fn saved_sources_can_be_edited() {
        let mut im = Imagery::new(egui::Context::default());
        let c = mapache_editor::config::CustomImagery { name: "Heat".into(), url: "https://h/{z}/{x}/{y}.png".into(), wms: false, max_zoom: 16, headers: Default::default() };
        im.add_custom(c.clone());
        im.layers[0].opacity = 0.5;
        let id = im.layers[0].source.id.clone();
        im.saved_offsets.push(SavedOffset { imagery: id, name: "Home".into(), offset: [1.0, 2.0], lat: 0.0, lon: 0.0 });
        let form = AddressForm::editing(&im.custom[0], 0);
        assert_eq!((form.url.as_str(), form.editing), ("https://h/{z}/{x}/{y}.png", Some(0)));
        let fixed = mapache_editor::config::CustomImagery { name: "Heatmap".into(), url: "https://h2/{z}/{x}/{y}.png".into(), headers: parse_headers("referer = https://r/"), ..c };
        im.replace_custom(0, fixed);
        assert_eq!(im.custom.len(), 1);
        assert_eq!(im.custom[0].name, "Heatmap");
        let l = &im.layers[0];
        assert_eq!((l.name.as_str(), l.opacity), ("Heatmap", 0.5), "the layer follows, keeping its opacity");
        assert_eq!(l.source.headers, [("referer".to_string(), "https://r/".to_string())]);
        assert_eq!(im.saved_offsets[0].imagery, l.source.id, "so do its saved offsets");
        assert!(im.settings_changed, "saved");
        assert!(AddressForm::editing(&im.custom[0], 0).headers.contains("referer = https://r/"));
    }

    #[test]
    fn catalog_urls_and_coverage() {
        let json = r#"{"type":"FeatureCollection","features":[
          {"type":"Feature","properties":{"id":"t","name":"T","type":"tms","url":"https://{switch:a,b}.x/{zoom}/{x}/{-y}.png","max_zoom":"19","best":true,"category":"photo"},
           "geometry":{"type":"Polygon","coordinates":[[[0,0],[10,0],[10,10],[0,10],[0,0]]]}},
          {"type":"Feature","properties":{"id":"w","name":"W","type":"wms","url":"https://w/?CRS={proj}&BBOX={bbox}&WIDTH={width}","available_projections":["EPSG:3857"]},"geometry":null},
          {"type":"Feature","properties":{"id":"n","name":"N","type":"wms","url":"https://n/?SERVICE=WMS&VERSION=1.3.0&CRS={proj}&BBOX={bbox}","available_projections":["EPSG:27700","EPSG:4326"]},"geometry":null},
          {"type":"Feature","properties":{"id":"o","name":"O","type":"wms","url":"https://o/?{bbox}","available_projections":["EPSG:27700"]},"geometry":null},
          {"type":"Feature","properties":{"id":"b","name":"B","type":"bing","url":"x"},"geometry":null}]}"#;
        let v = parse_catalog(json).unwrap();
        assert_eq!(v.len(), 4, "only a WMS in no projection Mapache reprojects from is left out");
        assert_eq!((v[3].kind, v[3].needs_key.as_deref()), (SourceKind::Bing, Some("bing")));
        let n = &v[2];
        assert_eq!(n.crs.as_ref().map(|c| c.0.as_str()), Some("EPSG:4326"));
        let u = n.tile_url(1, 0, 0);
        assert!(u.contains("CRS=EPSG:4326&BBOX=0.000000000,-180.000000000,85.0511"), "{u}");
        assert!(n.warp(1, 0, 0).is_some() && v[1].warp(0, 0, 0).is_none());
        let t = &v[0];
        assert!(t.best && t.max_zoom == 19);
        assert!(t.covers(LatLon::from_degrees(5.0, 5.0)) && !t.covers(LatLon::from_degrees(20.0, 5.0)));
        assert_eq!(t.tile_url(2, 1, 0), "https://b.x/2/1/3.png");
        let w = &v[1];
        assert!(w.covers(LatLon::from_degrees(-40.0, 100.0)));
        let u = w.tile_url(0, 0, 0);
        assert!(u.starts_with("https://w/?CRS=EPSG:3857&BBOX=-20037508.343,-20037508.343,20037508.343,20037508.343&WIDTH=256"), "{u}");
    }

    #[test]
    fn wms_images_are_reprojected_into_tiles() {
        let s = Source { crs: wms_crs("https://x/?SRS=EPSG:4326&BBOX={bbox}", &[]).unwrap(), ..Source::simple("x", "X", "https://x/?SRS=EPSG:4326&BBOX={bbox}", 20, "", "other") };
        assert_eq!(s.crs.as_ref().unwrap().0, "EPSG:4326");
        let w = s.warp(2, 1, 1).unwrap();
        assert!((w.bbox[0] + 90.0).abs() < 1e-6 && w.bbox[1].abs() < 1e-6 && w.bbox[2].abs() < 1e-6 && (w.bbox[3] - 66.513).abs() < 0.01, "{:?}", w.bbox);
        let mut img = image::RgbaImage::new(64, 64);
        for (_, y, p) in img.enumerate_pixels_mut() {
            *p = if y < 32 { image::Rgba([255, 255, 255, 255]) } else { image::Rgba([0, 0, 0, 255]) };
        }
        let tile = w.apply(&img);
        let at = |x: usize, y: usize| tile.pixels[y * 256 + x].r();
        assert_eq!((at(128, 5), at(128, 250)), (255, 0));
        let edge = (0..256).find(|&y| at(128, y) < 128).unwrap();
        assert!(edge > 128 + 20, "{edge}");
        assert!(wms_crs("https://x/?SRS=EPSG:27700&BBOX={bbox}", &[]).is_err());
        assert_eq!(wms_crs("https://x/?SRS=EPSG:3857&BBOX={bbox}", &[]), Ok(None));
    }

    #[test]
    #[ignore]
    fn live_wms_reprojection_matches_mercator() {
        let base = "https://www.ign.es/wms-inspire/pnoa-ma?SERVICE=WMS&VERSION=1.3.0&REQUEST=GetMap&LAYERS=OI.OrthoimageCoverage&STYLES=&FORMAT=image/jpeg&WIDTH={width}&HEIGHT={height}&BBOX={bbox}&CRS=";
        let utm = Source { crs: wms_crs(&format!("{base}EPSG:25830"), &[]).unwrap(), kind: SourceKind::Wms, ..Source::simple("u", "U", &format!("{base}EPSG:25830"), 20, "", "photo") };
        let merc = Source { kind: SourceKind::Wms, ..Source::simple("m", "M", &format!("{base}EPSG:3857"), 20, "", "photo") };
        let (z, x, y) = (17, 64844, 50149);
        let a = fetch(&mapache_io::http::timed(CONNECT_TIMEOUT, TILE_TIMEOUT), &utm.tile_url(z, x, y), &[], None, utm.warp(z, x, y).as_ref()).unwrap();
        let b = fetch(&mapache_io::http::timed(CONNECT_TIMEOUT, TILE_TIMEOUT), &merc.tile_url(z, x, y), &[], None, None).unwrap();
        let diff = |a: &ColorImage, b: &ColorImage| a.pixels.iter().zip(&b.pixels).map(|(p, q)| (p.r() as f64 - q.r() as f64).abs() + (p.g() as f64 - q.g() as f64).abs()).sum::<f64>() / (2.0 * a.pixels.len() as f64);
        let next = fetch(&mapache_io::http::timed(CONNECT_TIMEOUT, TILE_TIMEOUT), &merc.tile_url(z, x + 1, y), &[], None, None).unwrap();
        let (same, other) = (diff(&a, &b), diff(&next, &b));
        eprintln!("reprojected vs Mercator: {same:.1}; neighbor vs Mercator: {other:.1}");
        assert!(same < 12.0 && other > 2.0 * same, "{same} {other}");
    }

    #[test]
    fn session_entries_leave_keys_out() {
        let keys: std::collections::BTreeMap<String, String> = [("mapbox".to_string(), "pk.secret123".to_string())].into();
        let base = Source::simple("Mapbox", "Mapbox Satellite", "https://a.tiles.mapbox.com/v4/mapbox.satellite/{zoom}/{x}/{y}.jpg?access_token={apikey}", 19, "", "photo");
        let keyed = base.with_key("pk.secret123");
        let e = keyed.entry(&keys);
        assert!(!e.url.contains("secret") && e.url.contains("{apikey}"), "{}", e.url);
        let back = Source::from_entry(&e, &keys).unwrap();
        assert!(back.url.contains("pk.secret123"));
        assert!(Source::from_entry(&e, &Default::default()).unwrap_err().contains("mapbox"));
        let w = Source { kind: SourceKind::Wms, crs: wms_crs("https://x/?SRS=EPSG:25830&BBOX={bbox}", &[]).unwrap(), ..Source::simple("w", "W", "https://x/?SRS=EPSG:25830&BBOX={bbox}", 20, "", "photo") };
        let back = Source::from_entry(&w.entry(&keys), &keys).unwrap();
        assert_eq!((back.kind, back.crs.map(|c| c.0)), (SourceKind::Wms, Some("EPSG:25830".to_string())));
    }

    #[test]
    fn keys_go_in_the_address() {
        let json = r#"{"type":"FeatureCollection","features":[
          {"type":"Feature","properties":{"id":"Mapbox","name":"Mapbox Satellite","type":"tms","url":"https://{switch:a,b}.tiles.mapbox.com/v4/mapbox.satellite/{zoom}/{x}/{y}.jpg?access_token={apikey}"},"geometry":null},
          {"type":"Feature","properties":{"id":"tf","name":"TF","type":"tms","url":"https://{switch:a,b,c}.tile.thunderforest.com/cycle/{zoom}/{x}/{y}.png?apikey={apikey}"},"geometry":null}]}"#;
        let v = parse_catalog(json).unwrap();
        assert_eq!(v[0].needs_key.as_deref(), Some("mapbox"));
        assert_eq!(v[1].needs_key.as_deref(), Some("thunderforest"));
        let m = v[0].with_key("pk.abc");
        assert!(m.needs_key.is_none());
        assert_eq!(m.tile_url(1, 0, 1), "https://b.tiles.mapbox.com/v4/mapbox.satellite/1/0/1.jpg?access_token=pk.abc");
    }

    #[test]
    fn a_hanging_server_lets_the_worker_go() {
        let server = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let addr = server.local_addr().unwrap();
        std::thread::spawn(move || {
            let held: Vec<_> = server.incoming().take(2).collect();
            std::thread::sleep(std::time::Duration::from_secs(10));
            drop(held);
        });
        let job = |x| Job { key: (1, 1, x, 0), url: format!("http://{addr}/1/{x}/0.png"), headers: Vec::new(), cache: None, warp: None };
        let agent = mapache_io::http::timed(std::time::Duration::from_millis(300), std::time::Duration::from_millis(300));
        let unwanted = Mutex::new(HashSet::new());
        let t = std::time::Instant::now();
        let e = run_job(&agent, &job(0), &unwanted).unwrap_err();
        assert!(t.elapsed() < std::time::Duration::from_secs(5), "{e}");
        assert!(e.contains("too long"), "{e}");
        unwanted.lock().unwrap().insert((1, 1, 1, 0));
        assert_eq!(run_job(&agent, &job(1), &unwanted).unwrap_err(), SKIPPED);
        assert!(unwanted.lock().unwrap().is_empty());
    }

    #[test]
    fn only_pictures_are_cached() {
        let dir = std::env::temp_dir().join(format!("mapache-tiles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("1/2/3");
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(2, 2)).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let page = || Ok(b"<html>Rate limit exceeded</html>".to_vec());
        assert!(fetch_with(Some(&path), None, page).is_err());
        assert!(!path.exists());
        assert_eq!(fetch_with(Some(&path), None, || Ok(png.clone())).unwrap().size, [2, 2]);
        assert_eq!(std::fs::read(&path).unwrap(), png);
        assert!(fetch_with(Some(&path), None, || panic!("asked the server again")).is_ok());
        std::fs::write(&path, &png[..png.len() / 2]).unwrap();
        assert!(fetch_with(Some(&path), None, page).is_err());
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tiles_in_view_are_the_last_let_go() {
        let k = |x: u32| (1u64, 3u8, x, 0u32);
        let mut lru = Lru::default();
        for x in 0..4 {
            lru.touch(k(x));
        }
        lru.touch(k(0));
        lru.remove(&k(1));
        lru.touch(k(1));
        lru.touch(k(1));
        assert_eq!(lru.len(), 4);
        let order: Vec<_> = std::iter::from_fn(|| lru.pop_oldest()).collect();
        assert_eq!(order, [k(2), k(3), k(0), k(1)]);
        assert_eq!(lru.len(), 0);
    }

    #[test]
    fn odd_zoom_ranges_neither_panic_nor_ask_for_the_world() {
        let world = (tile_en(0.0, 0.0, 0), tile_en(1.0, 1.0, 0));
        assert_eq!(tile_range(0, 19, 2.0, world.0, world.1), Some((2, 0, 3, 0, 3)));
        assert_eq!(tile_range(16, 19, 2.0, world.0, world.1), None);
        assert_eq!(tile_range(20, 22, 2.0, world.0, world.1), None);
        assert_eq!(tile_range(18, 3, 2.0, world.0, world.1).map(|r| r.0), Some(3));
        assert_eq!(tile_range(18, 3, 12.0, world.0, world.1).map(|r| r.0), Some(3));
        let small = (EastNorth::new(0.0, 0.05), EastNorth::new(0.05, 0.0));
        assert_eq!(tile_range(0, 255, 40.0, small.0, small.1).map(|r| r.0), Some(MAX_ZOOM));
        assert!(tile_range(0, 19, f64::NAN, world.0, world.1).is_some());
    }

    #[test]
    fn keys_only_go_to_their_providers_domain() {
        assert_eq!(key_provider("https://{switch:a,b}.tiles.mapbox.com/v4/x/{zoom}/{x}/{y}.jpg?access_token={apikey}"), "mapbox");
        assert_eq!(key_provider("https://api.mapbox.com:443/styles/{z}?t={apikey}"), "mapbox");
        assert_eq!(key_provider("https://mapbox.com/{z}/{x}/{y}?k={apikey}"), "mapbox");
        for url in ["https://mapbox.com.evil.net/{z}/{x}/{y}?k={apikey}", "https://notmapbox.com/{z}?k={apikey}", "https://evil.net/mapbox.com/{z}?k={apikey}", "https://mapbox.com@evil.net/{z}?k={apikey}"] {
            assert!(KEY_PROVIDERS.iter().all(|p| key_provider(url) != p.0), "{url}: {}", key_provider(url));
        }
    }

    #[test]
    fn bing_tiles_by_quadkey() {
        assert_eq!(quadkey(3, 3, 5), "213");
        assert_eq!(quadkey(0, 0, 0), "");
        let meta = r#"{"resourceSets":[{"resources":[{"imageUrl":"http://ecn.{subdomain}.tiles.virtualearth.net/tiles/a{quadkey}.jpeg?g=1","imageUrlSubdomains":["t0","t1"],"zoomMax":21}]}],"statusCode":200}"#;
        let (url, max) = parse_bing_metadata(meta).unwrap();
        assert_eq!((url.as_str(), max), ("https://ecn.{switch:t0,t1}.tiles.virtualearth.net/tiles/a{quadkey}.jpeg?g=1", 21));
        let s = Source { url, ..Source::simple("b", "B", "", 21, "", "photo") };
        assert_eq!(s.tile_url(3, 3, 5), "https://ecn.t0.tiles.virtualearth.net/tiles/a213.jpeg?g=1");
        let refused = r#"{"errorDetails":["Access was denied. You may have entered your credentials incorrectly."],"resourceSets":[],"statusCode":401}"#;
        assert!(parse_bing_metadata(refused).unwrap_err().contains("Access was denied"));
    }

    #[test]
    fn addresses_as_pasted() {
        assert_eq!(parse_address(" tms[22]:https://t/{zoom}/{x}/{y}.png "), ("https://t/{zoom}/{x}/{y}.png".to_string(), false, Some(22)));
        assert_eq!(parse_address("tms[1,19]:https://t/{z}/{x}/{y}"), ("https://t/{z}/{x}/{y}".to_string(), false, Some(19)));
        assert_eq!(parse_address("wms:https://w/?SERVICE=WMS&BBOX={bbox}"), ("https://w/?SERVICE=WMS&BBOX={bbox}".to_string(), true, None));
        assert!(parse_address("https://w/?bbox={bbox}").1, "a {{bbox}} means WMS");
        assert_eq!(address_problem("https://t/{zoom}/{x}/{y}.png", false), None);
        assert_eq!(address_problem("https://t/{quadkey}.jpg", false), None);
        assert!(address_problem("https://t/tiles.png", false).is_some());
        assert!(address_problem("t/{z}/{x}/{y}", false).is_some());
        assert!(address_problem("https://w/?x", true).is_some());
    }

    #[test]
    fn azure_maps_takes_the_users_key() {
        let s = keyed_sources().into_iter().find(|s| s.id == "AzureMapsImagery").unwrap();
        assert_eq!(s.needs_key.as_deref(), Some("azure"));
        assert!(KEY_PROVIDERS.iter().any(|p| p.0 == "azure"));
        let k = s.with_key("abc");
        assert!(k.needs_key.is_none());
        assert_eq!(k.tile_url(3, 4, 5), "https://atlas.microsoft.com/map/tile?api-version=2024-04-01&tilesetId=microsoft.imagery&zoom=3&x=4&y=5&tileSize=256&subscription-key=abc");
    }
}
