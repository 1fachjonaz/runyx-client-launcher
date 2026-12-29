//! Profiles: named game installations, each with its own Minecraft version and instance folder
//! (`instances/<id>/` with its own mods, options, worlds and configs).
//!
//! The list lives in `<launcher dir>/profiles.json`. Default profiles use the version as id (e.g. `26.4`) so the
//! installs of older launcher versions keep working. Profiles the player creates or imports get `p-<random>`.
//!
//! QuickClient was discontinued with Next Generation. Its profiles (`client: "qc"`, id `qc-<mc>`) are migrated once
//! to MLBClient: id, instance folder, worlds and settings stay untouched, and a backup of the old list is written
//! to `profiles.json.bak-qc` first. The MLBClient mod takes over the QuickClient settings folder on its first start.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

use crate::error::{msg, Result};
use crate::paths::{launcher_dir, GameDirs};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PackInfo {
    pub name: String,
    #[serde(default)]
    pub version: String,
    /// "modrinth" (.mrpack) or "curseforge" (zip)
    pub format: String,
}

/// Launch settings of one profile. Every field is optional: empty means "use the launcher settings".
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct LaunchOverrides {
    pub memory_mb: Option<u32>,
    pub java_path: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fullscreen: Option<bool>,
    /// extra JVM arguments, separated by spaces (only arguments that start with "-")
    pub jvm_args: Option<String>,
}

impl LaunchOverrides {
    /// Checks the values and drops empty ones, so a profile never stores nonsense.
    pub fn cleaned(mut self) -> Result<Self> {
        if let Some(m) = self.memory_mb {
            if !(1024..=65536).contains(&m) {
                return Err(msg("Memory must be between 1024 and 65536 MB."));
            }
        }
        if let Some(w) = self.width {
            self.width = Some(w.clamp(640, 7680));
        }
        if let Some(h) = self.height {
            self.height = Some(h.clamp(360, 4320));
        }
        self.java_path = self.java_path.map(|j| j.trim().to_string()).filter(|j| !j.is_empty());
        if let Some(args) = &self.jvm_args {
            let clean: Vec<&str> = args.split_whitespace().collect();
            if clean.iter().any(|a| !a.starts_with('-') || a.len() > 200) || clean.len() > 32 {
                return Err(msg("Every JVM argument has to start with \"-\" (at most 32 arguments)."));
            }
            if clean.iter().any(|a| a.starts_with("-Xmx") || a.starts_with("-Xms")) {
                return Err(msg("Set the memory with the memory slider, not with -Xmx / -Xms."));
            }
            self.jvm_args = if clean.is_empty() { None } else { Some(clean.join(" ")) };
        }
        Ok(self)
    }

    /// The launcher settings with this profile's values on top.
    pub fn apply(&self, base: &crate::settings::Settings) -> crate::settings::Settings {
        let mut s = base.clone();
        if let Some(m) = self.memory_mb { s.memory_mb = m; }
        if let Some(j) = &self.java_path { s.java_path = j.clone(); }
        if let Some(w) = self.width { s.width = w; }
        if let Some(h) = self.height { s.height = h; }
        if let Some(f) = self.fullscreen { s.fullscreen = f; }
        if let Some(a) = &self.jvm_args { s.extra_jvm_args = a.clone(); }
        s
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// always "mlb" (old lists may still say "qc", see `migrate_quickclient`)
    pub client: String,
    pub minecraft: String,
    /// vanilla, fabric, quilt, forge or neoforge; profiles from before the choice existed run on Fabric
    #[serde(default = "crate::loaders::default_kind")]
    pub loader_kind: String,
    /// Fabric: version wanted by a modpack (otherwise the catalog's). Other loaders: the chosen version.
    #[serde(default)]
    pub loader: Option<String>,
    /// the modpack brought its own Fabric API
    #[serde(default)]
    pub own_fabric_api: bool,
    #[serde(default)]
    pub pack: Option<PackInfo>,
    /// accent colour index for the card (0..7)
    #[serde(default)]
    pub color: u8,
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub last_played: Option<String>,
    /// own memory, Java, resolution and JVM arguments (empty = launcher settings)
    #[serde(default)]
    pub launch: LaunchOverrides,
    /// Runyx Performance: true in every new profile, false = switched off, missing = profile from before it existed
    #[serde(default)]
    pub performance: Option<bool>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct ProfileList {
    #[serde(default)]
    pub selected: Option<String>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
}

fn path() -> PathBuf {
    launcher_dir().join("profiles.json")
}

pub fn default_id(_client: &str, mc: &str) -> String {
    mc.to_string()
}

pub fn default_name(client: &str, mc: &str) -> String {
    format!("{} {mc}", crate::catalog::client_name(client))
}

fn check_client(client: &str) -> Result<()> {
    if client == "mlb" { Ok(()) } else { Err(msg("Unknown client")) }
}

pub fn clean_name(name: &str) -> Result<String> {
    let n: String = name.trim().chars().filter(|c| !c.is_control()).take(40).collect();
    if n.is_empty() {
        return Err(msg("Give the profile a name."));
    }
    Ok(n)
}

/// Loads the list. The first time, installs made by older launcher versions (`instances/<mc>`) become profiles.
pub fn load(game_dir: &str) -> ProfileList {
    if let Some(mut list) = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str::<ProfileList>(&t).ok()) {
        if migrate_client_names(&mut list) | migrate_quickclient(&mut list) {
            let _ = std::fs::copy(path(), path().with_extension("json.bak-qc"));
            let _ = save(&list);
        }
        return list;
    }
    let mut list = ProfileList::default();
    let dirs = GameDirs::new(game_dir);
    if let Ok(read) = std::fs::read_dir(dirs.root.join("instances")) {
        for e in read.flatten() {
            let id = e.file_name().to_string_lossy().into_owned();
            if let Some(st) = crate::install::read_state(&dirs, &id) {
                if st.minecraft.is_empty() || crate::mods::check_mc(&id).is_err() {
                    continue;
                }
                let client = "mlb".to_string();
                list.profiles.push(Profile {
                    id: id.clone(),
                    name: default_name(&client, &st.minecraft),
                    client,
                    minecraft: st.minecraft.clone(),
                    loader_kind: crate::loaders::default_kind(),
                    loader: None,
                    own_fabric_api: false,
                    pack: None,
                    color: 0,
                    created: st.installed_at.clone(),
                    last_played: None,
                    launch: LaunchOverrides::default(),
            performance: None,
                });
            }
        }
    }
    list.profiles.sort_by(|a, b| b.minecraft.cmp(&a.minecraft));
    list.selected = list.profiles.first().map(|p| p.id.clone());
    if !list.profiles.is_empty() {
        let _ = save(&list);
    }
    list
}

/// Runyx Client rename: profiles whose name is still the automatic "MLBClient <mc>" or "CrestClient <mc>" (optionally
/// with " (n)") get the same name with "Runyx Client"; names the player chose stay. Folders, ids and worlds never change.
pub fn migrate_client_names(list: &mut ProfileList) -> bool {
    let mut changed = false;
    for p in list.profiles.iter_mut() {
        if let Some(rest) = p.name.strip_prefix("MLBClient ").or_else(|| p.name.strip_prefix("CrestClient ")) {
            let auto = rest.chars().next().map_or(false, |c| c.is_ascii_digit())
                && rest.chars().all(|c| c.is_ascii_digit() || c == '.' || c == ' ' || c == '(' || c == ')');
            if auto {
                p.name = format!("Runyx Client {rest}");
                changed = true;
            }
        }
    }
    changed
}

/// Turns QuickClient profiles into Runyx Client profiles. Returns true when something changed. Names that only said
/// "QuickClient <mc>" become "Runyx Client <mc>" (with a number when that name is taken); custom names stay.
pub fn migrate_quickclient(list: &mut ProfileList) -> bool {
    let mut changed = false;
    let mut names: Vec<String> = list.profiles.iter().map(|p| p.name.clone()).collect();
    for p in list.profiles.iter_mut().filter(|p| p.client != "mlb") {
        p.client = "mlb".into();
        if p.name.starts_with("QuickClient") {
            let base = p.name.replacen("QuickClient", "Runyx Client", 1);
            let mut name = base.clone();
            let mut n = 2;
            while names.contains(&name) {
                name = format!("{base} ({n})");
                n += 1;
            }
            names.push(name.clone());
            p.name = name;
        }
        changed = true;
    }
    changed
}

pub fn save(list: &ProfileList) -> Result<()> {
    let p = path();
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(list)?)?;
    std::fs::rename(tmp, p)?;
    Ok(())
}

pub fn get(game_dir: &str, id: &str) -> Result<Profile> {
    load(game_dir)
        .profiles
        .into_iter()
        .find(|p| p.id == id)
        .ok_or_else(|| msg("This profile does not exist (any more)."))
}

/// The default profile of a project + version, created when missing (Versions tab).
pub fn ensure_default(game_dir: &str, client: &str, mc: &str) -> Result<Profile> {
    check_client(client)?;
    let mut list = load(game_dir);
    let id = default_id(client, mc);
    if let Some(p) = list.profiles.iter().find(|p| p.id == id) {
        return Ok(p.clone());
    }
    let p = Profile {
        id: id.clone(),
        name: default_name(client, mc),
        client: client.into(),
        minecraft: mc.into(),
        loader_kind: crate::loaders::default_kind(),
        loader: None,
        own_fabric_api: false,
        pack: None,
        color: 0,
        created: chrono::Local::now().to_rfc3339(),
        last_played: None,
        launch: LaunchOverrides::default(),
        // an instance folder without a profile entry is an older installation: leave it as it is
        performance: if GameDirs::new(game_dir).instance(mc).exists() { None } else { Some(true) },
    };
    list.profiles.push(p.clone());
    if list.selected.is_none() {
        list.selected = Some(id);
    }
    save(&list)?;
    Ok(p)
}

pub fn new_id() -> String {
    let u = uuid::Uuid::new_v4().simple().to_string();
    format!("p-{}", &u[..8])
}

pub fn create(game_dir: &str, mut p: Profile) -> Result<Profile> {
    check_client(&p.client)?;
    crate::mods::check_mc(&p.minecraft)?;
    p.name = clean_name(&p.name)?;
    p.id = new_id();
    p.performance = Some(p.performance.unwrap_or(true));
    p.created = chrono::Local::now().to_rfc3339();
    let mut list = load(game_dir);
    list.profiles.push(p.clone());
    if list.selected.is_none() {
        list.selected = Some(p.id.clone());
    }
    save(&list)?;
    Ok(p)
}

/// Changes name, colour, and (for own profiles) client and version. A changed client or version needs Install.
pub fn update(game_dir: &str, id: &str, name: &str, color: u8, client: &str, mc: &str) -> Result<Profile> {
    check_client(client)?;
    crate::mods::check_mc(mc)?;
    let mut list = load(game_dir);
    let p = list.profiles.iter_mut().find(|p| p.id == id).ok_or_else(|| msg("This profile does not exist."))?;
    p.name = clean_name(name)?;
    p.color = color % 8;
    // another Minecraft version would need another version of Forge, NeoForge or Quilt
    let fixed = p.id == default_id(&p.client, &p.minecraft) || p.pack.is_some() || p.loader_kind != "fabric";
    if !fixed {
        p.client = client.into();
        p.minecraft = mc.into();
    } else if p.client != client || p.minecraft != mc {
        return Err(msg("Client and version of this profile cannot be changed. Create a new profile instead."));
    }
    let out = p.clone();
    save(&list)?;
    Ok(out)
}

/// Removes the profile. With `files` its instance folder (mods, worlds, configs) is deleted too.
pub fn delete(game_dir: &str, id: &str, files: bool) -> Result<()> {
    crate::mods::check_mc(id)?;
    let mut list = load(game_dir);
    let before = list.profiles.len();
    list.profiles.retain(|p| p.id != id);
    if list.profiles.len() == before {
        return Err(msg("This profile does not exist."));
    }
    if list.selected.as_deref() == Some(id) {
        list.selected = list.profiles.first().map(|p| p.id.clone());
    }
    save(&list)?;
    if files {
        let dir = GameDirs::new(game_dir).instance(id);
        if dir.is_dir() {
            std::fs::remove_dir_all(&dir).map_err(|e| msg(format!("The profile folder could not be deleted: {e}")))?;
        }
    }
    Ok(())
}

/// Stores the launch settings of a profile.
pub fn set_launch(game_dir: &str, id: &str, launch: LaunchOverrides) -> Result<Profile> {
    let launch = launch.cleaned()?;
    let mut list = load(game_dir);
    let p = list.profiles.iter_mut().find(|p| p.id == id).ok_or_else(|| msg("This profile does not exist."))?;
    p.launch = launch;
    let out = p.clone();
    save(&list)?;
    Ok(out)
}

/// Switches Runyx Performance on or off for one profile.
pub fn set_performance(game_dir: &str, id: &str, on: bool) -> Result<Profile> {
    let mut list = load(game_dir);
    let p = list.profiles.iter_mut().find(|p| p.id == id).ok_or_else(|| msg("This profile does not exist."))?;
    p.performance = Some(on);
    let out = p.clone();
    save(&list)?;
    Ok(out)
}

/// Folders and files copied when a profile is duplicated. Worlds (saves) are not copied: they can be huge and a
/// copy of a world is easy to confuse with the original.
const DUPLICATE_ENTRIES: [&str; 7] = ["mods", "config", "resourcepacks", "shaderpacks", "options.txt", "servers.dat", "mlbclient-state.json"];

/// Copies a profile: same version and settings, own id and instance folder.
pub fn duplicate(game_dir: &str, id: &str, name: &str) -> Result<Profile> {
    let mut list = load(game_dir);
    let src = list.profiles.iter().find(|p| p.id == id).cloned().ok_or_else(|| msg("This profile does not exist."))?;
    let mut p = src.clone();
    p.id = new_id();
    p.name = clean_name(name)?;
    p.created = chrono::Local::now().to_rfc3339();
    p.last_played = None;
    let dirs = GameDirs::new(game_dir);
    let (from, to) = (dirs.instance(&src.id), dirs.instance(&p.id));
    if from.is_dir() {
        std::fs::create_dir_all(&to)?;
        for e in DUPLICATE_ENTRIES {
            let a = from.join(e);
            if a.is_dir() {
                copy_dir(&a, &to.join(e))?;
            } else if a.is_file() {
                std::fs::copy(&a, to.join(e))?;
            }
        }
    }
    list.profiles.push(p.clone());
    save(&list)?;
    Ok(p)
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)?.flatten() {
        let ft = e.file_type()?;
        if ft.is_symlink() {
            continue; // never follow links out of the instance folder
        }
        let dst = to.join(e.file_name());
        if ft.is_dir() {
            copy_dir(&e.path(), &dst)?;
        } else {
            std::fs::copy(e.path(), dst)?;
        }
    }
    Ok(())
}

pub fn select(game_dir: &str, id: &str) -> Result<()> {
    let mut list = load(game_dir);
    if !list.profiles.iter().any(|p| p.id == id) {
        return Err(msg("This profile does not exist."));
    }
    list.selected = Some(id.into());
    save(&list)
}

pub fn touch(game_dir: &str, id: &str) {
    let mut list = load(game_dir);
    if let Some(p) = list.profiles.iter_mut().find(|p| p.id == id) {
        p.last_played = Some(chrono::Local::now().to_rfc3339());
        let _ = save(&list);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prof(id: &str, name: &str, client: &str) -> Profile {
        Profile {
            id: id.into(),
            name: name.into(),
            client: client.into(),
            minecraft: "26.3".into(),
            loader_kind: crate::loaders::default_kind(),
            loader: None,
            own_fabric_api: false,
            pack: None,
            color: 4,
            created: String::new(),
            last_played: None,
            launch: LaunchOverrides::default(),
            performance: None,
        }
    }

    #[test]
    fn automatic_names_become_runyx_client() {
        let mut list = ProfileList {
            selected: None,
            profiles: vec![prof("26.3", "MLBClient 26.3", "mlb"), prof("p-1", "MLBClient 26.4 (2)", "mlb"), prof("p-2", "MLBClient Survival", "mlb"), prof("26.2", "CrestClient 26.2", "mlb"), prof("p-3", "CrestClient PvP", "mlb")],
        };
        assert!(migrate_client_names(&mut list));
        assert_eq!(list.profiles[0].name, "Runyx Client 26.3");
        assert_eq!(list.profiles[1].name, "Runyx Client 26.4 (2)");
        assert_eq!(list.profiles[2].name, "MLBClient Survival");
        assert_eq!(list.profiles[3].name, "Runyx Client 26.2");
        assert_eq!(list.profiles[4].name, "CrestClient PvP");
        assert_eq!(list.profiles[0].id, "26.3");
        assert!(!migrate_client_names(&mut list), "second run changes nothing");
    }

    #[test]
    fn quickclient_profiles_become_mlbclient_and_keep_their_folder() {
        let mut list = ProfileList {
            selected: Some("qc-26.3".into()),
            profiles: vec![
                prof("26.3", "MLBClient 26.3", "mlb"),
                prof("qc-26.3", "QuickClient 26.3", "qc"),
                prof("p-abc", "Mein Survival", "qc"),
            ],
        };
        assert!(migrate_quickclient(&mut list));
        assert!(list.profiles.iter().all(|p| p.client == "mlb"));
        assert_eq!(list.profiles[1].id, "qc-26.3");
        assert_eq!(list.profiles[1].name, "Runyx Client 26.3");
        assert_eq!(list.profiles[2].name, "Mein Survival");
        assert_eq!(list.selected.as_deref(), Some("qc-26.3"));
        assert!(!migrate_quickclient(&mut list), "second run changes nothing");
    }

    #[test]
    fn launch_overrides_are_checked_and_applied() {
        assert!(LaunchOverrides { memory_mb: Some(512), ..Default::default() }.cleaned().is_err());
        assert!(LaunchOverrides { jvm_args: Some("-Xmx8G".into()), ..Default::default() }.cleaned().is_err());
        assert!(LaunchOverrides { jvm_args: Some("rm -rf".into()), ..Default::default() }.cleaned().is_err());
        let o = LaunchOverrides {
            memory_mb: Some(6144),
            java_path: Some("  ".into()),
            width: Some(100),
            jvm_args: Some(" -XX:+UseZGC   -Dfoo=1 ".into()),
            ..Default::default()
        }
        .cleaned()
        .unwrap();
        assert_eq!(o.java_path, None);
        assert_eq!(o.width, Some(640));
        assert_eq!(o.jvm_args.as_deref(), Some("-XX:+UseZGC -Dfoo=1"));
        let base = crate::settings::Settings::default();
        let s = o.apply(&base);
        assert_eq!(s.memory_mb, 6144);
        assert_eq!(s.height, base.height);
        assert_eq!(s.extra_jvm_args, "-XX:+UseZGC -Dfoo=1");
    }
}
