//! HTTP client, checksum verification and a small parallel downloader.

use crate::error::{Error, IoContext, Result};
use crate::files::write_atomic;
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Mutex;

#[derive(Debug, Clone)]
pub struct Progress {
    pub done: u64,
    pub total: u64,
    pub current: String,
}

pub type ProgressFn<'a> = &'a (dyn Fn(&Progress) + Sync);

#[derive(Clone)]
pub struct HttpClient {
    agent: ureq::Agent,
}

impl Default for HttpClient {
    fn default() -> Self {
        Self::new()
    }
}

impl HttpClient {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(std::time::Duration::from_secs(30))
            .timeout_read(std::time::Duration::from_secs(120))
            .user_agent(concat!(
                "EnigmaLauncher/",
                env!("CARGO_PKG_VERSION"),
                " (Android; arm64)"
            ))
            .build();
        Self { agent }
    }

    pub fn get_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let resp = self
            .agent
            .get(url)
            .call()
            .map_err(|e| Error::Http(format!("{url}: {e}")))?;
        let mut buf = Vec::new();
        resp.into_reader()
            .read_to_end(&mut buf)
            .map_err(|e| Error::Http(format!("{url}: {e}")))?;
        Ok(buf)
    }

    pub fn get_text(&self, url: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.get_bytes(url)?).into_owned())
    }

    pub fn get_json<T: serde::de::DeserializeOwned>(&self, url: &str) -> Result<T> {
        let text = self.get_text(url)?;
        serde_json::from_str(&text).map_err(|e| Error::Json(format!("{url}: {e}")))
    }

    /// Downloads `url` to `path` when the file is missing or the checksum differs.
    pub fn download(
        &self,
        url: &str,
        path: &Path,
        sha1: Option<&str>,
        size: Option<u64>,
    ) -> Result<u64> {
        if path.is_file() {
            let ok = match sha1 {
                Some(expected) => sha1_file(path)?.eq_ignore_ascii_case(expected),
                None => path.metadata().map(|m| m.len()).unwrap_or(0) > 0,
            };
            if ok {
                return Ok(size.unwrap_or(0));
            }
        }
        let body = self.get_bytes(url)?;
        if let Some(expected) = sha1 {
            let actual = sha1_bytes(&body);
            if !actual.eq_ignore_ascii_case(expected) {
                return Err(Error::Checksum {
                    path: path.display().to_string(),
                    expected: expected.to_string(),
                    actual,
                });
            }
        }
        write_atomic(path, &body)?;
        Ok(body.len() as u64)
    }

    /// Runs many downloads on `threads` workers and reports one progress stream.
    pub fn download_all(
        &self,
        jobs: &[Job],
        threads: usize,
        progress: ProgressFn,
    ) -> Result<()> {
        if jobs.is_empty() {
            return Ok(());
        }
        let total: u64 = jobs.iter().map(|j| j.size).sum();
        let done = AtomicU64::new(0);
        let next = AtomicUsize::new(0);
        let current = Mutex::new(String::new());
        let failure: Mutex<Option<Error>> = Mutex::new(None);
        let workers = threads.max(1).min(8);

        progress(&Progress {
            done: 0,
            total,
            current: format!("{} dosya", jobs.len()),
        });

        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    if i >= jobs.len() {
                        break;
                    }
                    if failure.lock().map(|f| f.is_some()).unwrap_or(true) {
                        break;
                    }
                    let job = &jobs[i];
                    let result = self.download(&job.url, &job.path, job.sha1.as_deref(), Some(job.size));
                    match result {
                        Ok(bytes) => {
                            let now = done.fetch_add(bytes, Ordering::Relaxed) + bytes;
                            if let Ok(mut name) = current.lock() {
                                *name = job.label.clone();
                            }
                            progress(&Progress {
                                done: now,
                                total,
                                current: job.label.clone(),
                            });
                        }
                        Err(e) => {
                            if let Ok(mut slot) = failure.lock() {
                                *slot = Some(e);
                            }
                            break;
                        }
                    }
                });
            }
        });

        match failure.into_inner().unwrap_or(None) {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Job {
    pub url: String,
    pub path: std::path::PathBuf,
    pub sha1: Option<String>,
    pub size: u64,
    pub label: String,
}

pub fn sha1_bytes(data: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(data);
    hex(&hasher.finalize())
}

pub fn sha1_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path).ctx(path)?;
    let mut hasher = Sha1::new();
    let mut buf = vec![0u8; 128 * 1024];
    loop {
        let n = file.read(&mut buf).ctx(path)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex(&hasher.finalize()))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}
