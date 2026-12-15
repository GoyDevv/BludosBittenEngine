use std::alloc::Layout;
use std::ptr::NonNull;

pub struct FrameArena {
    buf: Vec<u8>,
    offset: usize,
}

impl FrameArena {
    pub fn with_capacity(bytes: usize) -> Self {
        let aligned_cap = bytes.max(64);
        Self {
            buf: vec![0u8; aligned_cap],
            offset: 0,
        }
    }

    #[inline]
    pub fn reset(&mut self) {
        self.offset = 0;
    }

    #[inline]
    pub fn used_bytes(&self) -> usize {
        self.offset
    }

    #[inline]
    pub fn capacity_bytes(&self) -> usize {
        self.buf.len()
    }

    pub fn alloc_slice<T: Copy>(&mut self, items: &[T]) -> Option<&mut [T]> {
        if items.is_empty() {
            return Some(&mut []);
        }
        let layout = Layout::array::<T>(items.len()).ok()?;
        let ptr = self.alloc_layout(layout)?;
        let typed = ptr.as_ptr() as *mut T;
        assert!(typed.is_aligned(), "arena allocation must be aligned for T");
        unsafe {
            std::ptr::copy_nonoverlapping(items.as_ptr(), typed, items.len());
            Some(std::slice::from_raw_parts_mut(typed, items.len()))
        }
    }

    pub fn alloc_val<T>(&mut self, value: T) -> Option<&mut T> {
        let layout = Layout::new::<T>();
        let ptr = self.alloc_layout(layout)?;
        let typed = ptr.as_ptr() as *mut T;
        assert!(typed.is_aligned(), "arena allocation must be aligned for T");
        unsafe {
            std::ptr::write(typed, value);
            Some(&mut *typed)
        }
    }

    fn alloc_layout(&mut self, layout: Layout) -> Option<NonNull<u8>> {
        let base_addr = self.buf.as_ptr() as usize;
        let cur_addr = base_addr + self.offset;
        let align = layout.align();
        let aligned_addr = (cur_addr + align - 1) & !(align - 1);
        let new_offset = aligned_addr - base_addr + layout.size();
        if new_offset > self.buf.len() {
            return None;
        }
        self.offset = new_offset;
        let ptr = unsafe { self.buf.as_mut_ptr().add(aligned_addr - base_addr) };
        NonNull::new(ptr)
    }
}

#[cfg(test)]
mod tests {
    use super::FrameArena;

    #[test]
    fn arena_alloc_and_reset_zero_heap_churn() {
        let mut arena = FrameArena::with_capacity(1024);
        let cap_before = arena.capacity_bytes();
        {
            let slice = arena.alloc_slice(&[1u32, 2, 3, 4]).unwrap();
            assert_eq!(slice, &[1, 2, 3, 4]);
            let val = arena.alloc_val(42u64).unwrap();
            assert_eq!(*val, 42);
            assert!(arena.used_bytes() > 0);
        }
        arena.reset();
        assert_eq!(arena.used_bytes(), 0);
        assert_eq!(arena.capacity_bytes(), cap_before);
    }
}
