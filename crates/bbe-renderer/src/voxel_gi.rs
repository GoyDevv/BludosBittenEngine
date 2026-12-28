use bbe_core::Vec3;

use crate::gi::{
    GiLightSample, GiProbeL1, GiProbeVolume, GiSurfaceSample, LiveGlobalIlluminationParams, ShL2,
    MAX_GI_PROBES,
};

/// Six axis-aligned directions matching `VoxelCell::faces`:
/// `0: +X, 1: -X, 2: +Y, 3: -Y, 4: +Z, 5: -Z`.
pub const VOXEL_DIRS: [Vec3; 6] = [
    Vec3::X,
    Vec3::NEG_X,
    Vec3::Y,
    Vec3::NEG_Y,
    Vec3::Z,
    Vec3::NEG_Z,
];

const VOXEL_OFFSETS: [(i32, i32, i32); 6] = [
    (1, 0, 0),
    (-1, 0, 0),
    (0, 1, 0),
    (0, -1, 0),
    (0, 0, 1),
    (0, 0, -1),
];

const OPPOSITE_FACE: [usize; 6] = [1, 0, 3, 2, 5, 4];

/// Five hemisphere directions used for real voxel-occluded sky visibility
/// (straight up + 4 angled 45° sky rays so enclosed rooms truly block sky light).
const SKY_VIS_DIRS: [Vec3; 5] = [
    Vec3::new(0.0, 1.0, 0.0),
    Vec3::new(0.57735026, 0.57735026, 0.57735026),
    Vec3::new(-0.57735026, 0.57735026, 0.57735026),
    Vec3::new(0.57735026, 0.57735026, -0.57735026),
    Vec3::new(-0.57735026, 0.57735026, -0.57735026),
];

/// A single cell in the 3D Voxel GI radiance & opacity grid.
#[derive(Copy, Clone, Debug, Default)]
pub struct VoxelCell {
    /// Geometric occupancy / opacity in `[0.0, 1.0]`. Values `>= 0.5` represent solid geometry
    /// that occludes shadow rays, blocks sky visibility, and prevents light leaks through walls.
    pub opacity: f32,
    /// Average surface albedo of geometry intersecting this voxel.
    pub albedo: Vec3,
    /// Emissive radiance injected by emissive geometry in this voxel.
    pub emissive: Vec3,
    /// Directional radiance stored per axis-aligned face (`+X, -X, +Y, -Y, +Z, -Z`).
    /// `faces[d]` represents radiance traveling in direction `VOXEL_DIRS[d]` leaving this voxel.
    pub faces: [Vec3; 6],
}

impl VoxelCell {
    #[inline]
    pub fn is_solid(&self) -> bool {
        self.opacity >= 0.5
    }

    #[inline]
    pub fn average_radiance(&self) -> Vec3 {
        (self.faces[0]
            + self.faces[1]
            + self.faces[2]
            + self.faces[3]
            + self.faces[4]
            + self.faces[5])
            * (1.0 / 6.0)
    }
}

/// Complete 3D Voxel Cone-Traced Global Illumination (VXGI) volume.
///
/// Pipeline (identical full math on every device — zero silent downgrades):
/// 1. Tightly fit a `24 × 16 × 24` (9,216-voxel) 3D grid to the active scene bounds within `probe_range`.
/// 2. Conservative AABB voxelization of scene surfaces (`opacity`, `albedo`, `emissive`).
/// 3. Direct light injection (sun + local lights + emissives) with 3D DDA voxel shadow raymarching.
/// 4. 5-ray hemisphere voxel sky visibility so enclosed rooms are genuinely dark inside.
/// 5. Iterative 6-direction multi-bounce radiosity propagation (blocked by solid voxels).
/// 6. 6-cone voxel cone tracing per GPU probe (`8 × 4 × 8` = 256 L1 SH probes), skipping probes
///    trapped inside solid walls so walls never leak light.
#[derive(Clone, Debug)]
pub struct VoxelGiGrid {
    pub origin: Vec3,
    pub cell_size: Vec3,
    pub dims: [usize; 3],
    pub cells: Vec<VoxelCell>,
}

impl VoxelGiGrid {
    pub fn new(origin: Vec3, cell_size: Vec3, dims: [usize; 3]) -> Self {
        let dims = [dims[0].max(1), dims[1].max(1), dims[2].max(1)];
        let cell_size = Vec3::new(
            cell_size.x.max(0.05),
            cell_size.y.max(0.05),
            cell_size.z.max(0.05),
        );
        let total = dims[0] * dims[1] * dims[2];
        Self {
            origin,
            cell_size,
            dims,
            cells: vec![VoxelCell::default(); total],
        }
    }

    #[inline]
    pub fn index(&self, x: usize, y: usize, z: usize) -> usize {
        (z * self.dims[1] + y) * self.dims[0] + x
    }

    #[inline]
    pub fn in_bounds(&self, x: i32, y: i32, z: i32) -> bool {
        x >= 0
            && y >= 0
            && z >= 0
            && (x as usize) < self.dims[0]
            && (y as usize) < self.dims[1]
            && (z as usize) < self.dims[2]
    }

    #[inline]
    pub fn voxel_center(&self, x: usize, y: usize, z: usize) -> Vec3 {
        self.origin
            + Vec3::new(
                (x as f32 + 0.5) * self.cell_size.x,
                (y as f32 + 0.5) * self.cell_size.y,
                (z as f32 + 0.5) * self.cell_size.z,
            )
    }

    #[inline]
    pub fn world_to_voxel_f(&self, world_pos: Vec3) -> Vec3 {
        Vec3::new(
            (world_pos.x - self.origin.x) / self.cell_size.x,
            (world_pos.y - self.origin.y) / self.cell_size.y,
            (world_pos.z - self.origin.z) / self.cell_size.z,
        )
    }

    /// Conservatively voxelize all scene AABB surfaces into the 3D opacity/albedo/emissive grid.
    pub fn voxelize_surfaces(&mut self, surfaces: &[GiSurfaceSample]) {
        for cell in &mut self.cells {
            *cell = VoxelCell::default();
        }
        let mut counts = vec![0u32; self.cells.len()];

        for surf in surfaces {
            let min_w = surf.position - surf.half_extents;
            let max_w = surf.position + surf.half_extents;
            let min_v = self.world_to_voxel_f(min_w);
            let max_v = self.world_to_voxel_f(max_w);

            if max_v.x < 0.0
                || max_v.y < 0.0
                || max_v.z < 0.0
                || min_v.x >= self.dims[0] as f32
                || min_v.y >= self.dims[1] as f32
                || min_v.z >= self.dims[2] as f32
            {
                continue;
            }

            let x0 = (min_v.x.floor() as i32).clamp(0, self.dims[0] as i32 - 1) as usize;
            let y0 = (min_v.y.floor() as i32).clamp(0, self.dims[1] as i32 - 1) as usize;
            let z0 = (min_v.z.floor() as i32).clamp(0, self.dims[2] as i32 - 1) as usize;

            let x1 = ((max_v.x.ceil() as i32 - 1).max(min_v.x.floor() as i32))
                .clamp(0, self.dims[0] as i32 - 1) as usize;
            let y1 = ((max_v.y.ceil() as i32 - 1).max(min_v.y.floor() as i32))
                .clamp(0, self.dims[1] as i32 - 1) as usize;
            let z1 = ((max_v.z.ceil() as i32 - 1).max(min_v.z.floor() as i32))
                .clamp(0, self.dims[2] as i32 - 1) as usize;

            let albedo = surf.albedo.clamp(Vec3::ZERO, Vec3::ONE);
            let emissive = surf.emissive.max(Vec3::ZERO);

            for z in z0..=z1 {
                for y in y0..=y1 {
                    for x in x0..=x1 {
                        let idx = self.index(x, y, z);
                        let c = counts[idx];
                        let cell = &mut self.cells[idx];
                        if c == 0 {
                            cell.albedo = albedo;
                            cell.emissive = emissive;
                            cell.opacity = 1.0;
                        } else {
                            let inv = 1.0 / (c as f32 + 1.0);
                            cell.albedo = (cell.albedo * (c as f32) + albedo) * inv;
                            cell.emissive = cell.emissive.max(emissive);
                            cell.opacity = 1.0;
                        }
                        counts[idx] = c + 1;
                    }
                }
            }
        }
    }

    /// 3D DDA voxel shadow raymarch. Returns `true` if a solid voxel occludes the ray
    /// between `start_world` (ignoring `start_voxel`) and `max_dist_world`.
    pub fn trace_shadow_ray(
        &self,
        start_world: Vec3,
        dir: Vec3,
        max_dist_world: f32,
        start_voxel: (i32, i32, i32),
    ) -> bool {
        let d = dir.normalize_or_zero();
        if d.length_squared() < 1e-6 || max_dist_world <= 1e-4 {
            return false;
        }
        let min_step = self.cell_size.x.min(self.cell_size.y).min(self.cell_size.z);
        let step_dist = (min_step * 0.55).max(0.05);
        let steps = ((max_dist_world / step_dist).ceil() as usize).min(64);

        let mut t = step_dist;
        for _ in 0..steps {
            if t >= max_dist_world {
                break;
            }
            let p = start_world + d * t;
            let vf = self.world_to_voxel_f(p);
            let vx = vf.x.floor() as i32;
            let vy = vf.y.floor() as i32;
            let vz = vf.z.floor() as i32;
            if !self.in_bounds(vx, vy, vz) {
                return false;
            }
            if (vx, vy, vz) != start_voxel {
                let idx = self.index(vx as usize, vy as usize, vz as usize);
                if self.cells[idx].is_solid() {
                    return true;
                }
            }
            t += step_dist;
        }
        false
    }

    /// Inject direct sunlight, local lights, emissive surfaces, and 5-ray hemisphere sky visibility.
    pub fn inject_direct_lighting(
        &mut self,
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        sun_dir: Vec3,
        sun_color: Vec3,
        lights: &[GiLightSample],
    ) {
        let sun_l = sun_dir.normalize_or_zero();
        let sun_radiance = sun_color.max(Vec3::ZERO) * (gi.sun_bounce.max(0.0) * 2.6);
        let bounce_albedo_scale = gi.bounce_albedo.clamp(0.05, 1.0);
        let sky_strength = gi.sky_strength.max(0.0);
        let ambient_fill =
            Vec3::from_array(gi.ambient_color).max(Vec3::ZERO) * (gi.ambient.max(0.0) * 0.25);

        let max_grid_diag = Vec3::new(
            self.dims[0] as f32 * self.cell_size.x,
            self.dims[1] as f32 * self.cell_size.y,
            self.dims[2] as f32 * self.cell_size.z,
        )
        .length();

        let sky_up = sky_sh.evaluate_irradiance(Vec3::Y).max(Vec3::ZERO) * 0.18 * sky_strength;
        let sky_horiz = (sky_sh.evaluate_irradiance(Vec3::X)
            + sky_sh.evaluate_irradiance(Vec3::NEG_X)
            + sky_sh.evaluate_irradiance(Vec3::Z)
            + sky_sh.evaluate_irradiance(Vec3::NEG_Z))
        .max(Vec3::ZERO)
            * (0.25 * 0.18 * sky_strength);
        let sky_down =
            sky_sh.evaluate_irradiance(Vec3::NEG_Y).max(Vec3::ZERO) * 0.14 * gi.ground_factor.max(0.0);

        for z in 0..self.dims[2] {
            for y in 0..self.dims[1] {
                for x in 0..self.dims[0] {
                    let idx = self.index(x, y, z);
                    let cell_copy = self.cells[idx];
                    let pos = self.voxel_center(x, y, z);

                    if cell_copy.is_solid() {
                        let surf_albedo = cell_copy.albedo * bounce_albedo_scale;
                        let mut faces = [Vec3::ZERO; 6];

                        // Emissive geometry radiates strongly from all exposed faces.
                        if cell_copy.emissive.length_squared() > 1e-6 {
                            for f in &mut faces {
                                *f += cell_copy.emissive * 1.4;
                            }
                        }

                        // Direct sun bounce onto each exposed face of this solid voxel.
                        if sun_radiance.length_squared() > 1e-6 && sun_l.y > 0.01 {
                            for (dir_idx, &face_n) in VOXEL_DIRS.iter().enumerate() {
                                let ndl = face_n.dot(sun_l).max(0.0);
                                if ndl <= 0.0 {
                                    continue;
                                }
                                let (ox, oy, oz) = VOXEL_OFFSETS[dir_idx];
                                let nx = x as i32 + ox;
                                let ny = y as i32 + oy;
                                let nz = z as i32 + oz;
                                let exposed = !self.in_bounds(nx, ny, nz)
                                    || !self.cells[self.index(
                                        nx as usize,
                                        ny as usize,
                                        nz as usize,
                                    )]
                                    .is_solid();
                                if !exposed {
                                    continue;
                                }
                                let face_origin = pos + face_n * (self.cell_size * 0.55);
                                let sun_occluded = self.trace_shadow_ray(
                                    face_origin,
                                    sun_l,
                                    max_grid_diag,
                                    (x as i32, y as i32, z as i32),
                                );
                                if !sun_occluded {
                                    faces[dir_idx] += sun_radiance * surf_albedo * ndl;
                                }
                            }
                        }

                        // Direct local light bounce onto exposed faces.
                        for l in lights {
                            if l.intensity <= 1e-4 || l.range <= 1e-3 {
                                continue;
                            }
                            let to_l = l.position - pos;
                            let dist_sq = to_l.length_squared();
                            if dist_sq >= l.range * l.range {
                                continue;
                            }
                            let dist = dist_sq.sqrt().max(0.1);
                            let l_dir = to_l / dist;
                            let occluded = self.trace_shadow_ray(
                                pos + l_dir * (self.cell_size.x.min(self.cell_size.z) * 0.55),
                                l_dir,
                                dist,
                                (x as i32, y as i32, z as i32),
                            );
                            if occluded {
                                continue;
                            }
                            let r2 = dist_sq / (l.range * l.range).max(1e-4);
                            let win = (1.0 - r2 * r2).max(0.0);
                            let atten = (win * win) / (dist_sq + 1.0);
                            let l_rad = l.color.max(Vec3::ZERO) * (l.intensity * atten * 2.8);
                            for (dir_idx, &face_n) in VOXEL_DIRS.iter().enumerate() {
                                let ndl = face_n.dot(l_dir).max(0.0);
                                if ndl > 0.0 {
                                    faces[dir_idx] += l_rad * surf_albedo * ndl;
                                }
                            }
                        }

                        self.cells[idx].faces = faces;
                    } else {
                        // Open air voxel: real 5-ray hemisphere sky visibility.
                        // Inside a sealed room, 0 of 5 rays escape -> sky_vis == 0.0 (truly dark!).
                        let mut open_rays = 0u32;
                        for &sdir in &SKY_VIS_DIRS {
                            if !self.trace_shadow_ray(
                                pos,
                                sdir,
                                max_grid_diag,
                                (x as i32, y as i32, z as i32),
                            ) {
                                open_rays += 1;
                            }
                        }
                        let sky_vis = (open_rays as f32) * 0.2;
                        // Subtle interior ambient floor scales with sky visibility so sealed dark rooms stay dark.
                        let base_fill = ambient_fill * (0.15 + 0.85 * sky_vis);
                        let mut faces = [base_fill; 6];
                        if sky_vis > 0.0 {
                            faces[3] += sky_up * sky_vis;
                            faces[0] += sky_horiz * sky_vis;
                            faces[1] += sky_horiz * sky_vis;
                            faces[4] += sky_horiz * sky_vis;
                            faces[5] += sky_horiz * sky_vis;
                            faces[2] += sky_down * sky_vis;
                        }
                        self.cells[idx].faces = faces;
                    }
                }
            }
        }
    }

    /// Iterative 6-direction radiosity propagation across the 3D voxel grid.
    ///
    /// - Empty voxels transmit radiance forward and scatter sideways smoothly.
    /// - Solid voxels **strictly block** transmission (preventing light leaks through walls)
    ///   and reflect incoming radiance back out of the hit face scaled by `albedo * bounce_strength`.
    pub fn propagate(&mut self, iterations: usize, bounce_strength: f32) {
        let bounce = bounce_strength.clamp(0.0, 2.0);
        let mut next_faces = vec![[Vec3::ZERO; 6]; self.cells.len()];

        for _ in 0..iterations {
            for z in 0..self.dims[2] {
                for y in 0..self.dims[1] {
                    for x in 0..self.dims[0] {
                        let idx = self.index(x, y, z);
                        let cell = self.cells[idx];
                        let mut accum = cell.faces;

                        if cell.is_solid() {
                            for dir_idx in 0..6 {
                                let (ox, oy, oz) = VOXEL_OFFSETS[dir_idx];
                                let nx = x as i32 + ox;
                                let ny = y as i32 + oy;
                                let nz = z as i32 + oz;
                                if !self.in_bounds(nx, ny, nz) {
                                    continue;
                                }
                                let n_cell = self.cells[self.index(
                                    nx as usize,
                                    ny as usize,
                                    nz as usize,
                                )];
                                if !n_cell.is_solid() {
                                    let opp = OPPOSITE_FACE[dir_idx];
                                    let incoming = n_cell.faces[opp];
                                    accum[dir_idx] = accum[dir_idx].max(
                                        cell.faces[dir_idx]
                                            + incoming * cell.albedo * (bounce * 0.65),
                                    );
                                }
                            }
                            next_faces[idx] = accum;
                            continue;
                        }

                        // Open voxel: gather directional radiance from the 6 neighbors.
                        for dir_idx in 0..6 {
                            let src_dir = OPPOSITE_FACE[dir_idx];
                            let (ox, oy, oz) = VOXEL_OFFSETS[src_dir];
                            let nx = x as i32 + ox;
                            let ny = y as i32 + oy;
                            let nz = z as i32 + oz;
                            if !self.in_bounds(nx, ny, nz) {
                                continue;
                            }
                            let n_cell =
                                self.cells[self.index(nx as usize, ny as usize, nz as usize)];
                            let incoming = n_cell.faces[dir_idx];
                            let forward_gain = if n_cell.is_solid() {
                                0.92 * bounce.max(0.35)
                            } else {
                                0.78
                            };
                            accum[dir_idx] = accum[dir_idx].max(incoming * forward_gain);

                            let side_gain = if n_cell.is_solid() {
                                0.42 * bounce.max(0.25)
                            } else {
                                0.24
                            };
                            for orth in 0..6 {
                                if orth != dir_idx && orth != src_dir {
                                    accum[orth] = accum[orth].max(incoming * side_gain);
                                }
                            }
                        }

                        next_faces[idx] = accum;
                    }
                }
            }

            for (cell, nf) in self.cells.iter_mut().zip(next_faces.iter()) {
                cell.faces = *nf;
            }
        }
    }

    /// Sample directional diffuse irradiance at a world position and surface normal
    /// directly from the 3D voxel radiance grid using trilinear interpolation.
    pub fn sample_irradiance(&self, world_pos: Vec3, normal: Vec3) -> Vec3 {
        let n = normal.normalize_or_zero();
        let min_cell = self.cell_size.x.min(self.cell_size.y).min(self.cell_size.z);
        let sample_pos = world_pos + n * (min_cell * 0.65);
        let vf = self.world_to_voxel_f(sample_pos) - Vec3::splat(0.5);
        let max_x = (self.dims[0] as f32 - 1.0).max(0.0);
        let max_y = (self.dims[1] as f32 - 1.0).max(0.0);
        let max_z = (self.dims[2] as f32 - 1.0).max(0.0);
        let gx = vf.x.clamp(0.0, max_x);
        let gy = vf.y.clamp(0.0, max_y);
        let gz = vf.z.clamp(0.0, max_z);

        let bx = gx.floor() as usize;
        let by = gy.floor() as usize;
        let bz = gz.floor() as usize;
        let fx = gx - bx as f32;
        let fy = gy - by as f32;
        let fz = gz - bz as f32;

        let mut dir_weights = [0.0f32; 6];
        let mut dir_w_sum = 0.0f32;
        for (i, &d) in VOXEL_DIRS.iter().enumerate() {
            let w = (-d.dot(n)).max(0.0);
            dir_weights[i] = w;
            dir_w_sum += w;
        }
        if dir_w_sum <= 1e-5 {
            return Vec3::ZERO;
        }

        let mut acc = Vec3::ZERO;
        let mut w_sum = 0.0f32;

        for dz in 0..2 {
            let pz = (bz + dz).min(self.dims[2] - 1);
            let wz = if dz == 1 { fz } else { 1.0 - fz };
            for dy in 0..2 {
                let py = (by + dy).min(self.dims[1] - 1);
                let wy = if dy == 1 { fy } else { 1.0 - fy };
                for dx in 0..2 {
                    let px = (bx + dx).min(self.dims[0] - 1);
                    let wx = if dx == 1 { fx } else { 1.0 - fx };
                    let cell = &self.cells[self.index(px, py, pz)];
                    let open_w = if cell.is_solid() { 0.02 } else { 1.0 };
                    let w = wx * wy * wz * open_w;
                    if w <= 1e-5 {
                        continue;
                    }
                    let mut irr = Vec3::ZERO;
                    for i in 0..6 {
                        if dir_weights[i] > 0.0 {
                            irr += cell.faces[i] * dir_weights[i];
                        }
                    }
                    acc += (irr / dir_w_sum) * w;
                    w_sum += w;
                }
            }
        }

        if w_sum <= 1e-5 {
            Vec3::ZERO
        } else {
            acc / w_sum
        }
    }

    /// Voxel cone trace along `dir` from `origin` accumulating front-to-back radiance and occlusion.
    pub fn trace_cone(&self, origin: Vec3, dir: Vec3, cone_tan: f32, max_dist: f32) -> (Vec3, f32) {
        let d = dir.normalize_or_zero();
        if d.length_squared() < 1e-6 || max_dist <= 1e-4 {
            return (Vec3::ZERO, 0.0);
        }
        let min_cell = self.cell_size.x.min(self.cell_size.y).min(self.cell_size.z);
        let mut t = min_cell * 0.65;
        let mut accum_rad = Vec3::ZERO;
        let mut accum_occ = 0.0f32;

        while t < max_dist && accum_occ < 0.96 {
            let p = origin + d * t;
            let vf = self.world_to_voxel_f(p);
            let vx = vf.x.floor() as i32;
            let vy = vf.y.floor() as i32;
            let vz = vf.z.floor() as i32;
            if !self.in_bounds(vx, vy, vz) {
                break;
            }
            let cell = &self.cells[self.index(vx as usize, vy as usize, vz as usize)];
            let mut face_rad = Vec3::ZERO;
            let mut fw_sum = 0.0f32;
            for (i, &vd) in VOXEL_DIRS.iter().enumerate() {
                let w = (-vd.dot(d)).max(0.0);
                if w > 0.0 {
                    face_rad += cell.faces[i] * w;
                    fw_sum += w;
                }
            }
            if fw_sum > 1e-5 {
                face_rad /= fw_sum;
            }
            let step_occ = if cell.is_solid() { 0.88 } else { 0.06 };
            let remaining = 1.0 - accum_occ;
            accum_rad += face_rad * (remaining * step_occ);
            accum_occ += remaining * step_occ;

            let diameter = (2.0 * cone_tan * t).max(min_cell);
            t += diameter * 0.55;
        }

        (accum_rad, accum_occ.clamp(0.0, 1.0))
    }

    /// Build and solve a tightly scene-fitted 24×16×24 3D Voxel GI volume.
    pub fn build_and_solve(
        gi: &LiveGlobalIlluminationParams,
        sky_sh: &ShL2,
        focus_center: Vec3,
        sun_dir: Vec3,
        sun_color: Vec3,
        surfaces: &[GiSurfaceSample],
        lights: &[GiLightSample],
    ) -> Self {
        let range = gi.probe_range.clamp(6.0, 64.0);
        let dims = [24usize, 16usize, 24usize];

        // Tightly fit the voxel volume to actual scene geometry within `probe_range`
        // so rooms get fine ~0.5m–1.0m voxels instead of wasting 90% of the grid on empty space.
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);
        let max_clamp_min = focus_center - Vec3::new(range, range * 0.6, range);
        let max_clamp_max = focus_center + Vec3::new(range, range * 0.6, range);
        let mut any_surf = false;

        for s in surfaces {
            let smin = (s.position - s.half_extents).max(max_clamp_min);
            let smax = (s.position + s.half_extents).min(max_clamp_max);
            if smin.x <= smax.x && smin.y <= smax.y && smin.z <= smax.z {
                bmin = bmin.min(smin);
                bmax = bmax.max(smax);
                any_surf = true;
            }
        }

        let (origin, span) = if any_surf {
            let pad = Vec3::new(1.5, 1.2, 1.5);
            let pmin = bmin - pad;
            let pmax = bmax + pad;
            let raw_span = pmax - pmin;
            let span = Vec3::new(
                raw_span.x.clamp(8.0, range * 2.0),
                raw_span.y.clamp(5.0, range * 1.2),
                raw_span.z.clamp(8.0, range * 2.0),
            );
            let center = (pmin + pmax) * 0.5;
            (center - span * 0.5, span)
        } else {
            let span = Vec3::new(range * 1.5, (range * 0.75).clamp(6.0, 24.0), range * 1.5);
            (focus_center - Vec3::new(span.x * 0.5, span.y * 0.35, span.z * 0.5), span)
        };

        let cell_size = Vec3::new(
            span.x / dims[0] as f32,
            span.y / dims[1] as f32,
            span.z / dims[2] as f32,
        );

        let mut grid = Self::new(origin, cell_size, dims);
        grid.voxelize_surfaces(surfaces);
        grid.inject_direct_lighting(gi, sky_sh, sun_dir, sun_color, lights);
        let iterations = if gi.multi_bounce { 5 } else { 2 };
        grid.propagate(iterations, gi.bounce_strength);
        grid
    }

    /// Project the solved 3D Voxel GI radiance field into the 256-probe GPU L1 SH `GiProbeVolume`
    /// using real 6-cone voxel cone tracing per probe, and marking probes buried inside solid
    /// walls as invalid (`meta[0] = 0.0`) so walls never leak light.
    pub fn to_probe_volume(&self, gi: &LiveGlobalIlluminationParams, sky_sh: &ShL2) -> GiProbeVolume {
        let p_dims = [8u32, 4u32, 8u32];
        let total = (p_dims[0] * p_dims[1] * p_dims[2]) as usize;
        debug_assert!(total <= MAX_GI_PROBES);

        let world_size = Vec3::new(
            self.dims[0] as f32 * self.cell_size.x,
            self.dims[1] as f32 * self.cell_size.y,
            self.dims[2] as f32 * self.cell_size.z,
        );
        let p_cell = Vec3::new(
            world_size.x / (p_dims[0] - 1) as f32,
            world_size.y / (p_dims[1] - 1) as f32,
            world_size.z / (p_dims[2] - 1) as f32,
        );
        let cone_max_dist = world_size.length() * 0.45;

        let mut probes = vec![GiProbeL1::default(); total];

        for pz in 0..p_dims[2] as usize {
            for py in 0..p_dims[1] as usize {
                for px in 0..p_dims[0] as usize {
                    let world_pos = self.origin
                        + Vec3::new(
                            px as f32 * p_cell.x,
                            py as f32 * p_cell.y,
                            pz as f32 * p_cell.z,
                        );

                    // Check if this probe sits strictly inside a solid voxel surrounded by solids.
                    let vf = self.world_to_voxel_f(world_pos);
                    let vx = (vf.x.floor() as i32).clamp(0, self.dims[0] as i32 - 1);
                    let vy = (vf.y.floor() as i32).clamp(0, self.dims[1] as i32 - 1);
                    let vz = (vf.z.floor() as i32).clamp(0, self.dims[2] as i32 - 1);
                    let in_solid = self.cells[self.index(vx as usize, vy as usize, vz as usize)].is_solid();
                    let mut buried = in_solid;
                    if in_solid {
                        for &(ox, oy, oz) in &VOXEL_OFFSETS {
                            if self.in_bounds(vx + ox, vy + oy, vz + oz)
                                && !self.cells[self.index(
                                    (vx + ox) as usize,
                                    (vy + oy) as usize,
                                    (vz + oz) as usize,
                                )]
                                .is_solid()
                            {
                                buried = false;
                                break;
                            }
                        }
                    }

                    let idx = (pz * p_dims[1] as usize + py) * p_dims[0] as usize + px;
                    if buried {
                        probes[idx] = GiProbeL1 {
                            sh_r: [0.0; 4],
                            sh_g: [0.0; 4],
                            sh_b: [0.0; 4],
                            meta: [0.0, 0.0, 0.0, 0.0],
                        };
                        continue;
                    }

                    // 6-cone voxel cone tracing blended with local voxel irradiance for crisp
                    // directional contrast, real dark interior corners, and vivid color bounce.
                    let mut sh_r = [0.0f32; 4];
                    let mut sh_g = [0.0f32; 4];
                    let mut sh_b = [0.0f32; 4];

                    for &n in &VOXEL_DIRS {
                        let local_irr = self.sample_irradiance(world_pos, n);
                        let (cone_rad, cone_occ) = self.trace_cone(world_pos, n, 0.577, cone_max_dist);
                        // Combine near-field voxel radiosity with cone-traced far-field + ambient occlusion.
                        let irr = local_irr * (1.0 - cone_occ * 0.45) + cone_rad * 0.85;
                        let c0 = 1.0 / 6.0;
                        let c1 = 0.75;
                        sh_r[0] += irr.x * c0;
                        sh_g[0] += irr.y * c0;
                        sh_b[0] += irr.z * c0;

                        sh_r[1] += irr.x * n.y * c1;
                        sh_g[1] += irr.y * n.y * c1;
                        sh_b[1] += irr.z * n.y * c1;

                        sh_r[2] += irr.x * n.z * c1;
                        sh_g[2] += irr.y * n.z * c1;
                        sh_b[2] += irr.z * n.z * c1;

                        sh_r[3] += irr.x * n.x * c1;
                        sh_g[3] += irr.y * n.x * c1;
                        sh_b[3] += irr.z * n.x * c1;
                    }

                    probes[idx] = GiProbeL1 {
                        sh_r,
                        sh_g,
                        sh_b,
                        meta: [1.0, 0.0, 0.0, 0.0],
                    };
                }
            }
        }

        let center_pos = self.origin + world_size * 0.5;
        let mut center_sh = *sky_sh;
        let center_irr = self.sample_irradiance(center_pos, Vec3::Y);
        center_sh.coeffs[0] = center_sh.coeffs[0].max(center_irr);

        GiProbeVolume {
            origin: self.origin,
            cell_size: p_cell,
            dims: p_dims,
            intensity: gi.intensity.clamp(0.0, 3.0),
            enabled: gi.enabled && gi.intensity > 1e-4,
            probes,
            center_sh,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voxel_gi_bounces_red_color_bleeding_onto_nearby_surface() {
        let mut gi = LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        gi.intensity = 1.0;
        gi.bounce_strength = 1.0;
        gi.sun_bounce = 1.5;
        gi.sky_strength = 0.0;
        gi.ambient = 0.0;

        let red_floor = GiSurfaceSample {
            position: Vec3::new(0.0, -0.5, 0.0),
            half_extents: Vec3::new(6.0, 0.5, 6.0),
            albedo: Vec3::new(1.0, 0.05, 0.05),
            emissive: Vec3::ZERO,
        };
        let grid = VoxelGiGrid::build_and_solve(
            &gi,
            &ShL2::zero(),
            Vec3::ZERO,
            Vec3::new(0.2, 1.0, 0.1).normalize(),
            Vec3::ONE,
            &[red_floor],
            &[],
        );

        let irr = grid.sample_irradiance(Vec3::new(0.0, 1.5, 0.0), Vec3::NEG_Y);
        assert!(
            irr.x > irr.y * 2.0 && irr.x > 0.05,
            "expected strong red color bleeding from sunlit red floor, got {:?}",
            irr
        );
    }

    #[test]
    fn voxel_gi_enclosed_room_blocks_sky_light_and_stays_dark() {
        let mut gi = LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        gi.intensity = 1.0;
        gi.sky_strength = 1.0;
        gi.sun_bounce = 1.0;
        gi.ambient = 0.0;

        let sky = ShL2::project_environment(|_| Vec3::new(0.8, 0.9, 1.0), 256);
        let surfaces = vec![
            // Floor
            GiSurfaceSample {
                position: Vec3::new(0.0, 0.0, 0.0),
                half_extents: Vec3::new(4.0, 0.4, 4.0),
                albedo: Vec3::splat(0.7),
                emissive: Vec3::ZERO,
            },
            // Roof
            GiSurfaceSample {
                position: Vec3::new(0.0, 4.0, 0.0),
                half_extents: Vec3::new(4.0, 0.4, 4.0),
                albedo: Vec3::splat(0.7),
                emissive: Vec3::ZERO,
            },
            // 4 Walls
            GiSurfaceSample {
                position: Vec3::new(4.0, 2.0, 0.0),
                half_extents: Vec3::new(0.4, 2.2, 4.0),
                albedo: Vec3::splat(0.7),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(-4.0, 2.0, 0.0),
                half_extents: Vec3::new(0.4, 2.2, 4.0),
                albedo: Vec3::splat(0.7),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 2.0, 4.0),
                half_extents: Vec3::new(4.0, 2.2, 0.4),
                albedo: Vec3::splat(0.7),
                emissive: Vec3::ZERO,
            },
            GiSurfaceSample {
                position: Vec3::new(0.0, 2.0, -4.0),
                half_extents: Vec3::new(4.0, 2.2, 0.4),
                albedo: Vec3::splat(0.7),
                emissive: Vec3::ZERO,
            },
        ];

        let grid = VoxelGiGrid::build_and_solve(
            &gi,
            &sky,
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::Y,
            Vec3::ONE,
            &surfaces,
            &[],
        );

        let inside = grid.sample_irradiance(Vec3::new(0.0, 2.0, 0.0), Vec3::Y);
        let outside = grid.sample_irradiance(Vec3::new(0.0, 5.2, 0.0), Vec3::Y);
        assert!(
            inside.length() < outside.length() * 0.15,
            "sealed room interior must stay dark vs outdoor sky: inside={:?}, outside={:?}",
            inside,
            outside
        );
    }

    #[test]
    fn voxel_gi_blocks_light_leaking_through_solid_wall() {
        let mut gi = LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        gi.intensity = 1.0;
        gi.bounce_strength = 1.0;
        gi.sky_strength = 0.0;
        gi.sun_bounce = 0.0;
        gi.ambient = 0.0;

        let wall = GiSurfaceSample {
            position: Vec3::new(0.0, 2.0, 0.0),
            half_extents: Vec3::new(1.0, 5.0, 8.0),
            albedo: Vec3::splat(0.5),
            emissive: Vec3::ZERO,
        };
        let emitter = GiSurfaceSample {
            position: Vec3::new(2.8, 2.0, 0.0),
            half_extents: Vec3::new(0.8, 0.8, 0.8),
            albedo: Vec3::ONE,
            emissive: Vec3::new(0.0, 5.0, 0.0),
        };

        let grid = VoxelGiGrid::build_and_solve(
            &gi,
            &ShL2::zero(),
            Vec3::new(0.0, 2.0, 0.0),
            Vec3::Y,
            Vec3::ZERO,
            &[wall, emitter],
            &[],
        );

        let lit_side = grid.sample_irradiance(Vec3::new(1.5, 2.0, 0.0), Vec3::X);
        let dark_side = grid.sample_irradiance(Vec3::new(-2.2, 2.0, 0.0), Vec3::X);
        assert!(
            lit_side.y > 0.2,
            "lit side should receive strong green emissive bounce, got {:?}",
            lit_side
        );
        assert!(
            dark_side.y < lit_side.y * 0.2,
            "solid wall must block direct light leaking: lit={:?} dark={:?}",
            lit_side,
            dark_side
        );
    }

    #[test]
    fn voxel_gi_projects_into_valid_256_probe_gpu_volume() {
        let mut gi = LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        let floor = GiSurfaceSample {
            position: Vec3::new(0.0, -0.5, 0.0),
            half_extents: Vec3::new(8.0, 0.5, 8.0),
            albedo: Vec3::new(0.2, 0.6, 0.9),
            emissive: Vec3::ZERO,
        };
        let grid = VoxelGiGrid::build_and_solve(
            &gi,
            &ShL2::zero(),
            Vec3::ZERO,
            Vec3::Y,
            Vec3::ONE,
            &[floor],
            &[],
        );
        let vol = grid.to_probe_volume(&gi, &ShL2::zero());
        assert!(vol.enabled);
        assert_eq!(vol.probes.len(), MAX_GI_PROBES);
        let sampled = vol.sample_irradiance_unscaled(Vec3::new(0.0, 1.0, 0.0), Vec3::NEG_Y);
        assert!(sampled.is_some());
        let irr = sampled.unwrap();
        assert!(irr.z > irr.x, "blue floor should bounce blue light: {:?}", irr);
    }

    #[test]
    fn voxel_cone_trace_detects_occluder_and_radiance() {
        let mut gi = LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        gi.sky_strength = 0.0;
        gi.ambient = 0.0;

        let glowing_wall = GiSurfaceSample {
            position: Vec3::new(4.0, 1.0, 0.0),
            half_extents: Vec3::new(1.0, 3.0, 3.0),
            albedo: Vec3::ONE,
            emissive: Vec3::new(3.0, 1.5, 0.2),
        };
        let grid = VoxelGiGrid::build_and_solve(
            &gi,
            &ShL2::zero(),
            Vec3::ZERO,
            Vec3::Y,
            Vec3::ZERO,
            &[glowing_wall],
            &[],
        );
        let (rad, occ) = grid.trace_cone(Vec3::new(0.0, 1.0, 0.0), Vec3::X, 0.35, 10.0);
        assert!(occ > 0.5, "cone should hit solid wall, occ={}", occ);
        assert!(rad.x > 0.1, "cone should accumulate emissive radiance, rad={:?}", rad);
    }
}
