//! Desktop GL -> GLES entry point forwarding.
//!
//! LWJGL can be pointed at this library with
//! `-Dorg.lwjgl.opengl.libname=libenigma.so`. Every symbol below resolves the
//! real driver function at run time, so `libGLESv2.so` stays the only backend.
//! A full desktop-GL translator (gl4es or ANGLE) can replace this layer; the
//! launcher only changes one system property.

#![allow(non_snake_case, clippy::missing_safety_doc)]

use libc::{c_char, c_void};
use std::ffi::CStr;
use std::sync::OnceLock;

static GLES: OnceLock<usize> = OnceLock::new();

unsafe fn gles_handle() -> usize {
    *GLES.get_or_init(|| {
        let name = std::ffi::CString::new("libGLESv2.so").unwrap();
        libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) as usize
    })
}

unsafe fn resolve(name: &str) -> usize {
    let handle = gles_handle();
    if handle == 0 {
        return 0;
    }
    let c_name = match std::ffi::CString::new(name) {
        Ok(c) => c,
        Err(_) => return 0,
    };
    libc::dlsym(handle as *mut c_void, c_name.as_ptr()) as usize
}

macro_rules! forward {
    ($name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name($($arg: $ty),*) -> $ret {
            // The game may call GL from a thread that never made the context
            // current, and the Android surface can change under us. Binding
            // here keeps every call on a live context.
            crate::egl::ensure_current();
            static PTR: OnceLock<usize> = OnceLock::new();
            let addr = *PTR.get_or_init(|| resolve(stringify!($name)));
            if addr == 0 {
                log::debug!("missing GLES function {}", stringify!($name));
                return Default::default();
            }
            let f: unsafe extern "C" fn($($ty),*) -> $ret = std::mem::transmute(addr);
            f($($arg),*)
        }
    };
}

forward!(glEnable(cap: u32) -> ());
forward!(glDisable(cap: u32) -> ());
forward!(glClear(mask: u32) -> ());
forward!(glClearColor(r: f32, g: f32, b: f32, a: f32) -> ());
forward!(glViewport(x: i32, y: i32, w: i32, h: i32) -> ());
forward!(glScissor(x: i32, y: i32, w: i32, h: i32) -> ());
forward!(glBlendFunc(s: u32, d: u32) -> ());
forward!(glBlendFuncSeparate(s: u32, d: u32, s2: u32, d2: u32) -> ());
forward!(glBlendEquation(mode: u32) -> ());
forward!(glDepthFunc(func: u32) -> ());
forward!(glDepthMask(flag: u8) -> ());
forward!(glDepthRangef(near: f32, far: f32) -> ());
forward!(glCullFace(mode: u32) -> ());
forward!(glFrontFace(mode: u32) -> ());
forward!(glColorMask(r: u8, g: u8, b: u8, a: u8) -> ());
forward!(glLineWidth(width: f32) -> ());
forward!(glPolygonOffset(factor: f32, units: f32) -> ());
forward!(glStencilMask(mask: u32) -> ());
forward!(glStencilFunc(func: u32, reference: i32, mask: u32) -> ());
forward!(glStencilOp(fail: u32, zfail: u32, zpass: u32) -> ());
forward!(glPixelStorei(pname: u32, param: i32) -> ());
forward!(glFinish() -> ());
forward!(glFlush() -> ());
forward!(glGetError() -> u32);
forward!(glGetIntegerv(pname: u32, data: *mut i32) -> ());
forward!(glGetBooleanv(pname: u32, data: *mut u8) -> ());
forward!(glGetStringi(name: u32, index: u32) -> *const u8);
forward!(glDrawArrays(mode: u32, first: i32, count: i32) -> ());
forward!(glDrawElements(mode: u32, count: i32, kind: u32, indices: *const c_void) -> ());
forward!(glDrawArraysInstanced(mode: u32, first: i32, count: i32, instances: i32) -> ());
forward!(glDrawElementsInstanced(mode: u32, count: i32, kind: u32, indices: *const c_void, instances: i32) -> ());
forward!(glGenBuffers(n: i32, buffers: *mut u32) -> ());
forward!(glBindBuffer(target: u32, buffer: u32) -> ());
forward!(glBufferData(target: u32, size: isize, data: *const c_void, usage: u32) -> ());
forward!(glBufferSubData(target: u32, offset: isize, size: isize, data: *const c_void) -> ());
forward!(glDeleteBuffers(n: i32, buffers: *const u32) -> ());
forward!(glGenTextures(n: i32, textures: *mut u32) -> ());
forward!(glBindTexture(target: u32, texture: u32) -> ());
forward!(glActiveTexture(texture: u32) -> ());
forward!(glGenerateMipmap(target: u32) -> ());
forward!(glDeleteTextures(n: i32, textures: *const u32) -> ());
forward!(glTexParameteri(target: u32, pname: u32, param: i32) -> ());
forward!(glTexParameterf(target: u32, pname: u32, param: f32) -> ());
forward!(glTexImage2D(target: u32, level: i32, internal: i32, w: i32, h: i32, border: i32, format: u32, kind: u32, data: *const c_void) -> ());
forward!(glTexSubImage2D(target: u32, level: i32, x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, data: *const c_void) -> ());
forward!(glCopyTexSubImage2D(target: u32, level: i32, x: i32, y: i32, sx: i32, sy: i32, w: i32, h: i32) -> ());
forward!(glReadPixels(x: i32, y: i32, w: i32, h: i32, format: u32, kind: u32, data: *mut c_void) -> ());
forward!(glCreateShader(kind: u32) -> u32);
forward!(glShaderSource(shader: u32, count: i32, string: *const *const c_char, length: *const i32) -> ());
forward!(glCompileShader(shader: u32) -> ());
forward!(glGetShaderiv(shader: u32, pname: u32, params: *mut i32) -> ());
forward!(glGetShaderInfoLog(shader: u32, max: i32, len: *mut i32, log: *mut c_char) -> ());
forward!(glDeleteShader(shader: u32) -> ());
forward!(glCreateProgram() -> u32);
forward!(glAttachShader(program: u32, shader: u32) -> ());
forward!(glLinkProgram(program: u32) -> ());
forward!(glUseProgram(program: u32) -> ());
forward!(glDeleteProgram(program: u32) -> ());
forward!(glGetProgramiv(program: u32, pname: u32, params: *mut i32) -> ());
forward!(glGetProgramInfoLog(program: u32, max: i32, len: *mut i32, log: *mut c_char) -> ());
forward!(glGetUniformLocation(program: u32, name: *const c_char) -> i32);
forward!(glGetAttribLocation(program: u32, name: *const c_char) -> i32);
forward!(glBindAttribLocation(program: u32, index: u32, name: *const c_char) -> ());
forward!(glUniform1i(location: i32, v0: i32) -> ());
forward!(glUniform1f(location: i32, v0: f32) -> ());
forward!(glUniform2f(location: i32, v0: f32, v1: f32) -> ());
forward!(glUniform3f(location: i32, v0: f32, v1: f32, v2: f32) -> ());
forward!(glUniform4f(location: i32, v0: f32, v1: f32, v2: f32, v3: f32) -> ());
forward!(glUniformMatrix4fv(location: i32, count: i32, transpose: u8, value: *const f32) -> ());
forward!(glUniformMatrix3fv(location: i32, count: i32, transpose: u8, value: *const f32) -> ());
forward!(glEnableVertexAttribArray(index: u32) -> ());
forward!(glDisableVertexAttribArray(index: u32) -> ());
forward!(glVertexAttribPointer(index: u32, size: i32, kind: u32, normalized: u8, stride: i32, pointer: *const c_void) -> ());
forward!(glVertexAttribIPointer(index: u32, size: i32, kind: u32, stride: i32, pointer: *const c_void) -> ());
forward!(glVertexAttribDivisor(index: u32, divisor: u32) -> ());
forward!(glGenVertexArrays(n: i32, arrays: *mut u32) -> ());
forward!(glBindVertexArray(array: u32) -> ());
forward!(glDeleteVertexArrays(n: i32, arrays: *const u32) -> ());
forward!(glGenFramebuffers(n: i32, framebuffers: *mut u32) -> ());
forward!(glBindFramebuffer(target: u32, framebuffer: u32) -> ());
forward!(glDeleteFramebuffers(n: i32, framebuffers: *const u32) -> ());
forward!(glFramebufferTexture2D(target: u32, attachment: u32, textarget: u32, texture: u32, level: i32) -> ());
forward!(glCheckFramebufferStatus(target: u32) -> u32);
forward!(glGenRenderbuffers(n: i32, buffers: *mut u32) -> ());
forward!(glBindRenderbuffer(target: u32, buffer: u32) -> ());
forward!(glRenderbufferStorage(target: u32, format: u32, w: i32, h: i32) -> ());
forward!(glFramebufferRenderbuffer(target: u32, attachment: u32, rbtarget: u32, rbuffer: u32) -> ());
forward!(glDeleteRenderbuffers(n: i32, buffers: *const u32) -> ());
forward!(glBlitFramebuffer(sx0: i32, sy0: i32, sx1: i32, sy1: i32, dx0: i32, dy0: i32, dx1: i32, dy1: i32, mask: u32, filter: u32) -> ());

// Desktop-GL only calls that GLES does not have. Keeping them as no-ops lets
// LWJGL finish capability setup on drivers that do not expose them.
macro_rules! noop {
    ($name:ident ( $($arg:ident : $ty:ty),* )) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name($(_: $ty),*) {}
    };
}

noop!(glPolygonMode(_face: u32, _mode: u32));
noop!(glPointSize(_size: f32));
noop!(glClipControl(_origin: u32, _depth: u32));
noop!(glProvokingVertex(_mode: u32));
noop!(glPrimitiveRestartIndex(_index: u32));
noop!(glDebugMessageCallback(_callback: *const c_void, _user: *const c_void));
noop!(glDebugMessageControl(_source: u32, _kind: u32, _severity: u32, _count: i32, _ids: *const u32, _enabled: u8));
noop!(glTexImage1D(_target: u32, _level: i32, _internal: i32, _w: i32, _border: i32, _format: u32, _kind: u32, _data: *const c_void));

// Custom GL entry points that must not be forwarded verbatim.

const GL_EXTENSIONS: u32 = 0x1F03;
const GL_MAX_TEXTURE_MAX_ANISOTROPY_EXT: u32 = 34047;

#[no_mangle]
pub unsafe extern "C" fn glGetString(name: u32) -> *const u8 {
    crate::egl::ensure_current();
    static PTR: OnceLock<usize> = OnceLock::new();
    let addr = *PTR.get_or_init(|| resolve("glGetString"));
    if addr == 0 {
        return std::ptr::null();
    }
    let f: unsafe extern "C" fn(u32) -> *const u8 = std::mem::transmute(addr);
    let p = f(name);
    if name == GL_EXTENSIONS && !p.is_null() {
        let text = std::ffi::CStr::from_ptr(p as *const std::ffi::c_char)
            .to_string_lossy();
        if text.contains("GL_EXT_texture_filter_anisotropic") {
            let filtered = text.replace("GL_EXT_texture_filter_anisotropic", "");
            if let Ok(cstr) = std::ffi::CString::new(filtered) {
                return cstr.into_raw() as *const u8;
            }
        }
    }
    p
}

#[no_mangle]
pub unsafe extern "C" fn glGetFloatv(pname: u32, data: *mut f32) {
    crate::egl::ensure_current();
    if pname == GL_MAX_TEXTURE_MAX_ANISOTROPY_EXT {
        if !data.is_null() {
            *data = 1.0;
        }
        return;
    }
    static PTR: OnceLock<usize> = OnceLock::new();
    let addr = *PTR.get_or_init(|| resolve("glGetFloatv"));
    if addr == 0 {
        return;
    }
    let f: unsafe extern "C" fn(u32, *mut f32) = std::mem::transmute(addr);
    f(pname, data);
}

/// Returns true when a symbol with this name can be resolved.
pub fn available(name: &str) -> bool {
    unsafe { resolve(name) != 0 }
}

/// Logs the GL strings once, useful when a device driver is odd. Uses the
/// backend-aware lookup, so it also works with Zink.
pub fn log_driver_info() {
    unsafe {
        let vendor = crate::gl::glGetString(0x1F00);
        let renderer = crate::gl::glGetString(0x1F01);
        let version = crate::gl::glGetString(0x1F02);
        let to_string = |p: *const u8| {
            if p.is_null() {
                "?".to_string()
            } else {
                CStr::from_ptr(p as *const c_char)
                    .to_string_lossy()
                    .to_string()
            }
        };
        log::info!(
            "GL vendor={} renderer={} version={}",
            to_string(vendor),
            to_string(renderer),
            to_string(version)
        );
    }
}
