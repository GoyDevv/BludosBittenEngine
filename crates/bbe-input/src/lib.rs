#![deny(warnings)]

pub mod mapping;
pub use mapping::{ActionMap, InputBinding, InputBuffer, KeyCode, KeyboardState, MouseButton, MouseState};

use bbe_core::Vec2;

pub const MAX_TOUCHES: usize = 10;
pub const MAX_ACTIONS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TouchPhase {
    Began,
    Moved,
    Stationary,
    Ended,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TouchPoint {
    pub id: u64,
    pub position: Vec2,
    pub start_position: Vec2,
    pub delta: Vec2,
    pub phase: TouchPhase,
}

#[derive(Debug, Clone)]
pub struct TouchTracker {
    slots: [Option<TouchPoint>; MAX_TOUCHES],
}

impl Default for TouchTracker {
    fn default() -> Self {
        Self {
            slots: [None; MAX_TOUCHES],
        }
    }
}

impl TouchTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_frame(&mut self) {
        for slot in &mut self.slots {
            if let Some(touch) = slot {
                match touch.phase {
                    TouchPhase::Ended | TouchPhase::Cancelled => {
                        *slot = None;
                    }
                    TouchPhase::Began | TouchPhase::Moved | TouchPhase::Stationary => {
                        touch.phase = TouchPhase::Stationary;
                        touch.delta = Vec2::ZERO;
                    }
                }
            }
        }
    }

    pub fn on_touch_down(&mut self, id: u64, position: Vec2) -> bool {
        if let Some(existing) = self.slots.iter_mut().flatten().find(|t| t.id == id) {
            existing.delta = position - existing.position;
            existing.position = position;
            existing.start_position = position;
            existing.phase = TouchPhase::Began;
            return true;
        }
        if let Some(empty) = self.slots.iter_mut().find(|s| s.is_none()) {
            *empty = Some(TouchPoint {
                id,
                position,
                start_position: position,
                delta: Vec2::ZERO,
                phase: TouchPhase::Began,
            });
            true
        } else {
            false
        }
    }

    pub fn on_touch_move(&mut self, id: u64, position: Vec2) -> bool {
        if let Some(touch) = self.slots.iter_mut().flatten().find(|t| t.id == id) {
            touch.delta += position - touch.position;
            touch.position = position;
            if touch.phase != TouchPhase::Began {
                touch.phase = TouchPhase::Moved;
            }
            true
        } else {
            false
        }
    }

    pub fn on_touch_up(&mut self, id: u64, position: Vec2) -> bool {
        if let Some(touch) = self.slots.iter_mut().flatten().find(|t| t.id == id) {
            touch.delta += position - touch.position;
            touch.position = position;
            touch.phase = TouchPhase::Ended;
            true
        } else {
            false
        }
    }

    pub fn on_touch_cancel(&mut self, id: u64) -> bool {
        if let Some(touch) = self.slots.iter_mut().flatten().find(|t| t.id == id) {
            touch.phase = TouchPhase::Cancelled;
            true
        } else {
            false
        }
    }

    pub fn get(&self, id: u64) -> Option<&TouchPoint> {
        self.slots.iter().flatten().find(|t| t.id == id)
    }

    pub fn active_touches(&self) -> impl Iterator<Item = &TouchPoint> {
        self.slots.iter().flatten()
    }

    pub fn active_count(&self) -> usize {
        self.slots.iter().filter(|s| s.is_some()).count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VirtualStick {
    touch_id: Option<u64>,
    origin: Vec2,
    max_radius: f32,
    deadzone: f32,
    value: Vec2,
}

impl VirtualStick {
    pub fn new(max_radius: f32, deadzone: f32) -> Self {
        assert!(max_radius > 0.0 && max_radius.is_finite());
        assert!((0.0..1.0).contains(&deadzone));
        Self {
            touch_id: None,
            origin: Vec2::ZERO,
            max_radius,
            deadzone,
            value: Vec2::ZERO,
        }
    }

    pub fn bind_touch(&mut self, touch_id: u64, origin: Vec2) {
        self.touch_id = Some(touch_id);
        self.origin = origin;
        self.value = Vec2::ZERO;
    }

    pub fn update_touch(&mut self, touch_id: u64, position: Vec2) -> bool {
        if self.touch_id != Some(touch_id) {
            return false;
        }
        let raw = (position - self.origin) / self.max_radius;
        self.value = normalize_stick_deadzone(raw, self.deadzone, 0.0);
        true
    }

    pub fn release_touch(&mut self, touch_id: u64) -> bool {
        if self.touch_id == Some(touch_id) {
            self.touch_id = None;
            self.value = Vec2::ZERO;
            true
        } else {
            false
        }
    }

    pub fn value(&self) -> Vec2 {
        self.value
    }

    pub fn origin(&self) -> Vec2 {
        self.origin
    }

    pub fn touch_id(&self) -> Option<u64> {
        self.touch_id
    }

    pub fn is_active(&self) -> bool {
        self.touch_id.is_some()
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ButtonState {
    pressed: bool,
    was_pressed: bool,
}

impl ButtonState {
    pub fn set_pressed(&mut self, pressed: bool) {
        self.pressed = pressed;
    }

    pub fn advance_frame(&mut self) {
        self.was_pressed = self.pressed;
    }

    pub fn is_pressed(&self) -> bool {
        self.pressed
    }

    pub fn just_pressed(&self) -> bool {
        self.pressed && !self.was_pressed
    }

    pub fn just_released(&self) -> bool {
        !self.pressed && self.was_pressed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActionId(pub usize);

#[derive(Debug, Clone)]
pub struct ActionState {
    buttons: [ButtonState; MAX_ACTIONS],
}

impl Default for ActionState {
    fn default() -> Self {
        Self {
            buttons: [ButtonState::default(); MAX_ACTIONS],
        }
    }
}

impl ActionState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_frame(&mut self) {
        for button in &mut self.buttons {
            button.advance_frame();
        }
    }

    pub fn set_pressed(&mut self, action: ActionId, pressed: bool) {
        if let Some(button) = self.buttons.get_mut(action.0) {
            button.set_pressed(pressed);
        }
    }

    pub fn is_pressed(&self, action: ActionId) -> bool {
        self.buttons
            .get(action.0)
            .map_or(false, ButtonState::is_pressed)
    }

    pub fn just_pressed(&self, action: ActionId) -> bool {
        self.buttons
            .get(action.0)
            .map_or(false, ButtonState::just_pressed)
    }

    pub fn just_released(&self, action: ActionId) -> bool {
        self.buttons
            .get(action.0)
            .map_or(false, ButtonState::just_released)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum GamepadAxis {
    LeftX = 0,
    LeftY = 1,
    RightX = 2,
    RightY = 3,
    LeftTrigger = 4,
    RightTrigger = 5,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum GamepadButton {
    South = 0,
    East = 1,
    West = 2,
    North = 3,
    LeftBumper = 4,
    RightBumper = 5,
    Start = 6,
    Select = 7,
    LeftStick = 8,
    RightStick = 9,
    DPadUp = 10,
    DPadDown = 11,
    DPadLeft = 12,
    DPadRight = 13,
}

pub fn normalize_axis_deadzone(raw: f32, deadzone: f32) -> f32 {
    if !raw.is_finite() {
        return 0.0;
    }
    let dz = deadzone.clamp(0.0, 0.99);
    let clamped = raw.clamp(-1.0, 1.0);
    let mag = clamped.abs();
    if mag <= dz {
        0.0
    } else {
        ((mag - dz) / (1.0 - dz)).clamp(0.0, 1.0) * clamped.signum()
    }
}

pub fn normalize_stick_deadzone(raw: Vec2, inner_deadzone: f32, outer_deadzone: f32) -> Vec2 {
    if !raw.x.is_finite() || !raw.y.is_finite() {
        return Vec2::ZERO;
    }
    let inner = inner_deadzone.clamp(0.0, 0.95);
    let outer = outer_deadzone.clamp(0.0, 0.5);
    let max_mag = (1.0 - outer).max(inner + 1e-4);
    let mag = raw.length();
    if mag <= inner {
        return Vec2::ZERO;
    }
    let scaled = ((mag - inner) / (max_mag - inner)).clamp(0.0, 1.0);
    (raw / mag) * scaled
}

#[derive(Debug, Clone)]
pub struct GamepadState {
    raw_axes: [f32; 6],
    buttons: [ButtonState; 14],
    stick_deadzone: f32,
    trigger_deadzone: f32,
}

impl Default for GamepadState {
    fn default() -> Self {
        Self {
            raw_axes: [0.0; 6],
            buttons: [ButtonState::default(); 14],
            stick_deadzone: 0.15,
            trigger_deadzone: 0.05,
        }
    }
}

impl GamepadState {
    pub fn new(stick_deadzone: f32, trigger_deadzone: f32) -> Self {
        Self {
            raw_axes: [0.0; 6],
            buttons: [ButtonState::default(); 14],
            stick_deadzone: stick_deadzone.clamp(0.0, 0.95),
            trigger_deadzone: trigger_deadzone.clamp(0.0, 0.95),
        }
    }

    pub fn begin_frame(&mut self) {
        for button in &mut self.buttons {
            button.advance_frame();
        }
    }

    pub fn set_axis(&mut self, axis: GamepadAxis, value: f32) {
        self.raw_axes[axis as usize] = value;
    }

    pub fn set_button(&mut self, button: GamepadButton, pressed: bool) {
        self.buttons[button as usize].set_pressed(pressed);
    }

    pub fn axis(&self, axis: GamepadAxis) -> f32 {
        let dz = match axis {
            GamepadAxis::LeftTrigger | GamepadAxis::RightTrigger => self.trigger_deadzone,
            _ => self.stick_deadzone,
        };
        normalize_axis_deadzone(self.raw_axes[axis as usize], dz)
    }

    pub fn left_stick(&self) -> Vec2 {
        normalize_stick_deadzone(
            Vec2::new(
                self.raw_axes[GamepadAxis::LeftX as usize],
                self.raw_axes[GamepadAxis::LeftY as usize],
            ),
            self.stick_deadzone,
            0.0,
        )
    }

    pub fn right_stick(&self) -> Vec2 {
        normalize_stick_deadzone(
            Vec2::new(
                self.raw_axes[GamepadAxis::RightX as usize],
                self.raw_axes[GamepadAxis::RightY as usize],
            ),
            self.stick_deadzone,
            0.0,
        )
    }

    pub fn is_pressed(&self, button: GamepadButton) -> bool {
        self.buttons[button as usize].is_pressed()
    }

    pub fn just_pressed(&self, button: GamepadButton) -> bool {
        self.buttons[button as usize].just_pressed()
    }

    pub fn just_released(&self, button: GamepadButton) -> bool {
        self.buttons[button as usize].just_released()
    }
}

#[derive(Debug, Clone)]
pub struct InputState {
    pub touches: TouchTracker,
    pub move_stick: VirtualStick,
    pub look_stick: VirtualStick,
    pub actions: ActionState,
    pub gamepad: GamepadState,
    pub keyboard: KeyboardState,
    pub mouse: MouseState,
    pub action_map: ActionMap,
    pub buffer: InputBuffer,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            touches: TouchTracker::new(),
            move_stick: VirtualStick::new(120.0, 0.12),
            look_stick: VirtualStick::new(120.0, 0.12),
            actions: ActionState::new(),
            gamepad: GamepadState::default(),
            keyboard: KeyboardState::default(),
            mouse: MouseState::default(),
            action_map: ActionMap::new(),
            buffer: InputBuffer::default(),
        }
    }
}

impl InputState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn begin_frame(&mut self) {
        self.touches.begin_frame();
        self.actions.begin_frame();
        self.gamepad.begin_frame();
        self.keyboard.begin_frame();
        self.mouse.begin_frame();
    }

    pub fn sync_mapped_actions(&mut self) {
        self.action_map
            .sync_actions(&self.keyboard, &self.mouse, &self.gamepad, &mut self.actions);
    }

    pub fn clear(&mut self) {
        self.touches = TouchTracker::new();
        self.move_stick = VirtualStick::new(120.0, 0.12);
        self.look_stick = VirtualStick::new(120.0, 0.12);
        self.actions = ActionState::new();
        self.gamepad = GamepadState::default();
        self.keyboard.clear();
        self.mouse.clear();
        self.buffer.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_touch_tracks_up_to_ten_pointers_and_clears_ended() {
        let mut tracker = TouchTracker::new();
        for id in 0..MAX_TOUCHES as u64 {
            assert!(tracker.on_touch_down(id, Vec2::new(id as f32 * 10.0, 0.0)));
        }
        assert_eq!(tracker.active_count(), MAX_TOUCHES);
        assert!(!tracker.on_touch_down(99, Vec2::ZERO));

        assert!(tracker.on_touch_move(3, Vec2::new(35.0, 12.0)));
        let t3 = tracker.get(3).unwrap();
        assert_eq!(t3.position, Vec2::new(35.0, 12.0));
        assert_eq!(t3.delta, Vec2::new(5.0, 12.0));

        assert!(tracker.on_touch_up(3, Vec2::new(35.0, 12.0)));
        assert_eq!(tracker.get(3).unwrap().phase, TouchPhase::Ended);

        tracker.begin_frame();
        assert_eq!(tracker.active_count(), MAX_TOUCHES - 1);
        assert!(tracker.get(3).is_none());
        assert_eq!(tracker.get(0).unwrap().phase, TouchPhase::Stationary);
        assert_eq!(tracker.get(0).unwrap().delta, Vec2::ZERO);
    }

    #[test]
    fn virtual_stick_applies_deadzone_clamping_and_release() {
        let mut stick = VirtualStick::new(100.0, 0.2);
        stick.bind_touch(7, Vec2::new(200.0, 200.0));
        assert!(stick.is_active());

        assert!(stick.update_touch(7, Vec2::new(210.0, 200.0)));
        assert_eq!(stick.value(), Vec2::ZERO);

        assert!(stick.update_touch(7, Vec2::new(260.0, 200.0)));
        assert!((stick.value().x - 0.5).abs() < 1e-4);
        assert!(stick.value().y.abs() < 1e-4);

        assert!(stick.update_touch(7, Vec2::new(400.0, 400.0)));
        assert!((stick.value().length() - 1.0).abs() < 1e-4);

        assert!(stick.release_touch(7));
        assert!(!stick.is_active());
        assert_eq!(stick.value(), Vec2::ZERO);
    }

    #[test]
    fn gamepad_axis_and_stick_deadzone_normalization() {
        assert_eq!(normalize_axis_deadzone(0.10, 0.15), 0.0);
        assert_eq!(normalize_axis_deadzone(-0.15, 0.15), 0.0);
        assert!((normalize_axis_deadzone(0.575, 0.15) - 0.5).abs() < 1e-4);
        assert!((normalize_axis_deadzone(-1.0, 0.15) + 1.0).abs() < 1e-4);

        let mut pad = GamepadState::new(0.2, 0.1);
        pad.set_axis(GamepadAxis::LeftX, 0.1);
        pad.set_axis(GamepadAxis::LeftY, 0.1);
        assert_eq!(pad.left_stick(), Vec2::ZERO);

        pad.set_axis(GamepadAxis::LeftX, 0.6);
        pad.set_axis(GamepadAxis::LeftY, 0.0);
        assert!((pad.left_stick().x - 0.5).abs() < 1e-4);
    }

    #[test]
    fn frame_edge_just_pressed_and_just_released_transitions() {
        let mut input = InputState::new();
        let jump = ActionId(0);

        input.actions.set_pressed(jump, true);
        input.gamepad.set_button(GamepadButton::South, true);
        assert!(input.actions.is_pressed(jump));
        assert!(input.actions.just_pressed(jump));
        assert!(!input.actions.just_released(jump));
        assert!(input.gamepad.just_pressed(GamepadButton::South));

        input.begin_frame();
        assert!(input.actions.is_pressed(jump));
        assert!(!input.actions.just_pressed(jump));
        assert!(!input.actions.just_released(jump));
        assert!(!input.gamepad.just_pressed(GamepadButton::South));

        input.actions.set_pressed(jump, false);
        input.gamepad.set_button(GamepadButton::South, false);
        assert!(!input.actions.is_pressed(jump));
        assert!(!input.actions.just_pressed(jump));
        assert!(input.actions.just_released(jump));
        assert!(input.gamepad.just_released(GamepadButton::South));

        input.begin_frame();
        assert!(!input.actions.just_released(jump));
        assert!(!input.gamepad.just_released(GamepadButton::South));
    }
}
