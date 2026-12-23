use bbe_core::math::{Mat4, Vec3, Vec4};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};

pub const OCCLUDER_GRID_W: usize = 32;
pub const OCCLUDER_GRID_H: usize = 18;
pub const OCCLUDER_GRID_LEN: usize = OCCLUDER_GRID_W * OCCLUDER_GRID_H;

#[derive(Clone, Copy, Debug)]
pub struct BvhEntry {
    pub aabb_min: Vec3,
    pub aabb_max: Vec3,
    pub center: Vec3,
    pub radius: f32,
    pub item_index: u32,
}

#[derive(Clone, Copy, Debug)]
struct BvhNode {
    aabb_min: Vec3,
    aabb_max: Vec3,
    left_or_first: u32,
    count: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FrustumClass {
    Outside,
    Intersect,
    Inside,
}

fn classify_aabb_frustum(planes: &[[f32; 4]; 6], bmin: Vec3, bmax: Vec3) -> FrustumClass {
    let mut all_inside = true;
    for p in planes {
        let px = if p[0] >= 0.0 { bmax.x } else { bmin.x };
        let py = if p[1] >= 0.0 { bmax.y } else { bmin.y };
        let pz = if p[2] >= 0.0 { bmax.z } else { bmin.z };
        if p[0] * px + p[1] * py + p[2] * pz + p[3] < 0.0 {
            return FrustumClass::Outside;
        }
        let nx = if p[0] >= 0.0 { bmin.x } else { bmax.x };
        let ny = if p[1] >= 0.0 { bmin.y } else { bmax.y };
        let nz = if p[2] >= 0.0 { bmin.z } else { bmax.z };
        if p[0] * nx + p[1] * ny + p[2] * nz + p[3] < 0.0 {
            all_inside = false;
        }
    }
    if all_inside {
        FrustumClass::Inside
    } else {
        FrustumClass::Intersect
    }
}

fn aabb_intersects_sphere(bmin: Vec3, bmax: Vec3, center: Vec3, radius: f32) -> bool {
    let closest = center.clamp(bmin, bmax);
    (closest - center).length_squared() <= radius * radius
}

#[derive(Clone, Debug)]
pub struct CoarseOccluderGrid {
    depth: [f32; OCCLUDER_GRID_LEN],
    active: bool,
}

impl Default for CoarseOccluderGrid {
    fn default() -> Self {
        Self {
            depth: [0.0; OCCLUDER_GRID_LEN],
            active: false,
        }
    }
}

impl CoarseOccluderGrid {
    pub fn clear(&mut self) {
        self.depth.fill(0.0);
        self.active = false;
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn rasterize_inner_aabb(&mut self, vp: &Mat4, bmin: Vec3, bmax: Vec3) {
        let center = (bmin + bmax) * 0.5;
        let half = (bmax - bmin) * 0.35;
        if half.x < 0.25 && half.y < 0.25 && half.z < 0.25 {
            return;
        }
        let imin = center - half;
        let imax = center + half;
        let corners = [
            Vec3::new(imin.x, imin.y, imin.z),
            Vec3::new(imax.x, imin.y, imin.z),
            Vec3::new(imin.x, imax.y, imin.z),
            Vec3::new(imax.x, imax.y, imin.z),
            Vec3::new(imin.x, imin.y, imax.z),
            Vec3::new(imax.x, imin.y, imax.z),
            Vec3::new(imin.x, imax.y, imax.z),
            Vec3::new(imax.x, imax.y, imax.z),
        ];
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        // Reverse-Z: smaller NDC z is farther away.
        let mut far_z = 1.0f32;
        for c in &corners {
            let clip = *vp * Vec4::new(c.x, c.y, c.z, 1.0);
            if clip.w <= 0.1 {
                return;
            }
            let inv_w = 1.0 / clip.w;
            let nx = clip.x * inv_w;
            let ny = clip.y * inv_w;
            let nz = clip.z * inv_w;
            if !(0.0..=1.0).contains(&nz) {
                return;
            }
            min_x = min_x.min(nx);
            max_x = max_x.max(nx);
            min_y = min_y.min(ny);
            max_y = max_y.max(ny);
            far_z = far_z.min(nz);
        }
        let u0 = (min_x * 0.5 + 0.5).clamp(0.0, 1.0);
        let u1 = (max_x * 0.5 + 0.5).clamp(0.0, 1.0);
        let v0 = (0.5 - max_y * 0.5).clamp(0.0, 1.0);
        let v1 = (0.5 - min_y * 0.5).clamp(0.0, 1.0);
        let x0 = ((u0 * OCCLUDER_GRID_W as f32).ceil() as usize).min(OCCLUDER_GRID_W);
        let x1 = ((u1 * OCCLUDER_GRID_W as f32).floor() as usize).min(OCCLUDER_GRID_W);
        let y0 = ((v0 * OCCLUDER_GRID_H as f32).ceil() as usize).min(OCCLUDER_GRID_H);
        let y1 = ((v1 * OCCLUDER_GRID_H as f32).floor() as usize).min(OCCLUDER_GRID_H);
        if x1 <= x0 + 1 || y1 <= y0 + 1 {
            return;
        }
        for y in y0..y1 {
            let row = y * OCCLUDER_GRID_W;
            for x in x0..x1 {
                let idx = row + x;
                if far_z > self.depth[idx] {
                    self.depth[idx] = far_z;
                    self.active = true;
                }
            }
        }
    }

    pub fn is_aabb_occluded(&self, vp: &Mat4, bmin: Vec3, bmax: Vec3) -> bool {
        if !self.active {
            return false;
        }
        let corners = [
            Vec3::new(bmin.x, bmin.y, bmin.z),
            Vec3::new(bmax.x, bmin.y, bmin.z),
            Vec3::new(bmin.x, bmax.y, bmin.z),
            Vec3::new(bmax.x, bmax.y, bmin.z),
            Vec3::new(bmin.x, bmin.y, bmax.z),
            Vec3::new(bmax.x, bmin.y, bmax.z),
            Vec3::new(bmin.x, bmax.y, bmax.z),
            Vec3::new(bmax.x, bmax.y, bmax.z),
        ];
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        // Reverse-Z: larger NDC z is closer to camera.
        let mut near_z = 0.0f32;
        for c in &corners {
            let clip = *vp * Vec4::new(c.x, c.y, c.z, 1.0);
            if clip.w <= 0.05 {
                return false;
            }
            let inv_w = 1.0 / clip.w;
            let nx = clip.x * inv_w;
            let ny = clip.y * inv_w;
            let nz = clip.z * inv_w;
            min_x = min_x.min(nx);
            max_x = max_x.max(nx);
            min_y = min_y.min(ny);
            max_y = max_y.max(ny);
            near_z = near_z.max(nz);
        }
        if near_z >= 1.0 {
            return false;
        }
        let u0 = (min_x * 0.5 + 0.5).clamp(0.0, 1.0);
        let u1 = (max_x * 0.5 + 0.5).clamp(0.0, 1.0);
        let v0 = (0.5 - max_y * 0.5).clamp(0.0, 1.0);
        let v1 = (0.5 - min_y * 0.5).clamp(0.0, 1.0);
        let x0 = ((u0 * OCCLUDER_GRID_W as f32).floor() as usize).min(OCCLUDER_GRID_W - 1);
        let x1 = ((u1 * OCCLUDER_GRID_W as f32).ceil() as usize)
            .clamp(x0 + 1, OCCLUDER_GRID_W);
        let y0 = ((v0 * OCCLUDER_GRID_H as f32).floor() as usize).min(OCCLUDER_GRID_H - 1);
        let y1 = ((v1 * OCCLUDER_GRID_H as f32).ceil() as usize)
            .clamp(y0 + 1, OCCLUDER_GRID_H);
        let test_z = near_z + 1e-3;
        for y in y0..y1 {
            let row = y * OCCLUDER_GRID_W;
            for x in x0..x1 {
                if test_z >= self.depth[row + x] {
                    return false;
                }
            }
        }
        true
    }
}

#[derive(Clone, Debug, Default)]
pub struct SceneSpatialBvh {
    nodes: Vec<BvhNode>,
    items: Vec<u32>,
}

impl SceneSpatialBvh {
    pub fn build(entries: &[BvhEntry]) -> Self {
        if entries.is_empty() {
            return Self::default();
        }
        let mut work: Vec<BvhEntry> = entries.to_vec();
        let mut nodes: Vec<BvhNode> = Vec::with_capacity(entries.len().saturating_mul(2));
        let mut items: Vec<u32> = Vec::with_capacity(entries.len());
        Self::build_recursive(&mut work, &mut nodes, &mut items);
        Self { nodes, items }
    }

    fn build_recursive(
        slice: &mut [BvhEntry],
        nodes: &mut Vec<BvhNode>,
        items: &mut Vec<u32>,
    ) -> u32 {
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        let mut cmin = Vec3::splat(f32::INFINITY);
        let mut cmax = Vec3::splat(f32::NEG_INFINITY);
        for e in slice.iter() {
            bmin = bmin.min(e.aabb_min);
            bmax = bmax.max(e.aabb_max);
            cmin = cmin.min(e.center);
            cmax = cmax.max(e.center);
        }
        let node_idx = nodes.len() as u32;
        if slice.len() <= 4 {
            let first = items.len() as u32;
            for e in slice.iter() {
                items.push(e.item_index);
            }
            nodes.push(BvhNode {
                aabb_min: bmin,
                aabb_max: bmax,
                left_or_first: first,
                count: slice.len() as u32,
            });
            return node_idx;
        }
        let extent = cmax - cmin;
        let axis = if extent.x >= extent.y && extent.x >= extent.z {
            0
        } else if extent.y >= extent.z {
            1
        } else {
            2
        };
        let mid = slice.len() / 2;
        slice.select_nth_unstable_by(mid, |a, b| {
            let av = a.center.to_array()[axis];
            let bv = b.center.to_array()[axis];
            av.total_cmp(&bv)
        });
        nodes.push(BvhNode {
            aabb_min: bmin,
            aabb_max: bmax,
            left_or_first: 0,
            count: 0,
        });
        let (left_slice, right_slice) = slice.split_at_mut(mid);
        let left_idx = Self::build_recursive(left_slice, nodes, items);
        let right_idx = Self::build_recursive(right_slice, nodes, items);
        nodes[node_idx as usize].left_or_first = left_idx;
        debug_assert_ne!(left_idx, right_idx);
        nodes[node_idx as usize].count = right_idx | 0x8000_0000;
        node_idx
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn item_count(&self) -> usize {
        self.items.len()
    }

    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    fn emit_subtree(&self, root: u32, out: &mut Vec<u32>) {
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = root;
        sp += 1;
        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            if (n.count & 0x8000_0000) == 0 {
                let start = n.left_or_first as usize;
                let end = start + n.count as usize;
                out.extend_from_slice(&self.items[start..end]);
            } else {
                let left = n.left_or_first;
                let right = n.count & 0x7FFF_FFFF;
                if sp + 2 <= stack.len() {
                    stack[sp] = right;
                    stack[sp + 1] = left;
                    sp += 2;
                }
            }
        }
    }

    pub fn query_frustum(&self, planes: &[[f32; 4]; 6], out: &mut Vec<u32>) {
        out.clear();
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;
        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            match classify_aabb_frustum(planes, n.aabb_min, n.aabb_max) {
                FrustumClass::Outside => continue,
                FrustumClass::Inside => {
                    self.emit_subtree(stack[sp], out);
                    continue;
                }
                FrustumClass::Intersect => {}
            }
            if (n.count & 0x8000_0000) == 0 {
                let start = n.left_or_first as usize;
                let end = start + n.count as usize;
                out.extend_from_slice(&self.items[start..end]);
            } else {
                let left = n.left_or_first;
                let right = n.count & 0x7FFF_FFFF;
                if sp + 2 <= stack.len() {
                    stack[sp] = right;
                    stack[sp + 1] = left;
                    sp += 2;
                }
            }
        }
    }

    pub fn query_frustum_with_occlusion(
        &self,
        planes: &[[f32; 4]; 6],
        vp: &Mat4,
        occluders: &CoarseOccluderGrid,
        out: &mut Vec<u32>,
    ) {
        if !occluders.is_active() {
            self.query_frustum(planes, out);
            return;
        }
        out.clear();
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;
        while sp > 0 {
            sp -= 1;
            let idx = stack[sp];
            let n = &self.nodes[idx as usize];
            let cls = classify_aabb_frustum(planes, n.aabb_min, n.aabb_max);
            if cls == FrustumClass::Outside {
                continue;
            }
            if occluders.is_aabb_occluded(vp, n.aabb_min, n.aabb_max) {
                continue;
            }
            if (n.count & 0x8000_0000) == 0 {
                let start = n.left_or_first as usize;
                let end = start + n.count as usize;
                out.extend_from_slice(&self.items[start..end]);
            } else {
                let left = n.left_or_first;
                let right = n.count & 0x7FFF_FFFF;
                if sp + 2 <= stack.len() {
                    stack[sp] = right;
                    stack[sp + 1] = left;
                    sp += 2;
                }
            }
        }
    }

    pub fn query_sphere(&self, center: Vec3, radius: f32, out: &mut Vec<u32>) {
        out.clear();
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0u32; 64];
        let mut sp = 0usize;
        stack[sp] = 0;
        sp += 1;
        while sp > 0 {
            sp -= 1;
            let n = &self.nodes[stack[sp] as usize];
            if !aabb_intersects_sphere(n.aabb_min, n.aabb_max, center, radius) {
                continue;
            }
            if (n.count & 0x8000_0000) == 0 {
                let start = n.left_or_first as usize;
                let end = start + n.count as usize;
                out.extend_from_slice(&self.items[start..end]);
            } else {
                let left = n.left_or_first;
                let right = n.count & 0x7FFF_FFFF;
                if sp + 2 <= stack.len() {
                    stack[sp] = right;
                    stack[sp + 1] = left;
                    sp += 2;
                }
            }
        }
    }
}

struct AsyncBvhState {
    pending: Option<(u64, Vec<BvhEntry>)>,
    completed: Option<(u64, Arc<SceneSpatialBvh>)>,
    shutdown: bool,
}

pub struct AsyncSceneBvhBuilder {
    shared: Arc<(Mutex<AsyncBvhState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl AsyncSceneBvhBuilder {
    pub fn new() -> Self {
        let shared = Arc::new((
            Mutex::new(AsyncBvhState {
                pending: None,
                completed: None,
                shutdown: false,
            }),
            Condvar::new(),
        ));
        let worker_shared = Arc::clone(&shared);
        let worker = thread::Builder::new()
            .name("bbe-scene-bvh".to_string())
            .spawn(move || {
                let (lock, cvar) = &*worker_shared;
                loop {
                    let job = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(_) => return,
                        };
                        while guard.pending.is_none() && !guard.shutdown {
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                        if guard.shutdown {
                            return;
                        }
                        guard.pending.take()
                    };
                    if let Some((key, entries)) = job {
                        let bvh = Arc::new(SceneSpatialBvh::build(&entries));
                        if let Ok(mut guard) = lock.lock() {
                            guard.completed = Some((key, bvh));
                        }
                    }
                }
            })
            .ok();
        Self { shared, worker }
    }

    pub fn submit(&self, key: u64, entries: Vec<BvhEntry>) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut guard) = lock.lock() {
            guard.pending = Some((key, entries));
            cvar.notify_one();
        }
    }

    pub fn try_take(&self) -> Option<(u64, Arc<SceneSpatialBvh>)> {
        let (lock, _) = &*self.shared;
        if let Ok(mut guard) = lock.try_lock() {
            return guard.completed.take();
        }
        None
    }
}

impl Default for AsyncSceneBvhBuilder {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for AsyncSceneBvhBuilder {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.shared;
        if let Ok(mut guard) = lock.lock() {
            guard.shutdown = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_frustum_planes(vp: &Mat4) -> [[f32; 4]; 6] {
        let r0 = vp.row(0);
        let r1 = vp.row(1);
        let r2 = vp.row(2);
        let r3 = vp.row(3);
        let raw = [r3 + r0, r3 - r0, r3 + r1, r3 - r1, r2, r3 - r2];
        let mut out = [[0.0f32; 4]; 6];
        for (i, v) in raw.iter().enumerate() {
            let len = Vec3::new(v.x, v.y, v.z).length().max(1e-6);
            out[i] = [v.x / len, v.y / len, v.z / len, v.w / len];
        }
        out
    }

    #[test]
    fn bvh_frustum_and_sphere_culling_skip_distant_subtrees() {
        let mut entries = Vec::new();
        for i in 0..256u32 {
            let x = (i as f32) * 4.0 - 512.0;
            let c = Vec3::new(x, 0.0, -10.0);
            entries.push(BvhEntry {
                aabb_min: c - Vec3::splat(0.5),
                aabb_max: c + Vec3::splat(0.5),
                center: c,
                radius: 0.9,
                item_index: i,
            });
        }
        let bvh = SceneSpatialBvh::build(&entries);
        let view = Mat4::look_at_rh(Vec3::new(0.0, 2.0, 5.0), Vec3::new(0.0, 0.0, -10.0), Vec3::Y);
        let proj = Mat4::perspective_rh(60.0_f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        let planes = test_frustum_planes(&(proj * view));
        let mut visible = Vec::new();
        bvh.query_frustum(&planes, &mut visible);
        assert!(!visible.is_empty());
        assert!(visible.len() < 40);

        let mut sphere_hits = Vec::new();
        bvh.query_sphere(Vec3::new(0.0, 0.0, -10.0), 6.0, &mut sphere_hits);
        assert!(!sphere_hits.is_empty());
        assert!(sphere_hits.len() <= 8);
    }

    #[test]
    fn async_bvh_builder_completes_on_worker_thread() {
        let builder = AsyncSceneBvhBuilder::new();
        let entries = vec![BvhEntry {
            aabb_min: Vec3::splat(-1.0),
            aabb_max: Vec3::splat(1.0),
            center: Vec3::ZERO,
            radius: 1.732,
            item_index: 42,
        }];
        builder.submit(7, entries);
        let mut got = None;
        for _ in 0..200 {
            if let Some(res) = builder.try_take() {
                got = Some(res);
                break;
            }
            thread::sleep(std::time::Duration::from_millis(2));
        }
        let (key, bvh) = got.expect("worker should produce bvh");
        assert_eq!(key, 7);
        assert_eq!(bvh.item_count(), 1);
    }
}
