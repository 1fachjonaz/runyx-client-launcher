//! Account data, daily login (credits) and signed calls of the Runyx server. Buying happens on the website
//! (https://runyxclient.vercel.app/shop); the launcher only opens it, signed in with a one-time code.
//!
//! The launcher proves the player's account to the server exactly like the game does when it joins a server: it
//! tells Mojang's session server "I am joining <random id>" with the player's Minecraft token, and the MLBClient
//! server asks Mojang whether that happened. The Minecraft token itself is never sent to the Runyx server.
//! Prices, credits and owned emotes are decided by the server only.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Mutex;

use crate::error::{msg, Error, Result};
use crate::net::client;

struct Token {
    uuid: String,
    token: String,
    expires: i64,
}

fn cache() -> &'static Mutex<Option<Token>> {
    static C: std::sync::OnceLock<Mutex<Option<Token>>> = std::sync::OnceLock::new();
    C.get_or_init(|| Mutex::new(None))
}

fn classic() -> String {
    "classic".into()
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShopEmote {
    pub id: String,
    pub price: u32,
    pub free: bool,
    #[serde(default = "classic")]
    pub collection: String,
    #[serde(default = "yes")]
    pub on_sale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
}

/// A cosmetic of the shop; `id` is the key in the owned list ("c:<item>" or "cape:<item>").
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShopCosmetic {
    pub id: String,
    pub item: String,
    pub slot: String,
    pub name: String,
    pub price: u32,
    pub free: bool,
    #[serde(default = "classic")]
    pub collection: String,
    #[serde(default = "yes")]
    pub on_sale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rarity: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DailyRules {
    pub base: u32,
    pub step: u32,
    pub max: u32,
    pub welcome: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShopInfo {
    pub emotes: Vec<ShopEmote>,
    #[serde(default)]
    pub cosmetics: Vec<ShopCosmetic>,
    /// collection id -> { name, free?, limited?, from?, until? }
    #[serde(default)]
    pub collections: Value,
    pub daily: DailyRules,
    pub ready: bool,
    /// Server time (ms) for countdowns.
    #[serde(default)]
    pub now: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Me {
    pub uuid: String,
    pub name: String,
    pub credits: u32,
    pub streak: u32,
    pub can_claim: bool,
    pub next_claim: i64,
    pub first_claim: bool,
    pub owned: Vec<String>,
    /// Items of a set that belongs to this player alone (not in the shop list): id, item, slot, name, collection.
    #[serde(default)]
    pub personal: Vec<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ClaimResult {
    pub reward: u32,
    pub welcome: u32,
    pub credits: u32,
    pub streak: u32,
    pub next_claim: i64,
}

fn server_error(status: u16, v: &Value) -> Error {
    let e = v.get("error").and_then(Value::as_str).unwrap_or("");
    match (status, e) {
        (409, "already claimed today") => msg("You already collected today's credits. Come back tomorrow!"),
        (409, "already owned") => msg("You already own this item."),
        (402, _) => msg("Not enough credits for this item yet."),
        (410, "not available yet") => msg("This limited item is not on sale yet."),
        (410, _) => msg("This limited item is no longer on sale."),
        (429, _) => msg("Too many requests - wait a moment."),
        (503, _) => msg("The shop is not available right now. Try again later."),
        (401, _) => msg("Your shop login expired. Try again."),
        _ => msg(format!("The Runyx server answered with an error ({status}{}).", if e.is_empty() { String::new() } else { format!(": {e}") })),
    }
}

pub async fn info(base: &str) -> Result<ShopInfo> {
    crate::net::get_json(&format!("{base}/shop")).await
}

/// A server token for the account, using Mojang's join check.
async fn token(base: &str, client_id: &str, uuid: &str) -> Result<String> {
    // automated developer tests only: a token made by the test server (never set for players)
    if let Ok(t) = std::env::var("MLB_LAUNCHER_DEV_SHOP_TOKEN") {
        return Ok(t);
    }
    if let Some(t) = cache().lock().unwrap().as_ref() {
        if t.uuid == uuid && t.expires > chrono::Utc::now().timestamp_millis() + 60_000 {
            return Ok(t.token.clone());
        }
    }
    let session = crate::auth::session(client_id, uuid).await?;
    let server_id = uuid::Uuid::new_v4().simple().to_string();
    let r = client()
        .post("https://sessionserver.mojang.com/session/minecraft/join")
        .json(&json!({"accessToken": session.access_token, "selectedProfile": session.uuid, "serverId": server_id}))
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(msg(format!("Mojang did not confirm the account (HTTP {}).", r.status().as_u16())));
    }
    let r = client()
        .post(format!("{base}/auth"))
        .json(&json!({"name": session.name, "serverId": server_id}))
        .send()
        .await?;
    let status = r.status().as_u16();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    if status != 200 {
        return Err(server_error(status, &v));
    }
    let token = v["token"].as_str().ok_or_else(|| msg("Unexpected answer from the Runyx server."))?.to_string();
    *cache().lock().unwrap() = Some(Token {
        uuid: uuid.to_string(),
        token: token.clone(),
        expires: v["expires"].as_i64().unwrap_or(0),
    });
    Ok(token)
}

async fn call<T: serde::de::DeserializeOwned>(base: &str, client_id: &str, uuid: &str, path: &str, extra: Value) -> Result<T> {
    for attempt in 0..2 {
        let t = token(base, client_id, uuid).await?;
        let mut body = extra.clone();
        body["token"] = Value::String(t);
        let r = client().post(format!("{base}/{path}")).json(&body).send().await?;
        let status = r.status().as_u16();
        let v: Value = r.json().await.unwrap_or(Value::Null);
        if status == 200 {
            return Ok(serde_json::from_value(v)?);
        }
        if status == 401 && attempt == 0 {
            *cache().lock().unwrap() = None;
            continue;
        }
        return Err(server_error(status, &v));
    }
    Err(msg("The Runyx server did not accept the login."))
}

pub async fn me(base: &str, client_id: &str, uuid: &str) -> Result<Me> {
    call(base, client_id, uuid, "me", json!({})).await
}

pub async fn claim(base: &str, client_id: &str, uuid: &str) -> Result<ClaimResult> {
    call(base, client_id, uuid, "daily", json!({})).await
}

/// Address of the shop on the official website. `path` is a part of the shop such as "/wings/angel" (own pages only).
pub fn shop_url(website: &str, language: &str, path: &str, code: Option<&str>) -> Result<String> {
    let site = website.trim_end_matches('/');
    if !site.starts_with("https://") {
        return Err(msg("The website address is missing in this launcher build."));
    }
    if !path.is_empty() && !(path.starts_with('/') && path.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '/')) {
        return Err(msg("invalid link"));
    }
    let lang = if language == "de" { "/de" } else { "" };
    // behind the #, so the code is never sent to a web server or written to its log; the page takes it out at once
    let login = match code {
        Some(c) if c.len() == 43 && c.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') => format!("#login={c}"),
        _ => String::new(),
    };
    Ok(format!("{site}{lang}/shop{path}{login}"))
}

/// One-time code (2 minutes) that signs the player in on the website.
pub async fn web_code(base: &str, client_id: &str, uuid: &str) -> Result<String> {
    let v: Value = call(base, client_id, uuid, "web_code", json!({})).await?;
    v["code"].as_str().map(str::to_string).ok_or_else(|| msg("Unexpected answer from the Runyx server."))
}

/// Any signed call of the Runyx server (friends, presence, locker); answers the raw JSON.
pub async fn post(base: &str, client_id: &str, uuid: &str, path: &str, extra: Value) -> Result<Value> {
    call(base, client_id, uuid, path, extra).await
}

pub fn forget() {
    *cache().lock().unwrap() = None;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shop_address() {
        let code = "a".repeat(43);
        let w = "https://runyxclient.vercel.app/";
        assert_eq!(shop_url(w, "en", "", None).unwrap(), "https://runyxclient.vercel.app/shop");
        assert_eq!(shop_url(w, "de", "/wings/angel", Some(&code)).unwrap(), format!("https://runyxclient.vercel.app/de/shop/wings/angel#login={code}"));
        assert_eq!(shop_url(w, "en", "", Some("bad code&x=1")).unwrap(), "https://runyxclient.vercel.app/shop");
        assert!(shop_url(w, "en", "//evil.example?x", None).is_err());
        assert!(shop_url(w, "en", "@evil.example", None).is_err());
        assert!(shop_url("", "en", "", None).is_err());
    }

    #[test]
    fn personal_items_and_rarity_reach_the_pages() {
        let me: Me = serde_json::from_value(json!({"uuid": "x", "name": "n", "credits": 1, "streak": 0, "can_claim": true, "next_claim": 0, "first_claim": false,
            "owned": ["c:azure_wings"], "personal": [{"id": "c:azure_wings", "item": "azure_wings", "slot": "wings", "name": "Signature Wings", "collection": "azure"}]})).unwrap();
        assert_eq!(serde_json::to_value(&me).unwrap()["personal"][0]["item"], "azure_wings");
        let c: ShopCosmetic = serde_json::from_value(json!({"id": "c:x", "item": "x", "slot": "head", "name": "X", "price": 1, "free": false, "rarity": "mythic"})).unwrap();
        assert_eq!(serde_json::to_value(&c).unwrap()["rarity"], "mythic");
        // an older server without these fields still works
        assert!(serde_json::from_value::<Me>(json!({"uuid": "x", "name": "n", "credits": 1, "streak": 0, "can_claim": true, "next_claim": 0, "first_claim": false, "owned": []})).is_ok());
    }
}
