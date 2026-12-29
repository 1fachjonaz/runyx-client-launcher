//! Where the launcher keeps its files.
//!
//! * Launcher data (settings, account list, logs): `%APPDATA%\MLBClient Launcher` on Windows.
//! * Game directory (Minecraft files, Java, instances): `%APPDATA%\.mlbclient` by default, changeable in Settings.
//!   Shared: `versions/`, `libraries/`, `assets/`, `runtime/`. Each Minecraft version gets its own instance folder
//!   `instances/<version>/` with its own mods, options, worlds and logs, so installations never mix.

use std::path::{Path, PathBuf};

pub fn launcher_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join("MLBClient Launcher")
}

pub fn logs_dir() -> PathBuf {
    launcher_dir().join("logs")
}

pub fn default_game_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    base.join(".mlbclient")
}

pub struct GameDirs {
    pub root: PathBuf,
}

impl GameDirs {
    pub fn new(root: impl AsRef<Path>) -> Self {
        GameDirs { root: root.as_ref().to_path_buf() }
    }
    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.versions().join(id)
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn runtime(&self) -> PathBuf {
        self.root.join("runtime")
    }
    pub fn instance(&self, mc: &str) -> PathBuf {
        self.root.join("instances").join(mc)
    }
    pub fn natives(&self, mc: &str) -> PathBuf {
        self.instance(mc).join(".natives")
    }
}
