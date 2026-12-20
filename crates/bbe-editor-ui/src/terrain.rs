use crate::icons;
use crate::model::{NodeKind, Terrain3DProps, TerrainPreset};
use crate::studio::{BbeStudioUi, StudioAction};
use crate::theme::Palette;
use bbe_renderer::CpuMesh;
use egui::{
    Color32, CornerRadius, Frame, Margin, Rect, RichText, ScrollArea, Stroke, UiBuilder, vec2,
};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TerrainToolMode {
    Sculpt,
    Paint,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TerrainPaintLayer {
    Sand,
    Grass,
    Rock,
    Snow,
}

impl TerrainPaintLayer {
    pub fn all() -> [Self; 4] {
        [Self::Sand, Self::Grass, Self::Rock, Self::Snow]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Sand => "Sand",
            Self::Grass => "Grass",
            Self::Rock => "Rock",
            Self::Snow => "Snow",
        }
    }

    pub fn index(self) -> usize {
        match self {
            Self::Sand => 0,
            Self::Grass => 1,
            Self::Rock => 2,
            Self::Snow => 3,
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum TerrainBrushMode {
    Raise,
    Lower,
    Smooth,
    Flatten,
    Noise,
    Terrace,
}

impl TerrainBrushMode {
    pub fn all() -> [Self; 6] {
        [
            Self::Raise,
            Self::Lower,
            Self::Smooth,
            Self::Flatten,
            Self::Noise,
            Self::Terrace,
        ]
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Raise => "Raise",
            Self::Lower => "Lower",
            Self::Smooth => "Smooth",
            Self::Flatten => "Flatten",
            Self::Noise => "Noise",
            Self::Terrace => "Terrace",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Raise => icons::PLUS,
            Self::Lower => icons::MINUS,
            Self::Smooth => icons::WAVES,
            Self::Flatten => icons::SLIDERS_HORIZONTAL,
            Self::Noise => icons::SPARKLES,
            Self::Terrace => icons::LAYERS,
        }
    }
}

#[derive(Clone, Debug)]
pub struct TerrainToolState {
    pub tool_mode: TerrainToolMode,
    pub brush_mode: TerrainBrushMode,
    pub paint_layer: TerrainPaintLayer,
    pub brush_radius: f32,
    pub brush_strength: f32,
    pub flatten_target: f32,
    pub terrace_steps: u32,
    pub viewport_brush_enabled: bool,
    pub last_stroke_active: bool,
}

impl Default for TerrainToolState {
    fn default() -> Self {
        Self {
            tool_mode: TerrainToolMode::Sculpt,
            brush_mode: TerrainBrushMode::Raise,
            paint_layer: TerrainPaintLayer::Grass,
            brush_radius: 0.12,
            brush_strength: 0.45,
            flatten_target: 0.35,
            terrace_steps: 6,
            viewport_brush_enabled: true,
            last_stroke_active: false,
        }
    }
}

pub fn terrain_mesh_key(node_id: u32, revision: u64) -> String {
    format!("procedural://terrain/{node_id}#{revision}")
}

pub fn terrain_grid_res(resolution: u32) -> usize {
    resolution.clamp(9, 129) as usize
}

fn hash_2d(ix: i32, iz: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374_761_393)
        ^ (iz as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(2_246_822_519);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^= h >> 16;
    (h & 0x00FF_FFFF) as f32 / 16_777_215.0
}

fn value_noise_2d(x: f32, z: f32, seed: u32) -> f32 {
    let ix = x.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uz = fz * fz * (3.0 - 2.0 * fz);
    let a = hash_2d(ix, iz, seed);
    let b = hash_2d(ix + 1, iz, seed);
    let c = hash_2d(ix, iz + 1, seed);
    let d = hash_2d(ix + 1, iz + 1, seed);
    let ab = a + (b - a) * ux;
    let cd = c + (d - c) * ux;
    ab + (cd - ab) * uz
}

fn fbm_2d(x: f32, z: f32, seed: u32, octaves: u32, roughness: f32) -> f32 {
    let octs = octaves.clamp(1, 8);
    let gain = roughness.clamp(0.2, 0.8);
    let mut sum = 0.0_f32;
    let mut amp = 1.0_f32;
    let mut freq = 1.0_f32;
    let mut norm = 0.0_f32;
    for o in 0..octs {
        sum += value_noise_2d(x * freq, z * freq, seed.wrapping_add(o * 1013)) * amp;
        norm += amp;
        amp *= gain;
        freq *= 2.03;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

fn ridged_2d(x: f32, z: f32, seed: u32, octaves: u32, roughness: f32) -> f32 {
    let octs = octaves.clamp(1, 8);
    let gain = roughness.clamp(0.2, 0.8);
    let mut sum = 0.0_f32;
    let mut amp = 1.0_f32;
    let mut freq = 1.0_f32;
    let mut norm = 0.0_f32;
    for o in 0..octs {
        let n = value_noise_2d(x * freq, z * freq, seed.wrapping_add(o * 1597));
        let ridge = 1.0 - (n * 2.0 - 1.0).abs();
        sum += ridge * ridge * amp;
        norm += amp;
        amp *= gain;
        freq *= 2.07;
    }
    if norm > 0.0 { sum / norm } else { 0.0 }
}

pub fn generate_terrain_heights(props: &mut Terrain3DProps) {
    let res = terrain_grid_res(props.resolution);
    props.resolution = res as u32;
    let scale = props.noise_scale.clamp(0.25, 24.0);
    let seed = props.seed;
    let octaves = props.octaves.clamp(1, 8);
    let rough = props.roughness.clamp(0.2, 0.8);
    let mut heights = vec![0.0_f32; res * res];
    let inv = 1.0 / (res - 1) as f32;

    for rz in 0..res {
        let v = rz as f32 * inv;
        for rx in 0..res {
            let u = rx as f32 * inv;
            let nx = u * scale;
            let nz = v * scale;
            let h = match props.preset {
                TerrainPreset::Flat => 0.0,
                TerrainPreset::RollingHills => {
                    let base = fbm_2d(nx, nz, seed, octaves, rough);
                    (base * 0.85).clamp(0.0, 1.0)
                }
                TerrainPreset::Mountains => {
                    let r = ridged_2d(nx * 1.15, nz * 1.15, seed, octaves, rough);
                    let f = fbm_2d(nx * 0.6, nz * 0.6, seed.wrapping_add(77), octaves, rough);
                    (r * 0.78 + f * 0.22).powf(1.35).clamp(0.0, 1.0)
                }
                TerrainPreset::Canyon => {
                    let river_x = 0.5 + 0.16 * (v * std::f32::consts::TAU * 1.25).sin();
                    let dist = (u - river_x).abs();
                    let wall = ((dist - 0.09) / 0.16).clamp(0.0, 1.0);
                    let smooth_wall = wall * wall * (3.0 - 2.0 * wall);
                    let detail = fbm_2d(nx * 1.3, nz * 1.3, seed, octaves, rough);
                    let raw = 0.08 + smooth_wall * 0.68 + detail * 0.24;
                    let terraced = (raw * 7.0).floor() / 7.0;
                    (raw * 0.55 + terraced * 0.45).clamp(0.0, 1.0)
                }
                TerrainPreset::Island => {
                    let dx = (u - 0.5) * 2.0;
                    let dz = (v - 0.5) * 2.0;
                    let radial = (1.0 - (dx * dx + dz * dz).sqrt()).clamp(0.0, 1.0);
                    let falloff = radial * radial * (3.0 - 2.0 * radial);
                    let hills = fbm_2d(nx * 1.2, nz * 1.2, seed, octaves, rough);
                    (falloff * (0.35 + hills * 0.75)).clamp(0.0, 1.0)
                }
                TerrainPreset::Plateau => {
                    let base = fbm_2d(nx, nz, seed, octaves, rough);
                    let stepped = if base < 0.35 {
                        base * 0.5
                    } else if base < 0.62 {
                        0.175 + ((base - 0.35) / 0.27) * 0.55
                    } else {
                        0.725 + (base - 0.62) * 0.22
                    };
                    stepped.clamp(0.0, 1.0)
                }
            };
            heights[rz * res + rx] = h;
        }
    }

    props.heights = heights;
    if props.paint_weights.len() != res * res {
        props.paint_weights.clear();
    }
    props.sculpt_revision = props.sculpt_revision.wrapping_add(1);
}

pub fn ensure_terrain_heights(props: &Terrain3DProps) -> Vec<f32> {
    let res = terrain_grid_res(props.resolution);
    if props.heights.len() == res * res {
        return props.heights.clone();
    }
    let mut temp = props.clone();
    generate_terrain_heights(&mut temp);
    temp.heights
}

fn default_biome_weights(props: &Terrain3DProps, h_norm: f32, slope: f32) -> [f32; 4] {
    let sand_h = props.sand_height.clamp(0.0, 0.5);
    let snow_h = props.snow_height.clamp(0.4, 1.0);
    let rock_s = props.rock_slope.clamp(0.08, 0.85);

    let grass_t = if sand_h > 1e-4 {
        ((h_norm - sand_h * 0.5) / (sand_h * 0.85)).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let mut w_sand = 1.0 - grass_t;
    let mut w_grass = grass_t;

    let slope_t = ((slope - rock_s * 0.65) / (rock_s * 0.75).max(0.05)).clamp(0.0, 1.0);
    w_sand *= 1.0 - slope_t;
    w_grass *= 1.0 - slope_t;
    let mut w_rock = slope_t;

    let snow_t = ((h_norm - (snow_h - 0.12)) / 0.16).clamp(0.0, 1.0) * (1.0 - slope_t * 0.55);
    w_sand *= 1.0 - snow_t;
    w_grass *= 1.0 - snow_t;
    w_rock *= 1.0 - snow_t;
    let w_snow = snow_t;

    let sum = (w_sand + w_grass + w_rock + w_snow).max(1e-5);
    [w_sand / sum, w_grass / sum, w_rock / sum, w_snow / sum]
}

fn ensure_paint_weights_initialized(props: &mut Terrain3DProps) {
    let res = terrain_grid_res(props.resolution);
    if props.heights.len() != res * res {
        generate_terrain_heights(props);
    }
    if props.paint_weights.len() == res * res {
        return;
    }
    let sx = props.size_x.abs().max(2.0);
    let sz = props.size_z.abs().max(2.0);
    let sy = props.max_height.abs().max(0.1);
    let inv = 1.0 / (res - 1) as f32;
    let dx = sx * inv;
    let dz = sz * inv;
    let mut weights = Vec::with_capacity(res * res);
    for rz in 0..res {
        let zm = rz.saturating_sub(1);
        let zp = (rz + 1).min(res - 1);
        for rx in 0..res {
            let xm = rx.saturating_sub(1);
            let xp = (rx + 1).min(res - 1);
            let h_norm = props.heights[rz * res + rx].clamp(0.0, 1.0);
            let h_l = props.heights[rz * res + xm] * sy;
            let h_r = props.heights[rz * res + xp] * sy;
            let h_d = props.heights[zm * res + rx] * sy;
            let h_u = props.heights[zp * res + rx] * sy;
            let span_x = (xp - xm).max(1) as f32 * dx;
            let span_z = (zp - zm).max(1) as f32 * dz;
            let nx = (h_l - h_r) / span_x;
            let nz = (h_d - h_u) / span_z;
            let len = (nx * nx + 1.0 + nz * nz).sqrt();
            let slope = 1.0 - (1.0 / len).clamp(0.0, 1.0);
            weights.push(default_biome_weights(props, h_norm, slope));
        }
    }
    props.paint_weights = weights;
}

pub fn apply_terrain_paint_brush(
    props: &mut Terrain3DProps,
    u: f32,
    v: f32,
    layer: TerrainPaintLayer,
    radius: f32,
    strength: f32,
) -> bool {
    ensure_paint_weights_initialized(props);
    let res = terrain_grid_res(props.resolution);
    let r = radius.clamp(0.02, 0.5);
    let s = strength.clamp(0.05, 1.0);
    let cu = u.clamp(0.0, 1.0);
    let cv = v.clamp(0.0, 1.0);
    let inv = 1.0 / (res - 1) as f32;
    let target_idx = layer.index();
    let mut target = [0.0_f32; 4];
    target[target_idx] = 1.0;

    let mut modified = false;
    for rz in 0..res {
        let pz = rz as f32 * inv;
        let dz = pz - cv;
        if dz.abs() > r {
            continue;
        }
        for rx in 0..res {
            let px = rx as f32 * inv;
            let dx = px - cu;
            let d2 = dx * dx + dz * dz;
            if d2 >= r * r {
                continue;
            }
            let t = 1.0 - d2.sqrt() / r;
            let falloff = t * t * (3.0 - 2.0 * t);
            let blend = (falloff * s * 0.45).clamp(0.0, 1.0);
            let idx = rz * res + rx;
            let cur = props.paint_weights[idx];
            let mut next = [
                cur[0] + (target[0] - cur[0]) * blend,
                cur[1] + (target[1] - cur[1]) * blend,
                cur[2] + (target[2] - cur[2]) * blend,
                cur[3] + (target[3] - cur[3]) * blend,
            ];
            let sum = (next[0] + next[1] + next[2] + next[3]).max(1e-5);
            for w in &mut next {
                *w /= sum;
            }
            if (next[target_idx] - cur[target_idx]).abs() > 1e-5 {
                props.paint_weights[idx] = next;
                modified = true;
            }
        }
    }

    if modified {
        props.sculpt_revision = props.sculpt_revision.wrapping_add(1);
    }
    modified
}

pub fn apply_terrain_brush(
    props: &mut Terrain3DProps,
    u: f32,
    v: f32,
    mode: TerrainBrushMode,
    radius: f32,
    strength: f32,
    flatten_target: f32,
    terrace_steps: u32,
) -> bool {
    let res = terrain_grid_res(props.resolution);
    if props.heights.len() != res * res {
        generate_terrain_heights(props);
    }
    let r = radius.clamp(0.02, 0.5);
    let s = strength.clamp(0.02, 1.0);
    let cu = u.clamp(0.0, 1.0);
    let cv = v.clamp(0.0, 1.0);
    let inv = 1.0 / (res - 1) as f32;
    let prev = if mode == TerrainBrushMode::Smooth {
        props.heights.clone()
    } else {
        Vec::new()
    };

    let mut modified = false;
    let steps = terrace_steps.clamp(2, 16) as f32;
    let target = flatten_target.clamp(0.0, 1.0);

    for rz in 0..res {
        let pz = rz as f32 * inv;
        let dz = pz - cv;
        if dz.abs() > r {
            continue;
        }
        for rx in 0..res {
            let px = rx as f32 * inv;
            let dx = px - cu;
            let d2 = dx * dx + dz * dz;
            if d2 >= r * r {
                continue;
            }
            let t = 1.0 - d2.sqrt() / r;
            let falloff = t * t * (3.0 - 2.0 * t);
            let idx = rz * res + rx;
            let cur = props.heights[idx];
            let next = match mode {
                TerrainBrushMode::Raise => (cur + falloff * s * 0.08).clamp(0.0, 1.0),
                TerrainBrushMode::Lower => (cur - falloff * s * 0.08).clamp(0.0, 1.0),
                TerrainBrushMode::Flatten => cur + (target - cur) * (falloff * s * 0.35),
                TerrainBrushMode::Smooth => {
                    let mut acc = 0.0_f32;
                    let mut cnt = 0.0_f32;
                    for oz in -1_i32..=1 {
                        let nz = rz as i32 + oz;
                        if nz < 0 || nz >= res as i32 {
                            continue;
                        }
                        for ox in -1_i32..=1 {
                            let nx = rx as i32 + ox;
                            if nx < 0 || nx >= res as i32 {
                                continue;
                            }
                            acc += prev[nz as usize * res + nx as usize];
                            cnt += 1.0;
                        }
                    }
                    let avg = if cnt > 0.0 { acc / cnt } else { cur };
                    cur + (avg - cur) * (falloff * s * 0.65)
                }
                TerrainBrushMode::Noise => {
                    let n = value_noise_2d(
                        px * 18.0 + props.sculpt_revision as f32 * 0.07,
                        pz * 18.0,
                        props.seed.wrapping_add(313),
                    );
                    (cur + (n - 0.5) * falloff * s * 0.12).clamp(0.0, 1.0)
                }
                TerrainBrushMode::Terrace => {
                    let q = (cur * steps).round() / steps;
                    cur + (q - cur) * (falloff * s * 0.55)
                }
            };
            if (next - cur).abs() > 1e-6 {
                props.heights[idx] = next;
                modified = true;
            }
        }
    }

    if modified {
        props.sculpt_revision = props.sculpt_revision.wrapping_add(1);
    }
    modified
}

fn terrain_weighted_color(
    props: &Terrain3DProps,
    w: [f32; 4],
    u: f32,
    v: f32,
) -> [f32; 3] {
    let fine = value_noise_2d(u * 42.0, v * 42.0, props.seed.wrapping_add(911));
    let macro_n = value_noise_2d(u * 12.0, v * 12.0, props.seed.wrapping_add(173));
    let grain = 0.86 + 0.18 * fine + 0.10 * macro_n;
    let r = (props.sand_color[0] * w[0]
        + props.grass_color[0] * w[1]
        + props.rock_color[0] * w[2]
        + props.snow_color[0] * w[3])
        * grain;
    let g = (props.sand_color[1] * w[0]
        + props.grass_color[1] * w[1]
        + props.rock_color[1] * w[2]
        + props.snow_color[1] * w[3])
        * grain;
    let b = (props.sand_color[2] * w[0]
        + props.grass_color[2] * w[1]
        + props.rock_color[2] * w[2]
        + props.snow_color[2] * w[3])
        * grain;
    [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]
}

pub fn build_terrain_cpu_mesh(props: &Terrain3DProps) -> (CpuMesh, [f32; 3], [f32; 3]) {
    let res = terrain_grid_res(props.resolution);
    let heights = ensure_terrain_heights(props);
    let has_paint = props.paint_weights.len() == res * res;
    let sx = props.size_x.abs().max(2.0);
    let sz = props.size_z.abs().max(2.0);
    let sy = props.max_height.abs().max(0.1);
    let inv = 1.0 / (res - 1) as f32;
    let dx = sx * inv;
    let dz = sz * inv;

    let vcount = res * res;
    let mut positions = Vec::with_capacity(vcount);
    let mut normals = Vec::with_capacity(vcount);
    let mut uvs = Vec::with_capacity(vcount);
    let mut colors = Vec::with_capacity(vcount);

    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    let sample_y = |x: usize, z: usize| -> f32 {
        let h = heights[z * res + x];
        if h.is_finite() { h * sy } else { 0.0 }
    };

    for rz in 0..res {
        let v = rz as f32 * inv;
        let wz = (v - 0.5) * sz;
        let zm = rz.saturating_sub(1);
        let zp = (rz + 1).min(res - 1);
        for rx in 0..res {
            let u = rx as f32 * inv;
            let wx = (u - 0.5) * sx;
            let xm = rx.saturating_sub(1);
            let xp = (rx + 1).min(res - 1);

            let idx = rz * res + rx;
            let h_norm = heights[idx].clamp(0.0, 1.0);
            let wy = h_norm * sy;
            min_y = min_y.min(wy);
            max_y = max_y.max(wy);

            let h_l = sample_y(xm, rz);
            let h_r = sample_y(xp, rz);
            let h_d = sample_y(rx, zm);
            let h_u = sample_y(rx, zp);
            let span_x = (xp - xm).max(1) as f32 * dx;
            let span_z = (zp - zm).max(1) as f32 * dz;
            let nx = (h_l - h_r) / span_x;
            let nz = (h_d - h_u) / span_z;
            let len = (nx * nx + 1.0 + nz * nz).sqrt();
            let normal = [nx / len, 1.0 / len, nz / len];
            let slope = 1.0 - normal[1].clamp(0.0, 1.0);

            let weights = if has_paint {
                props.paint_weights[idx]
            } else {
                default_biome_weights(props, h_norm, slope)
            };

            positions.push([wx, wy, wz]);
            normals.push(normal);
            uvs.push([u * (sx * 0.125).max(1.0), v * (sz * 0.125).max(1.0)]);
            colors.push(terrain_weighted_color(props, weights, u, v));
        }
    }

    let cells = (res - 1) * (res - 1);
    let mut indices = Vec::with_capacity(cells * 6);
    for rz in 0..(res - 1) {
        for rx in 0..(res - 1) {
            let i00 = (rz * res + rx) as u32;
            let i10 = (rz * res + rx + 1) as u32;
            let i01 = ((rz + 1) * res + rx) as u32;
            let i11 = ((rz + 1) * res + rx + 1) as u32;
            indices.push(i00);
            indices.push(i01);
            indices.push(i10);
            indices.push(i10);
            indices.push(i01);
            indices.push(i11);
        }
    }

    let bmin = [-sx * 0.5, min_y.min(0.0), -sz * 0.5];
    let bmax = [sx * 0.5, max_y.max(0.1), sz * 0.5];
    let mesh = CpuMesh {
        positions,
        normals,
        uvs,
        colors,
        indices,
        ..CpuMesh::default()
    };
    (mesh, bmin, bmax)
}

fn color_edit_rgb(ui: &mut egui::Ui, label: &str, rgb: &mut [f32; 3]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(10.0).color(Palette::TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let mut c = Color32::from_rgb(
                (rgb[0].clamp(0.0, 1.0) * 255.0) as u8,
                (rgb[1].clamp(0.0, 1.0) * 255.0) as u8,
                (rgb[2].clamp(0.0, 1.0) * 255.0) as u8,
            );
            if ui.color_edit_button_srgba(&mut c).changed() {
                rgb[0] = c.r() as f32 / 255.0;
                rgb[1] = c.g() as f32 / 255.0;
                rgb[2] = c.b() as f32 / 255.0;
                changed = true;
            }
        });
    });
    changed
}

pub fn render_terrain_window(
    studio: &mut BbeStudioUi,
    ui: &mut egui::Ui,
    rect: Rect,
    actions: &mut Vec<StudioAction>,
) {
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        ui.shrink_clip_rect(rect);
        Frame::new()
            .fill(Palette::BG_PANEL)
            .stroke(Stroke::new(1.0_f32, Palette::BORDER))
            .corner_radius(CornerRadius::same(7))
            .inner_margin(Margin::same(6))
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                let terrains: Vec<(u32, String)> = studio
                    .scene
                    .nodes
                    .iter()
                    .filter(|n| n.kind == NodeKind::Terrain3D)
                    .map(|n| (n.id, n.name.clone()))
                    .collect();

                let active_terrain_id = studio
                    .selected_node_id
                    .filter(|id| {
                        studio
                            .scene
                            .node_by_id(*id)
                            .is_some_and(|n| n.kind == NodeKind::Terrain3D)
                    })
                    .or_else(|| terrains.first().map(|(id, _)| *id));

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} Terrain Editor", icons::MOUNTAIN))
                            .size(11.0)
                            .strong()
                            .color(Palette::TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let add_resp = ui.add(
                            egui::Button::new(RichText::new(icons::PLUS).size(11.0))
                                .fill(Palette::BG_SURFACE)
                                .stroke(Stroke::new(1.0_f32, Palette::BORDER))
                                .corner_radius(CornerRadius::same(4))
                                .min_size(vec2(22.0, 20.0)),
                        );
                        if add_resp.on_hover_text("Create Terrain3D").clicked() {
                            studio.push_undo();
                            let new_id = studio.scene.add_node(NodeKind::Terrain3D, None);
                            if let Some(node) = studio.scene.node_by_id_mut(new_id) {
                                generate_terrain_heights(&mut node.terrain);
                            }
                            studio.select_single_node(new_id);
                            studio.dirty = true;
                            studio.bump_scene_revision();
                            actions.push(StudioAction::FocusNode(new_id));
                        }
                    });
                });

                ui.add_space(4.0);

                let Some(tid) = active_terrain_id else {
                    ui.add_space(12.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("No Terrain3D in scene.")
                                .size(11.0)
                                .color(Palette::TEXT_MUTED),
                        );
                        ui.add_space(6.0);
                        if ui
                            .button(
                                RichText::new(format!("{} Create Terrain3D", icons::PLUS))
                                    .size(11.0),
                            )
                            .clicked()
                        {
                            studio.push_undo();
                            let new_id = studio.scene.add_node(NodeKind::Terrain3D, None);
                            if let Some(node) = studio.scene.node_by_id_mut(new_id) {
                                generate_terrain_heights(&mut node.terrain);
                            }
                            studio.select_single_node(new_id);
                            studio.dirty = true;
                            studio.bump_scene_revision();
                            actions.push(StudioAction::FocusNode(new_id));
                        }
                    });
                    return;
                };

                if terrains.len() > 1 {
                    let current_name = terrains
                        .iter()
                        .find(|(id, _)| *id == tid)
                        .map(|(_, n)| n.as_str())
                        .unwrap_or("Terrain3D");
                    egui::ComboBox::from_id_salt("bbe_terrain_selector")
                        .selected_text(current_name)
                        .width(ui.available_width())
                        .show_ui(ui, |ui| {
                            for (id, name) in &terrains {
                                if ui.selectable_label(*id == tid, name).clicked() {
                                    studio.select_single_node(*id);
                                }
                            }
                        });
                    ui.add_space(4.0);
                }

                ScrollArea::vertical()
                    .id_salt("bbe_terrain_panel_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut changed = false;
                        let mut regenerate = false;

                        let brush_on = studio.terrain_tool.viewport_brush_enabled;
                        let toggle_label = if brush_on {
                            format!("{} 3D Viewport Brush: ON", icons::MOUNTAIN)
                        } else {
                            format!("{} 3D Viewport Brush: OFF (Orbit)", icons::ORBIT)
                        };
                        let toggle_btn = egui::Button::new(
                            RichText::new(toggle_label).size(10.0).strong().color(
                                if brush_on {
                                    Palette::BG_DEEP
                                } else {
                                    Palette::TEXT_PRIMARY
                                },
                            ),
                        )
                        .fill(if brush_on {
                            Palette::ACCENT
                        } else {
                            Palette::BG_SURFACE
                        })
                        .stroke(Stroke::new(
                            1.0_f32,
                            if brush_on {
                                Palette::ACCENT
                            } else {
                                Palette::BORDER
                            },
                        ))
                        .corner_radius(CornerRadius::same(5))
                        .min_size(vec2(ui.available_width(), 24.0));
                        if ui.add(toggle_btn).clicked() {
                            studio.terrain_tool.viewport_brush_enabled = !brush_on;
                        }
                        ui.label(
                            RichText::new(if studio.terrain_tool.viewport_brush_enabled {
                                "Drag directly on the terrain in the 3D viewport."
                            } else {
                                "Brush paused so you can orbit and frame the terrain."
                            })
                            .size(9.0)
                            .color(Palette::TEXT_MUTED),
                        );

                        ui.add_space(6.0);
                        ui.horizontal(|ui| {
                            let is_sculpt = studio.terrain_tool.tool_mode == TerrainToolMode::Sculpt;
                            let half_w = ((ui.available_width() - 4.0) * 0.5).max(52.0);
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Sculpt").size(10.0).strong().color(
                                            if is_sculpt {
                                                Palette::TEXT_PRIMARY
                                            } else {
                                                Palette::TEXT_MUTED
                                            },
                                        ),
                                    )
                                    .fill(if is_sculpt {
                                        Palette::BG_ACTIVE
                                    } else {
                                        Palette::BG_SURFACE
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if is_sculpt {
                                            Palette::ACCENT
                                        } else {
                                            Palette::BORDER
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(vec2(half_w, 22.0)),
                                )
                                .clicked()
                            {
                                studio.terrain_tool.tool_mode = TerrainToolMode::Sculpt;
                                studio.terrain_tool.viewport_brush_enabled = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("Paint").size(10.0).strong().color(
                                            if !is_sculpt {
                                                Palette::TEXT_PRIMARY
                                            } else {
                                                Palette::TEXT_MUTED
                                            },
                                        ),
                                    )
                                    .fill(if !is_sculpt {
                                        Palette::BG_ACTIVE
                                    } else {
                                        Palette::BG_SURFACE
                                    })
                                    .stroke(Stroke::new(
                                        1.0_f32,
                                        if !is_sculpt {
                                            Palette::ACCENT
                                        } else {
                                            Palette::BORDER
                                        },
                                    ))
                                    .corner_radius(CornerRadius::same(4))
                                    .min_size(vec2(half_w, 22.0)),
                                )
                                .clicked()
                            {
                                studio.terrain_tool.tool_mode = TerrainToolMode::Paint;
                                studio.terrain_tool.viewport_brush_enabled = true;
                            }
                        });

                        ui.add_space(4.0);
                        if studio.terrain_tool.tool_mode == TerrainToolMode::Sculpt {
                            ui.label(
                                RichText::new("SCULPT BRUSH")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                for mode in TerrainBrushMode::all() {
                                    let active = studio.terrain_tool.brush_mode == mode;
                                    let resp = ui.add(
                                        egui::Button::new(
                                            RichText::new(format!("{} {}", mode.icon(), mode.label()))
                                                .size(9.5)
                                                .color(if active {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_MUTED
                                                }),
                                        )
                                        .fill(if active {
                                            Palette::BG_ACTIVE
                                        } else {
                                            Palette::BG_SURFACE
                                        })
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            if active {
                                                Palette::ACCENT
                                            } else {
                                                Palette::BORDER
                                            },
                                        ))
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(54.0, 22.0)),
                                    );
                                    if resp.clicked() {
                                        studio.terrain_tool.brush_mode = mode;
                                        studio.terrain_tool.viewport_brush_enabled = true;
                                    }
                                }
                            });
                        } else {
                            ui.label(
                                RichText::new("PAINT TEXTURE LAYER")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let layer_colors = studio
                                .scene
                                .node_by_id(tid)
                                .map(|n| {
                                    [
                                        n.terrain.sand_color,
                                        n.terrain.grass_color,
                                        n.terrain.rock_color,
                                        n.terrain.snow_color,
                                    ]
                                })
                                .unwrap_or([
                                    [0.76, 0.70, 0.52],
                                    [0.24, 0.48, 0.22],
                                    [0.42, 0.40, 0.38],
                                    [0.92, 0.94, 0.97],
                                ]);
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                for layer in TerrainPaintLayer::all() {
                                    let active = studio.terrain_tool.paint_layer == layer;
                                    let rgb = layer_colors[layer.index()];
                                    let swatch = Color32::from_rgb(
                                        (rgb[0].clamp(0.0, 1.0) * 255.0) as u8,
                                        (rgb[1].clamp(0.0, 1.0) * 255.0) as u8,
                                        (rgb[2].clamp(0.0, 1.0) * 255.0) as u8,
                                    );
                                    let resp = ui.add(
                                        egui::Button::new(
                                            RichText::new(layer.label()).size(9.5).color(
                                                if active {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_MUTED
                                                },
                                            ),
                                        )
                                        .fill(if active {
                                            Palette::BG_ACTIVE
                                        } else {
                                            Palette::BG_SURFACE
                                        })
                                        .stroke(Stroke::new(
                                            if active { 2.0_f32 } else { 1.0_f32 },
                                            if active { swatch } else { Palette::BORDER },
                                        ))
                                        .corner_radius(CornerRadius::same(4))
                                        .min_size(vec2(48.0, 24.0)),
                                    );
                                    if resp.clicked() {
                                        studio.terrain_tool.paint_layer = layer;
                                        studio.terrain_tool.viewport_brush_enabled = true;
                                    }
                                }
                            });
                            if ui
                                .small_button("Reset Painted Layers to Auto Biome")
                                .clicked()
                            {
                                if let Some(node) = studio.scene.node_by_id_mut(tid) {
                                    node.terrain.paint_weights.clear();
                                    node.terrain.sculpt_revision =
                                        node.terrain.sculpt_revision.wrapping_add(1);
                                    changed = true;
                                }
                            }
                        }

                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Radius").size(10.0).color(Palette::TEXT_MUTED));
                            ui.add(
                                egui::Slider::new(&mut studio.terrain_tool.brush_radius, 0.03..=0.4)
                                    .show_value(false),
                            );
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Strength").size(10.0).color(Palette::TEXT_MUTED));
                            ui.add(
                                egui::Slider::new(&mut studio.terrain_tool.brush_strength, 0.05..=1.0)
                                    .show_value(false),
                            );
                        });
                        if studio.terrain_tool.tool_mode == TerrainToolMode::Sculpt {
                            if studio.terrain_tool.brush_mode == TerrainBrushMode::Flatten {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Target").size(10.0).color(Palette::TEXT_MUTED),
                                    );
                                    ui.add(
                                        egui::Slider::new(
                                            &mut studio.terrain_tool.flatten_target,
                                            0.0..=1.0,
                                        )
                                        .show_value(true),
                                    );
                                });
                            } else if studio.terrain_tool.brush_mode == TerrainBrushMode::Terrace {
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Steps").size(10.0).color(Palette::TEXT_MUTED),
                                    );
                                    ui.add(egui::Slider::new(
                                        &mut studio.terrain_tool.terrace_steps,
                                        2..=14,
                                    ));
                                });
                            }
                        }

                        if let Some(node) = studio.scene.node_by_id_mut(tid) {
                            let res = terrain_grid_res(node.terrain.resolution);
                            if node.terrain.heights.len() != res * res {
                                generate_terrain_heights(&mut node.terrain);
                            }

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("TERRAIN COLLIDER")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            if ui
                                .checkbox(
                                    &mut node.terrain.collider_enabled,
                                    "Built-in Heightfield Collider",
                                )
                                .changed()
                            {
                                changed = true;
                            }
                            ui.label(
                                RichText::new(format!(
                                    "{res}x{res} heightfield · updates live on sculpt & save"
                                ))
                                .size(9.0)
                                .color(Palette::TEXT_MUTED),
                            );

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("GENERATOR PRESET")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = vec2(3.0, 3.0);
                                for preset in TerrainPreset::all() {
                                    let active = node.terrain.preset == preset;
                                    let resp = ui.add(
                                        egui::Button::new(
                                            RichText::new(preset.label()).size(9.5).color(
                                                if active {
                                                    Palette::TEXT_PRIMARY
                                                } else {
                                                    Palette::TEXT_MUTED
                                                },
                                            ),
                                        )
                                        .fill(if active {
                                            Palette::BG_ACTIVE
                                        } else {
                                            Palette::BG_SURFACE
                                        })
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            if active {
                                                Palette::ACCENT
                                            } else {
                                                Palette::BORDER
                                            },
                                        ))
                                        .corner_radius(CornerRadius::same(4)),
                                    );
                                    if resp.clicked() {
                                        node.terrain.preset = preset;
                                        regenerate = true;
                                    }
                                }
                            });

                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("Seed").size(10.0).color(Palette::TEXT_MUTED));
                                if ui
                                    .add(egui::DragValue::new(&mut node.terrain.seed).speed(1.0))
                                    .changed()
                                {
                                    regenerate = true;
                                }
                                if ui
                                    .button(RichText::new(icons::ROTATE_CW).size(10.0))
                                    .on_hover_text("Regenerate")
                                    .clicked()
                                {
                                    node.terrain.seed = node.terrain.seed.wrapping_add(1);
                                    regenerate = true;
                                }
                            });

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Scale").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut node.terrain.noise_scale)
                                            .speed(0.1)
                                            .range(0.5..=20.0),
                                    )
                                    .changed()
                                {
                                    regenerate = true;
                                }
                            });

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Size").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                let sx_c = ui
                                    .add(
                                        egui::DragValue::new(&mut node.terrain.size_x)
                                            .speed(1.0)
                                            .range(8.0..=512.0)
                                            .suffix("m"),
                                    )
                                    .changed();
                                let sz_c = ui
                                    .add(
                                        egui::DragValue::new(&mut node.terrain.size_z)
                                            .speed(1.0)
                                            .range(8.0..=512.0)
                                            .suffix("m"),
                                    )
                                    .changed();
                                if sx_c || sz_c {
                                    node.terrain.sculpt_revision =
                                        node.terrain.sculpt_revision.wrapping_add(1);
                                    changed = true;
                                }
                            });

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Height").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                if ui
                                    .add(
                                        egui::DragValue::new(&mut node.terrain.max_height)
                                            .speed(0.25)
                                            .range(1.0..=256.0)
                                            .suffix("m"),
                                    )
                                    .changed()
                                {
                                    node.terrain.sculpt_revision =
                                        node.terrain.sculpt_revision.wrapping_add(1);
                                    changed = true;
                                }
                            });

                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Grid").size(10.0).color(Palette::TEXT_MUTED),
                                );
                                for &grid_opt in &[33_u32, 65_u32, 97_u32, 129_u32] {
                                    let active = node.terrain.resolution == grid_opt;
                                    if ui
                                        .selectable_label(active, format!("{grid_opt}"))
                                        .clicked()
                                        && !active
                                    {
                                        node.terrain.resolution = grid_opt;
                                        regenerate = true;
                                    }
                                }
                            });

                            ui.add_space(6.0);
                            ui.label(
                                RichText::new("LAYER COLORS")
                                    .size(9.0)
                                    .strong()
                                    .color(Palette::TEXT_MUTED),
                            );
                            let mut biome_changed = false;
                            biome_changed |=
                                color_edit_rgb(ui, "Sand", &mut node.terrain.sand_color);
                            biome_changed |=
                                color_edit_rgb(ui, "Grass", &mut node.terrain.grass_color);
                            biome_changed |=
                                color_edit_rgb(ui, "Rock", &mut node.terrain.rock_color);
                            biome_changed |=
                                color_edit_rgb(ui, "Snow", &mut node.terrain.snow_color);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Snow Line")
                                        .size(10.0)
                                        .color(Palette::TEXT_MUTED),
                                );
                                if ui
                                    .add(
                                        egui::Slider::new(&mut node.terrain.snow_height, 0.4..=1.0)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    biome_changed = true;
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Rock Slope")
                                        .size(10.0)
                                        .color(Palette::TEXT_MUTED),
                                );
                                if ui
                                    .add(
                                        egui::Slider::new(&mut node.terrain.rock_slope, 0.08..=0.8)
                                            .show_value(false),
                                    )
                                    .changed()
                                {
                                    biome_changed = true;
                                }
                            });
                            if biome_changed {
                                node.terrain.sculpt_revision =
                                    node.terrain.sculpt_revision.wrapping_add(1);
                                changed = true;
                            }

                            if regenerate {
                                generate_terrain_heights(&mut node.terrain);
                                changed = true;
                            }
                        }

                        if changed {
                            studio.dirty = true;
                            studio.bump_scene_revision();
                        }
                    });
            });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terrain_generation_sculpt_paint_and_mesh_build_work() {
        let mut props = Terrain3DProps::default();
        props.resolution = 33;
        props.preset = TerrainPreset::Mountains;
        generate_terrain_heights(&mut props);
        assert_eq!(props.heights.len(), 33 * 33);
        assert!(props.collider_enabled);
        let rev0 = props.sculpt_revision;
        let center_before = props.heights[16 * 33 + 16];
        let changed = apply_terrain_brush(
            &mut props,
            0.5,
            0.5,
            TerrainBrushMode::Raise,
            0.2,
            1.0,
            0.5,
            6,
        );
        assert!(changed);
        assert!(props.sculpt_revision > rev0);
        assert!(props.heights[16 * 33 + 16] >= center_before);

        let rev1 = props.sculpt_revision;
        let painted = apply_terrain_paint_brush(
            &mut props,
            0.5,
            0.5,
            TerrainPaintLayer::Snow,
            0.25,
            1.0,
        );
        assert!(painted);
        assert!(props.sculpt_revision > rev1);
        assert_eq!(props.paint_weights.len(), 33 * 33);
        assert!(props.paint_weights[16 * 33 + 16][TerrainPaintLayer::Snow.index()] > 0.35);

        let (mesh, bmin, bmax) = build_terrain_cpu_mesh(&props);
        assert_eq!(mesh.positions.len(), 33 * 33);
        assert_eq!(mesh.normals.len(), 33 * 33);
        assert_eq!(mesh.uvs.len(), 33 * 33);
        assert_eq!(mesh.colors.len(), 33 * 33);
        assert_eq!(mesh.indices.len(), 32 * 32 * 6);
        assert!(bmax[0] > bmin[0] && bmax[2] > bmin[2]);
    }
}
