//! JVM bootstrap: loads a bundled Android OpenJDK and runs Minecraft.

use jni::objects::{JObject, JValue};
use jni::JNIEnv;
use jni_sys::{JavaVMInitArgs, JNI_VERSION_1_8};
use std::ffi::{c_char, c_void, CString};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Set once `JNI_CreateJavaVM` succeeded in this process.
static JVM_STARTED: AtomicBool = AtomicBool::new(false);

pub struct JvmSpec {
    pub jre_home: PathBuf,
    pub classpath: Vec<PathBuf>,
    pub main_class: String,
    pub jvm_args: Vec<String>,
    pub game_args: Vec<String>,
    /// Directory holding our own native libraries (libenigma.so, libc++_shared.so).
    pub app_lib_dir: Option<PathBuf>,
}

fn find_libjvm(jre_home: &Path) -> Option<PathBuf> {
    let candidates = [
        "lib/server/libjvm.so",
        "lib/aarch64/server/libjvm.so",
        "lib/arm/server/libjvm.so",
        "lib/x86_64/server/libjvm.so",
        "lib/client/libjvm.so",
        "jre/lib/server/libjvm.so",
        "jre/lib/aarch64/server/libjvm.so",
    ];
    for candidate in candidates {
        let path = jre_home.join(candidate);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

/// Sends the JVM's stdout/stderr to `logs/latest.log`.
pub fn redirect_stdout(log_path: &Path) {
    use std::os::fd::AsRawFd;
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(log_path)
    else {
        return;
    };
    let fd = file.as_raw_fd();
    unsafe {
        libc::dup2(fd, 1);
        libc::dup2(fd, 2);
    }
    std::mem::forget(file);
}

pub fn launch(spec: &JvmSpec) -> Result<(), String> {
    let libjvm = find_libjvm(&spec.jre_home)
        .ok_or_else(|| format!("libjvm.so bulunamadi: {}", spec.jre_home.display()))?;

    // libc++_shared.so is shipped with the app's own native libraries (from
    // the NDK) and is required by Java 25's JRE. Load it into the global
    // namespace first so the JRE's C++ libraries can resolve it.
    let mut cpp_candidates: Vec<PathBuf> = Vec::new();
    if let Some(dir) = &spec.app_lib_dir {
        cpp_candidates.push(dir.join("libc++_shared.so"));
    }
    cpp_candidates.push(spec.jre_home.join("lib").join("libc++_shared.so"));
    cpp_candidates.push(PathBuf::from("/system/lib64/libc++_shared.so"));
    cpp_candidates.push(PathBuf::from("/system/lib/libc++_shared.so"));
    let mut cpp_loaded = false;
    let mut cpp_error = String::new();
    for candidate in &cpp_candidates {
        if !candidate.is_file() {
            continue;
        }
        if let Ok(cpath) = CString::new(candidate.to_string_lossy().as_bytes()) {
            let handle = unsafe {
                libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL)
            };
            if !handle.is_null() {
                cpp_loaded = true;
                break;
            }
            cpp_error = unsafe {
                let p = libc::dlerror();
                if p.is_null() {
                    "bilinmeyen hata".to_string()
                } else {
                    std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            };
        }
    }

    // Make sure the JVM's own native libraries (libnet, libnio, ...) can be
    // resolved when they are loaded by name.
    let mut ld_path = format!("{}:{}", spec.jre_home.join("lib").display(), spec.jre_home.join("lib/server").display());
    if let Some(dir) = &spec.app_lib_dir {
        ld_path = format!("{}:{}", dir.display(), ld_path);
    }
    if let Ok(existing) = std::env::var("LD_LIBRARY_PATH") {
        if !existing.is_empty() {
            ld_path.push(':');
            ld_path.push_str(&existing);
        }
    }
    unsafe { std::env::set_var("LD_LIBRARY_PATH", &ld_path) };

    // Load libjvm into the global namespace first; libnet.so depends on it.
    if let Ok(cpath) = CString::new(libjvm.to_string_lossy().as_bytes()) {
        let handle = unsafe { libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
        if handle.is_null() {
            let err = unsafe {
                let p = libc::dlerror();
                if p.is_null() {
                    "bilinmeyen hata".to_string()
                } else {
                    std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
                }
            };
            return Err(format!("libjvm.so yuklenemedi: {err}"));
        }
    }
    // Preload the JRE libraries that libnio.so depends on into the global
    // namespace. Setting LD_LIBRARY_PATH at runtime is too late for the
    // Android linker, but an explicit global dlopen makes them resolvable.
    for name in ["libjava.so", "libnet.so", "libverify.so"] {
        let path = spec.jre_home.join("lib").join(name);
        if !path.is_file() {
            if name == "libnet.so" {
                return Err(format!("JRE eksik: {} bulunamadi", path.display()));
            }
            continue;
        }
        if let Ok(cpath) = CString::new(path.to_string_lossy().as_bytes()) {
            let handle = unsafe {
                libc::dlopen(cpath.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL)
            };
            if handle.is_null() {
                let err = unsafe {
                    let p = libc::dlerror();
                    if p.is_null() {
                        "bilinmeyen hata".to_string()
                    } else {
                        std::ffi::CStr::from_ptr(p).to_string_lossy().into_owned()
                    }
                };
                if err.contains("libc++_shared.so") {
                    return Err("libc++_shared.so bulunamadi. APK'nın native kütüphanesi eksik; uygulamayı güncel sürümle yeniden kurun.".to_string());
                }
                if name == "libnet.so" {
                    return Err(format!("libnet.so yuklenemedi: {err}"));
                }
                log::warn!("{} yuklenemedi: {}", name, err);
            }
        }
    }
    if !cpp_loaded && !cpp_error.is_empty() {
        // Non-fatal: older JREs (Java 8/17/21) do not need libc++_shared.
        log::info!("libc++_shared.so yüklenemedi (gerekli olmayabilir): {cpp_error}");
    }
    log::info!("loading {}", libjvm.display());

    let classpath = spec
        .classpath
        .iter()
        .map(|p| p.display().to_string())
        .collect::<Vec<_>>()
        .join(":");

    let mut options: Vec<String> = Vec::new();
    options.push(format!("-Djava.class.path={classpath}"));
    options.extend(spec.jvm_args.iter().cloned());

    let c_options: Vec<CString> = options
        .iter()
        .filter_map(|o| CString::new(o.as_str()).ok())
        .collect();
    let mut raw_options: Vec<jni_sys::JavaVMOption> = c_options
        .iter()
        .map(|o| jni_sys::JavaVMOption {
            optionString: o.as_ptr() as *mut c_char,
            extraInfo: std::ptr::null_mut(),
        })
        .collect();

    let mut args = JavaVMInitArgs {
        version: JNI_VERSION_1_8,
        nOptions: raw_options.len() as i32,
        options: raw_options.as_mut_ptr(),
        ignoreUnrecognized: 1u8 as jni_sys::jboolean,
    };

    let lib = unsafe {
        libloading::Library::new(&libjvm).map_err(|e| format!("dlopen: {e}"))?
    };
    let create: libloading::Symbol<unsafe extern "system" fn(*mut *mut jni_sys::JavaVM, *mut *mut c_void, *mut c_void) -> i32> =
        unsafe { lib.get(b"JNI_CreateJavaVM\0") }.map_err(|e| format!("JNI_CreateJavaVM: {e}"))?;

    let mut vm_ptr: *mut jni_sys::JavaVM = std::ptr::null_mut();
    let mut env_ptr: *mut c_void = std::ptr::null_mut();
    let rc = unsafe {
        create(
            &mut vm_ptr,
            &mut env_ptr,
            &mut args as *mut JavaVMInitArgs as *mut c_void,
        )
    };
    if rc != 0 || vm_ptr.is_null() {
        return Err(format!("JVM baslatilamadi (kod {rc})"));
    }
    log::info!("JVM started");

    // The calling thread is already attached to the new JVM, so its JNIEnv is
    // used directly. No JavaVM wrapper is needed.
    let mut env = unsafe { JNIEnv::from_raw(env_ptr as *mut jni_sys::JNIEnv) }
        .map_err(|e| format!("JNIEnv: {e}"))?;
    JVM_STARTED.store(true, Ordering::SeqCst);

    let main_class = spec.main_class.replace('.', "/");
    let call_result = env.with_local_frame(16, |env| -> jni::errors::Result<()> {
        let class = env.find_class(&main_class)?;
        let count = spec.game_args.len() as i32;
        let array = env.new_object_array(count, "java/lang/String", JObject::null())?;
        for (i, arg) in spec.game_args.iter().enumerate() {
            let value = env.new_string(arg)?;
            env.set_object_array_element(&array, i as i32, value)?;
        }
        let object: JObject = array.into();
        env.call_static_method(
            &class,
            "main",
            "([Ljava/lang/String;)V",
            &[JValue::Object(&object)],
        )?;
        Ok(())
    });
    if let Err(err) = call_result {
        let detail = describe_pending_exception(&mut env);
        let message = if detail.is_empty() {
            format!("main cagrisi: {err}")
        } else {
            format!("main cagrisi: {err} | {detail}")
        };
        log::error!("{message}");
        return Err(message);
    }

    log::info!("Minecraft main returned");
    Ok(())
}

/// Reads and clears a pending Java exception, returning its class, message and
/// a few stack frames so the launcher can show what really failed.
fn describe_pending_exception(env: &mut JNIEnv) -> String {
    let pending = match env.exception_occurred() {
        Ok(obj) if !obj.is_null() => obj,
        _ => return String::new(),
    };
    let _ = env.exception_clear();

    let class_name = env
        .get_object_class(&pending)
        .ok()
        .and_then(|cls| {
            env.call_method(&cls, "getName", "()Ljava/lang/String;", &[])
                .ok()
        })
        .and_then(|v| v.l().ok())
        .and_then(|o| {
            let js: jni::objects::JString = o.into();
            env.get_string(&js).ok().map(|s| s.to_string_lossy().into_owned())
        })
        .unwrap_or_default();

    let message = env
        .call_method(&pending, "toString", "()Ljava/lang/String;", &[])
        .ok()
        .and_then(|v| v.l().ok())
        .and_then(|o| {
            let js: jni::objects::JString = o.into();
            env.get_string(&js).ok().map(|s| s.to_string_lossy().into_owned())
        })
        .unwrap_or_default();

    let mut frames: Vec<String> = Vec::new();
    if let Ok(st) = env.call_method(&pending, "getStackTrace", "()[Ljava/lang/StackTraceElement;", &[]) {
        if let Ok(arr) = st.l() {
            let arr: jni::objects::JObjectArray = arr.into();
            let len = env.get_array_length(&arr).unwrap_or(0);
            for i in 0..len.min(8) {
                if let Ok(elem) = env.get_object_array_element(&arr, i) {
                    if !elem.is_null() {
                        if let Ok(ts) = env.call_method(&elem, "toString", "()Ljava/lang/String;", &[]) {
                            if let Ok(o) = ts.l() {
                                let js: jni::objects::JString = o.into();
                                let text = env.get_string(&js).ok().map(|s| s.to_string_lossy().into_owned());
                                if let Some(text) = text {
                                    frames.push(text);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    let mut out = String::new();
    if !class_name.is_empty() {
        out.push_str(&class_name);
    }
    if !message.is_empty() && message != class_name {
        if !out.is_empty() {
            out.push_str(": ");
        }
        out.push_str(&message);
    }
    if !frames.is_empty() {
        out.push_str(" @ ");
        out.push_str(&frames.join(" <- "));
    }
    out
}

/// True when our JVM already runs in this process (second launch attempt).
pub fn jvm_exists() -> bool {
    JVM_STARTED.load(Ordering::SeqCst)
}

/// Reads the major Java version from a JRE's `release` file.
pub fn jre_major_version(jre_home: &Path) -> Option<u32> {
    for candidate in [jre_home.join("release"), jre_home.join("jre").join("release")] {
        if let Ok(text) = std::fs::read_to_string(&candidate) {
            for line in text.lines() {
                if let Some(rest) = line.strip_prefix("JAVA_VERSION=") {
                    let value = rest.trim().trim_matches('"');
                    let major = value.split('.').next()?.parse::<u32>().ok();
                    if let Some(major) = major {
                        // Old "1.8" style: the real major is the second number.
                        if major == 1 {
                            if let Some(second) = value.split('.').nth(1) {
                                if let Ok(m) = second.parse::<u32>() {
                                    return Some(m);
                                }
                            }
                        }
                        return Some(major);
                    }
                }
            }
        }
    }
    None
}

/// Finds a JRE inside the app directory. CI can bundle one, users can drop one in.
pub fn locate_jre(root: &Path) -> Option<PathBuf> {
    for candidate in [root.join("jre"), root.join("java"), root.join("runtime")] {
        if find_libjvm(&candidate).is_some() {
            return Some(candidate);
        }
    }
    None
}
