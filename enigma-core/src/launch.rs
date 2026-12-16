//! Builds the JVM command line for a resolved version.

use crate::config::GameConfig;
use crate::download::Job;
use crate::error::{Error, Result};
use crate::files::GameDirs;
use crate::manifest::{
    maven_path, ArgValue, Argument, VersionDetails,
};
use std::path::{Path, PathBuf};

pub struct LaunchPlan {
    pub main_class: String,
    pub jvm_args: Vec<String>,
    pub game_args: Vec<String>,
    pub classpath: Vec<PathBuf>,
    pub natives_dir: PathBuf,
    pub asset_jobs: Vec<Job>,
    pub library_jobs: Vec<Job>,
}

impl LaunchPlan {
    /// Full argv for the JVM, classpath first.
    pub fn argv(&self) -> Vec<String> {
        let mut argv = self.jvm_args.clone();
        argv.push("-cp".to_string());
        let cp = self
            .classpath
            .iter()
            .map(|p| p.display().to_string())
            .collect::<Vec<_>>()
            .join(":");
        argv.push(cp);
        argv.push(self.main_class.clone());
        argv.extend(self.game_args.clone());
        argv
    }
}

pub struct BuildInput<'a> {
    pub version: &'a VersionDetails,
    pub dirs: &'a GameDirs,
    pub config: &'a GameConfig,
    pub username: &'a str,
    pub uuid: &'a str,
    pub access_token: &'a str,
    pub jre_home: &'a Path,
    pub natives_dir: &'a Path,
    /// Extra directory that holds our own native libraries (libenigma.so), added
    /// to java.library.path so LWJGL can load the GLFW shim by name.
    pub app_lib_dir: Option<PathBuf>,
    /// Absolute path of our GLFW/GL/OpenAL shim library, if it may be loaded by name.
    pub shim_lib_name: &'a str,
    /// Desktop-GL translation layer, e.g. `libgl4es.so`. Empty means GLES passthrough.
    pub gl_lib_name: &'a str,
}

pub fn build(input: BuildInput<'_>) -> Result<LaunchPlan> {
    let version = input.version;
    let dirs = input.dirs;

    let mut classpath: Vec<PathBuf> = Vec::new();
    let mut library_jobs: Vec<Job> = Vec::new();

    let client = version
        .downloads
        .client
        .clone()
        .ok_or_else(|| Error::Missing("client jar".into()))?;
    let jar_id = version
        .client_jar_id
        .clone()
        .unwrap_or_else(|| version.id.clone());
    let client_jar = dirs.client_jar(&jar_id);
    library_jobs.push(Job {
        url: client.url.clone(),
        path: client_jar.clone(),
        sha1: Some(client.sha1.clone()),
        size: client.size,
        label: "Minecraft client".into(),
    });

    for lib in &version.libraries {
        if !version.library_allowed(lib) {
            continue;
        }
        // Native parts are supplied by Enigma itself; never download Mojang's.
        // Modern version JSONs (26.x) list natives as separate coordinates such
        // as `org.lwjgl:lwjgl:3.4.1:natives-linux`, without a `natives` field,
        // so check the classifier and the artifact path as well.
        if lib.natives.is_some() {
            continue;
        }
        if !library_is_needed(&lib.name) {
            continue;
        }
        if lib.name.split(':').nth(3).map_or(false, |c| c.starts_with("natives")) {
            continue;
        }
        if lib
            .downloads
            .artifact
            .as_ref()
            .map_or(false, |a| a.path.contains("-natives-"))
        {
            continue;
        }
        let artifact = match lib.downloads.artifact.clone() {
            Some(a) if !a.url.is_empty() => a,
            _ => {
                let Some(base) = lib.url.clone() else { continue };
                let Some(path) = maven_path(&lib.name) else { continue };
                crate::manifest::Artifact {
                    url: format!("{}/{}", base.trim_end_matches('/'), path),
                    path: path.clone(),
                    ..Default::default()
                }
            }
        };
        if artifact.path.is_empty() {
            continue;
        }
        classpath.push(dirs.libraries().join(&artifact.path));
        if !artifact.url.is_empty() {
            library_jobs.push(Job {
                url: artifact.url.clone(),
                path: dirs.libraries().join(&artifact.path),
                sha1: if artifact.sha1.is_empty() {
                    None
                } else {
                    Some(artifact.sha1.clone())
                },
                size: artifact.size,
                label: maven_key_short(&lib.name),
            });
        }
    }
    classpath.push(client_jar);

    let mut asset_jobs = Vec::new();
    if let Some(index) = &version.asset_index {
        if !index.url.is_empty() {
            asset_jobs.push(Job {
                url: index.url.clone(),
                path: dirs.indexes().join(format!("{}.json", index.id)),
                sha1: if index.sha1.is_empty() {
                    None
                } else {
                    Some(index.sha1.clone())
                },
                size: index.size,
                label: format!("assets {}", index.id),
            });
        }
    }

    let mut vars: Vec<(String, String)> = vec![
        ("auth_player_name".into(), input.username.to_string()),
        ("version_name".into(), version.id.clone()),
        ("game_directory".into(), input.config.game_dir.display().to_string()),
        ("assets_root".into(), dirs.assets().display().to_string()),
        ("game_assets".into(), dirs.assets().display().to_string()),
        (
            "assets_index_name".into(),
            if version.assets.is_empty() {
                version.id.clone()
            } else {
                version.assets.clone()
            },
        ),
        ("auth_uuid".into(), input.uuid.to_string()),
        ("auth_access_token".into(), input.access_token.to_string()),
        ("auth_session".into(), input.access_token.to_string()),
        ("clientid".into(), String::new()),
        ("auth_xuid".into(), String::new()),
        ("user_type".into(), "msa".into()),
        ("user_properties".into(), "{}".into()),
        ("version_type".into(), version.kind.clone()),
        ("natives_directory".into(), input.natives_dir.display().to_string()),
        (
            "launcher_name".into(),
            crate::LAUNCHER_NAME.to_string(),
        ),
        (
            "launcher_version".into(),
            crate::LAUNCHER_VERSION.to_string(),
        ),
        (
            "classpath_separator".into(),
            ":".to_string(),
        ),
        (
            "library_directory".into(),
            dirs.libraries().display().to_string(),
        ),
        ("resolution_width".into(), input.config.width.to_string()),
        ("resolution_height".into(), input.config.height.to_string()),
    ];
    let classpath_string = classpath
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(":");
    vars.push(("classpath".into(), classpath_string));

    let mut jvm_args: Vec<String> = Vec::new();
    if let Some(args) = &version.arguments {
        push_arguments(&mut jvm_args, &args.jvm, &vars);
    }

    // Enigma runtime switches. These replace the desktop LWJGL natives.
    let jre = input.jre_home.display().to_string();
    let heap = input.config.ram_mb.clamp(256, 8192);
    // The G1 region size must fit the heap: a phone with 1 GB of heap gets a
    // quarter of the regions it needs with 16 MB regions, and pays for it
    // with longer collections and visible frame drops.
    let region = if heap <= 1024 {
        4
    } else if heap <= 2560 {
        8
    } else {
        16
    };
    jvm_args.extend([
        format!("-Xmx{heap}M"),
        format!("-Xms{}M", (heap * 2 / 3).max(256)),
        "-XX:+UseG1GC".into(),
        "-XX:+ParallelRefProcEnabled".into(),
        // Short pauses beat throughput on a phone: a 50 ms pause is a dropped
        // frame, a 40 ms target keeps the frame budget.
        "-XX:MaxGCPauseMillis=40".into(),
        "-XX:+UnlockExperimentalVMOptions".into(),
        "-XX:G1NewSizePercent=30".into(),
        "-XX:G1MaxNewSizePercent=50".into(),
        format!("-XX:G1HeapRegionSize={region}M"),
        "-XX:G1ReservePercent=15".into(),
        "-XX:G1MixedGCCountTarget=4".into(),
        "-XX:G1HeapWastePercent=5".into(),
        "-XX:InitiatingHeapOccupancyPercent=25".into(),
        // No hsperfdata files: less I/O on the first frames after launch.
        "-XX:-UsePerfData".into(),
        format!("-Djava.home={jre}"),
        "-Djava.awt.headless=false".into(),
        "-Duser.language=en".into(),
        "-Duser.home=.".into(),
        "-Dfile.encoding=UTF-8".into(),
        // JNA must believe it runs on Android, otherwise it extracts a glibc
        // native that cannot load on bionic. With this property JNA uses the
        // bundled libjnidispatch.so (bionic) instead.
        "-Djava.vm.name=dalvik".to_string(),
        "-Dorg.lwjgl.glfw.libname=".to_string() + input.shim_lib_name,
        {
            let mut value = format!("{}:{}", input.jre_home.join("lib").display(), input.jre_home.join("lib/server").display());
            value.push(':');
            value.push_str(&input.natives_dir.display().to_string());
            // JNA's bionic libjnidispatch.so lives in natives/jna (and natives root).
            value.push(':');
            value.push_str(&input.natives_dir.join("jna").display().to_string());
            if let Some(dir) = &input.app_lib_dir {
                value.push(':');
                value.push_str(&dir.display().to_string());
            }
            format!("-Djava.library.path={value}")
        },
        {
            let mut value = format!("{}:{}", input.jre_home.join("lib").display(), input.jre_home.join("lib/server").display());
            value.push(':');
            value.push_str(&input.natives_dir.display().to_string());
            value.push(':');
            value.push_str(&input.natives_dir.join("jna").display().to_string());
            if let Some(dir) = &input.app_lib_dir {
                value.push(':');
                value.push_str(&dir.display().to_string());
            }
            format!("-Dorg.lwjgl.librarypath={value}")
        },
        format!("-Dsun.boot.library.path={}:{}", input.jre_home.join("lib").display(), input.jre_home.join("lib/server").display()),
        // JNA: keep its extracted native in our folder and point it at the
        // bionic libjnidispatch.so we ship, so it does not extract the glibc
        // one from the jar (which cannot load on Android). nounpack prevents
        // JNA from falling back to its bundled (glibc) native.
        "-Djna.nounpack=true".to_string(),
        // JNA looks for libjnidispatch.so here first; point it at the copy we
        // place in natives/jna so it never falls back to an incompatible build.
        format!("-Djna.boot.library.path={}", input.natives_dir.join("jna").display()),
        format!("-Djna.library.path={}", input.natives_dir.join("jna").display()),
        format!("-Djna.tmpdir={}", input.natives_dir.join("jna").display()),
        // LWJGL / Netty: extract to our folders instead of a random tmpdir.
        format!("-Dorg.lwjgl.system.SharedLibraryExtractPath={}", input.natives_dir.join("lwjgl").display()),
        format!("-Dio.netty.native.workdir={}", input.natives_dir.join("netty").display()),
    ]);
    if !input.gl_lib_name.is_empty() {
        jvm_args.push(format!("-Dorg.lwjgl.opengl.libname={}", input.gl_lib_name));
    }
    if input.config.optimize {
        // Lower GC work and less memory churn on phones.
        jvm_args.extend([
            "-XX:+UseCompressedOops".to_string(),
            "-XX:+DisableExplicitGC".to_string(),
            "-XX:MaxTenuringThreshold=1".to_string(),
            "-XX:+PerfDisableSharedMem".to_string(),
            // Heap objects of modded packs repeat the same strings; sharing
            // them saves a few hundred MB on low-memory phones.
            "-XX:+UseStringDeduplication".to_string(),
            "-Dfml.ignoreInvalidMinecraftCertificates=true".to_string(),
            "-Dfml.ignorePatchDiscrepancies=true".to_string(),
        ]);
    }
    if heap <= 1024 {
        // Very small phones: a smaller young generation keeps the pause short
        // and stops the JVM from touching memory the system needs for the GPU.
        jvm_args.extend([
            "-XX:SurvivorRatio=6".to_string(),
            "-Xss512k".to_string(),
        ]);
    }
    if input.config.debug {
        jvm_args.push("-Dorg.lwjgl.util.Debug=true".into());
        jvm_args.push("-Dorg.lwjgl.util.DebugLoader=true".into());
    }

    let mut game_args: Vec<String> = Vec::new();
    match &version.arguments {
        Some(args) => push_arguments(&mut game_args, &args.game, &vars),
        None => {
            let legacy = version.minecraft_arguments.clone().unwrap_or_default();
            for token in legacy.split_whitespace() {
                game_args.push(token.to_string());
            }
            substitute_all(&mut game_args, &vars);
        }
    }
    // The requested window size. Our GLFW shim reports the surface size, but
    // old versions read these values before they call glfwCreateWindow.
    if input.config.width > 0 && !game_args.iter().any(|a| a == "--width") {
        game_args.extend([
            "--width".into(),
            input.config.width.to_string(),
            "--height".into(),
            input.config.height.to_string(),
        ]);
    }
    if !game_args.iter().any(|a| a == "--username") {
        game_args.extend([
            "--username".into(),
            input.username.to_string(),
            "--uuid".into(),
            input.uuid.to_string(),
            "--accessToken".into(),
            input.access_token.to_string(),
            "--userType".into(),
            "msa".into(),
            "--version".into(),
            version.id.clone(),
            "--gameDir".into(),
            input.config.game_dir.display().to_string(),
            "--assetsDir".into(),
            dirs.assets().display().to_string(),
            "--assetIndex".into(),
            if version.assets.is_empty() {
                version.id.clone()
            } else {
                version.assets.clone()
            },
        ]);
    }

    Ok(LaunchPlan {
        main_class: version.main_class.clone(),
        jvm_args,
        game_args,
        classpath,
        natives_dir: input.natives_dir.to_path_buf(),
        asset_jobs,
        library_jobs,
    })
}

fn push_arguments(out: &mut Vec<String>, args: &[Argument], vars: &[(String, String)]) {
    for arg in args {
        match arg {
            Argument::Plain(value) => out.push(substitute(value, vars)),
            Argument::Ruled { rules, value } => {
                if !crate::manifest::rules_allow(rules, true) {
                    continue;
                }
                match value {
                    ArgValue::One(v) => out.push(substitute(v, vars)),
                    ArgValue::Many(list) => {
                        for v in list {
                            out.push(substitute(v, vars));
                        }
                    }
                }
            }
        }
    }
}

fn substitute(value: &str, vars: &[(String, String)]) -> String {
    let mut out = value.to_string();
    for (key, replacement) in vars {
        out = out.replace(&format!("${{{key}}}"), replacement);
    }
    out
}

fn substitute_all(values: &mut [String], vars: &[(String, String)]) {
    for value in values.iter_mut() {
        *value = substitute(value, vars);
    }
}

fn maven_key_short(name: &str) -> String {
    name.split(':').nth(1).unwrap_or("library").to_string()
}

/// Libraries that only feed the optional system report or drag in a native
/// dispatch library that does not match the Android build. They are safe to
/// drop: Minecraft keeps working without them.
pub fn library_is_needed(name: &str) -> bool {
    !name.starts_with("net.java.dev.jna:")
        && !name.starts_with("com.github.oshi:")
}

#[cfg(test)]
mod tests {
    use super::library_is_needed;

    #[test]
    fn drops_jna_and_oshi() {
        assert!(!library_is_needed("net.java.dev.jna:jna:5.17.0"));
        assert!(!library_is_needed("net.java.dev.jna:jna-platform:5.17.0"));
        assert!(!library_is_needed("com.github.oshi:oshi-core:6.9.0"));
    }

    #[test]
    fn keeps_game_libraries() {
        assert!(library_is_needed("org.lwjgl:lwjgl:3.4.1"));
        assert!(library_is_needed("net.minecraft:client:1.0"));
    }
}
