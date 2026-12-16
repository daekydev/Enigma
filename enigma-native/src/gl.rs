//! Minimal GL bindings for the touch overlay renderer.
//!
//! Functions are resolved at run time from the active backend (system GLES or
//! Mesa/Zink), so the overlay draws on both renderers.

#![allow(non_snake_case, clippy::missing_safety_doc, dead_code)]

use std::ffi::c_void;
use std::sync::OnceLock;

pub type GLuint = u32;
pub type GLint = i32;
pub type GLenum = u32;
pub type GLsizei = i32;
pub type GLfloat = f32;
pub type GLbitfield = u32;
pub type GLboolean = u8;
pub type GLchar = i8;

pub const GL_DEPTH_TEST: GLenum = 0x0B71;
pub const GL_BLEND: GLenum = 0x0BE2;
pub const GL_SCISSOR_TEST: GLenum = 0x0C11;
pub const GL_CULL_FACE: GLenum = 0x0B44;
pub const GL_SRC_ALPHA: GLenum = 0x0302;
pub const GL_ONE_MINUS_SRC_ALPHA: GLenum = 0x0303;
pub const GL_ONE: GLenum = 1;
pub const GL_COLOR_BUFFER_BIT: GLbitfield = 0x4000;
pub const GL_DEPTH_BUFFER_BIT: GLbitfield = 0x0100;
pub const GL_TRIANGLES: GLenum = 0x0004;
pub const GL_ARRAY_BUFFER: GLenum = 0x8892;
pub const GL_DYNAMIC_DRAW: GLenum = 0x88E8;
pub const GL_FLOAT: GLenum = 0x1406;
pub const GL_FALSE: GLboolean = 0;
pub const GL_TRUE: GLboolean = 1;
pub const GL_VERTEX_SHADER: GLenum = 0x8B31;
pub const GL_FRAGMENT_SHADER: GLenum = 0x8B30;
pub const GL_COMPILE_STATUS: GLenum = 0x8B81;
pub const GL_LINK_STATUS: GLenum = 0x8B82;

macro_rules! glfn {
    ($name:ident ( $($arg:ident : $ty:ty),* ) -> $ret:ty) => {
        pub unsafe fn $name($($arg: $ty),*) -> $ret {
            // Keep the backend context current on this thread before touching GL.
            crate::egl::ensure_current();
            static PTR: OnceLock<usize> = OnceLock::new();
            let addr = *PTR.get_or_init(|| {
                crate::egl::gl_proc(concat!(stringify!($name), "\0").as_bytes()) as usize
            });
            if addr == 0 {
                return Default::default();
            }
            let f: unsafe extern "C" fn($($ty),*) -> $ret = std::mem::transmute(addr);
            f($($arg),*)
        }
    };
}

glfn!(glViewport(x: GLint, y: GLint, w: GLsizei, h: GLsizei) -> ());
glfn!(glClearColor(r: GLfloat, g: GLfloat, b: GLfloat, a: GLfloat) -> ());
glfn!(glClear(mask: GLbitfield) -> ());
glfn!(glEnable(cap: GLenum) -> ());
glfn!(glDisable(cap: GLenum) -> ());
glfn!(glBlendFunc(sfactor: GLenum, dfactor: GLenum) -> ());
glfn!(glBlendFuncSeparate(s: GLenum, d: GLenum, s2: GLenum, d2: GLenum) -> ());
glfn!(glScissor(x: GLint, y: GLint, w: GLsizei, h: GLsizei) -> ());
glfn!(glDepthMask(flag: GLboolean) -> ());
glfn!(glCreateShader(kind: GLenum) -> GLuint);
glfn!(glShaderSource(shader: GLuint, count: GLsizei, string: *const *const GLchar, len: *const GLint) -> ());
glfn!(glCompileShader(shader: GLuint) -> ());
glfn!(glGetShaderiv(shader: GLuint, pname: GLenum, params: *mut GLint) -> ());
glfn!(glGetShaderInfoLog(shader: GLuint, max: GLsizei, len: *mut GLsizei, log: *mut GLchar) -> ());
glfn!(glCreateProgram() -> GLuint);
glfn!(glAttachShader(program: GLuint, shader: GLuint) -> ());
glfn!(glLinkProgram(program: GLuint) -> ());
glfn!(glGetProgramiv(program: GLuint, pname: GLenum, params: *mut GLint) -> ());
glfn!(glUseProgram(program: GLuint) -> ());
glfn!(glDeleteShader(shader: GLuint) -> ());
glfn!(glGetUniformLocation(program: GLuint, name: *const GLchar) -> GLint);
glfn!(glUniform2f(location: GLint, x: GLfloat, y: GLfloat) -> ());
glfn!(glGetAttribLocation(program: GLuint, name: *const GLchar) -> GLint);
glfn!(glVertexAttribPointer(index: GLuint, size: GLint, kind: GLenum, normalized: GLboolean, stride: GLsizei, pointer: *const c_void) -> ());
glfn!(glEnableVertexAttribArray(index: GLuint) -> ());
glfn!(glDisableVertexAttribArray(index: GLuint) -> ());
glfn!(glGenBuffers(n: GLsizei, buffers: *mut GLuint) -> ());
glfn!(glBindBuffer(target: GLenum, buffer: GLuint) -> ());
glfn!(glBufferData(target: GLenum, size: isize, data: *const c_void, usage: GLenum) -> ());
glfn!(glDrawArrays(mode: GLenum, first: GLint, count: GLsizei) -> ());
glfn!(glGenVertexArrays(n: GLsizei, arrays: *mut GLuint) -> ());
glfn!(glBindVertexArray(array: GLuint) -> ());
glfn!(glGetString(name: GLenum) -> *const GLboolean);

// --- Native game renderer ---
pub const GL_LEQUAL: GLenum = 0x0203;
pub const GL_BACK: GLenum = 0x0405;
pub const GL_CCW: GLenum = 0x0901;
pub const GL_TEXTURE_2D: GLenum = 0x0DE1;
pub const GL_TEXTURE0: GLenum = 0x84C0;
pub const GL_RGBA: GLenum = 0x1908;
pub const GL_UNSIGNED_BYTE: GLenum = 0x1401;
pub const GL_NEAREST: GLenum = 0x2600;
pub const GL_TEXTURE_MIN_FILTER: GLint = 0x2801;
pub const GL_TEXTURE_MAG_FILTER: GLint = 0x2800;
pub const GL_TEXTURE_WRAP_S: GLint = 0x2802;
pub const GL_TEXTURE_WRAP_T: GLint = 0x2803;
pub const GL_CLAMP_TO_EDGE: GLint = 0x812F;
pub const GL_STATIC_DRAW: GLenum = 0x88E4;
pub const GL_UNPACK_ALIGNMENT: GLint = 0x0CF5;

glfn!(glGetError() -> GLenum);
glfn!(glDepthFunc(func: GLenum) -> ());
glfn!(glCullFace(mode: GLenum) -> ());
glfn!(glFrontFace(mode: GLenum) -> ());
glfn!(glActiveTexture(texture: GLenum) -> ());
glfn!(glGenTextures(n: GLsizei, textures: *mut GLuint) -> ());
glfn!(glBindTexture(target: GLenum, texture: GLuint) -> ());
glfn!(glDeleteTextures(n: GLsizei, textures: *const GLuint) -> ());
glfn!(glTexImage2D(target: GLenum, level: GLint, internalformat: GLint, width: GLsizei, height: GLsizei, border: GLint, format: GLenum, kind: GLenum, pixels: *const c_void) -> ());
glfn!(glTexParameteri(target: GLenum, pname: GLint, param: GLint) -> ());
glfn!(glPixelStorei(pname: GLint, param: GLint) -> ());
glfn!(glUniformMatrix4fv(location: GLint, count: GLsizei, transpose: GLboolean, value: *const GLfloat) -> ());
glfn!(glUniform1i(location: GLint, v: GLint) -> ());
glfn!(glUniform1f(location: GLint, v: GLfloat) -> ());
glfn!(glDeleteBuffers(n: GLsizei, buffers: *const GLuint) -> ());
