//! Enigma launcher core.
//!
//! Pure Rust, no Android or JVM dependency. It resolves Minecraft versions,
//! downloads game files, builds the JVM command line and stores user settings.

pub mod auth;
pub mod config;
pub mod download;
pub mod error;
pub mod files;
pub mod launch;
pub mod manifest;
pub mod meta;
pub mod options;

pub use error::{Error, Result};

/// Platform values the launcher pretends to be. Minecraft libraries are
/// resolved against `linux` + `arm64` because we provide the native parts.
pub const OS_NAME: &str = "linux";
pub const OS_ARCH: &str = "arm64";
pub const LAUNCHER_NAME: &str = "Enigma";
pub const LAUNCHER_VERSION: &str = env!("CARGO_PKG_VERSION");
