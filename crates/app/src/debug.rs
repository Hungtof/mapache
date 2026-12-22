use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use eframe::egui;
use mapache_editor::ActionCall;

pub fn unattended() -> bool {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty());
    set("MAPACHE_SCREENSHOT")
}

pub fn window_at() -> Option<[f32; 2]> {
    let v = std::env::var("MAPACHE_WINDOW_AT").ok().filter(|v| !v.is_empty())?;
    let xy: Vec<f32> = v.split(',').filter_map(|n| n.trim().parse().ok()).collect();
    match xy[..] {
        [x, y] => Some([x, y]),
        _ => panic!("MAPACHE_WINDOW_AT is x,y"),
    }
}

#[cfg(target_os = "macos")]
pub fn menu_log() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("MAPACHE_DEBUG_MENU").is_some_and(|v| !v.is_empty()))
}

pub fn numbers<T: std::str::FromStr + Copy + Default, const N: usize>(s: &str) -> Option<[T; N]> {
    let mut out = [T::default(); N];
    let mut parts = s.split(',');
    for x in out.iter_mut() {
        *x = parts.next()?.trim().parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

pub struct Debug {
    pub screenshot: Option<PathBuf>,
    pub actions: Vec<ActionCall>,
    later: Vec<ActionCall>,
    setup_frame: u32,
    pub view: Option<(f64, f64, f64)>,
    pub hover_tool: Option<String>,
    pub change_hover: Option<String>,
    pub palette: Option<String>,
    pub radial: Option<egui::Pos2>,
    pub lane_pick: Option<(String, String, usize)>,
    pub members_pick: Option<Vec<usize>>,
    pub members_mode: bool,
    pub imagery: Option<usize>,
    pub imagery_added: bool,
    pub offsets_pending: bool,
    pub area: Option<[f64; 4]>,
    pub tab: Option<String>,
    pub shots: Vec<((f64, f64, f64), PathBuf)>,
    shot_at: usize,
    shot_frames: u32,
    shot_asked: bool,
    shot_saved: Arc<AtomicBool>,
    frame: u32,
    setup_done: bool,
    requested: bool,
}

impl Debug {
    pub fn from_env() -> Self {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        Debug {
            offsets_pending: false,
            screenshot: var("MAPACHE_SCREENSHOT").map(PathBuf::from),
            actions: var("MAPACHE_ACTIONS")
                .map(|s| serde_json::from_str(&s).expect("MAPACHE_ACTIONS must be a JSON list of actions"))
                .unwrap_or_default(),
            later: var("MAPACHE_ACTIONS_LATER")
                .map(|s| serde_json::from_str(&s).expect("MAPACHE_ACTIONS_LATER must be a JSON list of actions"))
                .unwrap_or_default(),
            setup_frame: 0,
            view: var("MAPACHE_VIEW").and_then(|s| numbers(&s)).map(|[a, b, c]| (a, b, c)),
            hover_tool: var("MAPACHE_HOVER_TOOL"),
            change_hover: var("MAPACHE_CHANGE_HOVER"),
            palette: var("MAPACHE_PALETTE"),
            radial: var("MAPACHE_RADIAL").and_then(|s| numbers(&s)).map(|[x, y]| egui::pos2(x, y)),
            members_mode: var("MAPACHE_MEMBERS_MODE").is_some(),
            members_pick: var("MAPACHE_MEMBERS_PICK").map(|s| s.split(',').filter_map(|x| x.trim().parse().ok()).collect()),
            lane_pick: var("MAPACHE_LANE_PICK").and_then(|s| {
                let v: Vec<&str> = s.split(':').collect();
                Some((v.first()?.to_string(), v.get(1)?.to_string(), v.get(2)?.parse().ok()?))
            }),
            imagery: var("MAPACHE_IMAGERY").and_then(|s| s.parse().ok()),
            imagery_added: false,
            area: var("MAPACHE_AREA").and_then(|s| numbers(&s)),
            tab: var("MAPACHE_TAB"),
            shots: var("MAPACHE_SHOTS")
                .and_then(|p| std::fs::read_to_string(p).ok())
                .map(|t| {
                    t.lines()
                        .filter_map(|l| {
                            let (v, out) = l.trim().split_once(' ')?;
                            let [a, b, c] = numbers(v)?;
                            Some(((a, b, c), PathBuf::from(out.trim())))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            shot_at: 0,
            shot_frames: 0,
            shot_asked: false,
            shot_saved: Arc::new(AtomicBool::new(false)),
            frame: 0,
            setup_done: false,
            requested: false,
        }
    }

    pub fn tick(&mut self, busy: bool) -> bool {
        self.frame += 1;
        if !self.setup_done && !busy && self.frame >= 3 {
            self.setup_done = true;
            self.setup_frame = self.frame;
            return true;
        }
        false
    }

    pub fn later(&mut self) -> Vec<ActionCall> {
        if self.setup_done && !self.later.is_empty() && self.frame >= self.setup_frame + 10 {
            return std::mem::take(&mut self.later);
        }
        Vec::new()
    }

    fn wait_frames(&self) -> u32 {
        if let Some(n) = std::env::var("MAPACHE_SHOT_FRAMES").ok().and_then(|v| v.parse().ok()) {
            return n;
        }
        if self.imagery.is_some() { 240 } else { 12 }
    }

    pub fn next_shot(&mut self, ctx: &egui::Context, busy: bool, map: egui::Rect) -> Option<(f64, f64, f64)> {
        if self.shots.is_empty() || !self.setup_done {
            return None;
        }
        ctx.request_repaint();
        if self.shot_asked {
            if !self.shot_saved.swap(false, Ordering::SeqCst) {
                return None;
            }
            self.shot_asked = false;
            self.shot_at += 1;
            self.shot_frames = 0;
        }
        if self.shot_at >= self.shots.len() {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return None;
        }
        self.shot_frames += 1;
        if self.shot_frames == 1 {
            return Some(self.shots[self.shot_at].0);
        }
        if busy || self.shot_frames < 6 {
            return None;
        }
        self.shot_asked = true;
        let path = self.shots[self.shot_at].1.clone();
        let saved = self.shot_saved.clone();
        let ppp = ctx.pixels_per_point();
        let (cx, cy) = (map.center().x * ppp, map.center().y * ppp);
        let side = (map.width().min(map.height()) * ppp).min(800.0);
        let cb = egui::ScreenshotCallback::new(move |img| {
            let [w, h] = img.size;
            let x0 = ((cx - side / 2.0).max(0.0) as usize).min(w.saturating_sub(1));
            let y0 = ((cy - side / 2.0).max(0.0) as usize).min(h.saturating_sub(1));
            let (cw, ch) = ((side as usize).min(w - x0), (side as usize).min(h - y0));
            let bytes: Vec<u8> = (y0..y0 + ch).flat_map(|y| crate::pictures::rgba(&img.pixels[y * w + x0..y * w + x0 + cw])).collect();
            if let Err(e) = crate::pictures::write_png(&path, cw as u32, ch as u32, &bytes) {
                eprintln!("{e}");
            }
            saved.store(true, Ordering::SeqCst);
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
        None
    }

    pub fn maybe_screenshot(&mut self, ctx: &egui::Context, busy: bool) {
        let Some(path) = self.screenshot.clone() else { return };
        ctx.request_repaint();
        if busy && std::env::var_os("MAPACHE_SHOT_WHEN_READY").is_some() {
            self.frame = 0;
            return;
        }
        if self.requested || self.frame < self.wait_frames() {
            return;
        }
        self.requested = true;
        let ctx2 = ctx.clone();
        if std::env::var_os("MAPACHE_TIMING").is_some() {
            eprintln!("  screenshot requested");
        }
        let cb = egui::ScreenshotCallback::new(move |img| {
            crate::pictures::write_screenshot(&path, &img).expect("screenshot written");
            eprintln!("screenshot saved to {}", path.display());
            ctx2.send_viewport_cmd(egui::ViewportCommand::Close);
            ctx2.request_repaint();
        });
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(cb));
    }
}

#[cfg(test)]
mod tests {
    use super::numbers;

    #[test]
    fn numbers_whole_or_none() {
        assert_eq!(numbers::<f64, 3>("1, 2.5,3"), Some([1.0, 2.5, 3.0]));
        assert_eq!(numbers::<f64, 3>("1,x,2,3"), None, "a bad one isn't skipped");
        assert_eq!(numbers::<f64, 3>("1,2"), None);
        assert_eq!(numbers::<f64, 2>("1,2,3"), None);
    }
}
