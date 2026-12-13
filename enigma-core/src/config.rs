//! User settings, stored as JSON next to the game files.

use crate::error::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GameConfig {
    pub username: String,
    pub version: String,
    pub loader: String,
    pub ram_mb: u32,
    pub width: u32,
    pub height: u32,
    /// Target swap interval. 0 = unlimited (no vsync), 1 = vsync.
    pub vsync: u32,
    pub renderer: String,
    pub game_dir: PathBuf,
    pub control_scale: f32,
    pub control_opacity: f32,
    pub sensitivity: f32,
    pub debug: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            username: "Player".to_string(),
            version: "1.21.4".to_string(),
            loader: "vanilla".to_string(),
            ram_mb: 2048,
            width: 1280,
            height: 720,
            vsync: 0,
            renderer: "gles".to_string(),
            game_dir: PathBuf::from("."),
            control_scale: 1.0,
            control_opacity: 0.55,
            sensitivity: 1.0,
            debug: false,
        }
    }
}

impl GameConfig {
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(|e| Error::Json(e.to_string()))?;
        crate::files::write_atomic(path, text.as_bytes())
    }
}
