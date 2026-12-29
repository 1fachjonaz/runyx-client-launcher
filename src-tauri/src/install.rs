//! Installs and repairs one Minecraft version with Fabric, Fabric API, Java and MLBClient.
//!
//! Order: version files -> game jar and libraries -> assets -> Java -> mods -> finish. The instance is marked
//! complete (instances/<version>/.mlb-install.json) only after every step succeeded and every file was verified;
//! the Play button refuses an instance that is not complete or misses files.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};

use crate::catalog::{self, VersionEntry};
use crate::profiles::Profile;
use crate::error::{msg, Error, Result};
use crate::mojang::{self, JAVA_MANIFEST, VERSION_MANIFEST};
use crate::net::{self, BatchProgress, Download};
use crate::paths::GameDirs;
use crate::loaders;
use crate::perf;
use crate::settings::Settings;

pub const STEPS: u32 = 6;

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub version: String,
    pub phase: String,
    pub step: u32,
    pub steps: u32,
    pub files_done: usize,
    pub files_total: usize,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct InstallState {
    pub complete: bool,
    pub minecraft: String,
    pub loader: String,
    /// vanilla, fabric, quilt, forge or neoforge
    #[serde(default = "crate::loaders::default_kind")]
    pub loader_kind: String,
    pub fabric_api: String,
    /// version of the MLBClient mod
    pub mlbclient: String,
    #[serde(default)]
    pub mlbclient_sha256: String,
    #[serde(default = "default_client")]
    pub client: String,
    pub java_component: String,
    pub installed_at: String,
    /// version and checksum of the installed Runyx Performance (none = not installed)
    #[serde(default)]
    pub performance: Option<String>,
    #[serde(default)]
    pub performance_sha256: Option<String>,
}

fn default_client() -> String {
    "mlb".into()
}

pub fn state_path(dirs: &GameDirs, mc: &str) -> PathBuf {
    dirs.instance(mc).join(".mlb-install.json")
}

pub fn read_state(dirs: &GameDirs, mc: &str) -> Option<InstallState> {
    std::fs::read_to_string(state_path(dirs, mc)).ok().and_then(|t| serde_json::from_str(&t).ok())
}

fn write_state(dirs: &GameDirs, mc: &str, s: &InstallState) -> Result<()> {
    std::fs::create_dir_all(dirs.instance(mc))?;
    std::fs::write(state_path(dirs, mc), serde_json::to_vec_pretty(s)?)?;
    Ok(())
}

/// Runyx Performance was removed from a profile: the state must say so, everything else stays installed.
pub fn forget_performance(dirs: &GameDirs, id: &str) -> Result<()> {
    if let Some(mut s) = read_state(dirs, id) {
        s.performance = None;
        s.performance_sha256 = None;
        write_state(dirs, id, &s)?;
    }
    Ok(())
}

/// What an installation needs from the running launcher; the automated tests bring their own.
pub struct Host {
    /// folder with the bundled jars
    pub resources: PathBuf,
    pub progress: Box<dyn Fn(Progress) + Send + Sync>,
}

impl Host {
    pub fn of(app: &AppHandle) -> Host {
        let app = app.clone();
        Host {
            resources: catalog::resource_dir(&app),
            progress: Box::new(move |p| {
                let _ = app.emit("install-progress", p);
            }),
        }
    }
}

fn emit(host: &Host, mc: &str, phase: &str, step: u32, p: BatchProgress) {
    (host.progress)(
        Progress {
            version: mc.to_string(),
            phase: phase.to_string(),
            step,
            steps: STEPS,
            files_done: p.files_done,
            files_total: p.files_total,
            bytes_done: p.bytes_done,
            bytes_total: p.bytes_total,
        },
    );
}

fn read_json(path: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(path)?;
    Ok(serde_json::from_str(&text)?)
}

/// Downloads (or re-checks) the vanilla version file and returns it.
async fn vanilla_json(dirs: &GameDirs, mc: &str, cancel: &Arc<AtomicBool>) -> Result<Value> {
    let manifest: Value = net::get_json(VERSION_MANIFEST).await?;
    let entry = manifest
        .get("versions")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find(|v| v.get("id").and_then(Value::as_str) == Some(mc)))
        .ok_or_else(|| msg(format!("Mojang does not list Minecraft {mc}")))?;
    let url = entry.get("url").and_then(Value::as_str).unwrap_or_default();
    let d = Download::new(
        url,
        dirs.version_dir(mc).join(format!("{mc}.json")),
        entry.get("sha1").and_then(Value::as_str).map(String::from),
        None,
    );
    if !net::is_valid(&d, true).await {
        net::fetch(&d, cancel, &Default::default()).await?;
    }
    read_json(&d.path)
}

/// Every file of the game itself: client jar, libraries (vanilla + Fabric), log config, asset index.
fn game_files(dirs: &GameDirs, mc: &str, vanilla: &Value, loader: &Value) -> Result<(Vec<Download>, Vec<(Download, Vec<String>)>)> {
    let feats = mojang::features(true);
    let mut files = Vec::new();
    let client = vanilla.pointer("/downloads/client").ok_or_else(|| msg("Version file has no client download"))?;
    files.push(Download::new(
        client.get("url").and_then(Value::as_str).unwrap_or_default(),
        dirs.version_dir(mc).join(format!("{mc}.jar")),
        client.get("sha1").and_then(Value::as_str).map(String::from),
        client.get("size").and_then(Value::as_u64),
    ));
    let fab = mojang::libraries(loader, &dirs.libraries(), &feats);
    let van = mojang::libraries(vanilla, &dirs.libraries(), &feats);
    files.extend(fab.classpath);
    files.extend(van.classpath);
    if let Some(log) = vanilla.pointer("/logging/client/file") {
        let id = log.get("id").and_then(Value::as_str).unwrap_or("client.xml");
        files.push(Download::new(
            log.get("url").and_then(Value::as_str).unwrap_or_default(),
            dirs.assets().join("log_configs").join(id),
            log.get("sha1").and_then(Value::as_str).map(String::from),
            log.get("size").and_then(Value::as_u64),
        ));
    }
    let mut natives = fab.natives;
    natives.extend(van.natives);
    for (d, _) in &natives {
        files.push(d.clone());
    }
    files.dedup_by(|a, b| a.path == b.path);
    Ok((files, natives))
}

fn asset_index_download(dirs: &GameDirs, vanilla: &Value) -> Result<Download> {
    let ai = vanilla.get("assetIndex").ok_or_else(|| msg("Version file has no asset index"))?;
    let id = ai.get("id").and_then(Value::as_str).unwrap_or("legacy");
    Ok(Download::new(
        ai.get("url").and_then(Value::as_str).unwrap_or_default(),
        dirs.assets().join("indexes").join(format!("{id}.json")),
        ai.get("sha1").and_then(Value::as_str).map(String::from),
        ai.get("size").and_then(Value::as_u64),
    ))
}

pub fn java_component(vanilla: &Value) -> String {
    vanilla
        .pointer("/javaVersion/component")
        .and_then(Value::as_str)
        .unwrap_or("java-runtime-delta")
        .to_string()
}

async fn java_files(dirs: &GameDirs, component: &str) -> Result<(Vec<Download>, Vec<(PathBuf, String)>)> {
    let all: Value = net::get_json(JAVA_MANIFEST).await?;
    let platform = mojang::java_platform();
    let info = all
        .pointer(&format!("/{platform}/{component}/0/manifest"))
        .ok_or_else(|| msg(format!("Mojang offers no Java ({component}) for this computer ({platform})")))?;
    let url = info.get("url").and_then(Value::as_str).unwrap_or_default();
    let manifest: Value = net::get_json(url).await?;
    let base = dirs.runtime().join(component);
    let mut files = Vec::new();
    let mut links = Vec::new();
    if let Some(Value::Object(map)) = manifest.get("files") {
        for (path, f) in map {
            match f.get("type").and_then(Value::as_str) {
                Some("file") => {
                    let raw = f.pointer("/downloads/raw");
                    if let Some(raw) = raw {
                        let mut d = Download::new(
                            raw.get("url").and_then(Value::as_str).unwrap_or_default(),
                            base.join(path),
                            raw.get("sha1").and_then(Value::as_str).map(String::from),
                            raw.get("size").and_then(Value::as_u64),
                        );
                        d.executable = f.get("executable").and_then(Value::as_bool).unwrap_or(false);
                        files.push(d);
                    }
                }
                Some("directory") => {
                    std::fs::create_dir_all(base.join(path))?;
                }
                Some("link") => {
                    if let Some(target) = f.get("target").and_then(Value::as_str) {
                        links.push((base.join(path), target.to_string()));
                    }
                }
                _ => {}
            }
        }
    }
    Ok((files, links))
}

fn fabric_api_url(version: &str) -> String {
    let v = urlencoding::encode(version);
    format!("https://maven.fabricmc.net/net/fabricmc/fabric-api/fabric-api/{v}/fabric-api-{v}.jar")
}

fn mods_dir(dirs: &GameDirs, mc: &str) -> PathBuf {
    dirs.instance(mc).join("mods")
}

/// Removes MLBClient / Fabric API jars of other versions (and old QuickClient jars), so only matching builds stay. A modpack that
/// brings its own Fabric API keeps it (`keep_api`).
fn clean_old_mods(dir: &Path, keep: &[&str], keep_api: bool) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for e in read.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let ours = catalog::is_client_jar(&name) || (!keep_api && name.starts_with("fabric-api-"));
        if ours && name.ends_with(".jar") && !keep.iter().any(|k| k.eq_ignore_ascii_case(&name)) {
            log::info!("removing old mod {}", e.path().display());
            let _ = std::fs::remove_file(e.path());
        }
    }
}

fn extract_natives(dirs: &GameDirs, mc: &str, natives: &[(Download, Vec<String>)]) -> Result<()> {
    let out = dirs.natives(mc);
    let _ = std::fs::remove_dir_all(&out);
    std::fs::create_dir_all(&out)?;
    for (d, exclude) in natives {
        let file = std::fs::File::open(&d.path)?;
        let mut zip = zip::ZipArchive::new(file)?;
        for i in 0..zip.len() {
            let mut entry = zip.by_index(i)?;
            let name = entry.name().to_string();
            if entry.is_dir() || exclude.iter().any(|x| name.starts_with(x.as_str())) || name.contains("..") {
                continue;
            }
            let target = out.join(&name);
            if let Some(p) = target.parent() {
                std::fs::create_dir_all(p)?;
            }
            let mut f = std::fs::File::create(target)?;
            std::io::copy(&mut entry, &mut f)?;
        }
    }
    Ok(())
}

/// Installs, updates (install again) or repairs (`deep` = re-check every SHA1) a version.
pub async fn install(
    host: Arc<Host>,
    settings: Settings,
    entry: VersionEntry,
    profile: Profile,
    deep: bool,
    cancel: Arc<AtomicBool>,
) -> Result<()> {
    let mc = entry.minecraft.clone();
    let inst = profile.id.clone();
    let client = profile.client.clone();
    let name = catalog::client_name(&client);
    let kind = profile.loader_kind.clone();
    loaders::check(&kind)?;
    let with_client = loaders::runs_client(&kind);
    let build = entry.build(&client).cloned();
    if with_client && build.is_none() {
        return Err(msg(format!("There is no {name} build for Minecraft {mc} yet")));
    }
    if entry.loader.is_empty() && kind != "vanilla" {
        return Err(msg(format!("No {} version was chosen for this profile. Create it again.", loaders::title(&kind))));
    }
    let dirs = GameDirs::new(&settings.game_dir);
    std::fs::create_dir_all(dirs.instance(&inst))
        .map_err(|e| msg(format!("Cannot write to the game folder {}: {e}", settings.game_dir)))?;
    log::info!(
        "install profile {inst} (mc {mc}, {kind} {}, client {}, deep={deep})",
        entry.loader,
        build.as_ref().filter(|_| with_client).map(|b| b.version.as_str()).unwrap_or("none")
    );

    // mark as incomplete first: an interrupted install can never be launched
    let mut state = read_state(&dirs, &inst).unwrap_or_default();
    state.complete = false;
    write_state(&dirs, &inst, &state)?;

    let tick = |phase: &'static str, step: u32| {
        let host = host.clone();
        let inst = inst.clone();
        Arc::new(move |p: BatchProgress| emit(&host, &inst, phase, step, p)) as Arc<dyn Fn(BatchProgress) + Send + Sync>
    };

    // 1. version files
    emit(&host, &inst, "meta", 1, BatchProgress::default());
    let vanilla = vanilla_json(&dirs, &mc, &cancel).await?;
    // Forge and NeoForge need Java and the finished game first; their part comes in step 5
    let mut loader = match kind.as_str() {
        "fabric" | "quilt" => loaders::meta_json(&dirs, &kind, &mc, &entry.loader).await?,
        "vanilla" => loaders::read(&dirs, &kind, &mc, &vanilla)?,
        _ => Value::Null,
    };
    let index_dl = asset_index_download(&dirs, &vanilla)?;
    net::run_batch(vec![index_dl.clone()], true, 1, cancel.clone(), tick("meta", 1)).await?;

    // 2. game jar + libraries
    let (files, natives) = game_files(&dirs, &mc, &vanilla, &loader)?;
    net::run_batch(files, deep, 8, cancel.clone(), tick("libraries", 2)).await?;

    // 3. assets
    let index = read_json(&index_dl.path)?;
    let objects = mojang::asset_objects(&index, &dirs.assets());
    net::run_batch(objects, deep, 16, cancel.clone(), tick("assets", 3)).await?;

    // 4. Java (skipped when the player chose an own Java)
    let component = java_component(&vanilla);
    let mut java = PathBuf::from(settings.java_path.trim());
    if settings.java_path.trim().is_empty() {
        let (jfiles, links) = java_files(&dirs, &component).await?;
        net::run_batch(jfiles, deep, 12, cancel.clone(), tick("java", 4)).await?;
        #[cfg(unix)]
        for (path, target) in links {
            if !path.exists() {
                if let Some(p) = path.parent() {
                    let _ = std::fs::create_dir_all(p);
                }
                let _ = std::os::unix::fs::symlink(target, &path);
            }
        }
        #[cfg(not(unix))]
        let _ = links;
        java = mojang::runtime_java(&dirs.runtime().join(&component));
        if !java.is_file() {
            return Err(msg("Java was downloaded but the java program is missing. Press Repair."));
        }
    } else {
        emit(&host, &inst, "java", 4, BatchProgress::default());
    }

    // 5. the loader's own installer, then our mods: Fabric API (Fabric maven, unless a modpack brought its own), Runyx
    //    Client and Runyx Performance (bundled or by URL), all verified
    if loaders::uses_installer(&kind) {
        emit(&host, &inst, "loader", 5, BatchProgress::default());
        loader = loaders::run_installer(&dirs, &kind, &mc, &entry.loader, &java, deep, &cancel).await?;
        let (files, _) = game_files(&dirs, &mc, &json!({"downloads": {"client": vanilla.pointer("/downloads/client")}}), &loader)?;
        net::run_batch(files, deep, 8, cancel.clone(), tick("loader", 5)).await?;
        loaders::game_jar(&dirs, &kind, &mc, &loaders::version_id(&kind, &mc, &entry.loader))?;
    }
    emit(&host, &inst, "mods", 5, BatchProgress::default());
    let mods = mods_dir(&dirs, &inst);
    std::fs::create_dir_all(&mods)?;
    let mut performance = None;
    if let (true, Some(build)) = (with_client, &build) {
        let api_file = format!("fabric-api-{}.jar", entry.fabric_api);
        if !profile.own_fabric_api {
            let api_sha1 = net::get_text(&format!("{}.sha1", fabric_api_url(&entry.fabric_api)))
                .await
                .map_err(|e| msg(format!("Fabric API {} could not be downloaded: {e}", entry.fabric_api)))?;
            let api = Download::new(
                fabric_api_url(&entry.fabric_api),
                mods.join(&api_file),
                Some(api_sha1.trim().chars().take(40).collect()),
                None,
            );
            net::run_batch(vec![api], deep, 1, cancel.clone(), tick("mods", 5)).await?;
        }
        install_client_mod(&host, name, catalog::bundled_folder(&client), &mods, build, &cancel).await?;
        performance = match perf::select(&entry, &profile, &kind) {
            perf::Selection::Install(b) => {
                install_client_mod(&host, perf::NAME, perf::BUNDLED, &mods, b, &cancel).await?;
                perf::remove_except(&mods, Some(&b.file));
                perf::require_file(&mods.join(&b.file))?;
                log::info!("{} {} installed into {inst}", perf::NAME, b.version);
                Some(b.clone())
            }
            perf::Selection::Unavailable(why) => {
                // not an error: the profile works without it, and the profile page shows the reason
                log::warn!("{why}");
                perf::remove_except(&mods, None);
                None
            }
            perf::Selection::Off => {
                perf::remove_except(&mods, None);
                None
            }
        };
        clean_old_mods(&mods, &[&api_file.to_lowercase(), &build.file.to_lowercase()], profile.own_fabric_api);
    }

    // 6. finish
    emit(&host, &inst, "finish", 6, BatchProgress::default());
    if !natives.is_empty() {
        extract_natives(&dirs, &inst, &natives)?;
    } else {
        std::fs::create_dir_all(dirs.natives(&inst))?;
    }
    state = InstallState {
        complete: true,
        minecraft: mc.clone(),
        loader: entry.loader.clone(),
        loader_kind: kind.clone(),
        fabric_api: if with_client { entry.fabric_api.clone() } else { String::new() },
        mlbclient: build.as_ref().filter(|_| with_client).map(|b| b.version.clone()).unwrap_or_default(),
        mlbclient_sha256: build.as_ref().filter(|_| with_client).map(|b| b.sha256.to_lowercase()).unwrap_or_default(),
        client: client.clone(),
        java_component: component,
        installed_at: chrono::Local::now().to_rfc3339(),
        performance: performance.as_ref().map(|b| b.version.clone()),
        performance_sha256: performance.as_ref().map(|b| b.sha256.to_lowercase()),
    };
    write_state(&dirs, &inst, &state)?;
    log::info!("install {inst} complete");
    Ok(())
}

/// Installs one of our own jars (bundled with the launcher or by URL): copy next to the target, check, then rename.
async fn install_client_mod(
    host: &Host,
    name: &str,
    folder: &str,
    mods: &Path,
    build: &catalog::ModBuild,
    cancel: &Arc<AtomicBool>,
) -> Result<()> {
    let target = mods.join(&build.file);
    if target.is_file() && net::sha256_file(&target).await?.eq_ignore_ascii_case(&build.sha256) {
        return Ok(());
    }
    let tmp = target.with_extension("jar.part");
    if let Some(url) = &build.url {
        let d = Download::new(url.clone(), tmp.clone(), None, if build.size > 0 { Some(build.size) } else { None });
        net::fetch(&d, cancel, &Default::default()).await?;
    } else {
        let src = catalog::bundled_path(&host.resources, folder, build);
        std::fs::copy(&src, &tmp).map_err(|e| {
            msg(format!("The {name} build {} is missing from the launcher ({e}). Reinstall the launcher.", build.file))
        })?;
    }
    let actual = net::sha256_file(&tmp).await?;
    if !actual.eq_ignore_ascii_case(&build.sha256) {
        let _ = std::fs::remove_file(&tmp);
        return Err(msg(format!("{name} {} failed the checksum test. It was not installed.", build.version)));
    }
    std::fs::rename(&tmp, &target)?;
    Ok(())
}

#[derive(Clone, Debug, Serialize)]
pub struct VersionStatus {
    /// profile id
    pub id: String,
    pub minecraft: String,
    pub client: String,
    /// "unavailable" (no MLBClient build), "not_installed", "incomplete", "update", "ready"
    pub status: String,
    pub installed: Option<InstallState>,
    pub problems: Vec<String>,
}

/// Fast check without network: is everything the game needs present with the right size?
pub fn check(settings: &Settings, entry: &VersionEntry, profile: &Profile) -> VersionStatus {
    let mc = entry.minecraft.clone();
    let dirs = GameDirs::new(&settings.game_dir);
    let state = read_state(&dirs, &profile.id);
    let mut problems = Vec::new();
    let with_client = loaders::runs_client(&profile.loader_kind);
    let status = if with_client && entry.build(&profile.client).is_none() {
        "unavailable"
    } else {
        match &state {
            None => "not_installed",
            Some(s) if !s.complete => {
                problems.push("the last installation did not finish".into());
                "incomplete"
            }
            Some(s) => {
                problems = missing_files(&dirs, settings, entry, profile, s);
                let (perf_problems, perf_update) = perf::check(&dirs, entry, profile, s);
                problems.extend(perf_problems);
                // the client only counts where it can run
                let client_old = with_client
                    && entry.build(&profile.client).is_some_and(|b| {
                        s.fabric_api != entry.fabric_api || s.mlbclient != b.version || !s.mlbclient_sha256.eq_ignore_ascii_case(&b.sha256)
                    });
                if !problems.is_empty() {
                    "incomplete"
                } else if s.client != profile.client || s.loader_kind != profile.loader_kind || s.loader != entry.loader || client_old || perf_update {
                    "update"
                } else {
                    "ready"
                }
            }
        }
    };
    VersionStatus {
        id: profile.id.clone(),
        minecraft: mc,
        client: profile.client.clone(),
        status: status.into(),
        installed: state,
        problems,
    }
}

fn missing_files(dirs: &GameDirs, settings: &Settings, entry: &VersionEntry, profile: &Profile, state: &InstallState) -> Vec<String> {
    let mc = &entry.minecraft;
    let mut problems = Vec::new();
    let vanilla = match read_json(&dirs.version_dir(mc).join(format!("{mc}.json"))) {
        Ok(v) => v,
        Err(_) => return vec!["Minecraft version file is missing".into()],
    };
    let kind = &state.loader_kind;
    let loader = match loaders::read(dirs, kind, &loaders::version_id(kind, mc, &state.loader), &vanilla) {
        Ok(v) => v,
        Err(_) => return vec![format!("{} version file is missing", loaders::title(kind))],
    };
    let mut files = match game_files(dirs, mc, &vanilla, &loader) {
        Ok((f, _)) => f,
        Err(e) => return vec![e.to_string()],
    };
    if let Ok(index_dl) = asset_index_download(dirs, &vanilla) {
        match read_json(&index_dl.path) {
            Ok(index) => files.extend(mojang::asset_objects(&index, &dirs.assets())),
            Err(_) => problems.push("Asset index is missing".into()),
        }
    }
    let mut missing = 0;
    for d in &files {
        let ok = std::fs::metadata(&d.path).map(|m| d.size.filter(|s| *s > 0).map(|s| s == m.len()).unwrap_or(m.is_file())).unwrap_or(false);
        if !ok {
            missing += 1;
        }
    }
    if missing > 0 {
        problems.push(format!("{missing} game file(s) missing or damaged"));
    }
    let mods = mods_dir(dirs, &profile.id);
    let with_client = loaders::runs_client(kind);
    if with_client && !profile.own_fabric_api && !mods.join(format!("fabric-api-{}.jar", state.fabric_api)).is_file() {
        problems.push("Fabric API is missing".into());
    }
    let has_client = std::fs::read_dir(&mods)
        .map(|r| r.flatten().any(|e| catalog::is_client_jar(&e.file_name().to_string_lossy())))
        .unwrap_or(false);
    if with_client && !has_client {
        problems.push(format!("{} is missing", catalog::client_name(&profile.client)));
    }
    if settings.java_path.trim().is_empty() {
        let java = mojang::runtime_java(&dirs.runtime().join(&state.java_component));
        if !java.is_file() {
            problems.push("Java is missing".into());
        }
    }
    problems
}

/// Removes what the launcher installed into an instance (MLBClient, Fabric API, natives, install state). Worlds,
/// screenshots, options and other mods stay; shared Minecraft files stay for the other versions.
pub fn uninstall(settings: &Settings, mc: &str) -> Result<()> {
    let dirs = GameDirs::new(&settings.game_dir);
    let _ = std::fs::remove_file(state_path(&dirs, mc));
    clean_old_mods(&mods_dir(&dirs, mc), &[], false);
    perf::remove_except(&mods_dir(&dirs, mc), None);
    let _ = std::fs::remove_dir_all(dirs.natives(mc));
    if dirs.instance(mc).exists() {
        Ok(())
    } else {
        Err(Error::Msg("Not installed".into()))
    }
}
