use std::collections::HashMap;
use std::sync::OnceLock;

const TABLE: &str = include_str!("../assets/fonts/lucide-codepoints.txt");

fn table() -> &'static HashMap<&'static str, char> {
    static T: OnceLock<HashMap<&'static str, char>> = OnceLock::new();
    T.get_or_init(|| {
        TABLE
            .lines()
            .filter(|l| !l.starts_with('#'))
            .filter_map(|l| {
                let (name, hex) = l.split_once(' ')?;
                Some((name, char::from_u32(u32::from_str_radix(hex.trim(), 16).ok()?)?))
            })
            .collect()
    })
}

pub fn icon(name: &str) -> String {
    table().get(name).map(|c| c.to_string()).unwrap_or_default()
}

pub fn with(name: &str, label: &str) -> String {
    let i = icon(name);
    if i.is_empty() {
        label.to_string()
    } else {
        format!("{i}  {label}")
    }
}

pub fn shortcut(s: &str) -> String {
    if cfg!(target_os = "macos") {
        mac_shortcut(s)
    } else {
        s.split('+').map(|p| if p == "Cmd" || p == "Control" { "Ctrl" } else { key_symbol(p) }).collect::<Vec<_>>().join("+")
    }
}

fn mac_shortcut(s: &str) -> String {
    let rank = |p: &str| match p {
        "Control" => Some(0),
        "Alt" => Some(1),
        "Shift" => Some(2),
        "Cmd" | "Ctrl" => Some(3),
        _ => None,
    };
    let mut mods: Vec<&str> = s.split('+').filter(|p| rank(p).is_some()).collect();
    mods.sort_by_key(|p| rank(p));
    mods.dedup_by_key(|p| rank(p));
    let keys = s.split('+').filter(|p| rank(p).is_none()).map(|p| match p {
        "Delete" | "Backspace" => "⌫",
        "Escape" => "Esc",
        "Home" => "↖",
        other => key_symbol(other),
    });
    mods.iter()
        .map(|p| match *p {
            "Control" => "⌃",
            "Alt" => "⌥",
            "Shift" => "⇧",
            _ => "⌘",
        })
        .chain(keys)
        .collect()
}

fn key_symbol(name: &str) -> &str {
    eframe::egui::Key::from_name(name).map(|k| k.symbol_or_name()).unwrap_or(name)
}

pub fn app_icon() -> (Vec<u8>, u32, u32) {
    cut_logo(512)
}

pub fn logo(side: u32) -> eframe::egui::ColorImage {
    let (px, w, h) = cut_logo(side);
    eframe::egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &px)
}

fn cut_logo(side: u32) -> (Vec<u8>, u32, u32) {
    let img = image::load_from_memory(include_bytes!("../assets/icon/Mapache.icon/Assets/mapache.png")).expect("bundled icon").to_rgba8();
    let img = image::imageops::resize(&img, side, side, image::imageops::FilterType::Lanczos3);
    let (w, h) = img.dimensions();
    let mut px = img.into_raw();
    let half = w as f32 / 2.0;
    let radius = w as f32 * 0.224;
    for y in 0..h {
        for x in 0..w {
            let qx = (x as f32 + 0.5 - half).abs() - (half - radius);
            let qy = (y as f32 + 0.5 - half).abs() - (half - radius);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let a = (0.5 - d).clamp(0.0, 1.0);
            let i = ((y * w + x) * 4 + 3) as usize;
            px[i] = (px[i] as f32 * a) as u8;
        }
    }
    (px, w, h)
}

pub fn window_icon() -> eframe::egui::IconData {
    use eframe::egui::IconData;
    let (rgba, width, height) = app_icon();
    if !cfg!(target_os = "macos") {
        return IconData { rgba, width, height };
    }
    let in_bundle = std::env::current_exe().is_ok_and(|p| p.to_string_lossy().contains(".app/Contents/MacOS/"));
    if in_bundle {
        return IconData::default();
    }
    let badge = image::RgbaImage::from_raw(width, height, rgba).expect("icon size");
    let side = width * 824 / 1024;
    let badge = image::imageops::resize(&badge, side, side, image::imageops::FilterType::Lanczos3);
    let mut canvas = image::RgbaImage::new(width, height);
    let offset = ((width - side) / 2) as i64;
    image::imageops::overlay(&mut canvas, &badge, offset, offset);
    IconData { rgba: canvas.into_raw(), width, height }
}

pub fn prim(ds: &mapache_core::DataSet, p: mapache_core::Prim) -> &'static str {
    match p {
        mapache_core::Prim::Node(_) => "map-pin",
        mapache_core::Prim::Way(_) => "spline",
        mapache_core::Prim::Relation(_) if !ds.meta(p).is_incomplete() => relation(ds, p),
        mapache_core::Prim::Relation(_) => "network",
    }
}

pub fn relation(ds: &mapache_core::DataSet, p: mapache_core::Prim) -> &'static str {
    let t = |k| ds.tag(p, k);
    let route = |m: Option<&str>| match m {
        Some("bus" | "minibus" | "trolleybus" | "coach" | "share_taxi") => Some("bus"),
        Some("tram") => Some("tram-front"),
        Some("train" | "light_rail" | "subway" | "monorail" | "funicular") => Some("train-front"),
        Some("ferry") => Some("ship"),
        Some("aerialway") => Some("cable-car"),
        Some("bicycle" | "mtb") => Some("bike"),
        Some("hiking" | "foot" | "walking" | "running" | "fitness_trail") => Some("footprints"),
        Some("road") => Some("road"),
        Some("railway" | "tracks") => Some("train-track"),
        Some("power") => Some("zap"),
        Some("pipeline") => Some("droplet"),
        Some("canoe" | "boat") => Some("sailboat"),
        Some("piste" | "ski") => Some("mountain-snow"),
        Some("detour") => Some("split"),
        _ => None,
    };
    let boundary = || match t("boundary") {
        Some("political") => "flag",
        Some("postal_code") => "mail",
        Some("protected_area" | "national_park") => "shield-check",
        Some("maritime") => "anchor",
        Some("administrative") => "landmark",
        _ => "map",
    };
    let area = || {
        if t("building").is_some() {
            "building-2"
        } else if matches!(t("natural"), Some("water" | "bay" | "wetland")) || t("water").is_some() || matches!(t("landuse"), Some("reservoir" | "basin")) || t("waterway").is_some() {
            "waves"
        } else if matches!(t("natural"), Some("wood")) || matches!(t("landuse"), Some("forest")) {
            "trees"
        } else if matches!(t("leisure"), Some("park" | "garden" | "nature_reserve")) {
            "tree-deciduous"
        } else if t("boundary").is_some() {
            boundary()
        } else if t("landuse").is_some() {
            "land-plot"
        } else if t("natural").is_some() {
            "mountain"
        } else if t("place").is_some() {
            "map-pinned"
        } else {
            "shapes"
        }
    };
    if matches!(t("public_transport"), Some("stop_area" | "stop_area_group")) {
        return "signpost";
    }
    match t("type") {
        Some("route" | "superroute") => route(t("route")).unwrap_or("route"),
        Some("route_master") => route(t("route_master")).unwrap_or("folder-tree"),
        Some("multipolygon") => area(),
        Some("boundary") => boundary(),
        Some(r) if r == "restriction" || r.starts_with("restriction:") => "ban",
        Some("site") => "map-pinned",
        Some("associatedStreet" | "street") => "milestone",
        Some("waterway") => "waves",
        Some("enforcement") => "camera",
        Some("building") => "building-2",
        Some("destination_sign") => "signpost-big",
        Some("connectivity") => "merge",
        Some("network") => "share-2",
        Some("collection") => "layers",
        _ => "network",
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn mac_shortcuts_in_apples_order() {
        use super::mac_shortcut;
        assert_eq!(mac_shortcut("Cmd+Shift+U"), "⇧⌘U");
        assert_eq!(mac_shortcut("Cmd+Alt+V"), "⌥⌘V");
        assert_eq!(mac_shortcut("Cmd+Shift+Alt+B"), "⌥⇧⌘B");
        assert_eq!(mac_shortcut("Shift+Y"), "⇧Y");
        assert_eq!(mac_shortcut("Cmd+K"), "⌘K");
        assert_eq!(mac_shortcut("Backspace"), "⌫");
        assert_eq!(mac_shortcut("Ctrl+Z"), "⌘Z");
    }

    #[test]
    fn logo_at_any_size() {
        let img = super::logo(64);
        assert_eq!(img.size, [64, 64]);
        let alpha = |x: usize, y: usize| img.pixels[y * 64 + x].a();
        assert_eq!(alpha(1, 1), 0);
        assert_eq!(alpha(32, 32), 255);
        assert_eq!(alpha(32, 1), 255);
    }

    #[test]
    fn app_icon_is_masked() {
        let (px, w, h) = super::app_icon();
        assert_eq!((w, h), (512, 512));
        assert_eq!(px[((8 * w + 8) * 4 + 3) as usize], 0, "rounded corner is transparent");
        assert_eq!(px[3], 0, "corner is transparent");
        let mid = ((256 * w + 256) * 4 + 3) as usize;
        assert_eq!(px[mid], 255, "center is opaque");
        if let Ok(path) = std::env::var("MAPACHE_ICON_OUT") {
            crate::pictures::write_png(std::path::Path::new(&path), w, h, &px).unwrap();
        }
    }

    #[test]
    fn all_referenced_icons_exist_in_font() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
        let mut files = Vec::new();
        collect_rs(&root.join("crates"), &mut files);
        files.sort();
        let mut checked = 0usize;
        let mut missing = Vec::new();
        for path in &files {
            let src = std::fs::read_to_string(path).unwrap();
            let rel = path.strip_prefix(&root).unwrap().display().to_string();
            for (line, name) in extract_icon_names(&src) {
                checked += 1;
                if !super::table().contains_key(name.as_str()) {
                    missing.push(format!("{rel}:{line}: unknown icon \"{name}\""));
                }
            }
        }
        assert!(checked > 100, "expected to validate > 100 icon sites, got {checked}");
        assert!(missing.is_empty(), "unknown Lucide icons ({}):\n{}", missing.len(), missing.join("\n"));
    }

    fn collect_rs(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect_rs(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    fn extract_icon_names(src: &str) -> Vec<(usize, String)> {
        let code = src.split("#[cfg(test)]").next().unwrap_or(src);
        let bytes = code.as_bytes();
        let len = bytes.len();
        let mut out = Vec::new();
        let mut i = 0;
        let mut line = 1usize;

        let calls: &[(&str, usize)] = &[
            ("icons::icon(", 0),
            ("icons::with(", 0),
            ("theme::icon_button(", 1),
            ("theme::icon_button_if(", 2),
            ("theme::row_icon_button_if(", 2),
            ("theme::dialog_title(", 1),
            ("theme::confirm(", 2),
            ("Row::new(", 0),
        ];

        while i < len {
            if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                while i < len && bytes[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                i += 2;
                let mut depth = 1usize;
                while i + 1 < len && depth > 0 {
                    if bytes[i] == b'\n' {
                        line += 1;
                    }
                    if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                        depth += 1;
                        i += 2;
                    } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                        depth -= 1;
                        i += 2;
                    } else {
                        i += 1;
                    }
                }
                continue;
            }
            if bytes[i] == b'"' {
                i = skip_string(bytes, i, &mut line);
                continue;
            }
            if bytes[i] == b'\n' {
                line += 1;
                i += 1;
                continue;
            }
            if bytes[i..].starts_with(b"icon:") && (i == 0 || !is_ident(bytes[i - 1])) {
                let mut j = i + 5;
                while j < len && bytes[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < len && bytes[j] == b'"'
                    && let Some((name, _)) = read_string(bytes, j)
                    && !name.is_empty()
                {
                    out.push((line, name));
                }
                i += 5;
                continue;
            }
            let mut matched = false;
            for &(pat, arg_idx) in calls {
                if bytes[i..].starts_with(pat.as_bytes()) && (i == 0 || !is_ident(bytes[i - 1])) {
                    if let Some(name) = read_arg_string(bytes, i + pat.len(), arg_idx)
                        && !name.is_empty()
                    {
                        out.push((line, name));
                    }
                    i += pat.len();
                    matched = true;
                    break;
                }
            }
            if !matched {
                i += 1;
            }
        }
        out
    }

    fn is_ident(b: u8) -> bool {
        b.is_ascii_alphanumeric() || b == b'_'
    }

    fn skip_string(bytes: &[u8], start: usize, line: &mut usize) -> usize {
        let mut i = start + 1;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                i += 2;
                continue;
            }
            if bytes[i] == b'\n' {
                *line += 1;
            }
            if bytes[i] == b'"' {
                return i + 1;
            }
            i += 1;
        }
        bytes.len()
    }

    fn read_string(bytes: &[u8], start: usize) -> Option<(String, usize)> {
        if bytes.get(start) != Some(&b'"') {
            return None;
        }
        let mut s = String::new();
        let mut i = start + 1;
        while i < bytes.len() {
            if bytes[i] == b'\\' {
                return None;
            }
            if bytes[i] == b'"' {
                return Some((s, i + 1));
            }
            s.push(bytes[i] as char);
            i += 1;
        }
        None
    }

    fn read_arg_string(bytes: &[u8], mut i: usize, arg_idx: usize) -> Option<String> {
        let mut depth = 0usize;
        let mut cur = 0usize;
        while i < bytes.len() {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if cur == arg_idx && depth == 0 {
                return read_string(bytes, i).map(|(s, _)| s);
            }
            let b = bytes[i];
            if b == b'"' {
                let mut dummy = 0;
                i = skip_string(bytes, i, &mut dummy);
                continue;
            }
            match b {
                b'(' | b'[' | b'{' => depth += 1,
                b')' | b']' | b'}' => {
                    if depth == 0 {
                        return None;
                    }
                    depth -= 1;
                }
                b',' if depth == 0 => cur += 1,
                _ => {}
            }
            i += 1;
        }
        None
    }
}

#[cfg(test)]
mod relation_tests {
    use mapache_core::{DataSet, Meta, Prim};

    #[test]
    fn relation_icons_by_kind() {
        let mut ds = DataSet::new();
        let mut rel = |tags: &[(&str, &str)]| {
            let t = ds.make_tags(tags.iter().copied());
            let id = ds.relation_indices().count() as i64 + 1;
            Prim::Relation(ds.load_relation(Meta { id, ..Default::default() }, t, Vec::new()))
        };
        let cases = [
            (rel(&[("type", "route"), ("route", "trolleybus")]), "bus"),
            (rel(&[("type", "route_master"), ("route_master", "subway")]), "train-front"),
            (rel(&[("type", "route"), ("route", "hiking")]), "footprints"),
            (rel(&[("type", "route"), ("route", "bicycle")]), "bike"),
            (rel(&[("type", "superroute"), ("route", "hiking")]), "footprints"),
            (rel(&[("type", "superroute")]), "route"),
            (rel(&[("type", "route"), ("route", "road")]), "road"),
            (rel(&[("type", "multipolygon"), ("building", "yes")]), "building-2"),
            (rel(&[("type", "multipolygon"), ("natural", "water")]), "waves"),
            (rel(&[("type", "multipolygon"), ("landuse", "forest")]), "trees"),
            (rel(&[("type", "multipolygon"), ("landuse", "residential")]), "land-plot"),
            (rel(&[("type", "boundary"), ("boundary", "administrative")]), "landmark"),
            (rel(&[("type", "boundary"), ("boundary", "postal_code")]), "mail"),
            (rel(&[("type", "restriction"), ("restriction", "no_left_turn")]), "ban"),
            (rel(&[("type", "public_transport"), ("public_transport", "stop_area")]), "signpost"),
            (rel(&[("type", "associatedStreet")]), "milestone"),
            (rel(&[("type", "something")]), "network"),
        ];
        for (p, icon) in cases {
            assert_eq!(super::relation(&ds, p), icon, "{:?}", ds.tag(p, "type"));
            assert!(!super::icon(icon).is_empty(), "{icon} is in the icon font");
        }
    }
}
