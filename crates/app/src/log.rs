use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const MAX: u64 = 1 << 20;

static LAST: Mutex<String> = Mutex::new(String::new());

pub fn path() -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    mapache_io::config_dir().map(|d| d.join("mapache.log"))
}

pub fn start(version: &str) {
    if let Some(p) = path() {
        start_at(&p, version);
        std::panic::set_hook(Box::new(on_panic(p, std::panic::take_hook())));
    }
}

pub fn closed() {
    if let Some(p) = path() {
        let _ = std::fs::remove_file(running(&p).join(std::process::id().to_string()));
    }
}

fn running(log: &Path) -> PathBuf {
    log.with_file_name("running")
}

fn mark_running(log: &Path, version: &str, alive: impl Fn(u32) -> bool) {
    let dir = running(log);
    for f in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let Some(pid) = f.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else { continue };
        if pid != std::process::id() && alive(pid) {
            continue;
        }
        let what = std::fs::read_to_string(f.path()).unwrap_or_default();
        if std::fs::remove_file(f.path()).is_ok() {
            append(log, &format!("{} didn't close properly: it crashed, or something ended it", what.trim()));
        }
    }
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(std::process::id().to_string()), format!("Mapache {version}, started {},", mapache_core::timestamp::format(mapache_core::timestamp::now())));
}

fn on_panic(log: PathBuf, before: impl Fn(&std::panic::PanicHookInfo<'_>)) -> impl Fn(&std::panic::PanicHookInfo<'_>) {
    move |info| {
        let thread = std::thread::current();
        let at = info.location().map(|l| l.to_string()).unwrap_or_default();
        let trace = std::backtrace::Backtrace::force_capture().to_string();
        let text = panic_text(thread.name().unwrap_or("unnamed"), &at, info.payload_as_str().unwrap_or("no message"), &trace);
        let again = match LAST.try_lock() {
            Ok(last) if *last == text => true,
            Ok(mut last) => {
                last.clone_from(&text);
                false
            }
            Err(_) => false,
        };
        if !again {
            append(&log, &text);
        }
        before(info);
    }
}

fn panic_text(thread: &str, at: &str, message: &str, trace: &str) -> String {
    const MESSAGE: usize = 4000;
    const CALLS: usize = 40;
    let message: String = message.chars().take(MESSAGE).collect();
    let mut out = format!("Internal error at {at} (thread {thread}): {}", hide_keys(message.trim()).replace('\n', " "));
    let mut calls: Vec<&str> = trace
        .lines()
        .filter_map(|l| l.trim().split_once(": ").filter(|(n, _)| n.parse::<u32>().is_ok()).map(|(_, name)| name))
        .filter(|name| !matches!(*name, "<unknown>" | "__mh_execute_header" | "_mh_execute_header"))
        .collect();
    calls.dedup();
    let of_panic = |c: &&str| c.contains("panicking::") || c.contains("rust_begin_unwind") || c.contains("rust_end_short_backtrace");
    let first = calls.iter().position(of_panic).unwrap_or(0);
    for c in calls[first..].iter().skip_while(|c| of_panic(c)).take(CALLS) {
        out.push_str("\n    ");
        out.push_str(c);
    }
    out
}

fn start_at(p: &Path, version: &str) {
    if std::fs::metadata(p).is_ok_and(|m| m.len() > MAX) {
        let _ = std::fs::rename(p, p.with_file_name("mapache.old.log"));
    }
    mark_running(p, version, crate::autosave::alive);
    write_to(p, &format!("Mapache {version} started ({} {})", std::env::consts::OS, std::env::consts::ARCH));
}

pub fn write(what: &str) {
    if let Some(p) = path() {
        write_to(&p, what);
    }
}

fn write_to(p: &Path, what: &str) {
    let what = &hide_keys(what.trim());
    if what.is_empty() {
        return;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last == *what && p.exists() {
        return;
    }
    *last = what.to_string();
    append(p, &what.replace('\n', " "));
}

fn append(p: &Path, text: &str) {
    if let Some(dir) = p.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{}  {text}", mapache_core::timestamp::format(mapache_core::timestamp::now()));
    }
}

fn hide_keys(s: &str) -> String {
    const NAMES: &[&str] = &["access_token=", "apikey=", "api_key=", "api-key=", "subscription-key=", "key=", "token="];
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    let param = |rest: &str, n: &'static str| rest.to_ascii_lowercase().match_indices(n).map(|(i, _)| i).find(|&i| i > 0 && matches!(rest.as_bytes()[i - 1], b'?' | b'&')).map(|i| (i, n));
    while let Some((at, name)) = NAMES.iter().filter_map(|n| param(rest, n)).min_by_key(|(i, _)| *i) {
        out.push_str(&rest[..at + name.len()]);
        rest = &rest[at + name.len()..];
        let end = rest.find(|c: char| c == '&' || c == '#' || c.is_whitespace()).unwrap_or(rest.len());
        if end > 0 {
            out.push('…');
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

pub enum Ended {
    NoWindow(String),
    Panic,
}

pub fn ended(how: Ended) {
    crate::i18n::set(crate::i18n::resolve(&mapache_editor::config::Settings::load().language));
    let what = match &how {
        Ended::NoWindow(e) => format!("{}\n\n{e}", crate::i18n::tr("Mapache couldn't open its window, so it can't start.")),
        Ended::Panic => crate::i18n::tr("Mapache stopped because of an internal error.").to_string(),
    };
    let report = match path() {
        Some(p) => crate::i18n::trf("What happened is written in its log ({log}). Please report the problem at github.com/oxcar/mapache/issues with what the log says.", &[("log", &p.display())]),
        None => crate::i18n::tr("Please report the problem at github.com/oxcar/mapache/issues.").to_string(),
    };
    let _ = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Mapache")
        .set_description(format!("{what}\n\n{report}"))
        .set_buttons(rfd::MessageButtons::Ok)
        .show();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_with_their_time_once_each() {
        let dir = std::env::temp_dir().join(format!("mapache-log-{}", std::process::id()));
        let p = dir.join("mapache.log");
        start_at(&p, "1.0");
        write_to(&p, "Panoramax: https://example.org/api: connection refused");
        write_to(&p, "Panoramax: https://example.org/api: connection refused");
        write_to(&p, "two\nlines");
        let text = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 3, "{text}");
        assert!(lines[0].ends_with(&format!("Mapache 1.0 started ({} {})", std::env::consts::OS, std::env::consts::ARCH)));
        assert!(lines[1].starts_with("20") && lines[1].contains("Z  Panoramax"));
        assert!(lines[2].ends_with("two lines"));
        assert_eq!(hide_keys("https://t.example/1/2?access_token=MLY|123&x=1: refused"), "https://t.example/1/2?access_token=…&x=1: refused");
        assert_eq!(hide_keys("https://b.example/t?key=abc https://c.example/?monkey=1"), "https://b.example/t?key=… https://c.example/?monkey=1");
        assert_eq!(hide_keys("https://c.example/?monkey=1&key=abc"), "https://c.example/?monkey=1&key=…");
        assert_eq!(hide_keys("https://atlas.example/t?api-version=2&subscription-key=abc&x=1"), "https://atlas.example/t?api-version=2&subscription-key=…&x=1");
        assert_eq!(hide_keys("https://d.example/?apiKey=abc&API-KEY=def"), "https://d.example/?apiKey=…&API-KEY=…");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn one_that_did_not_close_is_said_once() {
        let dir = std::env::temp_dir().join(format!("mapache-running-{}", std::process::id()));
        let p = dir.join("mapache.log");
        std::fs::create_dir_all(running(&p)).unwrap();
        let own = std::process::id().to_string();
        std::fs::write(running(&p).join("1"), "Mapache 1.0, started then,").unwrap();
        std::fs::write(running(&p).join("2"), "Mapache 1.1, started later,").unwrap();
        std::fs::write(running(&p).join(&own), "Mapache 0.9, started before,").unwrap();
        mark_running(&p, "1.2", |pid| pid == 2 || pid == std::process::id());
        let text = std::fs::read_to_string(&p).unwrap();
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(text.contains("  Mapache 1.0, started then, didn't close properly") && text.contains("  Mapache 0.9, "), "{text}");
        assert!(running(&p).join("2").exists() && !running(&p).join("1").exists());
        assert!(std::fs::read_to_string(running(&p).join(&own)).unwrap().starts_with("Mapache 1.2, started 20"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_panic_with_its_place_and_calls() {
        let trace = "   0: std::backtrace::Backtrace::create\n   1: mapache::log::on_panic::{{closure}}\n   2: core::panicking::panic_fmt\n             at /rustc/panicking.rs:80:14\n   3: mapache::map::draw\n             at ./src/map.rs:7:1\n   4: <unknown>\n   5: __mh_execute_header\n   6: mapache::main\n   7: std::panicking::catch_unwind\n   8: _main\n";
        assert_eq!(
            panic_text("main", "crates/app/src/map.rs:7:1", "no tile\nhttps://t.example/1?key=abc", trace),
            "Internal error at crates/app/src/map.rs:7:1 (thread main): no tile https://t.example/1?key=…\n    mapache::map::draw\n    mapache::main\n    std::panicking::catch_unwind\n    _main"
        );
        assert_eq!(panic_text("main", "a.rs:1:1", "x", "   0: <unknown>\n   1: <unknown>\n"), "Internal error at a.rs:1:1 (thread main): x");
    }
}
