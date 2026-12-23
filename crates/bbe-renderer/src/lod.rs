use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap, HashSet};

pub const MIN_LOD_TRIANGLES: usize = 192;

#[derive(Clone, Debug, Default)]
pub struct MeshLodIndices {
    pub lod1: Option<Vec<u32>>,
    pub lod2: Option<Vec<u32>>,
}

pub fn select_lod_level(
    dist: f32,
    radius: f32,
    lod_bias: f32,
    prev_lod: u8,
    has_lod1: bool,
    has_lod2: bool,
) -> u8 {
    if !has_lod1 && !has_lod2 {
        return 0;
    }
    if !dist.is_finite() || !radius.is_finite() {
        return 0;
    }
    let safe_dist = dist.max(0.01);
    let safe_radius = radius.max(0.05);
    let bias = if lod_bias.is_finite() {
        lod_bias.clamp(0.05, 16.0)
    } else {
        1.0
    };
    let screen_ratio = (safe_radius / safe_dist) * bias;

    match prev_lod {
        0 => {
            if has_lod2 && screen_ratio < 0.026 {
                2
            } else if has_lod1 && screen_ratio < 0.072 {
                1
            } else {
                0
            }
        }
        1 => {
            if screen_ratio > 0.092 {
                0
            } else if has_lod2 && screen_ratio < 0.026 {
                2
            } else if has_lod1 {
                1
            } else {
                0
            }
        }
        _ => {
            if screen_ratio > 0.092 {
                0
            } else if screen_ratio > 0.036 {
                if has_lod1 { 1 } else { 0 }
            } else if has_lod2 {
                2
            } else if has_lod1 {
                1
            } else {
                0
            }
        }
    }
}

#[derive(Clone, Copy, Default)]
struct SymMat4 {
    m: [f64; 10],
}

impl SymMat4 {
    fn from_plane(a: f64, b: f64, c: f64, d: f64) -> Self {
        Self {
            m: [
                a * a,
                a * b,
                a * c,
                a * d,
                b * b,
                b * c,
                b * d,
                c * c,
                c * d,
                d * d,
            ],
        }
    }

    fn scale(self, s: f64) -> Self {
        let mut out = [0.0f64; 10];
        for i in 0..10 {
            out[i] = self.m[i] * s;
        }
        Self { m: out }
    }

    fn add(self, rhs: Self) -> Self {
        let mut out = [0.0f64; 10];
        for i in 0..10 {
            out[i] = self.m[i] + rhs.m[i];
        }
        Self { m: out }
    }

    fn add_assign(&mut self, rhs: Self) {
        for i in 0..10 {
            self.m[i] += rhs.m[i];
        }
    }

    fn eval(&self, p: [f64; 3]) -> f64 {
        let x = p[0];
        let y = p[1];
        let z = p[2];
        let v = self.m[0] * x * x
            + 2.0 * self.m[1] * x * y
            + 2.0 * self.m[2] * x * z
            + 2.0 * self.m[3] * x
            + self.m[4] * y * y
            + 2.0 * self.m[5] * y * z
            + 2.0 * self.m[6] * y
            + self.m[7] * z * z
            + 2.0 * self.m[8] * z
            + self.m[9];
        if v.is_finite() { v.max(0.0) } else { f64::INFINITY }
    }
}

#[derive(Clone, Copy)]
struct HeapEdge {
    cost: f64,
    u: u32,
    v: u32,
    keep_u: bool,
    ver_u: u32,
    ver_v: u32,
}

impl PartialEq for HeapEdge {
    fn eq(&self, other: &Self) -> bool {
        self.cost.to_bits() == other.cost.to_bits()
            && self.u == other.u
            && self.v == other.v
            && self.ver_u == other.ver_u
            && self.ver_v == other.ver_v
    }
}

impl Eq for HeapEdge {}

impl PartialOrd for HeapEdge {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for HeapEdge {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.u.cmp(&self.u))
            .then_with(|| other.v.cmp(&self.v))
            .then_with(|| other.ver_u.cmp(&self.ver_u))
            .then_with(|| other.ver_v.cmp(&self.ver_v))
    }
}

#[inline]
fn sub3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

#[inline]
fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

#[inline]
fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

#[inline]
fn edge_key(a: u32, b: u32) -> (u32, u32) {
    if a < b { (a, b) } else { (b, a) }
}

struct QemDecimator {
    pos: Vec<[f64; 3]>,
    tris: Vec<[u32; 3]>,
    tri_alive: Vec<bool>,
    vert_tris: Vec<Vec<usize>>,
    vert_alive: Vec<bool>,
    vert_ver: Vec<u32>,
    quadrics: Vec<SymMat4>,
    heap: BinaryHeap<HeapEdge>,
    alive_tris: usize,
    initial_tris: usize,
}

impl QemDecimator {
    fn new(positions: &[[f32; 3]], indices: &[u32]) -> Self {
        let vcount = positions.len();
        let mut pos = Vec::with_capacity(vcount);
        let mut pos_valid = Vec::with_capacity(vcount);
        for p in positions {
            let valid = p[0].is_finite() && p[1].is_finite() && p[2].is_finite();
            pos_valid.push(valid);
            pos.push(if valid {
                [p[0] as f64, p[1] as f64, p[2] as f64]
            } else {
                [0.0, 0.0, 0.0]
            });
        }

        let est_tris = indices.len() / 3;
        let mut tris = Vec::with_capacity(est_tris);
        let mut tri_alive = Vec::with_capacity(est_tris);
        let mut vert_tris: Vec<Vec<usize>> = vec![Vec::new(); vcount];
        let mut quadrics = vec![SymMat4::default(); vcount];
        let mut edge_counts: HashMap<(u32, u32), (u32, usize)> =
            HashMap::with_capacity(est_tris * 2);

        for chunk in indices.chunks_exact(3) {
            let a = chunk[0];
            let b = chunk[1];
            let c = chunk[2];
            if a == b || b == c || c == a {
                continue;
            }
            let (ai, bi, ci) = (a as usize, b as usize, c as usize);
            if ai >= vcount || bi >= vcount || ci >= vcount {
                continue;
            }
            if !pos_valid[ai] || !pos_valid[bi] || !pos_valid[ci] {
                continue;
            }
            let ti = tris.len();
            tris.push([a, b, c]);
            tri_alive.push(true);
            vert_tris[ai].push(ti);
            vert_tris[bi].push(ti);
            vert_tris[ci].push(ti);

            let pa = pos[ai];
            let pb = pos[bi];
            let pc = pos[ci];
            let n = cross3(sub3(pb, pa), sub3(pc, pa));
            let n_len = dot3(n, n).sqrt();
            if n_len > 1e-12 {
                let inv = 1.0 / n_len;
                let nx = n[0] * inv;
                let ny = n[1] * inv;
                let nz = n[2] * inv;
                let d = -(nx * pa[0] + ny * pa[1] + nz * pa[2]);
                let q = SymMat4::from_plane(nx, ny, nz, d);
                quadrics[ai].add_assign(q);
                quadrics[bi].add_assign(q);
                quadrics[ci].add_assign(q);
            }

            for &(e0, e1) in &[(a, b), (b, c), (c, a)] {
                let key = edge_key(e0, e1);
                let entry = edge_counts.entry(key).or_insert((0, ti));
                entry.0 = entry.0.saturating_add(1);
            }
        }

        const BOUNDARY_WEIGHT: f64 = 16.0;
        for (&(u, v), &(count, ti)) in &edge_counts {
            if count == 1 {
                let tri = tris[ti];
                let pa = pos[tri[0] as usize];
                let pb = pos[tri[1] as usize];
                let pc = pos[tri[2] as usize];
                let fn_vec = cross3(sub3(pb, pa), sub3(pc, pa));
                let fn_len = dot3(fn_vec, fn_vec).sqrt();
                if fn_len > 1e-12 {
                    let pu = pos[u as usize];
                    let pv = pos[v as usize];
                    let edge_vec = sub3(pv, pu);
                    let bn = cross3(edge_vec, fn_vec);
                    let bn_len = dot3(bn, bn).sqrt();
                    if bn_len > 1e-12 {
                        let inv = 1.0 / bn_len;
                        let nx = bn[0] * inv;
                        let ny = bn[1] * inv;
                        let nz = bn[2] * inv;
                        let d = -(nx * pu[0] + ny * pu[1] + nz * pu[2]);
                        let q = SymMat4::from_plane(nx, ny, nz, d).scale(BOUNDARY_WEIGHT);
                        quadrics[u as usize].add_assign(q);
                        quadrics[v as usize].add_assign(q);
                    }
                }
            }
        }

        let alive_tris = tris.len();
        let vert_alive = vec![true; vcount];
        let vert_ver = vec![0u32; vcount];
        let heap = BinaryHeap::with_capacity(edge_counts.len());

        let mut dec = Self {
            pos,
            tris,
            tri_alive,
            vert_tris,
            vert_alive,
            vert_ver,
            quadrics,
            heap,
            alive_tris,
            initial_tris: alive_tris,
        };

        for &(u, v) in edge_counts.keys() {
            dec.push_edge(u, v);
        }
        dec
    }

    fn eval_edge(&self, u: u32, v: u32) -> (f64, bool) {
        let q = self.quadrics[u as usize].add(self.quadrics[v as usize]);
        let err_u = q.eval(self.pos[u as usize]);
        let err_v = q.eval(self.pos[v as usize]);
        if err_u <= err_v {
            (err_u, true)
        } else {
            (err_v, false)
        }
    }

    fn push_edge(&mut self, a: u32, b: u32) {
        if a == b {
            return;
        }
        let (u, v) = edge_key(a, b);
        if !self.vert_alive[u as usize] || !self.vert_alive[v as usize] {
            return;
        }
        let (cost, keep_u) = self.eval_edge(u, v);
        if !cost.is_finite() {
            return;
        }
        self.heap.push(HeapEdge {
            cost,
            u,
            v,
            keep_u,
            ver_u: self.vert_ver[u as usize],
            ver_v: self.vert_ver[v as usize],
        });
    }

    fn share_alive_triangle(&self, u: u32, v: u32) -> bool {
        let list = if self.vert_tris[u as usize].len() <= self.vert_tris[v as usize].len() {
            (&self.vert_tris[u as usize], v)
        } else {
            (&self.vert_tris[v as usize], u)
        };
        for &ti in list.0 {
            if !self.tri_alive[ti] {
                continue;
            }
            let t = self.tris[ti];
            if t[0] == list.1 || t[1] == list.1 || t[2] == list.1 {
                return true;
            }
        }
        false
    }

    fn would_flip_normal(&self, drop_v: u32, keep_v: u32) -> bool {
        let p_keep = self.pos[keep_v as usize];
        for &ti in &self.vert_tris[drop_v as usize] {
            if !self.tri_alive[ti] {
                continue;
            }
            let t = self.tris[ti];
            if t[0] == keep_v || t[1] == keep_v || t[2] == keep_v {
                continue;
            }
            let p0 = self.pos[t[0] as usize];
            let p1 = self.pos[t[1] as usize];
            let p2 = self.pos[t[2] as usize];
            let old_n = cross3(sub3(p1, p0), sub3(p2, p0));
            let old_len_sq = dot3(old_n, old_n);
            if old_len_sq <= 1e-18 {
                continue;
            }
            let n0 = if t[0] == drop_v { p_keep } else { p0 };
            let n1 = if t[1] == drop_v { p_keep } else { p1 };
            let n2 = if t[2] == drop_v { p_keep } else { p2 };
            let new_n = cross3(sub3(n1, n0), sub3(n2, n0));
            let new_len_sq = dot3(new_n, new_n);
            if new_len_sq <= 1e-18 {
                return true;
            }
            let d = dot3(old_n, new_n);
            if d <= 0.1 * (old_len_sq * new_len_sq).sqrt() {
                return true;
            }
        }
        false
    }

    fn collapse(&mut self, keep: u32, drop: u32, neighbor_scratch: &mut Vec<u32>) {
        self.vert_alive[drop as usize] = false;
        self.vert_ver[drop as usize] = self.vert_ver[drop as usize].wrapping_add(1);
        self.vert_ver[keep as usize] = self.vert_ver[keep as usize].wrapping_add(1);
        let q_drop = self.quadrics[drop as usize];
        self.quadrics[keep as usize].add_assign(q_drop);

        let drop_tris = std::mem::take(&mut self.vert_tris[drop as usize]);
        for ti in drop_tris {
            if !self.tri_alive[ti] {
                continue;
            }
            let mut t = self.tris[ti];
            for idx in &mut t {
                if *idx == drop {
                    *idx = keep;
                }
            }
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                self.tri_alive[ti] = false;
                self.alive_tris = self.alive_tris.saturating_sub(1);
            } else {
                self.tris[ti] = t;
                self.vert_tris[keep as usize].push(ti);
            }
        }

        let keep_list = &mut self.vert_tris[keep as usize];
        keep_list.retain(|&ti| self.tri_alive[ti]);
        keep_list.sort_unstable();
        keep_list.dedup();

        neighbor_scratch.clear();
        for &ti in &self.vert_tris[keep as usize] {
            let t = self.tris[ti];
            for &v in &t {
                if v != keep && self.vert_alive[v as usize] {
                    neighbor_scratch.push(v);
                }
            }
        }
        neighbor_scratch.sort_unstable();
        neighbor_scratch.dedup();
        let count = neighbor_scratch.len();
        for i in 0..count {
            let nbr = neighbor_scratch[i];
            self.push_edge(keep, nbr);
        }
    }

    fn decimate_to(&mut self, target_tris: usize) {
        let max_pops = self.initial_tris.saturating_mul(16).saturating_add(1024);
        let mut pops = 0usize;
        let mut neighbor_scratch: Vec<u32> = Vec::with_capacity(32);

        while self.alive_tris > target_tris && pops < max_pops {
            let Some(edge) = self.heap.pop() else {
                break;
            };
            pops += 1;
            let u = edge.u;
            let v = edge.v;
            if !self.vert_alive[u as usize] || !self.vert_alive[v as usize] {
                continue;
            }
            if self.vert_ver[u as usize] != edge.ver_u || self.vert_ver[v as usize] != edge.ver_v {
                continue;
            }
            if !self.share_alive_triangle(u, v) {
                continue;
            }

            let (primary_keep, primary_drop) = if edge.keep_u { (u, v) } else { (v, u) };
            let (keep, drop) = if !self.would_flip_normal(primary_drop, primary_keep) {
                (primary_keep, primary_drop)
            } else if !self.would_flip_normal(primary_keep, primary_drop) {
                (primary_drop, primary_keep)
            } else {
                continue;
            };

            self.collapse(keep, drop, &mut neighbor_scratch);
        }
    }

    fn collect_indices(&self) -> Vec<u32> {
        let mut out = Vec::with_capacity(self.alive_tris * 3);
        let mut seen: HashSet<(u32, u32, u32)> = HashSet::with_capacity(self.alive_tris);
        for (ti, &alive) in self.tri_alive.iter().enumerate() {
            if !alive {
                continue;
            }
            let t = self.tris[ti];
            if t[0] == t[1] || t[1] == t[2] || t[2] == t[0] {
                continue;
            }
            let mut sorted = t;
            sorted.sort_unstable();
            if seen.insert((sorted[0], sorted[1], sorted[2])) {
                out.push(t[0]);
                out.push(t[1]);
                out.push(t[2]);
            }
        }
        out
    }
}

pub fn generate_mesh_lods(positions: &[[f32; 3]], indices: &[u32]) -> MeshLodIndices {
    let base_tris = indices.len() / 3;
    if base_tris < MIN_LOD_TRIANGLES || positions.is_empty() {
        return MeshLodIndices::default();
    }

    let mut decimator = QemDecimator::new(positions, indices);
    if decimator.alive_tris < MIN_LOD_TRIANGLES {
        return MeshLodIndices::default();
    }

    let target_lod1 = ((base_tris as f32) * 0.48).round().max(24.0) as usize;
    let max_lod1 = ((base_tris as f32) * 0.78).floor() as usize;
    decimator.decimate_to(target_lod1);
    let cand_lod1 = decimator.collect_indices();
    let lod1_tris = cand_lod1.len() / 3;
    let lod1 = if lod1_tris >= 12 && lod1_tris <= max_lod1 && lod1_tris < base_tris {
        Some(cand_lod1)
    } else {
        None
    };

    let target_lod2 = ((base_tris as f32) * 0.22).round().max(12.0) as usize;
    let max_lod2 = lod1
        .as_ref()
        .map(|v| ((v.len() / 3) as f32 * 0.75).floor() as usize)
        .unwrap_or(((base_tris as f32) * 0.45).floor() as usize);
    decimator.decimate_to(target_lod2);
    let cand_lod2 = decimator.collect_indices();
    let lod2_tris = cand_lod2.len() / 3;
    let lod2 = if lod2_tris >= 12
        && lod2_tris <= max_lod2
        && lod1.as_ref().is_none_or(|l1| lod2_tris < l1.len() / 3)
    {
        Some(cand_lod2)
    } else {
        None
    };

    MeshLodIndices { lod1, lod2 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_grid_mesh(res: usize) -> (Vec<[f32; 3]>, Vec<u32>) {
        let mut pos = Vec::with_capacity(res * res);
        let mut idx = Vec::with_capacity((res - 1) * (res - 1) * 6);
        for z in 0..res {
            for x in 0..res {
                let u = x as f32 / (res - 1) as f32;
                let v = z as f32 / (res - 1) as f32;
                let y = (u * 6.28).sin() * (v * 6.28).cos() * 0.4;
                pos.push([u * 10.0, y, v * 10.0]);
            }
        }
        for z in 0..(res - 1) {
            for x in 0..(res - 1) {
                let i0 = (z * res + x) as u32;
                let i1 = i0 + 1;
                let i2 = i0 + res as u32;
                let i3 = i2 + 1;
                idx.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
        (pos, idx)
    }

    #[test]
    fn generates_valid_reduced_lods_for_dense_mesh_and_skips_tiny_mesh() {
        let (pos, idx) = make_grid_mesh(25);
        let base_tris = idx.len() / 3;
        let lods = generate_mesh_lods(&pos, &idx);
        let lod1 = lods.lod1.expect("expected LOD1");
        let lod2 = lods.lod2.expect("expected LOD2");
        assert!(lod1.len() / 3 < base_tris);
        assert!(lod2.len() / 3 < lod1.len() / 3);
        assert!(lod2.len() >= 36);
        for &i in lod1.iter().chain(lod2.iter()) {
            assert!((i as usize) < pos.len());
        }
        for tri in lod1.chunks_exact(3).chain(lod2.chunks_exact(3)) {
            assert!(tri[0] != tri[1] && tri[1] != tri[2] && tri[2] != tri[0]);
        }

        let (small_pos, small_idx) = make_grid_mesh(5);
        let small_lods = generate_mesh_lods(&small_pos, &small_idx);
        assert!(small_lods.lod1.is_none());
        assert!(small_lods.lod2.is_none());
    }

    #[test]
    fn qem_preserves_ridge_silhouette_and_boundary_while_collapsing_flat_interior() {
        let res = 25usize;
        let mut pos = Vec::with_capacity(res * res);
        let mut idx = Vec::with_capacity((res - 1) * (res - 1) * 6);
        for z in 0..res {
            for x in 0..res {
                let fx = x as f32;
                let fz = z as f32;
                let ridge = if x >= 16 && x <= 20 && z >= 6 && z <= 18 {
                    let dx = (x as f32 - 18.0).abs();
                    (2.5 - dx).max(0.0) * 1.5
                } else {
                    0.0
                };
                pos.push([fx, ridge, fz]);
            }
        }
        for z in 0..(res - 1) {
            for x in 0..(res - 1) {
                let i0 = (z * res + x) as u32;
                let i1 = i0 + 1;
                let i2 = i0 + res as u32;
                let i3 = i2 + 1;
                idx.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }

        let lods = generate_mesh_lods(&pos, &idx);
        let lod1 = lods.lod1.expect("expected LOD1");
        let lod2 = lods.lod2.expect("expected LOD2");
        let max_y_lod1 = lod1
            .iter()
            .map(|&i| pos[i as usize][1])
            .fold(0.0f32, f32::max);
        let max_y_lod2 = lod2
            .iter()
            .map(|&i| pos[i as usize][1])
            .fold(0.0f32, f32::max);
        assert!(
            max_y_lod1 >= 3.5,
            "QEM LOD1 should preserve ridge apex height, got {max_y_lod1}"
        );
        assert!(
            max_y_lod2 >= 3.5,
            "QEM LOD2 should preserve ridge apex height, got {max_y_lod2}"
        );

        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for &i in &lod2 {
            let p = pos[i as usize];
            min_x = min_x.min(p[0]);
            max_x = max_x.max(p[0]);
            min_z = min_z.min(p[2]);
            max_z = max_z.max(p[2]);
        }
        assert!((min_x - 0.0).abs() < 1e-4 && (max_x - 24.0).abs() < 1e-4);
        assert!((min_z - 0.0).abs() < 1e-4 && (max_z - 24.0).abs() < 1e-4);
    }

    #[test]
    fn lod_selector_preserves_lod0_up_close_and_applies_hysteresis() {
        assert_eq!(select_lod_level(5.0, 1.0, 1.0, 0, true, true), 0);
        assert_eq!(select_lod_level(20.0, 1.0, 1.0, 0, true, true), 1);
        assert_eq!(select_lod_level(50.0, 1.0, 1.0, 0, true, true), 2);
        assert_eq!(select_lod_level(12.5, 1.0, 1.0, 1, true, true), 1);
        assert_eq!(select_lod_level(10.0, 1.0, 1.0, 1, true, true), 0);
        assert_eq!(select_lod_level(32.0, 1.0, 1.0, 2, true, true), 2);
        assert_eq!(select_lod_level(25.0, 1.0, 1.0, 2, true, true), 1);
        assert_eq!(select_lod_level(20.0, 1.0, 2.5, 0, true, true), 0);
    }
}
