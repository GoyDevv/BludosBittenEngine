use std::alloc::{Layout, alloc, dealloc, handle_alloc_error, realloc};
use std::any::TypeId;
use std::num::NonZeroUsize;
use std::ptr::NonNull;

pub struct Column {
    ptr: NonNull<u8>,
    type_id: TypeId,
    item_layout: Layout,
    needs_drop: bool,
    len: usize,
    cap: usize,
    drop_fn: unsafe fn(*mut u8),
    added_ticks: Vec<u32>,
    changed_ticks: Vec<u32>,
}

unsafe impl Send for Column {}
unsafe impl Sync for Column {}

struct FillHoleGuard {
    dst: *mut u8,
    src: *const u8,
    size: usize,
    copy_needed: bool,
}

impl Drop for FillHoleGuard {
    fn drop(&mut self) {
        if self.copy_needed && self.size > 0 {
            unsafe {
                std::ptr::copy_nonoverlapping(self.src, self.dst, self.size);
            }
        }
    }
}

impl Column {
    fn aligned_dangling(align: usize) -> NonNull<u8> {
        match NonZeroUsize::new(align) {
            Some(nz) => NonNull::without_provenance(nz),
            None => NonNull::dangling(),
        }
    }

    pub fn new<T: Send + Sync + 'static>() -> Self {
        let raw_layout = Layout::new::<T>();
        let align = raw_layout.align().max(16);
        let size = raw_layout.size();
        let item_layout = match Layout::from_size_align(size, align) {
            Ok(layout) => layout,
            Err(_) => raw_layout,
        };
        unsafe fn drop_item<T>(ptr: *mut u8) {
            unsafe {
                std::ptr::drop_in_place(ptr as *mut T);
            }
        }
        Self {
            ptr: Self::aligned_dangling(item_layout.align()),
            type_id: TypeId::of::<T>(),
            item_layout,
            needs_drop: std::mem::needs_drop::<T>(),
            len: 0,
            cap: 0,
            drop_fn: drop_item::<T>,
            added_ticks: Vec::new(),
            changed_ticks: Vec::new(),
        }
    }

    pub fn clone_empty(&self) -> Self {
        Self {
            ptr: Self::aligned_dangling(self.item_layout.align()),
            type_id: self.type_id,
            item_layout: self.item_layout,
            needs_drop: self.needs_drop,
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

    #[inline]
    pub fn added_tick(&self, row: usize) -> u32 {
        self.added_ticks[row]
    }

    #[inline]
    pub fn changed_tick(&self, row: usize) -> u32 {
        self.changed_ticks[row]
    }

    pub fn reserve_one(&mut self) {
        if self.len == self.cap {
            self.grow();
        }
        self.added_ticks.reserve(1);
        self.changed_ticks.reserve(1);
    }

    /// Pushes a raw type-erased component value by shallow bitwise move.
    ///
    /// # Safety
    /// - `src` must point to a valid, initialized value of this column's component type
    ///   with size matching `self.item_layout.size()`.
    /// - Ownership of the value at `src` is transferred to the column; the caller must
    ///   not drop the original value (e.g. wrap in `ManuallyDrop` / `mem::forget`).
    /// - `src` must not overlap the column's internal allocation.
    pub unsafe fn push_raw(&mut self, src: *const u8, tick: u32) {
        self.reserve_one();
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

    /// Returns a const pointer to the initialized component stored at `row`.
    ///
    /// # Safety
    /// - Caller must only cast and dereference the returned pointer as the column's
    ///   exact component type `T` (`TypeId::of::<T>() == self.type_id`).
    /// - The returned pointer is invalidated by any subsequent mutable operation on `self`.
    pub unsafe fn get_ptr(&self, row: usize) -> *const u8 {
        assert!(row < self.len, "column row out of bounds");
        let size = self.item_layout.size();
        if size == 0 {
            self.ptr.as_ptr()
        } else {
            unsafe { self.ptr.as_ptr().add(row * size) }
        }
    }

    /// Returns a mutable pointer to the initialized component stored at `row` and
    /// records `tick` as its last changed tick.
    ///
    /// # Safety
    /// - Caller must only cast and mutate the returned pointer as the column's exact
    ///   component type `T` (`TypeId::of::<T>() == self.type_id`).
    /// - Caller must preserve type validity and must not alias the returned pointer.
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

    /// Views the initialized elements of this column as a typed slice `&[T]`.
    ///
    /// # Safety
    /// - `T` must be the exact component type stored in this column (runtime `TypeId`,
    ///   size, and alignment assertions are also enforced).
    /// - All `self.len` elements must be validly initialized values of `T`.
    pub unsafe fn as_slice<T: 'static>(&self) -> &[T] {
        assert_eq!(self.type_id, TypeId::of::<T>(), "column type mismatch");
        assert_eq!(
            self.item_layout.size(),
            std::mem::size_of::<T>(),
            "column type size mismatch"
        );
        assert!(
            self.item_layout.align() >= std::mem::align_of::<T>(),
            "column type alignment mismatch"
        );
        if self.len == 0 {
            return &[];
        }
        unsafe { std::slice::from_raw_parts(self.ptr.as_ptr() as *const T, self.len) }
    }

    /// Views the initialized elements of this column as a mutable typed slice `&mut [T]`
    /// and updates every row's changed tick to `tick`.
    ///
    /// # Safety
    /// - `T` must be the exact component type stored in this column (runtime `TypeId`,
    ///   size, and alignment assertions are also enforced).
    /// - All `self.len` elements must be validly initialized values of `T`.
    pub unsafe fn as_slice_mut<T: 'static>(&mut self, tick: u32) -> &mut [T] {
        assert_eq!(self.type_id, TypeId::of::<T>(), "column type mismatch");
        assert_eq!(
            self.item_layout.size(),
            std::mem::size_of::<T>(),
            "column type size mismatch"
        );
        assert!(
            self.item_layout.align() >= std::mem::align_of::<T>(),
            "column type alignment mismatch"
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
        self.len = last;
        self.added_ticks.swap_remove(row);
        self.changed_ticks.swap_remove(row);
        if size > 0 {
            unsafe {
                let target = self.ptr.as_ptr().add(row * size);
                let src = self.ptr.as_ptr().add(last * size);
                let _guard = FillHoleGuard {
                    dst: target,
                    src,
                    size,
                    copy_needed: row != last,
                };
                if self.needs_drop {
                    (self.drop_fn)(target);
                }
            }
        } else if self.needs_drop {
            unsafe {
                (self.drop_fn)(self.ptr.as_ptr());
            }
        }
    }

    /// Removes the element at `row` via swap-remove and moves it into `dst`.
    ///
    /// # Safety
    /// - `self` and `dst` must store the exact same component type and layout (enforced
    ///   by runtime assertions) and must not alias the same backing allocation.
    /// - `row` must be in bounds (`row < self.len`).
    pub unsafe fn swap_remove_move_to(&mut self, row: usize, dst: &mut Column, tick: u32) {
        assert!(row < self.len, "swap_remove_move_to row out of bounds");
        assert_eq!(self.type_id, dst.type_id, "column type mismatch");
        assert_eq!(self.item_layout, dst.item_layout, "column layout mismatch");
        dst.reserve_one();
        let size = self.item_layout.size();
        let last = self.len - 1;
        let added = self.added_ticks.swap_remove(row);
        self.changed_ticks.swap_remove(row);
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
        self.len = last;
    }

    fn grow(&mut self) {
        let size = self.item_layout.size();
        let new_cap = if self.cap == 0 {
            16usize
        } else {
            match self.cap.checked_mul(2) {
                Some(c) => c,
                None => handle_alloc_error(self.item_layout),
            }
        };
        if size == 0 {
            self.cap = new_cap;
            return;
        }
        let align = self.item_layout.align();
        let new_bytes = match new_cap.checked_mul(size) {
            Some(b) if b <= isize::MAX as usize => b,
            _ => handle_alloc_error(self.item_layout),
        };
        let new_layout = match Layout::from_size_align(new_bytes, align) {
            Ok(l) => l,
            Err(_) => handle_alloc_error(self.item_layout),
        };
        let new_ptr = if self.cap == 0 {
            // SAFETY: `new_layout` has non-zero size (`size > 0 && new_cap >= 16`) and valid alignment.
            unsafe { alloc(new_layout) }
        } else {
            let old_bytes = match self.cap.checked_mul(size) {
                Some(b) => b,
                None => handle_alloc_error(self.item_layout),
            };
            let old_layout = match Layout::from_size_align(old_bytes, align) {
                Ok(l) => l,
                Err(_) => handle_alloc_error(self.item_layout),
            };
            // SAFETY: `self.ptr` was allocated with `old_layout` by the global allocator and `new_bytes > 0`.
            unsafe { realloc(self.ptr.as_ptr(), old_layout, new_bytes) }
        };
        match NonNull::new(new_ptr) {
            Some(p) => {
                self.ptr = p;
                self.cap = new_cap;
            }
            None => handle_alloc_error(new_layout),
        }
    }
}

impl Drop for Column {
    fn drop(&mut self) {
        let size = self.item_layout.size();
        let len = self.len;
        self.len = 0;
        if size == 0 {
            if self.needs_drop {
                for _ in 0..len {
                    unsafe {
                        (self.drop_fn)(self.ptr.as_ptr());
                    }
                }
            }
            return;
        }
        if self.cap > 0 {
            struct DeallocGuard {
                ptr: NonNull<u8>,
                layout: Option<Layout>,
            }
            impl Drop for DeallocGuard {
                fn drop(&mut self) {
                    if let Some(layout) = self.layout {
                        unsafe {
                            dealloc(self.ptr.as_ptr(), layout);
                        }
                    }
                }
            }
            let layout = self
                .cap
                .checked_mul(size)
                .and_then(|bytes| Layout::from_size_align(bytes, self.item_layout.align()).ok());
            let _dealloc = DeallocGuard {
                ptr: self.ptr,
                layout,
            };
            if self.needs_drop {
                for i in 0..len {
                    unsafe {
                        (self.drop_fn)(self.ptr.as_ptr().add(i * size));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[repr(align(32))]
    struct AlignedZst;

    static ZST_DROPS: AtomicUsize = AtomicUsize::new(0);

    #[repr(align(16))]
    struct DropZst;

    impl Drop for DropZst {
        fn drop(&mut self) {
            ZST_DROPS.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct PanicOnDrop {
        id: usize,
        drops: Arc<AtomicUsize>,
        panic_id: usize,
    }

    impl Drop for PanicOnDrop {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::SeqCst);
            if self.id == self.panic_id {
                panic!("intentional drop panic");
            }
        }
    }

    #[test]
    fn overaligned_zst_slice_and_drop_are_sound() {
        let mut col = Column::new::<AlignedZst>();
        let z = AlignedZst;
        unsafe {
            col.push_raw(&z as *const AlignedZst as *const u8, 1);
            col.push_raw(&z as *const AlignedZst as *const u8, 2);
            let s = col.as_slice::<AlignedZst>();
            assert_eq!(s.len(), 2);
            assert_eq!((s.as_ptr() as usize) % 32, 0);
        }

        ZST_DROPS.store(0, Ordering::SeqCst);
        {
            let mut dcol = Column::new::<DropZst>();
            for _ in 0..3 {
                let mut dz = std::mem::ManuallyDrop::new(DropZst);
                unsafe {
                    dcol.push_raw(&mut *dz as *mut DropZst as *const u8, 1);
                }
            }
            dcol.swap_remove_drop(1);
            assert_eq!(ZST_DROPS.load(Ordering::SeqCst), 1);
        }
        assert_eq!(ZST_DROPS.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn panicking_drop_does_not_double_drop() {
        let drops = Arc::new(AtomicUsize::new(0));
        let mut col = Column::new::<PanicOnDrop>();
        for id in 0..3 {
            let mut item = std::mem::ManuallyDrop::new(PanicOnDrop {
                id,
                drops: Arc::clone(&drops),
                panic_id: 0,
            });
            unsafe {
                col.push_raw(&mut *item as *mut PanicOnDrop as *const u8, 1);
            }
        }
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            col.swap_remove_drop(0);
        }));
        assert!(res.is_err());
        assert_eq!(col.len(), 2);
        drop(col);
        assert_eq!(drops.load(Ordering::SeqCst), 3);
    }

    #[test]
    #[should_panic(expected = "column type mismatch")]
    fn as_slice_rejects_mismatched_type_same_size() {
        let mut col = Column::new::<u32>();
        let v = 7u32;
        unsafe {
            col.push_raw(&v as *const u32 as *const u8, 1);
            let _ = col.as_slice::<f32>();
        }
    }
}
