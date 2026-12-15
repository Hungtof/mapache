use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

use crate::api::user_agent;

pub const READ: Duration = Duration::from_secs(60);
pub const SLOW_READ: Duration = Duration::from_secs(300);
pub const CONNECT: Duration = Duration::from_secs(20);

pub fn config(read: Duration) -> ureq::config::ConfigBuilder<ureq::typestate::AgentScope> {
    ureq::Agent::config_builder().user_agent(user_agent()).timeout_connect(Some(CONNECT)).timeout_per_read(Some(read)).timeout_per_write(Some(read))
}

pub fn agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| config(READ).build().into())
}

pub fn slow_agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| config(SLOW_READ).build().into())
}

pub fn slow_status_agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| config(SLOW_READ).http_status_as_error(false).build().into())
}

pub fn status_agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| config(READ).http_status_as_error(false).build().into())
}

pub fn counted<'a>(url: &str, limit: u64, progress: &'a dyn Fn(u64, Option<u64>)) -> Result<impl Read + 'a, String> {
    let resp = agent().get(url).call().map_err(|e| format!("download failed: {e}"))?;
    let total = resp.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse().ok());
    Ok(Counting { inner: resp.into_body().into_with_config().limit(limit).reader(), n: 0, total, progress })
}

struct Counting<'a, R> {
    inner: R,
    n: u64,
    total: Option<u64>,
    progress: &'a dyn Fn(u64, Option<u64>),
}

impl<R: Read> Read for Counting<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let k = self.inner.read(buf)?;
        let before = self.n >> 20;
        self.n += k as u64;
        if self.n >> 20 != before {
            (self.progress)(self.n, self.total);
        }
        Ok(k)
    }
}

pub fn status_body(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>, limit: u64, what: &str) -> Result<(u16, String), String> {
    let mut r = r.map_err(|e| format!("{what}: {e}"))?;
    let status = r.status().as_u16();
    let body = r.body_mut().with_config().limit(limit).read_to_string().map_err(|e| format!("{what}: {e}"))?;
    Ok((status, body))
}

pub fn ok_body(r: Result<ureq::http::Response<ureq::Body>, ureq::Error>, limit: u64, what: &str, known: &[(u16, &str)]) -> Result<String, String> {
    let (status, body) = status_body(r, limit, what)?;
    if status == 200 { Ok(body) } else { Err(refused(what, status, &body, known)) }
}

pub fn refused(what: &str, status: u16, body: &str, known: &[(u16, &str)]) -> String {
    match known.iter().find(|(s, _)| *s == status) {
        Some((_, said)) => said.to_string(),
        None => format!("{what}: the server answered {status}: {}", body.chars().take(200).collect::<String>()),
    }
}

pub fn brief_agent() -> &'static ureq::Agent {
    static A: OnceLock<ureq::Agent> = OnceLock::new();
    A.get_or_init(|| config(READ).timeout_global(Some(Duration::from_secs(30))).build().into())
}

pub fn timed(connect: Duration, total: Duration) -> ureq::Agent {
    config(READ).timeout_connect(Some(connect)).timeout_global(Some(total)).build().into()
}

pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or(rest)
}

pub fn get_text(url: &str, what: &str) -> Result<String, String> {
    get_text_with(agent(), url, 10 << 20, what)
}

pub fn get_text_with(agent: &ureq::Agent, url: &str, limit: u64, what: &str) -> Result<String, String> {
    agent.get(url).call().map_err(|e| format!("{what}: {e}"))?.into_body().with_config().limit(limit).read_to_string().map_err(|e| format!("{what}: {e}"))
}

pub fn get_json(url: &str, what: &str) -> Result<serde_json::Value, String> {
    serde_json::from_str(&get_text(url, what)?).map_err(|e| format!("{what}: bad answer: {e}"))
}

pub fn get_bytes(url: &str, limit: u64, what: &str) -> Result<Vec<u8>, String> {
    agent().get(url).call().map_err(|e| format!("{what}: {e}"))?.into_body().with_config().limit(limit).read_to_vec().map_err(|e| format!("{what}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    #[test]
    fn refusals_in_words() {
        let known = [(404, "no such changeset on this server")];
        assert_eq!(refused("changesets", 404, "", &known), "no such changeset on this server");
        assert_eq!(refused("changesets", 409, "Changeset 7 is closed", &known), "changesets: the server answered 409: Changeset 7 is closed", "an unknown status says the server's reason");
    }

    #[test]
    fn a_silent_server_is_an_error() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            if let Ok((mut s, _)) = listener.accept() {
                let mut buf = [0u8; 1024];
                let _ = s.read(&mut buf);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\n\r\nhalf");
                std::thread::sleep(Duration::from_secs(5));
            }
        });
        let agent: ureq::Agent = config(Duration::from_millis(300)).build().into();
        let started = std::time::Instant::now();
        let got = agent.get(&format!("http://{addr}/")).call().and_then(|r| r.into_body().read_to_string());
        assert!(got.is_err(), "{got:?}");
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
    }
}
