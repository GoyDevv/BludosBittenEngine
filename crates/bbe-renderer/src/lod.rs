use std::collections::{HashMap, HashSet};

pub const MIN_LOD_TRIANGLES: usize = 192;

const LOD2_ENTER_SQ: f32 = 0.026 * 0.026;
const LOD2_EXIT_SQ: f32 = 0.036 * 0.036;
const LOD1_ENTER_SQ: f32 = 0.072 * 0.072;
const LOD1_EXIT_SQ: f32 = 0.092 * 0.092;

#[derive(Clone, Debug, Default)]
pub struct MeshLodIndices {
    pub lod1: Option<Vec<u32>>,
    pub lod2: Option<Vec<u32>>,
}

/// Algebraically equivalent squared-distance LOD selector (zero `sqrt` per object per frame).
#[inline]
pub fn select_lod_level_sq(
    dist_sq: f32,
    radius: f32,
    lod_bias: f32,
    prev_lod: u8,
    has_lod1: bool,
    has_lod2: bool,
) -> u8 {
    if !has_lod1 && !has_lod2 {
        return 0;
    }
    if !dist_sq.is_finite() || !radius.is_finite() {
        return 0;
    }
    let safe_dist_sq = dist_sq.max(0.01 * 0.01);
    let safe_radius = radius.max(0.05);
    let bias = if lod_bias.is_finite() {
        lod_bias.clamp(0.05, 16.0)
    } else {
        1.0
    };
    let scaled_r = safe_radius * bias;
    let screen_ratio_sq = (scaled_r * scaled_r) / safe_dist_sq;

    match prev_lod {
        0 => {
            if has_lod2 && screen_ratio_sq < LOD2_ENTER_SQ {
                2
            } else if has_lod1 && screen_ratio_sq < LOD1_ENTER_SQ {
                1
            } else {
                0
            }
        }
        1 => {
            if screen_ratio_sq > LOD1_EXIT_SQ {
                0
            } else if has_lod2 && screen_ratio_sq < LOD2_ENTER_SQ {
                2
            } else if has_lod1 {
                1
            } else {
                0
            }
        }
        _ => {
            if screen_ratio_sq > LOD1_EXIT_SQ {
                0
            } else if screen_ratio_sq > LOD2_EXIT_SQ {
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

#[inline]
pub fn select_lod_level(
    dist: f32,
    radius: f32,
    lod_bias: f32,
    prev_lod: u8,
    has_lod1: bool,
    has_lod2: bool,
) -> u8 {
    if !dist.is_finite() {
        return 0;
    }
    let safe_dist = dist.max(0.01);
    select_lod_level_sq(
        safe_dist * safe_dist,
        radius,
        lod_bias,
        prev_lod,
        has_lod1,
        has_lod2,
    )
}

#[inline]
fn pack_cell_key(cx: i32, cy: i32, cz: i32) -> u64 {
    const MASK21: u64 = (1u64 << 21) - 1;
    let ux = (cx as i64 as u64) & MASK21;
    let uy = (cy as i64 as u64) & MASK21;
    let uz = (cz as i64 as u64) & MASK21;
    (ux << 42) | (uy << 21) | uz
}

struct CellAccum {
    sum: [f64; 3],
    count: u32,
    rep_vert: u32,
    rep_dist_sq: f32,
}

fn compute_positions_bounds(positions: &[[f32; 3]]) -> Option<([f32; 3], f32)> {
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
        return None;
    }
    let extent0 = (bmax[0] - bmin[0]).max(1e-4);
    let extent1 = (bmax[1] - bmin[1]).max(1e-4);
    let extent2 = (bmax[2] - bmin[2]).max(1e-4);
    Some((bmin, extent0.max(extent1).max(extent2)))
}

struct DecimateScratch {
    cell_to_dense: HashMap<u64, u32>,
    cells: Vec<CellAccum>,
    vert_dense_cell: Vec<u32>,
    remap: Vec<u32>,
    seen: HashSet<(u32, u32, u32)>,
}

impl DecimateScratch {
    fn with_capacity(num_verts: usize, num_indices: usize) -> Self {
        Self {
            cell_to_dense: HashMap::with_capacity(num_verts / 2),
            cells: Vec::with_capacity(num_verts / 2),
            vert_dense_cell: Vec::with_capacity(num_verts),
            remap: Vec::with_capacity(num_verts),
            seen: HashSet::with_capacity(num_indices / 6),
        }
    }
}

fn cluster_decimate_indices_with_bounds(
    positions: &[[f32; 3]],
    indices: &[u32],
    grid_divisions: u32,
    bmin: [f32; 3],
    max_ext: f32,
    scratch: &mut DecimateScratch,
) -> Vec<u32> {
    if positions.is_empty() || indices.len() < 3 || grid_divisions < 2 {
        return Vec::new();
    }
    let cell_size = (max_ext / grid_divisions as f32).max(1e-4);
    let inv_cell = 1.0 / cell_size;

    scratch.cell_to_dense.clear();
    scratch.cells.clear();
    scratch.vert_dense_cell.clear();

    for (vi, p) in positions.iter().enumerate() {
        let cx = ((p[0] - bmin[0]) * inv_cell).floor() as i32;
        let cy = ((p[1] - bmin[1]) * inv_cell).floor() as i32;
        let cz = ((p[2] - bmin[2]) * inv_cell).floor() as i32;
        let key = pack_cell_key(cx, cy, cz);
        let dense_idx = match scratch.cell_to_dense.get(&key) {
            Some(&idx) => idx,
            None => {
                let idx = scratch.cells.len() as u32;
                scratch.cell_to_dense.insert(key, idx);
                scratch.cells.push(CellAccum {
                    sum: [0.0; 3],
                    count: 0,
                    rep_vert: vi as u32,
                    rep_dist_sq: f32::INFINITY,
                });
                idx
            }
        };
        scratch.vert_dense_cell.push(dense_idx);
        let cell = &mut scratch.cells[dense_idx as usize];
        cell.sum[0] += p[0] as f64;
        cell.sum[1] += p[1] as f64;
        cell.sum[2] += p[2] as f64;
        cell.count += 1;
    }

    // Precompute cell centroids in-place so vertex loop does zero divisions and zero HashMap lookups
    for cell in &mut scratch.cells {
        let inv_c = 1.0 / (cell.count.max(1) as f64);
        cell.sum[0] *= inv_c;
        cell.sum[1] *= inv_c;
        cell.sum[2] *= inv_c;
    }

    for (vi, (&dense_idx, p)) in scratch
        .vert_dense_cell
        .iter()
        .zip(positions.iter())
        .enumerate()
    {
        let cell = &mut scratch.cells[dense_idx as usize];
        let dx = p[0] - cell.sum[0] as f32;
        let dy = p[1] - cell.sum[1] as f32;
        let dz = p[2] - cell.sum[2] as f32;
        let dist_sq = dx * dx + dy * dy + dz * dz;
        if dist_sq < cell.rep_dist_sq {
            cell.rep_dist_sq = dist_sq;
            cell.rep_vert = vi as u32;
        }
    }

    scratch.remap.clear();
    for &dense_idx in &scratch.vert_dense_cell {
        scratch.remap.push(scratch.cells[dense_idx as usize].rep_vert);
    }

    let mut out = Vec::with_capacity(indices.len() / 2);
    scratch.seen.clear();
    for tri in indices.chunks_exact(3) {
        let a = scratch.remap.get(tri[0] as usize).copied().unwrap_or(tri[0]);
        let b = scratch.remap.get(tri[1] as usize).copied().unwrap_or(tri[1]);
        let c = scratch.remap.get(tri[2] as usize).copied().unwrap_or(tri[2]);
        if a == b || b == c || c == a {
            continue;
        }
        let mut sorted = [a, b, c];
        sorted.sort_unstable();
        if scratch.seen.insert((sorted[0], sorted[1], sorted[2])) {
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
    bmin: [f32; 3],
    max_ext: f32,
    scratch: &mut DecimateScratch,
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
        let cand =
            cluster_decimate_indices_with_bounds(positions, indices, mid, bmin, max_ext, scratch);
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
    let Some((bmin, max_ext)) = compute_positions_bounds(positions) else {
        return MeshLodIndices::default();
    };
    let mut scratch = DecimateScratch::with_capacity(positions.len(), indices.len());
    let lod1 = build_lod_target(positions, indices, 0.48, 0.78, bmin, max_ext, &mut scratch);
    let lod2_max = lod1
        .as_ref()
        .map(|v| ((v.len() / 3) as f32 / base_tris as f32) * 0.75)
        .unwrap_or(0.45)
        .clamp(0.18, 0.55);
    let lod2 = build_lod_target(positions, indices, 0.22, lod2_max, bmin, max_ext, &mut scratch);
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
