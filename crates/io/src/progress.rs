use std::io::{self, Read};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Reading,
    Indexing,
    Done,
}

#[derive(Default, Debug)]
pub struct Progress {
    pub read: AtomicU64,
    pub total: AtomicU64,
    phase: AtomicU8,
    cancel: AtomicBool,
    source: std::sync::Mutex<Option<(String, std::time::Instant)>>,
    skip: AtomicBool,
}

impl Progress {
    pub fn new(total: u64) -> Arc<Self> {
        let p = Progress::default();
        p.total.store(total, Ordering::Relaxed);
        Arc::new(p)
    }
    pub fn fraction(&self) -> f32 {
        let t = self.total.load(Ordering::Relaxed).max(1);
        (self.read.load(Ordering::Relaxed) as f64 / t as f64).min(1.0) as f32
    }
    pub fn phase(&self) -> Phase {
        match self.phase.load(Ordering::Relaxed) {
            0 => Phase::Reading,
            1 => Phase::Indexing,
            _ => Phase::Done,
        }
    }
    pub fn set_phase(&self, p: Phase) {
        self.phase.store(p as u8, Ordering::Relaxed);
    }
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
    pub fn set_source(&self, host: &str) {
        *self.source.lock().unwrap_or_else(|e| e.into_inner()) = Some((host.to_string(), std::time::Instant::now()));
        self.skip.store(false, Ordering::Relaxed);
    }
    pub fn source(&self) -> Option<(String, std::time::Duration)> {
        self.source.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|(h, t)| (h.clone(), t.elapsed()))
    }
    pub fn skip(&self) {
        self.skip.store(true, Ordering::Relaxed);
    }
    pub fn take_skip(&self) -> bool {
        self.skip.swap(false, Ordering::Relaxed)
    }
    pub fn check(&self) -> Result<(), String> {
        if self.is_cancelled() {
            Err("cancelled".into())
        } else {
            Ok(())
        }
    }
}

pub struct CountingReader<R> {
    inner: R,
    progress: Arc<Progress>,
}

impl<R> CountingReader<R> {
    pub fn new(inner: R, progress: Arc<Progress>) -> Self {
        CountingReader { inner, progress }
    }
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.progress.check().map_err(io::Error::other)?;
        let n = self.inner.read(buf)?;
        self.progress.read.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cancelled_read_ends() {
        let progress = Progress::new(0);
        let counted = CountingReader::new(io::Cursor::new(b"<osm><node id=\"1\" version=\"1\" lat=\"0\" lon=\"0\"/>".repeat(100)), progress.clone());
        progress.cancel();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tx.send(crate::osm_xml::read(io::BufReader::new(counted)).is_err()));
        assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(10)), Ok(true));
    }
}
