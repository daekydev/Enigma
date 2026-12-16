//! GLES overlay that draws the touch controls on top of the game frame.

use crate::gl::*;
use crate::touch::{self, Rect};
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct Vertex {
    x: f32,
    y: f32,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
}

struct Renderer {
    program: u32,
    attr_pos: i32,
    attr_color: i32,
    uniform_res: i32,
    vbo: u32,
    /// Core desktop GL refuses to draw without a bound vertex array.
    vao: u32,
    ready: bool,
}

static RENDERER: OnceLock<Renderer> = OnceLock::new();

const VERTEX_SHADER_ES: &str = concat!(
    "attribute vec2 a_pos;\n",
    "attribute vec4 a_color;\n",
    "uniform vec2 u_res;\n",
    "varying vec4 v_color;\n",
    "void main() {\n",
    "  vec2 ndc = vec2(a_pos.x / u_res.x * 2.0 - 1.0, 1.0 - a_pos.y / u_res.y * 2.0);\n",
    "  gl_Position = vec4(ndc, 0.0, 1.0);\n",
    "  v_color = a_color;\n",
    "}\n"
);

const FRAGMENT_SHADER_ES: &str = concat!(
    "precision mediump float;\n",
    "varying vec4 v_color;\n",
    "void main() { gl_FragColor = v_color; }\n"
);

// Desktop GLSL 1.50, used by the Zink (OpenGL core) backend.
const VERTEX_SHADER_GL: &str = concat!(
    "#version 150\n",
    "in vec2 a_pos;\n",
    "in vec4 a_color;\n",
    "uniform vec2 u_res;\n",
    "out vec4 v_color;\n",
    "void main() {\n",
    "  vec2 ndc = vec2(a_pos.x / u_res.x * 2.0 - 1.0, 1.0 - a_pos.y / u_res.y * 2.0);\n",
    "  gl_Position = vec4(ndc, 0.0, 1.0);\n",
    "  v_color = a_color;\n",
    "}\n"
);

const FRAGMENT_SHADER_GL: &str = concat!(
    "#version 150\n",
    "in vec4 v_color;\n",
    "out vec4 frag_color;\n",
    "void main() { frag_color = v_color; }\n"
);

fn renderer() -> &'static Renderer {
    RENDERER.get_or_init(|| unsafe { build() })
}

unsafe fn compile(kind: u32, source: &str) -> u32 {
    let shader = glCreateShader(kind);
    let c_source = std::ffi::CString::new(source).unwrap();
    let ptr = c_source.as_ptr() as *const GLchar;
    glShaderSource(shader, 1, &ptr, std::ptr::null());
    glCompileShader(shader);
    let mut ok: i32 = 0;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &mut ok);
    if ok == 0 {
        let mut log = [0 as GLchar; 512];
        glGetShaderInfoLog(shader, 512, std::ptr::null_mut(), log.as_mut_ptr());
        let msg = std::ffi::CStr::from_ptr(log.as_ptr() as *const std::ffi::c_char)
            .to_string_lossy()
            .to_string();
        log::error!("overlay shader compile failed: {msg}");
    }
    shader
}

unsafe fn build() -> Renderer {
    let desktop = crate::egl::is_desktop();
    let vs = compile(
        GL_VERTEX_SHADER,
        if desktop { VERTEX_SHADER_GL } else { VERTEX_SHADER_ES },
    );
    let fs = compile(
        GL_FRAGMENT_SHADER,
        if desktop { FRAGMENT_SHADER_GL } else { FRAGMENT_SHADER_ES },
    );
    let program = glCreateProgram();
    glAttachShader(program, vs);
    glAttachShader(program, fs);
    glLinkProgram(program);
    let mut ok: i32 = 0;
    glGetProgramiv(program, GL_LINK_STATUS, &mut ok);
    glDeleteShader(vs);
    glDeleteShader(fs);
    if ok == 0 {
        log::error!("overlay program link failed");
    }
    let name_pos = std::ffi::CString::new("a_pos").unwrap();
    let name_color = std::ffi::CString::new("a_color").unwrap();
    let name_res = std::ffi::CString::new("u_res").unwrap();
    let attr_pos = glGetAttribLocation(program, name_pos.as_ptr() as *const GLchar);
    let attr_color = glGetAttribLocation(program, name_color.as_ptr() as *const GLchar);
    let uniform_res = glGetUniformLocation(program, name_res.as_ptr() as *const GLchar);
    let mut vbo = 0;
    glGenBuffers(1, &mut vbo);
    let mut vao = 0;
    glGenVertexArrays(1, &mut vao);
    if vao != 0 {
        glBindVertexArray(vao);
    }
    Renderer {
        program,
        attr_pos,
        attr_color,
        uniform_res,
        vbo,
        vao,
        ready: ok != 0 && vbo != 0,
    }
}

struct Mesh {
    vertices: Vec<Vertex>,
}

impl Mesh {
    fn new() -> Self {
        Self {
            vertices: Vec::with_capacity(2048),
        }
    }

    fn quad(&mut self, rect: Rect, color: [f32; 4]) {
        let (x0, y0) = (rect.x, rect.y);
        let (x1, y1) = (rect.x + rect.w, rect.y + rect.h);
        let v = |x: f32, y: f32| Vertex {
            x,
            y,
            r: color[0],
            g: color[1],
            b: color[2],
            a: color[3],
        };
        self.vertices.extend([
            v(x0, y0),
            v(x1, y0),
            v(x1, y1),
            v(x0, y0),
            v(x1, y1),
            v(x0, y1),
        ]);
    }

    fn ring(&mut self, cx: f32, cy: f32, radius: f32, color: [f32; 4], segments: usize) {
        let inner = radius * 0.82;
        for i in 0..segments {
            let a0 = i as f32 / segments as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segments as f32 * std::f32::consts::TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let p = |r: f32, s: f32, c: f32| Vertex {
                x: cx + c * r,
                y: cy + s * r,
                r: color[0],
                g: color[1],
                b: color[2],
                a: color[3],
            };
            self.vertices.extend([
                p(inner, s0, c0),
                p(radius, s0, c0),
                p(radius, s1, c1),
                p(inner, s0, c0),
                p(radius, s1, c1),
                p(inner, s1, c1),
            ]);
        }
    }

    fn disc(&mut self, cx: f32, cy: f32, radius: f32, color: [f32; 4], segments: usize) {
        for i in 0..segments {
            let a0 = i as f32 / segments as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / segments as f32 * std::f32::consts::TAU;
            let (s0, c0) = a0.sin_cos();
            let (s1, c1) = a1.sin_cos();
            let center = Vertex {
                x: cx,
                y: cy,
                r: color[0],
                g: color[1],
                b: color[2],
                a: color[3],
            };
            self.vertices.extend([
                center,
                Vertex {
                    x: cx + c0 * radius,
                    y: cy + s0 * radius,
                    ..center
                },
                Vertex {
                    x: cx + c1 * radius,
                    y: cy + s1 * radius,
                    ..center
                },
            ]);
        }
    }
}

thread_local! {
    // One buffer per thread: the overlay redraws every frame, so allocating a
    // fresh mesh each time would hand the phone's allocator a lot of garbage.
    static MESH: RefCell<Mesh> = RefCell::new(Mesh::new());
}

/// Draws the overlay. Called from `glfwSwapBuffers` on the game thread.
pub unsafe fn draw(width: i32, height: i32) {
    if width <= 0 || height <= 0 || !touch::enabled() {
        return;
    }
    let r = renderer();
    if !r.ready {
        return;
    }
    let layout = touch::layout(width, height);
    let alpha = touch::opacity();
    let base = [1.0, 1.0, 1.0, 0.16 * alpha];
    let glyph = [1.0, 1.0, 1.0, 0.42 * alpha];
    let accent = [0.34, 0.78, 0.55, 0.55 * alpha];
    let slot = [0.05, 0.05, 0.06, 0.30 * alpha];

    MESH.with(|cell| {
        let mut buffer = cell.borrow_mut();
        buffer.vertices.clear();
        let mut mesh = Mesh {
            vertices: std::mem::take(&mut buffer.vertices),
        };

    // Stick.
    let (scx, scy) = layout.stick_base.center();
    mesh.ring(scx, scy, layout.stick_base.radius(), base, 40);
    let (ox, oy) = touch::stick_offset();
    let knob_x = scx + ox * layout.stick_base.radius() * 0.6;
    let knob_y = scy + oy * layout.stick_base.radius() * 0.6;
    mesh.disc(knob_x, knob_y, layout.stick_base.radius() * 0.42, accent, 28);

    // Buttons.
    for (control, rect) in &layout.buttons {
        let radius = rect.radius();
        if radius < 2.0 {
            continue;
        }
        let (cx, cy) = rect.center();
        mesh.disc(cx, cy, radius, base, 28);
        mesh.ring(cx, cy, radius * 0.72, glyph, 20);
        let _ = control;
    }

    // Hotbar.
    for rect in &layout.hotbar {
        mesh.quad(*rect, slot);
    }
    mesh.quad(layout.hotbar_center, slot);

    // Highlight the selected hotbar slot.
    let selected = crate::game::selected_hotbar();
    if selected < layout.hotbar.len() {
        let rect = layout.hotbar[selected];
        mesh.quad(rect, [0.34, 0.78, 0.55, 0.35 * alpha]);
    }

    // Crosshair.
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let t = (height as f32 * 0.004).max(1.0);
    let len = t * 4.0;
    let cross = [1.0, 1.0, 1.0, 0.5 * alpha];
    mesh.quad(
        Rect {
            x: cx - len,
            y: cy - t * 0.5,
            w: len * 2.0,
            h: t,
        },
        cross,
    );
    mesh.quad(
        Rect {
            x: cx - t * 0.5,
            y: cy - len,
            w: t,
            h: len * 2.0,
        },
        cross,
    );

    draw_mesh(r, &mesh, width, height);
        buffer.vertices = std::mem::take(&mut mesh.vertices);
    });
}

unsafe fn draw_mesh(r: &Renderer, mesh: &Mesh, width: i32, height: i32) {
    if mesh.vertices.is_empty() {
        return;
    }
    glUseProgram(r.program);
    if r.vao != 0 {
        glBindVertexArray(r.vao);
    }
    glBindBuffer(GL_ARRAY_BUFFER, r.vbo);
    glBufferData(
        GL_ARRAY_BUFFER,
        (mesh.vertices.len() * std::mem::size_of::<Vertex>()) as isize,
        mesh.vertices.as_ptr() as *const c_void,
        GL_DYNAMIC_DRAW,
    );
    let stride = std::mem::size_of::<Vertex>() as i32;
    glEnableVertexAttribArray(r.attr_pos as u32);
    glVertexAttribPointer(
        r.attr_pos as u32,
        2,
        GL_FLOAT,
        GL_FALSE,
        stride,
        std::ptr::null(),
    );
    if r.attr_color >= 0 {
        glEnableVertexAttribArray(r.attr_color as u32);
        glVertexAttribPointer(
            r.attr_color as u32,
            4,
            GL_FLOAT,
            GL_FALSE,
            stride,
            (2 * std::mem::size_of::<f32>()) as *const c_void,
        );
    }
    glUniform2f(r.uniform_res, width as f32, height as f32);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_CULL_FACE);
    glDisable(GL_SCISSOR_TEST);
    glDepthMask(GL_FALSE as GLboolean);
    glEnable(GL_BLEND);
    glBlendFunc(GL_SRC_ALPHA, GL_ONE_MINUS_SRC_ALPHA);
    glViewport(0, 0, width, height);
    glDrawArrays(GL_TRIANGLES, 0, mesh.vertices.len() as i32);
    glDepthMask(GL_TRUE as GLboolean);
}
