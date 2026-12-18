pub const FRAME_STATUS_WANTS_KEYBOARD: i32 = 1 << 0;
pub const FRAME_STATUS_WANTS_MULTILINE_IME: i32 = 1 << 1;
pub const FRAME_STATUS_HAS_PENDING_CRASH: i32 = 1 << 2;
pub const FRAME_STATUS_SHOULD_STOP_AUDIO: i32 = 1 << 3;
pub const FRAME_STATUS_HAS_AUDIO_CUES: i32 = 1 << 4;
pub const FRAME_STATUS_IMPORT_REQUESTED: i32 = 1 << 5;
pub const FRAME_STATUS_PROJECT_IMPORT_REQUESTED: i32 = 1 << 6;
pub const FRAME_STATUS_STORAGE_ACCESS_REQUESTED: i32 = 1 << 7;
pub const FRAME_STATUS_PLAYTEST_RUNNING: i32 = 1 << 8;
pub const FRAME_STATUS_ACTIVE_PROJECT_CHANGED: i32 = 1 << 9;
pub const FRAME_STATUS_WANTS_POINTER_CAPTURE: i32 = 1 << 10;
pub const FRAME_STATUS_FRAME_RENDERED: i32 = 1 << 11;
pub const FRAME_STATUS_MASK_12BIT: i32 = 0x0FFF;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameStatusFlags {
    pub bits: i32,
}

impl FrameStatusFlags {
    pub const fn new() -> Self {
        Self { bits: 0 }
    }

    pub const fn from_bits(bits: i32) -> Self {
        Self {
            bits: bits & FRAME_STATUS_MASK_12BIT,
        }
    }

    pub const fn bits(self) -> i32 {
        self.bits & FRAME_STATUS_MASK_12BIT
    }

    pub fn set(&mut self, flag: i32, enabled: bool) {
        let masked = flag & FRAME_STATUS_MASK_12BIT;
        if enabled {
            self.bits |= masked;
        } else {
            self.bits &= !masked;
        }
        self.bits &= FRAME_STATUS_MASK_12BIT;
    }

    pub fn with(mut self, flag: i32, enabled: bool) -> Self {
        self.set(flag, enabled);
        self
    }

    pub const fn contains(self, flag: i32) -> bool {
        let masked = flag & FRAME_STATUS_MASK_12BIT;
        masked != 0 && (self.bits & masked) == masked
    }

    pub const fn wants_keyboard(self) -> bool {
        self.contains(FRAME_STATUS_WANTS_KEYBOARD)
    }

    pub const fn wants_multiline_ime(self) -> bool {
        self.contains(FRAME_STATUS_WANTS_MULTILINE_IME)
    }

    pub const fn has_pending_crash(self) -> bool {
        self.contains(FRAME_STATUS_HAS_PENDING_CRASH)
    }

    pub const fn should_stop_audio(self) -> bool {
        self.contains(FRAME_STATUS_SHOULD_STOP_AUDIO)
    }

    pub const fn has_audio_cues(self) -> bool {
        self.contains(FRAME_STATUS_HAS_AUDIO_CUES)
    }

    pub const fn import_requested(self) -> bool {
        self.contains(FRAME_STATUS_IMPORT_REQUESTED)
    }

    pub const fn project_import_requested(self) -> bool {
        self.contains(FRAME_STATUS_PROJECT_IMPORT_REQUESTED)
    }

    pub const fn storage_access_requested(self) -> bool {
        self.contains(FRAME_STATUS_STORAGE_ACCESS_REQUESTED)
    }

    pub const fn playtest_running(self) -> bool {
        self.contains(FRAME_STATUS_PLAYTEST_RUNNING)
    }

    pub const fn active_project_changed(self) -> bool {
        self.contains(FRAME_STATUS_ACTIVE_PROJECT_CHANGED)
    }

    pub const fn wants_pointer_capture(self) -> bool {
        self.contains(FRAME_STATUS_WANTS_POINTER_CAPTURE)
    }

    pub const fn frame_rendered(self) -> bool {
        self.contains(FRAME_STATUS_FRAME_RENDERED)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_FLAGS: [(i32, fn(FrameStatusFlags) -> bool); 12] = [
        (FRAME_STATUS_WANTS_KEYBOARD, FrameStatusFlags::wants_keyboard),
        (
            FRAME_STATUS_WANTS_MULTILINE_IME,
            FrameStatusFlags::wants_multiline_ime,
        ),
        (
            FRAME_STATUS_HAS_PENDING_CRASH,
            FrameStatusFlags::has_pending_crash,
        ),
        (
            FRAME_STATUS_SHOULD_STOP_AUDIO,
            FrameStatusFlags::should_stop_audio,
        ),
        (
            FRAME_STATUS_HAS_AUDIO_CUES,
            FrameStatusFlags::has_audio_cues,
        ),
        (
            FRAME_STATUS_IMPORT_REQUESTED,
            FrameStatusFlags::import_requested,
        ),
        (
            FRAME_STATUS_PROJECT_IMPORT_REQUESTED,
            FrameStatusFlags::project_import_requested,
        ),
        (
            FRAME_STATUS_STORAGE_ACCESS_REQUESTED,
            FrameStatusFlags::storage_access_requested,
        ),
        (
            FRAME_STATUS_PLAYTEST_RUNNING,
            FrameStatusFlags::playtest_running,
        ),
        (
            FRAME_STATUS_ACTIVE_PROJECT_CHANGED,
            FrameStatusFlags::active_project_changed,
        ),
        (
            FRAME_STATUS_WANTS_POINTER_CAPTURE,
            FrameStatusFlags::wants_pointer_capture,
        ),
        (
            FRAME_STATUS_FRAME_RENDERED,
            FrameStatusFlags::frame_rendered,
        ),
    ];

    #[test]
    fn bit_positions_match_contract() {
        for (bit_index, (flag, _)) in ALL_FLAGS.iter().enumerate() {
            assert_eq!(*flag, 1 << bit_index);
        }
        assert_eq!(FRAME_STATUS_MASK_12BIT, 0x0FFF);
    }

    #[test]
    fn flags_are_non_overlapping_and_cover_12bit_mask() {
        let mut combined = 0i32;
        for (i, (flag_a, _)) in ALL_FLAGS.iter().enumerate() {
            assert_eq!(flag_a.count_ones(), 1);
            assert_eq!(*flag_a & FRAME_STATUS_MASK_12BIT, *flag_a);
            for (flag_b, _) in ALL_FLAGS.iter().skip(i + 1) {
                assert_eq!(*flag_a & *flag_b, 0);
            }
            combined |= *flag_a;
        }
        assert_eq!(combined, FRAME_STATUS_MASK_12BIT);
    }

    #[test]
    fn set_enable_and_disable_individual_flags() {
        let mut status = FrameStatusFlags::new();
        assert_eq!(status, FrameStatusFlags::default());
        assert_eq!(status.bits(), 0);

        for (i, (flag, getter)) in ALL_FLAGS.iter().enumerate() {
            status.set(*flag, true);
            assert_eq!(status.bits(), *flag);
            assert!(status.contains(*flag));
            assert!(getter(status));

            for (j, (other_flag, other_getter)) in ALL_FLAGS.iter().enumerate() {
                if i != j {
                    assert!(!status.contains(*other_flag));
                    assert!(!other_getter(status));
                }
            }

            status.set(*flag, false);
            assert_eq!(status.bits(), 0);
            assert!(!status.contains(*flag));
            assert!(!getter(status));
        }

        status.set(1 << 12, true);
        assert_eq!(status.bits(), 0);
        status.set(-1, true);
        assert_eq!(status.bits(), FRAME_STATUS_MASK_12BIT);
        status.set(-1, false);
        assert_eq!(status.bits(), 0);
    }

    #[test]
    fn from_bits_clamps_to_12_bits() {
        let cases = [
            (0i32, 0i32),
            (0x0FFF, 0x0FFF),
            (0x1000, 0x0000),
            (0xFFFF, 0x0FFF),
            (-1, 0x0FFF),
            (i32::MIN, 0x0000),
            (i32::MAX, 0x0FFF),
            (0x1234_5678, 0x0678),
        ];

        for (raw, expected) in cases {
            let flags = FrameStatusFlags::from_bits(raw);
            assert_eq!(flags.bits, expected);
            assert_eq!(flags.bits(), expected);
        }

        let unmasked = FrameStatusFlags { bits: 0x7FFF_F5A5 };
        assert_eq!(unmasked.bits(), 0x05A5);
    }

    #[test]
    fn round_trip_packing_and_unpacking() {
        let patterns = [
            0x0000,
            0x0FFF,
            0x0AAA,
            0x0555,
            FRAME_STATUS_WANTS_KEYBOARD
                | FRAME_STATUS_PLAYTEST_RUNNING
                | FRAME_STATUS_FRAME_RENDERED,
            FRAME_STATUS_WANTS_MULTILINE_IME
                | FRAME_STATUS_HAS_PENDING_CRASH
                | FRAME_STATUS_SHOULD_STOP_AUDIO
                | FRAME_STATUS_HAS_AUDIO_CUES
                | FRAME_STATUS_IMPORT_REQUESTED
                | FRAME_STATUS_PROJECT_IMPORT_REQUESTED
                | FRAME_STATUS_STORAGE_ACCESS_REQUESTED
                | FRAME_STATUS_ACTIVE_PROJECT_CHANGED
                | FRAME_STATUS_WANTS_POINTER_CAPTURE,
        ];

        for pattern in patterns {
            let mut built = FrameStatusFlags::new();
            for (flag, _) in ALL_FLAGS {
                built = built.with(flag, (pattern & flag) != 0);
            }
            let packed = built.bits();
            assert_eq!(packed, pattern);

            let unpacked = FrameStatusFlags::from_bits(packed);
            assert_eq!(unpacked, built);
            for (flag, getter) in ALL_FLAGS {
                let expected = (pattern & flag) != 0;
                assert_eq!(unpacked.contains(flag), expected);
                assert_eq!(getter(unpacked), expected);
            }
        }
    }

    #[test]
    fn contains_handles_multi_bit_and_empty_masks() {
        let pair = FRAME_STATUS_WANTS_KEYBOARD | FRAME_STATUS_WANTS_POINTER_CAPTURE;
        let single = FrameStatusFlags::from_bits(FRAME_STATUS_WANTS_KEYBOARD);
        let both = FrameStatusFlags::from_bits(pair);

        assert!(!single.contains(0));
        assert!(!single.contains(1 << 12));
        assert!(!single.contains(pair));
        assert!(both.contains(pair));
        assert!(both.contains(FRAME_STATUS_WANTS_KEYBOARD));
        assert!(both.contains(FRAME_STATUS_WANTS_POINTER_CAPTURE));
    }
}
