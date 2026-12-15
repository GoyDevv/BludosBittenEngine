#[repr(transparent)]
#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct Value(pub u64);

const TAG_BASE: u64 = 0xFFFC_0000_0000_0000;
const TAG_NIL: u64 = 0xFFFC_0000_0000_0000;
const TAG_BOOL: u64 = 0xFFFC_0001_0000_0000;
const TAG_I32: u64 = 0xFFFD_0000_0000_0000;
const TAG_HANDLE: u64 = 0xFFFF_0000_0000_0000;

#[derive(Copy, Clone, Eq, PartialEq, Debug)]
pub struct ObjHandle {
    pub index: u32,
    pub generation: u16,
}

impl Value {
    pub const NIL: Self = Self(TAG_NIL);

    #[inline]
    pub const fn from_bool(b: bool) -> Self {
        Self(TAG_BOOL | (b as u64))
    }

    #[inline]
    pub const fn from_i32(v: i32) -> Self {
        Self(TAG_I32 | (v as u32 as u64))
    }

    #[inline]
    pub fn from_f64(v: f64) -> Self {
        let bits = v.to_bits();
        if (bits & TAG_BASE) == TAG_BASE {
            Self(0x7FF8_0000_0000_0000)
        } else {
            Self(bits)
        }
    }

    #[inline]
    pub const fn from_handle(h: ObjHandle) -> Self {
        Self(TAG_HANDLE | ((h.generation as u64) << 32) | (h.index as u64))
    }

    #[inline]
    pub const fn is_f64(self) -> bool {
        (self.0 & TAG_BASE) != TAG_BASE
    }

    #[inline]
    pub const fn is_i32(self) -> bool {
        (self.0 & 0xFFFF_0000_0000_0000) == TAG_I32
    }

    #[inline]
    pub const fn is_bool(self) -> bool {
        (self.0 & 0xFFFF_FFFF_FFFF_FFFE) == TAG_BOOL
    }

    #[inline]
    pub const fn is_handle(self) -> bool {
        (self.0 & 0xFFFF_0000_0000_0000) == TAG_HANDLE
    }

    #[inline]
    pub const fn as_i32_unchecked(self) -> i32 {
        self.0 as u32 as i32
    }

    #[inline]
    pub const fn as_f64_unchecked(self) -> f64 {
        f64::from_bits(self.0)
    }

    #[inline]
    pub const fn as_bool_unchecked(self) -> bool {
        (self.0 & 1) != 0
    }

    #[inline]
    pub const fn as_handle(self) -> Option<ObjHandle> {
        if self.is_handle() {
            Some(ObjHandle {
                index: self.0 as u32,
                generation: ((self.0 >> 32) & 0xFFFF) as u16,
            })
        } else {
            None
        }
    }
}
