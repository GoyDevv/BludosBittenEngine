use bbe_core::Vec3;
use bbe_renderer::sdfgi::{
    LiveSdfgiParams, SdfLight, SdfMaterial, SdfObject, SdfPrimitiveKind, SdfTriangleMesh,
    SdfgiVolume, evaluate_scene_normal, evaluate_scene_sdf, evaluate_sky_gradient,
};
use image::{Rgba, RgbaImage};
use std::f32::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Instant;

const PANEL_W: usize = 640;
const PANEL_H: usize = 540;
const GRID_COLS: usize = 4;
const GRID_ROWS: usize = 2;
const SPLIT_W: usize = 1280;
const SPLIT_H: usize = 720;

fn push_box_triangles(
    vertices: &mut Vec<Vec3>,
    indices: &mut Vec<[u32; 3]>,
    center: Vec3,
    half: Vec3,
) {
    let base = vertices.len() as u32;
    let min = center - half;
    let max = center + half;
    let corners = [
        Vec3::new(min.x, min.y, min.z),
        Vec3::new(max.x, min.y, min.z),
        Vec3::new(max.x, max.y, min.z),
        Vec3::new(min.x, max.y, min.z),
        Vec3::new(min.x, min.y, max.z),
        Vec3::new(max.x, min.y, max.z),
        Vec3::new(max.x, max.y, max.z),
        Vec3::new(min.x, max.y, max.z),
    ];
    vertices.extend_from_slice(&corners);
    let tris = [
        [0, 2, 1],
        [0, 3, 2],
        [4, 5, 6],
        [4, 6, 7],
        [0, 4, 7],
        [0, 7, 3],
        [1, 2, 6],
        [1, 6, 5],
        [0, 1, 5],
        [0, 5, 4],
        [3, 7, 6],
        [3, 6, 2],
    ];
    for t in tris {
        indices.push([base + t[0], base + t[1], base + t[2]]);
    }
}

fn make_box_mesh(center: Vec3, half: Vec3, material: SdfMaterial) -> SdfTriangleMesh {
    let mut vertices = Vec::with_capacity(8);
    let mut indices = Vec::with_capacity(12);
    push_box_triangles(&mut vertices, &mut indices, center, half);
    SdfTriangleMesh {
        vertices,
        indices,
        bounds_min: center - half,
        bounds_max: center + half,
        material,
    }
}

fn build_gallery_scene() -> (Vec<SdfObject>, Vec<SdfTriangleMesh>, Vec<SdfLight>) {
    let travertine = SdfMaterial::diffuse(Vec3::new(0.80, 0.75, 0.67), 0.36);
    let plaster = SdfMaterial::diffuse(Vec3::new(0.88, 0.85, 0.80), 0.86);
    let terracotta = SdfMaterial::diffuse(Vec3::new(0.84, 0.24, 0.13), 0.80);
    let aegean_teal = SdfMaterial::diffuse(Vec3::new(0.09, 0.47, 0.56), 0.78);
    let beam_stone = SdfMaterial::diffuse(Vec3::new(0.76, 0.71, 0.63), 0.72);
    let plinth_stone = SdfMaterial::diffuse(Vec3::new(0.84, 0.80, 0.74), 0.42);
    let alabaster = SdfMaterial::diffuse(Vec3::new(0.94, 0.92, 0.89), 0.72);
    let brushed_gold = SdfMaterial::metallic(Vec3::new(0.98, 0.78, 0.36), 0.14, 0.96);
    let sage_monolith = SdfMaterial::metallic(Vec3::new(0.46, 0.64, 0.55), 0.30, 0.04);
    let warm_amber_bar = SdfMaterial::emissive(Vec3::new(11.0, 5.8, 2.0));
    let bronze_trim = SdfMaterial::metallic(Vec3::new(0.20, 0.17, 0.14), 0.38, 0.75);
    let vessel_clay = SdfMaterial::metallic(Vec3::new(0.74, 0.35, 0.23), 0.34, 0.04);

    let wall_boxes: Vec<(Vec3, Vec3, SdfMaterial)> = vec![
        (Vec3::new(0.0, -0.30, 0.0), Vec3::new(4.6, 0.30, 5.2), travertine),
        (Vec3::new(0.0, 2.40, -4.30), Vec3::new(4.6, 2.70, 0.30), plaster),
        (Vec3::new(-4.10, 2.40, 0.0), Vec3::new(0.30, 2.70, 5.2), terracotta),
        (Vec3::new(4.10, 2.40, -3.50), Vec3::new(0.30, 2.70, 1.50), aegean_teal),
        (Vec3::new(4.10, 2.40, 3.20), Vec3::new(0.30, 2.70, 1.80), aegean_teal),
        (Vec3::new(4.10, 0.325, -0.30), Vec3::new(0.30, 0.325, 1.70), aegean_teal),
        (Vec3::new(4.10, 4.48, -0.30), Vec3::new(0.30, 0.33, 1.70), aegean_teal),
        (Vec3::new(4.10, 2.40, -0.30), Vec3::new(0.14, 1.80, 0.08), bronze_trim),
        (Vec3::new(4.10, 2.55, -0.30), Vec3::new(0.14, 0.08, 1.70), bronze_trim),
        (Vec3::new(0.0, 4.95, -3.15), Vec3::new(4.6, 0.25, 1.65), plaster),
        (Vec3::new(0.0, 4.95, 2.85), Vec3::new(4.6, 0.25, 2.35), plaster),
        (Vec3::new(-3.35, 4.95, -0.50), Vec3::new(1.25, 0.25, 1.00), plaster),
        (Vec3::new(3.35, 4.95, -0.50), Vec3::new(1.25, 0.25, 1.00), plaster),
        (Vec3::new(-0.70, 4.72, -0.50), Vec3::new(0.09, 0.14, 1.05), beam_stone),
        (Vec3::new(0.70, 4.72, -0.50), Vec3::new(0.09, 0.14, 1.05), beam_stone),
    ];

    let mut all_objects = Vec::new();
    let mut room_meshes = Vec::new();
    for (center, half, mat) in &wall_boxes {
        room_meshes.push(make_box_mesh(*center, *half, *mat));
        all_objects.push(SdfObject {
            center: *center,
            kind: SdfPrimitiveKind::Box {
                half_extents: *half,
            },
            material: *mat,
        });
    }

    let prop_objects = vec![
        SdfObject {
            center: Vec3::new(0.0, 3.25, -3.92),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(1.95, 0.08, 0.08),
            },
            material: warm_amber_bar,
        },
        SdfObject {
            center: Vec3::new(0.0, 3.41, -3.86),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(2.10, 0.05, 0.16),
            },
            material: bronze_trim,
        },
        SdfObject {
            center: Vec3::new(0.0, 0.26, -0.65),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(2.25, 0.26, 1.15),
            },
            material: plinth_stone,
        },
        SdfObject {
            center: Vec3::new(-1.08, 1.32, -0.45),
            kind: SdfPrimitiveKind::Sphere { radius: 0.80 },
            material: alabaster,
        },
        SdfObject {
            center: Vec3::new(1.05, 1.18, -0.35),
            kind: SdfPrimitiveKind::Sphere { radius: 0.66 },
            material: brushed_gold,
        },
        SdfObject {
            center: Vec3::new(0.0, 1.48, -1.18),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.44, 0.96, 0.38),
            },
            material: sage_monolith,
        },
        SdfObject {
            center: Vec3::new(2.85, 2.35, -2.55),
            kind: SdfPrimitiveKind::Cylinder {
                radius: 0.34,
                half_height: 2.35,
            },
            material: travertine,
        },
        SdfObject {
            center: Vec3::new(2.25, 0.38, 0.95),
            kind: SdfPrimitiveKind::Cylinder {
                radius: 0.26,
                half_height: 0.38,
            },
            material: vessel_clay,
        },
    ];
    all_objects.extend_from_slice(&prop_objects);

    let lights = vec![SdfLight {
        position: Vec3::new(0.0, 3.05, -3.55),
        color: Vec3::new(9.5, 5.2, 2.1),
        range: 9.0,
        direction: Vec3::NEG_Y,
        spot_cos_outer: -1.0,
    }];

    (all_objects, room_meshes, lights)
}

fn f16_bits_to_f32(bits: u16) -> f32 {
    let sign = ((bits as u32) & 0x8000) << 16;
    let exp = ((bits as u32) >> 10) & 0x1F;
    let mant = (bits as u32) & 0x03FF;
    let out = if exp == 0 {
        if mant == 0 {
            sign
        } else {
            let mut m = mant;
            let mut e: i32 = -14;
            while (m & 0x0400) == 0 {
                m <<= 1;
                e -= 1;
            }
            m &= 0x03FF;
            sign | (((e + 127) as u32) << 23) | (m << 13)
        }
    } else if exp == 31 {
        sign | 0x7F80_0000 | (mant << 13)
    } else {
        sign | ((exp + 112) << 23) | (mant << 13)
    };
    f32::from_bits(out)
}

fn format_vram(vram_kb: f64) -> String {
    if vram_kb < 1024.0 {
        format!("{:.0} KB", vram_kb)
    } else {
        format!("{:.2} MB", vram_kb / 1024.0)
    }
}

struct GpuQuantizedSdfgi {
    bounds_min: Vec3,
    bounds_inv_extent: Vec3,
    voxel_dims: [usize; 3],
    probe_dims: [usize; 3],
    max_encoded_distance: f32,
    sdf_r8: Vec<i8>,
    rad_rgba8: Vec<[u8; 4]>,
    probe_atlas: Vec<[f32; 4]>,
    ao_strength: f32,
    cone_steps: u32,
    glossy_cutoff: f32,
    gi_intensity: f32,
    normal_bias: f32,
    min_voxel: f32,
    sun_dir: Vec3,
    sun_color: Vec3,
    sky_zenith: Vec3,
    sky_horizon: Vec3,
}

impl GpuQuantizedSdfgi {
    fn from_volume(vol: &SdfgiVolume, params: &LiveSdfgiParams) -> Self {
        let u = vol.build_gpu_uniform(params);
        let sdf_r8 = vol.voxels.pack_sdf_r8_snorm();
        let rad_rgba8 = vol.voxels.pack_radiance_rgba8();
        let probe_f16 = vol.pack_probes_atlas_rgba16f();
        let mut probe_atlas = Vec::with_capacity(probe_f16.len() / 4);
        for c in probe_f16.chunks_exact(4) {
            probe_atlas.push([
                f16_bits_to_f32(c[0]),
                f16_bits_to_f32(c[1]),
                f16_bits_to_f32(c[2]),
                f16_bits_to_f32(c[3]),
            ]);
        }
        let extent = vol.voxels.bounds_max - vol.voxels.bounds_min;
        let min_voxel = (extent.x / vol.voxels.dims[0] as f32)
            .min(extent.y / vol.voxels.dims[1] as f32)
            .min(extent.z / vol.voxels.dims[2] as f32)
            .max(0.06);
        Self {
            bounds_min: vol.voxels.bounds_min,
            bounds_inv_extent: Vec3::new(
                1.0 / extent.x.max(1e-4),
                1.0 / extent.y.max(1e-4),
                1.0 / extent.z.max(1e-4),
            ),
            voxel_dims: [
                vol.voxels.dims[0] as usize,
                vol.voxels.dims[1] as usize,
                vol.voxels.dims[2] as usize,
            ],
            probe_dims: [
                vol.probes.dims[0] as usize,
                vol.probes.dims[1] as usize,
                vol.probes.dims[2] as usize,
            ],
            max_encoded_distance: vol.voxels.max_encoded_distance,
            sdf_r8,
            rad_rgba8,
            probe_atlas,
            ao_strength: u.params0[2],
            cone_steps: params.effective_cone_steps().min(24),
            glossy_cutoff: u.params1[1],
            gi_intensity: u.params0[1],
            normal_bias: u.params1[3].max(min_voxel * 0.65),
            min_voxel,
            sun_dir: vol.sun_dir,
            sun_color: vol.sun_color,
            sky_zenith: vol.sky_zenith,
            sky_horizon: vol.sky_horizon,
        }
    }

    #[inline]
    fn world_to_uvw(&self, p: Vec3) -> Vec3 {
        (p - self.bounds_min) * self.bounds_inv_extent
    }

    fn sample_sdf_uvw(&self, uvw: Vec3) -> f32 {
        let [nx, ny, nz] = self.voxel_dims;
        let fx = (uvw.x.clamp(0.0, 1.0) * nx as f32 - 0.5).clamp(0.0, (nx - 1) as f32);
        let fy = (uvw.y.clamp(0.0, 1.0) * ny as f32 - 0.5).clamp(0.0, (ny - 1) as f32);
        let fz = (uvw.z.clamp(0.0, 1.0) * nz as f32 - 0.5).clamp(0.0, (nz - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let z0 = fz.floor() as usize;
        let x1 = (x0 + 1).min(nx - 1);
        let y1 = (y0 + 1).min(ny - 1);
        let z1 = (z0 + 1).min(nz - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let tz = fz - z0 as f32;
        let fetch = |x: usize, y: usize, z: usize| -> f32 {
            (self.sdf_r8[(z * ny + y) * nx + x] as f32 / 127.0) * self.max_encoded_distance
        };
        let c00 = fetch(x0, y0, z0) * (1.0 - tx) + fetch(x1, y0, z0) * tx;
        let c10 = fetch(x0, y1, z0) * (1.0 - tx) + fetch(x1, y1, z0) * tx;
        let c01 = fetch(x0, y0, z1) * (1.0 - tx) + fetch(x1, y0, z1) * tx;
        let c11 = fetch(x0, y1, z1) * (1.0 - tx) + fetch(x1, y1, z1) * tx;
        let c0 = c00 * (1.0 - ty) + c10 * ty;
        let c1 = c01 * (1.0 - ty) + c11 * ty;
        c0 * (1.0 - tz) + c1 * tz
    }

    fn sample_radiance_uvw(&self, uvw: Vec3) -> Vec3 {
        let [nx, ny, nz] = self.voxel_dims;
        let fx = (uvw.x.clamp(0.0, 1.0) * nx as f32 - 0.5).clamp(0.0, (nx - 1) as f32);
        let fy = (uvw.y.clamp(0.0, 1.0) * ny as f32 - 0.5).clamp(0.0, (ny - 1) as f32);
        let fz = (uvw.z.clamp(0.0, 1.0) * nz as f32 - 0.5).clamp(0.0, (nz - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let z0 = fz.floor() as usize;
        let x1 = (x0 + 1).min(nx - 1);
        let y1 = (y0 + 1).min(ny - 1);
        let z1 = (z0 + 1).min(nz - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let tz = fz - z0 as f32;
        let fetch = |x: usize, y: usize, z: usize| -> [f32; 4] {
            let p = self.rad_rgba8[(z * ny + y) * nx + x];
            [
                p[0] as f32 / 255.0,
                p[1] as f32 / 255.0,
                p[2] as f32 / 255.0,
                p[3] as f32 / 255.0,
            ]
        };
        let lerp4 = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] {
            [
                a[0] + (b[0] - a[0]) * t,
                a[1] + (b[1] - a[1]) * t,
                a[2] + (b[2] - a[2]) * t,
                a[3] + (b[3] - a[3]) * t,
            ]
        };
        let c00 = lerp4(fetch(x0, y0, z0), fetch(x1, y0, z0), tx);
        let c10 = lerp4(fetch(x0, y1, z0), fetch(x1, y1, z0), tx);
        let c01 = lerp4(fetch(x0, y0, z1), fetch(x1, y0, z1), tx);
        let c11 = lerp4(fetch(x0, y1, z1), fetch(x1, y1, z1), tx);
        let c0 = lerp4(c00, c10, ty);
        let c1 = lerp4(c01, c11, ty);
        let raw = lerp4(c0, c1, tz);
        let scale = raw[3] * raw[3] * 16.0;
        Vec3::new(raw[0] * scale, raw[1] * scale, raw[2] * scale)
    }

    fn sample_probe_band(&self, uvw: Vec3, band: usize) -> Vec3 {
        let [px, py, pz] = self.probe_dims;
        let u = (0.5 + uvw.x.clamp(0.0, 1.0) * (px - 1) as f32) / px as f32;
        let v = (0.5 + uvw.y.clamp(0.0, 1.0) * (py - 1) as f32) / py as f32;
        let z_total = pz * 4;
        let w = (band as f32 * pz as f32 + 0.5 + uvw.z.clamp(0.0, 1.0) * (pz - 1) as f32)
            / z_total as f32;

        let fx = (u * px as f32 - 0.5).clamp(0.0, (px - 1) as f32);
        let fy = (v * py as f32 - 0.5).clamp(0.0, (py - 1) as f32);
        let fz = (w * z_total as f32 - 0.5).clamp(0.0, (z_total - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let z0 = fz.floor() as usize;
        let x1 = (x0 + 1).min(px - 1);
        let y1 = (y0 + 1).min(py - 1);
        let z1 = (z0 + 1).min(z_total - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let tz = fz - z0 as f32;

        let fetch = |x: usize, y: usize, z: usize| -> Vec3 {
            let p = self.probe_atlas[(z * py + y) * px + x];
            Vec3::new(p[0], p[1], p[2])
        };
        let c00 = fetch(x0, y0, z0).lerp(fetch(x1, y0, z0), tx);
        let c10 = fetch(x0, y1, z0).lerp(fetch(x1, y1, z0), tx);
        let c01 = fetch(x0, y0, z1).lerp(fetch(x1, y0, z1), tx);
        let c11 = fetch(x0, y1, z1).lerp(fetch(x1, y1, z1), tx);
        let c0 = c00.lerp(c10, ty);
        let c1 = c01.lerp(c11, ty);
        c0.lerp(c1, tz)
    }

    fn compute_ao_shader_exact(&self, world_pos: Vec3, n: Vec3) -> f32 {
        let ao_str = self.ao_strength;
        if ao_str <= 0.001 {
            return 1.0;
        }
        let occ = if ao_str > 0.68 {
            let s1 = self.min_voxel * 0.45;
            let d1 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s1));
            let g1 = ((s1 - d1) / s1).clamp(0.0, 1.0);
            let s2 = self.min_voxel * 0.95;
            let d2 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s2));
            let g2 = ((s2 - d2) / s2).clamp(0.0, 1.0);
            let s3 = self.min_voxel * 1.65;
            let d3 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s3));
            let g3 = ((s3 - d3) / s3).clamp(0.0, 1.0);
            let s4 = self.min_voxel * 2.55;
            let d4 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s4));
            let g4 = ((s4 - d4) / s4).clamp(0.0, 1.0);
            0.44 * g1 * g1 + 0.28 * g2 * g2 + 0.17 * g3 * g3 + 0.11 * g4 * g4
        } else {
            let s1 = self.min_voxel * 0.55;
            let d1 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s1));
            let g1 = ((s1 - d1) / s1).clamp(0.0, 1.0);
            if ao_str <= 0.35 {
                g1 * g1
            } else if ao_str <= 0.63 {
                let s2 = self.min_voxel * 1.45;
                let d2 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s2));
                let g2 = ((s2 - d2) / s2).clamp(0.0, 1.0);
                0.62 * g1 * g1 + 0.38 * g2 * g2
            } else {
                let s2 = self.min_voxel * 1.30;
                let d2 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s2));
                let g2 = ((s2 - d2) / s2).clamp(0.0, 1.0);
                let s3 = self.min_voxel * 2.40;
                let d3 = self.sample_sdf_uvw(self.world_to_uvw(world_pos + n * s3));
                let g3 = ((s3 - d3) / s3).clamp(0.0, 1.0);
                0.50 * g1 * g1 + 0.32 * g2 * g2 + 0.18 * g3 * g3
            }
        };
        (1.0 - occ * ao_str).clamp(0.22, 1.0)
    }

    fn sample_diffuse_shader_exact(&self, world_pos: Vec3, n: Vec3) -> (Vec3, f32) {
        let biased = world_pos + n * self.normal_bias;
        let uvw = self.world_to_uvw(biased);
        let c0 = self.sample_probe_band(uvw, 0);
        let cx = self.sample_probe_band(uvw, 1);
        let cy = self.sample_probe_band(uvw, 2);
        let cz = self.sample_probe_band(uvw, 3);
        let dc = c0 * 0.886_227;
        let lin = (cx * n.x + cy * n.y + cz * n.z) * 1.023_327;
        let irr = (dc + lin).max(dc * 0.06).max(Vec3::ZERO);
        let ao = self.compute_ao_shader_exact(world_pos, n);
        (irr * (ao * self.gi_intensity), ao)
    }

    fn sample_specular_shader_exact(&self, world_pos: Vec3, n: Vec3, v: Vec3, roughness: f32) -> Vec3 {
        let r = (-v).reflect(n).normalize_or_zero();
        let biased = world_pos + n * self.normal_bias;
        let uvw = self.world_to_uvw(biased);
        let c0 = self.sample_probe_band(uvw, 0);
        let cx = self.sample_probe_band(uvw, 1);
        let cy = self.sample_probe_band(uvw, 2);
        let cz = self.sample_probe_band(uvw, 3);
        let sh_rad = (c0 * 0.282_095 + (cx * r.x + cy * r.y + cz * r.z) * 0.488_603).max(Vec3::ZERO);

        if self.cone_steps == 0 || roughness > self.glossy_cutoff {
            return sh_rad * self.gi_intensity;
        }

        let cone_tan = (roughness * roughness * 0.65).max(0.05);
        let mut t = self.min_voxel * 0.65;
        let mut accum_rad = Vec3::ZERO;
        let mut accum_alpha = 0.0_f32;
        let max_steps = self.cone_steps.min(24);
        for _ in 0..max_steps {
            if accum_alpha > 0.96 {
                break;
            }
            let p = world_pos + n * (self.min_voxel * 0.45) + r * t;
            let p_uvw = self.world_to_uvw(p);
            if p_uvw.min_element() < 0.0 || p_uvw.max_element() > 1.0 {
                break;
            }
            let dist = self.sample_sdf_uvw(p_uvw);
            let cone_r = (t * cone_tan).max(self.min_voxel * 0.28);
            if dist < cone_r {
                let cov = ((cone_r - dist) / (cone_r * 1.45).max(0.001)).clamp(0.0, 1.0);
                let sample_p = p - r * dist.clamp(-cone_r, cone_r);
                let rad = self.sample_radiance_uvw(self.world_to_uvw(sample_p));
                let contrib = (1.0 - accum_alpha) * cov;
                accum_rad += rad * contrib;
                accum_alpha += contrib;
            }
            t += dist.max((cone_r * 0.42).max(self.min_voxel * 0.25));
        }
        if accum_alpha < 0.99 {
            let sky_base = evaluate_sky_gradient(
                r,
                self.sun_dir,
                self.sun_color,
                self.sky_zenith,
                self.sky_horizon,
            );
            let ground_atten = if r.y < 0.0 {
                (1.0 + r.y * 0.72).clamp(0.18, 1.0)
            } else {
                1.0
            };
            accum_rad += sky_base * (ground_atten * (1.0 - accum_alpha));
        }
        let fade = ((self.glossy_cutoff - roughness) / 0.14).clamp(0.0, 1.0);
        sh_rad.lerp(accum_rad, fade) * self.gi_intensity
    }
}

fn raymarch(objects: &[SdfObject], ro: Vec3, rd: Vec3) -> Option<(f32, usize)> {
    let mut t = 0.01_f32;
    let max_t = 32.0_f32;
    for _ in 0..140 {
        let p = ro + rd * t;
        let (d, idx) = evaluate_scene_sdf(objects, p);
        if d < 0.0009 {
            return idx.map(|i| (t, i));
        }
        t += d;
        if t > max_t {
            break;
        }
    }
    None
}

fn soft_shadow(objects: &[SdfObject], origin: Vec3, dir: Vec3, max_t: f32, softness: f32) -> f32 {
    let mut t = 0.018_f32;
    let mut res = 1.0_f32;
    let mut ph = 1e10_f32;
    for _ in 0..96 {
        let h = evaluate_scene_sdf(objects, origin + dir * t).0;
        if h < 0.0006 {
            return 0.0;
        }
        let y = (h * h) / (2.0 * ph);
        let d = (h * h - y * y).max(0.0).sqrt();
        res = res.min(d / (softness * (t - y).max(1e-4)));
        ph = h;
        t += h.clamp(0.008, 0.18);
        if t >= max_t {
            break;
        }
    }
    res.clamp(0.0, 1.0)
}

fn ggx_distribution(ndoth: f32, roughness: f32) -> f32 {
    let a = roughness * roughness;
    let a2 = a * a;
    let denom = ndoth * ndoth * (a2 - 1.0) + 1.0;
    a2 / (PI * denom * denom).max(1e-6)
}

fn smith_geometry(ndotv: f32, ndotl: f32, roughness: f32) -> f32 {
    let r = roughness + 1.0;
    let k = (r * r) / 8.0;
    let gv = ndotv / (ndotv * (1.0 - k) + k).max(1e-5);
    let gl = ndotl / (ndotl * (1.0 - k) + k).max(1e-5);
    gv * gl
}

fn fresnel_schlick(cos_theta: f32, f0: Vec3) -> Vec3 {
    let factor = (1.0 - cos_theta).clamp(0.0, 1.0).powf(5.0);
    f0 + (Vec3::ONE - f0) * factor
}

fn fresnel_schlick_roughness(cos_theta: f32, f0: Vec3, roughness: f32) -> Vec3 {
    let max_f = Vec3::splat(1.0 - roughness).max(f0);
    let factor = (1.0 - cos_theta).clamp(0.0, 1.0).powf(5.0);
    f0 + (max_f - f0) * factor
}

fn eval_direct_brdf(
    n: Vec3,
    v: Vec3,
    l: Vec3,
    ndotv: f32,
    mat: SdfMaterial,
    f0: Vec3,
    radiance: Vec3,
) -> Vec3 {
    let ndotl = n.dot(l).max(0.0);
    if ndotl <= 0.0005 {
        return Vec3::ZERO;
    }
    let h = (v + l).normalize_or_zero();
    let ndoth = n.dot(h).max(0.0);
    let hdotv = h.dot(v).max(0.0);
    let d = ggx_distribution(ndoth, mat.roughness);
    let g = smith_geometry(ndotv, ndotl, mat.roughness);
    let f = fresnel_schlick(hdotv, f0);
    let spec = (d * g * f) / (4.0 * ndotv * ndotl).max(1e-4);
    let kd = (Vec3::ONE - f) * (1.0 - mat.metallic);
    let diff = kd * mat.albedo / PI;
    (diff + spec) * radiance * ndotl
}

fn procedural_material(obj_idx: usize, base: SdfMaterial, p: Vec3) -> SdfMaterial {
    let mut m = base;
    if obj_idx == 0 {
        let tx = (p.x * 1.15).fract().abs();
        let tz = (p.z * 1.15).fract().abs();
        let seam = if tx < 0.016 || tz < 0.016 { 0.90 } else { 1.0 };
        let tile_id = ((p.x * 1.15).floor() as i32 * 73 ^ (p.z * 1.15).floor() as i32 * 137) & 15;
        let variation = 0.97 + (tile_id as f32 / 15.0) * 0.05;
        m.albedo = base.albedo * seam * variation;
        m.roughness = (base.roughness + if seam < 1.0 { 0.22 } else { 0.0 }).clamp(0.08, 0.98);
    }
    m
}

struct PrimaryHit {
    hit: Option<(f32, usize, Vec3, Vec3)>,
    rd: Vec3,
    direct: Vec3,
    mat: SdfMaterial,
    f0: Vec3,
    ndotv: f32,
}

fn trace_primary_gbuffer(
    objects: &[SdfObject],
    lights: &[SdfLight],
    sun_dir: Vec3,
    sun_color: Vec3,
    sky_zenith: Vec3,
    sky_horizon: Vec3,
    width: usize,
    height: usize,
) -> Vec<PrimaryHit> {
    let cam_pos = Vec3::new(0.16, 2.12, 4.55);
    let cam_target = Vec3::new(-0.04, 1.48, -1.05);
    let forward = (cam_target - cam_pos).normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward).normalize();
    let aspect = width as f32 / height as f32;
    let fov_scale = (47.0_f32.to_radians() * 0.5).tan();

    let num_threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let rows_per_chunk = height.div_ceil(num_threads);
    let default_hit = PrimaryHit {
        hit: None,
        rd: Vec3::Z,
        direct: Vec3::ZERO,
        mat: SdfMaterial::diffuse(Vec3::ONE, 0.5),
        f0: Vec3::splat(0.04),
        ndotv: 1.0,
    };
    let mut gbuf: Vec<PrimaryHit> = (0..width * height)
        .map(|_| PrimaryHit {
            hit: default_hit.hit,
            rd: default_hit.rd,
            direct: default_hit.direct,
            mat: default_hit.mat,
            f0: default_hit.f0,
            ndotv: default_hit.ndotv,
        })
        .collect();

    thread::scope(|scope| {
        let mut remaining = gbuf.as_mut_slice();
        for chunk_idx in 0..num_threads {
            let start_y = chunk_idx * rows_per_chunk;
            if start_y >= height {
                break;
            }
            let chunk_rows = rows_per_chunk.min(height - start_y);
            let (slice, rest) = remaining.split_at_mut(chunk_rows * width);
            remaining = rest;
            scope.spawn(move || {
                for local_y in 0..chunk_rows {
                    let y = start_y + local_y;
                    let row_offset = local_y * width;
                    for x in 0..width {
                        let u = ((x as f32 + 0.5) / width as f32) * 2.0 - 1.0;
                        let v = 1.0 - ((y as f32 + 0.5) / height as f32) * 2.0;
                        let rd = (forward
                            + right * (u * aspect * fov_scale)
                            + up * (v * fov_scale))
                            .normalize();
                        if let Some((t, obj_idx)) = raymarch(objects, cam_pos, rd) {
                            let p = cam_pos + rd * t;
                            let n = evaluate_scene_normal(objects, p, 0.0012);
                            let view = (-rd).normalize_or_zero();
                            let mat = procedural_material(obj_idx, objects[obj_idx].material, p);
                            let ndotv = n.dot(view).max(0.001);
                            let f0 = Vec3::splat(0.04).lerp(mat.albedo, mat.metallic);
                            let mut direct = mat.emissive;
                            if n.dot(sun_dir) > 0.0005 {
                                let sh = soft_shadow(objects, p + n * 0.008, sun_dir, 18.0, 0.026);
                                if sh > 0.0005 {
                                    direct += eval_direct_brdf(
                                        n,
                                        view,
                                        sun_dir,
                                        ndotv,
                                        mat,
                                        f0,
                                        sun_color * sh,
                                    );
                                }
                            }
                            for light in lights {
                                let to_l = light.position - p;
                                let d2 = to_l.length_squared();
                                let dist = d2.sqrt();
                                if dist > 0.14 && dist < light.range {
                                    let ld = to_l / dist;
                                    if n.dot(ld) > 0.001 {
                                        let vis = soft_shadow(
                                            objects,
                                            p + n * 0.012,
                                            ld,
                                            (dist - 0.14).max(0.02),
                                            0.12,
                                        );
                                        if vis > 0.001 {
                                            let ratio = (dist / light.range).clamp(0.0, 1.0);
                                            let r2 = ratio * ratio;
                                            let win = (1.0 - r2 * r2).max(0.0);
                                            let atten = (win * win) / (d2 + 0.15);
                                            direct += eval_direct_brdf(
                                                n,
                                                view,
                                                ld,
                                                ndotv,
                                                mat,
                                                f0,
                                                light.color * (atten * vis),
                                            );
                                        }
                                    }
                                }
                            }
                            slice[row_offset + x] = PrimaryHit {
                                hit: Some((t, obj_idx, p, n)),
                                rd,
                                direct,
                                mat,
                                f0,
                                ndotv,
                            };
                        } else {
                            let sky_col = evaluate_sky_gradient(
                                rd,
                                sun_dir,
                                sun_color,
                                sky_zenith,
                                sky_horizon,
                            );
                            slice[row_offset + x] = PrimaryHit {
                                hit: None,
                                rd,
                                direct: sky_col,
                                mat: SdfMaterial::diffuse(Vec3::ONE, 0.5),
                                f0: Vec3::splat(0.04),
                                ndotv: 1.0,
                            };
                        }
                    }
                }
            });
        }
    });
    gbuf
}

fn shade_from_gbuffer(gbuf: &[PrimaryHit], gpu_gi: Option<&GpuQuantizedSdfgi>) -> Vec<Vec3> {
    let mut hdr = vec![Vec3::ZERO; gbuf.len()];
    let num_threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let chunk_size = gbuf.len().div_ceil(num_threads);

    thread::scope(|scope| {
        for (chunk_idx, out_chunk) in hdr.chunks_mut(chunk_size).enumerate() {
            let start = chunk_idx * chunk_size;
            let in_chunk = &gbuf[start..start + out_chunk.len()];
            scope.spawn(move || {
                for (i, h) in in_chunk.iter().enumerate() {
                    let Some((_, _, p, n)) = h.hit else {
                        out_chunk[i] = h.direct;
                        continue;
                    };
                    let mut color = h.direct;
                    let view = (-h.rd).normalize_or_zero();
                    if let Some(gi) = gpu_gi {
                        let f_env = fresnel_schlick_roughness(h.ndotv, h.f0, h.mat.roughness);
                        let kd_env = (Vec3::ONE - f_env) * (1.0 - h.mat.metallic);
                        let (diffuse_gi, _ao) = gi.sample_diffuse_shader_exact(p, n);
                        let specular_gi =
                            gi.sample_specular_shader_exact(p, n, view, h.mat.roughness);
                        let spec_energy = (1.0 - h.mat.roughness * 0.42).clamp(0.22, 1.0);
                        color += kd_env * h.mat.albedo * (diffuse_gi / PI);
                        color += f_env * specular_gi * spec_energy;
                    } else {
                        let flat_amb = Vec3::new(0.07, 0.08, 0.10);
                        color += h.mat.albedo * (1.0 - h.mat.metallic) * flat_amb;
                    }
                    out_chunk[i] = color;
                }
            });
        }
    });
    hdr
}

fn downsample_2x2(src: &[Vec3], dst_w: usize, dst_h: usize) -> Vec<Vec3> {
    let src_w = dst_w * 2;
    let mut dst = vec![Vec3::ZERO; dst_w * dst_h];
    for y in 0..dst_h {
        let sy = y * 2;
        for x in 0..dst_w {
            let sx = x * 2;
            let c00 = src[sy * src_w + sx];
            let c10 = src[sy * src_w + sx + 1];
            let c01 = src[(sy + 1) * src_w + sx];
            let c11 = src[(sy + 1) * src_w + sx + 1];
            dst[y * dst_w + x] = (c00 + c10 + c01 + c11) * 0.25;
        }
    }
    dst
}

fn gaussian_blur_separable(src: &[Vec3], width: usize, height: usize, radius: usize, sigma: f32) -> Vec<Vec3> {
    let mut weights = Vec::with_capacity(radius + 1);
    let inv_two_sigma2 = 1.0 / (2.0 * sigma * sigma);
    let mut sum = 0.0_f32;
    for i in 0..=radius {
        let w = (-(i as f32 * i as f32) * inv_two_sigma2).exp();
        weights.push(w);
        sum += if i == 0 { w } else { 2.0 * w };
    }
    for w in &mut weights {
        *w /= sum;
    }

    let mut temp = vec![Vec3::ZERO; width * height];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut acc = src[row + x] * weights[0];
            for r in 1..=radius {
                let lx = x.saturating_sub(r);
                let rx = (x + r).min(width - 1);
                acc += (src[row + lx] + src[row + rx]) * weights[r];
            }
            temp[row + x] = acc;
        }
    }

    let mut out = vec![Vec3::ZERO; width * height];
    for y in 0..height {
        for x in 0..width {
            let mut acc = temp[y * width + x] * weights[0];
            for r in 1..=radius {
                let uy = y.saturating_sub(r);
                let dy = (y + r).min(height - 1);
                acc += (temp[uy * width + x] + temp[dy * width + x]) * weights[r];
            }
            out[y * width + x] = acc;
        }
    }
    out
}

fn sample_bilinear(buf: &[Vec3], w: usize, h: usize, u: f32, v: f32) -> Vec3 {
    let fx = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let fy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor() as usize;
    let y0 = fy.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let c00 = buf[y0 * w + x0];
    let c10 = buf[y0 * w + x1];
    let c01 = buf[y1 * w + x0];
    let c11 = buf[y1 * w + x1];
    let c0 = c00.lerp(c10, tx);
    let c1 = c01.lerp(c11, tx);
    c0.lerp(c1, ty)
}

fn apply_subtle_hdr_bloom(hdr: &[Vec3], width: usize, height: usize) -> Vec<Vec3> {
    let threshold = 1.15_f32;
    let knee = 0.55_f32;
    let bright: Vec<Vec3> = hdr
        .iter()
        .map(|&c| {
            let luma = c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722;
            let soft = (luma - threshold + knee).clamp(0.0, 2.0 * knee);
            let soft_contrib = (soft * soft) / (4.0 * knee + 1e-5);
            let contrib = (luma - threshold).max(soft_contrib);
            let scale = if luma > 1e-4 {
                (contrib / luma).min(1.0)
            } else {
                0.0
            };
            (c * scale).min(Vec3::splat(12.0))
        })
        .collect();

    let w2 = width / 2;
    let h2 = height / 2;
    let half_bright = downsample_2x2(&bright, w2, h2);
    let tight = gaussian_blur_separable(&half_bright, w2, h2, 6, 3.0);

    let w4 = w2 / 2;
    let h4 = h2 / 2;
    let quarter_bright = downsample_2x2(&tight, w4, h4);
    let wide = gaussian_blur_separable(&quarter_bright, w4, h4, 8, 4.0);

    let mut out = vec![Vec3::ZERO; width * height];
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let b_tight = sample_bilinear(&tight, w2, h2, u, v);
            let b_wide = sample_bilinear(&wide, w4, h4, u, v);
            out[y * width + x] = hdr[y * width + x] + b_tight * 0.065 + b_wide * 0.045;
        }
    }
    out
}

fn aces_filmic(x: Vec3) -> Vec3 {
    let a = 2.51_f32;
    let b = 0.03_f32;
    let c = 2.43_f32;
    let d = 0.59_f32;
    let e = 0.14_f32;
    ((x * (x * a + Vec3::splat(b))) / (x * (x * c + Vec3::splat(d)) + Vec3::splat(e)))
        .clamp(Vec3::ZERO, Vec3::ONE)
}

fn tonemap_to_rgba(hdr: &[Vec3], width: usize, height: usize) -> RgbaImage {
    let mut img = RgbaImage::new(width as u32, height as u32);
    let exposure = 0.94_f32;
    for y in 0..height {
        let vy = (y as f32 / height as f32) * 2.0 - 1.0;
        for x in 0..width {
            let vx = (x as f32 / width as f32) * 2.0 - 1.0;
            let vignette = 1.0 - (vx * vx * 0.05 + vy * vy * 0.07);
            let mapped = aces_filmic(hdr[y * width + x] * (exposure * vignette));
            let srgb = Vec3::new(
                mapped.x.powf(1.0 / 2.2),
                mapped.y.powf(1.0 / 2.2),
                mapped.z.powf(1.0 / 2.2),
            );
            img.put_pixel(
                x as u32,
                y as u32,
                Rgba([
                    (srgb.x.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (srgb.y.clamp(0.0, 1.0) * 255.0).round() as u8,
                    (srgb.z.clamp(0.0, 1.0) * 255.0).round() as u8,
                    255,
                ]),
            );
        }
    }
    img
}

fn glyph_5x7(ch: char) -> [u8; 7] {
    match ch.to_ascii_uppercase() {
        'A' => [0x0E, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'B' => [0x1E, 0x11, 0x11, 0x1E, 0x11, 0x11, 0x1E],
        'C' => [0x0E, 0x11, 0x10, 0x10, 0x10, 0x11, 0x0E],
        'D' => [0x1C, 0x12, 0x11, 0x11, 0x11, 0x12, 0x1C],
        'E' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x1F],
        'F' => [0x1F, 0x10, 0x10, 0x1E, 0x10, 0x10, 0x10],
        'G' => [0x0E, 0x11, 0x10, 0x17, 0x11, 0x11, 0x0F],
        'H' => [0x11, 0x11, 0x11, 0x1F, 0x11, 0x11, 0x11],
        'I' => [0x0E, 0x04, 0x04, 0x04, 0x04, 0x04, 0x0E],
        'J' => [0x07, 0x02, 0x02, 0x02, 0x12, 0x12, 0x0C],
        'K' => [0x11, 0x12, 0x14, 0x18, 0x14, 0x12, 0x11],
        'L' => [0x10, 0x10, 0x10, 0x10, 0x10, 0x10, 0x1F],
        'M' => [0x11, 0x1B, 0x15, 0x15, 0x11, 0x11, 0x11],
        'N' => [0x11, 0x19, 0x15, 0x13, 0x11, 0x11, 0x11],
        'O' => [0x0E, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'P' => [0x1E, 0x11, 0x11, 0x1E, 0x10, 0x10, 0x10],
        'Q' => [0x0E, 0x11, 0x11, 0x11, 0x15, 0x12, 0x0D],
        'R' => [0x1E, 0x11, 0x11, 0x1E, 0x14, 0x12, 0x11],
        'S' => [0x0F, 0x10, 0x10, 0x0E, 0x01, 0x01, 0x1E],
        'T' => [0x1F, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        'U' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x0E],
        'V' => [0x11, 0x11, 0x11, 0x11, 0x11, 0x0A, 0x04],
        'W' => [0x11, 0x11, 0x11, 0x15, 0x15, 0x1B, 0x11],
        'X' => [0x11, 0x11, 0x0A, 0x04, 0x0A, 0x11, 0x11],
        'Y' => [0x11, 0x11, 0x0A, 0x04, 0x04, 0x04, 0x04],
        'Z' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x10, 0x1F],
        '0' => [0x0E, 0x11, 0x13, 0x15, 0x19, 0x11, 0x0E],
        '1' => [0x04, 0x0C, 0x04, 0x04, 0x04, 0x04, 0x0E],
        '2' => [0x0E, 0x11, 0x01, 0x02, 0x04, 0x08, 0x1F],
        '3' => [0x1E, 0x01, 0x01, 0x0E, 0x01, 0x01, 0x1E],
        '4' => [0x02, 0x06, 0x0A, 0x12, 0x1F, 0x02, 0x02],
        '5' => [0x1F, 0x10, 0x1E, 0x01, 0x01, 0x11, 0x0E],
        '6' => [0x06, 0x08, 0x10, 0x1E, 0x11, 0x11, 0x0E],
        '7' => [0x1F, 0x01, 0x02, 0x04, 0x08, 0x08, 0x08],
        '8' => [0x0E, 0x11, 0x11, 0x0E, 0x11, 0x11, 0x0E],
        '9' => [0x0E, 0x11, 0x11, 0x0F, 0x01, 0x02, 0x0C],
        ':' => [0x00, 0x04, 0x04, 0x00, 0x04, 0x04, 0x00],
        '.' => [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C],
        '/' => [0x01, 0x01, 0x02, 0x04, 0x08, 0x10, 0x10],
        '-' => [0x00, 0x00, 0x00, 0x1F, 0x00, 0x00, 0x00],
        '(' => [0x02, 0x04, 0x08, 0x08, 0x08, 0x04, 0x02],
        ')' => [0x08, 0x04, 0x02, 0x02, 0x02, 0x04, 0x08],
        '|' => [0x04, 0x04, 0x04, 0x04, 0x04, 0x04, 0x04],
        ',' => [0x00, 0x00, 0x00, 0x00, 0x04, 0x04, 0x08],
        _ => [0x00; 7],
    }
}

fn fill_rect_alpha(img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, color: [u8; 4]) {
    let a = color[3] as f32 / 255.0;
    let inv = 1.0 - a;
    let max_x = (x0 + w).min(img.width());
    let max_y = (y0 + h).min(img.height());
    for y in y0..max_y {
        for x in x0..max_x {
            let dst = img.get_pixel(x, y).0;
            let r = (color[0] as f32 * a + dst[0] as f32 * inv).round() as u8;
            let g = (color[1] as f32 * a + dst[1] as f32 * inv).round() as u8;
            let b = (color[2] as f32 * a + dst[2] as f32 * inv).round() as u8;
            img.put_pixel(x, y, Rgba([r, g, b, 255]));
        }
    }
}

fn draw_text(img: &mut RgbaImage, x: u32, y: u32, text: &str, scale: u32, color: [u8; 3]) {
    let mut cx = x;
    let w = img.width();
    let h = img.height();
    for ch in text.chars() {
        let rows = glyph_5x7(ch);
        for (ry, &bits) in rows.iter().enumerate() {
            for rx in 0..5u32 {
                if (bits & (1 << (4 - rx))) != 0 {
                    for sy in 0..scale {
                        for sx in 0..scale {
                            let px = cx + rx * scale + sx;
                            let py = y + ry as u32 * scale + sy;
                            if px < w && py < h {
                                img.put_pixel(px, py, Rgba([color[0], color[1], color[2], 255]));
                            }
                        }
                    }
                }
            }
        }
        cx += 6 * scale;
    }
}

fn main() {
    let (all_objects, room_meshes, lights) = build_gallery_scene();
    let prop_objects = &all_objects[room_meshes.len()..];
    let bounds_min = Vec3::new(-4.4, -0.5, -4.6);
    let bounds_max = Vec3::new(4.4, 5.2, 5.0);
    let sun_dir = Vec3::new(0.62, 0.72, 0.30).normalize();
    let sun_color = Vec3::new(9.5, 7.6, 5.2);
    let sky_zenith = Vec3::new(0.22, 0.44, 0.88);
    let sky_horizon = Vec3::new(0.95, 0.82, 0.66);

    let out_dir = PathBuf::from(
        "/working_dir/c_faf722887b3feb68/artifacts/file_generation/ttl=63d/output",
    );
    fs::create_dir_all(&out_dir).expect("failed to create output directory");

    let gbuf_panel = trace_primary_gbuffer(
        &all_objects,
        &lights,
        sun_dir,
        sun_color,
        sky_zenith,
        sky_horizon,
        PANEL_W,
        PANEL_H,
    );

    let preset_names = [
        "0: SUPER LIGHT",
        "1: LIGHT",
        "2: LOW (DEFAULT)",
        "3: MEDIUM",
        "4: HIGH",
        "5: ULTRA",
        "6: HIGH DEFINITION",
        "7: DEVICE EATER",
    ];
    let preset_taps = [
        "5 TAPS/PX (1-TAP AO)",
        "6 TAPS/PX (2-TAP AO)",
        "6 TAPS/PX (2-TAP AO)",
        "6/14 TAPS/PX (4-STEP GLOSS)",
        "6/18 TAPS/PX (6-STEP GLOSS)",
        "6/26 TAPS/PX (10-STEP GLOSS)",
        "8/40 TAPS/PX (16-STEP GLOSS, 4-TAP AO)",
        "8/56 TAPS/PX (24-STEP GLOSS, 4-TAP AO)",
    ];

    let mut grid_img = RgbaImage::new((PANEL_W * GRID_COLS) as u32, (PANEL_H * GRID_ROWS) as u32);
    let mut device_eater_gpu: Option<GpuQuantizedSdfgi> = None;

    println!("BBE Real Live GPU-Quantized Triangle-Mesh GI 8-Preset Benchmark");
    for preset in 0..8u32 {
        let mut params = LiveSdfgiParams::from_preset(preset);
        params.enabled = true;
        params.intensity = 1.0;
        let v_dims = params.effective_voxel_dims();
        let p_dims = params.effective_probe_dims();
        let rays = params.effective_rays_per_probe();
        let bake_steps = params.effective_bake_cone_steps();

        let t0 = Instant::now();
        let vol = SdfgiVolume::build_with_meshes_and_lights(
            bounds_min,
            bounds_max,
            v_dims,
            p_dims,
            prop_objects,
            &room_meshes,
            &lights,
            sun_dir,
            sun_color,
            sky_zenith,
            sky_horizon,
            params.bounces,
            rays,
            bake_steps,
        );
        let bake_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let dual_vram_kb =
            (vol.voxels.gpu_memory_bytes() + vol.probes.gpu_memory_bytes() * 2) as f64 / 1024.0;
        let vram_label = format_vram(dual_vram_kb);
        let gpu_gi = GpuQuantizedSdfgi::from_volume(&vol, &params);
        let hdr = shade_from_gbuffer(&gbuf_panel, Some(&gpu_gi));
        let mut panel = tonemap_to_rgba(&hdr, PANEL_W, PANEL_H);

        fill_rect_alpha(&mut panel, 0, 0, PANEL_W as u32, 68, [10, 14, 20, 205]);
        draw_text(&mut panel, 12, 10, preset_names[preset as usize], 2, [255, 224, 130]);
        let line1 = format!(
            "VOX {}X{}X{} | PRB {}X{}X{} | {}B {}R {}S",
            v_dims[0], v_dims[1], v_dims[2], p_dims[0], p_dims[1], p_dims[2], params.bounces, rays,
            bake_steps
        );
        let line2 = format!(
            "VRAM {} | {} | BAKE {:.1} MS",
            vram_label, preset_taps[preset as usize], bake_ms
        );
        draw_text(&mut panel, 12, 32, &line1, 1, [225, 232, 240]);
        draw_text(&mut panel, 12, 48, &line2, 1, [145, 225, 195]);

        let gx = (preset as usize % GRID_COLS) * PANEL_W;
        let gy = (preset as usize / GRID_COLS) * PANEL_H;
        for y in 0..PANEL_H {
            for x in 0..PANEL_W {
                let p = *panel.get_pixel(x as u32, y as u32);
                grid_img.put_pixel((gx + x) as u32, (gy + y) as u32, p);
            }
        }

        println!(
            "  {} | Vox {}x{}x{} | Prb {}x{}x{} | {}B {}R {}S | VRAM {} | {} | Bake {:.1} ms",
            preset_names[preset as usize],
            v_dims[0],
            v_dims[1],
            v_dims[2],
            p_dims[0],
            p_dims[1],
            p_dims[2],
            params.bounces,
            rays,
            bake_steps,
            vram_label,
            preset_taps[preset as usize],
            bake_ms
        );

        if preset == 7 {
            device_eater_gpu = Some(gpu_gi);
        }
    }

    for col in 1..GRID_COLS {
        let bx = (col * PANEL_W) as u32;
        fill_rect_alpha(
            &mut grid_img,
            bx.saturating_sub(1),
            0,
            2,
            (PANEL_H * GRID_ROWS) as u32,
            [255, 255, 255, 180],
        );
    }
    fill_rect_alpha(
        &mut grid_img,
        0,
        PANEL_H as u32 - 1,
        (PANEL_W * GRID_COLS) as u32,
        2,
        [255, 255, 255, 180],
    );

    let grid_path = out_dir.join("01_gi_8_presets_comparison.png");
    grid_img.save(&grid_path).expect("failed to save 8-preset grid");

    let gbuf_hi = trace_primary_gbuffer(
        &all_objects,
        &lights,
        sun_dir,
        sun_color,
        sky_zenith,
        sky_horizon,
        SPLIT_W * 2,
        SPLIT_H * 2,
    );
    let hdr_off_hi = shade_from_gbuffer(&gbuf_hi, None);
    let hdr_de_hi = shade_from_gbuffer(&gbuf_hi, device_eater_gpu.as_ref());
    let hdr_off_ssaa = downsample_2x2(&hdr_off_hi, SPLIT_W, SPLIT_H);
    let hdr_de_ssaa = downsample_2x2(&hdr_de_hi, SPLIT_W, SPLIT_H);
    let hdr_off_bloom = apply_subtle_hdr_bloom(&hdr_off_ssaa, SPLIT_W, SPLIT_H);
    let hdr_de_bloom = apply_subtle_hdr_bloom(&hdr_de_ssaa, SPLIT_W, SPLIT_H);

    let mut split_hdr = vec![Vec3::ZERO; SPLIT_W * SPLIT_H];
    let mid = SPLIT_W / 2;
    for y in 0..SPLIT_H {
        for x in 0..SPLIT_W {
            let idx = y * SPLIT_W + x;
            split_hdr[idx] = if x < mid {
                hdr_off_bloom[idx]
            } else {
                hdr_de_bloom[idx]
            };
        }
    }
    let mut split_img = tonemap_to_rgba(&split_hdr, SPLIT_W, SPLIT_H);
    fill_rect_alpha(&mut split_img, mid as u32 - 1, 0, 2, SPLIT_H as u32, [255, 255, 255, 235]);
    fill_rect_alpha(&mut split_img, 16, 16, 268, 44, [10, 14, 20, 200]);
    draw_text(&mut split_img, 28, 30, "GI OFF (DIRECT ONLY)", 2, [235, 235, 240]);
    fill_rect_alpha(&mut split_img, mid as u32 + 16, 16, 484, 44, [10, 14, 20, 200]);
    draw_text(
        &mut split_img,
        mid as u32 + 28,
        30,
        "7: DEVICE EATER GI (96X72X96, 24-STEP)",
        2,
        [255, 224, 130],
    );

    let split_path = out_dir.join("02_gi_off_vs_device_eater_split.png");
    split_img.save(&split_path).expect("failed to save split comparison");

    let full_img = tonemap_to_rgba(&hdr_de_bloom, SPLIT_W, SPLIT_H);
    let full_path = out_dir.join("03_gi_device_eater_full.png");
    full_img.save(&full_path).expect("failed to save full device eater render");

    println!(
        "Saved {}, {}, and {}",
        grid_path.display(),
        split_path.display(),
        full_path.display()
    );
}
