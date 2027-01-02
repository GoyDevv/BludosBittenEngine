use crate::{ActionId, ActionState, ButtonState, GamepadButton, GamepadState};
use bbe_core::Vec2;
use std::collections::HashMap;

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum KeyCode {
    W,
    A,
    S,
    D,
    E,
    F,
    Q,
    R,
    C,
    G,
    I,
    M,
    Space,
    LeftShift,
    LeftControl,
    Tab,
    Escape,
    Enter,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    Digit1,
    Digit2,
    Digit3,
    Digit4,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Clone, Debug, Default)]
pub struct KeyboardState {
    keys: HashMap<KeyCode, ButtonState>,
}

impl KeyboardState {
    pub fn begin_frame(&mut self) {
        for state in self.keys.values_mut() {
            state.advance_frame();
        }
    }

    pub fn set_key(&mut self, key: KeyCode, pressed: bool) {
        self.keys.entry(key).or_default().set_pressed(pressed);
    }

    pub fn is_pressed(&self, key: KeyCode) -> bool {
        self.keys.get(&key).is_some_and(ButtonState::is_pressed)
    }

    pub fn just_pressed(&self, key: KeyCode) -> bool {
        self.keys.get(&key).is_some_and(ButtonState::just_pressed)
    }

    pub fn just_released(&self, key: KeyCode) -> bool {
        self.keys.get(&key).is_some_and(ButtonState::just_released)
    }

    pub fn clear(&mut self) {
        self.keys.clear();
    }
}

#[derive(Clone, Debug)]
pub struct MouseState {
    pub position: Vec2,
    pub delta: Vec2,
    pub scroll_delta: Vec2,
    pub pointer_locked: bool,
    pub sensitivity: f32,
    pub invert_y: bool,
    buttons: [ButtonState; 5],
}

impl Default for MouseState {
    fn default() -> Self {
        Self {
            position: Vec2::ZERO,
            delta: Vec2::ZERO,
            scroll_delta: Vec2::ZERO,
            pointer_locked: false,
            sensitivity: 1.0,
            invert_y: false,
            buttons: [ButtonState::default(); 5],
        }
    }
}

impl MouseState {
    fn button_index(button: MouseButton) -> usize {
        match button {
            MouseButton::Left => 0,
            MouseButton::Right => 1,
            MouseButton::Middle => 2,
            MouseButton::Back => 3,
            MouseButton::Forward => 4,
        }
    }

    pub fn begin_frame(&mut self) {
        self.delta = Vec2::ZERO;
        self.scroll_delta = Vec2::ZERO;
        for b in &mut self.buttons {
            b.advance_frame();
        }
    }

    pub fn push_relative_delta(&mut self, dx: f32, dy: f32) {
        if dx.is_finite() {
            self.delta.x += dx;
        }
        if dy.is_finite() {
            self.delta.y += dy;
        }
    }

    pub fn push_scroll(&mut self, dx: f32, dy: f32) {
        if dx.is_finite() {
            self.scroll_delta.x += dx;
        }
        if dy.is_finite() {
            self.scroll_delta.y += dy;
        }
    }

    pub fn look_delta(&self) -> Vec2 {
        let sens = if self.sensitivity.is_finite() {
            self.sensitivity.max(0.0)
        } else {
            1.0
        };
        let y_sign = if self.invert_y { -1.0 } else { 1.0 };
        Vec2::new(self.delta.x * sens, self.delta.y * sens * y_sign)
    }

    pub fn set_button(&mut self, button: MouseButton, pressed: bool) {
        self.buttons[Self::button_index(button)].set_pressed(pressed);
    }

    pub fn is_pressed(&self, button: MouseButton) -> bool {
        self.buttons[Self::button_index(button)].is_pressed()
    }

    pub fn just_pressed(&self, button: MouseButton) -> bool {
        self.buttons[Self::button_index(button)].just_pressed()
    }

    pub fn just_released(&self, button: MouseButton) -> bool {
        self.buttons[Self::button_index(button)].just_released()
    }

    pub fn clear(&mut self) {
        self.delta = Vec2::ZERO;
        self.scroll_delta = Vec2::ZERO;
        self.buttons = [ButtonState::default(); 5];
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum InputBinding {
    Key(KeyCode),
    Mouse(MouseButton),
    Gamepad(GamepadButton),
}

#[derive(Clone, Debug, Default)]
pub struct ActionMap {
    bindings: HashMap<ActionId, Vec<InputBinding>>,
}

impl ActionMap {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn bind(&mut self, action: ActionId, binding: InputBinding) {
        let list = self.bindings.entry(action).or_default();
        if !list.contains(&binding) {
            list.push(binding);
        }
    }

    pub fn rebind(&mut self, action: ActionId, bindings: Vec<InputBinding>) {
        self.bindings.insert(action, bindings);
    }

    pub fn clear_action(&mut self, action: ActionId) {
        self.bindings.remove(&action);
    }

    pub fn sync_actions(
        &self,
        keyboard: &KeyboardState,
        mouse: &MouseState,
        gamepad: &GamepadState,
        actions: &mut ActionState,
    ) {
        for (&action, list) in &self.bindings {
            let pressed = list.iter().any(|b| match *b {
                InputBinding::Key(k) => keyboard.is_pressed(k),
                InputBinding::Mouse(m) => mouse.is_pressed(m),
                InputBinding::Gamepad(g) => gamepad.is_pressed(g),
            });
            actions.set_pressed(action, pressed);
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct InputBuffer {
    timers: HashMap<ActionId, f32>,
}

impl InputBuffer {
    pub fn record(&mut self, action: ActionId, window_secs: f32) {
        if window_secs.is_finite() && window_secs > 0.0 {
            self.timers.insert(action, window_secs);
        }
    }

    pub fn tick(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.timers.retain(|_, remaining| {
            *remaining -= dt;
            *remaining > 0.0
        });
    }

    pub fn consume(&mut self, action: ActionId) -> bool {
        self.timers.remove(&action).is_some()
    }

    pub fn is_buffered(&self, action: ActionId) -> bool {
        self.timers.contains_key(&action)
    }

    pub fn clear(&mut self) {
        self.timers.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_map_rebinds_and_syncs_keyboard_and_mouse() {
        let mut kb = KeyboardState::default();
        let mut mouse = MouseState::default();
        let gp = GamepadState::default();
        let mut actions = ActionState::new();
        let mut map = ActionMap::new();
        let interact = ActionId(0);
        let flashlight = ActionId(1);
        map.bind(interact, InputBinding::Key(KeyCode::E));
        map.bind(flashlight, InputBinding::Mouse(MouseButton::Right));

        kb.set_key(KeyCode::E, true);
        mouse.set_button(MouseButton::Right, true);
        map.sync_actions(&kb, &mouse, &gp, &mut actions);
        assert!(actions.just_pressed(interact));
        assert!(actions.just_pressed(flashlight));

        mouse.push_relative_delta(12.0, -4.0);
        mouse.sensitivity = 0.5;
        mouse.invert_y = true;
        assert_eq!(mouse.look_delta(), Vec2::new(6.0, 2.0));
    }

    #[test]
    fn input_buffer_expires_and_consumes() {
        let mut buf = InputBuffer::default();
        let jump = ActionId(2);
        buf.record(jump, 0.15);
        buf.tick(0.05);
        assert!(buf.is_buffered(jump));
        assert!(buf.consume(jump));
        assert!(!buf.is_buffered(jump));
    }
}
