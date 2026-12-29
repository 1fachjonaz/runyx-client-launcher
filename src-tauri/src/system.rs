//! Smaller launcher services: Java detection, logs, bug reports, news and the launcher update check.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::error::{msg, Result};
use crate::launch;
use crate::paths;

#[derive(Clone, Debug, Serialize)]
pub struct JavaInstall {
    pub path: String,
    pub version: String,
    pub major: u32,
    pub source: String,
}

async fn probe(path: PathBuf, source: &str) -> Option<JavaInstall> {
    if !path.is_file() {
        return None;
    }
    let out = tokio::process::Command::new(&path).arg("-version").output().await.ok()?;
    let text = String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    let (major, version) = launch::parse_java_version(&text)?;
    Some(JavaInstall { path: path.to_string_lossy().into_owned(), version, major, source: source.into() })
}

fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}

/// Finds Java installations: the ones the launcher downloaded, JAVA_HOME, PATH and the usual install folders.
pub async fn detect_java(game_dir: &str) -> Vec<JavaInstall> {
    let mut candidates: Vec<(PathBuf, &str)> = Vec::new();
    let runtime = paths::GameDirs::new(game_dir).runtime();
    if let Ok(read) = std::fs::read_dir(&runtime) {
        for e in read.flatten() {
            candidates.push((crate::mojang::runtime_java(&e.path()), "Runyx Client (Mojang Java)"));
        }
    }
    if let Ok(home) = std::env::var("JAVA_HOME") {
        candidates.push((Path::new(&home).join("bin").join(exe("java")), "JAVA_HOME"));
    }
    if let Ok(path) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join(exe("java"));
            if p.is_file() {
                candidates.push((p, "PATH"));
            }
        }
    }
    let roots: Vec<PathBuf> = if cfg!(windows) {
        ["C:\\Program Files\\Java", "C:\\Program Files\\Eclipse Adoptium", "C:\\Program Files\\Microsoft",
            "C:\\Program Files\\Zulu", "C:\\Program Files\\BellSoft"]
            .iter()
            .map(PathBuf::from)
            .collect()
    } else {
        vec![PathBuf::from("/usr/lib/jvm")]
    };
    for root in roots {
        if let Ok(read) = std::fs::read_dir(&root) {
            for e in read.flatten() {
                candidates.push((e.path().join("bin").join(exe("java")), "System"));
            }
        }
    }
    let mut out: Vec<JavaInstall> = Vec::new();
    for (path, source) in candidates {
        let canon = std::fs::canonicalize(&path).unwrap_or(path.clone());
        if out.iter().any(|j| std::fs::canonicalize(&j.path).ok().as_ref() == Some(&canon)) {
            continue;
        }
        if let Some(j) = probe(path, source).await {
            out.push(j);
        }
    }
    out
}

pub async fn java_info(path: &str) -> Result<JavaInstall> {
    probe(PathBuf::from(path), "Custom")
        .await
        .ok_or_else(|| msg("This file is not a working Java program."))
}

/// Last `lines` lines of a log file ("launcher" or "game-<version>").
pub fn read_log(name: &str, lines: usize) -> Result<String> {
    if name.contains('/') || name.contains('\\') || name.contains("..") {
        return Err(msg("invalid log name"));
    }
    let path = paths::logs_dir().join(format!("{name}.log"));
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(lines);
    Ok(all[start..].join("\n"))
}

pub fn list_logs() -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(read) = std::fs::read_dir(paths::logs_dir()) {
        for e in read.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if let Some(stem) = n.strip_suffix(".log") {
                out.push(stem.to_string());
            }
        }
    }
    out.sort();
    out
}

#[derive(Debug, Deserialize)]
pub struct ReportInput {
    pub kind: String,
    pub text: String,
    pub include_logs: bool,
}

/// Writes a bug report / feedback file into the launcher's reports folder (logs included on request, tokens
/// removed) and returns its path.
pub fn write_report(input: &ReportInput, context: &str) -> Result<PathBuf> {
    let dir = paths::launcher_dir().join("reports");
    std::fs::create_dir_all(&dir)?;
    let kind = if input.kind == "feedback" { "feedback" } else { "bug" };
    let name = format!("{kind}-{}.txt", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    let mut body = String::new();
    body.push_str(&format!("Runyx Launcher {} - {}\n", env!("CARGO_PKG_VERSION"), kind));
    body.push_str(&format!("Date: {}\n", chrono::Local::now().to_rfc3339()));
    body.push_str(&format!("System: {} {}\n\n", std::env::consts::OS, std::env::consts::ARCH));
    body.push_str("--- Message ---\n");
    body.push_str(input.text.trim());
    body.push_str("\n\n--- Launcher state ---\n");
    body.push_str(context);
    if input.include_logs {
        for log in list_logs() {
            if log == "launcher" || log.starts_with("game-") {
                body.push_str(&format!("\n\n--- {log}.log (last 300 lines) ---\n"));
                let text = crate::logger::redact(&read_log(&log, 300).unwrap_or_default());
                for line in text.lines() {
                    // the class path line is huge and useless in a report
                    if line.chars().count() > 600 {
                        body.extend(line.chars().take(600));
                        body.push_str(" ...\n");
                    } else {
                        body.push_str(line);
                        body.push('\n');
                    }
                }
            }
        }
    }
    let path = dir.join(name);
    std::fs::write(&path, body)?;
    log::info!("{kind} report written: {}", path.display());
    Ok(path)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NewsEntry {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub lines: Vec<String>,
}

pub async fn news(url: &str) -> Result<Vec<NewsEntry>> {
    if url.is_empty() {
        return Ok(Vec::new());
    }
    let v: Value = crate::net::get_json(url).await?;
    let entries = v.get("entries").cloned().unwrap_or(Value::Array(vec![]));
    let mut list: Vec<NewsEntry> = serde_json::from_value(entries).unwrap_or_default();
    list.truncate(20);
    Ok(list)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UpdateInfo {
    pub version: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub newer: bool,
}

fn version_tuple(v: &str) -> Vec<u32> {
    v.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect()
}

/// Asks the website for the newest launcher version. Returns None while no update information is published.
pub async fn check_update(url: &str) -> Result<Option<UpdateInfo>> {
    if url.is_empty() {
        return Ok(None);
    }
    let mut info: UpdateInfo = match crate::net::get_json(url).await {
        Ok(i) => i,
        Err(e) => {
            log::info!("update check: {e}");
            return Ok(None);
        }
    };
    info.newer = version_tuple(&info.version) > version_tuple(env!("CARGO_PKG_VERSION"));
    if !info.url.starts_with("https://") {
        info.url.clear();
    }
    Ok(Some(info))
}
