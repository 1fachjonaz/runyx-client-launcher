//! Starts Minecraft with Fabric and MLBClient: builds the class path and the JVM/game arguments from the version
//! files (Fabric on top of Mojang's), starts Java in the instance folder and streams the game output into
//! logs/game-<version>.log and to the window. The access token is never written to a log.

use serde::Serialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tauri::{AppHandle, Emitter};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::auth::Session;
use crate::catalog::VersionEntry;
use crate::error::{msg, Result};
use crate::install;
use crate::mojang;
use crate::paths::GameDirs;
use crate::settings::Settings;

#[derive(Clone, Serialize)]
pub struct GameLine {
    pub version: String,
    pub line: String,
}

#[derive(Clone, Serialize)]
pub struct GameExit {
    pub version: String,
    pub code: Option<i32>,
    pub crashed: bool,
    pub seconds: u64,
}

fn read_json(path: &Path) -> Result<Value> {
    Ok(serde_json::from_str(&std::fs::read_to_string(path)?)?)
}

/// Collects the arguments of one "arguments.jvm" or "arguments.game" list that apply to this computer.
fn collect_args(list: Option<&Value>, features: &HashMap<&str, bool>, out: &mut Vec<String>) {
    let Some(Value::Array(items)) = list else { return };
    for item in items {
        match item {
            Value::String(s) => out.push(s.clone()),
            Value::Object(_) => {
                if !mojang::rules_allow(item.get("rules"), features) {
                    continue;
                }
                match item.get("value") {
                    Some(Value::String(s)) => out.push(s.clone()),
                    Some(Value::Array(a)) => out.extend(a.iter().filter_map(Value::as_str).map(String::from)),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

fn substitute(arg: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = arg.to_string();
    for (k, v) in vars {
        let key = format!("${{{k}}}");
        if out.contains(&key) {
            out = out.replace(&key, v);
        }
    }
    out
}

/// Major Java version of a java executable (runs `java -version`).
pub async fn java_major(java: &Path) -> Option<u32> {
    let out = tokio::process::Command::new(java).arg("-version").output().await.ok()?;
    let text = String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    parse_java_version(&text).map(|(major, _)| major)
}

pub fn parse_java_version(text: &str) -> Option<(u32, String)> {
    let start = text.find("version \"")? + 9;
    let rest = &text[start..];
    let version = &rest[..rest.find('"')?];
    let mut parts = version.split(|c: char| c == '.' || c == '_' || c == '-' || c == '+');
    let first: u32 = parts.next()?.parse().ok()?;
    let major = if first == 1 { parts.next()?.parse().ok()? } else { first };
    Some((major, version.to_string()))
}

/// Sets "fullscreen" in the instance's options.txt (Minecraft has no command line switch for it).
fn set_fullscreen(instance: &Path, on: bool) {
    let path = instance.join("options.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with("fullscreen:") {
                found = true;
                format!("fullscreen:{on}")
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(format!("fullscreen:{on}"));
    }
    let _ = std::fs::write(path, lines.join("\n") + "\n");
}

pub struct Prepared {
    pub java: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
}

/// Builds the full command line. Fails with a clear message when anything is missing.
pub async fn prepare(settings: &Settings, entry: &VersionEntry, profile: &crate::profiles::Profile, session: &Session) -> Result<Prepared> {
    let mc = entry.minecraft.as_str();
    let inst = profile.id.as_str();
    let pname = &profile.name;
    let status = install::check(settings, entry, profile);
    match status.status.as_str() {
        "ready" | "update" => {}
        "unavailable" => {
            return Err(msg(format!(
                "There is no {} build for Minecraft {mc} yet.",
                crate::catalog::client_name(&profile.client)
            )))
        }
        "not_installed" => return Err(msg(format!("{pname} is not installed yet. Press Install."))),
        _ => {
            return Err(msg(format!(
                "The installation of {pname} is incomplete ({}). Press Repair.",
                status.problems.join(", ")
            )))
        }
    }
    let state = status.installed.unwrap();
    let dirs = GameDirs::new(&settings.game_dir);
    let vanilla = read_json(&dirs.version_dir(mc).join(format!("{mc}.json")))?;
    let kind = state.loader_kind.as_str();
    let fid = crate::loaders::version_id(kind, mc, &state.loader);
    let loader = crate::loaders::read(&dirs, kind, &fid, &vanilla)?;
    let custom_res = !settings.fullscreen;
    let feats = mojang::features(custom_res);

    // Java
    let required = vanilla.pointer("/javaVersion/majorVersion").and_then(Value::as_u64).unwrap_or(21) as u32;
    let java = if settings.java_path.trim().is_empty() {
        mojang::runtime_java(&dirs.runtime().join(&state.java_component))
    } else {
        let p = PathBuf::from(settings.java_path.trim());
        match java_major(&p).await {
            Some(v) if v >= required => p,
            Some(v) => {
                return Err(msg(format!(
                    "Minecraft {mc} needs Java {required}, but the Java chosen in Settings is Java {v}. \
                     Clear the Java path to use the recommended Java."
                )))
            }
            None => return Err(msg("The Java chosen in Settings could not be started. Check the path.")),
        }
    };
    if !java.is_file() {
        return Err(msg("Java is missing. Press Repair."));
    }

    // class path: the loader's libraries win over Mojang's copies of the same library
    let mut seen = HashSet::new();
    let mut cp: Vec<String> = Vec::new();
    for v in [&loader, &vanilla] {
        if let Some(Value::Array(libs)) = v.get("libraries") {
            for lib in libs {
                if !mojang::rules_allow(lib.get("rules"), &feats) {
                    continue;
                }
                let name = lib.get("name").and_then(Value::as_str).unwrap_or_default();
                if !seen.insert(mojang::library_key(name)) {
                    continue;
                }
                let one = serde_json::json!({"libraries": [lib]});
                for d in mojang::libraries(&one, &dirs.libraries(), &feats).classpath {
                    cp.push(d.path.to_string_lossy().into_owned());
                }
            }
        }
    }
    cp.push(crate::loaders::game_jar(&dirs, kind, mc, &fid)?.to_string_lossy().into_owned());
    let sep = if cfg!(windows) { ";" } else { ":" };

    let instance = dirs.instance(inst);
    std::fs::create_dir_all(&instance)?;
    set_fullscreen(&instance, settings.fullscreen);
    let asset_index = vanilla.pointer("/assetIndex/id").and_then(Value::as_str).unwrap_or("legacy");
    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("natives_directory", dirs.natives(inst).to_string_lossy().into_owned());
    vars.insert("launcher_name", "Runyx Launcher".into());
    vars.insert("launcher_version", env!("CARGO_PKG_VERSION").into());
    vars.insert("classpath", cp.join(sep));
    vars.insert("classpath_separator", sep.into());
    vars.insert("library_directory", dirs.libraries().to_string_lossy().into_owned());
    vars.insert("version_name", fid.clone());
    vars.insert("game_directory", instance.to_string_lossy().into_owned());
    vars.insert("assets_root", dirs.assets().to_string_lossy().into_owned());
    vars.insert("assets_index_name", asset_index.into());
    vars.insert("auth_player_name", session.name.clone());
    vars.insert("auth_uuid", session.uuid.clone());
    vars.insert("auth_access_token", session.access_token.clone());
    vars.insert("auth_session", session.access_token.clone());
    vars.insert("clientid", String::new());
    vars.insert("auth_xuid", session.xuid.clone());
    vars.insert("user_type", "msa".into());
    vars.insert("user_properties", "{}".into());
    vars.insert("version_type", "Runyx Client".into());
    vars.insert("resolution_width", settings.width.to_string());
    vars.insert("resolution_height", settings.height.to_string());

    let mut jvm = vec![format!("-Xmx{}M", settings.memory_mb), format!("-Xms{}M", (settings.memory_mb / 4).max(512))];
    if profile.performance == Some(true) {
        let own_java = !settings.java_path.trim().is_empty();
        let extra = crate::perf::jvm_args(required, settings.memory_mb, &settings.extra_jvm_args, own_java, crate::perf::Machine::detect());
        log::info!("Java settings of {}: {}", crate::perf::NAME, extra.join(" "));
        jvm.extend(extra.into_iter().map(String::from));
    }
    // the client's music display starts this program as a helper (media.rs)
    if let Some(p) = crate::media::program() {
        jvm.push(format!("-Drunyx.media={}", p.display()));
    }
    // extra arguments of the profile (checked when saved: each starts with "-", no -Xmx/-Xms)
    jvm.extend(settings.extra_jvm_args.split_whitespace().filter(|a| a.starts_with('-')).map(String::from));
    collect_args(vanilla.pointer("/arguments/jvm"), &feats, &mut jvm);
    collect_args(loader.pointer("/arguments/jvm"), &feats, &mut jvm);
    if let Some(log) = vanilla.pointer("/logging/client") {
        let id = log.pointer("/file/id").and_then(Value::as_str).unwrap_or("client.xml");
        let path = dirs.assets().join("log_configs").join(id);
        if path.is_file() {
            if let Some(arg) = log.get("argument").and_then(Value::as_str) {
                jvm.push(arg.replace("${path}", &path.to_string_lossy()));
            }
        }
    }
    let mut game = Vec::new();
    collect_args(vanilla.pointer("/arguments/game"), &feats, &mut game);
    collect_args(loader.pointer("/arguments/game"), &feats, &mut game);
    let main = loader.get("mainClass").and_then(Value::as_str).ok_or_else(|| msg("The version file of the modloader has no main class"))?;

    let mut args: Vec<String> = jvm.iter().map(|a| substitute(a, &vars)).collect();
    args.push(main.to_string());
    args.extend(game.iter().map(|a| substitute(a, &vars)));
    Ok(Prepared { java, args, cwd: instance })
}

/// Minecraft prints its log as log4j XML events for launchers. This turns them back into readable lines
/// ("[12:00:01] [Render thread/INFO] (Minecraft) message"); other output passes through unchanged.
#[derive(Default)]
struct Log4jParser {
    head: Option<String>,
    capturing: bool,
    buf: String,
}

fn attr(line: &str, name: &str) -> String {
    let key = format!("{name}=\"");
    line.find(&key)
        .map(|i| &line[i + key.len()..])
        .and_then(|r| r.find('"').map(|j| r[..j].to_string()))
        .unwrap_or_default()
}

impl Log4jParser {
    fn feed(&mut self, line: &str) -> Vec<String> {
        let mut out = Vec::new();
        let trimmed = line.trim_start();
        if trimmed.starts_with("<log4j:Event") {
            let ts: i64 = attr(trimmed, "timestamp").parse().unwrap_or(0);
            let time = chrono::DateTime::from_timestamp_millis(ts)
                .map(|d| d.with_timezone(&chrono::Local).format("%H:%M:%S").to_string())
                .unwrap_or_default();
            let logger = attr(trimmed, "logger");
            let short = logger.rsplit('.').next().unwrap_or(&logger).to_string();
            self.head = Some(format!("[{time}] [{}/{}] ({short})", attr(trimmed, "thread"), attr(trimmed, "level")));
            return out;
        }
        if trimmed.starts_with("</log4j:Event>") {
            self.head = None;
            return out;
        }
        for marker in ["<log4j:Message><![CDATA[", "<log4j:Throwable><![CDATA["] {
            if let Some(i) = line.find(marker) {
                self.capturing = true;
                self.buf.clear();
                let rest = &line[i + marker.len()..];
                return self.capture(rest, out);
            }
        }
        if self.capturing {
            return self.capture(line, out);
        }
        if self.head.is_none() && !trimmed.starts_with("<log4j:") {
            out.push(line.to_string());
        }
        out
    }

    fn capture(&mut self, text: &str, mut out: Vec<String>) -> Vec<String> {
        if let Some(end) = text.find("]]>") {
            self.buf.push_str(&text[..end]);
            self.capturing = false;
            let head = self.head.clone().unwrap_or_default();
            for (i, l) in self.buf.lines().enumerate() {
                out.push(if i == 0 { format!("{head} {l}") } else { l.to_string() });
            }
            self.buf.clear();
        } else {
            self.buf.push_str(text);
            self.buf.push('\n');
        }
        out
    }
}

/// Starts the game and reports its output and exit through events ("game-log", "game-exit").
pub async fn start(app: AppHandle, version: String, p: Prepared) -> Result<u32> {
    let log_path = crate::paths::logs_dir().join(format!("game-{version}.log"));
    let mut log_file = tokio::fs::File::create(&log_path).await?;
    let printable = crate::logger::redact(&format!("{} {}", p.java.display(), p.args.join(" ")));
    log::info!("starting Minecraft {version}: {printable}");
    log_file.write_all(format!("[Runyx Launcher] {printable}\n").as_bytes()).await?;

    let mut cmd = tokio::process::Command::new(&p.java);
    cmd.args(&p.args).current_dir(&p.cwd).stdout(Stdio::piped()).stderr(Stdio::piped()).stdin(Stdio::null());
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| msg(format!("Java could not be started: {e}")))?;
    let pid = child.id().unwrap_or(0);
    let started = std::time::Instant::now();
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    for stream in [child.stdout.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
                   child.stderr.take().map(|s| Box::new(s) as Box<dyn tokio::io::AsyncRead + Unpin + Send>)]
        .into_iter()
        .flatten()
    {
        let tx = tx.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stream).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let _ = tx.send(line);
            }
        });
    }
    drop(tx);
    let app2 = app.clone();
    let version2 = version.clone();
    tokio::spawn(async move {
        let mut crashed_hint = false;
        let mut parser = Log4jParser::default();
        while let Some(raw) = rx.recv().await {
            for line in parser.feed(&raw) {
                let line = crate::logger::redact(&line);
                if line.contains("Crash report saved to") || line.contains("#@!@# Game crashed!") {
                    crashed_hint = true;
                }
                let _ = log_file.write_all(line.as_bytes()).await;
                let _ = log_file.write_all(b"\n").await;
                let _ = app2.emit("game-log", GameLine { version: version2.clone(), line });
            }
        }
        let _ = log_file.flush().await;
        let status = child.wait().await.ok();
        let code = status.and_then(|s| s.code());
        let crashed = crashed_hint || code.map(|c| c != 0).unwrap_or(false);
        log::info!("Minecraft {version2} exited with {:?} after {}s", code, started.elapsed().as_secs());
        crate::extras::add_playtime(&version2, started.elapsed().as_secs());
        let _ = app2.emit(
            "game-exit",
            GameExit { version: version2, code, crashed, seconds: started.elapsed().as_secs() },
        );
    });
    Ok(pid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn java_versions() {
        assert_eq!(parse_java_version("openjdk version \"25.0.1\" 2025-10-21").unwrap().0, 25);
        assert_eq!(parse_java_version("java version \"1.8.0_451\"").unwrap().0, 8);
        assert_eq!(parse_java_version("openjdk version \"21\" 2023-09-19").unwrap().0, 21);
        assert!(parse_java_version("garbage").is_none());
    }

    #[test]
    fn log4j_lines() {
        let mut p = Log4jParser::default();
        let mut out = Vec::new();
        for l in [
            "<log4j:Event logger=\"net.minecraft.client.Minecraft\" timestamp=\"1793462175131\" level=\"INFO\" thread=\"Render thread\">",
            "  <log4j:Message><![CDATA[Hello world]]></log4j:Message>",
            "</log4j:Event>",
            "plain line",
            "<log4j:Event logger=\"x\" timestamp=\"0\" level=\"ERROR\" thread=\"main\">",
            "  <log4j:Message><![CDATA[first",
            "second]]></log4j:Message>",
            "</log4j:Event>",
        ] {
            out.extend(p.feed(l));
        }
        assert!(out[0].ends_with("[Render thread/INFO] (Minecraft) Hello world"), "{}", out[0]);
        assert_eq!(out[1], "plain line");
        assert!(out[2].ends_with("[main/ERROR] (x) first"));
        assert_eq!(out[3], "second");
        assert_eq!(out.len(), 4);
    }

    #[test]
    fn args_substitution() {
        let mut vars = HashMap::new();
        vars.insert("auth_player_name", "Steve".to_string());
        vars.insert("game_directory", "/g".to_string());
        assert_eq!(substitute("--username=${auth_player_name}", &vars), "--username=Steve");
        assert_eq!(substitute("${game_directory}/x", &vars), "/g/x");
        assert_eq!(substitute("${unknown}", &vars), "${unknown}");
    }
}
