//! Microsoft account login for Minecraft, using only Microsoft's official flows.
//!
//! The launcher never sees a password: it starts the OAuth 2.0 device code flow, the player opens
//! microsoft.com/link in the browser and types the short code. With the Microsoft token the launcher gets an Xbox
//! Live token, an XSTS token and finally the Minecraft token (api.minecraftservices.com), then checks that the
//! account owns Minecraft and reads the profile (name, UUID, skin).
//!
//! Stored: the account list (name, UUID, skin) in accounts.json and the Microsoft refresh token in the operating
//! system's credential store (Windows Credential Manager). Minecraft access tokens only live in memory.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::{msg, Error, Result};
use crate::net::client;

const AUTHORITY: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
const SCOPE: &str = "XboxLive.signin offline_access";
const KEYRING_SERVICE: &str = "MLBClient Launcher";

#[derive(Clone, Debug, Serialize)]
pub struct DeviceCode {
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    #[serde(skip)]
    pub device_code: String,
    #[serde(skip)]
    pub interval: u64,
}

#[derive(Clone, Debug)]
pub struct MsTokens {
    pub access: String,
    pub refresh: String,
}

#[derive(Clone, Debug)]
pub struct Session {
    pub uuid: String,
    pub name: String,
    pub access_token: String,
    pub xuid: String,
    pub expires: Instant,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Account {
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub skin: String,
    #[serde(default)]
    pub added_at: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AccountList {
    pub selected: Option<String>,
    pub accounts: Vec<Account>,
}

fn sessions() -> &'static Mutex<HashMap<String, Session>> {
    static S: std::sync::OnceLock<Mutex<HashMap<String, Session>>> = std::sync::OnceLock::new();
    S.get_or_init(|| Mutex::new(HashMap::new()))
}

fn need_client_id(client_id: &str) -> Result<()> {
    if client_id.trim().is_empty() {
        return Err(msg(
            "Microsoft login is not set up in this launcher build. Please download the launcher again from the website.",
        ));
    }
    Ok(())
}

pub async fn start(client_id: &str) -> Result<DeviceCode> {
    need_client_id(client_id)?;
    let r = client()
        .post(format!("{AUTHORITY}/devicecode"))
        .form(&[("client_id", client_id.trim()), ("scope", SCOPE)])
        .send()
        .await?;
    let status = r.status();
    let v: Value = r.json().await?;
    if !status.is_success() {
        let desc = v.get("error_description").and_then(Value::as_str).unwrap_or("unknown error");
        // Microsoft's text can name the app ID, which players should not see: it goes to the log only, without it
        let first = desc.lines().next().unwrap_or("");
        let code = first.split(':').next().unwrap_or("").trim();
        log::warn!("device code request failed: {code}");
        return Err(msg(format!(
            "Microsoft refused the login request. Please try again in a few minutes{}.",
            if code.starts_with("AADSTS") { format!(" (Microsoft error {code})") } else { String::new() }
        )));
    }
    Ok(DeviceCode {
        user_code: v["user_code"].as_str().unwrap_or_default().to_string(),
        verification_uri: v["verification_uri"].as_str().unwrap_or("https://www.microsoft.com/link").to_string(),
        expires_in: v["expires_in"].as_u64().unwrap_or(900),
        device_code: v["device_code"].as_str().unwrap_or_default().to_string(),
        interval: v["interval"].as_u64().unwrap_or(5),
    })
}

/// Waits until the player confirmed the code in the browser (or it expired / was cancelled).
pub async fn poll(client_id: &str, code: &DeviceCode, cancel: &std::sync::atomic::AtomicBool) -> Result<MsTokens> {
    let deadline = Instant::now() + Duration::from_secs(code.expires_in);
    let mut interval = code.interval.max(2);
    loop {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if Instant::now() > deadline {
            return Err(msg("The login code expired. Start the login again."));
        }
        tokio::time::sleep(Duration::from_secs(interval)).await;
        let r = client()
            .post(format!("{AUTHORITY}/token"))
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id.trim()),
                ("device_code", code.device_code.as_str()),
            ])
            .send()
            .await?;
        let v: Value = r.json().await?;
        if let Some(access) = v.get("access_token").and_then(Value::as_str) {
            return Ok(MsTokens {
                access: access.to_string(),
                refresh: v["refresh_token"].as_str().unwrap_or_default().to_string(),
            });
        }
        match v.get("error").and_then(Value::as_str) {
            Some("authorization_pending") => {}
            Some("slow_down") => interval += 5,
            Some("authorization_declined") => return Err(msg("The login was declined in the browser.")),
            Some("expired_token") => return Err(msg("The login code expired. Start the login again.")),
            Some(other) => return Err(msg(format!("Microsoft login failed ({other})."))),
            None => return Err(msg("Microsoft login failed (unexpected answer).")),
        }
    }
}

async fn refresh_ms(client_id: &str, refresh: &str) -> Result<MsTokens> {
    need_client_id(client_id)?;
    let r = client()
        .post(format!("{AUTHORITY}/token"))
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id.trim()),
            ("refresh_token", refresh),
            ("scope", SCOPE),
        ])
        .send()
        .await?;
    let v: Value = r.json().await?;
    match v.get("access_token").and_then(Value::as_str) {
        Some(access) => Ok(MsTokens {
            access: access.to_string(),
            refresh: v["refresh_token"].as_str().unwrap_or(refresh).to_string(),
        }),
        None => Err(msg("Your Microsoft login expired. Please log in again (Accounts).")),
    }
}

fn xsts_error(code: u64) -> String {
    match code {
        2148916233 => "This Microsoft account has no Xbox profile yet. Sign in once on xbox.com, then try again.".into(),
        2148916235 => "Xbox Live is not available in your country/region.".into(),
        2148916236 | 2148916237 => "This account needs adult verification on xbox.com (South Korea).".into(),
        2148916238 => "This is a child account. An adult has to add it to a Microsoft family first.".into(),
        _ => format!("Xbox Live refused the login (error {code})."),
    }
}

/// Microsoft token -> Xbox Live -> XSTS -> Minecraft, then ownership and profile.
async fn minecraft(ms_access: &str) -> Result<(Session, String)> {
    let xbl: Value = client()
        .post("https://user.auth.xboxlive.com/user/authenticate")
        .json(&json!({
            "Properties": {"AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("d={ms_access}")},
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await?
        .json()
        .await
        .map_err(|_| msg("Xbox Live login failed."))?;
    let xbl_token = xbl["Token"].as_str().ok_or_else(|| msg("Xbox Live login failed."))?;
    let uhs = xbl.pointer("/DisplayClaims/xui/0/uhs").and_then(Value::as_str).unwrap_or_default().to_string();

    let r = client()
        .post("https://xsts.auth.xboxlive.com/xsts/authorize")
        .json(&json!({
            "Properties": {"SandboxId": "RETAIL", "UserTokens": [xbl_token]},
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await?;
    let ok = r.status().is_success();
    let xsts: Value = r.json().await.unwrap_or(Value::Null);
    if !ok {
        return Err(msg(xsts_error(xsts["XErr"].as_u64().unwrap_or(0))));
    }
    let xsts_token = xsts["Token"].as_str().ok_or_else(|| msg("Xbox Live (XSTS) login failed."))?;
    let xuid = xsts.pointer("/DisplayClaims/xui/0/xid").and_then(Value::as_str).unwrap_or("0").to_string();

    let r = client()
        .post("https://api.minecraftservices.com/authentication/login_with_xbox")
        .json(&json!({"identityToken": format!("XBL3.0 x={uhs};{xsts_token}")}))
        .send()
        .await?;
    let status = r.status();
    let mc: Value = r.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        let text = mc.to_string();
        if status.as_u16() == 403 || text.contains("Invalid app registration") {
            return Err(msg(
                "Minecraft refused this launcher's app ID. New Azure apps must be approved by Mojang for Minecraft \
                 logins first (see README, \"Microsoft login\").",
            ));
        }
        return Err(msg(format!("Minecraft login failed (HTTP {}).", status.as_u16())));
    }
    let access = mc["access_token"].as_str().ok_or_else(|| msg("Minecraft login failed."))?.to_string();
    let expires_in = mc["expires_in"].as_u64().unwrap_or(3600);

    let profile_resp = client()
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(&access)
        .send()
        .await?;
    if profile_resp.status().as_u16() == 404 {
        return Err(msg("This Microsoft account does not own Minecraft: Java Edition."));
    }
    let profile: Value = profile_resp.json().await?;
    let uuid = profile["id"].as_str().ok_or_else(|| msg("Could not read the Minecraft profile."))?.to_string();
    let name = profile["name"].as_str().unwrap_or("Player").to_string();
    let skin_url = profile
        .pointer("/skins")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find(|s| s["state"] == "ACTIVE").or_else(|| a.first()))
        .and_then(|s| s["url"].as_str())
        .unwrap_or_default()
        .to_string();
    Ok((
        Session {
            uuid,
            name,
            access_token: access,
            xuid,
            expires: Instant::now() + Duration::from_secs(expires_in.saturating_sub(120)),
        },
        skin_url,
    ))
}

async fn skin_data_url(url: &str) -> String {
    if url.is_empty() || !url.starts_with("http") {
        return String::new();
    }
    let url = url.replacen("http://", "https://", 1);
    match client().get(&url).send().await {
        Ok(r) if r.status().is_success() => match r.bytes().await {
            Ok(b) if b.len() < 64 * 1024 => format!("data:image/png;base64,{}", base64(&b)),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

fn base64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if chunk.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

// ------------------------------------------------------------------ storage

fn list_path() -> std::path::PathBuf {
    crate::paths::launcher_dir().join("accounts.json")
}

pub fn load_accounts() -> AccountList {
    std::fs::read_to_string(list_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_accounts(list: &AccountList) -> Result<()> {
    std::fs::create_dir_all(crate::paths::launcher_dir())?;
    std::fs::write(list_path(), serde_json::to_vec_pretty(list)?)?;
    Ok(())
}

fn keyring_entry(uuid: &str) -> Result<keyring::Entry> {
    keyring::Entry::new(KEYRING_SERVICE, uuid).map_err(|e| msg(format!("The secure credential store is not available: {e}")))
}

fn store_refresh(uuid: &str, refresh: &str) -> Result<()> {
    keyring_entry(uuid)?
        .set_password(refresh)
        .map_err(|e| msg(format!("Could not save the login in the secure credential store: {e}")))
}

fn load_refresh(uuid: &str) -> Result<String> {
    keyring_entry(uuid)?
        .get_password()
        .map_err(|_| msg("The saved login for this account is gone. Please log in again (Accounts)."))
}

/// Completes a login: Minecraft session, account list, credential store.
pub async fn finish_login(tokens: MsTokens) -> Result<Account> {
    let (session, skin_url) = minecraft(&tokens.access).await?;
    store_refresh(&session.uuid, &tokens.refresh)?;
    let account = Account {
        uuid: session.uuid.clone(),
        name: session.name.clone(),
        skin: skin_data_url(&skin_url).await,
        added_at: chrono::Local::now().to_rfc3339(),
    };
    let mut list = load_accounts();
    list.accounts.retain(|a| a.uuid != account.uuid);
    list.accounts.push(account.clone());
    list.selected = Some(account.uuid.clone());
    save_accounts(&list)?;
    sessions().lock().unwrap().insert(session.uuid.clone(), session);
    log::info!("logged in as {}", account.name);
    Ok(account)
}

pub fn select(uuid: &str) -> Result<()> {
    let mut list = load_accounts();
    if !list.accounts.iter().any(|a| a.uuid == uuid) {
        return Err(msg("Unknown account"));
    }
    list.selected = Some(uuid.to_string());
    save_accounts(&list)
}

pub fn logout(uuid: &str) -> Result<()> {
    if let Ok(e) = keyring_entry(uuid) {
        let _ = e.delete_credential();
    }
    sessions().lock().unwrap().remove(uuid);
    let mut list = load_accounts();
    list.accounts.retain(|a| a.uuid != uuid);
    if list.selected.as_deref() == Some(uuid) {
        list.selected = list.accounts.first().map(|a| a.uuid.clone());
    }
    save_accounts(&list)?;
    log::info!("logged out one account");
    Ok(())
}

/// A valid Minecraft session for the account, refreshing the login when needed.
pub async fn session(client_id: &str, uuid: &str) -> Result<Session> {
    if let Some(s) = sessions().lock().unwrap().get(uuid) {
        if s.expires > Instant::now() + Duration::from_secs(300) {
            return Ok(s.clone());
        }
    }
    let refresh = load_refresh(uuid)?;
    let tokens = refresh_ms(client_id, &refresh).await?;
    let (session, skin_url) = minecraft(&tokens.access).await?;
    if session.uuid != uuid {
        return Err(msg("The saved login belongs to another account. Please log in again."));
    }
    store_refresh(uuid, &tokens.refresh)?;
    // keep name and skin up to date
    let mut list = load_accounts();
    let skin = skin_data_url(&skin_url).await;
    for a in &mut list.accounts {
        if a.uuid == uuid {
            a.name = session.name.clone();
            if !skin.is_empty() {
                a.skin = skin.clone();
            }
        }
    }
    let _ = save_accounts(&list);
    sessions().lock().unwrap().insert(uuid.to_string(), session.clone());
    Ok(session)
}

/// Offline session for automated developer tests only (environment variable MLB_LAUNCHER_DEV_OFFLINE=<name>);
/// it is never offered in the interface.
pub fn dev_offline_session() -> Option<Session> {
    let name = std::env::var("MLB_LAUNCHER_DEV_OFFLINE").ok()?;
    if name.is_empty() {
        return None;
    }
    let uuid = uuid::Uuid::new_v3(&uuid::Uuid::NAMESPACE_OID, format!("OfflinePlayer:{name}").as_bytes())
        .simple()
        .to_string();
    Some(Session { uuid, name, access_token: "0".into(), xuid: "0".into(), expires: Instant::now() + Duration::from_secs(86400) })
}
