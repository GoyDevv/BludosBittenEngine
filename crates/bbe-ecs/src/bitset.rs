#[derive(Copy, Clone, Eq, PartialEq, Hash, Debug, Default)]
pub struct ComponentBitset {
    words: [u64; 4],
}

impl ComponentBitset {
    pub const MAX_COMPONENTS: usize = 256;

    #[inline]
    pub const fn empty() -> Self {
        Self { words: [0; 4] }
    }

    #[inline]
    pub fn set(&mut self, bit: u16) {
        let idx = bit as usize;
        assert!(idx < Self::MAX_COMPONENTS, "component bit exceeds 256 limit");
        self.words[idx >> 6] |= 1u64 << (idx & 63);
    }

    #[inline]
    pub fn clear(&mut self, bit: u16) {
        let idx = bit as usize;
        assert!(idx < Self::MAX_COMPONENTS, "component bit exceeds 256 limit");
        self.words[idx >> 6] &= !(1u64 << (idx & 63));
    }

    #[inline]
    pub const fn contains(&self, bit: u16) -> bool {
        let idx = bit as usize;
        if idx >= Self::MAX_COMPONENTS {
            return false;
        }
        (self.words[idx >> 6] & (1u64 << (idx & 63))) != 0
    }

    #[inline]
    pub const fn contains_all(&self, other: &Self) -> bool {
        (self.words[0] & other.words[0]) == other.words[0]
            && (self.words[1] & other.words[1]) == other.words[1]
            && (self.words[2] & other.words[2]) == other.words[2]
            && (self.words[3] & other.words[3]) == other.words[3]
    }
}
