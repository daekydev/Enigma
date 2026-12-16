//! JNI entry points used by the Kotlin app (`dev.enigma.launcher.Native`).

use crate::glfw;
use crate::jvm::{self, JvmSpec};
use crate::touch;
use crate::{app, init_logging, set_app, set_running, set_status, status, AppState};
use enigma_core::config::GameConfig;
use enigma_core::download::{HttpClient, Progress};
use enigma_core::files::GameDirs;
use enigma_core::manifest::VersionDetails;
use enigma_core::meta::{Installer, Loader};
use jni::objects::{JFloatArray, JIntArray, JClass, JObject, JString};
use jni::sys::{jboolean, jint, jstring, JNI_FALSE, JNI_TRUE};
use jni::JNIEnv;
use std::ffi::{c_void, CStr};
use std::path::{Path, PathBuf};

// ------------------------------------------------------------- raw helpers

unsafe fn read_string(env: &JNIEnv, value: &JString) -> Option<String> {
    let raw = env.get_raw();
    let chars = ((**raw).GetStringUTFChars.unwrap())(raw, value.as_raw(), std::ptr::null_mut());
    if chars.is_null() {
        return None;
    }
    let text = CStr::from_ptr(chars).to_string_lossy().into_owned();
    ((**raw).ReleaseStringUTFChars.unwrap())(raw, value.as_raw(), chars);
    Some(text)
}

unsafe fn read_ints(env: &JNIEnv, array: &JIntArray) -> Vec<i32> {
    let raw = env.get_raw();
    let len = ((**raw).GetArrayLength.unwrap())(raw, array.as_raw());
    let mut buf = vec![0i32; len.max(0) as usize];
    if len > 0 {
        ((**raw).GetIntArrayRegion.unwrap())(raw, array.as_raw(), 0, len, buf.as_mut_ptr());
    }
    buf
}

unsafe fn read_floats(env: &JNIEnv, array: &JFloatArray) -> Vec<f32> {
    let raw = env.get_raw();
    let len = ((**raw).GetArrayLength.unwrap())(raw, array.as_raw());
    let mut buf = vec![0f32; len.max(0) as usize];
    if len > 0 {
        ((**raw).GetFloatArrayRegion.unwrap())(raw, array.as_raw(), 0, len, buf.as_mut_ptr());
    }
    buf
}

fn to_jstring(env: &mut JNIEnv, text: &str) -> jstring {
    match env.new_string(text) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

// ------------------------------------------------------------------- bridge

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeInit(
    env: JNIEnv,
    _class: JClass,
    files_dir: JString,
    native_lib_dir: JString,
) {
    init_logging();
    let files = unsafe { read_string(&env, &files_dir) }.unwrap_or_default();
    let libs = unsafe { read_string(&env, &native_lib_dir) }.unwrap_or_default();
    set_app(AppState {
        files_dir: PathBuf::from(files),
        native_lib_dir: PathBuf::from(libs),
    });
    log::info!("nativeInit done");
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeSetRenderer(
    env: JNIEnv,
    _class: JClass,
    renderer: JString,
) {
    let name = unsafe { read_string(&env, &renderer) }.unwrap_or_else(|| "gles".to_string());
    crate::egl::set_renderer(&name);
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeSetSurface(
    env: JNIEnv,
    _class: JClass,
    surface: JObject,
) -> jboolean {
    let raw_env = env.get_raw() as *mut c_void;
    let raw_surface = surface.as_raw() as *mut c_void;
    let ok = unsafe { crate::egl::create(raw_env, raw_surface) };
    if ok {
        let (w, h) = crate::egl::size();
        glfw::notify_surface_changed(w, h);
        touch::invalidate_layout();
        JNI_TRUE
    } else {
        JNI_FALSE
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeClearSurface(
    _env: JNIEnv,
    _class: JClass,
) {
    unsafe { crate::egl::destroy() };
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeSurfaceResized(
    _env: JNIEnv,
    _class: JClass,
    width: jint,
    height: jint,
) {
    glfw::notify_surface_changed(width, height);
    touch::invalidate_layout();
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeTouch(
    env: JNIEnv,
    _class: JClass,
    action: jint,
    ids: JIntArray,
    xs: JFloatArray,
    ys: JFloatArray,
) {
    let ids = unsafe { read_ints(&env, &ids) };
    let xs = unsafe { read_floats(&env, &xs) };
    let ys = unsafe { read_floats(&env, &ys) };
    if crate::game::is_running() {
        let (w, h) = crate::egl::size();
        crate::game::on_touch(action, &ids, &xs, &ys, w, h);
    } else {
        let (w, h) = glfw::window_size();
        touch::on_touch(action, &ids, &xs, &ys, w, h);
    }
}

/// Starts the native Rust game mode (no JVM, no game files needed).
#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeStartNativeGame(
    env: JNIEnv,
    _class: JClass,
    config_json: JString,
) -> jboolean {
    init_logging();
    let text = unsafe { read_string(&env, &config_json) }.unwrap_or_default();
    let parsed = serde_json::from_str::<serde_json::Value>(&text).ok();
    let render_distance = parsed
        .as_ref()
        .and_then(|v| v.get("render_distance").and_then(|r| r.as_i64()))
        .unwrap_or(4) as i32;
    let world_path = parsed.as_ref().and_then(|v| {
        if let Some(path) = v.get("world_path").and_then(|p| p.as_str()) {
            return Some(path.to_string());
        }
        let game_dir = v.get("game_dir").and_then(|p| p.as_str())?;
        let saves = std::path::Path::new(game_dir).join("saves");
        let entries = std::fs::read_dir(saves).ok()?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() && path.join("level.dat").is_file() {
                return Some(path.to_string_lossy().into_owned());
            }
        }
        None
    });
    // The native game uses system OpenGL ES directly; no Mesa/Zink or JVM.
    crate::egl::set_renderer("gles");
    crate::game::start(render_distance, world_path);
    JNI_TRUE
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeKey(
    _env: JNIEnv,
    _class: JClass,
    key: jint,
    down: jboolean,
) {
    glfw::push_event(glfw::Event::Key(
        key,
        0,
        if down != JNI_FALSE { glfw::GLFW_PRESS } else { glfw::GLFW_RELEASE },
        0,
    ));
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeText(
    _env: JNIEnv,
    _class: JClass,
    code_point: jint,
) {
    glfw::push_event(glfw::Event::Char(code_point as u32));
    glfw::push_event(glfw::Event::Key(code_point as i32, 0, glfw::GLFW_PRESS, 0));
    glfw::push_event(glfw::Event::Key(code_point as i32, 0, glfw::GLFW_RELEASE, 0));
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeScroll(
    _env: JNIEnv,
    _class: JClass,
    dx: f32,
    dy: f32,
) {
    glfw::push_event(glfw::Event::Scroll(dx as f64, dy as f64));
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeSetControls(
    _env: JNIEnv,
    _class: JClass,
    scale: f32,
    opacity: f32,
) {
    touch::configure(scale, opacity);
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeSetControlsVisible(
    _env: JNIEnv,
    _class: JClass,
    visible: jboolean,
) {
    touch::set_enabled(visible != JNI_FALSE);
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeStopGame(
    _env: JNIEnv,
    _class: JClass,
) {
    if crate::game::is_running() {
        crate::game::stop();
    } else {
        glfw::shutdown();
    }
}

#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeStatus(
    env: JNIEnv,
    _class: JClass,
) -> jstring {
    let mut env = env;
    let s = status().lock().unwrap().clone();
    let json = format!(
        "{{\"running\":{},\"message\":{},\"progress\":{:.3}}}",
        s.running,
        serde_json::to_string(&s.message).unwrap_or_else(|_| "\"\"".into()),
        s.progress
    );
    to_jstring(&mut env, &json)
}

/// Starts the whole pipeline on a background thread. The thread stays alive
/// because the JVM lives on it.
#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeStartGame(
    env: JNIEnv,
    _class: JClass,
    config_json: JString,
    jre_home: JString,
) -> jboolean {
    init_logging();
    let Some(state) = app() else {
        set_status("Uygulama başlatılmadı", 0.0);
        return JNI_FALSE;
    };
    let config_text = unsafe { read_string(&env, &config_json) }.unwrap_or_default();
    let jre = PathBuf::from(unsafe { read_string(&env, &jre_home) }.unwrap_or_default());
    if jvm::jvm_exists() {
        set_status("Oyun zaten çalışıyor", 1.0);
        return JNI_FALSE;
    }
    if status().lock().unwrap().running {
        return JNI_FALSE;
    }
    set_running(true);
    let files = state.files_dir.clone();
    let natives = files.join("natives");
    let native_libs = state.native_lib_dir.clone();

    std::thread::Builder::new()
        .name("enigma-game".into())
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            let result = run_game(&config_text, &files, &natives, &jre, &native_libs);
            match result {
                Ok(()) => set_status("Oyun kapandı", 1.0),
                Err(e) => {
                    log::error!("launch failed: {e}");
                    set_status(format!("Hata: {e}"), 0.0);
                }
            }
            set_running(false);
        })
        .ok();
    JNI_TRUE
}

/// Downloads the version, the loader and every file the game needs, without
/// starting the game. The launcher calls this from its download button, so the
/// player can let the files arrive in the background.
#[no_mangle]
pub extern "system" fn Java_dev_enigma_launcher_Native_nativeInstallGame(
    env: JNIEnv,
    _class: JClass,
    config_json: JString,
) -> jboolean {
    init_logging();
    let Some(state) = app() else {
        set_status("Uygulama başlatılmadı", 0.0);
        return JNI_FALSE;
    };
    let config_text = unsafe { read_string(&env, &config_json) }.unwrap_or_default();
    if status().lock().unwrap().running {
        set_status("Zaten bir işlem sürüyor", 0.0);
        return JNI_FALSE;
    }
    set_running(true);
    let files = state.files_dir.clone();
    let natives = files.join("natives");

    std::thread::Builder::new()
        .name("enigma-install".into())
        .stack_size(4 * 1024 * 1024)
        .spawn(move || {
            let result = install_game(&config_text, &files, &natives);
            match result {
                Ok(()) => set_status("Sürüm indirildi", 1.0),
                Err(e) => {
                    log::error!("install failed: {e}");
                    set_status(format!("Hata: {e}"), 0.0);
                }
            }
            set_running(false);
        })
        .ok();
    JNI_TRUE
}

// --------------------------------------------------------------- pipeline

/// Everything a launch needs once the files are on disk.
struct Prepared {
    details: VersionDetails,
    dirs: GameDirs,
    natives: PathBuf,
    jre_home: Option<PathBuf>,
}

fn install_game(
    config_text: &str,
    files: &Path,
    natives: &Path,
) -> Result<(), String> {
    let config: GameConfig =
        serde_json::from_str(config_text).map_err(|e| format!("ayar dosyasi okunamadi: {e}"))?;
    set_status("Hazırlanıyor", 0.02);
    prepare(&config, files, natives, None).map(|_| ())
}

fn prepare(
    config: &GameConfig,
    files: &Path,
    natives: &Path,
    jre: Option<&Path>,
) -> Result<Prepared, String> {
    let dirs = GameDirs::new(config.game_dir.clone());
    dirs.create().map_err(|e| e.to_string())?;
    glfw::set_render_scale(config.render_scale);
    glfw::set_target_fps(config.max_fps);
    match enigma_core::options::apply(&config.game_dir, config) {
        Ok(keys) if !keys.is_empty() => log::info!("forced options: {}", keys.join(", ")),
        Ok(_) => {}
        Err(e) => log::warn!("options.txt yazilamadi: {e}"),
    }
    std::fs::create_dir_all(natives).map_err(|e| e.to_string())?;
    jvm::redirect_stdout(&dirs.logs().join("stdout.log"));

    let jre_home = match jre {
        Some(directory) => match jvm::locate_jre(directory) {
            Some(found) => Some(found),
            None => jvm::locate_jre(files),
        },
        None => None,
    };

    let http = HttpClient::new();
    let installer = Installer {
        http: &http,
        dirs: &dirs,
        threads: 4,
    };

    let loader = Loader::parse(&config.loader);
    let version_id = if loader == Loader::Vanilla {
        if !dirs.version_json(&config.version).is_file() {
            set_status("Sürüm listesi alınıyor", 0.05);
            installer
                .write_vanilla_profile(&config.version)
                .map_err(|e| e.to_string())?;
        }
        config.version.clone()
    } else {
        set_status("Mod yükleyici kuruluyor", 0.05);
        installer
            .write_loader_profile(
                &config.version,
                loader,
                config.loader_version.as_deref(),
                &|p: &Progress| {
                    set_status(format!("Mod yükleyici: {}", p.current), 0.08);
                },
            )
            .map_err(|e| e.to_string())?
    };

    let details = installer.load_version(&version_id).map_err(|e| e.to_string())?;
    set_status("Dosyalar indiriliyor", 0.1);
    installer
        .install(&details, &|p: &Progress| {
            let ratio = if p.total > 0 {
                p.done as f32 / p.total as f32
            } else {
                0.0
            };
            set_status(format!("İndiriliyor: {}", p.current), 0.1 + ratio * 0.8);
        })
        .map_err(|e| e.to_string())?;

    Ok(Prepared {
        details,
        dirs,
        natives: natives.to_path_buf(),
        jre_home,
    })
}

fn run_game(
    config_text: &str,
    files: &PathBuf,
    natives: &PathBuf,
    jre: &PathBuf,
    native_libs: &PathBuf,
) -> Result<(), String> {
    let config: GameConfig =
        serde_json::from_str(config_text).map_err(|e| format!("ayar dosyasi okunamadi: {e}"))?;
    set_status("Hazırlanıyor", 0.02);
    let prepared = prepare(&config, files, natives, Some(jre))?;
    let jre_home = prepared.jre_home.ok_or_else(|| {
        "Java çalışma zamanı bulunamadı. Launcher'da 'Java indir' ile bir sürüm kur.".to_string()
    })?;
    if let (Some(required), Some(installed)) = (
        prepared.details.java_version.as_ref().map(|j| j.major_version),
        jvm::jre_major_version(&jre_home),
    ) {
        if required > 0 && installed < required {
            return Err(format!(
                "Java sürümü uyumsuz: bu oyun Java {} istiyor, kurulu Java {}. 'Java çalışma zamanı' düğmesinden doğru sürümü kurun.",
                required, installed
            ));
        }
    }

    set_status("Oyun başlatılıyor", 0.95);
    // Make relative paths (such as Minecraft's `logs/latest.log`) resolve to the
    // game directory instead of the process root.
    let _ = std::env::set_current_dir(&prepared.dirs.root);
    // Best-effort: expose the system Vulkan loader under the name Minecraft asks for.
    let natives_dir = prepared.natives.clone();
    let _ = std::fs::create_dir_all(&natives_dir);
    let _ = std::fs::create_dir_all(natives_dir.join("jna"));
    let _ = std::fs::create_dir_all(natives_dir.join("lwjgl"));
    let _ = std::fs::create_dir_all(natives_dir.join("netty"));
    let _ = std::fs::create_dir_all(natives_dir.join("java"));
    // JNA: ensure the bionic libjnidispatch.so (shipped in the APK's native lib
    // dir, and possibly already copied into files/natives) is available under
    // natives/jna, so JNA loads the bionic build instead of extracting the
    // glibc one from its jar.
    for src_dir in [native_libs.as_path(), natives.as_path()] {
        if let Ok(entries) = std::fs::read_dir(src_dir) {
            for entry in entries.flatten() {
                if entry.file_name() == "libjnidispatch.so" {
                    let _ = std::fs::copy(entry.path(), natives_dir.join("jna").join("libjnidispatch.so"));
                }
            }
        }
    }
    let vk_dst = natives_dir.join("libvulkan.so.1");
    // Always (re)create the destination if it is missing or looks invalid
    // (zero size), so a stale/broken copy from an older install cannot survive.
    // Always (re)create the loader entry: a stale or broken copy/symlink from an
    // older install must not survive a new launch.
    let needs_copy = true;
    if needs_copy {
        // Remove any stale file/symlink first.
        let _ = std::fs::remove_file(&vk_dst);
        // Collect every plausible copy of the Android Vulkan loader we can find.
        let mut candidates: Vec<PathBuf> = vec![
            PathBuf::from("/system/lib64/libvulkan.so"),
            PathBuf::from("/system/lib64/libvulkan.so.1"),
            PathBuf::from("/system/lib/libvulkan.so"),
            PathBuf::from("/system/lib/libvulkan.so.1"),
            PathBuf::from("/vendor/lib64/libvulkan.so"),
            PathBuf::from("/vendor/lib64/libvulkan.so.1"),
            PathBuf::from("/vendor/lib/libvulkan.so"),
            PathBuf::from("/vendor/lib/libvulkan.so.1"),
            PathBuf::from("/apex/com.android.vndk.current/lib64/libvulkan.so"),
            PathBuf::from("/apex/com.android.vndk.current/lib64/libvulkan.so.1"),
            PathBuf::from("/apex/com.android.vndk.v30/lib64/libvulkan.so"),
        ];
        fn walk(dir: &str, depth: usize, out: &mut Vec<PathBuf>) {
            if depth == 0 {
                return;
            }
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    let name = entry.file_name().to_string_lossy().to_string();
                    if path.is_file() && name.starts_with("libvulkan") {
                        out.push(path.clone());
                    }
                    if path.is_dir() {
                        walk(&path.display().to_string(), depth - 1, out);
                    }
                }
            }
        }
        for root in ["/system", "/vendor", "/odm", "/product", "/apex"] {
            walk(root, 5, &mut candidates);
        }
        // Fallback: ask the dynamic linker where libvulkan lives, if anywhere.
        for name in ["libvulkan.so", "libvulkan.so.1"] {
            let cname = std::ffi::CString::new(name).unwrap();
            let handle = unsafe { libc::dlopen(cname.as_ptr(), libc::RTLD_NOW | libc::RTLD_NOLOAD) };
            let handle = if handle.is_null() {
                unsafe { libc::dlopen(cname.as_ptr(), libc::RTLD_NOW) }
            } else {
                handle
            };
            if !handle.is_null() {
                // Read /proc/self/maps for the loaded path.
                if let Ok(maps) = std::fs::read_to_string("/proc/self/maps") {
                    for line in maps.lines() {
                        if line.contains("libvulkan") {
                            if let Some(path) = line.split_whitespace().nth(5) {
                                candidates.push(PathBuf::from(path));
                            }
                        }
                    }
                }
                unsafe { libc::dlclose(handle) };
            }
        }
        // Prefer a real file (not a broken symlink) and a non-zero size.
        candidates.retain(|p| p.is_file() && std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false));
        // Deduplicate while keeping order.
        let mut seen = std::collections::HashSet::new();
        candidates.retain(|p| seen.insert(p.clone()));
        // Prefer a symlink to the system loader: it keeps the real file's
        // dependencies resolvable and avoids stale/broken copies. Fall back
        // to a copy when symlinking is not allowed.
        let mut copied = false;
        for src in &candidates {
            if std::os::unix::fs::symlink(src, &vk_dst).is_ok() {
                copied = true;
                break;
            }
        }
        if !copied {
            for src in &candidates {
                if std::fs::copy(src, &vk_dst).is_ok() {
                    copied = true;
                    break;
                }
            }
        }
        if !copied {
            log::warn!("Vulkan loader (libvulkan.so.1) bulunamadi/kopyalanamadi; adaylar: {:?}", candidates);
        } else {
            log::info!("Vulkan loader kopyalandi: {}", vk_dst.display());
        }
    }
    // Also provide the unversioned name some code paths look for.
    let vk_dst2 = natives_dir.join("libvulkan.so");
    let _ = std::fs::remove_file(&vk_dst2);
    if vk_dst.exists() {
        if std::os::unix::fs::symlink(&vk_dst, &vk_dst2).is_err() {
            let _ = std::fs::copy(&vk_dst, &vk_dst2);
        }
    }
    let account = enigma_core::auth::Account::offline(&config.username);
    // Pick the GL backend before the JVM starts, so LWJGL loads the library
    // that matches the context we will create.
    crate::egl::set_renderer(&config.renderer);
    if config.renderer == "zink" {
        crate::egl::ensure_backend();
    }
    // Wait for the Android view surface so the context binds to a real window
    // surface instead of the (possibly unavailable) pbuffer fallback.
    let _ = crate::egl::wait_ready(10_000);
    // Do NOT bind the EGL context on this background thread: an EGL context can
    // only be current on one thread at a time, and binding it here would make
    // eglMakeCurrent fail with EGL_BAD_ACCESS when the JVM's main thread tries
    // to bind it (Minecraft's GlDevice then aborts with "No context is current").
    // The JVM main thread binds lazily through glfwCreateWindow /
    // glfwMakeContextCurrent.
    let gl_lib = match config.renderer.as_str() {
        "gl4es" => "libgl4es.so",
        // Zink: LWJGL takes every GL function from Mesa's EGL, which is also
        // the library that created the desktop context.
        "zink" if crate::egl::is_desktop() => "libEGL_mesa.so",
        _ => "libenigma.so",
    };
    log::info!("renderer={} gl_lib={gl_lib}", config.renderer);
    let plan = enigma_core::launch::build(enigma_core::launch::BuildInput {
        version: &prepared.details,
        dirs: &prepared.dirs,
        config: &config,
        username: &config.username,
        uuid: &account.uuid,
        access_token: &account.access_token,
        jre_home: &jre_home,
        natives_dir: &prepared.natives,
        app_lib_dir: Some(native_libs.clone()),
        shim_lib_name: "libenigma.so",
        gl_lib_name: gl_lib,
    })
    .map_err(|e| e.to_string())?;

    set_status("Minecraft açılıyor", 0.98);
    // Make sure Java 25's libc++_shared.so dependency is available to the JRE.
    let cpp_src = native_libs.join("libc++_shared.so");
    let cpp_dst = jre_home.join("lib").join("libc++_shared.so");
    if cpp_src.is_file() {
        let _ = std::fs::copy(&cpp_src, &cpp_dst);
    }
    let spec = JvmSpec {
        jre_home,
        classpath: plan.classpath,
        main_class: plan.main_class,
        jvm_args: plan.jvm_args,
        game_args: plan.game_args,
        app_lib_dir: Some(native_libs.clone()),
    };
    match jvm::launch(&spec) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = std::fs::write(files.join("crash.txt"), &e);
            Err(e)
        }
    }
}
