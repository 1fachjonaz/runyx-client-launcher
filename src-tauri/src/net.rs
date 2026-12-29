//! Downloads with verification. Every file is written to a temporary file, its SHA1 (and size) is checked while
//! it streams in, and only a verified file is moved into place - a broken or interrupted download never replaces
//! a good file and never counts as installed. Failed downloads are retried three times with a growing pause.

use futures_util::StreamExt;
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;

use crate::error::{msg, Error, Result};

#[derive(Clone, Debug)]
pub struct Download {
    pub url: String,
    pub path: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub executable: bool,
}

impl Download {
    pub fn new(url: impl Into<String>, path: PathBuf, sha1: Option<String>, size: Option<u64>) -> Self {
        Download { url: url.into(), path, sha1, size, executable: false }
    }
}

pub fn client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("Runyx-Launcher/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(300))
            .build()
            .expect("http client")
    })
}

pub async fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    let r = client().get(url).send().await?;
    if !r.status().is_success() {
        return Err(msg(format!("{} answered HTTP {}", host(url), r.status().as_u16())));
    }
    let bytes = r.bytes().await?;
    Ok(serde_json::from_slice(&bytes)?)
}

pub async fn get_text(url: &str) -> Result<String> {
    let r = client().get(url).send().await?;
    if !r.status().is_success() {
        return Err(msg(format!("{} answered HTTP {}", host(url), r.status().as_u16())));
    }
    Ok(r.text().await?)
}

pub fn host(url: &str) -> String {
    url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or(url).to_string()
}

/// SHA1 of a file as lower-case hex.
pub async fn sha1_file(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        use std::io::Read;
        let mut f = std::fs::File::open(&path)?;
        let mut h = Sha1::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(hex::encode(h.finalize()))
    })
    .await
    .map_err(|e| msg(e.to_string()))?
}

/// SHA256 of a file as lower-case hex.
pub async fn sha256_file(path: &Path) -> Result<String> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || -> Result<String> {
        use sha2::Sha256;
        use std::io::Read;
        let mut f = std::fs::File::open(&path)?;
        let mut h = Sha256::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let n = f.read(&mut buf)?;
            if n == 0 {
                break;
            }
            h.update(&buf[..n]);
        }
        Ok(hex::encode(h.finalize()))
    })
    .await
    .map_err(|e| msg(e.to_string()))?
}

/// True when the file exists with the expected size and - with `deep` - the expected SHA1.
pub async fn is_valid(d: &Download, deep: bool) -> bool {
    let Ok(meta) = tokio::fs::metadata(&d.path).await else { return false };
    if !meta.is_file() {
        return false;
    }
    if let Some(size) = d.size {
        if meta.len() != size {
            return false;
        }
    }
    if deep || d.size.is_none() {
        if let Some(expected) = &d.sha1 {
            return match sha1_file(&d.path).await {
                Ok(actual) => actual.eq_ignore_ascii_case(expected),
                Err(_) => false,
            };
        }
    }
    true
}

async fn fetch_once(d: &Download, cancel: &AtomicBool, bytes: &AtomicU64) -> Result<()> {
    if let Some(parent) = d.path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let tmp = d.path.with_extension(format!(
        "{}part",
        d.path.extension().map(|e| format!("{}.", e.to_string_lossy())).unwrap_or_default()
    ));
    let resp = client().get(&d.url).send().await?;
    if !resp.status().is_success() {
        return Err(msg(format!("{} answered HTTP {}", host(&d.url), resp.status().as_u16())));
    }
    let mut file = tokio::fs::File::create(&tmp).await?;
    let mut hasher = Sha1::new();
    let mut written: u64 = 0;
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        if cancel.load(Ordering::Relaxed) {
            drop(file);
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(Error::Cancelled);
        }
        let chunk = chunk?;
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        written += chunk.len() as u64;
        bytes.fetch_add(chunk.len() as u64, Ordering::Relaxed);
    }
    file.flush().await?;
    drop(file);
    let actual = hex::encode(hasher.finalize());
    let bad_size = d.size.map(|s| s != written).unwrap_or(false);
    let bad_hash = d.sha1.as_ref().map(|s| !s.eq_ignore_ascii_case(&actual)).unwrap_or(false);
    if bad_size || bad_hash {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(msg(format!(
            "Downloaded file is damaged ({}): checksum does not match",
            d.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        )));
    }
    tokio::fs::rename(&tmp, &d.path).await?;
    #[cfg(unix)]
    if d.executable {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&d.path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(())
}

/// Downloads one file with three retries.
pub async fn fetch(d: &Download, cancel: &AtomicBool, bytes: &AtomicU64) -> Result<()> {
    let mut last = None;
    for attempt in 0..4u64 {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(800 * attempt * attempt)).await;
        }
        match fetch_once(d, cancel, bytes).await {
            Ok(()) => return Ok(()),
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(e) => {
                log::warn!("download attempt {} failed for {}: {}", attempt + 1, d.path.display(), e);
                last = Some(e);
            }
        }
    }
    Err(last.unwrap_or_else(|| msg("download failed")))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BatchProgress {
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// Checks all files and downloads the missing or damaged ones in parallel. `deep` checks the SHA1 of files that
/// already exist (repair); otherwise only their size. Calls `progress` about ten times a second.
pub async fn run_batch(
    list: Vec<Download>,
    deep: bool,
    concurrency: usize,
    cancel: Arc<AtomicBool>,
    progress: Arc<dyn Fn(BatchProgress) + Send + Sync>,
) -> Result<usize> {
    // files a loader makes on this computer have no address
    let list: Vec<Download> = list.into_iter().filter(|d| !d.url.is_empty()).collect();
    // 1. find what is missing or damaged
    let checks = futures_util::stream::iter(list.into_iter().map(|d| async move {
        let ok = is_valid(&d, deep).await;
        (d, ok)
    }))
    .buffer_unordered(32)
    .collect::<Vec<_>>()
    .await;
    let todo: Vec<Download> = checks.into_iter().filter(|(_, ok)| !ok).map(|(d, _)| d).collect();
    let total = todo.len();
    if total == 0 {
        progress(BatchProgress::default());
        return Ok(0);
    }
    let bytes_total: u64 = todo.iter().map(|d| d.size.unwrap_or(0)).sum();
    let done = Arc::new(AtomicUsize::new(0));
    let bytes = Arc::new(AtomicU64::new(0));
    let sem = Arc::new(Semaphore::new(concurrency.max(1)));
    let errors = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));

    // progress ticker
    let ticker = {
        let (done, bytes, progress, cancel) = (done.clone(), bytes.clone(), progress.clone(), cancel.clone());
        tokio::spawn(async move {
            loop {
                progress(BatchProgress {
                    files_done: done.load(Ordering::Relaxed),
                    files_total: total,
                    bytes_done: bytes.load(Ordering::Relaxed),
                    bytes_total,
                });
                if done.load(Ordering::Relaxed) >= total || cancel.load(Ordering::Relaxed) {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        })
    };

    let mut handles = Vec::with_capacity(total);
    for d in todo {
        let permit = sem.clone().acquire_owned().await.map_err(|e| msg(e.to_string()))?;
        let (cancel, bytes, done, errors) = (cancel.clone(), bytes.clone(), done.clone(), errors.clone());
        handles.push(tokio::spawn(async move {
            let r = fetch(&d, &cancel, &bytes).await;
            if let Err(e) = r {
                if !matches!(e, Error::Cancelled) {
                    errors.lock().unwrap().push(format!("{}: {}", d.path.file_name().unwrap_or_default().to_string_lossy(), e));
                }
            }
            done.fetch_add(1, Ordering::Relaxed);
            drop(permit);
        }));
    }
    for h in handles {
        let _ = h.await;
    }
    let _ = ticker.await;
    if cancel.load(Ordering::Relaxed) {
        return Err(Error::Cancelled);
    }
    let errors = errors.lock().unwrap();
    if !errors.is_empty() {
        log::error!("{} downloads failed: {:?}", errors.len(), errors);
        return Err(msg(format!(
            "{} file(s) could not be downloaded (first: {}). Press Retry - files that are already complete are kept.",
            errors.len(),
            errors[0]
        )));
    }
    Ok(total)
}
