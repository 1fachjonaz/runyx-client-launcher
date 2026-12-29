//! Launcher settings (settings.json in the launcher folder). Defaults are chosen so that beginners never have to
//! open the settings: the bundled Mojang Java, half of the RAM (2-4 GB), 1280x720, English (German can be chosen).

use serde::{Deserialize, Serialize};
use std::fs;

use crate::paths;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub game_dir: String,
    pub memory_mb: u32,
    /// Empty = Java from Mojang that matches the Minecraft version (recommended).
    pub java_path: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub auto_update_check: bool,
    pub language: String,
    /// True once the player picked a language in the settings. Older versions picked German automatically by the
    /// system language; those settings go back to English until a language is chosen by hand.
    pub language_chosen: bool,
    pub selected_version: String,
    pub keep_open: bool,
    /// extra JVM arguments: only filled from the profile at launch, never stored in settings.json
    #[serde(skip)]
    pub extra_jvm_args: String,
    /// Azure application (client) ID used for the Microsoft login. Comes with the launcher build only: it is never
    /// sent to the interface and never written to settings.json (older files that still have it are ignored).
    #[serde(skip)]
    pub msa_client_id: String,
}

/// Azure application (client) ID of the MLBClient Launcher (public client, device-code login). Not a secret.
pub const DEFAULT_MSA_CLIENT_ID: &str = "6e346fb9-cba4-4a3d-87df-d1ec17a535c3";

pub fn default_memory_mb() -> u32 {
    let mut sys = sysinfo::System::new();
    sys.refresh_memory();
    let total_mb = (sys.total_memory() / 1024 / 1024) as u32;
    // half of the RAM, between 2 and 4 GB, in steps of 512 MB
    ((total_mb / 2) / 512 * 512).clamp(2048, 4096)
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            game_dir: paths::default_game_dir().to_string_lossy().into_owned(),
            memory_mb: default_memory_mb(),
            java_path: String::new(),
            width: 1280,
            height: 720,
            fullscreen: false,
            auto_update_check: true,
            language: "en".into(),
            language_chosen: false,
            selected_version: String::new(),
            keep_open: true,
            extra_jvm_args: String::new(),
            msa_client_id: option_env!("MLB_MSA_CLIENT_ID").unwrap_or(DEFAULT_MSA_CLIENT_ID).to_string(),
        }
    }
}

impl Settings {
    pub fn load() -> Settings {
        let path = paths::launcher_dir().join("settings.json");
        let mut s: Settings = fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        if s.game_dir.trim().is_empty() {
            s.game_dir = paths::default_game_dir().to_string_lossy().into_owned();
        }
        s.msa_client_id = option_env!("MLB_MSA_CLIENT_ID").unwrap_or(DEFAULT_MSA_CLIENT_ID).to_string();
        if !s.language_chosen {
            s.language = "en".into();
        }
        s.memory_mb = s.memory_mb.clamp(1024, 65536);
        s.width = s.width.clamp(640, 7680);
        s.height = s.height.clamp(480, 4320);
        s
    }

    pub fn save(&self) -> crate::error::Result<()> {
        let dir = paths::launcher_dir();
        fs::create_dir_all(&dir)?;
        let tmp = dir.join("settings.json.tmp");
        fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        fs::rename(tmp, dir.join("settings.json"))?;
        Ok(())
    }
}
