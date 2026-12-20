use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, Ordering, fence};
use std::sync::{Mutex, OnceLock};

pub const MAX_INPUT_QUEUE_LEN: usize = 512;
const MAX_CRITICAL_OVERFLOW_LEN: usize = MAX_INPUT_QUEUE_LEN + 128;
const DEFAULT_PPP_BITS: u32 = 0x3f80_0000;

fn sanitize_ppp(ppp: f32) -> f32 {
    if ppp.is_finite() {
        ppp.clamp(0.5, 8.0)
    } else {
        1.0
    }
}

fn seqlock_write_begin(seq: &AtomicU32) -> u32 {
    loop {
        let cur = seq.load(Ordering::Relaxed);
        if cur & 1 != 0 {
            std::hint::spin_loop();
            continue;
        }
        let odd = cur.wrapping_add(1);
        if seq
            .compare_exchange_weak(cur, odd, Ordering::Acquire, Ordering::Relaxed)
            .is_ok()
        {
            fence(Ordering::Release);
            return odd;
        }
    }
}

fn seqlock_write_end(seq: &AtomicU32, odd: u32) {
    seq.store(odd.wrapping_add(1), Ordering::Release);
}

pub struct AtomicWindowInsets {
    ime_bottom_px: AtomicI32,
    viewport_seq: AtomicU32,
    viewport_left_px: AtomicU32,
    viewport_top_px: AtomicU32,
    viewport_right_px: AtomicU32,
    viewport_bottom_px: AtomicU32,
    viewport_ppp: AtomicU32,
    viewport_valid: AtomicBool,
    playtest_running: AtomicBool,
    joystick_seq: AtomicU32,
    joystick_last_seen_seq: AtomicU32,
    editor_joystick_active: AtomicBool,
    editor_joystick_origin_x: AtomicU32,
    editor_joystick_origin_y: AtomicU32,
    editor_joystick_dx: AtomicU32,
    editor_joystick_dy: AtomicU32,
}

impl AtomicWindowInsets {
    pub const fn new() -> Self {
        Self {
            ime_bottom_px: AtomicI32::new(0),
            viewport_seq: AtomicU32::new(0),
            viewport_left_px: AtomicU32::new(0),
            viewport_top_px: AtomicU32::new(0),
            viewport_right_px: AtomicU32::new(0),
            viewport_bottom_px: AtomicU32::new(0),
            viewport_ppp: AtomicU32::new(DEFAULT_PPP_BITS),
            viewport_valid: AtomicBool::new(false),
            playtest_running: AtomicBool::new(false),
            joystick_seq: AtomicU32::new(0),
            joystick_last_seen_seq: AtomicU32::new(0),
            editor_joystick_active: AtomicBool::new(false),
            editor_joystick_origin_x: AtomicU32::new(0),
            editor_joystick_origin_y: AtomicU32::new(0),
            editor_joystick_dx: AtomicU32::new(0),
            editor_joystick_dy: AtomicU32::new(0),
        }
    }

    pub fn set_ime_bottom_px(&self, px: i32) {
        self.ime_bottom_px.store(px, Ordering::Relaxed);
    }

    pub fn ime_bottom_px(&self) -> i32 {
        self.ime_bottom_px.load(Ordering::Relaxed)
    }

    pub fn set_viewport_rect(&self, rect: Option<[f32; 4]>) {
        let odd = seqlock_write_begin(&self.viewport_seq);
        match rect {
            Some([left, top, right, bottom]) => {
                self.viewport_left_px.store(left.to_bits(), Ordering::Relaxed);
                self.viewport_top_px.store(top.to_bits(), Ordering::Relaxed);
                self.viewport_right_px
                    .store(right.to_bits(), Ordering::Relaxed);
                self.viewport_bottom_px
                    .store(bottom.to_bits(), Ordering::Relaxed);
                self.viewport_valid.store(true, Ordering::Relaxed);
            }
            None => {
                self.viewport_valid.store(false, Ordering::Relaxed);
            }
        }
        seqlock_write_end(&self.viewport_seq, odd);
    }

    pub fn set_viewport_rect_with_ppp(&self, rect: Option<[f32; 4]>, ppp: f32) {
        let clamped_ppp = sanitize_ppp(ppp);
        let odd = seqlock_write_begin(&self.viewport_seq);
        self.viewport_ppp
            .store(clamped_ppp.to_bits(), Ordering::Relaxed);
        match rect {
            Some([left, top, right, bottom]) => {
                self.viewport_left_px.store(left.to_bits(), Ordering::Relaxed);
                self.viewport_top_px.store(top.to_bits(), Ordering::Relaxed);
                self.viewport_right_px
                    .store(right.to_bits(), Ordering::Relaxed);
                self.viewport_bottom_px
                    .store(bottom.to_bits(), Ordering::Relaxed);
                self.viewport_valid.store(true, Ordering::Relaxed);
            }
            None => {
                self.viewport_valid.store(false, Ordering::Relaxed);
            }
        }
        seqlock_write_end(&self.viewport_seq, odd);
    }

    pub fn set_viewport_ppp(&self, ppp: f32) {
        let clamped_ppp = sanitize_ppp(ppp);
        let odd = seqlock_write_begin(&self.viewport_seq);
        self.viewport_ppp
            .store(clamped_ppp.to_bits(), Ordering::Relaxed);
        seqlock_write_end(&self.viewport_seq, odd);
    }

    fn read_viewport_snapshot(&self) -> Option<([f32; 4], f32)> {
        for _ in 0..64 {
            let seq1 = self.viewport_seq.load(Ordering::Acquire);
            if seq1 & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            let valid = self.viewport_valid.load(Ordering::Relaxed);
            let left = f32::from_bits(self.viewport_left_px.load(Ordering::Relaxed));
            let top = f32::from_bits(self.viewport_top_px.load(Ordering::Relaxed));
            let right = f32::from_bits(self.viewport_right_px.load(Ordering::Relaxed));
            let bottom = f32::from_bits(self.viewport_bottom_px.load(Ordering::Relaxed));
            let ppp = f32::from_bits(self.viewport_ppp.load(Ordering::Relaxed));
            fence(Ordering::Acquire);
            let seq2 = self.viewport_seq.load(Ordering::Relaxed);
            if seq1 == seq2 {
                if !valid {
                    return None;
                }
                return Some(([left, top, right, bottom], sanitize_ppp(ppp)));
            }
            std::hint::spin_loop();
        }
        None
    }

    pub fn set_playtest_running(&self, running: bool) {
        self.playtest_running.store(running, Ordering::Relaxed);
    }

    pub fn is_point_in_editor_joystick_zone(&self, x_px: f32, y_px: f32) -> bool {
        if self.playtest_running.load(Ordering::Relaxed) {
            return false;
        }
        let Some(([left, top, right, bottom], ppp)) = self.read_viewport_snapshot() else {
            return false;
        };
        let w = right - left;
        let h = bottom - top;
        if w < 150.0 * ppp || h < 120.0 * ppp {
            return false;
        }
        let cx = left + 86.0 * ppp;
        let cy = bottom - 52.0 * ppp;
        if cx < left || cx > right || cy < top || cy > bottom {
            return false;
        }
        let dx = x_px - cx;
        let dy = y_px - cy;
        let radius = 64.0 * ppp;
        dx * dx + dy * dy <= radius * radius
    }

    pub fn set_editor_joystick(&self, active: bool, ox: f32, oy: f32, dx: f32, dy: f32) {
        let odd = seqlock_write_begin(&self.joystick_seq);
        self.editor_joystick_active.store(active, Ordering::Relaxed);
        self.editor_joystick_origin_x
            .store(ox.to_bits(), Ordering::Relaxed);
        self.editor_joystick_origin_y
            .store(oy.to_bits(), Ordering::Relaxed);
        self.editor_joystick_dx
            .store(dx.to_bits(), Ordering::Relaxed);
        self.editor_joystick_dy
            .store(dy.to_bits(), Ordering::Relaxed);
        seqlock_write_end(&self.joystick_seq, odd);
    }

    pub fn take_editor_joystick_update(&self) -> Option<(bool, f32, f32, f32, f32)> {
        let last_seen = self.joystick_last_seen_seq.load(Ordering::Relaxed);
        for _ in 0..64 {
            let seq1 = self.joystick_seq.load(Ordering::Acquire);
            if seq1 & 1 != 0 {
                std::hint::spin_loop();
                continue;
            }
            if seq1 == last_seen {
                return None;
            }
            let active = self.editor_joystick_active.load(Ordering::Relaxed);
            let ox = f32::from_bits(self.editor_joystick_origin_x.load(Ordering::Relaxed));
            let oy = f32::from_bits(self.editor_joystick_origin_y.load(Ordering::Relaxed));
            let dx = f32::from_bits(self.editor_joystick_dx.load(Ordering::Relaxed));
            let dy = f32::from_bits(self.editor_joystick_dy.load(Ordering::Relaxed));
            fence(Ordering::Acquire);
            let seq2 = self.joystick_seq.load(Ordering::Relaxed);
            if seq1 == seq2 {
                self.joystick_last_seen_seq.store(seq1, Ordering::Relaxed);
                return Some((active, ox, oy, dx, dy));
            }
            std::hint::spin_loop();
        }
        None
    }
}

impl Default for AtomicWindowInsets {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum QueuedInputEvent {
    Pointer {
        action: i32,
        x_px: f32,
        y_px: f32,
        pointer_id: i32,
    },
    PinchZoom {
        scale_factor: f32,
        pan_dx: f32,
        pan_dy: f32,
        focus_x: f32,
        focus_y: f32,
    },
    PinchEnd,
    MultiTouch {
        pointer_id: i32,
        action: i32,
        x: f32,
        y: f32,
    },
    TextInput(String),
    KeyEvent {
        key_code: i32,
        pressed: bool,
    },
    KeyWithMeta {
        key_code: i32,
        is_down: bool,
        meta_state: i32,
    },
    ClearTextFocus,
    MoveCursor {
        delta: i32,
    },
    MouseRelative {
        dx: f32,
        dy: f32,
        button_state: i32,
    },
    MouseScroll {
        hscroll: f32,
        vscroll: f32,
        x_px: f32,
        y_px: f32,
    },
    MouseHover {
        x_px: f32,
        y_px: f32,
        button_state: i32,
    },
    MouseButton {
        x_px: f32,
        y_px: f32,
        button: i32,
        pressed: bool,
        button_state: i32,
    },
    Stylus {
        action: i32,
        x_px: f32,
        y_px: f32,
        pressure: f32,
        tilt: f32,
        pointer_id: i32,
    },
}

pub struct InputQueue {
    events: Mutex<VecDeque<QueuedInputEvent>>,
}

impl InputQueue {
    pub fn new() -> Self {
        Self {
            events: Mutex::new(VecDeque::with_capacity(64)),
        }
    }

    pub fn push(&self, ev: QueuedInputEvent) {
        let mut queue = self.events.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(last) = queue.back_mut() {
            match (last, &ev) {
                (
                    QueuedInputEvent::Pointer {
                        action: 2,
                        x_px: lx,
                        y_px: ly,
                        pointer_id: p1,
                    },
                    QueuedInputEvent::Pointer {
                        action: 2,
                        x_px,
                        y_px,
                        pointer_id: p2,
                    },
                ) if *p1 == *p2 => {
                    *lx = *x_px;
                    *ly = *y_px;
                    return;
                }
                (
                    QueuedInputEvent::MultiTouch {
                        pointer_id: p1,
                        action: 2,
                        x: lx,
                        y: ly,
                    },
                    QueuedInputEvent::MultiTouch {
                        pointer_id: p2,
                        action: 2,
                        x,
                        y,
                    },
                ) if *p1 == *p2 => {
                    *lx = *x;
                    *ly = *y;
                    return;
                }
                (
                    QueuedInputEvent::PinchZoom {
                        scale_factor: ls,
                        pan_dx: ldx,
                        pan_dy: ldy,
                        focus_x: lfx,
                        focus_y: lfy,
                    },
                    QueuedInputEvent::PinchZoom {
                        scale_factor,
                        pan_dx,
                        pan_dy,
                        focus_x,
                        focus_y,
                    },
                ) => {
                    let combined = *ls * *scale_factor;
                    *ls = if combined.is_finite() {
                        combined.clamp(1e-4, 1e4)
                    } else {
                        1.0
                    };
                    *ldx += *pan_dx;
                    *ldy += *pan_dy;
                    *lfx = *focus_x;
                    *lfy = *focus_y;
                    return;
                }
                (
                    QueuedInputEvent::MouseRelative {
                        dx: ldx,
                        dy: ldy,
                        button_state: b1,
                    },
                    QueuedInputEvent::MouseRelative {
                        dx,
                        dy,
                        button_state: b2,
                    },
                ) if *b1 == *b2 => {
                    *ldx += *dx;
                    *ldy += *dy;
                    return;
                }
                (
                    QueuedInputEvent::MouseScroll {
                        hscroll: lh,
                        vscroll: lv,
                        x_px: lx,
                        y_px: ly,
                    },
                    QueuedInputEvent::MouseScroll {
                        hscroll,
                        vscroll,
                        x_px,
                        y_px,
                    },
                ) => {
                    *lh += *hscroll;
                    *lv += *vscroll;
                    *lx = *x_px;
                    *ly = *y_px;
                    return;
                }
                (
                    QueuedInputEvent::MoveCursor { delta: ld },
                    QueuedInputEvent::MoveCursor { delta },
                ) => {
                    *ld = ld.saturating_add(*delta);
                    return;
                }
                (
                    QueuedInputEvent::MouseHover {
                        x_px: lx,
                        y_px: ly,
                        button_state: lb,
                    },
                    QueuedInputEvent::MouseHover {
                        x_px,
                        y_px,
                        button_state,
                    },
                ) if *lb == *button_state => {
                    *lx = *x_px;
                    *ly = *y_px;
                    return;
                }
                (
                    QueuedInputEvent::Stylus {
                        action: a1 @ (2 | 7),
                        x_px: lx,
                        y_px: ly,
                        pressure: lp,
                        tilt: lt,
                        pointer_id: p1,
                    },
                    QueuedInputEvent::Stylus {
                        action: a2 @ (2 | 7),
                        x_px,
                        y_px,
                        pressure,
                        tilt,
                        pointer_id: p2,
                    },
                ) if *a1 == *a2 && *p1 == *p2 => {
                    *lx = *x_px;
                    *ly = *y_px;
                    *lp = *pressure;
                    *lt = *tilt;
                    return;
                }
                _ => {}
            }
        }
        if queue.len() >= MAX_INPUT_QUEUE_LEN {
            if let Some(idx) = queue.iter().position(is_droppable_motion) {
                queue.remove(idx);
            } else if is_droppable_motion(&ev) {
                return;
            } else if is_critical_release(&ev) {
                if queue.len() >= MAX_CRITICAL_OVERFLOW_LEN {
                    if let Some(idx) = queue.iter().position(|item| !is_critical_release(item)) {
                        queue.remove(idx);
                    } else {
                        return;
                    }
                }
            } else if let Some(idx) = queue.iter().position(|item| !is_critical_release(item)) {
                queue.remove(idx);
            } else {
                return;
            }
        }
        queue.push_back(ev);
    }

    pub fn drain_into(&self, out: &mut Vec<QueuedInputEvent>) {
        let mut queue = self.events.lock().unwrap_or_else(|e| e.into_inner());
        out.extend(queue.drain(..));
    }

    pub fn len(&self) -> usize {
        self.events.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_empty()
    }

    pub fn clear(&self) {
        self.events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clear();
    }
}

impl Default for InputQueue {
    fn default() -> Self {
        Self::new()
    }
}

fn is_droppable_motion(ev: &QueuedInputEvent) -> bool {
    matches!(
        ev,
        QueuedInputEvent::Pointer { action: 2, .. }
            | QueuedInputEvent::MultiTouch { action: 2, .. }
            | QueuedInputEvent::PinchZoom { .. }
            | QueuedInputEvent::MouseHover { .. }
            | QueuedInputEvent::MouseRelative { .. }
            | QueuedInputEvent::MouseScroll { .. }
            | QueuedInputEvent::Stylus { action: 2 | 7, .. }
    )
}

fn is_critical_release(ev: &QueuedInputEvent) -> bool {
    matches!(
        ev,
        QueuedInputEvent::Pointer { action: 1 | 3, .. }
            | QueuedInputEvent::MultiTouch {
                action: 1 | 3 | 6,
                ..
            }
            | QueuedInputEvent::Stylus {
                action: 1 | 3 | 10,
                ..
            }
            | QueuedInputEvent::KeyEvent { pressed: false, .. }
            | QueuedInputEvent::KeyWithMeta { is_down: false, .. }
            | QueuedInputEvent::MouseButton { pressed: false, .. }
            | QueuedInputEvent::PinchEnd
    )
}

pub fn atomic_insets() -> &'static AtomicWindowInsets {
    static ATOMIC_INSETS: AtomicWindowInsets = AtomicWindowInsets::new();
    &ATOMIC_INSETS
}

pub fn global_input_queue() -> &'static InputQueue {
    static GLOBAL_INPUT_QUEUE: OnceLock<InputQueue> = OnceLock::new();
    GLOBAL_INPUT_QUEUE.get_or_init(InputQueue::new)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn atomic_insets_ime_and_joystick_state() {
        let insets = AtomicWindowInsets::new();
        assert_eq!(insets.ime_bottom_px(), 0);
        insets.set_ime_bottom_px(320);
        assert_eq!(insets.ime_bottom_px(), 320);

        assert_eq!(insets.take_editor_joystick_update(), None);
        insets.set_editor_joystick(true, 100.5, 200.25, 0.5, -0.75);
        assert_eq!(
            insets.take_editor_joystick_update(),
            Some((true, 100.5, 200.25, 0.5, -0.75))
        );
        assert_eq!(insets.take_editor_joystick_update(), None);

        insets.set_editor_joystick(false, 100.5, 200.25, 0.0, 0.0);
        assert_eq!(
            insets.take_editor_joystick_update(),
            Some((false, 100.5, 200.25, 0.0, 0.0))
        );
    }

    #[test]
    fn joystick_zone_hit_testing_and_ppp_scaling() {
        let insets = AtomicWindowInsets::new();
        assert!(!insets.is_point_in_editor_joystick_zone(100.0, 100.0));

        insets.set_viewport_rect(Some([10.0, 20.0, 150.0, 200.0]));
        assert!(!insets.is_point_in_editor_joystick_zone(96.0, 148.0));

        insets.set_viewport_rect(Some([10.0, 20.0, 410.0, 130.0]));
        assert!(!insets.is_point_in_editor_joystick_zone(96.0, 78.0));

        insets.set_viewport_rect(Some([10.0, 20.0, 410.0, 320.0]));
        let cx = 10.0 + 86.0;
        let cy = 320.0 - 52.0;
        assert!(insets.is_point_in_editor_joystick_zone(cx, cy));
        assert!(insets.is_point_in_editor_joystick_zone(cx + 64.0, cy));
        assert!(insets.is_point_in_editor_joystick_zone(cx, cy - 64.0));
        assert!(!insets.is_point_in_editor_joystick_zone(cx + 64.1, cy));

        insets.set_viewport_rect_with_ppp(Some([0.0, 0.0, 800.0, 600.0]), 2.5);
        let cx2 = 86.0 * 2.5;
        let cy2 = 600.0 - 52.0 * 2.5;
        let r2 = 64.0 * 2.5;
        assert!(insets.is_point_in_editor_joystick_zone(cx2, cy2));
        assert!(insets.is_point_in_editor_joystick_zone(cx2 + r2, cy2));
        assert!(!insets.is_point_in_editor_joystick_zone(cx2 + r2 + 0.5, cy2));

        insets.set_viewport_rect_with_ppp(Some([0.0, 0.0, 300.0, 250.0]), 2.5);
        assert!(!insets.is_point_in_editor_joystick_zone(cx2, 250.0 - 52.0 * 2.5));

        insets.set_viewport_rect_with_ppp(Some([10.0, 20.0, 410.0, 320.0]), f32::NAN);
        assert!(insets.is_point_in_editor_joystick_zone(cx + 64.0, cy));
        assert!(!insets.is_point_in_editor_joystick_zone(cx + 64.1, cy));

        insets.set_viewport_ppp(0.1);
        let cx_min = 10.0 + 86.0 * 0.5;
        let cy_min = 320.0 - 52.0 * 0.5;
        assert!(insets.is_point_in_editor_joystick_zone(cx_min + 32.0, cy_min));
        assert!(!insets.is_point_in_editor_joystick_zone(cx_min + 32.5, cy_min));

        insets.set_viewport_rect_with_ppp(Some([0.0, 0.0, 2000.0, 1500.0]), 20.0);
        let cx_max = 86.0 * 8.0;
        let cy_max = 1500.0 - 52.0 * 8.0;
        assert!(insets.is_point_in_editor_joystick_zone(cx_max + 512.0, cy_max));
        assert!(!insets.is_point_in_editor_joystick_zone(cx_max + 513.0, cy_max));

        insets.set_playtest_running(true);
        assert!(!insets.is_point_in_editor_joystick_zone(cx_max, cy_max));
        insets.set_playtest_running(false);
        assert!(insets.is_point_in_editor_joystick_zone(cx_max, cy_max));

        insets.set_viewport_rect(None);
        assert!(!insets.is_point_in_editor_joystick_zone(cx_max, cy_max));
    }

    #[test]
    fn seqlock_snapshots_are_never_torn() {
        let insets = Arc::new(AtomicWindowInsets::new());
        let done = Arc::new(AtomicBool::new(false));

        let writer_insets = Arc::clone(&insets);
        let writer_done = Arc::clone(&done);
        let writer = std::thread::spawn(move || {
            for i in 1_u32..=2000 {
                let v = i as f32;
                let active = i % 2 == 0;
                writer_insets.set_editor_joystick(active, v, v * 2.0, v * 3.0, v * 4.0);
                let ppp = if active { 2.0 } else { 1.0 };
                writer_insets.set_viewport_rect_with_ppp(
                    Some([v, v, v + 500.0 * ppp, v + 400.0 * ppp]),
                    ppp,
                );
            }
            writer_done.store(true, Ordering::Release);
        });

        while !done.load(Ordering::Acquire) {
            if let Some((active, ox, oy, dx, dy)) = insets.take_editor_joystick_update() {
                assert_eq!(oy, ox * 2.0);
                assert_eq!(dx, ox * 3.0);
                assert_eq!(dy, ox * 4.0);
                assert_eq!(active, (ox as u32) % 2 == 0);
            }
            if let Some(([left, top, right, bottom], ppp)) = insets.read_viewport_snapshot() {
                assert_eq!(left, top);
                assert_eq!(right - left, 500.0 * ppp);
                assert_eq!(bottom - top, 400.0 * ppp);
            }
        }
        writer.join().unwrap();
    }

    #[test]
    fn coalesces_pointer_and_multitouch_moves() {
        let q = InputQueue::new();
        q.push(QueuedInputEvent::Pointer {
            action: 0,
            x_px: 10.0,
            y_px: 20.0,
            pointer_id: 1,
        });
        q.push(QueuedInputEvent::Pointer {
            action: 2,
            x_px: 15.0,
            y_px: 25.0,
            pointer_id: 1,
        });
        q.push(QueuedInputEvent::Pointer {
            action: 2,
            x_px: 30.0,
            y_px: 40.0,
            pointer_id: 1,
        });
        q.push(QueuedInputEvent::Pointer {
            action: 2,
            x_px: 50.0,
            y_px: 60.0,
            pointer_id: 2,
        });
        q.push(QueuedInputEvent::MultiTouch {
            pointer_id: 3,
            action: 2,
            x: 1.0,
            y: 2.0,
        });
        q.push(QueuedInputEvent::MultiTouch {
            pointer_id: 3,
            action: 2,
            x: 7.0,
            y: 8.0,
        });
        q.push(QueuedInputEvent::MultiTouch {
            pointer_id: 4,
            action: 2,
            x: 9.0,
            y: 10.0,
        });

        let mut out = Vec::new();
        q.drain_into(&mut out);
        assert!(q.is_empty());
        assert_eq!(
            out,
            vec![
                QueuedInputEvent::Pointer {
                    action: 0,
                    x_px: 10.0,
                    y_px: 20.0,
                    pointer_id: 1,
                },
                QueuedInputEvent::Pointer {
                    action: 2,
                    x_px: 30.0,
                    y_px: 40.0,
                    pointer_id: 1,
                },
                QueuedInputEvent::Pointer {
                    action: 2,
                    x_px: 50.0,
                    y_px: 60.0,
                    pointer_id: 2,
                },
                QueuedInputEvent::MultiTouch {
                    pointer_id: 3,
                    action: 2,
                    x: 7.0,
                    y: 8.0,
                },
                QueuedInputEvent::MultiTouch {
                    pointer_id: 4,
                    action: 2,
                    x: 9.0,
                    y: 10.0,
                },
            ]
        );
    }

    #[test]
    fn coalesces_pinch_zoom_events() {
        let q = InputQueue::new();
        q.push(QueuedInputEvent::PinchZoom {
            scale_factor: 1.5,
            pan_dx: 4.0,
            pan_dy: -2.0,
            focus_x: 100.0,
            focus_y: 200.0,
        });
        q.push(QueuedInputEvent::PinchZoom {
            scale_factor: 2.0,
            pan_dx: 6.0,
            pan_dy: 5.0,
            focus_x: 120.0,
            focus_y: 210.0,
        });
        q.push(QueuedInputEvent::PinchEnd);

        let mut out = Vec::new();
        q.drain_into(&mut out);
        assert_eq!(
            out,
            vec![
                QueuedInputEvent::PinchZoom {
                    scale_factor: 3.0,
                    pan_dx: 10.0,
                    pan_dy: 3.0,
                    focus_x: 120.0,
                    focus_y: 210.0,
                },
                QueuedInputEvent::PinchEnd,
            ]
        );

        q.push(QueuedInputEvent::PinchZoom {
            scale_factor: 2.0,
            pan_dx: 1.0,
            pan_dy: 1.0,
            focus_x: 0.0,
            focus_y: 0.0,
        });
        q.push(QueuedInputEvent::PinchZoom {
            scale_factor: f32::INFINITY,
            pan_dx: 1.0,
            pan_dy: 1.0,
            focus_x: 5.0,
            focus_y: 6.0,
        });
        out.clear();
        q.drain_into(&mut out);
        assert_eq!(
            out,
            vec![QueuedInputEvent::PinchZoom {
                scale_factor: 1.0,
                pan_dx: 2.0,
                pan_dy: 2.0,
                focus_x: 5.0,
                focus_y: 6.0,
            }]
        );
    }

    #[test]
    fn coalesces_mouse_relative_scroll_hover_and_stylus() {
        let q = InputQueue::new();
        q.push(QueuedInputEvent::MouseRelative {
            dx: 2.0,
            dy: -3.0,
            button_state: 1,
        });
        q.push(QueuedInputEvent::MouseRelative {
            dx: 4.5,
            dy: 1.5,
            button_state: 1,
        });
        q.push(QueuedInputEvent::MouseRelative {
            dx: 1.0,
            dy: 1.0,
            button_state: 2,
        });
        q.push(QueuedInputEvent::MouseScroll {
            hscroll: 1.0,
            vscroll: -2.0,
            x_px: 10.0,
            y_px: 20.0,
        });
        q.push(QueuedInputEvent::MouseScroll {
            hscroll: 0.5,
            vscroll: -3.0,
            x_px: 12.0,
            y_px: 24.0,
        });
        q.push(QueuedInputEvent::MouseHover {
            x_px: 1.0,
            y_px: 2.0,
            button_state: 0,
        });
        q.push(QueuedInputEvent::MouseHover {
            x_px: 3.0,
            y_px: 4.0,
            button_state: 0,
        });
        q.push(QueuedInputEvent::MouseHover {
            x_px: 9.0,
            y_px: 8.0,
            button_state: 4,
        });
        q.push(QueuedInputEvent::Stylus {
            action: 2,
            x_px: 10.0,
            y_px: 20.0,
            pressure: 0.25,
            tilt: 0.1,
            pointer_id: 7,
        });
        q.push(QueuedInputEvent::Stylus {
            action: 2,
            x_px: 30.0,
            y_px: 40.0,
            pressure: 0.8,
            tilt: 0.4,
            pointer_id: 7,
        });
        q.push(QueuedInputEvent::Stylus {
            action: 7,
            x_px: 50.0,
            y_px: 60.0,
            pressure: 0.0,
            tilt: 0.2,
            pointer_id: 7,
        });
        q.push(QueuedInputEvent::Stylus {
            action: 7,
            x_px: 70.0,
            y_px: 80.0,
            pressure: 0.0,
            tilt: 0.3,
            pointer_id: 7,
        });
        q.push(QueuedInputEvent::Stylus {
            action: 1,
            x_px: 30.0,
            y_px: 40.0,
            pressure: 0.0,
            tilt: 0.0,
            pointer_id: 7,
        });

        let mut out = Vec::new();
        q.drain_into(&mut out);
        assert_eq!(
            out,
            vec![
                QueuedInputEvent::MouseRelative {
                    dx: 6.5,
                    dy: -1.5,
                    button_state: 1,
                },
                QueuedInputEvent::MouseRelative {
                    dx: 1.0,
                    dy: 1.0,
                    button_state: 2,
                },
                QueuedInputEvent::MouseScroll {
                    hscroll: 1.5,
                    vscroll: -5.0,
                    x_px: 12.0,
                    y_px: 24.0,
                },
                QueuedInputEvent::MouseHover {
                    x_px: 3.0,
                    y_px: 4.0,
                    button_state: 0,
                },
                QueuedInputEvent::MouseHover {
                    x_px: 9.0,
                    y_px: 8.0,
                    button_state: 4,
                },
                QueuedInputEvent::Stylus {
                    action: 2,
                    x_px: 30.0,
                    y_px: 40.0,
                    pressure: 0.8,
                    tilt: 0.4,
                    pointer_id: 7,
                },
                QueuedInputEvent::Stylus {
                    action: 7,
                    x_px: 70.0,
                    y_px: 80.0,
                    pressure: 0.0,
                    tilt: 0.3,
                    pointer_id: 7,
                },
                QueuedInputEvent::Stylus {
                    action: 1,
                    x_px: 30.0,
                    y_px: 40.0,
                    pressure: 0.0,
                    tilt: 0.0,
                    pointer_id: 7,
                },
            ]
        );
    }

    #[test]
    fn enforces_capacity_cap_and_preserves_critical_releases() {
        let q = InputQueue::new();
        q.push(QueuedInputEvent::KeyEvent {
            key_code: 42,
            pressed: true,
        });
        q.push(QueuedInputEvent::MouseHover {
            x_px: 1.0,
            y_px: 1.0,
            button_state: 0,
        });
        q.push(QueuedInputEvent::KeyEvent {
            key_code: 99,
            pressed: false,
        });
        for i in 0..MAX_INPUT_QUEUE_LEN {
            q.push(QueuedInputEvent::KeyEvent {
                key_code: i as i32,
                pressed: true,
            });
        }
        assert_eq!(q.len(), MAX_INPUT_QUEUE_LEN);

        q.push(QueuedInputEvent::PinchZoom {
            scale_factor: 1.1,
            pan_dx: 1.0,
            pan_dy: 1.0,
            focus_x: 0.0,
            focus_y: 0.0,
        });
        assert_eq!(q.len(), MAX_INPUT_QUEUE_LEN);

        q.push(QueuedInputEvent::Pointer {
            action: 1,
            x_px: 1.0,
            y_px: 2.0,
            pointer_id: 0,
        });
        q.push(QueuedInputEvent::PinchEnd);
        assert_eq!(q.len(), MAX_INPUT_QUEUE_LEN + 2);

        let mut out = Vec::new();
        q.drain_into(&mut out);
        assert!(!out
            .iter()
            .any(|ev| matches!(ev, QueuedInputEvent::MouseHover { .. })));
        assert!(!out
            .iter()
            .any(|ev| matches!(ev, QueuedInputEvent::PinchZoom { .. })));
        assert!(out.contains(&QueuedInputEvent::KeyEvent {
            key_code: 99,
            pressed: false,
        }));
        assert!(out.contains(&QueuedInputEvent::Pointer {
            action: 1,
            x_px: 1.0,
            y_px: 2.0,
            pointer_id: 0,
        }));
        assert!(out.contains(&QueuedInputEvent::PinchEnd));

        q.push(QueuedInputEvent::ClearTextFocus);
        assert_eq!(q.len(), 1);
        q.clear();
        assert!(q.is_empty());
    }

    #[test]
    fn global_singletons_and_misc_variants_work() {
        let insets = atomic_insets();
        insets.set_ime_bottom_px(64);
        assert_eq!(insets.ime_bottom_px(), 64);
        insets.set_ime_bottom_px(0);

        let q = global_input_queue();
        q.clear();
        q.push(QueuedInputEvent::TextInput(String::from("abc")));
        q.push(QueuedInputEvent::KeyWithMeta {
            key_code: 66,
            is_down: true,
            meta_state: 1,
        });
        q.push(QueuedInputEvent::MouseButton {
            x_px: 10.0,
            y_px: 20.0,
            button: 1,
            pressed: true,
            button_state: 1,
        });
        let mut out = Vec::new();
        q.drain_into(&mut out);
        assert_eq!(out.len(), 3);
    }
}
