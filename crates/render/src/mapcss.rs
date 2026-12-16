use mapache_core::plane::{self, P};
use mapache_core::{DataSet, Prim};
use mapache_mapcss::{blocks, declarations, parse_selector, split_selectors, strip_comments, unquote, Cond, Kind, Link, Options, Selector};
use rustc_hash::FxHashMap;

use crate::style::{layer, rgb, Rgba};

#[derive(Clone, Debug, PartialEq)]
pub enum TextSrc {
    Auto,
    Tag(String),
    Literal(String),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Props {
    pub color: Option<Rgba>,
    pub width: Option<f32>,
    pub opacity: Option<f32>,
    pub z: Option<u8>,
    pub fill: Option<Rgba>,
    pub fill_opacity: Option<f32>,
    pub symbol_color: Option<Rgba>,
    pub symbol_size: Option<f32>,
    pub hidden: Option<bool>,
    pub casing_width: Option<f32>,
    pub casing_color: Option<Rgba>,
    pub dashes: Option<[f32; 4]>,
    pub icon: Option<String>,
    pub text: Option<TextSrc>,
    pub font_size: Option<f32>,
    pub text_color: Option<Rgba>,
    pub halo_color: Option<Rgba>,
    pub halo_radius: Option<f32>,
    pub z_raw: Option<f32>,
    pub symbol_shape: Option<u8>,
    pub symbol_stroke_color: Option<Rgba>,
    pub symbol_stroke_width: Option<f32>,
    pub symbol_fill_opacity: Option<f32>,
    pub symbol_stroke_opacity: Option<f32>,
    pub casing_dashes: Option<[f32; 4]>,
    pub casing_opacity: Option<f32>,
    pub dashes_bg: Option<Rgba>,
    pub dashes_bg_opacity: Option<f32>,
    pub icon_width: Option<f32>,
    pub icon_height: Option<f32>,
    pub icon_opacity: Option<f32>,
    pub bold: Option<bool>,
    pub text_offset_x: Option<f32>,
    pub text_offset_y: Option<f32>,
    pub text_opacity: Option<f32>,
    pub halo_opacity: Option<f32>,
    pub text_position: Option<String>,
    pub left_casing: SideCasing,
    pub right_casing: SideCasing,
    pub repeat_image: Option<String>,
    pub repeat_width: Option<f32>,
    pub repeat_height: Option<f32>,
    pub repeat_spacing: Option<f32>,
    pub repeat_offset: Option<f32>,
    pub repeat_phase: Option<f32>,
    pub repeat_align: Option<String>,
    pub repeat_opacity: Option<f32>,
    pub object_z: Option<f32>,
    pub fill_extent: Option<f32>,
    pub fill_extent_threshold: Option<f32>,
    pub fill_image: Option<String>,
    pub custom: Vec<(String, String)>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SideCasing {
    pub width: Option<f32>,
    pub color: Option<Rgba>,
    pub opacity: Option<f32>,
    pub dashes: Option<[f32; 4]>,
}

impl SideCasing {
    fn apply(&mut self, o: &SideCasing) {
        macro_rules! take {
            ($($f:ident),*) => { $( if o.$f.is_some() { self.$f = o.$f; } )* };
        }
        take!(width, color, opacity, dashes);
    }
}

impl Props {
    fn apply(&mut self, o: &Props) {
        macro_rules! take {
            ($($f:ident),*) => { $( if o.$f.is_some() { self.$f = o.$f.clone(); } )* };
        }
        take!(color, width, opacity, z, fill, fill_opacity, symbol_color, symbol_size, hidden, casing_width, casing_color, dashes, icon, text, font_size, text_color, halo_color, halo_radius, z_raw);
        take!(symbol_shape, symbol_stroke_color, symbol_stroke_width, symbol_fill_opacity, symbol_stroke_opacity, casing_dashes, casing_opacity, dashes_bg, dashes_bg_opacity);
        take!(icon_width, icon_height, icon_opacity, bold, text_offset_x, text_offset_y, text_opacity, halo_opacity, text_position);
        take!(repeat_image, repeat_width, repeat_height, repeat_spacing, repeat_offset, repeat_phase, repeat_align, repeat_opacity, object_z, fill_extent, fill_extent_threshold, fill_image);
        self.left_casing.apply(&o.left_casing);
        self.right_casing.apply(&o.right_casing);
        for (k, v) in &o.custom {
            self.set_custom(k, v.clone());
        }
    }

    fn set_custom(&mut self, k: &str, v: String) {
        match self.custom.iter_mut().find(|(n, _)| n == k) {
            Some(e) => e.1 = v,
            None => self.custom.push((k.to_string(), v)),
        }
    }
}

#[derive(Clone, Debug)]
struct Rule {
    selectors: Vec<Selector>,
    props: Props,
    sets: Vec<String>,
    dynamic: Vec<(String, mapache_mapcss::eval::Expr)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StyleSetting {
    pub name: String,
    pub label: String,
    pub default: bool,
    pub group: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub background: Rgba,
    pub selected: Rgba,
    pub hover: Rgba,
    pub vertex: Rgba,
    pub new: Rgba,
    pub light: bool,
}

impl Default for Palette {
    fn default() -> Self {
        Palette {
            background: rgb(0x101114),
            selected: rgb(0xff4d4d),
            hover: rgb(0xffd24d),
            vertex: rgb(0xd8d84a),
            new: rgb(0x5fe0a0),
            light: false,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct RuleIndex {
    by_tag: FxHashMap<String, FxHashMap<String, Vec<u32>>>,
    by_key: FxHashMap<String, Vec<u32>>,
    keyless: Vec<u32>,
}

impl RuleIndex {
    fn add(&mut self, i: u32, selectors: &[&Selector]) {
        let needs: Vec<Option<(&str, Option<&str>)>> = selectors
            .iter()
            .map(|s| {
                let tag = s.conds.iter().find_map(|c| match c {
                    Cond::Eq(k, v) => Some((k.as_str(), Some(v.as_str()))),
                    _ => None,
                });
                tag.or_else(|| s.conds.iter().find_map(Cond::required_key).map(|k| (k, None)))
            })
            .collect();
        let classes = selectors.iter().any(|s| s.conds.iter().any(|c| matches!(c, Cond::Class(..))));
        if needs.iter().all(Option::is_some) && !classes {
            let mut needs: Vec<(&str, Option<&str>)> = needs.into_iter().flatten().collect();
            needs.sort_unstable();
            needs.dedup();
            for (k, v) in needs {
                match v {
                    Some(v) => self.by_tag.entry(k.to_string()).or_default().entry(v.to_string()).or_default().push(i),
                    None => self.by_key.entry(k.to_string()).or_default().push(i),
                }
            }
        } else {
            self.keyless.push(i);
        }
    }

    fn candidates(&self, tags: &[(&str, &str)]) -> Vec<u32> {
        let mut cand = self.keyless.clone();
        let mut tmp = Vec::new();
        for (k, v) in tags {
            if let Some(rules) = self.by_key.get(*k) {
                merge_sorted(&mut cand, rules, &mut tmp);
            }
            if let Some(rules) = self.by_tag.get(*k).and_then(|m| m.get(*v)) {
                merge_sorted(&mut cand, rules, &mut tmp);
            }
        }
        cand
    }
}

fn merge_sorted(acc: &mut Vec<u32>, add: &[u32], tmp: &mut Vec<u32>) {
    if acc.is_empty() {
        acc.extend_from_slice(add);
        return;
    }
    tmp.clear();
    tmp.reserve(acc.len() + add.len());
    let (mut i, mut j) = (0, 0);
    while i < acc.len() && j < add.len() {
        match acc[i].cmp(&add[j]) {
            std::cmp::Ordering::Less => {
                tmp.push(acc[i]);
                i += 1;
            }
            std::cmp::Ordering::Greater => {
                tmp.push(add[j]);
                j += 1;
            }
            std::cmp::Ordering::Equal => {
                tmp.push(acc[i]);
                i += 1;
                j += 1;
            }
        }
    }
    tmp.extend_from_slice(&acc[i..]);
    tmp.extend_from_slice(&add[j..]);
    std::mem::swap(acc, tmp);
}

#[derive(Clone, Debug)]
pub struct Style {
    pub title: String,
    pub palette: Palette,
    rules: Vec<Rule>,
    parts: FxHashMap<String, RuleIndex>,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub uses_zoom: bool,
    zoom_breaks: Vec<u8>,
    look_breaks: Vec<u8>,
    pub images: std::sync::Arc<FxHashMap<String, Vec<u8>>>,
    subparts: Vec<String>,
    pub settings: Vec<StyleSetting>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtraLine {
    pub color: Rgba,
    pub width: f32,
    pub dashes: Option<[f32; 4]>,
    pub below: bool,
    pub offset: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RepeatLook {
    pub image: String,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub spacing: f32,
    pub phase: f32,
    pub offset: f32,
    pub align: String,
    pub opacity: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WayLook {
    pub color: Rgba,
    pub width: f32,
    pub layer: u8,
    pub fill: Option<Rgba>,
    pub casing: Option<(Rgba, f32)>,
    pub casing_dashes: Option<[f32; 4]>,
    pub dashes: Option<[f32; 4]>,
    pub extra: Vec<ExtraLine>,
    pub order: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NodeLook {
    pub color: Rgba,
    pub size: f32,
    pub shape: u8,
    pub stroke: Option<(Rgba, f32)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub text: String,
    pub size: f32,
    pub color: Rgba,
    pub halo: Option<(Rgba, f32)>,
    pub bold: bool,
    pub offset: [f32; 2],
    pub position: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IconLook {
    pub name: String,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub opacity: f32,
}

fn parse_color(v: &str) -> Option<Rgba> {
    let v = v.trim().trim_matches('"').trim_matches('\'');
    if v.starts_with('#') {
        return mapache_core::colour::hex(v);
    }
    if let Some((name, hex)) = v.split_once('#')
        && !name.is_empty()
        && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ' ' | '.' | ':'))
    {
        return mapache_core::colour::hex(&format!("#{hex}"));
    }
    if let Some(args) = v.strip_prefix("rgba(").or_else(|| v.strip_prefix("rgb(")).and_then(|r| r.strip_suffix(')')) {
        let n: Vec<f32> = args.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        let c = |x: f32| if x <= 1.0 && n.iter().take(3).all(|&y| y <= 1.0) { (x * 255.0) as u8 } else { x.clamp(0.0, 255.0) as u8 };
        return match n.len() {
            3 => Some([c(n[0]), c(n[1]), c(n[2]), 255]),
            4 => Some([c(n[0]), c(n[1]), c(n[2]), (n[3].clamp(0.0, 1.0) * 255.0) as u8]),
            _ => None,
        };
    }
    Some(match v.to_ascii_lowercase().as_str() {
        "black" => rgb(0x000000),
        "white" => rgb(0xffffff),
        "red" => rgb(0xff0000),
        "green" => rgb(0x008000),
        "lime" => rgb(0x00ff00),
        "blue" => rgb(0x0000ff),
        "yellow" => rgb(0xffff00),
        "gray" | "grey" => rgb(0x808080),
        "darkgray" | "darkgrey" => rgb(0xa9a9a9),
        "lightgray" | "lightgrey" => rgb(0xd3d3d3),
        "silver" => rgb(0xc0c0c0),
        "orange" => rgb(0xffa500),
        "purple" => rgb(0x800080),
        "magenta" | "fuchsia" => rgb(0xff00ff),
        "cyan" | "aqua" => rgb(0x00ffff),
        "brown" => rgb(0xa52a2a),
        "pink" => rgb(0xffc0cb),
        "navy" => rgb(0x000080),
        "teal" => rgb(0x008080),
        "olive" => rgb(0x808000),
        "maroon" => rgb(0x800000),
        "gold" => rgb(0xffd700),
        "darkgreen" => rgb(0x006400),
        "darkblue" => rgb(0x00008b),
        "darkred" => rgb(0x8b0000),
        "darkorange" => rgb(0xff8c00),
        "violet" => rgb(0xee82ee),
        "transparent" => [0, 0, 0, 0],
        _ => return None,
    })
}

fn area_fill(props: &Props) -> Option<Rgba> {
    props.fill.map(|mut f| {
        f[3] = (props.fill_opacity.unwrap_or(0.25).clamp(0.0, 1.0) * 255.0) as u8;
        f
    })
}

fn with_opacity(mut c: Rgba, o: Option<f32>) -> Rgba {
    if let Some(o) = o {
        c[3] = (c[3] as f32 * o.clamp(0.0, 1.0)) as u8;
    }
    c
}

fn untr(s: &str) -> String {
    let t = s.trim();
    match t.strip_prefix("tr(").and_then(|r| r.strip_suffix(')')) {
        Some(inner) => {
            let inner = inner.trim();
            match inner.chars().next() {
                Some(q @ ('"' | '\'')) => inner[1..].split(q).next().unwrap_or("").to_string(),
                _ => unquote(inner),
            }
        }
        None => unquote(t),
    }
}

fn parse_dashes(raw: &str) -> Option<[f32; 4]> {
    let mut v: Vec<f32> = raw.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).map(|x| x.max(0.0)).collect();
    if v.is_empty() || unquote(raw) == "none" {
        return None;
    }
    if v.len() % 2 == 1 {
        v.extend(v.clone());
    }
    let mut d = [0.0f32; 4];
    for (i, x) in v.iter().take(4).enumerate() {
        d[i] = *x;
    }
    if v.len() == 2 {
        d[2] = d[0];
        d[3] = d[1];
    }
    if d[0] + d[2] <= 0.0 {
        return Some([0.0; 4]);
    }
    Some(d)
}

fn eval_tag(v: &str) -> Option<String> {
    let inner = v.strip_prefix("eval(")?.strip_suffix(')')?.trim();
    let k = inner.strip_prefix("tag(")?.strip_suffix(')')?;
    Some(unquote(k))
}

fn style_prop(props: &Props, k: &str) -> mapache_mapcss::eval::Val {
    use mapache_mapcss::eval::Val;
    let color = |c: Option<crate::style::Rgba>| c.map_or(Val::Null, |c| Val::Str(format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])));
    let num = |v: Option<f32>| v.map_or(Val::Null, |n| Val::Num(n as f64));
    match k {
        "width" => num(props.width),
        "color" => color(props.color),
        "opacity" => num(props.opacity),
        "fill-color" => color(props.fill),
        "fill-opacity" => num(props.fill_opacity),
        "casing-width" => num(props.casing_width),
        "casing-color" => color(props.casing_color),
        "symbol-size" => num(props.symbol_size),
        "font-size" => num(props.font_size),
        "z-index" => num(props.z_raw),
        "icon-image" => props.icon.clone().map_or(Val::Null, Val::Str),
        _ => props.custom.iter().find(|(n, _)| n == k).map_or(Val::Null, |(_, v)| Val::Str(v.clone())),
    }
}

fn draw_layer(z: f32) -> u8 {
    match z {
        z if z >= 10.0 => layer::TOP,
        z if z > 9.0 => layer::CROSSING,
        z => z.max(0.0) as u8,
    }
}

fn prop_names(src: &str) -> rustc_hash::FxHashSet<String> {
    let mut out = rustc_hash::FxHashSet::default();
    for (at, _) in src.match_indices("prop(") {
        if src[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_') {
            continue;
        }
        let rest = src[at + 5..].trim_start().trim_start_matches(['"', '\'']);
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | ':')).collect();
        if !name.is_empty() {
            out.insert(name);
        }
    }
    out
}

fn parse_props(body: &str, props: &mut Props, sets: &mut Vec<String>, extra: &mut FxHashMap<String, String>, dynamic: &mut Vec<(String, mapache_mapcss::eval::Expr)>, custom: &rustc_hash::FxHashSet<String>) {
    for (name, raw) in declarations(body) {
        if name == "set" {
            sets.extend(raw.split(',').map(|c| c.trim().trim_start_matches('.').to_string()).filter(|c| !c.is_empty()));
        } else if name.starts_with("set ") || name.starts_with("set.") {
            sets.push(name[3..].trim().trim_start_matches('.').to_string());
        } else if let Some(e) = raw.trim().strip_prefix("eval(").and_then(|r| r.strip_suffix(')')) {
            if name == "text"
                && let Some(k) = eval_tag(raw.trim())
            {
                props.text = Some(TextSrc::Tag(k));
                continue;
            }
            if let Ok(expr) = mapache_mapcss::eval::parse(e) {
                dynamic.push((name, expr));
            }
        } else if !set_prop(&name, &raw, props, extra) && custom.contains(&name) {
            use mapache_mapcss::eval::Expr;
            match mapache_mapcss::eval::parse(raw.trim()) {
                Ok(Expr::Str(_) | Expr::Num(_)) | Err(_) => props.set_custom(&name, unquote(&raw)),
                Ok(e) => dynamic.push((name, e)),
            }
        }
    }
}

fn set_prop(name: &str, raw: &str, props: &mut Props, extra: &mut FxHashMap<String, String>) -> bool {
    let num = || raw.trim().trim_matches('"').parse::<f32>().ok();
    match name {
        "color" => props.color = parse_color(raw),
        "width" => props.width = num(),
        "opacity" => props.opacity = num(),
        "z-index" | "major-z-index" => {
            props.z = num().map(draw_layer);
            if name == "z-index" {
                props.z_raw = num();
            }
        }
        "fill-color" => props.fill = parse_color(raw),
        "fill-opacity" => props.fill_opacity = num(),
        "symbol-fill-color" => props.symbol_color = parse_color(raw),
        "symbol-size" => props.symbol_size = num(),
        "visibility" => props.hidden = Some(unquote(raw) == "hidden"),
        "casing-width" => props.casing_width = num(),
        "casing-color" => props.casing_color = parse_color(raw),
        "dashes" => {
            props.dashes = parse_dashes(raw);
        }
        "icon-image" => props.icon = Some(unquote(raw)).filter(|s| !s.is_empty()),
        "text" => {
            let v = raw.trim();
            props.text = if v == "auto" {
                Some(TextSrc::Auto)
            } else if v.is_empty() {
                None
            } else {
                Some(TextSrc::Tag(unquote(v)))
            };
        }
        "font-size" => props.font_size = num(),
        "text-color" => props.text_color = parse_color(raw),
        "text-halo-color" => props.halo_color = parse_color(raw),
        "text-halo-radius" => props.halo_radius = num(),
        "symbol-shape" => {
            props.symbol_shape = match unquote(raw).as_str() {
                "square" => Some(0),
                "circle" => Some(1),
                "triangle" => Some(3),
                "pentagon" => Some(5),
                "hexagon" => Some(6),
                "heptagon" => Some(7),
                "octagon" => Some(8),
                "nonagon" => Some(9),
                "decagon" => Some(10),
                _ => None,
            }
        }
        "symbol-stroke-color" => props.symbol_stroke_color = parse_color(raw),
        "symbol-stroke-width" => props.symbol_stroke_width = num(),
        "symbol-fill-opacity" => props.symbol_fill_opacity = num(),
        "symbol-stroke-opacity" => props.symbol_stroke_opacity = num(),
        "casing-dashes" => props.casing_dashes = parse_dashes(raw),
        "casing-opacity" => props.casing_opacity = num(),
        "dashes-background-color" => props.dashes_bg = parse_color(raw),
        "dashes-background-opacity" => props.dashes_bg_opacity = num(),
        "icon-width" => props.icon_width = num(),
        "icon-height" => props.icon_height = num(),
        "icon-opacity" => props.icon_opacity = num(),
        "font-weight" => props.bold = Some(unquote(raw) == "bold"),
        "text-offset-x" => props.text_offset_x = num(),
        "text-offset-y" | "text-offset" => props.text_offset_y = num(),
        "text-opacity" => props.text_opacity = num(),
        "text-halo-opacity" => props.halo_opacity = num(),
        "text-position" => props.text_position = Some(unquote(raw)),
        "object-z-index" => props.object_z = num(),
        "fill-extent" => props.fill_extent = Some(num().unwrap_or(0.0)),
        "fill-extent-threshold" => props.fill_extent_threshold = num(),
        "fill-image" => props.fill_image = Some(unquote(raw)).filter(|s| !s.is_empty()),
        "repeat-image" => props.repeat_image = Some(unquote(raw)).filter(|s| !s.is_empty()),
        "repeat-image-width" => props.repeat_width = num(),
        "repeat-image-height" => props.repeat_height = num(),
        "repeat-image-spacing" => props.repeat_spacing = num(),
        "repeat-image-offset" => props.repeat_offset = num(),
        "repeat-image-phase" => props.repeat_phase = num(),
        "repeat-image-align" => props.repeat_align = Some(unquote(raw)),
        "repeat-image-opacity" => props.repeat_opacity = num(),
        _ if name.starts_with("left-casing-") || name.starts_with("right-casing-") => {
            let (side, what) = name.split_once("-casing-").unwrap_or_default();
            let c = if side == "left" { &mut props.left_casing } else { &mut props.right_casing };
            match what {
                "width" => c.width = num(),
                "color" => c.color = parse_color(raw),
                "opacity" => c.opacity = num(),
                "dashes" => c.dashes = parse_dashes(raw),
                _ => {}
            }
        }
        _ => {
            extra.insert(name.to_string(), unquote(raw));
            return false;
        }
    }
    true
}

impl Style {
    pub fn parse(src: &str) -> Result<Style, String> {
        let src = strip_comments(src.trim_start_matches('\u{feff}'));
        let mut rules = Vec::new();
        let mut palette = Palette::default();
        let mut title = String::from("Untitled style");
        let mut skipped = 0;
        let mut warnings = Vec::new();
        let mut any_block = false;
        let mut settings: Vec<StyleSetting> = Vec::new();
        let mut groups: Vec<(String, String)> = Vec::new();
        let custom = prop_names(&src);
        for mapache_mapcss::Block { selectors: sel, body, line } in blocks(&src) {
            any_block = true;
            let word = sel.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
            if sel == "meta" || sel == "canvas" {
                let mut props = Props::default();
                let mut extra = FxHashMap::default();
                parse_props(&body, &mut props, &mut Vec::new(), &mut extra, &mut Vec::new(), &Default::default());
                if sel == "meta" {
                    if let Some(t) = extra.get("title") {
                        title = t.clone();
                    }
                } else {
                    if let Some(c) = props.fill.or_else(|| extra.get("background-color").and_then(|v| parse_color(v))) {
                        palette.background = c;
                        palette.light = (c[0] as u32 + c[1] as u32 + c[2] as u32) > 3 * 128;
                    }
                    let col = |k: &str| extra.get(k).and_then(|v| parse_color(v));
                    if let Some(c) = col("selected-color") {
                        palette.selected = c;
                    }
                    if let Some(c) = col("hover-color") {
                        palette.hover = c;
                    }
                    if let Some(c) = col("vertex-color") {
                        palette.vertex = c;
                    }
                    if let Some(c) = col("new-color") {
                        palette.new = c;
                    }
                }
                continue;
            }
            if sel.starts_with("meta[") {
                continue;
            }
            if word == "setting" || word == "settings" {
                let name = sel.split_once("::").map(|x| x.1.trim().to_string()).unwrap_or_default();
                let mut extra = FxHashMap::default();
                parse_props(&body, &mut Props::default(), &mut Vec::new(), &mut extra, &mut Vec::new(), &Default::default());
                let label = |e: &FxHashMap<String, String>| e.get("label").map(|l| untr(l)).unwrap_or_else(|| name.clone());
                if word == "settings" {
                    groups.push((name.clone(), label(&extra)));
                } else if extra.get("type").is_none_or(|t| t == "boolean") && !name.is_empty() {
                    let group = extra.get("group").cloned();
                    settings.push(StyleSetting { label: label(&extra), default: extra.get("default").is_some_and(|d| d == "true"), name, group });
                } else {
                    skipped += 1;
                }
                continue;
            }
            if sel.starts_with('@') {
                skipped += 1;
                continue;
            }
            let mut selectors = Vec::new();
            let mut bad = None;
            for part in split_selectors(&sel) {
                match parse_selector(part, Options { approximate: true, props: true }) {
                    Ok(s) => selectors.push(s),
                    Err(e) => bad = Some(e),
                }
            }
            if selectors.is_empty() {
                skipped += 1;
                if let Some(e) = bad
                    && warnings.len() < 50
                {
                    warnings.push(format!("line {line}: {e}"));
                }
                continue;
            }
            let mut props = Props::default();
            let mut sets = Vec::new();
            let mut dynamic = Vec::new();
            parse_props(&body, &mut props, &mut sets, &mut FxHashMap::default(), &mut dynamic, &custom);
            rules.push(Rule { selectors, props, sets, dynamic });
        }
        if rules.is_empty() && (skipped > 0 || !any_block) {
            return Err(warnings.first().cloned().unwrap_or_else(|| "no usable rules".into()));
        }
        for st in &mut settings {
            if let Some(g) = &mut st.group
                && let Some((_, label)) = groups.iter().find(|(n, _)| n == g)
            {
                *g = label.clone();
            }
        }
        let mut style = Style::from_rules(title, palette, rules, skipped, warnings, Default::default());
        style.settings = settings;
        Ok(style.with_settings(&Default::default()))
    }

    pub fn with_settings(mut self, values: &std::collections::BTreeMap<String, bool>) -> Style {
        let value = |n: &str| values.get(n).copied().or_else(|| self.settings.iter().find(|s| s.name == n).map(|s| s.default)).unwrap_or(false);
        fn walk(c: &mut Cond, value: &dyn Fn(&str) -> bool) {
            match c {
                Cond::Setting(n, on) => *on = value(n),
                Cond::Not(inner) => walk(inner, value),
                _ => {}
            }
        }
        let mut rules = self.rules.clone();
        for r in &mut rules {
            for s in &mut r.selectors {
                s.all_conds_mut().into_iter().for_each(|c| walk(c, &value));
            }
        }
        self.rules = rules;
        self
    }

    fn from_rules(title: String, palette: Palette, rules: Vec<Rule>, skipped: usize, warnings: Vec<String>, images: std::sync::Arc<FxHashMap<String, Vec<u8>>>) -> Style {
        let mut subparts: Vec<String> = rules.iter().flat_map(|r| r.selectors.iter().map(|s| s.subpart.clone())).filter(|s| s != "default" && s != "*").collect();
        subparts.sort();
        subparts.dedup();
        let mut parts: FxHashMap<String, RuleIndex> = FxHashMap::default();
        for part in std::iter::once("default").chain(subparts.iter().map(String::as_str)).chain(["*"]) {
            let index = parts.entry(part.to_string()).or_default();
            for (i, r) in rules.iter().enumerate() {
                let selectors: Vec<&Selector> = r.selectors.iter().filter(|s| s.subpart == part || s.subpart == "*").collect();
                if !selectors.is_empty() {
                    index.add(i as u32, &selectors);
                }
            }
        }
        let draws = |p: &Props| p.color.is_some() || p.width.is_some() || p.opacity.is_some() || p.z.is_some() || p.fill.is_some() || p.fill_opacity.is_some() || p.symbol_color.is_some() || p.symbol_size.is_some() || p.hidden.is_some() || p.casing_width.is_some() || p.casing_color.is_some() || p.dashes.is_some() || p.symbol_shape.is_some() || p.symbol_stroke_width.is_some() || p.dashes_bg.is_some() || p.fill_extent.is_some() || p.object_z.is_some();
        let uses_zoom = rules.iter().any(|r| (draws(&r.props) && r.selectors.iter().any(|s| s.zoom != (0, 30))) || r.props.fill_extent_threshold.is_some());
        let mut zoom_breaks: Vec<u8> = if rules.iter().any(|r| r.props.fill_extent_threshold.is_some()) {
            (1..=30).collect()
        } else {
            rules
                .iter()
                .filter(|r| draws(&r.props) || !r.sets.is_empty() || !r.dynamic.is_empty())
                .flat_map(|r| r.selectors.iter().flat_map(|s| [s.zoom.0, s.zoom.1.saturating_add(1)]))
                .filter(|&z| z > 0 && z <= 30)
                .collect()
        };
        zoom_breaks.sort_unstable();
        zoom_breaks.dedup();
        let mut look_breaks: Vec<u8> = rules.iter().flat_map(|r| r.selectors.iter().flat_map(|s| [s.zoom.0, s.zoom.1.saturating_add(1)])).filter(|&z| z > 0 && z <= 30).collect();
        if rules.iter().any(|r| r.props.fill_extent_threshold.is_some()) {
            look_breaks.extend(1..=30);
        }
        look_breaks.sort_unstable();
        look_breaks.dedup();
        Style { title, palette, rules, parts, skipped, warnings, uses_zoom, zoom_breaks, look_breaks, images, subparts, settings: Vec::new() }
    }

    pub fn with_images(mut self, images: FxHashMap<String, Vec<u8>>) -> Style {
        self.images = std::sync::Arc::new(images);
        self
    }

    pub fn stack(&self, layers: &[&Style]) -> Style {
        let mut rules = self.rules.clone();
        let mut images: FxHashMap<String, Vec<u8>> = (*self.images).clone();
        for l in layers {
            rules.extend(l.rules.iter().cloned());
            images.extend(l.images.iter().map(|(k, v)| (k.clone(), v.clone())));
        }
        let skipped = self.skipped + layers.iter().map(|l| l.skipped).sum::<usize>();
        let mut s = Style::from_rules(self.title.clone(), self.palette, rules, skipped, self.warnings.clone(), std::sync::Arc::new(images));
        s.settings = self.settings.iter().chain(layers.iter().flat_map(|l| l.settings.iter())).cloned().collect();
        s
    }

    fn cascade(&self, ds: &DataSet, p: Prim, tags: &[(&str, &str)], zoom: Option<u8>) -> Props {
        self.cascade_part(ds, p, tags, zoom, "default", None)
    }

    fn cascade_part(&self, ds: &DataSet, p: Prim, tags: &[(&str, &str)], zoom: Option<u8>, part: &str, base: Option<&Props>) -> Props {
        let Some(index) = self.parts.get(part).or_else(|| self.parts.get("*")) else { return Props::default() };
        let cand = index.candidates(tags);
        let mut classes: Vec<&str> = Vec::new();
        let mut out = Props::default();
        let read = |out: &Props, k: &str, sub: &str| match (sub, base) {
            ("default", Some(base)) => style_prop(base, k),
            _ => style_prop(out, k),
        };
        for i in cand {
            let r = &self.rules[i as usize];
            let prop = |k: &str, sub: &str| read(&out, k, sub);
            let hit = r.selectors.iter().any(|s| {
                zoom.is_none_or(|z| z >= s.zoom.0 && z <= s.zoom.1) && (s.subpart == part || s.subpart == "*") && s.matches_with(ds, p, tags, &classes, &prop)
            });
            if hit {
                out.apply(&r.props);
                for (name, e) in &r.dynamic {
                    let prop = |k: &str, sub: &str| read(&out, k, sub);
                    let obj = |f: &str, args: &[mapache_mapcss::eval::Val]| mapache_mapcss::matching::place_value(ds, p, None, f, args);
                    let v = mapache_mapcss::eval::eval(e, &mapache_mapcss::eval::Ctx { tags, prop: &prop, obj: &obj });
                    if name == "text" {
                        out.text = Some(TextSrc::Literal(v.to_text())).filter(|t| !matches!(t, TextSrc::Literal(s) if s.is_empty()));
                    } else if !v.is_null() && !set_prop(name, &v.to_text(), &mut out, &mut FxHashMap::default()) {
                        out.set_custom(name, v.to_text());
                    }
                }
                classes.extend(r.sets.iter().map(String::as_str));
            }
        }
        out
    }

    fn shown<'a>(&self, ds: &'a DataSet, p: Prim, zoom: Option<u8>) -> Option<(Vec<(&'a str, &'a str)>, Props)> {
        let tags: Vec<(&str, &str)> = ds.tag_pairs(p).collect();
        let props = self.cascade(ds, p, &tags, zoom);
        (props.hidden != Some(true)).then_some((tags, props))
    }

    pub fn way(&self, ds: &DataSet, p: Prim) -> Option<WayLook> {
        self.way_at(ds, p, None)
    }

    pub fn way_at(&self, ds: &DataSet, p: Prim, zoom: Option<u8>) -> Option<WayLook> {
        let (tags, props) = self.shown(ds, p, zoom)?;
        let closed = matches!(p, Prim::Way(w) if ds.way(w).is_closed());
        let color = with_opacity(props.color.unwrap_or(rgb(0x7a7a7a)), props.opacity);
        let mut fill = if closed { area_fill(&props) } else { None };
        let mut band = None;
        if let (Some(f), Some(extent), Prim::Way(w)) = (fill, props.fill_extent.filter(|e| *e > 0.0), p) {
            let r = ring(ds, w);
            let area = plane::signed_area(&r);
            let perimeter = plane::length(&r);
            let full = match (props.fill_extent_threshold, zoom) {
                (Some(t), Some(z)) => {
                    let mpp = 156_543.03 / 2f64.powi(z as i32);
                    perimeter * extent as f64 * mpp >= t as f64 * area.abs()
                }
                _ => false,
            };
            if !full && area != 0.0 {
                let side = if area > 0.0 { 1.0 } else { -1.0 };
                band = Some(ExtraLine { color: f, width: extent, dashes: None, below: true, offset: side * extent / 2.0 });
                fill = None;
            }
        }
        let casing = props.casing_width.filter(|w| *w > 0.0).map(|w| (with_opacity(props.casing_color.unwrap_or(rgb(0x202020)), props.casing_opacity), w));
        let mut extra: Vec<ExtraLine> = band.into_iter().collect();
        if let (Some(bg), Some(_)) = (props.dashes_bg, props.dashes) {
            extra.push(ExtraLine { color: with_opacity(bg, props.dashes_bg_opacity.or(props.opacity)), width: props.width.unwrap_or(1.0), dashes: None, below: true, offset: 0.0 });
        }
        for (c, sign) in [(&props.left_casing, 1.0f32), (&props.right_casing, -1.0)] {
            if let Some(w) = c.width.filter(|w| *w > 0.0) {
                let color = with_opacity(c.color.or(props.casing_color).unwrap_or(rgb(0x202020)), c.opacity);
                extra.push(ExtraLine { color, width: w, dashes: c.dashes, below: true, offset: sign * (props.width.unwrap_or(1.0) + w) / 2.0 });
            }
        }
        if !self.subparts.is_empty() {
            for part in &self.subparts {
                let sp = self.cascade_part(ds, p, &tags, zoom, part, Some(&props));
                if sp.hidden == Some(true) || (sp.width.is_none() && sp.color.is_none()) {
                    continue;
                }
                let width = sp.width.unwrap_or(1.0);
                if width <= 0.0 || sp.dashes == Some([0.0; 4]) {
                    continue;
                }
                let c = with_opacity(sp.color.unwrap_or(color), sp.opacity);
                let key = |p: &Props| (p.z_raw.unwrap_or(0.0), p.object_z.unwrap_or(0.0));
                let below = key(&sp).partial_cmp(&key(&props)) == Some(std::cmp::Ordering::Less);
                extra.push(ExtraLine { color: c, width, dashes: sp.dashes, below, offset: 0.0 });
            }
        }
        Some(WayLook { color, width: props.width.unwrap_or(1.0), layer: props.z.unwrap_or(crate::style::layer::OTHER), fill, casing, casing_dashes: props.casing_dashes, dashes: props.dashes, extra, order: props.object_z.unwrap_or(0.0) })
    }

    pub fn multipolygon_fill(&self, ds: &DataSet, p: Prim) -> Option<Rgba> {
        self.multipolygon_fill_at(ds, p, None)
    }

    pub fn multipolygon_fill_at(&self, ds: &DataSet, p: Prim, zoom: Option<u8>) -> Option<Rgba> {
        let (_, props) = self.shown(ds, p, zoom)?;
        area_fill(&props)
    }

    pub fn node(&self, ds: &DataSet, p: Prim) -> Option<NodeLook> {
        self.node_at(ds, p, None)
    }

    pub fn node_at(&self, ds: &DataSet, p: Prim, zoom: Option<u8>) -> Option<NodeLook> {
        let (tags, props) = self.shown(ds, p, zoom)?;
        let stroke = props.symbol_stroke_color.or(props.symbol_stroke_width.map(|_| rgb(0xffc800))).map(|c| (with_opacity(c, props.symbol_stroke_opacity), props.symbol_stroke_width.unwrap_or(1.0)));
        let fill = match (props.symbol_color.or(props.color), props.symbol_shape, stroke) {
            (Some(c), ..) => with_opacity(c, props.symbol_fill_opacity),
            (None, Some(_), Some(_)) => [0, 0, 0, 0],
            (None, ..) => self.palette.vertex,
        };
        Some(NodeLook { color: fill, size: props.symbol_size.unwrap_or(if tags.is_empty() { 4.5 } else { 6.0 }), shape: props.symbol_shape.unwrap_or(0), stroke })
    }

    pub fn label(&self, ds: &DataSet, p: Prim, zoom: Option<u8>) -> Option<Label> {
        let (tags, props) = self.shown(ds, p, zoom)?;
        let get = |k: &str| tags.iter().find(|(tk, _)| *tk == k).map(|(_, v)| v.to_string());
        let text = match props.text? {
            TextSrc::Auto => get("name").or_else(|| get("ref")).or_else(|| get("addr:housenumber"))?,
            TextSrc::Tag(k) => get(&k)?,
            TextSrc::Literal(s) => s,
        };
        let default_ink = if self.palette.light { rgb(0x202020) } else { rgb(0xe8e8e8) };
        Some(Label {
            text,
            size: props.font_size.unwrap_or(11.0).clamp(6.0, 40.0),
            color: with_opacity(props.text_color.unwrap_or(default_ink), props.text_opacity),
            halo: props.halo_color.map(|c| (c, props.halo_radius.unwrap_or(1.5))).or_else(|| props.halo_radius.map(|r| (self.palette.background, r))).map(|(c, r)| (with_opacity(c, props.halo_opacity), r)).filter(|(c, r)| c[3] > 0 && *r > 0.0),
            bold: props.bold == Some(true),
            offset: [props.text_offset_x.unwrap_or(0.0), -props.text_offset_y.unwrap_or(0.0)],
            position: props.text_position.unwrap_or_default(),
        })
    }

    pub fn icon(&self, ds: &DataSet, p: Prim, zoom: Option<u8>) -> Option<IconLook> {
        let (_, props) = self.shown(ds, p, zoom)?;
        Some(IconLook { name: props.icon?, width: props.icon_width, height: props.icon_height, opacity: props.icon_opacity.unwrap_or(1.0).clamp(0.0, 1.0) })
    }

    pub fn repeat_image(&self, ds: &DataSet, p: Prim, zoom: Option<u8>) -> Option<RepeatLook> {
        let (_, props) = self.shown(ds, p, zoom)?;
        Some(RepeatLook {
            image: props.repeat_image?,
            width: props.repeat_width,
            height: props.repeat_height,
            spacing: props.repeat_spacing.unwrap_or(0.0).max(0.0),
            phase: props.repeat_phase.unwrap_or(0.0),
            offset: props.repeat_offset.unwrap_or(0.0),
            align: props.repeat_align.unwrap_or_else(|| "center".into()),
            opacity: props.repeat_opacity.unwrap_or(1.0).clamp(0.0, 1.0),
        })
    }

    pub fn fill_image(&self, ds: &DataSet, p: Prim, zoom: Option<u8>) -> Option<(String, f32)> {
        let (_, props) = self.shown(ds, p, zoom)?;
        Some((props.fill_image?, props.fill_opacity.unwrap_or(1.0).clamp(0.0, 1.0)))
    }

    pub fn has_fill_images(&self) -> bool {
        self.rules.iter().any(|r| r.props.fill_image.is_some())
    }

    pub fn has_repeat_images(&self) -> bool {
        self.rules.iter().any(|r| r.props.repeat_image.is_some())
    }

    pub fn has_labels(&self) -> bool {
        self.rules.iter().any(|r| r.props.text.is_some())
    }

    pub fn has_icons(&self) -> bool {
        self.rules.iter().any(|r| r.props.icon.is_some())
    }

    pub fn dark() -> Style {
        Style::parse(include_str!("../styles/dark.mapcss")).expect("built-in dark style")
    }

    pub fn light() -> Style {
        Style::parse(include_str!("../styles/light.mapcss")).expect("built-in light style")
    }

    pub fn wireframe() -> Style {
        Style::parse(include_str!("../styles/wireframe.mapcss")).expect("built-in wireframe style")
    }

    pub fn same_drawing(&self, a: Option<u8>, b: Option<u8>) -> bool {
        match (a, b) {
            _ if a == b => true,
            (Some(a), Some(b)) => {
                let (lo, hi) = (a.min(b), a.max(b));
                !self.zoom_breaks.iter().any(|&z| z > lo && z <= hi)
            }
            _ => false,
        }
    }

    pub fn zoom_band(&self, z: Option<u8>) -> usize {
        z.map_or(0, |z| 1 + self.look_breaks.partition_point(|&b| b <= z))
    }

    pub fn styles_members(&self) -> bool {
        self.rules.iter().any(|r| r.selectors.iter().any(|s| matches!(&s.link, Some((Link::Child, parent, _)) if matches!(parent.kind, Kind::Relation | Kind::Any))))
    }

    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }
}

fn ring(ds: &DataSet, w: mapache_core::WayIdx) -> Vec<P> {
    ds.projected(&ds.way(w).nodes)
}

pub fn zoom_of(meters_per_point: f64) -> u8 {
    mapache_core::geo::zoom_at(meters_per_point.max(0.001)).clamp(0.0, 30.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use mapache_core::{LatLon, Meta};

    #[test]
    fn drawing_changes_only_where_zoom_ranges_start_or_end() {
        let s = Style::parse("way|z15-17 { color: #ff0000; } way { color: #ffffff; } node|z10- { text: name; }").unwrap();
        assert!(s.same_drawing(Some(12), Some(14)), "texts don't count");
        assert!(!s.same_drawing(Some(14), Some(15)));
        assert!(s.same_drawing(Some(15), Some(17)));
        assert!(!s.same_drawing(Some(17), Some(18)));
        assert!(s.same_drawing(Some(18), Some(25)));
        assert!(!s.same_drawing(None, Some(15)));
        let band = Style::parse("area[landuse] { fill-color: #00ff00; fill-extent: 10; fill-extent-threshold: 0.5; }").unwrap();
        assert!(!band.same_drawing(Some(12), Some(13)));
    }

    #[test]
    fn parses_and_cascades() {
        let s = Style::parse(
            r#"
            /* a comment */
            meta { title: "Test"; }
            canvas { fill-color: #f2efe9; selected-color: #e0303a; }
            way { color: #777; width: 1; }
            way[highway] { color: #aaa; z-index: 6; }
            way[highway=primary], way[highway="primary_link"] { color: #fb805f; width: 3; z-index: 9; }
            area[building] { color: #cb9999; fill-color: #cb9999; fill-opacity: 0.5; z-index: 3 }
            way[highway=footway][access=no] { visibility: hidden; }
            node[amenity] { symbol-fill-color: #8fa8ff; symbol-size: 7; }
            "#,
        )
        .unwrap();
        assert_eq!(s.title, "Test");
        assert!(s.palette.light);
        assert_eq!(s.palette.selected, rgb(0xe0303a));

        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let n: Vec<_> = (0..4).map(|i| ds.load_node(m(i + 1), Default::default(), LatLon::from_degrees(0.0, i as f64 * 0.001))).collect();
        let t = ds.make_tags([("highway", "primary")]);
        let road = ds.load_way(m(10), t, vec![n[0], n[1]]);
        let t = ds.make_tags([("building", "yes")]);
        let house = ds.load_way(m(11), t, vec![n[0], n[1], n[2], n[0]]);
        let t = ds.make_tags([("highway", "footway"), ("access", "no")]);
        let hidden = ds.load_way(m(12), t, vec![n[1], n[2]]);
        let plain = ds.load_way(m(13), Default::default(), vec![n[2], n[3]]);
        let t = ds.make_tags([("amenity", "bench")]);
        let bench = ds.load_node(m(20), t, LatLon::from_degrees(0.1, 0.1));
        ds.finish_load();

        let r = s.way(&ds, Prim::Way(road)).unwrap();
        assert_eq!((r.color, r.width, r.layer, r.fill), (rgb(0xfb805f), 3.0, 9, None));
        let h = s.way(&ds, Prim::Way(house)).unwrap();
        assert_eq!(h.fill, Some([0xcb, 0x99, 0x99, 127]));
        assert_eq!(h.layer, 3);
        assert!(s.way(&ds, Prim::Way(hidden)).is_none());
        assert_eq!(s.way(&ds, Prim::Way(plain)).unwrap().color, rgb(0x777777));
        assert_eq!(s.node(&ds, Prim::Node(bench)).unwrap(), NodeLook { color: rgb(0x8fa8ff), size: 7.0, shape: 0, stroke: None });
    }

    #[test]
    fn rules_found_by_subpart_and_tag_cascade_in_order() {
        let s = Style::parse(
            r#"
            way[highway=primary] { color: #0000ff; width: 3; }
            way[highway][lanes], way[railway=rail] { color: #00ff00; }
            way[highway=secondary] { color: #ff0000; }
            way::casing[highway=primary] { color: #111111; width: 5; z-index: -1; }
            way::*[highway=primary][bridge] { color: #222222; }
            way::edge[highway] { color: #333333; width: 1; }
            "#,
        )
        .unwrap();
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let n: Vec<_> = (0..2).map(|i| ds.load_node(m(i + 1), Default::default(), LatLon::from_degrees(0.0, i as f64 * 0.001))).collect();
        let mut way = |id, tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            Prim::Way(ds.load_way(m(id), t, vec![n[0], n[1]]))
        };
        let primary = way(10, &[("highway", "primary")]);
        let laned = way(11, &[("highway", "primary"), ("lanes", "2")]);
        let secondary = way(12, &[("highway", "secondary"), ("lanes", "2")]);
        let rail = way(13, &[("railway", "rail")]);
        let bridge = way(14, &[("highway", "primary"), ("bridge", "yes")]);
        ds.finish_load();
        let look = |p| s.way(&ds, p).unwrap();
        let lines = |p| look(p).extra.iter().map(|e| (e.color, e.below)).collect::<Vec<_>>();
        assert_eq!(look(primary).color, rgb(0x0000ff));
        assert_eq!(look(laned).color, rgb(0x00ff00));
        assert_eq!(look(secondary).color, rgb(0xff0000));
        assert_eq!(look(rail).color, rgb(0x00ff00));
        assert_eq!(lines(primary), [(rgb(0x111111), true), (rgb(0x333333), false)]);
        assert_eq!(lines(secondary), [(rgb(0x333333), false)]);
        assert!(lines(rail).is_empty());
        assert_eq!(look(bridge).color, rgb(0x222222));
        assert_eq!(lines(bridge), [(rgb(0x222222), true), (rgb(0x333333), false)]);
    }

    #[test]
    fn sorted_lists_merge_without_repeats() {
        let (mut acc, mut tmp) = (vec![1, 4, 7], Vec::new());
        merge_sorted(&mut acc, &[2, 4, 9], &mut tmp);
        assert_eq!(acc, [1, 2, 4, 7, 9]);
        let mut empty = Vec::new();
        merge_sorted(&mut empty, &[3, 5], &mut tmp);
        assert_eq!(empty, [3, 5]);
    }

    #[test]
    fn zoom_bands_end_where_a_rule_s_range_does() {
        let s = Style::parse("way { color: red; }\nway|z15- { text: name; }").unwrap();
        assert!(!s.uses_zoom);
        assert_eq!(s.zoom_band(Some(10)), s.zoom_band(Some(14)));
        assert_ne!(s.zoom_band(Some(14)), s.zoom_band(Some(15)));
        assert_eq!(s.zoom_band(Some(15)), s.zoom_band(Some(19)));
    }

    #[test]
    fn unsupported_rules_are_skipped_not_fatal() {
        let s = Style::parse("way {\n color: red;\n}\nrelation:open_end way[x] { color: blue; }\n@import url(\"x.mapcss\");\nway::casing { width: 3; }").unwrap();
        assert_eq!((s.rule_count(), s.skipped), (2, 2));
        assert!(s.warnings[0].starts_with("line 4"), "{:?}", s.warnings);
        assert!(Style::parse("node:open_end { }").is_err());
    }

    #[test]
    fn josm_features() {
        let s = Style::parse(
            r#"
            way[highway] { set road; width: 1; }
            way.road[highway=~/^(primary|secondary)$/] { color: #f00; casing-width: 1.5; casing-color: rgb(0, 0, 0); }
            way[highway=path]|z16- { dashes: 4, 2; }
            way[lanes>2] { width: 5; }
            way[oneway?] { text: eval(tag("name")); font-size: 12; }
            node[amenity=bench] { icon-image: "maki-bench"; text: auto; }
            way[highway]!.road { color: #0f0; }
            "#,
        )
        .unwrap();
        assert_eq!(s.skipped, 0);
        assert!(s.uses_zoom);
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let a = ds.load_node(m(1), Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Default::default(), LatLon::from_degrees(0.0, 0.001));
        let t = ds.make_tags([("highway", "primary"), ("lanes", "4"), ("oneway", "yes"), ("name", "Main")]);
        let road = Prim::Way(ds.load_way(m(10), t, vec![a, b]));
        let t = ds.make_tags([("highway", "path")]);
        let path = Prim::Way(ds.load_way(m(11), t, vec![a, b]));
        let t = ds.make_tags([("amenity", "bench"), ("name", "Banca")]);
        let bench = Prim::Node(ds.load_node(m(3), t, LatLon::from_degrees(0.0, 0.0)));
        ds.finish_load();
        let r = s.way(&ds, road).unwrap();
        assert_eq!((r.color, r.width, r.casing), (rgb(0xff0000), 5.0, Some((rgb(0), 1.5))));
        assert_eq!(s.way_at(&ds, path, Some(17)).unwrap().dashes, Some([4.0, 2.0, 4.0, 2.0]));
        assert_eq!(super::parse_dashes("0,12,10,152"), Some([0.0, 12.0, 10.0, 152.0]));
        assert_eq!(super::parse_dashes("0,5"), Some([0.0; 4]));
        assert_eq!(super::parse_dashes("3"), Some([3.0, 3.0, 3.0, 3.0]));
        assert_eq!(s.way_at(&ds, path, Some(14)).unwrap().dashes, None);
        assert_eq!(s.label(&ds, road, None).unwrap().text, "Main");
        assert_eq!(s.label(&ds, bench, None).unwrap().text, "Banca");
        assert_eq!(s.icon(&ds, bench, None).map(|i| i.name).as_deref(), Some("maki-bench"));
        let stacked = Style::dark().stack(&[&s]);
        assert_eq!(stacked.icon(&ds, bench, None).map(|i| i.name).as_deref(), Some("maki-bench"));
        assert_eq!(zoom_of(1.0), 17);
    }

    #[test]
    fn built_in_styles_load() {
        assert!(Style::dark().rule_count() > 20);
        assert!(Style::light().palette.light);
    }

    #[test]
    fn addresses_with_their_unit_and_flats() {
        let mut b = mapache_core::testkit::Builder::new();
        let c: Vec<_> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001)].iter().map(|&(y, x)| b.point(y, x)).collect();
        let addresses: [(&[(&str, &str)], [&str; 2]); 6] = [
            (&[("addr:housenumber", "26")], ["26", "26"]),
            (&[("addr:housenumber", "26"), ("addr:unit", "A")], ["26 A", "26 A"]),
            (&[("addr:housenumber", "26"), ("addr:flats", "1-12")], ["26", "26 1-12"]),
            (&[("addr:housenumber", "26"), ("addr:unit", "A"), ("addr:flats", "1-12")], ["26 A", "26 A 1-12"]),
            (&[("addr:housenumber", "26"), ("addr:unit", "A"), ("addr:flats", "1-12"), ("name", "Villa")], ["Villa", "Villa"]),
            (&[("addr:unit", "A")], ["", ""]),
        ];
        let objects: Vec<_> = addresses
            .iter()
            .map(|(tags, said)| {
                let house = b.way(&[c[0], c[1], c[2], c[0]], &[tags, &[("building", "house")][..]].concat());
                (Prim::Way(house), Prim::Node(b.node(0.002, 0.002, tags)), said)
            })
            .collect();
        let ds = b.done();
        let mapache = Style::parse(include_str!("../../../styles/mapache/mapache.mapcss")).unwrap();
        for (name, style) in [("dark", Style::dark()), ("light", Style::light()), ("mapache", mapache)] {
            assert_eq!(style.skipped, 0, "{name}: {:?}", style.warnings);
            for &(house, point, said) in &objects {
                for (p, zoom) in [(house, 18), (house, 19), (point, 18), (point, 19)] {
                    let text = style.label(&ds, p, Some(zoom)).map(|l| l.text).unwrap_or_default();
                    assert_eq!(text, said[usize::from(zoom - 18)], "{name}, {p:?} at {zoom}");
                }
            }
            assert!(style.label(&ds, objects[0].0, Some(17)).is_none(), "{name}");
        }
    }

    #[test]
    fn building_parts_are_outlined_not_filled() {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let n: Vec<_> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001)].iter().enumerate().map(|(i, &(a, b))| ds.load_node(m(i as i64 + 1), Default::default(), LatLon::from_degrees(a, b))).collect();
        let t = ds.make_tags([("building", "yes")]);
        let building = Prim::Way(ds.load_way(m(10), t, vec![n[0], n[1], n[2], n[0]]));
        let t = ds.make_tags([("building:part", "yes"), ("min_height", "51")]);
        let part = Prim::Way(ds.load_way(m(11), t, vec![n[0], n[1], n[2], n[0]]));
        ds.finish_load();
        for s in [Style::dark(), Style::light()] {
            let (b, p) = (s.way(&ds, building).unwrap(), s.way(&ds, part).unwrap());
            assert!(b.fill.is_some());
            assert_eq!(p.fill, None);
            assert_eq!(p.layer, b.layer);
        }
        let s = Style::dark();
        assert_ne!(s.way(&ds, part).unwrap().color, s.way(&ds, building).unwrap().color);
    }
}

#[cfg(test)]
mod child_tests {
    use super::*;
    use mapache_core::{LatLon, Member, Meta};

    #[test]
    fn z_index_draw_layers() {
        assert_eq!([-1.0, 0.0, 5.0, 8.5, 9.0, 9.5, 10.0, 99.0].map(draw_layer), [0, 0, layer::PATH, layer::SECONDARY, layer::MAJOR, layer::CROSSING, layer::TOP, layer::TOP]);
        let mut ds = DataSet::new();
        let t = ds.make_tags([("highway", "footway"), ("footway", "crossing")]);
        let w = ds.load_way(Meta { id: 1, ..Default::default() }, t, vec![]);
        for s in [Style::dark(), Style::light()] {
            assert_eq!(s.way(&ds, mapache_core::Prim::Way(w)).unwrap().layer, layer::CROSSING);
        }
    }

    #[test]
    fn child_selectors() {
        let s = Style::parse("relation[type=route] >[role=platform] node { symbol-size: 9; }\nway[highway] > node:connection { symbol-size: 7; }\nnode!:connection { symbol-fill-color: #00f; }").unwrap();
        assert_eq!(s.skipped, 0);
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let t = ds.make_tags([("highway", "bus_stop")]);
        let stop = ds.load_node(m(1), t, LatLon::from_degrees(0.0, 0.0));
        let t = ds.make_tags([("crossing", "yes")]);
        let a = ds.load_node(m(2), t.clone(), LatLon::from_degrees(0.0, 0.001));
        let b = ds.load_node(m(3), t, LatLon::from_degrees(0.0, 0.002));
        let t = ds.make_tags([("highway", "residential")]);
        ds.load_way(m(10), t.clone(), vec![a, b]);
        ds.load_way(m(11), t, vec![b, a]);
        let role = ds.intern("platform");
        let t = ds.make_tags([("type", "route")]);
        ds.load_relation(m(20), t, vec![Member { prim: Prim::Node(stop), role }]);
        ds.finish_load();
        assert_eq!(s.node(&ds, Prim::Node(stop)).unwrap().size, 9.0);
        assert_eq!(s.node(&ds, Prim::Node(a)).unwrap().size, 7.0);
        assert_eq!(s.node(&ds, Prim::Node(stop)).unwrap().color, rgb(0x0000ff), "not a connection");
    }
}

#[cfg(test)]
mod subpart_tests {
    use super::*;
    use mapache_core::{LatLon, Meta};

    #[test]
    fn subparts_and_eval() {
        let s = Style::parse(
            r#"
            way[highway] { color: #fff; width: 2; z-index: 0; }
            way[bridge=yes]::bridge-casing { color: #000; width: eval(prop(width, default) + 4); z-index: -1; }
            way[highway]::arrows { color: #f00; width: 1; dashes: 2, 6; z-index: 1; }
            way[highway] { text: eval(cond(has_tag_key(ref), concat(tag(name), " (", tag(ref), ")"), tag(name))); }
            "#,
        )
        .unwrap();
        assert_eq!(s.skipped, 0);
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let a = ds.load_node(m(1), Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Default::default(), LatLon::from_degrees(0.0, 0.001));
        let t = ds.make_tags([("highway", "primary"), ("bridge", "yes"), ("name", "Main"), ("ref", "5")]);
        let w = Prim::Way(ds.load_way(m(10), t, vec![a, b]));
        ds.finish_load();
        let look = s.way(&ds, w).unwrap();
        assert_eq!(look.extra.len(), 2);
        let casing = look.extra.iter().find(|x| x.below).unwrap();
        assert_eq!((casing.color, casing.width), (rgb(0), 6.0), "the line's 2 + 4");
        let arrows = look.extra.iter().find(|x| !x.below).unwrap();
        assert_eq!(arrows.dashes, Some([2.0, 6.0, 2.0, 6.0]));
        assert_eq!(s.label(&ds, w, None).unwrap().text, "Main (5)");
    }

    #[test]
    fn own_properties_read_by_conditions() {
        let s = Style::parse(
            r#"
            way[highway][name] { crc: CRC32_checksum(tag(name))/429496.7296; }
            way[highway][name][prop(crc)<5000] { color: low#112233; }
            way[highway][name][prop(crc)>=5000] { color: high#445566; }
            way["maxspeed:conditional"]::layer { cond: get(split(" ", tag("maxspeed:conditional")), 0); width: 2; }
            way[prop(cond, layer)="30"]::layer { color: speed_30#ff0000; }
            "#,
        )
        .unwrap();
        assert_eq!(s.skipped, 0, "{:?}", s.warnings);
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let a = ds.load_node(m(1), Default::default(), LatLon::from_degrees(0.0, 0.0));
        let b = ds.load_node(m(2), Default::default(), LatLon::from_degrees(0.0, 0.001));
        let mut way = |id, name: &str| {
            let t = ds.make_tags([("highway", "residential"), ("name", name), ("maxspeed:conditional", "30 @ (22:00-06:00)")]);
            Prim::Way(ds.load_way(m(id), t, vec![a, b]))
        };
        let (w1, w2) = (way(10, "Main"), way(11, "Calle Mayor"));
        ds.finish_load();
        assert_eq!(s.way(&ds, w1).unwrap().color, rgb(0x112233));
        assert_eq!(s.way(&ds, w2).unwrap().color, rgb(0x445566));
        assert_eq!(s.way(&ds, w1).unwrap().extra.first().map(|x| x.color), Some(rgb(0xff0000)));
        let s = Style::parse("way { unread: 1; color: #fff; }").unwrap();
        assert!(s.rules[0].props.custom.is_empty());
    }
}

#[cfg(test)]
mod josm_more_tests {
    use super::*;
    use mapache_core::{LatLon, Member, Meta};

    fn data() -> (DataSet, NodeIdx, NodeIdx, NodeIdx, mapache_core::WayIdx) {
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let t = ds.make_tags([("fixme", "check"), ("amenity", "bench")]);
        let poi = ds.load_node(m(1), t, LatLon::from_degrees(0.0, 0.0));
        let a = ds.load_node(m(2), Default::default(), LatLon::from_degrees(0.0, 0.001));
        let b = ds.load_node(m(3), Default::default(), LatLon::from_degrees(0.0, 0.002));
        let t = ds.make_tags([("highway", "path"), ("name", "Camino")]);
        let w = ds.load_way(m(10), t, vec![a, b]);
        let role = ds.intern("stop");
        let t = ds.make_tags([("type", "route")]);
        ds.load_relation(m(20), t, vec![Member { prim: Prim::Node(a), role }, Member { prim: Prim::Node(b), role }]);
        ds.finish_load();
        (ds, poi, a, b, w)
    }
    use mapache_core::NodeIdx;

    #[test]
    fn settings_regex_keys_and_escapes() {
        let src = r#"
            setting::show_fixme { type: boolean; label: tr("Show fixme, please"); default: true; group: "checks"; }
            settings::checks { label: tr("Checks"); }
            setting::big { type: boolean; label: "Big"; default: false; }
            node[/(\'|\"|fix)me/][setting("show_fixme")] { symbol-fill-color: #f00; }
            /* a comment after it */
            node[!setting("big")] { symbol-size: 5; }
            node[setting("big")] { symbol-size: 20; }
        "#;
        let s = Style::parse(src).unwrap();
        assert_eq!(s.skipped, 0, "{:?}", s.warnings);
        assert_eq!(s.settings.len(), 2);
        assert_eq!(s.settings[0].label, "Show fixme, please");
        assert!(s.settings[0].default);
        assert_eq!(s.settings[0].group.as_deref(), Some("Checks"));
        let (ds, poi, ..) = data();
        let n = s.node(&ds, Prim::Node(poi)).unwrap();
        assert_eq!((n.color, n.size), (rgb(0xff0000), 5.0));
        let opts = [("show_fixme".to_string(), false), ("big".to_string(), true)].into_iter().collect();
        let s = s.with_settings(&opts);
        let n = s.node(&ds, Prim::Node(poi)).unwrap();
        assert_ne!(n.color, rgb(0xff0000));
        assert_eq!(n.size, 20.0);
    }

    #[test]
    fn index_links_symbols_and_texts() {
        let s = Style::parse(
            r#"
            relation[type=route] >[index=1] node { symbol-shape: circle; symbol-size: 9; symbol-stroke-color: #000; symbol-stroke-width: 2; }
            relation[type=route] >[index=-1] node { symbol-shape: triangle; symbol-stroke-width: 1; symbol-stroke-color: #fff; }
            way[highway=path] { color: #a52a2a; width: 2; dashes: 4,4; dashes-background-color: #fff; casing-width: 1; casing-color: #000; casing-dashes: 2,2; casing-opacity: 0.5; }
            way[highway] { text: name; font-weight: bold; text-offset-y: 4; text-position: line; text-opacity: 0.5; }
            node[amenity] { icon-image: "bench.png"; icon-width: 24; icon-opacity: 0.5; }
            "#,
        )
        .unwrap();
        assert_eq!(s.skipped, 0, "{:?}", s.warnings);
        let (ds, poi, a, b, w) = data();
        let first = s.node(&ds, Prim::Node(a)).unwrap();
        assert_eq!((first.shape, first.size, first.stroke), (1, 9.0, Some((rgb(0x000000), 2.0))));
        let last = s.node(&ds, Prim::Node(b)).unwrap();
        assert_eq!(last.shape, 3);
        assert_eq!(last.color, [0, 0, 0, 0], "an outline alone is hollow");
        let look = s.way(&ds, Prim::Way(w)).unwrap();
        assert_eq!(look.casing, Some(([0, 0, 0, 127], 1.0)));
        assert_eq!(look.casing_dashes, Some([2.0, 2.0, 2.0, 2.0]));
        assert_eq!(look.extra, vec![ExtraLine { color: rgb(0xffffff), width: 2.0, dashes: None, below: true, offset: 0.0 }]);
        let label = s.label(&ds, Prim::Way(w), None).unwrap();
        assert!(label.bold && label.position == "line");
        assert_eq!(label.offset, [0.0, -4.0]);
        assert!(label.color[3] < 200);
        let side = Style::parse("way { width: 2; right-casing-width: 4; right-casing-color: #0ff; right-casing-opacity: 0.5; left-casing-width: 2; repeat-image: \"tick.svg\"; repeat-image-spacing: 3; repeat-image-align: top; }").unwrap();
        let look = side.way(&ds, Prim::Way(w)).unwrap();
        assert_eq!(look.extra.iter().map(|x| (x.offset, x.width, x.color[3])).collect::<Vec<_>>(), [(2.0, 2.0, 255), (-3.0, 4.0, 127)]);
        let rep = side.repeat_image(&ds, Prim::Way(w), None).unwrap();
        assert_eq!((rep.image.as_str(), rep.spacing, rep.align.as_str()), ("tick.svg", 3.0, "top"));
        assert!(side.has_repeat_images());
        let icon = s.icon(&ds, Prim::Node(poi), None).unwrap();
        assert_eq!((icon.name.as_str(), icon.width, icon.opacity), ("bench.png", Some(24.0), 0.5));
    }
}

#[cfg(test)]
mod link_tests {
    use super::*;
    use mapache_core::{LatLon, Meta};

    #[test]
    fn parents_containment_and_crossings() {
        let s = Style::parse(
            r#"
            node[traffic_calming] < way[highway] { color: #f00; }
            node[!traffic_calming] <[index=-1] way[highway] { width: 7; }
            *[amenity=bench] ∈ area[leisure=park] { fill-color: #0f0; }
            area[leisure=park] ⊇ node[amenity] { symbol-size: 11; }
            area[leisure=park] ⊉ node[amenity] { symbol-size: 3; }
            area[building] ⧉ area[building] { color: #00f; }
            "#,
        )
        .unwrap();
        assert_eq!(s.skipped, 0, "{:?}", s.warnings);
        let mut ds = DataSet::new();
        let m = |id| Meta { id, ..Default::default() };
        let mut id = 0;
        let mut node = |ds: &mut DataSet, lat: f64, lon: f64, tags: &[(&str, &str)]| {
            id += 1;
            let t = ds.make_tags(tags.iter().copied());
            ds.load_node(m(id), t, LatLon::from_degrees(lat, lon))
        };
        let a = node(&mut ds, 0.0, 0.0, &[]);
        let bump = node(&mut ds, 0.0, 0.001, &[("traffic_calming", "bump")]);
        let c = node(&mut ds, 0.0, 0.002, &[]);
        let t = ds.make_tags([("highway", "residential")]);
        let street = ds.load_way(m(100), t, vec![a, bump, c]);
        let p: Vec<_> = [(0.01, 0.0), (0.01, 0.01), (0.02, 0.01), (0.02, 0.0)].iter().map(|&(la, lo)| node(&mut ds, la, lo, &[])).collect();
        let t = ds.make_tags([("leisure", "park")]);
        let park = ds.load_way(m(101), t, vec![p[0], p[1], p[2], p[3], p[0]]);
        let bench = node(&mut ds, 0.015, 0.005, &[("amenity", "bench")]);
        let outside = node(&mut ds, 0.05, 0.005, &[("amenity", "bench")]);
        let mut square = |ds: &mut DataSet, la: f64, lo: f64, wid: i64| {
            let q: Vec<_> = [(0.0, 0.0), (0.0, 0.001), (0.001, 0.001), (0.001, 0.0)].iter().map(|&(x, y)| node(ds, la + x, lo + y, &[])).collect();
            let t = ds.make_tags([("building", "yes")]);
            ds.load_way(m(wid), t, vec![q[0], q[1], q[2], q[3], q[0]])
        };
        let b1 = square(&mut ds, -0.01, 0.0, 200);
        let b2 = square(&mut ds, -0.0095, 0.0005, 201);
        let b3 = square(&mut ds, -0.02, 0.0, 202);
        ds.finish_load();
        let st = s.way(&ds, Prim::Way(street)).unwrap();
        assert_eq!(st.color, rgb(0xff0000), "a bump among its nodes");
        assert_eq!(st.width, 7.0, "its last node has no traffic_calming");
        assert_eq!(s.way(&ds, Prim::Way(park)).unwrap().fill.map(|f| [f[0], f[1], f[2]]), Some([0, 255, 0]));
        assert_eq!(s.node(&ds, Prim::Node(bench)).unwrap().size, 11.0);
        assert_eq!(s.node(&ds, Prim::Node(outside)).unwrap().size, 3.0);
        assert_eq!(s.way(&ds, Prim::Way(b1)).unwrap().color, rgb(0x0000ff));
        assert_eq!(s.way(&ds, Prim::Way(b2)).unwrap().color, rgb(0x0000ff));
        assert_ne!(s.way(&ds, Prim::Way(b3)).unwrap().color, rgb(0x0000ff));
        let more = Style::parse("area[building] { fill-color: #f00; fill-opacity: 1; fill-extent: 6; object-z-index: 2; fill-image: \"p.png\"; }").unwrap();
        let look = more.way(&ds, Prim::Way(b1)).unwrap();
        assert_eq!(look.fill, None);
        assert_eq!(look.order, 2.0);
        assert_eq!(look.extra[0], ExtraLine { color: rgb(0xff0000), width: 6.0, dashes: None, below: true, offset: 3.0 }, "counterclockwise: inside on the left");
        assert_eq!(more.fill_image(&ds, Prim::Way(b1), None), Some(("p.png".into(), 1.0)));
        let turn = Style::parse("area:clockwise { color: #111; } area:anticlockwise { color: #222; }").unwrap();
        assert_eq!(turn.way(&ds, Prim::Way(b1)).unwrap().color, rgb(0x222222));
    }

    #[test]
    fn descendants_bom_and_odd_text() {
        let s = Style::parse("\u{feff}meta { title: \"T\"; }\nway[incline=~/^[0-9]+[%°]$/] node { symbol-size: 4; }\nnode[name=\"Ñandú°\"] { symbol-size: 3; }").unwrap();
        assert_eq!((s.title.as_str(), s.skipped), ("T", 0));
        for junk in ["way[°=°]", "node[name=~/°/]°", "way|z°", "*::°", "area[⧉] ⧉ ⧉", "node!°"] {
            let _ = Style::parse(&format!("{junk} {{ color: red; }}"));
        }
    }
}
