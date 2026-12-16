//! Enigma Android runtime.
//!
//! One native library does four jobs:
//! * owns the EGL/GLES surface of the game view,
//! * draws the touch controls,
//! * provides a GLFW 3 ABI that LWJGL loads as `libglfw.so`,
//! * starts a bundled Android JVM and runs Minecraft.

mod bridge;
mod egl;
mod game;
mod gl;
mod glfw;
mod glshim;
mod jvm;
mod openal;
mod overlay;
mod touch;

use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

pub struct AppState {
    pub files_dir: PathBuf,
    pub native_lib_dir: PathBuf,
}

static APP: OnceLock<AppState> = OnceLock::new();

pub fn app() -> Option<&'static AppState> {
    APP.get()
}

pub fn set_app(state: AppState) {
    let _ = APP.set(state);
}

#[derive(Default, Clone)]
pub struct Status {
    pub running: bool,
    pub message: String,
    pub progress: f32,
}

static STATUS: OnceLock<Mutex<Status>> = OnceLock::new();

pub fn status() -> &'static Mutex<Status> {
    STATUS.get_or_init(|| Mutex::new(Status::default()))
}

pub fn set_status(message: impl Into<String>, progress: f32) {
    let mut s = status().lock().unwrap();
    s.message = message.into();
    s.progress = progress;
    log::info!("[{}%] {}", (progress * 100.0) as i32, s.message);
}

pub fn set_running(running: bool) {
    status().lock().unwrap().running = running;
}

static LOGGING: OnceLock<()> = OnceLock::new();

pub fn init_logging() {
    LOGGING.get_or_init(|| {
        #[cfg(target_os = "android")]
        {
            android_logger::init_once(
                android_logger::Config::default()
                    .with_max_level(log::LevelFilter::Info)
                    .with_tag("Enigma"),
            );
        }
        // A Rust panic must leave a trace the user can read on the next start.
        std::panic::set_hook(Box::new(|info| {
            log::error!("panic: {info}");
            if let Some(state) = app() {
                let path = state.files_dir.join("crash.txt");
                let text = format!(
                    "Enigma kapandi (rust panic)\ntarih: {:?}\n{}\n{}",
                    std::time::SystemTime::now(),
                    info,
                    std::backtrace::Backtrace::force_capture()
                );
                let _ = std::fs::write(path, text);
            }
        }));
        // Capture native crashes (segfault etc.) so the user can report them.
        unsafe extern "C" fn native_crash(sig: i32) {
            if let Some(state) = app() {
                let bt = std::backtrace::Backtrace::force_capture();
                let _ = std::fs::write(
                    state.files_dir.join("crash.txt"),
                    format!("Native sinyal (crash): {sig}\n{bt}"),
                );
            }
            // Restore default handler and re-raise.
            libc::signal(sig, libc::SIG_DFL);
            libc::raise(sig);
        }
        unsafe {
            libc::signal(libc::SIGSEGV, native_crash as *const () as usize);
            libc::signal(libc::SIGABRT, native_crash as *const () as usize);
            libc::signal(libc::SIGFPE, native_crash as *const () as usize);
            libc::signal(libc::SIGILL, native_crash as *const () as usize);
        }
    });
}
