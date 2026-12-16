//! Platform-independent input state. The Android touch layer and desktop
//! keyboard/mouse layer both fill this; the game core only reads it.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    /// -1 (back) .. 1 (forward).
    pub forward: f32,
    /// -1 (left) .. 1 (right).
    pub strafe: f32,
    pub jump: bool,
    pub sneak: bool,
    pub sprint: bool,
    /// Look delta in pixels for the current update.
    pub look_dx: f32,
    pub look_dy: f32,
    /// Edge-triggered actions, cleared by the game after it handles them.
    pub break_block: bool,
    pub place_block: bool,
}

impl Input {
    pub fn clear_look(&mut self) {
        self.look_dx = 0.0;
        self.look_dy = 0.0;
    }
}
