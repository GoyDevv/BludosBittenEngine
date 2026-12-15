use std::alloc::{Layout, alloc, dealloc, realloc};
use std::ptr::NonNull;

pub struct Column {
    ptr: NonNull<u8>,
    item_layout: Layout,
    len: usize,
    cap: usize,
    drop_fn: unsafe fn(*mut u8),
    pub added_ticks: Vec<u32>,
    pub changed_ticks: Vec<u32>,
}

unsafe impl Send for Column {}
unsafe impl Sync for Column {}

impl Column {
    pub fn new<T: 'static>() -> Self {
        let raw_layout = Layout::new::<T>();
        let align = raw_layout.align().max(16);
        let size = raw_layout.size();
        let item_layout = Layout::from_size_align(size, align).expect("valid column layout");
        unsafe fn drop_item<T>(ptr: *mut u8) {
            unsafe {
                std::ptr::drop_in_place(ptr as *mut T);
            }
        }
        Self {
            ptr: NonNull::dangling(),
            item_layout,
            len: 0,
            cap: 0,
            drop_fn: drop_item::<T>,
            added_ticks: Vec::new(),
            changed_ticks: Vec::new(),
        }
    }

    pub fn clone_empty(&self) -> Self {
        Self {
            ptr: NonNull::dangling(),
            item_layout: self.item_layout,
            len: 0,
            cap: 0,
            drop_fn: self.drop_fn,
            added_ticks: Vec::new(),
            changed_ticks: Vec::new(),
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn item_size(&self) -> usize {
        self.item_layout.size()
    }

    pub unsafe fn push_raw(&mut self, src: *const u8, tick: u32) {
        if self.len == self.cap {
            self.grow();
        }
        let size = self.item_layout.size();
        if size > 0 {
            let dst = unsafe { self.ptr.as_ptr().add(self.len * size) };
            unsafe {
                std::ptr::copy_nonoverlapping(src, dst, size);
            }
        }
        self.len += 1;
        self.added_ticks.push(tick);
        self.changed_ticks.push(tick);
    }

    pub unsafe fn get_ptr(&self, row: usize) -> *const u8 {
        assert!(row < self.len, "column row out of bounds");
        let size = self.item_layout.size();
        if size == 0 {
            self.ptr.as_ptr()
        } else {
            unsafe { self.ptr.as_ptr().add(row * size) }
        }
    }

    pub unsafe fn get_ptr_mut(&mut self, row: usize, tick: u32) -> *mut u8 {
        assert!(row < self.len, "column row out of bounds");
        self.changed_ticks[row] = tick;
        let size = self.item_layout.size();
        if size == 0 {
            self.ptr.as_ptr()
        } else {
            unsafe { self.ptr.as_ptr().add(row * size) }
        }
    }

    pub unsafe fn as_slice<T: 'static>(&self) -> &[T] {
        assert_eq!(
            self.item_layout.size(),
            std::mem::size_of::<T>(),
            "column type size mismatch"
        );
        if self.len == 0 {
            return &[];
        }
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr() as *const T, self.len) }
    }

    pub unsafe fn as_slice_mut<T: 'static>(&mut self, tick: u32) -> &mut [T] {
        assert_eq!(
            self.item_layout.size(),
            std::mem::size_of::<T>(),
            "column type size mismatch"
        );
        for t in &mut self.changed_ticks {
            *t = tick;
        }
        if self.len == 0 {
            return &mut [];
        }
        unsafe { std::slice::from_raw_parts_mut(self.ptr.as_ptr() as *mut T, self.len) }
    }

    pub fn swap_remove_drop(&mut self, row: usize) {
        assert!(row < self.len, "swap_remove row out of bounds");
        let size = self.item_layout.size();
        let last = self.len - 1;
        if size > 0 {
            unsafe {
                let target = self.ptr.as_ptr().add(row * size);
                (self.drop_fn)(target);
                if row != last {
                    let src = self.ptr.as_ptr().add(last * size);
                    std::ptr::copy_nonoverlapping(src, target, size);
                }
            }
        }
        self.len -= 1;
        self.added_ticks.swap_remove(row);
        self.changed_ticks.swap_remove(row);
    }

    pub unsafe fn swap_remove_move_to(&mut self, row: usize, dst: &mut Column, tick: u32) {
        assert!(row < self.len, "swap_remove_move_to row out of bounds");
        assert_eq!(self.item_layout, dst.item_layout, "column layout mismatch");
        let size = self.item_layout.size();
        let last = self.len - 1;
        let added = self.added_ticks.swap_remove(row);
        self.changed_ticks.swap_remove(row);
        if dst.len == dst.cap {
            dst.grow();
        }
        if size > 0 {
            unsafe {
                let src = self.ptr.as_ptr().add(row * size);
                let dst_ptr = dst.ptr.as_ptr().add(dst.len * size);
                std::ptr::copy_nonoverlapping(src, dst_ptr, size);
                if row != last {
                    let tail = self.ptr.as_ptr().add(last * size);
                    std::ptr::copy_nonoverlapping(tail, src, size);
                }
            }
        }
        dst.len += 1;
        dst.added_ticks.push(added);
        dst.changed_ticks.push(tick);
        self.len -= 1;
    }

    fn grow(&mut self) {
        let size = self.item_layout.size();
        let new_cap = if self.cap == 0 { 16 } else { self.cap * 2 };
        if size == 0 {
            self.cap = new_cap;
            return;
        }
        let align = self.item_layout.align();
        let new_bytes = new_cap * size;
        let new_ptr = if self.cap == 0 {
            let layout = Layout::from_size_align(new_bytes, align).expect("valid alloc layout");
            unsafe { alloc(layout) }
        } else {
            let old_layout =
                Layout::from_size_align(self.cap * size, align).expect("valid old layout");
            unsafe { realloc(self.ptr.as_ptr(), old_layout, new_bytes) }
        };
        self.ptr = NonNull::new(new_ptr).expect("column allocation failed");
        self.cap = new_cap;
    }
}

impl Drop for Column {
    fn drop(&mut self) {
        let size = self.item_layout.size();
        if size > 0 && self.cap > 0 {
            for i in 0..self.len {
                unsafe {
                    (self.drop_fn)(self.ptr.as_ptr().add(i * size));
                }
            }
            let layout = Layout::from_size_align(self.cap * size, self.item_layout.align())
                .expect("valid drop layout");
            unsafe {
                dealloc(self.ptr.as_ptr(), layout);
            }
        }
    }
}
