//! EGL + GLES/OpenGL surface and context management.
//!
//! Two backends exist:
//!
//! * `gles` – the system `libEGL.so` gives an OpenGL ES 3.x context. Fast, but
//!   it only speaks GLES, and modern Minecraft asks for desktop OpenGL.
//! * `zink` – Mesa's `libEGL_mesa.so` gives a desktop OpenGL context on top of
//!   Vulkan (`zink_dri.so`). It lives in `files/natives` and is loaded with
//!   `dlopen`, so the APK needs no extra native link.
//!
//! The EGL display, config and context are created once and kept for the whole
//! process life. Only the window surface belongs to the Android view, so a
//! screen rotation replaces the surface but keeps the context. A 1x1 pbuffer
//! is current while the view has no surface, because Minecraft asks for GL
//! capabilities before its window appears.

use std::ffi::{c_char, c_void, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const EGL_NONE: i32 = 0x3038;
pub const EGL_RENDERABLE_TYPE: i32 = 0x3040;
pub const EGL_OPENGL_ES2_BIT: i32 = 0x0004;
pub const EGL_OPENGL_ES3_BIT: i32 = 0x0040;
pub const EGL_OPENGL_BIT: i32 = 0x0008;
pub const EGL_SURFACE_TYPE: i32 = 0x3033;
pub const EGL_WINDOW_BIT: i32 = 0x0004;
pub const EGL_PBUFFER_BIT: i32 = 0x0001;
pub const EGL_RED_SIZE: i32 = 0x3024;
pub const EGL_GREEN_SIZE: i32 = 0x3023;
pub const EGL_BLUE_SIZE: i32 = 0x3022;
pub const EGL_ALPHA_SIZE: i32 = 0x3021;
pub const EGL_DEPTH_SIZE: i32 = 0x3025;
pub const EGL_STENCIL_SIZE: i32 = 0x3026;
pub const EGL_CONTEXT_CLIENT_VERSION: i32 = 0x3098;
pub const EGL_OPENGL_ES_API: u32 = 0x30A0;
pub const EGL_OPENGL_API: u32 = 0x30A2;
pub const EGL_CONTEXT_MAJOR_VERSION: i32 = 0x3098;
pub const EGL_CONTEXT_MINOR_VERSION: i32 = 0x30FB;
pub const EGL_CONTEXT_OPENGL_PROFILE_MASK: i32 = 0x30FD;
pub const EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT: i32 = 0x0001;
pub const EGL_WIDTH: i32 = 0x3057;
pub const EGL_HEIGHT: i32 = 0x3056;

pub type EGLDisplay = *mut c_void;
pub type EGLConfig = *mut c_void;
pub type EGLSurface = *mut c_void;
pub type EGLContext = *mut c_void;
type EGLint = i32;
type ProcAddr = unsafe extern "C" fn(*const c_char) -> *mut c_void;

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

/// The EGL entry points of the selected backend.
struct EglApi {
    get_display: unsafe extern "C" fn(*mut c_void) -> EGLDisplay,
    initialize: unsafe extern "C" fn(EGLDisplay, *mut EGLint, *mut EGLint) -> u32,
    choose_config: unsafe extern "C" fn(EGLDisplay, *const EGLint, *mut EGLConfig, EGLint, *mut EGLint) -> u32,
    create_window_surface: unsafe extern "C" fn(EGLDisplay, EGLConfig, *mut c_void, *const EGLint) -> EGLSurface,
    create_pbuffer_surface: unsafe extern "C" fn(EGLDisplay, EGLConfig, *const EGLint) -> EGLSurface,
    create_context: unsafe extern "C" fn(EGLDisplay, EGLConfig, EGLContext, *const EGLint) -> EGLContext,
    make_current: unsafe extern "C" fn(EGLDisplay, EGLSurface, EGLSurface, EGLContext) -> u32,
    get_current_context: unsafe extern "C" fn() -> EGLContext,
    swap_buffers: unsafe extern "C" fn(EGLDisplay, EGLSurface) -> u32,
    swap_interval: unsafe extern "C" fn(EGLDisplay, EGLint) -> u32,
    bind_api: unsafe extern "C" fn(u32) -> u32,
    get_proc_address: ProcAddr,
    destroy_surface: unsafe extern "C" fn(EGLDisplay, EGLSurface) -> u32,
    destroy_context: unsafe extern "C" fn(EGLDisplay, EGLContext) -> u32,
    terminate: unsafe extern "C" fn(EGLDisplay) -> u32,
    get_error: unsafe extern "C" fn() -> EGLint,
}

static API: OnceLock<EglApi> = OnceLock::new();
static MESA_HANDLE: OnceLock<usize> = OnceLock::new();
static GLES_HANDLE: OnceLock<usize> = OnceLock::new();
static DESKTOP: AtomicBool = AtomicBool::new(false);

/// Renderer the player picked in the launcher, e.g. `gles` or `zink`.
static RENDERER: Mutex<String> = Mutex::new(String::new());

pub fn set_renderer(name: &str) {
    if let Ok(mut value) = RENDERER.lock() {
        value.clear();
        value.push_str(name);
    }
    log::info!("renderer secildi: {name}");
}

pub fn renderer() -> String {
    RENDERER
        .lock()
        .map(|value| value.clone())
        .unwrap_or_default()
}

/// True when the current backend speaks desktop OpenGL (Zink).
pub fn is_desktop() -> bool {
    DESKTOP.load(Ordering::Relaxed)
}

/// True when `zink` was chosen and this build can use it.
fn zink_wanted() -> bool {
    cfg!(target_arch = "aarch64") && renderer() == "zink"
}

fn setenv(key: &str, value: &str) {
    if let (Ok(k), Ok(v)) = (CString::new(key), CString::new(value)) {
        unsafe {
            libc::setenv(k.as_ptr(), v.as_ptr(), 1);
        }
    }
}

unsafe fn dlopen(path: &str, global: bool) -> usize {
    let Ok(name) = CString::new(path) else {
        return 0;
    };
    let flags = libc::RTLD_NOW | if global { libc::RTLD_GLOBAL } else { libc::RTLD_LOCAL };
    libc::dlopen(name.as_ptr(), flags) as usize
}

unsafe fn sym(handle: usize, name: &str) -> usize {
    let Ok(c_name) = CString::new(name) else {
        return 0;
    };
    libc::dlsym(handle as *mut c_void, c_name.as_ptr()) as usize
}

fn system_api() -> EglApi {
    EglApi {
        get_display: eglGetDisplay,
        initialize: eglInitialize,
        choose_config: eglChooseConfig,
        create_window_surface: eglCreateWindowSurface,
        create_pbuffer_surface: eglCreatePbufferSurface,
        create_context: eglCreateContext,
        make_current: eglMakeCurrent,
        get_current_context: eglGetCurrentContext,
        swap_buffers: eglSwapBuffers,
        swap_interval: eglSwapInterval,
        bind_api: eglBindAPI,
        get_proc_address: eglGetProcAddress,
        destroy_surface: eglDestroySurface,
        destroy_context: eglDestroyContext,
        terminate: eglTerminate,
        get_error: eglGetError,
    }
}

/// Loads Mesa's EGL and Gallium (zink) from the extracted `natives` folder.
/// Waits a little, because the surface can arrive while the launcher is still
/// copying the APK assets.
unsafe fn mesa_api() -> Option<EglApi> {
    let dir = crate::app()?.files_dir.join("natives");
    let egl_path = dir.join("libEGL_mesa.so");
    let deadline = Instant::now() + Duration::from_secs(15);
    while !egl_path.is_file() {
        if Instant::now() >= deadline {
            log::error!("zink: {} bulunamadi", egl_path.display());
            return None;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Mesa reads these before its first EGL call.
    let dir_text = dir.display().to_string();
    setenv("LIBGL_DRIVERS_PATH", &dir_text);
    setenv("GALLIUM_DRIVER", "zink");
    setenv("MESA_LOADER_DRIVER_OVERRIDE", "zink");
    setenv("MESA_GL_VERSION_OVERRIDE", "4.6");
    setenv("MESA_GLSL_VERSION_OVERRIDE", "460");
    setenv("MESA_ANDROID_NO_KMS_SWRAST", "1");
    let cache = crate::app()?.files_dir.join("cache/mesa");
    let _ = std::fs::create_dir_all(&cache);
    setenv("MESA_GLSL_CACHE_DIR", &cache.display().to_string());

    // Dependencies of libEGL_mesa.so live next to it. Android's linker does not
    // search our files folder for NEEDED entries, so load them ourselves.
    dlopen("libc++_shared.so", true);
    for dep in ["libcutils.so", "libglapi.so"] {
        let path = dir.join(dep);
        if dlopen(&path.display().to_string(), true) == 0 {
            log::error!("zink: {dep} yuklenemedi");
        }
    }
    // Zink talks to Vulkan through the system loader.
    let mut vulkan = 0;
    for path in ["/system/lib64/libvulkan.so", "/system/lib/libvulkan.so", "libvulkan.so"] {
        vulkan = dlopen(path, true);
        if vulkan != 0 {
            log::info!("zink: vulkan yuklendi ({path})");
            break;
        }
    }
    if vulkan == 0 {
        log::error!("zink: Vulkan yukleyicisi bulunamadi");
    }
    let handle = dlopen(&egl_path.display().to_string(), true);
    if handle == 0 {
        log::error!("zink: libEGL_mesa.so yuklenemedi");
        return None;
    }
    // Preload the Gallium driver so Mesa finds it by name.
    let driver = dir.join("libzink_dri.so");
    if dlopen(&driver.display().to_string(), true) == 0 {
        log::error!("zink: libzink_dri.so yuklenemedi");
    }
    let _ = MESA_HANDLE.set(handle);
    let missing = |name: &str, addr: usize| {
        if addr == 0 {
            log::error!("zink: {name} sembolu yok");
        }
        addr
    };
    let get_display = missing("eglGetDisplay", sym(handle, "eglGetDisplay"));
    let initialize = missing("eglInitialize", sym(handle, "eglInitialize"));
    let choose_config = missing("eglChooseConfig", sym(handle, "eglChooseConfig"));
    let create_window_surface = missing("eglCreateWindowSurface", sym(handle, "eglCreateWindowSurface"));
    let create_pbuffer_surface = missing("eglCreatePbufferSurface", sym(handle, "eglCreatePbufferSurface"));
    let create_context = missing("eglCreateContext", sym(handle, "eglCreateContext"));
    let make_current = missing("eglMakeCurrent", sym(handle, "eglMakeCurrent"));
    let get_current_context = missing("eglGetCurrentContext", sym(handle, "eglGetCurrentContext"));
    let swap_buffers = missing("eglSwapBuffers", sym(handle, "eglSwapBuffers"));
    let swap_interval = missing("eglSwapInterval", sym(handle, "eglSwapInterval"));
    let bind_api = missing("eglBindAPI", sym(handle, "eglBindAPI"));
    let get_proc_address = missing("eglGetProcAddress", sym(handle, "eglGetProcAddress"));
    let destroy_surface = missing("eglDestroySurface", sym(handle, "eglDestroySurface"));
    let destroy_context = missing("eglDestroyContext", sym(handle, "eglDestroyContext"));
    let terminate = missing("eglTerminate", sym(handle, "eglTerminate"));
    let get_error = missing("eglGetError", sym(handle, "eglGetError"));
    if get_display == 0
        || initialize == 0
        || choose_config == 0
        || create_window_surface == 0
        || create_context == 0
        || make_current == 0
        || get_current_context == 0
        || swap_buffers == 0
        || get_proc_address == 0
    {
        return None;
    }
    DESKTOP.store(true, Ordering::Relaxed);
    log::info!("zink: Mesa EGL hazir ({})", dir.display());
    Some(EglApi {
        get_display: std::mem::transmute(get_display),
        initialize: std::mem::transmute(initialize),
        choose_config: std::mem::transmute(choose_config),
        create_window_surface: std::mem::transmute(create_window_surface),
        create_pbuffer_surface: std::mem::transmute(create_pbuffer_surface),
        create_context: std::mem::transmute(create_context),
        make_current: std::mem::transmute(make_current),
        get_current_context: std::mem::transmute(get_current_context),
        swap_buffers: std::mem::transmute(swap_buffers),
        swap_interval: std::mem::transmute(swap_interval),
        bind_api: std::mem::transmute(bind_api),
        get_proc_address: std::mem::transmute(get_proc_address),
        destroy_surface: std::mem::transmute(destroy_surface),
        destroy_context: std::mem::transmute(destroy_context),
        terminate: std::mem::transmute(terminate),
        get_error: std::mem::transmute(get_error),
    })
}

fn api() -> &'static EglApi {
    API.get_or_init(|| unsafe {
        if zink_wanted() {
            match mesa_api() {
                Some(api) => return api,
                None => {
                    log::error!("zink baslatilamadi, sistem EGL (GLES) kullanilacak");
                    DESKTOP.store(false, Ordering::Relaxed);
                }
            }
        }
        system_api()
    })
}

/// Forces backend selection before the JVM starts, so the LWJGL library name
/// matches the context that will be created.
pub fn ensure_backend() {
    let _ = api();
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
    static BOUND: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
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
    let egl = api();
    let desktop = is_desktop();
    let display = (egl.get_display)(std::ptr::null_mut());
    if display.is_null() {
        log::error!("eglGetDisplay failed");
        return false;
    }
    let mut major = 0;
    let mut minor = 0;
    if (egl.initialize)(display, &mut major, &mut minor) != 1 {
        log::error!("eglInitialize failed: {:#x}", (egl.get_error)());
        return false;
    }
    // Ask for a config that can back both the window and the fallback pbuffer.
    let renderable = if desktop {
        EGL_OPENGL_BIT
    } else {
        EGL_OPENGL_ES3_BIT | EGL_OPENGL_ES2_BIT
    };
    let mut surface_types = [EGL_WINDOW_BIT | EGL_PBUFFER_BIT, EGL_WINDOW_BIT];
    let mut config: EGLConfig = std::ptr::null_mut();
    for bits in surface_types.iter_mut() {
        let configs_attr = [
            EGL_RENDERABLE_TYPE,
            renderable,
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
        if (egl.choose_config)(display, configs_attr.as_ptr(), &mut config, 1, &mut count) == 1
            && count > 0
        {
            break;
        }
        log::warn!(
            "eglChooseConfig with surface bits {:#x} failed: {:#x}",
            *bits,
            (egl.get_error)()
        );
    }
    if config.is_null() {
        log::error!("no EGL config found");
        return false;
    }
    let mut context = std::ptr::null_mut();
    if desktop {
        (egl.bind_api)(EGL_OPENGL_API);
        let core_profile = [
            EGL_CONTEXT_MAJOR_VERSION,
            3,
            EGL_CONTEXT_MINOR_VERSION,
            2,
            EGL_CONTEXT_OPENGL_PROFILE_MASK,
            EGL_CONTEXT_OPENGL_CORE_PROFILE_BIT,
            EGL_NONE,
        ];
        context = (egl.create_context)(display, config, std::ptr::null_mut(), core_profile.as_ptr());
        if context.is_null() {
            let plain = [
                EGL_CONTEXT_MAJOR_VERSION,
                3,
                EGL_CONTEXT_MINOR_VERSION,
                2,
                EGL_NONE,
            ];
            context = (egl.create_context)(display, config, std::ptr::null_mut(), plain.as_ptr());
        }
        if context.is_null() {
            log::error!(
                "zink: OpenGL context olusturulamadi (Vulkan calisiyor mu?): {:#x}",
                (egl.get_error)()
            );
            return false;
        }
    } else {
        (egl.bind_api)(EGL_OPENGL_ES_API);
        let ctx_attr = [EGL_CONTEXT_CLIENT_VERSION, 3, EGL_NONE];
        context = (egl.create_context)(display, config, std::ptr::null_mut(), ctx_attr.as_ptr());
        if context.is_null() {
            let ctx_attr = [EGL_CONTEXT_CLIENT_VERSION, 2, EGL_NONE];
            context = (egl.create_context)(display, config, std::ptr::null_mut(), ctx_attr.as_ptr());
        }
    }
    if context.is_null() {
        log::error!("eglCreateContext failed: {:#x}", (egl.get_error)());
        return false;
    }
    let pbuffer_attr = [EGL_WIDTH, 1, EGL_HEIGHT, 1, EGL_NONE];
    let pbuffer = (egl.create_pbuffer_surface)(display, config, pbuffer_attr.as_ptr());
    if pbuffer.is_null() {
        log::warn!(
            "eglCreatePbufferSurface failed: {:#x} (a view surface is needed before GL works)",
            (egl.get_error)()
        );
    }
    c.display = display;
    c.config = config;
    c.context = context;
    c.pbuffer = pbuffer;
    CONTEXT_ADDR.store(context as usize, Ordering::Relaxed);
    log::info!(
        "EGL context ready ({} backend, EGL {major}.{minor})",
        if desktop { "zink/OpenGL" } else { "GLES" }
    );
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
    let egl = api();
    // Drop the previous surface (rotation, resume after background).
    if let Some(old) = c.surface.take() {
        release_surface(&c, old);
    }
    let surface = (egl.create_window_surface)(c.display, c.config, window, std::ptr::null());
    if surface.is_null() {
        log::error!("eglCreateWindowSurface failed: {:#x}", (egl.get_error)());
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
    // Do NOT bind the EGL context on this (UI) thread: an EGL context can only
    // be current on one thread at a time, and binding it here would starve the
    // game/render thread (eglMakeCurrent then fails with EGL_BAD_ACCESS). The
    // game thread rebinds lazily through ensure_current().
    let _ = wanted;
    true
}

/// Unbinds and destroys one surface. Must be called with the lock held.
unsafe fn release_surface(c: &Core, old: WindowSurface) {
    let egl = api();
    if (egl.get_current_context)() == c.context {
        // Only this thread can release its own binding.
        (egl.make_current)(
            c.display,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
    }
    if (egl.destroy_surface)(c.display, old.surface) != 1 {
        log::warn!("eglDestroySurface failed: {:#x}", (egl.get_error)());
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
    let egl = api();
    c.wanted = true;
    // If no window surface exists yet, wait briefly for the Android view to
    // attach one. GL calls (Minecraft's GlDevice) arrive right after window
    // creation, and a null surface with a null pbuffer would make every
    // make_current fail.
    if c.surface.is_none() && c.pbuffer.is_null() {
        drop(c);
        let deadline = Instant::now() + Duration::from_millis(2000);
        while Instant::now() < deadline {
            if is_ready() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        c = core().lock().unwrap();
        if c.context.is_null() {
            return false;
        }
        c.wanted = true;
    }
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
    if BOUND.with(|b| b.get()) == gen && (egl.get_current_context)() == c.context {
        return true;
    }
    // If the context is currently bound on another thread, eglMakeCurrent returns
    // EGL_BAD_ACCESS. Try to release it on this thread first (no-op if this
    // thread does not own it) and retry once.
    if (egl.make_current)(c.display, target, target, c.context) != 1 {
        let err = (egl.get_error)();
        (egl.make_current)(c.display, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        if (egl.make_current)(c.display, target, target, c.context) != 1 {
            log::error!("eglMakeCurrent failed: {:#x}", (egl.get_error)());
            return false;
        }
        let _ = err;
    }
    BOUND.with(|b| b.set(gen));
    true
}

/// True when our EGL context is already current on the calling thread.
pub fn is_context_current() -> bool {
    unsafe {
        let ctx = CONTEXT_ADDR.load(Ordering::Relaxed);
        ctx != 0 && (api().get_current_context)() as usize == ctx
    }
}

/// Cheap check used by every GL entry point: bind only when this thread lost
/// the context or the surface changed.
#[inline]
pub unsafe fn ensure_current() -> bool {
    let ctx = CONTEXT_ADDR.load(Ordering::Relaxed);
    if ctx != 0
        && BOUND.with(|b| b.get()) == generation()
        && (api().get_current_context)() as usize == ctx
    {
        return true;
    }
    make_current()
}

pub unsafe fn swap_buffers() {
    let c = core().lock().unwrap();
    if let Some(s) = c.surface.as_ref() {
        (api().swap_buffers)(c.display, s.surface);
    }
}

pub unsafe fn set_swap_interval(interval: i32) {
    let c = core().lock().unwrap();
    if c.surface.is_some() {
        (api().swap_interval)(c.display, interval);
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
    let egl = api();
    if let Some(old) = c.surface.take() {
        release_surface(&c, old);
    }
    if !c.pbuffer.is_null() {
        (egl.destroy_surface)(c.display, c.pbuffer);
        c.pbuffer = std::ptr::null_mut();
    }
    if !c.context.is_null() {
        (egl.destroy_context)(c.display, c.context);
        c.context = std::ptr::null_mut();
        CONTEXT_ADDR.store(0, Ordering::Relaxed);
    }
    if !c.display.is_null() {
        (egl.terminate)(c.display);
        c.display = std::ptr::null_mut();
    }
    c.wanted = false;
}

unsafe fn gles_handle() -> usize {
    *GLES_HANDLE.get_or_init(|| dlopen("libGLESv2.so", true))
}

/// Resolves a GL/EGL entry point through the selected backend.
pub unsafe fn proc_addr(name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    let addr = (api().get_proc_address)(name);
    if !addr.is_null() {
        return addr;
    }
    if is_desktop() {
        if let Some(handle) = MESA_HANDLE.get() {
            let addr = libc::dlsym(*handle as *mut c_void, name);
            if !addr.is_null() {
                return addr;
            }
        }
    } else {
        let addr = libc::dlsym(gles_handle() as *mut c_void, name);
        if !addr.is_null() {
            return addr;
        }
    }
    libc::dlsym(libc::RTLD_DEFAULT, name)
}

/// Resolves a GL function for the overlay renderer. `name` must end with a NUL.
pub unsafe fn gl_proc(name: &[u8]) -> *mut c_void {
    proc_addr(name.as_ptr() as *const c_char)
}
