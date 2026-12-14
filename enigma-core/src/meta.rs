//! High level install flow: fetch manifests, download the game, write profiles.

use crate::config::GameConfig;
use crate::download::{HttpClient, Job, Progress, ProgressFn};
use crate::error::{Error, Result};
use crate::files::GameDirs;
use crate::manifest::{VersionDetails, VersionManifest, VERSION_MANIFEST_URL};
use std::path::Path;

pub const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
pub const QUILT_META: &str = "https://meta.quiltmc.org/v3";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Loader {
    Vanilla,
    Fabric,
    Quilt,
}

impl Loader {
    pub fn parse(value: &str) -> Self {
        match value.to_ascii_lowercase().as_str() {
            "fabric" => Loader::Fabric,
            "quilt" => Loader::Quilt,
            _ => Loader::Vanilla,
        }
    }
    pub fn as_str(&self) -> &'static str {
        match self {
            Loader::Vanilla => "vanilla",
            Loader::Fabric => "fabric",
            Loader::Quilt => "quilt",
        }
    }
}

pub struct Installer<'a> {
    pub http: &'a HttpClient,
    pub dirs: &'a GameDirs,
    pub threads: usize,
}

impl<'a> Installer<'a> {
    pub fn version_manifest(&self) -> Result<VersionManifest> {
        self.http.get_json(VERSION_MANIFEST_URL)
    }

    /// Loads a version profile, following `inheritsFrom` one level.
    pub fn load_version(&self, id: &str) -> Result<VersionDetails> {
        let own = self.read_profile(id)?;
        match own.inherits_from.clone() {
            Some(parent_id) => {
                let parent = match self.read_profile(&parent_id) {
                    Ok(p) => p,
                    Err(_) => {
                        let details: VersionDetails =
                            self.http.get_json(&self.meta_url(&parent_id)?)?;
                        details
                    }
                };
                Ok(VersionDetails::merge_child(own, parent))
            }
            None => Ok(own),
        }
    }

    fn read_profile(&self, id: &str) -> Result<VersionDetails> {
        let path = self.dirs.version_json(id);
        let text = std::fs::read_to_string(&path).map_err(|_| Error::Missing(path.display().to_string()))?;
        VersionDetails::parse(&text)
    }

    fn meta_url(&self, id: &str) -> Result<String> {
        let manifest = self.version_manifest()?;
        Ok(manifest.find(id)?.url.clone())
    }

    /// Writes `versions/<id>/<id>.json` from Mojang meta.
    pub fn write_vanilla_profile(&self, id: &str) -> Result<VersionDetails> {
        let manifest = self.version_manifest()?;
        let summary = manifest.find(id)?;
        let text = self.http.get_text(&summary.url)?;
        let details = VersionDetails::parse(&text)?;
        let path = self.dirs.version_json(id);
        crate::files::write_atomic(&path, text.as_bytes())?;
        Ok(details)
    }

    /// Installs a Fabric or Quilt loader profile and returns its version id.
    /// `wanted` picks a loader build; None takes the newest one.
    pub fn write_loader_profile(
        &self,
        mc_version: &str,
        loader: Loader,
        wanted: Option<&str>,
        progress: ProgressFn,
    ) -> Result<String> {
        let base = match loader {
            Loader::Fabric => FABRIC_META,
            Loader::Quilt => QUILT_META,
            Loader::Vanilla => return Ok(mc_version.to_string()),
        };
        let list: Vec<serde_json::Value> =
            self.http.get_json(&format!("{base}/versions/loader/{mc_version}"))?;
        let available: Vec<String> = list
            .iter()
            .filter_map(|item| {
                item.get("loader")
                    .and_then(|l| l.get("version"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            })
            .collect();
        let loader_version = match wanted {
            Some(version) if available.iter().any(|v| v == version) => version.to_string(),
            Some(version) => {
                return Err(Error::Other(format!(
                    "{version} yukleyicisi {mc_version} icin yok"
                )))
            }
            None => available
                .first()
                .cloned()
                .ok_or_else(|| Error::Other(format!("{mc_version} icin loader yok")))?,
        };
        let profile_id = format!("{mc_version}-{}", loader.as_str());
        let profile_url = format!(
            "{base}/versions/loader/{mc_version}/{loader_version}/profile/json"
        );
        progress(&Progress {
            done: 0,
            total: 1,
            current: format!("{} {}", loader.as_str(), loader_version),
        });
        let text = self.http.get_text(&profile_url)?;
        let mut profile = VersionDetails::parse(&text)?;
        profile.loader = Some(loader.as_str().to_string());
        profile.loader_version = Some(loader_version);
        profile.id = profile_id.clone();
        profile.client_jar_id = Some(mc_version.to_string());
        if profile.inherits_from.is_none() {
            profile.inherits_from = Some(mc_version.to_string());
        }
        // Make sure the base version is available for inheritance.
        if !self.dirs.version_json(mc_version).is_file() {
            self.write_vanilla_profile(mc_version)?;
        }
        let normalized = serde_json::to_string(&profile)
            .map_err(|e| Error::Json(e.to_string()))?;
        crate::files::write_atomic(&self.dirs.version_json(&profile_id), normalized.as_bytes())?;
        Ok(profile_id)
    }

    /// Downloads every library, client jar and asset object for a version.
    pub fn install(&self, version: &VersionDetails, progress: ProgressFn) -> Result<()> {
        self.dirs.create()?;
        let resolved = self.resolve_launch(version)?;
        let mut jobs = resolved.library_jobs;
        jobs.extend(resolved.asset_jobs);
        if let Some(index) = &version.asset_index {
            let index_path = self.dirs.indexes().join(format!("{}.json", index.id));
            if index_path.is_file() {
                jobs.extend(self.asset_object_jobs(&index_path)?);
            }
        }
        self.http.download_all(&jobs, self.threads, progress)
    }

    /// Builds the launch plan without a JRE path, used to collect shortcuts.
    pub fn resolve_launch(&self, version: &VersionDetails) -> Result<crate::launch::LaunchPlan> {
        let config = GameConfig {
            game_dir: self.dirs.root.clone(),
            ..GameConfig::default()
        };
        crate::launch::build(crate::launch::BuildInput {
            version,
            dirs: self.dirs,
            config: &config,
            username: "Player",
            uuid: "00000000000000000000000000000000",
            access_token: "0",
            jre_home: Path::new(""),
            natives_dir: &self.dirs.natives(&version.id),
            app_lib_dir: None,
            shim_lib_name: "libenigma.so",
            gl_lib_name: "",
        })
    }

    fn asset_object_jobs(&self, index_path: &Path) -> Result<Vec<Job>> {
        let text = std::fs::read_to_string(index_path)
            .map_err(|_| Error::Missing(index_path.display().to_string()))?;
        let index: AssetIndexFile = serde_json::from_str(&text)?;
        let mut jobs = Vec::new();
        for (name, object) in index.objects {
            let hash = object.hash;
            if hash.len() < 2 {
                continue;
            }
            let path = self
                .dirs
                .objects()
                .join(&hash[..2])
                .join(&hash);
            jobs.push(Job {
                url: format!("https://resources.download.minecraft.net/{}/{}", &hash[..2], hash),
                path,
                sha1: Some(hash.clone()),
                size: object.size,
                label: name,
            });
        }
        Ok(jobs)
    }
}

#[derive(serde::Deserialize)]
struct AssetIndexFile {
    objects: std::collections::HashMap<String, AssetObject>,
}

#[derive(serde::Deserialize)]
struct AssetObject {
    hash: String,
    size: u64,
}
