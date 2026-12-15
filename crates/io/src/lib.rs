pub mod atomic;

pub fn config_dir() -> Option<std::path::PathBuf> {
    use std::path::PathBuf;
    if let Some(d) = std::env::var_os("MAPACHE_CONFIG_DIR") {
        return Some(PathBuf::from(d));
    }
    if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/Mapache"))
    } else if cfg!(windows) {
        std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Mapache"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .map(|c| c.join("mapache"))
    }
}
pub mod api;
pub mod changesets;
pub mod cover;
pub mod styles;
pub mod taginfo;
pub mod traces;
pub mod wiki;
pub mod wikidata;
pub mod wiki_items;
pub mod wiki_pack;
pub mod conflicts;
pub mod exif;
pub mod geojson;
pub mod geocode;
pub mod history;
pub mod http;
pub mod notes;
pub mod offsets;
pub mod osm_auth;
pub mod osm_xml;
pub mod osmchange;
pub mod overpass;
pub mod pbf;
pub mod progress;
pub mod proj;
pub mod session;
pub mod upload;
pub mod upload_limit;
pub mod url;
pub mod vector;

use std::path::Path;

use mapache_core::DataSet;
pub use osm_xml::{write_file, ReadStats};

pub use progress::{Phase, Progress};

pub fn read_file(path: &Path) -> Result<(DataSet, ReadStats), String> {
    read_file_with(path, &Progress::new(0))
}

pub fn read_file_with(path: &Path, progress: &std::sync::Arc<Progress>) -> Result<(DataSet, ReadStats), String> {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let r = if name.ends_with(".pbf") {
        pbf::read_file_with(path, progress)
    } else if name.ends_with(".osc") {
        std::fs::read_to_string(path)
            .map_err(|e| format!("{}: {e}", path.display()))
            .and_then(|s| osmchange::read_as_edits(&s))
            .map(|ds| {
                let (nodes, ways, relations) = ds.live_counts();
                (ds, ReadStats { nodes, ways, relations, ..Default::default() })
            })
    } else {
        osm_xml::read_file_with(path, progress)
    };
    progress.set_phase(Phase::Done);
    r
}

pub fn is_osm_xml(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("osm"))
}

pub fn base_name(name: &str) -> &str {
    let mut n = name;
    for ext in [".pbf", ".bz2", ".osm"] {
        n = url::strip_suffix_ci(n, ext).filter(|s| !s.is_empty()).unwrap_or(n);
    }
    n
}

pub(crate) fn read_capped(r: impl std::io::Read, limit: u64, what: &str) -> Result<String, String> {
    use std::io::Read;
    let mut v = Vec::new();
    r.take(limit + 1).read_to_end(&mut v).map_err(|e| format!("{what}: {e}"))?;
    if v.len() as u64 > limit {
        return Err(format!("{what} is too large (more than {} MB)", limit >> 20));
    }
    String::from_utf8(v).map_err(|e| format!("{what}: {e}"))
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn names_of_data_files() {
        assert!(super::is_osm_xml(Path::new("a/Data.OSM")) && super::is_osm_xml(Path::new("x.osm")));
        assert!(!super::is_osm_xml(Path::new("x.osm.pbf")) && !super::is_osm_xml(Path::new("x.OSM.BZ2")) && !super::is_osm_xml(Path::new("osm")));
        assert_eq!(super::base_name("x.osm.pbf"), "x");
        assert_eq!(super::base_name("X.OSM.BZ2"), "X");
        assert_eq!(super::base_name("Madrid.osm"), "Madrid");
        assert_eq!(super::base_name("Download 3"), "Download 3");
        assert_eq!(super::base_name("aéx"), "aéx", "no cut inside a letter");
        assert_eq!(super::base_name(".osm"), ".osm");
    }

    #[test]
    fn capped_reads() {
        assert_eq!(super::read_capped(&b"12345"[..], 5, "x").unwrap(), "12345");
        assert!(super::read_capped(&b"123456"[..], 5, "x").unwrap_err().starts_with("x is too large"));
    }
}
