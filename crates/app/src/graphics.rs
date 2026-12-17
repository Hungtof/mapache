use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use egui_wgpu::wgpu;

const PROBE: &str = "--probe-graphics";

fn candidates() -> &'static [&'static str] {
    if cfg!(windows) {
        &["dx12", "gl", "vulkan"]
    } else if cfg!(target_os = "linux") {
        &["vulkan", "gl"]
    } else {
        &[]
    }
}

fn name(api: &str) -> &str {
    match api {
        "dx12" => "DirectX 12",
        "gl" => "OpenGL",
        "vulkan" => "Vulkan",
        "metal" => "Metal",
        other => other,
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
struct State {
    api: String,
    starting: Option<u32>,
    version: String,
    failed: Vec<String>,
}

impl State {
    fn parse(text: &str) -> State {
        let mut s = State::default();
        for line in text.lines() {
            let (key, value) = line.split_once(' ').unwrap_or((line, ""));
            let value = value.trim();
            match key {
                "api" => s.api = value.to_string(),
                "starting" => s.starting = value.parse().ok(),
                "version" => s.version = value.to_string(),
                "failed" => s.failed = value.split(',').filter(|a| !a.is_empty()).map(str::to_string).collect(),
                _ => {}
            }
        }
        s
    }

    fn text(&self) -> String {
        let mut out = format!("api {}\nversion {}\n", self.api, self.version);
        if let Some(pid) = self.starting {
            out.push_str(&format!("starting {pid}\n"));
        }
        if !self.failed.is_empty() {
            out.push_str(&format!("failed {}\n", self.failed.join(",")));
        }
        out
    }
}

static CHOSEN: Mutex<Option<(PathBuf, State)>> = Mutex::new(None);

fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    mapache_io::config_dir().map(|d| d.join("graphics"))
}

pub fn probe_arg() -> Option<String> {
    let mut args = std::env::args().skip(1);
    (args.next().as_deref() == Some(PROBE)).then(|| args.next().unwrap_or_default())
}

pub fn probe_main(api: &str) -> ! {
    let backends = wgpu::Backends::from_comma_list(api);
    if backends.is_empty() {
        std::process::exit(4);
    }
    #[cfg(target_os = "linux")]
    let display = winit::event_loop::EventLoop::new().ok();
    #[cfg(target_os = "linux")]
    let mut setup = match &display {
        Some(l) => egui_wgpu::WgpuSetupCreateNew::from_display_handle(l.owned_display_handle()),
        None => egui_wgpu::WgpuSetupCreateNew::without_display_handle(),
    };
    #[cfg(not(target_os = "linux"))]
    let mut setup = egui_wgpu::WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends = backends;
    let (power_preference, device_descriptor) = (setup.power_preference, setup.device_descriptor.clone());
    let instance = pollster::block_on(egui_wgpu::WgpuSetup::from(setup).new_instance());
    let options = wgpu::RequestAdapterOptions { power_preference, force_fallback_adapter: false, compatible_surface: None, apply_limit_buckets: false };
    let Ok(adapter) = pollster::block_on(instance.request_adapter(&options)) else {
        std::process::exit(2)
    };
    let device = pollster::block_on(adapter.request_device(&device_descriptor(&adapter)));
    std::process::exit(if device.is_ok() { 0 } else { 3 })
}

fn probe(api: &str) -> Result<(), String> {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(exe);
    cmd.args([PROBE, api]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return if status.success() { Ok(()) } else { Err(ended(status)) },
            Ok(None) if Instant::now() < until => std::thread::sleep(Duration::from_millis(20)),
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err("no answer in 20 s".into());
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn ended(status: std::process::ExitStatus) -> String {
    match status.code() {
        Some(2) => "no graphics card".into(),
        Some(3) => "the graphics card couldn't be opened".into(),
        Some(c) if cfg!(windows) => format!("it crashed (exit code {:#x})", c as u32),
        Some(c) => format!("exit code {c}"),
        None => format!("it crashed ({status})"),
    }
}

pub fn choose(version: &str) -> Option<wgpu::Backends> {
    if candidates().is_empty() || wgpu::Backends::from_env().is_some() {
        return None;
    }
    let path = path()?;
    let before = std::fs::read_to_string(&path).ok().map(|t| State::parse(&t));
    let (api, state) = decide(before, version, std::process::id(), candidates(), crate::autosave::alive, probe, crate::log::write);
    if let Some(state) = state {
        write(&path, &state);
        *CHOSEN.lock().unwrap_or_else(|e| e.into_inner()) = Some((path, state));
    }
    api.map(|a| wgpu::Backends::from_comma_list(&a))
}

fn decide(
    before: Option<State>,
    version: &str,
    pid: u32,
    candidates: &[&str],
    alive: impl Fn(u32) -> bool,
    mut probe: impl FnMut(&str) -> Result<(), String>,
    mut log: impl FnMut(&str),
) -> (Option<String>, Option<State>) {
    let mut state = before.unwrap_or_default();
    let usable = |api: &str, failed: &[String]| candidates.contains(&api) && !failed.iter().any(|f| f == api);
    if let Some(other) = state.starting {
        if other != pid && alive(other) && usable(&state.api, &state.failed) {
            return (Some(state.api.clone()), None);
        }
        if !state.api.is_empty() {
            log(&format!("Graphics: Mapache ended before it drew with {} last time, so it won't use it again", name(&state.api)));
            if !state.failed.contains(&state.api) {
                state.failed.push(state.api.clone());
            }
        }
        state.api.clear();
    }
    let chosen = if state.version == version && usable(&state.api, &state.failed) {
        Some(state.api.clone())
    } else {
        let mut found = None;
        for api in candidates.iter().filter(|a| usable(a, &state.failed)) {
            match probe(api) {
                Ok(()) => {
                    log(&format!("Graphics: {} works", name(api)));
                    found = Some(api.to_string());
                    break;
                }
                Err(e) => log(&format!("Graphics: {} failed its test ({e})", name(api))),
            }
        }
        if found.is_none() {
            log("Graphics: no graphics interface passed its test, so wgpu picks one");
        }
        found
    };
    state.api = chosen.clone().unwrap_or_default();
    state.version = version.to_string();
    state.starting = chosen.as_ref().map(|_| pid);
    (chosen, Some(state))
}

static FRAMES: AtomicU32 = AtomicU32::new(0);

pub fn frame_drawn() {
    if FRAMES.fetch_add(1, Ordering::Relaxed) == 3 {
        works();
    }
}

pub fn works() {
    if let Some((path, mut state)) = CHOSEN.lock().unwrap_or_else(|e| e.into_inner()).take() {
        state.starting = None;
        write(&path, &state);
    }
}

fn write(path: &Path, state: &State) {
    let _ = std::fs::write(path, state.text());
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: &[&str] = &["dx12", "gl", "vulkan"];

    fn run(before: Option<State>, version: &str, alive: bool, passing: &[&str]) -> (Option<String>, Option<State>, Vec<String>) {
        let mut tried = Vec::new();
        let (api, state) = decide(
            before,
            version,
            10,
            ALL,
            |_| alive,
            |a| {
                tried.push(a.to_string());
                if passing.contains(&a) { Ok(()) } else { Err("it crashed".into()) }
            },
            |_| {},
        );
        (api, state, tried)
    }

    fn state(api: &str, starting: Option<u32>, version: &str, failed: &[&str]) -> State {
        State { api: api.into(), starting, version: version.into(), failed: failed.iter().map(|f| f.to_string()).collect() }
    }

    #[test]
    fn first_start_tries_in_order_and_takes_the_first_that_works() {
        let (api, s, tried) = run(None, "1", false, &["gl", "vulkan"]);
        assert_eq!(api.as_deref(), Some("gl"));
        assert_eq!(tried, ["dx12", "gl"]);
        assert_eq!(s, Some(state("gl", Some(10), "1", &[])));
    }

    #[test]
    fn a_working_choice_is_kept_without_trying() {
        let (api, s, tried) = run(Some(state("dx12", None, "1", &[])), "1", false, &[]);
        assert_eq!(api.as_deref(), Some("dx12"));
        assert!(tried.is_empty());
        assert_eq!(s, Some(state("dx12", Some(10), "1", &[])));
    }

    #[test]
    fn a_start_that_never_drew_leaves_its_api_out() {
        let (api, s, tried) = run(Some(state("dx12", Some(7), "1", &[])), "1", false, ALL);
        assert_eq!(api.as_deref(), Some("gl"));
        assert_eq!(tried, ["gl"]);
        assert_eq!(s, Some(state("gl", Some(10), "1", &["dx12"])));
        let (api, _, tried) = run(Some(state("gl", None, "1", &["dx12"])), "2", false, ALL);
        assert_eq!((api.as_deref(), tried), (Some("gl"), vec!["gl".to_string()]));
    }

    #[test]
    fn another_mapache_starting_is_left_alone() {
        let before = state("dx12", Some(7), "1", &[]);
        let (api, s, tried) = run(Some(before), "1", true, &[]);
        assert_eq!(api.as_deref(), Some("dx12"));
        assert!(s.is_none() && tried.is_empty());
    }

    #[test]
    fn its_own_id_is_an_earlier_mapache() {
        let (api, s, _) = run(Some(state("dx12", Some(10), "1", &[])), "1", true, ALL);
        assert_eq!(api.as_deref(), Some("gl"));
        assert_eq!(s.unwrap().failed, ["dx12"]);
    }

    #[test]
    fn a_new_version_tries_again() {
        let (api, _, tried) = run(Some(state("gl", None, "1", &[])), "2", false, ALL);
        assert_eq!((api.as_deref(), tried), (Some("dx12"), vec!["dx12".to_string()]));
    }

    #[test]
    fn nothing_works_leaves_it_to_wgpu() {
        let (api, s, tried) = run(Some(state("vulkan", Some(7), "1", &["dx12", "gl"])), "1", false, ALL);
        assert_eq!(api, None);
        assert!(tried.is_empty());
        let s = s.unwrap();
        assert_eq!((s.api.as_str(), s.starting, s.failed.len()), ("", None, 3));
    }

    #[test]
    fn the_file_reads_back() {
        let s = state("gl", Some(42), "2026.12.17a", &["dx12", "vulkan"]);
        assert_eq!(State::parse(&s.text()), s);
        assert_eq!(State::parse("nonsense\n\napi"), State::default());
    }
}
