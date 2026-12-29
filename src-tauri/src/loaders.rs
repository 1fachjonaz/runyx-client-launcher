//! The five ways to run a profile: Vanilla, Fabric, Quilt, Forge and NeoForge.
//!
//! * Fabric and Quilt publish a ready version file; its libraries are normal downloads.
//! * Forge and NeoForge build their patched game on the player's computer. Their official installer does that (it checks
//!   every file it downloads); the launcher runs it without a window and afterwards checks that everything exists.
//!
//! Runyx Client itself is a Fabric mod. It runs on Fabric and Quilt; a Vanilla, Forge or NeoForge profile is started by
//! the launcher but has no Runyx features inside the game, and the interface says so.

use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::error::{msg, Error, Result};
use crate::net::{self, Download};
use crate::paths::GameDirs;

pub const ALL: [&str; 5] = ["vanilla", "fabric", "quilt", "forge", "neoforge"];
/// Shown word for word in the interface next to every loader that is still experimental.
pub const WARNING: &str = "There might be bugs.";

const QUILT_META: &str = "https://meta.quiltmc.org/v3/versions/loader";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge";
const FORGE_PROMOTIONS: &str = "https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json";
const NEO_MAVEN: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge";

pub fn default_kind() -> String {
    "fabric".into()
}

pub fn check(kind: &str) -> Result<()> {
    if ALL.contains(&kind) { Ok(()) } else { Err(msg(format!("Unknown modloader: {kind}"))) }
}

pub fn title(kind: &str) -> &'static str {
    match kind {
        "vanilla" => "Vanilla",
        "quilt" => "Quilt",
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        _ => "Fabric",
    }
}

pub fn experimental(kind: &str) -> bool {
    matches!(kind, "quilt" | "neoforge")
}

/// Can the Runyx Client mod run there?
pub fn runs_client(kind: &str) -> bool {
    matches!(kind, "fabric" | "quilt")
}

/// Forge and NeoForge patch the game with their own installer.
pub fn uses_installer(kind: &str) -> bool {
    matches!(kind, "forge" | "neoforge")
}

/// Folder name of the version file, the same names the official installers use.
pub fn version_id(kind: &str, mc: &str, version: &str) -> String {
    match kind {
        "vanilla" => mc.to_string(),
        "quilt" => format!("quilt-loader-{version}-{mc}"),
        "forge" => format!("{mc}-forge-{version}"),
        "neoforge" => format!("neoforge-{version}"),
        _ => format!("fabric-loader-{version}-{mc}"),
    }
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct LoaderVersion {
    pub version: String,
    /// false for beta versions
    pub stable: bool,
}

/// What the interface shows for one loader and one Minecraft version.
#[derive(Clone, Debug, Serialize)]
pub struct LoaderOption {
    pub kind: String,
    pub title: String,
    pub experimental: bool,
    pub warning: Option<String>,
    /// Runyx Client works inside the game
    pub client: bool,
    /// version that would be installed; none = not available for this Minecraft version
    pub version: Option<LoaderVersion>,
    pub problem: Option<String>,
}

/// NeoForge versions start with the Minecraft version: 26.3 -> 26.3.0.x, 26.1.2 -> 26.1.2.x, 1.21.11 -> 21.11.x.
pub fn neoforge_prefix(mc: &str) -> Option<String> {
    let p: Vec<&str> = mc.split('.').collect();
    if p.iter().any(|x| x.is_empty() || !x.chars().all(|c| c.is_ascii_digit())) {
        return None;
    }
    match (p[0], p.len()) {
        ("1", 2) => Some(format!("{}.0.", p[1])),
        ("1", 3) => Some(format!("{}.{}.", p[1], p[2])),
        ("1", _) => None,
        (_, 2) => Some(format!("{}.{}.0.", p[0], p[1])),
        (_, 3) => Some(format!("{}.{}.{}.", p[0], p[1], p[2])),
        _ => None,
    }
}

/// `<version>` entries of a maven-metadata.xml.
pub fn maven_versions(xml: &str) -> Vec<String> {
    xml.split("<version>").skip(1).filter_map(|s| s.split("</version>").next()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()
}

fn numbers(v: &str) -> Vec<u64> {
    v.split(['.', '-', '+']).map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse().unwrap_or(0)).collect()
}

fn is_beta(v: &str) -> bool {
    let l = v.to_lowercase();
    ["beta", "alpha", "rc", "pre", "snapshot"].iter().any(|k| l.contains(k))
}

/// Newest stable version, or the newest beta if there is nothing stable.
pub fn best(mut list: Vec<String>) -> Option<LoaderVersion> {
    list.sort_by_key(|v| numbers(v));
    let stable = list.iter().rev().find(|v| !is_beta(v)).cloned();
    match stable {
        Some(version) => Some(LoaderVersion { version, stable: true }),
        None => list.pop().map(|version| LoaderVersion { version, stable: false }),
    }
}

/// Which version of the loader fits this Minecraft version? `None` = the loader does not support it (yet).
pub async fn resolve(kind: &str, mc: &str, fabric: &str) -> Result<Option<LoaderVersion>> {
    crate::mods::check_mc(mc)?;
    match kind {
        "vanilla" => Ok(Some(LoaderVersion { version: String::new(), stable: true })),
        "fabric" => Ok(Some(LoaderVersion { version: fabric.to_string(), stable: true })),
        "quilt" => {
            // the loader list alone names versions for every Minecraft version, supported or not
            let games: Value = net::get_json("https://meta.quiltmc.org/v3/versions/game").await?;
            let known = games.as_array().is_some_and(|a| a.iter().any(|g| g.get("version").and_then(Value::as_str) == Some(mc)));
            if !known {
                return Ok(None);
            }
            let v: Value = net::get_json(QUILT_META).await?;
            Ok(best(v.as_array().map(|a| a.iter().filter_map(|x| x.get("version").and_then(Value::as_str)).map(String::from).collect()).unwrap_or_default()))
        }
        "forge" => {
            let v: Value = net::get_json(FORGE_PROMOTIONS).await?;
            let promo = |k: &str| v.pointer(&format!("/promos/{mc}-{k}")).and_then(Value::as_str).map(String::from);
            if let Some(version) = promo("recommended") {
                return Ok(Some(LoaderVersion { version, stable: true }));
            }
            Ok(promo("latest").map(|version| LoaderVersion { version, stable: false }))
        }
        "neoforge" => {
            let Some(prefix) = neoforge_prefix(mc) else { return Ok(None) };
            let xml = net::get_text(&format!("{NEO_MAVEN}/maven-metadata.xml")).await?;
            Ok(best(maven_versions(&xml).into_iter().filter(|v| v.starts_with(&prefix)).collect()))
        }
        _ => Err(msg(format!("Unknown modloader: {kind}"))),
    }
}

/// All five loaders for the profile dialog. A loader whose server does not answer is shown as not available with the
/// reason, instead of hiding it or failing the whole list.
pub async fn options(mc: &str, fabric: &str) -> Vec<LoaderOption> {
    let results = futures_util::future::join_all(ALL.iter().map(|k| tokio::time::timeout(Duration::from_secs(12), resolve(k, mc, fabric)))).await;
    ALL.iter()
        .zip(results)
        .map(|(kind, r)| {
            let (version, problem) = match r {
                Ok(Ok(Some(v))) => (Some(v), None),
                Ok(Ok(None)) => (None, Some(format!("{} does not support Minecraft {mc} yet.", title(kind)))),
                Ok(Err(e)) => (None, Some(format!("{} could not be asked: {e}", title(kind)))),
                Err(_) => (None, Some(format!("The {} server did not answer.", title(kind)))),
            };
            LoaderOption {
                kind: kind.to_string(),
                title: title(kind).into(),
                experimental: experimental(kind),
                warning: experimental(kind).then(|| WARNING.to_string()),
                client: runs_client(kind),
                version,
                problem,
            }
        })
        .collect()
}

pub fn json_path(dirs: &GameDirs, id: &str) -> PathBuf {
    dirs.version_dir(id).join(format!("{id}.json"))
}

/// The version file of an installed loader. Vanilla has none of its own: only the main class is taken over.
pub fn read(dirs: &GameDirs, kind: &str, id: &str, vanilla: &Value) -> Result<Value> {
    if kind == "vanilla" {
        return Ok(json!({ "mainClass": vanilla.get("mainClass").cloned().unwrap_or(Value::Null) }));
    }
    Ok(serde_json::from_str(&std::fs::read_to_string(json_path(dirs, id))?)?)
}

/// Fabric and Quilt: fetch the version file.
pub async fn meta_json(dirs: &GameDirs, kind: &str, mc: &str, version: &str) -> Result<Value> {
    let id = version_id(kind, mc, version);
    let base = if kind == "quilt" { QUILT_META } else { "https://meta.fabricmc.net/v2/versions/loader" };
    let url = format!("{base}/{}/{}/profile/json", urlencoding::encode(mc), urlencoding::encode(version));
    let v: Value = net::get_json(&url).await?;
    if v.get("mainClass").and_then(Value::as_str).is_none() || v.get("libraries").is_none() {
        return Err(msg(format!("{} sent an unexpected answer. Try again later.", title(kind))));
    }
    let path = json_path(dirs, &id);
    std::fs::create_dir_all(path.parent().unwrap())?;
    std::fs::write(&path, serde_json::to_vec_pretty(&v)?)?;
    Ok(v)
}

fn installer_download(dirs: &GameDirs, kind: &str, mc: &str, version: &str) -> (String, PathBuf) {
    let (base, full, file) = match kind {
        "forge" => (FORGE_MAVEN, format!("{mc}-{version}"), "forge"),
        _ => (NEO_MAVEN, version.to_string(), "neoforge"),
    };
    let name = format!("{file}-{full}-installer.jar");
    (format!("{base}/{full}/{name}"), dirs.root.join("installers").join(name))
}

/// Forge and NeoForge: run the official installer, then check its work.
pub async fn run_installer(dirs: &GameDirs, kind: &str, mc: &str, version: &str, java: &Path, repair: bool, cancel: &Arc<AtomicBool>) -> Result<Value> {
    let id = version_id(kind, mc, version);
    if !repair {
        if let Ok(v) = verified(dirs, kind, mc, &id) {
            log::info!("{} {version} is already installed", title(kind));
            return Ok(v);
        }
    }
    let (url, path) = installer_download(dirs, kind, mc, version);
    let sha1 = net::get_text(&format!("{url}.sha1")).await?.trim().chars().take(40).collect::<String>();
    if sha1.len() != 40 {
        return Err(msg(format!("{} did not send a checksum for its installer. Nothing was installed.", title(kind))));
    }
    let d = Download::new(url, path.clone(), Some(sha1), None);
    if !net::is_valid(&d, true).await {
        net::fetch(&d, cancel, &Default::default()).await?;
    }
    // the installer refuses to work in a folder without the file of the normal launcher
    let marker = dirs.root.join("launcher_profiles.json");
    if !marker.exists() {
        std::fs::write(&marker, "{\"profiles\":{}}")?;
    }
    // javaw has no output; the installer needs the console program next to it
    let java = if cfg!(windows) { java.with_file_name("java.exe") } else { java.to_path_buf() };
    log::info!("running the {} {version} installer", title(kind));
    let work = dirs.root.join("installers");
    let mut cmd = tokio::process::Command::new(&java);
    cmd.arg("-Djava.awt.headless=true").arg("-jar").arg(&path).arg("--installClient").arg(&dirs.root)
        .current_dir(&work).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // no console window
    let child = cmd.spawn().map_err(|e| msg(format!("The {} installer could not be started: {e}", title(kind))))?;
    let started = Instant::now();
    let wait = child.wait_with_output();
    tokio::pin!(wait);
    let out = loop {
        tokio::select! {
            r = &mut wait => break r?,
            _ = tokio::time::sleep(Duration::from_millis(300)) => {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled); // dropping the child ends the installer
                }
                if started.elapsed() > Duration::from_secs(900) {
                    return Err(msg(format!("The {} installer took too long and was stopped. Press Repair to try again.", title(kind))));
                }
            }
        }
    };
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    if !out.status.success() {
        let tail: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
        for l in tail.iter().rev().take(25).rev() {
            log::error!("installer: {l}");
        }
        return Err(msg(format!("The {} installer reported an error: {}", title(kind), tail.last().unwrap_or(&"no message"))));
    }
    let v = verified(dirs, kind, mc, &id)?;
    let _ = std::fs::remove_file(&path); // 4 to 10 MB, only needed once
    Ok(v)
}

/// The version file belongs to the right game and every library exists in the right size.
fn verified(dirs: &GameDirs, kind: &str, mc: &str, id: &str) -> Result<Value> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(json_path(dirs, id)).map_err(|_| msg(format!("{} is not installed completely.", title(kind))))?)?;
    if v.get("inheritsFrom").and_then(Value::as_str) != Some(mc) || v.get("mainClass").and_then(Value::as_str).is_none() {
        return Err(msg(format!("{} was installed for a different Minecraft version.", title(kind))));
    }
    let libs = crate::mojang::libraries(&v, &dirs.libraries(), &crate::mojang::features(true));
    for d in &libs.classpath {
        let ok = std::fs::metadata(&d.path).map(|m| d.size.filter(|s| *s > 0).map(|s| s == m.len()).unwrap_or(m.len() > 0)).unwrap_or(false);
        if !ok {
            return Err(msg(format!("{} is incomplete: {} is missing.", title(kind), d.path.file_name().unwrap_or_default().to_string_lossy())));
        }
    }
    Ok(v)
}

/// The game jar on the class path. Forge and NeoForge look for it under the name of their own version file, like the
/// normal launcher provides it.
pub fn game_jar(dirs: &GameDirs, kind: &str, mc: &str, id: &str) -> Result<PathBuf> {
    let vanilla = dirs.version_dir(mc).join(format!("{mc}.jar"));
    if !uses_installer(kind) {
        return Ok(vanilla);
    }
    let own = dirs.version_dir(id).join(format!("{id}.jar"));
    let size = |p: &Path| std::fs::metadata(p).map(|m| m.len()).ok();
    if size(&own).is_none() || size(&own) != size(&vanilla) {
        let _ = std::fs::remove_file(&own);
        // same file, no second copy on the disk where that is possible
        if std::fs::hard_link(&vanilla, &own).is_err() {
            std::fs::copy(&vanilla, &own)?;
        }
    }
    Ok(own)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neoforge_versions_follow_minecraft() {
        assert_eq!(neoforge_prefix("26.3").unwrap(), "26.3.0.");
        assert_eq!(neoforge_prefix("26.1.2").unwrap(), "26.1.2.");
        assert_eq!(neoforge_prefix("1.21.11").unwrap(), "21.11.");
        assert_eq!(neoforge_prefix("1.21").unwrap(), "21.0.");
        assert!(neoforge_prefix("26w40a").is_none());
        // 26.4 must never take a build for 26.4.1
        assert!(!"26.4.1.5-beta".starts_with(&neoforge_prefix("26.4").unwrap()));
        // 1.21.1 must never take a build for 1.21.11
        assert!(!"21.11.48".starts_with(&neoforge_prefix("1.21.1").unwrap()));
    }

    #[test]
    fn newest_stable_wins() {
        let v = |l: &[&str]| best(l.iter().map(|s| s.to_string()).collect());
        assert_eq!(v(&["26.3.0.9", "26.3.0.119", "26.3.0.120-beta"]).unwrap(), LoaderVersion { version: "26.3.0.119".into(), stable: true });
        assert_eq!(v(&["26.4.0.2-beta", "26.4.0.11-beta"]).unwrap(), LoaderVersion { version: "26.4.0.11-beta".into(), stable: false });
        assert_eq!(v(&["0.31.0-beta.9", "0.30.2", "0.30.1"]).unwrap().version, "0.30.2");
        assert!(v(&[]).is_none());
    }

    #[test]
    fn names_and_warning() {
        assert_eq!(version_id("fabric", "26.4", "0.20.1"), "fabric-loader-0.20.1-26.4");
        assert_eq!(version_id("forge", "26.3", "66.1.13"), "26.3-forge-66.1.13");
        assert_eq!(version_id("neoforge", "26.3", "26.3.0.119"), "neoforge-26.3.0.119");
        assert_eq!(WARNING, "There might be bugs.");
        assert!(experimental("quilt") && experimental("neoforge") && !experimental("fabric") && !experimental("vanilla"));
        assert!(check("rift").is_err());
        assert_eq!(maven_versions("<versions><version>1</version>\n<version> 2 </version></versions>"), ["1", "2"]);
    }
}
