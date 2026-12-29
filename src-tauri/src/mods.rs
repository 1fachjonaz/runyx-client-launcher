//! Extra mods from Modrinth, installed into the mods folder of one profile.
//!
//! Each instance keeps `instances/<profile>/mods.json` with where every added mod came from (source, project id,
//! title, icon), so the launcher can show added mods with their names and replace them on an update. Only Fabric
//! builds for the instance's Minecraft version are offered. Required dependencies are installed with the mod.
//! The launcher's own files (MLBClient, Fabric API) are never touched here.

use crate::error::{msg, Result};
use crate::net;
use crate::paths::GameDirs;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const MODRINTH: &str = "https://api.modrinth.com/v2";

#[derive(Serialize, Clone, Debug)]
pub struct ModHit {
    pub source: String,
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub icon: String,
    pub downloads: u64,
    pub url: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct ModMeta {
    pub source: String,
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub version: String,
    /// Installed because another mod needs it.
    #[serde(default)]
    pub dependency: bool,
}

#[derive(Serialize, Clone, Debug)]
pub struct InstalledMod {
    pub file: String,
    pub title: String,
    pub source: String,
    pub id: String,
    pub icon: String,
    pub version: String,
    pub enabled: bool,
    /// MLBClient / Fabric API: installed and updated by the launcher itself.
    pub managed: bool,
    pub dependency: bool,
    pub size: u64,
}

const PAGE: u32 = 30;

#[derive(Serialize, Clone, Debug)]
pub struct SearchPage {
    pub hits: Vec<ModHit>,
    pub total: u64,
}

struct Pick {
    url: String,
    file: String,
    sha1: Option<String>,
    size: Option<u64>,
    version: String,
    deps: Vec<String>,
}

fn mods_dir(dirs: &GameDirs, inst: &str) -> PathBuf {
    dirs.instance(inst).join("mods")
}

fn index_path(dirs: &GameDirs, inst: &str) -> PathBuf {
    dirs.instance(inst).join("mods.json")
}

pub fn load_index(dirs: &GameDirs, inst: &str) -> BTreeMap<String, ModMeta> {
    std::fs::read_to_string(index_path(dirs, inst)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn save_index(dirs: &GameDirs, inst: &str, index: &BTreeMap<String, ModMeta>) -> Result<()> {
    let p = index_path(dirs, inst);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(p, serde_json::to_string_pretty(index)?)?;
    Ok(())
}

/// Jars the launcher installs itself. Old QuickClient jars count too, so they are cleaned up instead of being
/// treated as the player's own mods.
fn managed(name: &str) -> bool {
    let n = name.to_lowercase();
    crate::catalog::is_client_jar(name) || n.starts_with("fabric-api-") || crate::perf::is_component(name)
}

/// A plain file name for a jar in the mods folder (no folders, no tricks).
pub fn safe_file(name: &str) -> Result<String> {
    let n = name.trim();
    let ok = !n.is_empty()
        && n.len() < 200
        && n.to_lowercase().ends_with(".jar")
        && !n.contains(['/', '\\', ':'])
        && !n.starts_with('.');
    if ok { Ok(n.to_string()) } else { Err(msg(format!("Unexpected mod file name: {name}"))) }
}

pub fn check_mc(mc: &str) -> Result<()> {
    if mc.is_empty() || mc.len() > 20 || !mc.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') {
        return Err(msg("Unknown Minecraft version"));
    }
    Ok(())
}

pub fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

// ---------------------------------------------------------------- Modrinth

/// Mods that fit the loader. Quilt also runs Fabric mods.
fn loader_names(kind: &str) -> &'static [&'static str] {
    match kind {
        "quilt" => &["quilt", "fabric"],
        "forge" => &["forge"],
        "neoforge" => &["neoforge"],
        "vanilla" => &[],
        _ => &["fabric"],
    }
}

fn no_mods(kind: &str) -> Result<()> {
    if loader_names(kind).is_empty() { Err(msg("Vanilla cannot load mods. Choose a profile with a modloader.")) } else { Ok(()) }
}

async fn modrinth_search(query: &str, mc: &str, offset: u32, category: &str, kind: &str) -> Result<SearchPage> {
    let loaders = loader_names(kind).iter().map(|l| format!("\"categories:{l}\"")).collect::<Vec<_>>().join(",");
    let mut facets = format!(r#"[[{loaders}],["versions:{mc}"],["project_type:mod"]"#);
    let cat = category.trim();
    if !cat.is_empty() && cat.len() < 30 && cat.chars().all(|c| c.is_ascii_lowercase() || c == '-') {
        facets.push_str(&format!(r#",["categories:{cat}"]"#));
    }
    facets.push(']');
    let index = if query.trim().is_empty() { "downloads" } else { "relevance" };
    let url = format!(
        "{MODRINTH}/search?limit={PAGE}&offset={}&index={index}&query={}&facets={}",
        offset.min(10_000),
        enc(query.trim()),
        enc(&facets)
    );
    let v: Value = net::get_json(&url).await?;
    let total = v["total_hits"].as_u64().unwrap_or(0);
    let hits = v["hits"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|h| ModHit {
                    source: "modrinth".into(),
                    id: h["project_id"].as_str().unwrap_or("").into(),
                    slug: h["slug"].as_str().unwrap_or("").into(),
                    title: h["title"].as_str().unwrap_or("").into(),
                    description: h["description"].as_str().unwrap_or("").into(),
                    author: h["author"].as_str().unwrap_or("").into(),
                    icon: h["icon_url"].as_str().unwrap_or("").into(),
                    downloads: h["downloads"].as_u64().unwrap_or(0),
                    url: format!("https://modrinth.com/mod/{}", h["slug"].as_str().unwrap_or("")),
                })
                .filter(|h| !h.id.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Ok(SearchPage { hits, total })
}

async fn modrinth_pick(id: &str, mc: &str, kind: &str) -> Result<(Pick, String, String)> {
    let project: Value = net::get_json(&format!("{MODRINTH}/project/{}", enc(id))).await?;
    let url = format!(
        "{MODRINTH}/project/{}/version?loaders={}&game_versions={}",
        enc(id),
        enc(&serde_json::to_string(loader_names(kind))?),
        enc(&format!(r#"["{mc}"]"#))
    );
    let versions: Value = net::get_json(&url).await?;
    let list = versions.as_array().cloned().unwrap_or_default();
    // newest release first, otherwise the newest build at all
    let v = list
        .iter()
        .find(|v| v["version_type"].as_str() == Some("release"))
        .or_else(|| list.first())
        .ok_or_else(|| msg(format!("{} has no {} build for Minecraft {mc}", project["title"].as_str().unwrap_or(id), crate::loaders::title(kind))))?;
    let files = v["files"].as_array().cloned().unwrap_or_default();
    let f = files
        .iter()
        .find(|f| f["primary"].as_bool() == Some(true))
        .or_else(|| files.first())
        .ok_or_else(|| msg("This mod version has no file"))?;
    let deps = v["dependencies"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter(|d| d["dependency_type"].as_str() == Some("required"))
                .filter_map(|d| d["project_id"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    Ok((
        Pick {
            url: f["url"].as_str().unwrap_or("").into(),
            file: f["filename"].as_str().unwrap_or("").into(),
            sha1: f["hashes"]["sha1"].as_str().map(String::from),
            size: f["size"].as_u64(),
            version: v["version_number"].as_str().unwrap_or("").into(),
            deps,
        },
        project["title"].as_str().unwrap_or(id).into(),
        project["icon_url"].as_str().unwrap_or("").into(),
    ))
}

// ---------------------------------------------------------------- public commands

pub async fn search(query: &str, mc: &str, offset: u32, category: &str, kind: &str) -> Result<SearchPage> {
    check_mc(mc)?;
    no_mods(kind)?;
    modrinth_search(query, mc, offset, category, kind).await
}

/// Fabric API is installed by the launcher itself; don't add a second copy as a dependency.
fn is_fabric_api(source: &str, id: &str) -> bool {
    source == "modrinth" && (id == "P7dR8mSH" || id == "fabric-api")
}

async fn download(pick: &Pick, target: &Path) -> Result<()> {
    let r = net::client().get(&pick.url).send().await?;
    if !r.status().is_success() {
        return Err(msg(format!("{} answered HTTP {}", net::host(&pick.url), r.status().as_u16())));
    }
    let bytes = r.bytes().await?;
    if let Some(size) = pick.size {
        if size > 0 && bytes.len() as u64 != size {
            return Err(msg(format!("{} downloaded incompletely", pick.file)));
        }
    }
    if let Some(sha) = &pick.sha1 {
        let actual = hex::encode(Sha1::digest(&bytes));
        if !actual.eq_ignore_ascii_case(sha) {
            return Err(msg(format!("{} is damaged: checksum does not match", pick.file)));
        }
    }
    let tmp = target.with_extension("part");
    tokio::fs::write(&tmp, &bytes).await?;
    tokio::fs::rename(&tmp, target).await?;
    Ok(())
}

/// Installs a mod (and its required dependencies) into the instance. Returns the titles that were installed.
pub async fn install(dirs: &GameDirs, inst: &str, mc: &str, id: &str, kind: &str) -> Result<Vec<String>> {
    check_mc(mc)?;
    no_mods(kind)?;
    let source = "modrinth";
    let dir = mods_dir(dirs, inst);
    std::fs::create_dir_all(&dir)?;
    let mut index = load_index(dirs, inst);
    let mut queue = vec![(id.to_string(), false)];
    let mut done: Vec<String> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    while let Some((pid, dep)) = queue.pop() {
        if !seen.insert(pid.clone()) || seen.len() > 30 || is_fabric_api(source, &pid) {
            continue;
        }
        // a dependency that is already there stays as it is
        if dep && index.values().any(|m| m.source == source && m.id == pid) {
            continue;
        }
        let (pick, title, icon) = modrinth_pick(&pid, mc, kind).await?;
        let file = safe_file(&pick.file)?;
        if managed(&file) {
            continue;
        }
        download(&pick, &dir.join(&file)).await?;
        // replace an older file of the same project
        let old: Vec<String> = index.iter().filter(|(f, m)| m.source == source && m.id == pid && **f != file).map(|(f, _)| f.clone()).collect();
        for f in old {
            let _ = std::fs::remove_file(dir.join(&f));
            let _ = std::fs::remove_file(dir.join(format!("{f}.disabled")));
            index.remove(&f);
        }
        let was_dep = index.get(&file).map(|m| m.dependency).unwrap_or(dep);
        index.insert(
            file,
            ModMeta { source: source.into(), id: pid.clone(), title: title.clone(), icon, version: pick.version.clone(), dependency: dep && was_dep },
        );
        done.push(title);
        for d in pick.deps {
            queue.push((d, true));
        }
    }
    save_index(dirs, inst, &index)?;
    Ok(done)
}

pub fn list(dirs: &GameDirs, inst: &str) -> Result<Vec<InstalledMod>> {
    check_mc(inst)?;
    let dir = mods_dir(dirs, inst);
    let mut index = load_index(dirs, inst);
    let mut out = Vec::new();
    let mut present = std::collections::HashSet::new();
    if let Ok(read) = std::fs::read_dir(&dir) {
        for e in read.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let (file, enabled) = if let Some(base) = name.strip_suffix(".disabled") {
                (base.to_string(), false)
            } else {
                (name.clone(), true)
            };
            if !file.to_lowercase().ends_with(".jar") {
                continue;
            }
            present.insert(file.clone());
            let meta = index.get(&file).cloned().unwrap_or_default();
            let title = if meta.title.is_empty() { file.trim_end_matches(".jar").to_string() } else { meta.title };
            out.push(InstalledMod {
                managed: managed(&file),
                title,
                source: if meta.source.is_empty() { "local".into() } else { meta.source },
                id: meta.id,
                icon: meta.icon,
                version: meta.version,
                enabled,
                dependency: meta.dependency,
                size: e.metadata().map(|m| m.len()).unwrap_or(0),
                file,
            });
        }
    }
    // forget mods that were deleted by hand
    let before = index.len();
    index.retain(|f, _| present.contains(f));
    if index.len() != before {
        let _ = save_index(dirs, inst, &index);
    }
    out.sort_by(|a, b| b.managed.cmp(&a.managed).then(a.title.to_lowercase().cmp(&b.title.to_lowercase())));
    Ok(out)
}

pub fn remove(dirs: &GameDirs, inst: &str, file: &str) -> Result<()> {
    check_mc(inst)?;
    let file = safe_file(file)?;
    if managed(&file) {
        return Err(msg("Runyx Client and Fabric API are managed by the launcher."));
    }
    let dir = mods_dir(dirs, inst);
    let _ = std::fs::remove_file(dir.join(&file));
    let _ = std::fs::remove_file(dir.join(format!("{file}.disabled")));
    let mut index = load_index(dirs, inst);
    index.remove(&file);
    save_index(dirs, inst, &index)
}

pub fn set_enabled(dirs: &GameDirs, inst: &str, file: &str, enabled: bool) -> Result<()> {
    check_mc(inst)?;
    let file = safe_file(file)?;
    if managed(&file) {
        return Err(msg("Runyx Client and Fabric API are managed by the launcher."));
    }
    let dir = mods_dir(dirs, inst);
    let on = dir.join(&file);
    let off = dir.join(format!("{file}.disabled"));
    if enabled && off.is_file() {
        std::fs::rename(off, on)?;
    } else if !enabled && on.is_file() {
        std::fs::rename(on, off)?;
    }
    Ok(())
}

pub fn folder(dirs: &GameDirs, inst: &str) -> Result<PathBuf> {
    check_mc(inst)?;
    let d = mods_dir(dirs, inst);
    std::fs::create_dir_all(&d)?;
    Ok(d)
}
