//! Touch controls: layout, hit testing and mapping to GLFW input events.
//!
//! The layout is Bedrock-like: a virtual stick on the left, look-drag on the
//! right and round action buttons around the thumb. Nothing here is copied
//! from another launcher.

use crate::glfw::{self, Event};
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

// GLFW key codes.
pub const KEY_SPACE: i32 = 32;
pub const KEY_E: i32 = 69;
pub const KEY_Q: i32 = 81;
pub const KEY_W: i32 = 87;
pub const KEY_A: i32 = 65;
pub const KEY_S: i32 = 83;
pub const KEY_D: i32 = 68;
pub const KEY_ESC: i32 = 256;
pub const KEY_LEFT_SHIFT: i32 = 340;
pub const KEY_LEFT_CONTROL: i32 = 341;
pub const KEY_F5: i32 = 294;
pub const KEY_1: i32 = 49;

pub const MOUSE_LEFT: i32 = 0;
pub const MOUSE_RIGHT: i32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Jump,
    Sneak,
    Sprint,
    Attack,
    Use,
    Inventory,
    Drop,
    Escape,
    Perspective,
    Hotbar(u8),
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }
    pub fn radius(&self) -> f32 {
        self.w.min(self.h) * 0.5
    }
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

#[derive(Debug, Clone)]
pub struct Layout {
    pub stick_base: Rect,
    pub buttons: Vec<(Control, Rect)>,
    pub hotbar: Vec<Rect>,
    pub hotbar_center: Rect,
    /// Screen regions that do not start a joystick or a look drag.
    pub look_area_left: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Role {
    Stick,
    Look,
    Button(usize),
    Idle,
}

struct Pointer {
    role: Role,
    start: (f32, f32),
    pos: (f32, f32),
    /// Last absolute cursor position when the pointer acts as a mouse.
    cursor_start: Option<(f64, f64)>,
}

struct TouchState {
    layout: Option<Layout>,
    pointers: HashMap<i32, Pointer>,
    stick: (f32, f32),
    scale: f32,
    opacity: f32,
    enabled: bool,
}

static TOUCH: OnceLock<Mutex<TouchState>> = OnceLock::new();

fn state() -> &'static Mutex<TouchState> {
    TOUCH.get_or_init(|| {
        Mutex::new(TouchState {
            layout: None,
            pointers: HashMap::new(),
            stick: (0.0, 0.0),
            scale: 1.0,
            opacity: 0.55,
            enabled: true,
        })
    })
}

pub fn configure(scale: f32, opacity: f32) {
    let mut s = state().lock().unwrap();
    s.scale = scale.clamp(0.6, 2.0);
    s.opacity = opacity.clamp(0.1, 1.0);
    s.layout = None;
}

pub fn opacity() -> f32 {
    state().lock().unwrap().opacity
}

pub fn set_enabled(enabled: bool) {
    state().lock().unwrap().enabled = enabled;
}

/// False when the player hid the controls; the overlay then draws nothing.
pub fn enabled() -> bool {
    state().lock().unwrap().enabled
}

pub fn stick_offset() -> (f32, f32) {
    state().lock().unwrap().stick
}

/// Builds (and caches) the control layout for a screen size.
pub fn layout(width: i32, height: i32) -> Layout {
    let mut s = state().lock().unwrap();
    if let Some(layout) = &s.layout {
        return layout.clone();
    }
    let w = width as f32;
    let h = height as f32;
    let unit = h.min(w);
    let scale = s.scale;
    let size = unit * 0.085 * scale;
    let gap = unit * 0.012;
    let margin = unit * 0.05;

    let stick_radius = size * 1.55;
    let stick_base = Rect {
        x: margin,
        y: h - margin - stick_radius * 2.0,
        w: stick_radius * 2.0,
        h: stick_radius * 2.0,
    };

    let mut buttons: Vec<(Control, Rect)> = Vec::new();
    let mut push = |control: Control, cx: f32, cy: f32, factor: f32| {
        let side = size * factor;
        buttons.push((
            control,
            Rect {
                x: cx - side * 0.5,
                y: cy - side * 0.5,
                w: side,
                h: side,
            },
        ));
    };

    // Right thumb cluster.
    let rx = w - margin - size * 0.5;
    let ry = h - margin - size * 0.5;
    push(Control::Attack, rx - size * 1.15, ry, 1.35);
    push(Control::Jump, rx, ry - size * 1.15, 1.2);
    push(Control::Use, rx, ry - size * 2.55, 1.0);
    push(Control::Sneak, rx - size * 1.25, ry - size * 2.3, 0.9);
    push(Control::Sprint, rx - size * 2.4, ry - size * 0.2, 0.9);
    push(Control::Inventory, rx - size * 2.6, ry - size * 1.9, 0.85);
    push(Control::Drop, rx - size * 2.9, ry - size * 3.4, 0.75);
    push(Control::Perspective, w - margin - size * 0.35, margin + size * 0.4, 0.7);
    push(Control::Escape, margin + size * 0.35 + gap, margin + size * 0.4, 0.7);

    // Hotbar strip above the thumb clusters.
    let slot = size * 0.78;
    let hotbar_width = slot * 9.0 + gap * 8.0;
    let hotbar_x = (w - hotbar_width) * 0.5;
    let hotbar_y = h - margin - slot - size * 0.2;
    let mut hotbar = Vec::new();
    for i in 0..9 {
        hotbar.push(Rect {
            x: hotbar_x + i as f32 * (slot + gap),
            y: hotbar_y,
            w: slot,
            h: slot,
        });
    }
    let hotbar_center = Rect {
        x: (w - size) * 0.5,
        y: hotbar_y - gap - size,
        w: size,
        h: size,
    };
    push(Control::Drop, hotbar_center.x + hotbar_center.w * 0.5, hotbar_center.y + hotbar_center.h * 0.5, 0.001);

    let layout = Layout {
        stick_base,
        buttons,
        hotbar,
        hotbar_center,
        look_area_left: stick_base.x + stick_base.w + margin,
    };
    s.layout = Some(layout.clone());
    layout
}

pub fn invalidate_layout() {
    state().lock().unwrap().layout = None;
}

/// Handles a batch of pointers from Android. `action` uses MotionEvent values.
pub fn on_touch(action: i32, ids: &[i32], xs: &[f32], ys: &[f32], width: i32, height: i32) {
    let mut s = state().lock().unwrap();
    if !s.enabled {
        return;
    }
    if s.layout.is_none() {
        drop(s);
        layout(width, height);
        s = state().lock().unwrap();
    }
    let layout = s.layout.clone().unwrap();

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
                if let Some(index) = layout.buttons.iter().position(|(c, r)| {
                    !matches!(c, Control::Drop) && r.contains(x, y)
                }) {
                    role = Role::Button(index);
                    press(&layout.buttons[index].0, true);
                } else if let Some(index) = layout
                    .hotbar
                    .iter()
                    .position(|r| r.contains(x, y) && r.w > 2.0)
                {
                    press_key(KEY_1 + index as i32, true);
                    press_key(KEY_1 + index as i32, false);
                } else if layout.stick_base.contains(x, y) {
                    role = Role::Stick;
                    s.stick = (0.0, 0.0);
                } else {
                    role = Role::Look;
                }
                let cursor_start = if role == Role::Look {
                    Some(glfw::cursor_pos())
                } else {
                    None
                };
                s.pointers.insert(
                    *id,
                    Pointer {
                        role,
                        start: (x, y),
                        pos: (x, y),
                        cursor_start,
                    },
                );
            }
            ACTION_MOVE => {
                let Some(p) = s.pointers.get_mut(id) else { continue };
                let (dx, dy) = (x - p.pos.0, y - p.pos.1);
                p.pos = (x, y);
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
                        s.stick = (ox, oy);
                        apply_stick(ox, oy);
                    }
                    Role::Look => {
                        let sens = 1.0;
                        if glfw::cursor_disabled() {
                            let (mut vx, mut vy) = glfw::cursor_pos();
                            vx += dx as f64 * sens;
                            vy += dy as f64 * sens;
                            glfw::push_event(Event::Cursor(vx, vy));
                        } else if let Some(start) = p.cursor_start {
                            let (w, h) = glfw::window_size();
                            let nx = start.0 + (x - p.start.0) as f64 * 1.0;
                            let ny = start.1 + (y - p.start.1) as f64 * 1.0;
                            let nx = nx.clamp(0.0, w as f64);
                            let ny = ny.clamp(0.0, h as f64);
                            glfw::push_event(Event::Cursor(nx, ny));
                        }
                    }
                    Role::Button(index) => {
                        // Dragging off a button releases it.
                        if !layout.buttons[index].1.contains(x, y) {
                            press(&layout.buttons[index].0, false);
                            p.role = Role::Idle;
                        }
                    }
                    Role::Idle => {}
                }
            }
            ACTION_UP | ACTION_POINTER_UP | ACTION_CANCEL => {
                let Some(p) = s.pointers.remove(id) else { continue };
                match p.role {
                    Role::Stick => {
                        s.stick = (0.0, 0.0);
                        apply_stick(0.0, 0.0);
                    }
                    Role::Button(index) => press(&layout.buttons[index].0, false),
                    Role::Look => {
                        let moved = (p.pos.0 - p.start.0).abs() + (p.pos.1 - p.start.1).abs();
                        if !glfw::cursor_disabled() && moved < 24.0 {
                            // Tap in a menu: move the pointer there and click.
                            glfw::push_event(Event::Cursor(p.pos.0 as f64, p.pos.1 as f64));
                            press_mouse(MOUSE_LEFT, true);
                            press_mouse(MOUSE_LEFT, false);
                        }
                    }
                    Role::Idle => {}
                }
            }
            _ => {}
        }
    }
}

fn apply_stick(ox: f32, oy: f32) {
    let dead = 0.22;
    let forward = oy < -dead;
    let back = oy > dead;
    let left = ox < -dead;
    let right = ox > dead;
    press_key(KEY_W, forward);
    press_key(KEY_S, back);
    press_key(KEY_A, left);
    press_key(KEY_D, right);
    // Push the stick far to sprint, like Bedrock's stick sprint.
    let fast = (ox * ox + oy * oy).sqrt() > 0.92 && forward;
    press_key(KEY_LEFT_CONTROL, fast);
}

fn press(control: &Control, down: bool) {
    match control {
        Control::Jump => press_key(KEY_SPACE, down),
        Control::Sneak => press_key(KEY_LEFT_SHIFT, down),
        Control::Sprint => press_key(KEY_LEFT_CONTROL, down),
        Control::Attack => press_mouse(MOUSE_LEFT, down),
        Control::Use => press_mouse(MOUSE_RIGHT, down),
        Control::Inventory => tap_key(KEY_E, down),
        Control::Drop => tap_key(KEY_Q, down),
        Control::Escape => tap_key(KEY_ESC, down),
        Control::Perspective => tap_key(KEY_F5, down),
        Control::Hotbar(index) => tap_key(KEY_1 + *index as i32, down),
    }
}

fn tap_key(key: i32, down: bool) {
    press_key(key, down);
    if down {
        press_key(key, false);
    }
}

fn press_key(key: i32, down: bool) {
    glfw::push_event(Event::Key(key, 0, if down { 1 } else { 0 }, 0));
}

fn press_mouse(button: i32, down: bool) {
    glfw::push_event(Event::MouseButton(button, if down { 1 } else { 0 }, 0));
}
