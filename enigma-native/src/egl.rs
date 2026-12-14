//! EGL + GLES binding and the Android surface that Minecraft draws into.
//!
//! The EGL display, config and context are created once and kept for the whole
//! process life. Only the window surface belongs to the Android view, so a
//! screen rotation or a background/foreground cycle replaces the surface but
//! keeps the context that the game thread already made current. Destroying a
//! context that a running thread still uses is what made Android abort with
//! "pthread_mutex_lock called on a destroyed mutex".
//!
//! A task never becomes current by accident: the GL function shim calls
//! [`ensure_current`] before every forwarded entry point, and [`make_current`]
//! falls back to a 1x1 pbuffer while the Android view has no surface. Minecraft
//! asks for GL capabilities before its window is shown, and a missing context
//! there is a fatal `There is no OpenGL context current` error.

use std::cell::Cell;
use std::ffi::{c_char, c_void};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const EGL_SUCCESS: i32 = 0x3000;
pub const EGL_NONE: i32 = 0x3038;
pub const EGL_RENDERABLE_TYPE: i32 = 0x3040;
pub const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
pub const EGL_OPENGL_ES3_BIT: i32 = 0x0040;
pub const EGL_SURFACE_TYPE: i32 = 0x3033;
pub const EGL_WINDOW_BIT: i32 = 0x0004;
pub const EGL_PBUFFER_BIT: i32 = 0x0001;
pub const EGL_RED_SIZE: i32 = 0x3024;
pub const EGL_GREEN_SIZE: i32 = 0x3023;
pub const EGL_BLUE_SIZE: i32 = 0x3022;
pub const EGL_ALPHA_SIZE: i32 = 0x3021;
pub const EGL_DEPTH_SIZE: i32 = 0x3025;
pub const EGL_STENCIL_SIZE: i32 = 0x3026;
pub const EGL_NATIVE_VISUAL_ID: i32 = 0x302e;
pub const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
pub const EGL_OPENGL_ES_API: u32 = 0x30A0;
pub const EGL_WIDTH: i32 = 0x3057;
pub const EGL_HEIGHT: i32 = 0x3056;

pub type EGLDisplay = *mut c_void;
pub type EGLConfig = *mut c_void;
pub type EGLSurface = *mut c_void;
pub type EGLContext = *mut c_void;
type EGLint = i32;

#[link(name = "EGL")]
extern "C" {
    fn eglGetDisplay(display_id: *mut c_void) -> EGLDisplay;
    fn eglInitialize(dpy: EGLDisplay, major: *mut EGLint, minor: *mut EGLint) -> u32;
    fn eglChooseConfig(dpy: EGLDisplay, attribs: *const EGLint, configs: *mut EGLConfig, n: EGLint, num: *mut EGLint) -> u32;
    fn eglCreateWindowSurface(dpy: EGLDisplay, config: EGLConfig, window: *mut c_void, attribs: *const EGLint) -> EGLSurface;
    fn eglCreatePbufferSurface(dpy: EGLDisplay, config: EGLConfig, attribs: *const EGLint) -> EGLSurface;
    fn eglCreateContext(dpy: EGLDisplay, config: EGLConfig, share: EGLContext, attribs: *const EGLint) -> EGLContext;
    fn eglMakeCurrent(dpy: EGLDisplay, draw: EGLSurface, read: EGLSurface, ctx: EGLContext) -> u32;
    fn eglGetCurrentContext() -> EGLContext;
    fn eglSwapBuffers(dpy: EGLDisplay, surface: EGLSurface) -> u32;
    fn eglSwapInterval(dpy: EGLDisplay, interval: EGLint) -> u32;
    fn eglQuerySurface(dpy: EGLDisplay, surface: EGLSurface, attrib: EGLint, value: *mut EGLint) -> u32;
    fn eglBindAPI(api: u32) -> u32;
    fn eglGetProcAddress(name: *const c_char) -> *mut c_void;
    fn eglDestroySurface(dpy: EGLDisplay, surface: EGLSurface) -> u32;
    fn eglDestroyContext(dpy: EGLDisplay, ctx: EGLContext) -> u32;
    fn eglTerminate(dpy: EGLDisplay) -> u32;
    fn eglGetError() -> EGLint;
}

#[link(name = "android")]
extern "C" {
    fn ANativeWindow_fromSurface(env: *mut c_void, surface: *mut c_void) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
    fn ANativeWindow_getWidth(window: *mut c_void) -> i32;
    fn ANativeWindow_getHeight(window: *mut c_void) -> i32;
}

/// A window surface plus the native window that owns it. Replaced on rotation.
struct WindowSurface {
    window: *mut c_void,
    surface: EGLSurface,
    width: i32,
    height: i32,
}

/// Long-lived GL objects: they must survive Android surface changes.
struct Core {
    display: EGLDisplay,
    config: EGLConfig,
    context: EGLContext,
    /// 1x1 pbuffer, current while the view has no surface.
    pbuffer: EGLSurface,
    surface: Option<WindowSurface>,
    /// True when the game asked for a current context at least once.
    wanted: bool,
}

unsafe impl Send for WindowSurface {}
unsafe impl Send for Core {}

static CORE: OnceLock<Mutex<Core>> = OnceLock::new();

/// Address of the EGL context, for the lock-free fast path in [`ensure_current`].
static CONTEXT_ADDR: AtomicUsize = AtomicUsize::new(0);

/// Changes each time a different surface must be bound.
static GENERATION: AtomicU64 = AtomicU64::new(1);

thread_local! {
    /// Surface generation this thread bound last. 0 means "nothing bound".
    static BOUND: Cell<u64> = const { Cell::new(0) };
}

fn core() -> &'static Mutex<Core> {
    CORE.get_or_init(|| {
        Mutex::new(Core {
            display: std::ptr::null_mut(),
            config: std::ptr::null_mut(),
            context: std::ptr::null_mut(),
            pbuffer: std::ptr::null_mut(),
            surface: None,
            wanted: false,
        })
    })
}

fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// Creates display, config and context if they do not exist yet.
/// Must be called with the lock held.
unsafe fn ensure_core(c: &mut Core) -> bool {
    if !c.context.is_null() && !c.display.is_null() {
        return true;
    }
    let display = eglGetDisplay(std::ptr::null_mut());
    if display.is_null() {
        log::error!("eglGetDisplay failed");
        return false;
    }
    let mut major = 0;
    let mut minor = 0;
    if eglInitialize(display, &mut major, &mut minor) != 1 {
        log::error!("eglInitialize failed: {:#x}", eglGetError());
        return false;
    }
    // Ask for a config that can back both the window and the fallback pbuffer.
    let mut surface_types = [EGL_WINDOW_BIT | EGL_PBUFFER_BIT, EGL_WINDOW_BIT];
    let mut config: EGLConfig = std::ptr::null_mut();
    for bits in surface_types.iter_mut() {
        let configs_attr = [
            EGL_RENDERABLE_TYPE,
            EGL_OPENGL_ES3_BIT | EGL_OPENGL_ES2_BIT,
            EGL_SURFACE_TYPE,
            *bits,
            EGL_RED_SIZE,
            8,
            EGL_GREEN_SIZE,
            8,
            EGL_BLUE_SIZE,
            8,
            EGL_ALPHA_SIZE,
            8,
            EGL_DEPTH_SIZE,
            24,
            EGL_STENCIL_SIZE,
            8,
            EGL_NONE,
        ];
        let mut count = 0;
        if eglChooseConfig(display, configs_attr.as_ptr(), &mut config, 1, &mut count) == 1
            && count > 0
        {
            break;
        }
        log::warn!(
            "eglChooseConfig with surface bits {:#x} failed: {:#x}",
            *bits,
            eglGetError()
        );
    }
    if config.is_null() {
        log::error!("no EGL config found");
        return false;
    }
    eglBindAPI(EGL_OPENGL_ES_API);
    let ctx_attr = [EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE];
    let mut context = eglCreateContext(display, config, std::ptr::null_mut(), ctx_attr.as_ptr());
    if context.is_null() {
        let ctx_attr = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
        context = eglCreateContext(display, config, std::ptr::null_mut(), ctx_attr.as_ptr());
    }
    if context.is_null() {
        log::error!("eglCreateContext failed: {:#x}", eglGetError());
        return false;
    }
    let pbuffer_attr = [
        EGL_WIDTH,
        1,
        EGL_HEIGHT,
        1,
        EGL_NONE,
    ];
    let pbuffer = eglCreatePbufferSurface(display, config, pbuffer_attr.as_ptr());
    if pbuffer.is_null() {
        log::warn!(
            "eglCreatePbufferSurface failed: {:#x} (the game needs a view surface before GL works)",
            eglGetError()
        );
    }
    c.display = display;
    c.config = config;
    c.context = context;
    c.pbuffer = pbuffer;
    CONTEXT_ADDR.store(context as usize, Ordering::Relaxed);
    log::info!("EGL context ready (EGL {major}.{minor})");
    true
}

/// Builds an EGL window surface on the Android `Surface` object.
pub unsafe fn create(env: *mut c_void, java_surface: *mut c_void) -> bool {
    let window = ANativeWindow_fromSurface(env, java_surface);
    if window.is_null() {
        log::error!("ANativeWindow_fromSurface failed");
        return false;
    }
    init_window(window)
}

/// Builds an EGL window surface on a raw `ANativeWindow`.
pub unsafe fn init_window(window: *mut c_void) -> bool {
    let width = ANativeWindow_getWidth(window).max(1);
    let height = ANativeWindow_getHeight(window).max(1);
    let mut c = core().lock().unwrap();
    if !ensure_core(&mut c) {
        ANativeWindow_release(window);
        return false;
    }
    // Drop the previous surface (rotation, resume after background).
    if let Some(old) = c.surface.take() {
        release_surface(&c, old);
    }
    let surface = eglCreateWindowSurface(c.display, c.config, window, std::ptr::null());
    if surface.is_null() {
        log::error!("eglCreateWindowSurface failed: {:#x}", eglGetError());
        ANativeWindow_release(window);
        return false;
    }
    c.surface = Some(WindowSurface {
        window,
        surface,
        width,
        height,
    });
    // A new surface means every thread must bind again; the game thread does
    // that lazily from the GL shim, so this thread does not take the context.
    GENERATION.fetch_add(1, Ordering::Relaxed);
    let wanted = c.wanted;
    drop(c);
    log::info!("EGL surface ready {width}x{height}");
    if wanted {
        // The game already uses GL: take the context on this thread so the
        // first frame after the switch has one.
        let _ = make_current();
    }
    true
}

/// Unbinds and destroys one surface. Must be called with the lock held.
unsafe fn release_surface(c: &Core, old: WindowSurface) {
    if eglGetCurrentContext() == c.context {
        // Only this thread can release its own binding.
        eglMakeCurrent(c.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
    }
    if eglDestroySurface(c.display, old.surface) != 1 {
        log::warn!("eglDestroySurface failed: {:#x}", eglGetError());
    }
    ANativeWindow_release(old.window);
}

pub fn size() -> (i32, i32) {
    match core().lock().unwrap().surface.as_ref() {
        Some(s) => (s.width, s.height),
        None => (1280, 720),
    }
}

pub fn is_ready() -> bool {
    core().lock().unwrap().surface.is_some()
}

/// Waits until an Android surface exists, up to `timeout_ms`.
pub fn wait_ready(timeout_ms: u64) -> bool {
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        if is_ready() {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Binds the EGL context on the calling thread. Uses the window surface when
/// the view has one and the pbuffer otherwise, so GL never runs without a
/// context.
pub unsafe fn make_current() -> bool {
    let mut c = core().lock().unwrap();
    if c.context.is_null() {
        return false;
    }
    c.wanted = true;
    let target = c
        .surface
        .as_ref()
        .map(|s| s.surface)
        .filter(|s| !s.is_null())
        .unwrap_or(c.pbuffer);
    if target.is_null() {
        return false;
    }
    let gen = generation();
    if BOUND.with(|b| b.get()) == gen && eglGetCurrentContext() == c.context {
        return true;
    }
    if eglMakeCurrent(c.display, target, target, c.context) == 1 {
        BOUND.with(|b| b.set(gen));
        true
    } else {
        log::error!("eglMakeCurrent failed: {:#x}", eglGetError());
        false
    }
}

/// Cheap check used by every GL entry point: bind only when this thread lost
/// the context or the surface changed.
#[inline]
pub unsafe fn ensure_current() -> bool {
    let ctx = CONTEXT_ADDR.load(Ordering::Relaxed);
    if ctx != 0
        && BOUND.with(|b| b.get()) == generation()
        && eglGetCurrentContext() as usize == ctx
    {
        return true;
    }
    make_current()
}

pub unsafe fn swap_buffers() {
    let c = core().lock().unwrap();
    if let Some(s) = c.surface.as_ref() {
        eglSwapBuffers(c.display, s.surface);
    }
}

pub unsafe fn set_swap_interval(interval: i32) {
    let c = core().lock().unwrap();
    if let Some(s) = c.surface.as_ref() {
        eglSwapInterval(c.display, interval);
    }
}

/// Releases the window surface only. The EGL context stays alive because the
/// game thread may still have work in flight.
pub unsafe fn destroy() {
    let mut c = core().lock().unwrap();
    if let Some(old) = c.surface.take() {
        release_surface(&c, old);
        GENERATION.fetch_add(1, Ordering::Relaxed);
        log::info!("EGL surface released");
    }
}

/// Full teardown, used only when the process is done with the game.
pub unsafe fn shutdown() {
    let mut c = core().lock().unwrap();
    if let Some(old) = c.surface.take() {
        release_surface(&c, old);
    }
    if !c.pbuffer.is_null() {
        eglDestroySurface(c.display, c.pbuffer);
        c.pbuffer = std::ptr::null_mut();
    }
    if !c.context.is_null() {
        eglDestroyContext(c.display, c.context);
        c.context = std::ptr::null_mut();
        CONTEXT_ADDR.store(0, Ordering::Relaxed);
    }
    if !c.display.is_null() {
        eglTerminate(c.display);
        c.display = std::ptr::null_mut();
    }
    c.wanted = false;
}

/// Resolves a GL/EGL entry point through the driver.
pub unsafe fn proc_addr(name: *const c_char) -> *mut c_void {
    let addr = eglGetProcAddress(name);
    if !addr.is_null() {
        return addr;
    }
    libc::dlsym(libc::RTLD_DEFAULT, name)
}
