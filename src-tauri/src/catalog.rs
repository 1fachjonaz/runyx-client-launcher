//! Which Minecraft versions MLBClient supports and which MLBClient build belongs to each.
//!
//! The catalog ships with the launcher (resources/catalog.json, MLBClient jars in resources/mlbclient with their
//! SHA256). At start the launcher also asks the website for a newer catalog; a newer one may point to newer
//! MLBClient builds by URL + SHA256. A version without an MLBClient build is shown but cannot be installed, so an
//! incompatible build is never installed.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tauri::Manager;

use crate::error::{msg, Result};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ModBuild {
    pub version: String,
    pub file: String,
    pub sha256: String,
    #[serde(default)]
    pub size: u64,
    /// Folder inside the bundled files (`26.4` for `runyxclient/26.4/RunyxClient.jar`); the game file has the same name
    /// for every Minecraft version.
    #[serde(default)]
    pub dir: Option<String>,
    /// Download URL for builds that are not bundled with the launcher.
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct VersionEntry {
    pub minecraft: String,
    pub loader: String,
    pub fabric_api: String,
    pub java: u32,
    /// Old name of the build (`mlbclient-mc26.4-1.0.0.jar`). Launchers up to 1.0.0 only read this field.
    #[serde(default)]
    pub mlbclient: Option<ModBuild>,
    /// The Runyx Client build (`RunyxClient.jar`); wins over `mlbclient`.
    #[serde(default)]
    pub client: Option<ModBuild>,
    /// Runyx Performance build for this version (none in older catalogs)
    #[serde(default)]
    pub performance: Option<ModBuild>,
    #[serde(default)]
    pub note: Option<String>,
}

impl VersionEntry {
    /// The MLBClient build for this version (QuickClient builds in old catalogs are ignored).
    pub fn build(&self, _client: &str) -> Option<&ModBuild> {
        self.client.as_ref().or(self.mlbclient.as_ref())
    }
}

pub fn client_name(_client: &str) -> &'static str {
    "Runyx Client"
}

/// Folder in the launcher resources with the bundled jars of a project.
pub fn bundled_folder(_client: &str) -> &'static str {
    "runyxclient"
}

/// The game file of Runyx Client in every profile.
pub const CLIENT_FILE: &str = "RunyxClient.jar";

/// A jar of Runyx Client in a mods folder, under its name today or one of its earlier names.
pub fn is_client_jar(file: &str) -> bool {
    let n = file.to_lowercase();
    n == CLIENT_FILE.to_lowercase() || ((n.starts_with("mlbclient-") || n.starts_with("quickclient-")) && n.ends_with(".jar"))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Links {
    #[serde(default)]
    pub website: String,
    #[serde(default)]
    pub discord: String,
    #[serde(default)]
    pub bugs: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Catalog {
    pub schema: u32,
    #[serde(default)]
    pub remote_url: String,
    #[serde(default)]
    pub news_url: String,
    #[serde(default)]
    pub update_url: String,
    /// MLBClient server (emote sync, shop, daily login)
    #[serde(default)]
    pub sync_url: String,
    #[serde(default)]
    pub links: Links,
    pub versions: Vec<VersionEntry>,
    /// "bundled" or "online" - shown in the Beta page
    #[serde(default)]
    pub source: String,
}

impl Catalog {
    pub fn entry(&self, mc: &str) -> Result<&VersionEntry> {
        self.versions
            .iter()
            .find(|v| v.minecraft == mc)
            .ok_or_else(|| msg(format!("Minecraft {mc} is not supported by the launcher")))
    }
}

/// Where a bundled jar lies in the launcher files.
pub fn bundled_path(resources: &std::path::Path, folder: &str, b: &ModBuild) -> PathBuf {
    let d = resources.join(folder);
    match &b.dir {
        // plain folder names only, never a way out of the launcher files
        Some(sub) if !sub.is_empty() && !sub.contains(['/', '\\', ':']) && !sub.starts_with("..") => d.join(sub).join(&b.file),
        _ => d.join(&b.file),
    }
}

pub fn resource_dir(app: &tauri::AppHandle) -> PathBuf {
    app.path().resource_dir().unwrap_or_else(|_| PathBuf::from("."))
}

fn bundled(app: &tauri::AppHandle) -> Result<Catalog> {
    let path = resource_dir(app).join("catalog.json");
    let text = std::fs::read_to_string(&path)
        .map_err(|e| msg(format!("The launcher files are incomplete (catalog.json: {e}). Reinstall the launcher.")))?;
    let mut c: Catalog = serde_json::from_str(&text)?;
    c.source = "bundled".into();
    Ok(c)
}

/// The bundled catalog, replaced by the online one when the website offers a valid newer copy.
pub async fn load(app: &tauri::AppHandle) -> Result<Catalog> {
    let local = bundled(app)?;
    if local.remote_url.is_empty() {
        return Ok(local);
    }
    let remote = tokio::time::timeout(
        std::time::Duration::from_secs(6),
        crate::net::get_json::<Catalog>(&local.remote_url),
    )
    .await;
    match remote {
        Ok(Ok(mut c)) if c.schema == local.schema && !c.versions.is_empty() => {
            // online builds must name a URL, bundled ones are taken from the launcher files
            for v in &mut c.versions {
                let have = |folder: &str, b: &ModBuild| b.url.is_some() || bundled_path(&resource_dir(app), folder, b).is_file();
                if v.mlbclient.as_ref().is_some_and(|b| !have(bundled_folder("mlb"), b)) {
                    v.mlbclient = None;
                }
                if v.client.as_ref().is_some_and(|b| !have(bundled_folder("mlb"), b)) {
                    v.client = None;
                }
                if v.performance.as_ref().is_some_and(|b| !have(crate::perf::BUNDLED, b)) {
                    v.performance = None;
                }
                // keep the bundled build when the online catalog has none for this version
                if let Some(l) = local.versions.iter().find(|l| l.minecraft == v.minecraft) {
                    // an online build is only newer if its version is not older than the bundled one
                    if v.build("mlb").is_none() || (v.client.is_none() && l.client.is_some()) {
                        v.client = l.client.clone();
                        v.mlbclient = l.mlbclient.clone();
                    }
                    if v.performance.is_none() {
                        v.performance = l.performance.clone();
                    }
                }
            }
            for l in &local.versions {
                if !c.versions.iter().any(|v| v.minecraft == l.minecraft) {
                    c.versions.push(l.clone());
                }
            }
            c.source = "online".into();
            log::info!("using the online catalog ({} versions)", c.versions.len());
            Ok(c)
        }
        Ok(Ok(_)) => {
            log::warn!("online catalog ignored (different schema or empty)");
            Ok(local)
        }
        Ok(Err(e)) => {
            log::info!("online catalog not available ({e}); using the bundled one");
            Ok(local)
        }
        Err(_) => {
            log::info!("online catalog timed out; using the bundled one");
            Ok(local)
        }
    }
}
