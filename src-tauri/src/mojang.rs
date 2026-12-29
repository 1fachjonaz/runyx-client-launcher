//! Mojang's version files: rules ("only on Windows", "only with a custom resolution"), libraries and assets.
//! Everything comes from piston-meta.mojang.com / libraries.minecraft.net / resources.download.minecraft.net.

use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::net::Download;

pub const VERSION_MANIFEST: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const JAVA_MANIFEST: &str =
    "https://piston-meta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";
pub const ASSET_BASE: &str = "https://resources.download.minecraft.net";

pub fn os_name() -> &'static str {
    if cfg!(windows) {
        "windows"
    } else if cfg!(target_os = "macos") {
        "osx"
    } else {
        "linux"
    }
}

pub fn os_arch() -> &'static str {
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else if cfg!(target_arch = "x86") {
        "x86"
    } else {
        "x86_64"
    }
}

/// Mojang's key for the Java runtime of this computer.
pub fn java_platform() -> &'static str {
    match (os_name(), os_arch()) {
        ("windows", "arm64") => "windows-arm64",
        ("windows", "x86") => "windows-x86",
        ("windows", _) => "windows-x64",
        ("osx", "arm64") => "mac-os-arm64",
        ("osx", _) => "mac-os",
        (_, "x86") => "linux-i386",
        _ => "linux",
    }
}

/// Evaluates a "rules" list. Without rules everything is allowed; with rules the last matching rule decides.
pub fn rules_allow(rules: Option<&Value>, features: &HashMap<&str, bool>) -> bool {
    let Some(Value::Array(rules)) = rules else { return true };
    let mut allowed = false;
    for rule in rules {
        let mut matches = true;
        if let Some(os) = rule.get("os") {
            if let Some(name) = os.get("name").and_then(Value::as_str) {
                if name != os_name() {
                    matches = false;
                }
            }
            if let Some(arch) = os.get("arch").and_then(Value::as_str) {
                if arch != os_arch() && !(arch == "x86" && os_arch() == "x86") {
                    matches = false;
                }
            }
        }
        if let Some(Value::Object(f)) = rule.get("features") {
            for (k, v) in f {
                let want = v.as_bool().unwrap_or(false);
                if features.get(k.as_str()).copied().unwrap_or(false) != want {
                    matches = false;
                }
            }
        }
        if matches {
            allowed = rule.get("action").and_then(Value::as_str) == Some("allow");
        }
    }
    allowed
}

/// "group:artifact:version[:classifier][@ext]" -> "group/path/artifact/version/artifact-version[-classifier].jar"
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let (artifact, version) = (parts[1], parts[2]);
    let file = match parts.get(3) {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!("{group}/{artifact}/{version}/{file}"))
}

/// Identity of a library without its version (to let the Fabric version of a library win over Mojang's).
pub fn library_key(name: &str) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    match parts.len() {
        0..=2 => name.to_string(),
        3 => format!("{}:{}", parts[0], parts[1]),
        _ => format!("{}:{}:{}", parts[0], parts[1], parts[3]),
    }
}

pub struct LibFiles {
    /// files that go on the class path
    pub classpath: Vec<Download>,
    /// old-style native jars that have to be extracted into the natives folder
    pub natives: Vec<(Download, Vec<String>)>,
}

/// Libraries of one version file that apply to this computer. An empty `url` means: made on this computer by the
/// installer of the loader, not a download.
pub fn libraries(version: &Value, lib_dir: &Path, features: &HashMap<&str, bool>) -> LibFiles {
    let mut out = LibFiles { classpath: Vec::new(), natives: Vec::new() };
    let Some(Value::Array(libs)) = version.get("libraries") else { return out };
    for lib in libs {
        if !rules_allow(lib.get("rules"), features) {
            continue;
        }
        let name = lib.get("name").and_then(Value::as_str).unwrap_or_default();
        // Mojang style: downloads.artifact
        if let Some(art) = lib.pointer("/downloads/artifact") {
            if let Some(d) = artifact_download(art, lib_dir, name) {
                out.classpath.push(d);
            }
        } else if let Some(base) = lib.get("url").and_then(Value::as_str) {
            // Fabric / Maven style: name + repository url (+ sha1 / size)
            if let Some(path) = maven_path(name) {
                let base = if base.ends_with('/') { base.to_string() } else { format!("{base}/") };
                out.classpath.push(Download::new(
                    format!("{base}{path}"),
                    lib_dir.join(&path),
                    lib.get("sha1").and_then(Value::as_str).map(String::from),
                    lib.get("size").and_then(Value::as_u64),
                ));
            }
        } else if lib.get("downloads").is_none() {
            if let Some(path) = maven_path(name) {
                out.classpath.push(Download::new(
                    format!("https://libraries.minecraft.net/{path}"),
                    lib_dir.join(&path),
                    None,
                    None,
                ));
            }
        }
        // old-style natives
        if let Some(key) = lib.pointer(&format!("/natives/{}", os_name())).and_then(Value::as_str) {
            let key = key.replace("${arch}", if os_arch() == "x86" { "32" } else { "64" });
            if let Some(art) = lib.pointer(&format!("/downloads/classifiers/{key}")) {
                if let Some(d) = artifact_download(art, lib_dir, name) {
                    let exclude = lib
                        .pointer("/extract/exclude")
                        .and_then(Value::as_array)
                        .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                        .unwrap_or_default();
                    out.natives.push((d, exclude));
                }
            }
        }
    }
    out
}

fn artifact_download(art: &Value, lib_dir: &Path, name: &str) -> Option<Download> {
    let path = art
        .get("path")
        .and_then(Value::as_str)
        .map(String::from)
        .or_else(|| maven_path(name))?;
    let url = art.get("url").and_then(Value::as_str).unwrap_or_default();
    Some(Download::new(
        url,
        lib_dir.join(path),
        art.get("sha1").and_then(Value::as_str).map(String::from),
        art.get("size").and_then(Value::as_u64),
    ))
}

/// Asset objects listed in an asset index.
pub fn asset_objects(index: &Value, assets_dir: &Path) -> Vec<Download> {
    let mut out = Vec::new();
    if let Some(Value::Object(objects)) = index.get("objects") {
        let mut seen = std::collections::HashSet::new();
        for obj in objects.values() {
            let Some(hash) = obj.get("hash").and_then(Value::as_str) else { continue };
            if !seen.insert(hash.to_string()) {
                continue;
            }
            let prefix = &hash[..2];
            out.push(Download::new(
                format!("{ASSET_BASE}/{prefix}/{hash}"),
                assets_dir.join("objects").join(prefix).join(hash),
                Some(hash.to_string()),
                obj.get("size").and_then(Value::as_u64),
            ));
        }
    }
    out
}

/// Java executable inside an installed Mojang runtime.
pub fn runtime_java(runtime_dir: &Path) -> PathBuf {
    if cfg!(windows) {
        runtime_dir.join("bin").join("javaw.exe")
    } else if cfg!(target_os = "macos") {
        runtime_dir.join("jre.bundle/Contents/Home/bin/java")
    } else {
        runtime_dir.join("bin").join("java")
    }
}

/// Features used to evaluate argument rules.
pub fn features(custom_resolution: bool) -> HashMap<&'static str, bool> {
    let mut f = HashMap::new();
    f.insert("is_demo_user", false);
    f.insert("has_custom_resolution", custom_resolution);
    f.insert("has_quick_plays_support", false);
    f.insert("is_quick_play_singleplayer", false);
    f.insert("is_quick_play_multiplayer", false);
    f.insert("is_quick_play_realms", false);
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn maven_paths() {
        assert_eq!(maven_path("org.ow2.asm:asm:9.10.1").unwrap(), "org/ow2/asm/asm/9.10.1/asm-9.10.1.jar");
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.4.1:natives-windows").unwrap(),
            "org/lwjgl/lwjgl/3.4.1/lwjgl-3.4.1-natives-windows.jar"
        );
        assert_eq!(maven_path("a.b:c:1@zip").unwrap(), "a/b/c/1/c-1.zip");
        assert!(maven_path("broken").is_none());
    }

    #[test]
    fn rules() {
        let f = features(true);
        assert!(rules_allow(None, &f));
        let only_other_os = json!([{"action": "allow", "os": {"name": "some-other-os"}}]);
        assert!(!rules_allow(Some(&only_other_os), &f));
        let this_os = json!([{"action": "allow", "os": {"name": os_name()}}]);
        assert!(rules_allow(Some(&this_os), &f));
        let disallow_here = json!([{"action": "allow"}, {"action": "disallow", "os": {"name": os_name()}}]);
        assert!(!rules_allow(Some(&disallow_here), &f));
        let demo = json!([{"action": "allow", "features": {"is_demo_user": true}}]);
        assert!(!rules_allow(Some(&demo), &f));
        let res = json!([{"action": "allow", "features": {"has_custom_resolution": true}}]);
        assert!(rules_allow(Some(&res), &f));
        assert!(!rules_allow(Some(&res), &features(false)));
    }

    #[test]
    fn library_keys() {
        assert_eq!(library_key("org.ow2.asm:asm:9.9"), library_key("org.ow2.asm:asm:9.10.1"));
        assert_ne!(library_key("org.lwjgl:lwjgl:3.4.1"), library_key("org.lwjgl:lwjgl:3.4.1:natives-windows"));
    }
}
