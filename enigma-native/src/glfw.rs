//! A GLFW 3 ABI shim written in Rust.
//!
//! Minecraft (through LWJGL 3) loads this library instead of desktop GLFW.
//! Windows map to the Android surface, monitors to the device display, and
//! input events come from the touch controls.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use crate::{egl, overlay};
use libc::{c_char, c_double, c_float, c_int, c_uint, c_void};
use std::ffi::CString;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// Render scale in f32 bits. 0 means 1.0 (full resolution).
static RENDER_SCALE: AtomicU32 = AtomicU32::new(0);

/// Frame limit for the pacer. 0 means "no pacing, let the game decide".
static TARGET_FPS: AtomicU32 = AtomicU32::new(0);
static LAST_SWAP: Mutex<Option<Instant>> = Mutex::new(None);

/// Sets the frame limit. The pacer sleeps the rest of a frame, so frames
/// arrive at an even rate instead of in bursts. This keeps the frame time
/// steady and the phone cool, which matters more than a high peak rate.
pub fn set_target_fps(fps: u32) {
    TARGET_FPS.store(fps.min(240), Ordering::Relaxed);
    if let Ok(mut last) = LAST_SWAP.lock() {
        *last = None;
    }
}

fn pace_frame() {
    let fps = TARGET_FPS.load(Ordering::Relaxed);
    if fps < 20 {
        return;
    }
    let budget = std::time::Duration::from_secs_f64(1.0 / fps as f64);
    let Ok(mut last) = LAST_SWAP.lock() else {
        return;
    };
    let now = Instant::now();
    if let Some(previous) = *last {
        let elapsed = now.duration_since(previous);
        if elapsed < budget {
            std::thread::sleep(budget - elapsed);
        }
    }
    *last = Some(Instant::now());
}

/// Sets the fraction of the surface that the game renders into. The GPU
/// stretches the result, so a low scale raises the frame rate.
pub fn set_render_scale(scale: f32) {
    RENDER_SCALE.store(scale.clamp(0.25, 1.0).to_bits(), Ordering::SeqCst);
}

fn render_scale() -> f32 {
    let bits = RENDER_SCALE.load(Ordering::SeqCst);
    if bits == 0 {
        1.0
    } else {
        f32::from_bits(bits)
    }
}

pub const GLFW_TRUE: c_int = 1;
pub const GLFW_FALSE: c_int = 0;

pub const GLFW_PRESS: c_int = 1;
pub const GLFW_RELEASE: c_int = 0;
pub const GLFW_REPEAT: c_int = 2;

pub const GLFW_CURSOR: c_int = 0x00033001;
pub const GLFW_CURSOR_NORMAL: c_int = 0x00034001;
pub const GLFW_CURSOR_HIDDEN: c_int = 0x00034002;
pub const GLFW_CURSOR_DISABLED: c_int = 0x00034003;

pub const GLFW_CLIENT_API: c_int = 0x00022001;
pub const GLFW_NO_API: c_int = 0;
pub const GLFW_CONTEXT_VERSION_MAJOR: c_int = 0x00022002;
pub const GLFW_VISIBLE: c_int = 0x00020004;
pub const GLFW_FOCUSED: c_int = 0x00020001;
pub const GLFW_ICONIFIED: c_int = 0x00020002;
pub const GLFW_RESIZABLE: c_int = 0x00020003;
pub const GLFW_DECORATED: c_int = 0x00020005;
pub const GLFW_MAXIMIZED: c_int = 0x00020008;
pub const GLFW_CONTEXT_RELEASE_BEHAVIOR: c_int = 0x00022009;
pub const GLFW_OPENGL_PROFILE: c_int = 0x00022008;

pub const GLFW_ARROW_CURSOR: c_int = 0x00036001;
pub const GLFW_IBEAM_CURSOR: c_int = 0x00036002;
pub const GLFW_CROSSHAIR_CURSOR: c_int = 0x00036003;

pub const GLFW_PLATFORM: c_int = 0x00050003;
pub const GLFW_PLATFORM_X11: c_int = 0x00060004;
pub const GLFW_PLATFORM_NULL: c_int = 0x00060005;

#[repr(C)]
pub struct GLFWwindow {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GLFWmonitor {
    _private: [u8; 0],
}
#[repr(C)]
pub struct GLFWcursor {
    _private: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GLFWvidmode {
    pub width: c_int,
    pub height: c_int,
    pub red_bits: c_int,
    pub green_bits: c_int,
    pub blue_bits: c_int,
    pub refresh_rate: c_int,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct GLFWgammaramp {
    pub red: *mut u16,
    pub green: *mut u16,
    pub blue: *mut u16,
    pub size: c_uint,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct GLFWgamepadstate {
    pub buttons: [u8; 15],
    pub axes: [c_float; 6],
}

static WINDOW_TOKEN: u8 = 1;
static MONITOR_TOKEN: u8 = 2;
static CURSOR_TOKEN: u8 = 3;

fn window_ptr() -> *mut GLFWwindow {
    &WINDOW_TOKEN as *const u8 as *mut GLFWwindow
}
fn monitor_ptr() -> *mut GLFWmonitor {
    &MONITOR_TOKEN as *const u8 as *mut GLFWmonitor
}
fn cursor_ptr() -> *mut GLFWcursor {
    &CURSOR_TOKEN as *const u8 as *mut GLFWcursor
}

#[derive(Clone, Copy, Default)]
pub struct Callbacks {
    pub error: Option<extern "C" fn(c_int, *const c_char)>,
    pub key: Option<extern "C" fn(*mut GLFWwindow, c_int, c_int, c_int, c_int)>,
    pub char_: Option<extern "C" fn(*mut GLFWwindow, c_uint)>,
    pub char_mods: Option<extern "C" fn(*mut GLFWwindow, c_uint, c_int)>,
    pub cursor_pos: Option<extern "C" fn(*mut GLFWwindow, c_double, c_double)>,
    pub cursor_enter: Option<extern "C" fn(*mut GLFWwindow, c_int)>,
    pub mouse_button: Option<extern "C" fn(*mut GLFWwindow, c_int, c_int, c_int)>,
    pub scroll: Option<extern "C" fn(*mut GLFWwindow, c_double, c_double)>,
    pub framebuffer_size: Option<extern "C" fn(*mut GLFWwindow, c_int, c_int)>,
    pub window_size: Option<extern "C" fn(*mut GLFWwindow, c_int, c_int)>,
    pub window_pos: Option<extern "C" fn(*mut GLFWwindow, c_int, c_int)>,
    pub window_focus: Option<extern "C" fn(*mut GLFWwindow, c_int)>,
    pub window_close: Option<extern "C" fn(*mut GLFWwindow)>,
    pub window_refresh: Option<extern "C" fn(*mut GLFWwindow)>,
    pub content_scale: Option<extern "C" fn(*mut GLFWwindow, c_float, c_float)>,
    pub drop: Option<extern "C" fn(*mut GLFWwindow, c_int, *const *const c_char)>,
    pub joystick: Option<extern "C" fn(c_int, c_int)>,
    pub monitor: Option<extern "C" fn(*mut GLFWmonitor, c_int)>,
}

#[derive(Debug, Clone, Copy)]
pub enum Event {
    Cursor(c_double, c_double),
    MouseButton(c_int, c_int, c_int),
    Key(c_int, c_int, c_int, c_int),
    Char(c_uint),
    Scroll(c_double, c_double),
    Size(c_int, c_int),
    Focus(bool),
}

struct State {
    initialized: bool,
    should_close: bool,
    width: c_int,
    height: c_int,
    cursor_x: c_double,
    cursor_y: c_double,
    cursor_mode: c_int,
    raw_mouse: bool,
    keys: [u8; 1024],
    mouse: [u8; 8],
    events: Vec<Event>,
    callbacks: Callbacks,
    hints: std::collections::HashMap<c_int, c_int>,
    title: CString,
    clipboard: CString,
    start: Instant,
    time_offset: f64,
    swap_interval: c_int,
    visible: bool,
    focused: bool,
}

impl State {
    fn new() -> Self {
        Self {
            initialized: false,
            should_close: false,
            width: 1280,
            height: 720,
            cursor_x: 640.0,
            cursor_y: 360.0,
            cursor_mode: GLFW_CURSOR_NORMAL,
            raw_mouse: false,
            keys: [0; 1024],
            mouse: [0; 8],
            events: Vec::new(),
            callbacks: Callbacks::default(),
            hints: std::collections::HashMap::new(),
            title: CString::new("Minecraft").unwrap(),
            clipboard: CString::new("").unwrap(),
            start: Instant::now(),
            time_offset: 0.0,
            swap_interval: 0,
            visible: true,
            focused: true,
        }
    }
}

static STATE: OnceLock<Mutex<State>> = OnceLock::new();

fn st() -> &'static Mutex<State> {
    STATE.get_or_init(|| Mutex::new(State::new()))
}

pub fn push_event(event: Event) {
    if let Ok(mut s) = st().lock() {
        if s.events.len() < 4096 {
            s.events.push(event);
        }
    }
}

pub fn cursor_pos() -> (c_double, c_double) {
    let s = st().lock().unwrap();
    (s.cursor_x, s.cursor_y)
}

pub fn cursor_disabled() -> bool {
    st().lock().unwrap().cursor_mode == GLFW_CURSOR_DISABLED
}

pub fn window_size() -> (c_int, c_int) {
    let s = st().lock().unwrap();
    (s.width, s.height)
}

/// Called by the Android bridge when the surface is replaced or resized.
pub fn notify_surface_changed(width: c_int, height: c_int) {
    let (changed, callbacks) = {
        let mut s = st().lock().unwrap();
        s.width = width;
        s.height = height;
        (true, s.callbacks)
    };
    if changed {
        push_event(Event::Size(width, height));
        let _ = callbacks;
    }
}

pub fn shutdown() {
    if let Ok(mut s) = st().lock() {
        s.should_close = true;
        s.events.clear();
        s.initialized = false;
    }
}

fn deliver(events: Vec<Event>, cbs: Callbacks) {
    let win = window_ptr();
    for event in events {
        match event {
            Event::Cursor(x, y) => {
                {
                    let mut s = st().lock().unwrap();
                    s.cursor_x = x;
                    s.cursor_y = y;
                }
                if let Some(cb) = cbs.cursor_pos {
                    cb(win, x, y);
                }
            }
            Event::MouseButton(button, action, mods) => {
                {
                    let mut s = st().lock().unwrap();
                    if (0..8).contains(&button) {
                        s.mouse[button as usize] = action as u8;
                    }
                }
                if let Some(cb) = cbs.mouse_button {
                    cb(win, button, action, mods);
                }
            }
            Event::Key(key, scancode, action, mods) => {
                {
                    let mut s = st().lock().unwrap();
                    if (0..1024).contains(&key) {
                        s.keys[key as usize] = if action == GLFW_RELEASE { 0 } else { 1 };
                    }
                }
                if let Some(cb) = cbs.key {
                    cb(win, key, scancode, action, mods);
                }
                if let Some(ch) = key_to_char(key, mods) {
                    if action != GLFW_RELEASE {
                        if let Some(ch_cb) = cbs.char_ {
                            ch_cb(win, ch);
                        }
                    }
                }
            }
            Event::Char(ch) => {
                if let Some(cb) = cbs.char_ {
                    cb(win, ch);
                }
            }
            Event::Scroll(x, y) => {
                if let Some(cb) = cbs.scroll {
                    cb(win, x, y);
                }
            }
            Event::Size(width, height) => {
                if let Some(cb) = cbs.window_size {
                    cb(win, width, height);
                }
                if let Some(cb) = cbs.framebuffer_size {
                    cb(win, width, height);
                }
                if let Some(cb) = cbs.content_scale {
                    cb(win, 1.0, 1.0);
                }
            }
            Event::Focus(focused) => {
                if let Some(cb) = cbs.window_focus {
                    cb(win, if focused { GLFW_TRUE } else { GLFW_FALSE });
                }
            }
        }
    }
}

fn key_to_char(key: c_int, mods: c_int) -> Option<c_uint> {
    let shift = mods & 0x1 != 0;
    if !(32..=96).contains(&key) {
        return None;
    }
    let mut c = key as u8;
    if !shift && c.is_ascii_uppercase() {
        c = c.to_ascii_lowercase();
    }
    Some(c as u32)
}

// ---------------------------------------------------------------- lifecycle

#[no_mangle]
pub unsafe extern "C" fn glfwInit() -> c_int {
    let mut s = st().lock().unwrap();
    s.initialized = true;
    s.start = Instant::now();
    log::info!("glfwInit (enigma shim)");
    GLFW_TRUE
}

#[no_mangle]
pub unsafe extern "C" fn glfwTerminate() {
    let mut s = st().lock().unwrap();
    s.initialized = false;
    log::info!("glfwTerminate");
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetVersion(major: *mut c_int, minor: *mut c_int, rev: *mut c_int) {
    if !major.is_null() {
        *major = 3;
    }
    if !minor.is_null() {
        *minor = 4;
    }
    if !rev.is_null() {
        *rev = 0;
    }
}

static VERSION_STRING: &[u8] = b"3.4.0 Enigma Android\0";

#[no_mangle]
pub unsafe extern "C" fn glfwGetVersionString() -> *const c_char {
    VERSION_STRING.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetError(description: *mut *const c_char) -> c_int {
    if !description.is_null() {
        *description = std::ptr::null();
    }
    0
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetPlatform() -> c_int {
    GLFW_PLATFORM_X11
}

#[no_mangle]
pub unsafe extern "C" fn glfwPlatformSupported(platform: c_int) -> c_int {
    if platform == GLFW_PLATFORM_X11 || platform == GLFW_PLATFORM_NULL {
        GLFW_TRUE
    } else {
        GLFW_FALSE
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwInitHint(_hint: c_int, _value: c_int) {}

#[no_mangle]
pub unsafe extern "C" fn glfwInitAllocator(_allocator: *const c_void) {}

#[no_mangle]
pub unsafe extern "C" fn glfwSetErrorCallback(
    cb: Option<extern "C" fn(c_int, *const c_char)>,
) -> Option<extern "C" fn(c_int, *const c_char)> {
    let mut s = st().lock().unwrap();
    std::mem::replace(&mut s.callbacks.error, cb)
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetTime() -> c_double {
    let s = st().lock().unwrap();
    s.start.elapsed().as_secs_f64() + s.time_offset
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetTime(time: c_double) {
    let mut s = st().lock().unwrap();
    s.start = Instant::now();
    s.time_offset = time;
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetTimerValue() -> u64 {
    let s = st().lock().unwrap();
    s.start.elapsed().as_nanos() as u64
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetTimerFrequency() -> u64 {
    1_000_000_000
}

// ------------------------------------------------------------------ monitors

#[no_mangle]
pub unsafe extern "C" fn glfwGetMonitors(count: *mut c_int) -> *mut *mut GLFWmonitor {
    static mut MONITORS: [*mut GLFWmonitor; 1] = [std::ptr::null_mut()];
    if !count.is_null() {
        *count = 1;
    }
    MONITORS[0] = monitor_ptr();
    MONITORS.as_mut_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetPrimaryMonitor() -> *mut GLFWmonitor {
    monitor_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetMonitorPos(
    _monitor: *mut GLFWmonitor,
    x: *mut c_int,
    y: *mut c_int,
) {
    if !x.is_null() {
        *x = 0;
    }
    if !y.is_null() {
        *y = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetMonitorWorkarea(
    _monitor: *mut GLFWmonitor,
    x: *mut c_int,
    y: *mut c_int,
    width: *mut c_int,
    height: *mut c_int,
) {
    let (w, h) = egl::size();
    if !x.is_null() {
        *x = 0;
    }
    if !y.is_null() {
        *y = 0;
    }
    if !width.is_null() {
        *width = w;
    }
    if !height.is_null() {
        *height = h;
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetMonitorPhysicalSize(
    _monitor: *mut GLFWmonitor,
    width: *mut c_int,
    height: *mut c_int,
) {
    if !width.is_null() {
        *width = 300;
    }
    if !height.is_null() {
        *height = 200;
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetMonitorContentScale(
    _monitor: *mut GLFWmonitor,
    x: *mut c_float,
    y: *mut c_float,
) {
    if !x.is_null() {
        *x = 1.0;
    }
    if !y.is_null() {
        *y = 1.0;
    }
}

static MONITOR_NAME: &[u8] = b"Android display\0";

#[no_mangle]
pub unsafe extern "C" fn glfwGetMonitorName(_monitor: *mut GLFWmonitor) -> *const c_char {
    MONITOR_NAME.as_ptr() as *const c_char
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetMonitorUserPointer(
    _monitor: *mut GLFWmonitor,
    _pointer: *mut c_void,
) {}

#[no_mangle]
pub unsafe extern "C" fn glfwGetMonitorUserPointer(_monitor: *mut GLFWmonitor) -> *mut c_void {
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetMonitorCallback(
    cb: Option<extern "C" fn(*mut GLFWmonitor, c_int)>,
) -> Option<extern "C" fn(*mut GLFWmonitor, c_int)> {
    let mut s = st().lock().unwrap();
    std::mem::replace(&mut s.callbacks.monitor, cb)
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetVideoModes(
    _monitor: *mut GLFWmonitor,
    count: *mut c_int,
) -> *const GLFWvidmode {
    static mut MODES: [GLFWvidmode; 1] = [GLFWvidmode {
        width: 1920,
        height: 1080,
        red_bits: 8,
        green_bits: 8,
        blue_bits: 8,
        refresh_rate: 60,
    }];
    if !count.is_null() {
        *count = 1;
    }
    MODES.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetVideoMode(_monitor: *mut GLFWmonitor) -> *const GLFWvidmode {
    static mut MODE: GLFWvidmode = GLFWvidmode {
        width: 1920,
        height: 1080,
        red_bits: 8,
        green_bits: 8,
        blue_bits: 8,
        refresh_rate: 60,
    };
    MODE.width = egl::size().0;
    MODE.height = egl::size().1;
    &MODE
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetGamma(_monitor: *mut GLFWmonitor, _gamma: c_float) {}

#[no_mangle]
pub unsafe extern "C" fn glfwGetGammaRamp(_monitor: *mut GLFWmonitor) -> *const GLFWgammaramp {
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetGammaRamp(
    _monitor: *mut GLFWmonitor,
    _ramp: *const GLFWgammaramp,
) {
}

// -------------------------------------------------------------------- window

#[no_mangle]
pub unsafe extern "C" fn glfwDefaultWindowHints() {
    let mut s = st().lock().unwrap();
    s.hints.clear();
}

#[no_mangle]
pub unsafe extern "C" fn glfwWindowHint(hint: c_int, value: c_int) {
    let mut s = st().lock().unwrap();
    s.hints.insert(hint, value);
}

#[no_mangle]
pub unsafe extern "C" fn glfwWindowHintString(_hint: c_int, _value: *const c_char) {}

#[no_mangle]
pub unsafe extern "C" fn glfwCreateWindow(
    width: c_int,
    height: c_int,
    title: *const c_char,
    monitor: *mut GLFWmonitor,
    _share: *mut GLFWwindow,
) -> *mut GLFWwindow {
    // The Android view may still be attaching. Wait for its surface, because
    // the game asks for GL capabilities right after this call and that needs a
    // current context. Desktop GLFW also leaves the new context current on the
    // calling thread, and Minecraft relies on that.
    if !egl::wait_ready(15_000) {
        log::warn!("glfwCreateWindow without an EGL surface after 15s, continuing without it");
    }
    let (surface_w, surface_h) = egl::size();
    let title = if title.is_null() {
        "Minecraft".to_string()
    } else {
        std::ffi::CStr::from_ptr(title).to_string_lossy().to_string()
    };
    {
        let mut s = st().lock().unwrap();
        s.width = surface_w.max(width.max(1));
        s.height = surface_h.max(height.max(1));
        s.title = CString::new(title).unwrap_or_else(|_| CString::new("Minecraft").unwrap());
        s.should_close = false;
        s.initialized = true;
    }
    if !monitor.is_null() {
        log::info!("fullscreen request ignored (Android is always fullscreen)");
    }
    // Do NOT bind the EGL context here: glfwCreateWindow may run on a different
    // thread than the one that later initialises GL (Minecraft switches to the
    // Render thread for GlDevice). Binding here would leave the context current
    // on the creating thread, so the Render thread's glfwMakeContextCurrent fails
    // with EGL_BAD_ACCESS and Minecraft aborts with "No context is current".
    // Desktop GLFW also leaves the context unbound after creation; the caller
    // must call glfwMakeContextCurrent explicitly. (Driver info is logged later,
    // once glfwMakeContextCurrent has bound the context on the render thread.)
    log::info!("glfwCreateWindow {}x{}", surface_w, surface_h);
    window_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn glfwDestroyWindow(_window: *mut GLFWwindow) {}

#[no_mangle]
pub unsafe extern "C" fn glfwWindowShouldClose(_window: *mut GLFWwindow) -> c_int {
    let s = st().lock().unwrap();
    if s.should_close {
        GLFW_TRUE
    } else {
        GLFW_FALSE
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowShouldClose(_window: *mut GLFWwindow, value: c_int) {
    let mut s = st().lock().unwrap();
    s.should_close = value != 0;
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowTitle(_window: *mut GLFWwindow) -> *const c_char {
    let s = st().lock().unwrap();
    s.title.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowTitle(_window: *mut GLFWwindow, title: *const c_char) {
    if title.is_null() {
        return;
    }
    let text = std::ffi::CStr::from_ptr(title).to_string_lossy().to_string();
    let mut s = st().lock().unwrap();
    s.title = CString::new(text).unwrap_or_else(|_| CString::new("Minecraft").unwrap());
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowIcon(
    _window: *mut GLFWwindow,
    _count: c_int,
    _images: *const c_void,
) {
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowPos(
    _window: *mut GLFWwindow,
    x: *mut c_int,
    y: *mut c_int,
) {
    if !x.is_null() {
        *x = 0;
    }
    if !y.is_null() {
        *y = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowPos(_window: *mut GLFWwindow, _x: c_int, _y: c_int) {}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowSize(
    _window: *mut GLFWwindow,
    width: *mut c_int,
    height: *mut c_int,
) {
    let (w, h) = window_size();
    if !width.is_null() {
        *width = w;
    }
    if !height.is_null() {
        *height = h;
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowSize(_window: *mut GLFWwindow, width: c_int, height: c_int) {
    notify_surface_changed(width, height);
    crate::touch::invalidate_layout();
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowSizeLimits(
    _window: *mut GLFWwindow,
    _min_w: c_int,
    _min_h: c_int,
    _max_w: c_int,
    _max_h: c_int,
) {
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowAspectRatio(
    _window: *mut GLFWwindow,
    _numer: c_int,
    _denom: c_int,
) {
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetFramebufferSize(
    _window: *mut GLFWwindow,
    width: *mut c_int,
    height: *mut c_int,
) {
    let (w, h) = egl::size();
    let scale = render_scale();
    if !width.is_null() {
        *width = ((w as f32 * scale).round() as c_int).max(1);
    }
    if !height.is_null() {
        *height = ((h as f32 * scale).round() as c_int).max(1);
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowFrameSize(
    _window: *mut GLFWwindow,
    left: *mut c_int,
    top: *mut c_int,
    right: *mut c_int,
    bottom: *mut c_int,
) {
    for p in [left, top, right, bottom] {
        if !p.is_null() {
            *p = 0;
        }
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowContentScale(
    _window: *mut GLFWwindow,
    x: *mut c_float,
    y: *mut c_float,
) {
    if !x.is_null() {
        *x = 1.0;
    }
    if !y.is_null() {
        *y = 1.0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowOpacity(_window: *mut GLFWwindow) -> c_float {
    1.0
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowOpacity(_window: *mut GLFWwindow, _opacity: c_float) {}

#[no_mangle]
pub unsafe extern "C" fn glfwIconifyWindow(_window: *mut GLFWwindow) {}

#[no_mangle]
pub unsafe extern "C" fn glfwRestoreWindow(_window: *mut GLFWwindow) {}

#[no_mangle]
pub unsafe extern "C" fn glfwMaximizeWindow(_window: *mut GLFWwindow) {}

#[no_mangle]
pub unsafe extern "C" fn glfwShowWindow(_window: *mut GLFWwindow) {
    let mut s = st().lock().unwrap();
    s.visible = true;
}

#[no_mangle]
pub unsafe extern "C" fn glfwHideWindow(_window: *mut GLFWwindow) {
    let mut s = st().lock().unwrap();
    s.visible = false;
}

#[no_mangle]
pub unsafe extern "C" fn glfwFocusWindow(_window: *mut GLFWwindow) {
    push_event(Event::Focus(true));
}

#[no_mangle]
pub unsafe extern "C" fn glfwRequestWindowAttention(_window: *mut GLFWwindow) {}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowMonitor(
    _window: *mut GLFWwindow,
) -> *mut GLFWmonitor {
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowMonitor(
    _window: *mut GLFWwindow,
    _monitor: *mut GLFWmonitor,
    _x: c_int,
    _y: c_int,
    _width: c_int,
    _height: c_int,
    _refresh: c_int,
) {
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowAttrib(_window: *mut GLFWwindow, attrib: c_int) -> c_int {
    let s = st().lock().unwrap();
    match attrib {
        GLFW_VISIBLE => s.visible as c_int,
        GLFW_FOCUSED => s.focused as c_int,
        GLFW_ICONIFIED => GLFW_FALSE,
        GLFW_RESIZABLE => GLFW_TRUE,
        GLFW_DECORATED => GLFW_FALSE,
        GLFW_MAXIMIZED => GLFW_FALSE,
        GLFW_CLIENT_API => *s.hints.get(&GLFW_CLIENT_API).unwrap_or(&0x00030001),
        GLFW_CONTEXT_VERSION_MAJOR => *s.hints.get(&GLFW_CONTEXT_VERSION_MAJOR).unwrap_or(&3),
        GLFW_CONTEXT_RELEASE_BEHAVIOR => 0x0002200a,
        _ => GLFW_FALSE,
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowAttrib(
    _window: *mut GLFWwindow,
    _attrib: c_int,
    _value: c_int,
) {
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowUserPointer(
    _window: *mut GLFWwindow,
    _pointer: *mut c_void,
) {
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetWindowUserPointer(_window: *mut GLFWwindow) -> *mut c_void {
    std::ptr::null_mut()
}

// ----------------------------------------------------------------- callbacks

macro_rules! set_callback {
    ($name:ident, $field:ident, $ty:ty) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name(_window: *mut GLFWwindow, cb: Option<$ty>) -> Option<$ty> {
            let mut s = st().lock().unwrap();
            std::mem::replace(&mut s.callbacks.$field, cb)
        }
    };
}

set_callback!(glfwSetKeyCallback, key, extern "C" fn(*mut GLFWwindow, c_int, c_int, c_int, c_int));
set_callback!(glfwSetCharCallback, char_, extern "C" fn(*mut GLFWwindow, c_uint));
set_callback!(glfwSetCharModsCallback, char_mods, extern "C" fn(*mut GLFWwindow, c_uint, c_int));
set_callback!(glfwSetCursorPosCallback, cursor_pos, extern "C" fn(*mut GLFWwindow, c_double, c_double));
set_callback!(glfwSetCursorEnterCallback, cursor_enter, extern "C" fn(*mut GLFWwindow, c_int));
set_callback!(glfwSetMouseButtonCallback, mouse_button, extern "C" fn(*mut GLFWwindow, c_int, c_int, c_int));
set_callback!(glfwSetScrollCallback, scroll, extern "C" fn(*mut GLFWwindow, c_double, c_double));
set_callback!(glfwSetFramebufferSizeCallback, framebuffer_size, extern "C" fn(*mut GLFWwindow, c_int, c_int));
set_callback!(glfwSetWindowSizeCallback, window_size, extern "C" fn(*mut GLFWwindow, c_int, c_int));
set_callback!(glfwSetWindowPosCallback, window_pos, extern "C" fn(*mut GLFWwindow, c_int, c_int));
set_callback!(glfwSetWindowFocusCallback, window_focus, extern "C" fn(*mut GLFWwindow, c_int));
set_callback!(glfwSetWindowCloseCallback, window_close, extern "C" fn(*mut GLFWwindow));
set_callback!(glfwSetWindowRefreshCallback, window_refresh, extern "C" fn(*mut GLFWwindow));
set_callback!(glfwSetWindowContentScaleCallback, content_scale, extern "C" fn(*mut GLFWwindow, c_float, c_float));
set_callback!(glfwSetDropCallback, drop, extern "C" fn(*mut GLFWwindow, c_int, *const *const c_char));

#[no_mangle]
pub unsafe extern "C" fn glfwSetJoystickCallback(
    cb: Option<extern "C" fn(c_int, c_int)>,
) -> Option<extern "C" fn(c_int, c_int)> {
    let mut s = st().lock().unwrap();
    std::mem::replace(&mut s.callbacks.joystick, cb)
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowIconifyCallback(
    _window: *mut GLFWwindow,
    _cb: Option<extern "C" fn(*mut GLFWwindow, c_int)>,
) -> Option<extern "C" fn(*mut GLFWwindow, c_int)> {
    None
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetWindowMaximizeCallback(
    _window: *mut GLFWwindow,
    _cb: Option<extern "C" fn(*mut GLFWwindow, c_int)>,
) -> Option<extern "C" fn(*mut GLFWwindow, c_int)> {
    None
}

// -------------------------------------------------------------------- events

fn drain_events() {
    let (events, callbacks) = {
        let mut s = st().lock().unwrap();
        (std::mem::take(&mut s.events), s.callbacks)
    };
    deliver(events, callbacks);
}

#[no_mangle]
pub unsafe extern "C" fn glfwPollEvents() {
    drain_events();
}

#[no_mangle]
pub unsafe extern "C" fn glfwWaitEvents() {
    std::thread::sleep(std::time::Duration::from_millis(2));
    drain_events();
}

#[no_mangle]
pub unsafe extern "C" fn glfwWaitEventsTimeout(timeout: c_double) {
    let ms = (timeout * 1000.0).clamp(1.0, 20.0) as u64;
    std::thread::sleep(std::time::Duration::from_millis(ms));
    drain_events();
}

#[no_mangle]
pub unsafe extern "C" fn glfwPostEmptyEvent() {}

// --------------------------------------------------------------------- input

#[no_mangle]
pub unsafe extern "C" fn glfwGetInputMode(_window: *mut GLFWwindow, mode: c_int) -> c_int {
    let s = st().lock().unwrap();
    match mode {
        GLFW_CURSOR => s.cursor_mode,
        0x00033002 => s.raw_mouse as c_int, // GLFW_RAW_MOUSE_MOTION
        _ => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetInputMode(
    _window: *mut GLFWwindow,
    mode: c_int,
    value: c_int,
) {
    let mut s = st().lock().unwrap();
    match mode {
        GLFW_CURSOR => {
            s.cursor_mode = value;
            let (w, h) = egl::size();
            s.cursor_x = w as c_double * 0.5;
            s.cursor_y = h as c_double * 0.5;
        }
        0x00033002 => s.raw_mouse = value != 0,
        _ => {}
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwRawMouseMotionSupported() -> c_int {
    GLFW_TRUE
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetKeyName(_key: c_int, _scancode: c_int) -> *const c_char {
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetKeyScancode(key: c_int) -> c_int {
    key
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetKey(_window: *mut GLFWwindow, key: c_int) -> c_int {
    let s = st().lock().unwrap();
    if (0..1024).contains(&key) && s.keys[key as usize] != 0 {
        GLFW_PRESS
    } else {
        GLFW_RELEASE
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetMouseButton(_window: *mut GLFWwindow, button: c_int) -> c_int {
    let s = st().lock().unwrap();
    if (0..8).contains(&button) && s.mouse[button as usize] != 0 {
        GLFW_PRESS
    } else {
        GLFW_RELEASE
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetCursorPos(
    _window: *mut GLFWwindow,
    x: *mut c_double,
    y: *mut c_double,
) {
    let s = st().lock().unwrap();
    if !x.is_null() {
        *x = s.cursor_x;
    }
    if !y.is_null() {
        *y = s.cursor_y;
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetCursorPos(
    _window: *mut GLFWwindow,
    x: c_double,
    y: c_double,
) {
    push_event(Event::Cursor(x, y));
}

#[no_mangle]
pub unsafe extern "C" fn glfwCreateCursor(
    _image: *const c_void,
    _hot_x: c_int,
    _hot_y: c_int,
) -> *mut GLFWcursor {
    cursor_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn glfwCreateStandardCursor(_shape: c_int) -> *mut GLFWcursor {
    cursor_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn glfwDestroyCursor(_cursor: *mut GLFWcursor) {}

#[no_mangle]
pub unsafe extern "C" fn glfwSetCursor(_window: *mut GLFWwindow, _cursor: *mut GLFWcursor) {}

// ----------------------------------------------------------------- joysticks

#[no_mangle]
pub unsafe extern "C" fn glfwJoystickPresent(_jid: c_int) -> c_int {
    GLFW_FALSE
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetJoystickAxes(
    _jid: c_int,
    count: *mut c_int,
) -> *const c_float {
    if !count.is_null() {
        *count = 0;
    }
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetJoystickButtons(
    _jid: c_int,
    count: *mut c_int,
) -> *const u8 {
    if !count.is_null() {
        *count = 0;
    }
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetJoystickHats(
    _jid: c_int,
    count: *mut c_int,
) -> *const u8 {
    if !count.is_null() {
        *count = 0;
    }
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetJoystickName(_jid: c_int) -> *const c_char {
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetJoystickGUID(_jid: c_int) -> *const c_char {
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetJoystickUserPointer(_jid: c_int) -> *mut c_void {
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn glfwSetJoystickUserPointer(_jid: c_int, _pointer: *mut c_void) {}

#[no_mangle]
pub unsafe extern "C" fn glfwJoystickIsGamepad(_jid: c_int) -> c_int {
    GLFW_FALSE
}

#[no_mangle]
pub unsafe extern "C" fn glfwUpdateGamepadMappings(_string: *const c_char) -> c_int {
    GLFW_FALSE
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetGamepadName(_jid: c_int) -> *const c_char {
    std::ptr::null()
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetGamepadState(
    _jid: c_int,
    _state: *mut GLFWgamepadstate,
) -> c_int {
    GLFW_FALSE
}

// ----------------------------------------------------------------- clipboard

#[no_mangle]
pub unsafe extern "C" fn glfwSetClipboardString(
    _window: *mut GLFWwindow,
    string: *const c_char,
) {
    if string.is_null() {
        return;
    }
    let text = std::ffi::CStr::from_ptr(string).to_bytes().to_vec();
    let mut s = st().lock().unwrap();
    s.clipboard = CString::new(text).unwrap_or_else(|_| CString::new("").unwrap());
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetClipboardString(_window: *mut GLFWwindow) -> *const c_char {
    let s = st().lock().unwrap();
    s.clipboard.as_ptr()
}

// ------------------------------------------------------- context and drawing

#[no_mangle]
pub unsafe extern "C" fn glfwMakeContextCurrent(_window: *mut GLFWwindow) {
    if !egl::wait_ready(15_000) {
        log::warn!("glfwMakeContextCurrent: no EGL surface after 15s");
    }
    // Try a few times: the surface can still be settling right after creation.
    for attempt in 0..5 {
        if egl::make_current() {
            crate::glshim::log_driver_info();
            return;
        }
        if attempt < 4 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }
    log::warn!("glfwMakeContextCurrent: could not bind the EGL context");
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetCurrentContext() -> *mut GLFWwindow {
    // Make sure the context is actually bound before claiming it. For the
    // direct (Zink/Mesa) path LWJGL calls GL functions without going through
    // our shim, so the context must stay current; re-binding here recovers
    // from a detached or stale binding instead of reporting "no context".
    if crate::egl::ensure_current() {
        window_ptr()
    } else {
        std::ptr::null_mut()
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwSwapBuffers(window: *mut GLFWwindow) {
    if !egl::ensure_current() {
        return;
    }
    let (w, h) = egl::size();
    overlay::draw(w, h);
    let _ = window;
    egl::swap_buffers();
    pace_frame();
}

#[no_mangle]
pub unsafe extern "C" fn glfwSwapInterval(interval: c_int) {
    {
        let mut s = st().lock().unwrap();
        s.swap_interval = interval;
    }
    egl::set_swap_interval(interval);
}

static EXTENSIONS: &[u8] = b"GL_ARB_multitexture GL_ARB_texture_non_power_of_two\0";

#[no_mangle]
pub unsafe extern "C" fn glfwExtensionSupported(extension: *const c_char) -> c_int {
    if extension.is_null() {
        return GLFW_FALSE;
    }
    let name = std::ffi::CStr::from_ptr(extension).to_string_lossy().to_string();
    let list = std::str::from_utf8(EXTENSIONS).unwrap_or("");
    if list.split(' ').any(|e| e == name) {
        GLFW_TRUE
    } else {
        GLFW_FALSE
    }
}

#[no_mangle]
pub unsafe extern "C" fn glfwGetProcAddress(name: *const c_char) -> *mut c_void {
    if name.is_null() {
        return std::ptr::null_mut();
    }
    egl::proc_addr(name)
}
