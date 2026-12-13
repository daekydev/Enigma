//! EGL + GLES binding and the Android surface that Minecraft draws into.

use std::ffi::{c_char, c_void};
use std::sync::{Mutex, OnceLock};

pub const EGL_SUCCESS: i32 = 0x3000;
pub const EGL_NONE: i32 = 0x3038;
pub const EGL_RENDERABLE_TYPE: i32 = 0x3040;
pub const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
pub const EGL_OPENGL_ES3_BIT: i32 = 0x0040;
pub const EGL_SURFACE_TYPE: i32 = 0x3033;
pub const EGL_WINDOW_BIT: i32 = 0x0004;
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
    fn eglCreateContext(dpy: EGLDisplay, config: EGLConfig, share: EGLContext, attribs: *const EGLint) -> EGLContext;
    fn eglMakeCurrent(dpy: EGLDisplay, draw: EGLSurface, read: EGLSurface, ctx: EGLContext) -> u32;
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

pub struct NativeSurface {
    pub window: *mut c_void,
    pub display: EGLDisplay,
    pub surface: EGLSurface,
    pub context: EGLContext,
    pub width: i32,
    pub height: i32,
}

unsafe impl Send for NativeSurface {}

static SURFACE: OnceLock<Mutex<Option<NativeSurface>>> = OnceLock::new();

fn slot() -> &'static Mutex<Option<NativeSurface>> {
    SURFACE.get_or_init(|| Mutex::new(None))
}

/// Builds an EGL window surface on the Android `Surface` object.
pub unsafe fn create(env: *mut c_void, java_surface: *mut c_void) -> bool {
    destroy();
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
    let configs_attr = [
        EGL_RENDERABLE_TYPE,
        EGL_OPENGL_ES3_BIT | EGL_OPENGL_ES2_BIT,
        EGL_SURFACE_TYPE,
        EGL_WINDOW_BIT,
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
    let mut config: EGLConfig = std::ptr::null_mut();
    let mut count = 0;
    if eglChooseConfig(display, configs_attr.as_ptr(), &mut config, 1, &mut count) != 1 || count < 1 {
        log::error!("eglChooseConfig failed: {:#x}", eglGetError());
        ANativeWindow_release(window);
        return false;
    }
    let surface = eglCreateWindowSurface(display, config, window, std::ptr::null());
    if surface.is_null() {
        log::error!("eglCreateWindowSurface failed: {:#x}", eglGetError());
        ANativeWindow_release(window);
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
        eglDestroySurface(display, surface);
        ANativeWindow_release(window);
        return false;
    }
    if eglMakeCurrent(display, surface, surface, context) != 1 {
        log::error!("eglMakeCurrent failed: {:#x}", eglGetError());
    }
    *slot().lock().unwrap() = Some(NativeSurface {
        window,
        display,
        surface,
        context,
        width,
        height,
    });
    log::info!("EGL surface ready {width}x{height} (EGL {major}.{minor})");
    true
}

pub fn size() -> (i32, i32) {
    match slot().lock().unwrap().as_ref() {
        Some(s) => (s.width, s.height),
        None => (1280, 720),
    }
}

pub fn is_ready() -> bool {
    slot().lock().unwrap().is_some()
}

pub unsafe fn make_current() -> bool {
    let guard = slot().lock().unwrap();
    match guard.as_ref() {
        Some(s) => eglMakeCurrent(s.display, s.surface, s.surface, s.context) == 1,
        None => false,
    }
}

pub unsafe fn swap_buffers() {
    let guard = slot().lock().unwrap();
    if let Some(s) = guard.as_ref() {
        eglSwapBuffers(s.display, s.surface);
    }
}

pub unsafe fn set_swap_interval(interval: i32) {
    let guard = slot().lock().unwrap();
    if let Some(s) = guard.as_ref() {
        eglSwapInterval(s.display, interval);
    }
}

pub unsafe fn destroy() {
    let mut guard = slot().lock().unwrap();
    if let Some(s) = guard.take() {
        eglMakeCurrent(s.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        eglDestroySurface(s.display, s.surface);
        eglDestroyContext(s.display, s.context);
        ANativeWindow_release(s.window);
        log::info!("EGL surface destroyed");
    }
}

/// Resolves a GL/EGL entry point through the driver.
pub unsafe fn proc_addr(name: *const c_char) -> *mut c_void {
    let addr = eglGetProcAddress(name);
    if !addr.is_null() {
        return addr;
    }
    libc::dlsym(libc::RTLD_DEFAULT, name)
}
