//! Home page extras: play time per version, favourite servers (with live status ping and import from the game's
//! server list), the account's skin (upload / reset through the Minecraft services API) and the friend list calls
//! of the MLBClient server.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::error::{msg, Result};
use crate::paths;

// ---------------------------------------------------------------- play time

fn playtime_file() -> std::path::PathBuf {
    paths::launcher_dir().join("playtime.json")
}

/// Seconds played per Minecraft version.
pub fn playtime() -> HashMap<String, u64> {
    std::fs::read_to_string(playtime_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

pub fn add_playtime(version: &str, seconds: u64) {
    let mut map = playtime();
    *map.entry(version.to_string()).or_insert(0) += seconds;
    let _ = std::fs::create_dir_all(paths::launcher_dir());
    let _ = std::fs::write(playtime_file(), serde_json::to_string_pretty(&map).unwrap_or_default());
}

// ---------------------------------------------------------------- favourite servers

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Server {
    pub name: String,
    pub address: String,
}

fn servers_file() -> std::path::PathBuf {
    paths::launcher_dir().join("servers.json")
}

pub fn servers() -> Vec<Server> {
    std::fs::read_to_string(servers_file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_servers(list: &[Server]) -> Result<()> {
    std::fs::create_dir_all(paths::launcher_dir())?;
    std::fs::write(servers_file(), serde_json::to_string_pretty(list)?)?;
    Ok(())
}

fn valid_address(a: &str) -> bool {
    !a.is_empty() && a.len() <= 255 && a.chars().all(|c| c.is_ascii_alphanumeric() || ".-_:[]".contains(c))
}

pub fn add_server(name: &str, address: &str) -> Result<Vec<Server>> {
    let address = address.trim().to_lowercase();
    if !valid_address(&address) {
        return Err(msg("That does not look like a server address (example: play.example.net)."));
    }
    let mut list = servers();
    if list.iter().any(|s| s.address == address) {
        return Err(msg("This server is already in your favourites."));
    }
    let name = if name.trim().is_empty() { address.clone() } else { name.trim().chars().take(40).collect() };
    list.push(Server { name, address });
    save_servers(&list)?;
    Ok(list)
}

pub fn remove_server(address: &str) -> Result<Vec<Server>> {
    let mut list = servers();
    list.retain(|s| s.address != address);
    save_servers(&list)?;
    Ok(list)
}

/// Adds the servers of the game's multiplayer list (servers.dat of every installed version).
pub fn import_servers(game_dir: &str) -> Result<(Vec<Server>, usize)> {
    let mut list = servers();
    let mut added = 0;
    let inst = std::path::Path::new(game_dir).join("instances");
    if let Ok(rd) = std::fs::read_dir(&inst) {
        for e in rd.flatten() {
            let f = e.path().join("servers.dat");
            let Ok(bytes) = std::fs::read(&f) else { continue };
            for (name, ip) in read_servers_dat(&bytes) {
                let ip = ip.trim().to_lowercase();
                if valid_address(&ip) && !list.iter().any(|s| s.address == ip) {
                    list.push(Server { name: if name.is_empty() { ip.clone() } else { name }, address: ip });
                    added += 1;
                }
            }
        }
    }
    save_servers(&list)?;
    Ok((list, added))
}

/// Minimal NBT reader for servers.dat (uncompressed): returns (name, ip) of every entry of the "servers" list.
fn read_servers_dat(b: &[u8]) -> Vec<(String, String)> {
    struct R<'a> {
        b: &'a [u8],
        p: usize,
    }
    impl R<'_> {
        fn u8(&mut self) -> Option<u8> {
            let v = *self.b.get(self.p)?;
            self.p += 1;
            Some(v)
        }
        fn n(&mut self, k: usize) -> Option<&[u8]> {
            if self.p + k > self.b.len() {
                return None;
            }
            let s = &self.b[self.p..self.p + k];
            self.p += k;
            Some(s)
        }
        fn i16(&mut self) -> Option<i16> {
            let s = self.n(2)?;
            Some(i16::from_be_bytes([s[0], s[1]]))
        }
        fn i32(&mut self) -> Option<i32> {
            let s = self.n(4)?;
            Some(i32::from_be_bytes([s[0], s[1], s[2], s[3]]))
        }
        fn string(&mut self) -> Option<String> {
            let len = self.i16()? as u16 as usize;
            Some(String::from_utf8_lossy(self.n(len)?).into_owned())
        }
        fn skip(&mut self, tag: u8) -> Option<()> {
            match tag {
                1 => { self.n(1)?; }
                2 => { self.n(2)?; }
                3 | 5 => { self.n(4)?; }
                4 | 6 => { self.n(8)?; }
                7 => { let l = self.i32()?.max(0) as usize; self.n(l)?; }
                8 => { self.string()?; }
                9 => {
                    let t = self.u8()?;
                    let l = self.i32()?.max(0);
                    for _ in 0..l { self.skip(t)?; }
                }
                10 => loop {
                    let t = self.u8()?;
                    if t == 0 { break; }
                    self.string()?;
                    self.skip(t)?;
                },
                11 => { let l = self.i32()?.max(0) as usize; self.n(l * 4)?; }
                12 => { let l = self.i32()?.max(0) as usize; self.n(l * 8)?; }
                _ => return None,
            }
            Some(())
        }
    }
    let mut r = R { b, p: 0 };
    let mut out = Vec::new();
    let parse = |r: &mut R, out: &mut Vec<(String, String)>| -> Option<()> {
        if r.u8()? != 10 {
            return None;
        }
        r.string()?;
        loop {
            let t = r.u8()?;
            if t == 0 {
                break;
            }
            let name = r.string()?;
            if t == 9 && name == "servers" {
                let et = r.u8()?;
                let len = r.i32()?;
                for _ in 0..len {
                    if et != 10 {
                        r.skip(et)?;
                        continue;
                    }
                    let (mut n, mut ip) = (String::new(), String::new());
                    loop {
                        let ft = r.u8()?;
                        if ft == 0 {
                            break;
                        }
                        let fname = r.string()?;
                        if ft == 8 && (fname == "name" || fname == "ip") {
                            let v = r.string()?;
                            if fname == "name" { n = v } else { ip = v }
                        } else {
                            r.skip(ft)?;
                        }
                    }
                    if !ip.is_empty() {
                        out.push((n, ip));
                    }
                }
            } else {
                r.skip(t)?;
            }
        }
        Some(())
    };
    let _ = parse(&mut r, &mut out);
    out
}

#[derive(Serialize)]
pub struct ServerStatus {
    pub address: String,
    pub online: bool,
    pub players: i64,
    pub max: i64,
    pub ping: u64,
    pub motd: String,
    pub version: String,
    pub icon: String,
}

fn varint(mut v: i32, out: &mut Vec<u8>) {
    loop {
        let mut b = (v & 0x7f) as u8;
        v = ((v as u32) >> 7) as i32;
        if v != 0 {
            b |= 0x80;
        }
        out.push(b);
        if v == 0 {
            break;
        }
    }
}

fn read_varint(s: &mut TcpStream) -> std::io::Result<i32> {
    let mut v: i32 = 0;
    for i in 0..5 {
        let mut b = [0u8];
        s.read_exact(&mut b)?;
        v |= ((b[0] & 0x7f) as i32) << (7 * i);
        if b[0] & 0x80 == 0 {
            return Ok(v);
        }
    }
    Err(std::io::Error::other("varint too long"))
}

fn motd_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Object(o) => {
            let mut s = o.get("text").and_then(Value::as_str).unwrap_or("").to_string();
            if let Some(Value::Array(extra)) = o.get("extra") {
                for e in extra {
                    s.push_str(&motd_text(e));
                }
            }
            s
        }
        Value::Array(a) => a.iter().map(motd_text).collect(),
        _ => String::new(),
    }
}

/// Server list ping (the same status request the multiplayer screen sends).
pub fn ping(address: &str) -> ServerStatus {
    let mut st = ServerStatus { address: address.into(), online: false, players: 0, max: 0, ping: 0, motd: String::new(), version: String::new(), icon: String::new() };
    let (host, port) = match address.rsplit_once(':') {
        Some((h, p)) if p.parse::<u16>().is_ok() && !h.contains(':') => (h.to_string(), p.parse::<u16>().unwrap()),
        _ => (address.to_string(), 25565),
    };
    let result = (|| -> std::io::Result<()> {
        let addr = (host.as_str(), port).to_socket_addrs()?.next().ok_or_else(|| std::io::Error::other("no address"))?;
        let start = Instant::now();
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(4))?;
        s.set_read_timeout(Some(Duration::from_secs(4)))?;
        let mut hs = Vec::new();
        varint(0, &mut hs);
        varint(767, &mut hs);
        varint(host.len() as i32, &mut hs);
        hs.extend_from_slice(host.as_bytes());
        hs.extend_from_slice(&port.to_be_bytes());
        varint(1, &mut hs);
        let mut pkt = Vec::new();
        varint(hs.len() as i32, &mut pkt);
        pkt.extend(hs);
        pkt.extend_from_slice(&[1, 0]); // status request
        s.write_all(&pkt)?;
        let _len = read_varint(&mut s)?;
        let _id = read_varint(&mut s)?;
        let slen = read_varint(&mut s)?.clamp(0, 1 << 21) as usize;
        let mut buf = vec![0u8; slen];
        s.read_exact(&mut buf)?;
        st.ping = start.elapsed().as_millis() as u64;
        let v: Value = serde_json::from_slice(&buf).unwrap_or(Value::Null);
        st.online = true;
        st.players = v.pointer("/players/online").and_then(Value::as_i64).unwrap_or(0);
        st.max = v.pointer("/players/max").and_then(Value::as_i64).unwrap_or(0);
        st.version = v.pointer("/version/name").and_then(Value::as_str).unwrap_or("").chars().take(40).collect();
        st.motd = motd_text(v.get("description").unwrap_or(&Value::Null)).chars().filter(|c| *c != '§').take(120).collect();
        st.icon = v.get("favicon").and_then(Value::as_str).filter(|f| f.starts_with("data:image/png;base64,")).unwrap_or("").to_string();
        Ok(())
    })();
    if result.is_err() {
        st.online = false;
    }
    // strip Minecraft colour codes (the § and the following character)
    let mut clean = String::new();
    let mut skip = false;
    for c in st.motd.chars() {
        if skip {
            skip = false;
            continue;
        }
        if c == '\u{a7}' {
            skip = true;
            continue;
        }
        clean.push(c);
    }
    st.motd = clean;
    st
}

// ---------------------------------------------------------------- skins

#[derive(Serialize)]
pub struct SkinInfo {
    pub url: String,
    pub variant: String,
}

fn skin_client() -> &'static reqwest::Client {
    crate::net::client()
}

pub async fn skin(access: &str) -> Result<SkinInfo> {
    let r = skin_client()
        .get("https://api.minecraftservices.com/minecraft/profile")
        .bearer_auth(access)
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(msg(format!("Could not read the skin (HTTP {}).", r.status().as_u16())));
    }
    let v: Value = r.json().await?;
    let active = v.get("skins").and_then(Value::as_array).and_then(|a| a.iter().find(|s| s["state"] == "ACTIVE").cloned()).unwrap_or(Value::Null);
    Ok(SkinInfo {
        url: active["url"].as_str().unwrap_or("").to_string(),
        variant: active["variant"].as_str().unwrap_or("CLASSIC").to_lowercase(),
    })
}

/// Uploads a skin PNG (64x64 or 64x32) with the given model ("classic" / "slim").
pub async fn upload_skin(access: &str, png: &[u8], variant: &str) -> Result<()> {
    if png.len() < 8 || &png[1..4] != b"PNG" || png.len() > 1024 * 1024 {
        return Err(msg("Choose a PNG skin file (64 x 64 pixels)."));
    }
    let boundary = format!("----mlbclient{}", uuid::Uuid::new_v4().simple());
    let mut body = Vec::new();
    let variant = if variant == "slim" { "slim" } else { "classic" };
    write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n").ok();
    write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").ok();
    body.extend_from_slice(png);
    write!(body, "\r\n--{boundary}--\r\n").ok();
    let r = skin_client()
        .post("https://api.minecraftservices.com/minecraft/profile/skins")
        .bearer_auth(access)
        .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
        .body(body)
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(msg(format!("Mojang did not accept the skin (HTTP {}). Use a 64 x 64 PNG.", r.status().as_u16())));
    }
    Ok(())
}

pub async fn reset_skin(access: &str) -> Result<()> {
    let r = skin_client()
        .delete("https://api.minecraftservices.com/minecraft/profile/skins/active")
        .bearer_auth(access)
        .send()
        .await?;
    if !r.status().is_success() {
        return Err(msg(format!("Could not reset the skin (HTTP {}).", r.status().as_u16())));
    }
    Ok(())
}

/// Downloads a skin texture as a data URL (shown in the launcher; textures.minecraft.net is not in the page CSP).
pub async fn skin_data(url: &str) -> String {
    if !url.starts_with("http://textures.minecraft.net/") && !url.starts_with("https://textures.minecraft.net/") {
        return String::new();
    }
    let url = url.replacen("http://", "https://", 1);
    match skin_client().get(&url).send().await {
        Ok(r) if r.status().is_success() => match r.bytes().await {
            Ok(b) => format!("data:image/png;base64,{}", base64(&b)),
            Err(_) => String::new(),
        },
        _ => String::new(),
    }
}

pub fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        s.push(T[(n >> 18) as usize & 63] as char);
        s.push(T[(n >> 12) as usize & 63] as char);
        s.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        s.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    s
}
