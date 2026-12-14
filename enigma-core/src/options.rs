//! Forces `options.txt` values before launch.
//!
//! Minecraft writes its settings into `<game dir>/options.txt` as `key:value`
//! lines and rewrites the file on exit. Writing the file before every launch
//! keeps the launcher's values, even after the player changes them in game.

use crate::config::GameConfig;
use crate::error::Result;
use crate::files::write_atomic;
use std::path::Path;

/// Sets one `key:value` line, keeps every other line and its order.
fn set(lines: &mut Vec<String>, key: &str, value: String) {
    let prefix = format!("{key}:");
    for line in lines.iter_mut() {
        if line.starts_with(&prefix) {
            *line = format!("{prefix}{value}");
            return;
        }
    }
    lines.push(format!("{prefix}{value}"));
}

/// Writes the forced settings. Returns the names of the keys it changed.
pub fn apply(game_dir: &Path, config: &GameConfig) -> Result<Vec<String>> {
    if !config.force_options {
        return Ok(Vec::new());
    }
    let path = game_dir.join("options.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<String> = text.lines().map(|l| l.to_string()).collect();
    let mut changed: Vec<&'static str> = Vec::new();

    if config.render_distance > 0 {
        set(&mut lines, "renderDistance", config.render_distance.to_string());
        changed.push("renderDistance");
    }
    if config.simulation_distance > 0 {
        set(
            &mut lines,
            "simulationDistance",
            config.simulation_distance.to_string(),
        );
        changed.push("simulationDistance");
    }
    if config.max_fps > 0 {
        set(&mut lines, "maxFps", config.max_fps.to_string());
        changed.push("maxFps");
    }
    if let Some(graphics) = config.graphics {
        set(&mut lines, "graphicsMode", graphics.to_string());
        changed.push("graphicsMode");
    }
    if config.optimize {
        // Cheap wins on mobile GPUs: no ambient occlusion, no clouds, no
        // entity shadows, few particles, no biome blending, small mipmaps,
        // no screen wobble and no vertical sync (the frame pacer handles it).
        if config.graphics.is_none() {
            set(&mut lines, "graphicsMode", "0".into());
        }
        set(&mut lines, "ao", "false".into());
        set(&mut lines, "smoothLighting", "false".into());
        set(&mut lines, "renderClouds", "false".into());
        set(&mut lines, "entityShadows", "false".into());
        set(&mut lines, "particles", "2".into());
        set(&mut lines, "biomeBlendRadius", "0".into());
        set(&mut lines, "mipmapLevels", "0".into());
        set(&mut lines, "entityDistanceScaling", "0.5".into());
        set(&mut lines, "screenEffectScale", "0.0".into());
        set(&mut lines, "fovEffectScale", "0.0".into());
        set(&mut lines, "enableVsync", "false".into());
        set(&mut lines, "skipMultiplayerWarning", "true".into());
        set(&mut lines, "darkMojangStudiosBackground", "true".into());
        // A capped frame rate is the only way to hold a steady 60 FPS: an
        // uncapped game spends the GPU time it does not have on tearing and
        // heat instead of smooth frames.
        if config.max_fps == 0 {
            set(&mut lines, "maxFps", "60".into());
            changed.push("maxFps");
        }
        changed.push("optimize");
    }

    let body = format!("{}\n", lines.join("\n"));
    write_atomic(&path, body.as_bytes())?;
    Ok(changed.into_iter().map(str::to_string).collect())
}
