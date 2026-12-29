//! MLBClient Launcher: Tauri commands used by the interface. All work happens in the modules; the commands
//! only check input, keep the shared state and turn errors into player-readable messages.

mod auth;
mod catalog;
mod content;
mod error;
mod extras;
mod install;
mod launch;
mod loaders;
mod logger;
mod modpack;
pub mod media;
mod mods;
mod mojang;
mod net;
mod paths;
mod perf;
mod profiles;
#[cfg(test)]
mod realtest;
mod settings;
mod shop;
mod system;

use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Manager, State};
use tauri_plugin_opener::OpenerExt;

use error::{msg, Result};
use settings::Settings;

#[derive(Default)]
struct AppState {
    catalog: tokio::sync::Mutex<Option<catalog::Catalog>>,
    installing: Mutex<HashMap<String, Arc<AtomicBool>>>,
    running: Mutex<HashSet<String>>,
    login: Mutex<Option<(auth::DeviceCode, Arc<AtomicBool>)>>,
}

async fn get_catalog(app: &AppHandle, state: &AppState) -> Result<catalog::Catalog> {
    let mut guard = state.catalog.lock().await;
    if guard.is_none() {
        *guard = Some(catalog::load(app).await?);
    }
    Ok(guard.clone().unwrap())
}

#[derive(Serialize)]
struct AppInfo {
    version: String,
    os: String,
    launcher_dir: String,
    total_ram_mb: u64,
    catalog_source: String,
    dev_offline: bool,
}

#[tauri::command]
async fn app_info(app: AppHandle, state: State<'_, AppState>) -> Result<AppInfo> {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let cat = get_catalog(&app, &state).await?;
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").into(),
        os: format!("{} {}", std::env::consts::OS, std::env::consts::ARCH),
        launcher_dir: paths::launcher_dir().to_string_lossy().into_owned(),
        total_ram_mb: sys.total_memory() / 1024 / 1024,
        catalog_source: cat.source,
        dev_offline: auth::dev_offline_session().is_some(),
    })
}

#[tauri::command]
fn get_settings() -> Settings {
    Settings::load()
}

#[tauri::command]
fn save_settings(mut settings: Settings) -> Result<Settings> {
    let dir = std::path::PathBuf::from(settings.game_dir.trim());
    if !dir.is_absolute() {
        return Err(msg("The game folder must be a full path (for example C:\\Games\\RunyxClient)."));
    }
    std::fs::create_dir_all(&dir).map_err(|e| msg(format!("The game folder cannot be created: {e}")))?;
    let probe = dir.join(".mlb-write-test");
    std::fs::write(&probe, b"ok").map_err(|_| msg("The launcher cannot write to this game folder."))?;
    let _ = std::fs::remove_file(probe);
    settings.game_dir = dir.to_string_lossy().into_owned();
    // a language other than the current one = picked by hand, keep it from now on
    if settings.language != Settings::load().language {
        settings.language_chosen = true;
    }
    settings.save()?;
    Ok(Settings::load())
}

#[tauri::command]
async fn get_catalog_cmd(app: AppHandle, state: State<'_, AppState>) -> Result<catalog::Catalog> {
    get_catalog(&app, &state).await
}

/// The catalog entry for a profile, with the modpack's Fabric loader when it asks for one.
fn profile_entry(cat: &catalog::Catalog, p: &profiles::Profile) -> Result<catalog::VersionEntry> {
    let mut e = cat.entry(&p.minecraft)?.clone();
    match &p.loader {
        Some(l) => e.loader = l.clone(),
        // the catalog only names the Fabric version
        None if p.loader_kind != "fabric" => e.loader = String::new(),
        None => {}
    }
    Ok(e)
}

/// Install state of the default profile of every version a project supports (Versions tab). `client`: always mlb.
#[tauri::command]
async fn version_statuses(app: AppHandle, state: State<'_, AppState>, client: Option<String>) -> Result<Vec<install::VersionStatus>> {
    let cat = get_catalog(&app, &state).await?;
    let s = Settings::load();
    let client = client.unwrap_or_else(|| "mlb".into());
    let list = profiles::load(&s.game_dir);
    Ok(cat
        .versions
        .iter()
        .filter(|e| e.build(&client).is_some())
        .map(|e| {
            let id = profiles::default_id(&client, &e.minecraft);
            let p = list.profiles.iter().find(|p| p.id == id).cloned().unwrap_or(profiles::Profile {
                id,
                name: profiles::default_name(&client, &e.minecraft),
                client: client.clone(),
                minecraft: e.minecraft.clone(),
                loader_kind: crate::loaders::default_kind(),
                loader: None,
                own_fabric_api: false,
                pack: None,
                color: 0,
                created: String::new(),
                last_played: None,
                launch: Default::default(),
                performance: None,
            });
            install::check(&s, e, &p)
        })
        .collect())
}

#[derive(Serialize)]
struct ProfileView {
    #[serde(flatten)]
    profile: profiles::Profile,
    status: install::VersionStatus,
    /// Runyx Performance in this profile (null if the version is unknown)
    perf: Option<perf::Status>,
}

#[derive(Serialize)]
struct ProfilesView {
    selected: Option<String>,
    profiles: Vec<ProfileView>,
}

#[tauri::command]
async fn profiles_list(app: AppHandle, state: State<'_, AppState>) -> Result<ProfilesView> {
    let cat = get_catalog(&app, &state).await?;
    let s = Settings::load();
    let list = profiles::load(&s.game_dir);
    let views = list
        .profiles
        .into_iter()
        .map(|p| {
            let mut perf = None;
            let status = match profile_entry(&cat, &p) {
                Ok(e) => {
                    let st = install::check(&s, &e, &p);
                    perf = Some(perf::status(&paths::GameDirs::new(&s.game_dir), &e, &p, st.installed.as_ref()));
                    st
                }
                Err(e) => install::VersionStatus {
                    id: p.id.clone(),
                    minecraft: p.minecraft.clone(),
                    client: p.client.clone(),
                    status: "unavailable".into(),
                    installed: None,
                    problems: vec![e.to_string()],
                },
            };
            ProfileView { profile: p, status, perf }
        })
        .collect();
    Ok(ProfilesView { selected: list.selected, profiles: views })
}

#[tauri::command]
async fn profile_create(app: AppHandle, state: State<'_, AppState>, name: String, client: String, minecraft: String, color: u8, loader: Option<String>) -> Result<profiles::Profile> {
    let cat = get_catalog(&app, &state).await?;
    let e = cat.entry(&minecraft)?;
    let kind = loader.unwrap_or_else(loaders::default_kind);
    loaders::check(&kind)?;
    // the version is fixed now, so the same profile never changes its loader by itself
    let version = match kind.as_str() {
        "fabric" | "vanilla" => None,
        k => Some(
            loaders::resolve(k, &minecraft, &e.loader)
                .await?
                .ok_or_else(|| msg(format!("{} does not support Minecraft {minecraft} yet.", loaders::title(k))))?
                .version,
        ),
    };
    if loaders::runs_client(&kind) && e.build(&client).is_none() {
        return Err(msg(format!("{} does not support Minecraft {minecraft}.", catalog::client_name(&client))));
    }
    profiles::create(
        &Settings::load().game_dir,
        profiles::Profile {
            id: String::new(),
            name,
            client,
            minecraft,
            loader_kind: kind,
            loader: version,
            own_fabric_api: false,
            pack: None,
            color: color % 8,
            created: String::new(),
            last_played: None,
            launch: Default::default(),
            performance: Some(true),
        },
    )
}

/// The five modloaders for one Minecraft version, for the profile dialog.
#[tauri::command]
async fn loader_options(app: AppHandle, state: State<'_, AppState>, minecraft: String) -> Result<Vec<loaders::LoaderOption>> {
    let cat = get_catalog(&app, &state).await?;
    let fabric = cat.entry(&minecraft)?.loader.clone();
    Ok(loaders::options(&minecraft, &fabric).await)
}

#[tauri::command]
async fn profile_update(app: AppHandle, state: State<'_, AppState>, id: String, name: String, client: String, minecraft: String, color: u8) -> Result<profiles::Profile> {
    let cat = get_catalog(&app, &state).await?;
    if cat.entry(&minecraft)?.build(&client).is_none() {
        return Err(msg(format!("{} does not support Minecraft {minecraft}.", catalog::client_name(&client))));
    }
    if state.running.lock().unwrap().contains(&id) || state.installing.lock().unwrap().contains_key(&id) {
        return Err(msg("Close Minecraft and wait for the installation first."));
    }
    profiles::update(&Settings::load().game_dir, &id, &name, color, &client, &minecraft)
}

#[tauri::command]
fn profile_delete(state: State<'_, AppState>, id: String, files: bool) -> Result<()> {
    if state.running.lock().unwrap().contains(&id) || state.installing.lock().unwrap().contains_key(&id) {
        return Err(msg("Close Minecraft and wait for the installation first."));
    }
    profiles::delete(&Settings::load().game_dir, &id, files)
}

#[tauri::command]
fn profile_set_launch(state: State<'_, AppState>, id: String, launch: profiles::LaunchOverrides) -> Result<profiles::Profile> {
    if state.running.lock().unwrap().contains(&id) {
        return Err(msg("Close Minecraft first."));
    }
    profiles::set_launch(&Settings::load().game_dir, &id, launch)
}

/// Runyx Performance on or off. On: the interface starts the installation afterwards.
#[tauri::command]
fn profile_set_performance(state: State<'_, AppState>, id: String, on: bool) -> Result<profiles::Profile> {
    if state.running.lock().unwrap().contains(&id) || state.installing.lock().unwrap().contains_key(&id) {
        return Err(msg("Close Minecraft and wait for the installation first."));
    }
    perf::set(&Settings::load().game_dir, &id, on)
}

#[tauri::command]
fn profile_duplicate(state: State<'_, AppState>, id: String, name: String) -> Result<profiles::Profile> {
    if state.running.lock().unwrap().contains(&id) || state.installing.lock().unwrap().contains_key(&id) {
        return Err(msg("Close Minecraft and wait for the installation first."));
    }
    profiles::duplicate(&Settings::load().game_dir, &id, &name)
}

#[tauri::command]
fn profile_select(id: String) -> Result<()> {
    profiles::select(&Settings::load().game_dir, &id)
}

#[tauri::command]
fn profile_folder(app: AppHandle, id: String) -> Result<()> {
    mods::check_mc(&id)?;
    let d = paths::GameDirs::new(&Settings::load().game_dir).instance(&id);
    std::fs::create_dir_all(&d)?;
    app.opener().open_path(d.to_string_lossy(), None::<&str>).map_err(|e| msg(e.to_string()))
}

#[tauri::command]
async fn modpack_import(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<modpack::ImportResult> {
    let cat = get_catalog(&app, &state).await?;
    let r = modpack::import(app.clone(), cat, Settings::load().game_dir, std::path::PathBuf::from(path)).await;
    if let Err(e) = &r {
        log::error!("modpack import failed: {e}");
    }
    r
}

/// Versions tab: installs the default profile of a project + version (created if needed).
#[tauri::command]
async fn install_version(app: AppHandle, state: State<'_, AppState>, version: String, client: Option<String>, repair: bool) -> Result<()> {
    let client = client.unwrap_or_else(|| "mlb".into());
    let p = profiles::ensure_default(&Settings::load().game_dir, &client, &version)?;
    profile_install(app, state, p.id, repair).await
}

#[tauri::command]
async fn profile_install(app: AppHandle, state: State<'_, AppState>, id: String, repair: bool) -> Result<()> {
    let cat = get_catalog(&app, &state).await?;
    let s = Settings::load();
    let profile = profiles::get(&s.game_dir, &id)?;
    let entry = profile_entry(&cat, &profile)?;
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut map = state.installing.lock().unwrap();
        if map.contains_key(&id) {
            return Err(msg("This profile is already being installed."));
        }
        if state.running.lock().unwrap().contains(&id) {
            return Err(msg("Close Minecraft first."));
        }
        map.insert(id.clone(), cancel.clone());
    }
    let r = install::install(Arc::new(install::Host::of(&app)), s, entry, profile, repair, cancel).await;
    state.installing.lock().unwrap().remove(&id);
    if let Err(e) = &r {
        log::error!("install {id} failed: {e}");
    }
    r
}

#[tauri::command]
fn cancel_install(state: State<'_, AppState>, version: String) {
    if let Some(c) = state.installing.lock().unwrap().get(&version) {
        c.store(true, Ordering::Relaxed);
    }
}

/// Removes the launcher-installed files of a profile (id); worlds, options and own mods stay.
#[tauri::command]
fn uninstall_version(state: State<'_, AppState>, version: String) -> Result<()> {
    if state.running.lock().unwrap().contains(&version) {
        return Err(msg("Close Minecraft first."));
    }
    install::uninstall(&Settings::load(), &version)
}

#[tauri::command]
fn accounts() -> auth::AccountList {
    auth::load_accounts()
}

#[tauri::command]
async fn login_start(state: State<'_, AppState>) -> Result<auth::DeviceCode> {
    let s = Settings::load();
    let code = auth::start(&s.msa_client_id).await?;
    *state.login.lock().unwrap() = Some((code.clone(), Arc::new(AtomicBool::new(false))));
    Ok(code)
}

#[tauri::command]
async fn login_wait(state: State<'_, AppState>) -> Result<auth::Account> {
    let pending = state.login.lock().unwrap().clone();
    let (code, cancel) = pending.ok_or_else(|| msg("No login in progress."))?;
    let s = Settings::load();
    let r = async {
        let tokens = auth::poll(&s.msa_client_id, &code, &cancel).await?;
        auth::finish_login(tokens).await
    }
    .await;
    *state.login.lock().unwrap() = None;
    if let Err(e) = &r {
        log::warn!("login failed: {e}");
    }
    r
}

#[tauri::command]
fn login_cancel(state: State<'_, AppState>) {
    if let Some((_, cancel)) = state.login.lock().unwrap().as_ref() {
        cancel.store(true, Ordering::Relaxed);
    }
}

#[tauri::command]
fn account_select(uuid: String) -> Result<()> {
    shop::forget();
    auth::select(&uuid)
}

#[tauri::command]
fn account_logout(uuid: String) -> Result<()> {
    shop::forget();
    auth::logout(&uuid)
}

#[tauri::command]
async fn launch_game(app: AppHandle, state: State<'_, AppState>, version: String, server: Option<String>) -> Result<u32> {
    // `version` is the profile id
    if state.running.lock().unwrap().contains(&version) {
        return Err(msg("Minecraft is already running."));
    }
    if state.installing.lock().unwrap().contains_key(&version) {
        return Err(msg("Wait until the installation has finished."));
    }
    let cat = get_catalog(&app, &state).await?;
    let s = Settings::load();
    let profile = profiles::get(&s.game_dir, &version)?;
    let entry = profile_entry(&cat, &profile)?;
    let session = match auth::dev_offline_session() {
        Some(dev) => dev,
        None => {
            let list = auth::load_accounts();
            let uuid = list.selected.ok_or_else(|| msg("Log in with your Microsoft account first."))?;
            auth::session(&s.msa_client_id, &uuid).await?
        }
    };
    // the profile's own memory / Java / resolution / JVM arguments on top of the launcher settings
    let s = profile.launch.apply(&s);
    let mut prepared = launch::prepare(&s, &entry, &profile, &session).await?;
    if let Some(addr) = server.filter(|a| !a.is_empty() && a.len() < 256 && !a.contains(' ')) {
        prepared.args.push("--quickPlayMultiplayer".into());
        prepared.args.push(addr);
    }
    let pid = launch::start(app.clone(), version.clone(), prepared).await?;
    state.running.lock().unwrap().insert(version.clone());
    profiles::touch(&s.game_dir, &version);
    // forget the running flag when the game ends
    let app2 = app.clone();
    let v2 = version.clone();
    tauri::async_runtime::spawn(async move {
        use tauri::Listener;
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let tx = Mutex::new(Some(tx));
        let id = app2.listen("game-exit", move |e| {
            if e.payload().contains(&format!("\"version\":\"{v2}\"")) {
                if let Some(tx) = tx.lock().unwrap().take() {
                    let _ = tx.send(());
                }
            }
        });
        let _ = rx.await;
        app2.unlisten(id);
        app2.state::<AppState>().running.lock().unwrap().remove(&version);
    });
    if !s.keep_open {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.minimize();
        }
    }
    Ok(pid)
}

async fn shop_base(app: &AppHandle, state: &AppState) -> Result<String> {
    let mut cat = get_catalog(app, state).await?;
    if let Ok(u) = std::env::var("MLB_LAUNCHER_DEV_SYNC_URL") {
        cat.sync_url = u; // automated developer tests only
    }
    if cat.sync_url.is_empty() {
        return Err(msg("The shop is not available in this launcher build."));
    }
    Ok(cat.sync_url)
}

fn selected_uuid() -> Result<String> {
    auth::load_accounts().selected.ok_or_else(|| msg("Log in with your Microsoft account first."))
}

#[tauri::command]
async fn shop_info(app: AppHandle, state: State<'_, AppState>) -> Result<shop::ShopInfo> {
    shop::info(&shop_base(&app, &state).await?).await
}

#[tauri::command]
async fn shop_me(app: AppHandle, state: State<'_, AppState>) -> Result<shop::Me> {
    let base = shop_base(&app, &state).await?;
    shop::me(&base, &Settings::load().msa_client_id, &selected_uuid()?).await
}

#[tauri::command]
async fn shop_claim(app: AppHandle, state: State<'_, AppState>) -> Result<shop::ClaimResult> {
    let base = shop_base(&app, &state).await?;
    let r = shop::claim(&base, &Settings::load().msa_client_id, &selected_uuid()?).await;
    if let Ok(c) = &r {
        log::info!("daily reward: +{} (+{} welcome), streak {}", c.reward, c.welcome, c.streak);
    }
    r
}

/// Opens the cosmetics shop on the official website (address from the launcher catalog), signed in when possible.
#[tauri::command]
async fn open_shop(app: AppHandle, state: State<'_, AppState>, path: String) -> Result<()> {
    let website = get_catalog(&app, &state).await?.links.website;
    let s = Settings::load();
    shop::shop_url(&website, &s.language, &path, None)?; // a wrong address is refused before a code is made
    // without a login or without the server the shop still opens; the player can sign in there
    let code = match (shop_base(&app, &state).await, selected_uuid()) {
        (Ok(base), Ok(uuid)) => match shop::web_code(&base, &s.msa_client_id, &uuid).await {
            Ok(c) => Some(c),
            Err(e) => {
                log::warn!("shop opened without sign-in: {e}");
                None
            }
        },
        _ => None,
    };
    let url = shop::shop_url(&website, &s.language, &path, code.as_deref())?;
    app.opener().open_url(url, None::<&str>).map_err(|e| msg(format!("Could not open the link: {e}")))
}

// ---------------------------------------------------------------- home extras

#[tauri::command]
fn playtime() -> HashMap<String, u64> {
    extras::playtime()
}

#[tauri::command]
fn servers_list() -> Vec<extras::Server> {
    extras::servers()
}

#[tauri::command]
fn servers_add(name: String, address: String) -> Result<Vec<extras::Server>> {
    extras::add_server(&name, &address)
}

#[tauri::command]
fn servers_remove(address: String) -> Result<Vec<extras::Server>> {
    extras::remove_server(&address)
}

#[derive(Serialize)]
struct Imported {
    servers: Vec<extras::Server>,
    added: usize,
}

#[tauri::command]
fn servers_import() -> Result<Imported> {
    let (servers, added) = extras::import_servers(&Settings::load().game_dir)?;
    Ok(Imported { servers, added })
}

#[tauri::command]
async fn server_ping(address: String) -> Result<extras::ServerStatus> {
    tauri::async_runtime::spawn_blocking(move || extras::ping(&address)).await.map_err(|e| msg(e.to_string()))
}

#[derive(Serialize)]
struct SkinData {
    url: String,
    variant: String,
    data: String,
}

async fn access_token() -> Result<String> {
    let s = Settings::load();
    let uuid = selected_uuid()?;
    Ok(auth::session(&s.msa_client_id, &uuid).await?.access_token)
}

#[tauri::command]
async fn skin_get() -> Result<SkinData> {
    let token = access_token().await?;
    let info = extras::skin(&token).await?;
    let data = extras::skin_data(&info.url).await;
    Ok(SkinData { url: info.url, variant: info.variant, data })
}

#[tauri::command]
async fn skin_upload(path: String, variant: String) -> Result<SkinData> {
    let png = std::fs::read(&path)?;
    let token = access_token().await?;
    extras::upload_skin(&token, &png, &variant).await?;
    let info = extras::skin(&token).await?;
    let data = extras::skin_data(&info.url).await;
    Ok(SkinData { url: info.url, variant: info.variant, data })
}

#[tauri::command]
async fn skin_reset() -> Result<SkinData> {
    let token = access_token().await?;
    extras::reset_skin(&token).await?;
    let info = extras::skin(&token).await?;
    let data = extras::skin_data(&info.url).await;
    Ok(SkinData { url: info.url, variant: info.variant, data })
}

/// Signed calls of the MLBClient server used by the friend list, presence and the cosmetics locker.
#[tauri::command]
async fn sync_post(app: AppHandle, state: State<'_, AppState>, path: String, body: serde_json::Value) -> Result<serde_json::Value> {
    // owner-only admin calls are deliberately not reachable from the launcher
    // host_invites: worlds friends host and invited this player to (hosting itself happens in the game)
    const ALLOWED: [&str; 12] = ["friends", "friend_add", "friend_remove", "presence", "equip", "my_looks", "history", "creator_set", "creator_me", "host_invites", "gift_status", "gift"];
    if !ALLOWED.contains(&path.as_str()) {
        return Err(msg("Unknown server call."));
    }
    let base = shop_base(&app, &state).await?;
    let s = Settings::load();
    let body = if body.is_object() { body } else { serde_json::json!({}) };
    shop::post(&base, &s.msa_client_id, &selected_uuid()?, &path, body).await
}

#[tauri::command]
fn running_versions(state: State<'_, AppState>) -> Vec<String> {
    state.running.lock().unwrap().iter().cloned().collect()
}

#[tauri::command]
async fn news(app: AppHandle, state: State<'_, AppState>) -> Result<Vec<system::NewsEntry>> {
    let cat = get_catalog(&app, &state).await?;
    system::news(&cat.news_url).await
}

#[tauri::command]
async fn check_update(app: AppHandle, state: State<'_, AppState>) -> Result<Option<system::UpdateInfo>> {
    let cat = get_catalog(&app, &state).await?;
    system::check_update(&cat.update_url).await
}

#[tauri::command]
async fn detect_java() -> Vec<system::JavaInstall> {
    system::detect_java(&Settings::load().game_dir).await
}

#[tauri::command]
async fn java_info(path: String) -> Result<system::JavaInstall> {
    system::java_info(&path).await
}

#[tauri::command]
fn list_logs() -> Vec<String> {
    system::list_logs()
}

#[tauri::command]
fn read_log(name: String, lines: usize) -> Result<String> {
    system::read_log(&name, lines.min(5000))
}

#[tauri::command]
fn open_folder(app: AppHandle, kind: String) -> Result<()> {
    let s = Settings::load();
    let path = match kind.as_str() {
        "logs" => paths::logs_dir(),
        "reports" => paths::launcher_dir().join("reports"),
        "game" => std::path::PathBuf::from(&s.game_dir),
        k if k.starts_with("instance:") => paths::GameDirs::new(&s.game_dir).instance(&k[9..]),
        _ => return Err(msg("unknown folder")),
    };
    std::fs::create_dir_all(&path)?;
    app.opener()
        .open_path(path.to_string_lossy(), None::<&str>)
        .map_err(|e| msg(format!("Could not open the folder: {e}")))
}

#[tauri::command]
fn open_url(app: AppHandle, url: String) -> Result<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(msg("invalid link"));
    }
    app.opener().open_url(url, None::<&str>).map_err(|e| msg(format!("Could not open the link: {e}")))
}

#[tauri::command]
async fn write_report(app: AppHandle, state: State<'_, AppState>, input: system::ReportInput) -> Result<String> {
    let cat = get_catalog(&app, &state).await?;
    let s = Settings::load();
    let statuses: Vec<String> = profiles::load(&s.game_dir)
        .profiles
        .iter()
        .map(|p| match profile_entry(&cat, p) {
            Ok(e) => {
                let st = install::check(&s, &e, p);
                format!("{} ({} {} {}): {} {}", p.id, p.client, p.minecraft, if p.pack.is_some() { "modpack" } else { "" }, st.status, st.problems.join("; "))
            }
            Err(e) => format!("{}: {e}", p.id),
        })
        .collect();
    let context = format!(
        "Catalog: {}\nMemory: {} MB, Java: {}, Resolution: {}x{}, Fullscreen: {}\nVersions:\n  {}\n",
        cat.source,
        s.memory_mb,
        if s.java_path.is_empty() { "recommended" } else { "custom" },
        s.width,
        s.height,
        s.fullscreen,
        statuses.join("\n  ")
    );
    let path = system::write_report(&input, &context)?;
    let _ = app.opener().reveal_item_in_dir(&path);
    Ok(path.to_string_lossy().into_owned())
}

/// Developer self-test (environment variable MLB_LAUNCHER_SELFTEST, e.g. "install:26.2,repair:26.2,launch:26.2"):
/// runs real installs and launches through the same code as the buttons and logs "SELFTEST" lines. Never active
/// in a normal start.
fn selftest(app: AppHandle) {
    let Ok(spec) = std::env::var("MLB_LAUNCHER_SELFTEST") else { return };
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        for step in spec.split(',') {
            let (what, version) = step.split_once(':').unwrap_or((step, ""));
            let state = app.state::<AppState>();
            let started = std::time::Instant::now();
            let r: Result<String> = match what {
                "install" | "repair" => install_version(app.clone(), state.clone(), version.into(), None, what == "repair")
                    .await
                    .map(|_| "ok".into()),
                "pinstall" => profile_install(app.clone(), state.clone(), version.into(), false).await.map(|_| "ok".into()),
                "import" => modpack_import(app.clone(), state.clone(), version.into())
                    .await
                    .map(|r| format!("profile {} ({} {}) files {} missing {:?}", r.profile.id, r.profile.client, r.profile.minecraft, r.files, r.missing)),
                "mods" => mods_list(version.into()).map(|l| l.iter().map(|m| format!("{}{}", m.file, if m.managed { "*" } else { "" })).collect::<Vec<_>>().join(", ")),
                "status" => version_statuses(app.clone(), state.clone(), None)
                    .await
                    .map(|v| v.iter().map(|s| format!("{}={} {:?}", s.minecraft, s.status, s.problems)).collect::<Vec<_>>().join(" | ")),
                "launch" => launch_game(app.clone(), state.clone(), version.into(), None).await.map(|pid| format!("pid {pid}")),
                "wait" => {
                    tokio::time::sleep(std::time::Duration::from_secs(version.parse().unwrap_or(60))).await;
                    Ok("waited".into())
                }
                "corrupt" => {
                    // damage one library file to test the repair
                    let s = Settings::load();
                    let lib = paths::GameDirs::new(&s.game_dir).version_dir(version).join(format!("{version}.jar"));
                    std::fs::write(&lib, b"broken").map(|_| "client jar damaged".to_string()).map_err(Into::into)
                }
                _ => Err(msg("unknown step")),
            };
            log::info!("SELFTEST {step} -> {:?} ({}s)", r, started.elapsed().as_secs());
        }
        log::info!("SELFTEST done");
        app.exit(0);
    });
}


// ---------------------------------------------------------------- extra mods (Modrinth / CurseForge)

#[tauri::command]
async fn mods_search(query: String, minecraft: String, offset: Option<u32>, category: Option<String>, loader: Option<String>) -> Result<mods::SearchPage> {
    mods::search(&query, &minecraft, offset.unwrap_or(0), category.as_deref().unwrap_or(""), loader.as_deref().unwrap_or("fabric")).await
}

#[tauri::command]
async fn mods_install(profile: String, id: String) -> Result<Vec<String>> {
    let s = Settings::load();
    let p = profiles::get(&s.game_dir, &profile)?;
    mods::install(&paths::GameDirs::new(&s.game_dir), &p.id, &p.minecraft, &id, &p.loader_kind).await
}

#[tauri::command]
fn mods_list(profile: String) -> Result<Vec<mods::InstalledMod>> {
    mods::list(&paths::GameDirs::new(&Settings::load().game_dir), &profile)
}

#[tauri::command]
fn mods_remove(profile: String, file: String) -> Result<()> {
    mods::remove(&paths::GameDirs::new(&Settings::load().game_dir), &profile, &file)
}

#[tauri::command]
fn mods_toggle(profile: String, file: String, enabled: bool) -> Result<()> {
    mods::set_enabled(&paths::GameDirs::new(&Settings::load().game_dir), &profile, &file, enabled)
}

#[tauri::command]
fn mods_folder(app: AppHandle, profile: String) -> Result<()> {
    let d = mods::folder(&paths::GameDirs::new(&Settings::load().game_dir), &profile)?;
    app.opener().open_path(d.to_string_lossy(), None::<&str>).map_err(|e| msg(e.to_string()))
}

// ---------------------------------------------------------------- profile content (packs, shaders, modpacks, worlds)

#[tauri::command]
async fn content_search(kind: String, query: String, minecraft: String, offset: u32) -> Result<mods::SearchPage> {
    content::search(content::Kind::parse(&kind)?, &query, &minecraft, offset).await
}

#[tauri::command]
async fn content_install(state: State<'_, AppState>, profile: String, kind: String, id: String) -> Result<Vec<String>> {
    if state.running.lock().unwrap().contains(&profile) {
        return Err(msg("Close Minecraft first."));
    }
    let s = Settings::load();
    let p = profiles::get(&s.game_dir, &profile)?;
    content::install(&paths::GameDirs::new(&s.game_dir), &p.id, &p.minecraft, content::Kind::parse(&kind)?, &id, &p.loader_kind).await
}

#[tauri::command]
fn content_list(profile: String, kind: String) -> Result<Vec<content::InstalledPack>> {
    content::list(&paths::GameDirs::new(&Settings::load().game_dir), &profile, content::Kind::parse(&kind)?)
}

#[tauri::command]
fn content_remove(profile: String, kind: String, file: String) -> Result<()> {
    content::remove(&paths::GameDirs::new(&Settings::load().game_dir), &profile, content::Kind::parse(&kind)?, &file)
}

/// Downloads a Modrinth modpack and imports it as a new profile (same path as importing a file).
#[tauri::command]
async fn modpack_install(app: AppHandle, state: State<'_, AppState>, id: String, minecraft: String) -> Result<modpack::ImportResult> {
    let file = content::fetch_modpack(&id, &minecraft).await?;
    let cat = get_catalog(&app, &state).await?;
    let r = modpack::import(app.clone(), cat, Settings::load().game_dir, file.clone()).await;
    let _ = std::fs::remove_file(&file);
    if let Err(e) = &r {
        log::error!("modpack install failed: {e}");
    }
    r
}

#[tauri::command]
fn profile_worlds(profile: String) -> Result<Vec<content::World>> {
    content::worlds(&paths::GameDirs::new(&Settings::load().game_dir), &profile)
}

#[tauri::command]
fn profile_screenshots(profile: String) -> Result<Vec<content::Screenshot>> {
    content::screenshots(&paths::GameDirs::new(&Settings::load().game_dir), &profile)
}

#[tauri::command]
fn screenshot_data(profile: String, file: String) -> Result<String> {
    content::screenshot_data(&paths::GameDirs::new(&Settings::load().game_dir), &profile, &file)
}

#[tauri::command]
fn profile_open(app: AppHandle, profile: String, sub: String) -> Result<()> {
    mods::check_mc(&profile)?;
    let d = content::instance_sub(&paths::GameDirs::new(&Settings::load().game_dir), &profile, &sub)?;
    app.opener().open_path(d.to_string_lossy(), None::<&str>).map_err(|e| msg(e.to_string()))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    logger::init();
    log::info!("Runyx Launcher {} starting on {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH);
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState::default())
        .setup(|app| {
            selftest(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_settings,
            save_settings,
            get_catalog_cmd,
            version_statuses,
            install_version,
            profile_install,
            profiles_list,
            profile_create,
            loader_options,
            profile_update,
            profile_set_launch,
            profile_set_performance,
            content_search,
            content_install,
            content_list,
            content_remove,
            modpack_install,
            profile_worlds,
            profile_screenshots,
            screenshot_data,
            profile_open,
            profile_duplicate,
            profile_delete,
            profile_select,
            profile_folder,
            modpack_import,
            cancel_install,
            uninstall_version,
            accounts,
            login_start,
            login_wait,
            login_cancel,
            account_select,
            account_logout,
            launch_game,
            running_versions,
            playtime,
            servers_list,
            servers_add,
            servers_remove,
            servers_import,
            server_ping,
            skin_get,
            skin_upload,
            skin_reset,
            sync_post,
            shop_info,
            shop_me,
            shop_claim,
            open_shop,
            news,
            check_update,
            detect_java,
            java_info,
            list_logs,
            read_log,
            open_folder,
            open_url,
            write_report,
            mods_search,
            mods_install,
            mods_list,
            mods_remove,
            mods_toggle,
            mods_folder
        ])
        .run(tauri::generate_context!())
        .expect("error while running Runyx Launcher");
}
