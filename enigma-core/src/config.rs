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
    /// Loader build the player picked, e.g. Fabric loader `0.16.9` or Quilt
    /// `0.27.0`. None means "the newest one the meta server offers".
    pub loader_version: Option<String>,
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
    /// Render resolution as a fraction of the surface (0.3 - 1.0).
    /// 1.0 renders at full resolution, 0.5 at half, which lifts FPS a lot.
    pub render_scale: f32,
    /// Write `options.txt` before launch, so the game starts with these values.
    pub force_options: bool,
    /// Chunk view distance. 0 keeps the value the player set in game.
    pub render_distance: u32,
    /// Chunk simulation distance. 0 keeps the in-game value.
    pub simulation_distance: u32,
    /// FPS limit. 0 keeps the in-game value, 260 means unlimited.
    pub max_fps: u32,
    /// Graphics preset: 0 fast, 1 fancy, 2 fabulous. None keeps the in-game value.
    pub graphics: Option<u32>,
    /// Adds extra JVM flags that help low-memory ARM devices.
    pub optimize: bool,
}

impl Default for GameConfig {
    fn default() -> Self {
        Self {
            username: "Player".to_string(),
            version: "1.21.4".to_string(),
            loader: "vanilla".to_string(),
            loader_version: None,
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
            render_scale: 1.0,
            force_options: false,
            render_distance: 0,
            simulation_distance: 0,
            max_fps: 0,
            graphics: None,
            optimize: false,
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
