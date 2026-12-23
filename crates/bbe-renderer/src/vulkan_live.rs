use crate::csm::{CASCADE_COUNT, CsmConfig, CsmData};
use crate::egui_pass::EguiVulkanPass;
use crate::gi::{DfgLut, ShL2};
use crate::gizmo_mesh::{
    GIZMO_WGSL, GizmoPushConstants, GizmoUniform, GizmoVertex, build_rotate_gizmo_oriented,
    build_scale_gizmo_oriented, build_translate_gizmo_oriented,
};
use crate::mesh::{
    AttributeVertex, CpuMesh, LiveDecal, LiveFogVolume, LiveLight, LiveReflectionProbe, LiveSceneObject, LiveVolumetricCloudVolume, MaterialCullMode, PositionVertex,
    PrimitiveShape, SkinVertex, SplitMesh, euler_deg_to_quat_yxz, object_transform_matrices,
    srgb_to_linear_rgb,
};
use crate::pbr_shader::{
    DEBUG_LINE_WGSL, DEPTH_PREPASS_SKINNED_WGSL, DEPTH_PREPASS_WGSL, GRID_WGSL,
    LIVE_SHADOW_ALPHA_SKINNED_WGSL, LIVE_SHADOW_ALPHA_WGSL, LIVE_SHADOW_SKINNED_WGSL,
    LIVE_SHADOW_WGSL, OUTLINE_ALPHA_SKINNED_WGSL, OUTLINE_ALPHA_WGSL, OUTLINE_SKINNED_WGSL,
    OUTLINE_WGSL, PARTICLE_WGSL, PbrShaderKey, compose_pbr_wgsl,
};
use crate::shader::compile_wgsl_spirv;
use crate::texture_cache::{GpuTextureCache, SamplerFilter, SamplerKey, SamplerWrap, TextureColorSpace};
use crate::postfx_pass::{
    AO_BLUR_WGSL, AoUniform, BLOOM_DOWN_WGSL, BLOOM_UP_WGSL, BloomPassUniform, GTAO_WGSL,
    POSTFX_FAST_WGSL, POSTFX_WGSL, PostFxUniform, VOLUMETRIC_BLUR_WGSL, VOLUMETRIC_MARCH_WGSL,
    AE_HISTOGRAM_BINS, AE_LOG2_LUM_RANGE, AE_MIN_LOG2_LUM, AUTO_EXPOSURE_HISTOGRAM_WGSL,
    AutoExposurePushConstants, VolumetricUniform, compute_ev_from_log_luminance_histogram,
    is_srgb_format, select_ao_packed_format, select_bloom_hdr_format,
    select_hdr_format, select_sampled_depth_format, select_volumetric_format,
};
use crate::profiler::{BandwidthEstimateInput, FrameTimings, estimate_frame_bandwidth_bytes};
use crate::quirks::DeviceQuirks;
use crate::spatial_bvh::{AsyncSceneBvhBuilder, BvhEntry, CoarseOccluderGrid, SceneSpatialBvh};
use crate::skybox::{
    AtmosphereParams, AtmosphereUniform, MAX_REFL_PROBES, REFL_PROBE_OCT_MIPS, REFL_PROBE_OCT_SIZE,
    SKY_ENV_OCT_MIPS, SKY_ENV_OCT_SIZE, SKYBOX_LUT_WGSL, TRANSMITTANCE_LUT_HEIGHT,
    TRANSMITTANCE_LUT_WIDTH, TransmittanceLut, bake_atmosphere_sh,
    bake_reflection_probes_rgba16f_mips, bake_sky_octahedral_r11g11b10f_mips,
    bake_sky_octahedral_rgba16f_mips,
};
use crate::vulkan::{
    load_pipeline_cache, pick_pre_transform_for_live, pre_transform_physical_extent,
    pre_transform_rect_px, pre_transform_viewport, pre_transform_wgsl_mat2, save_pipeline_cache,
    select_depth_format, select_present_mode, select_present_mode_mobile,
};
use crate::{BackendKind, RenderBackend, RenderError, compile_wgsl};
use ash::vk;
use bbe_core::{Mat4, Quat, Vec3, Vec4};
use std::f32::consts::{PI, TAU};
use std::collections::{HashMap, HashSet};
use std::ffi::CStr;
use std::sync::Arc;
use std::time::Instant;

const SHADOW_SIZE: u32 = 2048;
const SKY_SH_SAMPLES: u32 = 256;
const FRAMES_IN_FLIGHT: usize = 2;
const TIMESTAMP_QUERIES_PER_FRAME: u32 = 16;
const GIZMO_MAX_VERTICES: usize = 4096;
const GIZMO_MAX_INDICES: usize = 16384;
const BLOOM_MIP_COUNT: usize = 4;
const BLOOM_UP_COUNT: usize = BLOOM_MIP_COUNT - 1;
const BLOOM_UP_SET_COUNT: usize = BLOOM_UP_COUNT + 1;
const BLOOM_PASS_SLOTS: usize = BLOOM_MIP_COUNT + BLOOM_UP_SET_COUNT;
const BLOOM_UBO_STRIDE: usize = 256;
const HDR_MIN_EXTENT: u32 = 64;
const INITIAL_MATERIAL_SLOTS: usize = 128;
const MATERIAL_SLOT_PAGE: usize = 128;
const MAX_MATERIAL_SLOTS: usize = 2048;
const MATERIAL_UBO_STRIDE: usize = 256;
const MAX_LIGHTS: usize = 64;
const MAX_REFLECTION_PROBES: usize = 8;
const MAX_FOG_VOLUMES: usize = 8;
const MAX_DECALS: usize = 8;
const LIGHT_TILE_COLS: usize = 16;
const LIGHT_TILE_ROWS: usize = 9;
const LIGHT_TILE_COUNT: usize = LIGHT_TILE_COLS * LIGHT_TILE_ROWS;
const LIGHT_TILE_PACKED: usize = LIGHT_TILE_COUNT / 2;
const LOCAL_SHADOW_ATLAS_SIZE: u32 = 2048;
const MAX_LOCAL_SHADOW_TILES: usize = 24;
const MAX_LOCAL_SHADOW_LIGHTS: usize = 4;
const PARTICLE_MAX_COUNT: usize = 4096;
const PARTICLE_MAX_VERTICES: usize = PARTICLE_MAX_COUNT * 4;
const PARTICLE_MAX_INDICES: usize = PARTICLE_MAX_COUNT * 6;
const DEBUG_LINE_MAX_VERTICES: usize = 65536;
const OUTLINE_VISIBLE_COLOR: [f32; 4] = [0.35, 0.90, 2.20, 1.0];
const OUTLINE_COLLIDER_COLOR: [f32; 4] = [0.25, 1.85, 0.55, 1.0];
pub const MAX_SKIN_JOINTS_PER_FRAME: usize = 4096;
const BONE_PALETTE_VEC4_CAPACITY: usize = MAX_SKIN_JOINTS_PER_FRAME * 3;

#[derive(Clone, Debug, PartialEq)]
pub struct SceneObjectMaterial {
    pub emission_color: [f32; 3],
    pub emission_strength: f32,
    pub albedo_tex_path: Option<String>,
    pub emission_tex_path: Option<String>,
    pub normal_path: Option<String>,
    pub orm_path: Option<String>,
    pub ao_path: Option<String>,
    pub ao_strength: f32,
    pub metallic_path: Option<String>,
    pub metallic_channel: u32,
    pub roughness_path: Option<String>,
    pub roughness_channel: u32,
    pub opacity: f32,
    pub alpha_mode: u32,
    pub alpha_cutoff: f32,
    pub cull_mode: MaterialCullMode,
    pub double_sided: bool,
    pub cast_shadows: bool,
    pub receive_shadows: bool,
    pub has_packed_ao: bool,
    pub texture_wrap_u: SamplerWrap,
    pub texture_wrap_v: SamplerWrap,
    pub texture_filter: SamplerFilter,
    pub uv_scale: [f32; 2],
    pub uv_offset: [f32; 2],
    pub normal_scale: f32,
    pub specular: f32,
    pub unshaded: bool,
    pub vertex_color_use_as_albedo: bool,
    pub base_color: [f32; 3],
    pub metallic: f32,
    pub roughness: f32,
    pub lod_bias: f32,
    pub clearcoat: f32,
    pub clearcoat_roughness: f32,
    pub subsurface: f32,
    pub transmission: f32,
    pub anisotropy: f32,
    pub foliage_wind_sway: f32,
    pub detail_scale: f32,
    pub detail_strength: f32,
}

impl Default for SceneObjectMaterial {
    fn default() -> Self {
        Self {
            emission_color: [0.0, 0.0, 0.0],
            emission_strength: 0.0,
            albedo_tex_path: None,
            emission_tex_path: None,
            normal_path: None,
            orm_path: None,
            ao_path: None,
            ao_strength: 1.0,
            metallic_path: None,
            metallic_channel: 2,
            roughness_path: None,
            roughness_channel: 1,
            opacity: 1.0,
            alpha_mode: 0,
            alpha_cutoff: 0.5,
            cull_mode: MaterialCullMode::Back,
            double_sided: false,
            cast_shadows: true,
            receive_shadows: true,
            has_packed_ao: false,
            texture_wrap_u: SamplerWrap::Repeat,
            texture_wrap_v: SamplerWrap::Repeat,
            texture_filter: SamplerFilter::Linear,
            uv_scale: [1.0, 1.0],
            uv_offset: [0.0, 0.0],
            normal_scale: 1.0,
            specular: 0.5,
            unshaded: false,
            vertex_color_use_as_albedo: false,
            base_color: [1.0, 1.0, 1.0],
            metallic: 0.05,
            roughness: 0.45,
            lod_bias: 1.0,
            clearcoat: 0.0,
            clearcoat_roughness: 0.1,
            subsurface: 0.0,
            transmission: 0.0,
            anisotropy: 0.0,
            foliage_wind_sway: 0.0,
            detail_scale: 8.0,
            detail_strength: 0.0,
        }
    }
}

pub const DEFAULT_CULL_MASK: u32 = 0x000F_FFFF;

pub fn format_material_diag_line(
    slot: usize,
    max_slots: usize,
    overflow: bool,
    mat: &SceneObjectMaterial,
    albedo_status: &str,
) -> String {
    format!(
        "[MAT_DIAG] slot={}/{} overflow={} albedo_path={} decode_upload={} base_color=[{:.3},{:.3},{:.3}] metallic={:.3} roughness={:.3}",
        slot,
        max_slots,
        overflow,
        mat.albedo_tex_path.as_deref().unwrap_or("<none>"),
        albedo_status,
        mat.base_color[0],
        mat.base_color[1],
        mat.base_color[2],
        mat.metallic,
        mat.roughness,
    )
}

pub fn compute_lod_bias_offset(lod_bias: f32) -> f32 {
    let clamped = lod_bias.clamp(0.001, 128.0);
    if (clamped - 1.0).abs() < 1e-6 {
        0.0
    } else {
        -clamped.log2()
    }
}

pub fn effective_alpha_and_opacity(
    base_opacity: f32,
    base_alpha_mode: u32,
    transparency: f32,
) -> (f32, u32) {
    let t = transparency.clamp(0.0, 1.0);
    let eff_opacity = (base_opacity.clamp(0.0, 1.0) * (1.0 - t)).clamp(0.0, 1.0);
    let mode = base_alpha_mode.min(2);
    let eff_mode = if t > 0.001 && mode == 0 { 2 } else { mode };
    (eff_opacity, eff_mode)
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PbrMaterialUniform {
    pub albedo_tint: [f32; 4],
    pub emission_color_strength: [f32; 4],
    pub tex_flags: [f32; 4],
    pub alpha_params: [f32; 4],
    pub ao_params: [f32; 4],
    pub uv_transform: [f32; 4],
    pub pbr_params: [f32; 4],
    pub channel_params: [f32; 4],
    pub surface_ext: [f32; 4],
    pub surface_ext2: [f32; 4],
}

impl Default for PbrMaterialUniform {
    fn default() -> Self {
        Self {
            albedo_tint: [1.0, 1.0, 1.0, 1.0],
            emission_color_strength: [0.0, 0.0, 0.0, 0.0],
            tex_flags: [0.0, 0.0, 0.0, 0.0],
            alpha_params: [1.0, 0.0, 0.5, 0.0],
            ao_params: [0.0, 1.0, 0.0, 0.0],
            uv_transform: [1.0, 1.0, 0.0, 0.0],
            pbr_params: [1.0, 0.5, 0.0, 0.0],
            channel_params: [2.0, 1.0, 0.0, 0.0],
            surface_ext: [0.0, 0.1, 0.0, 0.0],
            surface_ext2: [0.0, 0.0, 8.0, 0.0],
        }
    }
}

impl PbrMaterialUniform {
    pub fn from_material(
        mat: &SceneObjectMaterial,
        has_albedo_tex: bool,
        has_emission_tex: bool,
    ) -> Self {
        Self::from_material_complete(
            mat,
            has_albedo_tex,
            has_emission_tex,
            false,
            false,
            false,
            false,
            false,
        )
    }

    pub fn from_material_full(
        mat: &SceneObjectMaterial,
        has_albedo_tex: bool,
        has_emission_tex: bool,
        has_normal_tex: bool,
        has_orm_tex: bool,
    ) -> Self {
        Self::from_material_complete(
            mat,
            has_albedo_tex,
            has_emission_tex,
            has_normal_tex,
            has_orm_tex,
            false,
            false,
            false,
        )
    }

    pub fn from_material_with_ao(
        mat: &SceneObjectMaterial,
        has_albedo_tex: bool,
        has_emission_tex: bool,
        has_normal_tex: bool,
        has_orm_tex: bool,
        has_ao_tex: bool,
    ) -> Self {
        Self::from_material_complete(
            mat,
            has_albedo_tex,
            has_emission_tex,
            has_normal_tex,
            has_orm_tex,
            has_ao_tex,
            false,
            false,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn from_material_complete(
        mat: &SceneObjectMaterial,
        has_albedo_tex: bool,
        has_emission_tex: bool,
        has_normal_tex: bool,
        has_orm_tex: bool,
        has_ao_tex: bool,
        has_metallic_tex: bool,
        has_roughness_tex: bool,
    ) -> Self {
        let lin_emission = srgb_to_linear_rgb(mat.emission_color);
        Self {
            albedo_tint: [1.0, 1.0, 1.0, 1.0],
            emission_color_strength: [
                lin_emission[0],
                lin_emission[1],
                lin_emission[2],
                mat.emission_strength.max(0.0),
            ],
            tex_flags: [
                if has_albedo_tex { 1.0 } else { 0.0 },
                if has_emission_tex { 1.0 } else { 0.0 },
                if has_normal_tex { 1.0 } else { 0.0 },
                if has_orm_tex { 1.0 } else { 0.0 },
            ],
            alpha_params: [
                mat.opacity.clamp(0.0, 1.0),
                mat.alpha_mode.min(2) as f32,
                mat.alpha_cutoff.clamp(0.0, 1.0),
                if mat.has_packed_ao { 1.0 } else { 0.0 },
            ],
            ao_params: [
                if has_ao_tex { 1.0 } else { 0.0 },
                mat.ao_strength.clamp(0.0, 1.0),
                if has_metallic_tex { 1.0 } else { 0.0 },
                if has_roughness_tex { 1.0 } else { 0.0 },
            ],
            uv_transform: [
                mat.uv_scale[0],
                mat.uv_scale[1],
                mat.uv_offset[0],
                mat.uv_offset[1],
            ],
            pbr_params: [
                mat.normal_scale.clamp(0.0, 4.0),
                mat.specular.clamp(0.0, 1.0),
                if mat.unshaded { 1.0 } else { 0.0 },
                if mat.vertex_color_use_as_albedo { 1.0 } else { 0.0 },
            ],
            channel_params: [
                mat.metallic_channel.min(3) as f32,
                mat.roughness_channel.min(3) as f32,
                compute_lod_bias_offset(mat.lod_bias),
                0.0,
            ],
            surface_ext: [
                mat.clearcoat.clamp(0.0, 1.0),
                mat.clearcoat_roughness.clamp(0.04, 1.0),
                mat.subsurface.clamp(0.0, 1.0),
                mat.transmission.clamp(0.0, 1.0),
            ],
            surface_ext2: [
                mat.anisotropy.clamp(-1.0, 1.0),
                mat.foliage_wind_sway.clamp(0.0, 2.0),
                mat.detail_scale.clamp(1.0, 64.0),
                mat.detail_strength.clamp(0.0, 1.0),
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiveParticle {
    pub position: [f32; 3],
    pub size: f32,
    pub color: [f32; 4],
    pub rotation_rad: f32,
    pub uv_rect: [f32; 4],
}

impl Default for LiveParticle {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            size: 0.25,
            color: [1.0, 1.0, 1.0, 1.0],
            rotation_rad: 0.0,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
        }
    }
}

#[derive(Clone, Debug)]
pub struct DebugWireframeCollider {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub scale: [f32; 3],
    pub shape: u32,
    pub color: [f32; 4],
    pub custom_edges: Option<Arc<Vec<([f32; 3], [f32; 3])>>>,
}

impl PartialEq for DebugWireframeCollider {
    fn eq(&self, other: &Self) -> bool {
        self.position == other.position
            && self.rotation_deg == other.rotation_deg
            && self.scale == other.scale
            && self.shape == other.shape
            && self.color == other.color
            && match (&self.custom_edges, &other.custom_edges) {
                (None, None) => true,
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
                _ => false,
            }
    }
}

impl Default for DebugWireframeCollider {
    fn default() -> Self {
        Self {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            shape: 0,
            color: [0.2, 0.95, 0.45, 0.9],
            custom_edges: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct CustomPostFxPassSpec {
    pub name: String,
    pub wgsl: String,
    pub enabled: bool,
    pub params: [f32; 16],
}

impl Default for CustomPostFxPassSpec {
    fn default() -> Self {
        Self {
            name: String::new(),
            wgsl: String::new(),
            enabled: false,
            params: [0.0; 16],
        }
    }
}

pub const CUSTOM_POSTFX_PASSTHROUGH_STUB: &str = "fn postfx_main(uv: vec2<f32>) -> vec4<f32> {
    return sample_scene(uv);
}
";

pub const CUSTOM_POSTFX_API_DOCS: &str = concat!(
"=== BLUDOSBITTEN ENGINE: CUSTOM POST-PROCESSING SHADER API (WGSL) ===
",
"
",
"1. ENTRY POINT (STANDARD MODE)
",
"   Implement this function to transform every screen pixel:
",
"     fn postfx_main(uv: vec2<f32>) -> vec4<f32>
",
"   - uv is in [0.0, 1.0] (top-left = (0,0), bottom-right = (1,1)).
",
"   - Return vec4<f32>(r, g, b, 1.0) in display color space.
",
"
",
"2. BUILT-IN HELPER FUNCTIONS
",
"   sample_scene(uv: vec2<f32>) -> vec4<f32>
",
"     Bilinearly samples the current rendered frame (auto-clamped to [0,1]).
",
"   sample_depth(uv: vec2<f32>) -> f32
",
"     Reads raw hardware depth buffer value at uv in [0.0, 1.0].
",
"   linearize_depth(raw_depth: f32) -> f32
",
"     Converts raw depth to linear view-space distance in world units.
",
"   sample_normal(uv: vec2<f32>) -> vec3<f32>
",
"     Reconstructs approximate view-space surface normal from depth.
",
"   screen_luma(rgb: vec3<f32>) -> f32
",
"     Returns Rec.709 perceptual luminance.
",
"   hash12(p: vec2<f32>) -> f32
",
"     Fast deterministic [0,1] hash for grain, dithering, and noise.
",
"
",
"3. UNIFORM STRUCT: u_fx
",
"   u_fx.time_info  = vec4<f32>(time_sec, dt_sec, near_clip, far_clip)
",
"   u_fx.resolution = vec4<f32>(width_px, height_px, 1.0/width, 1.0/height)
",
"   u_fx.params0    = vec4<f32>(param[0],  param[1],  param[2],  param[3])
",
"   u_fx.params1    = vec4<f32>(param[4],  param[5],  param[6],  param[7])
",
"   u_fx.params2    = vec4<f32>(param[8],  param[9],  param[10], param[11])
",
"   u_fx.params3    = vec4<f32>(param[12], param[13], param[14], param[15])
",
"
",
"4. DECLARING CUSTOM NAMED SLIDERS IN PROPERTIES
",
"   Add header lines at the top of your WGSL to expose custom labeled
",
"   sliders directly in the Environment -> Post-Process Properties panel:
",
"     ", "/", "/ @param <slot 0..15> <Label> <default> <min> <max>
",
"   Example:
",
"     ", "/", "/ @param 0 Distortion 0.35 0.0 1.2
",
"     ", "/", "/ @param 1 Vignette 0.50 0.0 1.0
",
"   Read slot 0 via u_fx.params0.x, slot 1 via u_fx.params0.y, etc.
",
"
",
"5. RAW BINDINGS (GROUP 0)
",
"   @group(0) @binding(0) var t_scene: texture_2d<f32>;
",
"   @group(0) @binding(1) var s_linear: sampler;
",
"   @group(0) @binding(2) var t_depth: texture_2d<f32>;
",
"   @group(0) @binding(3) var<uniform> u_fx: CustomPostFxUniform;
",
"
",
"6. ADVANCED FULL-SHADER MODE (100% FREEDOM)
",
"   If your code defines BOTH @vertex fn vs_custom_postfx(...) and
",
"   @fragment fn fs_custom_postfx(...), the engine compiles your file
",
"   verbatim with zero wrapper injection.
",
"
",
"7. WGSL / NAGA RULES (IMPORTANT FOR AI & MANUAL CODING)
",
"   - Always write float literals with decimals (1.0, not 1).
",
"   - Always specify vector types explicitly: vec2<f32>, vec3<f32>, vec4<f32>.
",
"   - Guard pow(max(x, 0.0001), y), sqrt(max(x, 0.0)), and divisions.
",
"   - Multiple custom passes chain automatically in list order."
);

const CUSTOM_POSTFX_COPY_WGSL: &str = r#"
struct CustomPostFxUniform {
    time_info: vec4<f32>,
    resolution: vec4<f32>,
    params0: vec4<f32>,
    params1: vec4<f32>,
    params2: vec4<f32>,
    params3: vec4<f32>,
    camera_info: vec4<f32>,
};

@group(0) @binding(0)
var t_scene: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var t_depth: texture_2d<f32>;

@group(0) @binding(3)
var<uniform> u_fx: CustomPostFxUniform;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_custom_postfx(@builtin(vertex_index) vid: u32) -> VsOut {
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = verts[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}

@fragment
fn fs_custom_postfx(in: VsOut) -> @location(0) vec4<f32> {
    return textureSample(t_scene, s_linear, clamp(in.uv, vec2<f32>(0.0), vec2<f32>(1.0)));
}
"#;

#[repr(C)]
#[derive(Copy, Clone, Debug, Default)]
struct CustomPostFxUniform {
    time_info: [f32; 4],
    resolution: [f32; 4],
    params0: [f32; 4],
    params1: [f32; 4],
    params2: [f32; 4],
    params3: [f32; 4],
    camera_info: [f32; 4],
}

pub fn wrap_custom_postfx_wgsl(user_code: &str) -> String {
    if user_code.contains("@vertex") && user_code.contains("@fragment") {
        return user_code.to_string();
    }
    format!(
        r#"
struct CustomPostFxUniform {{
    time_info: vec4<f32>,
    resolution: vec4<f32>,
    params0: vec4<f32>,
    params1: vec4<f32>,
    params2: vec4<f32>,
    params3: vec4<f32>,
    camera_info: vec4<f32>,
}};

@group(0) @binding(0)
var t_scene: texture_2d<f32>;

@group(0) @binding(1)
var s_linear: sampler;

@group(0) @binding(2)
var t_depth: texture_2d<f32>;

@group(0) @binding(3)
var<uniform> u_fx: CustomPostFxUniform;

struct VsOut {{
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}};

@vertex
fn vs_custom_postfx(@builtin(vertex_index) vid: u32) -> VsOut {{
    var verts = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0)
    );
    let p = verts[vid];
    var out: VsOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    return out;
}}

fn sample_scene(uv: vec2<f32>) -> vec4<f32> {{
    return textureSample(t_scene, s_linear, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)));
}}

fn sample_depth(uv: vec2<f32>) -> f32 {{
    let dims = vec2<f32>(textureDimensions(t_depth));
    let max_c = max(vec2<i32>(dims) - vec2<i32>(1, 1), vec2<i32>(0, 0));
    let c = clamp(vec2<i32>(clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)) * dims), vec2<i32>(0, 0), max_c);
    return textureLoad(t_depth, c, 0).r;
}}

fn linearize_depth(raw_depth: f32) -> f32 {{
    let d = clamp(raw_depth, 0.0, 1.0);
    if (u_fx.camera_info.x > 0.5) {{
        let n_o = u_fx.time_info.z;
        let f_o = max(u_fx.time_info.w, n_o + 0.1);
        return mix(f_o, n_o, d);
    }}
    let n = max(u_fx.time_info.z, 0.01);
    let f = max(u_fx.time_info.w, n + 0.1);
    return (n * f) / max(n + d * (f - n), 1e-4);
}}

fn screen_luma(rgb: vec3<f32>) -> f32 {{
    return dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
}}

fn hash12(p: vec2<f32>) -> f32 {{
    var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
    p3 = p3 + vec3<f32>(dot(p3, vec3<f32>(p3.y, p3.z, p3.x) + vec3<f32>(33.33)));
    return fract((p3.x + p3.y) * p3.z);
}}

fn sample_normal(uv: vec2<f32>) -> vec3<f32> {{
    let px = max(u_fx.resolution.zw, vec2<f32>(1e-4, 1e-4));
    let dc = linearize_depth(sample_depth(uv));
    let dx = linearize_depth(sample_depth(uv + vec2<f32>(px.x, 0.0))) - dc;
    let dy = linearize_depth(sample_depth(uv + vec2<f32>(0.0, px.y))) - dc;
    let scale = max(dc * 0.004, 0.001);
    return normalize(vec3<f32>(-dx, -dy, scale));
}}

{user_code}

@fragment
fn fs_custom_postfx(in: VsOut) -> @location(0) vec4<f32> {{
    return postfx_main(in.uv);
}}
"#
    )
}

pub fn compute_dynamic_ubo_stride(struct_size: usize, min_alignment: u64) -> usize {
    let align = (min_alignment as usize).max(1);
    let size = struct_size.max(1);
    size.div_ceil(align) * align
}

pub fn validate_custom_postfx_wgsl(
    spec: &CustomPostFxPassSpec,
) -> Result<crate::CompiledShader, String> {
    let wrapped = wrap_custom_postfx_wgsl(&spec.wgsl);
    compile_wgsl(&wrapped, "vs_custom_postfx", "fs_custom_postfx")
        .map_err(|e| format!("{:?}", e))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaytestCameraOverride {
    pub position: [f32; 3],
    pub rotation_deg: [f32; 3],
    pub fov_deg: f32,
    pub near_clip: f32,
    pub far_clip: f32,
    pub cull_mask: u32,
    pub orthographic: bool,
    pub ortho_size: f32,
    pub clear_color: Option<[f32; 3]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveVolumetricFogParams {
    pub enabled: bool,
    pub preset: u32,
    pub density: f32,
    pub anisotropy: f32,
    pub shaft_intensity: f32,
    pub max_distance: f32,
    pub height_falloff: f32,
    pub color: [f32; 3],
    pub cloud_god_rays: bool,
    pub cloud_god_ray_strength: f32,
}

impl Default for LiveVolumetricFogParams {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: 1,
            density: 0.042,
            anisotropy: 0.74,
            shaft_intensity: 1.35,
            max_distance: 42.0,
            height_falloff: 0.10,
            color: [0.88, 0.92, 0.98],
            cloud_god_rays: true,
            cloud_god_ray_strength: 1.0,
        }
    }
}

impl LiveVolumetricFogParams {
    pub fn step_count(&self) -> u32 {
        match self.preset {
            0 => 12,
            1 => 16,
            2 => 24,
            3 => 32,
            _ => 20,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LiveVolumetricCloudsParams {
    pub enabled: bool,
    pub preset: u32,
    pub coverage: f32,
    pub density: f32,
    pub base_altitude: f32,
    pub thickness: f32,
    pub scale: f32,
    pub wind_speed: f32,
    pub object_interaction: f32,
    pub silver_lining: f32,
    pub color: [f32; 3],
}

impl Default for LiveVolumetricCloudsParams {
    fn default() -> Self {
        Self {
            enabled: false,
            preset: 0,
            coverage: 0.54,
            density: 1.15,
            base_altitude: 10.0,
            thickness: 14.0,
            scale: 0.065,
            wind_speed: 1.6,
            object_interaction: 1.0,
            silver_lining: 0.85,
            color: [0.96, 0.97, 1.0],
        }
    }
}

#[derive(Clone, Debug)]
pub struct LiveSceneParams {
    pub time_of_day_hours: f32,
    pub turbidity: f32,
    pub exposure: f32,
    pub sky_mode: u32,
    pub sun_enabled: bool,
    pub sun_intensity: f32,
    pub sun_color: [f32; 3],
    pub fog_enabled: bool,
    pub fog_color: [f32; 3],
    pub fog_density: f32,
    pub cast_shadows: bool,
    pub camera_yaw: f32,
    pub camera_pitch: f32,
    pub camera_dist: f32,
    pub camera_target: [f32; 3],
    pub gizmo_mode: u32,
    pub active_gizmo_axis: u32,
    pub selected_node_id: Option<u64>,
    pub selected_origin: Option<[f32; 3]>,
    pub selected_ids: Vec<u64>,
    pub highlight_selected: bool,
    pub selected_has_collider: bool,
    pub sun_angle_deg: f32,
    pub atmosphere_density: f32,
    pub is_ortho: bool,
    pub shading_mode: u32,
    pub snap_enabled: bool,
    pub tonemap_mode: u32,
    pub pp_exposure: f32,
    pub contrast: f32,
    pub saturation: f32,
    pub vignette_intensity: f32,
    pub vignette_smoothness: f32,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub bloom_quality: u8,
    pub bloom_radius: f32,
    pub auto_exposure_enabled: bool,
    pub auto_exposure_min_ev: f32,
    pub auto_exposure_max_ev: f32,
    pub auto_exposure_speed: f32,
    pub auto_exposure_reset_seq: u64,
    pub ao_intensity: f32,
    pub ao_radius: f32,
    pub ao_bias: f32,
    pub ao_power: f32,
    pub grain_intensity: f32,
    pub temperature: f32,
    pub tint: f32,
    pub chromatic_intensity: f32,
    pub sharpen_strength: f32,
    pub dof_focus_dist: f32,
    pub dof_aperture: f32,
    pub motion_blur_intensity: f32,
    pub motion_blur_shutter: f32,
    pub gi_intensity: f32,
    pub gi_radius: f32,
    pub gi_ray_steps: u32,
    pub gi_bounce_saturation: f32,
    pub gi_specular_intensity: f32,
    pub gi_sky_fallback: f32,
    pub env_gi: crate::gi::LiveGlobalIlluminationParams,
    pub lens_distortion: f32,
    pub chroma_start_offset: f32,
    pub vignette_roundness: f32,
    pub vignette_color: [f32; 3],
    pub grain_size: f32,
    pub dof_max_blur: f32,
    pub flare_intensity: f32,
    pub flare_threshold: f32,
    pub vibrance: f32,
    pub grade_gamma: [f32; 3],
    pub grade_gain: [f32; 3],
    pub grade_offset: [f32; 3],
    pub grade_shadows: f32,
    pub grade_midtones: f32,
    pub grade_highlights: f32,
    pub aces_slope: f32,
    pub aces_toe: f32,
    pub aces_shoulder: f32,
    pub aces_black_clip: f32,
    pub aces_white_clip: f32,
    pub show_grid: bool,
    pub active_camera_override: Option<PlaytestCameraOverride>,
    pub viewport_rect_px: Option<[f32; 4]>,
    pub objects: Vec<LiveSceneObject>,
    pub custom_meshes: HashMap<String, Arc<CpuMesh>>,
    pub custom_meshes_version: u64,
    pub object_materials: HashMap<u64, SceneObjectMaterial>,
    pub object_overlay_materials: HashMap<u64, SceneObjectMaterial>,
    pub lights: Vec<LiveLight>,
    pub reflection_probes: Vec<LiveReflectionProbe>,
    pub fog_volumes: Vec<LiveFogVolume>,
    pub decals: Vec<LiveDecal>,
    pub camera_fov_deg: f32,
    pub camera_near: f32,
    pub camera_far: f32,
    pub camera_cull_mask: u32,
    pub focus_target_goal: Option<[f32; 3]>,
    pub focus_distance_goal: Option<f32>,
    pub focus_yaw_goal: Option<f32>,
    pub focus_pitch_goal: Option<f32>,
    pub camera_locked_to_selection: bool,
    pub focus_lerp_speed: f32,
    pub render_scale: f32,
    pub ao_resolution_scale: f32,
    pub volumetric_resolution_scale: f32,
    pub shadow_bias: f32,
    pub shadow_distance: f32,
    pub shadow_resolution: u32,
    pub soft_shadows: bool,
    pub gizmo_rotation_deg: [f32; 3],
    pub particles: Vec<LiveParticle>,
    pub particle_additive: bool,
    pub particle_flipbook_texture: Option<String>,
    pub collider_wireframes: Vec<DebugWireframeCollider>,
    pub show_collider_wireframes: bool,
    pub custom_postfx: Vec<CustomPostFxPassSpec>,
    pub texture_cache_budget_mb: u32,
    pub max_lights: u32,
    pub max_draw_distance: f32,
    pub global_lod_bias: f32,
    pub vsync_mailbox: bool,
    pub ui_pixels_per_point: f32,
    pub gpu_profiler_enabled: bool,
    pub playtest_foreground: bool,
    pub scene_revision: u64,
    pub volumetric_fog: LiveVolumetricFogParams,
    pub volumetric_clouds: LiveVolumetricCloudsParams,
    pub volumetric_cloud_volumes: Vec<LiveVolumetricCloudVolume>,
    pub cloud_wind_dir: [f32; 2],
    pub cloud_wind_vertical_speed: [f32; 2],
    pub cloud_drift_phase: [f32; 4],
    pub wind_jet_pos_force: [f32; 4],
    pub wind_jet_dir_carve: [f32; 4],
    pub wind_jet_box_extents: [f32; 4],
    pub wind_jet_inv_rot: [f32; 4],
    pub wind_jet_gust_mod: f32,
    pub skin_palettes: HashMap<u32, Vec<[f32; 4]>>,
    pub skin_palettes_version: u64,
}

impl PartialEq for LiveSceneParams {
    fn eq(&self, other: &Self) -> bool {
        self.time_of_day_hours == other.time_of_day_hours
            && self.turbidity == other.turbidity
            && self.exposure == other.exposure
            && self.sky_mode == other.sky_mode
            && self.sun_enabled == other.sun_enabled
            && self.sun_intensity == other.sun_intensity
            && self.sun_color == other.sun_color
            && self.fog_enabled == other.fog_enabled
            && self.fog_color == other.fog_color
            && self.fog_density == other.fog_density
            && self.cast_shadows == other.cast_shadows
            && self.camera_yaw == other.camera_yaw
            && self.camera_pitch == other.camera_pitch
            && self.camera_dist == other.camera_dist
            && self.camera_target == other.camera_target
            && self.gizmo_mode == other.gizmo_mode
            && self.active_gizmo_axis == other.active_gizmo_axis
            && self.selected_node_id == other.selected_node_id
            && self.selected_origin == other.selected_origin
            && self.selected_ids == other.selected_ids
            && self.highlight_selected == other.highlight_selected
            && self.selected_has_collider == other.selected_has_collider
            && self.sun_angle_deg == other.sun_angle_deg
            && self.atmosphere_density == other.atmosphere_density
            && self.is_ortho == other.is_ortho
            && self.shading_mode == other.shading_mode
            && self.snap_enabled == other.snap_enabled
            && self.tonemap_mode == other.tonemap_mode
            && self.pp_exposure == other.pp_exposure
            && self.contrast == other.contrast
            && self.saturation == other.saturation
            && self.vignette_intensity == other.vignette_intensity
            && self.vignette_smoothness == other.vignette_smoothness
            && self.bloom_intensity == other.bloom_intensity
            && self.bloom_threshold == other.bloom_threshold
            && self.bloom_quality == other.bloom_quality
            && self.bloom_radius == other.bloom_radius
            && self.auto_exposure_enabled == other.auto_exposure_enabled
            && self.auto_exposure_min_ev == other.auto_exposure_min_ev
            && self.auto_exposure_max_ev == other.auto_exposure_max_ev
            && self.auto_exposure_speed == other.auto_exposure_speed
            && self.auto_exposure_reset_seq == other.auto_exposure_reset_seq
            && self.ao_intensity == other.ao_intensity
            && self.ao_radius == other.ao_radius
            && self.ao_bias == other.ao_bias
            && self.ao_power == other.ao_power
            && self.grain_intensity == other.grain_intensity
            && self.temperature == other.temperature
            && self.tint == other.tint
            && self.chromatic_intensity == other.chromatic_intensity
            && self.sharpen_strength == other.sharpen_strength
            && self.dof_focus_dist == other.dof_focus_dist
            && self.dof_aperture == other.dof_aperture
            && self.motion_blur_intensity == other.motion_blur_intensity
            && self.motion_blur_shutter == other.motion_blur_shutter
            && self.gi_intensity == other.gi_intensity
            && self.gi_radius == other.gi_radius
            && self.gi_ray_steps == other.gi_ray_steps
            && self.gi_bounce_saturation == other.gi_bounce_saturation
            && self.gi_specular_intensity == other.gi_specular_intensity
            && self.gi_sky_fallback == other.gi_sky_fallback
            && self.env_gi == other.env_gi
            && self.lens_distortion == other.lens_distortion
            && self.chroma_start_offset == other.chroma_start_offset
            && self.vignette_roundness == other.vignette_roundness
            && self.vignette_color == other.vignette_color
            && self.grain_size == other.grain_size
            && self.dof_max_blur == other.dof_max_blur
            && self.flare_intensity == other.flare_intensity
            && self.flare_threshold == other.flare_threshold
            && self.vibrance == other.vibrance
            && self.grade_gamma == other.grade_gamma
            && self.grade_gain == other.grade_gain
            && self.grade_offset == other.grade_offset
            && self.grade_shadows == other.grade_shadows
            && self.grade_midtones == other.grade_midtones
            && self.grade_highlights == other.grade_highlights
            && self.aces_slope == other.aces_slope
            && self.aces_toe == other.aces_toe
            && self.aces_shoulder == other.aces_shoulder
            && self.aces_black_clip == other.aces_black_clip
            && self.aces_white_clip == other.aces_white_clip
            && self.show_grid == other.show_grid
            && self.active_camera_override == other.active_camera_override
            && self.viewport_rect_px == other.viewport_rect_px
            && self.objects == other.objects
            && self.custom_meshes_version == other.custom_meshes_version
            && self.custom_meshes.len() == other.custom_meshes.len()
            && self
                .custom_meshes
                .iter()
                .all(|(k, v)| other.custom_meshes.get(k).is_some_and(|ov| Arc::ptr_eq(v, ov)))
            && self.object_materials == other.object_materials
            && self.object_overlay_materials == other.object_overlay_materials
            && self.lights == other.lights
            && self.reflection_probes == other.reflection_probes
            && self.fog_volumes == other.fog_volumes
            && self.decals == other.decals
            && self.camera_fov_deg == other.camera_fov_deg
            && self.camera_near == other.camera_near
            && self.camera_far == other.camera_far
            && self.camera_cull_mask == other.camera_cull_mask
            && self.focus_target_goal == other.focus_target_goal
            && self.focus_distance_goal == other.focus_distance_goal
            && self.focus_yaw_goal == other.focus_yaw_goal
            && self.focus_pitch_goal == other.focus_pitch_goal
            && self.camera_locked_to_selection == other.camera_locked_to_selection
            && self.focus_lerp_speed == other.focus_lerp_speed
            && self.render_scale == other.render_scale
            && self.ao_resolution_scale == other.ao_resolution_scale
            && self.volumetric_resolution_scale == other.volumetric_resolution_scale
            && self.shadow_bias == other.shadow_bias
            && self.shadow_distance == other.shadow_distance
            && self.shadow_resolution == other.shadow_resolution
            && self.soft_shadows == other.soft_shadows
            && self.gizmo_rotation_deg == other.gizmo_rotation_deg
            && self.particles == other.particles
            && self.particle_additive == other.particle_additive
            && self.particle_flipbook_texture == other.particle_flipbook_texture
            && self.collider_wireframes == other.collider_wireframes
            && self.show_collider_wireframes == other.show_collider_wireframes
            && self.custom_postfx == other.custom_postfx
            && self.texture_cache_budget_mb == other.texture_cache_budget_mb
            && self.max_lights == other.max_lights
            && self.max_draw_distance == other.max_draw_distance
            && self.global_lod_bias == other.global_lod_bias
            && self.vsync_mailbox == other.vsync_mailbox
            && self.ui_pixels_per_point == other.ui_pixels_per_point
            && self.playtest_foreground == other.playtest_foreground
            && self.scene_revision == other.scene_revision
            && self.volumetric_fog == other.volumetric_fog
            && self.volumetric_clouds == other.volumetric_clouds
            && self.volumetric_cloud_volumes == other.volumetric_cloud_volumes
            && self.cloud_wind_dir == other.cloud_wind_dir
            && self.cloud_wind_vertical_speed == other.cloud_wind_vertical_speed
            && self.cloud_drift_phase == other.cloud_drift_phase
            && self.wind_jet_pos_force == other.wind_jet_pos_force
            && self.wind_jet_dir_carve == other.wind_jet_dir_carve
            && self.wind_jet_box_extents == other.wind_jet_box_extents
            && self.wind_jet_inv_rot == other.wind_jet_inv_rot
            && self.wind_jet_gust_mod == other.wind_jet_gust_mod
            && self.skin_palettes_version == other.skin_palettes_version
            && self.skin_palettes == other.skin_palettes
    }
}

impl Default for LiveSceneParams {
    fn default() -> Self {
        Self {
            time_of_day_hours: 10.5,
            turbidity: 2.0,
            exposure: 1.0,
            sky_mode: 1,
            sun_enabled: true,
            sun_intensity: 1.0,
            sun_color: [1.0, 0.96, 0.90],
            fog_enabled: false,
            fog_color: [0.68, 0.76, 0.86],
            fog_density: 0.025,
            cast_shadows: true,
            camera_yaw: 2.22,
            camera_pitch: 0.48,
            camera_dist: 4.6,
            camera_target: [0.0, 0.5, 0.0],
            gizmo_mode: 0,
            active_gizmo_axis: 0,
            selected_node_id: None,
            selected_origin: None,
            selected_ids: Vec::new(),
            highlight_selected: true,
            selected_has_collider: false,
            sun_angle_deg: 38.0,
            atmosphere_density: 0.45,
            is_ortho: false,
            shading_mode: 0,
            snap_enabled: false,
            tonemap_mode: 0,
            pp_exposure: 1.0,
            contrast: 1.03,
            saturation: 1.04,
            vignette_intensity: 0.42,
            vignette_smoothness: 0.45,
            bloom_intensity: 0.08,
            bloom_threshold: 1.05,
            bloom_quality: 2,
            bloom_radius: 1.0,
            auto_exposure_enabled: false,
            auto_exposure_min_ev: -1.5,
            auto_exposure_max_ev: 2.0,
            auto_exposure_speed: 2.0,
            auto_exposure_reset_seq: 0,
            ao_intensity: 0.50,
            ao_radius: 0.75,
            ao_bias: 0.03,
            ao_power: 1.50,
            grain_intensity: 0.0,
            temperature: 0.0,
            tint: 0.0,
            chromatic_intensity: 0.0,
            sharpen_strength: 0.0,
            dof_focus_dist: 8.0,
            dof_aperture: 0.0,
            motion_blur_intensity: 0.0,
            motion_blur_shutter: 0.5,
            gi_intensity: 0.0,
            gi_radius: 4.5,
            gi_ray_steps: 8,
            gi_bounce_saturation: 1.15,
            gi_specular_intensity: 0.0,
            env_gi: crate::gi::LiveGlobalIlluminationParams::default(),
            gi_sky_fallback: 0.25,
            lens_distortion: 0.0,
            chroma_start_offset: 0.0,
            vignette_roundness: 0.5,
            vignette_color: [0.0, 0.0, 0.0],
            grain_size: 1.0,
            dof_max_blur: 6.0,
            flare_intensity: 0.0,
            flare_threshold: 1.2,
            vibrance: 0.0,
            grade_gamma: [1.0, 1.0, 1.0],
            grade_gain: [1.0, 1.0, 1.0],
            grade_offset: [0.0, 0.0, 0.0],
            grade_shadows: 0.0,
            grade_midtones: 0.0,
            grade_highlights: 0.0,
            aces_slope: 0.88,
            aces_toe: 0.55,
            aces_shoulder: 0.26,
            aces_black_clip: 0.0,
            aces_white_clip: 0.04,
            show_grid: true,
            active_camera_override: None,
            viewport_rect_px: None,
            objects: Vec::new(),
            custom_meshes: HashMap::new(),
            custom_meshes_version: 0,
            object_materials: HashMap::new(),
            object_overlay_materials: HashMap::new(),
            lights: Vec::new(),
            reflection_probes: Vec::new(),
            fog_volumes: Vec::new(),
            decals: Vec::new(),
            camera_fov_deg: 42.0,
            camera_near: 0.1,
            camera_far: 400.0,
            camera_cull_mask: DEFAULT_CULL_MASK,
            focus_target_goal: None,
            focus_distance_goal: None,
            focus_yaw_goal: None,
            focus_pitch_goal: None,
            camera_locked_to_selection: false,
            focus_lerp_speed: 10.0,
            render_scale: 1.0,
            ao_resolution_scale: 0.5,
            volumetric_resolution_scale: 0.5,
            shadow_bias: 0.0001,
            shadow_distance: 24.0,
            shadow_resolution: SHADOW_SIZE,
            soft_shadows: true,
            gizmo_rotation_deg: [0.0, 0.0, 0.0],
            particles: Vec::new(),
            particle_additive: false,
            particle_flipbook_texture: None,
            collider_wireframes: Vec::new(),
            show_collider_wireframes: false,
            custom_postfx: Vec::new(),
            texture_cache_budget_mb: 192,
            max_lights: 64,
            max_draw_distance: 0.0,
            global_lod_bias: 0.0,
            vsync_mailbox: true,
            ui_pixels_per_point: 1.0,
            gpu_profiler_enabled: false,
            playtest_foreground: false,
            scene_revision: 0,
            volumetric_fog: LiveVolumetricFogParams::default(),
            volumetric_clouds: LiveVolumetricCloudsParams::default(),
            volumetric_cloud_volumes: Vec::new(),
            cloud_wind_dir: [0.96, 0.28],
            cloud_wind_vertical_speed: [0.0, 0.0],
            cloud_drift_phase: [0.0; 4],
            wind_jet_pos_force: [0.0; 4],
            wind_jet_dir_carve: [1.0, 0.0, 0.0, 1.0],
            wind_jet_box_extents: [4.0, 4.0, 4.0, 1.0],
            wind_jet_inv_rot: [0.0, 0.0, 0.0, 1.0],
            wind_jet_gust_mod: 1.0,
            skin_palettes: HashMap::new(),
            skin_palettes_version: 0,
        }
    }
}

#[derive(Copy, Clone, Debug)]
pub struct CelestialLight {
    pub sun_dir: Vec3,
    pub moon_dir: Vec3,
    pub active_light_dir: Vec3,
    pub active_light_color: Vec3,
    pub is_day: bool,
}

impl LiveSceneParams {
    pub fn active_cull_mask(&self) -> u32 {
        self.active_camera_override
            .map(|cam| cam.cull_mask)
            .unwrap_or(self.camera_cull_mask)
    }

    pub fn evaluate_celestial(&self) -> CelestialLight {
        let day_fraction = self.time_of_day_hours.rem_euclid(24.0) / 24.0;
        let elevation = (day_fraction - 0.25) * TAU;
        let az = self.sun_angle_deg.to_radians();

        let sun_y = elevation.sin();
        let sun_horiz = elevation.cos();
        let sun_dir = Vec3::new(sun_horiz * az.cos(), sun_y, sun_horiz * az.sin()).normalize();
        let moon_dir = -sun_dir;
        let is_day = sun_y >= 0.0;

        let sun_factor = ((sun_y + 0.08) / 0.38).clamp(0.0, 1.0);
        let warm_horizon = Vec3::new(1.0, 0.52, 0.24);
        let noon_white = Vec3::new(1.0, 0.95, 0.88);
        let sun_color = warm_horizon.lerp(noon_white, sun_y.clamp(0.0, 1.0).powf(0.55));

        let moon_y = moon_dir.y;
        let moon_factor = ((moon_y + 0.05) / 0.35).clamp(0.0, 1.0);
        let moon_color = Vec3::new(0.55, 0.68, 0.96);

        let user_sun_tint = Vec3::from_array(srgb_to_linear_rgb(self.sun_color));
        let scale = self.sun_intensity.max(0.0);
        let (active_light_dir, active_light_color) = if !self.sun_enabled {
            (if is_day { sun_dir } else { moon_dir }, Vec3::ZERO)
        } else if is_day {
            (sun_dir, sun_color * user_sun_tint * (sun_factor * scale))
        } else {
            (moon_dir, moon_color * (0.14 * moon_factor * scale))
        };

        CelestialLight {
            sun_dir,
            moon_dir,
            active_light_dir,
            active_light_color,
            is_day,
        }
    }

    fn override_rotation(rot_deg: [f32; 3]) -> Quat {
        Quat::from_rotation_y(rot_deg[1].to_radians())
            * Quat::from_rotation_x(rot_deg[0].to_radians())
            * Quat::from_rotation_z(rot_deg[2].to_radians())
    }

    pub fn camera_target(&self) -> Vec3 {
        if let Some(cam) = self.active_camera_override {
            let pos = Vec3::from_array(cam.position);
            let forward = Self::override_rotation(cam.rotation_deg) * Vec3::NEG_Z;
            return pos + forward;
        }
        Vec3::from_array(self.camera_target)
    }

    pub fn camera_position(&self) -> Vec3 {
        if let Some(cam) = self.active_camera_override {
            return Vec3::from_array(cam.position);
        }
        let target = self.camera_target();
        let pitch = self.camera_pitch.clamp(-1.553, 1.553);
        let dist = self.camera_dist.clamp(0.15, 2500.0);
        let cp = pitch.cos();
        let sp = pitch.sin();
        let offset = Vec3::new(
            dist * cp * self.camera_yaw.sin(),
            dist * sp,
            dist * cp * self.camera_yaw.cos(),
        );
        target + offset
    }

    pub fn atmosphere_params(&self) -> AtmosphereParams {
        let cel = self.evaluate_celestial();
        let turbidity = match self.sky_mode {
            0 => 1.2,
            _ => self.turbidity.clamp(1.0, 10.0),
        };
        AtmosphereParams {
            sun_direction: cel.sun_dir,
            sun_intensity: if self.sun_enabled { 22.0 } else { 8.0 },
            turbidity: (turbidity * (0.55 + self.atmosphere_density.clamp(0.0, 1.0))).clamp(1.0, 10.0),
            mie_g: (0.65 + self.atmosphere_density.clamp(0.0, 1.0) * 0.22).clamp(0.4, 0.92),
            ground_albedo: Vec3::new(0.18, 0.16, 0.14),
            exposure: (0.25 * self.exposure.max(0.05)).max(0.01),
            sky_mode: self.sky_mode,
        }
    }

    pub fn sky_cache_key_changed(&self, prev: &Self) -> bool {
        (self.time_of_day_hours - prev.time_of_day_hours).abs() > 1e-3
            || (self.turbidity - prev.turbidity).abs() > 1e-3
            || (self.sun_angle_deg - prev.sun_angle_deg).abs() > 1e-2
            || (self.atmosphere_density - prev.atmosphere_density).abs() > 1e-3
            || (self.exposure * 1000.0).round() as i32 != (prev.exposure * 1000.0).round() as i32
            || self.sky_mode != prev.sky_mode
            || self.sun_enabled != prev.sun_enabled
    }

    pub fn orbit(&mut self, delta_yaw: f32, delta_pitch: f32, delta_zoom: f32) {
        if delta_yaw.abs() > 1e-6 {
            self.focus_yaw_goal = None;
        }
        if delta_pitch.abs() > 1e-6 {
            self.focus_pitch_goal = None;
        }
        if delta_zoom.abs() > 1e-6 {
            self.focus_distance_goal = None;
        }
        self.camera_yaw = (self.camera_yaw + delta_yaw).rem_euclid(TAU);
        self.camera_pitch = (self.camera_pitch - delta_pitch).clamp(-1.553, 1.553);
        self.camera_dist = (self.camera_dist + delta_zoom).clamp(0.15, 2500.0);
    }

    pub fn zoom_infinite(&mut self, zoom_factor: f32) {
        const DOLLY_FLOOR: f32 = 0.35;
        const MAX_DIST: f32 = 2500.0;
        self.focus_distance_goal = None;
        let factor = zoom_factor.clamp(0.1, 10.0);
        let proposed = self.camera_dist / factor;
        if proposed >= DOLLY_FLOOR {
            self.camera_dist = proposed.min(MAX_DIST);
        } else {
            let pos = self.camera_position();
            let target = Vec3::from_array(self.camera_target);
            let forward = (target - pos).normalize_or_zero();
            let advance = (DOLLY_FLOOR - proposed).max(self.camera_dist * (1.0 - 1.0 / factor));
            if forward.length_squared() > 1e-6 && advance > 0.0 {
                self.focus_target_goal = None;
                self.camera_target = (target + forward * advance).to_array();
            }
            self.camera_dist = DOLLY_FLOOR;
        }
    }

    pub fn framing_distance_for_radius(&self, radius: f32, aspect: f32) -> f32 {
        let r = if radius.is_finite() { radius } else { 0.5 }.max(0.05);
        let asp = if aspect.is_finite() {
            aspect.clamp(0.1, 10.0)
        } else {
            1.0
        };
        let narrow = asp.min(1.0);
        let ortho = self
            .active_camera_override
            .map(|cam| cam.orthographic)
            .unwrap_or(self.is_ortho);
        if ortho {
            let ortho_half_h = (r / 0.60) / narrow;
            (ortho_half_h / 0.42).clamp(0.35, 2500.0)
        } else {
            let raw_fov_deg = self
                .active_camera_override
                .map(|cam| cam.fov_deg)
                .unwrap_or(self.camera_fov_deg);
            let fov_deg = if raw_fov_deg.is_finite() {
                raw_fov_deg.clamp(15.0, 120.0)
            } else {
                60.0
            };
            let half_vfov = (fov_deg.to_radians() * 0.5).clamp(0.1, 1.4);
            let min_half_fov = (half_vfov.tan() * narrow).atan().clamp(1e-3, 1.4);
            (r / min_half_fov.sin() * 1.15).clamp(0.35, 2500.0)
        }
    }

    pub fn teleport_focus_to_bounds(&mut self, target: [f32; 3], radius: f32, aspect: f32) {
        if !target.iter().all(|v| v.is_finite()) || !radius.is_finite() {
            return;
        }
        let dist = self.framing_distance_for_radius(radius, aspect);
        self.focus_target_goal = Some(target);
        self.focus_distance_goal = Some(dist);
    }

    pub fn teleport_focus_to(&mut self, target: [f32; 3], distance: Option<f32>) {
        if !target.iter().all(|v| v.is_finite()) {
            return;
        }
        self.focus_target_goal = Some(target);
        if let Some(d) = distance {
            if !d.is_finite() {
                return;
            }
            let ortho = self
                .active_camera_override
                .map(|cam| cam.orthographic)
                .unwrap_or(self.is_ortho);
            let goal_dist = if ortho {
                let raw_fov_deg = self
                    .active_camera_override
                    .map(|cam| cam.fov_deg)
                    .unwrap_or(self.camera_fov_deg);
                let fov_deg = if raw_fov_deg.is_finite() {
                    raw_fov_deg.clamp(15.0, 120.0)
                } else {
                    60.0
                };
                let fov_rad = fov_deg.to_radians();
                let half_fov = (fov_rad * 0.5).clamp(0.1, 1.4);
                (d * half_fov.tan() / 0.42).clamp(0.15, 2500.0)
            } else {
                d.clamp(0.15, 2500.0)
            };
            self.focus_distance_goal = Some(goal_dist);
        }
    }

    pub fn set_camera_lock(&mut self, locked: bool, target: Option<[f32; 3]>) {
        match target {
            None => {
                self.camera_locked_to_selection = false;
            }
            Some(pos) => {
                self.camera_locked_to_selection = locked;
                if locked {
                    self.focus_target_goal = Some(pos);
                }
            }
        }
    }

    pub fn tick_camera_smooth(&mut self, dt: f32) -> bool {
        if !dt.is_finite() {
            return false;
        }
        let speed = if self.focus_lerp_speed.is_finite() {
            self.focus_lerp_speed.max(0.1)
        } else {
            8.0
        };
        let dt_clamped = dt.clamp(0.0, 0.25);
        let alpha = 1.0 - (-speed * dt_clamped).exp();
        let mut moving = false;

        if let Some(mut cam) = self.active_camera_override {
            let mut override_moving = false;
            if self.focus_target_goal.is_some() || self.focus_distance_goal.is_some() {
                let goal_target_bad = self
                    .focus_target_goal
                    .is_some_and(|g| !g.iter().all(|v| v.is_finite()));
                let goal_dist_bad = self.focus_distance_goal.is_some_and(|d| !d.is_finite());
                let cur_state_bad = !cam.position.iter().all(|v| v.is_finite())
                    || !cam.rotation_deg.iter().all(|v| v.is_finite())
                    || !self.camera_target.iter().all(|v| v.is_finite())
                    || !self.camera_dist.is_finite()
                    || (cam.orthographic && !cam.ortho_size.is_finite());
                if goal_target_bad || goal_dist_bad || cur_state_bad {
                    self.focus_target_goal = None;
                    self.focus_distance_goal = None;
                } else {
                    let goal_target = self.focus_target_goal.unwrap_or(self.camera_target);
                    let cur_pos = Vec3::from_array(cam.position);
                    let dst_target = Vec3::from_array(goal_target);
                    let raw_fwd = Self::override_rotation(cam.rotation_deg) * Vec3::NEG_Z;
                    let forward = if raw_fwd.length_squared() > 1e-6 {
                        raw_fwd.normalize()
                    } else {
                        Vec3::NEG_Z
                    };
                    let desired_dist = self
                        .focus_distance_goal
                        .map(|d| d.clamp(0.15, 2500.0))
                        .unwrap_or_else(|| self.camera_dist.clamp(0.5, 2500.0));
                    let cam_dist = if cam.orthographic {
                        let near = cam.near_clip.clamp(0.01, 10.0);
                        let far = cam.far_clip.clamp(0.5, 5000.0).max(near + 0.1);
                        let safe_min = (near + 0.5).min(far * 0.5);
                        let safe_max = (far * 0.5).max(safe_min);
                        desired_dist.clamp(safe_min, safe_max)
                    } else {
                        desired_dist
                    };
                    let dst_pos = dst_target - forward * cam_dist;
                    let next_pos = cur_pos.lerp(dst_pos, alpha);
                    if !next_pos.is_finite() {
                        self.focus_target_goal = None;
                        self.focus_distance_goal = None;
                    } else {
                        if (dst_pos - next_pos).length_squared() < 1e-6 {
                            cam.position = dst_pos.to_array();
                        } else {
                            cam.position = next_pos.to_array();
                            override_moving = true;
                        }
                        if cam.orthographic {
                            if let Some(goal_dist) = self.focus_distance_goal {
                                let dst_ortho =
                                    (goal_dist.clamp(0.15, 2500.0) * 0.42).clamp(0.1, 200.0);
                                let next_ortho =
                                    cam.ortho_size + (dst_ortho - cam.ortho_size) * alpha;
                                if !next_ortho.is_finite() {
                                    self.focus_distance_goal = None;
                                } else if (dst_ortho - next_ortho).abs() < 1e-3 {
                                    cam.ortho_size = dst_ortho;
                                } else {
                                    cam.ortho_size = next_ortho;
                                    override_moving = true;
                                }
                            }
                        }
                        self.active_camera_override = Some(cam);
                        if !override_moving {
                            self.camera_target = goal_target;
                            if let Some(goal_dist) = self.focus_distance_goal {
                                self.camera_dist = goal_dist.clamp(0.15, 2500.0);
                            }
                            self.focus_target_goal = None;
                            self.focus_distance_goal = None;
                        } else {
                            let cur_t = Vec3::from_array(self.camera_target);
                            self.camera_target = cur_t.lerp(dst_target, alpha).to_array();
                            if let Some(goal_dist) = self.focus_distance_goal {
                                let clamped = goal_dist.clamp(0.15, 2500.0);
                                self.camera_dist =
                                    self.camera_dist + (clamped - self.camera_dist) * alpha;
                            }
                            moving = true;
                        }
                    }
                }
            }
        } else {
            if let Some(goal) = self.focus_target_goal {
                if !goal.iter().all(|v| v.is_finite())
                    || !self.camera_target.iter().all(|v| v.is_finite())
                {
                    self.focus_target_goal = None;
                } else {
                    let cur = Vec3::from_array(self.camera_target);
                    let dst = Vec3::from_array(goal);
                    let next = cur.lerp(dst, alpha);
                    if !next.is_finite() {
                        self.focus_target_goal = None;
                    } else if (dst - next).length_squared() < 1e-6 {
                        self.camera_target = goal;
                        self.focus_target_goal = None;
                    } else {
                        self.camera_target = next.to_array();
                        moving = true;
                    }
                }
            }

            if let Some(goal_dist) = self.focus_distance_goal {
                if !goal_dist.is_finite() || !self.camera_dist.is_finite() {
                    self.focus_distance_goal = None;
                } else {
                    let clamped = goal_dist.clamp(0.15, 2500.0);
                    let next_dist = self.camera_dist + (clamped - self.camera_dist) * alpha;
                    if !next_dist.is_finite() {
                        self.focus_distance_goal = None;
                    } else if (clamped - next_dist).abs() < 1e-3 {
                        self.camera_dist = clamped;
                        self.focus_distance_goal = None;
                    } else {
                        self.camera_dist = next_dist;
                        moving = true;
                    }
                }
            }
        }

        if let Some(goal_yaw) = self.focus_yaw_goal {
            let diff = (goal_yaw - self.camera_yaw + std::f32::consts::PI).rem_euclid(TAU)
                - std::f32::consts::PI;
            if diff.abs() < 1e-3 {
                self.camera_yaw = goal_yaw.rem_euclid(TAU);
                self.focus_yaw_goal = None;
            } else {
                self.camera_yaw = (self.camera_yaw + diff * alpha).rem_euclid(TAU);
                moving = true;
            }
        }

        if let Some(goal_pitch) = self.focus_pitch_goal {
            let clamped = goal_pitch.clamp(-1.553, 1.553);
            let diff = clamped - self.camera_pitch;
            if diff.abs() < 1e-3 {
                self.camera_pitch = clamped;
                self.focus_pitch_goal = None;
            } else {
                self.camera_pitch = (self.camera_pitch + diff * alpha).clamp(-1.553, 1.553);
                moving = true;
            }
        }

        moving
    }

    pub fn pan_camera(&mut self, delta_right: f32, delta_up: f32) {
        if self.camera_locked_to_selection {
            return;
        }
        self.focus_target_goal = None;
        let pos = self.camera_position();
        let target = self.camera_target();
        let forward = (target - pos).normalize_or_zero();
        let right = Vec3::new(self.camera_yaw.cos(), 0.0, -self.camera_yaw.sin());
        let up = right.cross(forward).normalize_or_zero();
        let next = target + right * delta_right + up * delta_up;
        self.camera_target = next.to_array();
    }

    pub fn editor_clip_planes(&self) -> (f32, f32, f32) {
        let ortho_half_h = (self.camera_dist * 0.42).clamp(0.05, 1500.0);
        if self.is_ortho {
            let near = -(self.camera_dist + 250.0).max(250.0);
            let far = (self.camera_dist + 1200.0).max(500.0);
            (near, far, ortho_half_h)
        } else {
            let far = self
                .camera_far
                .max(self.camera_dist * 1.6 + 200.0)
                .clamp(10.0, 5000.0);
            let near = (self.camera_dist * 0.04)
                .clamp(0.05, self.camera_near.clamp(0.05, 10.0))
                .max(far / 10000.0);
            (near, far, ortho_half_h)
        }
    }

    pub fn camera_view_and_projection_info(&self, aspect: f32) -> (Mat4, Vec3, f32, f32) {
        let _asp = if aspect.is_finite() {
            aspect.clamp(0.1, 10.0)
        } else {
            1.0
        };
        if let Some(cam) = self.active_camera_override {
            let pos = Vec3::from_array(cam.position);
            let rot = Self::override_rotation(cam.rotation_deg);
            let forward = (rot * Vec3::NEG_Z).normalize_or_zero();
            let target = pos + forward;
            let up = (rot * Vec3::Y).normalize_or_zero();
            let view = Mat4::look_at_rh(
                pos,
                target,
                if up.length_squared() > 1e-4 { up } else { Vec3::Y },
            );
            let near = cam.near_clip.clamp(0.01, 10.0);
            let fov = cam.fov_deg.clamp(20.0, 120.0).to_radians();
            return (view, forward, fov, near);
        }
        let camera_pos = self.camera_position();
        let target = self.camera_target();
        let right = Vec3::new(self.camera_yaw.cos(), 0.0, -self.camera_yaw.sin());
        let forward = (target - camera_pos).normalize_or_zero();
        let raw_up = right.cross(forward).normalize_or_zero();
        let up = if raw_up.length_squared() > 1e-4 {
            raw_up
        } else {
            Vec3::Y
        };
        let view = Mat4::look_at_rh(camera_pos, target, up);
        let (near, _, _) = self.editor_clip_planes();
        let fov = self.camera_fov_deg.clamp(20.0, 120.0).to_radians();
        (view, forward, fov, near)
    }

    pub fn view_proj_matrix(&self, aspect: f32) -> [[f32; 4]; 4] {
        let asp = if aspect.is_finite() {
            aspect.clamp(0.1, 10.0)
        } else {
            1.0
        };
        if let Some(cam) = self.active_camera_override {
            let pos = Vec3::from_array(cam.position);
            let rot = Self::override_rotation(cam.rotation_deg);
            let target = pos + rot * Vec3::NEG_Z;
            let up = (rot * Vec3::Y).normalize_or_zero();
            let view = Mat4::look_at_rh(pos, target, if up.length_squared() > 1e-4 { up } else { Vec3::Y });
            let near = cam.near_clip.clamp(0.01, 10.0);
            let far = cam.far_clip.clamp(0.5, 5000.0).max(near + 0.1);
            let proj = if cam.orthographic {
                let half_h = cam.ortho_size.clamp(0.1, 200.0);
                let half_w = half_h * asp;
                // Reverse-Z: near -> 1.0, far -> 0.0 in Vulkan [0, 1] NDC.
                Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, far, near)
            } else {
                let fov = cam.fov_deg.clamp(20.0, 120.0).to_radians();
                // Reverse-Z: near -> 1.0, far -> 0.0 in Vulkan [0, 1] NDC.
                Mat4::perspective_rh(fov, asp, far, near)
            };
            return (proj * view).to_cols_array_2d();
        }
        let camera_pos = self.camera_position();
        let target = self.camera_target();
        let right = Vec3::new(self.camera_yaw.cos(), 0.0, -self.camera_yaw.sin());
        let forward = (target - camera_pos).normalize_or_zero();
        let raw_up = right.cross(forward).normalize_or_zero();
        let up = if raw_up.length_squared() > 1e-4 {
            raw_up
        } else {
            Vec3::Y
        };
        let view = Mat4::look_at_rh(camera_pos, target, up);
        let (near, far, half_h) = self.editor_clip_planes();
        let proj = if self.is_ortho {
            let half_w = half_h * asp;
            // Reverse-Z: near -> 1.0, far -> 0.0 in Vulkan [0, 1] NDC.
            Mat4::orthographic_rh(-half_w, half_w, -half_h, half_h, far, near)
        } else {
            let fov = self.camera_fov_deg.clamp(20.0, 120.0).to_radians();
            // Reverse-Z: near -> 1.0, far -> 0.0 in Vulkan [0, 1] NDC.
            Mat4::perspective_rh(fov, asp, far, near)
        };
        (proj * view).to_cols_array_2d()
    }

    pub fn inv_view_proj_matrix(&self, aspect: f32) -> [[f32; 4]; 4] {
        let vp = Mat4::from_cols_array_2d(&self.view_proj_matrix(aspect));
        vp.inverse().to_cols_array_2d()
    }

    pub fn selected_origin(&self) -> Option<[f32; 3]> {
        if let Some(origin) = self.selected_origin {
            return Some(origin);
        }
        let id = self.selected_node_id?;
        if let Some(obj) = self.objects.iter().find(|o| o.id == id) {
            return Some(obj.position);
        }
        if let Some(light) = self.lights.iter().find(|l| l.id == id) {
            return Some(light.position);
        }
        if let Some(probe) = self.reflection_probes.iter().find(|p| p.id == id) {
            return Some(probe.position);
        }
        if let Some(fv) = self.fog_volumes.iter().find(|f| f.id == id) {
            return Some(fv.position);
        }
        if let Some(dc) = self.decals.iter().find(|d| d.id == id) {
            return Some(dc.position);
        }
        None
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
struct SceneUniform {
    view_proj: [[f32; 4]; 4],
    light_view_proj: [[f32; 4]; 4],
    inv_view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    sun_dir: [f32; 4],
    sun_color: [f32; 4],
    sh_irradiance: [[f32; 4]; 9],
    point_lights_pos_range: [[f32; 4]; MAX_LIGHTS],
    point_lights_color_int: [[f32; 4]; MAX_LIGHTS],
    point_lights_dir_cos_outer: [[f32; 4]; MAX_LIGHTS],
    point_lights_spot_params: [[f32; 4]; MAX_LIGHTS],
    point_light_count: [u32; 4],
    fog_color_density: [f32; 4],
    post_params_a: [f32; 4],
    post_params_b: [f32; 4],
    post_params_c: [f32; 4],
    post_params_d: [f32; 4],
    post_params_e: [f32; 4],
    camera_velocity: [f32; 4],
    screen_size: [f32; 4],
    light_tile_masks: [[u32; 4]; LIGHT_TILE_PACKED],
    probe_counts: [u32; 4],
    probe_pos_intensity: [[f32; 4]; MAX_REFLECTION_PROBES],
    probe_extents_blend: [[f32; 4]; MAX_REFLECTION_PROBES],
    probe_sky_flags: [[f32; 4]; MAX_REFLECTION_PROBES],
    probe_ground_pad: [[f32; 4]; MAX_REFLECTION_PROBES],
    fog_vol_pos_density: [[f32; 4]; MAX_FOG_VOLUMES],
    fog_vol_extents_fade: [[f32; 4]; MAX_FOG_VOLUMES],
    fog_vol_albedo_pad: [[f32; 4]; MAX_FOG_VOLUMES],
    fog_vol_emission_pad: [[f32; 4]; MAX_FOG_VOLUMES],
    decal_pos_opacity: [[f32; 4]; MAX_DECALS],
    decal_right_hx: [[f32; 4]; MAX_DECALS],
    decal_up_hy: [[f32; 4]; MAX_DECALS],
    decal_fwd_hz: [[f32; 4]; MAX_DECALS],
    decal_color_params: [[f32; 4]; MAX_DECALS],
    gi_grid_origin_inv_x: [f32; 4],
    gi_grid_cell_size_enabled: [f32; 4],
    gi_grid_dims_intensity: [f32; 4],
    csm_view_proj: [[[f32; 4]; 4]; CASCADE_COUNT],
    csm_splits: [f32; 4],
    csm_texel_sizes: [f32; 4],
    camera_forward: [f32; 4],
}

struct BufferAlloc {
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    mapped: *mut u8,
    suballoc: Option<crate::vk_allocator::SubAllocToken>,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
struct LocalShadowUniform {
    tile_mat: [[[f32; 4]; 4]; MAX_LOCAL_SHADOW_TILES],
    tile_uv_rect: [[f32; 4]; MAX_LOCAL_SHADOW_TILES],
    tile_params: [[f32; 4]; MAX_LOCAL_SHADOW_TILES],
}

impl Default for LocalShadowUniform {
    fn default() -> Self {
        Self {
            tile_mat: [Mat4::IDENTITY.to_cols_array_2d(); MAX_LOCAL_SHADOW_TILES],
            tile_uv_rect: [[0.0, 0.0, 0.0, 0.0]; MAX_LOCAL_SHADOW_TILES],
            tile_params: [[0.002, 1.0 / LOCAL_SHADOW_ATLAS_SIZE as f32, 0.1, 10.0]; MAX_LOCAL_SHADOW_TILES],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LocalShadowTileJob {
    tile_index: u32,
    shadow_mode: u32,
    px_x: u32,
    px_y: u32,
    px_w: u32,
    px_h: u32,
    light_pos: Vec3,
    shadow_range: f32,
}

#[derive(Clone, Copy, PartialEq)]
struct LocalShadowSingleTileKey {
    tile_mat: [[f32; 4]; 4],
    tile_uv_rect: [f32; 4],
    tile_params: [f32; 4],
    shadow_mode: u32,
    cast_shadows: bool,
    index_count: u32,
    custom_shadow_hash: u64,
}

#[derive(Clone, Copy, PartialEq)]
struct LocalShadowCacheKey {
    tile_count: u32,
    tile_mat: [[[f32; 4]; 4]; MAX_LOCAL_SHADOW_TILES],
    tile_uv_rect: [[f32; 4]; MAX_LOCAL_SHADOW_TILES],
    tile_params: [[f32; 4]; MAX_LOCAL_SHADOW_TILES],
    cast_shadows: bool,
    index_count: u32,
    custom_shadow_hash: u64,
}

#[derive(Clone, Copy, PartialEq)]
struct ShadowCacheKey {
    csm_view_proj: [[[f32; 4]; 4]; CASCADE_COUNT],
    cast_shadows: bool,
    sun_enabled: bool,
    index_count: u32,
    camera_cull_mask: u32,
    custom_shadow_hash: u64,
    skin_palettes_version: u64,
    shadow_size: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct GizmoCacheKey {
    mode: u32,
    active_axis: u32,
    origin: [u32; 3],
    rotation_deg: [u32; 3],
    scale: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SceneDrawBatch {
    object_id: u64,
    first_index: u32,
    index_count: u32,
    cast_shadows: bool,
    cull_mode: MaterialCullMode,
    alpha_mode: u32,
    center: [f32; 3],
    radius: f32,
    transparency: f32,
    visibility_range_begin: f32,
    visibility_range_end: f32,
    lod_bias: f32,
    extra_cull_margin: f32,
    render_layers: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct BlendDrawItem {
    is_custom: bool,
    idx: usize,
    slot: usize,
    cull_mode: MaterialCullMode,
    dist_sq: f32,
    is_overlay: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct MaterialSlotViews {
    sampler: vk::Sampler,
    albedo: vk::ImageView,
    emission: vk::ImageView,
    normal: vk::ImageView,
    orm: vk::ImageView,
    ao: vk::ImageView,
    metallic: vk::ImageView,
    roughness: vk::ImageView,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct MaterialDedupKey {
    emission_color: [u32; 3],
    emission_strength: u32,
    albedo_tex_path: Option<String>,
    emission_tex_path: Option<String>,
    normal_path: Option<String>,
    orm_path: Option<String>,
    ao_path: Option<String>,
    ao_strength: u32,
    metallic_path: Option<String>,
    metallic_channel: u32,
    roughness_path: Option<String>,
    roughness_channel: u32,
    opacity: u32,
    alpha_mode: u32,
    alpha_cutoff: u32,
    has_packed_ao: bool,
    texture_wrap_u: SamplerWrap,
    texture_wrap_v: SamplerWrap,
    texture_filter: SamplerFilter,
    uv_scale: [u32; 2],
    uv_offset: [u32; 2],
    normal_scale: u32,
    specular: u32,
    unshaded: bool,
    vertex_color_use_as_albedo: bool,
    lod_bias: u32,
    clearcoat: u32,
    clearcoat_roughness: u32,
    subsurface: u32,
    transmission: u32,
    anisotropy: u32,
    foliage_wind_sway: u32,
    detail_scale: u32,
    detail_strength: u32,
}

impl MaterialDedupKey {
    fn from_material(mat: &SceneObjectMaterial) -> Self {
        Self {
            emission_color: [
                mat.emission_color[0].to_bits(),
                mat.emission_color[1].to_bits(),
                mat.emission_color[2].to_bits(),
            ],
            emission_strength: mat.emission_strength.to_bits(),
            albedo_tex_path: mat.albedo_tex_path.clone(),
            emission_tex_path: mat.emission_tex_path.clone(),
            normal_path: mat.normal_path.clone(),
            orm_path: mat.orm_path.clone(),
            ao_path: mat.ao_path.clone(),
            ao_strength: mat.ao_strength.to_bits(),
            metallic_path: mat.metallic_path.clone(),
            metallic_channel: mat.metallic_channel,
            roughness_path: mat.roughness_path.clone(),
            roughness_channel: mat.roughness_channel,
            opacity: mat.opacity.to_bits(),
            alpha_mode: mat.alpha_mode,
            alpha_cutoff: mat.alpha_cutoff.to_bits(),
            has_packed_ao: mat.has_packed_ao,
            texture_wrap_u: mat.texture_wrap_u,
            texture_wrap_v: mat.texture_wrap_v,
            texture_filter: mat.texture_filter,
            uv_scale: [mat.uv_scale[0].to_bits(), mat.uv_scale[1].to_bits()],
            uv_offset: [mat.uv_offset[0].to_bits(), mat.uv_offset[1].to_bits()],
            normal_scale: mat.normal_scale.to_bits(),
            specular: mat.specular.to_bits(),
            unshaded: mat.unshaded,
            vertex_color_use_as_albedo: mat.vertex_color_use_as_albedo,
            lod_bias: mat.lod_bias.to_bits(),
            clearcoat: mat.clearcoat.to_bits(),
            clearcoat_roughness: mat.clearcoat_roughness.to_bits(),
            subsurface: mat.subsurface.to_bits(),
            transmission: mat.transmission.to_bits(),
            anisotropy: mat.anisotropy.to_bits(),
            foliage_wind_sway: mat.foliage_wind_sway.to_bits(),
            detail_scale: mat.detail_scale.to_bits(),
            detail_strength: mat.detail_strength.to_bits(),
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct ObjectPushConstants {
    pub model: [[f32; 4]; 4],
    pub base_color_metallic: [f32; 4],
    pub emissive_roughness: [f32; 4],
    pub obj_flags: [f32; 4],
    pub skin_params: [u32; 4],
}

impl ObjectPushConstants {
    pub fn identity() -> Self {
        Self {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            base_color_metallic: [1.0, 1.0, 1.0, 1.0],
            emissive_roughness: [0.0, 0.0, 0.0, 1.0],
            obj_flags: [1.0, 0.0, 0.0, 0.0],
            skin_params: [0; 4],
        }
    }

    pub fn for_custom_object_with_model(obj: &LiveSceneObject, model: &Mat4) -> Self {
        let lin_base = srgb_to_linear_rgb(obj.base_color);
        let lin_emissive = srgb_to_linear_rgb(obj.emissive);
        Self {
            model: model.to_cols_array_2d(),
            base_color_metallic: [
                lin_base[0],
                lin_base[1],
                lin_base[2],
                obj.metallic,
            ],
            emissive_roughness: [
                lin_emissive[0],
                lin_emissive[1],
                lin_emissive[2],
                obj.roughness,
            ],
            obj_flags: [if obj.receive_shadows { 1.0 } else { 0.0 }, 1.0, obj.water_wave_height, obj.water_phase],
            skin_params: [0; 4],
        }
    }

    pub fn for_custom_object(obj: &LiveSceneObject) -> Self {
        let (model, _, _) = object_transform_matrices(obj);
        Self::for_custom_object_with_model(obj, &model)
    }

    pub fn for_custom_object_with_overlay(obj: &LiveSceneObject, ov: &SceneObjectMaterial) -> Self {
        let (model, _, _) = object_transform_matrices(obj);
        let lin_base = srgb_to_linear_rgb(ov.base_color);
        Self {
            model: model.to_cols_array_2d(),
            base_color_metallic: [
                lin_base[0],
                lin_base[1],
                lin_base[2],
                ov.metallic,
            ],
            emissive_roughness: [0.0, 0.0, 0.0, ov.roughness],
            obj_flags: [if ov.receive_shadows { 1.0 } else { 0.0 }, 1.0, 0.0, 0.0],
            skin_params: [0; 4],
        }
    }

    pub fn for_primitive_overlay(ov: &SceneObjectMaterial) -> Self {
        let lin_base = srgb_to_linear_rgb(ov.base_color);
        Self {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            base_color_metallic: [
                lin_base[0],
                lin_base[1],
                lin_base[2],
                ov.metallic,
            ],
            emissive_roughness: [0.0, 0.0, 0.0, ov.roughness],
            obj_flags: [if ov.receive_shadows { 1.0 } else { 0.0 }, 1.0, 0.0, 0.0],
            skin_params: [0; 4],
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
pub struct OutlinePushConstants {
    pub model: [[f32; 4]; 4],
    pub skin_params: [u32; 4],
}

pub fn pack_skin_palettes(
    skin_palettes: &HashMap<u32, Vec<[f32; 4]>>,
    out_buf: &mut Vec<[f32; 4]>,
    out_offsets: &mut HashMap<u32, (u32, u32)>,
) -> usize {
    out_buf.clear();
    out_offsets.clear();
    out_buf.push([1.0, 0.0, 0.0, 0.0]);
    out_buf.push([0.0, 1.0, 0.0, 0.0]);
    out_buf.push([0.0, 0.0, 1.0, 0.0]);
    let mut cursor_joints: usize = 1;
    let mut ids: Vec<u32> = skin_palettes.keys().copied().collect();
    ids.sort_unstable();
    for skel_id in ids {
        let palette = &skin_palettes[&skel_id];
        let joint_count = palette.len() / 3;
        if joint_count == 0 {
            continue;
        }
        let remaining = MAX_SKIN_JOINTS_PER_FRAME.saturating_sub(cursor_joints);
        if remaining == 0 {
            break;
        }
        let take_joints = joint_count.min(remaining);
        let offset = cursor_joints as u32;
        out_buf.extend_from_slice(&palette[..take_joints * 3]);
        out_offsets.insert(skel_id, (offset, take_joints as u32));
        cursor_joints += take_joints;
    }
    cursor_joints
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct ParticleUniform {
    view_proj: [[f32; 4]; 4],
    flags: [f32; 4],
}

struct GpuCachedCustomMesh {
    pos_buf: BufferAlloc,
    attr_buf: BufferAlloc,
    skin_vb: Option<BufferAlloc>,
    idx_buf: BufferAlloc,
    index_type: vk::IndexType,
    index_count: u32,
    lod1_idx_buf: Option<BufferAlloc>,
    lod1_index_type: vk::IndexType,
    lod1_index_count: u32,
    lod2_idx_buf: Option<BufferAlloc>,
    lod2_index_type: vk::IndexType,
    lod2_index_count: u32,
    outline_vb: Option<BufferAlloc>,
    outline_ib: Option<BufferAlloc>,
    outline_index_type: vk::IndexType,
    outline_index_count: u32,
    mesh_ptr: usize,
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
}

#[derive(Clone, Copy)]
struct CachedCustomDrawMeta {
    center: Vec3,
    radius: f32,
    aabb_min: Vec3,
    aabb_max: Vec3,
    flip_winding: bool,
    mesh_ptr: usize,
    push_const: ObjectPushConstants,
    mesh_vb_pos: vk::Buffer,
    mesh_vb_attr: vk::Buffer,
    mesh_vb_skin: Option<vk::Buffer>,
    mesh_ib: vk::Buffer,
    mesh_index_type: vk::IndexType,
    mesh_index_count: u32,
    lod_ib: [vk::Buffer; 3],
    lod_index_type: [vk::IndexType; 3],
    lod_index_count: [u32; 3],
}

struct DeferredCustomMeshDestroy {
    retire_frame: u64,
    mesh: GpuCachedCustomMesh,
}

enum DeferredGpuResource {
    Image(ImageAlloc),
    Framebuffer(vk::Framebuffer),
    ImageView(vk::ImageView),
}

struct ScopedBufferAlloc<'a> {
    device: &'a ash::Device,
    buf: std::mem::ManuallyDrop<BufferAlloc>,
}

impl<'a> ScopedBufferAlloc<'a> {
    fn new(device: &'a ash::Device, buf: BufferAlloc) -> Self {
        Self {
            device,
            buf: std::mem::ManuallyDrop::new(buf),
        }
    }
    fn buffer(&self) -> vk::Buffer {
        self.buf.buffer
    }
}

impl Drop for ScopedBufferAlloc<'_> {
    fn drop(&mut self) {
        // SAFETY: `self.device` owns `self.buf`, it is no longer in flight on the GPU,
        // and `Drop` runs at most once (moved-out guards are forgotten).
        unsafe {
            destroy_buffer(self.device, &self.buf);
            std::mem::ManuallyDrop::drop(&mut self.buf);
        }
    }
}

struct ScopedImageAlloc<'a> {
    device: &'a ash::Device,
    img: std::mem::ManuallyDrop<ImageAlloc>,
}

impl<'a> ScopedImageAlloc<'a> {
    fn new(device: &'a ash::Device, img: ImageAlloc) -> Self {
        Self {
            device,
            img: std::mem::ManuallyDrop::new(img),
        }
    }
    fn image(&self) -> vk::Image {
        self.img.image
    }
    fn view(&self) -> vk::ImageView {
        self.img.view
    }
    fn into_inner(mut self) -> ImageAlloc {
        // SAFETY: `self.img` is initialized and `std::mem::forget(self)` prevents `Drop` from running.
        let img = unsafe { std::mem::ManuallyDrop::take(&mut self.img) };
        std::mem::forget(self);
        img
    }
}

impl Drop for ScopedImageAlloc<'_> {
    fn drop(&mut self) {
        // SAFETY: `self.device` owns `self.img`; dropped only on early-error path before handoff.
        unsafe {
            destroy_image(self.device, &self.img);
            std::mem::ManuallyDrop::drop(&mut self.img);
        }
    }
}

struct ScopedFence<'a> {
    device: &'a ash::Device,
    fence: vk::Fence,
}

impl<'a> ScopedFence<'a> {
    fn new(device: &'a ash::Device, fence: vk::Fence) -> Self {
        Self { device, fence }
    }
}

impl Drop for ScopedFence<'_> {
    fn drop(&mut self) {
        // SAFETY: `self.fence` was created by `self.device` and is waited/unused at drop.
        unsafe { self.device.destroy_fence(self.fence, None); }
    }
}

struct ScopedOneShotCmd<'a> {
    device: &'a ash::Device,
    pool: vk::CommandPool,
    cmd: vk::CommandBuffer,
}

impl<'a> ScopedOneShotCmd<'a> {
    fn new(device: &'a ash::Device, pool: vk::CommandPool, cmd: vk::CommandBuffer) -> Self {
        Self { device, pool, cmd }
    }
}

impl Drop for ScopedOneShotCmd<'_> {
    fn drop(&mut self) {
        // SAFETY: `self.cmd` was allocated from `self.pool` on `self.device`.
        unsafe { self.device.free_command_buffers(self.pool, &[self.cmd]); }
    }
}

struct GpuStaticCustomBatch {
    pos_buf: BufferAlloc,
    attr_buf: BufferAlloc,
    idx_buf: BufferAlloc,
    index_type: vk::IndexType,
    index_count: u32,
    slot: usize,
    cull_mode: MaterialCullMode,
    cast_shadows: bool,
    render_layers: u32,
    center: Vec3,
    radius: f32,
    aabb_min: Vec3,
    aabb_max: Vec3,
    object_count: u32,
}

struct DeferredStaticBatchDestroy {
    retire_frame: u64,
    batch: GpuStaticCustomBatch,
}

struct PlannedStaticCustomBatch {
    split: SplitMesh,
    slot: usize,
    cull_mode: MaterialCullMode,
    cast_shadows: bool,
    render_layers: u32,
    center: Vec3,
    radius: f32,
    aabb_min: Vec3,
    aabb_max: Vec3,
    obj_indices: Vec<usize>,
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct OutlineVertex {
    pub pos: [f32; 3],
    pub smooth_normal: [f32; 3],
}

#[repr(C)]
#[derive(Copy, Clone, Debug)]
struct OutlineUniform {
    view_proj: [[f32; 4]; 4],
    camera_pos: [f32; 4],
    outline_color: [f32; 4],
    screen_params: [f32; 4],
}

#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
struct ParticleVertex {
    pos: [f32; 3],
    uv: [f32; 2],
    local_uv: [f32; 2],
    color: [f32; 4],
}

struct ImageAlloc {
    image: vk::Image,
    memory: vk::DeviceMemory,
    view: vk::ImageView,
    suballoc: Option<crate::vk_allocator::SubAllocToken>,
}

struct GiSolveJob {
    gi: crate::gi::LiveGlobalIlluminationParams,
    sky_sh: ShL2,
    focus_center: Vec3,
    sun_dir: Vec3,
    sun_color: Vec3,
    surfaces: Vec<crate::gi::GiSurfaceSample>,
    lights: Vec<crate::gi::GiLightSample>,
}

struct GiWorkerShared {
    generation: u64,
    pending: Option<(u64, GiSolveJob)>,
    completed: Option<(u64, crate::gi::GiProbeVolume)>,
    shutdown: bool,
}

struct GiWorker {
    state: std::sync::Arc<(std::sync::Mutex<GiWorkerShared>, std::sync::Condvar)>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl GiWorker {
    fn new() -> Self {
        let state = std::sync::Arc::new((
            std::sync::Mutex::new(GiWorkerShared {
                generation: 1,
                pending: None,
                completed: None,
                shutdown: false,
            }),
            std::sync::Condvar::new(),
        ));
        let bg = std::sync::Arc::clone(&state);
        let handle = match std::thread::Builder::new()
            .name("bbe-gi-worker".to_string())
            .spawn(move || {
                let (lock, cvar) = &*bg;
                loop {
                    let job = {
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                        while guard.pending.is_none() && !guard.shutdown {
                            guard = match cvar.wait(guard) {
                                Ok(g) => g,
                                Err(e) => e.into_inner(),
                            };
                        }
                        if guard.shutdown {
                            break;
                        }
                        guard.pending.take()
                    };
                    if let Some((gen_id, job)) = job {
                        let vol = crate::gi::solve_world_gi_volume(
                            &job.gi,
                            &job.sky_sh,
                            job.focus_center,
                            job.sun_dir,
                            job.sun_color,
                            &job.surfaces,
                            &job.lights,
                        );
                        let mut guard = match lock.lock() {
                            Ok(g) => g,
                            Err(e) => e.into_inner(),
                        };
                        if guard.generation == gen_id {
                            guard.completed = Some((gen_id, vol));
                        }
                    }
                }
            }) {
            Ok(h) => Some(h),
            Err(err) => {
                eprintln!("[bbe-renderer] GiWorker thread spawn failed ({err}); falling back to synchronous GI solve");
                None
            }
        };
        Self { state, handle }
    }

    fn submit(&self, job: GiSolveJob) {
        let (lock, cvar) = &*self.state;
        let mut guard = match lock.lock() {
            Ok(g) => g,
            Err(e) => e.into_inner(),
        };
        guard.generation = guard.generation.wrapping_add(1).max(1);
        let gen_id = guard.generation;
        guard.completed = None;
        if self.handle.is_none() {
            drop(guard);
            let vol = crate::gi::solve_world_gi_volume(
                &job.gi,
                &job.sky_sh,
                job.focus_center,
                job.sun_dir,
                job.sun_color,
                &job.surfaces,
                &job.lights,
            );
            let mut g2 = match lock.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            if g2.generation == gen_id {
                g2.completed = Some((gen_id, vol));
            }
            return;
        }
        guard.pending = Some((gen_id, job));
        cvar.notify_one();
    }

    fn poll_completed(&self) -> Option<crate::gi::GiProbeVolume> {
        let (lock, _) = &*self.state;
        if let Ok(mut guard) = lock.try_lock() {
            let cur_gen = guard.generation;
            match guard.completed.take() {
                Some((gen_id, vol)) if gen_id == cur_gen => Some(vol),
                _ => None,
            }
        } else {
            None
        }
    }
}

impl Drop for GiWorker {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        {
            let mut guard = match lock.lock() {
                Ok(g) => g,
                Err(e) => e.into_inner(),
            };
            guard.shutdown = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn compute_gi_job_hash(
    params: &LiveSceneParams,
    sky_sh: &ShL2,
    focus_center: Vec3,
    sun_dir: Vec3,
    sun_color: Vec3,
) -> u64 {
    #[inline]
    fn mix_u64(h: &mut u64, v: u64) {
        *h ^= v;
        *h = h.wrapping_mul(0x100000001b3);
    }
    #[inline]
    fn mix_f32(h: &mut u64, x: f32) {
        let q = if x.is_finite() { (x * 100.0).round() as i64 as u64 } else { 0 };
        mix_u64(h, q);
    }
    let mut h: u64 = 0xcbf29ce484222325;
    mix_u64(&mut h, params.env_gi.enabled as u64);
    mix_f32(&mut h, params.env_gi.intensity);
    mix_f32(&mut h, params.env_gi.bounce_strength);
    mix_u64(&mut h, params.env_gi.multi_bounce as u64);
    mix_f32(&mut h, params.env_gi.sky_strength);
    mix_f32(&mut h, params.env_gi.sun_bounce);
    mix_f32(&mut h, params.env_gi.ground_factor);
    mix_f32(&mut h, params.env_gi.bounce_albedo);
    mix_f32(&mut h, params.env_gi.ambient);
    mix_f32(&mut h, params.env_gi.ambient_color[0]);
    mix_f32(&mut h, params.env_gi.ambient_color[1]);
    mix_f32(&mut h, params.env_gi.ambient_color[2]);
    mix_f32(&mut h, params.env_gi.probe_range);
    mix_f32(&mut h, (focus_center.x * 2.0).round() * 0.5);
    mix_f32(&mut h, (focus_center.y * 2.0).round() * 0.5);
    mix_f32(&mut h, (focus_center.z * 2.0).round() * 0.5);
    mix_f32(&mut h, sun_dir.x);
    mix_f32(&mut h, sun_dir.y);
    mix_f32(&mut h, sun_dir.z);
    mix_f32(&mut h, sun_color.x);
    mix_f32(&mut h, sun_color.y);
    mix_f32(&mut h, sun_color.z);
    for c in &sky_sh.coeffs {
        mix_f32(&mut h, c.x);
        mix_f32(&mut h, c.y);
        mix_f32(&mut h, c.z);
    }
    mix_u64(&mut h, params.objects.len() as u64);
    for obj in &params.objects {
        mix_f32(&mut h, obj.position[0]);
        mix_f32(&mut h, obj.position[1]);
        mix_f32(&mut h, obj.position[2]);
        mix_f32(&mut h, obj.scale[0]);
        mix_f32(&mut h, obj.scale[1]);
        mix_f32(&mut h, obj.scale[2]);
        mix_f32(&mut h, obj.base_color[0]);
        mix_f32(&mut h, obj.base_color[1]);
        mix_f32(&mut h, obj.base_color[2]);
        mix_f32(&mut h, obj.emissive[0]);
        mix_f32(&mut h, obj.emissive[1]);
        mix_f32(&mut h, obj.emissive[2]);
    }
    mix_u64(&mut h, params.lights.len() as u64);
    for l in &params.lights {
        if l.intensity > 1e-4 && l.range > 1e-3 {
            mix_f32(&mut h, l.position[0]);
            mix_f32(&mut h, l.position[1]);
            mix_f32(&mut h, l.position[2]);
            mix_f32(&mut h, l.color[0]);
            mix_f32(&mut h, l.color[1]);
            mix_f32(&mut h, l.color[2]);
            mix_f32(&mut h, l.intensity);
            mix_f32(&mut h, l.range);
        }
    }
    if h == 0 { 1 } else { h }
}

pub struct VulkanLiveRenderer {
    _entry: ash::Entry,
    instance: ash::Instance,
    surface_loader: Option<ash::khr::surface::Instance>,
    surface: Option<vk::SurfaceKHR>,
    physical_device: vk::PhysicalDevice,
    device_props: vk::PhysicalDeviceProperties,
    pipeline_cache_dir: Option<std::path::PathBuf>,
    pipeline_cache: vk::PipelineCache,
    device: ash::Device,
    graphics_queue: vk::Queue,
    swapchain_loader: Option<ash::khr::swapchain::Device>,
    swapchain: Option<vk::SwapchainKHR>,
    headless_image: Option<ImageAlloc>,
    headless_readback: Option<BufferAlloc>,
    device_name: String,
    timestamp_pool: Option<vk::QueryPool>,
    timestamp_period_ns: f32,
    timestamp_pass_written: [[bool; 8]; FRAMES_IN_FLIGHT],
    timestamp_has_results: [bool; FRAMES_IN_FLIGHT],
    last_timings: FrameTimings,
    surface_format: vk::SurfaceFormatKHR,
    swapchain_present_mode_dirty: bool,
    hdr_format: vk::Format,
    bloom_format: vk::Format,
    ao_format: vk::Format,
    vol_format: vk::Format,
    depth_format: vk::Format,
    sky_env_format: vk::Format,
    logical_extent: vk::Extent2D,
    physical_extent: vk::Extent2D,
    pre_transform: vk::SurfaceTransformFlagsKHR,
    max_framebuffer_extent: vk::Extent2D,
    hdr_extent: vk::Extent2D,
    image_views: Vec<vk::ImageView>,
    framebuffers: Vec<vk::Framebuffer>,
    hdr_color_img: ImageAlloc,
    hdr_b_img: Option<ImageAlloc>,
    hdr_b_fb: Option<vk::Framebuffer>,
    hdr_depth_img: ImageAlloc,
    hdr_depth_transient_img: ImageAlloc,
    scene_rp_depth_discard: vk::RenderPass,
    scene_rp_depth_store: vk::RenderPass,
    scene_fb_discard: vk::Framebuffer,
    scene_fb_store: vk::Framebuffer,
    bloom_rp: vk::RenderPass,
    ao_rp: vk::RenderPass,
    vol_rp: vk::RenderPass,
    bloom_imgs: [ImageAlloc; BLOOM_MIP_COUNT],
    bloom_up_imgs: [ImageAlloc; BLOOM_UP_COUNT],
    bloom_extents: [vk::Extent2D; BLOOM_MIP_COUNT],
    bloom_fbs: [vk::Framebuffer; BLOOM_MIP_COUNT],
    bloom_up_fbs: [vk::Framebuffer; BLOOM_UP_COUNT],
    ao_raw_img: ImageAlloc,
    ao_blur_img: ImageAlloc,
    ao_extent: vk::Extent2D,
    ao_raw_fb: vk::Framebuffer,
    ao_blur_fb: vk::Framebuffer,
    vol_raw_img: Option<ImageAlloc>,
    vol_blur_img: Option<ImageAlloc>,
    vol_extent: vk::Extent2D,
    vol_raw_fb: Option<vk::Framebuffer>,
    vol_blur_fb: Option<vk::Framebuffer>,
    shadow_img: ImageAlloc,
    shadow_layer_views: [vk::ImageView; CASCADE_COUNT],
    shadow_rp: vk::RenderPass,
    shadow_fbs: [vk::Framebuffer; CASCADE_COUNT],
    shadow_depth_format: vk::Format,
    shadow_size: u32,
    max_image_dim_2d: u32,
    local_shadow_atlas_size: u32,
    local_shadow_desc_dirty_mask: u8,
    shadow_desc_dirty_mask: u8,
    dummy_depth_img: ImageAlloc,
    local_shadow_img: Option<ImageAlloc>,
    local_shadow_rp: vk::RenderPass,
    local_shadow_rp_load: vk::RenderPass,
    local_shadow_fb: Option<vk::Framebuffer>,
    swapchain_rp: vk::RenderPass,
    pbr_ds_layout: vk::DescriptorSetLayout,
    material_ds_layout: vk::DescriptorSetLayout,
    sky_ds_layout: vk::DescriptorSetLayout,
    gizmo_ds_layout: vk::DescriptorSetLayout,
    particle_ds_layout: vk::DescriptorSetLayout,
    outline_ds_layout: vk::DescriptorSetLayout,
    bloom_ds_layout: vk::DescriptorSetLayout,
    bloom_up_ds_layout: vk::DescriptorSetLayout,
    gtao_ds_layout: vk::DescriptorSetLayout,
    vol_noise_img: ImageAlloc,
    vol_noise_sampler: vk::Sampler,
    vol_march_ds_layout: vk::DescriptorSetLayout,
    vol_blur_ds_layout: vk::DescriptorSetLayout,
    postfx_ds_layout: vk::DescriptorSetLayout,
    ds_pool: vk::DescriptorPool,
    material_ds_pools: Vec<vk::DescriptorPool>,
    pbr_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    material_sets: [Vec<vk::DescriptorSet>; FRAMES_IN_FLIGHT],
    material_slot_views: [Vec<Option<MaterialSlotViews>>; FRAMES_IN_FLIGHT],
    sky_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    gizmo_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    particle_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    particle_bound_views: [vk::ImageView; FRAMES_IN_FLIGHT],
    outline_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    bloom_down_sets: [[vk::DescriptorSet; BLOOM_MIP_COUNT]; FRAMES_IN_FLIGHT],
    bloom_up_sets: [[vk::DescriptorSet; BLOOM_UP_SET_COUNT]; FRAMES_IN_FLIGHT],
    gtao_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    ao_blur_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    vol_march_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    vol_blur_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    postfx_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    pbr_pipeline_layout: vk::PipelineLayout,
    sky_pipeline_layout: vk::PipelineLayout,
    gizmo_pipeline_layout: vk::PipelineLayout,
    particle_pipeline_layout: vk::PipelineLayout,
    outline_pipeline_layout: vk::PipelineLayout,
    outline_alpha_pipeline_layout: vk::PipelineLayout,
    bloom_pipeline_layout: vk::PipelineLayout,
    bloom_up_pipeline_layout: vk::PipelineLayout,
    gtao_pipeline_layout: vk::PipelineLayout,
    vol_march_pipeline_layout: vk::PipelineLayout,
    vol_blur_pipeline_layout: vk::PipelineLayout,
    postfx_pipeline_layout: vk::PipelineLayout,
    shadow_pipeline: vk::Pipeline,
    shadow_cull_none_pipeline: vk::Pipeline,
    shadow_skinned_pipeline: vk::Pipeline,
    shadow_skinned_cull_none_pipeline: vk::Pipeline,
    shadow_alpha_pipeline: vk::Pipeline,
    shadow_alpha_skinned_pipeline: vk::Pipeline,
    local_shadow_pipeline: vk::Pipeline,
    local_shadow_cull_none_pipeline: vk::Pipeline,
    local_shadow_skinned_pipeline: vk::Pipeline,
    local_shadow_skinned_cull_none_pipeline: vk::Pipeline,
    local_shadow_alpha_pipeline: vk::Pipeline,
    local_shadow_alpha_skinned_pipeline: vk::Pipeline,
    sky_pipeline: vk::Pipeline,
    depth_prepass_pipeline: vk::Pipeline,
    depth_prepass_front_cull_pipeline: vk::Pipeline,
    depth_prepass_double_sided_pipeline: vk::Pipeline,
    depth_prepass_skinned_pipeline: vk::Pipeline,
    depth_prepass_front_cull_skinned_pipeline: vk::Pipeline,
    depth_prepass_double_sided_skinned_pipeline: vk::Pipeline,
    pbr_pipeline: vk::Pipeline,
    pbr_front_cull_pipeline: vk::Pipeline,
    pbr_double_sided_pipeline: vk::Pipeline,
    pbr_fast_pipeline: vk::Pipeline,
    pbr_fast_front_cull_pipeline: vk::Pipeline,
    pbr_fast_double_sided_pipeline: vk::Pipeline,
    pbr_mask_pipeline: vk::Pipeline,
    pbr_mask_front_cull_pipeline: vk::Pipeline,
    pbr_mask_double_sided_pipeline: vk::Pipeline,
    pbr_blend_back_pipeline: vk::Pipeline,
    pbr_blend_front_pipeline: vk::Pipeline,
    pbr_blend_pipeline: vk::Pipeline,
    pbr_wireframe_pipeline: Option<vk::Pipeline>,
    pbr_skinned_pipeline: vk::Pipeline,
    pbr_front_cull_skinned_pipeline: vk::Pipeline,
    pbr_double_sided_skinned_pipeline: vk::Pipeline,
    pbr_mask_skinned_pipeline: vk::Pipeline,
    pbr_mask_front_cull_skinned_pipeline: vk::Pipeline,
    pbr_mask_double_sided_skinned_pipeline: vk::Pipeline,
    pbr_blend_back_skinned_pipeline: vk::Pipeline,
    pbr_blend_front_skinned_pipeline: vk::Pipeline,
    pbr_blend_skinned_pipeline: vk::Pipeline,
    pbr_wireframe_skinned_pipeline: Option<vk::Pipeline>,
    supports_wireframe: bool,
    grid_pipeline: vk::Pipeline,
    outline_visible_pipeline: vk::Pipeline,
    outline_visible_skinned_pipeline: vk::Pipeline,
    outline_alpha_pipeline: vk::Pipeline,
    outline_alpha_skinned_pipeline: vk::Pipeline,
    particle_alpha_pipeline: vk::Pipeline,
    particle_additive_pipeline: vk::Pipeline,
    debug_line_pipeline: vk::Pipeline,
    gizmo_pipeline: vk::Pipeline,
    bloom_down_pipeline: vk::Pipeline,
    bloom_up_pipeline: vk::Pipeline,
    gtao_pipeline: vk::Pipeline,
    ao_blur_pipeline: vk::Pipeline,
    vol_march_pipeline: vk::Pipeline,
    vol_blur_pipeline: vk::Pipeline,
    postfx_fast_pipeline: vk::Pipeline,
    postfx_full_pipeline: vk::Pipeline,
    egui_pass: EguiVulkanPass,
    pos_buf: BufferAlloc,
    attr_buf: BufferAlloc,
    idx_buf: BufferAlloc,
    scene_index_type: vk::IndexType,
    index_count: u32,
    draw_batches: Vec<SceneDrawBatch>,
    outline_vb: BufferAlloc,
    outline_ib: BufferAlloc,
    outline_index_count: u32,
    outline_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    texture_cache: GpuTextureCache,
    material_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    bone_palette_bufs: [BufferAlloc; FRAMES_IN_FLIGHT],
    gi_probe_bufs: [BufferAlloc; FRAMES_IN_FLIGHT],
    gi_probes_scratch: Vec<crate::gi::GiProbeL1>,
    gi_worker: GiWorker,
    latest_gi_volume: Option<crate::gi::GiProbeVolume>,
    gi_probes_dirty_mask: u8,
    last_gi_job_hash: u64,
    scene_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    local_shadow_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    atmo_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    gizmo_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    particle_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    bloom_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    ao_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    postfx_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    volumetric_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    gizmo_vbs: [BufferAlloc; FRAMES_IN_FLIGHT],
    gizmo_ibs: [BufferAlloc; FRAMES_IN_FLIGHT],
    particle_vbs: [BufferAlloc; FRAMES_IN_FLIGHT],
    particle_ibs: [BufferAlloc; FRAMES_IN_FLIGHT],
    debug_line_vbs: [BufferAlloc; FRAMES_IN_FLIGHT],
    custom_postfx_rp: vk::RenderPass,
    custom_postfx_ds_layout: vk::DescriptorSetLayout,
    custom_postfx_pipeline_layout: vk::PipelineLayout,
    custom_postfx_copy_pipeline: vk::Pipeline,
    custom_postfx_sets: [[vk::DescriptorSet; 2]; FRAMES_IN_FLIGHT],
    custom_postfx_ubos: [BufferAlloc; FRAMES_IN_FLIGHT],
    custom_postfx_ubo_stride: usize,
    custom_postfx_ubo_capacity: usize,
    hdr_color_custom_fb: vk::Framebuffer,
    compiled_custom_postfx: HashMap<String, (String, Option<vk::Pipeline>)>,
    custom_postfx_errors: HashMap<String, String>,
    dfg_img: ImageAlloc,
    sky_env_img: ImageAlloc,
    refl_probe_env_img: ImageAlloc,
    last_refl_probe_hash: u64,
    refl_probe_capture_count: u64,
    sky_trans_img: ImageAlloc,
    shadow_sampler: vk::Sampler,
    shadow_compare_sampler: vk::Sampler,
    csm_compare_sampler: vk::Sampler,
    dfg_sampler: vk::Sampler,
    sky_env_sampler: vk::Sampler,
    postfx_sampler: vk::Sampler,
    command_pool: vk::CommandPool,
    command_buffers: [vk::CommandBuffer; FRAMES_IN_FLIGHT],
    image_available: [vk::Semaphore; FRAMES_IN_FLIGHT],
    render_finished: Vec<vk::Semaphore>,
    in_flight: [vk::Fence; FRAMES_IN_FLIGHT],
    fence_waitable: [bool; FRAMES_IN_FLIGHT],
    frame_index: usize,
    frame_counter: u64,
    init_instant: std::time::Instant,
    last_frame_instant: std::time::Instant,
    last_frame_dt: f32,
    prev_yaw: f32,
    prev_pitch: f32,
    smooth_vel: [f32; 2],
    params: LiveSceneParams,
    baked_sky_params: LiveSceneParams,
    baked_objects: Vec<LiveSceneObject>,
    baked_outline_objects: Vec<LiveSceneObject>,
    gpu_custom_meshes: HashMap<String, GpuCachedCustomMesh>,
    deferred_custom_mesh_destroy: Vec<DeferredCustomMeshDestroy>,
    static_custom_batches: Vec<GpuStaticCustomBatch>,
    deferred_static_batch_destroy: Vec<DeferredStaticBatchDestroy>,
    deferred_gpu_retires: Vec<(u64, DeferredGpuResource)>,
    static_batched_obj_mask: Vec<bool>,
    static_batch_key: Option<(u64, u64, usize, u64)>,
    static_batch_stable_frames: u32,
    baked_custom_shadow_hash: u64,
    cached_sky_sh: ShL2,
    sky_sh_dirty: bool,
    mesh_dirty: bool,
    outline_dirty: bool,
    shadow_dirty: bool,
    last_shadow_key: Option<ShadowCacheKey>,
    last_shadow_focus: Option<Vec3>,
    local_shadow_dirty: bool,
    local_shadow_atlas_initialized: bool,
    cached_local_tile_keys: [Option<LocalShadowSingleTileKey>; MAX_LOCAL_SHADOW_TILES],
    last_local_shadow_key: Option<LocalShadowCacheKey>,
    cached_gizmo_key: Option<GizmoCacheKey>,
    cached_debug_line_hashes: [u64; FRAMES_IN_FLIGHT],
    cached_debug_line_counts: [u32; FRAMES_IN_FLIGHT],
    cached_gizmo_verts: Vec<GizmoVertex>,
    cached_gizmo_indices: Vec<u32>,
    gizmo_slot_keys: [Option<GizmoCacheKey>; FRAMES_IN_FLIGHT],
    gizmo_ring_alphas: [f32; 3],
    last_gizmo_time: Option<Instant>,
    last_scene_revision: u64,
    scratch_material_dedup: HashMap<MaterialDedupKey, usize>,
    scratch_custom_draw_indices: Vec<(usize, usize, Option<usize>)>,
    scratch_visible_custom_draws: Vec<(u32, u32, u8, usize, usize, usize)>,
    scratch_batch_slots: Vec<(usize, Option<usize>)>,
    scratch_opaque_order: Vec<usize>,
    scratch_blend_indices: Vec<BlendDrawItem>,
    scratch_selected_custom_outlines: Vec<(usize, [[f32; 4]; 4])>,
    custom_bvh: Arc<SceneSpatialBvh>,
    custom_bvh_rev: Option<(u64, u64, usize)>,
    custom_bvh_built_rev: Option<(u64, u64, usize)>,
    custom_bvh_built_key: u64,
    custom_bvh_pending_revs: HashMap<u64, (u64, u64, usize)>,
    custom_bvh_builder: AsyncSceneBvhBuilder,
    custom_bvh_next_key: u64,
    scratch_bvh_visible: Vec<u32>,
    scratch_bvh_shadow_visible: Vec<u32>,
    scratch_occluder_grid: CoarseOccluderGrid,
    scratch_selected_alpha_custom_outlines: Vec<(usize, usize)>,
    scratch_selected_alpha_batch_outlines: Vec<(usize, usize)>,
    material_slots_cached_rev: [Option<(u64, u64, usize)>; FRAMES_IN_FLIGHT],
    cached_custom_draw_indices: [Vec<(usize, usize, Option<usize>)>; FRAMES_IN_FLIGHT],
    cached_batch_slots: [Vec<(usize, Option<usize>)>; FRAMES_IN_FLIGHT],
    cached_custom_meta_rev: Option<(u64, u64, usize)>,
    cached_custom_meta: Vec<Option<CachedCustomDrawMeta>>,
    custom_lod_state: HashMap<u64, u8>,
    scratch_shadow_custom_draws: Vec<(usize, usize)>,
    scratch_shadow_alpha_custom_draws: Vec<(usize, usize, usize)>,
    synced_custom_meshes_version: u64,
    scratch_local_shadow_jobs: Vec<LocalShadowTileJob>,
    scratch_scored_lights: Vec<(usize, f32)>,
    scratch_partitioned_lights: Vec<usize>,
    volumetric_ubo_is_disabled: [bool; FRAMES_IN_FLIGHT],
    last_uploaded_skin_version: [Option<u64>; FRAMES_IN_FLIGHT],
    packed_skin_version: Option<u64>,
    last_seen_skin_version: u64,
    frame_skin_offsets: HashMap<u32, (u32, u32)>,
    frame_skin_has_neg_det: HashSet<u32>,
    adapted_ev: f32,
    last_ae_reset_seq: u64,
    last_ae_instant: Instant,
    ae_hist_pool: vk::DescriptorPool,
    ae_hist_dsl: vk::DescriptorSetLayout,
    ae_hist_pipe_layout: vk::PipelineLayout,
    ae_hist_pipeline: vk::Pipeline,
    ae_hist_sets: [vk::DescriptorSet; FRAMES_IN_FLIGHT],
    ae_hist_bufs: [BufferAlloc; FRAMES_IN_FLIGHT],
    ae_hist_written: [bool; FRAMES_IN_FLIGHT],
    ae_last_histogram_samples: u64,
    cloud_elapsed_secs: f32,
    prev_cloud_reactor_pos: HashMap<u64, [f32; 3]>,
    cloud_reactor_vels: HashMap<u64, [f32; 3]>,
    smoke_wake_holes: Vec<SmokeWakeHole>,
    last_wake_drop_pos: HashMap<u64, [f32; 3]>,
    scratch_skin_palette_data: Vec<[f32; 4]>,
    logged_material_diag: HashSet<String>,
    pending_material_diag: Vec<String>,
    pub quirks: DeviceQuirks,
}

impl VulkanLiveRenderer {
    /// Creates a live Vulkan PBR renderer bound to an Android `ANativeWindow`.
    ///
    /// # Safety
    /// `native_window` must be a valid, non-null `ANativeWindow` pointer that remains alive
    /// until `detach_surface()` or `Drop` destroys the Vulkan surface.
    #[cfg(target_os = "android")]
    pub unsafe fn new_android(
        native_window: *mut std::ffi::c_void,
        width: u32,
        height: u32,
        initial_params: LiveSceneParams,
    ) -> Result<Self, RenderError> {
        assert!(!native_window.is_null(), "ANativeWindow pointer must be non-null");
        let entry = unsafe { ash::Entry::load() }.map_err(|_| RenderError::NoSuitableDevice)?;

        let app_info = vk::ApplicationInfo::default()
            .application_name(c"BludosBittenEngine")
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_name(c"BBE")
            .engine_version(vk::make_api_version(0, 0, 1, 0))
            .api_version(vk::API_VERSION_1_1);

        let ext_names = [
            ash::khr::surface::NAME.as_ptr(),
            ash::khr::android_surface::NAME.as_ptr(),
        ];
        let create_info = vk::InstanceCreateInfo::default()
            .application_info(&app_info)
            .enabled_extension_names(&ext_names);

        let instance = unsafe { entry.create_instance(&create_info, None) }
            .map_err(RenderError::Vulkan)?;
        let surface_loader = ash::khr::surface::Instance::new(&entry, &instance);
        let android_surface_loader = ash::khr::android_surface::Instance::new(&entry, &instance);

        let surface_ci = vk::AndroidSurfaceCreateInfoKHR::default().window(native_window);
        let surface = unsafe { android_surface_loader.create_android_surface(&surface_ci, None) }
            .map_err(RenderError::Vulkan)?;

        Self::init_with_surface(
            entry,
            instance,
            surface_loader,
            surface,
            width,
            height,
            initial_params,
        )
    }

    pub fn new_headless(
        width: u32,
        height: u32,
        initial_params: LiveSceneParams,
        quirks_override: Option<DeviceQuirks>,
    ) -> Result<Self, RenderError> {
        let entry = unsafe { ash::Entry::load() }
            .map_err(|e| RenderError::ShaderCompile(format!("Vulkan loader: {e}")))?;
        let app_name = c"BBEHeadless";
        let engine_name = c"BludosBittenEngine";
        let app_info = vk::ApplicationInfo::default()
            .application_name(app_name)
            .application_version(vk::make_api_version(0, 0, 1, 0))
            .engine_name(engine_name)
            .engine_version(vk::make_api_version(0, 0, 1, 0))
            .api_version(vk::API_VERSION_1_1);
        let create_info = vk::InstanceCreateInfo::default().application_info(&app_info);
        let instance = unsafe { entry.create_instance(&create_info, None) }
            .map_err(RenderError::Vulkan)?;
        Self::init_internal(entry, instance, None, width, height, initial_params, quirks_override)
    }

    pub fn init_with_surface(
        entry: ash::Entry,
        instance: ash::Instance,
        surface_loader: ash::khr::surface::Instance,
        surface: vk::SurfaceKHR,
        width: u32,
        height: u32,
        initial_params: LiveSceneParams,
    ) -> Result<Self, RenderError> {
        Self::init_internal(
            entry,
            instance,
            Some((surface_loader, surface)),
            width,
            height,
            initial_params,
            None,
        )
    }

    fn init_internal(
        entry: ash::Entry,
        instance: ash::Instance,
        surface_ctx: Option<(ash::khr::surface::Instance, vk::SurfaceKHR)>,
        width: u32,
        height: u32,
        initial_params: LiveSceneParams,
        quirks_override: Option<DeviceQuirks>,
    ) -> Result<Self, RenderError> {
        let shadow_spv = compile_wgsl(LIVE_SHADOW_WGSL, "vs_shadow", "fs_shadow")?;
        let depth_prepass_spv = compile_wgsl(DEPTH_PREPASS_WGSL, "vs_depth", "fs_depth")?;
        let shadow_alpha_spv =
            compile_wgsl(LIVE_SHADOW_ALPHA_WGSL, "vs_shadow_alpha", "fs_shadow_alpha")?;
        let sky_spv = compile_wgsl(SKYBOX_LUT_WGSL, "vs_skybox", "fs_skybox")?;
        let pbr_opaque_src = compose_pbr_wgsl(PbrShaderKey::RIGID_OPAQUE);
        let pbr_opaque_spv = compile_wgsl(&pbr_opaque_src, "vs_pbr", "fs_pbr")?;
        let pbr_fast_src = compose_pbr_wgsl(PbrShaderKey::RIGID_FAST_OPAQUE);
        let pbr_fast_spv = compile_wgsl(&pbr_fast_src, "vs_pbr", "fs_pbr")?;
        let pbr_src = compose_pbr_wgsl(PbrShaderKey::RIGID_ALPHA);
        let pbr_spv = compile_wgsl(&pbr_src, "vs_pbr", "fs_pbr")?;
        let grid_spv = compile_wgsl(GRID_WGSL, "vs_grid", "fs_grid")?;
        let outline_spv = compile_wgsl(OUTLINE_WGSL, "vs_outline", "fs_outline")?;
        let outline_alpha_spv =
            compile_wgsl(OUTLINE_ALPHA_WGSL, "vs_outline_alpha", "fs_outline_alpha")?;
        let pbr_skinned_opaque_src = compose_pbr_wgsl(PbrShaderKey::SKINNED_OPAQUE);
        let pbr_skinned_opaque_spv = compile_wgsl_spirv(&pbr_skinned_opaque_src)?;
        let pbr_skinned_src = compose_pbr_wgsl(PbrShaderKey::SKINNED_ALPHA);
        let pbr_skinned_spv = compile_wgsl_spirv(&pbr_skinned_src)?;
        let depth_prepass_skinned_spv = compile_wgsl_spirv(DEPTH_PREPASS_SKINNED_WGSL)?;
        let shadow_skinned_spv = compile_wgsl_spirv(LIVE_SHADOW_SKINNED_WGSL)?;
        let shadow_alpha_skinned_spv = compile_wgsl_spirv(LIVE_SHADOW_ALPHA_SKINNED_WGSL)?;
        let outline_skinned_spv = compile_wgsl_spirv(OUTLINE_SKINNED_WGSL)?;
        let outline_alpha_skinned_spv = compile_wgsl_spirv(OUTLINE_ALPHA_SKINNED_WGSL)?;
        let particle_spv = compile_wgsl(PARTICLE_WGSL, "vs_particle", "fs_particle")?;
        let debug_line_spv = compile_wgsl(DEBUG_LINE_WGSL, "vs_debug_line", "fs_debug_line")?;
        let gizmo_spv = compile_wgsl(GIZMO_WGSL, "vs_gizmo", "fs_gizmo")?;
        let bloom_down_spv = compile_wgsl(BLOOM_DOWN_WGSL, "vs_bloom", "fs_bloom_down")?;
        let bloom_up_spv = compile_wgsl(BLOOM_UP_WGSL, "vs_bloom", "fs_bloom_up")?;
        let gtao_spv = compile_wgsl(GTAO_WGSL, "vs_ao", "fs_gtao")?;
        let ao_blur_fs_name: &CStr = if AO_BLUR_WGSL.contains("fn fs_ao_blur(") {
            c"fs_ao_blur"
        } else {
            c"fs_ao_blur_h"
        };
        let ao_blur_spv = compile_wgsl(
            AO_BLUR_WGSL,
            "vs_ao",
            ao_blur_fs_name.to_str().unwrap_or("fs_ao_blur"),
        )?;
        let vol_march_spv = compile_wgsl(VOLUMETRIC_MARCH_WGSL, "vs_vol", "fs_vol_march")?;
        let vol_blur_spv = compile_wgsl(VOLUMETRIC_BLUR_WGSL, "vs_vol", "fs_vol_blur")?;
        let postfx_fast_spv = compile_wgsl(POSTFX_FAST_WGSL, "vs_postfx", "fs_postfx_fast")?;
        let postfx_full_spv = compile_wgsl(POSTFX_WGSL, "vs_postfx", "fs_postfx_composite")?;

        let physical_devices = unsafe { instance.enumerate_physical_devices() }
            .map_err(RenderError::Vulkan)?;

        let mut chosen = None;
        for pd in physical_devices {
            let props = unsafe { instance.get_physical_device_properties(pd) };
            if props.api_version < vk::API_VERSION_1_1 {
                continue;
            }
            let qprops = unsafe { instance.get_physical_device_queue_family_properties(pd) };
            for (idx, q) in qprops.iter().enumerate() {
                let present = match &surface_ctx {
                    Some((sl, surf)) => unsafe {
                        sl.get_physical_device_surface_support(pd, idx as u32, *surf)
                            .unwrap_or(false)
                    },
                    None => true,
                };
                if q.queue_flags.contains(vk::QueueFlags::GRAPHICS) && present {
                    let name = unsafe {
                        CStr::from_ptr(props.device_name.as_ptr())
                            .to_string_lossy()
                            .into_owned()
                    };
                    let quirks = quirks_override
                        .unwrap_or_else(|| DeviceQuirks::detect(props.vendor_id, &name, props.api_version));
                    let ts_valid_bits = q.timestamp_valid_bits;
                    chosen = Some((pd, idx as u32, quirks, name, ts_valid_bits));
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
        }

        let (physical_device, queue_family, quirks, device_name, ts_valid_bits) =
            chosen.ok_or(RenderError::NoSuitableDevice)?;

        let priorities = [1.0f32];
        let queue_ci = [vk::DeviceQueueCreateInfo::default()
            .queue_family_index(queue_family)
            .queue_priorities(&priorities)];
        let supported_features =
            unsafe { instance.get_physical_device_features(physical_device) };
        let physical_device_properties =
            unsafe { instance.get_physical_device_properties(physical_device) };
        let supports_wireframe = supported_features.fill_mode_non_solid == vk::TRUE;
        let supports_anisotropy = supported_features.sampler_anisotropy != 0;
        let max_anisotropy = if supports_anisotropy {
            let tier_cap = quirks.max_anisotropy();
            physical_device_properties
                .limits
                .max_sampler_anisotropy
                .clamp(1.0, tier_cap)
        } else {
            1.0
        };
        let enabled_features = vk::PhysicalDeviceFeatures::default()
            .fill_mode_non_solid(supports_wireframe)
            .sampler_anisotropy(supports_anisotropy);
        let is_headless = surface_ctx.is_none();
        let dev_exts_swap = [ash::khr::swapchain::NAME.as_ptr()];
        let dev_exts: &[*const std::ffi::c_char] = if is_headless { &[] } else { &dev_exts_swap };
        let dev_ci = vk::DeviceCreateInfo::default()
            .queue_create_infos(&queue_ci)
            .enabled_extension_names(dev_exts)
            .enabled_features(&enabled_features);

        let device = unsafe { instance.create_device(physical_device, &dev_ci, None) }
            .map_err(RenderError::Vulkan)?;
        let alloc_guard = crate::vk_allocator::DeviceAllocGuard::register(&device);
        let pipeline_cache_dir =
            std::env::var_os("BBE_PIPELINE_CACHE_DIR").map(std::path::PathBuf::from);
        let pipeline_cache = load_pipeline_cache(
            &device,
            &physical_device_properties,
            pipeline_cache_dir.as_deref(),
        );
        let graphics_queue = unsafe { device.get_device_queue(queue_family, 0) };
        let swapchain_loader = if is_headless {
            None
        } else {
            Some(ash::khr::swapchain::Device::new(&instance, &device))
        };

        let timestamp_period_ns = physical_device_properties.limits.timestamp_period;
        let timestamp_pool = if ts_valid_bits > 0 && timestamp_period_ns > 0.0 {
            let qp_ci = vk::QueryPoolCreateInfo::default()
                .query_type(vk::QueryType::TIMESTAMP)
                .query_count(TIMESTAMP_QUERIES_PER_FRAME * FRAMES_IN_FLIGHT as u32);
            unsafe { device.create_query_pool(&qp_ci, None) }.ok()
        } else {
            None
        };

        let surface_format = match &surface_ctx {
            Some((sl, surf)) => {
                let formats = unsafe {
                    sl.get_physical_device_surface_formats(physical_device, *surf)
                }
                .map_err(RenderError::Vulkan)?;
                if formats.is_empty() {
                    return Err(RenderError::NoSuitableDevice);
                }
                formats
                    .iter()
                    .copied()
                    .find(|f| {
                        f.format == vk::Format::R8G8B8A8_UNORM
                            || f.format == vk::Format::B8G8R8A8_UNORM
                    })
                    .or_else(|| {
                        formats.iter().copied().find(|f| {
                            f.format == vk::Format::R8G8B8A8_SRGB
                                || f.format == vk::Format::B8G8R8A8_SRGB
                        })
                    })
                    .unwrap_or(formats[0])
            }
            None => vk::SurfaceFormatKHR {
                format: vk::Format::R8G8B8A8_UNORM,
                color_space: vk::ColorSpaceKHR::SRGB_NONLINEAR,
            },
        };

        let shadow_depth_format = select_shadow_depth_format(
            &instance,
            physical_device,
            quirks.prefer_16bit_shadows(),
        );
        let hdr_format = select_hdr_format(&instance, physical_device, quirks.use_r11g11b10f_hdr);
        let bloom_format =
            select_bloom_hdr_format(&instance, physical_device, quirks.use_r11g11b10f_hdr);
        let ao_format = select_ao_packed_format(&instance, physical_device);
        let vol_format = select_volumetric_format(&instance, physical_device);
        let depth_format =
            select_sampled_depth_format(&instance, physical_device, false);
        let sky_env_format = select_sky_env_format(&instance, physical_device);

        let pool_ci = vk::CommandPoolCreateInfo::default()
            .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER)
            .queue_family_index(queue_family);
        let command_pool = unsafe { device.create_command_pool(&pool_ci, None) }
            .map_err(RenderError::Vulkan)?;
        let alloc_ci = vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(FRAMES_IN_FLIGHT as u32);
        let cmd_vec = unsafe { device.allocate_command_buffers(&alloc_ci) }
            .map_err(RenderError::Vulkan)?;
        let command_buffers = [cmd_vec[0], cmd_vec[1]];

        let shadow_rp = create_shadow_render_pass(&device, shadow_depth_format)?;
        let local_shadow_rp = create_shadow_render_pass(&device, shadow_depth_format)?;
        let local_shadow_rp_load = create_shadow_render_pass_load(&device, shadow_depth_format)?;
        let scene_rp_depth_discard = create_offscreen_scene_render_pass(
            &device,
            hdr_format,
            depth_format,
            vk::AttachmentStoreOp::DONT_CARE,
        )?;
        let scene_rp_depth_store = create_offscreen_scene_render_pass(
            &device,
            hdr_format,
            depth_format,
            vk::AttachmentStoreOp::STORE,
        )?;
        let bloom_rp = create_postfx_overwrite_render_pass(&device, bloom_format)?;
        let custom_postfx_rp = create_postfx_overwrite_render_pass(&device, hdr_format)?;
        let ao_rp = create_ao_render_pass(&device, ao_format)?;
        let vol_rp = create_postfx_overwrite_render_pass(&device, vol_format)?;
        let swapchain_rp =
            create_swapchain_render_pass(&device, surface_format.format, is_headless)?;

        let (
            swapchain,
            logical_extent,
            physical_extent,
            pre_transform,
            image_views,
            framebuffers,
            render_finished,
            headless_image,
            headless_readback,
        ) = if let (Some((sl, surf)), Some(sw_loader)) = (&surface_ctx, &swapchain_loader) {
            let (sc, log_ext, phys_ext, pre_xform, views, fbs, rf) = create_swapchain_bundle(
                sl,
                sw_loader,
                physical_device,
                &device,
                *surf,
                surface_format,
                swapchain_rp,
                width.max(1),
                height.max(1),
                vk::SwapchainKHR::null(),
                initial_params.vsync_mailbox,
            )?;
            (Some(sc), log_ext, phys_ext, pre_xform, views, fbs, rf, None, None)
        } else {
            let ext = vk::Extent2D {
                width: width.max(1),
                height: height.max(1),
            };
            let img = create_image(
                &instance,
                physical_device,
                &device,
                ext.width,
                ext.height,
                surface_format.format,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::TRANSFER_SRC,
                vk::ImageAspectFlags::COLOR,
            )?;
            let fb = create_framebuffer(&device, swapchain_rp, &[img.view], ext.width, ext.height)?;
            let readback_bytes = (ext.width as usize) * (ext.height as usize) * 4;
            let readback = create_buffer(
                &instance,
                physical_device,
                &device,
                readback_bytes as u64,
                vk::BufferUsageFlags::TRANSFER_DST,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?;
            (
                None,
                ext,
                ext,
                vk::SurfaceTransformFlagsKHR::IDENTITY,
                Vec::new(),
                vec![fb],
                Vec::new(),
                Some(img),
                Some(readback),
            )
        };
        let (surface_loader, surface) = match surface_ctx {
            Some((sl, surf)) => (Some(sl), Some(surf)),
            None => (None, None),
        };

        let init_vp = resolve_viewport_3d(initial_params.viewport_rect_px, logical_extent);
        let max_framebuffer_extent = vk::Extent2D {
            width: physical_device_properties.limits.max_framebuffer_width.max(1),
            height: physical_device_properties.limits.max_framebuffer_height.max(1),
        };
        let init_render_scale = effective_render_scale(initial_params.render_scale, &quirks);
        let hdr_extent = compute_hdr_extent(
            init_vp,
            logical_extent,
            init_render_scale,
            max_framebuffer_extent,
        );

        let (hdr_color_img, hdr_depth_img, hdr_depth_transient_img, scene_fb_discard, scene_fb_store) =
            create_offscreen_scene_target(
                &instance,
                physical_device,
                &device,
                scene_rp_depth_discard,
                scene_rp_depth_store,
                hdr_format,
                depth_format,
                hdr_extent,
            )?;
        let hdr_color_custom_fb = create_framebuffer(
            &device,
            custom_postfx_rp,
            &[hdr_color_img.view],
            hdr_extent.width.max(1),
            hdr_extent.height.max(1),
        )?;

        let (bloom_imgs, bloom_up_imgs, bloom_extents, bloom_fbs, bloom_up_fbs) =
            create_bloom_pyramid_targets(
                &instance,
                physical_device,
                &device,
                bloom_rp,
                bloom_format,
                hdr_extent,
            )?;

        let init_ao_extent =
            compute_scaled_extent(hdr_extent, initial_params.ao_resolution_scale);
        let (ao_raw_img, ao_blur_img, ao_extent, ao_raw_fb, ao_blur_fb) = create_ao_targets(
            &instance,
            physical_device,
            &device,
            ao_rp,
            ao_format,
            init_ao_extent,
        )?;

        let init_vol_enabled = volumetric_pass_active(&initial_params);
        let (vol_raw_img, vol_blur_img, vol_extent, vol_raw_fb, vol_blur_fb) = if init_vol_enabled {
            let init_vol_extent =
                compute_volumetric_extent(hdr_extent, initial_params.volumetric_resolution_scale);
            let (raw, blur, ext, raw_fb, blur_fb) = create_volumetric_targets(
                &instance,
                physical_device,
                &device,
                vol_rp,
                vol_format,
                init_vol_extent,
            )?;
            (Some(raw), Some(blur), ext, Some(raw_fb), Some(blur_fb))
        } else {
            (None, None, vk::Extent2D::default(), None, None)
        };

        let mut init_postfx_imgs = Vec::with_capacity(BLOOM_MIP_COUNT + BLOOM_UP_COUNT + 4);
        for img in &bloom_imgs {
            init_postfx_imgs.push(img.image);
        }
        for img in &bloom_up_imgs {
            init_postfx_imgs.push(img.image);
        }
        init_postfx_imgs.push(ao_raw_img.image);
        init_postfx_imgs.push(ao_blur_img.image);
        if let Some(ref img) = vol_raw_img {
            init_postfx_imgs.push(img.image);
        }
        if let Some(ref img) = vol_blur_img {
            init_postfx_imgs.push(img.image);
        }
        transition_offscreen_images_initial(
            &device,
            graphics_queue,
            command_pool,
            &init_postfx_imgs,
            hdr_depth_img.image,
            depth_format,
        )?;

        let max_shadow = 4096;
        let shadow_size = initial_params.shadow_resolution.clamp(256, max_shadow);
        let (shadow_img, shadow_layer_views) = create_csm_shadow_image(
            &instance,
            physical_device,
            &device,
            shadow_size,
            shadow_depth_format,
        )?;
        let shadow_fbs = create_csm_framebuffers(
            &device,
            shadow_rp,
            &shadow_layer_views,
            shadow_size,
        )?;
        let dummy_depth_img = create_dummy_depth_image(
            &instance,
            physical_device,
            &device,
            graphics_queue,
            command_pool,
        )?;
        let local_shadow_img: Option<ImageAlloc> = None;
        let local_shadow_fb: Option<vk::Framebuffer> = None;

        let mut gpu_custom_meshes: HashMap<String, GpuCachedCustomMesh> = HashMap::new();
        for (path, arc_mesh) in &initial_params.custom_meshes {
            if !arc_mesh.positions.is_empty() && arc_mesh.indices.len() >= 3 {
                let cached = upload_gpu_custom_mesh(
                    &instance,
                    physical_device,
                    &device,
                    arc_mesh,
                )?;
                gpu_custom_meshes.insert(path.clone(), cached);
            }
        }
        let init_prim_objects =
            primitive_objects_only(&initial_params.objects, &initial_params.custom_meshes);
        let (mesh, draw_batches) =
            build_scene_mesh_batches(&init_prim_objects, &initial_params.custom_meshes);
        let index_count = mesh.indices.len() as u32;
        let pos_buf = create_buffer_with_data(
            &instance,
            physical_device,
            &device,
            &mesh.positions,
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        let attr_buf = create_buffer_with_data(
            &instance,
            physical_device,
            &device,
            &mesh.attributes,
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        let (idx_buf, scene_index_type) = create_index_buffer_auto(
            &instance,
            physical_device,
            &device,
            &mesh.indices,
            mesh.positions.len(),
        )?;
        let init_outline_objects = selected_primitive_outline_objects(&initial_params);
        let (init_outline_verts, init_outline_indices) =
            build_selection_outline_mesh(&init_outline_objects, &initial_params.custom_meshes);
        let init_custom_shadow_hash =
            custom_shadow_hash(&initial_params.objects, &initial_params.custom_meshes);
        let outline_index_count = init_outline_indices.len() as u32;
        let outline_vb = create_buffer_with_data(
            &instance,
            physical_device,
            &device,
            &init_outline_verts,
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?;
        let outline_ib = create_buffer_with_data(
            &instance,
            physical_device,
            &device,
            &init_outline_indices,
            vk::BufferUsageFlags::INDEX_BUFFER,
        )?;

        let atmo_params = initial_params.atmosphere_params();
        let cached_sky_sh =
            bake_atmosphere_sh(&atmo_params, SKY_SH_SAMPLES).convolve_lambertian();
        let mut init_local_jobs = Vec::new();
        let mut init_scored_lights = Vec::new();
        let mut init_partitioned = Vec::new();
        let (init_scene, init_atmo, init_local_shadow, _) = build_uniforms_with_local_shadows_into(
            &initial_params,
            logical_extent,
            &cached_sky_sh,
            0,
            [0.0; 4],
            supports_wireframe,
            None,
            None,
            LOCAL_SHADOW_ATLAS_SIZE,
            false,
            &mut init_local_jobs,
            &mut init_scored_lights,
            &mut init_partitioned,
            None,
            Some(None),
        );

        let scene_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_scene),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_scene),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let local_shadow_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_local_shadow),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_local_shadow),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let atmo_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_atmo),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_atmo),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let init_gizmo = GizmoUniform {
            view_proj: init_scene.view_proj,
            ring_alphas: [1.0, 1.0, 1.0, 1.0],
            view_dir_and_mode: [0.0, 0.0, 1.0, 0.0],
            origin_and_pad: [0.0, 0.0, 0.0, 0.0],
        };
        let gizmo_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_gizmo),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_gizmo),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let init_particle_u = ParticleUniform {
            view_proj: init_scene.view_proj,
            flags: [0.0, 0.0, 0.0, 0.0],
        };
        let particle_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_particle_u),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_particle_u),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let init_outline = OutlineUniform {
            view_proj: init_scene.view_proj,
            camera_pos: init_scene.camera_pos,
            outline_color: OUTLINE_VISIBLE_COLOR,
            screen_params: [
                hdr_extent.width.max(1) as f32,
                hdr_extent.height.max(1) as f32,
                2.5,
                0.0,
            ],
        };
        let outline_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_outline),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_outline),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let mut init_postfx = build_postfx_uniform(
            &initial_params,
            hdr_extent,
            None,
            surface_format.format,
            0,
            [0.0; 4],
        );
        init_postfx.pre_transform_mat = pre_transform_wgsl_mat2(pre_transform);
        let postfx_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_postfx),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_postfx),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let init_vol = VolumetricUniform::default();
        let volumetric_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_vol),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_vol),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let bloom_ubo_bytes = vec![0u8; BLOOM_PASS_SLOTS * BLOOM_UBO_STRIDE];
        let bloom_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &bloom_ubo_bytes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &bloom_ubo_bytes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let init_ao = build_ao_uniform(
            &initial_params,
            hdr_extent,
            ao_extent,
            init_vp,
        );
        let ao_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_ao),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                std::slice::from_ref(&init_ao),
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let gizmo_vb_size = (GIZMO_MAX_VERTICES * std::mem::size_of::<GizmoVertex>()) as u64;
        let gizmo_ib_size = (GIZMO_MAX_INDICES * std::mem::size_of::<u32>()) as u64;
        let host_props =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let gizmo_vbs = [
            create_buffer(
                &instance,
                physical_device,
                &device,
                gizmo_vb_size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                host_props,
            )?,
            create_buffer(
                &instance,
                physical_device,
                &device,
                gizmo_vb_size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                host_props,
            )?,
        ];
        let gizmo_ibs = [
            create_buffer(
                &instance,
                physical_device,
                &device,
                gizmo_ib_size,
                vk::BufferUsageFlags::INDEX_BUFFER,
                host_props,
            )?,
            create_buffer(
                &instance,
                physical_device,
                &device,
                gizmo_ib_size,
                vk::BufferUsageFlags::INDEX_BUFFER,
                host_props,
            )?,
        ];
        let particle_vb_size = (PARTICLE_MAX_VERTICES * std::mem::size_of::<ParticleVertex>()) as u64;
        let particle_ib_size = (PARTICLE_MAX_INDICES * std::mem::size_of::<u32>()) as u64;
        let debug_line_vb_size = (DEBUG_LINE_MAX_VERTICES * std::mem::size_of::<GizmoVertex>()) as u64;
        let particle_vbs = [
            create_buffer(
                &instance,
                physical_device,
                &device,
                particle_vb_size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                host_props,
            )?,
            create_buffer(
                &instance,
                physical_device,
                &device,
                particle_vb_size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                host_props,
            )?,
        ];
        let particle_ibs = [
            create_buffer(
                &instance,
                physical_device,
                &device,
                particle_ib_size,
                vk::BufferUsageFlags::INDEX_BUFFER,
                host_props,
            )?,
            create_buffer(
                &instance,
                physical_device,
                &device,
                particle_ib_size,
                vk::BufferUsageFlags::INDEX_BUFFER,
                host_props,
            )?,
        ];
        let debug_line_vbs = [
            create_buffer(
                &instance,
                physical_device,
                &device,
                debug_line_vb_size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                host_props,
            )?,
            create_buffer(
                &instance,
                physical_device,
                &device,
                debug_line_vb_size,
                vk::BufferUsageFlags::VERTEX_BUFFER,
                host_props,
            )?,
        ];

        let dfg_img = if let Some((w, h, bytes)) = DfgLut::embedded_rg16f_bytes() {
            upload_rg16f_image(
                &instance,
                physical_device,
                &device,
                graphics_queue,
                command_pool,
                w,
                h,
                bytes,
            )?
        } else {
            let dfg_lut = DfgLut::generate_default();
            let dfg_bytes = dfg_lut.to_rg16f_bytes();
            upload_rg16f_image(
                &instance,
                physical_device,
                &device,
                graphics_queue,
                command_pool,
                dfg_lut.width(),
                dfg_lut.height(),
                &dfg_bytes,
            )?
        };
        let sky_env_img = create_sky_env_image(
            &instance,
            physical_device,
            &device,
            sky_env_format,
        )?;
        upload_sky_env_mips(
            &instance,
            physical_device,
            &device,
            graphics_queue,
            command_pool,
            sky_env_img.image,
            sky_env_format,
            &atmo_params,
        )?;
        let refl_probe_env_img = create_refl_probe_env_image(
            &instance,
            physical_device,
            &device,
        )?;
        upload_refl_probe_env_mips(
            &instance,
            physical_device,
            &device,
            graphics_queue,
            command_pool,
            refl_probe_env_img.image,
            &[],
            true,
        )?;
        let sky_trans_img = create_image(
            &instance,
            physical_device,
            &device,
            TRANSMITTANCE_LUT_WIDTH,
            TRANSMITTANCE_LUT_HEIGHT,
            vk::Format::R16G16B16A16_SFLOAT,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
        )?;
        upload_rgba16f_to_existing_image(
            &instance,
            physical_device,
            &device,
            graphics_queue,
            command_pool,
            sky_trans_img.image,
            TRANSMITTANCE_LUT_WIDTH,
            TRANSMITTANCE_LUT_HEIGHT,
            &TransmittanceLut::bake(atmo_params.turbidity).to_rgba16f_bytes(),
        )?;
        let shadow_sampler = create_shadow_sampler(&device)?;
        let shadow_compare_sampler = create_shadow_compare_sampler(&device)?;
        let csm_compare_sampler = create_csm_compare_sampler(&device)?;
        let dfg_sampler = create_sampler(&device, vk::Filter::LINEAR)?;
        let sky_env_sampler = create_sky_env_sampler(&device, quirks.use_nearest_sky_env_mips())?;
        let postfx_sampler = create_sampler(&device, vk::Filter::LINEAR)?;

        let pbr_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(5)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(6)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(7)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
            vk::DescriptorSetLayoutBinding::default()
                .binding(8)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(9)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(10)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(11)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(12)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let pbr_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&pbr_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let texture_cache = GpuTextureCache::new(
            &instance,
            physical_device,
            &device,
            graphics_queue,
            command_pool,
            max_anisotropy,
        )?;
        let default_mat_u = PbrMaterialUniform::default();
        let mut init_mat_bytes = vec![0u8; MAX_MATERIAL_SLOTS * MATERIAL_UBO_STRIDE];
        let mat_slice = unsafe {
            std::slice::from_raw_parts(
                (&default_mat_u as *const PbrMaterialUniform) as *const u8,
                std::mem::size_of::<PbrMaterialUniform>(),
            )
        };
        for slot in 0..MAX_MATERIAL_SLOTS {
            let off = slot * MATERIAL_UBO_STRIDE;
            init_mat_bytes[off..off + mat_slice.len()].copy_from_slice(mat_slice);
        }
        let material_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &init_mat_bytes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &init_mat_bytes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];

        let material_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(6)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(7)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(8)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let material_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&material_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let total_mat_sets = (FRAMES_IN_FLIGHT * INITIAL_MATERIAL_SLOTS) as u32;
        let mat_pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: total_mat_sets,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: total_mat_sets,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: total_mat_sets * 7,
            },
        ];
        // SAFETY: device is valid; descriptor pool sizes match material_ds_layout bindings.
        let initial_mat_pool = unsafe {
            device
                .create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(total_mat_sets)
                        .pool_sizes(&mat_pool_sizes),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let material_ds_pools = vec![initial_mat_pool];
        let mat_alloc_layouts = vec![material_ds_layout; total_mat_sets as usize];
        // SAFETY: initial_mat_pool has capacity for total_mat_sets sets of material_ds_layout.
        let mat_sets_vec = unsafe {
            device
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(initial_mat_pool)
                        .set_layouts(&mat_alloc_layouts),
                )
                .map_err(RenderError::Vulkan)?
        };
        let mut material_sets = std::array::from_fn(|_| vec![vk::DescriptorSet::null(); INITIAL_MATERIAL_SLOTS]);
        let mut material_slot_views =
            std::array::from_fn(|_| vec![None; INITIAL_MATERIAL_SLOTS]);
        let default_views = MaterialSlotViews {
            sampler: texture_cache.sampler(),
            albedo: texture_cache.white_view(),
            emission: texture_cache.black_view(),
            normal: texture_cache.flat_normal_view(),
            orm: texture_cache.white_linear_view(),
            ao: texture_cache.white_linear_view(),
            metallic: texture_cache.white_linear_view(),
            roughness: texture_cache.white_linear_view(),
        };
        for fi in 0..FRAMES_IN_FLIGHT {
            for slot in 0..INITIAL_MATERIAL_SLOTS {
                let ds = mat_sets_vec[fi * INITIAL_MATERIAL_SLOTS + slot];
                material_sets[fi][slot] = ds;
                material_slot_views[fi][slot] = Some(default_views);
                let ubo_info = [vk::DescriptorBufferInfo::default()
                    .buffer(material_ubos[fi].buffer)
                    .offset((slot * MATERIAL_UBO_STRIDE) as u64)
                    .range(std::mem::size_of::<PbrMaterialUniform>() as u64)];
                let smp_info =
                    [vk::DescriptorImageInfo::default().sampler(default_views.sampler)];
                let albedo_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.albedo)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let emission_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.emission)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let normal_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.normal)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let orm_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.orm)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let ao_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.ao)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let metallic_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.metallic)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let roughness_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.roughness)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let mat_writes = [
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                        .buffer_info(&ubo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&smp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&albedo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(3)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&emission_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(4)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&normal_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(5)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&orm_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(6)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&ao_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(7)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&metallic_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(8)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&roughness_info),
                ];
                unsafe { device.update_descriptor_sets(&mat_writes, &[]) };
            }
        }

        let sky_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let sky_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&sky_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let gizmo_bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)];
        let gizmo_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&gizmo_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let particle_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let particle_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&particle_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let outline_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(7)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX),
        ];
        let outline_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&outline_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let bloom_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let bloom_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bloom_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let bloom_up_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let bloom_up_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bloom_up_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let gtao_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let gtao_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&gtao_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };



        let vol_march_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let vol_march_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&vol_march_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let vol_blur_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let vol_blur_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&vol_blur_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let postfx_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(6)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(7)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let postfx_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&postfx_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let custom_postfx_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
            vk::DescriptorSetLayoutBinding::default()
                .binding(3)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::FRAGMENT),
        ];
        let custom_postfx_ds_layout = unsafe {
            device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&custom_postfx_bindings),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let sets_per_frame = 12 + BLOOM_PASS_SLOTS;
        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: (FRAMES_IN_FLIGHT * (sets_per_frame + 10)) as u32,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC,
                descriptor_count: (FRAMES_IN_FLIGHT * 4) as u32,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: (FRAMES_IN_FLIGHT * (BLOOM_PASS_SLOTS + BLOOM_UP_SET_COUNT + 40)) as u32,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: (FRAMES_IN_FLIGHT * (BLOOM_PASS_SLOTS + 26)) as u32,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::STORAGE_BUFFER,
                descriptor_count: (FRAMES_IN_FLIGHT * 4) as u32,
            },
        ];
        let ds_pool = unsafe {
            device
                .create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets((FRAMES_IN_FLIGHT * sets_per_frame) as u32)
                        .pool_sizes(&pool_sizes),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let mut alloc_layouts = Vec::with_capacity(FRAMES_IN_FLIGHT * sets_per_frame);
        alloc_layouts.extend_from_slice(&[
            pbr_ds_layout,
            pbr_ds_layout,
            sky_ds_layout,
            sky_ds_layout,
            gizmo_ds_layout,
            gizmo_ds_layout,
            postfx_ds_layout,
            postfx_ds_layout,
            gtao_ds_layout,
            gtao_ds_layout,
            gtao_ds_layout,
            gtao_ds_layout,
            vol_march_ds_layout,
            vol_march_ds_layout,
            vol_blur_ds_layout,
            vol_blur_ds_layout,
        ]);
        for _ in 0..FRAMES_IN_FLIGHT {
            for _ in 0..BLOOM_MIP_COUNT {
                alloc_layouts.push(bloom_ds_layout);
            }
            for _ in 0..BLOOM_UP_SET_COUNT {
                alloc_layouts.push(bloom_up_ds_layout);
            }
        }
        for _ in 0..FRAMES_IN_FLIGHT {
            alloc_layouts.push(outline_ds_layout);
        }
        for _ in 0..FRAMES_IN_FLIGHT {
            alloc_layouts.push(particle_ds_layout);
        }
        for _ in 0..(FRAMES_IN_FLIGHT * 2) {
            alloc_layouts.push(custom_postfx_ds_layout);
        }
        let sets = unsafe {
            device
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(ds_pool)
                        .set_layouts(&alloc_layouts),
                )
                .map_err(RenderError::Vulkan)?
        };
        let pbr_sets = [sets[0], sets[1]];
        let sky_sets = [sets[2], sets[3]];
        let gizmo_sets = [sets[4], sets[5]];
        let postfx_sets = [sets[6], sets[7]];
        let custom_base = sets.len() - FRAMES_IN_FLIGHT * 2;
        let custom_postfx_sets = [
            [sets[custom_base], sets[custom_base + 1]],
            [sets[custom_base + 2], sets[custom_base + 3]],
        ];
        let gtao_sets = [sets[8], sets[9]];
        let ao_blur_sets = [sets[10], sets[11]];
        let vol_march_sets = [sets[12], sets[13]];
        let vol_blur_sets = [sets[14], sets[15]];
        let mut bloom_down_sets = [[vk::DescriptorSet::null(); BLOOM_MIP_COUNT]; FRAMES_IN_FLIGHT];
        let mut bloom_up_sets = [[vk::DescriptorSet::null(); BLOOM_UP_SET_COUNT]; FRAMES_IN_FLIGHT];
        let mut cursor = 16usize;
        for fi in 0..FRAMES_IN_FLIGHT {
            for m in 0..BLOOM_MIP_COUNT {
                bloom_down_sets[fi][m] = sets[cursor];
                cursor += 1;
            }
            for m in 0..BLOOM_UP_SET_COUNT {
                bloom_up_sets[fi][m] = sets[cursor];
                cursor += 1;
            }
        }
        let mut outline_sets = [vk::DescriptorSet::null(); FRAMES_IN_FLIGHT];
        for fi in 0..FRAMES_IN_FLIGHT {
            outline_sets[fi] = sets[cursor];
            cursor += 1;
        }
        let mut particle_sets = [vk::DescriptorSet::null(); FRAMES_IN_FLIGHT];
        for fi in 0..FRAMES_IN_FLIGHT {
            particle_sets[fi] = sets[cursor];
            cursor += 1;
        }
        let particle_bound_views = [texture_cache.white_view(); FRAMES_IN_FLIGHT];

        let mut init_bone_palette = vec![[0.0f32; 4]; BONE_PALETTE_VEC4_CAPACITY];
        init_bone_palette[0] = [1.0, 0.0, 0.0, 0.0];
        init_bone_palette[1] = [0.0, 1.0, 0.0, 0.0];
        init_bone_palette[2] = [0.0, 0.0, 1.0, 0.0];
        let bone_palette_bufs = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &init_bone_palette,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &init_bone_palette,
                vk::BufferUsageFlags::STORAGE_BUFFER,
            )?,
        ];
        let init_gi_probes = vec![crate::gi::GiProbeL1::default(); crate::gi::MAX_GI_PROBES];
        let gi_probe_bufs = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &init_gi_probes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &init_gi_probes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];

        for i in 0..FRAMES_IN_FLIGHT {
            let scene_info = [vk::DescriptorBufferInfo::default()
                .buffer(scene_ubos[i].buffer)
                .offset(0)
                .range(std::mem::size_of::<SceneUniform>() as u64)];
            let shadow_img_info = [vk::DescriptorImageInfo::default()
                .image_view(shadow_img.view)
                .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
            let shadow_smp_info = [vk::DescriptorImageInfo::default().sampler(shadow_compare_sampler)];
            let csm_smp_info = [vk::DescriptorImageInfo::default().sampler(csm_compare_sampler)];
            let dfg_img_info = [vk::DescriptorImageInfo::default()
                .image_view(dfg_img.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let dfg_smp_info = [vk::DescriptorImageInfo::default().sampler(dfg_sampler)];
            let local_shadow_ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(local_shadow_ubos[i].buffer)
                .offset(0)
                .range(std::mem::size_of::<LocalShadowUniform>() as u64)];
            let local_shadow_img_info = [vk::DescriptorImageInfo::default()
                .image_view(dummy_depth_img.view)
                .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
            let bone_palette_info = [vk::DescriptorBufferInfo::default()
                .buffer(bone_palette_bufs[i].buffer)
                .offset(0)
                .range((BONE_PALETTE_VEC4_CAPACITY * std::mem::size_of::<[f32; 4]>()) as u64)];
            let sky_env_img_info = [vk::DescriptorImageInfo::default()
                .image_view(sky_env_img.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let refl_probe_img_info = [vk::DescriptorImageInfo::default()
                .image_view(refl_probe_env_img.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let sky_trans_img_info = [vk::DescriptorImageInfo::default()
                .image_view(sky_trans_img.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let sky_env_smp_info =
                [vk::DescriptorImageInfo::default().sampler(sky_env_sampler)];
            let gi_probe_info = [vk::DescriptorBufferInfo::default()
                .buffer(gi_probe_bufs[i].buffer)
                .offset(0)
                .range((crate::gi::MAX_GI_PROBES * std::mem::size_of::<crate::gi::GiProbeL1>()) as u64)];
            let atmo_info = [vk::DescriptorBufferInfo::default()
                .buffer(atmo_ubos[i].buffer)
                .offset(0)
                .range(std::mem::size_of::<AtmosphereUniform>() as u64)];
            let gizmo_info = [vk::DescriptorBufferInfo::default()
                .buffer(gizmo_ubos[i].buffer)
                .offset(0)
                .range(std::mem::size_of::<GizmoUniform>() as u64)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&scene_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&shadow_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&shadow_smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&dfg_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&dfg_smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&local_shadow_ubo_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(6)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&local_shadow_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bone_palette_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(8)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&sky_env_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(9)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&sky_env_smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(10)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&gi_probe_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(11)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&csm_smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(pbr_sets[i])
                    .dst_binding(12)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&refl_probe_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(sky_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&atmo_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(sky_sets[i])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&sky_env_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(sky_sets[i])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&sky_env_smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(sky_sets[i])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&sky_trans_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(gizmo_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&gizmo_info),
            ];
            let outline_vis_info = [vk::DescriptorBufferInfo::default()
                .buffer(outline_ubos[i].buffer)
                .offset(0)
                .range(std::mem::size_of::<OutlineUniform>() as u64)];
            let outline_writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(outline_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&outline_vis_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(outline_sets[i])
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&bone_palette_info),
            ];
            let particle_ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(particle_ubos[i].buffer)
                .offset(0)
                .range(std::mem::size_of::<ParticleUniform>() as u64)];
            let particle_img_info = [vk::DescriptorImageInfo::default()
                .image_view(particle_bound_views[i])
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let particle_smp_info =
                [vk::DescriptorImageInfo::default().sampler(texture_cache.sampler())];
            let particle_writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(particle_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&particle_ubo_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(particle_sets[i])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&particle_img_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(particle_sets[i])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&particle_smp_info),
            ];
            unsafe {
                device.update_descriptor_sets(&writes, &[]);
                device.update_descriptor_sets(&outline_writes, &[]);
                device.update_descriptor_sets(&particle_writes, &[]);
            };
        }
        let (vol_noise_img, vol_noise_sampler) = create_volumetric_noise_lut_3d(
            &instance,
            physical_device,
            &device,
            graphics_queue,
            command_pool,
        )?;
        let init_vol_raw_view = vol_raw_img
            .as_ref()
            .map(|i| i.view)
            .unwrap_or_else(|| texture_cache.black_view());
        let init_vol_blur_view = vol_blur_img
            .as_ref()
            .map(|i| i.view)
            .unwrap_or_else(|| texture_cache.black_view());
        let ae_hist_bindings = [
            vk::DescriptorSetLayoutBinding::default()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
            vk::DescriptorSetLayoutBinding::default()
                .binding(1)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE),
        ];
        // SAFETY: `device` is valid; descriptor layout, pool, pipeline, and buffers are destroyed in `Drop`.
        let ae_hist_dsl = unsafe {
            device.create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&ae_hist_bindings),
                None,
            )
        }
        .map_err(RenderError::Vulkan)?;
        let ae_hist_pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(FRAMES_IN_FLIGHT as u32),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(FRAMES_IN_FLIGHT as u32),
        ];
        let ae_hist_pool = unsafe {
            device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(FRAMES_IN_FLIGHT as u32)
                    .pool_sizes(&ae_hist_pool_sizes),
                None,
            )
        }
        .map_err(RenderError::Vulkan)?;
        let ae_dsls = [ae_hist_dsl; FRAMES_IN_FLIGHT];
        let ae_sets_vec = unsafe {
            device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(ae_hist_pool)
                    .set_layouts(&ae_dsls),
            )
        }
        .map_err(RenderError::Vulkan)?;
        let ae_hist_sets = [ae_sets_vec[0], ae_sets_vec[1]];
        let ae_hist_bytes = (AE_HISTOGRAM_BINS * std::mem::size_of::<u32>()) as u64;
        let ae_hist_bufs = [
            create_buffer(
                &instance,
                physical_device,
                &device,
                ae_hist_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?,
            create_buffer(
                &instance,
                physical_device,
                &device,
                ae_hist_bytes,
                vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
            )?,
        ];
        let ae_pc_ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(std::mem::size_of::<AutoExposurePushConstants>() as u32)];
        let ae_set_layouts = [ae_hist_dsl];
        let ae_hist_pipe_layout = unsafe {
            device.create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(&ae_set_layouts)
                    .push_constant_ranges(&ae_pc_ranges),
                None,
            )
        }
        .map_err(RenderError::Vulkan)?;
        let ae_spv = compile_wgsl_spirv(AUTO_EXPOSURE_HISTOGRAM_WGSL)?;
        let ae_mod = unsafe {
            device.create_shader_module(
                &vk::ShaderModuleCreateInfo::default().code(&ae_spv),
                None,
            )
        }
        .map_err(RenderError::Vulkan)?;
        let ae_entry = std::ffi::CString::new("cs_auto_exposure_histogram").map_err(|_| RenderError::ShaderCompile("ae entry".into()))?;
        let ae_stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(ae_mod)
            .name(&ae_entry);
        let ae_ci = [vk::ComputePipelineCreateInfo::default()
            .stage(ae_stage)
            .layout(ae_hist_pipe_layout)];
        let ae_hist_pipeline = unsafe {
            device.create_compute_pipelines(vk::PipelineCache::null(), &ae_ci, None)
        }
        .map_err(|(_, e)| RenderError::Vulkan(e))?[0];
        unsafe { device.destroy_shader_module(ae_mod, None) };
        for i in 0..FRAMES_IN_FLIGHT {
            let hdr_info = [vk::DescriptorImageInfo::default()
                .image_view(hdr_color_img.view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let buf_info = [vk::DescriptorBufferInfo::default()
                .buffer(ae_hist_bufs[i].buffer)
                .offset(0)
                .range(ae_hist_bytes)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(ae_hist_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&hdr_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ae_hist_sets[i])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                    .buffer_info(&buf_info),
            ];
            unsafe { device.update_descriptor_sets(&writes, &[]) };
        }

        update_multipass_descriptor_sets(
            &device,
            &bloom_down_sets,
            &bloom_up_sets,
            &gtao_sets,
            &ao_blur_sets,
            &vol_march_sets,
            &vol_blur_sets,
            &postfx_sets,
            hdr_color_img.view,
            hdr_depth_img.view,
            &bloom_imgs,
            &bloom_up_imgs,
            ao_raw_img.view,
            ao_blur_img.view,
            init_vol_raw_view,
            init_vol_blur_view,
            postfx_sampler,
            &bloom_ubos,
            &ao_ubos,
            &postfx_ubos,
            &volumetric_ubos,
            shadow_img.view,
            csm_compare_sampler,
            vol_noise_img.view,
            vol_noise_sampler,
            quirks.compact_mobile_bloom(),
        );

        let pbr_layouts = [pbr_ds_layout, material_ds_layout];
        let pbr_push_ranges = [vk::PushConstantRange {
            stage_flags: vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
            offset: 0,
            size: std::mem::size_of::<ObjectPushConstants>() as u32,
        }];
        let pbr_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&pbr_layouts)
                        .push_constant_ranges(&pbr_push_ranges),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let sky_layouts = [sky_ds_layout];
        let sky_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&sky_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let gizmo_layouts = [gizmo_ds_layout];
        let gizmo_push_ranges = [vk::PushConstantRange {
            stage_flags: vk::ShaderStageFlags::VERTEX,
            offset: 0,
            size: std::mem::size_of::<GizmoPushConstants>() as u32,
        }];
        let gizmo_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&gizmo_layouts)
                        .push_constant_ranges(&gizmo_push_ranges),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let particle_layouts = [particle_ds_layout];
        let particle_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&particle_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let outline_layouts = [outline_ds_layout];
        let outline_push_ranges = [vk::PushConstantRange {
            stage_flags: vk::ShaderStageFlags::VERTEX,
            offset: 0,
            size: std::mem::size_of::<OutlinePushConstants>() as u32,
        }];
        let outline_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&outline_layouts)
                        .push_constant_ranges(&outline_push_ranges),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let outline_alpha_layouts = [outline_ds_layout, material_ds_layout];
        let outline_alpha_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&outline_alpha_layouts)
                        .push_constant_ranges(&outline_push_ranges),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let bloom_layouts = [bloom_ds_layout];
        let bloom_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&bloom_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let bloom_up_layouts = [bloom_up_ds_layout];
        let bloom_up_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&bloom_up_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let gtao_layouts = [gtao_ds_layout];
        let gtao_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&gtao_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };

        let vol_march_layouts = [vol_march_ds_layout];
        let vol_march_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&vol_march_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let vol_blur_layouts = [vol_blur_ds_layout];
        let vol_blur_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&vol_blur_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let postfx_layouts = [postfx_ds_layout];
        let postfx_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&postfx_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let custom_postfx_layouts = [custom_postfx_ds_layout];
        let custom_postfx_pipeline_layout = unsafe {
            device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default().set_layouts(&custom_postfx_layouts),
                    None,
                )
                .map_err(RenderError::Vulkan)?
        };
        let custom_postfx_ubo_stride = compute_dynamic_ubo_stride(
            std::mem::size_of::<CustomPostFxUniform>(),
            physical_device_properties
                .limits
                .min_uniform_buffer_offset_alignment,
        );
        let custom_postfx_ubo_capacity: usize = 8;
        let custom_postfx_init_bytes =
            vec![0u8; custom_postfx_ubo_capacity * custom_postfx_ubo_stride];
        let custom_postfx_ubos = [
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &custom_postfx_init_bytes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
            create_buffer_with_data(
                &instance,
                physical_device,
                &device,
                &custom_postfx_init_bytes,
                vk::BufferUsageFlags::UNIFORM_BUFFER,
            )?,
        ];
        let custom_copy_spv = compile_wgsl(CUSTOM_POSTFX_COPY_WGSL, "vs_custom_postfx", "fs_custom_postfx")?;
        let custom_copy_mod = create_shader_module(&device, &custom_copy_spv.spirv)?;
        let custom_postfx_copy_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            custom_postfx_rp,
            custom_postfx_pipeline_layout,
            custom_copy_mod,
            c"vs_custom_postfx",
            c"fs_custom_postfx",
            false,
        )?;
        unsafe {
            device.destroy_shader_module(custom_copy_mod, None);
        }

        let shadow_mod = create_shader_module(&device, &shadow_spv.spirv)?;
        let depth_prepass_mod = create_shader_module(&device, &depth_prepass_spv.spirv)?;
        let shadow_alpha_mod = create_shader_module(&device, &shadow_alpha_spv.spirv)?;
        let sky_mod = create_shader_module(&device, &sky_spv.spirv)?;
        let pbr_opaque_mod = create_shader_module(&device, &pbr_opaque_spv.spirv)?;
        let pbr_fast_mod = create_shader_module(&device, &pbr_fast_spv.spirv)?;
        let pbr_mod = create_shader_module(&device, &pbr_spv.spirv)?;
        let grid_mod = create_shader_module(&device, &grid_spv.spirv)?;
        let outline_mod = create_shader_module(&device, &outline_spv.spirv)?;
        let outline_alpha_mod = create_shader_module(&device, &outline_alpha_spv.spirv)?;
        let pbr_skinned_opaque_mod = create_shader_module(&device, &pbr_skinned_opaque_spv)?;
        let pbr_skinned_mod = create_shader_module(&device, &pbr_skinned_spv)?;
        let depth_prepass_skinned_mod = create_shader_module(&device, &depth_prepass_skinned_spv)?;
        let shadow_skinned_mod = create_shader_module(&device, &shadow_skinned_spv)?;
        let shadow_alpha_skinned_mod = create_shader_module(&device, &shadow_alpha_skinned_spv)?;
        let outline_skinned_mod = create_shader_module(&device, &outline_skinned_spv)?;
        let outline_alpha_skinned_mod = create_shader_module(&device, &outline_alpha_skinned_spv)?;
        let particle_mod = create_shader_module(&device, &particle_spv.spirv)?;
        let debug_line_mod = create_shader_module(&device, &debug_line_spv.spirv)?;
        let gizmo_mod = create_shader_module(&device, &gizmo_spv.spirv)?;
        let bloom_down_mod = create_shader_module(&device, &bloom_down_spv.spirv)?;
        let bloom_up_mod = create_shader_module(&device, &bloom_up_spv.spirv)?;
        let gtao_mod = create_shader_module(&device, &gtao_spv.spirv)?;
        let ao_blur_mod = create_shader_module(&device, &ao_blur_spv.spirv)?;
        let vol_march_mod = create_shader_module(&device, &vol_march_spv.spirv)?;
        let vol_blur_mod = create_shader_module(&device, &vol_blur_spv.spirv)?;
        let postfx_fast_mod = create_shader_module(&device, &postfx_fast_spv.spirv)?;
        let postfx_full_mod = create_shader_module(&device, &postfx_full_spv.spirv)?;

        let shadow_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            shadow_rp,
            pbr_pipeline_layout,
            shadow_mod,
            false,
            true,
            vk::CullModeFlags::BACK,
        )?;
        let shadow_cull_none_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            shadow_rp,
            pbr_pipeline_layout,
            shadow_mod,
            false,
            true,
            vk::CullModeFlags::NONE,
        )?;
        let shadow_skinned_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            shadow_rp,
            pbr_pipeline_layout,
            shadow_skinned_mod,
            true,
            true,
            vk::CullModeFlags::BACK,
        )?;
        let shadow_skinned_cull_none_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            shadow_rp,
            pbr_pipeline_layout,
            shadow_skinned_mod,
            true,
            true,
            vk::CullModeFlags::NONE,
        )?;
        let shadow_alpha_pipeline = create_shadow_alpha_pipeline(
            &device,
            pipeline_cache,
            shadow_rp,
            pbr_pipeline_layout,
            shadow_alpha_mod,
            false,
            true,
        )?;
        let shadow_alpha_skinned_pipeline = create_shadow_alpha_pipeline(
            &device,
            pipeline_cache,
            shadow_rp,
            pbr_pipeline_layout,
            shadow_alpha_skinned_mod,
            true,
            true,
        )?;
        let local_shadow_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            local_shadow_rp,
            pbr_pipeline_layout,
            shadow_mod,
            false,
            false,
            vk::CullModeFlags::BACK,
        )?;
        let local_shadow_cull_none_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            local_shadow_rp,
            pbr_pipeline_layout,
            shadow_mod,
            false,
            false,
            vk::CullModeFlags::NONE,
        )?;
        let local_shadow_skinned_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            local_shadow_rp,
            pbr_pipeline_layout,
            shadow_skinned_mod,
            true,
            false,
            vk::CullModeFlags::BACK,
        )?;
        let local_shadow_skinned_cull_none_pipeline = create_shadow_pipeline(
            &device,
            pipeline_cache,
            local_shadow_rp,
            pbr_pipeline_layout,
            shadow_skinned_mod,
            true,
            false,
            vk::CullModeFlags::NONE,
        )?;
        let local_shadow_alpha_pipeline = create_shadow_alpha_pipeline(
            &device,
            pipeline_cache,
            local_shadow_rp,
            pbr_pipeline_layout,
            shadow_alpha_mod,
            false,
            false,
        )?;
        let local_shadow_alpha_skinned_pipeline = create_shadow_alpha_pipeline(
            &device,
            pipeline_cache,
            local_shadow_rp,
            pbr_pipeline_layout,
            shadow_alpha_skinned_mod,
            true,
            false,
        )?;
        let sky_pipeline = create_sky_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            sky_pipeline_layout,
            sky_mod,
        )?;
        let depth_prepass_pipeline = create_depth_prepass_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            depth_prepass_mod,
            vk::CullModeFlags::BACK,
            false,
        )?;
        let depth_prepass_front_cull_pipeline = create_depth_prepass_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            depth_prepass_mod,
            vk::CullModeFlags::FRONT,
            false,
        )?;
        let depth_prepass_double_sided_pipeline = create_depth_prepass_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            depth_prepass_mod,
            vk::CullModeFlags::NONE,
            false,
        )?;
        let depth_prepass_skinned_pipeline = create_depth_prepass_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            depth_prepass_skinned_mod,
            vk::CullModeFlags::BACK,
            true,
        )?;
        let depth_prepass_front_cull_skinned_pipeline = create_depth_prepass_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            depth_prepass_skinned_mod,
            vk::CullModeFlags::FRONT,
            true,
        )?;
        let depth_prepass_double_sided_skinned_pipeline = create_depth_prepass_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            depth_prepass_skinned_mod,
            vk::CullModeFlags::NONE,
            true,
        )?;
        let pbr_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_opaque_mod,
            vk::CullModeFlags::BACK,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_front_cull_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_opaque_mod,
            vk::CullModeFlags::FRONT,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_double_sided_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_opaque_mod,
            vk::CullModeFlags::NONE,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_fast_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_fast_mod,
            vk::CullModeFlags::BACK,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_fast_front_cull_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_fast_mod,
            vk::CullModeFlags::FRONT,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_fast_double_sided_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_fast_mod,
            vk::CullModeFlags::NONE,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_mask_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_mod,
            vk::CullModeFlags::BACK,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_mask_front_cull_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_mod,
            vk::CullModeFlags::FRONT,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_mask_double_sided_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_mod,
            vk::CullModeFlags::NONE,
            false,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_blend_back_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_mod,
            vk::CullModeFlags::BACK,
            true,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_blend_front_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_mod,
            vk::CullModeFlags::FRONT,
            true,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_blend_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_mod,
            vk::CullModeFlags::NONE,
            true,
            vk::PolygonMode::FILL,
            false,
        )?;
        let pbr_wireframe_pipeline = if supports_wireframe {
            Some(create_pbr_pipeline(
                &device,
                pipeline_cache,
                scene_rp_depth_discard,
                pbr_pipeline_layout,
                pbr_opaque_mod,
                vk::CullModeFlags::NONE,
                false,
                vk::PolygonMode::LINE,
                false,
            )?)
        } else {
            None
        };
        let pbr_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_opaque_mod,
            vk::CullModeFlags::BACK,
            false,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_front_cull_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_opaque_mod,
            vk::CullModeFlags::FRONT,
            false,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_double_sided_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_opaque_mod,
            vk::CullModeFlags::NONE,
            false,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_mask_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_mod,
            vk::CullModeFlags::BACK,
            false,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_mask_front_cull_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_mod,
            vk::CullModeFlags::FRONT,
            false,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_mask_double_sided_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_mod,
            vk::CullModeFlags::NONE,
            false,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_blend_back_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_mod,
            vk::CullModeFlags::BACK,
            true,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_blend_front_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_mod,
            vk::CullModeFlags::FRONT,
            true,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_blend_skinned_pipeline = create_pbr_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            pbr_skinned_mod,
            vk::CullModeFlags::NONE,
            true,
            vk::PolygonMode::FILL,
            true,
        )?;
        let pbr_wireframe_skinned_pipeline = if supports_wireframe {
            Some(create_pbr_pipeline(
                &device,
                pipeline_cache,
                scene_rp_depth_discard,
                pbr_pipeline_layout,
                pbr_skinned_opaque_mod,
                vk::CullModeFlags::NONE,
                false,
                vk::PolygonMode::LINE,
                true,
            )?)
        } else {
            None
        };
        let grid_pipeline = create_grid_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            pbr_pipeline_layout,
            grid_mod,
        )?;
        let outline_visible_pipeline = create_outline_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            outline_pipeline_layout,
            outline_mod,
            vk::CompareOp::GREATER,
            false,
        )?;
        let outline_visible_skinned_pipeline = create_outline_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            outline_pipeline_layout,
            outline_skinned_mod,
            vk::CompareOp::GREATER,
            true,
        )?;
        let outline_alpha_pipeline = create_outline_alpha_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            outline_alpha_pipeline_layout,
            outline_alpha_mod,
            vk::CompareOp::GREATER_OR_EQUAL,
            false,
        )?;
        let outline_alpha_skinned_pipeline = create_outline_alpha_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            outline_alpha_pipeline_layout,
            outline_alpha_skinned_mod,
            vk::CompareOp::GREATER_OR_EQUAL,
            true,
        )?;
        let particle_alpha_pipeline = create_particle_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            particle_pipeline_layout,
            particle_mod,
            false,
        )?;
        let particle_additive_pipeline = create_particle_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            particle_pipeline_layout,
            particle_mod,
            true,
        )?;
        let debug_line_pipeline = create_debug_line_pipeline(
            &device,
            pipeline_cache,
            scene_rp_depth_discard,
            gizmo_pipeline_layout,
            debug_line_mod,
        )?;
        let gizmo_pipeline = create_gizmo_pipeline(
            &device,
            pipeline_cache,
            swapchain_rp,
            gizmo_pipeline_layout,
            gizmo_mod,
        )?;
        let bloom_down_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            bloom_rp,
            bloom_pipeline_layout,
            bloom_down_mod,
            c"vs_bloom",
            c"fs_bloom_down",
            false,
        )?;
        let bloom_up_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            bloom_rp,
            bloom_up_pipeline_layout,
            bloom_up_mod,
            c"vs_bloom",
            c"fs_bloom_up",
            false,
        )?;
        let gtao_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            ao_rp,
            gtao_pipeline_layout,
            gtao_mod,
            c"vs_ao",
            c"fs_gtao",
            false,
        )?;
        let ao_blur_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            ao_rp,
            gtao_pipeline_layout,
            ao_blur_mod,
            c"vs_ao",
            ao_blur_fs_name,
            false,
        )?;
        let vol_march_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            vol_rp,
            vol_march_pipeline_layout,
            vol_march_mod,
            c"vs_vol",
            c"fs_vol_march",
            false,
        )?;
        let vol_blur_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            vol_rp,
            vol_blur_pipeline_layout,
            vol_blur_mod,
            c"vs_vol",
            c"fs_vol_blur",
            false,
        )?;
        let postfx_fast_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            swapchain_rp,
            postfx_pipeline_layout,
            postfx_fast_mod,
            c"vs_postfx",
            c"fs_postfx_fast",
            false,
        )?;
        let postfx_full_pipeline = create_fullscreen_pipeline(
            &device,
            pipeline_cache,
            swapchain_rp,
            postfx_pipeline_layout,
            postfx_full_mod,
            c"vs_postfx",
            c"fs_postfx_composite",
            false,
        )?;

        unsafe {
            device.destroy_shader_module(depth_prepass_mod, None);
            device.destroy_shader_module(shadow_mod, None);
            device.destroy_shader_module(shadow_alpha_mod, None);
            device.destroy_shader_module(sky_mod, None);
            device.destroy_shader_module(pbr_fast_mod, None);
            device.destroy_shader_module(pbr_opaque_mod, None);
            device.destroy_shader_module(pbr_mod, None);
            device.destroy_shader_module(grid_mod, None);
            device.destroy_shader_module(outline_mod, None);
            device.destroy_shader_module(outline_alpha_mod, None);
            device.destroy_shader_module(pbr_skinned_opaque_mod, None);
            device.destroy_shader_module(pbr_skinned_mod, None);
            device.destroy_shader_module(depth_prepass_skinned_mod, None);
            device.destroy_shader_module(shadow_skinned_mod, None);
            device.destroy_shader_module(shadow_alpha_skinned_mod, None);
            device.destroy_shader_module(outline_skinned_mod, None);
            device.destroy_shader_module(outline_alpha_skinned_mod, None);
            device.destroy_shader_module(particle_mod, None);
            device.destroy_shader_module(debug_line_mod, None);
            device.destroy_shader_module(gizmo_mod, None);
            device.destroy_shader_module(bloom_down_mod, None);
            device.destroy_shader_module(bloom_up_mod, None);
            device.destroy_shader_module(gtao_mod, None);
            device.destroy_shader_module(ao_blur_mod, None);
            device.destroy_shader_module(vol_march_mod, None);
            device.destroy_shader_module(vol_blur_mod, None);
            device.destroy_shader_module(postfx_fast_mod, None);
            device.destroy_shader_module(postfx_full_mod, None);
        }

        let sem_ci = vk::SemaphoreCreateInfo::default();
        let fence_ci = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        let image_available = [
            unsafe { device.create_semaphore(&sem_ci, None) }.map_err(RenderError::Vulkan)?,
            unsafe { device.create_semaphore(&sem_ci, None) }.map_err(RenderError::Vulkan)?,
        ];
        let in_flight = [
            unsafe { device.create_fence(&fence_ci, None) }.map_err(RenderError::Vulkan)?,
            unsafe { device.create_fence(&fence_ci, None) }.map_err(RenderError::Vulkan)?,
        ];

        let mut egui_pass = EguiVulkanPass::new(
            &instance,
            physical_device,
            &device,
            swapchain_rp,
            surface_format.format,
            pipeline_cache,
        )
        .map_err(RenderError::ShaderCompile)?;
        egui_pass.set_surface_transform(logical_extent, physical_extent, pre_transform);

        // SAFETY: `physical_device` is valid and owned by `instance`.
        let max_image_dim_2d =
            unsafe { instance.get_physical_device_properties(physical_device) }
                .limits
                .max_image_dimension2_d
                .max(256);
        let local_shadow_atlas_size = LOCAL_SHADOW_ATLAS_SIZE.min(max_image_dim_2d);
        alloc_guard.disarm();
        Ok(Self {
            _entry: entry,
            instance,
            surface_loader,
            surface,
            physical_device,
            device_props: physical_device_properties,
            pipeline_cache_dir,
            pipeline_cache,
            device,
            graphics_queue,
            swapchain_loader,
            swapchain,
            headless_image,
            headless_readback,
            device_name,
            timestamp_pool,
            timestamp_period_ns,
            timestamp_pass_written: [[false; 8]; FRAMES_IN_FLIGHT],
            timestamp_has_results: [false; FRAMES_IN_FLIGHT],
            last_timings: FrameTimings::default(),
            surface_format,
            swapchain_present_mode_dirty: false,
            hdr_format,
            bloom_format,
            ao_format,
            vol_format,
            depth_format,
            sky_env_format,
            logical_extent,
            physical_extent,
            pre_transform,
            max_framebuffer_extent,
            hdr_extent,
            image_views,
            framebuffers,
            hdr_color_img,
            hdr_b_img: None,
            hdr_b_fb: None,
            hdr_depth_img,
            hdr_depth_transient_img,
            scene_rp_depth_discard,
            scene_rp_depth_store,
            scene_fb_discard,
            scene_fb_store,
            bloom_rp,
            ao_rp,
            vol_rp,
            bloom_imgs,
            bloom_up_imgs,
            bloom_extents,
            bloom_fbs,
            bloom_up_fbs,
            ao_raw_img,
            ao_blur_img,
            ao_extent,
            ao_raw_fb,
            ao_blur_fb,
            vol_raw_img,
            vol_blur_img,
            vol_extent,
            vol_raw_fb,
            vol_blur_fb,
            shadow_img,
            shadow_layer_views,
            shadow_rp,
            shadow_fbs,
            shadow_depth_format,
            shadow_size,
            max_image_dim_2d,
            local_shadow_atlas_size,
            local_shadow_desc_dirty_mask: 0,
            shadow_desc_dirty_mask: 0,
            dummy_depth_img,
            local_shadow_img,
            local_shadow_rp,
            local_shadow_rp_load,
            local_shadow_fb,
            swapchain_rp,
            pbr_ds_layout,
            material_ds_layout,
            sky_ds_layout,
            gizmo_ds_layout,
            particle_ds_layout,
            outline_ds_layout,
            bloom_ds_layout,
            bloom_up_ds_layout,
            gtao_ds_layout,
            vol_noise_img,
            vol_noise_sampler,
            vol_march_ds_layout,
            vol_blur_ds_layout,
            postfx_ds_layout,
            ds_pool,
            material_ds_pools,
            pbr_sets,
            material_sets,
            material_slot_views,
            sky_sets,
            gizmo_sets,
            particle_sets,
            particle_bound_views,
            outline_sets,
            bloom_down_sets,
            bloom_up_sets,
            gtao_sets,
            ao_blur_sets,
            vol_march_sets,
            vol_blur_sets,
            postfx_sets,
            pbr_pipeline_layout,
            sky_pipeline_layout,
            gizmo_pipeline_layout,
            particle_pipeline_layout,
            outline_pipeline_layout,
            outline_alpha_pipeline_layout,
            bloom_pipeline_layout,
            bloom_up_pipeline_layout,
            gtao_pipeline_layout,
            vol_march_pipeline_layout,
            vol_blur_pipeline_layout,
            postfx_pipeline_layout,
            shadow_pipeline,
            shadow_cull_none_pipeline,
            shadow_skinned_pipeline,
            shadow_skinned_cull_none_pipeline,
            shadow_alpha_pipeline,
            shadow_alpha_skinned_pipeline,
            local_shadow_pipeline,
            local_shadow_cull_none_pipeline,
            local_shadow_skinned_pipeline,
            local_shadow_skinned_cull_none_pipeline,
            local_shadow_alpha_pipeline,
            local_shadow_alpha_skinned_pipeline,
            sky_pipeline,
            depth_prepass_pipeline,
            depth_prepass_front_cull_pipeline,
            depth_prepass_double_sided_pipeline,
            depth_prepass_skinned_pipeline,
            depth_prepass_front_cull_skinned_pipeline,
            depth_prepass_double_sided_skinned_pipeline,
            pbr_pipeline,
            pbr_front_cull_pipeline,
            pbr_double_sided_pipeline,
            pbr_fast_pipeline,
            pbr_fast_front_cull_pipeline,
            pbr_fast_double_sided_pipeline,
            pbr_mask_pipeline,
            pbr_mask_front_cull_pipeline,
            pbr_mask_double_sided_pipeline,
            pbr_blend_back_pipeline,
            pbr_blend_front_pipeline,
            pbr_blend_pipeline,
            pbr_wireframe_pipeline,
            pbr_skinned_pipeline,
            pbr_front_cull_skinned_pipeline,
            pbr_double_sided_skinned_pipeline,
            pbr_mask_skinned_pipeline,
            pbr_mask_front_cull_skinned_pipeline,
            pbr_mask_double_sided_skinned_pipeline,
            pbr_blend_back_skinned_pipeline,
            pbr_blend_front_skinned_pipeline,
            pbr_blend_skinned_pipeline,
            pbr_wireframe_skinned_pipeline,
            supports_wireframe,
            grid_pipeline,
            outline_visible_pipeline,
            outline_visible_skinned_pipeline,
            outline_alpha_pipeline,
            outline_alpha_skinned_pipeline,
            particle_alpha_pipeline,
            particle_additive_pipeline,
            debug_line_pipeline,
            gizmo_pipeline,
            bloom_down_pipeline,
            bloom_up_pipeline,
            gtao_pipeline,
            ao_blur_pipeline,
            vol_march_pipeline,
            vol_blur_pipeline,
            postfx_fast_pipeline,
            postfx_full_pipeline,
            egui_pass,
            pos_buf,
            attr_buf,
            idx_buf,
            scene_index_type,
            index_count,
            draw_batches,
            outline_vb,
            outline_ib,
            outline_index_count,
            outline_ubos,
            texture_cache,
            material_ubos,
            bone_palette_bufs,
            gi_probe_bufs,
            gi_probes_scratch: Vec::with_capacity(crate::gi::MAX_GI_PROBES),
            gi_worker: GiWorker::new(),
            latest_gi_volume: None,
            gi_probes_dirty_mask: 0,
            last_gi_job_hash: 0,
            scene_ubos,
            local_shadow_ubos,
            atmo_ubos,
            gizmo_ubos,
            particle_ubos,
            bloom_ubos,
            ao_ubos,
            postfx_ubos,
            volumetric_ubos,
            gizmo_vbs,
            gizmo_ibs,
            particle_vbs,
            particle_ibs,
            debug_line_vbs,
            custom_postfx_rp,
            custom_postfx_ds_layout,
            custom_postfx_pipeline_layout,
            custom_postfx_copy_pipeline,
            custom_postfx_sets,
            custom_postfx_ubos,
            custom_postfx_ubo_stride,
            custom_postfx_ubo_capacity,
            hdr_color_custom_fb,
            compiled_custom_postfx: HashMap::new(),
            custom_postfx_errors: HashMap::new(),
            dfg_img,
            sky_env_img,
            refl_probe_env_img,
            last_refl_probe_hash: 0,
            refl_probe_capture_count: 0,
            sky_trans_img,
            shadow_sampler,
            shadow_compare_sampler,
            csm_compare_sampler,
            dfg_sampler,
            sky_env_sampler,
            postfx_sampler,
            command_pool,
            command_buffers,
            image_available,
            render_finished,
            in_flight,
            fence_waitable: [true; FRAMES_IN_FLIGHT],
            frame_index: 0,
            frame_counter: 0,
            init_instant: std::time::Instant::now(),
            last_frame_instant: std::time::Instant::now(),
            last_frame_dt: 1.0 / 60.0,
            prev_yaw: initial_params.camera_yaw,
            prev_pitch: initial_params.camera_pitch,
            smooth_vel: [0.0, 0.0],
            last_scene_revision: initial_params.scene_revision,
            last_seen_skin_version: initial_params.skin_palettes_version,
            last_uploaded_skin_version: [None; FRAMES_IN_FLIGHT],
            packed_skin_version: None,
            frame_skin_offsets: HashMap::new(),
            frame_skin_has_neg_det: HashSet::new(),
            adapted_ev: 0.0,
            last_ae_reset_seq: 0,
            last_ae_instant: Instant::now(),
            ae_hist_pool,
            ae_hist_dsl,
            ae_hist_pipe_layout,
            ae_hist_pipeline,
            ae_hist_sets,
            ae_hist_bufs,
            ae_hist_written: [false; FRAMES_IN_FLIGHT],
            ae_last_histogram_samples: 0,
            cloud_elapsed_secs: 0.0,
            prev_cloud_reactor_pos: HashMap::new(),
            cloud_reactor_vels: HashMap::new(),
            smoke_wake_holes: Vec::with_capacity(16),
            last_wake_drop_pos: HashMap::new(),
            scratch_skin_palette_data: Vec::with_capacity(BONE_PALETTE_VEC4_CAPACITY),
            baked_sky_params: initial_params.clone(),
            baked_objects: init_prim_objects,
            baked_outline_objects: init_outline_objects,
            gpu_custom_meshes,
            deferred_custom_mesh_destroy: Vec::new(),
            static_custom_batches: Vec::new(),
            deferred_static_batch_destroy: Vec::new(),
            deferred_gpu_retires: Vec::new(),
            static_batched_obj_mask: Vec::new(),
            static_batch_key: None,
            static_batch_stable_frames: 0,
            baked_custom_shadow_hash: init_custom_shadow_hash,
            params: initial_params,
            cached_sky_sh,
            sky_sh_dirty: false,
            mesh_dirty: false,
            outline_dirty: false,
            shadow_dirty: true,
            last_shadow_key: None,
            last_shadow_focus: None,
            local_shadow_dirty: true,
            local_shadow_atlas_initialized: false,
            cached_local_tile_keys: [None; MAX_LOCAL_SHADOW_TILES],
            last_local_shadow_key: None,
            cached_gizmo_key: None,
            cached_debug_line_hashes: [0; FRAMES_IN_FLIGHT],
            cached_debug_line_counts: [0; FRAMES_IN_FLIGHT],
            cached_gizmo_verts: Vec::new(),
            cached_gizmo_indices: Vec::new(),
            gizmo_slot_keys: [None; FRAMES_IN_FLIGHT],
            gizmo_ring_alphas: [1.0, 1.0, 1.0],
            last_gizmo_time: None,
            scratch_material_dedup: HashMap::new(),
            scratch_custom_draw_indices: Vec::new(),
            scratch_visible_custom_draws: Vec::new(),
            scratch_batch_slots: Vec::new(),
            scratch_opaque_order: Vec::new(),
            scratch_blend_indices: Vec::new(),
            scratch_selected_custom_outlines: Vec::new(),
            custom_bvh: Arc::new(SceneSpatialBvh::default()),
            custom_bvh_rev: None,
            custom_bvh_built_rev: None,
            custom_bvh_built_key: 0,
            custom_bvh_pending_revs: HashMap::new(),
            custom_bvh_builder: AsyncSceneBvhBuilder::new(),
            custom_bvh_next_key: 1,
            scratch_bvh_visible: Vec::with_capacity(256),
            scratch_bvh_shadow_visible: Vec::with_capacity(256),
            scratch_occluder_grid: CoarseOccluderGrid::default(),
            scratch_selected_alpha_custom_outlines: Vec::new(),
            scratch_selected_alpha_batch_outlines: Vec::new(),
            material_slots_cached_rev: [None; FRAMES_IN_FLIGHT],
            cached_custom_draw_indices: std::array::from_fn(|_| Vec::new()),
            cached_batch_slots: std::array::from_fn(|_| Vec::new()),
            cached_custom_meta_rev: None,
            cached_custom_meta: Vec::new(),
            custom_lod_state: HashMap::new(),
            scratch_shadow_custom_draws: Vec::new(),
            scratch_shadow_alpha_custom_draws: Vec::new(),
            synced_custom_meshes_version: u64::MAX,
            scratch_local_shadow_jobs: Vec::new(),
            scratch_scored_lights: Vec::new(),
            scratch_partitioned_lights: Vec::new(),
            volumetric_ubo_is_disabled: [false; FRAMES_IN_FLIGHT],
            logged_material_diag: HashSet::new(),
            pending_material_diag: Vec::new(),
            quirks,
        })
    }

    pub fn custom_postfx_errors(&self) -> &HashMap<String, String> {
        &self.custom_postfx_errors
    }

    pub fn last_frame_timings(&self) -> FrameTimings {
        self.last_timings
    }

    pub fn device_name(&self) -> &str {
        &self.device_name
    }

    pub fn quirks(&self) -> DeviceQuirks {
        self.quirks
    }

    pub fn render_frame_headless(&mut self) -> Result<Vec<u8>, RenderError> {
        let empty_delta = egui::TexturesDelta::default();
        self.render_frame_internal(1.0, &empty_delta, &[], None)?;
        let prev_fi = (self.frame_index + FRAMES_IN_FLIGHT - 1) % FRAMES_IN_FLIGHT;
        if self.fence_waitable[prev_fi] {
            let fence = self.in_flight[prev_fi];
            unsafe {
                self.device
                    .wait_for_fences(&[fence], true, u64::MAX)
                    .map_err(RenderError::Vulkan)?;
            }
        }
        self.read_frame_timestamps(prev_fi);
        let readback = self.headless_readback.as_ref().ok_or(RenderError::SurfaceLost)?;
        let byte_len = (self.physical_extent.width as usize)
            .saturating_mul(self.physical_extent.height as usize)
            .saturating_mul(4);
        let mut pixels = vec![0u8; byte_len];
        unsafe {
            if !readback.mapped.is_null() {
                std::ptr::copy_nonoverlapping(readback.mapped as *const u8, pixels.as_mut_ptr(), byte_len);
            } else {
                let ptr = self
                    .device
                    .map_memory(readback.memory, 0, byte_len as u64, vk::MemoryMapFlags::empty())
                    .map_err(RenderError::Vulkan)? as *const u8;
                std::ptr::copy_nonoverlapping(ptr, pixels.as_mut_ptr(), byte_len);
                self.device.unmap_memory(readback.memory);
            }
        }
        Ok(pixels)
    }

    fn read_frame_timestamps(&mut self, fi: usize) {
        let Some(pool) = self.timestamp_pool else {
            return;
        };
        if !self.timestamp_has_results[fi] {
            return;
        }
        let first_q = (fi as u32) * TIMESTAMP_QUERIES_PER_FRAME;
        let ns_to_ms = (self.timestamp_period_ns as f64) * 1e-6;
        let written = self.timestamp_pass_written[fi];
        let pair_ms = |slot: usize| -> f32 {
            if !written[slot] {
                return 0.0;
            }
            let mut pair = [0u64; 2];
            let ok = unsafe {
                self.device.get_query_pool_results(
                    pool,
                    first_q + (slot as u32) * 2,
                    &mut pair,
                    vk::QueryResultFlags::TYPE_64 | vk::QueryResultFlags::WAIT,
                )
            };
            if ok.is_ok() && pair[1] >= pair[0] {
                ((pair[1] - pair[0]) as f64 * ns_to_ms) as f32
            } else {
                0.0
            }
        };
        self.last_timings.gpu_shadow_csm_ms = pair_ms(0);
        self.last_timings.gpu_shadow_local_ms = pair_ms(1);
        self.last_timings.gpu_scene_pbr_ms = pair_ms(2);
        self.last_timings.gpu_gtao_ms = pair_ms(3);
        self.last_timings.gpu_volumetric_ms = pair_ms(4);
        self.last_timings.gpu_bloom_ms = pair_ms(5);
        self.last_timings.gpu_postfx_ms = pair_ms(6);
        let frame_span = pair_ms(7);
        let pass_sum = self.last_timings.gpu_shadow_csm_ms
            + self.last_timings.gpu_shadow_local_ms
            + self.last_timings.gpu_scene_pbr_ms
            + self.last_timings.gpu_gtao_ms
            + self.last_timings.gpu_volumetric_ms
            + self.last_timings.gpu_bloom_ms
            + self.last_timings.gpu_postfx_ms;
        self.last_timings.gpu_total_ms = if frame_span > 0.0 { frame_span } else { pass_sum };
        self.timestamp_has_results[fi] = false;
    }

    pub fn take_material_diag_logs(&mut self) -> Vec<String> {
        std::mem::take(&mut self.pending_material_diag)
    }

    pub fn reset_material_diag_logs(&mut self) {
        self.logged_material_diag.clear();
        self.pending_material_diag.clear();
    }

    pub fn set_params(&mut self, params: LiveSceneParams) {
        if params.sky_cache_key_changed(&self.baked_sky_params) {
            self.sky_sh_dirty = true;
        }
        let skip_scene_scan =
            params.scene_revision != 0 && params.scene_revision == self.last_scene_revision;
        if !skip_scene_scan {
            let prim_objects = primitive_objects_only(&params.objects, &params.custom_meshes);
            if prim_objects != self.baked_objects {
                self.mesh_dirty = true;
            }
            let prim_outlines = selected_primitive_outline_objects(&params);
            if prim_outlines != self.baked_outline_objects {
                self.outline_dirty = true;
            }
            let custom_hash = custom_shadow_hash(&params.objects, &params.custom_meshes);
            if custom_hash != self.baked_custom_shadow_hash {
                self.shadow_dirty = true;
                self.local_shadow_dirty = true;
            }
            self.last_scene_revision = params.scene_revision;
        }
        if params.skin_palettes_version != self.last_seen_skin_version {
            self.shadow_dirty = true;
            self.local_shadow_dirty = true;
            self.last_seen_skin_version = params.skin_palettes_version;
        }
        if self.params.highlight_selected != params.highlight_selected
            || self.params.selected_ids != params.selected_ids
        {
            self.outline_dirty = true;
        }
        self.params = params;
    }

    pub fn invalidate_texture_path(&mut self, path: &str) {
        self.texture_cache.invalidate_path(path);
        self.material_slots_cached_rev = [None; FRAMES_IN_FLIGHT];
    }

    pub fn params(&self) -> LiveSceneParams {
        self.params.clone()
    }

    pub fn render_frame_with_egui(
        &mut self,
        params: &LiveSceneParams,
        pixels_per_point: f32,
        textures_delta: &egui::TexturesDelta,
        primitives: &[egui::ClippedPrimitive],
    ) -> Result<(), String> {
        self.render_frame_with_egui_layered(
            params,
            pixels_per_point,
            textures_delta,
            primitives,
            None,
        )
    }

    pub fn set_params_ref(&mut self, params: &LiveSceneParams) {
        if params.sky_cache_key_changed(&self.baked_sky_params) {
            self.sky_sh_dirty = true;
        }
        let fast_reuse = params.scene_revision != 0
            && params.scene_revision == self.last_scene_revision
            && params.custom_meshes_version == self.params.custom_meshes_version
            && params.objects.len() == self.params.objects.len();
        if fast_reuse {
            self.params.time_of_day_hours = params.time_of_day_hours;
            self.params.turbidity = params.turbidity;
            self.params.exposure = params.exposure;
            self.params.sky_mode = params.sky_mode;
            self.params.sun_enabled = params.sun_enabled;
            self.params.sun_intensity = params.sun_intensity;
            self.params.sun_color = params.sun_color;
            self.params.fog_enabled = params.fog_enabled;
            self.params.fog_color = params.fog_color;
            self.params.fog_density = params.fog_density;
            self.params.cast_shadows = params.cast_shadows;
            self.params.camera_yaw = params.camera_yaw;
            self.params.camera_pitch = params.camera_pitch;
            self.params.camera_dist = params.camera_dist;
            self.params.camera_target = params.camera_target;
            self.params.gizmo_mode = params.gizmo_mode;
            self.params.active_gizmo_axis = params.active_gizmo_axis;
            self.params.selected_node_id = params.selected_node_id;
            self.params.selected_origin = params.selected_origin;
            if self.params.selected_ids != params.selected_ids {
                self.params.selected_ids.clone_from(&params.selected_ids);
                self.outline_dirty = true;
            }
            if self.params.highlight_selected != params.highlight_selected {
                self.params.highlight_selected = params.highlight_selected;
                self.outline_dirty = true;
            }
            self.params.sun_angle_deg = params.sun_angle_deg;
            self.params.atmosphere_density = params.atmosphere_density;
            self.params.is_ortho = params.is_ortho;
            self.params.shading_mode = params.shading_mode;
            self.params.snap_enabled = params.snap_enabled;
            self.params.tonemap_mode = params.tonemap_mode;
            self.params.pp_exposure = params.pp_exposure;
            self.params.contrast = params.contrast;
            self.params.saturation = params.saturation;
            self.params.vignette_intensity = params.vignette_intensity;
            self.params.vignette_smoothness = params.vignette_smoothness;
            self.params.bloom_intensity = params.bloom_intensity;
            self.params.bloom_threshold = params.bloom_threshold;
            self.params.bloom_quality = params.bloom_quality;
            self.params.bloom_radius = params.bloom_radius;
            self.params.auto_exposure_enabled = params.auto_exposure_enabled;
            self.params.auto_exposure_min_ev = params.auto_exposure_min_ev;
            self.params.auto_exposure_max_ev = params.auto_exposure_max_ev;
            self.params.auto_exposure_speed = params.auto_exposure_speed;
            self.params.auto_exposure_reset_seq = params.auto_exposure_reset_seq;
            self.params.ao_intensity = params.ao_intensity;
            self.params.ao_radius = params.ao_radius;
            self.params.ao_bias = params.ao_bias;
            self.params.ao_power = params.ao_power;
            self.params.grain_intensity = params.grain_intensity;
            self.params.temperature = params.temperature;
            self.params.tint = params.tint;
            self.params.chromatic_intensity = params.chromatic_intensity;
            self.params.sharpen_strength = params.sharpen_strength;
            self.params.dof_focus_dist = params.dof_focus_dist;
            self.params.dof_aperture = params.dof_aperture;
            self.params.motion_blur_intensity = params.motion_blur_intensity;
            self.params.motion_blur_shutter = params.motion_blur_shutter;
            self.params.gi_intensity = params.gi_intensity;
            self.params.gi_radius = params.gi_radius;
            self.params.gi_ray_steps = params.gi_ray_steps;
            self.params.gi_bounce_saturation = params.gi_bounce_saturation;
            self.params.gi_specular_intensity = params.gi_specular_intensity;
            self.params.gi_sky_fallback = params.gi_sky_fallback;
            self.params.env_gi = params.env_gi;
            self.params.lens_distortion = params.lens_distortion;
            self.params.chroma_start_offset = params.chroma_start_offset;
            self.params.vignette_roundness = params.vignette_roundness;
            self.params.vignette_color = params.vignette_color;
            self.params.grain_size = params.grain_size;
            self.params.dof_max_blur = params.dof_max_blur;
            self.params.flare_intensity = params.flare_intensity;
            self.params.flare_threshold = params.flare_threshold;
            self.params.vibrance = params.vibrance;
            self.params.grade_gamma = params.grade_gamma;
            self.params.grade_gain = params.grade_gain;
            self.params.grade_offset = params.grade_offset;
            self.params.grade_shadows = params.grade_shadows;
            self.params.grade_midtones = params.grade_midtones;
            self.params.grade_highlights = params.grade_highlights;
            self.params.aces_slope = params.aces_slope;
            self.params.aces_toe = params.aces_toe;
            self.params.aces_shoulder = params.aces_shoulder;
            self.params.aces_black_clip = params.aces_black_clip;
            self.params.aces_white_clip = params.aces_white_clip;
            self.params.show_grid = params.show_grid;
            self.params.active_camera_override = params.active_camera_override;
            self.params.viewport_rect_px = params.viewport_rect_px;
            self.params.camera_fov_deg = params.camera_fov_deg;
            self.params.camera_near = params.camera_near;
            self.params.camera_far = params.camera_far;
            self.params.camera_cull_mask = params.camera_cull_mask;
            self.params.focus_target_goal = params.focus_target_goal;
            self.params.focus_distance_goal = params.focus_distance_goal;
            self.params.focus_yaw_goal = params.focus_yaw_goal;
            self.params.focus_pitch_goal = params.focus_pitch_goal;
            self.params.camera_locked_to_selection = params.camera_locked_to_selection;
            self.params.focus_lerp_speed = params.focus_lerp_speed;
            self.params.render_scale = params.render_scale;
            self.params.ao_resolution_scale = params.ao_resolution_scale;
            self.params.volumetric_resolution_scale = params.volumetric_resolution_scale;
            self.params.ao_resolution_scale = params.ao_resolution_scale;
            self.params.volumetric_resolution_scale = params.volumetric_resolution_scale;
            self.params.shadow_bias = params.shadow_bias;
            self.params.shadow_distance = params.shadow_distance;
            self.params.shadow_resolution = params.shadow_resolution;
            self.params.soft_shadows = params.soft_shadows;
            self.params.gizmo_rotation_deg = params.gizmo_rotation_deg;
            if !self.params.particles.is_empty() || !params.particles.is_empty() {
                self.params.particles.clone_from(&params.particles);
            }
            self.params.particle_additive = params.particle_additive;
            if self.params.particle_flipbook_texture != params.particle_flipbook_texture {
                self.params.particle_flipbook_texture = params.particle_flipbook_texture.clone();
            }
            self.params.show_collider_wireframes = params.show_collider_wireframes;
            if self.params.collider_wireframes != params.collider_wireframes {
                self.params.collider_wireframes.clone_from(&params.collider_wireframes);
            }
            if self.params.custom_postfx != params.custom_postfx {
                self.params.custom_postfx.clone_from(&params.custom_postfx);
            }
            if self.params.texture_cache_budget_mb != params.texture_cache_budget_mb {
                self.params.texture_cache_budget_mb = params.texture_cache_budget_mb;
                self.texture_cache.set_memory_budget_mb(params.texture_cache_budget_mb);
            }
            self.params.max_lights = params.max_lights;
            self.params.max_draw_distance = params.max_draw_distance;
            self.params.global_lod_bias = params.global_lod_bias;
            if self.params.vsync_mailbox != params.vsync_mailbox {
                self.params.vsync_mailbox = params.vsync_mailbox;
                self.swapchain_present_mode_dirty = true;
            }
            self.params.ui_pixels_per_point = params.ui_pixels_per_point;
        self.params.gpu_profiler_enabled = params.gpu_profiler_enabled;
            self.params.playtest_foreground = params.playtest_foreground;
            if self.params.lights != params.lights {
                self.params.lights.clone_from(&params.lights);
            }
            if self.params.reflection_probes != params.reflection_probes {
                self.params.reflection_probes.clone_from(&params.reflection_probes);
            }
            if self.params.fog_volumes != params.fog_volumes {
                self.params.fog_volumes.clone_from(&params.fog_volumes);
            }
            if self.params.decals != params.decals {
                self.params.decals.clone_from(&params.decals);
            }
            self.params.volumetric_fog = params.volumetric_fog.clone();
            self.params.volumetric_clouds = params.volumetric_clouds.clone();
            if self.params.volumetric_cloud_volumes != params.volumetric_cloud_volumes {
                self.params.volumetric_cloud_volumes.clone_from(&params.volumetric_cloud_volumes);
            }
            self.params.cloud_wind_dir = params.cloud_wind_dir;
            self.params.cloud_wind_vertical_speed = params.cloud_wind_vertical_speed;
            self.params.cloud_drift_phase = params.cloud_drift_phase;
            self.params.wind_jet_pos_force = params.wind_jet_pos_force;
            self.params.wind_jet_dir_carve = params.wind_jet_dir_carve;
            self.params.wind_jet_box_extents = params.wind_jet_box_extents;
            self.params.wind_jet_inv_rot = params.wind_jet_inv_rot;
            self.params.wind_jet_gust_mod = params.wind_jet_gust_mod;
            if self.params.skin_palettes_version != params.skin_palettes_version {
                self.params.skin_palettes.clone_from(&params.skin_palettes);
                self.params.skin_palettes_version = params.skin_palettes_version;
                self.shadow_dirty = true;
                self.local_shadow_dirty = true;
                self.last_seen_skin_version = params.skin_palettes_version;
            }
            return;
        }
        self.set_params(params.clone());
    }

    pub fn render_frame_with_egui_layered(
        &mut self,
        params: &LiveSceneParams,
        pixels_per_point: f32,
        textures_delta: &egui::TexturesDelta,
        primitives: &[egui::ClippedPrimitive],
        foreground_egui_start: Option<usize>,
    ) -> Result<(), String> {
        self.set_params_ref(params);
        let max_shadow = 4096;
        let desired_shadow_size = self.params.shadow_resolution.clamp(256, max_shadow);
        if desired_shadow_size != self.shadow_size {
            let _ = self.recreate_shadow_target(desired_shadow_size);
        }
        self.render_frame_internal(
            pixels_per_point,
            textures_delta,
            primitives,
            foreground_egui_start,
        )
        .map_err(|e| format!("{:?}", e))
    }

    fn update_custom_postfx_descriptor_sets(&self) {
        let Some(hdr_b_img) = self.hdr_b_img.as_ref() else {
            return;
        };
        let smp_info = [vk::DescriptorImageInfo::default().sampler(self.postfx_sampler)];
        let depth_info = [vk::DescriptorImageInfo::default()
            .image_view(self.hdr_depth_img.view)
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
        let hdr_a_info = [vk::DescriptorImageInfo::default()
            .image_view(self.hdr_color_img.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let hdr_b_info = [vk::DescriptorImageInfo::default()
            .image_view(hdr_b_img.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let ubo_range = std::mem::size_of::<CustomPostFxUniform>() as u64;
        for fi in 0..FRAMES_IN_FLIGHT {
            let ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(self.custom_postfx_ubos[fi].buffer)
                .offset(0)
                .range(ubo_range)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][0])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&hdr_a_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][0])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][0])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&depth_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][0])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                    .buffer_info(&ubo_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][1])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&hdr_b_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][1])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][1])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&depth_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][1])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER_DYNAMIC)
                    .buffer_info(&ubo_info),
            ];
            unsafe {
                self.device.update_descriptor_sets(&writes, &[]);
            }
        }
    }

    fn recreate_shadow_target(&mut self, new_size: u32) -> Result<(), RenderError> {
        // SAFETY: `self.physical_device` is a valid physical device handle owned by `self.instance`.
        let hw_max = unsafe {
            self.instance
                .get_physical_device_properties(self.physical_device)
                .limits
                .max_image_dimension2_d
        }
        .max(256);
        let size = new_size.clamp(256, hw_max);
        if size == self.shadow_size {
            return Ok(());
        }
        let (new_img, new_layer_views) = create_csm_shadow_image(
            &self.instance,
            self.physical_device,
            &self.device,
            size,
            self.shadow_depth_format,
        )?;
        let new_fbs = create_csm_framebuffers(
            &self.device,
            self.shadow_rp,
            &new_layer_views,
            size,
        )?;
        let old_fbs = std::mem::replace(&mut self.shadow_fbs, new_fbs);
        let old_layer_views = std::mem::replace(&mut self.shadow_layer_views, new_layer_views);
        let old_img = std::mem::replace(&mut self.shadow_img, new_img);
        let retire = self
            .frame_counter
            .saturating_add(FRAMES_IN_FLIGHT as u64 + 1);
        for fb in old_fbs {
            self.deferred_gpu_retires
                .push((retire, DeferredGpuResource::Framebuffer(fb)));
        }
        for view in old_layer_views {
            self.deferred_gpu_retires
                .push((retire, DeferredGpuResource::ImageView(view)));
        }
        self.deferred_gpu_retires
            .push((retire, DeferredGpuResource::Image(old_img)));
        self.shadow_desc_dirty_mask = (1u8 << FRAMES_IN_FLIGHT) - 1;
        self.shadow_size = size;
        self.shadow_dirty = true;
        self.last_shadow_key = None;
        Ok(())
    }

    pub fn detach_surface(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            for fb in self.framebuffers.drain(..) {
                self.device.destroy_framebuffer(fb, None);
            }
            for v in self.image_views.drain(..) {
                self.device.destroy_image_view(v, None);
            }
            for sem in self.render_finished.drain(..) {
                self.device.destroy_semaphore(sem, None);
            }
            if let (Some(sw_loader), Some(old_sw)) =
                (self.swapchain_loader.as_ref(), self.swapchain.take())
            {
                sw_loader.destroy_swapchain(old_sw, None);
            }
            if let (Some(sl), Some(old_surf)) =
                (self.surface_loader.as_ref(), self.surface.take())
            {
                sl.destroy_surface(old_surf, None);
            }
        }
    }

    pub fn has_surface(&self) -> bool {
        self.surface.is_some() && self.swapchain.is_some()
    }

    /// Attaches a new Android `ANativeWindow` surface and recreates the swapchain.
    ///
    /// # Safety
    /// `native_window` must be a valid, non-null `ANativeWindow` pointer that remains alive
    /// until `detach_surface()` or `Drop` destroys the Vulkan surface.
    #[cfg(target_os = "android")]
    pub unsafe fn attach_android_surface(
        &mut self,
        native_window: *mut std::ffi::c_void,
        width: u32,
        height: u32,
    ) -> Result<(), RenderError> {
        self.detach_surface();
        let (Some(sl), Some(sw_loader)) =
            (self.surface_loader.as_ref(), self.swapchain_loader.as_ref())
        else {
            return Err(RenderError::ShaderCompile(
                "Vulkan surface loaders unavailable".to_string(),
            ));
        };
        let android_surface_loader = ash::khr::android_surface::Instance::new(&self._entry, &self.instance);
        let surface_ci = vk::AndroidSurfaceCreateInfoKHR::default().window(native_window);
        let surface = unsafe {
            android_surface_loader
                .create_android_surface(&surface_ci, None)
                .map_err(RenderError::Vulkan)?
        };
        let (
            new_swapchain,
            new_logical_extent,
            new_physical_extent,
            new_pre_transform,
            new_views,
            new_fbs,
            new_sems,
        ) = match create_swapchain_bundle(
            sl,
            sw_loader,
            self.physical_device,
            &self.device,
            surface,
            self.surface_format,
            self.swapchain_rp,
            width.max(1),
            height.max(1),
            vk::SwapchainKHR::null(),
            self.params.vsync_mailbox,
        ) {
            Ok(bundle) => bundle,
            Err(e) => {
                unsafe {
                    sl.destroy_surface(surface, None);
                }
                return Err(e);
            }
        };
        self.surface = Some(surface);
        self.swapchain = Some(new_swapchain);
        self.logical_extent = new_logical_extent;
        self.physical_extent = new_physical_extent;
        self.pre_transform = new_pre_transform;
        self.image_views = new_views;
        self.framebuffers = new_fbs;
        self.render_finished = new_sems;
        self.egui_pass.set_surface_transform(
            self.logical_extent,
            self.physical_extent,
            self.pre_transform,
        );
        let vp = resolve_viewport_3d(self.params.viewport_rect_px, new_logical_extent);
        let desired_hdr = compute_hdr_extent(
            vp,
            new_logical_extent,
            effective_render_scale(self.params.render_scale, &self.quirks),
            self.max_framebuffer_extent,
        );
        if desired_hdr != self.hdr_extent {
            self.recreate_offscreen_targets(desired_hdr)?;
        }
        Ok(())
    }

    fn recreate_swapchain(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        if width == 0 || height == 0 {
            return Ok(());
        }
        let (Some(sl), Some(sw_loader), Some(surf), Some(old_swapchain)) = (
            self.surface_loader.as_ref(),
            self.swapchain_loader.as_ref(),
            self.surface,
            self.swapchain,
        ) else {
            return Ok(());
        };
        unsafe {
            self.device
                .device_wait_idle()
                .map_err(RenderError::Vulkan)?;
        }

        let (
            new_swapchain,
            new_logical_extent,
            new_physical_extent,
            new_pre_transform,
            new_views,
            new_fbs,
            new_sems,
        ) = create_swapchain_bundle(
            sl,
            sw_loader,
            self.physical_device,
            &self.device,
            surf,
            self.surface_format,
            self.swapchain_rp,
            width,
            height,
            old_swapchain,
            self.params.vsync_mailbox,
        )?;

        unsafe {
            for &fb in &self.framebuffers {
                self.device.destroy_framebuffer(fb, None);
            }
            for &v in &self.image_views {
                self.device.destroy_image_view(v, None);
            }
            for &s in &self.render_finished {
                self.device.destroy_semaphore(s, None);
            }
            sw_loader.destroy_swapchain(old_swapchain, None);
        }

        self.swapchain = Some(new_swapchain);
        self.logical_extent = new_logical_extent;
        self.physical_extent = new_physical_extent;
        self.pre_transform = new_pre_transform;
        self.image_views = new_views;
        self.framebuffers = new_fbs;
        self.render_finished = new_sems;
        self.egui_pass.set_surface_transform(
            self.logical_extent,
            self.physical_extent,
            self.pre_transform,
        );

        let vp = resolve_viewport_3d(self.params.viewport_rect_px, new_logical_extent);
        let desired_hdr = compute_hdr_extent(
            vp,
            new_logical_extent,
            effective_render_scale(self.params.render_scale, &self.quirks),
            self.max_framebuffer_extent,
        );
        self.recreate_offscreen_targets(desired_hdr)?;
        Ok(())
    }

    fn recreate_offscreen_targets(&mut self, new_hdr_extent: vk::Extent2D) -> Result<(), RenderError> {
        self.wait_all_submitted_fences()
            .map_err(RenderError::Vulkan)?;

        let (
            new_hdr_color,
            new_hdr_depth,
            new_hdr_depth_transient,
            new_scene_fb_discard,
            new_scene_fb_store,
        ) = create_offscreen_scene_target(
            &self.instance,
            self.physical_device,
            &self.device,
            self.scene_rp_depth_discard,
            self.scene_rp_depth_store,
            self.hdr_format,
            self.depth_format,
            new_hdr_extent,
        )?;
        let (new_bloom_imgs, new_bloom_up_imgs, new_bloom_extents, new_bloom_fbs, new_bloom_up_fbs) =
            create_bloom_pyramid_targets(
                &self.instance,
                self.physical_device,
                &self.device,
                self.bloom_rp,
                self.bloom_format,
                new_hdr_extent,
            )?;
        let desired_ao_extent =
            compute_scaled_extent(new_hdr_extent, self.params.ao_resolution_scale);
        let (new_ao_raw, new_ao_blur, new_ao_extent, new_ao_raw_fb, new_ao_blur_fb) =
            create_ao_targets(
                &self.instance,
                self.physical_device,
                &self.device,
                self.ao_rp,
                self.ao_format,
                desired_ao_extent,
            )?;
        let (new_vol_raw, new_vol_blur, new_vol_extent, new_vol_raw_fb, new_vol_blur_fb) =
            if self.vol_raw_img.is_some() {
                let desired_vol_extent = compute_volumetric_extent(
                    new_hdr_extent,
                    self.params.volumetric_resolution_scale,
                );
                let (raw, blur, ext, raw_fb, blur_fb) = create_volumetric_targets(
                    &self.instance,
                    self.physical_device,
                    &self.device,
                    self.vol_rp,
                    self.vol_format,
                    desired_vol_extent,
                )?;
                (Some(raw), Some(blur), ext, Some(raw_fb), Some(blur_fb))
            } else {
                (None, None, vk::Extent2D::default(), None, None)
            };

        let mut new_postfx_imgs = Vec::with_capacity(BLOOM_MIP_COUNT + BLOOM_UP_COUNT + 4);
        for img in &new_bloom_imgs {
            new_postfx_imgs.push(img.image);
        }
        for img in &new_bloom_up_imgs {
            new_postfx_imgs.push(img.image);
        }
        new_postfx_imgs.push(new_ao_raw.image);
        new_postfx_imgs.push(new_ao_blur.image);
        if let Some(ref img) = new_vol_raw {
            new_postfx_imgs.push(img.image);
        }
        if let Some(ref img) = new_vol_blur {
            new_postfx_imgs.push(img.image);
        }
        transition_offscreen_images_initial(
            &self.device,
            self.graphics_queue,
            self.command_pool,
            &new_postfx_imgs,
            new_hdr_depth.image,
            self.depth_format,
        )?;

        let new_hdr_color_custom_fb = create_framebuffer(
            &self.device,
            self.custom_postfx_rp,
            &[new_hdr_color.view],
            new_hdr_extent.width.max(1),
            new_hdr_extent.height.max(1),
        )?;
        self.rebind_custom_postfx_sets_to_fallback(true);

        unsafe {
            if let Some(fb) = self.vol_blur_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(fb) = self.vol_raw_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(img) = self.vol_blur_img.take() {
                destroy_image(&self.device, &img);
            }
            if let Some(img) = self.vol_raw_img.take() {
                destroy_image(&self.device, &img);
            }
            self.device.destroy_framebuffer(self.ao_blur_fb, None);
            self.device.destroy_framebuffer(self.ao_raw_fb, None);
            destroy_image(&self.device, &self.ao_blur_img);
            destroy_image(&self.device, &self.ao_raw_img);
            for &fb in &self.bloom_up_fbs {
                self.device.destroy_framebuffer(fb, None);
            }
            for img in &self.bloom_up_imgs {
                destroy_image(&self.device, img);
            }
            for &fb in &self.bloom_fbs {
                self.device.destroy_framebuffer(fb, None);
            }
            for img in &self.bloom_imgs {
                destroy_image(&self.device, img);
            }
            if let Some(fb) = self.hdr_b_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(img) = self.hdr_b_img.take() {
                destroy_image(&self.device, &img);
            }
            self.device.destroy_framebuffer(self.hdr_color_custom_fb, None);
            self.device.destroy_framebuffer(self.scene_fb_store, None);
            self.device.destroy_framebuffer(self.scene_fb_discard, None);
            destroy_image(&self.device, &self.hdr_depth_transient_img);
            destroy_image(&self.device, &self.hdr_depth_img);
            destroy_image(&self.device, &self.hdr_color_img);
        }

        self.hdr_color_custom_fb = new_hdr_color_custom_fb;
        self.hdr_extent = new_hdr_extent;
        self.hdr_color_img = new_hdr_color;
        self.hdr_depth_img = new_hdr_depth;
        self.hdr_depth_transient_img = new_hdr_depth_transient;
        self.scene_fb_discard = new_scene_fb_discard;
        self.scene_fb_store = new_scene_fb_store;
        self.bloom_imgs = new_bloom_imgs;
        self.bloom_up_imgs = new_bloom_up_imgs;
        self.bloom_extents = new_bloom_extents;
        self.bloom_fbs = new_bloom_fbs;
        self.bloom_up_fbs = new_bloom_up_fbs;
        self.ao_raw_img = new_ao_raw;
        self.ao_blur_img = new_ao_blur;
        self.ao_extent = new_ao_extent;
        self.ao_raw_fb = new_ao_raw_fb;
        self.ao_blur_fb = new_ao_blur_fb;
        self.vol_raw_img = new_vol_raw;
        self.vol_blur_img = new_vol_blur;
        self.vol_extent = new_vol_extent;
        self.vol_raw_fb = new_vol_raw_fb;
        self.vol_blur_fb = new_vol_blur_fb;
        let vol_raw_view = self
            .vol_raw_img
            .as_ref()
            .map(|i| i.view)
            .unwrap_or_else(|| self.texture_cache.black_view());
        let vol_blur_view = self
            .vol_blur_img
            .as_ref()
            .map(|i| i.view)
            .unwrap_or_else(|| self.texture_cache.black_view());
        update_multipass_descriptor_sets(
            &self.device,
            &self.bloom_down_sets,
            &self.bloom_up_sets,
            &self.gtao_sets,
            &self.ao_blur_sets,
            &self.vol_march_sets,
            &self.vol_blur_sets,
            &self.postfx_sets,
            self.hdr_color_img.view,
            self.hdr_depth_img.view,
            &self.bloom_imgs,
            &self.bloom_up_imgs,
            self.ao_raw_img.view,
            self.ao_blur_img.view,
            vol_raw_view,
            vol_blur_view,
            self.postfx_sampler,
            &self.bloom_ubos,
            &self.ao_ubos,
            &self.postfx_ubos,
            &self.volumetric_ubos,
            self.shadow_img.view,
            self.csm_compare_sampler,
            self.vol_noise_img.view,
            self.vol_noise_sampler,
            self.quirks.compact_mobile_bloom(),
        );
        self.update_custom_postfx_descriptor_sets();
        self.update_ae_hist_descriptor_sets();
        Ok(())
    }

    fn recreate_ao_targets(
        &mut self,
        new_ao_extent: vk::Extent2D,
    ) -> Result<(), RenderError> {
        self.wait_all_submitted_fences()
            .map_err(RenderError::Vulkan)?;
        let (new_ao_raw, new_ao_blur, actual_extent, new_ao_raw_fb, new_ao_blur_fb) =
            create_ao_targets(
                &self.instance,
                self.physical_device,
                &self.device,
                self.ao_rp,
                self.ao_format,
                new_ao_extent,
            )?;
        transition_color_images_to_shader_read(
            &self.device,
            self.graphics_queue,
            self.command_pool,
            &[new_ao_raw.image, new_ao_blur.image],
        )?;
        unsafe {
            self.device.destroy_framebuffer(self.ao_blur_fb, None);
            self.device.destroy_framebuffer(self.ao_raw_fb, None);
            destroy_image(&self.device, &self.ao_blur_img);
            destroy_image(&self.device, &self.ao_raw_img);
        }
        self.ao_raw_img = new_ao_raw;
        self.ao_blur_img = new_ao_blur;
        self.ao_extent = actual_extent;
        self.ao_raw_fb = new_ao_raw_fb;
        self.ao_blur_fb = new_ao_blur_fb;
        let vol_raw_view = self
            .vol_raw_img
            .as_ref()
            .map(|i| i.view)
            .unwrap_or_else(|| self.texture_cache.black_view());
        let vol_blur_view = self
            .vol_blur_img
            .as_ref()
            .map(|i| i.view)
            .unwrap_or_else(|| self.texture_cache.black_view());
        update_multipass_descriptor_sets(
            &self.device,
            &self.bloom_down_sets,
            &self.bloom_up_sets,
            &self.gtao_sets,
            &self.ao_blur_sets,
            &self.vol_march_sets,
            &self.vol_blur_sets,
            &self.postfx_sets,
            self.hdr_color_img.view,
            self.hdr_depth_img.view,
            &self.bloom_imgs,
            &self.bloom_up_imgs,
            self.ao_raw_img.view,
            self.ao_blur_img.view,
            vol_raw_view,
            vol_blur_view,
            self.postfx_sampler,
            &self.bloom_ubos,
            &self.ao_ubos,
            &self.postfx_ubos,
            &self.volumetric_ubos,
            self.shadow_img.view,
            self.csm_compare_sampler,
            self.vol_noise_img.view,
            self.vol_noise_sampler,
            self.quirks.compact_mobile_bloom(),
        );
        Ok(())
    }

    fn recreate_volumetric_targets(
        &mut self,
        new_vol_extent: vk::Extent2D,
    ) -> Result<(), RenderError> {
        self.wait_all_submitted_fences()
            .map_err(RenderError::Vulkan)?;
        let (new_vol_raw, new_vol_blur, actual_extent, new_vol_raw_fb, new_vol_blur_fb) =
            create_volumetric_targets(
                &self.instance,
                self.physical_device,
                &self.device,
                self.vol_rp,
                self.vol_format,
                new_vol_extent,
            )?;
        transition_color_images_to_shader_read(
            &self.device,
            self.graphics_queue,
            self.command_pool,
            &[new_vol_raw.image, new_vol_blur.image],
        )?;
        unsafe {
            if let Some(fb) = self.vol_blur_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(fb) = self.vol_raw_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(img) = self.vol_blur_img.take() {
                destroy_image(&self.device, &img);
            }
            if let Some(img) = self.vol_raw_img.take() {
                destroy_image(&self.device, &img);
            }
        }
        let vol_raw_view = new_vol_raw.view;
        let vol_blur_view = new_vol_blur.view;
        self.vol_raw_img = Some(new_vol_raw);
        self.vol_blur_img = Some(new_vol_blur);
        self.vol_extent = actual_extent;
        self.vol_raw_fb = Some(new_vol_raw_fb);
        self.vol_blur_fb = Some(new_vol_blur_fb);
        let vol_raw_info = [vk::DescriptorImageInfo::default()
            .image_view(vol_raw_view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        let vol_blur_info = [vk::DescriptorImageInfo::default()
            .image_view(vol_blur_view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        for i in 0..FRAMES_IN_FLIGHT {
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(self.vol_blur_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&vol_raw_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.postfx_sets[i])
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&vol_blur_info),
            ];
            unsafe { self.device.update_descriptor_sets(&writes, &[]) };
        }
        Ok(())
    }

    fn release_volumetric_targets(&mut self) {
        if self.vol_raw_img.is_none()
            && self.vol_blur_img.is_none()
            && self.vol_raw_fb.is_none()
            && self.vol_blur_fb.is_none()
        {
            return;
        }
        let _ = self.wait_all_submitted_fences();
        let fallback_info = [vk::DescriptorImageInfo::default()
            .image_view(self.texture_cache.black_view())
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        for i in 0..FRAMES_IN_FLIGHT {
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(self.vol_blur_sets[i])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&fallback_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(self.postfx_sets[i])
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&fallback_info),
            ];
            unsafe { self.device.update_descriptor_sets(&writes, &[]) };
        }
        unsafe {
            if let Some(fb) = self.vol_blur_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(fb) = self.vol_raw_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(img) = self.vol_blur_img.take() {
                destroy_image(&self.device, &img);
            }
            if let Some(img) = self.vol_raw_img.take() {
                destroy_image(&self.device, &img);
            }
        }
        self.vol_extent = vk::Extent2D { width: 0, height: 0 };
    }

    fn wait_all_submitted_fences(&self) -> Result<(), vk::Result> {
        let mut active = [vk::Fence::null(); FRAMES_IN_FLIGHT];
        let mut count = 0usize;
        for i in 0..FRAMES_IN_FLIGHT {
            if self.fence_waitable[i] {
                active[count] = self.in_flight[i];
                count += 1;
            }
        }
        if count == 0 {
            return Ok(());
        }
        unsafe { self.device.wait_for_fences(&active[..count], true, u64::MAX) }
    }

    fn rebind_custom_postfx_sets_to_fallback(&self, include_primary: bool) {
        let black_info = [vk::DescriptorImageInfo::default()
            .image_view(self.texture_cache.black_view())
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        for fi in 0..FRAMES_IN_FLIGHT {
            if include_primary {
                let writes = [
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.custom_postfx_sets[fi][0])
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&black_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.custom_postfx_sets[fi][0])
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&black_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.custom_postfx_sets[fi][1])
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&black_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(self.custom_postfx_sets[fi][1])
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&black_info),
                ];
                unsafe {
                    self.device.update_descriptor_sets(&writes, &[]);
                }
            } else {
                let writes = [vk::WriteDescriptorSet::default()
                    .dst_set(self.custom_postfx_sets[fi][1])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&black_info)];
                unsafe {
                    self.device.update_descriptor_sets(&writes, &[]);
                }
            }
        }
    }

    fn release_custom_postfx_target(&mut self) {
        if self.hdr_b_img.is_none() && self.hdr_b_fb.is_none() {
            return;
        }
        let _ = self.wait_all_submitted_fences();
        self.rebind_custom_postfx_sets_to_fallback(false);
        unsafe {
            if let Some(fb) = self.hdr_b_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(img) = self.hdr_b_img.take() {
                destroy_image(&self.device, &img);
            }
        }
    }

    pub fn trim_memory(&mut self, aggressive: bool) {
        if !volumetric_pass_active(&self.params) {
            self.release_volumetric_targets();
        }
        if !self.params.custom_postfx.iter().any(|p| p.enabled && !p.wgsl.trim().is_empty()) {
            self.release_custom_postfx_target();
        }
        if aggressive {
            let _ = self.wait_all_submitted_fences();
            self.texture_cache.trim_unused(&self.device, 0);
            self.texture_cache.flush_deferred_destroy(&self.device);
        } else {
            self.texture_cache.trim_unused(&self.device, 30);
        }
        self.material_slots_cached_rev = [None; FRAMES_IN_FLIGHT];
    }

    fn update_ae_hist_descriptor_sets(&self) {
        let hdr_info = [vk::DescriptorImageInfo::default()
            .image_view(self.hdr_color_img.view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
        for i in 0..FRAMES_IN_FLIGHT {
            let writes = [vk::WriteDescriptorSet::default()
                .dst_set(self.ae_hist_sets[i])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&hdr_info)];
            // SAFETY: called only after GPU idle during offscreen target recreation.
            unsafe { self.device.update_descriptor_sets(&writes, &[]) };
        }
    }

    fn sync_shadow_descriptor_for_slot(&mut self, fi: usize) {
        let bit = 1u8 << fi;
        if (self.shadow_desc_dirty_mask & bit) == 0 {
            return;
        }
        let shadow_img_info = [vk::DescriptorImageInfo::default()
            .image_view(self.shadow_img.view)
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
        let vol_shadow_img_info = [vk::DescriptorImageInfo::default()
            .image_view(self.shadow_img.view)
            .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
        let writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(self.pbr_sets[fi])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&shadow_img_info),
            vk::WriteDescriptorSet::default()
                .dst_set(self.vol_march_sets[fi])
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&vol_shadow_img_info),
        ];
        // SAFETY: `pbr_sets[fi]` and `vol_march_sets[fi]` belong to the fence-waited frame slot `fi`.
        unsafe { self.device.update_descriptor_sets(&writes, &[]) };
        self.shadow_desc_dirty_mask &= !bit;
    }

    fn sync_local_shadow_descriptor_for_slot(&mut self, fi: usize) {
        let bit = 1u8 << fi;
        if (self.local_shadow_desc_dirty_mask & bit) == 0 {
            return;
        }
        if let Some(ref img) = self.local_shadow_img {
            let local_shadow_img_info = [vk::DescriptorImageInfo::default()
                .image_view(img.view)
                .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
            let writes = [vk::WriteDescriptorSet::default()
                .dst_set(self.pbr_sets[fi])
                .dst_binding(6)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&local_shadow_img_info)];
            // SAFETY: `pbr_sets[fi]` belongs to the fence-waited frame slot `fi`.
            unsafe { self.device.update_descriptor_sets(&writes, &[]) };
            self.local_shadow_desc_dirty_mask &= !bit;
        }
    }

    fn ensure_local_shadow_atlas(&mut self, required_size: u32, fi: usize) -> Result<(), RenderError> {
        let clamped_sz = required_size.clamp(256, self.max_image_dim_2d.min(8192));
        if self.local_shadow_img.is_some() && self.local_shadow_atlas_size == clamped_sz {
            self.sync_local_shadow_descriptor_for_slot(fi);
            self.sync_shadow_descriptor_for_slot(fi);
            return Ok(());
        }
        let img = ScopedImageAlloc::new(
            &self.device,
            create_image(
                &self.instance,
                self.physical_device,
                &self.device,
                clamped_sz,
                clamped_sz,
                self.shadow_depth_format,
                vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::DEPTH,
            )?,
        );
        let fb = create_framebuffer(
            &self.device,
            self.local_shadow_rp,
            &[img.view()],
            clamped_sz,
            clamped_sz,
        )?;
        let retire = self.frame_counter.saturating_add(FRAMES_IN_FLIGHT as u64 + 1);
        if let Some(old_fb) = self.local_shadow_fb.replace(fb) {
            self.deferred_gpu_retires
                .push((retire, DeferredGpuResource::Framebuffer(old_fb)));
        }
        if let Some(old_img) = self.local_shadow_img.replace(img.into_inner()) {
            self.deferred_gpu_retires
                .push((retire, DeferredGpuResource::Image(old_img)));
        }
        self.local_shadow_atlas_size = clamped_sz;
        self.local_shadow_desc_dirty_mask = (1u8 << FRAMES_IN_FLIGHT) - 1;
        self.sync_local_shadow_descriptor_for_slot(fi);
        self.local_shadow_atlas_initialized = false;
        self.local_shadow_dirty = true;
        Ok(())
    }

    fn surface_transform_or_extent_changed(&self) -> bool {
        let (Some(sl), Some(surf)) = (self.surface_loader.as_ref(), self.surface) else {
            return false;
        };
        let Ok(caps) = (unsafe {
            sl.get_physical_device_surface_capabilities(self.physical_device, surf)
        }) else {
            return false;
        };
        let desired_transform = pick_pre_transform_for_live(&caps);
        let extent_changed = caps.current_extent.width != u32::MAX
            && caps.current_extent != self.logical_extent;
        desired_transform != self.pre_transform || extent_changed
    }
}

impl RenderBackend for VulkanLiveRenderer {
    fn kind(&self) -> BackendKind {
        BackendKind::Vulkan
    }

    fn resize(&mut self, width: u32, height: u32) -> Result<(), RenderError> {
        self.recreate_swapchain(width, height)
    }

    fn render_frame(&mut self) -> Result<(), RenderError> {
        let empty_delta = egui::TexturesDelta::default();
        self.render_frame_internal(1.0, &empty_delta, &[], None)
    }
}

impl VulkanLiveRenderer {
    fn render_frame_internal(
        &mut self,
        pixels_per_point: f32,
        textures_delta: &egui::TexturesDelta,
        primitives: &[egui::ClippedPrimitive],
        foreground_egui_start: Option<usize>,
    ) -> Result<(), RenderError> {
        if self.surface_loader.is_some() && self.swapchain.is_none() {
            return Ok(());
        }
        let fi = self.frame_index;
        let fence = self.in_flight[fi];
        if self.fence_waitable[fi] {
            unsafe {
                self.device
                    .wait_for_fences(&[fence], true, u64::MAX)
                    .map_err(RenderError::Vulkan)?;
            }
        }
        if self.params.gpu_profiler_enabled || self.headless_image.is_some() {
            self.read_frame_timestamps(fi);
        }
        let t_frame_start = Instant::now();
        let dt_raw = t_frame_start
            .saturating_duration_since(self.last_frame_instant)
            .as_secs_f32();
        self.last_frame_instant = t_frame_start;
        self.last_frame_dt = if dt_raw.is_finite() && dt_raw > 0.0 {
            dt_raw.clamp(1.0 / 240.0, 0.25)
        } else {
            1.0 / 60.0
        };

        self.texture_cache.begin_frame(&self.device, self.frame_counter);
        self.flush_deferred_custom_meshes();
        self.sync_shadow_descriptor_for_slot(fi);
        self.sync_local_shadow_descriptor_for_slot(fi);
        if self.params.custom_meshes_version != self.synced_custom_meshes_version {
            self.sync_gpu_custom_meshes()?;
            self.synced_custom_meshes_version = self.params.custom_meshes_version;
        }
        self.sync_skin_palettes(fi)?;
        self.egui_pass.flush_pending_frees(&self.device, fi);

        if !textures_delta.set.is_empty() {
            self.egui_pass
                .apply_texture_sets_deferred(
                    &self.device,
                    self.physical_device,
                    self.command_pool,
                    self.graphics_queue,
                    fi,
                    &textures_delta.set,
                )
                .map_err(RenderError::ShaderCompile)?;
        }
        if !textures_delta.free.is_empty() {
            self.egui_pass.queue_texture_frees(fi, &textures_delta.free);
        }

        if self.sky_sh_dirty {
            let atmo_params = self.params.atmosphere_params();
            self.cached_sky_sh =
                bake_atmosphere_sh(&atmo_params, SKY_SH_SAMPLES).convolve_lambertian();
            self.wait_all_submitted_fences()
                .map_err(RenderError::Vulkan)?;
            upload_sky_env_mips(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                self.sky_env_img.image,
                self.sky_env_format,
                &atmo_params,
            )?;
            upload_rgba16f_to_existing_image(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                self.sky_trans_img.image,
                TRANSMITTANCE_LUT_WIDTH,
                TRANSMITTANCE_LUT_HEIGHT,
                &TransmittanceLut::bake(atmo_params.turbidity).to_rgba16f_bytes(),
            )?;
            self.baked_sky_params = self.params.clone();
            self.sky_sh_dirty = false;
        }

        if self.mesh_dirty {
            self.wait_all_submitted_fences()
                .map_err(RenderError::Vulkan)?;
            let prim_objects =
                primitive_objects_only(&self.params.objects, &self.params.custom_meshes);
            let (mesh, draw_batches) =
                build_scene_mesh_batches(&prim_objects, &self.params.custom_meshes);
            let new_pos = create_buffer_with_data(
                &self.instance,
                self.physical_device,
                &self.device,
                &mesh.positions,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?;
            let new_attr = create_buffer_with_data(
                &self.instance,
                self.physical_device,
                &self.device,
                &mesh.attributes,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?;
            let (new_idx, new_idx_type) = create_index_buffer_auto(
                &self.instance,
                self.physical_device,
                &self.device,
                &mesh.indices,
                mesh.positions.len(),
            )?;
            unsafe {
                destroy_buffer(&self.device, &self.idx_buf);
                destroy_buffer(&self.device, &self.attr_buf);
                destroy_buffer(&self.device, &self.pos_buf);
            }
            self.pos_buf = new_pos;
            self.attr_buf = new_attr;
            self.idx_buf = new_idx;
            self.scene_index_type = new_idx_type;
            self.index_count = mesh.indices.len() as u32;
            self.draw_batches = draw_batches;
            self.baked_objects = prim_objects;
            self.mesh_dirty = false;
            self.shadow_dirty = true;
            self.local_shadow_dirty = true;
        }

        if self.outline_dirty {
            self.wait_all_submitted_fences()
                .map_err(RenderError::Vulkan)?;
            let sel_objs = selected_primitive_outline_objects(&self.params);
            let (outline_verts, outline_indices) =
                build_selection_outline_mesh(&sel_objs, &self.params.custom_meshes);
            let new_vb = create_buffer_with_data(
                &self.instance,
                self.physical_device,
                &self.device,
                &outline_verts,
                vk::BufferUsageFlags::VERTEX_BUFFER,
            )?;
            let new_ib = create_buffer_with_data(
                &self.instance,
                self.physical_device,
                &self.device,
                &outline_indices,
                vk::BufferUsageFlags::INDEX_BUFFER,
            )?;
            unsafe {
                destroy_buffer(&self.device, &self.outline_ib);
                destroy_buffer(&self.device, &self.outline_vb);
            }
            self.outline_vb = new_vb;
            self.outline_ib = new_ib;
            self.outline_index_count = outline_indices.len() as u32;
            self.baked_outline_objects = sel_objs;
            self.outline_dirty = false;
        }

        let viewport_3d = resolve_viewport_3d(self.params.viewport_rect_px, self.logical_extent);
        let eff_render_scale = effective_render_scale(self.params.render_scale, &self.quirks);
        let desired_hdr_extent = compute_hdr_extent(
            viewport_3d,
            self.logical_extent,
            eff_render_scale,
            self.max_framebuffer_extent,
        );
        if desired_hdr_extent != self.hdr_extent {
            self.recreate_offscreen_targets(desired_hdr_extent)?;
        }
        let desired_ao_extent =
            compute_scaled_extent(self.hdr_extent, self.params.ao_resolution_scale);
        if desired_ao_extent != self.ao_extent {
            self.recreate_ao_targets(desired_ao_extent)?;
        }
        let vol_enabled = volumetric_pass_active(&self.params);
        if vol_enabled {
            let desired_vol_extent = compute_volumetric_extent(
                self.hdr_extent,
                self.params.volumetric_resolution_scale,
            );
            if self.vol_raw_img.is_none() || desired_vol_extent != self.vol_extent {
                self.recreate_volumetric_targets(desired_vol_extent)?;
            }
        } else if self.vol_raw_img.is_some() {
            self.release_volumetric_targets();
        }

        let uploaded_egui = self
            .egui_pass
            .upload_primitives(&self.device, fi, primitives)
            .map_err(RenderError::ShaderCompile)?;

        if self.swapchain_present_mode_dirty {
            self.swapchain_present_mode_dirty = false;
            if self.swapchain.is_some() {
                self.recreate_swapchain(self.logical_extent.width, self.logical_extent.height)?;
            }
        }
        let (img_idx, acquire_suboptimal) = if let (Some(sw_loader), Some(sw)) =
            (self.swapchain_loader.as_ref(), self.swapchain)
        {
            match unsafe {
                sw_loader.acquire_next_image(
                    sw,
                    u64::MAX,
                    self.image_available[fi],
                    vk::Fence::null(),
                )
            } {
                Ok((idx, subopt)) => (idx, subopt),
                Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => {
                    self.recreate_swapchain(self.logical_extent.width, self.logical_extent.height)?;
                    return Ok(());
                }
                Err(vk::Result::ERROR_SURFACE_LOST_KHR) => {
                    self.detach_surface();
                    return Ok(());
                }
                Err(e) => return Err(RenderError::Vulkan(e)),
            }
        } else {
            (0u32, false)
        };

        self.frame_counter = self.frame_counter.wrapping_add(1);
        let mut dyaw = self.params.camera_yaw - self.prev_yaw;
        if dyaw > PI {
            dyaw -= TAU;
        } else if dyaw < -PI {
            dyaw += TAU;
        }
        let dpitch = self.params.camera_pitch - self.prev_pitch;
        self.prev_yaw = self.params.camera_yaw;
        self.prev_pitch = self.params.camera_pitch;
        self.smooth_vel[0] = self.smooth_vel[0] * 0.65 + dyaw * 0.35;
        self.smooth_vel[1] = self.smooth_vel[1] * 0.65 + dpitch * 0.35;
        let vel_mag = (self.smooth_vel[0] * self.smooth_vel[0]
            + self.smooth_vel[1] * self.smooth_vel[1])
            .sqrt();
        let cam_vel = [self.smooth_vel[0], self.smooth_vel[1], vel_mag, 0.0];

        let active_custom_postfx_names: std::collections::HashSet<&str> = self
            .params
            .custom_postfx
            .iter()
            .filter(|p| p.enabled && !p.wgsl.trim().is_empty())
            .map(|p| p.name.as_str())
            .collect();
        self.custom_postfx_errors
            .retain(|name, _| active_custom_postfx_names.contains(name.as_str()));
        let stale_custom_names: Vec<String> = self
            .compiled_custom_postfx
            .keys()
            .filter(|name| !active_custom_postfx_names.contains(name.as_str()))
            .cloned()
            .collect();
        if !stale_custom_names.is_empty() {
            let mut waited_fences = false;
            for name in stale_custom_names {
                if let Some((_, Some(old_pipe))) = self.compiled_custom_postfx.remove(&name) {
                    if !waited_fences {
                        if let Err(err) = self.wait_all_submitted_fences() {
                            eprintln!("[BBE CustomPostFX] wait_for_fences failed: {err:?}");
                        }
                        waited_fences = true;
                    }
                    // SAFETY: All submitted frames using `old_pipe` have completed above.
                    unsafe {
                        self.device.destroy_pipeline(old_pipe, None);
                    }
                }
            }
        }
        let any_custom_postfx = !active_custom_postfx_names.is_empty();
        if any_custom_postfx {
            for spec in &self.params.custom_postfx {
                if !spec.enabled || spec.wgsl.trim().is_empty() {
                    continue;
                }
                let needs_compile = match self.compiled_custom_postfx.get(&spec.name) {
                    Some((prev_src, _)) => prev_src != &spec.wgsl,
                    None => true,
                };
                if needs_compile {
                    let built = match validate_custom_postfx_wgsl(spec) {
                        Ok(compiled) => match create_shader_module(&self.device, &compiled.spirv) {
                            Ok(module) => {
                                let pipe_res = create_fullscreen_pipeline(
                                    &self.device,
                                    self.pipeline_cache,
                                    self.custom_postfx_rp,
                                    self.custom_postfx_pipeline_layout,
                                    module,
                                    c"vs_custom_postfx",
                                    c"fs_custom_postfx",
                                    false,
                                );
                                unsafe {
                                    self.device.destroy_shader_module(module, None);
                                }
                                match pipe_res {
                                    Ok(pipe) => {
                                        self.custom_postfx_errors.remove(&spec.name);
                                        Some(pipe)
                                    }
                                    Err(err) => {
                                        let msg = format!("{err:?}");
                                        eprintln!(
                                            "[BBE CustomPostFX '{}'] pipeline creation failed: {msg}",
                                            spec.name
                                        );
                                        self.custom_postfx_errors.insert(spec.name.clone(), msg);
                                        None
                                    }
                                }
                            }
                            Err(err) => {
                                let msg = format!("{err:?}");
                                eprintln!(
                                    "[BBE CustomPostFX '{}'] shader module creation failed: {msg}",
                                    spec.name
                                );
                                self.custom_postfx_errors.insert(spec.name.clone(), msg);
                                None
                            }
                        },
                        Err(err) => {
                            let msg = format!("{err}");
                            eprintln!(
                                "[BBE CustomPostFX '{}'] WGSL compile error: {msg}",
                                spec.name
                            );
                            self.custom_postfx_errors.insert(spec.name.clone(), msg);
                            None
                        }
                    };
                    if let Some((_, Some(old_pipe))) = self
                        .compiled_custom_postfx
                        .insert(spec.name.clone(), (spec.wgsl.clone(), built))
                    {
                        unsafe {
                            if let Err(err) =
                                self.wait_all_submitted_fences()
                            {
                                eprintln!("[BBE CustomPostFX] wait_for_fences failed: {err:?}");
                            }
                            self.device.destroy_pipeline(old_pipe, None);
                        }
                    }
                }
            }
            let needed_slots = self
                .params
                .custom_postfx
                .iter()
                .filter(|p| p.enabled)
                .count();
            if needed_slots > self.custom_postfx_ubo_capacity {
                let new_cap = needed_slots.next_power_of_two();
                let new_bytes = vec![0u8; new_cap * self.custom_postfx_ubo_stride];
                let new_ubos = [
                    create_buffer_with_data(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        &new_bytes,
                        vk::BufferUsageFlags::UNIFORM_BUFFER,
                    )?,
                    create_buffer_with_data(
                        &self.instance,
                        self.physical_device,
                        &self.device,
                        &new_bytes,
                        vk::BufferUsageFlags::UNIFORM_BUFFER,
                    )?,
                ];
                unsafe {
                    self.wait_all_submitted_fences()
                        .map_err(RenderError::Vulkan)?;
                    for old in &self.custom_postfx_ubos {
                        destroy_buffer(&self.device, old);
                    }
                }
                self.custom_postfx_ubos = new_ubos;
                self.custom_postfx_ubo_capacity = new_cap;
                self.update_custom_postfx_descriptor_sets();
            }
            let active_names: std::collections::HashSet<&str> = self
                .params
                .custom_postfx
                .iter()
                .map(|p| p.name.as_str())
                .collect();
            let stale_keys: Vec<String> = self
                .compiled_custom_postfx
                .keys()
                .filter(|k| !active_names.contains(k.as_str()))
                .cloned()
                .collect();
            if !stale_keys.is_empty() {
                let _ = self.wait_all_submitted_fences();
                for key in stale_keys {
                    if let Some((_, Some(pipe))) = self.compiled_custom_postfx.remove(&key) {
                        unsafe {
                            self.device.destroy_pipeline(pipe, None);
                        }
                    }
                }
            }
            let has_compiled_pass = self.params.custom_postfx.iter().any(|p| {
                p.enabled
                    && self
                        .compiled_custom_postfx
                        .get(&p.name)
                        .and_then(|(_, pipe)| *pipe)
                        .is_some()
            });
            if has_compiled_pass && self.hdr_b_img.is_none() {
                let img_b = create_image(
                    &self.instance,
                    self.physical_device,
                    &self.device,
                    self.hdr_extent.width.max(1),
                    self.hdr_extent.height.max(1),
                    self.hdr_format,
                    vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                    vk::ImageAspectFlags::COLOR,
                )?;
                let fb_b = create_framebuffer(
                    &self.device,
                    self.custom_postfx_rp,
                    &[img_b.view],
                    self.hdr_extent.width.max(1),
                    self.hdr_extent.height.max(1),
                )?;
                self.wait_all_submitted_fences()
                    .map_err(RenderError::Vulkan)?;
                self.hdr_b_img = Some(img_b);
                self.hdr_b_fb = Some(fb_b);
                self.update_custom_postfx_descriptor_sets();
            }
        }

        let raw_shadow_focus = if self.params.active_camera_override.is_some() {
            let cp = self.params.camera_position();
            let ct = self.params.camera_target();
            cp + (ct - cp).normalize_or_zero() * 12.0
        } else {
            self.params.camera_target()
        };
        let shadow_hyst = (self.params.shadow_distance.clamp(12.0, 120.0) * 0.04).clamp(0.5, 4.0);
        let stable_shadow_focus = match self.last_shadow_focus {
            Some(prev)
                if !self.shadow_dirty
                    && (raw_shadow_focus - prev).length_squared() < shadow_hyst * shadow_hyst =>
            {
                prev
            }
            _ => {
                self.last_shadow_focus = Some(raw_shadow_focus);
                raw_shadow_focus
            }
        };
        if self.params.env_gi.enabled && self.params.env_gi.intensity > 1e-4 {
            let cel_gi = self.params.evaluate_celestial();
            let focus_gi = self.params.camera_target();
            let gi_hash = compute_gi_job_hash(
                &self.params,
                &self.cached_sky_sh,
                focus_gi,
                cel_gi.active_light_dir,
                cel_gi.active_light_color,
            );
            if gi_hash != self.last_gi_job_hash {
                self.last_gi_job_hash = gi_hash;
                let mut surfaces = Vec::with_capacity(self.params.objects.len());
                for obj in &self.params.objects {
                    if obj.render_layers == 0 || obj.opacity <= 1e-4 || obj.transparency >= 0.999 {
                        continue;
                    }
                    surfaces.push(crate::gi::GiSurfaceSample {
                        position: Vec3::from_array(obj.position),
                        half_extents: Vec3::new(
                            obj.scale[0].abs().max(0.1) * 0.5,
                            obj.scale[1].abs().max(0.1) * 0.5,
                            obj.scale[2].abs().max(0.1) * 0.5,
                        ),
                        albedo: Vec3::from_array(obj.base_color),
                        emissive: Vec3::from_array(obj.emissive),
                    });
                }
                let mut lights = Vec::with_capacity(self.params.lights.len());
                for l in &self.params.lights {
                    if l.intensity > 1e-4 && l.range > 1e-3 {
                        lights.push(crate::gi::GiLightSample {
                            position: Vec3::from_array(l.position),
                            color: Vec3::from_array(l.color),
                            intensity: l.intensity,
                            range: l.range,
                        });
                    }
                }
                self.gi_worker.submit(GiSolveJob {
                    gi: self.params.env_gi,
                    sky_sh: self.cached_sky_sh,
                    focus_center: focus_gi,
                    sun_dir: cel_gi.active_light_dir,
                    sun_color: cel_gi.active_light_color,
                    surfaces,
                    lights,
                });
            }
            if let Some(vol) = self.gi_worker.poll_completed() {
                self.gi_probes_scratch.clear();
                self.gi_probes_scratch.extend_from_slice(&vol.probes);
                self.latest_gi_volume = Some(vol);
                self.gi_probes_dirty_mask = (1u8 << FRAMES_IN_FLIGHT) - 1;
            }
        } else {
            self.latest_gi_volume = None;
            self.gi_probes_scratch.clear();
            self.gi_probes_dirty_mask = 0;
            self.last_gi_job_hash = 0;
        }
        if !self.params.reflection_probes.is_empty() {
            let cel_rp = self.params.evaluate_celestial();
            let rp_hash = compute_refl_probe_hash(
                &self.params,
                cel_rp.active_light_dir,
                cel_rp.active_light_color,
            );
            if rp_hash != self.last_refl_probe_hash {
                let mut surfaces = Vec::with_capacity(self.params.objects.len());
                for obj in &self.params.objects {
                    if obj.render_layers == 0 || obj.opacity <= 1e-4 || obj.transparency >= 0.999 {
                        continue;
                    }
                    surfaces.push(crate::gi::GiSurfaceSample {
                        position: Vec3::from_array(obj.position),
                        half_extents: Vec3::new(
                            obj.scale[0].abs().max(0.1) * 0.5,
                            obj.scale[1].abs().max(0.1) * 0.5,
                            obj.scale[2].abs().max(0.1) * 0.5,
                        ),
                        albedo: Vec3::from_array(obj.base_color),
                        emissive: Vec3::from_array(obj.emissive),
                    });
                }
                let mut lights = Vec::with_capacity(self.params.lights.len());
                for l in &self.params.lights {
                    if l.intensity > 1e-4 && l.range > 1e-3 {
                        lights.push(crate::gi::GiLightSample {
                            position: Vec3::from_array(l.position),
                            color: Vec3::from_array(l.color),
                            intensity: l.intensity,
                            range: l.range,
                        });
                    }
                }
                let atmo_rp = self.params.atmosphere_params();
                let baked_layers = bake_reflection_probes_rgba16f_mips(
                    &self.params.reflection_probes,
                    &surfaces,
                    &lights,
                    cel_rp.active_light_dir,
                    cel_rp.active_light_color,
                    &atmo_rp,
                );
                self.wait_all_submitted_fences()
                    .map_err(RenderError::Vulkan)?;
                upload_refl_probe_env_mips(
                    &self.instance,
                    self.physical_device,
                    &self.device,
                    self.graphics_queue,
                    self.command_pool,
                    self.refl_probe_env_img.image,
                    &baked_layers,
                    false,
                )?;
                self.last_refl_probe_hash = rp_hash;
                self.refl_probe_capture_count = self.refl_probe_capture_count.wrapping_add(1);
            }
        } else {
            self.last_refl_probe_hash = 0;
        }
        let desired_local_atlas = compute_required_local_shadow_atlas_size(
            &self.params.lights,
            self.params.cast_shadows,
            self.max_image_dim_2d,
        );
        if self.local_shadow_img.is_some() && desired_local_atlas != self.local_shadow_atlas_size {
            self.ensure_local_shadow_atlas(desired_local_atlas, fi)?;
        } else {
            self.local_shadow_atlas_size = desired_local_atlas;
            self.sync_local_shadow_descriptor_for_slot(fi);
        }
        let (mut scene_u, atmo_u, local_shadow_u, frustum_planes) =
            build_uniforms_with_local_shadows_into(
                &self.params,
                self.logical_extent,
                &self.cached_sky_sh,
                self.frame_counter,
                cam_vel,
                self.supports_wireframe,
                Some(stable_shadow_focus),
                Some(self.shadow_size),
                self.local_shadow_atlas_size,
                false,
                &mut self.scratch_local_shadow_jobs,
                &mut self.scratch_scored_lights,
                &mut self.scratch_partitioned_lights,
                None,
                Some(self.latest_gi_volume.as_ref()),
            );
        if !self.scratch_local_shadow_jobs.is_empty() {
            self.ensure_local_shadow_atlas(desired_local_atlas, fi)?;
        }
        let hdr_w = self.hdr_extent.width.max(1) as f32;
        let hdr_h = self.hdr_extent.height.max(1) as f32;
        scene_u.screen_size = [hdr_w, hdr_h, 1.0 / hdr_w, 1.0 / hdr_h];
        let ae_now = Instant::now();
        let ae_dt = ae_now.saturating_duration_since(self.last_ae_instant).as_secs_f32().clamp(0.001, 0.1);
        self.last_ae_instant = ae_now;
        if self.params.auto_exposure_reset_seq != self.last_ae_reset_seq {
            self.last_ae_reset_seq = self.params.auto_exposure_reset_seq;
            self.adapted_ev = 0.0;
            self.ae_hist_written = [false; FRAMES_IN_FLIGHT];
            self.ae_last_histogram_samples = 0;
        }
        let mut postfx_u = build_postfx_uniform(
            &self.params,
            self.hdr_extent,
            None,
            self.surface_format.format,
            self.frame_counter,
            cam_vel,
        );
        if self.params.auto_exposure_enabled {
            if self.ae_hist_written[fi] && !self.ae_hist_bufs[fi].mapped.is_null() {
                let mut bins = [0u32; AE_HISTOGRAM_BINS];
                // SAFETY: `in_flight_fences[fi]` was awaited above and the GPU barrier flushed SHADER_WRITE -> HOST_READ.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        self.ae_hist_bufs[fi].mapped as *const u32,
                        bins.as_mut_ptr(),
                        AE_HISTOGRAM_BINS,
                    );
                }
                self.ae_last_histogram_samples = bins.iter().map(|&c| c as u64).sum();
                if let Some(target_ev) = compute_ev_from_log_luminance_histogram(
                    &bins,
                    AE_MIN_LOG2_LUM,
                    AE_LOG2_LUM_RANGE,
                ) {
                    let min_ev = self.params.auto_exposure_min_ev.clamp(-6.0, 4.0);
                    let max_ev = self.params.auto_exposure_max_ev.clamp(min_ev, 8.0);
                    let clamped_target = target_ev.clamp(min_ev, max_ev);
                    let speed = self.params.auto_exposure_speed.clamp(0.2, 16.0);
                    let alpha = (1.0 - (-ae_dt * speed).exp()).clamp(0.0, 1.0);
                    self.adapted_ev += (clamped_target - self.adapted_ev) * alpha;
                }
            }
            let adapted_gain = (-self.adapted_ev).exp2().clamp(0.0625, 16.0);
            postfx_u.post_params_a[1] = (postfx_u.post_params_a[1] * adapted_gain).clamp(0.05, 16.0);
        } else {
            self.ae_hist_written = [false; FRAMES_IN_FLIGHT];
        }
        postfx_u.pre_transform_mat = pre_transform_wgsl_mat2(self.pre_transform);
        write_buffer_data(
            &self.device,
            &self.scene_ubos[fi],
            std::slice::from_ref(&scene_u),
        )?;
        let gi_bit = 1u8 << fi;
        if (self.gi_probes_dirty_mask & gi_bit) != 0 && !self.gi_probes_scratch.is_empty() {
            let count = self.gi_probes_scratch.len().min(crate::gi::MAX_GI_PROBES);
            write_buffer_data(
                &self.device,
                &self.gi_probe_bufs[fi],
                &self.gi_probes_scratch[..count],
            )?;
            self.gi_probes_dirty_mask &= !gi_bit;
        }
        write_buffer_data(
            &self.device,
            &self.local_shadow_ubos[fi],
            std::slice::from_ref(&local_shadow_u),
        )?;
        write_buffer_data(
            &self.device,
            &self.atmo_ubos[fi],
            std::slice::from_ref(&atmo_u),
        )?;
        let run_ao = self.params.ao_intensity > 0.001;
        let mut postfx_u = postfx_u;
        if !run_ao {
            postfx_u.post_params_c[0] = 0.0;
        }
        write_buffer_data(
            &self.device,
            &self.postfx_ubos[fi],
            std::slice::from_ref(&postfx_u),
        )?;
        let run_volumetric = volumetric_pass_active(&self.params);
        if self.params.volumetric_clouds.enabled || !self.params.volumetric_cloud_volumes.is_empty() {
            self.cloud_elapsed_secs = (self.cloud_elapsed_secs + ae_dt) % 86400.0;
            let any_cloud_react = (self.params.volumetric_clouds.enabled
                && self.params.volumetric_clouds.object_interaction > 0.001)
                || self
                    .params
                    .volumetric_cloud_volumes
                    .iter()
                    .any(|v| v.density > 0.0001 && v.object_interaction > 0.001);
            if any_cloud_react {
                update_cloud_reactor_velocities(
                    &self.params.objects,
                    ae_dt,
                    &mut self.prev_cloud_reactor_pos,
                    &mut self.cloud_reactor_vels,
                );
                update_smoke_wake_holes(
                    &self.params,
                    ae_dt,
                    &mut self.smoke_wake_holes,
                    &mut self.last_wake_drop_pos,
                );
            } else {
                self.smoke_wake_holes.clear();
            }
        }
        if run_volumetric {
            let vol_u = build_volumetric_uniform(
                &self.params,
                &scene_u,
                self.vol_extent,
                self.frame_counter,
                self.cloud_elapsed_secs,
                &self.cloud_reactor_vels,
                &self.smoke_wake_holes,
            );
            write_buffer_data(
                &self.device,
                &self.volumetric_ubos[fi],
                std::slice::from_ref(&vol_u),
            )?;
            self.volumetric_ubo_is_disabled[fi] = false;
        } else if !self.volumetric_ubo_is_disabled[fi] {
            let vol_u = build_volumetric_uniform(
                &self.params,
                &scene_u,
                self.vol_extent,
                self.frame_counter,
                self.cloud_elapsed_secs,
                &self.cloud_reactor_vels,
                &self.smoke_wake_holes,
            );
            write_buffer_data(
                &self.device,
                &self.volumetric_ubos[fi],
                std::slice::from_ref(&vol_u),
            )?;
            self.volumetric_ubo_is_disabled[fi] = true;
        }
        let run_dof = self.params.dof_focus_dist > 0.0 && self.params.dof_aperture > 0.001;
        let has_active_custom_postfx = self.hdr_b_img.is_some()
            && self.hdr_b_fb.is_some()
            && self.params.custom_postfx.iter().any(|p| {
                p.enabled
                    && self
                        .compiled_custom_postfx
                        .get(&p.name)
                        .and_then(|(_, pipe)| *pipe)
                        .is_some()
            });
        let need_depth_read = run_ao || run_dof || run_volumetric || has_active_custom_postfx;
        let run_bloom = self.params.bloom_intensity > 0.005;
        let use_full_postfx = run_dof
            || self.params.motion_blur_intensity > 0.001
            || self.params.chromatic_intensity > 0.001
            || self.params.sharpen_strength > 0.001
            || self.params.lens_distortion.abs() > 0.001
            || self.params.flare_intensity > 0.001
            || self.params.vibrance.abs() > 0.001
            || self.params.grade_shadows.abs() > 0.001
            || self.params.grade_midtones.abs() > 0.001
            || self.params.grade_highlights.abs() > 0.001
            || self.params.grade_gamma != [1.0, 1.0, 1.0]
            || self.params.grade_gain != [1.0, 1.0, 1.0]
            || self.params.grade_offset != [0.0, 0.0, 0.0]
            || self.params.vignette_color != [0.0, 0.0, 0.0]
            || (self.params.grain_size - 1.0).abs() > 0.01;

        if run_ao {
            let ao_u =
                build_ao_uniform(&self.params, self.hdr_extent, self.ao_extent, viewport_3d);
            write_buffer_data(&self.device, &self.ao_ubos[fi], std::slice::from_ref(&ao_u))?;
        }
        let use_compact_bloom = should_use_compact_bloom(self.params.bloom_quality, &self.quirks);
        if run_bloom {
            let bloom_packed = build_bloom_pass_ubo_bytes(
                &self.params,
                self.hdr_extent,
                &self.bloom_extents,
                [0.0, 0.0, 1.0, 1.0],
                use_compact_bloom,
            );
            write_buffer_data(&self.device, &self.bloom_ubos[fi], &bloom_packed)?;
        }

        let cpu_scene_build_ms = t_frame_start.elapsed().as_secs_f32() * 1000.0;
        let t_cull_start = Instant::now();
        let obj_count = self.params.objects.len();
        let active_cull_mask = self.params.active_cull_mask();
        let needs_per_batch_draw = should_use_object_batches(&self.params)
            || active_cull_mask != DEFAULT_CULL_MASK
            || !self.params.object_overlay_materials.is_empty()
            || self.draw_batches.iter().any(|b| {
                b.cull_mode != MaterialCullMode::Back
                    || b.alpha_mode == 2
                    || b.transparency > 0.001
                    || b.visibility_range_begin > 0.0
                    || b.visibility_range_end > 0.0
                    || b.extra_cull_margin > 0.0
                    || b.render_layers != 1
                    || (b.lod_bias - 1.0).abs() > 1e-4
            });
        let slot_cache_key = (
            self.params.scene_revision,
            self.params.custom_meshes_version,
            obj_count,
        );
        let can_reuse_slots = self.params.scene_revision != 0
            && self.material_slots_cached_rev[fi] == Some(slot_cache_key)
            && (!needs_per_batch_draw
                || self.cached_batch_slots[fi].len() == self.draw_batches.len());
        let mut custom_draw_indices = std::mem::take(&mut self.scratch_custom_draw_indices);
        custom_draw_indices.clear();
        let mut batch_slots = std::mem::take(&mut self.scratch_batch_slots);
        batch_slots.clear();
        if can_reuse_slots {
            custom_draw_indices.extend_from_slice(&self.cached_custom_draw_indices[fi]);
            if needs_per_batch_draw {
                batch_slots.extend_from_slice(&self.cached_batch_slots[fi]);
            }
        } else {
            let mut next_slot = 1usize;
            let mut dedup_map = std::mem::take(&mut self.scratch_material_dedup);
            dedup_map.clear();
            for obj_idx in 0..obj_count {
                let obj_id_if_custom = self.params.objects[obj_idx]
                    .mesh_path
                    .as_ref()
                    .filter(|mp| self.gpu_custom_meshes.contains_key(mp.as_str()))
                    .map(|_| self.params.objects[obj_idx].id);
                if let Some(obj_id) = obj_id_if_custom {
                    let slot = self.resolve_material_slot(
                        fi,
                        obj_id,
                        &mut next_slot,
                        &mut dedup_map,
                    );
                    let ov_slot = self.resolve_overlay_material_slot(
                        fi,
                        obj_id,
                        &mut next_slot,
                        &mut dedup_map,
                    );
                    custom_draw_indices.push((obj_idx, slot, ov_slot));
                }
            }
            if needs_per_batch_draw && !self.draw_batches.is_empty() {
                for batch_idx in 0..self.draw_batches.len() {
                    let obj_id = self.draw_batches[batch_idx].object_id;
                    let slot = self.resolve_material_slot(
                        fi,
                        obj_id,
                        &mut next_slot,
                        &mut dedup_map,
                    );
                    let ov_slot = self.resolve_overlay_material_slot(
                        fi,
                        obj_id,
                        &mut next_slot,
                        &mut dedup_map,
                    );
                    batch_slots.push((slot, ov_slot));
                }
            }
            self.scratch_material_dedup = dedup_map;
            self.cached_custom_draw_indices[fi].clear();
            self.cached_custom_draw_indices[fi].extend_from_slice(&custom_draw_indices);
            self.cached_batch_slots[fi].clear();
            self.cached_batch_slots[fi].extend_from_slice(&batch_slots);
            self.material_slots_cached_rev[fi] = if self.params.scene_revision != 0 {
                Some(slot_cache_key)
            } else {
                None
            };
        }

        if self.params.scene_revision == 0
            || self.cached_custom_meta_rev != Some(slot_cache_key)
            || self.cached_custom_meta.len() != obj_count
        {
            self.cached_custom_meta.clear();
            self.cached_custom_meta.resize(obj_count, None);
            for &(obj_idx, _, _) in &custom_draw_indices {
                let obj = &self.params.objects[obj_idx];
                if let Some(ref mp) = obj.mesh_path {
                    if let Some(cached) = self.gpu_custom_meshes.get(mp) {
                        if cached.index_count > 0 {
                            let (model, _, flip_winding) = object_transform_matrices(obj);
                            let (center, raw_radius, raw_aabb_min, raw_aabb_max) =
                                transform_bounds_aabb(
                                    &model,
                                    cached.bounds_min,
                                    cached.bounds_max,
                                );
                            let (radius, aabb_min, aabb_max) = if obj.skeleton_id.is_some() {
                                let inflated_r = (raw_radius * 2.5).max(2.0);
                                let pad = Vec3::splat(inflated_r);
                                (inflated_r, center - pad, center + pad)
                            } else {
                                (raw_radius, raw_aabb_min, raw_aabb_max)
                            };
                            let push_const =
                                ObjectPushConstants::for_custom_object_with_model(obj, &model);
                            self.cached_custom_meta[obj_idx] = Some(CachedCustomDrawMeta {
                                center,
                                radius,
                                aabb_min,
                                aabb_max,
                                flip_winding,
                                mesh_ptr: cached.mesh_ptr,
                                push_const,
                                mesh_vb_pos: cached.pos_buf.buffer,
                                mesh_vb_attr: cached.attr_buf.buffer,
                                mesh_vb_skin: cached.skin_vb.as_ref().map(|b| b.buffer),
                                mesh_ib: cached.idx_buf.buffer,
                                mesh_index_type: cached.index_type,
                                mesh_index_count: cached.index_count,
                                lod_ib: [
                                    cached.idx_buf.buffer,
                                    cached
                                        .lod1_idx_buf
                                        .as_ref()
                                        .map(|b| b.buffer)
                                        .unwrap_or(cached.idx_buf.buffer),
                                    cached
                                        .lod2_idx_buf
                                        .as_ref()
                                        .map(|b| b.buffer)
                                        .unwrap_or(cached.idx_buf.buffer),
                                ],
                                lod_index_type: [
                                    cached.index_type,
                                    if cached.lod1_index_count > 0 {
                                        cached.lod1_index_type
                                    } else {
                                        cached.index_type
                                    },
                                    if cached.lod2_index_count > 0 {
                                        cached.lod2_index_type
                                    } else {
                                        cached.index_type
                                    },
                                ],
                                lod_index_count: [
                                    cached.index_count,
                                    cached.lod1_index_count,
                                    cached.lod2_index_count,
                                ],
                            });
                        }
                    }
                }
            }
            self.cached_custom_meta_rev = if self.params.scene_revision != 0 {
                Some(slot_cache_key)
            } else {
                None
            };
            let mut bvh_entries = Vec::with_capacity(custom_draw_indices.len());
            for (ci, &(obj_idx, _, _)) in custom_draw_indices.iter().enumerate() {
                if let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) {
                    let margin = self.params.objects[obj_idx].extra_cull_margin.max(0.0);
                    let m_vec = Vec3::splat(margin);
                    bvh_entries.push(BvhEntry {
                        aabb_min: meta.aabb_min - m_vec,
                        aabb_max: meta.aabb_max + m_vec,
                        center: meta.center,
                        radius: meta.radius + margin,
                        item_index: ci as u32,
                    });
                }
            }
            if self.custom_bvh.is_empty() || bvh_entries.len() <= 64 {
                self.custom_bvh = Arc::new(SceneSpatialBvh::build(&bvh_entries));
                self.custom_bvh_rev = self.cached_custom_meta_rev;
                self.custom_bvh_built_rev = self.cached_custom_meta_rev;
                self.custom_bvh_built_key = self.custom_bvh_next_key;
                self.custom_bvh_next_key = self.custom_bvh_next_key.wrapping_add(1);
                self.custom_bvh_pending_revs.clear();
            } else {
                let bvh_key = self.custom_bvh_next_key;
                self.custom_bvh_next_key = self.custom_bvh_next_key.wrapping_add(1);
                self.custom_bvh_builder.submit(bvh_key, bvh_entries);
                self.custom_bvh_rev = self.cached_custom_meta_rev;
                if let Some(rev) = self.cached_custom_meta_rev {
                    self.custom_bvh_pending_revs.insert(bvh_key, rev);
                }
            }
        }
        if let Some((k, new_bvh)) = self.custom_bvh_builder.try_take() {
            if k >= self.custom_bvh_built_key {
                if let Some(completed_rev) = self.custom_bvh_pending_revs.remove(&k) {
                    self.custom_bvh_pending_revs.retain(|&pk, _| pk > k);
                    self.custom_bvh = new_bvh;
                    self.custom_bvh_built_key = k;
                    self.custom_bvh_built_rev = Some(completed_rev);
                    self.local_shadow_dirty = true;
                    self.shadow_dirty = true;
                }
            } else {
                self.custom_bvh_pending_revs.remove(&k);
            }
        }
        {
            let lod_cam_pos = self.params.camera_position();
            for &(obj_idx, _, _) in &custom_draw_indices {
                if let Some(meta) = self
                    .cached_custom_meta
                    .get_mut(obj_idx)
                    .and_then(|m| m.as_mut())
                {
                    let has_l1 = meta.lod_index_count[1] > 0;
                    let has_l2 = meta.lod_index_count[2] > 0;
                    if has_l1 || has_l2 {
                        let obj = &self.params.objects[obj_idx];
                        let dist = (meta.center - lod_cam_pos).length();
                        let prev = self.custom_lod_state.get(&obj.id).copied().unwrap_or(0);
                        let lod = crate::lod::select_lod_level(
                            dist,
                            meta.radius,
                            obj.lod_bias,
                            prev,
                            has_l1,
                            has_l2,
                        );
                        self.custom_lod_state.insert(obj.id, lod);
                        let li = lod as usize;
                        meta.mesh_ib = meta.lod_ib[li];
                        meta.mesh_index_type = meta.lod_index_type[li];
                        meta.mesh_index_count = meta.lod_index_count[li];
                    }
                }
            }
        }

        let mut sel_hash = 0xcbf2_9ce4_8422_2325u64;
        for &sid in &self.params.selected_ids {
            sel_hash ^= sid;
            sel_hash = sel_hash.wrapping_mul(0x1000_0000_01b3);
        }
        let cur_sb_key = (
            self.params.scene_revision,
            self.params.custom_meshes_version,
            obj_count,
            sel_hash,
        );
        if self.params.scene_revision == 0 || self.static_batch_key != Some(cur_sb_key) {
            self.static_batch_key = Some(cur_sb_key);
            self.static_batch_stable_frames = 0;
            if !self.static_custom_batches.is_empty() {
                let retire = self.frame_counter.saturating_add(FRAMES_IN_FLIGHT as u64 + 1);
                for batch in self.static_custom_batches.drain(..) {
                    self.deferred_static_batch_destroy
                        .push(DeferredStaticBatchDestroy {
                            retire_frame: retire,
                            batch,
                        });
                }
            }
            self.static_batched_obj_mask.clear();
        } else {
            self.static_batch_stable_frames = self.static_batch_stable_frames.saturating_add(1);
            if self.static_batch_stable_frames == 8
                && self.static_custom_batches.is_empty()
                && custom_draw_indices.len() >= 4
            {
                let planned = plan_static_custom_batches(&self.params, &custom_draw_indices);
                if !planned.is_empty() {
                    self.static_batched_obj_mask.clear();
                    self.static_batched_obj_mask.resize(obj_count, false);
                    for p in planned {
                        if p.split.indices.is_empty() || p.split.positions.is_empty() {
                            continue;
                        }
                        let pos_buf = create_buffer_with_data(
                            &self.instance,
                            self.physical_device,
                            &self.device,
                            &p.split.positions,
                            vk::BufferUsageFlags::VERTEX_BUFFER,
                        )?;
                        let attr_buf = create_buffer_with_data(
                            &self.instance,
                            self.physical_device,
                            &self.device,
                            &p.split.attributes,
                            vk::BufferUsageFlags::VERTEX_BUFFER,
                        )?;
                        let (idx_buf, index_type) = create_index_buffer_auto(
                            &self.instance,
                            self.physical_device,
                            &self.device,
                            &p.split.indices,
                            p.split.positions.len(),
                        )?;
                        let object_count = p.obj_indices.len() as u32;
                        for oi in p.obj_indices {
                            if oi < self.static_batched_obj_mask.len() {
                                self.static_batched_obj_mask[oi] = true;
                            }
                        }
                        self.static_custom_batches.push(GpuStaticCustomBatch {
                            pos_buf,
                            attr_buf,
                            idx_buf,
                            index_type,
                            index_count: p.split.indices.len() as u32,
                            slot: p.slot,
                            cull_mode: p.cull_mode,
                            cast_shadows: p.cast_shadows,
                            render_layers: p.render_layers,
                            center: p.center,
                            radius: p.radius,
                            aabb_min: p.aabb_min,
                            aabb_max: p.aabb_max,
                            object_count,
                        });
                    }
                }
            }
        }

        self.scratch_selected_custom_outlines.clear();
        self.scratch_selected_alpha_custom_outlines.clear();
        self.scratch_selected_alpha_batch_outlines.clear();
        if self.params.highlight_selected && !self.params.selected_ids.is_empty() {
            for &(obj_idx, slot, _) in &custom_draw_indices {
                let obj = &self.params.objects[obj_idx];
                if !self.params.selected_ids.contains(&obj.id) {
                    continue;
                }
                if obj.effective_alpha_mode() == 2 && obj.opacity <= 0.01 {
                    continue;
                }
                if obj.effective_alpha_mode() == 1 {
                    if let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) {
                        if meta.mesh_index_count > 0 {
                            self.scratch_selected_alpha_custom_outlines.push((obj_idx, slot));
                        }
                    }
                } else if let Some(ref mp) = obj.mesh_path {
                    if let Some(cached) = self.gpu_custom_meshes.get_mut(mp) {
                        if cached.outline_vb.is_none() {
                            if let Some(arc_mesh) = self.params.custom_meshes.get(mp) {
                                let (outline_verts, outline_indices) =
                                    build_local_custom_outline(arc_mesh);
                                if !outline_verts.is_empty() && !outline_indices.is_empty() {
                                    let ovb = create_buffer_with_data(
                                        &self.instance,
                                        self.physical_device,
                                        &self.device,
                                        &outline_verts,
                                        vk::BufferUsageFlags::VERTEX_BUFFER,
                                    )?;
                                    let (oib, o_type) = create_index_buffer_auto(
                                        &self.instance,
                                        self.physical_device,
                                        &self.device,
                                        &outline_indices,
                                        outline_verts.len(),
                                    )?;
                                    cached.outline_vb = Some(ovb);
                                    cached.outline_ib = Some(oib);
                                    cached.outline_index_type = o_type;
                                    cached.outline_index_count = outline_indices.len() as u32;
                                }
                            }
                        }
                        if cached.outline_index_count > 0 {
                            let (model, _, _) = object_transform_matrices(obj);
                            self.scratch_selected_custom_outlines
                                .push((obj_idx, model.to_cols_array_2d()));
                        }
                    }
                }
            }
            for (idx, batch) in self.draw_batches.iter().enumerate() {
                if batch.index_count > 0
                    && batch.alpha_mode == 1
                    && self.params.selected_ids.contains(&batch.object_id)
                {
                    let slot = batch_slots.get(idx).map(|s| s.0).unwrap_or(0);
                    self.scratch_selected_alpha_batch_outlines.push((idx, slot));
                }
            }
        }

        let has_any_outlines = self.params.highlight_selected
            && (self.outline_index_count > 0
                || !self.scratch_selected_custom_outlines.is_empty()
                || !self.scratch_selected_alpha_custom_outlines.is_empty()
                || !self.scratch_selected_alpha_batch_outlines.is_empty());
        if has_any_outlines && viewport_3d.is_some() {
            let thickness_px = (2.4
                * self.params.ui_pixels_per_point.clamp(1.0, 4.0)
                * eff_render_scale)
                .clamp(3.8, 9.5);
            let outline_vis = OutlineUniform {
                view_proj: scene_u.view_proj,
                camera_pos: scene_u.camera_pos,
                outline_color: if self.params.selected_has_collider {
                    OUTLINE_COLLIDER_COLOR
                } else {
                    OUTLINE_VISIBLE_COLOR
                },
                screen_params: [
                    self.hdr_extent.width.max(1) as f32,
                    self.hdr_extent.height.max(1) as f32,
                    thickness_px,
                    scene_u.post_params_d[3],
                ],
            };
            write_buffer_data(
                &self.device,
                &self.outline_ubos[fi],
                std::slice::from_ref(&outline_vis),
            )?;
        }

        let mut particle_index_count = 0u32;
        if !self.params.particles.is_empty() && viewport_3d.is_some() {
            let cam_pos = self.params.camera_position();
            let cam_target = self.params.camera_target();
            let (p_verts, p_indices) =
                build_particle_billboards(&self.params.particles, cam_pos, cam_target);
            if !p_indices.is_empty()
                && p_verts.len() <= PARTICLE_MAX_VERTICES
                && p_indices.len() <= PARTICLE_MAX_INDICES
            {
                write_buffer_data(&self.device, &self.particle_vbs[fi], &p_verts)?;
                write_buffer_data(&self.device, &self.particle_ibs[fi], &p_indices)?;
                let (particle_view, has_flipbook) =
                    match self.params.particle_flipbook_texture.as_deref() {
                        Some(path) => match self.texture_cache.get_or_load_with_space(
                            &self.instance,
                            self.physical_device,
                            &self.device,
                            self.graphics_queue,
                            self.command_pool,
                            path,
                            TextureColorSpace::Srgb,
                        ) {
                            Some(v) => (v, true),
                            None => (self.texture_cache.white_view(), false),
                        },
                        None => (self.texture_cache.white_view(), false),
                    };
                if self.particle_bound_views[fi] != particle_view {
                    let img_info = [vk::DescriptorImageInfo::default()
                        .image_view(particle_view)
                        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                    let write = [vk::WriteDescriptorSet::default()
                        .dst_set(self.particle_sets[fi])
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&img_info)];
                    unsafe { self.device.update_descriptor_sets(&write, &[]) };
                    self.particle_bound_views[fi] = particle_view;
                }
                let particle_u = ParticleUniform {
                    view_proj: scene_u.view_proj,
                    flags: [if has_flipbook { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
                };
                write_buffer_data(
                    &self.device,
                    &self.particle_ubos[fi],
                    std::slice::from_ref(&particle_u),
                )?;
                particle_index_count = p_indices.len() as u32;
            }
        }

        let mut debug_line_vertex_count = 0u32;
        if !self.params.collider_wireframes.is_empty() && viewport_3d.is_some()
        {
            let mut h: u64 = 0xcbf29ce484222325 ^ (self.params.collider_wireframes.len() as u64);
            for wf in &self.params.collider_wireframes {
                h = h.wrapping_mul(0x100000001b3) ^ (wf.shape as u64);
                for v in wf.position.iter().chain(wf.rotation_deg.iter()).chain(wf.scale.iter()).chain(wf.color.iter()) {
                    h = h.wrapping_mul(0x100000001b3) ^ (v.to_bits() as u64);
                }
                if let Some(edges) = wf.custom_edges.as_ref() {
                    h = h.wrapping_mul(0x100000001b3) ^ (std::sync::Arc::as_ptr(edges) as usize as u64);
                    h = h.wrapping_mul(0x100000001b3) ^ (edges.len() as u64);
                }
            }
            if h == 0 {
                h = 1;
            }
            if self.cached_debug_line_hashes[fi] == h {
                debug_line_vertex_count = self.cached_debug_line_counts[fi];
            } else {
                let line_verts = build_collider_wireframe_lines(&self.params.collider_wireframes);
                let clamped = line_verts.len().min(DEBUG_LINE_MAX_VERTICES) & !1;
                if clamped > 0 {
                    write_buffer_data(
                        &self.device,
                        &self.debug_line_vbs[fi],
                        &line_verts[..clamped],
                    )?;
                    debug_line_vertex_count = clamped as u32;
                }
                self.cached_debug_line_hashes[fi] = h;
                self.cached_debug_line_counts[fi] = debug_line_vertex_count;
            }
        }

        let mut gizmo_index_count = 0u32;
        if matches!(self.params.gizmo_mode, 1 | 2 | 3) {
            if let Some(origin) = self.params.selected_origin() {
                let cam_pos = self.params.camera_position();
                let dist = if self.params.is_ortho {
                    self.params.camera_dist
                } else {
                    (cam_pos - Vec3::from_array(origin)).length()
                };
                let fov_factor =
                    (self.params.camera_fov_deg.clamp(20.0, 120.0).to_radians() * 0.5).tan()
                        / (30.0_f32.to_radians()).tan();
                let gizmo_scale = (dist * fov_factor * 0.175).clamp(0.22, 7.5);
                let grot = self.params.gizmo_rotation_deg;
                let gizmo_key = GizmoCacheKey {
                    mode: self.params.gizmo_mode,
                    active_axis: self.params.active_gizmo_axis,
                    origin: [
                        origin[0].to_bits(),
                        origin[1].to_bits(),
                        origin[2].to_bits(),
                    ],
                    rotation_deg: [grot[0].to_bits(), grot[1].to_bits(), grot[2].to_bits()],
                    scale: gizmo_scale.to_bits(),
                };
                if self.cached_gizmo_key != Some(gizmo_key) {
                    let (verts, indices) = match self.params.gizmo_mode {
                        1 => build_translate_gizmo_oriented(
                            origin,
                            grot,
                            gizmo_scale,
                            self.params.active_gizmo_axis,
                        ),
                        2 => build_rotate_gizmo_oriented(
                            origin,
                            grot,
                            gizmo_scale,
                            self.params.active_gizmo_axis,
                        ),
                        3 => build_scale_gizmo_oriented(
                            origin,
                            grot,
                            gizmo_scale,
                            self.params.active_gizmo_axis,
                        ),
                        _ => (Vec::new(), Vec::new()),
                    };
                    self.cached_gizmo_verts = verts;
                    self.cached_gizmo_indices = indices;
                    self.cached_gizmo_key = Some(gizmo_key);
                }
                if self.cached_gizmo_verts.len() <= GIZMO_MAX_VERTICES
                    && self.cached_gizmo_indices.len() <= GIZMO_MAX_INDICES
                    && !self.cached_gizmo_indices.is_empty()
                {
                    if self.gizmo_slot_keys[fi] != Some(gizmo_key) {
                        write_buffer_data(
                            &self.device,
                            &self.gizmo_vbs[fi],
                            &self.cached_gizmo_verts,
                        )?;
                        write_buffer_data(
                            &self.device,
                            &self.gizmo_ibs[fi],
                            &self.cached_gizmo_indices,
                        )?;
                        self.gizmo_slot_keys[fi] = Some(gizmo_key);
                    }
                    gizmo_index_count = self.cached_gizmo_indices.len() as u32;
                }
            }
        }

        if gizmo_index_count > 0 || debug_line_vertex_count > 0 {
            let now = Instant::now();
            let dt = self
                .last_gizmo_time
                .map(|prev| now.saturating_duration_since(prev).as_secs_f32().clamp(0.001, 0.1))
                .unwrap_or(1.0 / 60.0);
            self.last_gizmo_time = Some(now);
            let (ring_alphas, view_dir_and_mode, origin_and_pad) =
                if self.params.gizmo_mode == 2 {
                    if let Some(origin) = self.params.selected_origin() {
                        let cam_pos = self.params.camera_position();
                        let view_dir = (cam_pos - Vec3::from_array(origin)).normalize_or_zero();
                        let rot = euler_deg_to_quat_yxz(self.params.gizmo_rotation_deg);
                        let axes = [rot * Vec3::X, rot * Vec3::Y, rot * Vec3::Z];
                        let active_idx = match self.params.active_gizmo_axis {
                            1 => Some(0),
                            2 => Some(1),
                            3 => Some(2),
                            _ => None,
                        };
                        let lerp_alpha = 1.0 - (-16.0 * dt).exp();
                        for i in 0..3 {
                            let ndotv = view_dir.dot(axes[i]).abs();
                            let target = if active_idx == Some(i) {
                                1.0
                            } else {
                                smoothstep_f32(0.08, 0.25, ndotv)
                            };
                            self.gizmo_ring_alphas[i] +=
                                (target - self.gizmo_ring_alphas[i]) * lerp_alpha;
                        }
                        (
                            [
                                self.gizmo_ring_alphas[0],
                                self.gizmo_ring_alphas[1],
                                self.gizmo_ring_alphas[2],
                                1.0,
                            ],
                            [view_dir.x, view_dir.y, view_dir.z, 1.0],
                            [origin[0], origin[1], origin[2], 0.0],
                        )
                    } else {
                        self.gizmo_ring_alphas = [1.0, 1.0, 1.0];
                        ([1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4])
                    }
                } else {
                    self.gizmo_ring_alphas = [1.0, 1.0, 1.0];
                    ([1.0, 1.0, 1.0, 1.0], [0.0, 0.0, 1.0, 0.0], [0.0; 4])
                };
            let gizmo_u = GizmoUniform {
                view_proj: scene_u.view_proj,
                ring_alphas,
                view_dir_and_mode,
                origin_and_pad,
            };
            write_buffer_data(
                &self.device,
                &self.gizmo_ubos[fi],
                std::slice::from_ref(&gizmo_u),
            )?;
        }

        let cpu_culling_ms = t_cull_start.elapsed().as_secs_f32() * 1000.0;
        let t_cmd_start = Instant::now();
        let mut stat_draw_calls = 0u32;
        let mut stat_shadow_draw_calls = 0u32;
        let mut stat_local_shadow_draw_calls = 0u32;
        let mut stat_triangle_count = 0u64;
        let mut stat_visible_objects = 0u32;
        let mut stat_csm_rendered = false;
        let mut stat_local_shadow_rendered = false;
        self.timestamp_pass_written[fi] = [false; 8];
        let ts_base = (fi as u32) * TIMESTAMP_QUERIES_PER_FRAME;
        let ts_pool = if self.params.gpu_profiler_enabled || self.headless_image.is_some() { self.timestamp_pool } else { None };

        unsafe {
            let cmd = self.command_buffers[fi];
            self.device
                .reset_command_buffer(cmd, vk::CommandBufferResetFlags::empty())
                .map_err(RenderError::Vulkan)?;
            self.device
                .begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(RenderError::Vulkan)?;
            if let Some(pool) = ts_pool {
                self.device.cmd_reset_query_pool(cmd, pool, ts_base, TIMESTAMP_QUERIES_PER_FRAME);
                self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base + 14);
                self.timestamp_pass_written[fi][7] = true;
            }

            if viewport_3d.is_some() {
                let shadow_key = ShadowCacheKey {
                    csm_view_proj: scene_u.csm_view_proj,
                    cast_shadows: self.params.cast_shadows,
                    sun_enabled: self.params.sun_enabled,
                    index_count: self.index_count,
                    camera_cull_mask: self.params.camera_cull_mask,
                    custom_shadow_hash: self.baked_custom_shadow_hash,
                    skin_palettes_version: self.params.skin_palettes_version,
                    shadow_size: self.shadow_size,
                };
                if self.shadow_dirty || self.last_shadow_key != Some(shadow_key) {
                    let shadow_clear = [vk::ClearValue {
                        depth_stencil: vk::ClearDepthStencilValue {
                            depth: 0.0,
                            stencil: 0,
                        },
                    }];
                    let cur_shadow_size = self.shadow_size;
                    stat_csm_rendered = true;
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base);
                        self.timestamp_pass_written[fi][0] = true;
                    }
                    for cascade_idx in 0..CASCADE_COUNT {
                    let shadow_begin = vk::RenderPassBeginInfo::default()
                        .render_pass(self.shadow_rp)
                        .framebuffer(self.shadow_fbs[cascade_idx])
                        .render_area(vk::Rect2D {
                            offset: vk::Offset2D { x: 0, y: 0 },
                            extent: vk::Extent2D {
                                width: cur_shadow_size,
                                height: cur_shadow_size,
                            },
                        })
                        .clear_values(&shadow_clear);
                    self.device.cmd_begin_render_pass(
                        cmd,
                        &shadow_begin,
                        vk::SubpassContents::INLINE,
                    );
                    let has_shadow_geo =
                        self.index_count > 0 || !custom_draw_indices.is_empty();
                    if self.params.cast_shadows && self.params.sun_enabled && has_shadow_geo {
                        let s_vp = [vk::Viewport {
                            x: 0.0,
                            y: 0.0,
                            width: cur_shadow_size as f32,
                            height: cur_shadow_size as f32,
                            min_depth: 0.0,
                            max_depth: 1.0,
                        }];
                        let s_sc = [vk::Rect2D {
                            offset: vk::Offset2D { x: 0, y: 0 },
                            extent: vk::Extent2D {
                                width: cur_shadow_size,
                                height: cur_shadow_size,
                            },
                        }];
                        self.device.cmd_set_viewport(cmd, 0, &s_vp);
                        self.device.cmd_set_scissor(cmd, 0, &s_sc);
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.shadow_pipeline,
                        );
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.pbr_pipeline_layout,
                            0,
                            &[self.pbr_sets[fi]],
                            &[],
                        );
                        if self.index_count > 0 {
                            let mut id_pc = ObjectPushConstants::identity();
                            id_pc.skin_params[2] = cascade_idx as u32;
                            self.device.cmd_push_constants(
                                cmd,
                                self.pbr_pipeline_layout,
                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                0,
                                push_constants_bytes(&id_pc),
                            );
                            self.device
                                .cmd_bind_vertex_buffers(cmd, 0, &[self.pos_buf.buffer], &[0]);
                            self.device.cmd_bind_index_buffer(
                                cmd,
                                self.idx_buf.buffer,
                                0,
                                self.scene_index_type,
                            );
                            let all_cast = self
                                .draw_batches
                                .iter()
                                .all(|b| b.cast_shadows && b.alpha_mode == 0);
                            if all_cast || self.draw_batches.is_empty() {
                                self.device
                                    .cmd_draw_indexed(cmd, self.index_count, 1, 0, 0, 0);
                            } else {
                                for batch in &self.draw_batches {
                                    if batch.index_count > 0
                                        && batch.cast_shadows
                                        && batch.alpha_mode == 0
                                        && batch.transparency < 0.999
                                        && (batch.render_layers & active_cull_mask) != 0
                                    {
                                        self.device.cmd_draw_indexed(
                                            cmd,
                                            batch.index_count,
                                            1,
                                            batch.first_index,
                                            0,
                                            0,
                                        );
                                        stat_shadow_draw_calls += 1;
                                    }
                                }
                            }
                        }
                        let light_vp_mat =
                            Mat4::from_cols_array_2d(&scene_u.csm_view_proj[cascade_idx]);
                        let shadow_frustum_planes = extract_frustum_planes(&light_vp_mat);
                        self.scratch_shadow_custom_draws.clear();
                        self.scratch_shadow_alpha_custom_draws.clear();
                        let use_bvh_csm = !self.custom_bvh.is_empty()
                            && self.custom_bvh_built_rev == self.cached_custom_meta_rev
                            && self.custom_bvh.item_count() == custom_draw_indices.len();
                        if use_bvh_csm {
                            self.custom_bvh.query_frustum(
                                &shadow_frustum_planes,
                                &mut self.scratch_bvh_shadow_visible,
                            );
                        }
                        let csm_iter_len = if use_bvh_csm {
                            self.scratch_bvh_shadow_visible.len()
                        } else {
                            custom_draw_indices.len()
                        };
                        for ci_i in 0..csm_iter_len {
                            let idx_in_list = if use_bvh_csm {
                                self.scratch_bvh_shadow_visible[ci_i] as usize
                            } else {
                                ci_i
                            };
                            let (obj_idx, slot, _) = custom_draw_indices[idx_in_list];
                            if self.static_batched_obj_mask.get(obj_idx).copied().unwrap_or(false) {
                                continue;
                            }
                            let obj = &self.params.objects[obj_idx];
                            let am = obj.effective_alpha_mode();
                            if !obj.cast_shadows
                                || am == 2
                                || obj.is_fully_transparent()
                                || (obj.render_layers & active_cull_mask) == 0
                            {
                                continue;
                            }
                            if let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) {
                                if meta.mesh_index_count > 0
                                    && sphere_in_frustum(
                                        &shadow_frustum_planes,
                                        meta.center,
                                        meta.radius,
                                    )
                                {
                                    if am == 1 {
                                        self.scratch_shadow_alpha_custom_draws
                                            .push((meta.mesh_ptr, obj_idx, slot));
                                    } else {
                                        self.scratch_shadow_custom_draws
                                            .push((meta.mesh_ptr, obj_idx));
                                    }
                                }
                            }
                        }
                        self.scratch_shadow_custom_draws
                            .sort_unstable_by_key(|&(mesh_ptr, _)| mesh_ptr);
                        let mut bound_shadow_pipe = self.shadow_pipeline;
                        let mut bound_shadow_mesh: Option<usize> = None;
                        let mut bound_shadow_ib: Option<(vk::Buffer, vk::IndexType)> = None;
                        let mut bound_shadow_skin_vb: Option<vk::Buffer> = None;
                        for &(mesh_ptr, obj_idx) in &self.scratch_shadow_custom_draws {
                            let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) else {
                                continue;
                            };
                            if meta.mesh_index_count == 0 {
                                continue;
                            }
                            let skin = self.resolve_object_skin(obj_idx, meta.mesh_vb_skin);
                            let no_cull = meta.flip_winding
                                || self
                                    .params.objects
                                    .get(obj_idx)
                                    .map(|o| o.double_sided || o.cull_mode != MaterialCullMode::Back)
                                    .unwrap_or(false);
                            let want_pipe = match (skin.is_some(), no_cull) {
                                (true, true) => self.shadow_skinned_cull_none_pipeline,
                                (true, false) => self.shadow_skinned_pipeline,
                                (false, true) => self.shadow_cull_none_pipeline,
                                (false, false) => self.shadow_pipeline,
                            };
                            if bound_shadow_pipe != want_pipe {
                                self.device.cmd_bind_pipeline(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    want_pipe,
                                );
                                bound_shadow_pipe = want_pipe;
                            }
                            let mut pc = meta.push_const;
                            if let Some((svb, sp)) = skin {
                                pc.skin_params = sp;
                                if bound_shadow_skin_vb != Some(svb) {
                                    self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                    bound_shadow_skin_vb = Some(svb);
                                }
                            }
                            pc.skin_params[2] = cascade_idx as u32;
                            self.device.cmd_push_constants(
                                cmd,
                                self.pbr_pipeline_layout,
                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                0,
                                push_constants_bytes(&pc),
                            );
                            if bound_shadow_mesh != Some(mesh_ptr) {
                                self.device.cmd_bind_vertex_buffers(
                                    cmd,
                                    0,
                                    &[meta.mesh_vb_pos],
                                    &[0],
                                );
                                bound_shadow_mesh = Some(mesh_ptr);
                            }
                            let ib_key = (meta.mesh_ib, meta.mesh_index_type);
                            if bound_shadow_ib != Some(ib_key) {
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    meta.mesh_ib,
                                    0,
                                    meta.mesh_index_type,
                                );
                                bound_shadow_ib = Some(ib_key);
                            }
                            self.device.cmd_draw_indexed(
                                cmd,
                                meta.mesh_index_count,
                                1,
                                0,
                                0,
                                0,
                            );
                            stat_shadow_draw_calls += 1;
                        }
                        if !self.static_custom_batches.is_empty() {
                            if bound_shadow_pipe != self.shadow_pipeline {
                                self.device.cmd_bind_pipeline(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    self.shadow_pipeline,
                                );
                            }
                            let mut id_pc = ObjectPushConstants::identity();
                            id_pc.skin_params[2] = cascade_idx as u32;
                            self.device.cmd_push_constants(
                                cmd,
                                self.pbr_pipeline_layout,
                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                0,
                                push_constants_bytes(&id_pc),
                            );
                            for sb in &self.static_custom_batches {
                                if sb.index_count == 0
                                    || !sb.cast_shadows
                                    || (sb.render_layers & active_cull_mask) == 0
                                    || !sphere_in_frustum(&shadow_frustum_planes, sb.center, sb.radius)
                                {
                                    continue;
                                }
                                self.device.cmd_bind_vertex_buffers(
                                    cmd,
                                    0,
                                    &[sb.pos_buf.buffer],
                                    &[0],
                                );
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    sb.idx_buf.buffer,
                                    0,
                                    sb.index_type,
                                );
                                self.device.cmd_draw_indexed(cmd, sb.index_count, 1, 0, 0, 0);
                                stat_shadow_draw_calls += 1;
                            }
                        }
                        let has_alpha_shadow_batches = self.index_count > 0
                            && self.draw_batches.iter().any(|b| {
                                b.index_count > 0
                                    && b.cast_shadows
                                    && b.alpha_mode == 1
                                    && b.transparency < 0.999
                                    && (b.render_layers & active_cull_mask) != 0
                            });
                        if has_alpha_shadow_batches
                            || !self.scratch_shadow_alpha_custom_draws.is_empty()
                        {
                            self.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                self.shadow_alpha_pipeline,
                            );
                            let mut bound_alpha_slot: Option<usize> = None;
                            if has_alpha_shadow_batches {
                                let mut id_pc = ObjectPushConstants::identity();
                                id_pc.skin_params[2] = cascade_idx as u32;
                                self.device.cmd_push_constants(
                                    cmd,
                                    self.pbr_pipeline_layout,
                                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                    0,
                                    push_constants_bytes(&id_pc),
                                );
                                self.device.cmd_bind_vertex_buffers(
                                    cmd,
                                    0,
                                    &[self.pos_buf.buffer, self.attr_buf.buffer],
                                    &[0, 0],
                                );
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    self.idx_buf.buffer,
                                    0,
                                    self.scene_index_type,
                                );
                                for (idx, batch) in self.draw_batches.iter().enumerate() {
                                    if batch.index_count > 0
                                        && batch.cast_shadows
                                        && batch.alpha_mode == 1
                                        && batch.transparency < 0.999
                                        && (batch.render_layers & active_cull_mask) != 0
                                    {
                                        let slot = batch_slots.get(idx).map(|s| s.0).unwrap_or(0);
                                        if bound_alpha_slot != Some(slot) {
                                            self.device.cmd_bind_descriptor_sets(
                                                cmd,
                                                vk::PipelineBindPoint::GRAPHICS,
                                                self.pbr_pipeline_layout,
                                                1,
                                                &[self.material_sets[fi][slot]],
                                                &[],
                                            );
                                            bound_alpha_slot = Some(slot);
                                        }
                                        self.device.cmd_draw_indexed(
                                            cmd,
                                            batch.index_count,
                                            1,
                                            batch.first_index,
                                            0,
                                            0,
                                        );
                                        stat_shadow_draw_calls += 1;
                                    }
                                }
                            }
                            self.scratch_shadow_alpha_custom_draws
                                .sort_unstable_by_key(|&(mesh_ptr, _, slot)| (slot, mesh_ptr));
                            let mut bound_alpha_pipe = self.shadow_alpha_pipeline;
                            let mut bound_alpha_mesh: Option<usize> = None;
                            let mut bound_alpha_ib: Option<(vk::Buffer, vk::IndexType)> = None;
                            let mut bound_alpha_skin_vb: Option<vk::Buffer> = None;
                            for &(mesh_ptr, obj_idx, slot) in
                                &self.scratch_shadow_alpha_custom_draws
                            {
                                let Some(meta) =
                                    self.cached_custom_meta.get(obj_idx).and_then(|m| *m)
                                else {
                                    continue;
                                };
                                if meta.mesh_index_count == 0 {
                                    continue;
                                }
                                let skin = self.resolve_object_skin(obj_idx, meta.mesh_vb_skin);
                                let want_pipe = if skin.is_some() {
                                    self.shadow_alpha_skinned_pipeline
                                } else {
                                    self.shadow_alpha_pipeline
                                };
                                if bound_alpha_pipe != want_pipe {
                                    self.device.cmd_bind_pipeline(
                                        cmd,
                                        vk::PipelineBindPoint::GRAPHICS,
                                        want_pipe,
                                    );
                                    bound_alpha_pipe = want_pipe;
                                }
                                if bound_alpha_slot != Some(slot) {
                                    self.device.cmd_bind_descriptor_sets(
                                        cmd,
                                        vk::PipelineBindPoint::GRAPHICS,
                                        self.pbr_pipeline_layout,
                                        1,
                                        &[self.material_sets[fi][slot]],
                                        &[],
                                    );
                                    bound_alpha_slot = Some(slot);
                                }
                                let mut pc = meta.push_const;
                                if let Some((svb, sp)) = skin {
                                    pc.skin_params = sp;
                                    if bound_alpha_skin_vb != Some(svb) {
                                        self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                        bound_alpha_skin_vb = Some(svb);
                                    }
                                }
                                pc.skin_params[2] = cascade_idx as u32;
                                self.device.cmd_push_constants(
                                    cmd,
                                    self.pbr_pipeline_layout,
                                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                    0,
                                    push_constants_bytes(&pc),
                                );
                                if bound_alpha_mesh != Some(mesh_ptr) {
                                    self.device.cmd_bind_vertex_buffers(
                                        cmd,
                                        0,
                                        &[meta.mesh_vb_pos, meta.mesh_vb_attr],
                                        &[0, 0],
                                    );
                                    bound_alpha_mesh = Some(mesh_ptr);
                                }
                                let ib_key = (meta.mesh_ib, meta.mesh_index_type);
                                if bound_alpha_ib != Some(ib_key) {
                                    self.device.cmd_bind_index_buffer(
                                        cmd,
                                        meta.mesh_ib,
                                        0,
                                        meta.mesh_index_type,
                                    );
                                    bound_alpha_ib = Some(ib_key);
                                }
                                self.device.cmd_draw_indexed(
                                    cmd,
                                    meta.mesh_index_count,
                                    1,
                                    0,
                                    0,
                                    0,
                                );
                                stat_shadow_draw_calls += 1;
                            }
                        }
                    }
                    self.device.cmd_end_render_pass(cmd);
                    }
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 1);
                    }
                    self.shadow_dirty = false;
                    self.last_shadow_key = Some(shadow_key);
                    self.baked_custom_shadow_hash = custom_shadow_hash(
                        &self.params.objects,
                        &self.params.custom_meshes,
                    );
                }

                let local_shadow_key = LocalShadowCacheKey {
                    tile_count: self.scratch_local_shadow_jobs.len() as u32,
                    tile_mat: local_shadow_u.tile_mat,
                    tile_uv_rect: local_shadow_u.tile_uv_rect,
                    tile_params: local_shadow_u.tile_params,
                    cast_shadows: self.params.cast_shadows,
                    index_count: self.index_count,
                    custom_shadow_hash: self.baked_custom_shadow_hash,
                };
                let full_local_clear =
                    self.local_shadow_dirty || !self.local_shadow_atlas_initialized;
                let mut dirty_tile_mask = 0u32;
                let mut new_tile_keys = if full_local_clear {
                    [None; MAX_LOCAL_SHADOW_TILES]
                } else {
                    self.cached_local_tile_keys
                };
                for (ji, job) in self.scratch_local_shadow_jobs.iter().enumerate() {
                    let ti = (job.tile_index as usize).min(MAX_LOCAL_SHADOW_TILES - 1);
                    let tk = LocalShadowSingleTileKey {
                        tile_mat: local_shadow_u.tile_mat[ti],
                        tile_uv_rect: local_shadow_u.tile_uv_rect[ti],
                        tile_params: local_shadow_u.tile_params[ti],
                        shadow_mode: job.shadow_mode,
                        cast_shadows: self.params.cast_shadows,
                        index_count: self.index_count,
                        custom_shadow_hash: self.baked_custom_shadow_hash,
                    };
                    new_tile_keys[ti] = Some(tk);
                    if full_local_clear || self.cached_local_tile_keys[ti] != Some(tk) {
                        dirty_tile_mask |= 1u32 << ji;
                    }
                }
                if let Some(local_shadow_fb) =
                    self.local_shadow_fb.filter(|_| full_local_clear || dirty_tile_mask != 0)
                {
                    let local_clear = [vk::ClearValue {
                        depth_stencil: vk::ClearDepthStencilValue {
                            depth: 1.0,
                            stencil: 0,
                        },
                    }];
                    let use_partial_tile_rp = !full_local_clear && self.local_shadow_atlas_initialized;
                    stat_local_shadow_rendered = true;
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base + 2);
                        self.timestamp_pass_written[fi][1] = true;
                    }
                    let active_local_rp = if use_partial_tile_rp {
                        self.local_shadow_rp_load
                    } else {
                        self.local_shadow_rp
                    };
                    let local_begin = vk::RenderPassBeginInfo::default()
                        .render_pass(active_local_rp)
                        .framebuffer(local_shadow_fb)
                        .render_area(vk::Rect2D {
                            offset: vk::Offset2D { x: 0, y: 0 },
                            extent: vk::Extent2D {
                                width: self.local_shadow_atlas_size,
                                height: self.local_shadow_atlas_size,
                            },
                        })
                        .clear_values(&local_clear);
                    self.device.cmd_begin_render_pass(
                        cmd,
                        &local_begin,
                        vk::SubpassContents::INLINE,
                    );
                    let has_shadow_geo =
                        self.index_count > 0 || !custom_draw_indices.is_empty();
                    if self.params.cast_shadows && !self.scratch_local_shadow_jobs.is_empty() && has_shadow_geo {
                        let use_bvh_local = !self.custom_bvh.is_empty()
                            && self.custom_bvh_built_rev == self.cached_custom_meta_rev
                            && self.custom_bvh.item_count() == custom_draw_indices.len();
                        if !use_bvh_local {
                            self.scratch_shadow_custom_draws.clear();
                            self.scratch_shadow_alpha_custom_draws.clear();
                            for &(obj_idx, slot, _) in &custom_draw_indices {
                                if self
                                    .static_batched_obj_mask
                                    .get(obj_idx)
                                    .copied()
                                    .unwrap_or(false)
                                {
                                    continue;
                                }
                                let obj = &self.params.objects[obj_idx];
                                let am = obj.effective_alpha_mode();
                                if !obj.cast_shadows
                                    || am == 2
                                    || obj.is_fully_transparent()
                                    || (obj.render_layers & active_cull_mask) == 0
                                {
                                    continue;
                                }
                                if let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) {
                                    if am == 1 {
                                        self.scratch_shadow_alpha_custom_draws
                                            .push((meta.mesh_ptr, obj_idx, slot));
                                    } else {
                                        self.scratch_shadow_custom_draws.push((meta.mesh_ptr, obj_idx));
                                    }
                                }
                            }
                            self.scratch_shadow_custom_draws
                                .sort_unstable_by_key(|&(mesh_ptr, _)| mesh_ptr);
                            self.scratch_shadow_alpha_custom_draws
                                .sort_unstable_by_key(|&(mesh_ptr, _, slot)| (slot, mesh_ptr));
                        }
                        let has_alpha_local_batches = self.index_count > 0
                            && self.draw_batches.iter().any(|b| {
                                b.index_count > 0
                                    && b.cast_shadows
                                    && b.alpha_mode == 1
                                    && b.transparency < 0.999
                                    && (b.render_layers & active_cull_mask) != 0
                            });
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.local_shadow_pipeline,
                        );
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.pbr_pipeline_layout,
                            0,
                            &[self.pbr_sets[fi]],
                            &[],
                        );
                        let mut bound_local_pipe = self.local_shadow_pipeline;
                        let mut last_bvh_light_key: Option<([u32; 3], u32)> = None;
                        for (ji, job) in self.scratch_local_shadow_jobs.iter().enumerate() {
                            if (dirty_tile_mask & (1u32 << ji)) == 0 {
                                continue;
                            }
                            let tile_vp = [vk::Viewport {
                                x: job.px_x as f32,
                                y: job.px_y as f32,
                                width: job.px_w as f32,
                                height: job.px_h as f32,
                                min_depth: 0.0,
                                max_depth: 1.0,
                            }];
                            let tile_sc = [vk::Rect2D {
                                offset: vk::Offset2D {
                                    x: job.px_x as i32,
                                    y: job.px_y as i32,
                                },
                                extent: vk::Extent2D {
                                    width: job.px_w,
                                    height: job.px_h,
                                },
                            }];
                            if use_partial_tile_rp {
                                let clear_att = [vk::ClearAttachment {
                                    aspect_mask: vk::ImageAspectFlags::DEPTH,
                                    color_attachment: 0,
                                    clear_value: local_clear[0],
                                }];
                                let clear_rect = [vk::ClearRect {
                                    rect: tile_sc[0],
                                    base_array_layer: 0,
                                    layer_count: 1,
                                }];
                                self.device.cmd_clear_attachments(cmd, &clear_att, &clear_rect);
                            }
                            if bound_local_pipe != self.local_shadow_pipeline {
                                self.device.cmd_bind_pipeline(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    self.local_shadow_pipeline,
                                );
                                bound_local_pipe = self.local_shadow_pipeline;
                            }
                            let bvh_key = (
                                [
                                    job.light_pos.x.to_bits(),
                                    job.light_pos.y.to_bits(),
                                    job.light_pos.z.to_bits(),
                                ],
                                job.shadow_range.to_bits(),
                            );
                            if use_bvh_local && last_bvh_light_key != Some(bvh_key) {
                                last_bvh_light_key = Some(bvh_key);
                                self.scratch_shadow_custom_draws.clear();
                                self.scratch_shadow_alpha_custom_draws.clear();
                                self.custom_bvh.query_sphere(
                                    job.light_pos,
                                    job.shadow_range,
                                    &mut self.scratch_bvh_shadow_visible,
                                );
                                for &ci in &self.scratch_bvh_shadow_visible {
                                    let (obj_idx, slot, _) = custom_draw_indices[ci as usize];
                                    if self
                                        .static_batched_obj_mask
                                        .get(obj_idx)
                                        .copied()
                                        .unwrap_or(false)
                                    {
                                        continue;
                                    }
                                    let obj = &self.params.objects[obj_idx];
                                    let am = obj.effective_alpha_mode();
                                    if !obj.cast_shadows
                                        || am == 2
                                        || obj.is_fully_transparent()
                                        || (obj.render_layers & active_cull_mask) == 0
                                    {
                                        continue;
                                    }
                                    if let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) {
                                        if am == 1 {
                                            self.scratch_shadow_alpha_custom_draws
                                                .push((meta.mesh_ptr, obj_idx, slot));
                                        } else {
                                            self.scratch_shadow_custom_draws.push((meta.mesh_ptr, obj_idx));
                                        }
                                    }
                                }
                                self.scratch_shadow_custom_draws
                                    .sort_unstable_by_key(|&(mesh_ptr, _)| mesh_ptr);
                                self.scratch_shadow_alpha_custom_draws
                                    .sort_unstable_by_key(|&(mesh_ptr, _, slot)| (slot, mesh_ptr));
                            }
                            let tile_frustum = if job.shadow_mode == 1 {
                                let ti = (job.tile_index as usize).min(MAX_LOCAL_SHADOW_TILES - 1);
                                Some(extract_frustum_planes(&Mat4::from_cols_array_2d(
                                    &local_shadow_u.tile_mat[ti],
                                )))
                            } else {
                                None
                            };
                            self.device.cmd_set_viewport(cmd, 0, &tile_vp);
                            self.device.cmd_set_scissor(cmd, 0, &tile_sc);
                            if self.index_count > 0 {
                                let mut tile_pc = ObjectPushConstants::identity();
                                tile_pc.obj_flags[2] = job.tile_index as f32;
                                tile_pc.obj_flags[3] = job.shadow_mode as f32;
                                self.device.cmd_push_constants(
                                    cmd,
                                    self.pbr_pipeline_layout,
                                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                    0,
                                    push_constants_bytes(&tile_pc),
                                );
                                self.device
                                    .cmd_bind_vertex_buffers(cmd, 0, &[self.pos_buf.buffer], &[0]);
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    self.idx_buf.buffer,
                                    0,
                                    self.scene_index_type,
                                );
                                for batch in &self.draw_batches {
                                    if batch.index_count == 0
                                        || !batch.cast_shadows
                                        || batch.alpha_mode != 0
                                        || batch.transparency >= 0.999
                                        || (batch.render_layers & active_cull_mask) == 0
                                    {
                                        continue;
                                    }
                                    if !caster_visible_in_local_tile(
                                        job,
                                        tile_frustum.as_ref(),
                                        Vec3::from_array(batch.center),
                                        batch.radius,
                                    ) {
                                        continue;
                                    }
                                    self.device.cmd_draw_indexed(
                                        cmd,
                                        batch.index_count,
                                        1,
                                        batch.first_index,
                                        0,
                                        0,
                                    );
                                    stat_local_shadow_draw_calls += 1;
                                }
                            }
                            let mut bound_local_mesh: Option<usize> = None;
                            let mut bound_local_ib: Option<(vk::Buffer, vk::IndexType)> = None;
                            let mut bound_local_skin_vb: Option<vk::Buffer> = None;
                            for &(mesh_ptr, obj_idx) in &self.scratch_shadow_custom_draws {
                                let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) else {
                                    continue;
                                };
                                if meta.mesh_index_count == 0 {
                                    continue;
                                }
                                if !caster_visible_in_local_tile(
                                    job,
                                    tile_frustum.as_ref(),
                                    meta.center,
                                    meta.radius,
                                ) {
                                    continue;
                                }
                                let skin = self.resolve_object_skin(obj_idx, meta.mesh_vb_skin);
                                let no_cull = meta.flip_winding
                                    || self
                                        .params.objects
                                        .get(obj_idx)
                                        .map(|o| {
                                            o.double_sided
                                                || o.cull_mode != MaterialCullMode::Back
                                        })
                                        .unwrap_or(false);
                                let want_pipe = match (skin.is_some(), no_cull) {
                                    (true, true) => self.local_shadow_skinned_cull_none_pipeline,
                                    (true, false) => self.local_shadow_skinned_pipeline,
                                    (false, true) => self.local_shadow_cull_none_pipeline,
                                    (false, false) => self.local_shadow_pipeline,
                                };
                                if bound_local_pipe != want_pipe {
                                    self.device.cmd_bind_pipeline(
                                        cmd,
                                        vk::PipelineBindPoint::GRAPHICS,
                                        want_pipe,
                                    );
                                    bound_local_pipe = want_pipe;
                                }
                                let mut tile_pc = meta.push_const;
                                tile_pc.obj_flags[2] = job.tile_index as f32;
                                tile_pc.obj_flags[3] = job.shadow_mode as f32;
                                if let Some((svb, sp)) = skin {
                                    tile_pc.skin_params = sp;
                                    if bound_local_skin_vb != Some(svb) {
                                        self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                        bound_local_skin_vb = Some(svb);
                                    }
                                }
                                self.device.cmd_push_constants(
                                    cmd,
                                    self.pbr_pipeline_layout,
                                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                    0,
                                    push_constants_bytes(&tile_pc),
                                );
                                if bound_local_mesh != Some(mesh_ptr) {
                                    self.device.cmd_bind_vertex_buffers(
                                        cmd,
                                        0,
                                        &[meta.mesh_vb_pos],
                                        &[0],
                                    );
                                    bound_local_mesh = Some(mesh_ptr);
                                }
                                let ib_key = (meta.mesh_ib, meta.mesh_index_type);
                                if bound_local_ib != Some(ib_key) {
                                    self.device.cmd_bind_index_buffer(
                                        cmd,
                                        meta.mesh_ib,
                                        0,
                                        meta.mesh_index_type,
                                    );
                                    bound_local_ib = Some(ib_key);
                                }
                                self.device.cmd_draw_indexed(
                                    cmd,
                                    meta.mesh_index_count,
                                    1,
                                    0,
                                    0,
                                    0,
                                );
                                stat_local_shadow_draw_calls += 1;
                            }
                            if !self.static_custom_batches.is_empty() {
                                if bound_local_pipe != self.local_shadow_pipeline {
                                    self.device.cmd_bind_pipeline(
                                        cmd,
                                        vk::PipelineBindPoint::GRAPHICS,
                                        self.local_shadow_pipeline,
                                    );
                                    bound_local_pipe = self.local_shadow_pipeline;
                                }
                                let mut tile_pc = ObjectPushConstants::identity();
                                tile_pc.obj_flags[2] = job.tile_index as f32;
                                tile_pc.obj_flags[3] = job.shadow_mode as f32;
                                self.device.cmd_push_constants(
                                    cmd,
                                    self.pbr_pipeline_layout,
                                    vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                    0,
                                    push_constants_bytes(&tile_pc),
                                );
                                for sb in &self.static_custom_batches {
                                    if sb.index_count == 0
                                        || !sb.cast_shadows
                                        || (sb.render_layers & active_cull_mask) == 0
                                        || !caster_visible_in_local_tile(
                                            job,
                                            tile_frustum.as_ref(),
                                            sb.center,
                                            sb.radius,
                                        )
                                    {
                                        continue;
                                    }
                                    self.device.cmd_bind_vertex_buffers(
                                        cmd,
                                        0,
                                        &[sb.pos_buf.buffer],
                                        &[0],
                                    );
                                    self.device.cmd_bind_index_buffer(
                                        cmd,
                                        sb.idx_buf.buffer,
                                        0,
                                        sb.index_type,
                                    );
                                    self.device.cmd_draw_indexed(cmd, sb.index_count, 1, 0, 0, 0);
                                    stat_local_shadow_draw_calls += 1;
                                }
                            }
                            if has_alpha_local_batches
                                || !self.scratch_shadow_alpha_custom_draws.is_empty()
                            {
                                let mut bound_alpha_slot: Option<usize> = None;
                                if has_alpha_local_batches {
                                    let mut tile_pc = ObjectPushConstants::identity();
                                    tile_pc.obj_flags[2] = job.tile_index as f32;
                                    tile_pc.obj_flags[3] = job.shadow_mode as f32;
                                    let mut batch_vb_bound = false;
                                    for (idx, batch) in self.draw_batches.iter().enumerate() {
                                        if batch.index_count == 0
                                            || !batch.cast_shadows
                                            || batch.alpha_mode != 1
                                            || batch.transparency >= 0.999
                                            || (batch.render_layers & active_cull_mask) == 0
                                        {
                                            continue;
                                        }
                                        if !caster_visible_in_local_tile(
                                            job,
                                            tile_frustum.as_ref(),
                                            Vec3::from_array(batch.center),
                                            batch.radius,
                                        ) {
                                            continue;
                                        }
                                        if bound_local_pipe != self.local_shadow_alpha_pipeline {
                                            self.device.cmd_bind_pipeline(
                                                cmd,
                                                vk::PipelineBindPoint::GRAPHICS,
                                                self.local_shadow_alpha_pipeline,
                                            );
                                            bound_local_pipe = self.local_shadow_alpha_pipeline;
                                        }
                                        if !batch_vb_bound {
                                            self.device.cmd_push_constants(
                                                cmd,
                                                self.pbr_pipeline_layout,
                                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                                0,
                                                push_constants_bytes(&tile_pc),
                                            );
                                            self.device.cmd_bind_vertex_buffers(
                                                cmd,
                                                0,
                                                &[self.pos_buf.buffer, self.attr_buf.buffer],
                                                &[0, 0],
                                            );
                                            self.device.cmd_bind_index_buffer(
                                                cmd,
                                                self.idx_buf.buffer,
                                                0,
                                                self.scene_index_type,
                                            );
                                            batch_vb_bound = true;
                                        }
                                        let slot = batch_slots.get(idx).map(|s| s.0).unwrap_or(0);
                                        if bound_alpha_slot != Some(slot) {
                                            self.device.cmd_bind_descriptor_sets(
                                                cmd,
                                                vk::PipelineBindPoint::GRAPHICS,
                                                self.pbr_pipeline_layout,
                                                1,
                                                &[self.material_sets[fi][slot]],
                                                &[],
                                            );
                                            bound_alpha_slot = Some(slot);
                                        }
                                        self.device.cmd_draw_indexed(
                                            cmd,
                                            batch.index_count,
                                            1,
                                            batch.first_index,
                                            0,
                                            0,
                                        );
                                        stat_local_shadow_draw_calls += 1;
                                    }
                                }
                                let mut bound_local_alpha_mesh: Option<usize> = None;
                                let mut bound_local_alpha_ib: Option<(vk::Buffer, vk::IndexType)> = None;
                                let mut bound_local_alpha_skin_vb: Option<vk::Buffer> = None;
                                for &(mesh_ptr, obj_idx, slot) in
                                    &self.scratch_shadow_alpha_custom_draws
                                {
                                    let Some(meta) =
                                        self.cached_custom_meta.get(obj_idx).and_then(|m| *m)
                                    else {
                                        continue;
                                    };
                                    if meta.mesh_index_count == 0 {
                                        continue;
                                    }
                                    if !caster_visible_in_local_tile(
                                        job,
                                        tile_frustum.as_ref(),
                                        meta.center,
                                        meta.radius,
                                    ) {
                                        continue;
                                    }
                                    let skin = self.resolve_object_skin(obj_idx, meta.mesh_vb_skin);
                                    let want_pipe = if skin.is_some() {
                                        self.local_shadow_alpha_skinned_pipeline
                                    } else {
                                        self.local_shadow_alpha_pipeline
                                    };
                                    if bound_local_pipe != want_pipe {
                                        self.device.cmd_bind_pipeline(
                                            cmd,
                                            vk::PipelineBindPoint::GRAPHICS,
                                            want_pipe,
                                        );
                                        bound_local_pipe = want_pipe;
                                    }
                                    if bound_alpha_slot != Some(slot) {
                                        self.device.cmd_bind_descriptor_sets(
                                            cmd,
                                            vk::PipelineBindPoint::GRAPHICS,
                                            self.pbr_pipeline_layout,
                                            1,
                                            &[self.material_sets[fi][slot]],
                                            &[],
                                        );
                                        bound_alpha_slot = Some(slot);
                                    }
                                    let mut tile_pc = meta.push_const;
                                    tile_pc.obj_flags[2] = job.tile_index as f32;
                                    tile_pc.obj_flags[3] = job.shadow_mode as f32;
                                    if let Some((svb, sp)) = skin {
                                        tile_pc.skin_params = sp;
                                        if bound_local_alpha_skin_vb != Some(svb) {
                                            self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                            bound_local_alpha_skin_vb = Some(svb);
                                        }
                                    }
                                    self.device.cmd_push_constants(
                                        cmd,
                                        self.pbr_pipeline_layout,
                                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                        0,
                                        push_constants_bytes(&tile_pc),
                                    );
                                    if bound_local_alpha_mesh != Some(mesh_ptr) {
                                        self.device.cmd_bind_vertex_buffers(
                                            cmd,
                                            0,
                                            &[meta.mesh_vb_pos, meta.mesh_vb_attr],
                                            &[0, 0],
                                        );
                                        bound_local_alpha_mesh = Some(mesh_ptr);
                                    }
                                    let ib_key = (meta.mesh_ib, meta.mesh_index_type);
                                    if bound_local_alpha_ib != Some(ib_key) {
                                        self.device.cmd_bind_index_buffer(
                                            cmd,
                                            meta.mesh_ib,
                                            0,
                                            meta.mesh_index_type,
                                        );
                                        bound_local_alpha_ib = Some(ib_key);
                                    }
                                    self.device.cmd_draw_indexed(
                                        cmd,
                                        meta.mesh_index_count,
                                        1,
                                        0,
                                        0,
                                        0,
                                    );
                                    stat_local_shadow_draw_calls += 1;
                                }
                            }
                        }
                    }
                    self.device.cmd_end_render_pass(cmd);
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 3);
                    }
                    self.local_shadow_dirty = false;
                    self.local_shadow_atlas_initialized = true;
                    self.cached_local_tile_keys = new_tile_keys;
                    self.last_local_shadow_key = Some(local_shadow_key);
                }

                let hdr_sc = vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: self.hdr_extent,
                };
                let hdr_vp = vk::Viewport {
                    x: 0.0,
                    y: 0.0,
                    width: self.hdr_extent.width as f32,
                    height: self.hdr_extent.height as f32,
                    min_depth: 0.0,
                    max_depth: 1.0,
                };
                let clear_rgb = self
                    .params
                    .active_camera_override
                    .and_then(|c| c.clear_color);
                let scene_clears = [
                    vk::ClearValue {
                        color: vk::ClearColorValue {
                            float32: match clear_rgb {
                                Some(rgb) => [rgb[0], rgb[1], rgb[2], 1.0],
                                None => [0.0, 0.0, 0.0, 1.0],
                            },
                        },
                    },
                    vk::ClearValue {
                        depth_stencil: vk::ClearDepthStencilValue {
                            depth: 0.0,
                            stencil: 0,
                        },
                    },
                ];
                let (active_scene_rp, active_scene_fb) = if need_depth_read {
                    (self.scene_rp_depth_store, self.scene_fb_store)
                } else {
                    (self.scene_rp_depth_discard, self.scene_fb_discard)
                };
                let scene_begin = vk::RenderPassBeginInfo::default()
                    .render_pass(active_scene_rp)
                    .framebuffer(active_scene_fb)
                    .render_area(hdr_sc)
                    .clear_values(&scene_clears);
                if let Some(pool) = ts_pool {
                    self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base + 4);
                    self.timestamp_pass_written[fi][2] = true;
                }
                self.device.cmd_begin_render_pass(
                    cmd,
                    &scene_begin,
                    vk::SubpassContents::INLINE,
                );

                let viewport = [hdr_vp];
                let scissor = [hdr_sc];
                self.device.cmd_set_viewport(cmd, 0, &viewport);
                self.device.cmd_set_scissor(cmd, 0, &scissor);

                let use_hw_wireframe =
                    self.params.shading_mode == 1 && self.pbr_wireframe_pipeline.is_some();
                let scene_fast_pbr = scene_supports_fast_pbr(&self.params);
                let use_fast_pbr = can_use_fast_pbr_scene(&self.params);
                let cam_pos = self.params.camera_position();
                self.scratch_blend_indices.clear();
                if self.index_count > 0 || !custom_draw_indices.is_empty() {
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.pbr_pipeline_layout,
                        0,
                        &[self.pbr_sets[fi]],
                        &[],
                    );
                }
                if self.index_count > 0 {
                    let id_pc = ObjectPushConstants::identity();
                    self.device.cmd_push_constants(
                        cmd,
                        self.pbr_pipeline_layout,
                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                        0,
                        push_constants_bytes(&id_pc),
                    );
                    self.device.cmd_bind_vertex_buffers(
                        cmd,
                        0,
                        &[self.pos_buf.buffer, self.attr_buf.buffer],
                        &[0, 0],
                    );
                    self.device.cmd_bind_index_buffer(
                        cmd,
                        self.idx_buf.buffer,
                        0,
                        self.scene_index_type,
                    );
                    if batch_slots.is_empty() {
                        let pipe = self.select_pbr_pipeline(
                            MaterialCullMode::Back,
                            0,
                            use_hw_wireframe,
                            false,
                            use_fast_pbr,
                        );
                        self.device
                            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, pipe);
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.pbr_pipeline_layout,
                            1,
                            &[self.material_sets[fi][0]],
                            &[],
                        );
                        self.device
                            .cmd_draw_indexed(cmd, self.index_count, 1, 0, 0, 0);
                    } else {
                        self.scratch_opaque_order.clear();
                        for (idx, batch) in self.draw_batches.iter().enumerate() {
                            if batch.index_count == 0 {
                                continue;
                            }
                            let center = Vec3::from_array(batch.center);
                            if should_cull_geometry(
                                &frustum_planes,
                                cam_pos,
                                active_cull_mask,
                                center,
                                batch.radius,
                                batch.transparency,
                                batch.visibility_range_begin,
                                if self.params.max_draw_distance > 1.0 {
                                    if batch.visibility_range_end > 0.0 {
                                        batch.visibility_range_end.min(self.params.max_draw_distance)
                                    } else {
                                        self.params.max_draw_distance
                                    }
                                } else {
                                    batch.visibility_range_end
                                },
                                batch.lod_bias,
                                batch.extra_cull_margin,
                                batch.render_layers,
                            ) {
                                continue;
                            }
                            let (base_slot, ov_slot) = batch_slots[idx];
                            let (_, eff_alpha_mode) = effective_alpha_and_opacity(
                                1.0,
                                batch.alpha_mode,
                                batch.transparency,
                            );
                            let d2 = (center - cam_pos).length_squared();
                            if eff_alpha_mode == 2 && !use_hw_wireframe {
                                self.scratch_blend_indices.push(BlendDrawItem {
                                    is_custom: false,
                                    idx,
                                    slot: base_slot,
                                    cull_mode: batch.cull_mode,
                                    dist_sq: d2,
                                    is_overlay: false,
                                });
                            } else {
                                self.scratch_opaque_order.push(idx);
                            }
                            if let Some(overlay_slot) = ov_slot.filter(|_| !use_hw_wireframe) {
                                let ov_cull = self
                                    .params
                                    .object_overlay_materials
                                    .get(&batch.object_id)
                                    .map(|m| m.cull_mode)
                                    .unwrap_or(batch.cull_mode);
                                self.scratch_blend_indices.push(BlendDrawItem {
                                    is_custom: false,
                                    idx,
                                    slot: overlay_slot,
                                    cull_mode: ov_cull,
                                    dist_sq: d2,
                                    is_overlay: true,
                                });
                            }
                        }
                        self.scratch_opaque_order.sort_unstable_by_key(|&idx| {
                            let b = self.draw_batches[idx];
                            let d_bucket = ((Vec3::from(b.center) - cam_pos).length() * 0.5) as u32;
                            (
                                b.alpha_mode,
                                d_bucket,
                                b.cull_mode.sort_key(),
                                batch_slots[idx].0,
                                idx,
                            )
                        });
                        let mut bound_pipe: Option<vk::Pipeline> = None;
                        let mut bound_slot: Option<usize> = None;
                        for &idx in &self.scratch_opaque_order {
                            let batch = self.draw_batches[idx];
                            let slot = batch_slots[idx].0;
                            let batch_fast_pbr = scene_fast_pbr
                                && self.params.object_materials.get(&batch.object_id).map_or(true, material_supports_fast_pbr);
                            let pipe = self.select_pbr_pipeline(
                                batch.cull_mode,
                                if batch.alpha_mode == 1 { 1 } else { 0 },
                                use_hw_wireframe,
                                false,
                                batch_fast_pbr,
                            );
                            if bound_pipe != Some(pipe) {
                                self.device.cmd_bind_pipeline(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    pipe,
                                );
                                bound_pipe = Some(pipe);
                            }
                            if bound_slot != Some(slot) {
                                self.device.cmd_bind_descriptor_sets(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    self.pbr_pipeline_layout,
                                    1,
                                    &[self.material_sets[fi][slot]],
                                    &[],
                                );
                                bound_slot = Some(slot);
                            }
                            self.device.cmd_draw_indexed(
                                cmd,
                                batch.index_count,
                                1,
                                batch.first_index,
                                0,
                                0,
                            );
                            stat_draw_calls += 1;
                            stat_visible_objects += 1;
                            stat_triangle_count += (batch.index_count as u64) / 3;
                        }
                    }
                }

                if !custom_draw_indices.is_empty() {
                    self.scratch_visible_custom_draws.clear();
                    self.scratch_occluder_grid.clear();
                    let use_bvh_main = !self.custom_bvh.is_empty()
                        && self.custom_bvh.item_count() == custom_draw_indices.len();
                    if use_bvh_main {
                        let vp_occ = Mat4::from_cols_array_2d(&scene_u.view_proj);
                        let mut occ_count = 0usize;
                        for obj in &self.baked_objects {
                            if occ_count >= 16 {
                                break;
                            }
                            if obj.shape != PrimitiveShape::Cube
                                || obj.world_matrix.is_some()
                                || obj.effective_alpha_mode() != 0
                                || obj.effective_cull_mode() == MaterialCullMode::Front
                                || obj.transparency > 0.001
                                || obj.visibility_range_begin > 0.0
                                || obj.visibility_range_end > 0.0
                                || (obj.render_layers & active_cull_mask) == 0
                            {
                                continue;
                            }
                            let sx = obj.scale[0].abs();
                            let sy = obj.scale[1].abs();
                            let sz = obj.scale[2].abs();
                            if sx < 0.75 || sy < 0.75 || sz < 0.75 {
                                continue;
                            }
                            let axis_aligned = |deg: f32| {
                                let r = deg.rem_euclid(90.0);
                                r < 2.0 || r > 88.0
                            };
                            if !axis_aligned(obj.rotation_deg[0])
                                || !axis_aligned(obj.rotation_deg[1])
                                || !axis_aligned(obj.rotation_deg[2])
                            {
                                continue;
                            }
                            let (model, _, _) = object_transform_matrices(obj);
                            let (c, r, bmin, bmax) =
                                transform_bounds_aabb(&model, [-0.5; 3], [0.5; 3]);
                            if !sphere_in_frustum(&frustum_planes, c, r) {
                                continue;
                            }
                            self.scratch_occluder_grid.rasterize_inner_aabb(&vp_occ, bmin, bmax);
                            occ_count += 1;
                        }
                        self.custom_bvh.query_frustum_with_occlusion(
                            &frustum_planes,
                            &vp_occ,
                            &self.scratch_occluder_grid,
                            &mut self.scratch_bvh_visible,
                        );
                    }
                    let main_iter_len = if use_bvh_main {
                        self.scratch_bvh_visible.len()
                    } else {
                        custom_draw_indices.len()
                    };
                    for ci_i in 0..main_iter_len {
                        let idx_in_list = if use_bvh_main {
                            self.scratch_bvh_visible[ci_i] as usize
                        } else {
                            ci_i
                        };
                        let (obj_idx, slot, ov_slot) = custom_draw_indices[idx_in_list];
                        if self.static_batched_obj_mask.get(obj_idx).copied().unwrap_or(false) {
                            continue;
                        }
                        let obj = &self.params.objects[obj_idx];
                        let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) else {
                            continue;
                        };
                        let center = meta.center;
                        let radius = meta.radius;
                        let flip_winding = meta.flip_winding;
                        if should_cull_geometry(
                            &frustum_planes,
                            cam_pos,
                            active_cull_mask,
                            center,
                            radius,
                            obj.transparency,
                            obj.visibility_range_begin,
                            if self.params.max_draw_distance > 1.0 {
                                if obj.visibility_range_end > 0.0 {
                                    obj.visibility_range_end.min(self.params.max_draw_distance)
                                } else {
                                    self.params.max_draw_distance
                                }
                            } else {
                                obj.visibility_range_end
                            },
                            obj.lod_bias,
                            obj.extra_cull_margin,
                            obj.render_layers,
                        ) {
                            continue;
                        }
                        let base_cull = obj.effective_cull_mode();
                        let skin_has_neg_det = obj
                            .skeleton_id
                            .map(|sid| self.frame_skin_has_neg_det.contains(&sid))
                            .unwrap_or(false);
                        let eff_cull = if skin_has_neg_det {
                            MaterialCullMode::Disabled
                        } else if flip_winding {
                            base_cull.flipped_for_negative_scale()
                        } else {
                            base_cull
                        };
                        let eff_alpha_mode = obj.effective_alpha_mode();
                        let d2 = (center - cam_pos).length_squared();
                        if let Some(overlay_slot) = ov_slot.filter(|_| !use_hw_wireframe) {
                            let ov_base_cull = self
                                .params
                                .object_overlay_materials
                                .get(&obj.id)
                                .map(|m| m.cull_mode)
                                .unwrap_or(base_cull);
                            let ov_eff_cull = if skin_has_neg_det {
                                MaterialCullMode::Disabled
                            } else if flip_winding {
                                ov_base_cull.flipped_for_negative_scale()
                            } else {
                                ov_base_cull
                            };
                            self.scratch_blend_indices.push(BlendDrawItem {
                                is_custom: true,
                                idx: obj_idx,
                                slot: overlay_slot,
                                cull_mode: ov_eff_cull,
                                dist_sq: d2,
                                is_overlay: true,
                            });
                        }
                        if eff_alpha_mode == 2 && !use_hw_wireframe {
                            if obj.opacity > 0.01 {
                                self.scratch_blend_indices.push(BlendDrawItem {
                                    is_custom: true,
                                    idx: obj_idx,
                                    slot,
                                    cull_mode: eff_cull,
                                    dist_sq: d2,
                                    is_overlay: false,
                                });
                            }
                            continue;
                        }
                        let dist_bucket = (d2.sqrt() * 0.5) as u32;
                        self.scratch_visible_custom_draws.push((
                            eff_alpha_mode,
                            dist_bucket,
                            eff_cull.sort_key(),
                            slot,
                            meta.mesh_ptr,
                            obj_idx,
                        ));
                    }
                    self.scratch_visible_custom_draws.sort_unstable_by_key(
                        |&(alpha_mode, dist_bucket, cull_key, slot, mesh_ptr, obj_idx)| {
                            (alpha_mode, dist_bucket, cull_key, slot, mesh_ptr, obj_idx)
                        },
                    );
                    let opaque_custom_count = self
                        .scratch_visible_custom_draws
                        .iter()
                        .filter(|&&(am, _, _, _, _, _)| am == 0)
                        .count();
                    if opaque_custom_count >= 8
                        && !use_hw_wireframe
                    {
                        let mut bound_dp: Option<vk::Pipeline> = None;
                        let mut bound_dp_mesh: Option<usize> = None;
                        let mut bound_dp_ib: Option<(vk::Buffer, vk::IndexType)> = None;
                        let mut bound_dp_skin_vb: Option<vk::Buffer> = None;
                        for &(am, _, cull_key, _, mesh_ptr, obj_idx) in
                            &self.scratch_visible_custom_draws
                        {
                            if am != 0 {
                                continue;
                            }
                            let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m)
                            else {
                                continue;
                            };
                            if meta.mesh_index_count == 0 {
                                continue;
                            }
                            let skin = self.resolve_object_skin(obj_idx, meta.mesh_vb_skin);
                            let dp_pipe = if skin.is_some() {
                                match cull_key {
                                    1 => self.depth_prepass_front_cull_skinned_pipeline,
                                    2 => self.depth_prepass_double_sided_skinned_pipeline,
                                    _ => self.depth_prepass_skinned_pipeline,
                                }
                            } else {
                                match cull_key {
                                    1 => self.depth_prepass_front_cull_pipeline,
                                    2 => self.depth_prepass_double_sided_pipeline,
                                    _ => self.depth_prepass_pipeline,
                                }
                            };
                            if bound_dp != Some(dp_pipe) {
                                self.device.cmd_bind_pipeline(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    dp_pipe,
                                );
                                bound_dp = Some(dp_pipe);
                            }
                            if bound_dp_mesh != Some(mesh_ptr) {
                                self.device.cmd_bind_vertex_buffers(
                                    cmd,
                                    0,
                                    &[meta.mesh_vb_pos],
                                    &[0],
                                );
                                bound_dp_mesh = Some(mesh_ptr);
                            }
                            let ib_key = (meta.mesh_ib, meta.mesh_index_type);
                            if bound_dp_ib != Some(ib_key) {
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    meta.mesh_ib,
                                    0,
                                    meta.mesh_index_type,
                                );
                                bound_dp_ib = Some(ib_key);
                            }
                            let mut pc = meta.push_const;
                            if let Some((svb, sp)) = skin {
                                pc.skin_params = sp;
                                if bound_dp_skin_vb != Some(svb) {
                                    self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                    bound_dp_skin_vb = Some(svb);
                                }
                            }
                            self.device.cmd_push_constants(
                                cmd,
                                self.pbr_pipeline_layout,
                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                0,
                                push_constants_bytes(&pc),
                            );
                            self.device.cmd_draw_indexed(
                                cmd,
                                meta.mesh_index_count,
                                1,
                                0,
                                0,
                                0,
                            );
                        }
                    }
                    let mut bound_pipe: Option<vk::Pipeline> = None;
                    let mut bound_slot: Option<usize> = None;
                    let mut mesh_bind_cache: MeshBufferBindCache<usize> = MeshBufferBindCache::default();
                    let mut bound_skin_vb: Option<vk::Buffer> = None;
                    for &(am, _, cull_key, slot, mesh_ptr, obj_idx) in
                        &self.scratch_visible_custom_draws
                    {
                        let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m) else {
                            continue;
                        };
                        if meta.mesh_index_count == 0 {
                            continue;
                        }
                        let skin = self.resolve_object_skin(obj_idx, meta.mesh_vb_skin);
                        let eff_cull = match cull_key {
                            1 => MaterialCullMode::Front,
                            2 => MaterialCullMode::Disabled,
                            _ => MaterialCullMode::Back,
                        };
                        let obj_ref = &self.params.objects[obj_idx];
                        let obj_fast_pbr = scene_fast_pbr
                            && obj_ref.water_wave_height <= 0.0001
                            && self.params.object_materials.get(&obj_ref.id).map_or(true, material_supports_fast_pbr);
                        let pipe = self.select_pbr_pipeline(
                            eff_cull,
                            if am == 1 { 1 } else { 0 },
                            use_hw_wireframe,
                            skin.is_some(),
                            obj_fast_pbr,
                        );
                        if bound_pipe != Some(pipe) {
                            self.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                pipe,
                            );
                            bound_pipe = Some(pipe);
                        }
                        if bound_slot != Some(slot) {
                            self.device.cmd_bind_descriptor_sets(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                self.pbr_pipeline_layout,
                                1,
                                &[self.material_sets[fi][slot]],
                                &[],
                            );
                            bound_slot = Some(slot);
                        }
                        if mesh_bind_cache.needs_vb_bind(mesh_ptr) {
                            self.device.cmd_bind_vertex_buffers(
                                cmd,
                                0,
                                &[meta.mesh_vb_pos, meta.mesh_vb_attr],
                                &[0, 0],
                            );
                        }
                        if mesh_bind_cache.needs_ib_bind(meta.mesh_ib, meta.mesh_index_type) {
                            self.device.cmd_bind_index_buffer(
                                cmd,
                                meta.mesh_ib,
                                0,
                                meta.mesh_index_type,
                            );
                        }
                        let mut pc = meta.push_const;
                        if let Some((svb, sp)) = skin {
                            pc.skin_params = sp;
                            if bound_skin_vb != Some(svb) {
                                self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                bound_skin_vb = Some(svb);
                            }
                        }
                        self.device.cmd_push_constants(
                            cmd,
                            self.pbr_pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            0,
                            push_constants_bytes(&pc),
                        );
                        self.device.cmd_draw_indexed(
                            cmd,
                            meta.mesh_index_count,
                            1,
                            0,
                            0,
                            0,
                        );
                        stat_draw_calls += 1;
                        stat_visible_objects += 1;
                        stat_triangle_count += (meta.mesh_index_count as u64) / 3;
                    }
                    if !self.static_custom_batches.is_empty() {
                        let id_pc = ObjectPushConstants::identity();
                        let vp_main = Mat4::from_cols_array_2d(&scene_u.view_proj);
                        let mut bound_sb_pipe: Option<vk::Pipeline> = None;
                        let mut bound_sb_slot: Option<usize> = None;
                        self.device.cmd_push_constants(
                            cmd,
                            self.pbr_pipeline_layout,
                            vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                            0,
                            push_constants_bytes(&id_pc),
                        );
                        for sb in &self.static_custom_batches {
                            if sb.index_count == 0
                                || (sb.render_layers & active_cull_mask) == 0
                                || !sphere_in_frustum(&frustum_planes, sb.center, sb.radius)
                                || self.scratch_occluder_grid.is_aabb_occluded(
                                    &vp_main,
                                    sb.aabb_min,
                                    sb.aabb_max,
                                )
                            {
                                continue;
                            }
                            let pipe = self.select_pbr_pipeline(sb.cull_mode, 0, use_hw_wireframe, false, use_fast_pbr);
                            if bound_sb_pipe != Some(pipe) {
                                self.device.cmd_bind_pipeline(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    pipe,
                                );
                                bound_sb_pipe = Some(pipe);
                            }
                            if bound_sb_slot != Some(sb.slot) {
                                self.device.cmd_bind_descriptor_sets(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    self.pbr_pipeline_layout,
                                    1,
                                    &[self.material_sets[fi][sb.slot]],
                                    &[],
                                );
                                bound_sb_slot = Some(sb.slot);
                            }
                            self.device.cmd_bind_vertex_buffers(
                                cmd,
                                0,
                                &[sb.pos_buf.buffer, sb.attr_buf.buffer],
                                &[0, 0],
                            );
                            self.device.cmd_bind_index_buffer(
                                cmd,
                                sb.idx_buf.buffer,
                                0,
                                sb.index_type,
                            );
                            self.device.cmd_draw_indexed(cmd, sb.index_count, 1, 0, 0, 0);
                            stat_draw_calls += 1;
                            stat_visible_objects += sb.object_count;
                            stat_triangle_count += (sb.index_count as u64) / 3;
                        }
                    }
                }

                if clear_rgb.is_none() {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.sky_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.sky_pipeline_layout,
                        0,
                        &[self.sky_sets[fi]],
                        &[],
                    );
                    self.device.cmd_draw(cmd, 3, 1, 0, 0);
                }

                if !self.scratch_blend_indices.is_empty() {
                    self.scratch_blend_indices.sort_unstable_by(|a, b| {
                        b.dist_sq
                            .partial_cmp(&a.dist_sq)
                            .unwrap_or(std::cmp::Ordering::Equal)
                            .then_with(|| a.is_overlay.cmp(&b.is_overlay))
                    });
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.pbr_pipeline_layout,
                        0,
                        &[self.pbr_sets[fi]],
                        &[],
                    );
                    let mut bound_pipe: Option<vk::Pipeline> = None;
                    let mut bound_slot: Option<usize> = None;
                    let mut blend_bind_cache: MeshBufferBindCache<vk::Buffer> = MeshBufferBindCache::default();
                    let mut bound_vb_skin: Option<vk::Buffer> = None;
                    for &item in &self.scratch_blend_indices {
                        let custom_skin = if item.is_custom {
                            self.cached_custom_meta
                                .get(item.idx)
                                .and_then(|m| *m)
                                .and_then(|meta| self.resolve_object_skin(item.idx, meta.mesh_vb_skin))
                        } else {
                            None
                        };
                        let pipe = self.select_pbr_pipeline(
                            item.cull_mode,
                            2,
                            false,
                            custom_skin.is_some(),
                            false,
                        );
                        if bound_pipe != Some(pipe) {
                            self.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                pipe,
                            );
                            bound_pipe = Some(pipe);
                        }
                        if bound_slot != Some(item.slot) {
                            self.device.cmd_bind_descriptor_sets(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                self.pbr_pipeline_layout,
                                1,
                                &[self.material_sets[fi][item.slot]],
                                &[],
                            );
                            bound_slot = Some(item.slot);
                        }
                        if item.is_custom {
                            let obj = &self.params.objects[item.idx];
                            if let Some(meta) = self.cached_custom_meta.get(item.idx).and_then(|m| *m) {
                                if meta.mesh_index_count > 0 {
                                    let mut obj_pc = if item.is_overlay {
                                        self.params
                                            .object_overlay_materials
                                            .get(&obj.id)
                                            .map(|ov| {
                                                ObjectPushConstants::for_custom_object_with_overlay(
                                                    obj, ov,
                                                )
                                            })
                                            .unwrap_or(meta.push_const)
                                    } else {
                                        meta.push_const
                                    };
                                    if let Some((svb, sp)) = custom_skin {
                                        obj_pc.skin_params = sp;
                                        if bound_vb_skin != Some(svb) {
                                            self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                            bound_vb_skin = Some(svb);
                                        }
                                    }
                                    self.device.cmd_push_constants(
                                        cmd,
                                        self.pbr_pipeline_layout,
                                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                        0,
                                        push_constants_bytes(&obj_pc),
                                    );
                                    if blend_bind_cache.needs_vb_bind(meta.mesh_vb_pos) {
                                        self.device.cmd_bind_vertex_buffers(
                                            cmd,
                                            0,
                                            &[meta.mesh_vb_pos, meta.mesh_vb_attr],
                                            &[0, 0],
                                        );
                                    }
                                    if blend_bind_cache.needs_ib_bind(meta.mesh_ib, meta.mesh_index_type) {
                                        self.device.cmd_bind_index_buffer(
                                            cmd,
                                            meta.mesh_ib,
                                            0,
                                            meta.mesh_index_type,
                                        );
                                    }
                                    self.device.cmd_draw_indexed(
                                        cmd,
                                        meta.mesh_index_count,
                                        1,
                                        0,
                                        0,
                                        0,
                                    );
                                    stat_draw_calls += 1;
                                    stat_visible_objects += 1;
                                    stat_triangle_count += (meta.mesh_index_count as u64) / 3;
                                }
                            }
                        } else {
                            let batch = self.draw_batches[item.idx];
                            let pc = if item.is_overlay {
                                self.params
                                    .object_overlay_materials
                                    .get(&batch.object_id)
                                    .map(ObjectPushConstants::for_primitive_overlay)
                                    .unwrap_or_else(ObjectPushConstants::identity)
                            } else {
                                ObjectPushConstants::identity()
                            };
                            self.device.cmd_push_constants(
                                cmd,
                                self.pbr_pipeline_layout,
                                vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                                0,
                                push_constants_bytes(&pc),
                            );
                            if blend_bind_cache.needs_vb_bind(self.pos_buf.buffer) {
                                self.device.cmd_bind_vertex_buffers(
                                    cmd,
                                    0,
                                    &[self.pos_buf.buffer, self.attr_buf.buffer],
                                    &[0, 0],
                                );
                            }
                            if blend_bind_cache.needs_ib_bind(self.idx_buf.buffer, self.scene_index_type) {
                                self.device.cmd_bind_index_buffer(
                                    cmd,
                                    self.idx_buf.buffer,
                                    0,
                                    self.scene_index_type,
                                );
                            }
                            self.device.cmd_draw_indexed(
                                cmd,
                                batch.index_count,
                                1,
                                batch.first_index,
                                0,
                                0,
                            );
                            stat_draw_calls += 1;
                            stat_visible_objects += 1;
                            stat_triangle_count += (batch.index_count as u64) / 3;
                        }
                    }
                }

                if self.params.show_grid {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.grid_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.pbr_pipeline_layout,
                        0,
                        &[self.pbr_sets[fi]],
                        &[],
                    );
                    self.device.cmd_draw(cmd, 6, 1, 0, 0);
                }

                if particle_index_count > 0 {
                    let p_pipe = if self.params.particle_additive {
                        self.particle_additive_pipeline
                    } else {
                        self.particle_alpha_pipeline
                    };
                    self.device
                        .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, p_pipe);
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.particle_pipeline_layout,
                        0,
                        &[self.particle_sets[fi]],
                        &[],
                    );
                    self.device.cmd_bind_vertex_buffers(
                        cmd,
                        0,
                        &[self.particle_vbs[fi].buffer],
                        &[0],
                    );
                    self.device.cmd_bind_index_buffer(
                        cmd,
                        self.particle_ibs[fi].buffer,
                        0,
                        vk::IndexType::UINT32,
                    );
                    self.device
                        .cmd_draw_indexed(cmd, particle_index_count, 1, 0, 0, 0);
                }

                if debug_line_vertex_count > 0 {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.debug_line_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.gizmo_pipeline_layout,
                        0,
                        &[self.gizmo_sets[fi]],
                        &[],
                    );
                    let debug_pc = GizmoPushConstants {
                        pre_transform: [1.0, 0.0, 0.0, 1.0],
                    };
                    let debug_pc_bytes = std::slice::from_raw_parts(
                        &debug_pc as *const GizmoPushConstants as *const u8,
                        std::mem::size_of::<GizmoPushConstants>(),
                    );
                    self.device.cmd_push_constants(
                        cmd,
                        self.gizmo_pipeline_layout,
                        vk::ShaderStageFlags::VERTEX,
                        0,
                        debug_pc_bytes,
                    );
                    self.device.cmd_bind_vertex_buffers(
                        cmd,
                        0,
                        &[self.debug_line_vbs[fi].buffer],
                        &[0],
                    );
                    self.device
                        .cmd_draw(cmd, debug_line_vertex_count, 1, 0, 0);
                }

                if self.params.highlight_selected
                    && (self.outline_index_count > 0
                        || !self.scratch_selected_custom_outlines.is_empty())
                {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.outline_visible_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.outline_pipeline_layout,
                        0,
                        &[self.outline_sets[fi]],
                        &[],
                    );
                    let mut bound_outline_pipe = self.outline_visible_pipeline;
                    if self.params.highlight_selected && self.outline_index_count > 0 {
                        let id_pc = OutlinePushConstants {
                            model: Mat4::IDENTITY.to_cols_array_2d(),
                            skin_params: [0; 4],
                        };
                        self.device.cmd_push_constants(
                            cmd,
                            self.outline_pipeline_layout,
                            vk::ShaderStageFlags::VERTEX,
                            0,
                            push_constants_bytes(&id_pc),
                        );
                        self.device
                            .cmd_bind_vertex_buffers(cmd, 0, &[self.outline_vb.buffer], &[0]);
                        self.device.cmd_bind_index_buffer(
                            cmd,
                            self.outline_ib.buffer,
                            0,
                            vk::IndexType::UINT32,
                        );
                        self.device
                            .cmd_draw_indexed(cmd, self.outline_index_count, 1, 0, 0, 0);
                    }
                    for &(obj_idx, model_cols) in &self.scratch_selected_custom_outlines {
                        let Some(mp) = self.params.objects.get(obj_idx).and_then(|o| o.mesh_path.as_deref()) else {
                            continue;
                        };
                        if let Some(cached) = self.gpu_custom_meshes.get(mp) {
                            if let (Some(ovb), Some(oib)) =
                                (&cached.outline_vb, &cached.outline_ib)
                            {
                                if cached.outline_index_count > 0 {
                                    let skin = self.resolve_object_skin(
                                        obj_idx,
                                        cached.skin_vb.as_ref().map(|b| b.buffer),
                                    );
                                    let want_pipe = if skin.is_some() {
                                        self.outline_visible_skinned_pipeline
                                    } else {
                                        self.outline_visible_pipeline
                                    };
                                    if bound_outline_pipe != want_pipe {
                                        self.device.cmd_bind_pipeline(
                                            cmd,
                                            vk::PipelineBindPoint::GRAPHICS,
                                            want_pipe,
                                        );
                                        bound_outline_pipe = want_pipe;
                                    }
                                    let obj_pc = OutlinePushConstants {
                                        model: model_cols,
                                        skin_params: skin.map(|(_, sp)| sp).unwrap_or([0; 4]),
                                    };
                                    self.device.cmd_push_constants(
                                        cmd,
                                        self.outline_pipeline_layout,
                                        vk::ShaderStageFlags::VERTEX,
                                        0,
                                        push_constants_bytes(&obj_pc),
                                    );
                                    self.device.cmd_bind_vertex_buffers(
                                        cmd,
                                        0,
                                        &[ovb.buffer],
                                        &[0],
                                    );
                                    if let Some((svb, _)) = skin {
                                        self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                    }
                                    self.device.cmd_bind_index_buffer(
                                        cmd,
                                        oib.buffer,
                                        0,
                                        cached.outline_index_type,
                                    );
                                self.device.cmd_draw_indexed(
                                    cmd,
                                    cached.outline_index_count,
                                    1,
                                    0,
                                    0,
                                    0,
                                );
                                stat_draw_calls += 1;
                                stat_visible_objects += 1;
                                    stat_triangle_count += (cached.outline_index_count as u64) / 3;
                                }
                            }
                        }
                    }
                }

                if self.params.highlight_selected
                    && (!self.scratch_selected_alpha_batch_outlines.is_empty()
                        || !self.scratch_selected_alpha_custom_outlines.is_empty())
                {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.outline_alpha_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.outline_alpha_pipeline_layout,
                        0,
                        &[self.outline_sets[fi]],
                        &[],
                    );
                    let mut bound_outline_slot: Option<usize> = None;
                    if !self.scratch_selected_alpha_batch_outlines.is_empty() {
                        let id_pc = OutlinePushConstants {
                            model: Mat4::IDENTITY.to_cols_array_2d(),
                            skin_params: [0; 4],
                        };
                        self.device.cmd_push_constants(
                            cmd,
                            self.outline_alpha_pipeline_layout,
                            vk::ShaderStageFlags::VERTEX,
                            0,
                            push_constants_bytes(&id_pc),
                        );
                        self.device.cmd_bind_vertex_buffers(
                            cmd,
                            0,
                            &[self.pos_buf.buffer, self.attr_buf.buffer],
                            &[0, 0],
                        );
                        self.device.cmd_bind_index_buffer(
                            cmd,
                            self.idx_buf.buffer,
                            0,
                            self.scene_index_type,
                        );
                        for &(batch_idx, slot) in &self.scratch_selected_alpha_batch_outlines {
                            let batch = &self.draw_batches[batch_idx];
                            if bound_outline_slot != Some(slot) {
                                self.device.cmd_bind_descriptor_sets(
                                    cmd,
                                    vk::PipelineBindPoint::GRAPHICS,
                                    self.outline_alpha_pipeline_layout,
                                    1,
                                    &[self.material_sets[fi][slot]],
                                    &[],
                                );
                                bound_outline_slot = Some(slot);
                            }
                            self.device.cmd_draw_indexed(
                                cmd,
                                batch.index_count,
                                1,
                                batch.first_index,
                                0,
                                0,
                            );
                            stat_draw_calls += 1;
                            stat_visible_objects += 1;
                            stat_triangle_count += (batch.index_count as u64) / 3;
                        }
                    }
                    let mut bound_outline_alpha_pipe = self.outline_alpha_pipeline;
                    let mut bound_outline_mesh: Option<usize> = None;
                    let mut bound_outline_ib: Option<(vk::Buffer, vk::IndexType)> = None;
                    let mut bound_outline_skin_vb: Option<vk::Buffer> = None;
                    for &(obj_idx, slot) in &self.scratch_selected_alpha_custom_outlines {
                        let Some(meta) = self.cached_custom_meta.get(obj_idx).and_then(|m| *m)
                        else {
                            continue;
                        };
                        if meta.mesh_index_count == 0 {
                            continue;
                        }
                        let skin = self.resolve_object_skin(obj_idx, meta.mesh_vb_skin);
                        let want_pipe = if skin.is_some() {
                            self.outline_alpha_skinned_pipeline
                        } else {
                            self.outline_alpha_pipeline
                        };
                        if bound_outline_alpha_pipe != want_pipe {
                            self.device.cmd_bind_pipeline(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                want_pipe,
                            );
                            bound_outline_alpha_pipe = want_pipe;
                        }
                        if bound_outline_slot != Some(slot) {
                            self.device.cmd_bind_descriptor_sets(
                                cmd,
                                vk::PipelineBindPoint::GRAPHICS,
                                self.outline_alpha_pipeline_layout,
                                1,
                                &[self.material_sets[fi][slot]],
                                &[],
                            );
                            bound_outline_slot = Some(slot);
                        }
                        let obj_pc = OutlinePushConstants {
                            model: meta.push_const.model,
                            skin_params: skin.map(|(_, sp)| sp).unwrap_or([0; 4]),
                        };
                        if let Some((svb, _)) = skin {
                            if bound_outline_skin_vb != Some(svb) {
                                self.device.cmd_bind_vertex_buffers(cmd, 2, &[svb], &[0]);
                                bound_outline_skin_vb = Some(svb);
                            }
                        }
                        self.device.cmd_push_constants(
                            cmd,
                            self.outline_alpha_pipeline_layout,
                            vk::ShaderStageFlags::VERTEX,
                            0,
                            push_constants_bytes(&obj_pc),
                        );
                        if bound_outline_mesh != Some(meta.mesh_ptr) {
                            self.device.cmd_bind_vertex_buffers(
                                cmd,
                                0,
                                &[meta.mesh_vb_pos, meta.mesh_vb_attr],
                                &[0, 0],
                            );
                            bound_outline_mesh = Some(meta.mesh_ptr);
                        }
                        let ib_key = (meta.mesh_ib, meta.mesh_index_type);
                        if bound_outline_ib != Some(ib_key) {
                            self.device.cmd_bind_index_buffer(
                                cmd,
                                meta.mesh_ib,
                                0,
                                meta.mesh_index_type,
                            );
                            bound_outline_ib = Some(ib_key);
                        }
                        self.device.cmd_draw_indexed(
                            cmd,
                            meta.mesh_index_count,
                            1,
                            0,
                            0,
                            0,
                        );
                        stat_draw_calls += 1;
                        stat_visible_objects += 1;
                        stat_triangle_count += (meta.mesh_index_count as u64) / 3;
                    }
                }

                self.device.cmd_end_render_pass(cmd);
                if let Some(pool) = ts_pool {
                    self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 5);
                }

                let color_barrier = vk::ImageMemoryBarrier::default()
                    .old_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL)
                    .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .image(self.hdr_color_img.image)
                    .subresource_range(vk::ImageSubresourceRange {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        base_mip_level: 0,
                        level_count: 1,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
                    .dst_access_mask(vk::AccessFlags::SHADER_READ);
                if need_depth_read {
                    let depth_aspect = depth_aspect_for_format(self.depth_format);
                    let post_barriers = [
                        color_barrier,
                        vk::ImageMemoryBarrier::default()
                            .old_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL)
                            .new_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)
                            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                            .image(self.hdr_depth_img.image)
                            .subresource_range(vk::ImageSubresourceRange {
                                aspect_mask: depth_aspect,
                                base_mip_level: 0,
                                level_count: 1,
                                base_array_layer: 0,
                                layer_count: 1,
                            })
                            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
                            .dst_access_mask(vk::AccessFlags::SHADER_READ),
                    ];
                    self.device.cmd_pipeline_barrier(
                        cmd,
                        vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                            | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
                        vk::PipelineStageFlags::FRAGMENT_SHADER
                            | vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &[],
                        &[],
                        &post_barriers,
                    );
                } else {
                    let _ = (run_bloom, use_full_postfx);
                    self.device.cmd_pipeline_barrier(
                        cmd,
                        vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
                        vk::PipelineStageFlags::FRAGMENT_SHADER
                            | vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &[],
                        &[],
                        &[color_barrier],
                    );
                }

                if self.params.auto_exposure_enabled {
                    let hist_buf = self.ae_hist_bufs[fi].buffer;
                    let hist_bytes = (AE_HISTOGRAM_BINS * std::mem::size_of::<u32>()) as u64;
                    self.device.cmd_fill_buffer(cmd, hist_buf, 0, hist_bytes, 0);
                    let clear_barrier = [vk::BufferMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                        .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .buffer(hist_buf)
                        .offset(0)
                        .size(hist_bytes)];
                    self.device.cmd_pipeline_barrier(
                        cmd,
                        vk::PipelineStageFlags::TRANSFER,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::DependencyFlags::empty(),
                        &[],
                        &clear_barrier,
                        &[],
                    );
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.ae_hist_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::COMPUTE,
                        self.ae_hist_pipe_layout,
                        0,
                        &[self.ae_hist_sets[fi]],
                        &[],
                    );
                    let ae_pc = AutoExposurePushConstants {
                        width: self.hdr_extent.width.max(1),
                        height: self.hdr_extent.height.max(1),
                        min_log_lum: AE_MIN_LOG2_LUM,
                        inv_log_lum_range: 1.0 / AE_LOG2_LUM_RANGE,
                    };
                    let ae_pc_bytes: &[u8] = std::slice::from_raw_parts(
                        (&ae_pc as *const AutoExposurePushConstants) as *const u8,
                        std::mem::size_of::<AutoExposurePushConstants>(),
                    );
                    self.device.cmd_push_constants(
                        cmd,
                        self.ae_hist_pipe_layout,
                        vk::ShaderStageFlags::COMPUTE,
                        0,
                        ae_pc_bytes,
                    );
                    let gx = (self.hdr_extent.width.max(1) + 15) / 16;
                    let gy = (self.hdr_extent.height.max(1) + 15) / 16;
                    self.device.cmd_dispatch(cmd, gx, gy, 1);
                    let host_barrier = [vk::BufferMemoryBarrier::default()
                        .src_access_mask(vk::AccessFlags::SHADER_WRITE)
                        .dst_access_mask(vk::AccessFlags::HOST_READ)
                        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                        .buffer(hist_buf)
                        .offset(0)
                        .size(hist_bytes)];
                    self.device.cmd_pipeline_barrier(
                        cmd,
                        vk::PipelineStageFlags::COMPUTE_SHADER,
                        vk::PipelineStageFlags::HOST,
                        vk::DependencyFlags::empty(),
                        &[],
                        &host_barrier,
                        &[],
                    );
                    self.ae_hist_written[fi] = true;
                }

                if run_ao {
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base + 6);
                        self.timestamp_pass_written[fi][3] = true;
                    }
                    let ao_vp = [vk::Viewport {
                        x: 0.0,
                        y: 0.0,
                        width: self.ao_extent.width as f32,
                        height: self.ao_extent.height as f32,
                        min_depth: 0.0,
                        max_depth: 1.0,
                    }];
                    let ao_sc = [vk::Rect2D {
                        offset: vk::Offset2D { x: 0, y: 0 },
                        extent: self.ao_extent,
                    }];
                    let gtao_begin = vk::RenderPassBeginInfo::default()
                        .render_pass(self.ao_rp)
                        .framebuffer(self.ao_raw_fb)
                        .render_area(ao_sc[0]);
                    self.device.cmd_begin_render_pass(
                        cmd,
                        &gtao_begin,
                        vk::SubpassContents::INLINE,
                    );
                    self.device.cmd_set_viewport(cmd, 0, &ao_vp);
                    self.device.cmd_set_scissor(cmd, 0, &ao_sc);
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.gtao_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.gtao_pipeline_layout,
                        0,
                        &[self.gtao_sets[fi]],
                        &[],
                    );
                    self.device.cmd_draw(cmd, 3, 1, 0, 0);
                    self.device.cmd_end_render_pass(cmd);

                    let blur_begin = vk::RenderPassBeginInfo::default()
                        .render_pass(self.ao_rp)
                        .framebuffer(self.ao_blur_fb)
                        .render_area(ao_sc[0]);
                    self.device.cmd_begin_render_pass(
                        cmd,
                        &blur_begin,
                        vk::SubpassContents::INLINE,
                    );
                    self.device.cmd_set_viewport(cmd, 0, &ao_vp);
                    self.device.cmd_set_scissor(cmd, 0, &ao_sc);
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.ao_blur_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.gtao_pipeline_layout,
                        0,
                        &[self.ao_blur_sets[fi]],
                        &[],
                    );
                    self.device.cmd_draw(cmd, 3, 1, 0, 0);
                    self.device.cmd_end_render_pass(cmd);
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 7);
                    }
                }

                if run_volumetric {
                    if let (Some(vol_raw_fb), Some(vol_blur_fb)) =
                        (self.vol_raw_fb, self.vol_blur_fb)
                    {
                        if let Some(pool) = ts_pool {
                            self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base + 8);
                            self.timestamp_pass_written[fi][4] = true;
                        }
                        let vol_vp = [vk::Viewport {
                            x: 0.0,
                            y: 0.0,
                            width: self.vol_extent.width as f32,
                            height: self.vol_extent.height as f32,
                            min_depth: 0.0,
                            max_depth: 1.0,
                        }];
                        let vol_sc = [vk::Rect2D {
                            offset: vk::Offset2D { x: 0, y: 0 },
                            extent: self.vol_extent,
                        }];
                        let march_begin = vk::RenderPassBeginInfo::default()
                            .render_pass(self.vol_rp)
                            .framebuffer(vol_raw_fb)
                            .render_area(vol_sc[0]);
                        self.device.cmd_begin_render_pass(
                            cmd,
                            &march_begin,
                            vk::SubpassContents::INLINE,
                        );
                        self.device.cmd_set_viewport(cmd, 0, &vol_vp);
                        self.device.cmd_set_scissor(cmd, 0, &vol_sc);
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.vol_march_pipeline,
                        );
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.vol_march_pipeline_layout,
                            0,
                            &[self.vol_march_sets[fi]],
                            &[],
                        );
                        self.device.cmd_draw(cmd, 3, 1, 0, 0);
                        self.device.cmd_end_render_pass(cmd);

                        let blur_begin = vk::RenderPassBeginInfo::default()
                            .render_pass(self.vol_rp)
                            .framebuffer(vol_blur_fb)
                            .render_area(vol_sc[0]);
                        self.device.cmd_begin_render_pass(
                            cmd,
                            &blur_begin,
                            vk::SubpassContents::INLINE,
                        );
                        self.device.cmd_set_viewport(cmd, 0, &vol_vp);
                        self.device.cmd_set_scissor(cmd, 0, &vol_sc);
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.vol_blur_pipeline,
                        );
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.vol_blur_pipeline_layout,
                            0,
                            &[self.vol_blur_sets[fi]],
                            &[],
                        );
                        self.device.cmd_draw(cmd, 3, 1, 0, 0);
                        self.device.cmd_end_render_pass(cmd);
                        if let Some(pool) = ts_pool {
                            self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 9);
                        }
                    }
                }

                if run_bloom {
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base + 10);
                        self.timestamp_pass_written[fi][5] = true;
                    }
                    let compact_bloom = use_compact_bloom;
                    let bloom_down_passes = if compact_bloom {
                        BLOOM_MIP_COUNT - 1
                    } else {
                        BLOOM_MIP_COUNT
                    };
                    for m in 0..bloom_down_passes {
                        let ext = self.bloom_extents[m];
                        let b_vp = [vk::Viewport {
                            x: 0.0,
                            y: 0.0,
                            width: ext.width as f32,
                            height: ext.height as f32,
                            min_depth: 0.0,
                            max_depth: 1.0,
                        }];
                        let b_sc = [vk::Rect2D {
                            offset: vk::Offset2D { x: 0, y: 0 },
                            extent: ext,
                        }];
                        let down_begin = vk::RenderPassBeginInfo::default()
                            .render_pass(self.bloom_rp)
                            .framebuffer(self.bloom_fbs[m])
                            .render_area(b_sc[0]);
                        self.device.cmd_begin_render_pass(
                            cmd,
                            &down_begin,
                            vk::SubpassContents::INLINE,
                        );
                        self.device.cmd_set_viewport(cmd, 0, &b_vp);
                        self.device.cmd_set_scissor(cmd, 0, &b_sc);
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.bloom_down_pipeline,
                        );
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.bloom_pipeline_layout,
                            0,
                            &[self.bloom_down_sets[fi][m]],
                            &[],
                        );
                        self.device.cmd_draw(cmd, 3, 1, 0, 0);
                        self.device.cmd_end_render_pass(cmd);
                    }

                    let bloom_up_schedule: &[(usize, usize)] = if compact_bloom {
                        &[(1, BLOOM_UP_COUNT), (0, BLOOM_UP_COUNT - 1)]
                    } else {
                        &[(2, 0), (1, 1), (0, 2)]
                    };
                    for &(dst_mip, set_idx) in bloom_up_schedule {
                        let ext = self.bloom_extents[dst_mip];
                        let b_vp = [vk::Viewport {
                            x: 0.0,
                            y: 0.0,
                            width: ext.width as f32,
                            height: ext.height as f32,
                            min_depth: 0.0,
                            max_depth: 1.0,
                        }];
                        let b_sc = [vk::Rect2D {
                            offset: vk::Offset2D { x: 0, y: 0 },
                            extent: ext,
                        }];
                        let up_begin = vk::RenderPassBeginInfo::default()
                            .render_pass(self.bloom_rp)
                            .framebuffer(self.bloom_up_fbs[dst_mip])
                            .render_area(b_sc[0]);
                        self.device.cmd_begin_render_pass(
                            cmd,
                            &up_begin,
                            vk::SubpassContents::INLINE,
                        );
                        self.device.cmd_set_viewport(cmd, 0, &b_vp);
                        self.device.cmd_set_scissor(cmd, 0, &b_sc);
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.bloom_up_pipeline,
                        );
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.bloom_up_pipeline_layout,
                            0,
                            &[self.bloom_up_sets[fi][set_idx]],
                            &[],
                        );
                        self.device.cmd_draw(cmd, 3, 1, 0, 0);
                        self.device.cmd_end_render_pass(cmd);
                    }
                    if let Some(pool) = ts_pool {
                        self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 11);
                    }
                }
            }

            if let (Some(hdr_b_img), Some(hdr_b_fb)) = (self.hdr_b_img.as_ref(), self.hdr_b_fb) {
                let active_custom: Vec<(vk::Pipeline, [f32; 16])> = self
                    .params
                    .custom_postfx
                    .iter()
                    .filter(|p| p.enabled)
                    .filter_map(|p| {
                        self.compiled_custom_postfx
                            .get(&p.name)
                            .and_then(|(_, pipe)| *pipe)
                            .map(|pipe| (pipe, p.params))
                    })
                    .collect();
                if !active_custom.is_empty() {
                    let _ = hdr_b_img;
                    let w_f = self.hdr_extent.width.max(1) as f32;
                    let h_f = self.hdr_extent.height.max(1) as f32;
                    let elapsed_now = self.init_instant.elapsed().as_secs_f32();
                    let frame_dt = self.last_frame_dt;
                    let stride = self.custom_postfx_ubo_stride;
                    let pass_count = active_custom.len().min(self.custom_postfx_ubo_capacity);
                    let mut packed_ubos = vec![0u8; self.custom_postfx_ubo_capacity * stride];
                    for (slot, (_, p_arr)) in active_custom.iter().take(pass_count).enumerate() {
                        let (cam_near, cam_far, cam_ortho) = if let Some(cam) = self.params.active_camera_override {
                            let n = cam.near_clip.clamp(0.01, 10.0);
                            let f = cam.far_clip.clamp(0.5, 5000.0).max(n + 0.1);
                            (n, f, if cam.orthographic { 1.0 } else { 0.0 })
                        } else {
                            let (n, f, _) = self.params.editor_clip_planes();
                            (n, f, if self.params.is_ortho { 1.0 } else { 0.0 })
                        };
                        let custom_u = CustomPostFxUniform {
                            time_info: [
                                elapsed_now,
                                frame_dt,
                                cam_near,
                                cam_far,
                            ],
                            resolution: [w_f, h_f, 1.0 / w_f, 1.0 / h_f],
                            params0: [p_arr[0], p_arr[1], p_arr[2], p_arr[3]],
                            params1: [p_arr[4], p_arr[5], p_arr[6], p_arr[7]],
                            params2: [p_arr[8], p_arr[9], p_arr[10], p_arr[11]],
                            params3: [p_arr[12], p_arr[13], p_arr[14], p_arr[15]],
                            camera_info: [cam_ortho, 0.0, 0.0, 0.0],
                        };
                        let u_bytes: &[u8] = std::slice::from_raw_parts(
                            (&custom_u as *const CustomPostFxUniform) as *const u8,
                            std::mem::size_of::<CustomPostFxUniform>(),
                        );
                        packed_ubos[slot * stride..slot * stride + u_bytes.len()]
                            .copy_from_slice(u_bytes);
                    }
                    if let Err(err) =
                        write_buffer_data(&self.device, &self.custom_postfx_ubos[fi], &packed_ubos)
                    {
                        eprintln!("[BBE CustomPostFX] UBO upload failed: {err:?}");
                    }

                    let c_vp = [vk::Viewport {
                        x: 0.0,
                        y: 0.0,
                        width: w_f,
                        height: h_f,
                        min_depth: 0.0,
                        max_depth: 1.0,
                    }];
                    let c_sc = [vk::Rect2D {
                        offset: vk::Offset2D { x: 0, y: 0 },
                        extent: self.hdr_extent,
                    }];
                    let mut read_b = false;
                    for (slot, (pipe, _)) in active_custom.iter().take(pass_count).enumerate() {
                        let dst_fb = if read_b { self.hdr_color_custom_fb } else { hdr_b_fb };
                        let src_ds = if read_b {
                            self.custom_postfx_sets[fi][1]
                        } else {
                            self.custom_postfx_sets[fi][0]
                        };
                        let dyn_off = [(slot * stride) as u32];
                        let rp_begin = vk::RenderPassBeginInfo::default()
                            .render_pass(self.custom_postfx_rp)
                            .framebuffer(dst_fb)
                            .render_area(c_sc[0]);
                        self.device
                            .cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
                        self.device.cmd_set_viewport(cmd, 0, &c_vp);
                        self.device.cmd_set_scissor(cmd, 0, &c_sc);
                        self.device
                            .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, *pipe);
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.custom_postfx_pipeline_layout,
                            0,
                            &[src_ds],
                            &dyn_off,
                        );
                        self.device.cmd_draw(cmd, 3, 1, 0, 0);
                        self.device.cmd_end_render_pass(cmd);
                        read_b = !read_b;
                    }
                    if read_b {
                        let rp_begin = vk::RenderPassBeginInfo::default()
                            .render_pass(self.custom_postfx_rp)
                            .framebuffer(self.hdr_color_custom_fb)
                            .render_area(c_sc[0]);
                        self.device
                            .cmd_begin_render_pass(cmd, &rp_begin, vk::SubpassContents::INLINE);
                        self.device.cmd_set_viewport(cmd, 0, &c_vp);
                        self.device.cmd_set_scissor(cmd, 0, &c_sc);
                        self.device.cmd_bind_pipeline(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.custom_postfx_copy_pipeline,
                        );
                        self.device.cmd_bind_descriptor_sets(
                            cmd,
                            vk::PipelineBindPoint::GRAPHICS,
                            self.custom_postfx_pipeline_layout,
                            0,
                            &[self.custom_postfx_sets[fi][1]],
                            &[0],
                        );
                        self.device.cmd_draw(cmd, 3, 1, 0, 0);
                        self.device.cmd_end_render_pass(cmd);
                    }
                }
            }

            let swap_clears = [vk::ClearValue {
                color: vk::ClearColorValue {
                    float32: [0.02, 0.03, 0.05, 1.0],
                },
            }];
            let swap_begin = vk::RenderPassBeginInfo::default()
                .render_pass(self.swapchain_rp)
                .framebuffer(self.framebuffers[img_idx as usize])
                .render_area(vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent: self.physical_extent,
                })
                .clear_values(&swap_clears);
            if let Some(pool) = ts_pool {
                self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::TOP_OF_PIPE, pool, ts_base + 12);
                self.timestamp_pass_written[fi][6] = true;
            }
            self.device
                .cmd_begin_render_pass(cmd, &swap_begin, vk::SubpassContents::INLINE);

            let layered_split = if self.params.playtest_foreground {
                foreground_egui_start.map(|s| s.min(primitives.len()))
            } else {
                None
            };

            if let Some(split) = layered_split {
                if uploaded_egui > 0 && split > 0 {
                    self.egui_pass.draw_uploaded_range(
                        &self.device,
                        cmd,
                        self.logical_extent,
                        fi,
                        pixels_per_point,
                        0..split,
                    );
                }
            }

            if let Some((vp, sc)) = viewport_3d {
                let phys_vp = pre_transform_viewport(
                    [vp.x, vp.y, vp.width, vp.height],
                    self.logical_extent,
                    self.physical_extent,
                    self.pre_transform,
                );
                let phys_sc = pre_transform_rect_px(
                    [
                        sc.offset.x,
                        sc.offset.y,
                        sc.offset.x.saturating_add(sc.extent.width as i32),
                        sc.offset.y.saturating_add(sc.extent.height as i32),
                    ],
                    self.logical_extent,
                    self.physical_extent,
                    self.pre_transform,
                );
                let viewport = [phys_vp];
                let scissor = [phys_sc];
                self.device.cmd_set_viewport(cmd, 0, &viewport);
                self.device.cmd_set_scissor(cmd, 0, &scissor);
                let active_postfx_pipeline = if use_full_postfx {
                    self.postfx_full_pipeline
                } else {
                    self.postfx_fast_pipeline
                };
                self.device.cmd_bind_pipeline(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    active_postfx_pipeline,
                );
                self.device.cmd_bind_descriptor_sets(
                    cmd,
                    vk::PipelineBindPoint::GRAPHICS,
                    self.postfx_pipeline_layout,
                    0,
                    &[self.postfx_sets[fi]],
                    &[],
                );
                self.device.cmd_draw(cmd, 3, 1, 0, 0);

                if gizmo_index_count > 0 {
                    self.device.cmd_bind_pipeline(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.gizmo_pipeline,
                    );
                    self.device.cmd_bind_descriptor_sets(
                        cmd,
                        vk::PipelineBindPoint::GRAPHICS,
                        self.gizmo_pipeline_layout,
                        0,
                        &[self.gizmo_sets[fi]],
                        &[],
                    );
                    let gizmo_pc = GizmoPushConstants {
                        pre_transform: pre_transform_wgsl_mat2(self.pre_transform),
                    };
                    let gizmo_pc_bytes = std::slice::from_raw_parts(
                        &gizmo_pc as *const GizmoPushConstants as *const u8,
                        std::mem::size_of::<GizmoPushConstants>(),
                    );
                    self.device.cmd_push_constants(
                        cmd,
                        self.gizmo_pipeline_layout,
                        vk::ShaderStageFlags::VERTEX,
                        0,
                        gizmo_pc_bytes,
                    );
                    self.device.cmd_bind_vertex_buffers(
                        cmd,
                        0,
                        &[self.gizmo_vbs[fi].buffer],
                        &[0],
                    );
                    self.device.cmd_bind_index_buffer(
                        cmd,
                        self.gizmo_ibs[fi].buffer,
                        0,
                        vk::IndexType::UINT32,
                    );
                    self.device
                        .cmd_draw_indexed(cmd, gizmo_index_count, 1, 0, 0, 0);
                }
            }

            if uploaded_egui > 0 {
                let final_range = match layered_split {
                    Some(split) => split..primitives.len(),
                    None => 0..primitives.len(),
                };
                if !final_range.is_empty() {
                    self.egui_pass.draw_uploaded_range(
                        &self.device,
                        cmd,
                        self.logical_extent,
                        fi,
                        pixels_per_point,
                        final_range,
                    );
                }
            }

            self.device.cmd_end_render_pass(cmd);
            if let Some(pool) = ts_pool {
                self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 13);
                self.device.cmd_write_timestamp(cmd, vk::PipelineStageFlags::BOTTOM_OF_PIPE, pool, ts_base + 15);
            }
            if let (Some(h_img), Some(h_buf)) =
                (self.headless_image.as_ref(), self.headless_readback.as_ref())
            {
                let copy_region = [vk::BufferImageCopy::default()
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: 0,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D {
                        width: self.physical_extent.width,
                        height: self.physical_extent.height,
                        depth: 1,
                    })];
                self.device.cmd_copy_image_to_buffer(
                    cmd,
                    h_img.image,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    h_buf.buffer,
                    &copy_region,
                );
                let host_barrier = [vk::BufferMemoryBarrier::default()
                    .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                    .dst_access_mask(vk::AccessFlags::HOST_READ)
                    .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                    .buffer(h_buf.buffer)
                    .offset(0)
                    .size(vk::WHOLE_SIZE)];
                self.device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::PipelineStageFlags::HOST,
                    vk::DependencyFlags::empty(),
                    &[],
                    &host_barrier,
                    &[],
                );
            }

            self.device
                .end_command_buffer(cmd)
                .map_err(RenderError::Vulkan)?;

            let cmds = [cmd];
            if let (Some(sw_loader), Some(sw)) =
                (self.swapchain_loader.as_ref(), self.swapchain)
            {
                let wait_sems = [self.image_available[fi]];
                let wait_stages = [vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT];
                let sig_sems = [self.render_finished[img_idx as usize]];
                let submit = [vk::SubmitInfo::default()
                    .wait_semaphores(&wait_sems)
                    .wait_dst_stage_mask(&wait_stages)
                    .command_buffers(&cmds)
                    .signal_semaphores(&sig_sems)];
                self.device
                    .reset_fences(&[fence])
                    .map_err(RenderError::Vulkan)?;
                self.fence_waitable[fi] = false;
                self.device
                    .queue_submit(self.graphics_queue, &submit, fence)
                    .map_err(RenderError::Vulkan)?;
                self.fence_waitable[fi] = true;

                let swapchains = [sw];
                let indices = [img_idx];
                let present = vk::PresentInfoKHR::default()
                    .wait_semaphores(&sig_sems)
                    .swapchains(&swapchains)
                    .image_indices(&indices);
                let needs_recreate = match sw_loader.queue_present(self.graphics_queue, &present) {
                    Ok(present_suboptimal) => {
                        (acquire_suboptimal || present_suboptimal)
                            && self.surface_transform_or_extent_changed()
                    }
                    Err(vk::Result::SUBOPTIMAL_KHR) => self.surface_transform_or_extent_changed(),
                    Err(vk::Result::ERROR_OUT_OF_DATE_KHR) => true,
                    Err(vk::Result::ERROR_SURFACE_LOST_KHR) => {
                        self.detach_surface();
                        return Ok(());
                    }
                    Err(e) => return Err(RenderError::Vulkan(e)),
                };
                if needs_recreate {
                    self.recreate_swapchain(
                        self.logical_extent.width,
                        self.logical_extent.height,
                    )?;
                }
            } else {
                let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
                self.device
                    .reset_fences(&[fence])
                    .map_err(RenderError::Vulkan)?;
                self.fence_waitable[fi] = false;
                self.device
                    .queue_submit(self.graphics_queue, &submit, fence)
                    .map_err(RenderError::Vulkan)?;
                self.fence_waitable[fi] = true;
            }
        }
        if ts_pool.is_some() {
            self.timestamp_has_results[fi] = true;
        }
        let cpu_draw_submit_ms = t_cmd_start.elapsed().as_secs_f32() * 1000.0;
        let cpu_total_ms = t_frame_start.elapsed().as_secs_f32() * 1000.0;
        let hdr_bpp = if self.hdr_format == vk::Format::B10G11R11_UFLOAT_PACK32 { 4 } else { 8 };
        let depth_bpp = if self.depth_format == vk::Format::D16_UNORM { 2 } else { 4 };
        let est_bw = estimate_frame_bandwidth_bytes(&BandwidthEstimateInput {
            hdr_width: self.hdr_extent.width,
            hdr_height: self.hdr_extent.height,
            hdr_bpp,
            depth_bpp,
            depth_stored: need_depth_read,
            output_width: self.logical_extent.width,
            output_height: self.logical_extent.height,
            csm_rendered: stat_csm_rendered,
            csm_size: self.shadow_size,
            local_shadow_rendered: stat_local_shadow_rendered,
            local_shadow_atlas_size: self.local_shadow_atlas_size,
            ao_rendered: run_ao,
            ao_width: self.ao_extent.width,
            ao_height: self.ao_extent.height,
            vol_rendered: run_volumetric,
            vol_width: self.vol_extent.width,
            vol_height: self.vol_extent.height,
            bloom_rendered: run_bloom,
        });
        let total_scene_objects = self.params.objects.len() as u32;
        self.last_timings.frame_index = self.frame_counter;
        self.last_timings.cpu_scene_build_ms = cpu_scene_build_ms;
        self.last_timings.cpu_culling_ms = cpu_culling_ms;
        self.last_timings.cpu_draw_submit_ms = cpu_draw_submit_ms;
        self.last_timings.cpu_total_ms = cpu_total_ms;
        self.last_timings.draw_calls = stat_draw_calls;
        self.last_timings.shadow_draw_calls = stat_shadow_draw_calls;
        self.last_timings.local_shadow_draw_calls = stat_local_shadow_draw_calls;
        self.last_timings.triangle_count = stat_triangle_count;
        self.last_timings.active_lights = scene_u.point_light_count[0];
        self.last_timings.shadow_casting_lights = self.scratch_local_shadow_jobs.len() as u32;
        self.last_timings.visible_objects = stat_visible_objects;
        self.last_timings.culled_objects = total_scene_objects.saturating_sub(stat_visible_objects);
        self.last_timings.est_bandwidth_bytes = est_bw;
        self.last_timings.render_width = self.hdr_extent.width;
        self.last_timings.render_height = self.hdr_extent.height;
        self.last_timings.output_width = self.logical_extent.width;
        self.last_timings.output_height = self.logical_extent.height;

        self.scratch_custom_draw_indices = custom_draw_indices;
        self.scratch_batch_slots = batch_slots;
        self.frame_index = (self.frame_index + 1) % FRAMES_IN_FLIGHT;
        Ok(())
    }
}

impl Drop for VulkanLiveRenderer {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.device_wait_idle();
            for (_, res) in self.deferred_gpu_retires.drain(..) {
                match res {
                    DeferredGpuResource::Image(img) => destroy_image(&self.device, &img),
                    DeferredGpuResource::Framebuffer(fb) => {
                        self.device.destroy_framebuffer(fb, None)
                    }
                    DeferredGpuResource::ImageView(view) => {
                        self.device.destroy_image_view(view, None)
                    }
                }
            }
            self.egui_pass.destroy(&self.device);
            for f in self.in_flight {
                self.device.destroy_fence(f, None);
            }
            for s in self.image_available {
                self.device.destroy_semaphore(s, None);
            }
            for &s in &self.render_finished {
                self.device.destroy_semaphore(s, None);
            }
            self.device.destroy_command_pool(self.command_pool, None);
            for &fb in &self.framebuffers {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(fb) = self.vol_blur_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(fb) = self.vol_raw_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            self.device.destroy_framebuffer(self.ao_blur_fb, None);
            self.device.destroy_framebuffer(self.ao_raw_fb, None);
            for &fb in &self.bloom_up_fbs {
                self.device.destroy_framebuffer(fb, None);
            }
            for &fb in &self.bloom_fbs {
                self.device.destroy_framebuffer(fb, None);
            }
            self.device.destroy_framebuffer(self.scene_fb_store, None);
            self.device.destroy_framebuffer(self.scene_fb_discard, None);
            if let Some(fb) = self.local_shadow_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            for fb in self.shadow_fbs {
                self.device.destroy_framebuffer(fb, None);
            }
            for view in self.shadow_layer_views {
                self.device.destroy_image_view(view, None);
            }
            self.device.destroy_pipeline(self.postfx_full_pipeline, None);
            self.device.destroy_pipeline(self.postfx_fast_pipeline, None);
            self.device.destroy_pipeline(self.vol_blur_pipeline, None);
            self.device.destroy_pipeline(self.vol_march_pipeline, None);
            self.device.destroy_pipeline(self.ao_blur_pipeline, None);
            self.device.destroy_pipeline(self.gtao_pipeline, None);
            self.device.destroy_pipeline(self.bloom_up_pipeline, None);
            self.device.destroy_pipeline(self.bloom_down_pipeline, None);
            self.device.destroy_pipeline(self.gizmo_pipeline, None);
            self.device.destroy_pipeline(self.debug_line_pipeline, None);
            self.device.destroy_pipeline(self.particle_additive_pipeline, None);
            self.device.destroy_pipeline(self.particle_alpha_pipeline, None);
            self.device.destroy_pipeline(self.outline_alpha_skinned_pipeline, None);
            self.device.destroy_pipeline(self.outline_alpha_pipeline, None);
            self.device.destroy_pipeline(self.outline_visible_skinned_pipeline, None);
            self.device.destroy_pipeline(self.outline_visible_pipeline, None);
            self.device.destroy_pipeline(self.grid_pipeline, None);
            if let Some(wp) = self.pbr_wireframe_skinned_pipeline {
                self.device.destroy_pipeline(wp, None);
            }
            self.device.destroy_pipeline(self.pbr_blend_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_blend_front_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_blend_back_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_mask_double_sided_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_mask_front_cull_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_mask_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_double_sided_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_front_cull_skinned_pipeline, None);
            self.device.destroy_pipeline(self.pbr_skinned_pipeline, None);
            if let Some(wp) = self.pbr_wireframe_pipeline {
                self.device.destroy_pipeline(wp, None);
            }
            self.device.destroy_pipeline(self.pbr_blend_pipeline, None);
            self.device.destroy_pipeline(self.pbr_blend_front_pipeline, None);
            self.device.destroy_pipeline(self.pbr_blend_back_pipeline, None);
            self.device.destroy_pipeline(self.pbr_mask_double_sided_pipeline, None);
            self.device.destroy_pipeline(self.pbr_mask_front_cull_pipeline, None);
            self.device.destroy_pipeline(self.pbr_mask_pipeline, None);
            self.device.destroy_pipeline(self.pbr_fast_double_sided_pipeline, None);
            self.device.destroy_pipeline(self.pbr_fast_front_cull_pipeline, None);
            self.device.destroy_pipeline(self.pbr_fast_pipeline, None);
            self.device.destroy_pipeline(self.pbr_double_sided_pipeline, None);
            self.device.destroy_pipeline(self.pbr_front_cull_pipeline, None);
            self.device.destroy_pipeline(self.depth_prepass_double_sided_skinned_pipeline, None);
            self.device.destroy_pipeline(self.depth_prepass_front_cull_skinned_pipeline, None);
            self.device.destroy_pipeline(self.depth_prepass_skinned_pipeline, None);
            self.device.destroy_pipeline(self.depth_prepass_double_sided_pipeline, None);
            self.device.destroy_pipeline(self.depth_prepass_front_cull_pipeline, None);
            self.device.destroy_pipeline(self.depth_prepass_pipeline, None);
            self.device.destroy_pipeline(self.pbr_pipeline, None);
            self.device.destroy_pipeline(self.sky_pipeline, None);
            self.device.destroy_pipeline(self.local_shadow_alpha_skinned_pipeline, None);
            self.device.destroy_pipeline(self.local_shadow_alpha_pipeline, None);
            self.device.destroy_pipeline(self.local_shadow_skinned_pipeline, None);
            self.device.destroy_pipeline(self.local_shadow_skinned_cull_none_pipeline, None);
            self.device.destroy_pipeline(self.local_shadow_cull_none_pipeline, None);
            self.device.destroy_pipeline(self.local_shadow_pipeline, None);
            self.device.destroy_pipeline(self.shadow_alpha_skinned_pipeline, None);
            self.device.destroy_pipeline(self.shadow_alpha_pipeline, None);
            self.device.destroy_pipeline(self.shadow_skinned_cull_none_pipeline, None);
            self.device.destroy_pipeline(self.shadow_skinned_pipeline, None);
            self.device.destroy_pipeline(self.shadow_cull_none_pipeline, None);
            self.device.destroy_pipeline(self.shadow_pipeline, None);
            self.device
                .destroy_pipeline_layout(self.postfx_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.vol_blur_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.vol_march_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.gtao_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.bloom_up_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.bloom_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.outline_alpha_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.outline_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.particle_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.gizmo_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.sky_pipeline_layout, None);
            self.device
                .destroy_pipeline_layout(self.pbr_pipeline_layout, None);
            for pool in &self.material_ds_pools {
                self.device.destroy_descriptor_pool(*pool, None);
            }
            self.device.destroy_descriptor_pool(self.ds_pool, None);
            self.device
                .destroy_descriptor_set_layout(self.postfx_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.vol_blur_ds_layout, None);
            self.device.destroy_sampler(self.vol_noise_sampler, None);
            destroy_image(&self.device, &self.vol_noise_img);
            self.device
                .destroy_descriptor_set_layout(self.vol_march_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.gtao_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.bloom_up_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.bloom_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.outline_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.particle_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.gizmo_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.sky_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.material_ds_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.pbr_ds_layout, None);
            self.device.destroy_render_pass(self.swapchain_rp, None);
            self.device.destroy_render_pass(self.vol_rp, None);
            self.device.destroy_render_pass(self.ao_rp, None);
            for (_, (_, pipe)) in self.compiled_custom_postfx.drain() {
                if let Some(p) = pipe {
                    self.device.destroy_pipeline(p, None);
                }
            }
            self.device.destroy_pipeline(self.custom_postfx_copy_pipeline, None);
            self.device.destroy_pipeline_layout(self.custom_postfx_pipeline_layout, None);
            self.device.destroy_descriptor_set_layout(self.custom_postfx_ds_layout, None);
            for ubo in &self.custom_postfx_ubos {
                destroy_buffer(&self.device, ubo);
            }
            self.device.destroy_framebuffer(self.hdr_color_custom_fb, None);
            self.device.destroy_render_pass(self.custom_postfx_rp, None);
            self.device.destroy_render_pass(self.bloom_rp, None);
            self.device.destroy_render_pass(self.scene_rp_depth_store, None);
            self.device.destroy_render_pass(self.scene_rp_depth_discard, None);
            self.device.destroy_render_pass(self.local_shadow_rp_load, None);
            self.device.destroy_render_pass(self.local_shadow_rp, None);
            self.device.destroy_render_pass(self.shadow_rp, None);
            if self.pipeline_cache != vk::PipelineCache::null() {
                save_pipeline_cache(
                    &self.device,
                    self.pipeline_cache,
                    &self.device_props,
                    self.pipeline_cache_dir.as_deref(),
                );
                self.device.destroy_pipeline_cache(self.pipeline_cache, None);
            }
            self.device.destroy_sampler(self.postfx_sampler, None);
            self.device.destroy_sampler(self.sky_env_sampler, None);
            self.device.destroy_sampler(self.dfg_sampler, None);
            self.device.destroy_sampler(self.shadow_compare_sampler, None);
            self.device.destroy_sampler(self.csm_compare_sampler, None);
            self.device.destroy_sampler(self.shadow_sampler, None);
            if let Some(img) = self.vol_blur_img.take() {
                destroy_image(&self.device, &img);
            }
            if let Some(img) = self.vol_raw_img.take() {
                destroy_image(&self.device, &img);
            }
            destroy_image(&self.device, &self.ao_blur_img);
            destroy_image(&self.device, &self.ao_raw_img);
            for img in &self.bloom_up_imgs {
                destroy_image(&self.device, img);
            }
            for img in &self.bloom_imgs {
                destroy_image(&self.device, img);
            }
            if let Some(fb) = self.hdr_b_fb.take() {
                self.device.destroy_framebuffer(fb, None);
            }
            if let Some(img) = self.hdr_b_img.take() {
                destroy_image(&self.device, &img);
            }
            destroy_image(&self.device, &self.hdr_depth_transient_img);
            destroy_image(&self.device, &self.hdr_depth_img);
            destroy_image(&self.device, &self.hdr_color_img);
            if let Some(img) = self.local_shadow_img.take() {
                destroy_image(&self.device, &img);
            }
            destroy_image(&self.device, &self.dummy_depth_img);
            destroy_image(&self.device, &self.shadow_img);
            destroy_image(&self.device, &self.sky_trans_img);
            destroy_image(&self.device, &self.refl_probe_env_img);
            destroy_image(&self.device, &self.sky_env_img);
            destroy_image(&self.device, &self.dfg_img);
            self.texture_cache.destroy(&self.device);
            for b in &self.volumetric_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.postfx_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.ao_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.bloom_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.debug_line_vbs {
                destroy_buffer(&self.device, b);
            }
            for b in &self.particle_ibs {
                destroy_buffer(&self.device, b);
            }
            for b in &self.particle_vbs {
                destroy_buffer(&self.device, b);
            }
            for b in &self.gizmo_ibs {
                destroy_buffer(&self.device, b);
            }
            for b in &self.gizmo_vbs {
                destroy_buffer(&self.device, b);
            }
            for b in &self.outline_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.particle_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.gizmo_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.atmo_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.bone_palette_bufs {
                destroy_buffer(&self.device, b);
            }
            for b in &self.gi_probe_bufs {
                destroy_buffer(&self.device, b);
            }
            for b in &self.material_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.local_shadow_ubos {
                destroy_buffer(&self.device, b);
            }
            for b in &self.scene_ubos {
                destroy_buffer(&self.device, b);
            }
            for (_, cached) in self.gpu_custom_meshes.drain() {
                destroy_gpu_custom_mesh(&self.device, &cached);
            }
            for item in self.deferred_custom_mesh_destroy.drain(..) {
                destroy_gpu_custom_mesh(&self.device, &item.mesh);
            }
            for batch in self.static_custom_batches.drain(..) {
                destroy_gpu_static_custom_batch(&self.device, &batch);
            }
            for item in self.deferred_static_batch_destroy.drain(..) {
                destroy_gpu_static_custom_batch(&self.device, &item.batch);
            }
            destroy_buffer(&self.device, &self.outline_ib);
            destroy_buffer(&self.device, &self.outline_vb);
            destroy_buffer(&self.device, &self.idx_buf);
            destroy_buffer(&self.device, &self.attr_buf);
            destroy_buffer(&self.device, &self.pos_buf);
            for &v in &self.image_views {
                self.device.destroy_image_view(v, None);
            }
            if let Some(pool) = self.timestamp_pool {
                self.device.destroy_query_pool(pool, None);
            }
            if let Some(ref buf) = self.headless_readback {
                destroy_buffer(&self.device, buf);
            }
            if let Some(ref img) = self.headless_image {
                destroy_image(&self.device, img);
            }
            if let (Some(sw_loader), Some(sw)) =
                (self.swapchain_loader.as_ref(), self.swapchain)
            {
                sw_loader.destroy_swapchain(sw, None);
            }
            for b in &self.ae_hist_bufs {
                destroy_buffer(&self.device, b);
            }
            self.device.destroy_pipeline(self.ae_hist_pipeline, None);
            self.device.destroy_pipeline_layout(self.ae_hist_pipe_layout, None);
            self.device.destroy_descriptor_pool(self.ae_hist_pool, None);
            self.device.destroy_descriptor_set_layout(self.ae_hist_dsl, None);
            crate::vk_allocator::unregister_and_destroy_device(&self.device);
            self.device.destroy_device(None);
            if let (Some(sl), Some(surf)) = (self.surface_loader.as_ref(), self.surface) {
                sl.destroy_surface(surf, None);
            }
            self.instance.destroy_instance(None);
        }
    }
}

impl VulkanLiveRenderer {
    fn flush_deferred_custom_meshes(&mut self) {
        let now = self.frame_counter;
        let mut idx = 0usize;
        while idx < self.deferred_custom_mesh_destroy.len() {
            if self.deferred_custom_mesh_destroy[idx].retire_frame <= now {
                let item = self.deferred_custom_mesh_destroy.swap_remove(idx);
                unsafe {
                    destroy_gpu_custom_mesh(&self.device, &item.mesh);
                }
            } else {
                idx += 1;
            }
        }
        let mut sb_idx = 0usize;
        while sb_idx < self.deferred_static_batch_destroy.len() {
            if self.deferred_static_batch_destroy[sb_idx].retire_frame <= now {
                let item = self.deferred_static_batch_destroy.swap_remove(sb_idx);
                unsafe {
                    destroy_gpu_static_custom_batch(&self.device, &item.batch);
                }
            } else {
                sb_idx += 1;
            }
        }
        let mut r_idx = 0usize;
        while r_idx < self.deferred_gpu_retires.len() {
            if self.deferred_gpu_retires[r_idx].0 <= now {
                let (_, res) = self.deferred_gpu_retires.swap_remove(r_idx);
                // SAFETY: `retire_frame <= self.frame_counter` guarantees all GPU frames referencing `res` have completed.
                unsafe {
                    match res {
                        DeferredGpuResource::Image(img) => destroy_image(&self.device, &img),
                        DeferredGpuResource::Framebuffer(fb) => {
                            self.device.destroy_framebuffer(fb, None)
                        }
                        DeferredGpuResource::ImageView(view) => {
                            self.device.destroy_image_view(view, None)
                        }
                    }
                }
            } else {
                r_idx += 1;
            }
        }
    }

    fn sync_gpu_custom_meshes(&mut self) -> Result<(), RenderError> {
        let retire = self.frame_counter.saturating_add(FRAMES_IN_FLIGHT as u64 + 1);
        let stale_keys: Vec<String> = self
            .gpu_custom_meshes
            .iter()
            .filter_map(|(k, cached)| match self.params.custom_meshes.get(k) {
                Some(arc_mesh)
                    if !arc_mesh.positions.is_empty()
                        && arc_mesh.indices.len() >= 3
                        && cached.mesh_ptr == Arc::as_ptr(arc_mesh) as usize =>
                {
                    None
                }
                _ => Some(k.clone()),
            })
            .collect();
        for key in stale_keys {
            if let Some(old) = self.gpu_custom_meshes.remove(&key) {
                self.deferred_custom_mesh_destroy
                    .push(DeferredCustomMeshDestroy {
                        retire_frame: retire,
                        mesh: old,
                    });
                self.shadow_dirty = true;
            self.local_shadow_dirty = true;
                self.local_shadow_dirty = true;
            }
        }
        for (key, arc_mesh) in &self.params.custom_meshes {
            if self.gpu_custom_meshes.contains_key(key)
                || arc_mesh.positions.is_empty()
                || arc_mesh.indices.len() < 3
            {
                continue;
            }
            let cached = upload_gpu_custom_mesh(
                &self.instance,
                self.physical_device,
                &self.device,
                arc_mesh,
            )?;
            self.gpu_custom_meshes.insert(key.clone(), cached);
            self.shadow_dirty = true;
            self.local_shadow_dirty = true;
        }
        Ok(())
    }

    fn sync_skin_palettes(&mut self, fi: usize) -> Result<(), RenderError> {
        let ver = self.params.skin_palettes_version;
        if ver != self.last_seen_skin_version {
            self.shadow_dirty = true;
            self.local_shadow_dirty = true;
            self.last_seen_skin_version = ver;
        }
        if self.packed_skin_version != Some(ver) {
            pack_skin_palettes(
                &self.params.skin_palettes,
                &mut self.scratch_skin_palette_data,
                &mut self.frame_skin_offsets,
            );
            self.frame_skin_has_neg_det.clear();
            for (&sid, &(off, cnt)) in &self.frame_skin_offsets {
                let start = (off as usize) * 3;
                let bones = cnt as usize;
                let mut has_neg = false;
                for b in 0..bones {
                    let i = start + b * 3;
                    if i + 2 < self.scratch_skin_palette_data.len() {
                        let r0 = self.scratch_skin_palette_data[i];
                        let r1 = self.scratch_skin_palette_data[i + 1];
                        let r2 = self.scratch_skin_palette_data[i + 2];
                        let c0 = Vec3::new(r0[0], r1[0], r2[0]);
                        let c1 = Vec3::new(r0[1], r1[1], r2[1]);
                        let c2 = Vec3::new(r0[2], r1[2], r2[2]);
                        if c0.dot(c1.cross(c2)) < -1e-5 {
                            has_neg = true;
                            break;
                        }
                    }
                }
                if has_neg {
                    self.frame_skin_has_neg_det.insert(sid);
                }
            }
            self.packed_skin_version = Some(ver);
        }
        if self.last_uploaded_skin_version[fi] != Some(ver) {
            write_buffer_data(
                &self.device,
                &self.bone_palette_bufs[fi],
                &self.scratch_skin_palette_data,
            )?;
            self.last_uploaded_skin_version[fi] = Some(ver);
        }
        Ok(())
    }

    fn resolve_object_skin(
        &self,
        obj_idx: usize,
        skin_vb: Option<vk::Buffer>,
    ) -> Option<(vk::Buffer, [u32; 4])> {
        let svb = skin_vb?;
        let skel_id = self.params.objects.get(obj_idx)?.skeleton_id?;
        let &(offset, count) = self.frame_skin_offsets.get(&skel_id)?;
        Some((svb, [offset, count, 1, 0]))
    }

    fn select_pbr_pipeline(
        &self,
        cull_mode: MaterialCullMode,
        alpha_mode: u8,
        use_hw_wireframe: bool,
        skinned: bool,
        use_fast_pbr: bool,
    ) -> vk::Pipeline {
        if skinned {
            if let Some(wp) = self.pbr_wireframe_skinned_pipeline.filter(|_| use_hw_wireframe) {
                return wp;
            }
            return match alpha_mode {
                2 => match cull_mode {
                    MaterialCullMode::Back => self.pbr_blend_back_skinned_pipeline,
                    MaterialCullMode::Front => self.pbr_blend_front_skinned_pipeline,
                    MaterialCullMode::Disabled => self.pbr_blend_skinned_pipeline,
                },
                1 => match cull_mode {
                    MaterialCullMode::Back => self.pbr_mask_skinned_pipeline,
                    MaterialCullMode::Front => self.pbr_mask_front_cull_skinned_pipeline,
                    MaterialCullMode::Disabled => self.pbr_mask_double_sided_skinned_pipeline,
                },
                _ => match cull_mode {
                    MaterialCullMode::Back => self.pbr_skinned_pipeline,
                    MaterialCullMode::Front => self.pbr_front_cull_skinned_pipeline,
                    MaterialCullMode::Disabled => self.pbr_double_sided_skinned_pipeline,
                },
            };
        }
        if let Some(wp) = self.pbr_wireframe_pipeline.filter(|_| use_hw_wireframe) {
            return wp;
        }
        match alpha_mode {
            2 => match cull_mode {
                MaterialCullMode::Back => self.pbr_blend_back_pipeline,
                MaterialCullMode::Front => self.pbr_blend_front_pipeline,
                MaterialCullMode::Disabled => self.pbr_blend_pipeline,
            },
            1 => match cull_mode {
                MaterialCullMode::Back => self.pbr_mask_pipeline,
                MaterialCullMode::Front => self.pbr_mask_front_cull_pipeline,
                MaterialCullMode::Disabled => self.pbr_mask_double_sided_pipeline,
            },
            _ if use_fast_pbr => match cull_mode {
                MaterialCullMode::Back => self.pbr_fast_pipeline,
                MaterialCullMode::Front => self.pbr_fast_front_cull_pipeline,
                MaterialCullMode::Disabled => self.pbr_fast_double_sided_pipeline,
            },
            _ => match cull_mode {
                MaterialCullMode::Back => self.pbr_pipeline,
                MaterialCullMode::Front => self.pbr_front_cull_pipeline,
                MaterialCullMode::Disabled => self.pbr_double_sided_pipeline,
            },
        }
    }

    fn resolve_overlay_material_slot(
        &mut self,
        fi: usize,
        object_id: u64,
        next_slot: &mut usize,
        dedup_map: &mut HashMap<MaterialDedupKey, usize>,
    ) -> Option<usize> {
        let mut mat = self.params.object_overlay_materials.get(&object_id)?.clone();
        if mat.alpha_mode == 0 {
            mat.alpha_mode = 2;
        }
        Some(self.resolve_material_slot_for_mat(fi, &mat, next_slot, dedup_map))
    }

    fn resolve_material_slot(
        &mut self,
        fi: usize,
        object_id: u64,
        next_slot: &mut usize,
        dedup_map: &mut HashMap<MaterialDedupKey, usize>,
    ) -> usize {
        let mat_opt = self.params.object_materials.get(&object_id);
        let needs_custom = mat_opt.is_some_and(|mat| {
            mat.albedo_tex_path.is_some()
                || mat.emission_tex_path.is_some()
                || mat.normal_path.is_some()
                || mat.orm_path.is_some()
                || mat.ao_path.is_some()
                || mat.metallic_path.is_some()
                || mat.roughness_path.is_some()
                || mat.metallic_channel != 2
                || mat.roughness_channel != 1
                || (mat.ao_strength - 1.0).abs() > 1e-4
                || mat.emission_strength > 0.0
                || mat.alpha_mode != 0
                || (mat.opacity - 1.0).abs() > 1e-4
                || mat.has_packed_ao
                || mat.texture_wrap_u != SamplerWrap::Repeat
                || mat.texture_wrap_v != SamplerWrap::Repeat
                || mat.texture_filter != SamplerFilter::Linear
                || (mat.uv_scale[0] - 1.0).abs() > 1e-4
                || (mat.uv_scale[1] - 1.0).abs() > 1e-4
                || mat.uv_offset[0].abs() > 1e-4
                || mat.uv_offset[1].abs() > 1e-4
                || (mat.normal_scale - 1.0).abs() > 1e-4
                || (mat.specular - 0.5).abs() > 1e-4
                || mat.unshaded
                || mat.vertex_color_use_as_albedo
                || (mat.lod_bias - 1.0).abs() > 1e-4
                || mat.clearcoat > 1e-4
                || mat.subsurface > 1e-4
                || mat.transmission > 1e-4
                || mat.anisotropy.abs() > 1e-4
                || mat.foliage_wind_sway > 1e-4
                || mat.detail_strength > 1e-4
        });
        if !needs_custom {
            return 0;
        }
        let Some(mat) = mat_opt.cloned() else {
            return 0;
        };
        self.resolve_material_slot_for_mat(fi, &mat, next_slot, dedup_map)
    }

    fn grow_material_slot_page(&mut self) -> bool {
        let old_cap = self.material_sets[0].len();
        if old_cap >= MAX_MATERIAL_SLOTS {
            return false;
        }
        let add_slots = MATERIAL_SLOT_PAGE.min(MAX_MATERIAL_SLOTS - old_cap);
        let total_sets = (FRAMES_IN_FLIGHT * add_slots) as u32;
        let pool_sizes = [
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::UNIFORM_BUFFER,
                descriptor_count: total_sets,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLER,
                descriptor_count: total_sets,
            },
            vk::DescriptorPoolSize {
                ty: vk::DescriptorType::SAMPLED_IMAGE,
                descriptor_count: total_sets * 7,
            },
        ];
        // SAFETY: self.device and self.material_ds_layout are valid for the lifetime of Self.
        let Ok(pool) = (unsafe {
            self.device.create_descriptor_pool(
                &vk::DescriptorPoolCreateInfo::default()
                    .max_sets(total_sets)
                    .pool_sizes(&pool_sizes),
                None,
            )
        }) else {
            return false;
        };
        let layouts = vec![self.material_ds_layout; total_sets as usize];
        // SAFETY: pool was just created with exact capacity for total_sets sets of material_ds_layout.
        let Ok(sets) = (unsafe {
            self.device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(pool)
                    .set_layouts(&layouts),
            )
        }) else {
            // SAFETY: pool is valid and not referenced by any command buffer.
            unsafe {
                self.device.destroy_descriptor_pool(pool, None);
            }
            return false;
        };
        self.material_ds_pools.push(pool);
        let default_views = MaterialSlotViews {
            sampler: self.texture_cache.sampler(),
            albedo: self.texture_cache.white_view(),
            emission: self.texture_cache.black_view(),
            normal: self.texture_cache.flat_normal_view(),
            orm: self.texture_cache.white_linear_view(),
            ao: self.texture_cache.white_linear_view(),
            metallic: self.texture_cache.white_linear_view(),
            roughness: self.texture_cache.white_linear_view(),
        };
        for fi in 0..FRAMES_IN_FLIGHT {
            for local_i in 0..add_slots {
                let slot = old_cap + local_i;
                let ds = sets[fi * add_slots + local_i];
                self.material_sets[fi].push(ds);
                self.material_slot_views[fi].push(Some(default_views));
                let ubo_info = [vk::DescriptorBufferInfo::default()
                    .buffer(self.material_ubos[fi].buffer)
                    .offset((slot * MATERIAL_UBO_STRIDE) as u64)
                    .range(std::mem::size_of::<PbrMaterialUniform>() as u64)];
                let smp_info =
                    [vk::DescriptorImageInfo::default().sampler(default_views.sampler)];
                let albedo_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.albedo)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let emission_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.emission)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let normal_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.normal)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let orm_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.orm)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let ao_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.ao)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let metallic_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.metallic)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let roughness_info = [vk::DescriptorImageInfo::default()
                    .image_view(default_views.roughness)
                    .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
                let writes = [
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                        .buffer_info(&ubo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::SAMPLER)
                        .image_info(&smp_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(2)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&albedo_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(3)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&emission_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(4)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&normal_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(5)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&orm_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(6)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&ao_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(7)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&metallic_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(ds)
                        .dst_binding(8)
                        .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                        .image_info(&roughness_info),
                ];
                // SAFETY: all buffer/image handles and descriptor set ds are valid and freshly allocated.
                unsafe {
                    self.device.update_descriptor_sets(&writes, &[]);
                }
            }
        }
        true
    }

    fn resolve_material_slot_for_mat(
        &mut self,
        fi: usize,
        mat: &SceneObjectMaterial,
        next_slot: &mut usize,
        dedup_map: &mut HashMap<MaterialDedupKey, usize>,
    ) -> usize {
        let key = MaterialDedupKey::from_material(mat);
        if let Some(&existing_slot) = dedup_map.get(&key) {
            return existing_slot;
        }
        if *next_slot >= MAX_MATERIAL_SLOTS {
            let line = format_material_diag_line(
                *next_slot,
                MAX_MATERIAL_SLOTS,
                true,
                mat,
                "slot_overflow_fallback_0",
            );
            if self.logged_material_diag.insert(line.clone()) {
                if self.pending_material_diag.len() < 512 {
                    self.pending_material_diag.push(line.clone());
                }
                eprintln!("{line}");
            }
            return 0;
        }
        let slot = *next_slot;
        if slot >= self.material_sets[fi].len() {
            if !self.grow_material_slot_page() {
                return 0;
            }
        }
        *next_slot += 1;
        let (albedo_view, has_albedo) = match mat.albedo_tex_path.as_deref() {
            Some(p) => match self.texture_cache.get_or_load_with_space(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                p,
                TextureColorSpace::Srgb,
            ) {
                Some(v) => (v, true),
                None => (self.texture_cache.white_view(), false),
            },
            None => (self.texture_cache.white_view(), false),
        };
        let albedo_status = mat
            .albedo_tex_path
            .as_deref()
            .map(|p| self.texture_cache.status_for(p, TextureColorSpace::Srgb))
            .unwrap_or_else(|| "none".to_string());
        let diag_line = format_material_diag_line(
            slot,
            MAX_MATERIAL_SLOTS,
            false,
            mat,
            &albedo_status,
        );
        if self.logged_material_diag.insert(diag_line.clone()) {
            if self.pending_material_diag.len() < 512 {
                self.pending_material_diag.push(diag_line.clone());
            }
            eprintln!("{diag_line}");
        }
        let (emission_view, has_emission) = match mat.emission_tex_path.as_deref() {
            Some(p) => match self.texture_cache.get_or_load_with_space(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                p,
                TextureColorSpace::Srgb,
            ) {
                Some(v) => (v, true),
                None => (self.texture_cache.black_view(), false),
            },
            None => (self.texture_cache.black_view(), false),
        };
        let (normal_view, has_normal) = match mat.normal_path.as_deref() {
            Some(p) => match self.texture_cache.get_or_load_with_space(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                p,
                TextureColorSpace::NormalMap,
            ) {
                Some(v) => (v, true),
                None => (self.texture_cache.flat_normal_view(), false),
            },
            None => (self.texture_cache.flat_normal_view(), false),
        };
        let (orm_view, has_orm) = match mat.orm_path.as_deref() {
            Some(p) => match self.texture_cache.get_or_load_with_space(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                p,
                TextureColorSpace::Linear,
            ) {
                Some(v) => (v, true),
                None => (self.texture_cache.white_linear_view(), false),
            },
            None => (self.texture_cache.white_linear_view(), false),
        };
        let (ao_view, has_ao) = match mat.ao_path.as_deref() {
            Some(p) => match self.texture_cache.get_or_load_with_space(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                p,
                TextureColorSpace::Linear,
            ) {
                Some(v) => (v, true),
                None => (self.texture_cache.white_linear_view(), false),
            },
            None => (self.texture_cache.white_linear_view(), false),
        };
        let (metallic_view, has_metallic) = match mat.metallic_path.as_deref() {
            Some(p) => match self.texture_cache.get_or_load_with_space(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                p,
                TextureColorSpace::Linear,
            ) {
                Some(v) => (v, true),
                None => (self.texture_cache.white_linear_view(), false),
            },
            None => (self.texture_cache.white_linear_view(), false),
        };
        let (roughness_view, has_roughness) = match mat.roughness_path.as_deref() {
            Some(p) => match self.texture_cache.get_or_load_with_space(
                &self.instance,
                self.physical_device,
                &self.device,
                self.graphics_queue,
                self.command_pool,
                p,
                TextureColorSpace::Linear,
            ) {
                Some(v) => (v, true),
                None => (self.texture_cache.white_linear_view(), false),
            },
            None => (self.texture_cache.white_linear_view(), false),
        };
        let sampler = self.texture_cache.get_or_create_sampler(
            &self.device,
            SamplerKey::new(mat.texture_wrap_u, mat.texture_wrap_v, mat.texture_filter),
        );
        let mat_u = PbrMaterialUniform::from_material_complete(
            mat,
            has_albedo,
            has_emission,
            has_normal,
            has_orm,
            has_ao,
            has_metallic,
            has_roughness,
        );
        unsafe {
            let dst = self.material_ubos[fi]
                .mapped
                .add(slot * MATERIAL_UBO_STRIDE);
            std::ptr::copy_nonoverlapping(
                (&mat_u as *const PbrMaterialUniform) as *const u8,
                dst,
                std::mem::size_of::<PbrMaterialUniform>(),
            );
        }
        let desired = MaterialSlotViews {
            sampler,
            albedo: albedo_view,
            emission: emission_view,
            normal: normal_view,
            orm: orm_view,
            ao: ao_view,
            metallic: metallic_view,
            roughness: roughness_view,
        };
        if self.material_slot_views[fi][slot] != Some(desired) {
            let ds = self.material_sets[fi][slot];
            let smp_info = [vk::DescriptorImageInfo::default().sampler(desired.sampler)];
            let albedo_info = [vk::DescriptorImageInfo::default()
                .image_view(desired.albedo)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let emission_info = [vk::DescriptorImageInfo::default()
                .image_view(desired.emission)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let normal_info = [vk::DescriptorImageInfo::default()
                .image_view(desired.normal)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let orm_info = [vk::DescriptorImageInfo::default()
                .image_view(desired.orm)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let ao_info = [vk::DescriptorImageInfo::default()
                .image_view(desired.ao)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let metallic_info = [vk::DescriptorImageInfo::default()
                .image_view(desired.metallic)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let roughness_info = [vk::DescriptorImageInfo::default()
                .image_view(desired.roughness)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&albedo_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&emission_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(4)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&normal_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(5)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&orm_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(6)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&ao_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(7)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&metallic_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(ds)
                    .dst_binding(8)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(&roughness_info),
            ];
            unsafe { self.device.update_descriptor_sets(&writes, &[]) };
            self.material_slot_views[fi][slot] = Some(desired);
        }
        dedup_map.insert(key, slot);
        slot
    }
}


#[derive(Default)]
struct MeshBufferBindCache<V: Copy + PartialEq> {
    bound_vb: Option<V>,
    bound_ib: Option<(vk::Buffer, vk::IndexType)>,
}

impl<V: Copy + PartialEq> MeshBufferBindCache<V> {
    #[inline]
    fn needs_vb_bind(&mut self, vb: V) -> bool {
        if self.bound_vb != Some(vb) {
            self.bound_vb = Some(vb);
            true
        } else {
            false
        }
    }

    #[inline]
    fn needs_ib_bind(&mut self, ib: vk::Buffer, index_type: vk::IndexType) -> bool {
        let key = (ib, index_type);
        if self.bound_ib != Some(key) {
            self.bound_ib = Some(key);
            true
        } else {
            false
        }
    }
}

fn push_constants_bytes<T>(value: &T) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(
            (value as *const T) as *const u8,
            std::mem::size_of::<T>(),
        )
    }
}

fn select_shadow_depth_format(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    prefer_16bit: bool,
) -> vk::Format {
    let required = vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR;
    let fallback_required = vk::FormatFeatureFlags::DEPTH_STENCIL_ATTACHMENT
        | vk::FormatFeatureFlags::SAMPLED_IMAGE;
    let order = if prefer_16bit {
        [
            vk::Format::D16_UNORM,
            vk::Format::D24_UNORM_S8_UINT,
            vk::Format::D32_SFLOAT,
        ]
    } else {
        [
            vk::Format::D32_SFLOAT,
            vk::Format::D24_UNORM_S8_UINT,
            vk::Format::D16_UNORM,
        ]
    };
    for fmt in order {
        let props =
            unsafe { instance.get_physical_device_format_properties(physical_device, fmt) };
        if props.optimal_tiling_features.contains(required) {
            return fmt;
        }
    }
    for fmt in order {
        let props =
            unsafe { instance.get_physical_device_format_properties(physical_device, fmt) };
        if props.optimal_tiling_features.contains(fallback_required) {
            return fmt;
        }
    }
    select_depth_format(instance, physical_device, prefer_16bit)
}

fn is_valid_custom_mesh_object(
    obj: &LiveSceneObject,
    custom_meshes: &HashMap<String, Arc<CpuMesh>>,
) -> bool {
    if let Some(ref path) = obj.mesh_path {
        if let Some(mesh) = custom_meshes.get(path) {
            return !mesh.positions.is_empty() && mesh.indices.len() >= 3;
        }
    }
    false
}

fn primitive_objects_only(
    objects: &[LiveSceneObject],
    custom_meshes: &HashMap<String, Arc<CpuMesh>>,
) -> Vec<LiveSceneObject> {
    objects
        .iter()
        .filter(|obj| !is_valid_custom_mesh_object(obj, custom_meshes))
        .cloned()
        .collect()
}

fn selected_primitive_outline_objects(params: &LiveSceneParams) -> Vec<LiveSceneObject> {
    if !params.highlight_selected || params.selected_ids.is_empty() {
        return Vec::new();
    }
    params
        .objects
        .iter()
        .filter(|obj| {
            params.selected_ids.contains(&obj.id)
                && obj.effective_alpha_mode() != 1
                && !(obj.effective_alpha_mode() == 2 && obj.opacity <= 0.01)
                && !is_valid_custom_mesh_object(obj, &params.custom_meshes)
        })
        .cloned()
        .collect()
}

fn custom_shadow_hash(
    objects: &[LiveSceneObject],
    custom_meshes: &HashMap<String, Arc<CpuMesh>>,
) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    let mix = |acc: &mut u64, v: u64| {
        *acc ^= v;
        *acc = acc.wrapping_mul(0x100000001b3);
    };
    for obj in objects {
        if !is_valid_custom_mesh_object(obj, custom_meshes) {
            continue;
        }
        mix(&mut h, obj.id);
        mix(&mut h, u64::from(obj.cast_shadows));
        let am = obj.effective_alpha_mode();
        mix(&mut h, u64::from(am));
        if am == 1 {
            mix(&mut h, u64::from(obj.alpha_cutoff.to_bits()));
            mix(&mut h, u64::from(obj.opacity.to_bits()));
            mix(&mut h, u64::from(obj.transparency.to_bits()));
        }
        for &f in obj
            .position
            .iter()
            .chain(obj.rotation_deg.iter())
            .chain(obj.scale.iter())
        {
            mix(&mut h, u64::from(f.to_bits()));
        }
        if let Some(ref mp) = obj.mesh_path {
            if let Some(arc_mesh) = custom_meshes.get(mp) {
                mix(&mut h, Arc::as_ptr(arc_mesh) as u64);
            }
        }
    }
    h
}

pub fn build_local_custom_outline(custom: &CpuMesh) -> (Vec<OutlineVertex>, Vec<u32>) {
    let split = SplitMesh::build_local_custom(custom);
    if split.positions.is_empty() || split.indices.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let quantize = |p: [f32; 3]| -> (i32, i32, i32) {
        (
            (p[0] * 10_000.0).round() as i32,
            (p[1] * 10_000.0).round() as i32,
            (p[2] * 10_000.0).round() as i32,
        )
    };
    let mut accum: HashMap<(i32, i32, i32), Vec3> =
        HashMap::with_capacity(split.positions.len());
    for tri in split.indices.chunks_exact(3) {
        let i0 = tri[0] as usize;
        let i1 = tri[1] as usize;
        let i2 = tri[2] as usize;
        let p0 = Vec3::from_array(split.positions[i0].pos);
        let p1 = Vec3::from_array(split.positions[i1].pos);
        let p2 = Vec3::from_array(split.positions[i2].pos);
        let face_n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
        if face_n.length_squared() > 1e-10 {
            let e01 = (p1 - p0).normalize_or_zero();
            let e02 = (p2 - p0).normalize_or_zero();
            let e12 = (p2 - p1).normalize_or_zero();
            let a0 = e01.dot(e02).clamp(-1.0, 1.0).acos();
            let a1 = (-e01).dot(e12).clamp(-1.0, 1.0).acos();
            let a2 = (-e02).dot(-e12).clamp(-1.0, 1.0).acos();
            for (idx, w) in [(i0, a0), (i1, a1), (i2, a2)] {
                let key = quantize(split.positions[idx].pos);
                *accum.entry(key).or_insert(Vec3::ZERO) += face_n * w;
            }
        }
    }
    let mut verts = Vec::with_capacity(split.positions.len());
    for (pos_v, attr_v) in split.positions.iter().zip(split.attributes.iter()) {
        let key = quantize(pos_v.pos);
        let sum_n = accum.get(&key).copied().unwrap_or(Vec3::ZERO);
        let smooth = if sum_n.length_squared() > 1e-10 {
            sum_n.normalize()
        } else {
            let fallback = Vec3::from_array(attr_v.normal).normalize_or_zero();
            if fallback.length_squared() > 1e-10 {
                fallback
            } else {
                Vec3::Y
            }
        };
        verts.push(OutlineVertex {
            pos: pos_v.pos,
            smooth_normal: smooth.to_array(),
        });
    }
    (verts, split.indices)
}


fn smoothstep_f32(edge0: f32, edge1: f32, x: f32) -> f32 {
    let denom = (edge1 - edge0).max(1e-6);
    let t = ((x - edge0) / denom).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn compute_mesh_bounds(mesh: &CpuMesh) -> ([f32; 3], [f32; 3]) {
    if mesh.positions.is_empty() {
        return ([0.0, 0.0, 0.0], [0.0, 0.0, 0.0]);
    }
    let mut bmin = Vec3::splat(f32::INFINITY);
    let mut bmax = Vec3::splat(f32::NEG_INFINITY);
    for p in &mesh.positions {
        let v = Vec3::from_array(*p);
        bmin = bmin.min(v);
        bmax = bmax.max(v);
    }
    (bmin.to_array(), bmax.to_array())
}

fn extract_frustum_planes(vp: &Mat4) -> [[f32; 4]; 6] {
    let r0 = [vp.x_axis.x, vp.y_axis.x, vp.z_axis.x, vp.w_axis.x];
    let r1 = [vp.x_axis.y, vp.y_axis.y, vp.z_axis.y, vp.w_axis.y];
    let r2 = [vp.x_axis.z, vp.y_axis.z, vp.z_axis.z, vp.w_axis.z];
    let r3 = [vp.x_axis.w, vp.y_axis.w, vp.z_axis.w, vp.w_axis.w];
    let norm = |p: [f32; 4]| -> [f32; 4] {
        let len = (p[0] * p[0] + p[1] * p[1] + p[2] * p[2]).sqrt();
        if len > 1e-6 {
            [p[0] / len, p[1] / len, p[2] / len, p[3] / len]
        } else {
            [0.0, 0.0, 0.0, 1.0]
        }
    };
    let add = |a: [f32; 4], b: [f32; 4]| [a[0] + b[0], a[1] + b[1], a[2] + b[2], a[3] + b[3]];
    let sub = |a: [f32; 4], b: [f32; 4]| [a[0] - b[0], a[1] - b[1], a[2] - b[2], a[3] - b[3]];
    [
        norm(add(r3, r0)),
        norm(sub(r3, r0)),
        norm(add(r3, r1)),
        norm(sub(r3, r1)),
        norm(r2),
        norm(sub(r3, r2)),
    ]
}

fn transform_bounds_aabb(
    model: &Mat4,
    bmin: [f32; 3],
    bmax: [f32; 3],
) -> (Vec3, f32, Vec3, Vec3) {
    let min_v = Vec3::from_array(bmin);
    let max_v = Vec3::from_array(bmax);
    let local_center = (min_v + max_v) * 0.5;
    let local_half = (max_v - min_v) * 0.5;
    let world_center = model.transform_point3(local_center);
    let cx = model.x_axis.truncate().abs() * local_half.x;
    let cy = model.y_axis.truncate().abs() * local_half.y;
    let cz = model.z_axis.truncate().abs() * local_half.z;
    let world_extents = cx + cy + cz;
    let world_radius = world_extents.length();
    (
        world_center,
        world_radius,
        world_center - world_extents,
        world_center + world_extents,
    )
}

fn create_index_buffer_auto(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    indices: &[u32],
    vertex_count: usize,
) -> Result<(BufferAlloc, vk::IndexType), RenderError> {
    if vertex_count <= u16::MAX as usize && indices.iter().all(|&i| i <= u16::MAX as u32) {
        let idx16: Vec<u16> = indices.iter().map(|&i| i as u16).collect();
        let buf = create_buffer_with_data(
            instance,
            physical_device,
            device,
            &idx16,
            vk::BufferUsageFlags::INDEX_BUFFER,
        )?;
        Ok((buf, vk::IndexType::UINT16))
    } else {
        let buf = create_buffer_with_data(
            instance,
            physical_device,
            device,
            indices,
            vk::BufferUsageFlags::INDEX_BUFFER,
        )?;
        Ok((buf, vk::IndexType::UINT32))
    }
}

#[allow(dead_code)]
fn transform_bounds_sphere(model: &Mat4, bmin: [f32; 3], bmax: [f32; 3]) -> (Vec3, f32) {
    let min_v = Vec3::from_array(bmin);
    let max_v = Vec3::from_array(bmax);
    let local_center = (min_v + max_v) * 0.5;
    let local_half = (max_v - min_v) * 0.5;
    let world_center = model.transform_point3(local_center);
    let sx = model.x_axis.truncate().length();
    let sy = model.y_axis.truncate().length();
    let sz = model.z_axis.truncate().length();
    let world_radius = (local_half * Vec3::new(sx, sy, sz)).length();
    (world_center, world_radius)
}

fn sphere_in_frustum(planes: &[[f32; 4]; 6], center: Vec3, radius: f32) -> bool {
    for p in planes {
        let dist = p[0] * center.x + p[1] * center.y + p[2] * center.z + p[3];
        if dist < -radius {
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
pub fn should_cull_geometry(
    frustum_planes: &[[f32; 4]; 6],
    cam_pos: Vec3,
    active_cull_mask: u32,
    center: Vec3,
    radius: f32,
    transparency: f32,
    visibility_range_begin: f32,
    visibility_range_end: f32,
    lod_bias: f32,
    extra_cull_margin: f32,
    render_layers: u32,
) -> bool {
    if transparency >= 0.999 {
        return true;
    }
    if (render_layers & active_cull_mask) == 0 {
        return true;
    }
    let eff_dist = (center - cam_pos).length() / lod_bias.max(0.001);
    if visibility_range_begin > 0.0 && eff_dist < visibility_range_begin {
        return true;
    }
    if visibility_range_end > 0.0 && eff_dist > visibility_range_end {
        return true;
    }
    !sphere_in_frustum(frustum_planes, center, radius + extra_cull_margin.max(0.0))
}

#[cfg(test)]
fn plan_batch_draws(
    params: &LiveSceneParams,
    batches: &[SceneDrawBatch],
    frustum_planes: &[[f32; 4]; 6],
    cam_pos: Vec3,
) -> (Vec<usize>, Vec<BlendDrawItem>) {
    let active_cull_mask = params.active_cull_mask();
    let mut opaque = Vec::new();
    let mut blend = Vec::new();
    for (idx, batch) in batches.iter().enumerate() {
        if batch.index_count == 0 {
            continue;
        }
        let center = Vec3::from_array(batch.center);
        if should_cull_geometry(
            frustum_planes,
            cam_pos,
            active_cull_mask,
            center,
            batch.radius,
            batch.transparency,
            batch.visibility_range_begin,
            batch.visibility_range_end,
            batch.lod_bias,
            batch.extra_cull_margin,
            batch.render_layers,
        ) {
            continue;
        }
        let (_, eff_alpha_mode) =
            effective_alpha_and_opacity(1.0, batch.alpha_mode, batch.transparency);
        let d2 = (center - cam_pos).length_squared();
        if eff_alpha_mode == 2 {
            blend.push(BlendDrawItem {
                is_custom: false,
                idx,
                slot: 0,
                cull_mode: batch.cull_mode,
                dist_sq: d2,
                is_overlay: false,
            });
        } else {
            opaque.push(idx);
        }
        if let Some(ov) = params.object_overlay_materials.get(&batch.object_id) {
            blend.push(BlendDrawItem {
                is_custom: false,
                idx,
                slot: 1,
                cull_mode: ov.cull_mode,
                dist_sq: d2,
                is_overlay: true,
            });
        }
    }
    blend.sort_by(|a, b| {
        b.dist_sq
            .partial_cmp(&a.dist_sq)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.is_overlay.cmp(&b.is_overlay))
    });
    (opaque, blend)
}

fn upload_gpu_custom_mesh(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    arc_mesh: &Arc<CpuMesh>,
) -> Result<GpuCachedCustomMesh, RenderError> {
    let split = SplitMesh::build_local_custom(arc_mesh);
    let pos_buf = create_buffer_with_data(
        instance,
        physical_device,
        device,
        &split.positions,
        vk::BufferUsageFlags::VERTEX_BUFFER,
    )?;
    let attr_buf = create_buffer_with_data(
        instance,
        physical_device,
        device,
        &split.attributes,
        vk::BufferUsageFlags::VERTEX_BUFFER,
    )?;
    let skin_vb = if !split.skin_vertices.is_empty() {
        Some(create_buffer_with_data(
            instance,
            physical_device,
            device,
            &split.skin_vertices,
            vk::BufferUsageFlags::VERTEX_BUFFER,
        )?)
    } else {
        None
    };
    let (idx_buf, index_type) = create_index_buffer_auto(
        instance,
        physical_device,
        device,
        &split.indices,
        split.positions.len(),
    )?;
    let lod_positions: Vec<[f32; 3]> = split.positions.iter().map(|v| v.pos).collect();
    let generated_lods = crate::lod::generate_mesh_lods(&lod_positions, &split.indices);
    let (lod1_idx_buf, lod1_index_type, lod1_index_count) =
        if let Some(ref l1_idx) = generated_lods.lod1 {
            let (b, t) = create_index_buffer_auto(
                instance,
                physical_device,
                device,
                l1_idx,
                split.positions.len(),
            )?;
            (Some(b), t, l1_idx.len() as u32)
        } else {
            (None, index_type, 0)
        };
    let (lod2_idx_buf, lod2_index_type, lod2_index_count) =
        if let Some(ref l2_idx) = generated_lods.lod2 {
            let (b, t) = create_index_buffer_auto(
                instance,
                physical_device,
                device,
                l2_idx,
                split.positions.len(),
            )?;
            (Some(b), t, l2_idx.len() as u32)
        } else {
            (None, index_type, 0)
        };
    let (bounds_min, bounds_max) = compute_mesh_bounds(arc_mesh);
    Ok(GpuCachedCustomMesh {
        pos_buf,
        attr_buf,
        skin_vb,
        idx_buf,
        index_type,
        index_count: split.indices.len() as u32,
        lod1_idx_buf,
        lod1_index_type,
        lod1_index_count,
        lod2_idx_buf,
        lod2_index_type,
        lod2_index_count,
        outline_vb: None,
        outline_ib: None,
        outline_index_type: vk::IndexType::UINT32,
        outline_index_count: 0,
        mesh_ptr: Arc::as_ptr(arc_mesh) as usize,
        bounds_min,
        bounds_max,
    })
}

unsafe fn destroy_gpu_static_custom_batch(
    device: &ash::Device,
    batch: &GpuStaticCustomBatch,
) {
    unsafe {
        destroy_buffer(device, &batch.idx_buf);
        destroy_buffer(device, &batch.attr_buf);
        destroy_buffer(device, &batch.pos_buf);
    }
}

fn plan_static_custom_batches(
    params: &LiveSceneParams,
    custom_draw_indices: &[(usize, usize, Option<usize>)],
) -> Vec<PlannedStaticCustomBatch> {
    const MAX_PER_OBJ_VERTS: usize = 131_072;
    const MAX_BATCH_VERTS: usize = 262_144;
    let mut groups: HashMap<(usize, u8, bool, u32), Vec<usize>> = HashMap::new();
    for &(obj_idx, slot, ov_slot) in custom_draw_indices {
        if ov_slot.is_some() {
            continue;
        }
        let Some(obj) = params.objects.get(obj_idx) else {
            continue;
        };
        if obj.skeleton_id.is_some()
            || obj.effective_alpha_mode() != 0
            || obj.transparency > 0.001
            || obj.visibility_range_begin > 0.0
            || obj.visibility_range_end > 0.0
            || (obj.lod_bias - 1.0).abs() > 1e-4
            || params.selected_ids.contains(&obj.id)
        {
            continue;
        }
        let Some(ref mp) = obj.mesh_path else {
            continue;
        };
        let Some(arc_mesh) = params.custom_meshes.get(mp) else {
            continue;
        };
        if arc_mesh.positions.is_empty()
            || arc_mesh.indices.len() < 3
            || arc_mesh.positions.len() > MAX_PER_OBJ_VERTS
        {
            continue;
        }
        let key = (
            slot,
            obj.effective_cull_mode().sort_key(),
            obj.cast_shadows,
            obj.render_layers,
        );
        groups.entry(key).or_default().push(obj_idx);
    }
    let mut planned = Vec::new();
    for ((slot, cull_key, cast_shadows, render_layers), indices) in groups {
        if indices.len() < 2 {
            continue;
        }
        let cull_mode = match cull_key {
            1 => MaterialCullMode::Front,
            2 => MaterialCullMode::Disabled,
            _ => MaterialCullMode::Back,
        };
        let mut cursor = 0usize;
        while cursor < indices.len() {
            let mut chunk_objs = Vec::new();
            let mut vert_sum = 0usize;
            while cursor < indices.len() {
                let oi = indices[cursor];
                let obj = &params.objects[oi];
                let vc = obj
                    .mesh_path
                    .as_deref()
                    .and_then(|mp| params.custom_meshes.get(mp))
                    .map(|m| m.positions.len())
                    .unwrap_or(0);
                if !chunk_objs.is_empty() && vert_sum + vc > MAX_BATCH_VERTS {
                    break;
                }
                chunk_objs.push(oi);
                vert_sum += vc;
                cursor += 1;
            }
            if chunk_objs.len() < 2 {
                continue;
            }
            let mut split = SplitMesh::new();
            let mut bmin = Vec3::splat(f32::INFINITY);
            let mut bmax = Vec3::splat(f32::NEG_INFINITY);
            for &oi in &chunk_objs {
                let obj = &params.objects[oi];
                if let Some(arc_mesh) = obj
                    .mesh_path
                    .as_deref()
                    .and_then(|mp| params.custom_meshes.get(mp))
                {
                    let (model, _, _) = object_transform_matrices(obj);
                    let (lmin, lmax) = compute_mesh_bounds(arc_mesh);
                    let (_, _, wmin, wmax) = transform_bounds_aabb(&model, lmin, lmax);
                    bmin = bmin.min(wmin);
                    bmax = bmax.max(wmax);
                    split.append_transformed_custom(obj, arc_mesh);
                }
            }
            if split.indices.is_empty() || !bmin.is_finite() || !bmax.is_finite() {
                continue;
            }
            let center = (bmin + bmax) * 0.5;
            let radius = ((bmax - bmin) * 0.5).length();
            planned.push(PlannedStaticCustomBatch {
                split,
                slot,
                cull_mode,
                cast_shadows,
                render_layers,
                center,
                radius,
                aabb_min: bmin,
                aabb_max: bmax,
                obj_indices: chunk_objs,
            });
        }
    }
    planned
}

unsafe fn destroy_gpu_custom_mesh(device: &ash::Device, mesh: &GpuCachedCustomMesh) {
    unsafe {
        if let Some(ref oib) = mesh.outline_ib {
            destroy_buffer(device, oib);
        }
        if let Some(ref ovb) = mesh.outline_vb {
            destroy_buffer(device, ovb);
        }
        if let Some(ref l2) = mesh.lod2_idx_buf {
            destroy_buffer(device, l2);
        }
        if let Some(ref l1) = mesh.lod1_idx_buf {
            destroy_buffer(device, l1);
        }
        if let Some(ref svb) = mesh.skin_vb {
            destroy_buffer(device, svb);
        }
        destroy_buffer(device, &mesh.idx_buf);
        destroy_buffer(device, &mesh.attr_buf);
        destroy_buffer(device, &mesh.pos_buf);
    }
}

#[cfg(test)]
fn build_scene_mesh(objects: &[LiveSceneObject]) -> SplitMesh {
    SplitMesh::build_from_objects(objects)
}

fn build_scene_mesh_batches(
    objects: &[LiveSceneObject],
    custom_meshes: &HashMap<String, Arc<CpuMesh>>,
) -> (SplitMesh, Vec<SceneDrawBatch>) {
    let mut combined = SplitMesh::new();
    let mut batches = Vec::with_capacity(objects.len());
    for obj in objects {
        let first_index = combined.indices.len() as u32;
        combined.append_object_with_meshes(obj, custom_meshes);
        let index_count = combined.indices.len() as u32 - first_index;
        let local_half = match obj.shape {
            crate::mesh::PrimitiveShape::Capsule => Vec3::new(0.5, 1.0, 0.5),
            _ => Vec3::splat(0.5),
        };
        let radius = (local_half * Vec3::from_array(obj.scale).abs()).length().max(0.5);
        batches.push(SceneDrawBatch {
            object_id: obj.id,
            first_index,
            index_count,
            cast_shadows: obj.cast_shadows,
            cull_mode: obj.effective_cull_mode(),
            alpha_mode: obj.effective_alpha_mode(),
            center: obj.position,
            radius,
            transparency: obj.transparency,
            visibility_range_begin: obj.visibility_range_begin,
            visibility_range_end: obj.visibility_range_end,
            lod_bias: obj.lod_bias,
            extra_cull_margin: obj.extra_cull_margin,
            render_layers: obj.render_layers,
        });
    }
    (combined, batches)
}

#[cfg(test)]
fn selected_outline_objects(params: &LiveSceneParams) -> Vec<LiveSceneObject> {
    if !params.highlight_selected || params.selected_ids.is_empty() {
        return Vec::new();
    }
    params
        .objects
        .iter()
        .filter(|obj| params.selected_ids.contains(&obj.id))
        .cloned()
        .collect()
}

pub fn build_selection_outline_mesh(
    selected_objects: &[LiveSceneObject],
    custom_meshes: &HashMap<String, Arc<CpuMesh>>,
) -> (Vec<OutlineVertex>, Vec<u32>) {
    if selected_objects.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let quantize = |obj_idx: u32, p: [f32; 3]| -> (u32, i32, i32, i32) {
        (
            obj_idx,
            (p[0] * 10_000.0).round() as i32,
            (p[1] * 10_000.0).round() as i32,
            (p[2] * 10_000.0).round() as i32,
        )
    };
    let mut all_verts = Vec::new();
    let mut all_indices = Vec::new();
    for (obj_idx, obj) in selected_objects.iter().enumerate() {
        let mut split = SplitMesh::new();
        split.append_object_with_meshes(obj, custom_meshes);
        if split.positions.is_empty() || split.indices.is_empty() {
            continue;
        }
        let mut accum: HashMap<(u32, i32, i32, i32), Vec3> =
            HashMap::with_capacity(split.positions.len());
        for tri in split.indices.chunks_exact(3) {
            let i0 = tri[0] as usize;
            let i1 = tri[1] as usize;
            let i2 = tri[2] as usize;
            let p0 = Vec3::from_array(split.positions[i0].pos);
            let p1 = Vec3::from_array(split.positions[i1].pos);
            let p2 = Vec3::from_array(split.positions[i2].pos);
            let face_n = (p1 - p0).cross(p2 - p0).normalize_or_zero();
            if face_n.length_squared() > 1e-10 {
                let e01 = (p1 - p0).normalize_or_zero();
                let e02 = (p2 - p0).normalize_or_zero();
                let e12 = (p2 - p1).normalize_or_zero();
                let a0 = e01.dot(e02).clamp(-1.0, 1.0).acos();
                let a1 = (-e01).dot(e12).clamp(-1.0, 1.0).acos();
                let a2 = (-e02).dot(-e12).clamp(-1.0, 1.0).acos();
                for (idx, w) in [(i0, a0), (i1, a1), (i2, a2)] {
                    let key = quantize(obj_idx as u32, split.positions[idx].pos);
                    *accum.entry(key).or_insert(Vec3::ZERO) += face_n * w;
                }
            }
        }
        let base_v = all_verts.len() as u32;
        for (pos_v, attr_v) in split.positions.iter().zip(split.attributes.iter()) {
            let key = quantize(obj_idx as u32, pos_v.pos);
            let sum_n = accum.get(&key).copied().unwrap_or(Vec3::ZERO);
            let smooth = if sum_n.length_squared() > 1e-10 {
                sum_n.normalize()
            } else {
                let fallback = Vec3::from_array(attr_v.normal).normalize_or_zero();
                if fallback.length_squared() > 1e-10 {
                    fallback
                } else {
                    Vec3::Y
                }
            };
            all_verts.push(OutlineVertex {
                pos: pos_v.pos,
                smooth_normal: smooth.to_array(),
            });
        }
        for &idx in &split.indices {
            all_indices.push(base_v + idx);
        }
        if obj.shape == PrimitiveShape::Plane && obj.mesh_path.is_none() {
            let (model, _, _) = object_transform_matrices(obj);
            let corners_local = [
                Vec3::new(-0.5, 0.0, -0.5),
                Vec3::new(0.5, 0.0, -0.5),
                Vec3::new(0.5, 0.0, 0.5),
                Vec3::new(-0.5, 0.0, 0.5),
            ];
            let corners: [Vec3; 4] = corners_local.map(|c| model.transform_point3(c));
            let center = (corners[0] + corners[1] + corners[2] + corners[3]) * 0.25;
            let border_base = all_verts.len() as u32;
            for i in 0..4 {
                let c0 = corners[i];
                let c1 = corners[(i + 1) % 4];
                let out0 = (c0 - center).normalize_or_zero();
                let out1 = (c1 - center).normalize_or_zero();
                let v = border_base + (i as u32) * 4;
                all_verts.push(OutlineVertex {
                    pos: c0.to_array(),
                    smooth_normal: [0.0, 0.0, 0.0],
                });
                all_verts.push(OutlineVertex {
                    pos: c1.to_array(),
                    smooth_normal: [0.0, 0.0, 0.0],
                });
                all_verts.push(OutlineVertex {
                    pos: c1.to_array(),
                    smooth_normal: out1.to_array(),
                });
                all_verts.push(OutlineVertex {
                    pos: c0.to_array(),
                    smooth_normal: out0.to_array(),
                });
                all_indices.extend_from_slice(&[v, v + 2, v + 1, v, v + 3, v + 2]);
                all_indices.extend_from_slice(&[v, v + 1, v + 2, v, v + 2, v + 3]);
            }
        }
    }
    (all_verts, all_indices)
}

fn build_particle_billboards(
    particles: &[LiveParticle],
    camera_pos: Vec3,
    camera_target: Vec3,
) -> (Vec<ParticleVertex>, Vec<u32>) {
    let count = particles.len().min(PARTICLE_MAX_COUNT);
    if count == 0 {
        return (Vec::new(), Vec::new());
    }
    let forward = (camera_target - camera_pos).normalize_or_zero();
    let world_up = if forward.y.abs() > 0.98 { Vec3::Z } else { Vec3::Y };
    let right = forward.cross(world_up).normalize_or_zero();
    let up = right.cross(forward).normalize_or_zero();

    let mut sorted: Vec<(usize, f32)> = particles
        .iter()
        .take(count)
        .enumerate()
        .map(|(i, p)| (i, (Vec3::from_array(p.position) - camera_pos).length_squared()))
        .collect();
    sorted.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

    let mut verts = Vec::with_capacity(count * 4);
    let mut indices = Vec::with_capacity(count * 6);
    for (idx, _) in sorted {
        let p = &particles[idx];
        let half = (p.size.max(0.001)) * 0.5;
        let (s, c) = p.rotation_rad.sin_cos();
        let rx = right * c + up * s;
        let ry = up * c - right * s;
        let center = Vec3::from_array(p.position);
        let [u0, v0, u1, v1] = p.uv_rect;
        let base = verts.len() as u32;
        verts.push(ParticleVertex {
            pos: (center - rx * half - ry * half).to_array(),
            uv: [u0, v1],
            local_uv: [0.0, 1.0],
            color: p.color,
        });
        verts.push(ParticleVertex {
            pos: (center + rx * half - ry * half).to_array(),
            uv: [u1, v1],
            local_uv: [1.0, 1.0],
            color: p.color,
        });
        verts.push(ParticleVertex {
            pos: (center + rx * half + ry * half).to_array(),
            uv: [u1, v0],
            local_uv: [1.0, 0.0],
            color: p.color,
        });
        verts.push(ParticleVertex {
            pos: (center - rx * half + ry * half).to_array(),
            uv: [u0, v0],
            local_uv: [0.0, 0.0],
            color: p.color,
        });
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (verts, indices)
}

fn build_collider_wireframe_lines(colliders: &[DebugWireframeCollider]) -> Vec<GizmoVertex> {
    let mut out = Vec::new();
    let push_seg = |verts: &mut Vec<GizmoVertex>, a: Vec3, b: Vec3, col: [f32; 4]| {
        verts.push(GizmoVertex {
            position: a.to_array(),
            color: col,
            axis_id: 3.0,
        });
        verts.push(GizmoVertex {
            position: b.to_array(),
            color: col,
            axis_id: 3.0,
        });
    };
    for c in colliders {
        let pos = Vec3::from_array(c.position);
        let rot = euler_deg_to_quat_yxz(c.rotation_deg);
        let scl = Vec3::new(
            c.scale[0].abs().max(0.001),
            c.scale[1].abs().max(0.001),
            c.scale[2].abs().max(0.001),
        );
        let xform = |p: Vec3| pos + rot * (p * scl);
        let col = c.color;
        match c.shape {
            1 => {
                let segs = 20u32;
                let r = 0.5_f32;
                for i in 0..segs {
                    let a0 = (i as f32 / segs as f32) * TAU;
                    let a1 = ((i + 1) as f32 / segs as f32) * TAU;
                    let (s0, c0) = a0.sin_cos();
                    let (s1, c1) = a1.sin_cos();
                    push_seg(&mut out, xform(Vec3::new(c0 * r, s0 * r, 0.0)), xform(Vec3::new(c1 * r, s1 * r, 0.0)), col);
                    push_seg(&mut out, xform(Vec3::new(c0 * r, 0.0, s0 * r)), xform(Vec3::new(c1 * r, 0.0, s1 * r)), col);
                    push_seg(&mut out, xform(Vec3::new(0.0, c0 * r, s0 * r)), xform(Vec3::new(0.0, c1 * r, s1 * r)), col);
                }
            }
            2 => {
                let segs = 16u32;
                let arc_segs = 8u32;
                let r = 0.5_f32;
                let hh = 0.5_f32;
                for i in 0..segs {
                    let a0 = (i as f32 / segs as f32) * TAU;
                    let a1 = ((i + 1) as f32 / segs as f32) * TAU;
                    let (s0, c0) = a0.sin_cos();
                    let (s1, c1) = a1.sin_cos();
                    push_seg(&mut out, xform(Vec3::new(c0 * r, hh, s0 * r)), xform(Vec3::new(c1 * r, hh, s1 * r)), col);
                    push_seg(&mut out, xform(Vec3::new(c0 * r, -hh, s0 * r)), xform(Vec3::new(c1 * r, -hh, s1 * r)), col);
                }
                for i in 0..4 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_2;
                    let (s, cs) = a.sin_cos();
                    push_seg(&mut out, xform(Vec3::new(cs * r, -hh, s * r)), xform(Vec3::new(cs * r, hh, s * r)), col);
                }
                for i in 0..arc_segs {
                    let t0 = (i as f32 / arc_segs as f32) * PI;
                    let t1 = ((i + 1) as f32 / arc_segs as f32) * PI;
                    let (s0, c0) = t0.sin_cos();
                    let (s1, c1) = t1.sin_cos();
                    push_seg(&mut out, xform(Vec3::new(c0 * r, hh + s0 * r, 0.0)), xform(Vec3::new(c1 * r, hh + s1 * r, 0.0)), col);
                    push_seg(&mut out, xform(Vec3::new(0.0, hh + s0 * r, c0 * r)), xform(Vec3::new(0.0, hh + s1 * r, c1 * r)), col);
                    push_seg(&mut out, xform(Vec3::new(c0 * r, -hh - s0 * r, 0.0)), xform(Vec3::new(c1 * r, -hh - s1 * r, 0.0)), col);
                    push_seg(&mut out, xform(Vec3::new(0.0, -hh - s0 * r, c0 * r)), xform(Vec3::new(0.0, -hh - s1 * r, c1 * r)), col);
                }
            }
            3 => {
                let segs = 16u32;
                let r = 0.5_f32;
                let hh = 0.5_f32;
                for i in 0..segs {
                    let a0 = (i as f32 / segs as f32) * TAU;
                    let a1 = ((i + 1) as f32 / segs as f32) * TAU;
                    let (s0, c0) = a0.sin_cos();
                    let (s1, c1) = a1.sin_cos();
                    push_seg(&mut out, xform(Vec3::new(c0 * r, hh, s0 * r)), xform(Vec3::new(c1 * r, hh, s1 * r)), col);
                    push_seg(&mut out, xform(Vec3::new(c0 * r, -hh, s0 * r)), xform(Vec3::new(c1 * r, -hh, s1 * r)), col);
                }
                for i in 0..4 {
                    let a = (i as f32) * std::f32::consts::FRAC_PI_2;
                    let (s, cs) = a.sin_cos();
                    push_seg(&mut out, xform(Vec3::new(cs * r, -hh, s * r)), xform(Vec3::new(cs * r, hh, s * r)), col);
                }
            }
            4 | 5 => {
                if let Some(edges) = &c.custom_edges {
                    if !edges.is_empty() {
                        for &(a, b) in edges.iter() {
                            push_seg(&mut out, xform(Vec3::from_array(a)), xform(Vec3::from_array(b)), col);
                        }
                        continue;
                    }
                }
                let pts = [
                    xform(Vec3::new(-0.5, -0.5, -0.5)),
                    xform(Vec3::new(0.5, -0.5, -0.5)),
                    xform(Vec3::new(0.5, 0.5, -0.5)),
                    xform(Vec3::new(-0.5, 0.5, -0.5)),
                    xform(Vec3::new(-0.5, -0.5, 0.5)),
                    xform(Vec3::new(0.5, -0.5, 0.5)),
                    xform(Vec3::new(0.5, 0.5, 0.5)),
                    xform(Vec3::new(-0.5, 0.5, 0.5)),
                ];
                let edges = [
                    (0, 1), (1, 2), (2, 3), (3, 0),
                    (4, 5), (5, 6), (6, 7), (7, 4),
                    (0, 4), (1, 5), (2, 6), (3, 7),
                ];
                for (a, b) in edges {
                    push_seg(&mut out, pts[a], pts[b], col);
                }
            }
            _ => {
                let pts = [
                    xform(Vec3::new(-0.5, -0.5, -0.5)),
                    xform(Vec3::new(0.5, -0.5, -0.5)),
                    xform(Vec3::new(0.5, 0.5, -0.5)),
                    xform(Vec3::new(-0.5, 0.5, -0.5)),
                    xform(Vec3::new(-0.5, -0.5, 0.5)),
                    xform(Vec3::new(0.5, -0.5, 0.5)),
                    xform(Vec3::new(0.5, 0.5, 0.5)),
                    xform(Vec3::new(-0.5, 0.5, 0.5)),
                ];
                let edges = [
                    (0, 1), (1, 2), (2, 3), (3, 0),
                    (4, 5), (5, 6), (6, 7), (7, 4),
                    (0, 4), (1, 5), (2, 6), (3, 7),
                ];
                for (a, b) in edges {
                    push_seg(&mut out, pts[a], pts[b], col);
                }
            }
        }
    }
    out
}

fn effective_render_scale(requested_scale: f32, quirks: &DeviceQuirks) -> f32 {
    if requested_scale.is_finite() {
        requested_scale.clamp(0.5, quirks.default_render_scale_cap())
    } else {
        1.0
    }
}

fn compute_hdr_extent(
    viewport_3d: Option<(vk::Viewport, vk::Rect2D)>,
    swapchain_extent: vk::Extent2D,
    render_scale: f32,
    max_framebuffer_extent: vk::Extent2D,
) -> vk::Extent2D {
    let swap_w = swapchain_extent.width.max(1);
    let swap_h = swapchain_extent.height.max(1);
    let fb_w = max_framebuffer_extent.width.max(swap_w);
    let fb_h = max_framebuffer_extent.height.max(swap_h);
    let (base_w, base_h) = match viewport_3d {
        Some((_, sc)) => (sc.extent.width.min(swap_w), sc.extent.height.min(swap_h)),
        None => (swap_w, swap_h),
    };
    let scale = if render_scale.is_finite() {
        render_scale.clamp(0.5, 2.0)
    } else {
        1.0
    };
    let scaled_w = (base_w as f32 * scale).round() as u32;
    let scaled_h = (base_h as f32 * scale).round() as u32;
    let min_w = HDR_MIN_EXTENT.min(fb_w);
    let min_h = HDR_MIN_EXTENT.min(fb_h);
    let width = scaled_w.clamp(min_w, fb_w);
    let height = scaled_h.clamp(min_h, fb_h);
    vk::Extent2D { width, height }
}

fn depth_aspect_for_format(format: vk::Format) -> vk::ImageAspectFlags {
    if matches!(
        format,
        vk::Format::D32_SFLOAT_S8_UINT | vk::Format::D24_UNORM_S8_UINT
    ) {
        vk::ImageAspectFlags::DEPTH | vk::ImageAspectFlags::STENCIL
    } else {
        vk::ImageAspectFlags::DEPTH
    }
}

fn resolve_viewport_3d(
    viewport_rect_px: Option<[f32; 4]>,
    extent: vk::Extent2D,
) -> Option<(vk::Viewport, vk::Rect2D)> {
    match viewport_rect_px {
        None => {
            if extent.width <= 1 || extent.height <= 1 {
                return None;
            }
            Some((
                vk::Viewport {
                    x: 0.0,
                    y: 0.0,
                    width: extent.width as f32,
                    height: extent.height as f32,
                    min_depth: 0.0,
                    max_depth: 1.0,
                },
                vk::Rect2D {
                    offset: vk::Offset2D { x: 0, y: 0 },
                    extent,
                },
            ))
        }
        Some([vx, vy, vw, vh]) => {
            if vw <= 1.0 || vh <= 1.0 || !vx.is_finite() || !vy.is_finite() || !vw.is_finite() || !vh.is_finite() {
                return None;
            }
            let max_w = extent.width as f32;
            let max_h = extent.height as f32;
            let sx0 = vx.floor().clamp(0.0, max_w) as i32;
            let sy0 = vy.floor().clamp(0.0, max_h) as i32;
            let sx1 = (vx + vw).ceil().clamp(0.0, max_w) as i32;
            let sy1 = (vy + vh).ceil().clamp(0.0, max_h) as i32;
            if sx1 <= sx0 || sy1 <= sy0 {
                return None;
            }
            let cx0 = vx.clamp(0.0, max_w);
            let cy0 = vy.clamp(0.0, max_h);
            let cx1 = (vx + vw).clamp(cx0, max_w);
            let cy1 = (vy + vh).clamp(cy0, max_h);
            let cw = cx1 - cx0;
            let ch = cy1 - cy0;
            if cw <= 0.0 || ch <= 0.0 {
                return None;
            }
            Some((
                vk::Viewport {
                    x: cx0,
                    y: cy0,
                    width: cw,
                    height: ch,
                    min_depth: 0.0,
                    max_depth: 1.0,
                },
                vk::Rect2D {
                    offset: vk::Offset2D { x: sx0, y: sy0 },
                    extent: vk::Extent2D {
                        width: (sx1 - sx0) as u32,
                        height: (sy1 - sy0) as u32,
                    },
                },
            ))
        }
    }
}

#[cfg(test)]
fn build_uniforms(
    params: &LiveSceneParams,
    extent: vk::Extent2D,
    sky_sh: &ShL2,
    frame_counter: u64,
    camera_velocity: [f32; 4],
    supports_wireframe: bool,
) -> (SceneUniform, AtmosphereUniform) {
    let (scene_u, atmo_u, _, _) = build_uniforms_with_local_shadows(
        params,
        extent,
        sky_sh,
        frame_counter,
        camera_velocity,
        supports_wireframe,
    );
    (scene_u, atmo_u)
}

#[allow(dead_code)]
fn build_uniforms_with_local_shadows(
    params: &LiveSceneParams,
    extent: vk::Extent2D,
    sky_sh: &ShL2,
    frame_counter: u64,
    camera_velocity: [f32; 4],
    supports_wireframe: bool,
) -> (
    SceneUniform,
    AtmosphereUniform,
    LocalShadowUniform,
    Vec<LocalShadowTileJob>,
) {
    let mut local_shadow_jobs = Vec::new();
    let mut scored_lights = Vec::new();
    let mut partitioned = Vec::new();
    let (scene_u, atmo_u, local_shadow_u, _) = build_uniforms_with_local_shadows_into(
        params,
        extent,
        sky_sh,
        frame_counter,
        camera_velocity,
        supports_wireframe,
        None,
        None,
        LOCAL_SHADOW_ATLAS_SIZE,
        false,
        &mut local_shadow_jobs,
        &mut scored_lights,
        &mut partitioned,
        None,
        None,
    );
    (scene_u, atmo_u, local_shadow_u, local_shadow_jobs)
}

pub fn compute_required_local_shadow_atlas_size(
    lights: &[LiveLight],
    cast_shadows: bool,
    max_image_dim_2d: u32,
) -> u32 {
    let hw_cap = ((max_image_dim_2d.min(8192) / 64) * 64).max(256);
    let mut required = LOCAL_SHADOW_ATLAS_SIZE.min(hw_cap);
    if !cast_shadows {
        return required;
    }
    let mut active_casters = 0usize;
    for l in lights {
        if active_casters >= MAX_LOCAL_SHADOW_LIGHTS {
            break;
        }
        let max_ch = l.color[0].max(l.color[1]).max(l.color[2]);
        if !l.cast_shadows || l.intensity <= 1e-4 || l.range <= 1e-3 || max_ch <= 1e-4 {
            continue;
        }
        active_casters += 1;
        let is_area = l.area_shape > 0;
        let is_spot = !is_area && l.spot_angle_deg > 0.0;
        let req_res = ((l.shadow_resolution as u32).clamp(128, 2048) / 16) * 16;
        let needed_atlas = if is_spot || is_area {
            req_res.saturating_mul(2)
        } else {
            // Point light occupies 3x2 cube faces inside one atlas quadrant (half atlas per axis).
            req_res.saturating_mul(6)
        };
        let aligned = ((needed_atlas + 63) / 64) * 64;
        required = required.max(aligned.min(hw_cap));
    }
    required.clamp(256, hw_cap)
}

#[allow(clippy::too_many_arguments)]
fn build_uniforms_with_local_shadows_into(
    params: &LiveSceneParams,
    extent: vk::Extent2D,
    sky_sh: &ShL2,
    frame_counter: u64,
    camera_velocity: [f32; 4],
    supports_wireframe: bool,
    shadow_focus_override: Option<Vec3>,
    actual_shadow_res: Option<u32>,
    local_shadow_atlas_size: u32,
    fast_pcf_only: bool,
    local_shadow_jobs: &mut Vec<LocalShadowTileJob>,
    scored_lights: &mut Vec<(usize, f32)>,
    partitioned: &mut Vec<usize>,
    out_gi_probes: Option<&mut Vec<crate::gi::GiProbeL1>>,
    cached_gi_volume: Option<Option<&crate::gi::GiProbeVolume>>,
) -> (
    SceneUniform,
    AtmosphereUniform,
    LocalShadowUniform,
    [[f32; 4]; 6],
) {
    let camera_pos = params.camera_position();
    let focus_center = params.camera_target();
    let (vp_w, vp_h) = match params.viewport_rect_px {
        Some([_, _, vw, vh]) if vw > 1.0 && vh > 1.0 => (vw, vh),
        _ => (extent.width.max(1) as f32, extent.height.max(1) as f32),
    };
    let aspect = vp_w / vp_h;
    let view_proj_arr = params.view_proj_matrix(aspect);
    let view_proj_mat = Mat4::from_cols_array_2d(&view_proj_arr);
    let frustum_planes = extract_frustum_planes(&view_proj_mat);
    let inv_view_proj = view_proj_mat.inverse();
    let inv_view_proj_arr = inv_view_proj.to_cols_array_2d();

    let cel = params.evaluate_celestial();
    let light_dir = cel.active_light_dir;
    let shadow_dir = Vec3::new(light_dir.x, light_dir.y.max(0.01), light_dir.z).normalize_or(Vec3::Y);
    let (camera_view_mat, camera_forward_dir, camera_fov_rad, camera_near_plane) =
        params.camera_view_and_projection_info(aspect);
    let _ = shadow_focus_override;
    let shadow_dist = params.shadow_distance.clamp(12.0, 120.0);
    let shadow_res = actual_shadow_res.unwrap_or(params.shadow_resolution).clamp(256, 4096);
    let csm_config = CsmConfig {
        shadow_map_resolution: shadow_res,
        split_lambda: 0.72,
        near_plane: camera_near_plane.max(0.01),
        shadow_distance: shadow_dist,
        z_pullback: (shadow_dist * 0.45).max(25.0),
    };
    let csm_data = CsmData::compute(
        camera_view_mat,
        camera_fov_rad,
        aspect,
        shadow_dir,
        csm_config,
    );
    let csm_gpu = csm_data.to_gpu_uniform();
    let shadow_texel_world = csm_gpu.texel_world_sizes[0];
    let light_view_proj = Mat4::from_cols_array_2d(&csm_gpu.light_view_proj[CASCADE_COUNT - 1]);

    let exposure = params.exposure.max(0.05);
    let gi_scale = exposure;
    let (mut scaled_sh, gi_grid_origin_inv_x, gi_grid_cell_size_enabled, gi_grid_dims_intensity) =
        if let Some(cached_opt) = cached_gi_volume {
            if let Some(vol) = cached_opt {
                (
                    vol.center_sh,
                    [vol.origin.x, vol.origin.y, vol.origin.z, 1.0 / vol.cell_size.x.max(1e-4)],
                    [vol.cell_size.x, vol.cell_size.y, vol.cell_size.z, 1.0],
                    [vol.dims[0] as f32, vol.dims[1] as f32, vol.dims[2] as f32, vol.intensity],
                )
            } else {
                (
                    *sky_sh,
                    [0.0, 0.0, 0.0, 1.0],
                    [1.0, 1.0, 1.0, 0.0],
                    [1.0, 1.0, 1.0, 0.0],
                )
            }
        } else if params.env_gi.enabled && params.env_gi.intensity > 1e-4 {
            let mut gi_surfs = Vec::with_capacity(params.objects.len());
            for obj in &params.objects {
                gi_surfs.push(crate::gi::GiSurfaceSample {
                    position: Vec3::from_array(obj.position),
                    half_extents: Vec3::new(
                        obj.scale[0].abs().max(0.1) * 0.5,
                        obj.scale[1].abs().max(0.1) * 0.5,
                        obj.scale[2].abs().max(0.1) * 0.5,
                    ),
                    albedo: Vec3::from_array(obj.base_color),
                    emissive: Vec3::from_array(obj.emissive),
                });
            }
            let mut gi_lights = Vec::with_capacity(params.lights.len());
            for l in &params.lights {
                if l.intensity > 1e-4 && l.range > 1e-3 {
                    gi_lights.push(crate::gi::GiLightSample {
                        position: Vec3::from_array(l.position),
                        color: Vec3::from_array(l.color),
                        intensity: l.intensity,
                        range: l.range,
                    });
                }
            }
            let vol = crate::gi::solve_world_gi_volume(
                &params.env_gi,
                sky_sh,
                focus_center,
                light_dir,
                cel.active_light_color,
                &gi_surfs,
                &gi_lights,
            );
            if let Some(dst) = out_gi_probes {
                dst.clear();
                dst.extend_from_slice(&vol.probes);
            }
            (
                vol.center_sh,
                [vol.origin.x, vol.origin.y, vol.origin.z, 1.0 / vol.cell_size.x.max(1e-4)],
                [vol.cell_size.x, vol.cell_size.y, vol.cell_size.z, 1.0],
                [vol.dims[0] as f32, vol.dims[1] as f32, vol.dims[2] as f32, vol.intensity],
            )
        } else {
            if let Some(dst) = out_gi_probes {
                dst.clear();
            }
            (
                *sky_sh,
                [0.0, 0.0, 0.0, 1.0],
                [1.0, 1.0, 1.0, 0.0],
                [1.0, 1.0, 1.0, 0.0],
            )
        };
    let twilight_t = ((0.08 - light_dir.y) / 0.18).clamp(0.0, 1.0);
    let night_w = twilight_t * twilight_t * (3.0 - 2.0 * twilight_t);
    if night_w > 1e-4 {
        let night_ambient = Vec3::new(0.08, 0.12, 0.24) * (gi_scale * night_w);
        scaled_sh.coeffs[0] += night_ambient;
    }

    let mut point_lights_pos_range = [[0.0f32; 4]; MAX_LIGHTS];
    let mut light_cull_spheres = [[0.0f32; 4]; MAX_LIGHTS];
    let mut point_lights_color_int = [[0.0f32; 4]; MAX_LIGHTS];
    let mut point_lights_dir_cos_outer = [[0.0f32, -1.0, 0.0, 0.0]; MAX_LIGHTS];
    let mut point_lights_spot_params = [[0.0f32, 0.0, 0.0, 0.0]; MAX_LIGHTS];
    let mut local_shadow_u = LocalShadowUniform::default();
    local_shadow_jobs.clear();

    scored_lights.clear();
    for (i, l) in params.lights.iter().enumerate() {
        let max_ch = l.color[0].max(l.color[1]).max(l.color[2]);
        if l.intensity <= 1e-4 || l.range <= 1e-3 || max_ch <= 1e-4 {
            continue;
        }
        let pos = Vec3::from_array(l.position);
        if !sphere_in_frustum(&frustum_planes, pos, l.range) {
            continue;
        }
        let luma = (0.2126 * l.color[0].max(0.0)
            + 0.7152 * l.color[1].max(0.0)
            + 0.0722 * l.color[2].max(0.0))
        .max(1e-4);
        let dist_sq = (pos - focus_center).length_squared();
        let mut influence = (l.intensity * luma * l.range * l.range) / (dist_sq + 1.0);
        if l.cast_shadows {
            influence *= 4.0;
        }
        scored_lights.push((i, influence));
    }
    scored_lights.sort_unstable_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let effective_max_lights = (params.max_lights.clamp(4, MAX_LIGHTS as u32) as usize).min(MAX_LIGHTS);
    scored_lights.truncate(effective_max_lights);

    partitioned.clear();
    for &(src_idx, _) in scored_lights.iter() {
        if !params.lights[src_idx].is_lite {
            partitioned.push(src_idx);
        }
    }
    let full_count = partitioned.len();
    for &(src_idx, _) in scored_lights.iter() {
        if params.lights[src_idx].is_lite {
            partitioned.push(src_idx);
        }
    }
    let total_count = partitioned.len();

    let mut local_shadow_light_count = 0usize;
    let mut next_tile_idx = 0usize;
    let atlas_sz = local_shadow_atlas_size.max(256);
    let atlas_f = atlas_sz as f32;
    let inv_atlas = 1.0 / atlas_f;

    for (idx, &src_idx) in partitioned.iter().enumerate() {
        let light = &params.lights[src_idx];
        let range = light.range.max(1e-3);
        let inv_range_sq = 1.0 / (range * range);
        let raw_dir = Vec3::from_array(light.direction);
        let spot_dir = if raw_dir.length_squared() > 1e-6 {
            raw_dir.normalize()
        } else {
            Vec3::NEG_Y
        };
        let is_area = light.area_shape > 0;
        let is_spot = !is_area && light.spot_angle_deg > 0.0;
        let (spot_scale, spot_offset, outer_rad) = if is_spot {
            let outer_r = light.spot_angle_deg.clamp(1.0, 89.0).to_radians();
            let cos_outer = outer_r.cos();
            let cos_inner = if light.inner_cone_cos > -0.5 {
                light.inner_cone_cos.clamp(cos_outer, 1.0)
            } else {
                (outer_r * 0.8).max(0.0).cos()
            };
            let scale = 1.0 / (cos_inner - cos_outer).max(1e-4);
            let offset = -cos_outer * scale;
            (scale, offset, outer_r)
        } else if is_area {
            (0.0, 0.0, 65.0_f32.to_radians())
        } else {
            (0.0, 0.0, 0.0)
        };

        let mut shadow_slot: u32 = 0;
        let needed_tiles = if is_spot || is_area { 1usize } else { 6usize };
        if params.cast_shadows
            && light.cast_shadows
            && local_shadow_light_count < MAX_LOCAL_SHADOW_LIGHTS
            && next_tile_idx + needed_tiles <= MAX_LOCAL_SHADOW_TILES
        {
            let quadrant = local_shadow_light_count;
            let quad_size = atlas_sz / 2;
            let qx = ((quadrant % 2) as u32) * quad_size;
            let qy = ((quadrant / 2) as u32) * quad_size;
            let s_range = if light.shadow_range > 0.0 {
                light.shadow_range
            } else {
                range
            }
            .max(0.25);
            let s_near = (s_range * 0.025).clamp(0.15, 0.75);
            let s_bias = light.shadow_bias.clamp(0.0001, 0.05);
            let light_pos = Vec3::from_array(light.position);
            let base_tile = next_tile_idx;
            if is_spot || is_area {
                let tile_res = ((light.shadow_resolution as u32).clamp(128, quad_size) / 16) * 16;
                let up = if spot_dir.y.abs() > 0.98 {
                    Vec3::Z
                } else {
                    Vec3::Y
                };
                let view = Mat4::look_at_rh(light_pos, light_pos + spot_dir, up);
                let fov = (2.0 * outer_rad).clamp(0.05, PI - 0.05);
                let proj = Mat4::perspective_rh(fov, 1.0, s_near, s_range);
                let tile_texel_scale = 2.0 * (fov * 0.5).tan() / (tile_res as f32);
                local_shadow_u.tile_mat[base_tile] = (proj * view).to_cols_array_2d();
                local_shadow_u.tile_uv_rect[base_tile] = [
                    qx as f32 * inv_atlas,
                    qy as f32 * inv_atlas,
                    tile_res as f32 * inv_atlas,
                    tile_res as f32 * inv_atlas,
                ];
                local_shadow_u.tile_params[base_tile] = [s_bias, inv_atlas, tile_texel_scale, s_range];
                local_shadow_jobs.push(LocalShadowTileJob {
                    tile_index: base_tile as u32,
                    shadow_mode: 1,
                    px_x: qx,
                    px_y: qy,
                    px_w: tile_res,
                    px_h: tile_res,
                    light_pos,
                    shadow_range: s_range,
                });
            } else {
                let face_stride = ((quad_size / 3) / 16) * 16;
                let tile_res = ((light.shadow_resolution as u32).clamp(128, face_stride) / 16) * 16;
                let face_fov = 92.0f32.to_radians();
                let proj = Mat4::perspective_rh(face_fov, 1.0, s_near, s_range);
                let tile_texel_scale = 2.0 * (face_fov * 0.5).tan() / (tile_res as f32);
                let face_dirs: [(Vec3, Vec3); 6] = [
                    (Vec3::X, Vec3::NEG_Y),
                    (Vec3::NEG_X, Vec3::NEG_Y),
                    (Vec3::Y, Vec3::Z),
                    (Vec3::NEG_Y, Vec3::NEG_Z),
                    (Vec3::Z, Vec3::NEG_Y),
                    (Vec3::NEG_Z, Vec3::NEG_Y),
                ];
                for (face_i, &(dir, up)) in face_dirs.iter().enumerate() {
                    let t = base_tile + face_i;
                    let col = (face_i % 3) as u32;
                    let row = (face_i / 3) as u32;
                    let tx = qx + col * face_stride;
                    let ty = qy + row * face_stride;
                    let view = Mat4::look_at_rh(light_pos, light_pos + dir, up);
                    local_shadow_u.tile_mat[t] = (proj * view).to_cols_array_2d();
                    local_shadow_u.tile_uv_rect[t] = [
                        tx as f32 * inv_atlas,
                        ty as f32 * inv_atlas,
                        tile_res as f32 * inv_atlas,
                        tile_res as f32 * inv_atlas,
                    ];
                    local_shadow_u.tile_params[t] = [s_bias, inv_atlas, tile_texel_scale, s_range];
                    let face_center = light_pos + dir * (s_range * 0.55);
                    let face_radius = s_range * 0.85;
                    if sphere_in_frustum(&frustum_planes, face_center, face_radius) {
                        local_shadow_jobs.push(LocalShadowTileJob {
                            tile_index: t as u32,
                            shadow_mode: 1,
                            px_x: tx,
                            px_y: ty,
                            px_w: tile_res,
                            px_h: tile_res,
                            light_pos,
                            shadow_range: s_range,
                        });
                    }
                }
            }
            shadow_slot = (base_tile as u32) + 1;
            next_tile_idx += needed_tiles;
            local_shadow_light_count += 1;
        }

        let kind_bits: u32 = if is_area {
            2
        } else if is_spot {
            1
        } else {
            0
        };
        let lite_bit: u32 = if light.is_lite { 1 } else { 0 };
        let area_shape_bits: u32 = if is_area { (light.area_shape as u32) & 3 } else { 0 };
        let area_two_sided_bit: u32 = if is_area && light.area_two_sided { 1 } else { 0 };
        let area_spec_q: u32 = if is_area {
            ((light.area_specular_scale.clamp(0.0, 3.98) * 64.0).round() as u32).min(255)
        } else {
            64
        };
        let flags: u32 = 0x3F80_0000
            | (kind_bits & 3)
            | ((shadow_slot & 31) << 2)
            | (lite_bit << 7)
            | (area_shape_bits << 8)
            | (area_two_sided_bit << 10)
            | (area_spec_q << 11);
        let intensity_exp = light.intensity.max(0.0) * exposure;

        point_lights_pos_range[idx] = [
            light.position[0],
            light.position[1],
            light.position[2],
            inv_range_sq,
        ];
        if is_area {
            let half_w = (light.area_width.abs().max(0.05)) * 0.5;
            let half_h = (light.area_height.abs().max(0.05)) * 0.5;
            let br = (range + half_w.max(half_h)).max(0.05);
            light_cull_spheres[idx] = [
                light.position[0],
                light.position[1],
                light.position[2],
                1.0 / (br * br),
            ];
            let raw_right = Vec3::from_array(light.area_right);
            let ortho_right = raw_right - spot_dir * raw_right.dot(spot_dir);
            let area_right = if ortho_right.length_squared() > 1e-6 {
                ortho_right.normalize()
            } else {
                let fallback = if spot_dir.y.abs() > 0.9 { Vec3::X } else { Vec3::Y };
                spot_dir.cross(fallback).normalize()
            };
            point_lights_dir_cos_outer[idx] = [spot_dir.x, spot_dir.y, spot_dir.z, half_w];
            point_lights_spot_params[idx] = [area_right.x, area_right.y, area_right.z, half_h];
        } else if is_spot {
            let pos = Vec3::from_array(light.position);
            let (bound_center, bound_r) = if outer_rad > std::f32::consts::FRAC_PI_4 {
                (pos + spot_dir * (range * outer_rad.cos()), range * outer_rad.sin())
            } else {
                let d = range / (2.0 * outer_rad.cos().max(0.1));
                (pos + spot_dir * d, d)
            };
            let br = bound_r.max(0.05);
            light_cull_spheres[idx] = [bound_center.x, bound_center.y, bound_center.z, 1.0 / (br * br)];
            point_lights_dir_cos_outer[idx] = [spot_dir.x, spot_dir.y, spot_dir.z, spot_scale];
            point_lights_spot_params[idx] = [spot_offset, 0.0, 0.0, 0.0];
        } else {
            light_cull_spheres[idx] = point_lights_pos_range[idx];
            point_lights_dir_cos_outer[idx] = [spot_dir.x, spot_dir.y, spot_dir.z, spot_scale];
            point_lights_spot_params[idx] = [spot_offset, 0.0, 0.0, 0.0];
        }
        let lin_light_col = srgb_to_linear_rgb(light.color);
        point_lights_color_int[idx] = [
            lin_light_col[0] * intensity_exp,
            lin_light_col[1] * intensity_exp,
            lin_light_col[2] * intensity_exp,
            f32::from_bits(flags),
        ];
    }

    let screen_size = [vp_w, vp_h, 1.0 / vp_w, 1.0 / vp_h];
    let frame_t = (frame_counter % 1024) as f32 * 0.016;
    let post_params_a = [
        params.tonemap_mode as f32,
        params.pp_exposure.clamp(0.1, 3.0),
        params.contrast.clamp(0.4, 2.0),
        params.saturation.clamp(0.0, 2.5),
    ];
    let post_params_b = [
        params.vignette_intensity.clamp(0.0, 1.0),
        params.vignette_smoothness.clamp(0.05, 1.0),
        params.bloom_intensity.clamp(0.0, 2.5),
        params.bloom_threshold.clamp(0.1, 4.0),
    ];
    let post_params_c = [
        params.ao_intensity.clamp(0.0, 2.0),
        params.grain_intensity.clamp(0.0, 1.0),
        params.temperature.clamp(-1.0, 1.0),
        params.tint.clamp(-1.0, 1.0),
    ];
    let post_params_d = [
        params.chromatic_intensity.clamp(0.0, 1.0),
        params.sharpen_strength.clamp(0.0, 1.0),
        params.shading_mode as f32,
        frame_t,
    ];
    let post_params_e = [
        params.dof_focus_dist.clamp(0.5, 200.0),
        params.dof_aperture.clamp(0.0, 2.0),
        params.motion_blur_intensity.clamp(0.0, 1.0),
        params.motion_blur_shutter.clamp(0.05, 1.0),
    ];

    let lin_fog = srgb_to_linear_rgb(params.fog_color);
    let fog_color_density = [
        lin_fog[0],
        lin_fog[1],
        lin_fog[2],
        if params.fog_enabled {
            params.fog_density.max(0.0)
        } else {
            0.0
        },
    ];
    let light_tile_masks = build_light_tile_masks(
        &view_proj_mat,
        &light_cull_spheres[..total_count],
    );
    let sun_col = cel.active_light_color * exposure;
    let mut probe_pos_intensity = [[0.0_f32; 4]; MAX_REFLECTION_PROBES];
    let mut probe_extents_blend = [[0.0_f32; 4]; MAX_REFLECTION_PROBES];
    let mut probe_sky_flags = [[0.0_f32; 4]; MAX_REFLECTION_PROBES];
    let mut probe_ground_pad = [[0.0_f32; 4]; MAX_REFLECTION_PROBES];
    let mut probe_order: Vec<(usize, f32)> = params
        .reflection_probes
        .iter()
        .enumerate()
        .filter(|(_, pr)| pr.intensity > 0.001)
        .map(|(i, pr)| {
            let d = (Vec3::from_array(pr.position) - camera_pos).length_squared();
            (i, d)
        })
        .collect();
    probe_order.sort_unstable_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    probe_order.truncate(MAX_REFLECTION_PROBES);
    let probe_count = probe_order.len() as u32;
    for (dst_i, &(src_i, _)) in probe_order.iter().enumerate() {
        let pr = &params.reflection_probes[src_i];
        let hx = (pr.box_size[0].abs().max(0.25)) * 0.5;
        let hy = (pr.box_size[1].abs().max(0.25)) * 0.5;
        let hz = (pr.box_size[2].abs().max(0.25)) * 0.5;
        let blend = pr.blend_distance.clamp(0.05, hx.min(hy).min(hz).max(0.05));
        let pflags: u32 = 0x3F80_0000
            | u32::from(pr.box_projection)
            | (u32::from(pr.interior) << 1);
        let lin_sky = srgb_to_linear_rgb(pr.sky_color);
        let lin_gnd = srgb_to_linear_rgb(pr.ground_color);
        probe_pos_intensity[dst_i] = [
            pr.position[0],
            pr.position[1],
            pr.position[2],
            pr.intensity.clamp(0.0, 8.0),
        ];
        probe_extents_blend[dst_i] = [hx, hy, hz, blend];
        probe_sky_flags[dst_i] = [lin_sky[0], lin_sky[1], lin_sky[2], f32::from_bits(pflags)];
        probe_ground_pad[dst_i] = [lin_gnd[0], lin_gnd[1], lin_gnd[2], 0.0];
    }
    let mut fog_vol_pos_density = [[0.0_f32; 4]; MAX_FOG_VOLUMES];
    let mut fog_vol_extents_fade = [[0.0_f32; 4]; MAX_FOG_VOLUMES];
    let mut fog_vol_albedo_pad = [[0.0_f32; 4]; MAX_FOG_VOLUMES];
    let mut fog_vol_emission_pad = [[0.0_f32; 4]; MAX_FOG_VOLUMES];
    let mut fog_order: Vec<(usize, f32)> = params
        .fog_volumes
        .iter()
        .enumerate()
        .filter(|(_, fv)| fv.density > 0.0005)
        .map(|(i, fv)| (i, (Vec3::from_array(fv.position) - camera_pos).length_squared()))
        .collect();
    fog_order.sort_unstable_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    fog_order.truncate(MAX_FOG_VOLUMES);
    let fog_vol_count = fog_order.len() as u32;
    for (dst_i, &(src_i, _)) in fog_order.iter().enumerate() {
        let fv = &params.fog_volumes[src_i];
        let hx = (fv.extents[0].abs().max(0.2)) * 0.5;
        let hy = (fv.extents[1].abs().max(0.2)) * 0.5;
        let hz = (fv.extents[2].abs().max(0.2)) * 0.5;
        let lin_alb = srgb_to_linear_rgb(fv.albedo);
        let lin_emi = srgb_to_linear_rgb(fv.emission);
        fog_vol_pos_density[dst_i] = [
            fv.position[0],
            fv.position[1],
            fv.position[2],
            fv.density.clamp(0.0, 5.0),
        ];
        fog_vol_extents_fade[dst_i] = [hx, hy, hz, fv.edge_fade.clamp(0.02, 1.0)];
        fog_vol_albedo_pad[dst_i] = [lin_alb[0], lin_alb[1], lin_alb[2], 0.0];
        fog_vol_emission_pad[dst_i] = [lin_emi[0], lin_emi[1], lin_emi[2], 0.0];
    }

    let mut decal_pos_opacity = [[0.0_f32; 4]; MAX_DECALS];
    let mut decal_right_hx = [[0.0_f32; 4]; MAX_DECALS];
    let mut decal_up_hy = [[0.0_f32; 4]; MAX_DECALS];
    let mut decal_fwd_hz = [[0.0_f32; 4]; MAX_DECALS];
    let mut decal_color_params = [[0.0_f32; 4]; MAX_DECALS];
    let mut decal_order: Vec<(usize, f32)> = params
        .decals
        .iter()
        .enumerate()
        .filter(|(_, dc)| dc.opacity > 0.005)
        .map(|(i, dc)| (i, (Vec3::from_array(dc.position) - camera_pos).length_squared()))
        .collect();
    decal_order.sort_unstable_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    decal_order.truncate(MAX_DECALS);
    let decal_count = decal_order.len() as u32;
    for (dst_i, &(src_i, _)) in decal_order.iter().enumerate() {
        let dc = &params.decals[src_i];
        let r = Vec3::from_array(dc.right).normalize_or(Vec3::X);
        let u = Vec3::from_array(dc.up).normalize_or(Vec3::Y);
        let f = Vec3::from_array(dc.forward).normalize_or(Vec3::Z);
        let inv_hx = 2.0 / dc.size[0].abs().max(0.05);
        let inv_hy = 2.0 / dc.size[1].abs().max(0.05);
        let inv_hz = 2.0 / dc.size[2].abs().max(0.05);
        let cos_fade = dc.fade_angle_deg.clamp(1.0, 89.0).to_radians().cos();
        let cos_q = ((cos_fade.clamp(0.0, 1.0) * 255.0).round() as u32).min(255);
        let pat = (dc.pattern as u32) & 15;
        let dflags: u32 = 0x3F80_0000 | pat | (cos_q << 4);
        let lin_col = srgb_to_linear_rgb(dc.color);
        decal_pos_opacity[dst_i] = [
            dc.position[0],
            dc.position[1],
            dc.position[2],
            dc.opacity.clamp(0.0, 1.0),
        ];
        decal_right_hx[dst_i] = [r.x, r.y, r.z, inv_hx];
        decal_up_hy[dst_i] = [u.x, u.y, u.z, inv_hy];
        decal_fwd_hz[dst_i] = [f.x, f.y, f.z, inv_hz];
        decal_color_params[dst_i] = [lin_col[0], lin_col[1], lin_col[2], f32::from_bits(dflags)];
    }

    let probe_counts = [probe_count, fog_vol_count, decal_count, 0];

    let scene_u = SceneUniform {
        view_proj: view_proj_arr,
        light_view_proj: light_view_proj.to_cols_array_2d(),
        inv_view_proj: inv_view_proj_arr,
        camera_pos: [camera_pos.x, camera_pos.y, camera_pos.z, shadow_texel_world],
        sun_dir: [
            light_dir.x,
            light_dir.y,
            light_dir.z,
            if params.soft_shadows && !fast_pcf_only { 1.0 / shadow_res as f32 } else { 0.0 },
        ],
        sun_color: [
            sun_col.x,
            sun_col.y,
            sun_col.z,
            params.shadow_bias.clamp(0.0001, 0.02),
        ],
        sh_irradiance: scaled_sh.to_gpu_vec4_array(),
        point_lights_pos_range,
        point_lights_color_int,
        point_lights_dir_cos_outer,
        point_lights_spot_params,
        point_light_count: [
            full_count as u32,
            total_count as u32,
            if supports_wireframe { 1 } else { 0 },
            local_shadow_light_count as u32,
        ],
        fog_color_density,
        post_params_a,
        post_params_b,
        post_params_c,
        post_params_d,
        post_params_e,
        camera_velocity,
        screen_size,
        light_tile_masks,
        probe_counts,
        probe_pos_intensity,
        probe_extents_blend,
        probe_sky_flags,
        probe_ground_pad,
        fog_vol_pos_density,
        fog_vol_extents_fade,
        fog_vol_albedo_pad,
        fog_vol_emission_pad,
        decal_pos_opacity,
        decal_right_hx,
        decal_up_hy,
        decal_fwd_hz,
        decal_color_params,
        gi_grid_origin_inv_x,
        gi_grid_cell_size_enabled,
        gi_grid_dims_intensity,
        csm_view_proj: csm_gpu.light_view_proj,
        csm_splits: csm_gpu.split_depths,
        csm_texel_sizes: csm_gpu.texel_world_sizes,
        camera_forward: [
            camera_forward_dir.x,
            camera_forward_dir.y,
            camera_forward_dir.z,
            csm_config.near_plane,
        ],
    };

    let atmo_params = params.atmosphere_params();
    let mut atmo_u = atmo_params.to_uniform(inv_view_proj, camera_pos);
    atmo_u.post_params_a = post_params_a;
    atmo_u.post_params_b = post_params_b;
    atmo_u.post_params_c = post_params_c;
    atmo_u.post_params_d = post_params_d;
    atmo_u.post_params_e = post_params_e;
    atmo_u.camera_velocity = camera_velocity;
    atmo_u.screen_size = screen_size;
    atmo_u.fog_color_density = fog_color_density;
    (scene_u, atmo_u, local_shadow_u, frustum_planes)
}

fn scene_supports_fast_pbr(params: &LiveSceneParams) -> bool {
    params.shading_mode == 0
        && params.lights.is_empty()
        && params.reflection_probes.is_empty()
        && params.fog_volumes.is_empty()
        && params.decals.is_empty()
}

fn material_supports_fast_pbr(m: &SceneObjectMaterial) -> bool {
    !(m.unshaded
        || m.clearcoat > 0.001
        || m.subsurface > 0.001
        || m.transmission > 0.001
        || m.anisotropy.abs() > 0.001
        || m.detail_strength > 0.001)
}

fn can_use_fast_pbr_scene(params: &LiveSceneParams) -> bool {
    if !scene_supports_fast_pbr(params) {
        return false;
    }
    if params.objects.iter().any(|o| o.water_wave_height > 0.0001) {
        return false;
    }
    params.object_materials.values().all(material_supports_fast_pbr)
}

fn volumetric_pass_active(params: &LiveSceneParams) -> bool {
    let fog_on = params.volumetric_fog.enabled && params.volumetric_fog.density > 0.0001;
    let clouds_on = params.volumetric_clouds.enabled && params.volumetric_clouds.density > 0.0001;
    let placed_on = params.volumetric_cloud_volumes.iter().any(|v| v.density > 0.0001);
    fog_on || clouds_on || placed_on
}



fn live_object_world_pos_and_scale(obj: &LiveSceneObject) -> ([f32; 3], [f32; 3]) {
    if let Some(m) = obj.world_matrix {
        let pos = [m[3][0], m[3][1], m[3][2]];
        let sx = Vec3::new(m[0][0], m[0][1], m[0][2]).length();
        let sy = Vec3::new(m[1][0], m[1][1], m[1][2]).length();
        let sz = Vec3::new(m[2][0], m[2][1], m[2][2]).length();
        (pos, [sx, sy, sz])
    } else {
        (
            obj.position,
            [obj.scale[0].abs(), obj.scale[1].abs(), obj.scale[2].abs()],
        )
    }
}

#[derive(Clone, Copy)]
struct SmokeWakeHole {
    pos: [f32; 3],
    radius: f32,
    age: f32,
    max_age: f32,
}

fn update_smoke_wake_holes(
    params: &LiveSceneParams,
    dt: f32,
    holes: &mut Vec<SmokeWakeHole>,
    last_drop: &mut HashMap<u64, [f32; 3]>,
) {
    for h in holes.iter_mut() {
        h.age += dt;
    }
    holes.retain(|h| h.age < h.max_age);

    let clouds_on = params.volumetric_clouds.enabled
        && params.volumetric_clouds.density > 0.0001
        && params.volumetric_clouds.object_interaction > 0.001;
    let base_alt = params.volumetric_clouds.base_altitude.clamp(-20.0, 120.0);
    let top_alt = base_alt + params.volumetric_clouds.thickness.clamp(2.0, 80.0);
    let mut seen: HashSet<u64> = HashSet::with_capacity(params.objects.len());

    for obj in &params.objects {
        if obj.is_fully_transparent() {
            continue;
        }
        if obj.shape == PrimitiveShape::Plane && obj.mesh_path.is_none() {
            continue;
        }
        if obj
            .mesh_path
            .as_deref()
            .is_some_and(|p| p.starts_with("__water"))
        {
            continue;
        }
        let (pos, scale) = live_object_world_pos_and_scale(obj);
        let horiz = scale[0].max(scale[2]);
        if scale[1] <= 1.25 && horiz >= 8.0 && horiz >= scale[1] * 4.0 {
            continue;
        }
        let rad = (0.5 * horiz.max(scale[1])).clamp(0.30, 18.0);
        let near_slab = clouds_on && pos[1] + rad * 2.2 >= base_alt && pos[1] - rad * 2.2 <= top_alt;
        let near_vol = params.volumetric_cloud_volumes.iter().any(|v| {
            v.density > 0.0001
                && v.object_interaction > 0.001
                && (pos[0] - v.position[0]).abs() <= v.extents[0] + rad * 2.0 + 1.5
                && (pos[1] - v.position[1]).abs() <= v.extents[1] + rad * 2.0 + 1.5
                && (pos[2] - v.position[2]).abs() <= v.extents[2] + rad * 2.0 + 1.5
        });
        if !near_slab && !near_vol {
            continue;
        }
        seen.insert(obj.id);
        let step_thresh = (rad * 0.42).max(0.28);
        if let Some(prev) = last_drop.get(&obj.id).copied() {
            let moved = (Vec3::from(pos) - Vec3::from(prev)).length();
            if moved >= step_thresh {
                holes.push(SmokeWakeHole {
                    pos: prev,
                    radius: rad * 1.18,
                    age: 0.0,
                    max_age: 3.6,
                });
                last_drop.insert(obj.id, pos);
            }
        } else {
            last_drop.insert(obj.id, pos);
        }
    }
    last_drop.retain(|id, _| seen.contains(id));
    if holes.len() > 16 {
        let excess = holes.len() - 16;
        holes.drain(0..excess);
    }
}

fn update_cloud_reactor_velocities(
    objects: &[LiveSceneObject],
    dt: f32,
    prev_pos: &mut HashMap<u64, [f32; 3]>,
    vels: &mut HashMap<u64, [f32; 3]>,
) {
    let inv_dt = 1.0 / dt.max(0.001);
    let mut seen: HashSet<u64> = HashSet::with_capacity(objects.len());
    for obj in objects {
        if obj.is_fully_transparent() {
            continue;
        }
        let (pos, _) = live_object_world_pos_and_scale(obj);
        seen.insert(obj.id);
        let raw_v = if let Some(prev) = prev_pos.get(&obj.id) {
            let dv = Vec3::new(pos[0] - prev[0], pos[1] - prev[1], pos[2] - prev[2]) * inv_dt;
            let len = dv.length();
            if len > 24.0 {
                dv * (24.0 / len)
            } else {
                dv
            }
        } else {
            Vec3::ZERO
        };
        let smooth_v = if let Some(old_v) = vels.get(&obj.id) {
            Vec3::from(*old_v) * 0.72 + raw_v * 0.28
        } else {
            raw_v
        };
        prev_pos.insert(obj.id, pos);
        vels.insert(obj.id, smooth_v.to_array());
    }
    prev_pos.retain(|id, _| seen.contains(id));
    vels.retain(|id, _| seen.contains(id));
}

fn build_volumetric_uniform(
    params: &LiveSceneParams,
    scene_u: &SceneUniform,
    vol_extent: vk::Extent2D,
    frame_counter: u64,
    cloud_time_secs: f32,
    reactor_vels: &HashMap<u64, [f32; 3]>,
    wake_holes: &[SmokeWakeHole],
) -> VolumetricUniform {
    let vf = &params.volumetric_fog;
    let vc = &params.volumetric_clouds;
    let fog_on = vf.enabled && vf.density > 0.0001;
    let clouds_on = vc.enabled && vc.density > 0.0001;
    let placed_on = params.volumetric_cloud_volumes.iter().any(|v| v.density > 0.0001);
    let enabled = if fog_on || clouds_on || placed_on { 1.0 } else { 0.0 };
    let sun_dir = Vec3::new(scene_u.sun_dir[0], scene_u.sun_dir[1], scene_u.sun_dir[2]).normalize_or_zero();
    let sun_vis_fade = if params.sun_enabled {
        ((sun_dir.y - 0.02) / 0.16).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let shaft = if fog_on {
        vf.shaft_intensity.clamp(0.0, 5.0)
    } else {
        1.0
    };
    let vw = vol_extent.width.max(1) as f32;
    let vh = vol_extent.height.max(1) as f32;
    let (near_p, far_p, is_ortho) = if let Some(cam) = params.active_camera_override {
        let near = cam.near_clip.clamp(0.01, 10.0);
        let far = cam.far_clip.clamp(0.5, 5000.0).max(near + 0.1);
        (near, far, cam.orthographic)
    } else {
        let (near, far, _) = params.editor_clip_planes();
        (near, far, params.is_ortho)
    };

    let base_alt = vc.base_altitude.clamp(-20.0, 120.0);
    let thickness = vc.thickness.clamp(2.0, 80.0);
    let top_alt = base_alt + thickness;
    let cam_pos = Vec3::new(
        scene_u.camera_pos[0],
        scene_u.camera_pos[1],
        scene_u.camera_pos[2],
    );
    let mut cloud_vol_pos_shape = [[0.0f32; 4]; 8];
    let mut cloud_vol_ext_dens = [[0.0f32; 4]; 8];
    let mut cloud_vol_color_scale = [[0.0f32; 4]; 8];
    let mut cloud_vol_params = [[0.0f32; 4]; 8];
    let mut cloud_vol_anim = [[0.0f32, 1.0, 0.0, 1.0]; 8];
    let mut vol_count = 0usize;

    if placed_on {
        let mut vol_candidates: Vec<(f32, &LiveVolumetricCloudVolume)> = params
            .volumetric_cloud_volumes
            .iter()
            .filter(|v| v.density > 0.0001)
            .map(|v| {
                let d2 = (Vec3::from(v.position) - cam_pos).length_squared();
                (d2, v)
            })
            .collect();
        vol_candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, v) in vol_candidates.into_iter().take(8) {
            cloud_vol_pos_shape[vol_count] = [
                v.position[0],
                v.position[1],
                v.position[2],
                if v.shape == 0 { 0.0 } else { 1.0 },
            ];
            cloud_vol_ext_dens[vol_count] = [
                v.extents[0].clamp(0.25, 100.0),
                v.extents[1].clamp(0.25, 100.0),
                v.extents[2].clamp(0.25, 100.0),
                v.density.clamp(0.0, 6.0),
            ];
            cloud_vol_color_scale[vol_count] = [
                v.color[0].clamp(0.0, 1.0),
                v.color[1].clamp(0.0, 1.0),
                v.color[2].clamp(0.0, 1.0),
                v.scale.clamp(0.02, 2.0),
            ];
            cloud_vol_params[vol_count] = [
                v.coverage.clamp(0.05, 0.98),
                v.edge_softness.clamp(0.05, 0.95),
                v.swirl_speed.clamp(0.0, 10.0),
                v.object_interaction.clamp(0.0, 2.0),
            ];
            cloud_vol_anim[vol_count] = [
                v.swirl_phase,
                v.form_progress.clamp(0.0, 1.0),
                params.cloud_wind_vertical_speed[1],
                params.wind_jet_gust_mod.clamp(0.2, 2.5),
            ];
            vol_count += 1;
        }
    }

    let mut cloud_reactors = [[0.0f32; 4]; 8];
    let mut cloud_reactor_vel = [[0.0f32; 4]; 8];
    let mut reactor_count = 0usize;
    let any_react = (clouds_on && vc.object_interaction > 0.001)
        || (0..vol_count).any(|i| cloud_vol_params[i][3] > 0.001);

    if any_react {
        let mut candidates: Vec<(f32, [f32; 4], [f32; 4])> = Vec::new();
        for obj in &params.objects {
            if obj.is_fully_transparent() {
                continue;
            }
            if obj.shape == PrimitiveShape::Plane && obj.mesh_path.is_none() {
                continue;
            }
            if obj
                .mesh_path
                .as_deref()
                .is_some_and(|p| p.starts_with("__water"))
            {
                continue;
            }
            let (pos, scale) = live_object_world_pos_and_scale(obj);
            let horiz = scale[0].max(scale[2]);
            if scale[1] <= 1.25 && horiz >= 8.0 && horiz >= scale[1] * 4.0 {
                continue;
            }
            let rad = (0.5 * horiz.max(scale[1])).clamp(0.25, 22.0);
            let slab_margin = rad * 2.6 + 2.0;
            let near_slab = clouds_on
                && vc.object_interaction > 0.001
                && pos[1] + slab_margin >= base_alt
                && pos[1] - slab_margin <= top_alt;
            let near_vol = (0..vol_count).any(|i| {
                let vp = cloud_vol_pos_shape[i];
                let ve = cloud_vol_ext_dens[i];
                let m = rad * 2.2 + 1.5;
                (pos[0] - vp[0]).abs() <= ve[0] + m
                    && (pos[1] - vp[1]).abs() <= ve[1] + m
                    && (pos[2] - vp[2]).abs() <= ve[2] + m
            });
            if !near_slab && !near_vol {
                continue;
            }
            let dist_sq = (Vec3::from(pos) - cam_pos).length_squared();
            let v = reactor_vels.get(&obj.id).copied().unwrap_or([0.0, 0.0, 0.0]);
            candidates.push((dist_sq, [pos[0], pos[1], pos[2], rad], [v[0], v[1], v[2], 1.35]));
        }
        candidates.sort_by(|a, b| a.0.total_cmp(&b.0));
        let obj_slots = if wake_holes.is_empty() { 8 } else { 4 };
        for (_, r_pack, v_pack) in candidates.into_iter().take(obj_slots) {
            cloud_reactors[reactor_count] = r_pack;
            cloud_reactor_vel[reactor_count] = v_pack;
            reactor_count += 1;
        }
        for hole in wake_holes.iter().rev() {
            if reactor_count >= 8 {
                break;
            }
            let t = (hole.age / hole.max_age.max(0.1)).clamp(0.0, 1.0);
            let heal_u = ((t - 0.18) / 0.82).clamp(0.0, 1.0);
            let smooth_heal = heal_u * heal_u * (3.0 - 2.0 * heal_u);
            let strength = (1.0 - smooth_heal) * 1.25;
            if strength <= 0.02 {
                continue;
            }
            let eff_rad = hole.radius * (1.0 - 0.52 * t);
            cloud_reactors[reactor_count] = [hole.pos[0], hole.pos[1], hole.pos[2], eff_rad];
            cloud_reactor_vel[reactor_count] = [0.0, 0.0, 0.0, strength];
            reactor_count += 1;
        }
    }

    let wx = params.cloud_wind_dir[0];
    let wz = params.cloud_wind_dir[1];
    let wlen_sq = wx * wx + wz * wz;
    let wd_norm = if wlen_sq > 1e-5 {
        let inv = 1.0 / wlen_sq.sqrt();
        [wx * inv, wz * inv]
    } else {
        [0.96, 0.28]
    };

    VolumetricUniform {
        inv_view_proj: scene_u.inv_view_proj,
        light_view_proj: scene_u.light_view_proj,
        camera_pos_steps: [
            scene_u.camera_pos[0],
            scene_u.camera_pos[1],
            scene_u.camera_pos[2],
            vf.step_count() as f32,
        ],
        sun_dir_density: [
            sun_dir.x,
            sun_dir.y,
            sun_dir.z,
            if fog_on { vf.density.clamp(0.0, 0.5) } else { 0.0 },
        ],
        sun_color_g: [
            scene_u.sun_color[0],
            scene_u.sun_color[1],
            scene_u.sun_color[2],
            vf.anisotropy.clamp(-0.85, 0.92),
        ],
        fog_color_maxdist: {
            let sky_dc = Vec3::new(
                scene_u.sh_irradiance[0][0],
                scene_u.sh_irradiance[0][1],
                scene_u.sh_irradiance[0][2],
            ) * (0.2820948 * 0.62);
            let sky_amb = sky_dc.clamp(Vec3::splat(0.015), Vec3::splat(2.5));
            [
                vf.color[0].clamp(0.0, 1.0) * sky_amb.x,
                vf.color[1].clamp(0.0, 1.0) * sky_amb.y,
                vf.color[2].clamp(0.0, 1.0) * sky_amb.z,
                vf.max_distance.clamp(4.0, 200.0),
            ]
        },
        height_params: [
            enabled,
            vf.height_falloff.clamp(0.0, 2.0),
            0.0,
            sun_vis_fade,
        ],
        vol_texel_size: [1.0 / vw, 1.0 / vh, vw, vh],
        near_far_ortho: [
            near_p,
            far_p,
            if is_ortho { 1.0 } else { 0.0 },
            (frame_counter & 63) as f32,
        ],
        cloud_params_a: [
            if clouds_on { 1.0 } else { 0.0 },
            vc.coverage.clamp(0.05, 0.98),
            vc.density.clamp(0.0, 3.0),
            base_alt,
        ],
        cloud_params_b: [
            thickness,
            vc.scale.clamp(0.01, 0.25),
            vc.wind_speed.clamp(0.0, 20.0),
            cloud_time_secs,
        ],
        cloud_params_c: [
            vc.object_interaction.clamp(0.0, 2.0),
            vc.silver_lining.clamp(0.0, 1.5),
            wd_norm[0],
            wd_norm[1],
        ],
        cloud_color_count: [
            vc.color[0].clamp(0.0, 1.0),
            vc.color[1].clamp(0.0, 1.0),
            vc.color[2].clamp(0.0, 1.0),
            reactor_count as f32,
        ],
        cloud_reactors,
        cloud_reactor_vel,
        cloud_volume_count: [
            vol_count as f32,
            if clouds_on && vf.cloud_god_rays {
                vf.cloud_god_ray_strength.clamp(0.0, 2.5)
            } else {
                0.0
            },
            shaft,
            0.0,
        ],
        cloud_vol_pos_shape,
        cloud_vol_ext_dens,
        cloud_vol_color_scale,
        cloud_vol_params,
        cloud_drift_phase: params.cloud_drift_phase,
        wind_jet_pos_force: params.wind_jet_pos_force,
        wind_jet_dir_carve: params.wind_jet_dir_carve,
        wind_jet_box_extents: params.wind_jet_box_extents,
        wind_jet_inv_rot: params.wind_jet_inv_rot,
        cloud_vol_anim,
        csm_view_proj: scene_u.csm_view_proj,
        csm_splits: scene_u.csm_splits,
        csm_depth_bias: {
            let mut biases = [0.001f32; 4];
            for ci in 0..4 {
                // Reverse-Z ortho projection maps depth span linearly to [0, 1];
                // extract ortho_depth = 1 / |row2(vp)| so bias is normalized to Reverse-Z NDC.
                let vp = scene_u.csm_view_proj[ci];
                let z_scale = (vp[0][2] * vp[0][2] + vp[1][2] * vp[1][2] + vp[2][2] * vp[2][2]).sqrt();
                let ortho_depth = if z_scale > 1e-6 { 1.0 / z_scale } else { 100.0 };
                biases[ci] = (1.5 * scene_u.csm_texel_sizes[ci] / ortho_depth.max(1.0)).clamp(0.0001, 0.02);
            }
            biases
        },
        camera_forward: scene_u.camera_forward,
    }
}

fn build_postfx_uniform(
    params: &LiveSceneParams,
    extent: vk::Extent2D,
    viewport_3d: Option<(vk::Viewport, vk::Rect2D)>,
    surface_format: vk::Format,
    frame_counter: u64,
    camera_velocity: [f32; 4],
) -> PostFxUniform {
    let w = extent.width.max(1) as f32;
    let h = extent.height.max(1) as f32;
    let viewport_uv_min_max = match viewport_3d {
        Some((vp, _)) => {
            let u0 = (vp.x / w).clamp(0.0, 1.0);
            let v0 = (vp.y / h).clamp(0.0, 1.0);
            let u1 = ((vp.x + vp.width) / w).clamp(u0, 1.0);
            let v1 = ((vp.y + vp.height) / h).clamp(v0, 1.0);
            [u0, v0, u1, v1]
        }
        None => [0.0, 0.0, 1.0, 1.0],
    };
    let (near_plane, far_plane, is_ortho) = if let Some(cam) = params.active_camera_override {
        let near = cam.near_clip.clamp(0.01, 10.0);
        let far = cam.far_clip.clamp(0.5, 5000.0).max(near + 0.1);
        (near, far, if cam.orthographic { 1.0 } else { 0.0 })
    } else {
        let (near, far, _) = params.editor_clip_planes();
        (near, far, if params.is_ortho { 1.0 } else { 0.0 })
    };
    let frame_t = (frame_counter % 1024) as f32 * 0.016;
    PostFxUniform {
        post_params_a: [
            params.tonemap_mode as f32,
            params.pp_exposure.clamp(0.1, 3.0),
            params.contrast.clamp(0.4, 2.0),
            params.saturation.clamp(0.0, 2.5),
        ],
        post_params_b: [
            params.vignette_intensity.clamp(0.0, 1.0),
            params.vignette_smoothness.clamp(0.05, 1.0),
            if params.bloom_intensity > 0.005 {
                params.bloom_intensity.clamp(0.0, 2.5)
            } else {
                0.0
            },
            params.bloom_threshold.clamp(0.1, 4.0),
        ],
        post_params_c: [
            params.ao_intensity.clamp(0.0, 2.0),
            params.grain_intensity.clamp(0.0, 1.0),
            params.temperature.clamp(-1.0, 1.0),
            params.tint.clamp(-1.0, 1.0),
        ],
        post_params_d: [
            params.chromatic_intensity.clamp(0.0, 1.0),
            params.sharpen_strength.clamp(0.0, 1.0),
            if is_srgb_format(surface_format) { 1.0 } else { 0.0 },
            frame_t,
        ],
        post_params_e: [
            params.dof_focus_dist.clamp(0.5, 200.0),
            params.dof_aperture.clamp(0.0, 2.0),
            params.motion_blur_intensity.clamp(0.0, 1.0),
            params.motion_blur_shutter.clamp(0.05, 1.0),
        ],
        camera_velocity: [
            camera_velocity[0],
            camera_velocity[1],
            camera_velocity[2],
            is_ortho,
        ],
        viewport_uv_min_max,
        texel_size: [1.0 / w, 1.0 / h],
        near_plane,
        far_plane,
        pre_transform_mat: [1.0, 0.0, 0.0, 1.0],
        gi_params_a: [
            params.gi_intensity.clamp(0.0, 4.0),
            params.gi_radius.clamp(0.5, 20.0),
            (params.gi_ray_steps.clamp(4, 16)) as f32,
            params.gi_bounce_saturation.clamp(0.0, 2.5),
        ],
        gi_params_b: {
            let (vp_w, vp_h) = match viewport_3d {
                Some((vp, _)) => (vp.width.max(1.0), vp.height.max(1.0)),
                None => (w, h),
            };
            let asp = (vp_w / vp_h).max(1e-4);
            let (px, py) = if let Some(cam) = params.active_camera_override {
                if cam.orthographic {
                    let hh = cam.ortho_size.clamp(0.1, 200.0);
                    (hh * asp, hh)
                } else {
                    let ty = (cam.fov_deg.clamp(20.0, 120.0).to_radians() * 0.5).tan();
                    (ty * asp, ty)
                }
            } else if params.is_ortho {
                let hh = (params.camera_fov_deg * 0.1).clamp(0.5, 100.0);
                (hh * asp, hh)
            } else {
                let ty = (params.camera_fov_deg.clamp(20.0, 120.0).to_radians() * 0.5).tan();
                (ty * asp, ty)
            };
            [
                params.gi_specular_intensity.clamp(0.0, 2.0),
                params.gi_sky_fallback.clamp(0.0, 2.0),
                px,
                py,
            ]
        },
        lens_params: [
            params.lens_distortion.clamp(-0.65, 0.85),
            params.chroma_start_offset.clamp(0.0, 0.95),
            params.vignette_roundness.clamp(0.0, 1.0),
            params.grain_size.clamp(0.5, 4.0),
        ],
        flare_params: [
            params.flare_intensity.clamp(0.0, 2.5),
            params.flare_threshold.clamp(0.1, 5.0),
            params.dof_max_blur.clamp(1.0, 16.0),
            params.vibrance.clamp(-1.0, 1.0),
        ],
        grade_gamma: [
            params.grade_gamma[0].clamp(0.2, 3.0),
            params.grade_gamma[1].clamp(0.2, 3.0),
            params.grade_gamma[2].clamp(0.2, 3.0),
            params.grade_shadows.clamp(-1.0, 1.0),
        ],
        grade_gain: [
            params.grade_gain[0].clamp(0.0, 4.0),
            params.grade_gain[1].clamp(0.0, 4.0),
            params.grade_gain[2].clamp(0.0, 4.0),
            params.grade_midtones.clamp(-1.0, 1.0),
        ],
        grade_offset: [
            params.grade_offset[0].clamp(-0.5, 0.5),
            params.grade_offset[1].clamp(-0.5, 0.5),
            params.grade_offset[2].clamp(-0.5, 0.5),
            params.grade_highlights.clamp(-1.0, 1.0),
        ],
        aces_params: [
            params.aces_slope.clamp(0.2, 2.0),
            params.aces_toe.clamp(0.1, 1.5),
            params.aces_shoulder.clamp(0.05, 1.5),
            params.aces_black_clip.clamp(0.0, 0.5),
        ],
        aces_vig_extra: [
            params.aces_white_clip.clamp(0.0, 0.5),
            params.vignette_color[0].clamp(0.0, 1.0),
            params.vignette_color[1].clamp(0.0, 1.0),
            params.vignette_color[2].clamp(0.0, 1.0),
        ],
    }
}

fn build_ao_uniform(
    params: &LiveSceneParams,
    hdr_extent: vk::Extent2D,
    ao_extent: vk::Extent2D,
    viewport_3d: Option<(vk::Viewport, vk::Rect2D)>,
) -> AoUniform {
    let w = hdr_extent.width.max(1) as f32;
    let h = hdr_extent.height.max(1) as f32;
    let (vp_w, vp_h) = match viewport_3d {
        Some((vp, _)) => (vp.width.max(1.0), vp.height.max(1.0)),
        None => (w, h),
    };
    let aspect = (vp_w / vp_h).max(1e-4);
    let (near_p, far_p, proj_x, proj_y, is_ortho) = if let Some(cam) = params.active_camera_override
    {
        let near = cam.near_clip.clamp(0.01, 10.0);
        let far = cam.far_clip.clamp(0.5, 5000.0).max(near + 0.1);
        if cam.orthographic {
            let half_h = cam.ortho_size.clamp(0.1, 200.0);
            (near, far, half_h * aspect, half_h, 1.0)
        } else {
            let tan_y = (cam.fov_deg.clamp(20.0, 120.0).to_radians() * 0.5).tan();
            (near, far, tan_y * aspect, tan_y, 0.0)
        }
    } else {
        let (near, far, half_h) = params.editor_clip_planes();
        if params.is_ortho {
            (near, far, half_h * aspect, half_h, 1.0)
        } else {
            let tan_y = (params.camera_fov_deg.clamp(20.0, 120.0).to_radians() * 0.5).tan();
            (near, far, tan_y * aspect, tan_y, 0.0)
        }
    };
    let ao_w = ao_extent.width.max(1) as f32;
    let ao_h = ao_extent.height.max(1) as f32;
    let radius = params.ao_radius.clamp(0.1, 3.0);
    let bias = params.ao_bias.clamp(0.0, 0.25);
    let power = params.ao_power.clamp(0.25, 4.0);
    AoUniform {
        viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
        texel_size: [1.0 / w, 1.0 / h],
        ao_texel_size: [1.0 / ao_w, 1.0 / ao_h],
        proj_params: [near_p, far_p, proj_x, proj_y],
        ao_params: [radius, bias, power, is_ortho],
        tuning_params: [24.0, 0.0025, 0.035, 1.0 / (radius * radius)],
    }
}

fn should_use_object_batches(params: &LiveSceneParams) -> bool {
    params.object_materials.values().any(|mat| {
        mat.albedo_tex_path.is_some()
            || mat.emission_tex_path.is_some()
            || mat.normal_path.is_some()
            || mat.orm_path.is_some()
            || mat.ao_path.is_some()
            || mat.metallic_path.is_some()
            || mat.roughness_path.is_some()
            || mat.metallic_channel != 2
            || mat.roughness_channel != 1
            || mat.has_packed_ao
            || (mat.ao_strength - 1.0).abs() > 1e-4
            || mat.emission_strength > 0.0
            || mat.alpha_mode != 0
            || mat.double_sided
            || mat.cull_mode != MaterialCullMode::Back
            || (mat.opacity - 1.0).abs() > 1e-4
            || mat.texture_wrap_u != SamplerWrap::Repeat
            || mat.texture_wrap_v != SamplerWrap::Repeat
            || mat.texture_filter != SamplerFilter::Linear
            || (mat.uv_scale[0] - 1.0).abs() > 1e-4
            || (mat.uv_scale[1] - 1.0).abs() > 1e-4
            || mat.uv_offset[0].abs() > 1e-4
            || mat.uv_offset[1].abs() > 1e-4
            || (mat.normal_scale - 1.0).abs() > 1e-4
            || (mat.specular - 0.5).abs() > 1e-4
            || mat.unshaded
            || mat.vertex_color_use_as_albedo
            || (mat.lod_bias - 1.0).abs() > 1e-4
            || mat.clearcoat > 1e-4
            || mat.subsurface > 1e-4
            || mat.transmission > 1e-4
            || mat.anisotropy.abs() > 1e-4
            || mat.foliage_wind_sway > 1e-4
            || mat.detail_strength > 1e-4
    }) || !params.object_overlay_materials.is_empty()
}

#[cfg(test)]
fn is_object_highlighted(params: &LiveSceneParams, object_id: u64) -> bool {
    params.highlight_selected && params.selected_ids.contains(&object_id)
}

fn should_use_compact_bloom(bloom_quality: u8, _quirks: &DeviceQuirks) -> bool {
    bloom_quality <= 1
}



fn build_bloom_pass_ubo_bytes(
    params: &LiveSceneParams,
    extent: vk::Extent2D,
    bloom_extents: &[vk::Extent2D; BLOOM_MIP_COUNT],
    viewport_uv_min_max: [f32; 4],
    _compact_bloom: bool,
) -> [u8; BLOOM_PASS_SLOTS * BLOOM_UBO_STRIDE] {
    let mut buf = [0u8; BLOOM_PASS_SLOTS * BLOOM_UBO_STRIDE];
    let threshold = params.bloom_threshold.clamp(0.1, 4.0);
    let knee = match params.bloom_quality {
        0 => 0.45_f32,
        2 => 0.65_f32,
        _ => 0.55_f32,
    };
    let radius_mul = match params.bloom_quality {
        0 => 0.9_f32,
        2 => 1.15_f32,
        _ => 1.0_f32,
    };
    let radius = (params.bloom_radius.clamp(0.5, 2.5) * radius_mul).clamp(0.5, 2.5);
    let mut passes = [BloomPassUniform::default(); BLOOM_PASS_SLOTS];

    passes[0] = BloomPassUniform {
        src_texel_size: [1.0 / extent.width.max(1) as f32, 1.0 / extent.height.max(1) as f32],
        threshold,
        knee,
        viewport_uv_min_max,
        pass_flags: [1.0, radius, 0.0, 0.0],
    };
    for m in 1..BLOOM_MIP_COUNT {
        let src_ext = bloom_extents[m - 1];
        passes[m] = BloomPassUniform {
            src_texel_size: [1.0 / src_ext.width.max(1) as f32, 1.0 / src_ext.height.max(1) as f32],
            threshold,
            knee,
            viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
            pass_flags: [0.0, radius, 0.0, 0.0],
        };
    }
    let compact_flag = if params.bloom_quality <= 1 { 1.0 } else { 0.0 };
    for step in 0..BLOOM_UP_COUNT {
        let src_mip = (BLOOM_MIP_COUNT - 1) - step;
        let src_ext = bloom_extents[src_mip];
        passes[BLOOM_MIP_COUNT + step] = BloomPassUniform {
            src_texel_size: [1.0 / src_ext.width.max(1) as f32, 1.0 / src_ext.height.max(1) as f32],
            threshold,
            knee,
            viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
            pass_flags: [0.0, radius, compact_flag, 0.0],
        };
    }
    let compact_src_ext = bloom_extents[BLOOM_MIP_COUNT - 2];
    passes[BLOOM_MIP_COUNT + BLOOM_UP_COUNT] = BloomPassUniform {
        src_texel_size: [
            1.0 / compact_src_ext.width.max(1) as f32,
            1.0 / compact_src_ext.height.max(1) as f32,
        ],
        threshold,
        knee,
        viewport_uv_min_max: [0.0, 0.0, 1.0, 1.0],
        pass_flags: [0.0, radius, compact_flag, 0.0],
    };

    let elem_size = std::mem::size_of::<BloomPassUniform>();
    for (slot, item) in passes.iter().enumerate() {
        let bytes = unsafe {
            std::slice::from_raw_parts(item as *const BloomPassUniform as *const u8, elem_size)
        };
        let off = slot * BLOOM_UBO_STRIDE;
        buf[off..off + elem_size].copy_from_slice(bytes);
    }
    buf
}

#[allow(clippy::too_many_arguments)]
fn update_multipass_descriptor_sets(
    device: &ash::Device,
    bloom_down_sets: &[[vk::DescriptorSet; BLOOM_MIP_COUNT]; FRAMES_IN_FLIGHT],
    bloom_up_sets: &[[vk::DescriptorSet; BLOOM_UP_SET_COUNT]; FRAMES_IN_FLIGHT],
    gtao_sets: &[vk::DescriptorSet; FRAMES_IN_FLIGHT],
    ao_blur_sets: &[vk::DescriptorSet; FRAMES_IN_FLIGHT],
    vol_march_sets: &[vk::DescriptorSet; FRAMES_IN_FLIGHT],
    vol_blur_sets: &[vk::DescriptorSet; FRAMES_IN_FLIGHT],
    postfx_sets: &[vk::DescriptorSet; FRAMES_IN_FLIGHT],
    hdr_view: vk::ImageView,
    depth_view: vk::ImageView,
    bloom_imgs: &[ImageAlloc; BLOOM_MIP_COUNT],
    bloom_up_imgs: &[ImageAlloc; BLOOM_UP_COUNT],
    ao_raw_view: vk::ImageView,
    ao_blur_view: vk::ImageView,
    vol_raw_view: vk::ImageView,
    vol_blur_view: vk::ImageView,
    sampler: vk::Sampler,
    bloom_ubos: &[BufferAlloc; FRAMES_IN_FLIGHT],
    ao_ubos: &[BufferAlloc; FRAMES_IN_FLIGHT],
    postfx_ubos: &[BufferAlloc; FRAMES_IN_FLIGHT],
    volumetric_ubos: &[BufferAlloc; FRAMES_IN_FLIGHT],
    shadow_view: vk::ImageView,
    shadow_sampler: vk::Sampler,
    vol_noise_view: vk::ImageView,
    vol_noise_sampler: vk::Sampler,
    compact_bloom: bool,
) {
    let smp_info = [vk::DescriptorImageInfo::default().sampler(sampler)];
    let shadow_smp_info = [vk::DescriptorImageInfo::default().sampler(shadow_sampler)];
    let vol_noise_smp_info = [vk::DescriptorImageInfo::default().sampler(vol_noise_sampler)];
    let vol_noise_img_info = [vk::DescriptorImageInfo::default()
        .image_view(vol_noise_view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let shadow_img_info = [vk::DescriptorImageInfo::default()
        .image_view(shadow_view)
        .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let hdr_info = [vk::DescriptorImageInfo::default()
        .image_view(hdr_view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let depth_info = [vk::DescriptorImageInfo::default()
        .image_view(depth_view)
        .image_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let bloom_infos: [[vk::DescriptorImageInfo; 1]; BLOOM_MIP_COUNT] = std::array::from_fn(|m| {
        [vk::DescriptorImageInfo::default()
            .image_view(bloom_imgs[m].view)
            .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]
    });
    let bloom_up_infos: [[vk::DescriptorImageInfo; 1]; BLOOM_UP_COUNT] =
        std::array::from_fn(|m| {
            [vk::DescriptorImageInfo::default()
                .image_view(bloom_up_imgs[m].view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)]
        });
    let ao_raw_info = [vk::DescriptorImageInfo::default()
        .image_view(ao_raw_view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let ao_blur_info = [vk::DescriptorImageInfo::default()
        .image_view(ao_blur_view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let vol_raw_info = [vk::DescriptorImageInfo::default()
        .image_view(vol_raw_view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let vol_blur_info = [vk::DescriptorImageInfo::default()
        .image_view(vol_blur_view)
        .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];

    for i in 0..FRAMES_IN_FLIGHT {
        let postfx_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(postfx_ubos[i].buffer)
            .offset(0)
            .range(std::mem::size_of::<PostFxUniform>() as u64)];
        let vol_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(volumetric_ubos[i].buffer)
            .offset(0)
            .range(std::mem::size_of::<VolumetricUniform>() as u64)];
        let ao_ubo_info = [vk::DescriptorBufferInfo::default()
            .buffer(ao_ubos[i].buffer)
            .offset(0)
            .range(std::mem::size_of::<AoUniform>() as u64)];

        let core_writes = [
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&hdr_info),
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&smp_info),
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_info),
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&postfx_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&bloom_up_infos[0]),
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&ao_blur_info),
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(6)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&vol_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(postfx_sets[i])
                .dst_binding(7)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&vol_blur_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_march_sets[i])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_march_sets[i])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&vol_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_march_sets[i])
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&shadow_img_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_march_sets[i])
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&shadow_smp_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_march_sets[i])
                .dst_binding(4)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&vol_noise_img_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_march_sets[i])
                .dst_binding(5)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&vol_noise_smp_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_blur_sets[i])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&vol_raw_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_blur_sets[i])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .image_info(&smp_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_blur_sets[i])
                .dst_binding(2)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_info),
            vk::WriteDescriptorSet::default()
                .dst_set(vol_blur_sets[i])
                .dst_binding(3)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&vol_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gtao_sets[i])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&depth_info),
            vk::WriteDescriptorSet::default()
                .dst_set(gtao_sets[i])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&ao_ubo_info),
            vk::WriteDescriptorSet::default()
                .dst_set(ao_blur_sets[i])
                .dst_binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .image_info(&ao_raw_info),
            vk::WriteDescriptorSet::default()
                .dst_set(ao_blur_sets[i])
                .dst_binding(1)
                .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                .buffer_info(&ao_ubo_info),
        ];
        unsafe { device.update_descriptor_sets(&core_writes, &[]) };

        for m in 0..BLOOM_MIP_COUNT {
            let src_img = if m == 0 { &hdr_info } else { &bloom_infos[m - 1] };
            let ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(bloom_ubos[i].buffer)
                .offset((m * BLOOM_UBO_STRIDE) as u64)
                .range(std::mem::size_of::<BloomPassUniform>() as u64)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(bloom_down_sets[i][m])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(src_img),
                vk::WriteDescriptorSet::default()
                    .dst_set(bloom_down_sets[i][m])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(bloom_down_sets[i][m])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&ubo_info),
            ];
            unsafe { device.update_descriptor_sets(&writes, &[]) };
        }

        let _ = compact_bloom;
        for step in 0..BLOOM_UP_SET_COUNT {
            let (dst_mip, src_info) = if step == BLOOM_UP_COUNT {
                (1usize, &bloom_infos[BLOOM_MIP_COUNT - 2])
            } else {
                let d = (BLOOM_MIP_COUNT - 2) - step;
                let s = if step == 0 {
                    &bloom_infos[BLOOM_MIP_COUNT - 1]
                } else {
                    &bloom_up_infos[d + 1]
                };
                (d, s)
            };
            let base_info = &bloom_infos[dst_mip];
            let slot = BLOOM_MIP_COUNT + step;
            let ubo_info = [vk::DescriptorBufferInfo::default()
                .buffer(bloom_ubos[i].buffer)
                .offset((slot * BLOOM_UBO_STRIDE) as u64)
                .range(std::mem::size_of::<BloomPassUniform>() as u64)];
            let writes = [
                vk::WriteDescriptorSet::default()
                    .dst_set(bloom_up_sets[i][step])
                    .dst_binding(0)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(src_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(bloom_up_sets[i][step])
                    .dst_binding(1)
                    .descriptor_type(vk::DescriptorType::SAMPLER)
                    .image_info(&smp_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(bloom_up_sets[i][step])
                    .dst_binding(2)
                    .descriptor_type(vk::DescriptorType::UNIFORM_BUFFER)
                    .buffer_info(&ubo_info),
                vk::WriteDescriptorSet::default()
                    .dst_set(bloom_up_sets[i][step])
                    .dst_binding(3)
                    .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                    .image_info(base_info),
            ];
            unsafe { device.update_descriptor_sets(&writes, &[]) };
        }
    }
}

type BloomPyramidBundle = (
    [ImageAlloc; BLOOM_MIP_COUNT],
    [ImageAlloc; BLOOM_UP_COUNT],
    [vk::Extent2D; BLOOM_MIP_COUNT],
    [vk::Framebuffer; BLOOM_MIP_COUNT],
    [vk::Framebuffer; BLOOM_UP_COUNT],
);

fn create_bloom_pyramid_targets(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    bloom_rp: vk::RenderPass,
    hdr_format: vk::Format,
    extent: vk::Extent2D,
) -> Result<BloomPyramidBundle, RenderError> {
    let mut imgs = Vec::with_capacity(BLOOM_MIP_COUNT);
    let mut up_imgs = Vec::with_capacity(BLOOM_UP_COUNT);
    let mut extents = [vk::Extent2D::default(); BLOOM_MIP_COUNT];
    let mut fbs = [vk::Framebuffer::null(); BLOOM_MIP_COUNT];
    let mut up_fbs = [vk::Framebuffer::null(); BLOOM_UP_COUNT];

    for m in 0..BLOOM_MIP_COUNT {
        let div = 1u32 << (m + 1);
        let w = (extent.width / div).max(1);
        let h = (extent.height / div).max(1);
        let img = create_image(
            instance,
            physical_device,
            device,
            w,
            h,
            hdr_format,
            vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
        )?;
        let fb = create_framebuffer(device, bloom_rp, &[img.view], w, h)?;
        extents[m] = vk::Extent2D {
            width: w,
            height: h,
        };
        fbs[m] = fb;
        imgs.push(img);

        if m < BLOOM_UP_COUNT {
            let up_img = create_image(
                instance,
                physical_device,
                device,
                w,
                h,
                hdr_format,
                vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
                vk::ImageAspectFlags::COLOR,
            )?;
            let up_fb = create_framebuffer(device, bloom_rp, &[up_img.view], w, h)?;
            up_fbs[m] = up_fb;
            up_imgs.push(up_img);
        }
    }

    let img_arr: [ImageAlloc; BLOOM_MIP_COUNT] = imgs
        .try_into()
        .map_err(|_| RenderError::NoSuitableDevice)?;
    let up_img_arr: [ImageAlloc; BLOOM_UP_COUNT] = up_imgs
        .try_into()
        .map_err(|_| RenderError::NoSuitableDevice)?;
    Ok((img_arr, up_img_arr, extents, fbs, up_fbs))
}

fn compute_scaled_extent(hdr_extent: vk::Extent2D, scale: f32) -> vk::Extent2D {
    let s = if scale.is_finite() {
        scale.clamp(0.25, 1.0)
    } else {
        1.0
    };
    vk::Extent2D {
        width: ((hdr_extent.width.max(1) as f32 * s).round() as u32).max(1),
        height: ((hdr_extent.height.max(1) as f32 * s).round() as u32).max(1),
    }
}

fn compute_volumetric_extent(hdr_extent: vk::Extent2D, resolution_scale: f32) -> vk::Extent2D {
    compute_scaled_extent(hdr_extent, resolution_scale)
}

fn create_volumetric_targets(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    vol_rp: vk::RenderPass,
    vol_format: vk::Format,
    extent: vk::Extent2D,
) -> Result<(ImageAlloc, ImageAlloc, vk::Extent2D, vk::Framebuffer, vk::Framebuffer), RenderError> {
    let w = extent.width.max(1);
    let h = extent.height.max(1);
    let vol_raw = create_image(
        instance,
        physical_device,
        device,
        w,
        h,
        vol_format,
        vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        vk::ImageAspectFlags::COLOR,
    )?;
    let vol_blur = create_image(
        instance,
        physical_device,
        device,
        w,
        h,
        vol_format,
        vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        vk::ImageAspectFlags::COLOR,
    )?;
    let raw_fb = create_framebuffer(device, vol_rp, &[vol_raw.view], w, h)?;
    let blur_fb = create_framebuffer(device, vol_rp, &[vol_blur.view], w, h)?;
    Ok((
        vol_raw,
        vol_blur,
        vk::Extent2D {
            width: w,
            height: h,
        },
        raw_fb,
        blur_fb,
    ))
}

fn transition_color_images_to_shader_read(
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    color_images: &[vk::Image],
) -> Result<(), RenderError> {
    let cmd = unsafe {
        device
            .allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
            .map_err(RenderError::Vulkan)?[0]
    };
    let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }
        .map_err(RenderError::Vulkan)?;
    let barriers: Vec<vk::ImageMemoryBarrier> = color_images
        .iter()
        .map(|&image| {
            vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
        })
        .collect();
    unsafe {
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(RenderError::Vulkan)?;
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &barriers,
        );
        device
            .end_command_buffer(cmd)
            .map_err(RenderError::Vulkan)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device
            .queue_submit(queue, &submit, fence)
            .map_err(RenderError::Vulkan)?;
        device
            .wait_for_fences(&[fence], true, u64::MAX)
            .map_err(RenderError::Vulkan)?;
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn create_ao_targets(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    ao_rp: vk::RenderPass,
    ao_format: vk::Format,
    extent: vk::Extent2D,
) -> Result<
    (
        ImageAlloc,
        ImageAlloc,
        vk::Extent2D,
        vk::Framebuffer,
        vk::Framebuffer,
    ),
    RenderError,
> {
    let w = extent.width.max(1);
    let h = extent.height.max(1);
    let ao_raw = create_image(
        instance,
        physical_device,
        device,
        w,
        h,
        ao_format,
        vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        vk::ImageAspectFlags::COLOR,
    )?;
    let ao_blur = create_image(
        instance,
        physical_device,
        device,
        w,
        h,
        ao_format,
        vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        vk::ImageAspectFlags::COLOR,
    )?;
    let raw_fb = create_framebuffer(device, ao_rp, &[ao_raw.view], w, h)?;
    let blur_fb = create_framebuffer(device, ao_rp, &[ao_blur.view], w, h)?;
    Ok((
        ao_raw,
        ao_blur,
        vk::Extent2D {
            width: w,
            height: h,
        },
        raw_fb,
        blur_fb,
    ))
}

fn transition_offscreen_images_initial(
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    color_images: &[vk::Image],
    depth_image: vk::Image,
    depth_format: vk::Format,
) -> Result<(), RenderError> {
    let cmd = unsafe {
        device
            .allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
            .map_err(RenderError::Vulkan)?[0]
    };
    let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }
        .map_err(RenderError::Vulkan)?;
    let mut barriers: Vec<vk::ImageMemoryBarrier> = color_images
        .iter()
        .map(|&image| {
            vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::SHADER_READ)
        })
        .collect();
    barriers.push(
        vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(depth_image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: depth_aspect_for_format(depth_format),
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    );
    unsafe {
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(RenderError::Vulkan)?;
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &barriers,
        );
        device
            .end_command_buffer(cmd)
            .map_err(RenderError::Vulkan)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device
            .queue_submit(queue, &submit, fence)
            .map_err(RenderError::Vulkan)?;
        device
            .wait_for_fences(&[fence], true, u64::MAX)
            .map_err(RenderError::Vulkan)?;
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn create_offscreen_scene_target(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    scene_rp_discard: vk::RenderPass,
    scene_rp_store: vk::RenderPass,
    hdr_format: vk::Format,
    depth_format: vk::Format,
    extent: vk::Extent2D,
) -> Result<(ImageAlloc, ImageAlloc, ImageAlloc, vk::Framebuffer, vk::Framebuffer), RenderError> {
    let w = extent.width.max(1);
    let h = extent.height.max(1);
    let hdr_color = create_image(
        instance,
        physical_device,
        device,
        w,
        h,
        hdr_format,
        vk::ImageUsageFlags::COLOR_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        vk::ImageAspectFlags::COLOR,
    )?;
    let hdr_depth = create_image(
        instance,
        physical_device,
        device,
        w,
        h,
        depth_format,
        vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED,
        vk::ImageAspectFlags::DEPTH,
    )?;
    let hdr_depth_transient = create_image_with_memory_props(
        instance,
        physical_device,
        device,
        w,
        h,
        depth_format,
        vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::TRANSIENT_ATTACHMENT,
        vk::ImageAspectFlags::DEPTH,
        vk::MemoryPropertyFlags::DEVICE_LOCAL | vk::MemoryPropertyFlags::LAZILY_ALLOCATED,
    )?;
    let fb_discard = create_framebuffer(
        device,
        scene_rp_discard,
        &[hdr_color.view, hdr_depth_transient.view],
        w,
        h,
    )?;
    let fb_store = create_framebuffer(
        device,
        scene_rp_store,
        &[hdr_color.view, hdr_depth.view],
        w,
        h,
    )?;
    Ok((hdr_color, hdr_depth, hdr_depth_transient, fb_discard, fb_store))
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn create_swapchain_bundle(
    surface_loader: &ash::khr::surface::Instance,
    swapchain_loader: &ash::khr::swapchain::Device,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    surface: vk::SurfaceKHR,
    surface_format: vk::SurfaceFormatKHR,
    swapchain_rp: vk::RenderPass,
    width: u32,
    height: u32,
    old_swapchain: vk::SwapchainKHR,
    vsync_mailbox: bool,
) -> Result<
    (
        vk::SwapchainKHR,
        vk::Extent2D,
        vk::Extent2D,
        vk::SurfaceTransformFlagsKHR,
        Vec<vk::ImageView>,
        Vec<vk::Framebuffer>,
        Vec<vk::Semaphore>,
    ),
    RenderError,
> {
    let caps = unsafe {
        surface_loader.get_physical_device_surface_capabilities(physical_device, surface)
    }
    .map_err(RenderError::Vulkan)?;

    let pre_transform = pick_pre_transform_for_live(&caps);
    let logical_extent = if caps.current_extent.width != u32::MAX {
        caps.current_extent
    } else {
        vk::Extent2D {
            width: width.clamp(caps.min_image_extent.width, caps.max_image_extent.width),
            height: height.clamp(caps.min_image_extent.height, caps.max_image_extent.height),
        }
    };
    let physical_extent = pre_transform_physical_extent(logical_extent, pre_transform, &caps);

    let image_count = (caps.min_image_count + 1).min(if caps.max_image_count == 0 {
        u32::MAX
    } else {
        caps.max_image_count
    });

    let composite_alpha = if caps
        .supported_composite_alpha
        .contains(vk::CompositeAlphaFlagsKHR::OPAQUE)
    {
        vk::CompositeAlphaFlagsKHR::OPAQUE
    } else {
        vk::CompositeAlphaFlagsKHR::INHERIT
    };

    let present_modes = unsafe {
        surface_loader.get_physical_device_surface_present_modes(physical_device, surface)
    }
    .unwrap_or_default();
    let present_mode = if vsync_mailbox {
        select_present_mode(&present_modes)
    } else {
        select_present_mode_mobile(&present_modes)
    };

    let swapchain_ci = vk::SwapchainCreateInfoKHR::default()
        .surface(surface)
        .min_image_count(image_count)
        .image_format(surface_format.format)
        .image_color_space(surface_format.color_space)
        .image_extent(physical_extent)
        .image_array_layers(1)
        .image_usage(vk::ImageUsageFlags::COLOR_ATTACHMENT)
        .image_sharing_mode(vk::SharingMode::EXCLUSIVE)
        .pre_transform(pre_transform)
        .composite_alpha(composite_alpha)
        .present_mode(present_mode)
        .clipped(true)
        .old_swapchain(old_swapchain);

    let swapchain = unsafe { swapchain_loader.create_swapchain(&swapchain_ci, None) }
        .map_err(RenderError::Vulkan)?;
    let images = unsafe { swapchain_loader.get_swapchain_images(swapchain) }
        .map_err(RenderError::Vulkan)?;

    let mut image_views = Vec::with_capacity(images.len());
    for img in &images {
        let view_ci = vk::ImageViewCreateInfo::default()
            .image(*img)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(surface_format.format)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });
        let view = unsafe { device.create_image_view(&view_ci, None) }
            .map_err(RenderError::Vulkan)?;
        image_views.push(view);
    }

    let mut framebuffers = Vec::with_capacity(image_views.len());
    for &view in &image_views {
        let fb = create_framebuffer(
            device,
            swapchain_rp,
            &[view],
            physical_extent.width.max(1),
            physical_extent.height.max(1),
        )?;
        framebuffers.push(fb);
    }

    let sem_ci = vk::SemaphoreCreateInfo::default();
    let mut render_finished = Vec::with_capacity(images.len());
    for _ in 0..images.len() {
        render_finished.push(
            unsafe { device.create_semaphore(&sem_ci, None) }.map_err(RenderError::Vulkan)?,
        );
    }

    Ok((
        swapchain,
        logical_extent,
        physical_extent,
        pre_transform,
        image_views,
        framebuffers,
        render_finished,
    ))
}

fn find_memory_type(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    type_filter: u32,
    properties: vk::MemoryPropertyFlags,
) -> Result<u32, RenderError> {
    let mem_props = unsafe { instance.get_physical_device_memory_properties(physical_device) };
    let forbid_lazy = !properties.contains(vk::MemoryPropertyFlags::LAZILY_ALLOCATED);
    let preferred = properties | vk::MemoryPropertyFlags::DEVICE_LOCAL;
    for i in 0..mem_props.memory_type_count {
        let supported = (type_filter & (1 << i)) != 0;
        let flags = mem_props.memory_types[i as usize].property_flags;
        if supported
            && flags.contains(preferred)
            && (!forbid_lazy || !flags.contains(vk::MemoryPropertyFlags::LAZILY_ALLOCATED))
        {
            return Ok(i);
        }
    }
    for i in 0..mem_props.memory_type_count {
        let supported = (type_filter & (1 << i)) != 0;
        let flags = mem_props.memory_types[i as usize].property_flags;
        if supported
            && flags.contains(properties)
            && (!forbid_lazy || !flags.contains(vk::MemoryPropertyFlags::LAZILY_ALLOCATED))
        {
            return Ok(i);
        }
    }
    if properties.contains(vk::MemoryPropertyFlags::LAZILY_ALLOCATED) {
        let fallback = properties & !vk::MemoryPropertyFlags::LAZILY_ALLOCATED;
        for i in 0..mem_props.memory_type_count {
            let supported = (type_filter & (1 << i)) != 0;
            let flags = mem_props.memory_types[i as usize].property_flags;
            if supported
                && flags.contains(fallback)
                && !flags.contains(vk::MemoryPropertyFlags::LAZILY_ALLOCATED)
            {
                return Ok(i);
            }
        }
    }
    Err(RenderError::NoSuitableDevice)
}

fn create_buffer(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    size: u64,
    usage: vk::BufferUsageFlags,
    props: vk::MemoryPropertyFlags,
) -> Result<BufferAlloc, RenderError> {
    let info = vk::BufferCreateInfo::default()
        .size(size.max(16))
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE);
    let buffer = unsafe { device.create_buffer(&info, None) }.map_err(RenderError::Vulkan)?;
    let req = unsafe { device.get_buffer_memory_requirements(buffer) };
    let mem_type = match find_memory_type(instance, physical_device, req.memory_type_bits, props) {
        Ok(mt) => mt,
        Err(e) => {
            // SAFETY: `buffer` was just created and is unbound on error.
            unsafe { device.destroy_buffer(buffer, None) };
            return Err(e);
        }
    };
    let host_visible = props.contains(vk::MemoryPropertyFlags::HOST_VISIBLE);
    let sub = match crate::vk_allocator::allocate_for_device(
        device,
        req,
        mem_type,
        crate::vk_allocator::SlabKind::Buffer,
        host_visible,
    ) {
        Ok(s) => s,
        Err(e) => {
            // SAFETY: `buffer` was just created and is unbound on error.
            unsafe { device.destroy_buffer(buffer, None) };
            return Err(RenderError::Vulkan(e));
        }
    };
    // SAFETY: `buffer` and `sub.memory` at `sub.offset` satisfy `req` alignment and size.
    if let Err(e) = unsafe { device.bind_buffer_memory(buffer, sub.memory, sub.offset) } {
        unsafe { device.destroy_buffer(buffer, None) };
        if let Some(tok) = sub.token {
            crate::vk_allocator::free_for_device(device, tok);
        } else {
            if !sub.mapped.is_null() {
                unsafe { device.unmap_memory(sub.memory) };
            }
            unsafe { device.free_memory(sub.memory, None) };
        }
        return Err(RenderError::Vulkan(e));
    }
    Ok(BufferAlloc {
        buffer,
        memory: sub.memory,
        mapped: sub.mapped,
        suballoc: sub.token,
    })
}

fn write_buffer_data<T: Copy>(
    device: &ash::Device,
    alloc: &BufferAlloc,
    data: &[T],
) -> Result<(), RenderError> {
    let byte_len = std::mem::size_of_val(data);
    if byte_len == 0 {
        return Ok(());
    }
    unsafe {
        if !alloc.mapped.is_null() {
            std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, alloc.mapped, byte_len);
        } else {
            let ptr = device
                .map_memory(alloc.memory, 0, byte_len as u64, vk::MemoryMapFlags::empty())
                .map_err(RenderError::Vulkan)?;
            std::ptr::copy_nonoverlapping(data.as_ptr() as *const u8, ptr as *mut u8, byte_len);
            device.unmap_memory(alloc.memory);
        }
    }
    Ok(())
}

fn create_buffer_with_data<T: Copy>(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    data: &[T],
    usage: vk::BufferUsageFlags,
) -> Result<BufferAlloc, RenderError> {
    let byte_len = std::mem::size_of_val(data) as u64;
    let alloc = create_buffer(
        instance,
        physical_device,
        device,
        byte_len,
        usage,
        vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT,
    )?;
    write_buffer_data(device, &alloc, data)?;
    Ok(alloc)
}

#[allow(clippy::too_many_arguments)]
fn create_image_with_memory_props(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    width: u32,
    height: u32,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
    aspect: vk::ImageAspectFlags,
    mem_props: vk::MemoryPropertyFlags,
) -> Result<ImageAlloc, RenderError> {
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width,
            height,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(usage)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = unsafe { device.create_image(&info, None) }.map_err(RenderError::Vulkan)?;
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mem_type = match find_memory_type(instance, physical_device, req.memory_type_bits, mem_props) {
        Ok(mt) => mt,
        Err(e) => {
            // SAFETY: `image` was just created and is unbound on error.
            unsafe { device.destroy_image(image, None) };
            return Err(e);
        }
    };
    let sub = match crate::vk_allocator::allocate_for_device(
        device,
        req,
        mem_type,
        crate::vk_allocator::SlabKind::Image,
        false,
    ) {
        Ok(s) => s,
        Err(e) => {
            unsafe { device.destroy_image(image, None) };
            return Err(RenderError::Vulkan(e));
        }
    };
    // SAFETY: `image` and `sub.memory` at `sub.offset` satisfy `req` alignment and size.
    if let Err(e) = unsafe { device.bind_image_memory(image, sub.memory, sub.offset) } {
        unsafe { device.destroy_image(image, None) };
        if let Some(tok) = sub.token {
            crate::vk_allocator::free_for_device(device, tok);
        } else {
            unsafe { device.free_memory(sub.memory, None) };
        }
        return Err(RenderError::Vulkan(e));
    }
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: aspect,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    let view = match unsafe { device.create_image_view(&view_info, None) } {
        Ok(v) => v,
        Err(e) => {
            unsafe { device.destroy_image(image, None) };
            if let Some(tok) = sub.token {
                crate::vk_allocator::free_for_device(device, tok);
            } else {
                unsafe { device.free_memory(sub.memory, None) };
            }
            return Err(RenderError::Vulkan(e));
        }
    };
    Ok(ImageAlloc {
        image,
        memory: sub.memory,
        view,
        suballoc: sub.token,
    })
}

#[allow(clippy::too_many_arguments)]
fn create_image(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    width: u32,
    height: u32,
    format: vk::Format,
    usage: vk::ImageUsageFlags,
    aspect: vk::ImageAspectFlags,
) -> Result<ImageAlloc, RenderError> {
    create_image_with_memory_props(
        instance,
        physical_device,
        device,
        width,
        height,
        format,
        usage,
        aspect,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    )
}

fn create_csm_shadow_image(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    size: u32,
    format: vk::Format,
) -> Result<(ImageAlloc, [vk::ImageView; CASCADE_COUNT]), RenderError> {
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width: size,
            height: size,
            depth: 1,
        })
        .mip_levels(1)
        .array_layers(CASCADE_COUNT as u32)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::DEPTH_STENCIL_ATTACHMENT | vk::ImageUsageFlags::SAMPLED)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = unsafe { device.create_image(&info, None) }.map_err(RenderError::Vulkan)?;
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mem_type = find_memory_type(
        instance,
        physical_device,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    )?;
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(mem_type);
    let memory = unsafe { device.allocate_memory(&alloc_info, None) }
        .map_err(RenderError::Vulkan)?;
    unsafe { device.bind_image_memory(image, memory, 0) }.map_err(RenderError::Vulkan)?;
    let array_view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D_ARRAY)
        .format(format)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::DEPTH,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: CASCADE_COUNT as u32,
        });
    let array_view = unsafe { device.create_image_view(&array_view_info, None) }
        .map_err(RenderError::Vulkan)?;
    let mut layer_views = [vk::ImageView::null(); CASCADE_COUNT];
    for (i, slot) in layer_views.iter_mut().enumerate() {
        let lv_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::DEPTH,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: i as u32,
                layer_count: 1,
            });
        *slot = unsafe { device.create_image_view(&lv_info, None) }
            .map_err(RenderError::Vulkan)?;
    }
    Ok((
        ImageAlloc {
            image,
            memory,
            view: array_view, suballoc: None },
        layer_views,
    ))
}

fn create_csm_framebuffers(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    layer_views: &[vk::ImageView; CASCADE_COUNT],
    size: u32,
) -> Result<[vk::Framebuffer; CASCADE_COUNT], RenderError> {
    let mut fbs = [vk::Framebuffer::null(); CASCADE_COUNT];
    for i in 0..CASCADE_COUNT {
        fbs[i] = create_framebuffer(device, render_pass, &[layer_views[i]], size, size)?;
    }
    Ok(fbs)
}

fn select_sky_env_format(instance: &ash::Instance, physical_device: vk::PhysicalDevice) -> vk::Format {
    let required = vk::FormatFeatureFlags::SAMPLED_IMAGE
        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR
        | vk::FormatFeatureFlags::TRANSFER_DST;
    let props = unsafe {
        instance.get_physical_device_format_properties(
            physical_device,
            vk::Format::B10G11R11_UFLOAT_PACK32,
        )
    };
    if props.optimal_tiling_features.contains(required) {
        vk::Format::B10G11R11_UFLOAT_PACK32
    } else {
        vk::Format::R16G16B16A16_SFLOAT
    }
}


fn vol_lut_hash3(ix: i32, iy: i32, iz: i32, seed: u32) -> f32 {
    let mut h = (ix as u32).wrapping_mul(374761393)
        ^ (iy as u32).wrapping_mul(668265263)
        ^ (iz as u32).wrapping_mul(2147483647)
        ^ seed.wrapping_mul(1274126177);
    h = (h ^ (h >> 13)).wrapping_mul(1274126177);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16777215.0
}

fn vol_lut_value_periodic(x: f32, y: f32, z: f32, period: i32, seed: u32) -> f32 {
    let fx = x * period as f32;
    let fy = y * period as f32;
    let fz = z * period as f32;
    let ix = fx.floor() as i32;
    let iy = fy.floor() as i32;
    let iz = fz.floor() as i32;
    let tx = fx - ix as f32;
    let ty = fy - iy as f32;
    let tz = fz - iz as f32;
    let ux = tx * tx * (3.0 - 2.0 * tx);
    let uy = ty * ty * (3.0 - 2.0 * ty);
    let uz = tz * tz * (3.0 - 2.0 * tz);
    let x0 = ix.rem_euclid(period);
    let y0 = iy.rem_euclid(period);
    let z0 = iz.rem_euclid(period);
    let x1 = (x0 + 1) % period;
    let y1 = (y0 + 1) % period;
    let z1 = (z0 + 1) % period;
    let c000 = vol_lut_hash3(x0, y0, z0, seed);
    let c100 = vol_lut_hash3(x1, y0, z0, seed);
    let c010 = vol_lut_hash3(x0, y1, z0, seed);
    let c110 = vol_lut_hash3(x1, y1, z0, seed);
    let c001 = vol_lut_hash3(x0, y0, z1, seed);
    let c101 = vol_lut_hash3(x1, y0, z1, seed);
    let c011 = vol_lut_hash3(x0, y1, z1, seed);
    let c111 = vol_lut_hash3(x1, y1, z1, seed);
    let x00 = c000 + (c100 - c000) * ux;
    let x10 = c010 + (c110 - c010) * ux;
    let x01 = c001 + (c101 - c001) * ux;
    let x11 = c011 + (c111 - c011) * ux;
    let y0v = x00 + (x10 - x00) * uy;
    let y1v = x01 + (x11 - x01) * uy;
    y0v + (y1v - y0v) * uz
}

fn vol_lut_worley_periodic(x: f32, y: f32, z: f32, period: i32, seed: u32) -> f32 {
    let fx = x * period as f32;
    let fy = y * period as f32;
    let fz = z * period as f32;
    let ix = fx.floor() as i32;
    let iy = fy.floor() as i32;
    let iz = fz.floor() as i32;
    let mut min_d2 = 9.0f32;
    for dz in -1..=1 {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let cx = (ix + dx).rem_euclid(period);
                let cy = (iy + dy).rem_euclid(period);
                let cz = (iz + dz).rem_euclid(period);
                let jx = (ix + dx) as f32 + vol_lut_hash3(cx, cy, cz, seed);
                let jy = (iy + dy) as f32 + vol_lut_hash3(cx, cy, cz, seed.wrapping_add(17));
                let jz = (iz + dz) as f32 + vol_lut_hash3(cx, cy, cz, seed.wrapping_add(31));
                let ddx = fx - jx;
                let ddy = fy - jy;
                let ddz = fz - jz;
                let d2 = ddx * ddx + ddy * ddy + ddz * ddz;
                if d2 < min_d2 {
                    min_d2 = d2;
                }
            }
        }
    }
    (1.0 - min_d2.sqrt().clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

fn generate_volumetric_noise_lut_3d_rgba8() -> Vec<u8> {
    const DIM: usize = 64;
    let inv = 1.0 / DIM as f32;
    let mut data = vec![0u8; DIM * DIM * DIM * 4];
    for z in 0..DIM {
        let fz = (z as f32 + 0.5) * inv;
        for y in 0..DIM {
            let fy = (y as f32 + 0.5) * inv;
            for x in 0..DIM {
                let fx = (x as f32 + 0.5) * inv;
                let r_val = vol_lut_value_periodic(fx, fy, fz, 4, 11) * 0.68
                    + vol_lut_value_periodic(fx, fy, fz, 8, 23) * 0.32;
                let g_val = vol_lut_value_periodic(fx, fy, fz, 8, 37) * 0.62
                    + vol_lut_value_periodic(fx, fy, fz, 16, 53) * 0.38;
                let b_val = vol_lut_worley_periodic(fx, fy, fz, 6, 71) * 0.65
                    + vol_lut_worley_periodic(fx, fy, fz, 12, 89) * 0.35;
                let a_val = vol_lut_value_periodic(fx, fy, fz, 12, 101) * 0.55
                    + vol_lut_value_periodic(fx, fy, fz, 24, 131) * 0.45;
                let idx = ((z * DIM + y) * DIM + x) * 4;
                data[idx] = (r_val.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 1] = (g_val.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 2] = (b_val.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
                data[idx + 3] = (a_val.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
            }
        }
    }
    data
}

fn create_volumetric_noise_lut_3d(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
) -> Result<(ImageAlloc, vk::Sampler), RenderError> {
    const DIM: u32 = 64;
    let pixels = generate_volumetric_noise_lut_3d_rgba8();
    let staging = create_buffer_with_data(
        instance,
        physical_device,
        device,
        &pixels,
        vk::BufferUsageFlags::TRANSFER_SRC,
    )?;

    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_3D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .extent(vk::Extent3D {
            width: DIM,
            height: DIM,
            depth: DIM,
        })
        .mip_levels(1)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = unsafe { device.create_image(&info, None) }.map_err(RenderError::Vulkan)?;
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mem_type = find_memory_type(
        instance,
        physical_device,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    )?;
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(mem_type);
    let memory = unsafe { device.allocate_memory(&alloc_info, None) }.map_err(RenderError::Vulkan)?;
    unsafe { device.bind_image_memory(image, memory, 0) }.map_err(RenderError::Vulkan)?;

    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_3D)
        .format(vk::Format::R8G8B8A8_UNORM)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: 1,
            base_array_layer: 0,
            layer_count: 1,
        });
    let view = unsafe { device.create_image_view(&view_info, None) }.map_err(RenderError::Vulkan)?;

    let cmd_alloc = vk::CommandBufferAllocateInfo::default()
        .command_pool(command_pool)
        .level(vk::CommandBufferLevel::PRIMARY)
        .command_buffer_count(1);
    let cmd = unsafe { device.allocate_command_buffers(&cmd_alloc) }.map_err(RenderError::Vulkan)?[0];
    let begin_info =
        vk::CommandBufferBeginInfo::default().flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
    unsafe {
        device.begin_command_buffer(cmd, &begin_info).map_err(RenderError::Vulkan)?;
        let to_dst = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_dst],
        );
        let region = vk::BufferImageCopy {
            buffer_offset: 0,
            buffer_row_length: 0,
            buffer_image_height: 0,
            image_subresource: vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            },
            image_offset: vk::Offset3D { x: 0, y: 0, z: 0 },
            image_extent: vk::Extent3D {
                width: DIM,
                height: DIM,
                depth: DIM,
            },
        };
        device.cmd_copy_buffer_to_image(
            cmd,
            staging.buffer,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[region],
        );
        let to_shader = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            })
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &[to_shader],
        );
        device.end_command_buffer(cmd).map_err(RenderError::Vulkan)?;
        let fence = device
            .create_fence(&vk::FenceCreateInfo::default(), None)
            .map_err(RenderError::Vulkan)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        let submit_res = device
            .queue_submit(queue, &submit, fence)
            .and_then(|()| device.wait_for_fences(&[fence], true, u64::MAX));
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
        destroy_buffer(device, &staging);
        submit_res.map_err(RenderError::Vulkan)?;
    }

    let sampler_info = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .mipmap_mode(vk::SamplerMipmapMode::LINEAR)
        .address_mode_u(vk::SamplerAddressMode::REPEAT)
        .address_mode_v(vk::SamplerAddressMode::REPEAT)
        .address_mode_w(vk::SamplerAddressMode::REPEAT)
        .min_lod(0.0)
        .max_lod(1.0);
    let sampler = unsafe { device.create_sampler(&sampler_info, None) }.map_err(RenderError::Vulkan)?;

    Ok((ImageAlloc { image, memory, view, suballoc: None }, sampler))
}

fn compute_refl_probe_hash(
    params: &LiveSceneParams,
    sun_dir: Vec3,
    sun_color: Vec3,
) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let count = params.reflection_probes.len().min(MAX_REFL_PROBES as usize);
    count.hash(&mut h);
    for p in &params.reflection_probes[..count] {
        for v in p.position {
            ((v * 100.0).round() as i32).hash(&mut h);
        }
        p.interior.hash(&mut h);
        for v in p.sky_color {
            ((v * 100.0).round() as i32).hash(&mut h);
        }
        for v in p.ground_color {
            ((v * 100.0).round() as i32).hash(&mut h);
        }
    }
    params.objects.len().hash(&mut h);
    for o in &params.objects {
        let vis = o.render_layers != 0 && o.opacity > 1e-4 && o.transparency < 0.999;
        vis.hash(&mut h);
        if !vis {
            continue;
        }
        for v in o.position {
            ((v * 50.0).round() as i32).hash(&mut h);
        }
        for v in o.scale {
            ((v * 50.0).round() as i32).hash(&mut h);
        }
        for v in o.base_color {
            ((v * 50.0).round() as i32).hash(&mut h);
        }
        for v in o.emissive {
            ((v * 50.0).round() as i32).hash(&mut h);
        }
    }
    params.lights.len().hash(&mut h);
    for l in &params.lights {
        for v in l.position {
            ((v * 50.0).round() as i32).hash(&mut h);
        }
        for v in l.color {
            ((v * 50.0).round() as i32).hash(&mut h);
        }
        ((l.intensity * 50.0).round() as i32).hash(&mut h);
        ((l.range * 50.0).round() as i32).hash(&mut h);
        ((l.spot_angle_deg * 10.0).round() as i32).hash(&mut h);
    }
    for v in sun_dir.to_array() {
        ((v * 100.0).round() as i32).hash(&mut h);
    }
    for v in sun_color.to_array() {
        ((v * 100.0).round() as i32).hash(&mut h);
    }
    ((params.sun_intensity * 100.0).round() as i32).hash(&mut h);
    ((params.time_of_day_hours * 100.0).round() as i32).hash(&mut h);
    ((params.turbidity * 100.0).round() as i32).hash(&mut h);
    let out = h.finish();
    if out == 0 { 1 } else { out }
}

fn create_refl_probe_env_image(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
) -> Result<ImageAlloc, RenderError> {
    let format = vk::Format::R16G16B16A16_SFLOAT;
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width: REFL_PROBE_OCT_SIZE,
            height: REFL_PROBE_OCT_SIZE,
            depth: 1,
        })
        .mip_levels(REFL_PROBE_OCT_MIPS)
        .array_layers(MAX_REFL_PROBES)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    // SAFETY: `device` is a valid Vulkan logical device and `info` has valid extent/mip/layer counts.
    let image = unsafe { device.create_image(&info, None) }.map_err(RenderError::Vulkan)?;
    // SAFETY: `image` was just created on `device`.
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mem_type = match find_memory_type(
        instance,
        physical_device,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    ) {
        Ok(mt) => mt,
        Err(e) => {
            // SAFETY: `image` is unbound and owned exclusively here.
            unsafe { device.destroy_image(image, None) };
            return Err(e);
        }
    };
    let alloc_res = match crate::vk_allocator::allocate_for_device(
        device,
        req,
        mem_type,
        crate::vk_allocator::SlabKind::Image,
        false,
    ) {
        Ok(res) => res,
        Err(e) => {
            // SAFETY: `image` is unbound and owned exclusively here.
            unsafe { device.destroy_image(image, None) };
            return Err(RenderError::Vulkan(e));
        }
    };
    let (memory, offset, suballoc) = (alloc_res.memory, alloc_res.offset, alloc_res.token);
    // SAFETY: `memory` and `offset` satisfy `req` size/alignment for `image`.
    if let Err(e) = unsafe { device.bind_image_memory(image, memory, offset) } {
        // SAFETY: `image` and its backing memory are owned exclusively here on error.
        unsafe {
            device.destroy_image(image, None);
            if let Some(sub) = suballoc {
                crate::vk_allocator::free_for_device(device, sub);
            } else {
                device.free_memory(memory, None);
            }
        }
        return Err(RenderError::Vulkan(e));
    }
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D_ARRAY)
        .format(format)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: REFL_PROBE_OCT_MIPS,
            base_array_layer: 0,
            layer_count: MAX_REFL_PROBES,
        });
    // SAFETY: `image` is bound to valid device memory and `view_info` matches its format/subresources.
    let view = match unsafe { device.create_image_view(&view_info, None) } {
        Ok(v) => v,
        Err(e) => {
            // SAFETY: `image` and its backing memory are owned exclusively here on error.
            unsafe {
                device.destroy_image(image, None);
                if let Some(sub) = suballoc {
                    crate::vk_allocator::free_for_device(device, sub);
                } else {
                    device.free_memory(memory, None);
                }
            }
            return Err(RenderError::Vulkan(e));
        }
    };
    Ok(ImageAlloc {
        image,
        memory,
        view,
        suballoc,
    })
}

#[allow(clippy::too_many_arguments)]
fn upload_refl_probe_env_mips(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    image: vk::Image,
    layer_mips: &[Vec<Vec<[u16; 4]>>],
    init_all_layers: bool,
) -> Result<(), RenderError> {
    let mut packed_bytes: Vec<u8> = Vec::new();
    let mut regions: Vec<vk::BufferImageCopy> = Vec::new();
    let layer_count = if init_all_layers {
        MAX_REFL_PROBES
    } else {
        (layer_mips.len() as u32).min(MAX_REFL_PROBES)
    };
    if layer_count == 0 {
        return Ok(());
    }
    for (layer_idx, mips) in layer_mips.iter().take(MAX_REFL_PROBES as usize).enumerate() {
        for (mip_level, mip_data) in mips.iter().take(REFL_PROBE_OCT_MIPS as usize).enumerate() {
            let offset = packed_bytes.len() as u64;
            let mip_size = (REFL_PROBE_OCT_SIZE >> (mip_level as u32)).max(1);
            // SAFETY: `[u16; 4]` is plain-old-data with no padding; byte length matches `mip_data`.
            let byte_slice = unsafe {
                std::slice::from_raw_parts(
                    mip_data.as_ptr() as *const u8,
                    mip_data.len() * std::mem::size_of::<[u16; 4]>(),
                )
            };
            packed_bytes.extend_from_slice(byte_slice);
            regions.push(
                vk::BufferImageCopy::default()
                    .buffer_offset(offset)
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: mip_level as u32,
                        base_array_layer: layer_idx as u32,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D {
                        width: mip_size,
                        height: mip_size,
                        depth: 1,
                    }),
            );
        }
    }
    let staging = if !packed_bytes.is_empty() {
        Some(ScopedBufferAlloc::new(
            device,
            create_buffer_with_data(
                instance,
                physical_device,
                device,
                &packed_bytes,
                vk::BufferUsageFlags::TRANSFER_SRC,
            )?,
        ))
    } else {
        None
    };
    // SAFETY: `command_pool` is valid on `device`; allocated command buffer is freed before return.
    let cmd = unsafe {
        device
            .allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
            .map_err(RenderError::Vulkan)?[0]
    };
    // SAFETY: `device` is valid; `fence` is destroyed before return.
    let fence = match unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) } {
        Ok(f) => f,
        Err(e) => {
            // SAFETY: `cmd` was allocated from `command_pool` and never submitted.
            unsafe { device.free_command_buffers(command_pool, &[cmd]) };
            return Err(RenderError::Vulkan(e));
        }
    };
    let subresource = vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: REFL_PROBE_OCT_MIPS,
        base_array_layer: 0,
        layer_count,
    };
    let to_dst = [vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(subresource)
        .src_access_mask(vk::AccessFlags::empty())
        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
    let to_read = [vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(subresource)
        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
        .dst_access_mask(vk::AccessFlags::SHADER_READ)];
    let res: Result<(), RenderError> = (|| {
        // SAFETY: `cmd` is freshly allocated and exclusively used for this one-time transfer.
        unsafe {
            device
                .begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(RenderError::Vulkan)?;
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &to_dst,
            );
            if let Some(ref stg) = staging {
                device.cmd_copy_buffer_to_image(
                    cmd,
                    stg.buffer(),
                    image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &regions,
                );
            } else {
                device.cmd_clear_color_image(
                    cmd,
                    image,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    &vk::ClearColorValue {
                        float32: [0.0, 0.0, 0.0, 1.0],
                    },
                    &[subresource],
                );
            }
            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::FRAGMENT_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &to_read,
            );
            device
                .end_command_buffer(cmd)
                .map_err(RenderError::Vulkan)?;
            let cmds = [cmd];
            let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
            device
                .queue_submit(queue, &submit, fence)
                .map_err(RenderError::Vulkan)?;
            device
                .wait_for_fences(&[fence], true, u64::MAX)
                .map_err(RenderError::Vulkan)?;
        }
        Ok(())
    })();
    // SAFETY: Either submit did not occur or `wait_for_fences` completed, so `cmd`/`fence` are idle.
    unsafe {
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
    }
    drop(staging);
    res
}

fn create_sky_env_image(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    format: vk::Format,
) -> Result<ImageAlloc, RenderError> {
    let info = vk::ImageCreateInfo::default()
        .image_type(vk::ImageType::TYPE_2D)
        .format(format)
        .extent(vk::Extent3D {
            width: SKY_ENV_OCT_SIZE,
            height: SKY_ENV_OCT_SIZE,
            depth: 1,
        })
        .mip_levels(SKY_ENV_OCT_MIPS)
        .array_layers(1)
        .samples(vk::SampleCountFlags::TYPE_1)
        .tiling(vk::ImageTiling::OPTIMAL)
        .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .initial_layout(vk::ImageLayout::UNDEFINED);
    let image = unsafe { device.create_image(&info, None) }.map_err(RenderError::Vulkan)?;
    let req = unsafe { device.get_image_memory_requirements(image) };
    let mem_type = find_memory_type(
        instance,
        physical_device,
        req.memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
    )?;
    let alloc_info = vk::MemoryAllocateInfo::default()
        .allocation_size(req.size)
        .memory_type_index(mem_type);
    let memory = unsafe { device.allocate_memory(&alloc_info, None) }
        .map_err(RenderError::Vulkan)?;
    unsafe { device.bind_image_memory(image, memory, 0) }.map_err(RenderError::Vulkan)?;
    let view_info = vk::ImageViewCreateInfo::default()
        .image(image)
        .view_type(vk::ImageViewType::TYPE_2D)
        .format(format)
        .subresource_range(vk::ImageSubresourceRange {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            base_mip_level: 0,
            level_count: SKY_ENV_OCT_MIPS,
            base_array_layer: 0,
            layer_count: 1,
        });
    let view = unsafe { device.create_image_view(&view_info, None) }
        .map_err(RenderError::Vulkan)?;
    Ok(ImageAlloc {
        image,
        memory,
        view, suballoc: None })
}

fn create_sky_env_sampler(
    device: &ash::Device,
    nearest_mips: bool,
) -> Result<vk::Sampler, RenderError> {
    let mipmap_mode = if nearest_mips {
        vk::SamplerMipmapMode::NEAREST
    } else {
        vk::SamplerMipmapMode::LINEAR
    };
    let info = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .mipmap_mode(mipmap_mode)
        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .min_lod(0.0)
        .max_lod((SKY_ENV_OCT_MIPS.saturating_sub(1)) as f32)
        .max_anisotropy(1.0);
    unsafe { device.create_sampler(&info, None) }.map_err(RenderError::Vulkan)
}

#[allow(clippy::too_many_arguments)]
fn upload_sky_env_mips(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    image: vk::Image,
    format: vk::Format,
    params: &AtmosphereParams,
) -> Result<(), RenderError> {
    let mut packed_bytes: Vec<u8> = Vec::new();
    let mut regions: Vec<vk::BufferImageCopy> = Vec::with_capacity(SKY_ENV_OCT_MIPS as usize);
    if format == vk::Format::B10G11R11_UFLOAT_PACK32 {
        let mips = bake_sky_octahedral_r11g11b10f_mips(params);
        for (mip_level, mip_data) in mips.iter().enumerate() {
            let offset = packed_bytes.len() as u64;
            let mip_size = (SKY_ENV_OCT_SIZE >> (mip_level as u32)).max(1);
            let byte_slice = unsafe {
                std::slice::from_raw_parts(
                    mip_data.as_ptr() as *const u8,
                    mip_data.len() * std::mem::size_of::<u32>(),
                )
            };
            packed_bytes.extend_from_slice(byte_slice);
            regions.push(
                vk::BufferImageCopy::default()
                    .buffer_offset(offset)
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: mip_level as u32,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D {
                        width: mip_size,
                        height: mip_size,
                        depth: 1,
                    }),
            );
        }
    } else {
        let mips = bake_sky_octahedral_rgba16f_mips(params);
        for (mip_level, mip_data) in mips.iter().enumerate() {
            let offset = packed_bytes.len() as u64;
            let mip_size = (SKY_ENV_OCT_SIZE >> (mip_level as u32)).max(1);
            let byte_slice = unsafe {
                std::slice::from_raw_parts(
                    mip_data.as_ptr() as *const u8,
                    mip_data.len() * std::mem::size_of::<[u16; 4]>(),
                )
            };
            packed_bytes.extend_from_slice(byte_slice);
            regions.push(
                vk::BufferImageCopy::default()
                    .buffer_offset(offset)
                    .image_subresource(vk::ImageSubresourceLayers {
                        aspect_mask: vk::ImageAspectFlags::COLOR,
                        mip_level: mip_level as u32,
                        base_array_layer: 0,
                        layer_count: 1,
                    })
                    .image_extent(vk::Extent3D {
                        width: mip_size,
                        height: mip_size,
                        depth: 1,
                    }),
            );
        }
    }

    let staging = create_buffer_with_data(
        instance,
        physical_device,
        device,
        &packed_bytes,
        vk::BufferUsageFlags::TRANSFER_SRC,
    )?;
    let cmd = unsafe {
        device
            .allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
            .map_err(RenderError::Vulkan)?[0]
    };
    let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }
        .map_err(RenderError::Vulkan)?;
    let subresource = vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: SKY_ENV_OCT_MIPS,
        base_array_layer: 0,
        layer_count: 1,
    };
    let to_dst = [vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(subresource)
        .src_access_mask(vk::AccessFlags::empty())
        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
    let to_read = [vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(subresource)
        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
        .dst_access_mask(vk::AccessFlags::SHADER_READ)];
    unsafe {
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(RenderError::Vulkan)?;
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_dst,
        );
        device.cmd_copy_buffer_to_image(
            cmd,
            staging.buffer,
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &regions,
        );
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_read,
        );
        device
            .end_command_buffer(cmd)
            .map_err(RenderError::Vulkan)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device
            .queue_submit(queue, &submit, fence)
            .map_err(RenderError::Vulkan)?;
        device
            .wait_for_fences(&[fence], true, u64::MAX)
            .map_err(RenderError::Vulkan)?;
    }
    Ok(())
}

fn create_dummy_depth_image(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
) -> Result<ImageAlloc, RenderError> {
    let img = create_image(
        instance,
        physical_device,
        device,
        1,
        1,
        vk::Format::D16_UNORM,
        vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
        vk::ImageAspectFlags::DEPTH,
    )?;
    let cmd = unsafe {
        device
            .allocate_command_buffers(
                &vk::CommandBufferAllocateInfo::default()
                    .command_pool(command_pool)
                    .level(vk::CommandBufferLevel::PRIMARY)
                    .command_buffer_count(1),
            )
            .map_err(RenderError::Vulkan)?[0]
    };
    let fence = unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }
        .map_err(RenderError::Vulkan)?;
    let subresource = vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::DEPTH,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    };
    let to_dst = [vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::UNDEFINED)
        .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(img.image)
        .subresource_range(subresource)
        .src_access_mask(vk::AccessFlags::empty())
        .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
    let to_read = [vk::ImageMemoryBarrier::default()
        .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
        .new_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(img.image)
        .subresource_range(subresource)
        .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
        .dst_access_mask(vk::AccessFlags::SHADER_READ)];
    let clear_val = vk::ClearDepthStencilValue {
        depth: 1.0,
        stencil: 0,
    };
    unsafe {
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(RenderError::Vulkan)?;
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_dst,
        );
        device.cmd_clear_depth_stencil_image(
            cmd,
            img.image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &clear_val,
            &[subresource],
        );
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_read,
        );
        device
            .end_command_buffer(cmd)
            .map_err(RenderError::Vulkan)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device
            .queue_submit(queue, &submit, fence)
            .map_err(RenderError::Vulkan)?;
        device
            .wait_for_fences(&[fence], true, u64::MAX)
            .map_err(RenderError::Vulkan)?;
        device.destroy_fence(fence, None);
        device.free_command_buffers(command_pool, &[cmd]);
    }
    Ok(img)
}

#[allow(clippy::too_many_arguments)]
fn upload_rgba16f_to_existing_image(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    image: vk::Image,
    width: u32,
    height: u32,
    bytes: &[u8],
) -> Result<(), RenderError> {
    assert_eq!(bytes.len(), (width as usize) * (height as usize) * 8);
    let staging = ScopedBufferAlloc::new(
        device,
        create_buffer_with_data(
            instance,
            physical_device,
            device,
            bytes,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?,
    );
    // SAFETY: `device` and `command_pool` are valid; RAII guards free handles on all exit paths.
    let cmd_guard = ScopedOneShotCmd::new(
        device,
        command_pool,
        unsafe {
            device
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(command_pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
                .map_err(RenderError::Vulkan)?[0]
        },
    );
    let cmd = cmd_guard.cmd;
    // SAFETY: `device` is valid; RAII guard destroys fence on all exit paths.
    let fence_guard = ScopedFence::new(
        device,
        unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }
            .map_err(RenderError::Vulkan)?,
    );
    let fence = fence_guard.fence;
    let subresource_range = vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    };
    unsafe {
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(RenderError::Vulkan)?;
        let to_transfer = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(subresource_range)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_transfer,
        );
        let region = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        device.cmd_copy_buffer_to_image(
            cmd,
            staging.buffer(),
            image,
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[region],
        );
        let to_read = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(image)
            .subresource_range(subresource_range)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_read,
        );
        device.end_command_buffer(cmd).map_err(RenderError::Vulkan)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device
            .queue_submit(queue, &submit, fence)
            .map_err(RenderError::Vulkan)?;
        device
            .wait_for_fences(&[fence], true, u64::MAX)
            .map_err(RenderError::Vulkan)?;
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn upload_rg16f_image(
    instance: &ash::Instance,
    physical_device: vk::PhysicalDevice,
    device: &ash::Device,
    queue: vk::Queue,
    command_pool: vk::CommandPool,
    width: u32,
    height: u32,
    bytes: &[u8],
) -> Result<ImageAlloc, RenderError> {
    assert_eq!(bytes.len(), (width as usize) * (height as usize) * 4);
    let staging = ScopedBufferAlloc::new(
        device,
        create_buffer_with_data(
            instance,
            physical_device,
            device,
            bytes,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?,
    );
    let img = ScopedImageAlloc::new(
        device,
        create_image(
            instance,
            physical_device,
            device,
            width,
            height,
            vk::Format::R16G16_SFLOAT,
            vk::ImageUsageFlags::TRANSFER_DST | vk::ImageUsageFlags::SAMPLED,
            vk::ImageAspectFlags::COLOR,
        )?,
    );

    // SAFETY: `device` and `command_pool` are valid; RAII guards free cmd, fence, staging, and img on any early error.
    let cmd_guard = ScopedOneShotCmd::new(
        device,
        command_pool,
        unsafe {
            device
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(command_pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
                .map_err(RenderError::Vulkan)?[0]
        },
    );
    let cmd = cmd_guard.cmd;
    let fence_guard = ScopedFence::new(
        device,
        unsafe { device.create_fence(&vk::FenceCreateInfo::default(), None) }
            .map_err(RenderError::Vulkan)?,
    );
    let fence = fence_guard.fence;
    let subresource_range = vk::ImageSubresourceRange {
        aspect_mask: vk::ImageAspectFlags::COLOR,
        base_mip_level: 0,
        level_count: 1,
        base_array_layer: 0,
        layer_count: 1,
    };
    unsafe {
        device
            .begin_command_buffer(
                cmd,
                &vk::CommandBufferBeginInfo::default()
                    .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
            )
            .map_err(RenderError::Vulkan)?;
        let to_transfer = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(img.image())
            .subresource_range(subresource_range)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TOP_OF_PIPE,
            vk::PipelineStageFlags::TRANSFER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_transfer,
        );
        let region = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            });
        device.cmd_copy_buffer_to_image(
            cmd,
            staging.buffer(),
            img.image(),
            vk::ImageLayout::TRANSFER_DST_OPTIMAL,
            &[region],
        );
        let to_read = [vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(img.image())
            .subresource_range(subresource_range)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)];
        device.cmd_pipeline_barrier(
            cmd,
            vk::PipelineStageFlags::TRANSFER,
            vk::PipelineStageFlags::FRAGMENT_SHADER,
            vk::DependencyFlags::empty(),
            &[],
            &[],
            &to_read,
        );
        device.end_command_buffer(cmd).map_err(RenderError::Vulkan)?;
        let cmds = [cmd];
        let submit = [vk::SubmitInfo::default().command_buffers(&cmds)];
        device
            .queue_submit(queue, &submit, fence)
            .map_err(RenderError::Vulkan)?;
        device
            .wait_for_fences(&[fence], true, u64::MAX)
            .map_err(RenderError::Vulkan)?;
    }
    drop(fence_guard);
    drop(cmd_guard);
    drop(staging);
    Ok(img.into_inner())
}


unsafe fn destroy_buffer(device: &ash::Device, b: &BufferAlloc) {
    unsafe {
        device.destroy_buffer(b.buffer, None);
        if let Some(tok) = b.suballoc {
            crate::vk_allocator::free_for_device(device, tok);
        } else {
            if !b.mapped.is_null() {
                device.unmap_memory(b.memory);
            }
            device.free_memory(b.memory, None);
        }
    }
}

unsafe fn destroy_image(device: &ash::Device, img: &ImageAlloc) {
    unsafe {
        device.destroy_image_view(img.view, None);
        device.destroy_image(img.image, None);
        if let Some(tok) = img.suballoc {
            crate::vk_allocator::free_for_device(device, tok);
        } else {
            device.free_memory(img.memory, None);
        }
    }
}

fn create_sampler(device: &ash::Device, filter: vk::Filter) -> Result<vk::Sampler, RenderError> {
    let info = vk::SamplerCreateInfo::default()
        .mag_filter(filter)
        .min_filter(filter)
        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE);
    unsafe { device.create_sampler(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_shadow_sampler(device: &ash::Device) -> Result<vk::Sampler, RenderError> {
    let info = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::NEAREST)
        .min_filter(vk::Filter::NEAREST)
        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE);
    unsafe { device.create_sampler(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_shadow_compare_sampler(device: &ash::Device) -> Result<vk::Sampler, RenderError> {
    let info = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .compare_enable(true)
        .compare_op(vk::CompareOp::LESS_OR_EQUAL)
        .border_color(vk::BorderColor::FLOAT_OPAQUE_WHITE);
    unsafe { device.create_sampler(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_csm_compare_sampler(device: &ash::Device) -> Result<vk::Sampler, RenderError> {
    let info = vk::SamplerCreateInfo::default()
        .mag_filter(vk::Filter::LINEAR)
        .min_filter(vk::Filter::LINEAR)
        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_BORDER)
        .compare_enable(true)
        .compare_op(vk::CompareOp::GREATER_OR_EQUAL)
        .border_color(vk::BorderColor::FLOAT_OPAQUE_BLACK);
    unsafe { device.create_sampler(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_shader_module(
    device: &ash::Device,
    spirv: &[u32],
) -> Result<vk::ShaderModule, RenderError> {
    let info = vk::ShaderModuleCreateInfo::default().code(spirv);
    unsafe { device.create_shader_module(&info, None) }.map_err(RenderError::Vulkan)
}

fn build_light_tile_masks(
    view_proj: &Mat4,
    lights_pos_range: &[[f32; 4]],
) -> [[u32; 4]; LIGHT_TILE_PACKED] {
    let mut masks = [[0u32; 4]; LIGHT_TILE_PACKED];
    let corners_sign: [[f32; 3]; 8] = [
        [-1.0, -1.0, -1.0],
        [1.0, -1.0, -1.0],
        [-1.0, 1.0, -1.0],
        [1.0, 1.0, -1.0],
        [-1.0, -1.0, 1.0],
        [1.0, -1.0, 1.0],
        [-1.0, 1.0, 1.0],
        [1.0, 1.0, 1.0],
    ];
    let box_edges: [(usize, usize); 12] = [
        (0, 1), (2, 3), (4, 5), (6, 7),
        (0, 2), (1, 3), (4, 6), (5, 7),
        (0, 4), (1, 5), (2, 6), (3, 7),
    ];
    let near_eps = 1e-3f32;
    for (light_idx, pr) in lights_pos_range.iter().enumerate() {
        if light_idx >= MAX_LIGHTS {
            break;
        }
        let inv_r2 = pr[3];
        if inv_r2 <= 0.0 {
            continue;
        }
        let range = (1.0 / inv_r2).sqrt();
        let center = Vec3::new(pr[0], pr[1], pr[2]);
        let mut clips = [Vec4::ZERO; 8];
        let mut any_in_front = false;
        let mut any_behind = false;
        let mut min_u = f32::INFINITY;
        let mut max_u = f32::NEG_INFINITY;
        let mut min_v = f32::INFINITY;
        let mut max_v = f32::NEG_INFINITY;
        for (ci, s) in corners_sign.iter().enumerate() {
            let p = Vec4::new(
                center.x + s[0] * range,
                center.y + s[1] * range,
                center.z + s[2] * range,
                1.0,
            );
            let clip = *view_proj * p;
            clips[ci] = clip;
            if clip.w > near_eps {
                any_in_front = true;
                let inv_w = 1.0 / clip.w;
                let u = clip.x * inv_w * 0.5 + 0.5;
                let v = 0.5 - clip.y * inv_w * 0.5;
                min_u = min_u.min(u);
                max_u = max_u.max(u);
                min_v = min_v.min(v);
                max_v = max_v.max(v);
            } else {
                any_behind = true;
            }
        }
        if !any_in_front {
            continue;
        }
        if any_behind {
            for (a, b) in box_edges {
                let ca = clips[a];
                let cb = clips[b];
                let a_in = ca.w > near_eps;
                let b_in = cb.w > near_eps;
                if a_in != b_in {
                    let denom = cb.w - ca.w;
                    if denom.abs() > 1e-8 {
                        let t = ((near_eps - ca.w) / denom).clamp(0.0, 1.0);
                        let p = ca + (cb - ca) * t;
                        let inv_w = 1.0 / near_eps;
                        let u = p.x * inv_w * 0.5 + 0.5;
                        let v = 0.5 - p.y * inv_w * 0.5;
                        min_u = min_u.min(u);
                        max_u = max_u.max(u);
                        min_v = min_v.min(v);
                        max_v = max_v.max(v);
                    }
                }
            }
        }
        if max_u < 0.0 || min_u > 1.0 || max_v < 0.0 || min_v > 1.0 {
            continue;
        }
        let x0 = (min_u.clamp(0.0, 1.0) * LIGHT_TILE_COLS as f32).floor() as usize;
        let x1 = (max_u.clamp(0.0, 1.0) * LIGHT_TILE_COLS as f32).floor() as usize;
        let y0 = (min_v.clamp(0.0, 1.0) * LIGHT_TILE_ROWS as f32).floor() as usize;
        let y1 = (max_v.clamp(0.0, 1.0) * LIGHT_TILE_ROWS as f32).floor() as usize;
        let (tx0, tx1, ty0, ty1) = (
            x0.min(LIGHT_TILE_COLS - 1),
            x1.min(LIGHT_TILE_COLS - 1),
            y0.min(LIGHT_TILE_ROWS - 1),
            y1.min(LIGHT_TILE_ROWS - 1),
        );
        let is_hi = light_idx >= 32;
        let bit = 1u32 << (if is_hi { light_idx - 32 } else { light_idx });
        for ty in ty0..=ty1 {
            let row_base = ty * LIGHT_TILE_COLS;
            for tx in tx0..=tx1 {
                let tile_idx = row_base + tx;
                let packed = tile_idx >> 1;
                let lane = (tile_idx & 1) * 2 + if is_hi { 1 } else { 0 };
                masks[packed][lane] |= bit;
            }
        }
    }
    masks
}

fn caster_visible_in_local_tile(
    job: &LocalShadowTileJob,
    tile_frustum: Option<&[[f32; 4]; 6]>,
    center: Vec3,
    radius: f32,
) -> bool {
    let rel = center - job.light_pos;
    let max_dist = job.shadow_range + radius;
    if rel.length_squared() > max_dist * max_dist {
        return false;
    }
    if job.shadow_mode == 1 {
        if let Some(planes) = tile_frustum {
            return sphere_in_frustum(planes, center, radius);
        }
        return true;
    }
    let hemi = if job.shadow_mode == 2 { 1.0 } else { -1.0 };
    let z_hemi = rel.z * hemi;
    z_hemi + radius >= -0.15 * max_dist
}

fn create_shadow_render_pass_load(
    device: &ash::Device,
    depth_format: vk::Format,
) -> Result<vk::RenderPass, RenderError> {
    let depth_att = [vk::AttachmentDescription::default()
        .format(depth_format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::LOAD)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let depth_ref = vk::AttachmentReference {
        attachment: 0,
        layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    };
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .depth_stencil_attachment(&depth_ref)];
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(
                vk::PipelineStageFlags::FRAGMENT_SHADER
                    | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
            )
            .dst_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .src_access_mask(
                vk::AccessFlags::SHADER_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            )
            .dst_access_mask(
                vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
            ),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&depth_att)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe {
        device
            .create_render_pass(&info, None)
            .map_err(RenderError::Vulkan)
    }
}

fn create_depth_prepass_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    cull_mode: vk::CullModeFlags,
    skinned: bool,
) -> Result<vk::Pipeline, RenderError> {
    let vs_name = if skinned { c"vs_depth_skinned" } else { c"vs_depth" };
    let stages = [vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::VERTEX)
        .module(module)
        .name(vs_name)];
    let mut bindings = vec![vk::VertexInputBindingDescription {
        binding: 0,
        stride: std::mem::size_of::<PositionVertex>() as u32,
        input_rate: vk::VertexInputRate::VERTEX,
    }];
    let mut attrs = vec![vk::VertexInputAttributeDescription {
        location: 0,
        binding: 0,
        format: vk::Format::R32G32B32_SFLOAT,
        offset: 0,
    }];
    if skinned {
        bindings.push(vk::VertexInputBindingDescription {
            binding: 2,
            stride: std::mem::size_of::<SkinVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 8,
            binding: 2,
            format: vk::Format::R16G16B16A16_UINT,
            offset: 0,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 9,
            binding: 2,
            format: vk::Format::R8G8B8A8_UNORM,
            offset: 8,
        });
    }
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(cull_mode)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(vk::CompareOp::GREATER);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::empty())];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_shadow_render_pass(
    device: &ash::Device,
    depth_format: vk::Format,
) -> Result<vk::RenderPass, RenderError> {
    let depth_att = [vk::AttachmentDescription::default()
        .format(depth_format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL)];
    let depth_ref = vk::AttachmentReference {
        attachment: 0,
        layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    };
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .depth_stencil_attachment(&depth_ref)];
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_stage_mask(vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS)
            .src_access_mask(vk::AccessFlags::SHADER_READ)
            .dst_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::LATE_FRAGMENT_TESTS)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&depth_att)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe { device.create_render_pass(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_offscreen_scene_render_pass(
    device: &ash::Device,
    hdr_format: vk::Format,
    depth_format: vk::Format,
    depth_store_op: vk::AttachmentStoreOp,
) -> Result<vk::RenderPass, RenderError> {
    let attachments = [
        vk::AttachmentDescription::default()
            .format(hdr_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(vk::AttachmentStoreOp::STORE)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL),
        vk::AttachmentDescription::default()
            .format(depth_format)
            .samples(vk::SampleCountFlags::TYPE_1)
            .load_op(vk::AttachmentLoadOp::CLEAR)
            .store_op(depth_store_op)
            .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
            .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
            .initial_layout(vk::ImageLayout::UNDEFINED)
            .final_layout(vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL),
    ];
    let color_ref = [vk::AttachmentReference {
        attachment: 0,
        layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    }];
    let depth_ref = vk::AttachmentReference {
        attachment: 1,
        layout: vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL,
    };
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)
        .depth_stencil_attachment(&depth_ref)];
    let deps = [vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(
            vk::PipelineStageFlags::FRAGMENT_SHADER
                | vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS,
        )
        .dst_stage_mask(
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT
                | vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS,
        )
        .src_access_mask(vk::AccessFlags::SHADER_READ)
        .dst_access_mask(
            vk::AccessFlags::COLOR_ATTACHMENT_WRITE
                | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE,
        )
        .dependency_flags(vk::DependencyFlags::empty())];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe { device.create_render_pass(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_ao_render_pass(
    device: &ash::Device,
    color_format: vk::Format,
) -> Result<vk::RenderPass, RenderError> {
    let attachments = [vk::AttachmentDescription::default()
        .format(color_format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::DONT_CARE)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let color_ref = [vk::AttachmentReference {
        attachment: 0,
        layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    }];
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)];
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dependency_flags(vk::DependencyFlags::empty()),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)
            .dependency_flags(vk::DependencyFlags::empty()),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe { device.create_render_pass(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_postfx_overwrite_render_pass(
    device: &ash::Device,
    color_format: vk::Format,
) -> Result<vk::RenderPass, RenderError> {
    let attachments = [vk::AttachmentDescription::default()
        .format(color_format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::DONT_CARE)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
    let color_ref = [vk::AttachmentReference {
        attachment: 0,
        layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    }];
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)];
    let deps = [
        vk::SubpassDependency::default()
            .src_subpass(vk::SUBPASS_EXTERNAL)
            .dst_subpass(0)
            .src_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dependency_flags(vk::DependencyFlags::empty()),
        vk::SubpassDependency::default()
            .src_subpass(0)
            .dst_subpass(vk::SUBPASS_EXTERNAL)
            .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
            .dst_stage_mask(vk::PipelineStageFlags::FRAGMENT_SHADER)
            .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ)
            .dependency_flags(vk::DependencyFlags::empty()),
    ];
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpass)
        .dependencies(&deps);
    unsafe { device.create_render_pass(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_swapchain_render_pass(
    device: &ash::Device,
    color_format: vk::Format,
    is_headless: bool,
) -> Result<vk::RenderPass, RenderError> {
    let final_layout = if is_headless {
        vk::ImageLayout::TRANSFER_SRC_OPTIMAL
    } else {
        vk::ImageLayout::PRESENT_SRC_KHR
    };
    let attachments = [vk::AttachmentDescription::default()
        .format(color_format)
        .samples(vk::SampleCountFlags::TYPE_1)
        .load_op(vk::AttachmentLoadOp::CLEAR)
        .store_op(vk::AttachmentStoreOp::STORE)
        .stencil_load_op(vk::AttachmentLoadOp::DONT_CARE)
        .stencil_store_op(vk::AttachmentStoreOp::DONT_CARE)
        .initial_layout(vk::ImageLayout::UNDEFINED)
        .final_layout(final_layout)];
    let color_ref = [vk::AttachmentReference {
        attachment: 0,
        layout: vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL,
    }];
    let subpass = [vk::SubpassDescription::default()
        .pipeline_bind_point(vk::PipelineBindPoint::GRAPHICS)
        .color_attachments(&color_ref)];
    let dep_in = vk::SubpassDependency::default()
        .src_subpass(vk::SUBPASS_EXTERNAL)
        .dst_subpass(0)
        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE);
    let dep_out = vk::SubpassDependency::default()
        .src_subpass(0)
        .dst_subpass(vk::SUBPASS_EXTERNAL)
        .src_stage_mask(vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT)
        .dst_stage_mask(vk::PipelineStageFlags::TRANSFER)
        .src_access_mask(vk::AccessFlags::COLOR_ATTACHMENT_WRITE)
        .dst_access_mask(vk::AccessFlags::TRANSFER_READ);
    let deps_headless = [dep_in, dep_out];
    let deps_swapchain = [dep_in];
    let deps: &[vk::SubpassDependency] = if is_headless {
        &deps_headless
    } else {
        &deps_swapchain
    };
    let info = vk::RenderPassCreateInfo::default()
        .attachments(&attachments)
        .subpasses(&subpass)
        .dependencies(deps);
    unsafe { device.create_render_pass(&info, None) }.map_err(RenderError::Vulkan)
}

fn create_framebuffer(
    device: &ash::Device,
    render_pass: vk::RenderPass,
    attachments: &[vk::ImageView],
    width: u32,
    height: u32,
) -> Result<vk::Framebuffer, RenderError> {
    let info = vk::FramebufferCreateInfo::default()
        .render_pass(render_pass)
        .attachments(attachments)
        .width(width)
        .height(height)
        .layers(1);
    unsafe { device.create_framebuffer(&info, None) }.map_err(RenderError::Vulkan)
}

#[allow(clippy::too_many_arguments)]
fn create_shadow_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    skinned: bool,
    reverse_z: bool,
    cull_mode: vk::CullModeFlags,
) -> Result<vk::Pipeline, RenderError> {
    let vs_name = if skinned { c"vs_shadow_skinned" } else { c"vs_shadow" };
    let stages = [vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::VERTEX)
        .module(module)
        .name(vs_name)];
    let mut bindings = vec![vk::VertexInputBindingDescription {
        binding: 0,
        stride: std::mem::size_of::<PositionVertex>() as u32,
        input_rate: vk::VertexInputRate::VERTEX,
    }];
    let mut attrs = vec![vk::VertexInputAttributeDescription {
        location: 0,
        binding: 0,
        format: vk::Format::R32G32B32_SFLOAT,
        offset: 0,
    }];
    if skinned {
        bindings.push(vk::VertexInputBindingDescription {
            binding: 2,
            stride: std::mem::size_of::<SkinVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 8,
            binding: 2,
            format: vk::Format::R16G16B16A16_UINT,
            offset: 0,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 9,
            binding: 2,
            format: vk::Format::R8G8B8A8_UNORM,
            offset: 8,
        });
    }
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewports = [vk::Viewport {
        x: 0.0,
        y: 0.0,
        width: SHADOW_SIZE as f32,
        height: SHADOW_SIZE as f32,
        min_depth: 0.0,
        max_depth: 1.0,
    }];
    let scissors = [vk::Rect2D {
        offset: vk::Offset2D { x: 0, y: 0 },
        extent: vk::Extent2D {
            width: SHADOW_SIZE,
            height: SHADOW_SIZE,
        },
    }];
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewports(&viewports)
        .scissors(&scissors);
    let bias_sign = if reverse_z { -1.0 } else { 1.0 };
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(cull_mode)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .depth_bias_enable(true)
        .depth_bias_constant_factor(0.5 * bias_sign)
        .depth_bias_slope_factor(1.0 * bias_sign)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(if reverse_z {
            vk::CompareOp::GREATER
        } else {
            vk::CompareOp::LESS
        });
    let blend = vk::PipelineColorBlendStateCreateInfo::default();
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_shadow_alpha_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    skinned: bool,
    reverse_z: bool,
) -> Result<vk::Pipeline, RenderError> {
    let vs_name = if skinned {
        c"vs_shadow_alpha_skinned"
    } else {
        c"vs_shadow_alpha"
    };
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(vs_name),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_shadow_alpha"),
    ];
    let mut bindings = vec![
        vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<PositionVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        },
        vk::VertexInputBindingDescription {
            binding: 1,
            stride: std::mem::size_of::<AttributeVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        },
    ];
    let mut attrs = vec![
        vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 1,
            binding: 1,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 6,
            binding: 1,
            format: vk::Format::R32G32_SFLOAT,
            offset: 44,
        },
        vk::VertexInputAttributeDescription {
            location: 7,
            binding: 1,
            format: vk::Format::R32_SFLOAT,
            offset: 52,
        },
    ];
    if skinned {
        bindings.push(vk::VertexInputBindingDescription {
            binding: 2,
            stride: std::mem::size_of::<SkinVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 8,
            binding: 2,
            format: vk::Format::R16G16B16A16_UINT,
            offset: 0,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 9,
            binding: 2,
            format: vk::Format::R8G8B8A8_UNORM,
            offset: 8,
        });
    }
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewports = [vk::Viewport {
        x: 0.0,
        y: 0.0,
        width: SHADOW_SIZE as f32,
        height: SHADOW_SIZE as f32,
        min_depth: 0.0,
        max_depth: 1.0,
    }];
    let scissors = [vk::Rect2D {
        offset: vk::Offset2D { x: 0, y: 0 },
        extent: vk::Extent2D {
            width: SHADOW_SIZE,
            height: SHADOW_SIZE,
        },
    }];
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewports(&viewports)
        .scissors(&scissors);
    let bias_sign = if reverse_z { -1.0 } else { 1.0 };
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .depth_bias_enable(true)
        .depth_bias_constant_factor(0.5 * bias_sign)
        .depth_bias_slope_factor(1.0 * bias_sign)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(true)
        .depth_compare_op(if reverse_z {
            vk::CompareOp::GREATER
        } else {
            vk::CompareOp::LESS
        });
    let blend = vk::PipelineColorBlendStateCreateInfo::default();
    let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_sky_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
) -> Result<vk::Pipeline, RenderError> {
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(c"vs_skybox"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_skybox"),
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

#[allow(clippy::too_many_arguments)]
fn create_pbr_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    cull_mode: vk::CullModeFlags,
    alpha_blend: bool,
    polygon_mode: vk::PolygonMode,
    skinned: bool,
) -> Result<vk::Pipeline, RenderError> {
    let vs_name = if skinned { c"vs_pbr_skinned" } else { c"vs_pbr" };
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(vs_name),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_pbr"),
    ];
    let mut bindings = vec![
        vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<PositionVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        },
        vk::VertexInputBindingDescription {
            binding: 1,
            stride: std::mem::size_of::<AttributeVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        },
    ];
    let mut attrs = vec![
        vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 1,
            binding: 1,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 2,
            binding: 1,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 12,
        },
        vk::VertexInputAttributeDescription {
            location: 3,
            binding: 1,
            format: vk::Format::R32_SFLOAT,
            offset: 24,
        },
        vk::VertexInputAttributeDescription {
            location: 4,
            binding: 1,
            format: vk::Format::R32_SFLOAT,
            offset: 28,
        },
        vk::VertexInputAttributeDescription {
            location: 5,
            binding: 1,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 32,
        },
        vk::VertexInputAttributeDescription {
            location: 6,
            binding: 1,
            format: vk::Format::R32G32_SFLOAT,
            offset: 44,
        },
        vk::VertexInputAttributeDescription {
            location: 7,
            binding: 1,
            format: vk::Format::R32_SFLOAT,
            offset: 52,
        },
    ];
    if skinned {
        bindings.push(vk::VertexInputBindingDescription {
            binding: 2,
            stride: std::mem::size_of::<SkinVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 8,
            binding: 2,
            format: vk::Format::R16G16B16A16_UINT,
            offset: 0,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 9,
            binding: 2,
            format: vk::Format::R8G8B8A8_UNORM,
            offset: 8,
        });
    }
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(polygon_mode)
        .cull_mode(cull_mode)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(!alpha_blend)
        .depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
    let blend_att = [if alpha_blend {
        vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)
    } else {
        vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)
    }];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_grid_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
) -> Result<vk::Pipeline, RenderError> {
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(c"vs_grid"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_grid"),
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(vk::CompareOp::GREATER);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_outline_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    depth_compare_op: vk::CompareOp,
    skinned: bool,
) -> Result<vk::Pipeline, RenderError> {
    let vs_name = if skinned { c"vs_outline_skinned" } else { c"vs_outline" };
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(vs_name),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_outline"),
    ];
    let mut bindings = vec![vk::VertexInputBindingDescription {
        binding: 0,
        stride: std::mem::size_of::<OutlineVertex>() as u32,
        input_rate: vk::VertexInputRate::VERTEX,
    }];
    let mut attrs = vec![
        vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 1,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 12,
        },
    ];
    if skinned {
        bindings.push(vk::VertexInputBindingDescription {
            binding: 2,
            stride: std::mem::size_of::<SkinVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 8,
            binding: 2,
            format: vk::Format::R16G16B16A16_UINT,
            offset: 0,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 9,
            binding: 2,
            format: vk::Format::R8G8B8A8_UNORM,
            offset: 8,
        });
    }
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::FRONT)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(depth_compare_op);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_outline_alpha_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    depth_compare_op: vk::CompareOp,
    skinned: bool,
) -> Result<vk::Pipeline, RenderError> {
    let vs_name = if skinned {
        c"vs_outline_alpha_skinned"
    } else {
        c"vs_outline_alpha"
    };
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(vs_name),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_outline_alpha"),
    ];
    let mut bindings = vec![
        vk::VertexInputBindingDescription {
            binding: 0,
            stride: std::mem::size_of::<PositionVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        },
        vk::VertexInputBindingDescription {
            binding: 1,
            stride: std::mem::size_of::<AttributeVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        },
    ];
    let mut attrs = vec![
        vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 1,
            binding: 1,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 6,
            binding: 1,
            format: vk::Format::R32G32_SFLOAT,
            offset: 44,
        },
        vk::VertexInputAttributeDescription {
            location: 7,
            binding: 1,
            format: vk::Format::R32_SFLOAT,
            offset: 52,
        },
    ];
    if skinned {
        bindings.push(vk::VertexInputBindingDescription {
            binding: 2,
            stride: std::mem::size_of::<SkinVertex>() as u32,
            input_rate: vk::VertexInputRate::VERTEX,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 8,
            binding: 2,
            format: vk::Format::R16G16B16A16_UINT,
            offset: 0,
        });
        attrs.push(vk::VertexInputAttributeDescription {
            location: 9,
            binding: 2,
            format: vk::Format::R8G8B8A8_UNORM,
            offset: 8,
        });
    }
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(depth_compare_op);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_particle_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    additive: bool,
) -> Result<vk::Pipeline, RenderError> {
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(c"vs_particle"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_particle"),
    ];
    let bindings = [vk::VertexInputBindingDescription {
        binding: 0,
        stride: std::mem::size_of::<ParticleVertex>() as u32,
        input_rate: vk::VertexInputRate::VERTEX,
    }];
    let attrs = [
        vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 1,
            binding: 0,
            format: vk::Format::R32G32_SFLOAT,
            offset: 12,
        },
        vk::VertexInputAttributeDescription {
            location: 2,
            binding: 0,
            format: vk::Format::R32G32_SFLOAT,
            offset: 20,
        },
        vk::VertexInputAttributeDescription {
            location: 3,
            binding: 0,
            format: vk::Format::R32G32B32A32_SFLOAT,
            offset: 28,
        },
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
    let blend_att = [if additive {
        vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)
    } else {
        vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
            .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)
    }];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_debug_line_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
) -> Result<vk::Pipeline, RenderError> {
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(c"vs_debug_line"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_debug_line"),
    ];
    let bindings = [vk::VertexInputBindingDescription {
        binding: 0,
        stride: std::mem::size_of::<GizmoVertex>() as u32,
        input_rate: vk::VertexInputRate::VERTEX,
    }];
    let attrs = [
        vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 1,
            binding: 0,
            format: vk::Format::R32G32B32A32_SFLOAT,
            offset: 12,
        },
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::LINE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(true)
        .depth_write_enable(false)
        .depth_compare_op(vk::CompareOp::GREATER_OR_EQUAL);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

fn create_gizmo_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
) -> Result<vk::Pipeline, RenderError> {
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(c"vs_gizmo"),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(c"fs_gizmo"),
    ];
    let bindings = [vk::VertexInputBindingDescription {
        binding: 0,
        stride: std::mem::size_of::<GizmoVertex>() as u32,
        input_rate: vk::VertexInputRate::VERTEX,
    }];
    let attrs = [
        vk::VertexInputAttributeDescription {
            location: 0,
            binding: 0,
            format: vk::Format::R32G32B32_SFLOAT,
            offset: 0,
        },
        vk::VertexInputAttributeDescription {
            location: 1,
            binding: 0,
            format: vk::Format::R32G32B32A32_SFLOAT,
            offset: 12,
        },
        vk::VertexInputAttributeDescription {
            location: 2,
            binding: 0,
            format: vk::Format::R32_SFLOAT,
            offset: 28,
        },
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
        .vertex_binding_descriptions(&bindings)
        .vertex_attribute_descriptions(&attrs);
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(false)
        .depth_write_enable(false);
    let blend_att = [vk::PipelineColorBlendAttachmentState::default()
        .blend_enable(true)
        .src_color_blend_factor(vk::BlendFactor::SRC_ALPHA)
        .dst_color_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .color_blend_op(vk::BlendOp::ADD)
        .src_alpha_blend_factor(vk::BlendFactor::ONE)
        .dst_alpha_blend_factor(vk::BlendFactor::ONE_MINUS_SRC_ALPHA)
        .alpha_blend_op(vk::BlendOp::ADD)
        .color_write_mask(vk::ColorComponentFlags::RGBA)];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

#[allow(clippy::too_many_arguments)]
fn create_fullscreen_pipeline(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
    render_pass: vk::RenderPass,
    layout: vk::PipelineLayout,
    module: vk::ShaderModule,
    vs_name: &CStr,
    fs_name: &CStr,
    additive_blend: bool,
) -> Result<vk::Pipeline, RenderError> {
    let stages = [
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::VERTEX)
            .module(module)
            .name(vs_name),
        vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::FRAGMENT)
            .module(module)
            .name(fs_name),
    ];
    let vertex_input = vk::PipelineVertexInputStateCreateInfo::default();
    let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
        .topology(vk::PrimitiveTopology::TRIANGLE_LIST);
    let viewport_state = vk::PipelineViewportStateCreateInfo::default()
        .viewport_count(1)
        .scissor_count(1);
    let dynamic_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
    let dynamic_state =
        vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dynamic_states);
    let raster = vk::PipelineRasterizationStateCreateInfo::default()
        .polygon_mode(vk::PolygonMode::FILL)
        .cull_mode(vk::CullModeFlags::NONE)
        .line_width(1.0);
    let multisample = vk::PipelineMultisampleStateCreateInfo::default()
        .rasterization_samples(vk::SampleCountFlags::TYPE_1);
    let depth = vk::PipelineDepthStencilStateCreateInfo::default()
        .depth_test_enable(false)
        .depth_write_enable(false);
    let blend_att = [if additive_blend {
        vk::PipelineColorBlendAttachmentState::default()
            .blend_enable(true)
            .src_color_blend_factor(vk::BlendFactor::ONE)
            .dst_color_blend_factor(vk::BlendFactor::ONE)
            .color_blend_op(vk::BlendOp::ADD)
            .src_alpha_blend_factor(vk::BlendFactor::ONE)
            .dst_alpha_blend_factor(vk::BlendFactor::ONE)
            .alpha_blend_op(vk::BlendOp::ADD)
            .color_write_mask(vk::ColorComponentFlags::RGBA)
    } else {
        vk::PipelineColorBlendAttachmentState::default()
            .color_write_mask(vk::ColorComponentFlags::RGBA)
    }];
    let blend = vk::PipelineColorBlendStateCreateInfo::default().attachments(&blend_att);
    let info = [vk::GraphicsPipelineCreateInfo::default()
        .stages(&stages)
        .vertex_input_state(&vertex_input)
        .input_assembly_state(&input_assembly)
        .viewport_state(&viewport_state)
        .rasterization_state(&raster)
        .multisample_state(&multisample)
        .depth_stencil_state(&depth)
        .color_blend_state(&blend)
        .dynamic_state(&dynamic_state)
        .layout(layout)
        .render_pass(render_pass)
        .subpass(0)];
    unsafe {
        device
            .create_graphics_pipelines(pipeline_cache, &info, None)
            .map(|v| v[0])
            .map_err(|(_, e)| RenderError::Vulkan(e))
    }
}

#[cfg(test)]
mod tests {
    use super::{LiveSceneParams, SceneUniform, build_uniforms};
    use crate::gi::ShL2;
    use crate::mesh::LiveLight;
    use ash::vk;
    use bbe_core::Mat4;

    #[test]
    fn live_scene_params_celestial_arc_moves_sun_and_toggles_moonlight() {
        let mut params = LiveSceneParams::default();
        params.time_of_day_hours = 12.0;
        let noon = params.evaluate_celestial();
        assert!(noon.is_day);
        assert!(noon.sun_dir.y > 0.95);
        assert!(noon.active_light_color.x > 0.8);

        params.time_of_day_hours = 17.5;
        let sunset = params.evaluate_celestial();
        assert!(sunset.is_day);
        assert!(sunset.active_light_color.x > sunset.active_light_color.z);

        params.time_of_day_hours = 0.0;
        let midnight = params.evaluate_celestial();
        assert!(!midnight.is_day);
        assert!(midnight.moon_dir.y > 0.95);
        assert!(midnight.active_light_color.z > midnight.active_light_color.x);

        params.sun_enabled = false;
        let off = params.evaluate_celestial();
        assert_eq!(off.active_light_color.length(), 0.0);
    }

    #[test]
    fn live_scene_params_camera_orbit_and_sky_dirty_detection() {
        let base = LiveSceneParams::default();
        let mut moved = base.clone();
        moved.orbit(0.5, 0.2, -1.5);
        assert_ne!(moved.camera_position(), base.camera_position());
        assert!(!moved.sky_cache_key_changed(&base));

        moved.time_of_day_hours = 18.0;
        assert!(moved.sky_cache_key_changed(&base));

        let mut exposed = base.clone();
        exposed.exposure = 1.5;
        assert!(exposed.sky_cache_key_changed(&base));
        assert!((exposed.atmosphere_params().exposure - 0.375).abs() < 1e-5);
    }

    #[test]
    fn live_scene_params_pan_matrices_and_dynamic_lights() {
        assert_eq!(std::mem::size_of::<SceneUniform>(), 7808);
        assert_eq!(std::mem::size_of::<SceneUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<super::LocalShadowUniform>(), 2304);
        assert_eq!(std::mem::size_of::<super::LocalShadowUniform>() % 16, 0);

        let mut params = LiveSceneParams::default();
        assert!(params.objects.is_empty());
        assert!(params.show_grid);
        let initial_target = params.camera_target();
        params.pan_camera(1.2, 0.5);
        assert_ne!(params.camera_target(), initial_target);

        let vp = Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let inv_vp = Mat4::from_cols_array_2d(&params.inv_view_proj_matrix(16.0 / 9.0));
        let prod = vp * inv_vp;
        for c in 0..4 {
            for r in 0..4 {
                let expected = if c == r { 1.0 } else { 0.0 };
                assert!((prod.col(c)[r] - expected).abs() < 1e-4);
            }
        }

        params.lights.push(LiveLight {
            id: 10,
            position: [1.5, 2.5, -1.0],
            color: [1.0, 0.6, 0.2],
            intensity: 12.0,
            range: 9.0,
            direction: [0.0, -1.0, 0.0],
            spot_angle_deg: 0.0,
            inner_cone_cos: -1.0,
            ..Default::default()
        });
        params.selected_node_id = Some(10);
        assert_eq!(params.selected_origin(), Some([1.5, 2.5, -1.0]));

        params.tonemap_mode = 3;
        params.bloom_intensity = 1.2;
        params.vignette_intensity = 0.6;
        params.dof_aperture = 0.8;
        params.motion_blur_intensity = 0.5;

        let extent = vk::Extent2D {
            width: 1280,
            height: 720,
        };
        let (scene_u, atmo_u) =
            build_uniforms(&params, extent, &ShL2::default(), 0, [0.02, -0.01, 0.022, 0.0], false);
        assert_eq!(scene_u.point_light_count[0], 1);
        assert_eq!(scene_u.point_light_count[1], 1);
        assert_eq!(scene_u.point_lights_pos_range[0][0], 1.5);
        assert_eq!(scene_u.point_lights_pos_range[0][1], 2.5);
        assert_eq!(scene_u.point_lights_pos_range[0][2], -1.0);
        assert!((scene_u.point_lights_pos_range[0][3] - (1.0 / 81.0)).abs() < 1e-6);
        assert!(scene_u.point_lights_color_int[0][0] > 0.0);
        assert_eq!(scene_u.point_lights_color_int[0][3].to_bits() & 0xFF, 0);
        assert!(scene_u.point_lights_color_int[0][3].is_normal());
        assert_eq!(scene_u.post_params_a[0], 3.0);
        assert_eq!(scene_u.post_params_b[2], 1.2);
        assert_eq!(scene_u.post_params_e[1], 0.8);
        assert_eq!(scene_u.post_params_e[2], 0.5);
        assert_eq!(atmo_u.post_params_e, scene_u.post_params_e);
        assert_eq!(atmo_u.camera_velocity, scene_u.camera_velocity);
    }

    #[test]
    fn free_editor_camera_orbits_full_360_and_below_horizon() {
        let mut params = LiveSceneParams::default();
        let initial_pitch = params.camera_pitch;
        params.orbit(0.0, -0.3, 0.0);
        assert!(params.camera_pitch > initial_pitch);

        params.orbit(0.0, 5.0, 0.0);
        assert!((params.camera_pitch - (-1.553)).abs() < 1e-4);
        assert!(params.camera_position().y < 0.0);

        params.orbit(0.0, -10.0, 0.0);
        assert!((params.camera_pitch - 1.553).abs() < 1e-4);
        assert!(params.camera_position().y > params.camera_target().y);

        let empty_mesh = super::build_scene_mesh(&params.objects);
        assert!(empty_mesh.indices.is_empty());
    }

    #[test]
    fn playtest_camera_override_drives_view_projection() {
        let mut params = LiveSceneParams::default();
        let editor_vp = params.view_proj_matrix(16.0 / 9.0);
        params.active_camera_override = Some(super::PlaytestCameraOverride {
            position: [0.0, 3.0, 10.0],
            rotation_deg: [-15.0, 0.0, 0.0],
            fov_deg: 65.0,
            near_clip: 0.1,
            far_clip: 250.0,
            cull_mask: super::DEFAULT_CULL_MASK,
            orthographic: false,
            ortho_size: 5.0,
            clear_color: None,
        });
        assert_eq!(params.camera_position(), bbe_core::Vec3::new(0.0, 3.0, 10.0));
        let play_vp = params.view_proj_matrix(16.0 / 9.0);
        assert_ne!(editor_vp, play_vp);
    }

    #[test]
    fn viewport_sub_rect_sets_aspect_and_skips_collapsed_rect() {
        let extent = vk::Extent2D {
            width: 1920,
            height: 1080,
        };
        let full = super::resolve_viewport_3d(None, extent).unwrap();
        assert_eq!(full.0.width, 1920.0);
        assert_eq!(full.0.height, 1080.0);

        let sub = super::resolve_viewport_3d(Some([200.0, 48.0, 1200.0, 800.0]), extent).unwrap();
        assert_eq!(sub.0.x, 200.0);
        assert_eq!(sub.0.y, 48.0);
        assert_eq!(sub.0.width, 1200.0);
        assert_eq!(sub.0.height, 800.0);
        assert_eq!(sub.1.offset.x, 200);
        assert_eq!(sub.1.offset.y, 48);
        assert_eq!(sub.1.extent.width, 1200);
        assert_eq!(sub.1.extent.height, 800);

        assert!(super::resolve_viewport_3d(Some([0.0, 0.0, 0.0, 800.0]), extent).is_none());
        assert!(super::resolve_viewport_3d(Some([0.0, 0.0, 800.0, 1.0]), extent).is_none());

        let mut params = LiveSceneParams::default();
        let (full_u, _) = build_uniforms(&params, extent, &ShL2::default(), 0, [0.0; 4], false);
        params.viewport_rect_px = Some([200.0, 48.0, 600.0, 800.0]);
        let (sub_u, _) = build_uniforms(&params, extent, &ShL2::default(), 0, [0.0; 4], false);
        assert_ne!(full_u.view_proj, sub_u.view_proj);
        assert_eq!(sub_u.screen_size[0], 600.0);
        assert_eq!(sub_u.screen_size[1], 800.0);
    }

    #[test]
    fn postfx_uniform_maps_viewport_uv_clip_planes_and_srgb_flag() {
        let extent = vk::Extent2D {
            width: 1920,
            height: 1080,
        };
        let mut params = LiveSceneParams::default();
        params.dof_focus_dist = 12.0;
        params.dof_aperture = 0.6;
        params.bloom_intensity = 1.1;
        params.bloom_threshold = 0.8;
        params.chromatic_intensity = 0.4;
        params.sharpen_strength = 0.5;
        params.is_ortho = true;

        let full_vp = super::resolve_viewport_3d(None, extent);
        let full_pfx = super::build_postfx_uniform(
            &params,
            extent,
            full_vp,
            vk::Format::R8G8B8A8_UNORM,
            5,
            [0.02, -0.01, 0.022, 0.0],
        );
        assert_eq!(full_pfx.viewport_uv_min_max, [0.0, 0.0, 1.0, 1.0]);
        assert!((full_pfx.texel_size[0] - 1.0 / 1920.0).abs() < 1e-7);
        assert!((full_pfx.texel_size[1] - 1.0 / 1080.0).abs() < 1e-7);
        let (expected_ortho_near, expected_ortho_far, _) = params.editor_clip_planes();
        assert_eq!(full_pfx.near_plane, expected_ortho_near);
        assert_eq!(full_pfx.far_plane, expected_ortho_far);

        params.is_ortho = false;
        params.camera_dist = 20.0;
        params.camera_near = 0.5;
        params.camera_far = 1200.0;
        let persp_pfx = super::build_postfx_uniform(
            &params,
            extent,
            full_vp,
            vk::Format::R8G8B8A8_UNORM,
            6,
            [0.0, 0.0, 0.0, 0.0],
        );
        assert_eq!(persp_pfx.near_plane, 0.5);
        assert_eq!(persp_pfx.far_plane, 1200.0);
        assert_eq!(persp_pfx.camera_velocity[3], 0.0);
        assert_eq!(full_pfx.post_params_d[2], 0.0);
        assert_eq!(full_pfx.camera_velocity[3], 1.0);

        params.viewport_rect_px = Some([240.0, 54.0, 960.0, 540.0]);
        params.active_camera_override = Some(super::PlaytestCameraOverride {
            position: [0.0, 2.0, 6.0],
            rotation_deg: [0.0, 0.0, 0.0],
            fov_deg: 60.0,
            near_clip: 0.25,
            far_clip: 250.0,
            cull_mask: super::DEFAULT_CULL_MASK,
            orthographic: false,
            ortho_size: 5.0,
            clear_color: None,
        });
        let sub_vp = super::resolve_viewport_3d(params.viewport_rect_px, extent);
        let sub_pfx = super::build_postfx_uniform(
            &params,
            extent,
            sub_vp,
            vk::Format::R8G8B8A8_SRGB,
            10,
            [0.0, 0.0, 0.0, 0.0],
        );
        assert!((sub_pfx.viewport_uv_min_max[0] - 0.125).abs() < 1e-5);
        assert!((sub_pfx.viewport_uv_min_max[1] - 0.05).abs() < 1e-5);
        assert!((sub_pfx.viewport_uv_min_max[2] - 0.625).abs() < 1e-5);
        assert!((sub_pfx.viewport_uv_min_max[3] - 0.55).abs() < 1e-5);
        assert_eq!(sub_pfx.near_plane, 0.25);
        assert_eq!(sub_pfx.far_plane, 250.0);
        assert_eq!(sub_pfx.post_params_d[2], 1.0);
        assert_eq!(sub_pfx.camera_velocity[3], 0.0);
    }

    #[test]
    fn scene_uniform_alignment_and_sun_fog_spotlight_defaults() {
        assert_eq!(std::mem::size_of::<SceneUniform>(), 7808);
        assert_eq!(std::mem::size_of::<SceneUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<super::LocalShadowUniform>(), 2304);
        assert_eq!(std::mem::size_of::<super::LocalShadowUniform>() % 16, 0);

        let mut params = LiveSceneParams::default();
        assert_eq!(params.sun_color, [1.0, 0.96, 0.90]);
        assert!(!params.fog_enabled);
        assert_eq!(params.fog_color, [0.68, 0.76, 0.86]);
        assert!((params.fog_density - 0.025).abs() < 1e-6);

        let extent = vk::Extent2D {
            width: 1280,
            height: 720,
        };
        let (default_u, _) = build_uniforms(&params, extent, &ShL2::default(), 0, [0.0; 4], false);
        let expected_default_fog = crate::mesh::srgb_to_linear_rgb([0.68, 0.76, 0.86]);
        assert_eq!(default_u.fog_color_density[3], 0.0);
        assert_eq!(default_u.fog_color_density[0], expected_default_fog[0]);
        for ci in 0..(super::CASCADE_COUNT - 1) {
            assert!(default_u.csm_splits[ci] < default_u.csm_splits[ci + 1]);
            assert!(default_u.csm_texel_sizes[ci] < default_u.csm_texel_sizes[ci + 1]);
            assert_ne!(default_u.csm_view_proj[ci], default_u.csm_view_proj[ci + 1]);
        }
        assert_eq!(default_u.light_view_proj, default_u.csm_view_proj[super::CASCADE_COUNT - 1]);
        let fwd_len = bbe_core::Vec3::new(
            default_u.camera_forward[0],
            default_u.camera_forward[1],
            default_u.camera_forward[2],
        )
        .length();
        assert!((fwd_len - 1.0).abs() < 1e-4);
        assert_eq!(default_u.fog_color_density[1], expected_default_fog[1]);
        assert_eq!(default_u.fog_color_density[2], expected_default_fog[2]);

        params.sun_color = [0.25, 0.50, 1.0];
        params.fog_enabled = true;
        params.fog_color = [0.4, 0.5, 0.6];
        params.fog_density = 0.04;
        params.lights.push(LiveLight::default());
        params.lights.push(LiveLight {
            id: 2,
            position: [0.0, 5.0, 0.0],
            color: [1.0, 0.9, 0.7],
            intensity: 8.0,
            range: 15.0,
            direction: [0.0, -3.0, 4.0],
            spot_angle_deg: 30.0,
            inner_cone_cos: -1.0,
            ..Default::default()
        });

        let (custom_u, _) = build_uniforms(&params, extent, &ShL2::default(), 0, [0.0; 4], false);
        assert!(custom_u.sun_color[2] > custom_u.sun_color[0]);
        let expected_custom_fog = crate::mesh::srgb_to_linear_rgb([0.4, 0.5, 0.6]);
        assert_eq!(
            custom_u.fog_color_density,
            [
                expected_custom_fog[0],
                expected_custom_fog[1],
                expected_custom_fog[2],
                0.04
            ]
        );

        let dir_spot = custom_u.point_lights_dir_cos_outer[0];
        assert!((dir_spot[0]).abs() < 1e-5);
        assert!((dir_spot[1] - (-0.6)).abs() < 1e-5);
        assert!((dir_spot[2] - 0.8).abs() < 1e-5);
        let outer_rad = 30.0_f32.to_radians();
        let expected_cos_outer = outer_rad.cos();
        let expected_cos_inner = (outer_rad * 0.8).cos();
        let expected_scale = 1.0 / (expected_cos_inner - expected_cos_outer);
        let expected_offset = -expected_cos_outer * expected_scale;
        assert!((dir_spot[3] - expected_scale).abs() < 1e-4);
        assert!((custom_u.point_lights_spot_params[0][0] - expected_offset).abs() < 1e-4);
        assert_eq!(custom_u.point_lights_color_int[0][3].to_bits() & 3, 1);
        assert_eq!(custom_u.point_lights_dir_cos_outer[1][3], 0.0);
        assert_eq!(custom_u.point_lights_color_int[1][3].to_bits() & 3, 0);
    }

    #[test]
    fn filmic_defaults_and_selected_origin_override_match_wave1a_contract() {
        let mut params = LiveSceneParams::default();
        assert_eq!(params.tonemap_mode, 0);
        assert!((params.exposure - 1.0).abs() < 1e-6);
        assert!((params.pp_exposure - 1.0).abs() < 1e-6);
        assert!((params.contrast - 1.03).abs() < 1e-6);
        assert!((params.saturation - 1.04).abs() < 1e-6);
        assert!((params.bloom_intensity - 0.08).abs() < 1e-6);
        assert!((params.bloom_threshold - 1.05).abs() < 1e-6);
        assert!((params.ao_intensity - 0.50).abs() < 1e-6);
        assert!((params.vignette_intensity - 0.42).abs() < 1e-6);
        assert!((params.vignette_smoothness - 0.45).abs() < 1e-6);
        assert_eq!(params.sharpen_strength, 0.0);
        assert_eq!(params.grain_intensity, 0.0);
        assert_eq!(params.dof_aperture, 0.0);
        assert_eq!(params.chromatic_intensity, 0.0);
        assert_eq!(params.motion_blur_intensity, 0.0);
        assert_eq!(params.selected_origin(), None);

        params.selected_origin = Some([3.0, 1.5, -2.0]);
        assert_eq!(params.selected_origin(), Some([3.0, 1.5, -2.0]));
    }

    #[test]
    fn hdr_extent_scales_by_tier_and_clamps_to_viewport_and_minimum() {
        let swapchain = vk::Extent2D {
            width: 2408,
            height: 1080,
        };
        let max_fb = vk::Extent2D {
            width: 8192,
            height: 8192,
        };
        let sub_vp = super::resolve_viewport_3d(Some([200.0, 48.0, 1600.0, 900.0]), swapchain);
        let full = super::compute_hdr_extent(sub_vp, swapchain, 1.0, max_fb);
        assert_eq!(full.width, 1600);
        assert_eq!(full.height, 900);

        let supersampled = super::compute_hdr_extent(sub_vp, swapchain, 1.5, max_fb);
        assert_eq!(supersampled.width, 2400);
        assert_eq!(supersampled.height, 1350);

        let scaled = super::compute_hdr_extent(sub_vp, swapchain, 0.75, max_fb);
        assert_eq!(scaled.width, 1200);
        assert_eq!(scaled.height, 675);

        let tiny_vp = super::resolve_viewport_3d(Some([0.0, 0.0, 40.0, 32.0]), swapchain);
        let clamped = super::compute_hdr_extent(tiny_vp, swapchain, 1.0, max_fb);
        assert_eq!(clamped.width, 64);
        assert_eq!(clamped.height, 64);

        let ao_u = super::build_ao_uniform(
            &LiveSceneParams::default(),
            full,
            vk::Extent2D {
                width: full.width / 2,
                height: full.height / 2,
            },
            sub_vp,
        );
        assert_eq!(ao_u.viewport_uv_min_max, [0.0, 0.0, 1.0, 1.0]);
        assert!((ao_u.tuning_params[0] - 24.0).abs() < 1e-5);
        assert!((ao_u.tuning_params[3] - 1.0 / (0.75 * 0.75)).abs() < 1e-5);
    }

    #[test]
    fn teleport_focus_to_smoothly_interpolates_target_and_distance() {
        let mut params = LiveSceneParams::default();
        params.camera_dist = 8.8;
        assert_eq!(params.focus_lerp_speed, 10.0);
        assert!(!params.camera_locked_to_selection);
        assert_eq!(params.focus_target_goal, None);
        assert_eq!(params.focus_distance_goal, None);
        assert!(!params.tick_camera_smooth(0.016));

        params.teleport_focus_to([10.0, 4.0, -6.0], Some(5.0));
        assert_eq!(params.focus_target_goal, Some([10.0, 4.0, -6.0]));
        assert_eq!(params.focus_distance_goal, Some(5.0));

        let still_moving = params.tick_camera_smooth(0.016);
        assert!(still_moving);
        assert!(params.camera_target[0] > 0.0 && params.camera_target[0] < 10.0);
        assert!(params.camera_dist < 8.8 && params.camera_dist > 5.0);

        for _ in 0..120 {
            if !params.tick_camera_smooth(0.016) {
                break;
            }
        }
        assert!(!params.tick_camera_smooth(0.016));
        assert_eq!(params.camera_target, [10.0, 4.0, -6.0]);
        assert!((params.camera_dist - 5.0).abs() < 1e-3);
        assert_eq!(params.focus_target_goal, None);
        assert_eq!(params.focus_distance_goal, None);
    }

    #[test]
    fn camera_lock_blocks_pan_allows_orbit_and_unlocks_on_none() {
        let mut params = LiveSceneParams::default();
        params.set_camera_lock(true, Some([3.0, 2.0, -1.0]));
        assert!(params.camera_locked_to_selection);
        assert_eq!(params.focus_target_goal, Some([3.0, 2.0, -1.0]));

        for _ in 0..120 {
            params.tick_camera_smooth(0.016);
        }
        assert_eq!(params.camera_target, [3.0, 2.0, -1.0]);

        let locked_target = params.camera_target;
        params.pan_camera(4.0, -2.5);
        assert_eq!(params.camera_target, locked_target);

        let before_yaw = params.camera_yaw;
        let before_dist = params.camera_dist;
        params.orbit(0.4, 0.1, -1.0);
        assert_ne!(params.camera_yaw, before_yaw);
        assert_ne!(params.camera_dist, before_dist);
        assert_eq!(params.camera_target, locked_target);

        params.set_camera_lock(true, None);
        assert!(!params.camera_locked_to_selection);

        params.pan_camera(2.0, 0.0);
        assert_ne!(params.camera_target, locked_target);
    }

    #[test]
    fn material_uniform_alignment_and_scene_draw_batches_match_objects() {
        assert_eq!(std::mem::size_of::<super::PbrMaterialUniform>(), 160);
        assert_eq!(std::mem::size_of::<super::PbrMaterialUniform>() % 16, 0);

        let def_mat = super::SceneObjectMaterial::default();
        assert_eq!(def_mat.emission_color, [0.0, 0.0, 0.0]);
        assert_eq!(def_mat.emission_strength, 0.0);
        assert_eq!(def_mat.albedo_tex_path, None);
        assert_eq!(def_mat.emission_tex_path, None);

        let mat = super::SceneObjectMaterial {
            emission_color: [1.0, 0.5, 0.25],
            emission_strength: 3.5,
            albedo_tex_path: Some("albedo.png".to_string()),
            emission_tex_path: Some("emit.png".to_string()),
            ..super::SceneObjectMaterial::default()
        };
        let u = super::PbrMaterialUniform::from_material(&mat, true, true);
        let expected_emit = crate::mesh::srgb_to_linear_rgb([1.0, 0.5, 0.25]);
        assert_eq!(
            u.emission_color_strength,
            [expected_emit[0], expected_emit[1], expected_emit[2], 3.5]
        );
        assert_eq!(u.tex_flags, [1.0, 1.0, 0.0, 0.0]);

        let objs = vec![
            crate::mesh::LiveSceneObject {
                id: 7,
                ..crate::mesh::LiveSceneObject::default()
            },
            crate::mesh::LiveSceneObject {
                id: 9,
                shape: crate::mesh::PrimitiveShape::Plane,
                ..crate::mesh::LiveSceneObject::default()
            },
        ];
        let empty_meshes = std::collections::HashMap::new();
        let (mesh, batches) = super::build_scene_mesh_batches(&objs, &empty_meshes);
        assert_eq!(batches.len(), 2);
        assert_eq!(batches[0].object_id, 7);
        assert_eq!(batches[0].first_index, 0);
        assert_eq!(batches[1].object_id, 9);
        assert_eq!(batches[1].first_index, batches[0].index_count);
        assert_eq!(
            batches[0].index_count + batches[1].index_count,
            mesh.indices.len() as u32
        );
    }

    #[test]
    fn selection_keeps_single_draw_batch_and_builds_smooth_outline_mesh() {
        let mut params = LiveSceneParams::default();
        assert!(params.highlight_selected);
        assert!(params.selected_ids.is_empty());
        assert!(!super::should_use_object_batches(&params));
        assert!(!super::is_object_highlighted(&params, 7));

        params.objects.push(crate::mesh::LiveSceneObject {
            id: 7,
            shape: crate::mesh::PrimitiveShape::Cube,
            ..crate::mesh::LiveSceneObject::default()
        });
        params.selected_ids.push(7);
        assert!(!super::should_use_object_batches(&params));
        assert!(super::is_object_highlighted(&params, 7));
        assert!(!super::is_object_highlighted(&params, 9));

        let sel_objs = super::selected_outline_objects(&params);
        assert_eq!(sel_objs.len(), 1);
        let (outline_verts, outline_indices) =
            super::build_selection_outline_mesh(&sel_objs, &params.custom_meshes);
        assert_eq!(outline_verts.len(), 24);
        assert_eq!(outline_indices.len(), 36);
        for v in &outline_verts {
            let n = bbe_core::Vec3::from_array(v.smooth_normal);
            assert!(n.x.is_finite() && n.y.is_finite() && n.z.is_finite());
            assert!((n.length() - 1.0).abs() < 1e-4);
            assert!((n.x.abs() - 0.57735).abs() < 1e-3);
            assert!((n.y.abs() - 0.57735).abs() < 1e-3);
            assert!((n.z.abs() - 0.57735).abs() < 1e-3);
        }

        params.object_materials.insert(
            7,
            super::SceneObjectMaterial {
                albedo_tex_path: Some("brick.png".to_string()),
                ..super::SceneObjectMaterial::default()
            },
        );
        assert!(super::should_use_object_batches(&params));

        params.highlight_selected = false;
        assert!(super::selected_outline_objects(&params).is_empty());
        assert!(!super::is_object_highlighted(&params, 7));
    }

    #[test]
    fn benchmark_spirv_instructions_and_mesh_outline_builders() {
        let pbr_src = crate::compose_pbr_wgsl(crate::PbrShaderKey::RIGID_ALPHA);
        let pbr = crate::compile_wgsl(&pbr_src, "vs_pbr", "fs_pbr").unwrap();
        let outline = crate::compile_wgsl(crate::OUTLINE_WGSL, "vs_outline", "fs_outline").unwrap();
        assert_eq!(std::mem::size_of::<super::OutlineUniform>(), 112);
        assert_eq!(std::mem::size_of::<super::OutlineVertex>(), 24);

        let mut objects = Vec::with_capacity(64);
        for i in 0..64u64 {
            objects.push(crate::mesh::LiveSceneObject {
                id: i + 1,
                shape: match i % 5 {
                    0 => crate::mesh::PrimitiveShape::Cube,
                    1 => crate::mesh::PrimitiveShape::Sphere,
                    2 => crate::mesh::PrimitiveShape::Plane,
                    3 => crate::mesh::PrimitiveShape::Cylinder,
                    _ => crate::mesh::PrimitiveShape::Capsule,
                },
                position: [(i % 8) as f32 * 2.0, 0.0, (i / 8) as f32 * 2.0],
                ..crate::mesh::LiveSceneObject::default()
            });
        }
        let custom_meshes = std::collections::HashMap::new();
        let iters = 100u32;
        let t0 = std::time::Instant::now();
        for _ in 0..iters {
            let (m, b) = super::build_scene_mesh_batches(&objects, &custom_meshes);
            std::hint::black_box((m.indices.len(), b.len()));
        }
        let batch_us = t0.elapsed().as_secs_f64() * 1e6 / iters as f64;

        let selected = &objects[0..4];
        let t1 = std::time::Instant::now();
        for _ in 0..iters {
            let (v, idx) = super::build_selection_outline_mesh(selected, &custom_meshes);
            std::hint::black_box((v.len(), idx.len()));
        }
        let outline_us = t1.elapsed().as_secs_f64() * 1e6 / iters as f64;

        eprintln!(
            "BENCH pbr_textured_spirv_words={} outline_spirv_words={} build_scene_mesh_batches_64_us={:.1} build_selection_outline_4_us={:.1}",
            pbr.spirv.len(),
            outline.spirv.len(),
            batch_us,
            outline_us
        );
        assert!(!pbr.spirv.is_empty());
        assert!(!outline.spirv.is_empty());
    }

    #[test]
    fn outline_per_object_hashing_preserves_normals_on_touching_cubes_and_plane_border() {
        let custom = std::collections::HashMap::new();
        let cube_a = crate::mesh::LiveSceneObject {
            id: 1,
            shape: crate::mesh::PrimitiveShape::Cube,
            position: [0.0, 0.5, 0.0],
            scale: [1.0, 1.0, 1.0],
            ..crate::mesh::LiveSceneObject::default()
        };
        let cube_b = crate::mesh::LiveSceneObject {
            id: 2,
            shape: crate::mesh::PrimitiveShape::Cube,
            position: [1.0, 0.5, 0.0],
            scale: [1.0, 1.0, 1.0],
            ..crate::mesh::LiveSceneObject::default()
        };
        let (single_v, _) = super::build_selection_outline_mesh(&[cube_a.clone()], &custom);
        let (pair_v, _) = super::build_selection_outline_mesh(&[cube_a, cube_b], &custom);
        assert_eq!(pair_v.len(), single_v.len() * 2);
        for (a, b) in single_v.iter().zip(pair_v.iter().take(single_v.len())) {
            for c in 0..3 {
                assert!((a.smooth_normal[c] - b.smooth_normal[c]).abs() < 1e-4);
            }
        }
        let plane = crate::mesh::LiveSceneObject {
            id: 3,
            shape: crate::mesh::PrimitiveShape::Plane,
            position: [0.0, 0.0, 0.0],
            scale: [4.0, 1.0, 4.0],
            ..crate::mesh::LiveSceneObject::default()
        };
        let (plane_v, plane_i) = super::build_selection_outline_mesh(&[plane], &custom);
        assert!(plane_v.len() >= 20);
        assert!(plane_i.len() >= 54);
    }

    #[test]
    fn particle_billboards_sort_back_to_front_and_collider_wireframes_generate_segments() {
        let particles = vec![
            super::LiveParticle {
                position: [0.0, 0.0, 1.0],
                size: 0.5,
                color: [1.0, 0.0, 0.0, 1.0],
                rotation_rad: 0.0,
                uv_rect: [0.0, 0.0, 0.5, 0.5],
            },
            super::LiveParticle {
                position: [0.0, 0.0, -5.0],
                size: 1.0,
                color: [0.0, 1.0, 0.0, 0.8],
                rotation_rad: 0.5,
                uv_rect: [0.5, 0.5, 1.0, 1.0],
            },
        ];
        let (verts, idx) = super::build_particle_billboards(
            &particles,
            super::Vec3::new(0.0, 0.0, 5.0),
            super::Vec3::ZERO,
        );
        assert_eq!(verts.len(), 8);
        assert_eq!(idx.len(), 12);
        assert_eq!(verts[0].color, [0.0, 1.0, 0.0, 0.8]);
        assert_eq!(verts[4].color, [1.0, 0.0, 0.0, 1.0]);

        let colliders = vec![
            super::DebugWireframeCollider {
                shape: 0,
                ..super::DebugWireframeCollider::default()
            },
            super::DebugWireframeCollider {
                shape: 1,
                ..super::DebugWireframeCollider::default()
            },
            super::DebugWireframeCollider {
                shape: 2,
                ..super::DebugWireframeCollider::default()
            },
        ];
        let lines = super::build_collider_wireframe_lines(&colliders);
        assert_eq!(lines.len() % 2, 0);
        assert!(lines.len() >= (12 + 60 + 36) * 2);
    }

    #[test]
    fn build_uniforms_sorts_top_16_lights_partitions_lite_and_allocates_local_shadows() {
        let mut params = LiveSceneParams::default();
        assert!((params.render_scale - 1.0).abs() < 1e-6);
        params.shadow_bias = 0.0025;
        params.fog_enabled = true;
        params.fog_density = 0.05;
        params.fog_color = [0.4, 0.5, 0.6];
        params.lights.push(super::LiveLight {
            id: 999,
            position: [0.0, 1.0, 0.0],
            color: [1.0, 1.0, 1.0],
            intensity: 0.0,
            range: 15.0,
            ..Default::default()
        });
        params.lights.push(super::LiveLight {
            id: 998,
            position: [0.0, 1.0, 80.0],
            color: [1.0, 1.0, 1.0],
            intensity: 5.0,
            range: 2.0,
            ..Default::default()
        });
        for i in 0..20 {
            let d = (20 - i) as f32 * 0.4;
            let is_lite = i % 2 == 1;
            let cast_shadows = i == 0 || i == 1 || i == 2 || i == 3 || i == 4;
            params.lights.push(super::LiveLight {
                id: i as u64 + 1,
                position: [d, 1.0, 0.0],
                color: [1.0, 1.0, 1.0],
                intensity: 2.0,
                range: 15.0,
                direction: [0.0, -1.0, 0.0],
                spot_angle_deg: if i % 3 == 0 { 45.0 } else { 0.0 },
                inner_cone_cos: 0.9,
                is_lite,
                cast_shadows,
                shadow_bias: 0.003,
                shadow_range: if i == 0 { 12.0 } else { 0.0 },
                shadow_resolution: 512,
            ..Default::default()
            });
        }
        let extent = vk::Extent2D {
            width: 1280,
            height: 720,
        };
        let (scene_u, atmo_u, local_shadow_u, jobs) =
            super::build_uniforms_with_local_shadows(&params, extent, &ShL2::default(), 0, [0.0; 4], true);
        let full_count = scene_u.point_light_count[0] as usize;
        let total_count = scene_u.point_light_count[1] as usize;
        assert_eq!(total_count, 20);
        assert!(full_count > 0 && full_count < total_count);
        assert_eq!(scene_u.point_light_count[2], 1);
        assert_eq!(scene_u.point_light_count[3], 4);
        assert!((scene_u.sun_color[3] - 0.0025).abs() < 1e-6);
        assert!((atmo_u.fog_color_density[3] - 0.05).abs() < 1e-6);
        for i in 0..full_count {
            let flags = scene_u.point_lights_color_int[i][3].to_bits();
            assert_eq!((flags >> 7) & 1, 0);
        }
        for i in full_count..total_count {
            let flags = scene_u.point_lights_color_int[i][3].to_bits();
            assert_eq!((flags >> 7) & 1, 1);
        }
        assert!(jobs.len() >= 4 && jobs.len() <= super::MAX_LOCAL_SHADOW_TILES);
        assert!((local_shadow_u.tile_params[0][0] - 0.003).abs() < 1e-6);
        assert!(jobs.iter().all(|j| j.shadow_mode == 1));
    }

    #[test]
    fn area_light_and_reflection_probe_pack_into_scene_uniform() {
        let mut params = LiveSceneParams::default();
        params.lights.push(super::LiveLight {
            id: 42,
            position: [1.0, 4.0, -2.0],
            color: [1.0, 0.9, 0.8],
            intensity: 3.0,
            range: 12.0,
            direction: [0.0, -1.0, 0.0],
            area_shape: 1,
            area_width: 3.0,
            area_height: 1.5,
            area_two_sided: true,
            area_specular_scale: 1.5,
            area_right: [1.0, 0.0, 0.0],
            ..super::LiveLight::default()
        });
        params.reflection_probes.push(super::LiveReflectionProbe {
            id: 99,
            position: [0.0, 2.0, 0.0],
            box_size: [12.0, 6.0, 12.0],
            intensity: 1.25,
            box_projection: true,
            interior: true,
            blend_distance: 1.5,
            sky_color: [0.9, 0.85, 0.8],
            ground_color: [0.2, 0.18, 0.16],
        });
        let (scene_u, _, _, _) = super::build_uniforms_with_local_shadows(&params, vk::Extent2D { width: 1280, height: 720 }, &ShL2::default(), 0, [0.0; 4], true);
        assert_eq!(scene_u.point_light_count[0], 1);
        let flags = scene_u.point_lights_color_int[0][3].to_bits();
        assert_eq!(flags & 3, 2);
        assert_eq!((flags >> 8) & 3, 1);
        assert_eq!((flags >> 10) & 1, 1);
        assert!((scene_u.point_lights_dir_cos_outer[0][3] - 1.5).abs() < 1e-4);
        assert!((scene_u.point_lights_spot_params[0][3] - 0.75).abs() < 1e-4);
        assert_eq!(scene_u.probe_counts[0], 1);
        assert!((scene_u.probe_pos_intensity[0][3] - 1.25).abs() < 1e-4);
        assert!((scene_u.probe_extents_blend[0][0] - 6.0).abs() < 1e-4);
        let pflags = scene_u.probe_sky_flags[0][3].to_bits();
        assert_eq!(pflags & 3, 3);
    }

    #[test]
    fn fog_volume_and_decal_pack_into_scene_uniform() {
        let mut params = LiveSceneParams::default();
        params.fog_volumes.push(super::LiveFogVolume {
            id: 71,
            position: [0.0, 2.0, 0.0],
            extents: [10.0, 4.0, 10.0],
            density: 0.45,
            albedo: [0.8, 0.9, 1.0],
            emission: [0.05, 0.1, 0.15],
            edge_fade: 0.3,
        });
        params.decals.push(super::LiveDecal {
            id: 72,
            position: [1.0, 0.0, 1.0],
            right: [1.0, 0.0, 0.0],
            up: [0.0, 1.0, 0.0],
            forward: [0.0, 0.0, 1.0],
            size: [4.0, 2.0, 4.0],
            color: [1.0, 0.8, 0.1],
            opacity: 0.85,
            fade_angle_deg: 60.0,
            pattern: 2,
        });
        let (scene_u, _, _, _) = super::build_uniforms_with_local_shadows(
            &params,
            vk::Extent2D { width: 1280, height: 720 },
            &ShL2::default(),
            0,
            [0.0; 4],
            true,
        );
        assert_eq!(scene_u.probe_counts[1], 1);
        assert!((scene_u.fog_vol_pos_density[0][3] - 0.45).abs() < 1e-4);
        assert!((scene_u.fog_vol_extents_fade[0][0] - 5.0).abs() < 1e-4);
        assert_eq!(scene_u.probe_counts[2], 1);
        assert!((scene_u.decal_pos_opacity[0][3] - 0.85).abs() < 1e-4);
        assert!((scene_u.decal_right_hx[0][3] - 0.5).abs() < 1e-4);
        let dflags = scene_u.decal_color_params[0][3].to_bits();
        assert_eq!(dflags & 15, 2);
    }

    #[test]
    fn light_tile_masks_clips_near_plane_without_full_screen_broadcast() {
        let view = super::Mat4::look_at_rh(super::Vec3::ZERO, super::Vec3::NEG_Z, super::Vec3::Y);
        let proj = super::Mat4::perspective_rh(60.0f32.to_radians(), 16.0 / 9.0, 0.1, 100.0);
        let vp = proj * view;
        let range = 4.0f32;
        let lights = [[6.0, 0.0, -1.0, 1.0 / (range * range)]];
        let masks = super::build_light_tile_masks(&vp, &lights);
        let mut active_tiles = 0usize;
        let mut left_half_active = 0usize;
        for ty in 0..super::LIGHT_TILE_ROWS {
            for tx in 0..super::LIGHT_TILE_COLS {
                let tile_id = ty * super::LIGHT_TILE_COLS + tx;
                let lane = (tile_id & 1) * 2;
                if (masks[tile_id >> 1][lane] & 1) != 0 {
                    active_tiles += 1;
                    if tx < super::LIGHT_TILE_COLS / 2 {
                        left_half_active += 1;
                    }
                }
            }
        }
        assert!(active_tiles > 0);
        assert!(active_tiles < super::LIGHT_TILE_COLS * super::LIGHT_TILE_ROWS);
        assert_eq!(left_half_active, 0);
    }

    #[test]
    fn custom_postfx_wgsl_validation_is_non_fatal_on_invalid_source() {
        let ok_spec = super::CustomPostFxPassSpec {
            name: "ok".to_string(),
            wgsl: "@vertex fn vs_custom_postfx(@builtin(vertex_index) v: u32) -> @builtin(position) vec4<f32> { return vec4<f32>(0.0, 0.0, 0.0, 1.0); } @fragment fn fs_custom_postfx() -> @location(0) vec4<f32> { return vec4<f32>(1.0); }".to_string(),
            enabled: true,
            params: [0.0; 16],
        };
        assert!(super::validate_custom_postfx_wgsl(&ok_spec).is_ok());
        let bad_spec = super::CustomPostFxPassSpec {
            name: "bad".to_string(),
            wgsl: "this is not valid wgsl {{{".to_string(),
            enabled: true,
            params: [0.0; 16],
        };
        let stub_spec = super::CustomPostFxPassSpec {
            name: "stub".to_string(),
            wgsl: super::CUSTOM_POSTFX_PASSTHROUGH_STUB.to_string(),
            enabled: true,
            params: [0.0; 16],
        };
        assert!(super::validate_custom_postfx_wgsl(&stub_spec).is_ok());
        let bad = super::validate_custom_postfx_wgsl(&bad_spec);
        assert!(bad.is_err());
        if let Err(err) = bad {
            let msg = format!("{err}");
            assert!(!msg.trim().is_empty());
        }
        assert_eq!(super::compute_dynamic_ubo_stride(96, 256), 256);
        assert_eq!(super::compute_dynamic_ubo_stride(96, 512), 512);
        assert_eq!(super::compute_dynamic_ubo_stride(300, 256), 512);
        assert_eq!(super::compute_dynamic_ubo_stride(96, 64), 128);
    }

    #[test]
    fn shadow_distance_and_focus_distance_goal_zoom_clearing_behave_as_expected() {
        let mut params = LiveSceneParams::default();
        assert!((params.shadow_distance - 24.0).abs() < 1e-6);

        let extent = vk::Extent2D {
            width: 1280,
            height: 720,
        };
        let (u_default, _) = build_uniforms(&params, extent, &ShL2::default(), 0, [0.0; 4], false);
        params.shadow_distance = 96.0;
        let (u_wide, _) = build_uniforms(&params, extent, &ShL2::default(), 0, [0.0; 4], false);
        assert_ne!(u_default.light_view_proj, u_wide.light_view_proj);

        params.teleport_focus_to([4.0, 1.0, -2.0], Some(6.0));
        assert_eq!(params.focus_distance_goal, Some(6.0));

        params.orbit(0.3, 0.1, 0.0);
        assert_eq!(params.focus_distance_goal, Some(6.0));

        params.pan_camera(1.0, 0.5);
        assert_eq!(params.focus_target_goal, None);
        assert_eq!(params.focus_distance_goal, Some(6.0));

        params.orbit(0.0, 0.0, -1.5);
        assert_eq!(params.focus_distance_goal, None);
    }

    #[test]
    fn wave1b_push_constants_orm_ao_and_gpu_custom_mesh_fast_path() {
        assert_eq!(std::mem::size_of::<super::ObjectPushConstants>(), 128);
        assert!(std::mem::size_of::<super::ObjectPushConstants>() <= 128);
        assert_eq!(std::mem::size_of::<super::OutlinePushConstants>(), 80);
        assert_eq!(std::mem::size_of::<super::ParticleUniform>() % 16, 0);
        assert_eq!(std::mem::size_of::<super::PbrMaterialUniform>(), 160);
        assert_eq!(super::DEBUG_LINE_MAX_VERTICES, 65536);

        let mat_default = super::SceneObjectMaterial::default();
        assert!(!mat_default.has_packed_ao);
        let u_default = super::PbrMaterialUniform::from_material_full(&mat_default, false, false, false, false);
        assert!((u_default.alpha_params[3] - 0.0).abs() < 1e-6);

        let mut mat_ao = mat_default.clone();
        mat_ao.has_packed_ao = true;
        let u_ao = super::PbrMaterialUniform::from_material_full(&mat_ao, false, false, false, false);
        assert!((u_ao.alpha_params[3] - 1.0).abs() < 1e-6);

        let cpu = std::sync::Arc::new(crate::mesh::CpuMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            colors: Vec::new(),
            indices: vec![0, 1, 2],
            ..crate::mesh::CpuMesh::default()
        });
        let local_split = crate::mesh::SplitMesh::build_local_custom(&cpu);
        assert_eq!(local_split.positions.len(), 3);
        assert_eq!(local_split.indices.len(), 3);
        let (outline_v, outline_i) = super::build_local_custom_outline(&cpu);
        assert_eq!(outline_v.len(), 3);
        assert_eq!(outline_i.len(), 3);

        let mut params = LiveSceneParams::default();
        params.custom_meshes.insert("models/door.glb".to_string(), std::sync::Arc::clone(&cpu));
        params.objects = vec![
            crate::mesh::LiveSceneObject {
                id: 1,
                ..crate::mesh::LiveSceneObject::default()
            },
            crate::mesh::LiveSceneObject {
                id: 2,
                mesh_path: Some("models/door.glb".to_string()),
                position: [1.0, 0.0, 0.0],
                ..crate::mesh::LiveSceneObject::default()
            },
        ];

        let prims_before = super::primitive_objects_only(&params.objects, &params.custom_meshes);
        assert_eq!(prims_before.len(), 1);
        assert_eq!(prims_before[0].id, 1);
        let hash_before = super::custom_shadow_hash(&params.objects, &params.custom_meshes);

        let mut moved = params.clone();
        moved.objects[1].position[0] = 5.0;
        let prims_after = super::primitive_objects_only(&moved.objects, &moved.custom_meshes);
        assert_eq!(prims_before, prims_after);
        let hash_after = super::custom_shadow_hash(&moved.objects, &moved.custom_meshes);
        assert_ne!(hash_before, hash_after);

        let mut same_clone = params.clone();
        assert_eq!(params, same_clone);
        same_clone.custom_meshes.insert(
            "models/door.glb".to_string(),
            std::sync::Arc::new((*cpu).clone()),
        );
        assert_ne!(params, same_clone);
    }

    #[test]
    fn wave1b_capsule_hemispheres_and_model_collider_wireframes() {
        let capsule = super::DebugWireframeCollider {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            shape: 2,
            color: [0.0, 1.0, 0.0, 1.0],
            custom_edges: None,
        };
        let cap_lines = super::build_collider_wireframe_lines(&[capsule]);
        assert!(!cap_lines.is_empty());
        let max_y = cap_lines.iter().map(|v| v.position[1]).fold(f32::NEG_INFINITY, f32::max);
        let min_y = cap_lines.iter().map(|v| v.position[1]).fold(f32::INFINITY, f32::min);
        assert!(max_y > 0.9, "capsule top hemisphere expected > 0.9, got {}", max_y);
        assert!(min_y < -0.9, "capsule bottom hemisphere expected < -0.9, got {}", min_y);

        let model_custom = super::DebugWireframeCollider {
            position: [2.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [2.0, 2.0, 2.0],
            shape: 4,
            color: [0.0, 1.0, 1.0, 1.0],
            custom_edges: Some(std::sync::Arc::new(vec![
                ([0.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
                ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
            ])),
        };
        let custom_lines = super::build_collider_wireframe_lines(&[model_custom]);
        assert_eq!(custom_lines.len(), 4);
        assert!((custom_lines[0].position[0] - 2.0).abs() < 1e-5);
        assert!((custom_lines[1].position[0] - 4.0).abs() < 1e-5);

        let model_fallback = super::DebugWireframeCollider {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            scale: [1.0, 1.0, 1.0],
            shape: 4,
            color: [1.0, 0.5, 0.0, 1.0],
            custom_edges: None,
        };
        let fallback_lines = super::build_collider_wireframe_lines(&[model_fallback]);
        assert_eq!(fallback_lines.len(), 24);
    }

    #[test]
    fn wave1b_infinite_zoom_frustum_culling_and_params_contract() {
        let mut params = super::LiveSceneParams::default();
        assert_eq!(params.ui_pixels_per_point, 1.0);
        assert!(!params.playtest_foreground);
        assert_eq!(params.scene_revision, 0);

        let initial_target = bbe_core::Vec3::from_array(params.camera_target);
        params.camera_dist = 1.0;
        params.zoom_infinite(2.0);
        assert!((params.camera_dist - 0.5).abs() < 1e-5);
        assert_eq!(params.camera_target, initial_target.to_array());

        params.zoom_infinite(4.0);
        assert!((params.camera_dist - 0.35).abs() < 1e-5);
        let moved_target = bbe_core::Vec3::from_array(params.camera_target);
        assert!((moved_target - initial_target).length() > 0.2);

        params.camera_dist = 1000.0;
        params.zoom_infinite(0.1);
        assert!((params.camera_dist - 2500.0).abs() < 1e-3);

        params.camera_dist = 0.35;
        params.camera_near = 0.1;
        let extent = ash::vk::Extent2D {
            width: 1280,
            height: 720,
        };
        params.bloom_intensity = 0.004;
        let pfx_no_bloom = super::build_postfx_uniform(
            &params,
            extent,
            None,
            ash::vk::Format::R8G8B8A8_UNORM,
            1,
            [0.0; 4],
        );
        assert_eq!(pfx_no_bloom.post_params_b[2], 0.0);
        assert!((pfx_no_bloom.near_plane - 0.05).abs() < 1e-5);

        let vp = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let planes = super::extract_frustum_planes(&vp);
        let target = params.camera_target();
        assert!(super::sphere_in_frustum(&planes, target, 0.5));
        assert!(!super::sphere_in_frustum(
            &planes,
            target + bbe_core::Vec3::new(0.0, 5000.0, 0.0),
            0.5
        ));
    }

    #[test]
    fn separate_ao_uniform_and_sampler_dedup_key_behave_as_expected() {
        use crate::texture_cache::{SamplerFilter, SamplerWrap};

        let mut mat = super::SceneObjectMaterial::default();
        mat.ao_path = Some("textures/ao.png".to_string());
        mat.ao_strength = 0.65;
        mat.texture_wrap_u = SamplerWrap::ClampToEdge;
        mat.texture_wrap_v = SamplerWrap::MirroredRepeat;
        mat.texture_filter = SamplerFilter::Nearest;

        let u = super::PbrMaterialUniform::from_material_with_ao(
            &mat, true, false, false, false, true,
        );
        assert!((u.ao_params[0] - 1.0).abs() < 1e-6);
        assert!((u.ao_params[1] - 0.65).abs() < 1e-6);

        let key_a = super::MaterialDedupKey::from_material(&mat);
        let mut mat_b = mat.clone();
        mat_b.texture_filter = SamplerFilter::Linear;
        let key_b = super::MaterialDedupKey::from_material(&mat_b);
        assert_ne!(key_a, key_b);

        let mut mat_c = mat.clone();
        mat_c.ao_strength = 0.25;
        assert_ne!(key_a, super::MaterialDedupKey::from_material(&mat_c));

        let mut params = LiveSceneParams::default();
        params.object_materials.insert(1, mat);
        assert!(super::should_use_object_batches(&params));
    }

    #[test]
    fn task4_material_uniform_std140_and_cull_mode_behavior() {
        assert_eq!(std::mem::size_of::<super::PbrMaterialUniform>(), 160);
        assert_eq!(std::mem::size_of::<super::PbrMaterialUniform>() % 16, 0);
        assert!(std::mem::size_of::<super::PbrMaterialUniform>() <= super::MATERIAL_UBO_STRIDE);

        let mut mat = super::SceneObjectMaterial::default();
        mat.uv_scale = [3.0, 2.0];
        mat.uv_offset = [0.25, -0.5];
        mat.normal_scale = 2.5;
        mat.specular = 0.75;
        mat.unshaded = true;
        mat.vertex_color_use_as_albedo = true;
        mat.clearcoat = 0.85;
        mat.clearcoat_roughness = 0.08;
        mat.subsurface = 0.35;
        mat.transmission = 0.2;
        mat.anisotropy = 0.6;
        mat.foliage_wind_sway = 0.4;
        mat.detail_scale = 16.0;
        mat.detail_strength = 0.5;
        mat.metallic_path = Some("tex/metal.png".to_string());
        mat.metallic_channel = 0;
        mat.roughness_path = Some("tex/rough.png".to_string());
        mat.roughness_channel = 3;
        mat.cull_mode = crate::MaterialCullMode::Front;

        let u = super::PbrMaterialUniform::from_material_complete(
            &mat, true, false, true, false, false, true, true,
        );
        assert_eq!(u.uv_transform, [3.0, 2.0, 0.25, -0.5]);
        assert_eq!(u.pbr_params, [2.5, 0.75, 1.0, 1.0]);
        assert_eq!(u.surface_ext, [0.85, 0.08, 0.35, 0.2]);
        assert_eq!(u.surface_ext2, [0.6, 0.4, 16.0, 0.5]);
        assert_eq!(u.channel_params, [0.0, 3.0, 0.0, 0.0]);
        assert!((u.ao_params[2] - 1.0).abs() < 1e-6);
        assert!((u.ao_params[3] - 1.0).abs() < 1e-6);

        let k1 = super::MaterialDedupKey::from_material(&mat);
        let mut mat2 = mat.clone();
        mat2.specular = 0.25;
        assert_ne!(k1, super::MaterialDedupKey::from_material(&mat2));

        assert_eq!(
            crate::MaterialCullMode::Back.flipped_for_negative_scale(),
            crate::MaterialCullMode::Front
        );
        assert_eq!(
            crate::MaterialCullMode::Front.flipped_for_negative_scale(),
            crate::MaterialCullMode::Back
        );
        assert_eq!(
            crate::MaterialCullMode::Disabled.flipped_for_negative_scale(),
            crate::MaterialCullMode::Disabled
        );

        let mut obj = crate::LiveSceneObject::default();
        obj.cull_mode = crate::MaterialCullMode::Front;
        let (_mesh, batches) = super::build_scene_mesh_batches(&[obj], &std::collections::HashMap::new());
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].cull_mode, crate::MaterialCullMode::Front);
    }

    #[test]
    fn task5_geometry_culling_visibility_layers_transparency_lod_and_overlay() {
        let mut params = LiveSceneParams::default();
        params.camera_dist = 10.0;
        params.camera_yaw = 0.0;
        params.camera_pitch = 0.0;
        params.camera_target = [0.0, 0.0, 0.0];
        let cam_pos = params.camera_position();
        let vp = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let planes = super::extract_frustum_planes(&vp);

        let offscreen = bbe_core::Vec3::new(12.0, 0.0, 0.0);
        assert!(super::should_cull_geometry(
            &planes,
            cam_pos,
            super::DEFAULT_CULL_MASK,
            offscreen,
            0.5,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            1,
        ));
        assert!(!super::should_cull_geometry(
            &planes,
            cam_pos,
            super::DEFAULT_CULL_MASK,
            offscreen,
            0.5,
            0.0,
            0.0,
            0.0,
            1.0,
            12.0,
            1,
        ));

        let origin = bbe_core::Vec3::ZERO;
        assert!(super::should_cull_geometry(
            &planes,
            cam_pos,
            super::DEFAULT_CULL_MASK,
            origin,
            0.5,
            0.0,
            15.0,
            0.0,
            1.0,
            0.0,
            1,
        ));
        assert!(!super::should_cull_geometry(
            &planes,
            cam_pos,
            super::DEFAULT_CULL_MASK,
            origin,
            0.5,
            0.0,
            15.0,
            0.0,
            0.5,
            0.0,
            1,
        ));
        assert!(super::should_cull_geometry(
            &planes,
            cam_pos,
            super::DEFAULT_CULL_MASK,
            origin,
            0.5,
            0.0,
            0.0,
            8.0,
            1.0,
            0.0,
            1,
        ));
        assert!(!super::should_cull_geometry(
            &planes,
            cam_pos,
            super::DEFAULT_CULL_MASK,
            origin,
            0.5,
            0.0,
            0.0,
            8.0,
            2.0,
            0.0,
            1,
        ));

        assert!(super::should_cull_geometry(
            &planes,
            cam_pos,
            1 << 2,
            origin,
            0.5,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            1 << 0,
        ));
        assert!(!super::should_cull_geometry(
            &planes,
            cam_pos,
            (1 << 0) | (1 << 2),
            origin,
            0.5,
            0.0,
            0.0,
            0.0,
            1.0,
            0.0,
            1 << 2,
        ));

        assert!(super::should_cull_geometry(
            &planes,
            cam_pos,
            super::DEFAULT_CULL_MASK,
            origin,
            0.5,
            1.0,
            0.0,
            0.0,
            1.0,
            0.0,
            1,
        ));

        let (eff_op, eff_mode) = super::effective_alpha_and_opacity(0.8, 0, 0.5);
        assert!((eff_op - 0.4).abs() < 1e-6);
        assert_eq!(eff_mode, 2);

        let mut lod_mat = super::SceneObjectMaterial::default();
        lod_mat.lod_bias = 4.0;
        let lod_u = super::PbrMaterialUniform::from_material(&lod_mat, true, false);
        assert!((lod_u.channel_params[2] - (-2.0)).abs() < 1e-5);

        let mut obj_opaque_with_overlay = crate::LiveSceneObject::default();
        obj_opaque_with_overlay.id = 10;
        obj_opaque_with_overlay.position = [0.0, 0.0, 0.0];

        let mut obj_semi_trans = crate::LiveSceneObject::default();
        obj_semi_trans.id = 11;
        obj_semi_trans.position = [0.0, 0.0, 0.0];
        obj_semi_trans.transparency = 0.4;

        let mut obj_full_trans = crate::LiveSceneObject::default();
        obj_full_trans.id = 12;
        obj_full_trans.position = [0.0, 0.0, 0.0];
        obj_full_trans.transparency = 1.0;

        let mut ov = super::SceneObjectMaterial::default();
        ov.alpha_mode = 2;
        ov.opacity = 0.35;
        ov.unshaded = true;
        params.object_overlay_materials.insert(10, ov);

        let objs = [obj_opaque_with_overlay, obj_semi_trans, obj_full_trans];
        let (_mesh, batches) =
            super::build_scene_mesh_batches(&objs, &std::collections::HashMap::new());
        let (opaque, blend) = super::plan_batch_draws(&params, &batches, &planes, cam_pos);
        assert_eq!(opaque, vec![0]);
        assert_eq!(blend.len(), 2);
        assert!(blend.iter().any(|b| b.idx == 0 && b.is_overlay));
        assert!(blend.iter().any(|b| b.idx == 1 && !b.is_overlay));
        assert!(!blend.iter().any(|b| b.idx == 2));
    }

    #[test]
    fn format_material_diag_line_ok_case() {
        let mut mat = super::SceneObjectMaterial::default();
        mat.albedo_tex_path = Some("assets/wood_albedo.png".to_string());
        mat.base_color = [0.8, 0.5, 0.25];
        mat.metallic = 0.1;
        mat.roughness = 0.65;
        let line = super::format_material_diag_line(
            3,
            super::MAX_MATERIAL_SLOTS,
            false,
            &mat,
            "ok(512x512, mips=10)",
        );
        assert_eq!(
            line,
            format!("[MAT_DIAG] slot=3/{} overflow=false albedo_path=assets/wood_albedo.png decode_upload=ok(512x512, mips=10) base_color=[0.800,0.500,0.250] metallic=0.100 roughness=0.650", super::MAX_MATERIAL_SLOTS)
        );
    }

    #[test]
    fn format_material_diag_line_decode_error_case() {
        let mut mat = super::SceneObjectMaterial::default();
        mat.albedo_tex_path = Some("assets/corrupt.ktx".to_string());
        mat.base_color = [1.0, 1.0, 1.0];
        mat.metallic = 0.0;
        mat.roughness = 0.9;
        let line = super::format_material_diag_line(
            7,
            super::MAX_MATERIAL_SLOTS,
            false,
            &mat,
            "err_decode(failed to decode image bytes: unsupported)",
        );
        assert_eq!(
            line,
            format!("[MAT_DIAG] slot=7/{} overflow=false albedo_path=assets/corrupt.ktx decode_upload=err_decode(failed to decode image bytes: unsupported) base_color=[1.000,1.000,1.000] metallic=0.000 roughness=0.900", super::MAX_MATERIAL_SLOTS)
        );
    }

    #[test]
    fn format_material_diag_line_slot_overflow_case() {
        let mut mat = super::SceneObjectMaterial::default();
        mat.albedo_tex_path = None;
        mat.base_color = [0.2, 0.3, 0.4];
        mat.metallic = 0.5;
        mat.roughness = 0.3;
        let line = super::format_material_diag_line(
            super::MAX_MATERIAL_SLOTS,
            super::MAX_MATERIAL_SLOTS,
            true,
            &mat,
            "slot_overflow_fallback_0",
        );
        assert_eq!(
            line,
            format!(
                "[MAT_DIAG] slot={}/{} overflow=true albedo_path=<none> decode_upload=slot_overflow_fallback_0 base_color=[0.200,0.300,0.400] metallic=0.500 roughness=0.300",
                super::MAX_MATERIAL_SLOTS,
                super::MAX_MATERIAL_SLOTS,
            )
        );
    }
    #[test]
    fn primitive_overlay_push_constants_forward_metallic_and_roughness() {
        let mut ov = super::SceneObjectMaterial::default();
        ov.base_color = [0.2, 0.7, 0.9];
        ov.metallic = 0.85;
        ov.roughness = 0.22;
        ov.receive_shadows = false;

        let pc = super::ObjectPushConstants::for_primitive_overlay(&ov);
        let expected_base = crate::mesh::srgb_to_linear_rgb([0.2, 0.7, 0.9]);
        assert_eq!(
            pc.base_color_metallic,
            [expected_base[0], expected_base[1], expected_base[2], 0.85]
        );
        assert_eq!(pc.emissive_roughness, [0.0, 0.0, 0.0, 0.22]);
        assert_eq!(pc.obj_flags[0], 0.0);
        assert_eq!(pc.obj_flags[1], 1.0);
    }

    #[test]
    fn playtest_camera_override_orthographic_and_clip_clamps() {
        let mut params = LiveSceneParams::default();
        params.active_camera_override = Some(super::PlaytestCameraOverride {
            position: [0.0, 5.0, 10.0],
            rotation_deg: [0.0, 0.0, 0.0],
            fov_deg: 60.0,
            near_clip: 0.01,
            far_clip: 5000.0,
            cull_mask: super::DEFAULT_CULL_MASK,
            orthographic: false,
            ortho_size: 8.0,
            clear_color: Some([0.1, 0.2, 0.3]),
        });
        let persp_vp = params.view_proj_matrix(16.0 / 9.0);
        assert!((persp_vp[2][3] + 1.0).abs() < 1e-5);

        let extent = vk::Extent2D {
            width: 1920,
            height: 1080,
        };
        let full_vp = super::resolve_viewport_3d(None, extent);
        let pfx_persp = super::build_postfx_uniform(
            &params,
            extent,
            full_vp,
            vk::Format::R8G8B8A8_UNORM,
            0,
            [0.0; 4],
        );
        assert!((pfx_persp.near_plane - 0.01).abs() < 1e-6);
        assert!((pfx_persp.far_plane - 5000.0).abs() < 1e-3);
        assert_eq!(pfx_persp.camera_velocity[3], 0.0);

        params.active_camera_override.as_mut().unwrap().orthographic = true;
        let ortho_vp = params.view_proj_matrix(16.0 / 9.0);
        assert_ne!(persp_vp, ortho_vp);
        assert!(ortho_vp[2][3].abs() < 1e-5);
        assert!((ortho_vp[3][3] - 1.0).abs() < 1e-5);

        let pfx_ortho = super::build_postfx_uniform(
            &params,
            extent,
            full_vp,
            vk::Format::R8G8B8A8_UNORM,
            0,
            [0.0; 4],
        );
        assert_eq!(pfx_ortho.camera_velocity[3], 1.0);
    }

    #[test]
    fn phase7_tight_aabb_and_static_custom_batching_work_cleanly() {
        let wall_model = bbe_core::Mat4::from_scale_rotation_translation(
            bbe_core::Vec3::new(10.0, 3.0, 0.2),
            bbe_core::Quat::IDENTITY,
            bbe_core::Vec3::new(0.0, 1.5, 0.0),
        );
        let (center, radius, bmin, bmax) =
            super::transform_bounds_aabb(&wall_model, [-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]);
        assert!((center - bbe_core::Vec3::new(0.0, 1.5, 0.0)).length() < 1e-4);
        assert!((bmax.z - bmin.z - 0.2).abs() < 1e-4);
        assert!(
            (bmax.z - bmin.z) < radius * 0.1,
            "tight AABB Z extent must stay thin instead of inflating to bounding sphere diameter"
        );

        let mut params = LiveSceneParams::default();
        let tri_mesh = std::sync::Arc::new(crate::mesh::CpuMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            colors: Vec::new(),
            indices: vec![0, 1, 2],
            ..crate::mesh::CpuMesh::default()
        });
        params.custom_meshes.insert("part.glb".to_string(), tri_mesh);
        params.objects.clear();
        for i in 0..5u64 {
            let mut obj = crate::mesh::LiveSceneObject::default();
            obj.id = i + 1;
            obj.mesh_path = Some("part.glb".to_string());
            obj.position = [i as f32 * 2.0, 0.0, 0.0];
            params.objects.push(obj);
        }
        params.selected_ids = vec![3];
        let custom_draw_indices: Vec<(usize, usize, Option<usize>)> =
            (0..5).map(|i| (i, 1, None)).collect();
        let planned = super::plan_static_custom_batches(&params, &custom_draw_indices);
        assert_eq!(planned.len(), 1);
        assert_eq!(planned[0].obj_indices.len(), 4);
        assert!(!planned[0].obj_indices.contains(&2));
        assert_eq!(planned[0].split.indices.len(), 12);
        assert!(planned[0].split.positions.len() <= u16::MAX as usize);
    }

    #[test]
    fn phase7_coarse_occluder_grid_culls_object_behind_solid_wall() {
        let mut params = LiveSceneParams::default();
        params.camera_target = [0.0, 1.5, 0.0];
        params.camera_dist = 6.0;
        params.camera_yaw = 0.0;
        params.camera_pitch = 0.0;
        let vp = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let mut grid = crate::spatial_bvh::CoarseOccluderGrid::default();
        grid.rasterize_inner_aabb(
            &vp,
            bbe_core::Vec3::new(-4.0, -1.0, -0.5),
            bbe_core::Vec3::new(4.0, 4.0, 0.5),
        );
        assert!(grid.is_active());
        assert!(
            grid.is_aabb_occluded(
                &vp,
                bbe_core::Vec3::new(-0.5, 1.0, -4.0),
                bbe_core::Vec3::new(0.5, 2.0, -3.0),
            ),
            "object directly behind large solid wall must be occluded"
        );
        assert!(
            !grid.is_aabb_occluded(
                &vp,
                bbe_core::Vec3::new(-0.5, 1.0, 2.0),
                bbe_core::Vec3::new(0.5, 2.0, 3.0),
            ),
            "object in front of wall must remain visible"
        );
    }

    #[test]
    fn phase_c5_skin_palettes_params_equality_and_default() {
        let a = LiveSceneParams::default();
        let mut b = LiveSceneParams::default();
        assert_eq!(a.skin_palettes_version, 0);
        assert!(a.skin_palettes.is_empty());
        assert_eq!(a, b);

        b.skin_palettes_version = 1;
        assert_ne!(a, b);

        b.skin_palettes_version = 0;
        b.skin_palettes.insert(
            7,
            vec![
                [1.0, 0.0, 0.0, 2.0],
                [0.0, 1.0, 0.0, 3.0],
                [0.0, 0.0, 1.0, 4.0],
            ],
        );
        assert_ne!(a, b);

        let mut c = b.clone();
        assert_eq!(b, c);
        c.skin_palettes_version = 2;
        assert_ne!(b, c);
    }

    #[test]
    fn phase_c5_pack_skin_palettes_slot0_identity_and_clamping() {
        let mut palettes = std::collections::HashMap::new();
        palettes.insert(
            20,
            vec![
                [2.0, 0.0, 0.0, 1.0],
                [0.0, 2.0, 0.0, 2.0],
                [0.0, 0.0, 2.0, 3.0],
            ],
        );
        palettes.insert(
            5,
            vec![
                [1.0, 0.0, 0.0, 5.0],
                [0.0, 1.0, 0.0, 6.0],
                [0.0, 0.0, 1.0, 7.0],
                [1.0, 0.0, 0.0, 8.0],
                [0.0, 1.0, 0.0, 9.0],
                [0.0, 0.0, 1.0, 10.0],
            ],
        );
        let mut out_buf = Vec::new();
        let mut out_offsets = std::collections::HashMap::new();
        let total = super::pack_skin_palettes(&palettes, &mut out_buf, &mut out_offsets);
        assert_eq!(total, 4);
        assert_eq!(out_buf.len(), 12);
        assert_eq!(out_buf[0], [1.0, 0.0, 0.0, 0.0]);
        assert_eq!(out_buf[1], [0.0, 1.0, 0.0, 0.0]);
        assert_eq!(out_buf[2], [0.0, 0.0, 1.0, 0.0]);
        assert_eq!(out_offsets.get(&5), Some(&(1, 2)));
        assert_eq!(out_offsets.get(&20), Some(&(3, 1)));
        assert_eq!(out_buf[3], [1.0, 0.0, 0.0, 5.0]);
        assert_eq!(out_buf[9], [2.0, 0.0, 0.0, 1.0]);

        let mut huge = std::collections::HashMap::new();
        huge.insert(1, vec![[0.0, 0.0, 0.0, 0.0]; (super::MAX_SKIN_JOINTS_PER_FRAME + 100) * 3]);
        huge.insert(2, vec![[1.0, 0.0, 0.0, 0.0]; 3]);
        let clamped_total = super::pack_skin_palettes(&huge, &mut out_buf, &mut out_offsets);
        assert_eq!(clamped_total, super::MAX_SKIN_JOINTS_PER_FRAME);
        assert_eq!(out_buf.len(), super::MAX_SKIN_JOINTS_PER_FRAME * 3);
        assert_eq!(
            out_offsets.get(&1),
            Some(&(1, (super::MAX_SKIN_JOINTS_PER_FRAME - 1) as u32))
        );
        assert_eq!(out_offsets.get(&2), None);
    }

    #[test]
    fn phase_d9_focus_bounds_perspective_frames_radius_and_clears_on_manual_input() {
        let mut params = LiveSceneParams::default();
        params.is_ortho = false;
        params.camera_fov_deg = 60.0;
        let radius = 2.5_f32;
        let target = [8.0, 3.0, -5.0];
        let half_fov = (60.0_f32.to_radians() * 0.5).clamp(0.1, 1.4);
        let expected_dist = (radius / half_fov.sin() * 1.15).clamp(0.5, 2500.0);

        params.teleport_focus_to_bounds(target, radius, 16.0 / 9.0);
        assert_eq!(params.focus_target_goal, Some(target));
        assert!((params.focus_distance_goal.unwrap() - expected_dist).abs() < 1e-4);

        for _ in 0..160 {
            if !params.tick_camera_smooth(0.016) {
                break;
            }
        }
        assert!(!params.tick_camera_smooth(0.016));
        assert_eq!(params.camera_target, target);
        assert!((params.camera_dist - expected_dist).abs() < 1e-3);

        let vp = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let clip = vp * bbe_core::Vec4::new(target[0], target[1], target[2], 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() < 1e-3);
        assert!(ndc.y.abs() < 1e-3);
        assert!(ndc.z > 0.0 && ndc.z < 1.0);

        params.teleport_focus_to_bounds([20.0, 1.0, 2.0], 1.0, 16.0 / 9.0);
        assert!(params.focus_target_goal.is_some());
        assert!(params.focus_distance_goal.is_some());
        params.pan_camera(1.0, 0.0);
        assert_eq!(params.focus_target_goal, None);
        params.zoom_infinite(1.25);
        assert_eq!(params.focus_distance_goal, None);
    }

    #[test]
    fn phase_d9_focus_orthographic_frames_sixty_percent_without_clipping() {
        let mut params = LiveSceneParams::default();
        params.is_ortho = true;
        params.camera_yaw = 0.0;
        params.camera_pitch = 0.0;
        let target = [12.0, -5.0, 0.0];
        let radius = 3.0_f32;

        params.teleport_focus_to_bounds(target, radius, 16.0 / 9.0);
        for _ in 0..160 {
            if !params.tick_camera_smooth(0.016) {
                break;
            }
        }
        assert!(!params.tick_camera_smooth(0.016));
        assert_eq!(params.camera_target, target);

        let (near, far, half_h) = params.editor_clip_planes();
        assert!((radius / half_h - 0.60).abs() < 1e-3);
        assert!(params.camera_dist - radius > near);
        assert!(params.camera_dist + radius < far);

        let vp = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let center_clip = vp * bbe_core::Vec4::new(target[0], target[1], target[2], 1.0);
        assert!(center_clip.x.abs() < 1e-3);
        assert!(center_clip.y.abs() < 1e-3);
        assert!(center_clip.z > 0.0 && center_clip.z < 1.0);

        let top_clip = vp * bbe_core::Vec4::new(target[0], target[1] + radius, target[2], 1.0);
        let bot_clip = vp * bbe_core::Vec4::new(target[0], target[1] - radius, target[2], 1.0);
        assert!((top_clip.y - 0.60).abs() < 1e-3);
        assert!((bot_clip.y + 0.60).abs() < 1e-3);

        let front_clip = vp * bbe_core::Vec4::new(target[0], target[1], target[2] + radius, 1.0);
        let back_clip = vp * bbe_core::Vec4::new(target[0], target[1], target[2] - radius, 1.0);
        assert!(front_clip.z > 0.0 && front_clip.z < 1.0);
        assert!(back_clip.z > 0.0 && back_clip.z < 1.0);

        params.camera_fov_deg = 90.0;
        let persp_dist = (radius / (45.0_f32.to_radians()).sin()) * 1.35;
        params.teleport_focus_to(target, Some(persp_dist));
        for _ in 0..160 {
            if !params.tick_camera_smooth(0.016) {
                break;
            }
        }
        let (_, _, converted_half_h) = params.editor_clip_planes();
        assert!(converted_half_h > radius);
    }

    #[test]
    fn phase_d9_focus_camera_override_perspective_and_orthographic() {
        let mut params = LiveSceneParams::default();
        params.active_camera_override = Some(super::PlaytestCameraOverride {
            position: [0.0, 2.0, 10.0],
            rotation_deg: [0.0, 0.0, 0.0],
            fov_deg: 50.0,
            near_clip: 0.1,
            far_clip: 500.0,
            cull_mask: u32::MAX,
            orthographic: false,
            ortho_size: 5.0,
            clear_color: None,
        });

        let target = [6.0, 4.0, -8.0];
        let radius = 2.0_f32;
        let expected_dist = params.framing_distance_for_radius(radius, 16.0 / 9.0);
        params.teleport_focus_to_bounds(target, radius, 16.0 / 9.0);
        assert!(params.tick_camera_smooth(0.016));
        for _ in 0..160 {
            if !params.tick_camera_smooth(0.016) {
                break;
            }
        }
        assert!(!params.tick_camera_smooth(0.016));
        assert_eq!(params.focus_target_goal, None);
        assert_eq!(params.focus_distance_goal, None);

        let cam = params.active_camera_override.unwrap();
        assert!((cam.position[0] - target[0]).abs() < 1e-2);
        assert!((cam.position[1] - target[1]).abs() < 1e-2);
        assert!((cam.position[2] - (target[2] + expected_dist)).abs() < 1e-2);

        let vp = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let clip = vp * bbe_core::Vec4::new(target[0], target[1], target[2], 1.0);
        let ndc = clip.truncate() / clip.w;
        assert!(ndc.x.abs() < 1e-2);
        assert!(ndc.y.abs() < 1e-2);
        assert!(ndc.z > 0.0 && ndc.z < 1.0);

        params.active_camera_override.as_mut().unwrap().orthographic = true;
        params.teleport_focus_to_bounds([1.0, -2.0, -4.0], 3.0, 16.0 / 9.0);
        for _ in 0..160 {
            if !params.tick_camera_smooth(0.016) {
                break;
            }
        }
        let ortho_cam = params.active_camera_override.unwrap();
        assert!((ortho_cam.ortho_size - (3.0 / 0.60)).abs() < 1e-2);
        let vp_ortho = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let ortho_top = vp_ortho * bbe_core::Vec4::new(1.0, -2.0 + 3.0, -4.0, 1.0);
        assert!((ortho_top.y - 0.60).abs() < 1e-2);
        assert!(ortho_top.z > 0.0 && ortho_top.z < 1.0);
    }

    #[test]
    fn effective_render_scale_caps_low_tier_default_without_overriding_explicit_scale() {
        let low = crate::quirks::DeviceQuirks::detect(
            crate::quirks::DeviceQuirks::VENDOR_ARM,
            "Mali-G52 MC2",
            ash::vk::make_api_version(0, 1, 1, 130),
        );
        let mid = crate::quirks::DeviceQuirks::detect(
            crate::quirks::DeviceQuirks::VENDOR_ARM,
            "Mali-G68 MC4",
            ash::vk::make_api_version(0, 1, 2, 182),
        );
        assert!((super::effective_render_scale(1.0, &low) - 1.0).abs() < 1e-6);
        assert!((super::effective_render_scale(1.5, &low) - 1.5).abs() < 1e-6);
        assert!((super::effective_render_scale(0.75, &low) - 0.75).abs() < 1e-6);
        assert!((super::effective_render_scale(1.5, &mid) - 1.5).abs() < 1e-6);
        assert_eq!(super::LOCAL_SHADOW_ATLAS_SIZE, 2048);
        let ext = vk::Extent2D {
            width: 1920,
            height: 1080,
        };
        assert_eq!(super::compute_scaled_extent(ext, 1.0), ext);
        assert_eq!(
            super::compute_volumetric_extent(ext, 0.5),
            vk::Extent2D {
                width: 960,
                height: 540
            }
        );
    }

    #[test]
    fn compact_bloom_ubo_uses_mip2_source_for_single_upsample_step() {
        let mut params = LiveSceneParams::default();
        assert_eq!(params.bloom_quality, 2);
        params.bloom_quality = 1;
        let hdr_ext = vk::Extent2D {
            width: 1280,
            height: 720,
        };
        let bloom_exts = [
            vk::Extent2D { width: 640, height: 360 },
            vk::Extent2D { width: 320, height: 180 },
            vk::Extent2D { width: 160, height: 90 },
            vk::Extent2D { width: 80, height: 45 },
        ];
        let compact = super::build_bloom_pass_ubo_bytes(
            &params,
            hdr_ext,
            &bloom_exts,
            [0.0, 0.0, 1.0, 1.0],
            true,
        );
        let full = super::build_bloom_pass_ubo_bytes(
            &params,
            hdr_ext,
            &bloom_exts,
            [0.0, 0.0, 1.0, 1.0],
            false,
        );
        let compact_off = (super::BLOOM_MIP_COUNT + super::BLOOM_UP_COUNT) * super::BLOOM_UBO_STRIDE;
        let up0_off = super::BLOOM_MIP_COUNT * super::BLOOM_UBO_STRIDE;
        let compact_dx = f32::from_le_bytes(compact[compact_off..compact_off + 4].try_into().unwrap());
        let full_dx = f32::from_le_bytes(full[up0_off..up0_off + 4].try_into().unwrap());
        assert!((compact_dx - (1.0 / 160.0)).abs() < 1e-6);
        assert!((full_dx - (1.0 / 80.0)).abs() < 1e-6);
        let mut high_params = LiveSceneParams::default();
        high_params.bloom_quality = 2;
        let high = super::build_bloom_pass_ubo_bytes(
            &high_params,
            hdr_ext,
            &bloom_exts,
            [0.0, 0.0, 1.0, 1.0],
            false,
        );
        let default_flag = f32::from_le_bytes(compact[compact_off + 40..compact_off + 44].try_into().unwrap());
        let high_flag = f32::from_le_bytes(high[up0_off + 40..up0_off + 44].try_into().unwrap());
        assert!((default_flag - 1.0).abs() < 1e-6);
        assert!(high_flag.abs() < 1e-6);
    }

    #[test]
    fn low_tier_fast_pcf_and_actual_shadow_res_uniforms() {
        let params = LiveSceneParams::default();
        let extent = vk::Extent2D {
            width: 1280,
            height: 720,
        };
        let sky_sh = ShL2::default();
        let mut jobs = Vec::new();
        let mut scored = Vec::new();
        let mut partitioned = Vec::new();
        let (scene_low, _, _, _) = super::build_uniforms_with_local_shadows_into(
            &params,
            extent,
            &sky_sh,
            0,
            [0.0; 4],
            true,
            None,
            Some(1024),
            super::LOCAL_SHADOW_ATLAS_SIZE,
            true,
            &mut jobs,
            &mut scored,
            &mut partitioned,
            None,
            None,
        );
        assert!(scene_low.sun_dir[3].abs() < 1e-6);

        let (scene_high, _, _, _) = super::build_uniforms_with_local_shadows_into(
            &params,
            extent,
            &sky_sh,
            0,
            [0.0; 4],
            true,
            None,
            Some(2048),
            super::LOCAL_SHADOW_ATLAS_SIZE,
            false,
            &mut jobs,
            &mut scored,
            &mut partitioned,
            None,
            None,
        );
        assert!((scene_low.camera_pos[3] / scene_high.camera_pos[3] - 2.0).abs() < 1e-4);
        assert!(scene_high.sun_dir[3] > 0.0);
    }

    #[test]
    fn volumetric_clouds_and_placed_smoke_pack_reactors_and_velocities() {
        let mut params = LiveSceneParams::default();
        params.volumetric_fog.enabled = false;
        params.volumetric_clouds.enabled = false;
        assert!(!super::volumetric_pass_active(&params));

        params.volumetric_clouds.enabled = true;
        params.volumetric_clouds.base_altitude = 8.0;
        params.volumetric_clouds.thickness = 12.0;
        params.volumetric_cloud_volumes.push(super::LiveVolumetricCloudVolume {
            id: 77,
            position: [0.0, 2.0, 0.0],
            extents: [3.5, 2.5, 3.5],
            shape: 0,
            density: 2.2,
            coverage: 0.72,
            scale: 0.42,
            edge_softness: 0.35,
            swirl_phase: 0.0,
            form_progress: 1.0,
            swirl_speed: 1.4,
            object_interaction: 1.45,
            color: [0.88, 0.90, 0.93],
        });
        assert!(super::volumetric_pass_active(&params));

        let mut floor_obj = super::LiveSceneObject::default();
        floor_obj.id = 1;
        floor_obj.position = [0.0, 0.0, 0.0];
        floor_obj.scale = [20.0, 0.2, 20.0];

        let mut plane_floor = super::LiveSceneObject::default();
        plane_floor.id = 3;
        plane_floor.shape = super::PrimitiveShape::Plane;
        plane_floor.position = [0.0, 0.0, 0.0];
        plane_floor.scale = [10.0, 1.0, 10.0];

        let mut actor_obj = super::LiveSceneObject::default();
        actor_obj.id = 2;
        actor_obj.position = [0.5, 2.0, 0.0];
        actor_obj.scale = [1.2, 2.0, 1.2];

        params.objects = vec![floor_obj, plane_floor, actor_obj];

        let mut prev_pos = std::collections::HashMap::new();
        let mut vels = std::collections::HashMap::new();
        super::update_cloud_reactor_velocities(&params.objects, 0.016, &mut prev_pos, &mut vels);
        params.objects[2].position = [1.3, 2.0, 0.0];
        super::update_cloud_reactor_velocities(&params.objects, 0.016, &mut prev_pos, &mut vels);

        let sky_sh = crate::bake_sky_sh(super::Vec3::new(0.4, 0.8, 0.4).normalize(), 2.0, 16);
        let mut jobs = Vec::new();
        let mut scored = Vec::new();
        let mut partitioned = Vec::new();
        let (scene_u, _, _, _) = super::build_uniforms_with_local_shadows_into(
            &params,
            vk::Extent2D { width: 1280, height: 720 },
            &sky_sh,
            0,
            [0.0; 4],
            true,
            None,
            Some(2048),
            super::LOCAL_SHADOW_ATLAS_SIZE,
            false,
            &mut jobs,
            &mut scored,
            &mut partitioned,
            None,
            None,
        );
        let vu = super::build_volumetric_uniform(
            &params,
            &scene_u,
            vk::Extent2D { width: 320, height: 180 },
            4,
            12.5,
            &vels,
            &[],
        );
        assert_eq!(vu.height_params[0], 1.0);
        assert_eq!(vu.sun_dir_density[3], 0.0);
        assert_eq!(vu.cloud_params_a[0], 1.0);
        assert_eq!(vu.cloud_volume_count[0], 1.0);
        assert_eq!(vu.cloud_vol_pos_shape[0], [0.0, 2.0, 0.0, 0.0]);
        assert_eq!(vu.cloud_color_count[3], 1.0);
        assert!((vu.cloud_reactors[0][0] - 1.3).abs() < 1e-4);
        assert!((vu.cloud_reactors[0][3] - 1.0).abs() < 1e-4);
        assert!(vu.cloud_reactor_vel[0][0] > 1.0);
    }

    #[test]
    fn fast_pbr_opaque_shader_compiles_and_gates_extended_features() {
        let fast_src = crate::pbr_shader::compose_pbr_wgsl(crate::pbr_shader::PbrShaderKey::RIGID_FAST_OPAQUE);
        let compiled = super::compile_wgsl(&fast_src, "vs_pbr", "fs_pbr")
            .expect("pbr_fast_opaque_wgsl must compile to SPIR-V");
        assert!(!compiled.spirv.is_empty());

        let mut params = LiveSceneParams::default();
        assert!(super::can_use_fast_pbr_scene(&params));

        let mut mat = super::SceneObjectMaterial::default();
        mat.clearcoat = 0.5;
        params.object_materials.insert(1, mat);
        assert!(!super::can_use_fast_pbr_scene(&params));

        params.object_materials.clear();
        assert!(super::can_use_fast_pbr_scene(&params));

        params.shading_mode = 1;
        assert!(!super::can_use_fast_pbr_scene(&params));
    }

    #[test]
    fn volumetric_uniform_packs_cloud_god_rays_and_3d_wind_for_smoke() {
        let mut params = LiveSceneParams::default();
        params.volumetric_fog.enabled = true;
        params.volumetric_fog.density = 0.06;
        params.volumetric_fog.cloud_god_rays = true;
        params.volumetric_fog.cloud_god_ray_strength = 1.4;
        params.volumetric_clouds.enabled = true;
        params.volumetric_clouds.density = 1.2;
        params.cloud_wind_dir = [0.0, 1.0];
        params.cloud_wind_vertical_speed = [0.5, 6.0];
        params.volumetric_cloud_volumes.push(super::LiveVolumetricCloudVolume {
            id: 42,
            position: [0.0, 2.0, 0.0],
            extents: [3.0, 2.0, 3.0],
            shape: 0,
            density: 1.5,
            coverage: 0.7,
            scale: 0.45,
            edge_softness: 0.4,
            swirl_phase: 0.0,
            form_progress: 1.0,
            swirl_speed: 1.0,
            object_interaction: 1.0,
            color: [0.9, 0.92, 0.95],
        });
        let scene_u: super::SceneUniform = unsafe { std::mem::zeroed() };
        let u = super::build_volumetric_uniform(
            &params,
            &scene_u,
            vk::Extent2D { width: 320, height: 180 },
            1,
            2.0,
            &std::collections::HashMap::new(),
            &[],
        );
        assert!((u.cloud_volume_count[0] - 1.0).abs() < 1e-4);
        assert!((u.cloud_volume_count[1] - 1.4).abs() < 1e-4);
        assert!((u.cloud_volume_count[2] - params.volumetric_fog.shaft_intensity).abs() < 1e-4);
        assert!((u.cloud_vol_anim[0][2] - 6.0).abs() < 1e-4);

        params.volumetric_fog.cloud_god_rays = false;
        let u_off = super::build_volumetric_uniform(
            &params,
            &scene_u,
            vk::Extent2D { width: 320, height: 180 },
            1,
            2.0,
            &std::collections::HashMap::new(),
            &[],
        );
        assert!(u_off.cloud_volume_count[1].abs() < 1e-6);
    }

    #[test]
    fn gi_worker_solves_asynchronously_and_shuts_down_cleanly() {
        let worker = super::GiWorker::new();
        let mut gi = crate::gi::LiveGlobalIlluminationParams::default();
        gi.enabled = true;
        gi.intensity = 1.0;
        let sky = crate::gi::ShL2::default();
        worker.submit(super::GiSolveJob {
            gi,
            sky_sh: sky,
            focus_center: bbe_core::Vec3::ZERO,
            sun_dir: bbe_core::Vec3::new(0.2, 0.9, 0.3).normalize(),
            sun_color: bbe_core::Vec3::splat(1.0),
            surfaces: vec![crate::gi::GiSurfaceSample {
                position: bbe_core::Vec3::new(0.0, -1.0, 0.0),
                half_extents: bbe_core::Vec3::new(4.0, 0.5, 4.0),
                albedo: bbe_core::Vec3::new(0.8, 0.2, 0.2),
                emissive: bbe_core::Vec3::ZERO,
            }],
            lights: Vec::new(),
        });
        let mut got = None;
        for _ in 0..200 {
            if let Some(vol) = worker.poll_completed() {
                got = Some(vol);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let vol = got.expect("GiWorker should produce a solved GiProbeVolume");
        assert!(vol.enabled);
        assert!(!vol.probes.is_empty());
    }
    fn require_vulkan_in_env() -> bool {
        std::env::var_os("VK_ICD_FILENAMES").is_some() || std::env::var_os("CI").is_some()
    }

    #[test]
    fn lod_ib_cache_rebinds_on_same_mesh_ptr_different_ib() {
        use ash::vk::Handle;
        let mut cache: super::MeshBufferBindCache<usize> = super::MeshBufferBindCache::default();
        let ib_lod0 = vk::Buffer::from_raw(0x1001);
        let ib_lod1 = vk::Buffer::from_raw(0x2002);
        assert!(cache.needs_vb_bind(0xDEADusize));
        assert!(cache.needs_ib_bind(ib_lod0, vk::IndexType::UINT32));
        assert!(!cache.needs_vb_bind(0xDEADusize));
        assert!(cache.needs_ib_bind(ib_lod1, vk::IndexType::UINT16));
        assert!(!cache.needs_ib_bind(ib_lod1, vk::IndexType::UINT16));
        assert!(cache.needs_ib_bind(ib_lod1, vk::IndexType::UINT32));
    }

    #[test]
    fn headless_vulkan_render_and_trim_cycle_succeeds_under_lavapipe() {
        let params = LiveSceneParams::default();
        let mut renderer = match super::VulkanLiveRenderer::new_headless(256, 256, params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        let frame = renderer.render_frame_headless().expect("headless frame 1");
        assert_eq!(frame.len(), 256 * 256 * 4);
        renderer.trim_memory(true);
        let frame2 = renderer.render_frame_headless().expect("headless frame 2");
        assert_eq!(frame2.len(), 256 * 256 * 4);
    }

    #[test]
    fn headless_vulkan_renders_box_object_without_sigsegv_under_lavapipe() {
        let mut params = LiveSceneParams::default();
        params.objects.push(super::LiveSceneObject::default());
        let mut renderer = match super::VulkanLiveRenderer::new_headless(256, 256, params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        let frame1 = renderer.render_frame_headless().expect("box headless frame 1");
        assert_eq!(frame1.len(), 256 * 256 * 4);
        assert!(frame1.iter().any(|&b| b != 0), "rendered box frame must not be all-zero");
        let frame2 = renderer.render_frame_headless().expect("box headless frame 2");
        assert_eq!(frame2.len(), 256 * 256 * 4);
    }

    #[test]
    fn headless_recreate_offscreen_targets_rebinds_custom_postfx_under_lavapipe() {
        let mut params = LiveSceneParams::default();
        params.objects.push(super::LiveSceneObject::default());
        params.custom_postfx.push(super::CustomPostFxPassSpec {
            name: "scene_passthrough_verify".to_string(),
            wgsl: "fn postfx_main(uv: vec2<f32>) -> vec4<f32> { let c = sample_scene(uv); return vec4<f32>(c.rgb * vec3<f32>(0.25, 1.0, 0.25), 1.0); }".to_string(),
            enabled: true,
            params: [0.0; 16],
        });
        let mut renderer = match super::VulkanLiveRenderer::new_headless(256, 256, params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        let frame_before = renderer.render_frame_headless().expect("pre-resize frame");
        assert!(renderer.custom_postfx_errors().is_empty(), "custom postfx shader must compile cleanly");
        let green_before: u64 = frame_before.chunks_exact(4).map(|px| px[1] as u64).sum();
        assert!(green_before > 1000, "pre-resize custom postfx frame must contain lit scene pixels");

        let new_ext = vk::Extent2D { width: 128, height: 128 };
        renderer
            .recreate_offscreen_targets(new_ext)
            .expect("recreate_offscreen_targets must succeed");
        assert_eq!(renderer.hdr_extent, new_ext);
        let frame_after = renderer.render_frame_headless().expect("post-resize frame");
        assert_eq!(frame_after.len(), 256 * 256 * 4);
        let green_after: u64 = frame_after.chunks_exact(4).map(|px| px[1] as u64).sum();
        assert!(
            green_after > 1000,
            "post-resize custom postfx must read rebound hdr_color_img (not black fallback!), got green_sum={green_after}"
        );
    }

    #[test]
    fn wave2c_custom_postfx_removed_pass_clears_error_and_pipeline() {
        let mut params = super::LiveSceneParams::default();
        params.custom_postfx = vec![super::CustomPostFxPassSpec {
            name: "broken_pass".to_string(),
            enabled: true,
            wgsl: "this is not valid wgsl @@@".to_string(),
            params: [0.0; 16],
        }];
        let mut renderer = match super::VulkanLiveRenderer::new_headless(128, 128, params.clone(), None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        renderer.render_frame_headless().expect("render with invalid custom postfx");
        assert!(
            renderer.custom_postfx_errors().contains_key("broken_pass"),
            "invalid pass must record compile error"
        );
        params.custom_postfx.clear();
        renderer.set_params(params);
        renderer.render_frame_headless().expect("render after removing custom postfx");
        assert!(
            !renderer.custom_postfx_errors().contains_key("broken_pass"),
            "removed pass error must be pruned even when any_custom_postfx == false"
        );
        assert!(
            renderer.compiled_custom_postfx.is_empty(),
            "stale compiled custom postfx cache must be pruned"
        );
    }

    #[test]
    fn wave2d_reverse_z_depth_round_trip_perspective_and_ortho() {
        let mut params = super::LiveSceneParams::default();
        params.active_camera_override = Some(super::PlaytestCameraOverride {
            position: [0.0, 0.0, 0.0],
            rotation_deg: [0.0, 0.0, 0.0],
            fov_deg: 60.0,
            near_clip: 0.1,
            far_clip: 500.0,
            cull_mask: u32::MAX,
            orthographic: false,
            ortho_size: 5.0,
            clear_color: None,
        });
        let vp_persp = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let p_near = vp_persp * bbe_core::Vec4::new(0.0, 0.0, -0.1, 1.0);
        let p_far = vp_persp * bbe_core::Vec4::new(0.0, 0.0, -500.0, 1.0);
        let p_mid = vp_persp * bbe_core::Vec4::new(0.0, 0.0, -25.0, 1.0);
        assert!(((p_near.z / p_near.w) - 1.0).abs() < 1e-4, "near must map to 1.0");
        assert!((p_far.z / p_far.w).abs() < 1e-4, "far must map to 0.0");
        let raw_mid = p_mid.z / p_mid.w;
        let lin_mid = (0.1 * 500.0) / (0.1 + raw_mid * (500.0 - 0.1));
        assert!((lin_mid - 25.0).abs() < 1e-2, "perspective Reverse-Z round-trip failed: {lin_mid}");

        params.active_camera_override.as_mut().unwrap().orthographic = true;
        let vp_ortho = bbe_core::Mat4::from_cols_array_2d(&params.view_proj_matrix(16.0 / 9.0));
        let o_near = vp_ortho * bbe_core::Vec4::new(0.0, 0.0, -0.1, 1.0);
        let o_far = vp_ortho * bbe_core::Vec4::new(0.0, 0.0, -500.0, 1.0);
        let o_mid = vp_ortho * bbe_core::Vec4::new(0.0, 0.0, -120.0, 1.0);
        assert!((o_near.z - 1.0).abs() < 1e-4, "ortho near must map to 1.0");
        assert!(o_far.z.abs() < 1e-4, "ortho far must map to 0.0");
        let raw_omid = o_mid.z;
        let lin_omid = 500.0 * (1.0 - raw_omid) + 0.1 * raw_omid;
        assert!((lin_omid - 120.0).abs() < 1e-2, "ortho Reverse-Z round-trip failed: {lin_omid}");
    }

    #[test]
    fn wave2d_reverse_z_skybox_renders_behind_geometry_lavapipe() {
        let mut params = super::LiveSceneParams::default();
        params.show_grid = false;
        params.camera_dist = 4.0;
        params.camera_pitch = 0.0;
        params.camera_yaw = 0.0;
        params.objects = vec![crate::mesh::LiveSceneObject {
            id: 1,
            shape: crate::mesh::PrimitiveShape::Cube,
            position: [0.0, 0.0, 0.0],
            scale: [1.5, 1.5, 1.5],
            base_color: [0.95, 0.05, 0.05],
            roughness: 0.5,
            metallic: 0.0,
            ..Default::default()
        }];
        let mut renderer = match super::VulkanLiveRenderer::new_headless(128, 128, params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        assert_eq!(renderer.depth_format, vk::Format::D32_SFLOAT, "Reverse-Z should select D32_SFLOAT on Lavapipe");
        let pixels = renderer.render_frame_headless().expect("reverse-z headless render");
        let center_idx = (64 * 128 + 64) * 4;
        let corner_idx = (4 * 128 + 4) * 4;
        // Center pixel hits the red box (R > B); top-left corner hits sky (B > R or non-black sky).
        assert!(
            pixels[center_idx] > pixels[center_idx + 2] + 30,
            "center pixel should be red box in front of skybox, got rgba={:?}",
            &pixels[center_idx..center_idx + 4]
        );
        let corner_luma = pixels[corner_idx] as u32 + pixels[corner_idx + 1] as u32 + pixels[corner_idx + 2] as u32;
        assert!(
            corner_luma > 30 && pixels[corner_idx + 2] >= pixels[corner_idx],
            "corner pixel should be skybox behind geometry, got rgba={:?}",
            &pixels[corner_idx..corner_idx + 4]
        );
    }

    #[test]
    fn wave2d_volumetric_fog_4cascade_csm_renders_lavapipe() {
        let mut params = super::LiveSceneParams::default();
        params.volumetric_fog.enabled = true;
        params.volumetric_fog.density = 0.08;
        params.volumetric_fog.shaft_intensity = 1.5;
        params.objects = vec![crate::mesh::LiveSceneObject {
            id: 1,
            shape: crate::mesh::PrimitiveShape::Cube,
            position: [0.0, 1.0, 0.0],
            scale: [2.0, 2.0, 2.0],
            base_color: [0.8, 0.8, 0.8],
            ..Default::default()
        }];
        let mut renderer = match super::VulkanLiveRenderer::new_headless(128, 128, params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        let pixels = renderer.render_frame_headless().expect("4-cascade volumetric fog render");
        assert_eq!(pixels.len(), 128 * 128 * 4);
        let non_black = pixels.chunks_exact(4).filter(|p| p[0] > 5 || p[1] > 5 || p[2] > 5).count();
        assert!(non_black > 5000, "volumetric fog 4-cascade CSM frame must render non-black pixels, got {non_black}");
    }

    #[test]
    fn wave2d_deferred_gpu_retire_queue_drains_after_shadow_resize_lavapipe() {
        let params = super::LiveSceneParams::default();
        let mut renderer = match super::VulkanLiveRenderer::new_headless(128, 128, params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        assert!(renderer.local_shadow_atlas_size >= 256);
        let new_shadow = if renderer.shadow_size == 1024 { 512 } else { 1024 };
        renderer
            .recreate_shadow_target(new_shadow)
            .expect("recreate_shadow_target");
        assert!(
            !renderer.deferred_gpu_retires.is_empty(),
            "old shadow targets must be queued into deferred_gpu_retires"
        );
        for _ in 0..(super::FRAMES_IN_FLIGHT + 3) {
            renderer
                .render_frame_headless()
                .expect("render_frame_headless after shadow resize");
        }
        assert!(
            renderer.deferred_gpu_retires.is_empty(),
            "deferred_gpu_retires must drain cleanly after FRAMES_IN_FLIGHT frames, remaining={}",
            renderer.deferred_gpu_retires.len()
        );
    }

    #[test]
    fn wave2d_b1_dynamic_local_shadow_atlas_exceeds_336px_point_faces() {
        let mut params = LiveSceneParams::default();
        params.cast_shadows = true;
        params.lights = vec![LiveLight {
            position: [0.0, 2.0, 0.0],
            color: [1.0, 0.95, 0.9],
            intensity: 4.0,
            range: 20.0,
            direction: [0.0, -1.0, 0.0],
            spot_angle_deg: 0.0,
            inner_cone_cos: -1.0,
            cast_shadows: true,
            shadow_bias: 0.002,
            shadow_range: 20.0,
            shadow_resolution: 512,
            is_lite: false,
            area_shape: 0,
            ..Default::default()
        }];
        let atlas_4k = super::compute_required_local_shadow_atlas_size(&params.lights, true, 4096);
        assert_eq!(atlas_4k, 3072, "512px point faces require 512*6=3072 atlas");
        let sky_sh = crate::skybox::bake_sky_sh(super::Vec3::new(0.4, 0.8, 0.4).normalize(), 2.0, 16);
        let mut jobs = Vec::new();
        let mut scored = Vec::new();
        let mut partitioned = Vec::new();
        let _ = super::build_uniforms_with_local_shadows_into(
            &params,
            vk::Extent2D { width: 1280, height: 720 },
            &sky_sh,
            0,
            [0.0; 4],
            true,
            None,
            Some(1024),
            atlas_4k,
            false,
            &mut jobs,
            &mut scored,
            &mut partitioned,
            None,
            None,
        );
        assert!(!jobs.is_empty(), "point light must emit visible face shadow jobs");
        for job in &jobs {
            assert_eq!(job.px_w, 512, "point face must reach 512px (>336px cap)");
            assert_eq!(job.px_h, 512);
            assert!(job.px_x + job.px_w <= atlas_4k);
            assert!(job.px_y + job.px_h <= atlas_4k);
        }
        // Constrained 2048 hardware clamps honestly without overflowing.
        let atlas_2k = super::compute_required_local_shadow_atlas_size(&params.lights, true, 2048);
        assert_eq!(atlas_2k, 2048);
        // Live Lavapipe dynamic resize & deferred retirement test.
        let mut renderer = match super::VulkanLiveRenderer::new_headless(256, 256, params.clone(), None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        let _ = renderer.render_frame_headless().expect("frame 0 with 512px point light");
        assert!(
            renderer.local_shadow_atlas_size >= 3072,
            "live renderer must allocate >=3072 atlas for 512px point faces, got {}",
            renderer.local_shadow_atlas_size
        );
        params.lights[0].shadow_resolution = 256;
        renderer.set_params(params);
        let _ = renderer.render_frame_headless().expect("frame 1 after shrink to 2048");
        assert_eq!(renderer.local_shadow_atlas_size, 2048);
        assert!(
            !renderer.deferred_gpu_retires.is_empty(),
            "old local shadow atlas must be retired via deferred_gpu_retires without blocking"
        );
        for _ in 0..=super::FRAMES_IN_FLIGHT + 1 {
            let _ = renderer.render_frame_headless().expect("drain frame");
        }
        assert!(renderer.deferred_gpu_retires.is_empty());
    }

    #[test]
    fn wave2d_b2_vk_suballocator_coalesces_allocations_lavapipe() {
        let renderer = match super::VulkanLiveRenderer::new_headless(
            256,
            256,
            LiveSceneParams::default(),
            None,
        ) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        let stats = crate::vk_allocator::stats_for_device(&renderer.device)
            .expect("allocator registered for device");
        assert!(
            stats.suballoc_hits > stats.vk_allocate_calls * 3,
            "sub-allocator must serve >3x more sub-allocations than vkAllocateMemory calls (hits={}, vk_allocs={})",
            stats.suballoc_hits,
            stats.vk_allocate_calls
        );
        assert!(stats.active_slab_count >= 1);
        drop(renderer);
    }

    #[test]
    fn wave2d_b3_gpu_auto_exposure_histogram_bright_vs_dark_lavapipe() {
        let mut bright_params = LiveSceneParams::default();
        bright_params.time_of_day_hours = 12.0;
        bright_params.sun_intensity = 10.0;
        bright_params.auto_exposure_enabled = true;
        bright_params.auto_exposure_min_ev = -4.0;
        bright_params.auto_exposure_max_ev = 6.0;
        bright_params.auto_exposure_speed = 16.0;
        let mut bright_r = match super::VulkanLiveRenderer::new_headless(128, 128, bright_params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        for _ in 0..8 {
            bright_r.last_ae_instant = std::time::Instant::now() - std::time::Duration::from_millis(100);
            let _ = bright_r.render_frame_headless().expect("bright frame");
        }
        let bright_ev = bright_r.adapted_ev;
        let bright_samples = bright_r.ae_last_histogram_samples;
        assert!(bright_samples >= 128 * 128, "GPU histogram must count all HDR pixels, got {bright_samples}");

        let mut dark_params = LiveSceneParams::default();
        dark_params.time_of_day_hours = 0.0;
        dark_params.sun_intensity = 0.0;
        dark_params.auto_exposure_enabled = true;
        dark_params.auto_exposure_min_ev = -4.0;
        dark_params.auto_exposure_max_ev = 6.0;
        dark_params.auto_exposure_speed = 16.0;
        let mut dark_r = super::VulkanLiveRenderer::new_headless(128, 128, dark_params.clone(), None)
            .expect("Lavapipe dark renderer");
        for _ in 0..8 {
            dark_r.last_ae_instant = std::time::Instant::now() - std::time::Duration::from_millis(100);
            let _ = dark_r.render_frame_headless().expect("dark frame");
        }
        let dark_ev = dark_r.adapted_ev;
        assert!(
            bright_ev > dark_ev + 0.5,
            "GPU 256-bin histogram auto-exposure must adapt higher EV for bright day than dark night (bright_ev={bright_ev:.3}, dark_ev={dark_ev:.3})"
        );
        dark_params.auto_exposure_reset_seq = 1;
        dark_r.set_params(dark_params);
        let _ = dark_r.render_frame_headless().expect("reset frame");
        assert!(
            dark_r.adapted_ev.abs() < 1e-4,
            "auto_exposure_reset_seq must reset adapted_ev to 0.0, got {}",
            dark_r.adapted_ev
        );
    }

    #[test]
    fn wave2d_b4_reflection_probe_captures_scene_geometry_and_renders_lavapipe() {
        use bbe_core::Vec3;
        use crate::gi::{GiLightSample, GiSurfaceBvh, GiSurfaceSample};
        use crate::mesh::{LiveReflectionProbe, LiveSceneObject, PrimitiveShape};
        use crate::skybox::{
            MultiScatteringLut, REFL_PROBE_OCT_MIPS, REFL_PROBE_OCT_SIZE, TransmittanceLut,
            bake_reflection_probe_octahedral_f32_mips, dir_to_oct_uv,
        };

        // 1. CPU capture proof: bright red emissive wall on +X, open daylight sky on -X.
        let probe = LiveReflectionProbe {
            id: 1,
            position: [0.0, 1.5, 0.0],
            box_size: [10.0, 6.0, 10.0],
            intensity: 1.0,
            box_projection: true,
            interior: false,
            blend_distance: 1.0,
            sky_color: [0.2, 0.3, 0.5],
            ground_color: [0.1, 0.1, 0.1],
        };
        let red_wall = GiSurfaceSample {
            position: Vec3::new(3.0, 1.5, 0.0),
            half_extents: Vec3::new(0.25, 3.0, 3.0),
            albedo: Vec3::new(0.8, 0.05, 0.05),
            emissive: Vec3::new(6.0, 0.1, 0.05),
        };
        let surfaces = [red_wall];
        let bvh = GiSurfaceBvh::build(&surfaces);
        let lights: [GiLightSample; 0] = [];
        let mut params = LiveSceneParams::default();
        params.time_of_day_hours = 12.0;
        params.sun_intensity = 4.0;
        let atmo = params.atmosphere_params();
        let trans = TransmittanceLut::bake(atmo.turbidity);
        let ms = MultiScatteringLut::bake(atmo.turbidity, atmo.ground_albedo, &trans);
        let mips = bake_reflection_probe_octahedral_f32_mips(
            &probe,
            &bvh,
            &lights,
            Vec3::new(0.2, 0.95, 0.2).normalize(),
            Vec3::splat(3.0),
            &atmo,
            &trans,
            &ms,
        );
        assert_eq!(mips.len(), REFL_PROBE_OCT_MIPS as usize);
        let size = REFL_PROBE_OCT_SIZE as usize;
        let sample_mip0 = |dir: Vec3| -> Vec3 {
            let (u, v) = dir_to_oct_uv(dir.normalize());
            let x = ((u * size as f32).floor() as usize).min(size - 1);
            let y = ((v * size as f32).floor() as usize).min(size - 1);
            mips[0][y * size + x]
        };
        let toward_wall = sample_mip0(Vec3::X);
        let toward_sky = sample_mip0(Vec3::new(-1.0, 0.35, 0.0));
        assert!(
            toward_wall.x > 4.0 && toward_wall.x > toward_wall.z * 5.0,
            "Reflection probe +X must capture bright red emissive wall, got {toward_wall:?}"
        );
        assert!(
            toward_sky.z > toward_sky.x * 0.8 && toward_sky.x < toward_wall.x * 0.5,
            "Reflection probe -X sky must differ sharply from +X red wall (sky={toward_sky:?}, wall={toward_wall:?})"
        );
        // Prefiltered rough mip 4 must be finite and non-negative.
        for c in &mips[4] {
            assert!(c.is_finite() && c.x >= 0.0 && c.y >= 0.0 && c.z >= 0.0);
        }

        // 2. Live Lavapipe proof: renderer captures probe into R16G16B16A16_SFLOAT 2D array
        //    bound at @group(0) @binding(12) and renders cleanly without validation/shader failure.
        let mut wall_obj = LiveSceneObject::default();
        wall_obj.id = 42;
        wall_obj.shape = PrimitiveShape::Cube;
        wall_obj.position = [3.0, 1.5, 0.0];
        wall_obj.scale = [0.5, 6.0, 6.0];
        wall_obj.base_color = [0.8, 0.05, 0.05];
        wall_obj.emissive = [6.0, 0.1, 0.05];
        let mut chrome_ball = LiveSceneObject::default();
        chrome_ball.id = 43;
        chrome_ball.shape = PrimitiveShape::Sphere;
        chrome_ball.position = [0.0, 1.5, 0.0];
        chrome_ball.scale = [1.5, 1.5, 1.5];
        chrome_ball.base_color = [0.95, 0.95, 0.95];
        chrome_ball.metallic = 1.0;
        chrome_ball.roughness = 0.08;
        params.objects = vec![wall_obj, chrome_ball];
        params.reflection_probes = vec![probe];
        let mut renderer = match super::VulkanLiveRenderer::new_headless(128, 128, params, None) {
            Ok(r) => r,
            Err(_) if !require_vulkan_in_env() => return,
            Err(e) => panic!("Vulkan headless init failed with VK_ICD_FILENAMES/CI set: {e:?}"),
        };
        let _ = renderer.render_frame_headless().expect("frame 1");
        assert_eq!(
            renderer.refl_probe_capture_count, 1,
            "First frame with reflection probes must trigger octahedral capture & upload"
        );
        let _ = renderer.render_frame_headless().expect("frame 2");
        assert_eq!(
            renderer.refl_probe_capture_count, 1,
            "Unchanged scene must reuse cached reflection probe array without re-capturing"
        );
    }
}
