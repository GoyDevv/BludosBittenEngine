use bbe_core::Vec3;
use bbe_renderer::sdfgi::{
    SdfMaterial, SdfObject, SdfPrimitiveKind, SdfgiVolume, evaluate_scene_normal,
    evaluate_scene_sdf, evaluate_sky_gradient,
};
use image::{Rgba, RgbaImage};
use std::f32::consts::PI;
use std::fs;
use std::path::PathBuf;
use std::thread;
use std::time::Instant;

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;

fn build_gallery_scene() -> Vec<SdfObject> {
    let travertine = SdfMaterial::diffuse(Vec3::new(0.80, 0.75, 0.67), 0.46);
    let plaster = SdfMaterial::diffuse(Vec3::new(0.88, 0.85, 0.80), 0.86);
    let terracotta = SdfMaterial::diffuse(Vec3::new(0.84, 0.24, 0.13), 0.80);
    let aegean_teal = SdfMaterial::diffuse(Vec3::new(0.09, 0.47, 0.56), 0.78);
    let beam_stone = SdfMaterial::diffuse(Vec3::new(0.76, 0.71, 0.63), 0.72);
    let plinth_stone = SdfMaterial::diffuse(Vec3::new(0.84, 0.80, 0.74), 0.52);
    let alabaster = SdfMaterial::diffuse(Vec3::new(0.94, 0.92, 0.89), 0.72);
    let brushed_gold = SdfMaterial::metallic(Vec3::new(0.98, 0.78, 0.36), 0.14, 0.96);
    let sage_monolith = SdfMaterial::metallic(Vec3::new(0.46, 0.64, 0.55), 0.38, 0.04);
    let warm_amber_bar = SdfMaterial::emissive(Vec3::new(11.0, 5.8, 2.0));
    let bronze_trim = SdfMaterial::metallic(Vec3::new(0.20, 0.17, 0.14), 0.42, 0.75);
    let vessel_clay = SdfMaterial::metallic(Vec3::new(0.74, 0.35, 0.23), 0.36, 0.04);

    vec![
        SdfObject {
            center: Vec3::new(0.0, -0.30, 0.0),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(4.6, 0.30, 5.2),
            },
            material: travertine,
        },
        SdfObject {
            center: Vec3::new(0.0, 2.40, -4.30),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(4.6, 2.70, 0.30),
            },
            material: plaster,
        },
        SdfObject {
            center: Vec3::new(-4.10, 2.40, 0.0),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.30, 2.70, 5.2),
            },
            material: terracotta,
        },
        SdfObject {
            center: Vec3::new(4.10, 2.40, -3.50),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.30, 2.70, 1.50),
            },
            material: aegean_teal,
        },
        SdfObject {
            center: Vec3::new(4.10, 2.40, 3.20),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.30, 2.70, 1.80),
            },
            material: aegean_teal,
        },
        SdfObject {
            center: Vec3::new(4.10, 0.325, -0.30),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.30, 0.325, 1.70),
            },
            material: aegean_teal,
        },
        SdfObject {
            center: Vec3::new(4.10, 4.48, -0.30),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.30, 0.33, 1.70),
            },
            material: aegean_teal,
        },
        SdfObject {
            center: Vec3::new(0.0, 4.95, -3.15),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(4.6, 0.25, 1.65),
            },
            material: plaster,
        },
        SdfObject {
            center: Vec3::new(0.0, 4.95, 2.85),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(4.6, 0.25, 2.35),
            },
            material: plaster,
        },
        SdfObject {
            center: Vec3::new(-3.35, 4.95, -0.50),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(1.25, 0.25, 1.00),
            },
            material: plaster,
        },
        SdfObject {
            center: Vec3::new(3.35, 4.95, -0.50),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(1.25, 0.25, 1.00),
            },
            material: plaster,
        },
        SdfObject {
            center: Vec3::new(-0.70, 4.72, -0.50),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.09, 0.14, 1.05),
            },
            material: beam_stone,
        },
        SdfObject {
            center: Vec3::new(0.70, 4.72, -0.50),
            kind: SdfPrimitiveKind::Box {
                half_extents: Vec3::new(0.09, 0.14, 1.05),
            },
            material: beam_stone,
        },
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
    ]
}

fn raymarch(objects: &[SdfObject], ro: Vec3, rd: Vec3) -> Option<(f32, usize)> {
    let mut t = 0.01_f32;
    let max_t = 32.0_f32;
    for _ in 0..160 {
        let p = ro + rd * t;
        let (d, idx) = evaluate_scene_sdf(objects, p);
        if d < 0.0008 {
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
    for _ in 0..120 {
        let h = evaluate_scene_sdf(objects, origin + dir * t).0;
        if h < 0.0005 {
            return 0.0;
        }
        let y = (h * h) / (2.0 * ph);
        let d = (h * h - y * y).max(0.0).sqrt();
        res = res.min(d / (softness * (t - y).max(1e-4)));
        ph = h;
        t += h.clamp(0.006, 0.16);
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

fn shade_pixel(
    objects: &[SdfObject],
    sdfgi: &SdfgiVolume,
    ro: Vec3,
    rd: Vec3,
    enable_sdfgi: bool,
) -> Vec3 {
    let sky = |d: Vec3| {
        evaluate_sky_gradient(
            d,
            sdfgi.sun_dir,
            sdfgi.sun_color,
            sdfgi.sky_zenith,
            sdfgi.sky_horizon,
        )
    };

    let Some((t, obj_idx)) = raymarch(objects, ro, rd) else {
        return sky(rd);
    };

    let p = ro + rd * t;
    let n = evaluate_scene_normal(objects, p, 0.0012);
    let v = (-rd).normalize_or_zero();
    let mat = procedural_material(obj_idx, objects[obj_idx].material, p);

    let ndotv = n.dot(v).max(0.001);
    let l = sdfgi.sun_dir;
    let ndotl = n.dot(l).max(0.0);
    let f0 = Vec3::splat(0.04).lerp(mat.albedo, mat.metallic);

    let mut color = mat.emissive;

    if ndotl > 0.0005 {
        let shadow = soft_shadow(objects, p + n * 0.008, l, 18.0, 0.026);
        if shadow > 0.0005 {
            color += eval_direct_brdf(n, v, l, ndotv, mat, f0, sdfgi.sun_color * shadow);
        }
    }

    let bar_xs = [-1.45_f32, -0.48, 0.48, 1.45];
    let bar_rad = Vec3::new(1.55, 0.82, 0.28);
    for &bx in &bar_xs {
        let lp = Vec3::new(bx, 3.16, -3.86);
        let to_l = lp - p;
        let dist2 = to_l.length_squared();
        let dist = dist2.sqrt();
        if dist > 0.14 && dist < 9.0 {
            let ld = to_l / dist;
            if n.dot(ld) > 0.001 {
                let vis = soft_shadow(objects, p + n * 0.012, ld, (dist - 0.14).max(0.02), 0.12);
                if vis > 0.001 {
                    let atten = 1.0 / (dist2 + 0.35);
                    color += eval_direct_brdf(n, v, ld, ndotv, mat, f0, bar_rad * (atten * vis));
                }
            }
        }
    }

    if enable_sdfgi {
        let f_env = fresnel_schlick_roughness(ndotv, f0, mat.roughness);
        let kd_env = (Vec3::ONE - f_env) * (1.0 - mat.metallic);
        let diffuse_gi = sdfgi.sample_diffuse_gi(p, n);
        let specular_gi = sdfgi.sample_specular_gi(p, n, v, mat.roughness);
        let spec_energy = (1.0 - mat.roughness * 0.40).clamp(0.25, 1.0);
        color += kd_env * mat.albedo * (diffuse_gi / PI);
        color += f_env * specular_gi * spec_energy;
    }

    color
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

fn apply_bloom(hdr: &[Vec3], width: usize, height: usize) -> Vec<Vec3> {
    let mut bright = vec![Vec3::ZERO; width * height];
    for i in 0..hdr.len() {
        let c = hdr[i];
        let lum = c.x * 0.2126 + c.y * 0.7152 + c.z * 0.0722;
        if lum > 1.35 {
            let excess = (lum - 1.35) / lum;
            bright[i] = c * excess;
        }
    }

    let weights = [
        0.0545_f32, 0.0880, 0.1290, 0.1650, 0.1870, 0.1650, 0.1290, 0.0880, 0.0545,
    ];
    let mut temp = vec![Vec3::ZERO; width * height];
    for y in 0..height {
        let row = y * width;
        for x in 0..width {
            let mut sum = Vec3::ZERO;
            for (k, &w) in weights.iter().enumerate() {
                let dx = (k as isize - 4) * 2;
                let sx = (x as isize + dx).clamp(0, width as isize - 1) as usize;
                sum += bright[row + sx] * w;
            }
            temp[row + x] = sum;
        }
    }

    let mut out = hdr.to_vec();
    for y in 0..height {
        for x in 0..width {
            let mut sum = Vec3::ZERO;
            for (k, &w) in weights.iter().enumerate() {
                let dy = (k as isize - 4) * 2;
                let sy = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                sum += temp[sy * width + x] * w;
            }
            out[y * width + x] += sum * 0.14;
        }
    }
    out
}

fn tonemap_to_rgba_image(hdr: &[Vec3], width: usize, height: usize, divider_x: Option<usize>) -> RgbaImage {
    let bloomed = apply_bloom(hdr, width, height);
    let mut img = RgbaImage::new(width as u32, height as u32);
    let exposure = 0.92_f32;
    for y in 0..height {
        let vy = (y as f32 / height as f32) * 2.0 - 1.0;
        for x in 0..width {
            if let Some(dx) = divider_x
                && (x == dx || x == dx + 1)
            {
                img.put_pixel(x as u32, y as u32, Rgba([250, 250, 250, 255]));
                continue;
            }
            let vx = (x as f32 / width as f32) * 2.0 - 1.0;
            let vignette = 1.0 - (vx * vx * 0.07 + vy * vy * 0.09);
            let mapped = aces_filmic(bloomed[y * width + x] * (exposure * vignette));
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

fn render_buffer(objects: &[SdfObject], sdfgi: &SdfgiVolume, split_x: Option<usize>) -> Vec<Vec3> {
    let cam_pos = Vec3::new(0.16, 2.12, 4.55);
    let cam_target = Vec3::new(-0.04, 1.48, -1.05);
    let forward = (cam_target - cam_pos).normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward).normalize();
    let aspect = WIDTH as f32 / HEIGHT as f32;
    let fov_scale = (47.0_f32.to_radians() * 0.5).tan();

    let sub_offsets = [(-0.25_f32, -0.25_f32), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)];
    let num_threads = thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let rows_per_chunk = HEIGHT.div_ceil(num_threads);
    let mut hdr = vec![Vec3::ZERO; WIDTH * HEIGHT];

    thread::scope(|scope| {
        let mut remaining = hdr.as_mut_slice();
        for chunk_idx in 0..num_threads {
            let start_y = chunk_idx * rows_per_chunk;
            if start_y >= HEIGHT {
                break;
            }
            let chunk_rows = rows_per_chunk.min(HEIGHT - start_y);
            let (slice, rest) = remaining.split_at_mut(chunk_rows * WIDTH);
            remaining = rest;

            scope.spawn(move || {
                for local_y in 0..chunk_rows {
                    let y = start_y + local_y;
                    let row_offset = local_y * WIDTH;
                    for x in 0..WIDTH {
                        let enable_gi = match split_x {
                            Some(sx) => x >= sx,
                            None => true,
                        };
                        let mut accum = Vec3::ZERO;
                        for &(ox, oy) in &sub_offsets {
                            let u = ((x as f32 + 0.5 + ox) / WIDTH as f32) * 2.0 - 1.0;
                            let v = 1.0 - ((y as f32 + 0.5 + oy) / HEIGHT as f32) * 2.0;
                            let rd = (forward
                                + right * (u * aspect * fov_scale)
                                + up * (v * fov_scale))
                                .normalize();
                            accum += shade_pixel(objects, sdfgi, cam_pos, rd, enable_gi);
                        }
                        slice[row_offset + x] = accum * 0.25;
                    }
                }
            });
        }
    });

    hdr
}

fn main() {
    let objects = build_gallery_scene();
    let bounds_min = Vec3::new(-4.4, -0.5, -4.6);
    let bounds_max = Vec3::new(4.4, 5.2, 5.0);
    let voxel_dims = [48, 32, 48];
    let probe_dims = [12, 8, 12];
    let sun_dir = Vec3::new(0.62, 0.72, 0.30).normalize();
    let sun_color = Vec3::new(9.5, 7.6, 5.2);
    let sky_zenith = Vec3::new(0.22, 0.44, 0.88);
    let sky_horizon = Vec3::new(0.95, 0.82, 0.66);

    let bake_start = Instant::now();
    let sdfgi = SdfgiVolume::build(
        bounds_min,
        bounds_max,
        voxel_dims,
        probe_dims,
        &objects,
        sun_dir,
        sun_color,
        sky_zenith,
        sky_horizon,
        3,
        96,
    );
    let bake_ms = bake_start.elapsed().as_secs_f64() * 1000.0;

    let out_dir = PathBuf::from("/working_dir/c_faf722887b3feb68/artifacts/file_generation/ttl=63d/output");
    fs::create_dir_all(&out_dir).expect("failed to create output directory");

    let hero_start = Instant::now();
    let hero_hdr = render_buffer(&objects, &sdfgi, None);
    let hero_img = tonemap_to_rgba_image(&hero_hdr, WIDTH, HEIGHT, None);
    let hero_path = out_dir.join("bbe_sdfgi_showcase_v5.png");
    hero_img.save(&hero_path).expect("failed to save hero showcase PNG");
    let hero_ms = hero_start.elapsed().as_secs_f64() * 1000.0;

    let cmp_start = Instant::now();
    let cmp_hdr = render_buffer(&objects, &sdfgi, Some(WIDTH / 2));
    let cmp_img = tonemap_to_rgba_image(&cmp_hdr, WIDTH, HEIGHT, Some(WIDTH / 2 - 1));
    let cmp_path = out_dir.join("bbe_sdfgi_comparison_v5.png");
    cmp_img.save(&cmp_path).expect("failed to save comparison PNG");
    let cmp_ms = cmp_start.elapsed().as_secs_f64() * 1000.0;

    let voxel_count = (voxel_dims[0] * voxel_dims[1] * voxel_dims[2]) as usize;
    let probe_count = (probe_dims[0] * probe_dims[1] * probe_dims[2]) as usize;
    let vram_bytes = sdfgi.gpu_memory_bytes();

    println!("BBE Mobile SDFGI Showcase v5 Complete");
    println!("  Voxel Grid: {}x{}x{} ({} voxels)", voxel_dims[0], voxel_dims[1], voxel_dims[2], voxel_count);
    println!("  Probe Cascade: {}x{}x{} ({} L1 SH probes, 3 bounces)", probe_dims[0], probe_dims[1], probe_dims[2], probe_count);
    println!("  Mali-G52 GPU VRAM Footprint: {} bytes ({:.2} KB)", vram_bytes, vram_bytes as f64 / 1024.0);
    println!("  SDFGI Bake Time: {:.1} ms", bake_ms);
    println!("  Hero Render (1280x720, 4x SSAA): {:.1} ms -> {}", hero_ms, hero_path.display());
    println!("  Comparison Render (1280x720, 4x SSAA): {:.1} ms -> {}", cmp_ms, cmp_path.display());
}
