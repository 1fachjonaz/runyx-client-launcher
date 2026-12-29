//! Runyx Performance: the optimization system of Runyx Client, installed by the launcher into each profile.
//!
//! Rules:
//! * A new profile gets it automatically (`Profile::performance = Some(true)`), as part of the normal installation.
//! * A profile from before Runyx Performance existed (`None`) is never changed by itself; the player can switch it on.
//! * The catalog names the build for every Minecraft version. No build for a version means: nothing is installed, the
//!   profile works without it, and the profile page says so.
//! * A file only gets its final name after its checksum was right, so an interrupted installation never leaves a half
//!   file that the game would load.

use serde::Serialize;
use std::path::Path;

use crate::catalog::{ModBuild, VersionEntry};
use crate::error::{msg, Result};
use crate::install::InstallState;
use crate::paths::GameDirs;
use crate::profiles::Profile;

pub const NAME: &str = "Runyx Performance";
/// Every jar of the system starts like this; only such files are ever replaced or removed here.
pub const PREFIX: &str = "runyx-performance-";
/// Folder in the launcher resources with the bundled jars.
pub const BUNDLED: &str = "performance";
/// Loaders with a build. Others are left alone instead of guessed.
const LOADERS: [&str; 2] = ["fabric", "quilt"];

#[derive(Clone, Debug, PartialEq)]
pub enum Selection<'a> {
    Install(&'a ModBuild),
    /// switched off, or an older profile that was never asked
    Off,
    /// wanted, but there is nothing that fits
    Unavailable(String),
}

/// Which component belongs into this profile?
pub fn select<'a>(entry: &'a VersionEntry, profile: &Profile, loader: &str) -> Selection<'a> {
    if profile.performance != Some(true) {
        return Selection::Off;
    }
    if !LOADERS.contains(&loader) {
        return Selection::Unavailable(format!("{NAME} is not available for {}", crate::loaders::title(loader)));
    }
    match &entry.performance {
        Some(b) => Selection::Install(b),
        None => Selection::Unavailable(format!("{NAME} is not available for Minecraft {}", entry.minecraft)),
    }
}

pub fn is_component(file: &str) -> bool {
    let n = file.to_lowercase();
    n.starts_with(PREFIX) && n.ends_with(".jar")
}

/// Removes components from a mods folder, except `keep`. Nothing else in the folder is touched.
pub fn remove_except(mods: &Path, keep: Option<&str>) {
    let Ok(read) = std::fs::read_dir(mods) else { return };
    for e in read.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let part = name.to_lowercase().starts_with(PREFIX) && name.ends_with(".part");
        if (is_component(&name) || part) && !keep.is_some_and(|k| k.eq_ignore_ascii_case(&name)) {
            log::info!("removing {}", e.path().display());
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// What the profile page shows.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Status {
    /// "active", "off", "unavailable", "missing" (installed before, file gone) or "pending" (comes with the next install)
    pub state: String,
    pub version: Option<String>,
    pub reason: Option<String>,
}

pub fn status(dirs: &GameDirs, entry: &VersionEntry, profile: &Profile, state: Option<&InstallState>) -> Status {
    let s = |state: &str, version: Option<String>, reason: Option<String>| Status { state: state.into(), version, reason };
    match select(entry, profile, &profile.loader_kind) {
        Selection::Off => s("off", None, None),
        Selection::Unavailable(why) => s("unavailable", None, Some(why)),
        Selection::Install(b) => {
            let there = dirs.instance(&profile.id).join("mods").join(&b.file).is_file();
            match state.and_then(|i| i.performance.as_deref()) {
                Some(v) if v == b.version && there => s("active", Some(b.version.clone()), None),
                Some(v) if v == b.version => s("missing", Some(b.version.clone()), None),
                _ => s("pending", Some(b.version.clone()), None),
            }
        }
    }
}

/// Problems and update need of one installed profile, for the normal install check.
pub fn check(dirs: &GameDirs, entry: &VersionEntry, profile: &Profile, state: &InstallState) -> (Vec<String>, bool) {
    match select(entry, profile, &profile.loader_kind) {
        Selection::Install(b) => {
            let current = state.performance.as_deref() == Some(b.version.as_str())
                && state.performance_sha256.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&b.sha256));
            if !current {
                return (Vec::new(), true);
            }
            let f = dirs.instance(&profile.id).join("mods").join(&b.file);
            let ok = std::fs::metadata(&f).map(|m| b.size == 0 || m.len() == b.size).unwrap_or(false);
            (if ok { Vec::new() } else { vec![format!("{NAME} is missing or damaged")] }, false)
        }
        _ => (Vec::new(), false),
    }
}

/// Switches it on or off. Off removes only our jar right away; on needs the next installation (the caller starts it).
pub fn set(game_dir: &str, id: &str, on: bool) -> Result<Profile> {
    let p = crate::profiles::set_performance(game_dir, id, on)?;
    if !on {
        let dirs = GameDirs::new(game_dir);
        remove_except(&dirs.instance(id).join("mods"), None);
        crate::install::forget_performance(&dirs, id)?;
    }
    Ok(p)
}

/// What the choice of the Java settings depends on.
#[derive(Clone, Copy, Debug)]
pub struct Machine {
    pub ram_mb: u64,
    pub cores: usize,
    /// ZGC needs Windows 10 1803 or newer
    pub zgc_possible: bool,
}

impl Machine {
    pub fn detect() -> Machine {
        let mut sys = sysinfo::System::new();
        sys.refresh_memory();
        let zgc_possible = if cfg!(windows) {
            sysinfo::System::kernel_version().and_then(|v| v.trim().parse::<u32>().ok()).is_some_and(|build| build >= 17134)
        } else {
            true
        };
        Machine {
            ram_mb: sys.total_memory() / 1024 / 1024,
            cores: std::thread::available_parallelism().map(|n| n.get()).unwrap_or(2),
            zgc_possible,
        }
    }
}

/// Java settings that go with Runyx Performance (measured, see the benchmark results of the project).
///
/// * Enough memory: the settings Mojang recommends for Java 25 (ZGC). Shortest pauses, but the game then really uses
///   the whole memory it was given.
/// * Otherwise: the normal collector with a short pause goal and smaller object headers. Nearly the same memory as before.
/// * Java 21 (Minecraft 1.21.11): nothing, because nothing was measured there.
///
/// Own arguments of the player always win: with any own memory collector setting nothing is added.
pub fn jvm_args(java_major: u32, heap_mb: u32, own_args: &str, own_java: bool, m: Machine) -> Vec<&'static str> {
    let own = own_args.split_whitespace().any(|a| {
        ["GC", "G1", "CompactObjectHeaders", "UnlockExperimentalVMOptions", "AlwaysPreTouch", "StringDeduplication"].iter().any(|k| a.contains(k))
    });
    if own || java_major < 25 {
        return Vec::new();
    }
    let mut v = Vec::new();
    if own_java {
        // an unknown Java may not know every setting; it must start anyway
        v.push("-XX:+IgnoreUnrecognizedVMOptions");
    }
    v.push("-XX:+UseCompactObjectHeaders");
    v.push("-XX:+UseStringDeduplication");
    let roomy = heap_mb >= 3072 && m.ram_mb >= 12_000 && m.ram_mb >= heap_mb as u64 * 5 / 2;
    if roomy && m.cores >= 4 && m.zgc_possible && !own_java {
        v.push("-XX:+UseZGC");
        v.push("-XX:+AlwaysPreTouch");
    } else {
        v.push("-XX:MaxGCPauseMillis=15");
    }
    v
}

/// A profile without the component must never fail because of it.
pub fn require_file(path: &Path) -> Result<()> {
    if path.is_file() { Ok(()) } else { Err(msg(format!("{NAME} was installed but its file is missing. Press Repair."))) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::LaunchOverrides;

    fn build() -> ModBuild {
        ModBuild { version: "0.1.0".into(), file: "runyx-performance-mc26.4-0.1.0.jar".into(), sha256: "ab".into(), size: 4, url: None, dir: None }
    }

    fn entry(perf: Option<ModBuild>) -> VersionEntry {
        VersionEntry { minecraft: "26.4".into(), loader: "0.20.1".into(), fabric_api: "1".into(), java: 25, mlbclient: None, client: None, performance: perf, note: None }
    }

    fn profile(id: &str, performance: Option<bool>) -> Profile {
        Profile {
            id: id.into(), name: id.into(), client: "mlb".into(), minecraft: "26.4".into(), loader_kind: "fabric".into(), loader: None, own_fabric_api: false,
            pack: None, color: 0, created: String::new(), last_played: None, launch: LaunchOverrides::default(), performance,
        }
    }

    fn temp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("runyx-perf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn old_profiles_are_not_changed() {
        let e = entry(Some(build()));
        assert_eq!(select(&e, &profile("a", None), "fabric"), Selection::Off);
        assert_eq!(select(&e, &profile("a", Some(false)), "fabric"), Selection::Off);
        assert!(matches!(select(&e, &profile("a", Some(true)), "fabric"), Selection::Install(_)));
    }

    #[test]
    fn nothing_is_guessed_for_other_loaders_or_versions() {
        let e = entry(Some(build()));
        for l in ["forge", "neoforge", "vanilla"] {
            assert!(matches!(select(&e, &profile("a", Some(true)), l), Selection::Unavailable(_)), "{l}");
        }
        assert!(matches!(select(&entry(None), &profile("a", Some(true)), "fabric"), Selection::Unavailable(_)));
    }

    #[test]
    fn removing_touches_only_our_files_and_only_this_profile() {
        let root = temp("remove");
        let (a, b) = (root.join("a"), root.join("b"));
        for d in [&a, &b] {
            std::fs::create_dir_all(d).unwrap();
            for f in ["runyx-performance-mc26.4-0.0.9.jar", "runyx-performance-mc26.4-0.1.0.jar", "runyx-performance-mc26.4-0.1.0.jar.part", "sodium.jar", "my-runyx-performance-notes.jar"] {
                std::fs::write(d.join(f), "x").unwrap();
            }
        }
        remove_except(&a, Some("runyx-performance-mc26.4-0.1.0.jar"));
        let mut left: Vec<String> = std::fs::read_dir(&a).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, ["my-runyx-performance-notes.jar", "runyx-performance-mc26.4-0.1.0.jar", "sodium.jar"]);
        assert_eq!(std::fs::read_dir(&b).unwrap().count(), 5);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn status_and_check_see_missing_damaged_and_outdated_files() {
        let root = temp("status");
        let dirs = GameDirs::new(&root);
        let p = profile("p-1", Some(true));
        let e = entry(Some(build()));
        let mods = dirs.instance("p-1").join("mods");
        std::fs::create_dir_all(&mods).unwrap();
        assert_eq!(status(&dirs, &e, &p, None).state, "pending");
        let mut st = InstallState::default();
        assert_eq!(check(&dirs, &e, &p, &st), (vec![], true)); // not installed yet
        st.performance = Some("0.1.0".into());
        st.performance_sha256 = Some("AB".into());
        assert_eq!(status(&dirs, &e, &p, Some(&st)).state, "missing");
        assert_eq!(check(&dirs, &e, &p, &st).0.len(), 1);
        std::fs::write(mods.join(build().file), "1234").unwrap();
        assert_eq!(status(&dirs, &e, &p, Some(&st)).state, "active");
        assert_eq!(check(&dirs, &e, &p, &st), (vec![], false));
        std::fs::write(mods.join(build().file), "12").unwrap(); // cut off
        assert_eq!(check(&dirs, &e, &p, &st).0.len(), 1);
        st.performance = Some("0.0.9".into());
        assert_eq!(check(&dirs, &e, &p, &st), (vec![], true));
        // switched off: no problem, no update
        assert_eq!(check(&dirs, &e, &profile("p-1", Some(false)), &st), (vec![], false));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn java_settings_fit_the_computer() {
        let big = Machine { ram_mb: 16_300, cores: 8, zgc_possible: true };
        let args = |heap, own: &str, m| jvm_args(25, heap, own, false, m).join(" ");
        assert!(args(4096, "", big).contains("UseZGC"));
        // a computer with 8 GB, few cores, a small or a huge heap, or an old Windows keeps the frugal collector
        for (heap, m) in [
            (4096, Machine { ram_mb: 8_100, ..big }), (4096, Machine { cores: 2, ..big }), (2048, big), (8192, big),
            (4096, Machine { zgc_possible: false, ..big }),
        ] {
            let a = args(heap, "", m);
            assert!(!a.contains("ZGC") && !a.contains("PreTouch") && a.contains("MaxGCPauseMillis"), "{heap} {m:?}");
        }
        // own settings win, other own arguments do not matter
        assert!(args(4096, "-XX:+UseG1GC", big).is_empty());
        assert!(args(4096, "-XX:MaxGCPauseMillis=50", big).is_empty());
        assert!(args(4096, "-Dfoo=1", big).contains("UseZGC"));
        // Java 21 was not measured
        assert!(jvm_args(21, 4096, "", false, big).is_empty());
        // an own Java: never fail on unknown settings
        let own = jvm_args(25, 4096, "", true, big);
        assert_eq!(own[0], "-XX:+IgnoreUnrecognizedVMOptions");
        assert!(!own.contains(&"-XX:+UseZGC"));
    }
}
