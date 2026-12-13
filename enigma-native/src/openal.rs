//! Minimal `libopenal.so` replacement.
//!
//! Minecraft asks OpenAL for a device and a context. This stub answers the
//! calls with valid handles so the game starts, but it does not play audio
//! yet. Wiring the buffers to AAudio is the next audio task.

#![allow(non_snake_case, clippy::missing_safety_doc, dead_code)]

use libc::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

static NEXT_ID: AtomicU32 = AtomicU32::new(1);
static LAST_ERROR: AtomicI32 = AtomicI32::new(0);

fn next_id() -> u32 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

// ---------------------------------------------------------------- ALC (device)

#[no_mangle]
pub unsafe extern "C" fn alcOpenDevice(_name: *const c_char) -> *mut c_void {
    log::info!("openal stub: device opened");
    1 as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn alcCloseDevice(_device: *mut c_void) -> u8 {
    1
}

#[no_mangle]
pub unsafe extern "C" fn alcCreateContext(_device: *mut c_void, _attr: *const c_int) -> *mut c_void {
    next_id() as usize as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn alcMakeContextCurrent(_context: *mut c_void) -> u8 {
    1
}

#[no_mangle]
pub unsafe extern "C" fn alcProcessContext(_context: *mut c_void) {}

#[no_mangle]
pub unsafe extern "C" fn alcSuspendContext(_context: *mut c_void) {}

#[no_mangle]
pub unsafe extern "C" fn alcDestroyContext(_context: *mut c_void) {}

#[no_mangle]
pub unsafe extern "C" fn alcGetContextsDevice(_context: *mut c_void) -> *mut c_void {
    1 as *mut c_void
}

#[no_mangle]
pub unsafe extern "C" fn alcGetCurrentContext() -> *mut c_void {
    1 as *mut c_void
}

static DEVICE_NAME: &[u8] = b"Enigma Audio\0";
static EMPTY: &[u8] = b"\0";
static EXTENSIONS: &[u8] = b"ALC_EXT_thread_local_context ALC_ENUMERATE_ALL_EXT ALC_ENUMERATION_EXT\0";

#[no_mangle]
pub unsafe extern "C" fn alcGetString(_device: *mut c_void, param: c_int) -> *const c_char {
    match param {
        0x1005 => DEVICE_NAME.as_ptr() as *const c_char, // ALC_DEVICE_SPECIFIER
        0x1006 => EXTENSIONS.as_ptr() as *const c_char,  // ALC_EXTENSIONS
        _ => EMPTY.as_ptr() as *const c_char,
    }
}

#[no_mangle]
pub unsafe extern "C" fn alcIsExtensionPresent(
    _device: *mut c_void,
    _name: *const c_char,
) -> u8 {
    1
}

#[no_mangle]
pub unsafe extern "C" fn alcGetProcAddress(
    _device: *mut c_void,
    _name: *const c_char,
) -> *mut c_void {
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn alcGetEnumValue(_device: *mut c_void, _name: *const c_char) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn alcGetError(_device: *mut c_void) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn alcGetIntegerv(
    _device: *mut c_void,
    _param: c_int,
    _size: c_int,
    values: *mut c_int,
) {
    if !values.is_null() {
        *values = 0;
    }
}

// ------------------------------------------------------------------ AL (state)

#[no_mangle]
pub unsafe extern "C" fn alGetError() -> c_int {
    LAST_ERROR.swap(0, Ordering::Relaxed)
}

static AL_VERSION: &[u8] = b"1.1\0";
static AL_VENDOR: &[u8] = b"Enigma\0";
static AL_RENDERER: &[u8] = b"Enigma Audio\0";

#[no_mangle]
pub unsafe extern "C" fn alGetString(param: c_int) -> *const c_char {
    match param {
        0xB002 => AL_VENDOR.as_ptr() as *const c_char,  // AL_VENDOR
        0xB003 => AL_VERSION.as_ptr() as *const c_char, // AL_VERSION
        0xB004 => AL_RENDERER.as_ptr() as *const c_char,
        0xB005 => EXTENSIONS.as_ptr() as *const c_char,
        _ => EMPTY.as_ptr() as *const c_char,
    }
}

#[no_mangle]
pub unsafe extern "C" fn alGenSources(n: c_int, sources: *mut u32) {
    for i in 0..n.max(0) as isize {
        *sources.offset(i) = next_id();
    }
}

#[no_mangle]
pub unsafe extern "C" fn alDeleteSources(_n: c_int, _sources: *const u32) {}

#[no_mangle]
pub unsafe extern "C" fn alIsSource(_source: u32) -> u8 {
    1
}

#[no_mangle]
pub unsafe extern "C" fn alGenBuffers(n: c_int, buffers: *mut u32) {
    for i in 0..n.max(0) as isize {
        *buffers.offset(i) = next_id();
    }
}

#[no_mangle]
pub unsafe extern "C" fn alDeleteBuffers(_n: c_int, _buffers: *const u32) {}

#[no_mangle]
pub unsafe extern "C" fn alIsBuffer(_buffer: u32) -> u8 {
    1
}

macro_rules! stub_void {
    ($name:ident ( $($arg:ident : $ty:ty),* )) => {
        #[no_mangle]
        pub unsafe extern "C" fn $name($(_: $ty),*) {}
    };
}

stub_void!(alSourcei(_source: u32, _param: c_int, _value: c_int));
stub_void!(alSourcef(_source: u32, _param: c_int, _value: f32));
stub_void!(alSource3f(_source: u32, _p: c_int, _x: f32, _y: f32, _z: f32));
stub_void!(alSourcefv(_source: u32, _param: c_int, _values: *const f32));
stub_void!(alSource3i(_source: u32, _p: c_int, _x: c_int, _y: c_int, _z: c_int));
stub_void!(alSourcePlay(_source: u32));
stub_void!(alSourcePause(_source: u32));
stub_void!(alSourceStop(_source: u32));
stub_void!(alSourceRewind(_source: u32));
stub_void!(alSourcePlayv(_n: c_int, _sources: *const u32));
stub_void!(alSourcePausev(_n: c_int, _sources: *const u32));
stub_void!(alSourceStopv(_n: c_int, _sources: *const u32));
stub_void!(alListenerf(_param: c_int, _value: f32));
stub_void!(alListener3f(_p: c_int, _x: f32, _y: f32, _z: f32));
stub_void!(alListenerfv(_param: c_int, _values: *const f32));
stub_void!(alListeneri(_p: c_int, _v: c_int));
stub_void!(alBufferData(_buffer: u32, _format: c_int, _data: *const c_void, _size: c_int, _freq: c_int));
stub_void!(alDopplerFactor(_value: f32));
stub_void!(alDopplerVelocity(_value: f32));
stub_void!(alSpeedOfSound(_value: f32));
stub_void!(alDistanceModel(_model: c_int));
stub_void!(alEnable(_capability: c_int));
stub_void!(alDisable(_capability: c_int));

#[no_mangle]
pub unsafe extern "C" fn alGetSourcei(_source: u32, _param: c_int, value: *mut c_int) {
    if !value.is_null() {
        *value = 0; // AL_INITIAL / AL_STOPPED are both 0
    }
}

#[no_mangle]
pub unsafe extern "C" fn alGetSourcef(_source: u32, _param: c_int, value: *mut f32) {
    if !value.is_null() {
        *value = 0.0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn alGetBufferi(_buffer: u32, _param: c_int, value: *mut c_int) {
    if !value.is_null() {
        *value = 0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn alGetListenerf(_param: c_int, value: *mut f32) {
    if !value.is_null() {
        *value = 0.0;
    }
}

#[no_mangle]
pub unsafe extern "C" fn alIsExtensionPresent(_name: *const c_char) -> u8 {
    0
}

#[no_mangle]
pub unsafe extern "C" fn alGetProcAddress(_name: *const c_char) -> *mut c_void {
    std::ptr::null_mut()
}

#[no_mangle]
pub unsafe extern "C" fn alGetEnumValue(_name: *const c_char) -> c_int {
    0
}

#[no_mangle]
pub unsafe extern "C" fn alIsEnabled(_capability: c_int) -> u8 {
    1
}

#[no_mangle]
pub unsafe extern "C" fn alGetIntegerv(_param: c_int, value: *mut c_int) {
    if !value.is_null() {
        *value = 0;
    }
}
