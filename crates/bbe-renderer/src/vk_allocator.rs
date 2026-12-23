use ash::vk;
use ash::vk::Handle as _;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

pub const DEFAULT_DEVICE_SLAB_BYTES: u64 = 16 * 1024 * 1024;
pub const DEFAULT_HOST_SLAB_BYTES: u64 = 8 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SlabKind {
    Buffer,
    Image,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SubAllocToken {
    pub slab_id: u32,
    pub offset: u64,
    pub size: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct AllocatorStats {
    pub vk_allocate_calls: u64,
    pub vk_free_calls: u64,
    pub suballoc_hits: u64,
    pub dedicated_allocs: u64,
    pub active_suballocs: usize,
    pub active_slab_count: usize,
    pub active_bytes: u64,
    pub total_slab_bytes: u64,
}

#[derive(Debug, Clone, Copy)]
struct FreeSpan {
    offset: u64,
    size: u64,
}

#[derive(Debug)]
pub struct FreeListSlab {
    pub id: u32,
    pub memory_type_index: u32,
    pub kind: SlabKind,
    pub host_visible: bool,
    pub size: u64,
    pub memory: vk::DeviceMemory,
    mapped_base: usize,
    free_spans: Vec<FreeSpan>,
    active_count: usize,
    active_bytes: u64,
}

impl FreeListSlab {
    pub fn new(
        id: u32,
        memory_type_index: u32,
        kind: SlabKind,
        host_visible: bool,
        size: u64,
        memory: vk::DeviceMemory,
        mapped_base: *mut u8,
    ) -> Self {
        Self {
            id,
            memory_type_index,
            kind,
            host_visible,
            size,
            memory,
            mapped_base: mapped_base as usize,
            free_spans: vec![FreeSpan { offset: 0, size }],
            active_count: 0,
            active_bytes: 0,
        }
    }

    pub fn try_alloc(&mut self, size: u64, alignment: u64) -> Option<(SubAllocToken, *mut u8)> {
        let req_size = size.max(1);
        let align = alignment.max(1);
        let mut best_idx: Option<usize> = None;
        let mut best_waste = u64::MAX;
        let mut best_aligned_offset = 0u64;

        for (i, span) in self.free_spans.iter().enumerate() {
            let aligned = align_up(span.offset, align)?;
            let pad = aligned.saturating_sub(span.offset);
            let total_need = pad.checked_add(req_size)?;
            if total_need <= span.size {
                let waste = span.size - total_need;
                if waste < best_waste {
                    best_waste = waste;
                    best_idx = Some(i);
                    best_aligned_offset = aligned;
                    if waste == 0 {
                        break;
                    }
                }
            }
        }

        let idx = best_idx?;
        let span = self.free_spans.remove(idx);
        let pad = best_aligned_offset - span.offset;
        let tail_offset = best_aligned_offset + req_size;
        let tail_size = (span.offset + span.size) - tail_offset;

        if tail_size > 0 {
            self.free_spans.insert(
                idx,
                FreeSpan {
                    offset: tail_offset,
                    size: tail_size,
                },
            );
        }
        if pad > 0 {
            self.free_spans.insert(
                idx,
                FreeSpan {
                    offset: span.offset,
                    size: pad,
                },
            );
        }

        self.active_count += 1;
        self.active_bytes += req_size;
        let mapped_ptr = if self.mapped_base != 0 {
            (self.mapped_base + best_aligned_offset as usize) as *mut u8
        } else {
            std::ptr::null_mut()
        };
        Some((
            SubAllocToken {
                slab_id: self.id,
                offset: best_aligned_offset,
                size: req_size,
            },
            mapped_ptr,
        ))
    }

    pub fn free(&mut self, offset: u64, size: u64) -> bool {
        if size == 0 || offset.saturating_add(size) > self.size || self.active_count == 0 {
            return false;
        }
        let pos = self
            .free_spans
            .binary_search_by_key(&offset, |s| s.offset)
            .unwrap_or_else(|p| p);
        self.free_spans.insert(pos, FreeSpan { offset, size });

        // Coalesce with next span if contiguous.
        if pos + 1 < self.free_spans.len() {
            let cur_end = self.free_spans[pos].offset + self.free_spans[pos].size;
            if cur_end == self.free_spans[pos + 1].offset {
                self.free_spans[pos].size += self.free_spans[pos + 1].size;
                self.free_spans.remove(pos + 1);
            }
        }
        // Coalesce with previous span if contiguous.
        if pos > 0 {
            let prev_end = self.free_spans[pos - 1].offset + self.free_spans[pos - 1].size;
            if prev_end == self.free_spans[pos].offset {
                self.free_spans[pos - 1].size += self.free_spans[pos].size;
                self.free_spans.remove(pos);
            }
        }

        self.active_count = self.active_count.saturating_sub(1);
        self.active_bytes = self.active_bytes.saturating_sub(size);
        true
    }

    pub fn is_empty(&self) -> bool {
        self.active_count == 0
    }
}

pub fn align_up(value: u64, alignment: u64) -> Option<u64> {
    if alignment <= 1 {
        return Some(value);
    }
    let rem = value % alignment;
    if rem == 0 {
        Some(value)
    } else {
        value.checked_add(alignment - rem)
    }
}

pub struct SubAllocationResult {
    pub memory: vk::DeviceMemory,
    pub offset: u64,
    pub mapped: *mut u8,
    pub token: Option<SubAllocToken>,
}

pub struct VkSubAllocator {
    next_slab_id: u32,
    slabs: Vec<FreeListSlab>,
    stats: AllocatorStats,
    device_slab_bytes: u64,
    host_slab_bytes: u64,
}

impl Default for VkSubAllocator {
    fn default() -> Self {
        Self::new()
    }
}

impl VkSubAllocator {
    pub fn new() -> Self {
        Self {
            next_slab_id: 1,
            slabs: Vec::new(),
            stats: AllocatorStats::default(),
            device_slab_bytes: DEFAULT_DEVICE_SLAB_BYTES,
            host_slab_bytes: DEFAULT_HOST_SLAB_BYTES,
        }
    }

    pub fn stats(&self) -> AllocatorStats {
        let mut s = self.stats;
        s.active_slab_count = self.slabs.len();
        s.total_slab_bytes = self.slabs.iter().map(|sl| sl.size).sum();
        s.active_suballocs = self.slabs.iter().map(|sl| sl.active_count).sum();
        s.active_bytes = self.slabs.iter().map(|sl| sl.active_bytes).sum();
        s
    }

    pub fn allocate(
        &mut self,
        device: &ash::Device,
        req: vk::MemoryRequirements,
        memory_type_index: u32,
        kind: SlabKind,
        host_visible: bool,
    ) -> Result<SubAllocationResult, vk::Result> {
        let slab_size = if host_visible {
            self.host_slab_bytes
        } else {
            self.device_slab_bytes
        };
        // Dedicated fallback for large resources (> half a slab) avoids pinning huge slabs.
        if req.size > slab_size / 2 {
            let alloc_info = vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(memory_type_index);
            // SAFETY: `device` is a valid logical device and `memory_type_index` was validated against physical device properties.
            let memory = unsafe { device.allocate_memory(&alloc_info, None) }?;
            let mapped = if host_visible {
                // SAFETY: `memory` was allocated from a HOST_VISIBLE memory type and is not yet mapped.
                match unsafe {
                    device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
                } {
                    Ok(ptr) => ptr as *mut u8,
                    Err(e) => {
                        // SAFETY: `memory` was just allocated and is unused on error.
                        unsafe { device.free_memory(memory, None) };
                        return Err(e);
                    }
                }
            } else {
                std::ptr::null_mut()
            };
            self.stats.vk_allocate_calls += 1;
            self.stats.dedicated_allocs += 1;
            return Ok(SubAllocationResult {
                memory,
                offset: 0,
                mapped,
                token: None,
            });
        }

        for slab in &mut self.slabs {
            if slab.memory_type_index == memory_type_index
                && slab.kind == kind
                && slab.host_visible == host_visible
                && let Some((token, mapped)) = slab.try_alloc(req.size, req.alignment)
            {
                self.stats.suballoc_hits += 1;
                return Ok(SubAllocationResult {
                    memory: slab.memory,
                    offset: token.offset,
                    mapped,
                    token: Some(token),
                });
            }
        }

        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(slab_size)
            .memory_type_index(memory_type_index);
        // SAFETY: `device` is valid; slab size is > 0 and memory_type_index is valid.
        let memory = unsafe { device.allocate_memory(&alloc_info, None) }?;
        let mapped_base = if host_visible {
            // SAFETY: `memory` is HOST_VISIBLE and persistently mapped for the lifetime of the slab.
            match unsafe {
                device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty())
            } {
                Ok(ptr) => ptr as *mut u8,
                Err(e) => {
                    // SAFETY: `memory` was just allocated and is unused on error.
                    unsafe { device.free_memory(memory, None) };
                    return Err(e);
                }
            }
        } else {
            std::ptr::null_mut()
        };
        self.stats.vk_allocate_calls += 1;
        let slab_id = self.next_slab_id;
        self.next_slab_id = self.next_slab_id.wrapping_add(1).max(1);
        let mut slab = FreeListSlab::new(
            slab_id,
            memory_type_index,
            kind,
            host_visible,
            slab_size,
            memory,
            mapped_base,
        );
        let Some((token, mapped)) = slab.try_alloc(req.size, req.alignment) else {
            if host_visible {
                // SAFETY: `memory` was persistently mapped above.
                unsafe { device.unmap_memory(memory) };
            }
            // SAFETY: `memory` is unused on allocation failure.
            unsafe { device.free_memory(memory, None) };
            return Err(vk::Result::ERROR_OUT_OF_DEVICE_MEMORY);
        };
        self.slabs.push(slab);
        self.stats.suballoc_hits += 1;
        Ok(SubAllocationResult {
            memory,
            offset: token.offset,
            mapped,
            token: Some(token),
        })
    }

    pub fn free(&mut self, device: &ash::Device, token: SubAllocToken) {
        let Some(pos) = self.slabs.iter().position(|s| s.id == token.slab_id) else {
            return;
        };
        let _ = self.slabs[pos].free(token.offset, token.size);
        // Reclaim excess empty slabs if another slab of the same (type, kind, host_visible) exists.
        if self.slabs[pos].is_empty() {
            let key = (
                self.slabs[pos].memory_type_index,
                self.slabs[pos].kind,
                self.slabs[pos].host_visible,
            );
            let same_pool_count = self
                .slabs
                .iter()
                .filter(|s| (s.memory_type_index, s.kind, s.host_visible) == key)
                .count();
            if same_pool_count > 1 {
                let slab = self.slabs.remove(pos);
                if slab.host_visible {
                    // SAFETY: slab is empty and persistently mapped while alive.
                    unsafe { device.unmap_memory(slab.memory) };
                }
                // SAFETY: no active allocations remain in `slab`.
                unsafe { device.free_memory(slab.memory, None) };
                self.stats.vk_free_calls += 1;
            }
        }
    }

    pub fn destroy_all(&mut self, device: &ash::Device) {
        for slab in self.slabs.drain(..) {
            if slab.host_visible {
                // SAFETY: device is shutting down after all GPU work has completed.
                unsafe { device.unmap_memory(slab.memory) };
            }
            // SAFETY: all bound buffers/images referencing this slab have been destroyed.
            unsafe { device.free_memory(slab.memory, None) };
            self.stats.vk_free_calls += 1;
        }
    }
}

fn registry() -> &'static Mutex<HashMap<u64, VkSubAllocator>> {
    static REG: OnceLock<Mutex<HashMap<u64, VkSubAllocator>>> = OnceLock::new();
    REG.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn register_device(device: &ash::Device) {
    let key = device.handle().as_raw();
    if let Ok(mut map) = registry().lock() {
        map.entry(key).or_insert_with(VkSubAllocator::new);
    }
}

pub fn unregister_and_destroy_device(device: &ash::Device) {
    let key = device.handle().as_raw();
    if let Ok(mut map) = registry().lock()
        && let Some(mut alloc) = map.remove(&key)
    {
        alloc.destroy_all(device);
    }
}

/// Disarmable RAII guard ensuring `unregister_and_destroy_device` runs if renderer
/// initialization returns `Err` after `register_device`.
pub struct DeviceAllocGuard {
    device: Option<ash::Device>,
}

impl DeviceAllocGuard {
    pub fn register(device: &ash::Device) -> Self {
        register_device(device);
        Self {
            device: Some(device.clone()),
        }
    }

    pub fn disarm(mut self) {
        self.device = None;
    }
}

impl Drop for DeviceAllocGuard {
    fn drop(&mut self) {
        if let Some(dev) = self.device.take() {
            unregister_and_destroy_device(&dev);
        }
    }
}

pub fn stats_for_device(device: &ash::Device) -> Option<AllocatorStats> {
    let key = device.handle().as_raw();
    registry()
        .lock()
        .ok()
        .and_then(|map| map.get(&key).map(VkSubAllocator::stats))
}

pub fn allocate_for_device(
    device: &ash::Device,
    req: vk::MemoryRequirements,
    memory_type_index: u32,
    kind: SlabKind,
    host_visible: bool,
) -> Result<SubAllocationResult, vk::Result> {
    let key = device.handle().as_raw();
    if let Ok(mut map) = registry().lock()
        && let Some(alloc) = map.get_mut(&key)
    {
        return alloc.allocate(device, req, memory_type_index, kind, host_visible);
    }
    // Fallback if device is not registered (e.g. standalone helper call).
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(memory_type_index);
    // SAFETY: `device` is valid and `memory_type_index` is validated by caller.
    let memory = unsafe { device.allocate_memory(&alloc_info, None) }?;
    let mapped = if host_visible {
        // SAFETY: `memory` is HOST_VISIBLE.
        unsafe { device.map_memory(memory, 0, vk::WHOLE_SIZE, vk::MemoryMapFlags::empty()) }
            .inspect_err(|_| {
                // SAFETY: `memory` is unused on error.
                unsafe { device.free_memory(memory, None) };
            })? as *mut u8
    } else {
        std::ptr::null_mut()
    };
    Ok(SubAllocationResult {
        memory,
        offset: 0,
        mapped,
        token: None,
    })
}

pub fn free_for_device(device: &ash::Device, token: SubAllocToken) {
    let key = device.handle().as_raw();
    if let Ok(mut map) = registry().lock()
        && let Some(alloc) = map.get_mut(&key)
    {
        alloc.free(device, token);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slab_alignment_and_coalescing_reclaims_full_capacity() {
        let mut slab = FreeListSlab::new(
            1,
            0,
            SlabKind::Buffer,
            true,
            4096,
            vk::DeviceMemory::null(),
            0x1000 as *mut u8,
        );
        let (a, ptr_a) = slab.try_alloc(100, 16).expect("alloc a");
        let (b, ptr_b) = slab.try_alloc(200, 256).expect("alloc b");
        let (c, _) = slab.try_alloc(512, 64).expect("alloc c");
        assert_eq!(a.offset, 0);
        assert_eq!(b.offset, 256);
        assert_eq!(b.offset % 256, 0);
        assert_eq!(ptr_a as usize, 0x1000);
        assert_eq!(ptr_b as usize, 0x1000 + 256);
        assert_eq!(c.offset % 64, 0);

        assert!(slab.free(b.offset, b.size));
        assert!(slab.free(a.offset, a.size));
        assert!(slab.free(c.offset, c.size));
        assert!(slab.is_empty());
        assert_eq!(slab.free_spans.len(), 1);
        assert_eq!(slab.free_spans[0].offset, 0);
        assert_eq!(slab.free_spans[0].size, 4096);

        // Full 4096 allocation must succeed after coalescing.
        let (full, _) = slab.try_alloc(4096, 256).expect("full alloc after coalesce");
        assert_eq!(full.offset, 0);
        assert_eq!(full.size, 4096);
    }
}
