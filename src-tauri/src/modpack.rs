//! Modpack import: Modrinth `.mrpack` and CurseForge modpack `.zip` files become a new profile.
//!
//! * `.mrpack`: `modrinth.index.json` lists every file with download URLs, SHA1 and size; every file is verified.
//!   Downloads are only taken from the hosts the Modrinth format allows. `overrides/` and `client-overrides/` are
//!   copied into the profile folder.
//! * CurseForge zip: `manifest.json` lists project + file ids. Without a CurseForge API key the files are fetched
//!   through CurseForge's public download link (redirect to forgecdn.net). CurseForge gives no checksum this way,
//!   so each file is only checked to be a real jar/zip. Files that cannot be downloaded are reported by name.
//!
//! Only Fabric packs are accepted, and only for Minecraft versions MLBClient supports.

use futures_util::StreamExt;
use serde::Serialize;
use serde_json::Value;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

use crate::catalog::Catalog;
use crate::error::{msg, Result};
use crate::mods::{self, ModMeta};
use crate::net::{self, BatchProgress, Download};
use crate::paths::GameDirs;
use crate::profiles::{self, PackInfo, Profile};

#[derive(Clone, Serialize)]
pub struct PackProgress {
    pub phase: String,
    pub done: usize,
    pub total: usize,
    pub name: String,
}

#[derive(Clone, Serialize)]
pub struct ImportResult {
    pub profile: Profile,
    pub files: usize,
    /// files that could not be downloaded (CurseForge) or were skipped (not for Fabric)
    pub missing: Vec<String>,
}

fn emit(app: &AppHandle, phase: &str, done: usize, total: usize, name: &str) {
    let _ = app.emit("pack-progress", PackProgress { phase: phase.into(), done, total, name: name.into() });
}

/// A relative path inside the profile folder, or None for anything that tries to leave it.
fn safe_rel(p: &str) -> Option<PathBuf> {
    let path = Path::new(p.trim_start_matches("./"));
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::Normal(s) => out.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() { None } else { Some(out) }
}

/// Modrinth only allows these download hosts in packs.
fn allowed_mrpack_url(url: &str) -> bool {
    let host = net::host(url);
    url.starts_with("https://")
        && ["cdn.modrinth.com", "github.com", "raw.githubusercontent.com", "gitlab.com"].contains(&host.as_str())
}

fn read_entry(zip: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let mut e = zip.by_name(name).ok()?;
    let mut buf = Vec::new();
    e.read_to_end(&mut buf).ok()?;
    Some(buf)
}

/// Copies `<prefix>/...` from the pack into the profile folder. Returns the number of files.
fn extract_overrides(zip: &mut zip::ZipArchive<std::fs::File>, prefix: &str, target: &Path) -> Result<usize> {
    let prefix = format!("{}/", prefix.trim_end_matches('/'));
    let mut n = 0;
    for i in 0..zip.len() {
        let mut e = zip.by_index(i)?;
        let name = e.name().to_string();
        let Some(rest) = name.strip_prefix(&prefix) else { continue };
        if e.is_dir() || rest.is_empty() {
            continue;
        }
        let Some(rel) = safe_rel(rest) else {
            log::warn!("modpack: skipping unsafe path {name}");
            continue;
        };
        let out = target.join(rel);
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut f = std::fs::File::create(&out)?;
        std::io::copy(&mut e, &mut f)?;
        n += 1;
    }
    Ok(n)
}

/// MLBClient needs a build for the version of the pack.
fn pick_client(cat: &Catalog, mc: &str) -> Result<&'static str> {
    let entry = cat.versions.iter().find(|v| v.minecraft == mc);
    match entry {
        Some(e) if e.mlbclient.is_some() => Ok("mlb"),
        _ => Err(msg(format!(
            "This modpack is for Minecraft {mc}. Runyx Client does not support that version."
        ))),
    }
}

fn new_profile(name: &str, client: &str, mc: &str, loader: Option<String>, pack: PackInfo) -> Profile {
    Profile {
        id: profiles::new_id(),
        name: profiles::clean_name(name).unwrap_or_else(|_| "Modpack".into()),
        client: client.into(),
        minecraft: mc.into(),
        loader_kind: crate::loaders::default_kind(),
        loader,
        own_fabric_api: false,
        pack: Some(pack),
        color: 2,
        created: chrono::Local::now().to_rfc3339(),
        last_played: None,
        launch: Default::default(),
        performance: None, // profiles::create switches it on
    }
}

fn has_fabric_api(mods_dir: &Path) -> bool {
    std::fs::read_dir(mods_dir)
        .map(|r| r.flatten().any(|e| {
            let n = e.file_name().to_string_lossy().to_lowercase();
            n.starts_with("fabric-api-") && n.ends_with(".jar")
        }))
        .unwrap_or(false)
}

/// Registers the pack's jars in the profile's mods.json so the Mods page shows them as "Modpack".
fn index_pack_mods(dirs: &GameDirs, id: &str, pack: &str) {
    let dir = dirs.instance(id).join("mods");
    let mut index = mods::load_index(dirs, id);
    if let Ok(read) = std::fs::read_dir(&dir) {
        for e in read.flatten() {
            let f = e.file_name().to_string_lossy().into_owned();
            if f.to_lowercase().ends_with(".jar") && !index.contains_key(&f) {
                index.insert(f.clone(), ModMeta {
                    source: "modpack".into(),
                    id: String::new(),
                    title: f.trim_end_matches(".jar").into(),
                    icon: String::new(),
                    version: pack.into(),
                    dependency: false,
                });
            }
        }
    }
    let _ = mods::save_index(dirs, id, &index);
}

fn save_profile(game_dir: &str, p: &Profile) -> Result<()> {
    let mut list = profiles::load(game_dir);
    list.profiles.push(p.clone());
    list.selected = Some(p.id.clone());
    profiles::save(&list)
}

pub async fn import(app: AppHandle, cat: Catalog, game_dir: String, file: PathBuf) -> Result<ImportResult> {
    let f = std::fs::File::open(&file).map_err(|e| msg(format!("The file could not be opened: {e}")))?;
    let mut zip = zip::ZipArchive::new(f).map_err(|_| msg("This is not a modpack file (.mrpack or CurseForge .zip)."))?;
    if let Some(index) = read_entry(&mut zip, "modrinth.index.json") {
        return import_mrpack(app, cat, game_dir, zip, &index).await;
    }
    if let Some(manifest) = read_entry(&mut zip, "manifest.json") {
        return import_curseforge(app, cat, game_dir, zip, &manifest).await;
    }
    Err(msg("This file has no modrinth.index.json or manifest.json, so it is not a supported modpack."))
}

// ---------------------------------------------------------------- Modrinth .mrpack

async fn import_mrpack(
    app: AppHandle,
    cat: Catalog,
    game_dir: String,
    mut zip: zip::ZipArchive<std::fs::File>,
    index: &[u8],
) -> Result<ImportResult> {
    let v: Value = serde_json::from_slice(index).map_err(|_| msg("modrinth.index.json is damaged."))?;
    if v["game"].as_str().unwrap_or("minecraft") != "minecraft" {
        return Err(msg("This modpack is not for Minecraft."));
    }
    let deps = &v["dependencies"];
    let mc = deps["minecraft"].as_str().ok_or_else(|| msg("The modpack does not say its Minecraft version."))?.to_string();
    let loader = deps["fabric-loader"].as_str().map(String::from);
    if loader.is_none() {
        let other = ["forge", "neoforge", "quilt-loader"].iter().find(|k| deps.get(**k).is_some()).copied().unwrap_or("another loader");
        return Err(msg(format!("This modpack needs {other}. Only Fabric modpacks can be imported.")));
    }
    let client = pick_client(&cat, &mc)?;
    let name = v["name"].as_str().unwrap_or("Modpack").to_string();
    let pack = PackInfo { name: name.clone(), version: v["versionId"].as_str().unwrap_or("").into(), format: "modrinth".into() };
    let mut profile = new_profile(&name, client, &mc, loader, pack.clone());
    let dirs = GameDirs::new(&game_dir);
    let inst = dirs.instance(&profile.id);
    std::fs::create_dir_all(&inst)?;
    log::info!("import mrpack '{name}' for {mc} as {} ({client})", profile.id);

    let mut downloads = Vec::new();
    let mut missing = Vec::new();
    for f in v["files"].as_array().cloned().unwrap_or_default() {
        let path = f["path"].as_str().unwrap_or("");
        if f["env"]["client"].as_str() == Some("unsupported") {
            continue;
        }
        let Some(rel) = safe_rel(path) else {
            missing.push(format!("{path} (unsafe path)"));
            continue;
        };
        let url = f["downloads"].as_array().and_then(|a| a.iter().filter_map(Value::as_str).find(|u| allowed_mrpack_url(u)));
        let Some(url) = url else {
            missing.push(format!("{path} (download host not allowed)"));
            continue;
        };
        let sha1 = f["hashes"]["sha1"].as_str().map(String::from);
        if sha1.is_none() {
            missing.push(format!("{path} (no checksum)"));
            continue;
        }
        downloads.push(Download::new(url, inst.join(rel), sha1, f["fileSize"].as_u64()));
    }
    let total = downloads.len();
    emit(&app, "download", 0, total, &name);
    let tick = {
        let app = app.clone();
        let name = name.clone();
        Arc::new(move |p: BatchProgress| emit(&app, "download", p.files_done, p.files_total.max(total), &name))
            as Arc<dyn Fn(BatchProgress) + Send + Sync>
    };
    let cancel = Arc::new(AtomicBool::new(false));
    if let Err(e) = net::run_batch(downloads, true, 8, cancel, tick).await {
        let _ = std::fs::remove_dir_all(&inst);
        return Err(e);
    }
    emit(&app, "overrides", total, total, &name);
    extract_overrides(&mut zip, "overrides", &inst)?;
    extract_overrides(&mut zip, "client-overrides", &inst)?;
    profile.own_fabric_api = has_fabric_api(&inst.join("mods"));
    index_pack_mods(&dirs, &profile.id, &pack.version);
    save_profile(&game_dir, &profile)?;
    Ok(ImportResult { profile, files: total, missing })
}

// ---------------------------------------------------------------- CurseForge zip

/// What a downloaded CurseForge file is, judged by its content.
fn classify(bytes: &[u8]) -> Option<&'static str> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let has = |z: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>, n: &str| z.by_name(n).is_ok();
    if has(&mut z, "fabric.mod.json") {
        return Some("mods");
    }
    if has(&mut z, "META-INF/mods.toml") || has(&mut z, "META-INF/neoforge.mods.toml") || has(&mut z, "mcmod.info") {
        return None; // Forge / NeoForge mod: does not run on Fabric
    }
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index(i).ok().map(|e| e.name().to_string())).collect();
    if names.iter().any(|n| n.starts_with("shaders/")) {
        return Some("shaderpacks");
    }
    if names.iter().any(|n| n == "pack.mcmeta") {
        return Some("resourcepacks");
    }
    if names.iter().any(|n| n.ends_with(".class")) {
        return Some("mods");
    }
    None
}

async fn cf_download(project: u64, file: u64) -> Result<(String, Vec<u8>)> {
    let url = format!("https://www.curseforge.com/api/v1/mods/{project}/files/{file}/download");
    let r = net::client().get(&url).send().await?;
    if !r.status().is_success() {
        return Err(msg(format!("HTTP {}", r.status().as_u16())));
    }
    let final_url = r.url().clone();
    let host = final_url.host_str().unwrap_or("").to_string();
    if !(host.ends_with("forgecdn.net") || host.ends_with("curseforge.com")) {
        return Err(msg(format!("unexpected download host {host}")));
    }
    let name = final_url
        .path_segments()
        .and_then(|s| s.last())
        .map(|s| urlencoding::decode(s).map(|c| c.into_owned()).unwrap_or_else(|_| s.to_string()))
        .unwrap_or_default();
    let bytes = r.bytes().await?.to_vec();
    if bytes.len() < 22 || &bytes[..2] != b"PK" {
        return Err(msg("not a jar/zip file"));
    }
    Ok((name, bytes))
}

async fn import_curseforge(
    app: AppHandle,
    cat: Catalog,
    game_dir: String,
    mut zip: zip::ZipArchive<std::fs::File>,
    manifest: &[u8],
) -> Result<ImportResult> {
    let v: Value = serde_json::from_slice(manifest).map_err(|_| msg("manifest.json is damaged."))?;
    if v["manifestType"].as_str().unwrap_or("minecraftModpack") != "minecraftModpack" {
        return Err(msg("This zip is not a CurseForge modpack."));
    }
    let mc = v["minecraft"]["version"].as_str().ok_or_else(|| msg("The modpack does not say its Minecraft version."))?.to_string();
    let loaders = v["minecraft"]["modLoaders"].as_array().cloned().unwrap_or_default();
    let loader_id = loaders
        .iter()
        .find(|l| l["primary"].as_bool() == Some(true))
        .or_else(|| loaders.first())
        .and_then(|l| l["id"].as_str())
        .unwrap_or("")
        .to_string();
    let Some(loader) = loader_id.strip_prefix("fabric-") else {
        let what = loader_id.split('-').next().filter(|s| !s.is_empty()).unwrap_or("another loader");
        return Err(msg(format!("This modpack needs {what}. Only Fabric modpacks can be imported.")));
    };
    let client = pick_client(&cat, &mc)?;
    let name = v["name"].as_str().unwrap_or("Modpack").to_string();
    let pack = PackInfo { name: name.clone(), version: v["version"].as_str().unwrap_or("").into(), format: "curseforge".into() };
    let mut profile = new_profile(&name, client, &mc, Some(loader.to_string()), pack.clone());
    let dirs = GameDirs::new(&game_dir);
    let inst = dirs.instance(&profile.id);
    std::fs::create_dir_all(&inst)?;
    log::info!("import CurseForge pack '{name}' for {mc} as {} ({client})", profile.id);

    let files: Vec<(u64, u64, bool)> = v["files"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|f| Some((f["projectID"].as_u64()?, f["fileID"].as_u64()?, f["required"].as_bool().unwrap_or(true))))
        .collect();
    let total = files.len();
    emit(&app, "download", 0, total, &name);
    let mut done = 0usize;
    let mut missing = Vec::new();
    let mut stream = futures_util::stream::iter(files.into_iter().map(|(p, f, req)| async move { (p, f, req, cf_download(p, f).await) }))
        .buffer_unordered(6);
    while let Some((p, f, required, r)) = stream.next().await {
        done += 1;
        emit(&app, "download", done, total, &name);
        match r {
            Ok((fname, bytes)) => {
                let Some(fname) = mods::safe_file(&fname).ok().or_else(|| {
                    // resource packs / shaders are zips
                    let n = fname.trim();
                    (n.to_lowercase().ends_with(".zip") && !n.contains(['/', '\\', ':']) && !n.starts_with('.')).then(|| n.to_string())
                }) else {
                    missing.push(format!("project {p} file {f} (odd file name)"));
                    continue;
                };
                match classify(&bytes) {
                    Some(folder) => {
                        let dir = inst.join(folder);
                        std::fs::create_dir_all(&dir)?;
                        std::fs::write(dir.join(&fname), &bytes)?;
                    }
                    None => missing.push(format!("{fname} (not a Fabric mod)")),
                }
            }
            Err(e) => {
                log::warn!("CurseForge project {p} file {f}: {e}");
                if required {
                    missing.push(format!("CurseForge project {p}, file {f} ({e})"));
                }
            }
        }
    }
    let overrides = v["overrides"].as_str().unwrap_or("overrides").to_string();
    emit(&app, "overrides", total, total, &name);
    extract_overrides(&mut zip, &overrides, &inst)?;
    profile.own_fabric_api = has_fabric_api(&inst.join("mods"));
    index_pack_mods(&dirs, &profile.id, &pack.version);
    save_profile(&game_dir, &profile)?;
    Ok(ImportResult { profile, files: total - missing.len().min(total), missing })
}
