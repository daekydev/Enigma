//! Mojang version manifest, version JSON, rules and inheritance.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const VERSION_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VersionManifest {
    pub latest: Latest,
    pub versions: Vec<VersionSummary>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Latest {
    pub release: String,
    pub snapshot: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VersionSummary {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default, rename = "releaseTime")]
    pub release_time: String,
}

impl VersionManifest {
    pub fn find(&self, id: &str) -> Result<&VersionSummary> {
        self.versions
            .iter()
            .find(|v| v.id == id)
            .ok_or_else(|| Error::UnknownVersion(id.to_string()))
    }
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Artifact {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct AssetIndexRef {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default, rename = "totalSize")]
    pub total_size: u64,
    #[serde(default)]
    pub url: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Downloads {
    #[serde(default)]
    pub client: Option<Artifact>,
    #[serde(default)]
    pub server: Option<Artifact>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct LibDownloads {
    #[serde(default)]
    pub artifact: Option<Artifact>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, Artifact>>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Rule {
    #[serde(default)]
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Argument {
    Plain(String),
    Ruled {
        #[serde(default)]
        rules: Vec<Rule>,
        value: ArgValue,
    },
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Argument>,
    #[serde(default)]
    pub jvm: Vec<Argument>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct JavaVersion {
    #[serde(default)]
    pub component: String,
    #[serde(default, rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct Library {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub downloads: LibDownloads,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub rules: Option<Vec<Rule>>,
    #[serde(default)]
    pub extract: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct VersionDetails {
    pub id: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default, rename = "mainClass")]
    pub main_class: String,
    #[serde(default)]
    pub assets: String,
    #[serde(default, rename = "assetIndex")]
    pub asset_index: Option<AssetIndexRef>,
    #[serde(default)]
    pub downloads: Downloads,
    #[serde(default)]
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(default, rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    #[serde(default, rename = "javaVersion")]
    pub java_version: Option<JavaVersion>,
    #[serde(default, rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
    #[serde(default, rename = "releaseTime")]
    pub release_time: String,
    /// Set by Enigma, kept so the resolved file can be read again.
    #[serde(default, rename = "enigmaLoader")]
    pub loader: Option<String>,
    /// Version id that owns the client jar when this profile inherits one.
    #[serde(default, rename = "enigmaClientJar")]
    pub client_jar_id: Option<String>,
    #[serde(default, rename = "enigmaLoaderVersion")]
    pub loader_version: Option<String>,
}

impl VersionDetails {
    pub fn parse(text: &str) -> Result<Self> {
        serde_json::from_str(text).map_err(|e| Error::Json(e.to_string()))
    }

    /// True when the library applies to Linux aarch64.
    pub fn library_allowed(&self, lib: &Library) -> bool {
        match &lib.rules {
            None => true,
            Some(rules) => rules_allow(rules, false),
        }
    }

    /// Merge a child profile (Fabric, Quilt, custom) over its parent version.
    pub fn merge_child(mut child: Self, parent: Self) -> Self {
        if child.client_jar_id.is_none() {
            child.client_jar_id = Some(parent.id.clone());
        }
        if child.main_class.is_empty() {
            child.main_class = parent.main_class;
        }
        if child.assets.is_empty() {
            child.assets = parent.assets;
        }
        if child.asset_index.is_none() {
            child.asset_index = parent.asset_index;
        }
        if child.downloads.client.is_none() {
            child.downloads.client = parent.downloads.client;
        }
        if child.java_version.is_none() {
            child.java_version = parent.java_version;
        }
        if child.minecraft_arguments.is_none() {
            child.minecraft_arguments = parent.minecraft_arguments.clone();
        }
        match (&mut child.arguments, parent.arguments) {
            (Some(child_args), Some(parent_args)) => {
                let mut game = parent_args.game;
                game.extend(std::mem::take(&mut child_args.game));
                let mut jvm = parent_args.jvm;
                jvm.extend(std::mem::take(&mut child_args.jvm));
                child_args.game = game;
                child_args.jvm = jvm;
            }
            (None, Some(parent_args)) => child.arguments = Some(parent_args),
            _ => {}
        }
        // Child libraries win: keep them first and skip parent duplicates.
        let mut libs = std::mem::take(&mut child.libraries);
        for lib in parent.libraries {
            let key = maven_key(&lib.name);
            if !libs.iter().any(|l| maven_key(&l.name) == key) {
                libs.push(lib);
            }
        }
        child.libraries = libs;
        child.inherits_from = None;
        child
    }
}

pub fn rules_allow(rules: &[Rule], has_custom_resolution: bool) -> bool {
    let mut allowed = false;
    for rule in rules {
        if rule_matches(rule, has_custom_resolution) {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

pub fn rule_matches(rule: &Rule, has_custom_resolution: bool) -> bool {
    if let Some(os) = &rule.os {
        if let Some(name) = &os.name {
            if name != crate::OS_NAME {
                return false;
            }
        }
        if let Some(arch) = &os.arch {
            let ok = match arch.as_str() {
                "arm64" | "aarch64" => true,
                "x86" => false,
                _ => true,
            };
            if !ok {
                return false;
            }
        }
        if let Some(version) = &os.version {
            // Android reports Linux kernels we do not want to match on.
            if !version.is_empty() && !version.contains("^") {
                return false;
            }
        }
    }
    if let Some(features) = &rule.features {
        for (name, want) in features {
            let have = match name.as_str() {
                "is_demo_user" | "is_quick_play_singleplayer" | "is_quick_play_multiplayer"
                | "is_quick_play_realms" => false,
                "has_custom_resolution" => has_custom_resolution,
                _ => false,
            };
            if have != *want {
                return false;
            }
        }
    }
    true
}

/// `group:artifact:version[:classifier][@ext]` to a maven relative path.
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, ext) = match name.split_once('@') {
        Some((c, e)) => (c, e.to_string()),
        None => (name, "jar".to_string()),
    };
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0].replace('.', "/");
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).map(|c| format!("-{c}")).unwrap_or_default();
    Some(format!(
        "{group}/{artifact}/{version}/{artifact}-{version}{classifier}.{ext}"
    ))
}

/// `group:artifact` identity, used to deduplicate classpaths.
pub fn maven_key(name: &str) -> String {
    let coords = name.split('@').next().unwrap_or(name);
    let parts: Vec<&str> = coords.split(':').collect();
    match parts.len() {
        0 => String::new(),
        1 => parts[0].to_string(),
        _ => format!("{}:{}:{}", parts[0], parts[1], parts.get(3).copied().unwrap_or("")),
    }
}
