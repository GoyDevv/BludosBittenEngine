use bbe_core::{Quat, Vec3};
use bbe_physics::{BodyHandle, ColliderDesc, PhysicsWorld, RigidBodyDesc};
use std::f32::consts::PI;
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Instant;

const VIDEO_W: usize = 960;
const VIDEO_H: usize = 540;
const HERO_W: usize = 1280;
const HERO_H: usize = 720;
const TOTAL_FRAMES: usize = 180;
const PEAK_FRAME: usize = 46;
const FPS: u32 = 60;

#[derive(Clone, Copy)]
enum RenderShape {
    Box { half_extents: Vec3 },
    Sphere { radius: f32 },
    Cylinder { half_height: f32, radius: f32 },
    CapsuleY { half_height: f32, radius: f32 },
}

#[derive(Clone, Copy)]
struct PbrMaterial {
    base_color: Vec3,
    metallic: f32,
    roughness: f32,
    emissive: Vec3,
    wire_strength: f32,
}

struct SceneBody {
    handle: BodyHandle,
    shape: RenderShape,
    material: PbrMaterial,
    bound_radius: f32,
}

#[derive(Clone, Copy)]
struct FrameBody {
    pos: Vec3,
    rot: Quat,
    inv_rot: Quat,
    shape: RenderShape,
    material: PbrMaterial,
    bound_radius: f32,
}

struct HitInfo {
    t: f32,
    pos: Vec3,
    normal: Vec3,
    material: PbrMaterial,
    wire_factor: f32,
}

struct SkyMap {
    width: usize,
    height: usize,
    pixels: Vec<Vec3>,
}

impl SkyMap {
    fn build(width: usize, height: usize, sun_dir: Vec3, sun_intensity: f32) -> Self {
        let mut pixels = vec![Vec3::ZERO; width * height];
        for y in 0..height {
            let v = (y as f32 + 0.5) / height as f32;
            let theta = v * PI;
            let sin_t = theta.sin();
            let cos_t = theta.cos();
            for x in 0..width {
                let u = (x as f32 + 0.5) / width as f32;
                let phi = (u - 0.5) * 2.0 * PI;
                let dir = Vec3::new(sin_t * phi.cos(), cos_t, sin_t * phi.sin()).normalize();
                pixels[y * width + x] = eval_bbe_sky(dir, sun_dir, sun_intensity);
            }
        }
        Self {
            width,
            height,
            pixels,
        }
    }

    fn sample(&self, dir: Vec3) -> Vec3 {
        let d = dir.normalize();
        let u = (d.z.atan2(d.x) / (2.0 * PI) + 0.5).clamp(0.0, 0.99999);
        let v = (d.y.clamp(-1.0, 1.0).acos() / PI).clamp(0.0, 0.99999);
        let fx = u * (self.width - 1) as f32;
        let fy = v * (self.height - 1) as f32;
        let x0 = fx as usize;
        let y0 = fy as usize;
        let x1 = (x0 + 1).min(self.width - 1);
        let y1 = (y0 + 1).min(self.height - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let c00 = self.pixels[y0 * self.width + x0];
        let c10 = self.pixels[y0 * self.width + x1];
        let c01 = self.pixels[y1 * self.width + x0];
        let c11 = self.pixels[y1 * self.width + x1];
        let top = c00.lerp(c10, tx);
        let bot = c01.lerp(c11, tx);
        top.lerp(bot, ty)
    }
}

fn ray_sphere_atmo(origin: Vec3, dir: Vec3, radius: f32) -> (f32, f32) {
    let b = origin.dot(dir);
    let c = origin.dot(origin) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return (-1.0, -1.0);
    }
    let s = disc.sqrt();
    (-b - s, -b + s)
}

fn rayleigh_phase(cos_theta: f32) -> f32 {
    3.0 / (16.0 * PI) * (1.0 + cos_theta * cos_theta)
}

fn mie_phase_cornette_shanks(cos_theta: f32, g: f32) -> f32 {
    let g2 = g * g;
    let num = 3.0 * (1.0 - g2) * (1.0 + cos_theta * cos_theta);
    let base = (1.0 + g2 - 2.0 * g * cos_theta).max(1e-4);
    let denom = 25.132741 * (2.0 + g2) * base.powf(1.5);
    num / denom
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn integrate_atmosphere(
    view_dir: Vec3,
    sun_dir: Vec3,
    sun_intensity: f32,
    turbidity: f32,
    mie_g: f32,
) -> Vec3 {
    let planet_radius = 6360000.0f32;
    let atmo_radius = 6420000.0f32;
    let hr_scale = 8000.0f32;
    let hm_scale = 1200.0f32;
    let beta_r = Vec3::new(5.8e-6, 13.5e-6, 33.1e-6);
    let beta_m = Vec3::splat(2.1e-5 * turbidity);
    let beta_m_ext = beta_m * 1.11;

    let origin = Vec3::new(0.0, planet_radius + 1.0, 0.0);
    let (_, hit_y) = ray_sphere_atmo(origin, view_dir, atmo_radius);
    if hit_y <= 0.0 {
        return Vec3::ZERO;
    }

    let view_steps = 12;
    let sun_steps = 6;
    let step_len = hit_y / view_steps as f32;
    let mut od_r = 0.0f32;
    let mut od_m = 0.0f32;
    let mut scatter_r = Vec3::ZERO;
    let mut scatter_m = Vec3::ZERO;

    for i in 0..view_steps {
        let t = (i as f32 + 0.5) * step_len;
        let pos = origin + view_dir * t;
        let height = (pos.length() - planet_radius).max(0.0);

        let hr = (-height / hr_scale).exp() * step_len;
        let hm = (-height / hm_scale).exp() * step_len;
        od_r += hr;
        od_m += hm;

        let (_, sun_hit_y) = ray_sphere_atmo(pos, sun_dir, atmo_radius);
        let (planet_hit_x, _) = ray_sphere_atmo(pos, sun_dir, planet_radius);
        if sun_hit_y <= 0.0 || planet_hit_x > 0.0 {
            continue;
        }

        let sun_step = sun_hit_y / sun_steps as f32;
        let mut sun_od_r = 0.0f32;
        let mut sun_od_m = 0.0f32;
        for j in 0..sun_steps {
            let sun_pos = pos + sun_dir * ((j as f32 + 0.5) * sun_step);
            let sun_h = (sun_pos.length() - planet_radius).max(0.0);
            sun_od_r += (-sun_h / hr_scale).exp() * sun_step;
            sun_od_m += (-sun_h / hm_scale).exp() * sun_step;
        }

        let tau = beta_r * (od_r + sun_od_r) + beta_m_ext * (od_m + sun_od_m);
        let transmittance = Vec3::new((-tau.x).exp(), (-tau.y).exp(), (-tau.z).exp());
        scatter_r += transmittance * hr;
        scatter_m += transmittance * hm;
    }

    let cos_theta = view_dir.dot(sun_dir).clamp(-1.0, 1.0);
    let pr = rayleigh_phase(cos_theta);
    let pm = mie_phase_cornette_shanks(cos_theta, mie_g);
    let mut radiance = (scatter_r * beta_r * pr + scatter_m * beta_m * pm) * sun_intensity;

    let sun_disk = smoothstep(0.9991, 0.99985, cos_theta);
    let view_tau = beta_r * od_r + beta_m_ext * od_m;
    let view_trans = Vec3::new((-view_tau.x).exp(), (-view_tau.y).exp(), (-view_tau.z).exp());
    radiance += view_trans * (sun_intensity * 0.65 * sun_disk);
    radiance.max(Vec3::ZERO)
}

fn eval_bbe_sky(dir: Vec3, sun_dir: Vec3, sun_intensity: f32) -> Vec3 {
    let sky_dir = Vec3::new(dir.x, dir.y.max(0.015), dir.z).normalize();
    let sky_col = integrate_atmosphere(sky_dir, sun_dir, sun_intensity, 2.2, 0.76);
    let sun_vis = (sun_dir.y * 2.5 + 0.15).clamp(0.02, 1.0);
    let ground_albedo = Vec3::new(0.18, 0.20, 0.23);
    let ground_col = ground_albedo * sun_vis * (sun_intensity * 0.08);
    let t = (-dir.y).clamp(0.0, 1.0).powf(0.5);
    let lower_col = (sky_col * 0.72).lerp(ground_col, t);
    lower_col.lerp(sky_col, smoothstep(-0.08, 0.08, dir.y))
}

fn agx_default_contrast_approx(x: Vec3) -> Vec3 {
    let x2 = x * x;
    let x4 = x2 * x2;
    x4 * x2 * 15.5
        - x4 * x * 40.14
        + x4 * 31.96
        - x2 * x * 6.868
        + x2 * 0.4298
        + x * 0.1191
        - Vec3::splat(0.00232)
}

fn mul_mat3_cols(c0: Vec3, c1: Vec3, c2: Vec3, v: Vec3) -> Vec3 {
    c0 * v.x + c1 * v.y + c2 * v.z
}

fn agx_tonemap_srgb(color: Vec3) -> Vec3 {
    let c0 = Vec3::new(0.84247906, 0.04232824, 0.04237565);
    let c1 = Vec3::new(0.07843360, 0.87846864, 0.07843360);
    let c2 = Vec3::new(0.07922375, 0.07916613, 0.87914297);

    let i0 = Vec3::new(1.19687901, -0.05289685, -0.05297164);
    let i1 = Vec3::new(-0.09802088, 1.15190313, -0.09804345);
    let i2 = Vec3::new(-0.09902974, -0.09896118, 1.15107367);

    let min_ev = -12.47393f32;
    let max_ev = 4.026069f32;
    let mut val = mul_mat3_cols(c0, c1, c2, color.max(Vec3::splat(1e-6)));
    val = Vec3::new(
        val.x.max(1e-6).log2().clamp(min_ev, max_ev),
        val.y.max(1e-6).log2().clamp(min_ev, max_ev),
        val.z.max(1e-6).log2().clamp(min_ev, max_ev),
    );
    val = (val - Vec3::splat(min_ev)) / (max_ev - min_ev);
    val = agx_default_contrast_approx(val);
    val = mul_mat3_cols(i0, i1, i2, val);
    val.clamp(Vec3::ZERO, Vec3::ONE)
}

fn d_ggx(n_dot_h: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = (n_dot_h * a2 - n_dot_h) * n_dot_h + 1.0;
    a2 / (PI * d * d + 1e-6)
}

fn v_smith_ggx_correlated(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let ggx_v = n_dot_l * (n_dot_v * (1.0 - a) + a);
    let ggx_l = n_dot_v * (n_dot_l * (1.0 - a) + a);
    0.5 / (ggx_v + ggx_l + 1e-5)
}

fn f_schlick(v_dot_h: f32, f0: Vec3) -> Vec3 {
    let x = (1.0 - v_dot_h).clamp(0.0, 1.0);
    let x2 = x * x;
    let f = x2 * x2 * x;
    f0 + (Vec3::ONE - f0) * f
}

fn env_brdf_approx(roughness: f32, n_dot_v: f32) -> (f32, f32) {
    let c0 = [-1.0f32, -0.0275, -0.572, 0.022];
    let c1 = [1.0f32, 0.0425, 1.04, -0.04];
    let rx = roughness * c0[0] + c1[0];
    let ry = roughness * c0[1] + c1[1];
    let rz = roughness * c0[2] + c1[2];
    let rw = roughness * c0[3] + c1[3];
    let a004 = (rx * rx).min((-9.28 * n_dot_v).exp2()) * rx + ry;
    let ab_x = (-1.04 * a004 + rz).clamp(0.0, 1.0);
    let ab_y = (1.04 * a004 + rw).clamp(0.0, 1.0);
    (ab_x, ab_y)
}

fn sample_sky_ibl(dir: Vec3, roughness: f32, sun_dir: Vec3, sun_color: Vec3) -> Vec3 {
    let y = dir.y.clamp(-1.0, 1.0);
    let zenith = Vec3::new(0.11, 0.28, 0.68);
    let horizon = Vec3::new(0.80, 0.83, 0.90);
    let ground = Vec3::new(0.11, 0.12, 0.14);

    let blur = roughness * roughness;
    let up_col = horizon.lerp(zenith, y.clamp(0.0, 1.0).powf(0.45 + blur * 0.65));
    let down_col = (horizon * 0.30).lerp(ground, (-y).clamp(0.0, 1.0).powf(0.35));
    let blend = smoothstep(-0.08 - blur * 0.35, 0.08 + blur * 0.35, y);
    let mut env = down_col.lerp(up_col, blend);

    let sun_dot = dir.dot(sun_dir).max(0.0);
    let spec_pow = 220.0 * (1.0 - roughness) + 4.0 * roughness;
    let sun_lobe = sun_dot.powf(spec_pow) * (5.5 * (1.0 - roughness) + 0.4 * roughness);
    env += sun_color * sun_lobe * 0.38;
    env
}

fn intersect_bounding_sphere(ro: Vec3, rd: Vec3, center: Vec3, radius: f32, max_t: f32) -> bool {
    let oc = ro - center;
    let b = oc.dot(rd);
    let c = oc.dot(oc) - radius * radius;
    if c <= 0.0 {
        return true;
    }
    if b > 0.0 {
        return false;
    }
    let disc = b * b - c;
    if disc < 0.0 {
        return false;
    }
    let t = -b - disc.sqrt();
    t < max_t
}

fn intersect_box_local(ro: Vec3, rd: Vec3, he: Vec3) -> Option<(f32, Vec3, f32)> {
    let inv = Vec3::new(
        if rd.x.abs() > 1e-8 { 1.0 / rd.x } else { 1e8 },
        if rd.y.abs() > 1e-8 { 1.0 / rd.y } else { 1e8 },
        if rd.z.abs() > 1e-8 { 1.0 / rd.z } else { 1e8 },
    );
    let t1 = (-he - ro) * inv;
    let t2 = (he - ro) * inv;
    let tmin_v = t1.min(t2);
    let tmax_v = t1.max(t2);
    let t_near = tmin_v.x.max(tmin_v.y).max(tmin_v.z);
    let t_far = tmax_v.x.min(tmax_v.y).min(tmax_v.z);
    if t_far < 0.0 || t_near > t_far {
        return None;
    }
    let t = if t_near > 1e-4 { t_near } else { return None };
    let p = ro + rd * t;
    let eps = 1e-3;
    let n = if (p.x - he.x).abs() < eps {
        Vec3::X
    } else if (p.x + he.x).abs() < eps {
        -Vec3::X
    } else if (p.y - he.y).abs() < eps {
        Vec3::Y
    } else if (p.y + he.y).abs() < eps {
        -Vec3::Y
    } else if (p.z - he.z).abs() < eps {
        Vec3::Z
    } else {
        -Vec3::Z
    };
    let dx = (he.x - p.x.abs()).max(0.0);
    let dy = (he.y - p.y.abs()).max(0.0);
    let dz = (he.z - p.z.abs()).max(0.0);
    let edge_d = (dx + dy).min((dy + dz).min(dx + dz));
    let wire = 1.0 - smoothstep(0.010, 0.028, edge_d);
    Some((t, n, wire))
}

fn intersect_sphere_local(ro: Vec3, rd: Vec3, radius: f32) -> Option<(f32, Vec3, f32)> {
    let b = ro.dot(rd);
    let c = ro.dot(ro) - radius * radius;
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let t = -b - disc.sqrt();
    if t <= 1e-4 {
        return None;
    }
    let p = ro + rd * t;
    let n = p / radius;
    let ring = p.x.abs().min(p.y.abs()).min(p.z.abs());
    let wire = (1.0 - smoothstep(0.008, 0.022, ring)) * 0.55;
    Some((t, n, wire))
}

fn intersect_cylinder_local(
    ro: Vec3,
    rd: Vec3,
    half_height: f32,
    radius: f32,
) -> Option<(f32, Vec3, f32)> {
    let mut best_t = f32::INFINITY;
    let mut best_n = Vec3::Y;
    let mut best_wire = 0.0f32;

    let a = rd.x * rd.x + rd.z * rd.z;
    let b = 2.0 * (ro.x * rd.x + ro.z * rd.z);
    let c = ro.x * ro.x + ro.z * ro.z - radius * radius;
    if a > 1e-8 {
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let t = (-b - disc.sqrt()) / (2.0 * a);
            if t > 1e-4 && t < best_t {
                let p = ro + rd * t;
                if p.y.abs() <= half_height {
                    best_t = t;
                    best_n = Vec3::new(p.x, 0.0, p.z).normalize();
                    let rim = (half_height - p.y.abs()).max(0.0);
                    best_wire = 1.0 - smoothstep(0.010, 0.026, rim);
                }
            }
        }
    }

    if rd.y.abs() > 1e-8 {
        for &sign in &[-1.0f32, 1.0f32] {
            let cap_y = sign * half_height;
            let t = (cap_y - ro.y) / rd.y;
            if t > 1e-4 && t < best_t {
                let p = ro + rd * t;
                let r2 = p.x * p.x + p.z * p.z;
                if r2 <= radius * radius {
                    best_t = t;
                    best_n = Vec3::new(0.0, sign, 0.0);
                    let rim = (radius - r2.sqrt()).max(0.0);
                    best_wire = 1.0 - smoothstep(0.010, 0.026, rim);
                }
            }
        }
    }

    if best_t.is_finite() {
        Some((best_t, best_n, best_wire))
    } else {
        None
    }
}

fn intersect_capsule_local(
    ro: Vec3,
    rd: Vec3,
    half_height: f32,
    radius: f32,
) -> Option<(f32, Vec3, f32)> {
    let mut best_t = f32::INFINITY;
    let mut best_n = Vec3::Y;
    let mut best_wire = 0.0f32;

    let a = rd.x * rd.x + rd.z * rd.z;
    let b = 2.0 * (ro.x * rd.x + ro.z * rd.z);
    let c = ro.x * ro.x + ro.z * ro.z - radius * radius;
    if a > 1e-8 {
        let disc = b * b - 4.0 * a * c;
        if disc >= 0.0 {
            let t = (-b - disc.sqrt()) / (2.0 * a);
            if t > 1e-4 && t < best_t {
                let p = ro + rd * t;
                if p.y.abs() <= half_height {
                    best_t = t;
                    best_n = Vec3::new(p.x, 0.0, p.z).normalize();
                    let seam = (half_height - p.y.abs()).max(0.0);
                    best_wire = (1.0 - smoothstep(0.008, 0.024, seam)) * 0.7;
                }
            }
        }
    }

    for &sign in &[-1.0f32, 1.0f32] {
        let center = Vec3::new(0.0, sign * half_height, 0.0);
        let oc = ro - center;
        let sb = oc.dot(rd);
        let sc = oc.dot(oc) - radius * radius;
        let disc = sb * sb - sc;
        if disc >= 0.0 {
            let t = -sb - disc.sqrt();
            if t > 1e-4 && t < best_t {
                let p = ro + rd * t;
                best_t = t;
                best_n = (p - center).normalize();
                let seam = (p.y.abs() - half_height).abs();
                best_wire = (1.0 - smoothstep(0.008, 0.024, seam)) * 0.7;
            }
        }
    }

    if best_t.is_finite() {
        Some((best_t, best_n, best_wire))
    } else {
        None
    }
}

fn trace_bodies(ro: Vec3, rd: Vec3, bodies: &[FrameBody], max_t: f32) -> Option<HitInfo> {
    let mut best_t = max_t;
    let mut best_hit: Option<HitInfo> = None;

    for body in bodies {
        if !intersect_bounding_sphere(ro, rd, body.pos, body.bound_radius, best_t) {
            continue;
        }
        let lro = body.inv_rot * (ro - body.pos);
        let lrd = body.inv_rot * rd;
        let local_hit = match body.shape {
            RenderShape::Box { half_extents } => intersect_box_local(lro, lrd, half_extents),
            RenderShape::Sphere { radius } => intersect_sphere_local(lro, lrd, radius),
            RenderShape::Cylinder {
                half_height,
                radius,
            } => intersect_cylinder_local(lro, lrd, half_height, radius),
            RenderShape::CapsuleY {
                half_height,
                radius,
            } => intersect_capsule_local(lro, lrd, half_height, radius),
        };
        if let Some((t, ln, wire)) = local_hit {
            if t < best_t {
                best_t = t;
                let world_n = (body.rot * ln).normalize();
                best_hit = Some(HitInfo {
                    t,
                    pos: ro + rd * t,
                    normal: world_n,
                    material: body.material,
                    wire_factor: wire * body.material.wire_strength,
                });
            }
        }
    }

    best_hit
}

fn occluded_any(ro: Vec3, rd: Vec3, bodies: &[FrameBody], max_t: f32) -> bool {
    for body in bodies {
        if !intersect_bounding_sphere(ro, rd, body.pos, body.bound_radius, max_t) {
            continue;
        }
        let lro = body.inv_rot * (ro - body.pos);
        let lrd = body.inv_rot * rd;
        let hit = match body.shape {
            RenderShape::Box { half_extents } => intersect_box_local(lro, lrd, half_extents),
            RenderShape::Sphere { radius } => intersect_sphere_local(lro, lrd, radius),
            RenderShape::Cylinder {
                half_height,
                radius,
            } => intersect_cylinder_local(lro, lrd, half_height, radius),
            RenderShape::CapsuleY {
                half_height,
                radius,
            } => intersect_capsule_local(lro, lrd, half_height, radius),
        };
        if let Some((t, _, _)) = hit {
            if t > 1e-4 && t < max_t {
                return true;
            }
        }
    }
    false
}

fn eval_soft_shadow(pos: Vec3, normal: Vec3, sun_dir: Vec3, bodies: &[FrameBody]) -> f32 {
    let origin = pos + normal * 0.012;
    let right = if sun_dir.y.abs() < 0.95 {
        sun_dir.cross(Vec3::Y).normalize()
    } else {
        sun_dir.cross(Vec3::X).normalize()
    };
    let up = right.cross(sun_dir).normalize();
    let spread = 0.022f32;
    let offsets = [
        (-0.5f32, -0.5f32),
        (0.5, -0.5),
        (-0.5, 0.5),
        (0.5, 0.5),
    ];
    let mut lit = 0.0f32;
    for &(ox, oy) in &offsets {
        let dir = (sun_dir + right * (ox * spread) + up * (oy * spread)).normalize();
        if !occluded_any(origin, dir, bodies, 40.0) {
            lit += 1.0;
        }
    }
    lit * 0.25
}

fn eval_ground_ao(pos: Vec3, bodies: &[FrameBody]) -> f32 {
    let mut occ = 0.0f32;
    for body in bodies {
        let d = body.pos - pos;
        let dist2 = d.length_squared();
        let r = body.bound_radius;
        if dist2 < (r * 3.0) * (r * 3.0) && body.pos.y > -0.2 {
            let h = body.pos.y.max(0.05);
            let horiz2 = d.x * d.x + d.z * d.z;
            let contrib = (r * r) / (horiz2 + h * h + r * r * 0.45);
            occ += contrib * 0.52;
        }
    }
    (1.0 - occ.clamp(0.0, 0.65)).max(0.35)
}

fn shade_pbr(
    hit: &HitInfo,
    cam_pos: Vec3,
    sun_dir: Vec3,
    sun_color: Vec3,
    bodies: &[FrameBody],
    sky: &SkyMap,
    is_floor: bool,
) -> Vec3 {
    let n = hit.normal;
    let to_cam = cam_pos - hit.pos;
    let cam_dist = to_cam.length().max(1e-4);
    let v = to_cam / cam_dist;
    let l = sun_dir;
    let h = (v + l).normalize();

    let albedo = hit.material.base_color;
    let rough = hit.material.roughness.clamp(0.045, 1.0);
    let metal = hit.material.metallic.clamp(0.0, 1.0);
    let a = rough * rough;

    let n_dot_v = n.dot(v).max(1e-4);
    let n_dot_l = n.dot(l).max(0.0);
    let n_dot_h = n.dot(h).max(0.0);
    let v_dot_h = v.dot(h).max(0.0);

    let f0 = Vec3::splat(0.04).lerp(albedo, metal);
    let (dfg_x, dfg_y) = env_brdf_approx(rough, n_dot_v);
    let energy_comp = Vec3::ONE + f0 * (1.0 / (dfg_x + dfg_y).max(1e-4) - 1.0);

    let d = d_ggx(n_dot_h, a);
    let vis = v_smith_ggx_correlated(n_dot_v, n_dot_l, a);
    let f = f_schlick(v_dot_h, f0);
    let spec_direct = f * (d * vis) * energy_comp;
    let kd = (Vec3::ONE - f) * (1.0 - metal);
    let diff_direct = kd * albedo / PI;

    let shadow = if n_dot_l > 0.001 {
        eval_soft_shadow(hit.pos, n, l, bodies)
    } else {
        0.0
    };
    let sun_radiance = sun_color * 4.2;
    let direct = (diff_direct + spec_direct) * sun_radiance * n_dot_l * shadow;

    let r_dir = (-v - n * (2.0 * (-v).dot(n))).normalize();
    let sky_env = sample_sky_ibl(r_dir, rough, sun_dir, sun_color);
    let sky_exact = sky.sample(r_dir) * 0.45;
    let prefiltered = sky_env.lerp(sky_exact, (1.0 - rough).clamp(0.0, 1.0) * 0.55);
    let f_env = f0 * dfg_x + Vec3::splat(dfg_y);
    let spec_ibl = prefiltered * f_env * energy_comp;

    let hemi = n.y * 0.5 + 0.5;
    let sky_irrad = Vec3::new(0.28, 0.36, 0.52);
    let ground_irrad = Vec3::new(0.14, 0.14, 0.16);
    let irradiance = ground_irrad.lerp(sky_irrad, hemi) * 2.1;
    let ao = if is_floor {
        eval_ground_ao(hit.pos, bodies)
    } else {
        (0.75 + 0.25 * (hit.pos.y / 1.5).clamp(0.0, 1.0)).clamp(0.72, 1.0)
    };
    let kd_ibl = (Vec3::ONE - f_env) * (1.0 - metal);
    let diff_ibl = kd_ibl * (albedo / PI) * irradiance * ao;

    let mut color = (direct + diff_ibl + spec_ibl * ao) * 0.95 + hit.material.emissive;

    if hit.wire_factor > 0.01 {
        let cyan = Vec3::new(0.22, 0.86, 1.0) * 1.45;
        color = color.lerp(cyan, hit.wire_factor.clamp(0.0, 0.65));
    }

    let fog_t = (1.0 - (-cam_dist * 0.0085).exp()).clamp(0.0, 1.0);
    let fog_col = Vec3::new(0.55, 0.65, 0.78) * 0.45;
    color.lerp(fog_col, fog_t)
}

fn eval_floor_material(world_pos: Vec3, cam_pos: Vec3, cam_dist: f32) -> PbrMaterial {
    let checker = ((world_pos.x.floor() as i32 + world_pos.z.floor() as i32) & 1) == 0;
    let mut base = if checker {
        Vec3::new(0.18, 0.195, 0.22)
    } else {
        Vec3::new(0.145, 0.16, 0.185)
    };

    let fx = (world_pos.x - 0.5).fract().abs() - 0.5;
    let fz = (world_pos.z - 0.5).fract().abs() - 0.5;
    let px = (cam_dist * 0.0038).max(0.004);
    let minor_x = 1.0 - smoothstep(px * 0.5, px * 1.6, fx.abs());
    let minor_z = 1.0 - smoothstep(px * 0.5, px * 1.6, fz.abs());
    let minor = minor_x.max(minor_z);

    let fx5 = (world_pos.x * 0.2 - 0.5).fract().abs() - 0.5;
    let fz5 = (world_pos.z * 0.2 - 0.5).fract().abs() - 0.5;
    let major_x = 1.0 - smoothstep(px * 0.14, px * 0.42, fx5.abs());
    let major_z = 1.0 - smoothstep(px * 0.14, px * 0.42, fz5.abs());
    let major = major_x.max(major_z);

    let axis_x = 1.0 - smoothstep(px * 0.8, px * 2.2, world_pos.z.abs());
    let axis_z = 1.0 - smoothstep(px * 0.8, px * 2.2, world_pos.x.abs());

    let view_y = ((world_pos - cam_pos) / cam_dist.max(1e-4)).y.abs();
    let fade = (-cam_dist * 0.025).exp()
        * (1.0 - smoothstep(14.0, 52.0, cam_dist))
        * smoothstep(0.015, 0.14, view_y);

    let mut emissive = Vec3::ZERO;
    if minor > 0.01 {
        base = base.lerp(Vec3::new(0.46, 0.50, 0.56), minor * 0.32 * fade);
    }
    if major > 0.01 {
        base = base.lerp(Vec3::new(0.72, 0.76, 0.82), major * 0.55 * fade);
    }
    if axis_x > 0.01 {
        base = base.lerp(Vec3::new(0.90, 0.28, 0.30), axis_x * 0.78 * fade);
        emissive += Vec3::new(0.45, 0.10, 0.11) * axis_x * fade;
    }
    if axis_z > 0.01 {
        base = base.lerp(Vec3::new(0.28, 0.54, 0.96), axis_z * 0.78 * fade);
        emissive += Vec3::new(0.10, 0.24, 0.52) * axis_z * fade;
    }

    PbrMaterial {
        base_color: base,
        metallic: 0.06,
        roughness: 0.58,
        emissive,
        wire_strength: 0.0,
    }
}

fn trace_pixel(
    cam_pos: Vec3,
    rd: Vec3,
    bodies: &[FrameBody],
    sun_dir: Vec3,
    sun_color: Vec3,
    sky: &SkyMap,
) -> Vec3 {
    let mut best_t = 120.0f32;
    let body_hit = trace_bodies(cam_pos, rd, bodies, best_t);
    if let Some(ref h) = body_hit {
        best_t = h.t;
    }

    let floor_hit = if rd.y < -1e-5 {
        let t = -cam_pos.y / rd.y;
        if t > 1e-4 && t < best_t {
            let p = cam_pos + rd * t;
            if p.x.abs() <= 40.0 && p.z.abs() <= 40.0 {
                let mat = eval_floor_material(p, cam_pos, t);
                Some(HitInfo {
                    t,
                    pos: p,
                    normal: Vec3::Y,
                    material: mat,
                    wire_factor: 0.0,
                })
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };

    let hdr = if let Some(fh) = floor_hit {
        shade_pbr(&fh, cam_pos, sun_dir, sun_color, bodies, sky, true)
    } else if let Some(bh) = body_hit {
        shade_pbr(&bh, cam_pos, sun_dir, sun_color, bodies, sky, false)
    } else {
        sky.sample(rd) * 0.42
    };

    agx_tonemap_srgb(hdr * 1.15)
}

fn render_frame_rgb(
    width: usize,
    height: usize,
    supersample: usize,
    cam_pos: Vec3,
    cam_target: Vec3,
    bodies: &[FrameBody],
    sun_dir: Vec3,
    sun_color: Vec3,
    sky: &SkyMap,
    out_rgb: &mut [u8],
) {
    let forward = (cam_target - cam_pos).normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward).normalize();
    let fov_y = 44.0f32.to_radians();
    let half_h = (fov_y * 0.5).tan();
    let half_w = half_h * (width as f32 / height as f32);

    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2);
    let rows_per_chunk = (height + threads - 1) / threads;

    std::thread::scope(|scope| {
        for (chunk_idx, chunk) in out_rgb.chunks_mut(rows_per_chunk * width * 3).enumerate() {
            let y_start = chunk_idx * rows_per_chunk;
            scope.spawn(move || {
                let chunk_rows = chunk.len() / (width * 3);
                let inv_ss = 1.0 / (supersample * supersample) as f32;
                for local_y in 0..chunk_rows {
                    let y = y_start + local_y;
                    let row_off = local_y * width * 3;
                    for x in 0..width {
                        let mut acc = Vec3::ZERO;
                        for sy in 0..supersample {
                            for sx in 0..supersample {
                                let u = (x as f32 + (sx as f32 + 0.5) / supersample as f32)
                                    / width as f32;
                                let v = (y as f32 + (sy as f32 + 0.5) / supersample as f32)
                                    / height as f32;
                                let ndc_x = u * 2.0 - 1.0;
                                let ndc_y = 1.0 - v * 2.0;
                                let rd = (forward
                                    + right * (ndc_x * half_w)
                                    + up * (ndc_y * half_h))
                                    .normalize();
                                acc += trace_pixel(cam_pos, rd, bodies, sun_dir, sun_color, sky);
                            }
                        }
                        let col = (acc * inv_ss).clamp(Vec3::ZERO, Vec3::ONE);
                        let idx = row_off + x * 3;
                        chunk[idx] = (col.x * 255.0 + 0.5) as u8;
                        chunk[idx + 1] = (col.y * 255.0 + 0.5) as u8;
                        chunk[idx + 2] = (col.z * 255.0 + 0.5) as u8;
                    }
                }
            });
        }
    });
}

fn build_physics_scene() -> (PhysicsWorld, Vec<SceneBody>) {
    let mut world = PhysicsWorld::default();
    world.set_solver_iterations(10);

    let mut floor_col = ColliderDesc::cuboid(Vec3::new(40.0, 0.5, 40.0));
    floor_col.friction = 0.72;
    floor_col.restitution = 0.22;
    world.add_body_with_collider(RigidBodyDesc::fixed(Vec3::new(0.0, -0.5, 0.0)), floor_col);

    let mut bodies = Vec::new();

    let palette = [
        PbrMaterial {
            base_color: Vec3::new(0.92, 0.68, 0.24),
            metallic: 0.88,
            roughness: 0.22,
            emissive: Vec3::ZERO,
            wire_strength: 0.35,
        },
        PbrMaterial {
            base_color: Vec3::new(0.20, 0.48, 0.88),
            metallic: 0.65,
            roughness: 0.28,
            emissive: Vec3::ZERO,
            wire_strength: 0.35,
        },
        PbrMaterial {
            base_color: Vec3::new(0.84, 0.28, 0.22),
            metallic: 0.12,
            roughness: 0.45,
            emissive: Vec3::ZERO,
            wire_strength: 0.35,
        },
        PbrMaterial {
            base_color: Vec3::new(0.18, 0.72, 0.52),
            metallic: 0.35,
            roughness: 0.34,
            emissive: Vec3::ZERO,
            wire_strength: 0.35,
        },
        PbrMaterial {
            base_color: Vec3::new(0.86, 0.84, 0.80),
            metallic: 0.08,
            roughness: 0.52,
            emissive: Vec3::ZERO,
            wire_strength: 0.35,
        },
        PbrMaterial {
            base_color: Vec3::new(0.82, 0.44, 0.28),
            metallic: 0.82,
            roughness: 0.26,
            emissive: Vec3::ZERO,
            wire_strength: 0.35,
        },
    ];

    let cube_he = Vec3::splat(0.44);
    let spacing = 0.91f32;
    let mut mat_idx = 0usize;
    for tier in 0..4usize {
        let count = 4 - tier;
        let y = 0.44 + tier as f32 * 0.885;
        let start_x = -0.5 * (count as f32 - 1.0) * spacing + 0.6;
        for i in 0..count {
            let x = start_x + i as f32 * spacing;
            let mut rb = RigidBodyDesc::dynamic(Vec3::new(x, y, 0.0));
            rb.linear_damping = 0.03;
            rb.angular_damping = 0.05;
            let mut col = ColliderDesc::cuboid(cube_he);
            col.density = 1.25;
            col.friction = 0.68;
            col.restitution = 0.18;
            let (handle, _) = world.add_body_with_collider(rb, col);
            let mat = if tier == 3 {
                palette[0]
            } else {
                palette[(mat_idx + 1) % palette.len()]
            };
            mat_idx += 1;
            bodies.push(SceneBody {
                handle,
                shape: RenderShape::Box {
                    half_extents: cube_he,
                },
                material: mat,
                bound_radius: cube_he.length() + 0.02,
            });
        }
    }

    for tier in 0..3usize {
        let count = 3 - tier;
        let y = 0.44 + tier as f32 * 0.885;
        let start_x = -0.5 * (count as f32 - 1.0) * spacing + 0.6;
        for i in 0..count {
            let x = start_x + i as f32 * spacing;
            let mut rb = RigidBodyDesc::dynamic(Vec3::new(x, y, -1.05));
            rb.linear_damping = 0.03;
            rb.angular_damping = 0.05;
            let mut col = ColliderDesc::cuboid(cube_he);
            col.density = 1.15;
            col.friction = 0.68;
            col.restitution = 0.2;
            let (handle, _) = world.add_body_with_collider(rb, col);
            let mat = palette[(mat_idx + 2) % palette.len()];
            mat_idx += 1;
            bodies.push(SceneBody {
                handle,
                shape: RenderShape::Box {
                    half_extents: cube_he,
                },
                material: mat,
                bound_radius: cube_he.length() + 0.02,
            });
        }
    }

    let mut wreck_rb = RigidBodyDesc::dynamic(Vec3::new(-6.2, 1.95, 0.25));
    wreck_rb.linear_velocity = Vec3::new(13.8, 1.35, -0.55);
    wreck_rb.angular_velocity = Vec3::new(0.0, 2.5, -14.0);
    wreck_rb.ccd_enabled = true;
    wreck_rb.linear_damping = 0.01;
    wreck_rb.angular_damping = 0.02;
    let wreck_r = 0.64f32;
    let mut wreck_col = ColliderDesc::sphere(wreck_r);
    wreck_col.density = 7.5;
    wreck_col.friction = 0.45;
    wreck_col.restitution = 0.35;
    let (wreck_handle, _) = world.add_body_with_collider(wreck_rb, wreck_col);
    bodies.push(SceneBody {
        handle: wreck_handle,
        shape: RenderShape::Sphere { radius: wreck_r },
        material: PbrMaterial {
            base_color: Vec3::new(0.86, 0.88, 0.92),
            metallic: 0.96,
            roughness: 0.14,
            emissive: Vec3::new(0.04, 0.10, 0.14),
            wire_strength: 0.45,
        },
        bound_radius: wreck_r + 0.02,
    });

    let cylinder_specs = [
        (Vec3::new(-1.85, 0.62, 1.55), Quat::IDENTITY, Vec3::ZERO, 0),
        (Vec3::new(2.95, 0.62, 1.25), Quat::IDENTITY, Vec3::ZERO, 5),
        (
            Vec3::new(0.35, 5.4, 1.35),
            Quat::from_rotation_z(0.45),
            Vec3::new(2.4, 1.5, -3.2),
            1,
        ),
        (
            Vec3::new(2.1, 6.4, -0.35),
            Quat::from_rotation_x(0.55),
            Vec3::new(-3.0, 2.0, 2.5),
            3,
        ),
    ];
    for (pos, rot, ang_v, color_i) in cylinder_specs {
        let hh = 0.62f32;
        let rad = 0.34f32;
        let mut rb = RigidBodyDesc::dynamic(pos);
        rb.rotation = rot;
        rb.angular_velocity = ang_v;
        rb.linear_damping = 0.02;
        rb.angular_damping = 0.04;
        let mut col = ColliderDesc::cylinder(hh, rad);
        col.density = 1.6;
        col.friction = 0.6;
        col.restitution = 0.32;
        let (handle, _) = world.add_body_with_collider(rb, col);
        bodies.push(SceneBody {
            handle,
            shape: RenderShape::Cylinder {
                half_height: hh,
                radius: rad,
            },
            material: palette[color_i % palette.len()],
            bound_radius: (hh * hh + rad * rad).sqrt() + 0.02,
        });
    }

    let capsule_specs = [
        (
            Vec3::new(-0.9, 4.9, 1.45),
            Quat::from_rotation_z(0.65),
            Vec3::new(3.5, 1.0, -2.5),
            PbrMaterial {
                base_color: Vec3::new(0.95, 0.38, 0.16),
                metallic: 0.25,
                roughness: 0.24,
                emissive: Vec3::ZERO,
                wire_strength: 0.4,
            },
        ),
        (
            Vec3::new(1.55, 5.8, 1.25),
            Quat::from_rotation_x(-0.55),
            Vec3::new(-2.8, 3.0, 2.2),
            PbrMaterial {
                base_color: Vec3::new(0.18, 0.78, 0.92),
                metallic: 0.72,
                roughness: 0.20,
                emissive: Vec3::ZERO,
                wire_strength: 0.4,
            },
        ),
        (
            Vec3::new(-2.2, 6.8, -0.9),
            Quat::from_rotation_z(-0.48),
            Vec3::new(2.0, -2.5, 4.0),
            PbrMaterial {
                base_color: Vec3::new(0.76, 0.24, 0.84),
                metallic: 0.55,
                roughness: 0.26,
                emissive: Vec3::ZERO,
                wire_strength: 0.4,
            },
        ),
    ];
    for (pos, rot, ang_v, mat) in capsule_specs {
        let hh = 0.42f32;
        let rad = 0.28f32;
        let mut rb = RigidBodyDesc::dynamic(pos);
        rb.rotation = rot;
        rb.angular_velocity = ang_v;
        rb.linear_damping = 0.02;
        rb.angular_damping = 0.03;
        let mut col = ColliderDesc::capsule_y(hh, rad);
        col.density = 1.4;
        col.friction = 0.52;
        col.restitution = 0.42;
        let (handle, _) = world.add_body_with_collider(rb, col);
        bodies.push(SceneBody {
            handle,
            shape: RenderShape::CapsuleY {
                half_height: hh,
                radius: rad,
            },
            material: mat,
            bound_radius: hh + rad + 0.02,
        });
    }

    (world, bodies)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    (s2 << 16) | s1
}

fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn encode_png_rgb(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let stride = width as usize * 3;
    let mut raw = Vec::with_capacity((stride + 1) * height as usize);
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * stride..(y + 1) * stride]);
    }

    let mut zlib = Vec::with_capacity(raw.len() + raw.len() / 65535 * 5 + 16);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut offset = 0usize;
    while offset < raw.len() {
        let end = (offset + 65535).min(raw.len());
        let len = (end - offset) as u16;
        let is_last = if end == raw.len() { 1u8 } else { 0u8 };
        zlib.push(is_last);
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..end]);
        offset = end;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8);
    ihdr.push(2);
    ihdr.push(0);
    ihdr.push(0);
    ihdr.push(0);
    write_chunk(&mut png, b"IHDR", &ihdr);
    write_chunk(&mut png, b"IDAT", &zlib);
    write_chunk(&mut png, b"IEND", &[]);
    png
}

fn camera_pose(frame: usize) -> (Vec3, Vec3) {
    let t = frame as f32 / (TOTAL_FRAMES.saturating_sub(1).max(1)) as f32;
    let angle = -0.34 + t * 0.56;
    let radius = 9.4 - t * 0.6;
    let cam_pos = Vec3::new(
        angle.sin() * radius + 0.35,
        3.15 + (t * PI).sin() * 0.45,
        angle.cos() * radius,
    );
    let target = Vec3::new(0.45, 1.35, -0.15);
    (cam_pos, target)
}

fn main() {
    let t0 = Instant::now();
    let out_arg = std::env::args().nth(1).unwrap_or_else(|| "showcase_out".to_string());
    let out_dir = Path::new(&out_arg);
    fs::create_dir_all(out_dir).expect("create output directory");
    let png_path = out_dir.join("bbe_real_physics_frame.png");
    let mp4_path = out_dir.join("bbe_real_physics_demo.mp4");

    let sun_dir = Vec3::new(0.58, 0.64, 0.50).normalize();
    let sun_color = Vec3::new(1.0, 0.94, 0.84);
    let sky = SkyMap::build(256, 128, sun_dir, 22.0);

    let (mut world, scene_bodies) = build_physics_scene();
    let mut snapshots: Vec<Vec<FrameBody>> = Vec::with_capacity(TOTAL_FRAMES);

    for _ in 0..TOTAL_FRAMES {
        let mut frame_bodies = Vec::with_capacity(scene_bodies.len());
        for sb in &scene_bodies {
            if let Some(tr) = world.body_transform(sb.handle) {
                frame_bodies.push(FrameBody {
                    pos: tr.position,
                    rot: tr.rotation,
                    inv_rot: tr.rotation.inverse(),
                    shape: sb.shape,
                    material: sb.material,
                    bound_radius: sb.bound_radius,
                });
            }
        }
        snapshots.push(frame_bodies);
        world.step(1.0 / FPS as f32);
    }

    let sim_ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "Simulated {} frames at {} Hz ({} dynamic Rapier3D bodies) in {:.2} ms",
        TOTAL_FRAMES,
        FPS,
        scene_bodies.len(),
        sim_ms
    );

    let (hero_cam, hero_target) = camera_pose(PEAK_FRAME);
    let mut hero_rgb = vec![0u8; HERO_W * HERO_H * 3];
    render_frame_rgb(
        HERO_W,
        HERO_H,
        2,
        hero_cam,
        hero_target,
        &snapshots[PEAK_FRAME],
        sun_dir,
        sun_color,
        &sky,
        &mut hero_rgb,
    );
    let png_bytes = encode_png_rgb(HERO_W as u32, HERO_H as u32, &hero_rgb);
    let mut png_file = File::create(&png_path).expect("create hero PNG");
    png_file.write_all(&png_bytes).expect("write hero PNG");
    println!(
        "Wrote {}x{} peak-impact frame #{} PNG ({} bytes) -> {}",
        HERO_W,
        HERO_H,
        PEAK_FRAME,
        png_bytes.len(),
        png_path.display()
    );

    let mut ffmpeg = Command::new("ffmpeg")
        .args([
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pixel_format",
            "rgb24",
            "-video_size",
            &format!("{VIDEO_W}x{VIDEO_H}"),
            "-framerate",
            &FPS.to_string(),
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-crf",
            "18",
            "-preset",
            "fast",
            "-movflags",
            "+faststart",
            mp4_path.to_str().expect("mp4 path utf8"),
        ])
        .stdin(Stdio::piped())
        .spawn()
        .expect("spawn ffmpeg");

    let mut stdin = ffmpeg.stdin.take().expect("open ffmpeg stdin");
    let mut frame_rgb = vec![0u8; VIDEO_W * VIDEO_H * 3];

    for (frame_idx, frame_bodies) in snapshots.iter().enumerate() {
        let (cam_pos, cam_target) = camera_pose(frame_idx);
        render_frame_rgb(
            VIDEO_W,
            VIDEO_H,
            1,
            cam_pos,
            cam_target,
            frame_bodies,
            sun_dir,
            sun_color,
            &sky,
            &mut frame_rgb,
        );
        stdin.write_all(&frame_rgb).expect("pipe frame to ffmpeg");
    }
    drop(stdin);
    let status = ffmpeg.wait().expect("wait ffmpeg");
    assert!(status.success(), "ffmpeg failed with status {status}");

    let mp4_size = fs::metadata(&mp4_path).expect("stat mp4").len();
    println!(
        "Rendered {} frames ({}x{} @ {}fps) MP4 ({} bytes) in {:.2}s -> {}",
        TOTAL_FRAMES,
        VIDEO_W,
        VIDEO_H,
        FPS,
        mp4_size,
        t0.elapsed().as_secs_f64(),
        mp4_path.display()
    );
}
