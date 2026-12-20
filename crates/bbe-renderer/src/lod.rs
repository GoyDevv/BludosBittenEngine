use std::collections::{HashMap, HashSet};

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

    let lod = match prev_lod {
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
    };
    lod
}

fn cluster_decimate_indices(
    positions: &[[f32; 3]],
    indices: &[u32],
    grid_divisions: u32,
) -> Vec<u32> {
    if positions.is_empty() || indices.len() < 3 || grid_divisions < 2 {
        return Vec::new();
    }
    let mut bmin = [f32::INFINITY; 3];
    let mut bmax = [f32::NEG_INFINITY; 3];
    for p in positions {
        for i in 0..3 {
            if p[i].is_finite() {
                bmin[i] = bmin[i].min(p[i]);
                bmax[i] = bmax[i].max(p[i]);
            }
        }
    }
    if !bmin[0].is_finite()
        || !bmin[1].is_finite()
        || !bmin[2].is_finite()
        || !bmax[0].is_finite()
        || !bmax[1].is_finite()
        || !bmax[2].is_finite()
    {
        return Vec::new();
    }
    let extent = [
        (bmax[0] - bmin[0]).max(1e-4),
        (bmax[1] - bmin[1]).max(1e-4),
        (bmax[2] - bmin[2]).max(1e-4),
    ];
    let max_ext = extent[0].max(extent[1]).max(extent[2]);
    let cell_size = (max_ext / grid_divisions as f32).max(1e-4);
    let inv_cell = 1.0 / cell_size;

    let mut cell_accum: HashMap<(i32, i32, i32), ([f64; 3], u32, u32)> =
        HashMap::with_capacity(positions.len() / 2);
    let mut vert_cell: Vec<(i32, i32, i32)> = Vec::with_capacity(positions.len());

    for (vi, p) in positions.iter().enumerate() {
        let cx = ((p[0] - bmin[0]) * inv_cell).floor() as i32;
        let cy = ((p[1] - bmin[1]) * inv_cell).floor() as i32;
        let cz = ((p[2] - bmin[2]) * inv_cell).floor() as i32;
        let key = (cx, cy, cz);
        vert_cell.push(key);
        let entry = cell_accum
            .entry(key)
            .or_insert(([0.0; 3], 0, vi as u32));
        entry.0[0] += p[0] as f64;
        entry.0[1] += p[1] as f64;
        entry.0[2] += p[2] as f64;
        entry.1 += 1;
    }

    let mut cell_rep: HashMap<(i32, i32, i32), (u32, f32)> =
        HashMap::with_capacity(cell_accum.len());
    for (vi, (&key, p)) in vert_cell.iter().zip(positions.iter()).enumerate() {
        if let Some(&(sum, count, _)) = cell_accum.get(&key) {
            let inv_c = 1.0 / (count.max(1) as f64);
            let dx = p[0] - (sum[0] * inv_c) as f32;
            let dy = p[1] - (sum[1] * inv_c) as f32;
            let dz = p[2] - (sum[2] * inv_c) as f32;
            let dist_sq = dx * dx + dy * dy + dz * dz;
            let e = cell_rep.entry(key).or_insert((vi as u32, f32::INFINITY));
            if dist_sq < e.1 {
                *e = (vi as u32, dist_sq);
            }
        }
    }

    let mut remap: Vec<u32> = Vec::with_capacity(positions.len());
    for (vi, &key) in vert_cell.iter().enumerate() {
        let rep = cell_rep.get(&key).map(|&(r, _)| r).unwrap_or(vi as u32);
        remap.push(rep);
    }

    let mut out = Vec::with_capacity(indices.len() / 2);
    let mut seen: HashSet<(u32, u32, u32)> = HashSet::with_capacity(indices.len() / 6);
    for tri in indices.chunks_exact(3) {
        let a = remap.get(tri[0] as usize).copied().unwrap_or(tri[0]);
        let b = remap.get(tri[1] as usize).copied().unwrap_or(tri[1]);
        let c = remap.get(tri[2] as usize).copied().unwrap_or(tri[2]);
        if a == b || b == c || c == a {
            continue;
        }
        let mut sorted = [a, b, c];
        sorted.sort_unstable();
        if seen.insert((sorted[0], sorted[1], sorted[2])) {
            out.push(a);
            out.push(b);
            out.push(c);
        }
    }
    out
}

fn build_lod_target(
    positions: &[[f32; 3]],
    indices: &[u32],
    target_ratio: f32,
    max_ratio: f32,
) -> Option<Vec<u32>> {
    let base_tris = indices.len() / 3;
    if base_tris < MIN_LOD_TRIANGLES {
        return None;
    }
    let target_tris = ((base_tris as f32) * target_ratio).max(24.0) as usize;
    let max_tris = ((base_tris as f32) * max_ratio) as usize;

    let mut best: Option<(usize, Vec<u32>)> = None;
    let mut lo = 4u32;
    let mut hi = ((positions.len() as f32).sqrt().ceil() as u32).clamp(12, 128);
    for _ in 0..6 {
        if lo > hi {
            break;
        }
        let mid = lo + (hi - lo) / 2;
        let cand = cluster_decimate_indices(positions, indices, mid);
        let tris = cand.len() / 3;
        if tris >= 12 && tris <= max_tris {
            let err = tris.abs_diff(target_tris);
            if best.as_ref().is_none_or(|(be, _)| err < *be) {
                best = Some((err, cand));
            }
        }
        if tris < target_tris {
            lo = mid.saturating_add(1);
        } else {
            if mid <= 4 {
                break;
            }
            hi = mid - 1;
        }
    }
    best.map(|(_, v)| v)
}

pub fn generate_mesh_lods(positions: &[[f32; 3]], indices: &[u32]) -> MeshLodIndices {
    let base_tris = indices.len() / 3;
    if base_tris < MIN_LOD_TRIANGLES {
        return MeshLodIndices::default();
    }
    let lod1 = build_lod_target(positions, indices, 0.48, 0.78);
    let lod2_max = lod1
        .as_ref()
        .map(|v| ((v.len() / 3) as f32 / base_tris as f32) * 0.75)
        .unwrap_or(0.45)
        .clamp(0.18, 0.55);
    let lod2 = build_lod_target(positions, indices, 0.22, lod2_max);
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
