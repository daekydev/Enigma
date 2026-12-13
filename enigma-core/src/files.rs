use crate::error::{IoContext, Result};
use std::path::{Path, PathBuf};

/// Directory layout used on the device.
#[derive(Debug, Clone)]
pub struct GameDirs {
    pub root: PathBuf,
}

impl GameDirs {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn version(&self, id: &str) -> PathBuf {
        self.versions().join(id)
    }
    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version(id).join(format!("{id}.json"))
    }
    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version(id).join(format!("{id}.jar"))
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn natives(&self, id: &str) -> PathBuf {
        self.version(id).join("natives")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn indexes(&self) -> PathBuf {
        self.assets().join("indexes")
    }
    pub fn objects(&self) -> PathBuf {
        self.assets().join("objects")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn create(&self) -> Result<()> {
        for dir in [
            self.root.clone(),
            self.versions(),
            self.libraries(),
            self.assets(),
            self.indexes(),
            self.objects(),
            self.logs(),
        ] {
            std::fs::create_dir_all(&dir).ctx(dir)?;
        }
        Ok(())
    }
}

pub fn write_atomic(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).ctx(parent)?;
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, data).ctx(&tmp)?;
    std::fs::rename(&tmp, path).ctx(path)?;
    Ok(())
}
