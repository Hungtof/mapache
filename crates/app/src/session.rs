use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Default)]
pub struct SessionFile {
    pub version: u32,
    pub view: (f64, f64, f64),
    #[serde(default)]
    pub active: Option<usize>,
    #[serde(default)]
    pub layers: Vec<DataEntry>,
    #[serde(default)]
    pub references: Vec<ReferenceEntry>,
    #[serde(default)]
    pub imagery: Vec<ImageryEntry>,
    #[serde(default)]
    pub photos: Vec<String>,
    #[serde(default)]
    pub notes: bool,
    #[serde(default)]
    pub windows: Windows,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Windows {
    #[serde(default)]
    pub left: Option<bool>,
    #[serde(default)]
    pub right: Option<bool>,
    #[serde(default)]
    pub left_tab: Option<String>,
    #[serde(default)]
    pub view3d: Option<View3dState>,
    #[serde(default)]
    pub changesets: bool,
    #[serde(default)]
    pub review: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct View3dState {
    pub center: (f64, f64),
    pub yaw: f32,
    pub pitch: f32,
    pub dist: f32,
    pub target: [f32; 3],
    #[serde(default)]
    pub lift: Option<f32>,
    pub mode: String,
    #[serde(default)]
    pub below: bool,
    #[serde(default)]
    pub layers: std::collections::BTreeMap<String, bool>,
    #[serde(default)]
    pub follow: bool,
    #[serde(default)]
    pub guessed: bool,
    #[serde(default)]
    pub walk: bool,
    #[serde(default)]
    pub look: f32,
    #[serde(default)]
    pub imagery: bool,
    #[serde(default)]
    pub terrain: bool,
    #[serde(default)]
    pub terrain_source: String,
    #[serde(default)]
    pub no_select: bool,
}

#[derive(Serialize, Deserialize)]
pub struct DataEntry {
    pub name: String,
    pub path: Option<PathBuf>,
    pub visible: bool,
    pub unsaved: bool,
    #[serde(default)]
    pub before: crate::autosave::Before,
}

#[derive(Serialize, Deserialize)]
pub struct ReferenceEntry {
    pub name: String,
    pub path: PathBuf,
    pub visible: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
}

#[derive(Serialize, Deserialize)]
pub struct ImageryEntry {
    pub source: crate::imagery::SourceEntry,
    pub name: String,
    pub visible: bool,
    pub opacity: f32,
    pub offset: [f64; 2],
}

pub const VERSION: u32 = 1;

pub fn save_path(session: &std::path::Path, path: &std::path::Path) -> Option<PathBuf> {
    if !mapache_io::is_osm_xml(path) {
        return Some(path.to_path_buf());
    }
    let dir = session.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(std::path::Path::new("."));
    let dir = dir.canonicalize().ok()?;
    let path = dir.join(path);
    let folder = path.parent()?.canonicalize().ok()?;
    let name = path.file_name()?;
    folder.starts_with(&dir).then(|| folder.join(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions_only_save_into_their_own_folder() {
        let root = std::env::temp_dir().join(format!("mapache-session-{}", std::process::id()));
        let dir = root.join("work");
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        let dir = dir.canonicalize().unwrap();
        let session = dir.join("s.mapache");
        assert_eq!(save_path(&session, &dir.join("a.osm")), Some(dir.join("a.osm")));
        assert_eq!(save_path(&session, &dir.join("sub/b.osm")), Some(dir.join("sub/b.osm")));
        assert_eq!(save_path(&session, std::path::Path::new("a.osm")), Some(dir.join("a.osm")));
        assert_eq!(save_path(&session, &dir.join("../x.osm")), None);
        assert_eq!(save_path(&session, &dir.join("sub/../../x.osm")), None);
        assert_eq!(save_path(&session, std::path::Path::new("/etc/x.osm")), None);
        assert_eq!(save_path(&session, &dir.join("gone/c.osm")), None);
        assert_eq!(save_path(&session, std::path::Path::new("/data/spain.osm.pbf")), Some(PathBuf::from("/data/spain.osm.pbf")));
        let _ = std::fs::remove_dir_all(&root);
    }
}
