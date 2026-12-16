//! Native Rust game mode.
//!
//! This renders the `enigma-game` voxel world on the same EGL/GLES surface the
//! launcher already owns, with a small procedural texture atlas. Touch input
//! (stick, look drag, action buttons, hotbar) is mapped straight to the
//! platform-independent `enigma_game::Input`, so no Java runtime, LWJGL or GL
//! translation layer is involved.

use crate::gl::*;
use crate::touch::{self, Control};
use enigma_game::{mesh_chunk, Block, Game, Input, Mat4, Vec3, World};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const ATLAS_LAYERS: usize = 16;
const TILE: usize = 16;
const ATLAS_W: usize = TILE * ATLAS_LAYERS;
const ATLAS_H: usize = TILE;

const HOTBAR: [Block; 9] = [
    Block::Grass,
    Block::Dirt,
    Block::Stone,
    Block::Cobblestone,
    Block::Planks,
    Block::Wood,
    Block::Leaves,
    Block::Sand,
    Block::Glass,
];

static RUNNING: AtomicBool = AtomicBool::new(false);
static SELECTED_SLOT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct Pointer {
    role: Role,
    last_x: f32,
    last_y: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Idle,
    Stick,
    Look,
    Jump,
    Sneak,
    Sprint,
}

struct SharedInput {
    forward: f32,
    strafe: f32,
    jump: bool,
    sneak: bool,
    sprint: bool,
    look_dx: f32,
    look_dy: f32,
    break_req: bool,
    place_req: bool,
    selected: usize,
    pointers: HashMap<i32, Pointer>,
}

impl Default for SharedInput {
    fn default() -> Self {
        Self {
            forward: 0.0,
            strafe: 0.0,
            jump: false,
            sneak: false,
            sprint: false,
            look_dx: 0.0,
            look_dy: 0.0,
            break_req: false,
            place_req: false,
            selected: 0,
            pointers: HashMap::new(),
        }
    }
}

static INPUT: Mutex<Option<SharedInput>> = Mutex::new(None);

pub fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

pub fn selected_hotbar() -> usize {
    SELECTED_SLOT.load(Ordering::SeqCst)
}

/// Handles a batch of Android pointers while the native game is active.
pub fn on_touch(action: i32, ids: &[i32], xs: &[f32], ys: &[f32], width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    let layout = touch::layout(width, height);
    let mut guard = match INPUT.lock() {
        Ok(g) => g,
        Err(_) => return,
    };
    let Some(inp) = guard.as_mut() else {
        return;
    };

    const ACTION_DOWN: i32 = 0;
    const ACTION_UP: i32 = 1;
    const ACTION_MOVE: i32 = 2;
    const ACTION_CANCEL: i32 = 3;
    const ACTION_POINTER_DOWN: i32 = 5;
    const ACTION_POINTER_UP: i32 = 6;

    for (i, id) in ids.iter().enumerate() {
        let x = xs.get(i).copied().unwrap_or(0.0);
        let y = ys.get(i).copied().unwrap_or(0.0);
        match action {
            ACTION_DOWN | ACTION_POINTER_DOWN => {
                let mut role = Role::Idle;
                if let Some((control, _)) = layout
                    .buttons
                    .iter()
                    .find(|(c, r)| !matches!(c, Control::Drop) && r.contains(x, y))
                {
                    match control {
                        Control::Attack => inp.break_req = true,
                        Control::Use => inp.place_req = true,
                        Control::Jump => {
                            inp.jump = true;
                            role = Role::Jump;
                        }
                        Control::Sneak => {
                            inp.sneak = true;
                            role = Role::Sneak;
                        }
                        Control::Sprint => {
                            inp.sprint = true;
                            role = Role::Sprint;
                        }
                        Control::Hotbar(n) => inp.selected = (*n as usize).min(HOTBAR.len() - 1),
                        _ => {}
                    }
                } else if let Some(index) = layout
                    .hotbar
                    .iter()
                    .position(|r| r.contains(x, y) && r.w > 2.0)
                {
                    inp.selected = index.min(HOTBAR.len() - 1);
                } else if layout.stick_base.contains(x, y) {
                    role = Role::Stick;
                    inp.stick_recenter();
                } else {
                    role = Role::Look;
                }
                inp.pointers.insert(
                    *id,
                    Pointer {
                        role,
                        last_x: x,
                        last_y: y,
                    },
                );
            }
            ACTION_MOVE => {
                if let Some(p) = inp.pointers.get_mut(id) {
                    let dx = x - p.last_x;
                    let dy = y - p.last_y;
                    p.last_x = x;
                    p.last_y = y;
                    match p.role {
                        Role::Stick => {
                            let (cx, cy) = layout.stick_base.center();
                            let radius = layout.stick_base.radius();
                            let mut ox = (x - cx) / radius;
                            let mut oy = (y - cy) / radius;
                            let len = (ox * ox + oy * oy).sqrt();
                            if len > 1.0 {
                                ox /= len;
                                oy /= len;
                            }
                            inp.forward = -oy;
                            inp.strafe = ox;
                        }
                        Role::Look => {
                            inp.look_dx += dx * 1.4;
                            inp.look_dy += dy * 1.4;
                        }
                        _ => {}
                    }
                }
            }
            ACTION_UP | ACTION_POINTER_UP | ACTION_CANCEL => {
                if let Some(p) = inp.pointers.remove(id) {
                    match p.role {
                        Role::Stick => {
                            inp.forward = 0.0;
                            inp.strafe = 0.0;
                        }
                        Role::Jump => inp.jump = false,
                        Role::Sneak => inp.sneak = false,
                        Role::Sprint => inp.sprint = false,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }
}

impl SharedInput {
    fn stick_recenter(&mut self) {
        self.forward = 0.0;
        self.strafe = 0.0;
    }
}

/// Stops the running native game loop (if any).
pub fn stop() {
    RUNNING.store(false, Ordering::SeqCst);
}

/// Starts the native game on a background thread.
pub fn start(render_distance: i32, world_path: Option<String>) {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        let mut guard = INPUT.lock().unwrap_or_else(|e| e.into_inner());
        *guard = Some(SharedInput::default());
    }
    crate::set_running(true);
    crate::set_status("Rust oyunu başlatılıyor", 0.5);
    let radius = render_distance.clamp(2, 8);
    let spawned = std::thread::Builder::new()
        .name("enigma-rust-game".into())
        .spawn(move || {
            run(radius, world_path);
            RUNNING.store(false, Ordering::SeqCst);
            {
                let mut guard = INPUT.lock().unwrap_or_else(|e| e.into_inner());
                *guard = None;
            }
            crate::set_status("Rust oyunu kapandı", 1.0);
            crate::set_running(false);
        });
    if spawned.is_err() {
        RUNNING.store(false, Ordering::SeqCst);
        crate::set_status("Hata: Rust oyunu başlatılamadı", 0.0);
        crate::set_running(false);
    }
}

// ------------------------------------------------------------- GL renderer

struct GlRenderer {
    program: u32,
    attr_pos: i32,
    attr_normal: i32,
    attr_uv: i32,
    attr_layer: i32,
    uni_mvp: i32,
    uni_atlas: i32,
    uni_layers: i32,
    vao: u32,
    texture: u32,
    ready: bool,
}

struct ChunkGpu {
    vbo: u32,
    count: i32,
}

const VS_ES: &str = concat!(
    "attribute vec3 a_pos;\n",
    "attribute vec3 a_normal;\n",
    "attribute vec2 a_uv;\n",
    "attribute float a_layer;\n",
    "uniform mat4 u_mvp;\n",
    "varying vec2 v_uv;\n",
    "varying float v_layer;\n",
    "varying float v_shade;\n",
    "void main() {\n",
    "  gl_Position = u_mvp * vec4(a_pos, 1.0);\n",
    "  v_uv = a_uv;\n",
    "  v_layer = a_layer;\n",
    "  float shade = 0.72;\n",
    "  if (a_normal.y > 0.5) shade = 1.0;\n",
    "  else if (a_normal.y < -0.5) shade = 0.45;\n",
    "  else if (abs(a_normal.x) > 0.5) shade = 0.84;\n",
    "  v_shade = shade;\n",
    "}\n"
);

const FS_ES: &str = concat!(
    "precision mediump float;\n",
    "uniform sampler2D u_atlas;\n",
    "varying vec2 v_uv;\n",
    "varying float v_layer;\n",
    "varying float v_shade;\n",
    "void main() {\n",
    "  vec2 atlas_uv = vec2((v_layer + v_uv.x) / 16.0, v_uv.y);\n",
    "  vec4 c = texture2D(u_atlas, atlas_uv);\n",
    "  gl_FragColor = vec4(c.rgb * v_shade, c.a);\n",
    "}\n"
);

const VS_GL: &str = concat!(
    "#version 150\n",
    "in vec3 a_pos;\n",
    "in vec3 a_normal;\n",
    "in vec2 a_uv;\n",
    "in float a_layer;\n",
    "uniform mat4 u_mvp;\n",
    "out vec2 v_uv;\n",
    "out float v_layer;\n",
    "out float v_shade;\n",
    "void main() {\n",
    "  gl_Position = u_mvp * vec4(a_pos, 1.0);\n",
    "  v_uv = a_uv;\n",
    "  v_layer = a_layer;\n",
    "  float shade = 0.72;\n",
    "  if (a_normal.y > 0.5) shade = 1.0;\n",
    "  else if (a_normal.y < -0.5) shade = 0.45;\n",
    "  else if (abs(a_normal.x) > 0.5) shade = 0.84;\n",
    "  v_shade = shade;\n",
    "}\n"
);

const FS_GL: &str = concat!(
    "#version 150\n",
    "uniform sampler2D u_atlas;\n",
    "in vec2 v_uv;\n",
    "in float v_layer;\n",
    "in float v_shade;\n",
    "out vec4 frag_color;\n",
    "void main() {\n",
    "  vec2 atlas_uv = vec2((v_layer + v_uv.x) / 16.0, v_uv.y);\n",
    "  vec4 c = texture(u_atlas, atlas_uv);\n",
    "  frag_color = vec4(c.rgb * v_shade, c.a);\n",
    "}\n"
);

unsafe fn compile(kind: GLenum, source: &str) -> u32 {
    let shader = glCreateShader(kind);
    let text = std::ffi::CString::new(source).unwrap();
    let ptr = text.as_ptr() as *const GLchar;
    glShaderSource(shader, 1, &ptr, std::ptr::null());
    glCompileShader(shader);
    let mut ok: i32 = 0;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut log_buf = [0 as GLchar; 512];
        glGetShaderInfoLog(shader, 512, std::ptr::null_mut(), log_buf.as_mut_ptr());
        let msg = std::ffi::CStr::from_ptr(log_buf.as_ptr() as *const std::ffi::c_char)
            .to_string_lossy()
            .into_owned();
        log::error!("native game shader compile failed: {msg}");
    }
    shader
}

/// Deterministic hash for pixel noise.
fn noise(x: usize, y: usize, seed: u32) -> i32 {
    let mut h = (x as u32)
        .wrapping_mul(374_761_393)
        ^ (y as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h ^= h >> 13;
    h = h.wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0xff) as i32
}

fn jitter(rgb: [u8; 3], amount: i32, x: usize, y: usize, seed: u32) -> [u8; 3] {
    let d = (noise(x, y, seed) % (amount * 2 + 1)) - amount;
    let clamp = |v: i32| v.clamp(0, 255) as u8;
    [
        clamp(rgb[0] as i32 + d),
        clamp(rgb[1] as i32 + d),
        clamp(rgb[2] as i32 + d),
    ]
}

/// Builds a 16-layer, 16x16-pixel-per-layer block atlas in RGBA8.
fn atlas_pixels() -> Vec<u8> {
    let mut data = vec![0u8; ATLAS_W * ATLAS_H * 4];
    let mut put = |layer: usize, x: usize, y: usize, rgb: [u8; 3], a: u8| {
        let i = (y * ATLAS_W + layer * TILE + x) * 4;
        data[i] = rgb[0];
        data[i + 1] = rgb[1];
        data[i + 2] = rgb[2];
        data[i + 3] = a;
    };
    let stone = [130, 130, 134];
    let dirt = [134, 96, 67];
    let grass = [86, 158, 66];
    let sand = [219, 207, 158];
    let wood = [110, 82, 48];
    let leaves = [48, 110, 42];
    let water = [52, 104, 200];
    let bedrock = [70, 70, 74];
    let glass = [210, 230, 238];
    let planks = [172, 136, 86];

    for y in 0..TILE {
        for x in 0..TILE {
            // 0: unused checker
            put(0, x, y, if (x + y) % 2 == 0 { [200, 0, 200] } else { [20, 20, 20] }, 255);
            // 1: stone
            put(1, x, y, jitter(stone, 14, x, y, 1), 255);
            // 2: dirt
            put(2, x, y, jitter(dirt, 12, x, y, 2), 255);
            // 3: grass top
            put(3, x, y, jitter(grass, 14, x, y, 3), 255);
            // 4: grass side (grass fringe over dirt)
            let side = if y < 4 && noise(x, y, 4) % 3 != 0 {
                jitter(grass, 12, x, y, 4)
            } else if y < 5 && noise(x, y, 5) % 2 == 0 {
                jitter(grass, 10, x, y, 4)
            } else {
                jitter(dirt, 12, x, y, 2)
            };
            put(4, x, y, side, 255);
            // 5: sand
            put(5, x, y, jitter(sand, 10, x, y, 5), 255);
            // 6: wood side (vertical streaks)
            let streak = if x % 4 == 0 { -18 } else { 0 };
            let w = jitter(wood, 8, x, y, 6);
            put(6, x, y, [w[0].saturating_sub((-streak) as u8), w[1].saturating_sub((-streak) as u8), w[2].saturating_sub((-streak) as u8)], 255);
            // 7: wood top (rings)
            let dx = x as i32 - 8;
            let dy = y as i32 - 8;
            let ring = (dx * dx + dy * dy).isqrt() % 3;
            let w = jitter([152, 116, 72], 6, x, y, 7);
            if ring == 0 {
                put(7, x, y, jitter([110, 82, 48], 6, x, y, 8), 255);
            } else {
                put(7, x, y, w, 255);
            }
            // 8: leaves
            let leaf = jitter(leaves, 18, x, y, 8);
            put(8, x, y, leaf, 255);
            // 9: water
            put(9, x, y, jitter(water, 10, x, y, 9), 190);
            // 10: bedrock
            put(10, x, y, jitter(bedrock, 16, x, y, 10), 255);
            // 11: glass (border, mostly transparent)
            let border = x == 0 || y == 0 || x == 15 || y == 15;
            if border {
                put(11, x, y, glass, 255);
            } else {
                put(11, x, y, glass, 40);
            }
            // 12: cobblestone (blocky stones)
            let cell = ((x / 4) + (y / 4)) % 2;
            let base = if cell == 0 { [142, 142, 146] } else { [115, 115, 120] };
            put(12, x, y, jitter(base, 10, x, y, 12), 255);
            // 13: planks (horizontal lines)
            let plank = if y % 4 == 0 { [120, 92, 54] } else { planks };
            put(13, x, y, jitter(plank, 6, x, y, 13), 255);
            // 14, 15: unused checker
            for layer in 14..16 {
                put(layer, x, y, if (x + y) % 2 == 0 { [40, 40, 40] } else { [80, 0, 0] }, 255);
            }
        }
    }
    data
}

unsafe fn build_renderer() -> GlRenderer {
    let desktop = crate::egl::is_desktop();
    let vs = compile(
        GL_VERTEX_SHADER,
        if desktop { VS_GL } else { VS_ES },
    );
    let fs = compile(
        GL_FRAGMENT_SHADER,
        if desktop { FS_GL } else { FS_ES },
    );
    let program = glCreateProgram();
    glAttachShader(program, vs);
    glAttachShader(program, fs);
    glLinkProgram(program);
    let mut linked: i32 = 0;
    glGetProgramiv(program, GL_LINK_STATUS, &mut linked);
    glDeleteShader(vs);
    glDeleteShader(fs);
    if linked == 0 {
        log::error!("native game shader link failed");
    }
    let name = |s: &str| std::ffi::CString::new(s).unwrap();
    let attr = |s: &str| -> i32 {
        let c = name(s);
        glGetAttribLocation(program, c.as_ptr() as *const GLchar)
    };
    let uniform = |s: &str| -> i32 {
        let c = name(s);
        glGetUniformLocation(program, c.as_ptr() as *const GLchar)
    };

    let mut vao = 0;
    glGenVertexArrays(1, &mut vao);
    if vao != 0 {
        glBindVertexArray(vao);
    }

    let mut texture = 0;
    glGenTextures(1, &mut texture);
    glBindTexture(GL_TEXTURE_2D, texture);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    let pixels = atlas_pixels();
    glTexImage2D(
        GL_TEXTURE_2D,
        0,
        GL_RGBA as i32,
        ATLAS_W as i32,
        ATLAS_H as i32,
        0,
        GL_RGBA,
        GL_UNSIGNED_BYTE,
        pixels.as_ptr() as *const c_void,
    );
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_NEAREST as i32);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_NEAREST as i32);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);

    GlRenderer {
        program,
        attr_pos: attr("a_pos"),
        attr_normal: attr("a_normal"),
        attr_uv: attr("a_uv"),
        attr_layer: attr("a_layer"),
        uni_mvp: uniform("u_mvp"),
        uni_atlas: uniform("u_atlas"),
        uni_layers: uniform("u_layers"),
        vao,
        texture,
        ready: linked != 0 && program != 0 && texture != 0,
    }
}

unsafe fn rebuild_chunk(
    world: &World,
    cx: i32,
    cz: i32,
    meshes: &mut HashMap<(i32, i32), ChunkGpu>,
) -> bool {
    if world.chunk(cx, cz).is_none() {
        return false;
    }
    let mesh = mesh_chunk(world, cx, cz);
    let mut data: Vec<f32> = Vec::with_capacity(mesh.vertices.len() * 9);
    for v in &mesh.vertices {
        data.extend_from_slice(&v.pos);
        data.extend_from_slice(&v.normal);
        data.extend_from_slice(&v.uv);
        data.push(v.layer);
    }
    let bytes = (data.len() * std::mem::size_of::<f32>()) as isize;
    let ptr = if data.is_empty() {
        std::ptr::null()
    } else {
        data.as_ptr() as *const c_void
    };
    if let Some(gpu) = meshes.get_mut(&(cx, cz)) {
        glBindBuffer(GL_ARRAY_BUFFER, gpu.vbo);
        glBufferData(GL_ARRAY_BUFFER, bytes, ptr, GL_STATIC_DRAW);
        gpu.count = mesh.vertices.len() as i32;
    } else {
        let mut vbo = 0;
        glGenBuffers(1, &mut vbo);
        glBindBuffer(GL_ARRAY_BUFFER, vbo);
        glBufferData(GL_ARRAY_BUFFER, bytes, ptr, GL_STATIC_DRAW);
        meshes.insert(
            (cx, cz),
            ChunkGpu {
                vbo,
                count: mesh.vertices.len() as i32,
            },
        );
    }
    true
}

fn mark_dirty(dirty: &mut HashSet<(i32, i32)>, bx: i32, bz: i32) {
    let cx = bx.div_euclid(16);
    let cz = bz.div_euclid(16);
    dirty.insert((cx, cz));
    let lx = bx.rem_euclid(16);
    let lz = bz.rem_euclid(16);
    if lx == 0 {
        dirty.insert((cx - 1, cz));
    }
    if lx == 15 {
        dirty.insert((cx + 1, cz));
    }
    if lz == 0 {
        dirty.insert((cx, cz - 1));
    }
    if lz == 15 {
        dirty.insert((cx, cz + 1));
    }
}

unsafe fn draw_world(
    r: &GlRenderer,
    meshes: &HashMap<(i32, i32), ChunkGpu>,
    game: &Game,
    width: i32,
    height: i32,
) {
    glViewport(0, 0, width, height);
    glDepthMask(GL_TRUE);
    glEnable(GL_DEPTH_TEST);
    glDepthFunc(GL_LEQUAL);
    glEnable(GL_CULL_FACE);
    glCullFace(GL_BACK);
    glFrontFace(GL_CCW);
    glDisable(GL_BLEND);
    glClearColor(0.55, 0.72, 0.95, 1.0);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

    glUseProgram(r.program);
    if r.vao != 0 {
        glBindVertexArray(r.vao);
    }
    glActiveTexture(GL_TEXTURE0);
    glBindTexture(GL_TEXTURE_2D, r.texture);
    glUniform1i(r.uni_atlas, 0);
    glUniform1f(r.uni_layers, ATLAS_LAYERS as f32);

    let eye = game.player.eye_position();
    let target = eye + game.player.look_dir();
    let proj = Mat4::perspective(70f32.to_radians(), width as f32 / height as f32, 0.1, 400.0);
    let view = Mat4::look_at(eye, target, Vec3::UP);
    let mvp = proj.multiply(&view);
    glUniformMatrix4fv(
        r.uni_mvp,
        1,
        GL_FALSE,
        mvp.cols.as_ptr() as *const f32,
    );

    let stride = (9 * std::mem::size_of::<f32>()) as i32;
    for gpu in meshes.values() {
        if gpu.count <= 0 {
            continue;
        }
        glBindBuffer(GL_ARRAY_BUFFER, gpu.vbo);
        if r.attr_pos >= 0 {
            glEnableVertexAttribArray(r.attr_pos as u32);
            glVertexAttribPointer(r.attr_pos as u32, 3, GL_FLOAT, GL_FALSE, stride, std::ptr::null());
        }
        if r.attr_normal >= 0 {
            glEnableVertexAttribArray(r.attr_normal as u32);
            glVertexAttribPointer(
                r.attr_normal as u32,
                3,
                GL_FLOAT,
                GL_FALSE,
                stride,
                (3 * 4) as *const c_void,
            );
        }
        if r.attr_uv >= 0 {
            glEnableVertexAttribArray(r.attr_uv as u32);
            glVertexAttribPointer(
                r.attr_uv as u32,
                2,
                GL_FLOAT,
                GL_FALSE,
                stride,
                (6 * 4) as *const c_void,
            );
        }
        if r.attr_layer >= 0 {
            glEnableVertexAttribArray(r.attr_layer as u32);
            glVertexAttribPointer(
                r.attr_layer as u32,
                1,
                GL_FLOAT,
                GL_FALSE,
                stride,
                (8 * 4) as *const c_void,
            );
        }
        glDrawArrays(GL_TRIANGLES, 0, gpu.count);
    }
}

// ------------------------------------------------------------------ loop

fn run(radius: i32, world_path: Option<String>) {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(1337);
    let mut game = if let Some(path) = world_path.as_deref() {
        match Game::from_save(std::path::Path::new(path)) {
            Ok(game) => {
                log::info!("Rust oyunu dünya yükledi: {path}");
                game
            }
            Err(err) => {
                log::warn!("Dünya yüklenemedi, yeni dünya üretiliyor: {err}");
                Game::new(seed)
            }
        }
    } else {
        Game::new(seed)
    };
    let mut chunk_center = (
        game.player.position.x.floor() as i32 >> 4,
        game.player.position.z.floor() as i32 >> 4,
    );
    game.world.ensure_around(chunk_center.0, chunk_center.1, radius);

    let mut renderer: Option<GlRenderer> = None;
    let mut meshes: HashMap<(i32, i32), ChunkGpu> = HashMap::new();
    let mut dirty: HashSet<(i32, i32)> = HashSet::new();
    let mut announced = false;
    let mut last = Instant::now();

    while RUNNING.load(Ordering::SeqCst) {
        unsafe {
            if !crate::egl::ensure_current() || !crate::egl::is_ready() {
                std::thread::sleep(Duration::from_millis(16));
                continue;
            }
        }
        let (width, height) = crate::egl::size();
        if width <= 0 || height <= 0 {
            std::thread::sleep(Duration::from_millis(16));
            continue;
        }
        if renderer.is_none() {
            let r = unsafe { build_renderer() };
            if !r.ready {
                log::error!("native game renderer could not start");
                std::thread::sleep(Duration::from_millis(250));
                continue;
            }
            renderer = Some(r);
            dirty.insert((chunk_center.0, chunk_center.1));
        }

        let now = Instant::now();
        let dt = (now - last).as_secs_f32().min(0.05);
        last = now;

        // Drain touch input.
        let (input, break_req, place_req, selected) = {
            let mut guard = INPUT.lock().unwrap_or_else(|e| e.into_inner());
            match guard.as_mut() {
                Some(s) => {
                    let input = Input {
                        forward: s.forward,
                        strafe: s.strafe,
                        jump: s.jump,
                        sneak: s.sneak,
                        sprint: s.sprint,
                        look_dx: std::mem::take(&mut s.look_dx),
                        look_dy: std::mem::take(&mut s.look_dy),
                        break_block: false,
                        place_block: false,
                    };
                    let b = std::mem::take(&mut s.break_req);
                    let p = std::mem::take(&mut s.place_req);
                    (input, b, p, s.selected)
                }
                None => (Input::default(), false, false, 0),
            }
        };
        let selected_index = selected.min(HOTBAR.len() - 1);
        game.selected_block = HOTBAR[selected_index];
        SELECTED_SLOT.store(selected_index, Ordering::SeqCst);
        game.input = input;
        if break_req {
            if let Some([bx, _, bz]) = game.break_block() {
                mark_dirty(&mut dirty, bx, bz);
            }
        }
        if place_req {
            if let Some([bx, _, bz]) = game.place_block() {
                mark_dirty(&mut dirty, bx, bz);
            }
        }
        game.update(dt);

        // Load new chunks when the player crosses a chunk border.
        let now_center = (
            game.player.position.x.floor() as i32 >> 4,
            game.player.position.z.floor() as i32 >> 4,
        );
        if now_center != chunk_center {
            chunk_center = now_center;
            game.world.ensure_around(chunk_center.0, chunk_center.1, radius);
        }

        let r = renderer.as_ref().unwrap();
        unsafe {
            // Build missing or changed chunk meshes.
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    let key = (chunk_center.0 + dx, chunk_center.1 + dz);
                    if !meshes.contains_key(&key) {
                        rebuild_chunk(&game.world, key.0, key.1, &mut meshes);
                    }
                }
            }
            for key in dirty.drain() {
                rebuild_chunk(&game.world, key.0, key.1, &mut meshes);
            }

            draw_world(r, &meshes, &game, width, height);
            crate::overlay::draw(width, height);
            crate::egl::swap_buffers();
            let err = glGetError();
            if err != 0 && !announced {
                log::warn!("native game GL error after frame: {err:#x}");
            }
        }

        if !announced {
            announced = true;
            log::info!("Rust oyunu çalışıyor ({} chunk mesh)", meshes.len());
            crate::set_status("Rust oyunu çalışıyor", 1.0);
        }

        let frame = now.elapsed();
        if frame < Duration::from_millis(16) {
            std::thread::sleep(Duration::from_millis(16) - frame);
        }
    }
}
