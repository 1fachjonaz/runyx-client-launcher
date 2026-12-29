//! What is playing right now (Spotify, browser, any player)? The game asks for this: the client starts the launcher
//! program with `--now-playing` while its music display is switched on and talks to it over stdin/stdout. No window, no
//! network, no login - Windows itself tells which track plays (the same information as in the volume flyout), Linux
//! players tell it over D-Bus (MPRIS). Nothing is stored and nothing leaves the computer.
//!
//! One JSON object per line:
//!   out  {"app":"Spotify","title":"..","artist":"..","album":"..","playing":true,"pos":12.5,"len":201.0,"track":"<id>"}
//!        {"none":true}                          nothing is playing
//!        {"cover":"<track id>","data":"<base64 of the picture>"}
//!        {"unsupported":true}                   this system has no such interface; the program ends
//!   in   toggle | next | previous               media keys of the client; end of input ends the program

use base64::Engine;
use serde::Serialize;
use std::io::{BufRead, Write};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Now {
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    /// seconds
    pub pos: f64,
    pub len: f64,
    pub track: String,
}

pub trait Player {
    fn read(&mut self) -> Option<Now>;
    /// Cover picture of the track that `read` returned last (PNG or JPEG).
    fn cover(&mut self) -> Option<Vec<u8>>;
    fn command(&mut self, what: &str);
}

const COVER_MAX: usize = 3 * 1024 * 1024;

/// Readable name of a player from its Windows app id or program name.
pub fn app_name(id: &str) -> String {
    let l = id.to_lowercase();
    for (key, name) in [
        ("spotify", "Spotify"), ("applemusic", "Apple Music"), ("itunes", "iTunes"), ("tidal", "TIDAL"), ("deezer", "Deezer"), ("amazonmusic", "Amazon Music"), ("amazon music", "Amazon Music"),
        ("soundcloud", "SoundCloud"), ("youtube", "YouTube Music"), ("vlc", "VLC"), ("foobar", "foobar2000"), ("musicbee", "MusicBee"), ("winamp", "Winamp"), ("zunemusic", "Media Player"),
        ("msedge", "Edge"), ("microsoftedge", "Edge"), ("chrome", "Chrome"), ("chromium", "Chromium"), ("firefox", "Firefox"), ("308046b0af4a39cb", "Firefox"), ("brave", "Brave"), ("opera", "Opera"), ("vivaldi", "Vivaldi"),
    ] {
        if l.contains(key) {
            return name.into();
        }
    }
    let s = id.rsplit(['\\', '/', '!']).next().unwrap_or(id);
    let s = s.strip_suffix(".exe").or_else(|| s.strip_suffix(".EXE")).unwrap_or(s);
    s.chars().take(32).collect()
}

/// Of several players the best one: what plays goes first, and music programs before browsers.
pub fn rank(app: &str, playing: bool, current: bool) -> u8 {
    let browser = ["Edge", "Chrome", "Chromium", "Firefox", "Brave", "Opera", "Vivaldi"].contains(&app);
    (playing as u8) * 8 + (!browser as u8) * 2 + current as u8
}

fn track_id(n: &Now) -> String {
    use sha1::{Digest, Sha1};
    hex::encode(&Sha1::digest(format!("{}\n{}\n{}", n.title, n.artist, n.album))[..8])
}

/// Worth a new line? Yes for another track, play/pause, or a jump; the client counts the seconds itself.
pub fn changed(old: Option<&Now>, new: Option<&Now>, seconds: f64) -> bool {
    match (old, new) {
        (None, None) => false,
        (Some(a), Some(b)) => a.track != b.track || a.app != b.app || a.playing != b.playing || (a.len - b.len).abs() > 1.0
            || (a.pos + if a.playing { seconds } else { 0.0 } - b.pos).abs() > 2.0,
        _ => true,
    }
}

fn say(v: &serde_json::Value) -> bool {
    let mut o = std::io::stdout().lock();
    writeln!(o, "{v}").and_then(|_| o.flush()).is_ok()
}

fn serve(mut p: impl Player) {
    let (tx, rx) = mpsc::channel::<Option<String>>();
    std::thread::spawn(move || {
        for l in std::io::stdin().lock().lines() {
            let Ok(l) = l else { break };
            if tx.send(Some(l)).is_err() {
                return;
            }
        }
        let _ = tx.send(None);                                     // the game is gone
    });
    let mut last: Option<Now> = None;
    let mut told = std::time::Instant::now();
    let mut first = true;
    let (mut cover, mut tries) = (String::new(), 0);
    loop {
        let now = p.read().map(|mut n| { n.track = track_id(&n); n });
        if first || changed(last.as_ref(), now.as_ref(), told.elapsed().as_secs_f64()) {
            let line = now.as_ref().map(|n| serde_json::to_value(n).unwrap_or_default()).unwrap_or_else(|| serde_json::json!({ "none": true }));
            if !say(&line) {
                return;
            }
            if last.as_ref().map(|n| &n.track) != now.as_ref().map(|n| &n.track) {
                tries = 5;                                         // players often hand in the new picture a moment later
            }
            first = false;
            told = std::time::Instant::now();
            last = now.clone();
        }
        if tries > 0 {
            tries -= 1;
            if let (Some(n), Some(pic)) = (now.as_ref(), p.cover()) {
                use sha1::{Digest, Sha1};
                let id = format!("{}-{}", n.track, hex::encode(&Sha1::digest(&pic)[..6]));
                if id != cover {
                    if !say(&serde_json::json!({ "cover": n.track, "data": base64::engine::general_purpose::STANDARD.encode(&pic) })) {
                        return;
                    }
                    cover = id;
                }
            }
        }
        match rx.recv_timeout(Duration::from_millis(900)) {
            Ok(Some(l)) => {
                let l = l.trim();
                if matches!(l, "toggle" | "next" | "previous") {
                    p.command(l);
                    std::thread::sleep(Duration::from_millis(180));
                }
            }
            Ok(None) | Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Entry of the helper; true if the program was started for this.
pub fn helper() -> bool {
    if std::env::args().nth(1).as_deref() != Some("--now-playing") {
        return false;
    }
    match system::open() {
        Some(p) => serve(p),
        None => { say(&serde_json::json!({ "unsupported": true })); }
    }
    true
}

/// Path of this program for the game (an AppImage has to be started through its file, not through its mount point).
pub fn program() -> Option<std::path::PathBuf> {
    if let Some(p) = std::env::var_os("APPIMAGE") {
        return Some(p.into());
    }
    std::env::current_exe().ok()
}

#[cfg(windows)]
mod system {
    use super::*;
    use windows::Media::Control::{
        GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
        GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
    };
    use windows::Storage::Streams::DataReader;

    pub struct Windows { manager: Manager, session: Option<Session> }

    pub fn open() -> Option<Windows> {
        unsafe { let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED); }
        let manager = Manager::RequestAsync().ok()?.join().ok()?;
        Some(Windows { manager, session: None })
    }

    fn playing(s: &Session) -> bool {
        s.GetPlaybackInfo().and_then(|i| i.PlaybackStatus()).map(|x| x == Status::Playing).unwrap_or(false)
    }

    fn id(s: &Session) -> String {
        s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default()
    }

    /// 100 ns steps since 1601, as Windows counts.
    fn clock() -> i64 {
        let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        (d.as_nanos() / 100) as i64 + 116_444_736_000_000_000
    }

    impl Windows {
        fn pick(&self) -> Option<Session> {
            let current = self.manager.GetCurrentSession().ok().map(|s| id(&s));
            let mut best: Option<(u8, Session)> = None;
            for s in self.manager.GetSessions().ok()? {
                let i = id(&s);
                let r = rank(&app_name(&i), playing(&s), current.as_deref() == Some(i.as_str()));
                if best.as_ref().map(|b| r > b.0).unwrap_or(true) {
                    best = Some((r, s));
                }
            }
            best.map(|b| b.1)
        }
    }

    impl Player for Windows {
        fn read(&mut self) -> Option<Now> {
            self.session = self.pick();
            let s = self.session.as_ref()?;
            let m = s.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
            let title = m.Title().map(|h| h.to_string()).unwrap_or_default();
            if title.trim().is_empty() {
                return None;
            }
            let on = playing(s);
            let (mut pos, mut len) = (0.0, 0.0);
            if let Ok(t) = s.GetTimelineProperties() {
                let sec = |x: windows::core::Result<windows::Foundation::TimeSpan>| x.map(|v| v.Duration as f64 / 1e7).unwrap_or(0.0);
                pos = sec(t.Position());
                len = sec(t.EndTime());
                let at = t.LastUpdatedTime().map(|d| d.UniversalTime).unwrap_or(0);
                let since = (clock() - at) as f64 / 1e7;
                if on && at > 0 && (0.0..36_000.0).contains(&since) {
                    pos += since;
                }
                if len > 0.0 {
                    pos = pos.min(len);
                }
            }
            Some(Now {
                app: app_name(&id(s)), title,
                artist: m.Artist().map(|h| h.to_string()).unwrap_or_default(),
                album: m.AlbumTitle().map(|h| h.to_string()).unwrap_or_default(),
                playing: on, pos, len, track: String::new(),
            })
        }

        fn cover(&mut self) -> Option<Vec<u8>> {
            let m = self.session.as_ref()?.TryGetMediaPropertiesAsync().ok()?.join().ok()?;
            let stream = m.Thumbnail().ok()?.OpenReadAsync().ok()?.join().ok()?;
            let n = stream.Size().ok()? as usize;
            if n == 0 || n > COVER_MAX {
                return None;
            }
            let r = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
            let got = r.LoadAsync(n as u32).ok()?.join().ok()? as usize;
            let mut b = vec![0u8; got.min(n)];
            r.ReadBytes(&mut b).ok()?;
            Some(b)
        }

        fn command(&mut self, what: &str) {
            let Some(s) = self.session.as_ref() else { return };
            let _ = match what {
                "toggle" => s.TryTogglePlayPauseAsync(),
                "next" => s.TrySkipNextAsync(),
                _ => s.TrySkipPreviousAsync(),
            }.and_then(|o| o.join());
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use super::*;
    use serde_json::Value;
    use std::process::Command;

    /// MPRIS through `busctl` (part of systemd): no extra library in the launcher for one small request.
    pub struct Linux { player: String, art: String }

    fn busctl(args: &[&str]) -> Option<Value> {
        let out = Command::new("busctl").args(["--user", "--json=short", "--timeout=2"]).args(args).env_remove("LD_LIBRARY_PATH").output().ok()?;
        if !out.status.success() {
            return None;
        }
        if out.stdout.is_empty() { Some(Value::Null) } else { serde_json::from_slice(&out.stdout).ok() }
    }

    fn names() -> Option<Vec<String>> {
        let v = busctl(&["call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames"])?;
        Some(v["data"][0].as_array()?.iter().filter_map(|x| x.as_str()).filter(|n| n.starts_with("org.mpris.MediaPlayer2.") && !n.ends_with(".playerctld")).map(String::from).collect())
    }

    pub fn open() -> Option<Linux> {
        names()?;
        Some(Linux { player: String::new(), art: String::new() })
    }

    /// Picture path of a `file://` address (web addresses are not loaded: this helper never uses the network).
    pub fn file_of(url: &str) -> Option<String> {
        url.strip_prefix("file://").and_then(|p| urlencoding::decode(p).ok().map(|x| x.into_owned()))
    }

    impl Player for Linux {
        fn read(&mut self) -> Option<Now> {
            let mut best: Option<(u8, Now, String, String)> = None;
            for name in names()? {
                let Some(v) = busctl(&["call", &name, "/org/mpris/MediaPlayer2", "org.freedesktop.DBus.Properties", "GetAll", "s", "org.mpris.MediaPlayer2.Player"]) else { continue };
                let p = &v["data"][0];
                let m = &p["Metadata"]["data"];
                let text = |k: &str| m[k]["data"].as_str().unwrap_or("").to_string();
                let title = text("xesam:title");
                if title.trim().is_empty() {
                    continue;
                }
                let app = app_name(name.trim_start_matches("org.mpris.MediaPlayer2."));
                let playing = p["PlaybackStatus"]["data"].as_str() == Some("Playing");
                // GetAll may leave the position out or old; ask for it alone
                let pos = busctl(&["get-property", &name, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", "Position"]).and_then(|x| x["data"].as_f64()).or_else(|| p["Position"]["data"].as_f64()).unwrap_or(0.0) / 1e6;
                let n = Now {
                    artist: m["xesam:artist"]["data"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(", ")).unwrap_or_default(),
                    album: text("xesam:album"), len: m["mpris:length"]["data"].as_f64().unwrap_or(0.0) / 1e6, title, playing, pos, track: String::new(), app,
                };
                let r = rank(&n.app, playing, name == self.player);
                if best.as_ref().map(|b| r > b.0).unwrap_or(true) {
                    best = Some((r, n, name, text("mpris:artUrl")));
                }
            }
            let (_, n, name, art) = best?;
            self.player = name;
            self.art = art;
            Some(n)
        }

        fn cover(&mut self) -> Option<Vec<u8>> {
            let f = file_of(&self.art)?;
            if std::fs::metadata(&f).ok()?.len() as usize > COVER_MAX {
                return None;
            }
            std::fs::read(f).ok()
        }

        fn command(&mut self, what: &str) {
            let m = match what { "toggle" => "PlayPause", "next" => "Next", _ => "Previous" };
            if !self.player.is_empty() {
                let _ = busctl(&["call", &self.player, "/org/mpris/MediaPlayer2", "org.mpris.MediaPlayer2.Player", m]);
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod system {
    use super::*;
    pub struct Nothing;
    pub fn open() -> Option<Nothing> { None }
    impl Player for Nothing {
        fn read(&mut self) -> Option<Now> { None }
        fn cover(&mut self) -> Option<Vec<u8>> { None }
        fn command(&mut self, _: &str) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_players() {
        for (id, name) in [("Spotify.exe", "Spotify"), ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"), ("MSEdge", "Edge"), ("308046B0AF4A39CB", "Firefox"),
                           ("C:\\Tools\\MyPlayer.exe", "MyPlayer"), ("AppleInc.AppleMusicWin_nzyj5cx40ttqa!App", "Apple Music"), ("chromium.instance42", "Chromium")] {
            assert_eq!(app_name(id), name, "{id}");
        }
    }

    #[test]
    fn best_player() {
        assert!(rank("Spotify", true, false) > rank("Chrome", true, true));
        assert!(rank("Chrome", true, false) > rank("Spotify", false, true));
        assert!(rank("Spotify", false, true) > rank("Spotify", false, false));
    }

    #[test]
    fn only_news_are_sent() {
        let a = Now { title: "A".into(), track: "1".into(), playing: true, pos: 10.0, len: 200.0, ..Default::default() };
        assert!(!changed(Some(&a), Some(&Now { pos: 15.2, ..a.clone() }), 5.0));
        assert!(changed(Some(&a), Some(&Now { pos: 60.0, ..a.clone() }), 5.0));
        assert!(changed(Some(&a), Some(&Now { playing: false, pos: 15.0, ..a.clone() }), 5.0));
        assert!(changed(Some(&a), Some(&Now { track: "2".into(), ..a.clone() }), 0.0));
        assert!(changed(Some(&a), None, 1.0) && changed(None, Some(&a), 1.0) && !changed(None, None, 9.0));
    }
}
