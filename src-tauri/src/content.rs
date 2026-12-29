//! Profile content besides mods: resource packs and shaders from Modrinth, modpacks from Modrinth (they become
//! a new profile), and read-only lists of worlds and screenshots for the profile page.
//!
//! Files land in the profile's own instance folder (`resourcepacks/`, `shaderpacks/`). Downloads are checked
//! against Modrinth's SHA-1 and size, file names are checked with `mods::safe_file`, and nothing outside the
//! instance folder is ever touched. Shaders need Iris: installing a shader also installs Iris (and with it
//! Sodium, its required dependency) through the normal mod installer.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::error::{msg, Result};
use crate::mods::{check_mc, enc, safe_file, ModHit, SearchPage};
use crate::net;
use crate::paths::GameDirs;

const MODRINTH: &str = "https://api.modrinth.com/v2";
const PAGE: u32 = 30;
/// Modrinth project id of Iris Shaders.
const IRIS: &str = "YL57xq9U";

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    ResourcePack,
    Shader,
    Modpack,
}

impl Kind {
    pub fn parse(s: &str) -> Result<Kind> {
        match s {
            "resourcepack" => Ok(Kind::ResourcePack),
            "shader" => Ok(Kind::Shader),
            "modpack" => Ok(Kind::Modpack),
            _ => Err(msg("Unknown content type")),
        }
    }
    fn project_type(self) -> &'static str {
        match self {
            Kind::ResourcePack => "resourcepack",
            Kind::Shader => "shader",
            Kind::Modpack => "modpack",
        }
    }
    fn folder(self) -> &'static str {
        match self {
            Kind::ResourcePack => "resourcepacks",
            Kind::Shader => "shaderpacks",
            Kind::Modpack => "",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PackMeta {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub version: String,
}

#[derive(Serialize, Clone, Debug)]
pub struct InstalledPack {
    pub file: String,
    pub title: String,
    pub icon: String,
    pub version: String,
    pub size: u64,
    pub folder: bool,
}

fn dir(dirs: &GameDirs, inst: &str, kind: Kind) -> PathBuf {
    dirs.instance(inst).join(kind.folder())
}

fn index_path(dirs: &GameDirs, inst: &str, kind: Kind) -> PathBuf {
    dirs.instance(inst).join(format!("mlb-{}.json", kind.folder()))
}

fn load_index(dirs: &GameDirs, inst: &str, kind: Kind) -> BTreeMap<String, PackMeta> {
    std::fs::read_to_string(index_path(dirs, inst, kind)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_index(dirs: &GameDirs, inst: &str, kind: Kind, index: &BTreeMap<String, PackMeta>) -> Result<()> {
    let p = index_path(dirs, inst, kind);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(p, serde_json::to_string_pretty(index)?)?;
    Ok(())
}

pub async fn search(kind: Kind, query: &str, mc: &str, offset: u32) -> Result<SearchPage> {
    check_mc(mc)?;
    let facets = match kind {
        Kind::Modpack => format!(r#"[["project_type:modpack"],["categories:fabric"],["versions:{mc}"]]"#),
        _ => format!(r#"[["project_type:{}"],["versions:{mc}"]]"#, kind.project_type()),
    };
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
                    url: format!("https://modrinth.com/{}/{}", kind.project_type(), h["slug"].as_str().unwrap_or("")),
                })
                .filter(|h| !h.id.is_empty())
                .collect()
        })
        .unwrap_or_default();
    Ok(SearchPage { hits, total })
}

struct Picked {
    url: String,
    file: String,
    sha1: Option<String>,
    size: Option<u64>,
    version: String,
    title: String,
    icon: String,
}

/// Newest release (otherwise newest build) of a project for this Minecraft version.
async fn pick(kind: Kind, id: &str, mc: &str) -> Result<Picked> {
    let project: Value = net::get_json(&format!("{MODRINTH}/project/{}", enc(id))).await?;
    if project["project_type"].as_str() != Some(kind.project_type()) {
        return Err(msg("This project is not a ".to_string() + kind.project_type()));
    }
    let loaders = match kind {
        Kind::Shader => Some(r#"["iris"]"#),
        Kind::Modpack => Some(r#"["fabric"]"#),
        Kind::ResourcePack => None,
    };
    let mut url = format!("{MODRINTH}/project/{}/version?game_versions={}", enc(id), enc(&format!(r#"["{mc}"]"#)));
    if let Some(l) = loaders {
        url.push_str(&format!("&loaders={}", enc(l)));
    }
    let versions: Value = net::get_json(&url).await?;
    let list = versions.as_array().cloned().unwrap_or_default();
    let title = project["title"].as_str().unwrap_or(id).to_string();
    let v = list
        .iter()
        .find(|v| v["version_type"].as_str() == Some("release"))
        .or_else(|| list.first())
        .ok_or_else(|| msg(format!("{title} has no version for Minecraft {mc}")))?;
    let files = v["files"].as_array().cloned().unwrap_or_default();
    let f = files
        .iter()
        .find(|f| f["primary"].as_bool() == Some(true))
        .or_else(|| files.first())
        .ok_or_else(|| msg("This version has no file"))?;
    Ok(Picked {
        url: f["url"].as_str().unwrap_or("").into(),
        file: f["filename"].as_str().unwrap_or("").into(),
        sha1: f["hashes"]["sha1"].as_str().map(String::from),
        size: f["size"].as_u64(),
        version: v["version_number"].as_str().unwrap_or("").into(),
        title,
        icon: project["icon_url"].as_str().unwrap_or("").into(),
    })
}

async fn download(p: &Picked, target: &Path) -> Result<()> {
    if !p.url.starts_with("https://cdn.modrinth.com/") {
        return Err(msg("Download refused: the file is not on Modrinth's CDN"));
    }
    let r = net::client().get(&p.url).send().await?;
    if !r.status().is_success() {
        return Err(msg(format!("Modrinth answered HTTP {}", r.status().as_u16())));
    }
    let bytes = r.bytes().await?;
    if let Some(size) = p.size {
        if size > 0 && bytes.len() as u64 != size {
            return Err(msg(format!("{} downloaded incompletely", p.file)));
        }
    }
    if let Some(sha) = &p.sha1 {
        if !hex::encode(Sha1::digest(&bytes)).eq_ignore_ascii_case(sha) {
            return Err(msg(format!("{} is damaged: checksum does not match", p.file)));
        }
    }
    if let Some(parent) = target.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let tmp = target.with_extension("part");
    tokio::fs::write(&tmp, &bytes).await?;
    tokio::fs::rename(&tmp, target).await?;
    Ok(())
}

/// Installs a resource pack or shader into the profile. Returns what was installed (title first).
pub async fn install(dirs: &GameDirs, inst: &str, mc: &str, kind: Kind, id: &str, loader: &str) -> Result<Vec<String>> {
    check_mc(mc)?;
    if kind == Kind::Modpack {
        return Err(msg("Modpacks are installed as a new profile"));
    }
    let p = pick(kind, id, mc).await?;
    let file = safe_file(&p.file)?;
    if !file.to_lowercase().ends_with(".zip") {
        return Err(msg("Only .zip packs can be installed"));
    }
    let folder = dir(dirs, inst, kind);
    download(&p, &folder.join(&file)).await?;
    let mut index = load_index(dirs, inst, kind);
    // replace an older file of the same project
    let old: Vec<String> = index.iter().filter(|(f, m)| m.id == id && **f != file).map(|(f, _)| f.clone()).collect();
    for f in old {
        let _ = std::fs::remove_file(folder.join(&f));
        index.remove(&f);
    }
    index.insert(file, PackMeta { id: id.into(), title: p.title.clone(), icon: p.icon.clone(), version: p.version.clone() });
    save_index(dirs, inst, kind, &index)?;
    let mut done = vec![p.title];
    if kind == Kind::Shader {
        // shaders only work with Iris; the mod installer also brings Sodium as its required dependency
        let installed = crate::mods::load_index(dirs, inst).values().any(|m| m.id == IRIS);
        if !installed {
            done.extend(crate::mods::install(dirs, inst, mc, IRIS, loader).await?);
        }
    }
    Ok(done)
}

/// Downloads the .mrpack of a Modrinth modpack into the launcher's temp folder (the import makes the profile).
pub async fn fetch_modpack(id: &str, mc: &str) -> Result<PathBuf> {
    check_mc(mc)?;
    let p = pick(Kind::Modpack, id, mc).await?;
    let file = safe_file(&p.file)?;
    if !file.to_lowercase().ends_with(".mrpack") {
        return Err(msg("This modpack has no .mrpack file"));
    }
    let target = crate::paths::launcher_dir().join("tmp").join(&file);
    download(&p, &target).await?;
    Ok(target)
}

pub fn list(dirs: &GameDirs, inst: &str, kind: Kind) -> Result<Vec<InstalledPack>> {
    let folder = dir(dirs, inst, kind);
    let index = load_index(dirs, inst, kind);
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(&folder) else { return Ok(out) };
    for e in read.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() || name.starts_with('.') || name.ends_with(".part") || name.ends_with(".txt") {
            continue;
        }
        let meta = index.get(&name);
        out.push(InstalledPack {
            title: meta.map(|m| m.title.clone()).unwrap_or_else(|| name.trim_end_matches(".zip").to_string()),
            icon: meta.map(|m| m.icon.clone()).unwrap_or_default(),
            version: meta.map(|m| m.version.clone()).unwrap_or_default(),
            size: if ft.is_file() { e.metadata().map(|m| m.len()).unwrap_or(0) } else { 0 },
            folder: ft.is_dir(),
            file: name,
        });
    }
    out.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
    Ok(out)
}

/// Deletes one pack file (the player confirmed it in the interface). Folders are not deleted here.
pub fn remove(dirs: &GameDirs, inst: &str, kind: Kind, file: &str) -> Result<()> {
    let file = safe_file(file)?;
    let p = dir(dirs, inst, kind).join(&file);
    if !p.is_file() {
        return Err(msg("Only pack files can be removed here; open the folder for pack folders."));
    }
    std::fs::remove_file(&p)?;
    let mut index = load_index(dirs, inst, kind);
    index.remove(&file);
    save_index(dirs, inst, kind, &index)
}

// ---------------------------------------------------------------- worlds + screenshots (read only)

#[derive(Serialize, Clone, Debug)]
pub struct World {
    pub folder: String,
    pub modified: i64,
    pub size: u64,
    pub icon: String,
}

fn dir_size(p: &Path, depth: u32, budget: &mut u32) -> u64 {
    if depth > 6 || *budget == 0 {
        return 0;
    }
    let mut total = 0;
    if let Ok(read) = std::fs::read_dir(p) {
        for e in read.flatten() {
            *budget = budget.saturating_sub(1);
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_file() {
                total += e.metadata().map(|m| m.len()).unwrap_or(0);
            } else if ft.is_dir() {
                total += dir_size(&e.path(), depth + 1, budget);
            }
        }
    }
    total
}

fn modified_ms(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn data_url(p: &Path, max: u64) -> String {
    match std::fs::metadata(p) {
        Ok(m) if m.len() <= max => std::fs::read(p)
            .map(|b| format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b)))
            .unwrap_or_default(),
        _ => String::new(),
    }
}

pub fn worlds(dirs: &GameDirs, inst: &str) -> Result<Vec<World>> {
    let saves = dirs.instance(inst).join("saves");
    let mut out = Vec::new();
    let Ok(read) = std::fs::read_dir(&saves) else { return Ok(out) };
    for e in read.flatten() {
        let path = e.path();
        if !path.join("level.dat").is_file() {
            continue;
        }
        let mut budget = 20_000;
        out.push(World {
            folder: e.file_name().to_string_lossy().into_owned(),
            modified: modified_ms(&path.join("level.dat")),
            size: dir_size(&path, 0, &mut budget),
            icon: data_url(&path.join("icon.png"), 256 * 1024),
        });
    }
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    Ok(out)
}

#[derive(Serialize, Clone, Debug)]
pub struct Screenshot {
    pub file: String,
    pub modified: i64,
}

pub fn screenshots(dirs: &GameDirs, inst: &str) -> Result<Vec<Screenshot>> {
    let p = dirs.instance(inst).join("screenshots");
    let mut out: Vec<Screenshot> = std::fs::read_dir(&p)
        .map(|r| {
            r.flatten()
                .filter(|e| e.file_name().to_string_lossy().to_lowercase().ends_with(".png"))
                .map(|e| Screenshot { file: e.file_name().to_string_lossy().into_owned(), modified: modified_ms(&e.path()) })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by(|a, b| b.modified.cmp(&a.modified));
    out.truncate(60);
    Ok(out)
}

/// One screenshot as a data URL (shown in the launcher only; at most 12 MB).
pub fn screenshot_data(dirs: &GameDirs, inst: &str, file: &str) -> Result<String> {
    let file = safe_file(file)?;
    let url = data_url(&dirs.instance(inst).join("screenshots").join(file), 12 * 1024 * 1024);
    if url.is_empty() {
        return Err(msg("This screenshot can not be shown"));
    }
    Ok(url)
}

pub fn instance_sub(dirs: &GameDirs, inst: &str, sub: &str) -> Result<PathBuf> {
    let sub = match sub {
        "saves" | "screenshots" | "resourcepacks" | "shaderpacks" | "mods" | "config" => sub,
        _ => return Err(msg("Unknown folder")),
    };
    let p = dirs.instance(inst).join(sub);
    std::fs::create_dir_all(&p)?;
    Ok(p)
}
