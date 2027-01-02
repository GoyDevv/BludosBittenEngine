use bbe_assets::AssetKind;
use bbe_assets::file_manager::{AssetFileKind, ClipboardMode, FileEntry, ProjectFileManager};
use bbe_assets::mesh_import::{
    ImportedFilterMode, ImportedLight, ImportedLightKind, ImportedMaterial, ImportedMesh,
    ImportedScene, ImportedWrapMode, is_supported_model_extension, load_model_file,
    load_model_scene, load_model_scene_with_progress,
};
use bbe_core::{Mat4, Vec3};
use bbe_editor_ui::file_browser::{FileBrowserAction, FileBrowserEntry};
use bbe_editor_ui::settings::StudioSettings;
use bbe_editor_ui::model::UndoStack;
use bbe_editor_ui::{
    BbeStudioUi, BodyType3D, ColliderShapeKind, CullMode, ImportProgressState, ImportRequestKind,
    NodeKind, SceneDocument, SceneNode, ScriptTab, ShadingMode, StudioAction, StudioFrameOutput,
    TextureChannel, TextureFilterMode, TextureWrapMode, WorkspaceMode,
};
use bbe_engine::export::{
    ExportBuildSpec, ExportManifestOptions, ExtraPakAsset,
    export_android_apk_from_template_signed, export_android_apk_from_template_signed_as,
    export_android_gradle_project, export_linux_bundle_from_template,
    export_windows_bundle_from_template,
};
use bbe_engine::game_export::{tar_gz_directory, zip_directory};
use bbe_engine::signing::{
    default_external_key_vault_dir, inspect_project_key, rotate_project_signing_key,
};
use bbe_engine::gizmo::{
    GizmoMode, drag_gizmo_oriented, euler_yxz_deg_to_quat, quat_to_euler_yxz_deg,
    world_delta_to_local,
};
use bbe_engine::playtest::{ChildColliderPayload, ModelColliderPayload, TriggerZoneConfig};
use bbe_engine::{PlaytestAnimRequest, RigBoneInput, RigRuntimeCache};
use bbe_renderer::{
    CpuMesh, DebugWireframeCollider, LiveLight, LiveParticle, LiveSceneObject, LiveSceneParams,
    MaterialCullMode, SamplerFilter, SamplerWrap, SceneObjectMaterial,
};
use jni::EnvUnowned;
use jni::objects::{JClass, JObject, JString};
use jni::sys::{jboolean, jfloat, jint, jlong};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::Instant;

static IMPORT_REQUESTED: AtomicBool = AtomicBool::new(false);
static PROJECT_IMPORT_REQUESTED: AtomicBool = AtomicBool::new(false);
const MAX_CACHED_CUSTOM_MESHES: usize = 2048;

fn editor_cull_to_renderer(cull: CullMode, legacy_double_sided: bool) -> MaterialCullMode {
    match cull {
        CullMode::Back if legacy_double_sided => MaterialCullMode::Disabled,
        CullMode::Back => MaterialCullMode::Back,
        CullMode::Front => MaterialCullMode::Front,
        CullMode::Disabled => MaterialCullMode::Disabled,
    }
}

fn imported_wrap_to_editor(wrap: ImportedWrapMode) -> TextureWrapMode {
    match wrap {
        ImportedWrapMode::Repeat => TextureWrapMode::Repeat,
        ImportedWrapMode::ClampToEdge => TextureWrapMode::ClampToEdge,
        ImportedWrapMode::MirroredRepeat => TextureWrapMode::MirroredRepeat,
    }
}

fn imported_filter_to_editor(filter: ImportedFilterMode) -> TextureFilterMode {
    match filter {
        ImportedFilterMode::Linear => TextureFilterMode::Linear,
        ImportedFilterMode::Nearest => TextureFilterMode::Nearest,
    }
}

fn editor_wrap_to_sampler(wrap: TextureWrapMode) -> SamplerWrap {
    match wrap {
        TextureWrapMode::Repeat => SamplerWrap::Repeat,
        TextureWrapMode::ClampToEdge => SamplerWrap::ClampToEdge,
        TextureWrapMode::MirroredRepeat => SamplerWrap::MirroredRepeat,
    }
}

fn editor_filter_to_sampler(filter: TextureFilterMode) -> SamplerFilter {
    match filter {
        TextureFilterMode::Linear => SamplerFilter::Linear,
        TextureFilterMode::Nearest => SamplerFilter::Nearest,
    }
}

fn apply_imported_material_fields(
    node: &mut SceneNode,
    mat: &ImportedMaterial,
    model_rel: &str,
    extracted_tex_rels: &[String],
) -> (usize, usize) {
    let pick_tex = |idx_opt: Option<usize>, rel_opt: Option<&String>| -> Option<String> {
        if let Some(idx) = idx_opt {
            if let Some(p) = extracted_tex_rels.get(idx) {
                if !p.is_empty() {
                    return Some(p.clone());
                }
            }
        }
        rel_opt
            .map(|r| resolve_rel_to_model(model_rel, r))
            .filter(|s| !s.is_empty())
    };
    let albedo_tex = pick_tex(mat.albedo_tex_index, mat.albedo_rel_path.as_ref());
    let normal_tex = pick_tex(mat.normal_tex_index, mat.normal_rel_path.as_ref());
    let orm_tex = pick_tex(mat.orm_tex_index, mat.orm_rel_path.as_ref());
    let ao_tex = if mat.has_packed_ao {
        None
    } else {
        pick_tex(mat.occlusion_tex_index, mat.occlusion_rel_path.as_ref())
    };
    let emissive_tex = pick_tex(mat.emissive_tex_index, mat.emissive_rel_path.as_ref());
    let metallic_tex = if orm_tex.is_none() {
        pick_tex(mat.metallic_tex_index, mat.metallic_rel_path.as_ref())
    } else {
        None
    };
    let roughness_tex = if orm_tex.is_none() {
        pick_tex(mat.roughness_tex_index, mat.roughness_rel_path.as_ref())
    } else {
        None
    };

    node.material.base_color = [
        mat.base_color[0].clamp(0.0, 1.0),
        mat.base_color[1].clamp(0.0, 1.0),
        mat.base_color[2].clamp(0.0, 1.0),
    ];
    node.material.opacity = mat.opacity.clamp(0.0, 1.0);
    node.material.alpha_mode = mat.alpha_mode.min(2);
    node.material.alpha_cutoff = mat.alpha_cutoff.clamp(0.0, 1.0);
    node.material.metallic = mat.metallic.clamp(0.0, 1.0);
    node.material.roughness = mat.roughness.clamp(0.04, 1.0);
    node.material.has_packed_ao = mat.has_packed_ao;
    node.material.ao_strength = mat.occlusion_strength.clamp(0.0, 1.0);
    node.material.texture_wrap_u = imported_wrap_to_editor(mat.wrap_u);
    node.material.texture_wrap_v = imported_wrap_to_editor(mat.wrap_v);
    node.material.texture_filter = imported_filter_to_editor(mat.filter);
    node.material.normal_scale = mat.normal_scale.clamp(0.0, 4.0);
    node.material.shading_mode = if mat.unlit {
        ShadingMode::Unshaded
    } else {
        ShadingMode::PerPixel
    };
    node.material.cull_mode = if mat.double_sided {
        CullMode::Disabled
    } else {
        CullMode::Back
    };
    node.material.double_sided = mat.double_sided;
    node.mesh.double_sided = mat.double_sided;

    let em_sum = mat.emissive[0] + mat.emissive[1] + mat.emissive[2];
    if em_sum > 1e-4 {
        node.material.emission_color = mat.emissive;
        node.material.emission_strength = mat.emissive_strength.max(0.0);
    }

    let mut textures_applied = 0usize;
    if albedo_tex.is_some() {
        node.material.albedo_texture = albedo_tex;
        textures_applied += 1;
    }
    if normal_tex.is_some() {
        node.material.normal_texture = normal_tex;
        textures_applied += 1;
    }
    if orm_tex.is_some() {
        node.material.orm_texture = orm_tex;
        textures_applied += 1;
    }
    if ao_tex.is_some() {
        node.material.ao_map = ao_tex;
        textures_applied += 1;
    }
    if emissive_tex.is_some() {
        node.material.emission_texture = emissive_tex;
        textures_applied += 1;
    }
    if metallic_tex.is_some() {
        node.material.metallic_map = metallic_tex;
        node.material.metallic_channel = TextureChannel::R;
        textures_applied += 1;
    }
    if roughness_tex.is_some() {
        node.material.roughness_map = roughness_tex;
        node.material.roughness_channel = TextureChannel::R;
        textures_applied += 1;
    }

    let mut custom_props_imported = 0usize;
    for (k, v) in &mat.custom_properties {
        node.custom_properties.insert(k.clone(), v.clone());
        custom_props_imported += 1;
    }
    (textures_applied, custom_props_imported)
}

fn asset_kind_tag(kind: AssetFileKind) -> &'static str {
    match kind {
        AssetFileKind::Folder => "folder",
        AssetFileKind::Texture => "texture",
        AssetFileKind::Mesh => "mesh",
        AssetFileKind::Script => "script",
        AssetFileKind::Scene => "scene",
        AssetFileKind::Audio => "audio",
        AssetFileKind::Material => "material",
        AssetFileKind::Config => "config",
        AssetFileKind::Archive => "archive",
        AssetFileKind::Unknown => "file",
    }
}

struct CachedModelCollider {
    pub static_trimesh: Arc<(Vec<[f32; 3]>, Vec<[u32; 3]>)>,
    pub dynamic_hull: Arc<Vec<[f32; 3]>>,
    pub static_wireframe_edges: Arc<Vec<([f32; 3], [f32; 3])>>,
    pub dynamic_wireframe_edges: Arc<Vec<([f32; 3], [f32; 3])>>,
}

struct CachedCustomMesh {
    pub mesh: Arc<CpuMesh>,
    pub bounds_min: [f32; 3],
    pub bounds_max: [f32; 3],
    pub collider_cache: Option<Arc<CachedModelCollider>>,
    pub last_used: u64,
}

struct PendingModelImport {
    rel_path: String,
    display_name: String,
    scene: ImportedScene,
    extracted_tex_rels: Vec<String>,
    newly_written_tex_abs: Vec<PathBuf>,
    submesh_meshes: Vec<Arc<CpuMesh>>,
    submesh_colliders: Vec<Arc<CachedModelCollider>>,
    textures_extracted_count: usize,
}

type ModelImportJobResult = Result<PendingModelImport, (String, String, String)>;

fn build_cached_model_collider(positions: &[[f32; 3]], indices: &[u32]) -> CachedModelCollider {
    let tris: Vec<[u32; 3]> = indices
        .chunks_exact(3)
        .map(|c| [c[0], c[1], c[2]])
        .collect();
    let (dec_v, dec_i) = bbe_physics::decimate_trimesh_clustered(positions, &tris, 2000);
    let static_wireframe_edges = bbe_physics::extract_wireframe_edges(&dec_v, &dec_i, 25.0, 300);
    let hull_src: &[[f32; 3]] = if dec_v.len() >= 4 { &dec_v } else { positions };
    let (hull_v, hull_i) = bbe_physics::compute_simplified_hull(hull_src, 96)
        .unwrap_or_else(|| (dec_v.clone(), dec_i.clone()));
    let dynamic_wireframe_edges = bbe_physics::extract_wireframe_edges(&hull_v, &hull_i, 1.0, 180);
    CachedModelCollider {
        static_trimesh: Arc::new((dec_v, dec_i)),
        dynamic_hull: Arc::new(hull_v),
        static_wireframe_edges: Arc::new(static_wireframe_edges),
        dynamic_wireframe_edges: Arc::new(dynamic_wireframe_edges),
    }
}

fn split_mesh_subkey(key: &str) -> (&str, Option<usize>) {
    if let Some((base, idx_str)) = key.rsplit_once("#sub=") {
        if let Ok(idx) = idx_str.parse::<usize>() {
            return (base, Some(idx));
        }
    }
    (key, None)
}

#[derive(Clone, Copy)]
struct MultiDragTarget {
    node_id: u32,
    start_local_pos: [f32; 3],
    start_local_rot: [f32; 3],
    start_local_scale: [f32; 3],
    parent_world_rot: [f32; 3],
    parent_world_scale: [f32; 3],
}

fn sanitize_filename_token(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() {
        "tex".to_string()
    } else {
        out
    }
}

fn resolve_rel_to_model(model_rel: &str, tex_rel: &str) -> String {
    let clean = tex_rel.trim().replace('\\', "/");
    if clean.is_empty() {
        return String::new();
    }
    if let Some(parent) = Path::new(model_rel).parent() {
        let p_str = parent.to_string_lossy().replace('\\', "/");
        if !p_str.is_empty() && !clean.starts_with(&p_str) {
            return format!("{p_str}/{clean}");
        }
    }
    clean
}

fn entry_to_browser_entry(entry: FileEntry) -> FileBrowserEntry {
    FileBrowserEntry {
        name: entry.name,
        rel_path: entry.rel_path,
        is_dir: entry.is_dir,
        size_bytes: entry.size_bytes,
        kind_tag: asset_kind_tag(entry.kind),
    }
}

struct SendBackend(super::LiveBackend);

unsafe impl Send for SendBackend {}

fn world_to_local_trs(
    world_pos: [f32; 3],
    world_rot_deg: [f32; 3],
    world_scale: [f32; 3],
    parent_pos: [f32; 3],
    parent_rot_deg: [f32; 3],
    parent_scale: [f32; 3],
) -> ([f32; 3], [f32; 3], [f32; 3]) {
    let pq = euler_yxz_deg_to_quat(parent_rot_deg);
    let pq_inv = pq.conjugate();
    let dp = Vec3::from_array(world_pos) - Vec3::from_array(parent_pos);
    let unrot = pq_inv * dp;
    let safe_div = |a: f32, b: f32| if b.abs() > 1e-6 { a / b } else { a };
    let local_pos = [
        safe_div(unrot.x, parent_scale[0]),
        safe_div(unrot.y, parent_scale[1]),
        safe_div(unrot.z, parent_scale[2]),
    ];
    let wq = euler_yxz_deg_to_quat(world_rot_deg);
    let lq = (pq_inv * wq).normalize();
    let local_rot = quat_to_euler_yxz_deg(lq);
    let local_scale = [
        safe_div(world_scale[0], parent_scale[0]),
        safe_div(world_scale[1], parent_scale[1]),
        safe_div(world_scale[2], parent_scale[2]),
    ];
    (local_pos, local_rot, local_scale)
}

fn spot_direction_from_euler(rot_deg: [f32; 3]) -> [f32; 3] {
    let (sp, cp) = rot_deg[0].to_radians().sin_cos();
    let (sy, cy) = rot_deg[1].to_radians().sin_cos();
    let (sr, cr) = rot_deg[2].to_radians().sin_cos();
    let x1 = sr;
    let y1 = -cr;
    let y2 = y1 * cp;
    let z2 = y1 * sp;
    let x = x1 * cy + z2 * sy;
    let y = y2;
    let z = -x1 * sy + z2 * cy;
    let len = (x * x + y * y + z * z).sqrt();
    if len > 1e-6 {
        [x / len, y / len, z / len]
    } else {
        [0.0, -1.0, 0.0]
    }
}


struct SimParticle {
    emitter_id: u32,
    local_space: bool,
    blend_mode: u8,
    pos: [f32; 3],
    vel: [f32; 3],
    emitter_prev_pos: [f32; 3],
    gravity: f32,
    drag: f32,
    turbulence: f32,
    wind_influence: f32,
    collision_bounce: f32,
    spin_rad_s: f32,
    age: f32,
    max_life: f32,
    size: f32,
    end_size_scale: f32,
    color: [f32; 4],
    end_color: [f32; 4],
    rotation_rad: f32,
    flipbook_cols: u32,
    flipbook_rows: u32,
    flipbook_fps: f32,
    flipbook_loop: bool,
}

struct ActiveWindField {
    origin: [f32; 3],
    dir: [f32; 3],
    inv_rot: bbe_core::Quat,
    box_half_extents: [f32; 3],
    box_range: bool,
    strength: f32,
    turbulence: f32,
    gust_phase: f32,
    radius: f32,
    directional: bool,
}

struct EditorParticleSim {
    particles: Vec<SimParticle>,
    accum: HashMap<u32, f32>,
    wind_gust_phases: HashMap<u32, f32>,
    rng: u64,
    sim_time: f32,
    last_burst_timer: f32,
}

impl EditorParticleSim {
    fn new() -> Self {
        Self {
            particles: Vec::with_capacity(256),
            accum: HashMap::new(),
            wind_gust_phases: HashMap::new(),
            rng: 0x5EED_BBE1_2026_1216,
            sim_time: 0.0,
            last_burst_timer: 0.0,
        }
    }

    fn clear(&mut self) {
        self.particles.clear();
        self.accum.clear();
        self.sim_time = 0.0;
        self.last_burst_timer = 0.0;
    }

    fn next_f32(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 40) as u32) as f32 / ((1u32 << 24) as f32)
    }

    fn burst_node(&mut self, scene: &SceneDocument, node_id: u32, count: usize) {
        self.spawn_from_node(scene, node_id, count);
    }

    fn spawn_from_node(&mut self, scene: &SceneDocument, node_id: u32, count: usize) {
        let Some(node) = scene.node_by_id(node_id) else {
            return;
        };
        if node.kind != NodeKind::ParticleEmitter {
            return;
        }
        let world = scene.world_transform(node_id);
        let origin = Vec3::from_array(world.position);
        let rot = euler_yxz_deg_to_quat(world.rotation_deg);
        let avg_scale = ((world.scale[0].abs() + world.scale[1].abs() + world.scale[2].abs()) / 3.0)
            .clamp(0.1, 20.0);
        let p = &node.particles;
        let safe_f = |v: f32, def: f32| if v.is_finite() { v } else { def };
        let max_life = safe_f(p.lifetime, 1.2).clamp(0.15, 20.0);
        let speed = safe_f(p.speed, 3.5).clamp(0.0, 50.0) * avg_scale;
        let spread_rad = safe_f(p.spread_deg, 25.0).clamp(0.0, 180.0).to_radians();
        let size = (safe_f(p.size, 0.2) * avg_scale).clamp(0.02, 8.0);
        let radius = (safe_f(p.shape_radius, 0.5).clamp(0.05, 25.0) * avg_scale).max(0.05);
        let per_emitter_cap = p.max_particles.clamp(1, 2048) as usize;
        let mut emitter_count = self
            .particles
            .iter()
            .filter(|pt| pt.emitter_id == node_id)
            .count();
        let (fb_cols, fb_rows) = if p.flipbook_enabled {
            (p.flipbook_columns.max(1), p.flipbook_rows.max(1))
        } else {
            (1, 1)
        };
        for _ in 0..count {
            if emitter_count >= per_emitter_cap {
                if let Some(old_idx) = self.particles.iter().position(|pt| pt.emitter_id == node_id) {
                    self.particles.swap_remove(old_idx);
                    emitter_count = emitter_count.saturating_sub(1);
                }
            }
            if self.particles.len() >= 2048 {
                let removed = self.particles.swap_remove(0);
                if removed.emitter_id == node_id {
                    emitter_count = emitter_count.saturating_sub(1);
                }
            }
            let u1 = self.next_f32();
            let u2 = self.next_f32();
            let u3 = self.next_f32();
            let u4 = self.next_f32();
            let theta = u1 * std::f32::consts::TAU;
            let (local_offset, local_dir) = match p.emitter_shape {
                1 => {
                    let cos_t = 1.0 - 2.0 * u2;
                    let sin_t = (1.0 - cos_t * cos_t).max(0.0).sqrt();
                    let dir = Vec3::new(sin_t * theta.cos(), cos_t, sin_t * theta.sin());
                    let r = radius * u4.cbrt();
                    (dir * r, dir)
                }
                2 => {
                    let ox = (u1 * 2.0 - 1.0) * radius;
                    let oy = (u2 * 2.0 - 1.0) * (radius * 0.25);
                    let oz = (u4 * 2.0 - 1.0) * radius;
                    let phi = self.next_f32() * spread_rad;
                    let az = self.next_f32() * std::f32::consts::TAU;
                    let dir = Vec3::new(phi.sin() * az.cos(), phi.cos(), phi.sin() * az.sin());
                    (Vec3::new(ox, oy, oz), dir)
                }
                3 => {
                    let r = radius * u4.sqrt();
                    let offset = Vec3::new(r * theta.cos(), 0.0, r * theta.sin());
                    let phi = u2 * spread_rad;
                    let dir = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
                    (offset, dir)
                }
                4 => {
                    let offset = Vec3::new(radius * theta.cos(), 0.0, radius * theta.sin());
                    let phi = u2 * spread_rad;
                    let dir = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
                    (offset, dir)
                }
                _ => {
                    let phi = u2 * spread_rad;
                    let dir = Vec3::new(phi.sin() * theta.cos(), phi.cos(), phi.sin() * theta.sin());
                    (Vec3::ZERO, dir)
                }
            };
            let world_pos = origin + rot * local_offset;
            let world_dir = (rot * local_dir).try_normalize().unwrap_or(Vec3::Y);
            let spd = speed * (0.72 + 0.56 * u3);
            let life_jitter = 0.8 + 0.4 * self.next_f32();
            let rot_rad = self.next_f32() * std::f32::consts::TAU;
            let spin_sign = if self.next_f32() < 0.5 { -1.0 } else { 1.0 };
            self.particles.push(SimParticle {
                emitter_id: node_id,
                local_space: p.local_space,
                blend_mode: p.blend_mode,
                pos: world_pos.to_array(),
                emitter_prev_pos: world.position,
                vel: [world_dir.x * spd, world_dir.y * spd, world_dir.z * spd],
                gravity: p.gravity,
                drag: p.drag.clamp(0.0, 10.0),
                turbulence: p.turbulence.clamp(0.0, 12.0),
                wind_influence: p.wind_influence.clamp(0.0, 3.0),
                collision_bounce: p.collision_bounce.clamp(0.0, 1.0),
                spin_rad_s: p.spin_speed_deg.clamp(-720.0, 720.0).to_radians() * spin_sign,
                age: 0.0,
                max_life: max_life * life_jitter,
                size,
                end_size_scale: p.end_size_scale.clamp(0.05, 4.0),
                color: p.color,
                end_color: p.end_color,
                rotation_rad: rot_rad,
                flipbook_cols: fb_cols,
                flipbook_rows: fb_rows,
                flipbook_fps: p.flipbook_fps.max(1.0),
                flipbook_loop: p.flipbook_loop,
            });
            emitter_count += 1;
        }
    }

    fn step(
        &mut self,
        scene: &SceneDocument,
        selected_id: Option<u32>,
        burst_timer: f32,
        dt: f32,
    ) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.min(0.1);
        self.sim_time += dt;
        let burst_triggered = burst_timer > self.last_burst_timer + 1e-4;
        self.last_burst_timer = burst_timer;

        if burst_triggered {
            let mut spawned_any = false;
            if let Some(sid) = selected_id {
                if let Some(node) = scene.node_by_id(sid) {
                    if node.kind == NodeKind::ParticleEmitter {
                        let count = node.particles.burst_count.clamp(8, 128) as usize;
                        self.spawn_from_node(scene, sid, count);
                        spawned_any = true;
                    }
                }
            }
            if !spawned_any {
                let emitters: Vec<(u32, usize)> = scene
                    .nodes
                    .iter()
                    .filter(|n| {
                        n.kind == NodeKind::ParticleEmitter && scene.is_effectively_visible(n.id)
                    })
                    .map(|n| (n.id, n.particles.burst_count.clamp(8, 64) as usize))
                    .collect();
                for (nid, count) in emitters {
                    self.spawn_from_node(scene, nid, count);
                }
            }
        }

        let continuous: Vec<(u32, f32)> = scene
            .nodes
            .iter()
            .filter(|n| {
                n.kind == NodeKind::ParticleEmitter
                    && scene.is_effectively_visible(n.id)
                    && n.particles.playing
                    && n.particles.emission_rate > 0.0
            })
            .map(|n| (n.id, n.particles.emission_rate.clamp(0.0, 240.0)))
            .collect();

        for (nid, rate) in continuous {
            let acc = self.accum.entry(nid).or_insert(0.0);
            *acc += rate * dt;
            let n_spawn = (*acc).floor() as usize;
            if n_spawn > 0 {
                *acc -= n_spawn as f32;
                self.spawn_from_node(scene, nid, n_spawn.min(24));
            }
        }

        let mut active_wind_ids: HashSet<u32> = HashSet::new();
        let wind_fields: Vec<ActiveWindField> = scene
            .nodes
            .iter()
            .filter(|n| {
                n.kind == NodeKind::WindZone3D
                    && n.wind_zone.affects_particles
                    && scene.is_effectively_visible(n.id)
            })
            .map(|n| {
                active_wind_ids.insert(n.id);
                let gp = self.wind_gust_phases.entry(n.id).or_insert(0.0);
                *gp = (*gp + dt * n.wind_zone.gust_frequency.clamp(0.0, 10.0) * std::f32::consts::TAU)
                    .rem_euclid(std::f32::consts::TAU * 64.0);
                let w = scene.world_transform(n.id);
                let rot = euler_yxz_deg_to_quat(w.rotation_deg);
                let local_dir = Vec3::from_array(n.wind_zone.direction)
                    .try_normalize()
                    .unwrap_or(Vec3::X);
                let dir_v = (rot * local_dir).try_normalize().unwrap_or(Vec3::X);
                ActiveWindField {
                    origin: w.position,
                    dir: dir_v.to_array(),
                    inv_rot: rot.inverse(),
                    box_half_extents: [
                        (w.scale[0].abs() * 3.0).max(0.25),
                        (w.scale[1].abs() * 3.0).max(0.25),
                        (w.scale[2].abs() * 3.0).max(0.25),
                    ],
                    box_range: n.wind_zone.box_range,
                    strength: n.wind_zone.strength.clamp(0.0, 80.0),
                    turbulence: n.wind_zone.turbulence.clamp(0.0, 5.0),
                    gust_phase: *gp,
                    radius: n.wind_zone.radius.max(0.5),
                    directional: n.wind_zone.directional,
                }
            })
            .collect();
        self.wind_gust_phases.retain(|id, _| active_wind_ids.contains(id));

        let sim_t = self.sim_time;
        for pt in &mut self.particles {
            if pt.local_space {
                if let Some(em_node) = scene.node_by_id(pt.emitter_id) {
                    let _ = em_node;
                    let cur = scene.world_transform(pt.emitter_id).position;
                    let dx = cur[0] - pt.emitter_prev_pos[0];
                    let dy = cur[1] - pt.emitter_prev_pos[1];
                    let dz = cur[2] - pt.emitter_prev_pos[2];
                    pt.pos[0] += dx;
                    pt.pos[1] += dy;
                    pt.pos[2] += dz;
                    pt.emitter_prev_pos = cur;
                }
            }
            pt.age += dt;
            pt.vel[1] += pt.gravity * dt;

            if pt.wind_influence > 1e-4 && !wind_fields.is_empty() {
                for wf in &wind_fields {
                    if wf.strength <= 1e-4 {
                        continue;
                    }
                    let dx = pt.pos[0] - wf.origin[0];
                    let dy = pt.pos[1] - wf.origin[1];
                    let dz = pt.pos[2] - wf.origin[2];
                    let dist = (dx * dx + dy * dy + dz * dz).sqrt();
                    let falloff = if wf.box_range {
                        let local = wf.inv_rot * Vec3::new(dx, dy, dz);
                        let nx = local.x.abs() / wf.box_half_extents[0];
                        let ny = local.y.abs() / wf.box_half_extents[1];
                        let nz = local.z.abs() / wf.box_half_extents[2];
                        let m = nx.max(ny).max(nz);
                        if m >= 1.0 {
                            continue;
                        }
                        (1.0_f32 - (m - 0.72_f32).max(0.0_f32) * 3.5_f32).clamp(0.15_f32, 1.0_f32)
                    } else {
                        if dist >= wf.radius {
                            continue;
                        }
                        let norm_d = (dist / wf.radius).clamp(0.0, 1.0);
                        (1.0 - norm_d * norm_d).clamp(0.0, 1.0)
                    };
                    let gust = 1.0 + 0.35 * wf.gust_phase.sin();
                    let accel = wf.strength * gust * falloff * pt.wind_influence;
                    if wf.directional || wf.box_range {
                        pt.vel[0] += wf.dir[0] * accel * dt;
                        pt.vel[1] += wf.dir[1] * accel * dt;
                        pt.vel[2] += wf.dir[2] * accel * dt;
                    } else if dist > 1e-4 {
                        pt.vel[0] += (dx / dist) * accel * dt;
                        pt.vel[1] += (dy / dist) * accel * dt;
                        pt.vel[2] += (dz / dist) * accel * dt;
                    }
                    if wf.turbulence > 1e-4 {
                        let wt = wf.turbulence * falloff * pt.wind_influence;
                        let px = pt.pos[0] * 0.7 + sim_t * 1.9;
                        let pz = pt.pos[2] * 0.7 - sim_t * 1.5;
                        pt.vel[0] += pz.sin() * wt * dt;
                        pt.vel[2] += px.cos() * wt * dt;
                    }
                }
            }

            if pt.turbulence > 1e-4 {
                let freq = 1.35;
                let tx = pt.pos[0] * freq + sim_t * 2.1;
                let ty = pt.pos[1] * freq + sim_t * 1.7;
                let tz = pt.pos[2] * freq - sim_t * 1.9;
                let cx = (ty.sin() * tz.cos()) * pt.turbulence;
                let cy = (tz.sin() * tx.cos()) * pt.turbulence * 0.6;
                let cz = (tx.sin() * ty.cos()) * pt.turbulence;
                pt.vel[0] += cx * dt;
                pt.vel[1] += cy * dt;
                pt.vel[2] += cz * dt;
            }

            if pt.drag > 1e-4 {
                let damp = (-pt.drag * dt).exp();
                pt.vel[0] *= damp;
                pt.vel[1] *= damp;
                pt.vel[2] *= damp;
            }

            pt.pos[0] += pt.vel[0] * dt;
            pt.pos[1] += pt.vel[1] * dt;
            pt.pos[2] += pt.vel[2] * dt;
            pt.rotation_rad += pt.spin_rad_s * dt;

            if pt.collision_bounce > 1e-4 {
                let (ground_y, normal) = (0.0_f32, [0.0_f32, 1.0, 0.0]);
                let floor_y = ground_y + pt.size * 0.25;
                if pt.pos[1] < floor_y {
                    pt.pos[1] = floor_y;
                    let v = Vec3::from_array(pt.vel);
                    let n = Vec3::from_array(normal).try_normalize().unwrap_or(Vec3::Y);
                    let vn = v.dot(n);
                    if vn < 0.0 {
                        let reflected = v - n * ((1.0 + pt.collision_bounce) * vn);
                        let tangent_damp = 0.82;
                        let new_n = reflected.dot(n);
                        let new_t = (reflected - n * new_n) * tangent_damp;
                        let out_v = new_t + n * new_n;
                        pt.vel = out_v.to_array();
                    }
                }
            }
        }
        self.particles.retain(|pt| pt.age < pt.max_life);
    }

    fn fill_live_particles(&self, out: &mut Vec<LiveParticle>) {
        out.clear();
        if out.capacity() < self.particles.len() {
            out.reserve(self.particles.len() - out.capacity());
        }
        for pt in &self.particles {
            let t = (pt.age / pt.max_life).clamp(0.0, 1.0);
            let r = pt.color[0] + (pt.end_color[0] - pt.color[0]) * t;
            let g = pt.color[1] + (pt.end_color[1] - pt.color[1]) * t;
            let b = pt.color[2] + (pt.end_color[2] - pt.color[2]) * t;
            let raw_alpha = (pt.color[3] + (pt.end_color[3] - pt.color[3]) * t).clamp(0.0, 1.0);
            let (r, g, b, alpha) = if pt.blend_mode == 1 {
                let glow = 1.0 + 0.45 * (1.0 - t);
                (r * glow, g * glow, b * glow, (raw_alpha * 0.85).clamp(0.0, 1.0))
            } else {
                (r, g, b, raw_alpha)
            };
            let size_scale = 1.0 + (pt.end_size_scale - 1.0) * t;
            let uv_rect = if pt.flipbook_cols > 1 || pt.flipbook_rows > 1 {
                let total = (pt.flipbook_cols * pt.flipbook_rows).max(1);
                let raw_frame = (pt.age * pt.flipbook_fps).floor() as u32;
                let frame = if pt.flipbook_loop {
                    raw_frame % total
                } else {
                    raw_frame.min(total - 1)
                };
                let col = frame % pt.flipbook_cols;
                let row = frame / pt.flipbook_cols;
                let du = 1.0 / pt.flipbook_cols as f32;
                let dv = 1.0 / pt.flipbook_rows as f32;
                [col as f32 * du, row as f32 * dv, (col + 1) as f32 * du, (row + 1) as f32 * dv]
            } else {
                [0.0, 0.0, 1.0, 1.0]
            };
            out.push(LiveParticle {
                position: pt.pos,
                size: (pt.size * size_scale).max(0.02),
                color: [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0), alpha],
                rotation_rad: pt.rotation_rad,
                uv_rect,
            });
        }
    }
}

struct StudioHost {
    egui_ctx: egui::Context,
    ui: BbeStudioUi,
    pending_events: Vec<egui::Event>,
    screen_px: [u32; 2],
    pixels_per_point: f32,
    start_time: Instant,
    last_frame: Instant,
    smoothed_fps: f32,
    displayed_fps: f32,
    last_fps_display_update: Instant,
    wants_keyboard: bool,
    gizmo_drag_tried: bool,
    gizmo_drag_undo_pushed: bool,
    surface_drag_node_id: Option<u32>,
    surface_drag_undo_pushed: bool,
    surface_drag_half_extents: Vec3,
    surface_drag_center_offset: Vec3,
    saved_playtest_doc: Option<SceneDocument>,
    saved_playtest_scene_name: Option<String>,
    saved_playtest_dirty: bool,
    saved_playtest_undo_stack: Option<UndoStack>,
    saved_playtest_multi_selected: Option<HashSet<u32>>,
    saved_playtest_collapsed_nodes: Option<HashSet<u32>>,
    saved_playtest_script_tab: Option<ScriptTab>,
    pending_storage_root: Option<PathBuf>,
    stop_audio_requested: bool,
    playtest_pointers: HashMap<i32, (f32, f32)>,
    last_viewport_rect_logical: egui::Rect,
    pinch_in_viewport: Option<bool>,
    last_synced_revision: u64,
    last_locked_sync_revision: u64,
    last_selection_fingerprint: (Option<u32>, Option<u32>, bool, u64),
    last_synced_playtest: bool,
    config_dir: Option<PathBuf>,
    file_manager: Option<ProjectFileManager>,
    file_manager_project: Option<String>,
    cached_render_params: LiveSceneParams,
    cached_render_params_valid: bool,
    suppress_next_tap_pick: bool,
    pending_import_kind_host: Option<ImportRequestKind>,
    loaded_custom_meshes: HashMap<String, CachedCustomMesh>,
    mesh_cache_tick: u64,
    failed_mesh_paths: HashSet<String>,
    multi_drag_targets: Vec<MultiDragTarget>,
    playtest_keys_held: HashSet<i32>,
    last_autosave_time: Instant,
    particle_sim: EditorParticleSim,
    cloud_drift_phase: [f32; 3],
    wind_gust_phase: f32,
    wind_zone_flow_phase: f32,
    wind_carve_envelope: f32,
    last_wind_jet_pos_force: [f32; 4],
    last_wind_jet_dir_carve: [f32; 4],
    last_wind_jet_box_extents: [f32; 4],
    last_wind_jet_inv_rot: [f32; 4],
    smoke_swirl_phase: HashMap<u32, f32>,
    smoke_form_age: HashMap<u32, f32>,
    smoke_advect_state: HashMap<u32, ([f32; 3], [f32; 3], f32)>,
    last_vol_phase_time: Instant,
    rig_cache: RigRuntimeCache,
    playtest_anim_player_id: Option<u32>,
    playtest_scene_revision: u64,
    model_import_tx: mpsc::Sender<ModelImportJobResult>,
    model_import_rx: mpsc::Receiver<ModelImportJobResult>,
    last_import_progress_version: u64,
    fps_look_drag_active: bool,
    was_editor_joystick_active: bool,
    applied_ui_scale: f32,
    input_scratch: Vec<crate::input_queue::QueuedInputEvent>,
    last_frame_time_nanos: i64,
    ime_bottom_px: i32,
    viewport_rect_px: Option<[f32; 4]>,
    editor_joystick_state: (bool, f32, f32, f32, f32),
    last_reported_project_name: Option<String>,
    mouse_cursor_px: Option<[f32; 2]>,
    pointer_captured: bool,
    mcp_server: Option<bbe_engine::mcp::McpServerHandle>,
    mcp_identity: Option<bbe_engine::mcp::McpDeviceIdentity>,
    mcp_initialized: bool,
    mcp_last_stats_key: (u64, bool, bool, u64, u64),
    standalone_booted: bool,
    framed_scene_key: Option<(String, String)>,
    renderer: Option<SendBackend>,
    #[cfg(target_os = "android")]
    active_window: usize,
}

impl StudioHost {
    fn new() -> Self {
        crate::crash_guard::install_panic_hook();
        let now = Instant::now();
        let (model_import_tx, model_import_rx) = mpsc::channel();
        let mut host = Self {
            egui_ctx: egui::Context::default(),
            ui: BbeStudioUi::new(std::env::temp_dir().join("BBE")),
            pending_events: Vec::with_capacity(32),
            screen_px: [1280, 720],
            pixels_per_point: 2.0,
            start_time: now,
            last_frame: now,
            smoothed_fps: 60.0,
            displayed_fps: 60.0,
            last_fps_display_update: now,
            wants_keyboard: false,
            gizmo_drag_tried: false,
            gizmo_drag_undo_pushed: false,
            surface_drag_node_id: None,
            surface_drag_undo_pushed: false,
            surface_drag_half_extents: Vec3::splat(0.5),
            surface_drag_center_offset: Vec3::ZERO,
            saved_playtest_doc: None,
            saved_playtest_scene_name: None,
            saved_playtest_dirty: false,
            saved_playtest_undo_stack: None,
            saved_playtest_multi_selected: None,
            saved_playtest_collapsed_nodes: None,
            saved_playtest_script_tab: None,
            pending_storage_root: None,
            stop_audio_requested: false,
            playtest_pointers: HashMap::new(),
            last_viewport_rect_logical: egui::Rect::NOTHING,
            pinch_in_viewport: None,
            last_synced_revision: 0,
            last_locked_sync_revision: u64::MAX,
            last_selection_fingerprint: (None, None, false, u64::MAX),
            last_synced_playtest: false,
            config_dir: None,
            file_manager: None,
            file_manager_project: None,
            cached_render_params: LiveSceneParams::default(),
            cached_render_params_valid: false,
            suppress_next_tap_pick: false,
            pending_import_kind_host: None,
            loaded_custom_meshes: HashMap::new(),
            mesh_cache_tick: 0,
            failed_mesh_paths: HashSet::new(),
            multi_drag_targets: Vec::new(),
            playtest_keys_held: HashSet::new(),
            last_autosave_time: now,
            particle_sim: EditorParticleSim::new(),
            cloud_drift_phase: [0.0; 3],
            wind_gust_phase: 0.0,
            wind_zone_flow_phase: 0.0,
            wind_carve_envelope: 0.0,
            last_wind_jet_pos_force: [0.0; 4],
            last_wind_jet_dir_carve: [1.0, 0.0, 0.0, 1.0],
            last_wind_jet_box_extents: [4.0, 4.0, 4.0, 1.0],
            last_wind_jet_inv_rot: [0.0, 0.0, 0.0, 1.0],
            smoke_swirl_phase: HashMap::new(),
            smoke_form_age: HashMap::new(),
            smoke_advect_state: HashMap::new(),
            last_vol_phase_time: now,
            rig_cache: RigRuntimeCache::new(),
            playtest_anim_player_id: None,
            playtest_scene_revision: 1,
            model_import_tx,
            model_import_rx,
            last_import_progress_version: super::import_progress_version(),
            fps_look_drag_active: false,
            was_editor_joystick_active: false,
            applied_ui_scale: 1.0,
            input_scratch: Vec::with_capacity(64),
            last_frame_time_nanos: 0,
            ime_bottom_px: 0,
            viewport_rect_px: None,
            editor_joystick_state: (false, 0.0, 0.0, 0.0, 0.0),
            last_reported_project_name: None,
            mouse_cursor_px: None,
            pointer_captured: false,
            mcp_server: None,
            mcp_identity: None,
            mcp_initialized: false,
            mcp_last_stats_key: (u64::MAX, false, false, 0, 0),
            standalone_booted: false,
            framed_scene_key: None,
            renderer: None,
            #[cfg(target_os = "android")]
            active_window: 0,
        };
        host.reset_egui_context();
        host
    }

    fn update_density(&mut self, density: f32) {
        if density.is_finite() && density > 0.0 {
            self.pixels_per_point = (density * 0.85).clamp(1.25, 3.0);
        }
    }

    #[cfg(not(target_os = "android"))]
    fn update_desktop_scale(&mut self, scale: f32) {
        if scale.is_finite() && scale > 0.0 {
            self.pixels_per_point = scale.clamp(1.0, 3.0);
        }
    }

    fn effective_ppp(&self) -> f32 {
        let scale = if self.egui_ctx.input(|i| i.pointer.any_down()) {
            self.applied_ui_scale
        } else {
            self.ui.settings.ui_scale
        };
        (self.pixels_per_point.clamp(1.0, 3.5) * scale.clamp(0.80, 1.25)).clamp(1.0, 4.5)
    }

    fn push_text_input(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut parts = normalized.split('\n').peekable();
        while let Some(chunk) = parts.next() {
            if !chunk.is_empty() {
                self.pending_events
                    .push(egui::Event::Text(chunk.to_string()));
            }
            if parts.peek().is_some() {
                self.push_key_event(66, true);
                self.push_key_event(66, false);
            }
        }
    }

    fn reset_egui_context(&mut self) {
        self.egui_ctx = egui::Context::default();
        bbe_editor_ui::apply_studio_theme(&self.egui_ctx);
    }

    fn revalidate_selected_node(&mut self) {
        if let Some(sel) = self.ui.selected_node_id {
            if self.ui.scene.node_by_id(sel).is_none() {
                self.ui.selected_node_id = self.ui.scene.environment_id();
            }
        }
    }

    fn elapsed_secs(&self) -> f64 {
        (Instant::now() - self.start_time).as_secs_f64()
    }

    fn set_config_dir(&mut self, dir: PathBuf) {
        if self.config_dir.as_ref() == Some(&dir) {
            return;
        }
        let settings_path = dir.join("studio_settings.json");
        self.config_dir = Some(dir);
        self.ui.settings = StudioSettings::load_from_path(&settings_path);
        self.ui.apply_settings();
        self.ui.settings_dirty = false;
    }

    pub fn on_trim_memory(&mut self, level: i32) {
        let aggressive = level >= 15;
        let undo_keep = if aggressive { 4 } else { 8 };
        self.ui.undo_stack.trim_to(undo_keep);
        if let Some(saved) = self.saved_playtest_undo_stack.as_mut() {
            saved.trim_to(undo_keep);
        }
        let active_mesh_paths: std::collections::HashSet<String> = self
            .ui
            .scene
            .nodes
            .iter()
            .filter_map(|n| n.mesh.mesh_path.clone())
            .collect();
        self.loaded_custom_meshes
            .retain(|k, _| active_mesh_paths.contains(k));
        if aggressive {
            self.loaded_custom_meshes.shrink_to_fit();
        }
        if let Some(SendBackend(backend)) = self.renderer.as_mut() {
            match backend {
                super::LiveBackend::Vulkan(vk_r) => vk_r.trim_memory(aggressive),
                #[cfg(target_os = "android")]
                super::LiveBackend::Gles(_) => {}
            }
        }
    }

    fn autosave_settings_if_dirty(&mut self) {
        if !self.ui.settings_dirty {
            return;
        }
        if let Some(dir) = self.config_dir.as_ref() {
            let path = dir.join("studio_settings.json");
            match self.ui.settings.save_to_path(&path) {
                Ok(()) => {
                    self.ui.settings_dirty = false;
                }
                Err(err) => {
                    self.ui.log_error(err);
                }
            }
        }
    }

    fn ensure_file_manager(&mut self) {
        if self.file_manager_project == self.ui.active_project {
            if self.ui.active_project.is_some() && self.file_manager.is_none() {
                if let Some(proj) = self.ui.active_project.clone() {
                    let root = self.ui.storage.project_dir(&proj);
                    self.file_manager = ProjectFileManager::new(root).ok();
                    self.sync_file_browser();
                }
            }
            return;
        }
        self.loaded_custom_meshes.clear();
        self.failed_mesh_paths.clear();
        if let Some(backend) = self.renderer.as_mut() {
            match &mut backend.0 {
                super::LiveBackend::Vulkan(vk) => vk.reset_material_diag_logs(),
                #[cfg(target_os = "android")]
                super::LiveBackend::Gles(_) => {}
            }
        }
        match self.ui.active_project.clone() {
            Some(proj) => {
                crate::crash_guard::set_active_project(Some(&proj));
                let root = self.ui.storage.project_dir(&proj);
                self.file_manager = ProjectFileManager::new(root).ok();
                self.file_manager_project = Some(proj);
                self.sync_file_browser();
            }
            None => {
                crate::crash_guard::set_active_project(None);
                self.file_manager = None;
                self.file_manager_project = None;
                self.ui.file_browser.current_rel.clear();
                self.ui.file_browser.breadcrumbs.clear();
                self.ui.file_browser.entries.clear();
                self.ui.file_browser.selected_rel = None;
                self.ui.file_browser.clear_clipboard();
                self.ui.available_textures.clear();
                self.ui.available_meshes.clear();
                self.ui.available_audio.clear();
            }
        }
    }

    fn insert_cached_mesh(
        &mut self,
        key: String,
        mesh: Arc<CpuMesh>,
        bounds_min: [f32; 3],
        bounds_max: [f32; 3],
        collider_cache: Option<Arc<CachedModelCollider>>,
    ) {
        self.mesh_cache_tick = self.mesh_cache_tick.wrapping_add(1);
        if !self.loaded_custom_meshes.contains_key(&key)
            && self.loaded_custom_meshes.len() >= MAX_CACHED_CUSTOM_MESHES
        {
            if let Some(lru_key) = self
                .loaded_custom_meshes
                .iter()
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(k, _)| k.clone())
            {
                self.loaded_custom_meshes.remove(&lru_key);
            }
        }
        self.failed_mesh_paths.remove(&key);
        self.loaded_custom_meshes.insert(
            key,
            CachedCustomMesh {
                mesh,
                bounds_min,
                bounds_max,
                collider_cache,
                last_used: self.mesh_cache_tick,
            },
        );
    }

    fn ensure_collider_cache(&mut self, mesh_path: &str) -> Option<Arc<CachedModelCollider>> {
        let entry = self.loaded_custom_meshes.get_mut(mesh_path)?;
        if entry.collider_cache.is_none() {
            let built = build_cached_model_collider(&entry.mesh.positions, &entry.mesh.indices);
            entry.collider_cache = Some(Arc::new(built));
        }
        entry.collider_cache.as_ref().map(Arc::clone)
    }

    fn invalidate_mesh_cache(&mut self, rel_path: &str) {
        let prefix = format!("{rel_path}/");
        let sub_prefix = format!("{rel_path}#sub=");
        self.loaded_custom_meshes
            .retain(|k, _| k != rel_path && !k.starts_with(&prefix) && !k.starts_with(&sub_prefix));
        self.failed_mesh_paths
            .retain(|k| k != rel_path && !k.starts_with(&prefix) && !k.starts_with(&sub_prefix));
    }

    fn sync_import_progress_from_bridge(&mut self) {
        let ver = super::import_progress_version();
        if ver != self.last_import_progress_version {
            self.last_import_progress_version = ver;
            if let Some(state) = super::clone_import_progress_bridge() {
                self.ui.import_progress = Some(state);
            }
        }
    }

    fn spawn_background_model_import(&mut self, rel_path: String, abs_path: PathBuf) {
        let display_name = rel_path
            .rsplit('/')
            .next()
            .unwrap_or(&rel_path)
            .to_string();
        let project_root = self
            .file_manager
            .as_ref()
            .map(|fm| fm.root().to_path_buf())
            .or_else(|| {
                self.ui
                    .active_project
                    .as_deref()
                    .map(|p| self.ui.storage.project_dir(p))
            });
        let Some(project_root) = project_root else {
            let toast_exp = self.elapsed_secs() + 3.0;
            self.ui
                .file_browser
                .set_status_toast("No active project", toast_exp);
            return;
        };
        let mut init_state = ImportProgressState::default();
        init_state.active = true;
        init_state.filename = display_name.clone();
        init_state.stage = "Parsing geometry".to_string();
        init_state.progress = 0.50;
        super::set_import_progress_bridge(init_state.clone());
        self.last_import_progress_version = super::import_progress_version();
        self.ui.import_progress = Some(init_state);

        let tx = self.model_import_tx.clone();
        let _ = std::thread::Builder::new()
            .name("bbe-model-import".to_string())
            .spawn(move || {
                let dname = display_name.clone();
                let parse_res = load_model_scene_with_progress(&abs_path, |frac, detail| {
                    let mapped = 0.50 + frac.clamp(0.0, 1.0) * 0.20;
                    super::update_import_progress_bridge(|st| {
                        st.active = true;
                        st.completed = false;
                        st.error = None;
                        st.filename = dname.clone();
                        st.stage = "Parsing geometry".to_string();
                        st.progress = mapped;
                        st.detail = detail.to_string();
                    });
                });
                let mut scene = match parse_res {
                    Ok(s) => s,
                    Err(err) => {
                        let _ = tx.send(Err((rel_path, display_name, err)));
                        return;
                    }
                };

                let total_tex = scene.textures.len();
                super::update_import_progress_bridge(|st| {
                    st.active = true;
                    st.filename = display_name.clone();
                    st.stage = "Extracting textures".to_string();
                    st.progress = 0.70;
                    st.detail = format!("0/{total_tex}");
                    st.textures_total = total_tex;
                });

                let path_hash8 = format!(
                    "{:08x}",
                    (bbe_assets::fnv1a_64(rel_path.as_bytes()) & 0xFFFF_FFFF) as u32
                );
                let model_stem = Path::new(&rel_path)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(sanitize_filename_token)
                    .unwrap_or_else(|| "model".to_string());
                let tex_subdir = format!("textures/{model_stem}_{path_hash8}");
                let mut extracted_tex_rels = Vec::with_capacity(total_tex);
                let mut newly_written_tex_abs = Vec::new();
                let mut textures_extracted_count = 0usize;
                let mut dedup_by_hash: HashMap<u64, String> = HashMap::new();

                if !scene.textures.is_empty() {
                    let _ = std::fs::create_dir_all(project_root.join(&tex_subdir));
                    for (idx, tex) in scene.textures.iter_mut().enumerate() {
                        let chash = if tex.content_hash != 0 {
                            tex.content_hash
                        } else {
                            bbe_assets::fnv1a_64(&tex.bytes)
                        };
                        if let Some(existing_rel) = dedup_by_hash.get(&chash) {
                            extracted_tex_rels.push(existing_rel.clone());
                        } else {
                            let tex_name = if tex.name.trim().is_empty() {
                                format!("tex{idx}")
                            } else {
                                sanitize_filename_token(&tex.name)
                            };
                            let ext = tex.extension.trim().trim_start_matches('.');
                            let ext = if ext.is_empty() { "png" } else { ext };
                            let content_hash8 = format!("{:08x}", (chash & 0xFFFF_FFFF) as u32);
                            let rel = format!("{tex_subdir}/{tex_name}_{idx}_{content_hash8}.{ext}");
                            let abs = project_root.join(&rel);
                            if bbe_engine::write_atomic_bytes(&abs, &tex.bytes).is_ok() {
                                dedup_by_hash.insert(chash, rel.clone());
                                extracted_tex_rels.push(rel);
                                newly_written_tex_abs.push(abs);
                                textures_extracted_count += 1;
                            } else {
                                extracted_tex_rels.push(String::new());
                            }
                        }
                        tex.bytes.clear();
                        tex.bytes.shrink_to_fit();
                        let frac = (idx + 1) as f32 / total_tex.max(1) as f32;
                        super::update_import_progress_bridge(|st| {
                            st.stage = "Extracting textures".to_string();
                            st.progress = 0.70 + frac * 0.15;
                            st.detail = format!("{}/{total_tex}", idx + 1);
                        });
                    }
                }

                let total_subs = scene.submeshes.len();
                super::update_import_progress_bridge(|st| {
                    st.stage = "Building Model Colliders".to_string();
                    st.progress = 0.85;
                    st.detail = format!("0/{total_subs}");
                });

                let mut submesh_meshes = Vec::with_capacity(total_subs);
                let mut submesh_colliders = Vec::with_capacity(total_subs);
                for (idx, sub) in scene.submeshes.iter_mut().enumerate() {
                    let cpu_mesh = Arc::new(CpuMesh {
                        positions: std::mem::take(&mut sub.mesh.positions),
                        normals: std::mem::take(&mut sub.mesh.normals),
                        uvs: std::mem::take(&mut sub.mesh.uvs),
                        colors: std::mem::take(&mut sub.mesh.colors),
                        indices: std::mem::take(&mut sub.mesh.indices),
                        skin_joints: std::mem::take(&mut sub.mesh.skin_joints),
                        skin_weights: std::mem::take(&mut sub.mesh.skin_weights),
                        bind_positions: std::mem::take(&mut sub.mesh.bind_positions),
                        bind_normals: std::mem::take(&mut sub.mesh.bind_normals),
                        ..CpuMesh::default()
                    });
                    let collider =
                        Arc::new(build_cached_model_collider(&cpu_mesh.positions, &cpu_mesh.indices));
                    submesh_meshes.push(cpu_mesh);
                    submesh_colliders.push(collider);
                    let frac = (idx + 1) as f32 / total_subs.max(1) as f32;
                    super::update_import_progress_bridge(|st| {
                        st.stage = "Building Model Colliders".to_string();
                        st.progress = 0.85 + frac * 0.10;
                        st.detail = format!("{}/{total_subs}", idx + 1);
                    });
                }

                super::update_import_progress_bridge(|st| {
                    st.stage = "Building scene hierarchy".to_string();
                    st.progress = 0.95;
                    st.detail = format!("{} nodes", scene.nodes.len());
                });

                let _ = tx.send(Ok(PendingModelImport {
                    rel_path,
                    display_name,
                    scene,
                    extracted_tex_rels,
                    newly_written_tex_abs,
                    submesh_meshes,
                    submesh_colliders,
                    textures_extracted_count,
                }));
            });
    }

    fn apply_imported_material_to_node(
        &mut self,
        node_id: u32,
        mat: &ImportedMaterial,
        model_rel: &str,
        extracted_tex_rels: &[String],
        materials_applied: &mut usize,
        textures_applied: &mut usize,
        custom_props_imported: &mut usize,
    ) {
        if let Some(node) = self.ui.scene.node_by_id_mut(node_id) {
            let (tex_count, prop_count) =
                apply_imported_material_fields(node, mat, model_rel, extracted_tex_rels);
            *textures_applied += tex_count;
            *custom_props_imported += prop_count;
            *materials_applied += 1;
        }
    }

    fn apply_imported_light_to_node(&mut self, node_id: u32, light: &ImportedLight) {
        if let Some(node) = self.ui.scene.node_by_id_mut(node_id) {
            node.light.color = light.color;
            node.light.intensity = light.intensity.max(0.0);
            node.light.range = light.range.max(0.5);
            node.light.spot_angle_deg = light.outer_cone_deg.clamp(5.0, 85.0);
            node.light.enabled = true;
            if light.kind == ImportedLightKind::Spot && light.inner_cone_deg > 0.0 {
                node.custom_properties.insert(
                    "inner_cone_deg".to_string(),
                    format!("{:.2}", light.inner_cone_deg),
                );
            }
        }
    }

    fn finalize_model_import(&mut self, import: PendingModelImport) {
        if let Some(backend) = self.renderer.as_mut() {
            match &mut backend.0 {
                super::LiveBackend::Vulkan(vk) => {
                    for abs_tex in &import.newly_written_tex_abs {
                        vk.invalidate_texture_path(&abs_tex.to_string_lossy());
                    }
                }
                #[cfg(target_os = "android")]
                super::LiveBackend::Gles(_) => {}
            }
        }

        for (idx, sub) in import.scene.submeshes.iter().enumerate() {
            if let (Some(mesh), Some(collider)) = (
                import.submesh_meshes.get(idx),
                import.submesh_colliders.get(idx),
            ) {
                self.insert_cached_mesh(
                    format!("{}#sub={idx}", import.rel_path),
                    Arc::clone(mesh),
                    sub.mesh.bounds_min,
                    sub.mesh.bounds_max,
                    Some(Arc::clone(collider)),
                );
            }
        }

        if import.textures_extracted_count > 0 {
            self.sync_file_browser();
        }

        self.ui.push_undo();

        let needs_root = import.scene.nodes.len() > 1
            || import.scene.submeshes.len() > 1
            || !import.scene.lights.is_empty()
            || !import.scene.skeletons.is_empty()
            || !import.scene.animations.is_empty();
        let mut nodes_created = 0usize;
        let mut meshes_created = 0usize;
        let mut materials_applied = 0usize;
        let mut textures_applied = 0usize;
        let mut lights_converted = 0usize;
        let mut custom_props_imported = 0usize;

        let root_id_opt = if needs_root {
            let rid = self.ui.scene.add_node(NodeKind::Node3D, None);
            if let Some(root) = self.ui.scene.node_by_id_mut(rid) {
                root.name = if import.scene.root_name.trim().is_empty() {
                    import.display_name.clone()
                } else {
                    import.scene.root_name.clone()
                };
                root.transform.position = import.scene.root_offset;
                root.transform.rotation_deg = [0.0, 0.0, 0.0];
                root.transform.scale = [import.scene.root_scale; 3];
                root.collider.enabled = true;
                root.collider.shape = ColliderShapeKind::Model;
            }
            nodes_created += 1;
            Some(rid)
        } else {
            None
        };

        let mut spawned_skeleton_ids: Vec<u32> = Vec::with_capacity(import.scene.skeletons.len());
        let mut spawned_bone_ids: Vec<Vec<Option<u32>>> =
            Vec::with_capacity(import.scene.skeletons.len());
        let mut bones_created = 0usize;
        for skel in &import.scene.skeletons {
            let sid = self.ui.scene.add_node(NodeKind::Skeleton3D, root_id_opt);
            let root_bone_name = skel
                .bones
                .iter()
                .find(|b| b.parent_bone.is_none())
                .or_else(|| skel.bones.first())
                .map(|b| b.name.clone())
                .unwrap_or_default();
            if let Some(snode) = self.ui.scene.node_by_id_mut(sid) {
                snode.name = skel.name.clone();
                snode.skeleton.skin_name = skel.name.clone();
                snode.skeleton.root_bone_name = root_bone_name;
                snode.skeleton.bone_count = skel.bones.len() as u32;
                snode.skeleton.show_bones = true;
            }
            spawned_skeleton_ids.push(sid);
            nodes_created += 1;

            let mut bone_node_ids: Vec<Option<u32>> = vec![None; skel.bones.len()];
            let mut remaining = skel.bones.len();
            let mut passes = 0usize;
            while remaining > 0 && passes <= skel.bones.len() {
                passes += 1;
                let mut progressed = false;
                for (bi, bone) in skel.bones.iter().enumerate() {
                    if bone_node_ids[bi].is_some() {
                        continue;
                    }
                    let parent_node_id = match bone.parent_bone {
                        None => Some(sid),
                        Some(pbi) => {
                            if let Some(pid) = bone_node_ids.get(pbi).copied().flatten() {
                                Some(pid)
                            } else if passes == skel.bones.len() {
                                Some(sid)
                            } else {
                                None
                            }
                        }
                    };
                    if let Some(pid) = parent_node_id {
                        let bid = self.ui.scene.add_node(NodeKind::Bone3D, Some(pid));
                        if let Some(bnode) = self.ui.scene.node_by_id_mut(bid) {
                            bnode.name = bone.name.clone();
                            bnode.transform.position = bone.translation;
                            bnode.transform.rotation_deg = bone.rotation_deg;
                            bnode.transform.scale = bone.scale;
                            bnode.bone.bone_index = bi as u32;
                            bnode.bone.parent_bone_index = bone.parent_bone.map(|p| p as i32).unwrap_or(-1);
                            bnode.bone.length = bone.length;
                            bnode.bone.bind_position = bone.translation;
                            bnode.bone.bind_rotation_deg = bone.rotation_deg;
                            bnode.bone.bind_scale = bone.scale;
                            bnode.bone.inverse_bind_matrix = bone.inverse_bind_matrix;
                            bnode.bone.rest_local_matrix = Some(bone.rest_local_matrix);
                        }
                        bone_node_ids[bi] = Some(bid);
                        remaining -= 1;
                        nodes_created += 1;
                        bones_created += 1;
                        progressed = true;
                    }
                }
                if !progressed {
                    break;
                }
            }
            spawned_bone_ids.push(bone_node_ids);
        }

        let mut node_has_children = vec![false; import.scene.nodes.len()];
        for imp_node in &import.scene.nodes {
            if let Some(pi) = imp_node.parent {
                if pi < node_has_children.len() {
                    node_has_children[pi] = true;
                }
            }
        }

        let mut node_id_map: Vec<Option<u32>> = vec![None; import.scene.nodes.len()];
        let mut first_spawned_id = root_id_opt;

        for (idx, imp_node) in import.scene.nodes.iter().enumerate() {
            let parent_id = imp_node
                .parent
                .and_then(|pi| node_id_map.get(pi).copied().flatten())
                .or_else(|| {
                    imp_node.parent_bone.and_then(|(si, bi)| {
                        spawned_bone_ids
                            .get(si)
                            .and_then(|bones| bones.get(bi))
                            .copied()
                            .flatten()
                    })
                })
                .or(root_id_opt);
            let node_name = if imp_node.name.trim().is_empty() {
                if !needs_root && !import.scene.root_name.trim().is_empty() {
                    import.scene.root_name.clone()
                } else {
                    format!("Node_{idx}")
                }
            } else {
                imp_node.name.clone()
            };
            let (spawn_pos, spawn_scale) =
                if !needs_root && imp_node.parent.is_none() && imp_node.parent_bone.is_none() {
                (
                    [
                        imp_node.translation[0] * import.scene.root_scale
                            + import.scene.root_offset[0],
                        imp_node.translation[1] * import.scene.root_scale
                            + import.scene.root_offset[1],
                        imp_node.translation[2] * import.scene.root_scale
                            + import.scene.root_offset[2],
                    ],
                    [
                        imp_node.scale[0] * import.scene.root_scale,
                        imp_node.scale[1] * import.scene.root_scale,
                        imp_node.scale[2] * import.scene.root_scale,
                    ],
                )
            } else {
                (imp_node.translation, imp_node.scale)
            };

            if imp_node.submesh_indices.len() == 1 && imp_node.light_index.is_none() {
                let sub_idx = imp_node.submesh_indices[0];
                let pivot = import
                    .scene
                    .submeshes
                    .get(sub_idx)
                    .map(|s| s.pivot_offset)
                    .unwrap_or([0.0, 0.0, 0.0]);
                let has_pivot =
                    pivot[0].abs() > 1e-6 || pivot[1].abs() > 1e-6 || pivot[2].abs() > 1e-6;
                if has_pivot && node_has_children[idx] {
                    let group_id = self.ui.scene.add_node(NodeKind::Node3D, parent_id);
                    if let Some(node) = self.ui.scene.node_by_id_mut(group_id) {
                        node.name = node_name.clone();
                        node.transform.position = spawn_pos;
                        node.transform.rotation_deg = imp_node.rotation_deg;
                        node.transform.scale = spawn_scale;
                        for (k, v) in &imp_node.custom_properties {
                            node.custom_properties.insert(k.clone(), v.clone());
                            custom_props_imported += 1;
                        }
                    }
                    let mid = self.ui.scene.add_node(NodeKind::Mesh3D, Some(group_id));
                    if let Some(mnode) = self.ui.scene.node_by_id_mut(mid) {
                        mnode.name = import
                            .scene
                            .submeshes
                            .get(sub_idx)
                            .map(|s| s.name.clone())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| format!("{node_name}_Mesh"));
                        mnode.transform.position = pivot;
                        mnode.transform.rotation_deg = [0.0, 0.0, 0.0];
                        mnode.transform.scale = [1.0, 1.0, 1.0];
                        mnode.mesh.mesh_path = Some(format!("{}#sub={sub_idx}", import.rel_path));
                        let sub_is_skinned = import
                            .scene
                            .submeshes
                            .get(sub_idx)
                            .is_some_and(|s| {
                                !s.mesh.skin_joints.is_empty() && !s.mesh.skin_weights.is_empty()
                            });
                        if let Some(si) = imp_node.skin_index {
                            mnode.mesh.skin_index = Some(si);
                            mnode.mesh.skeleton_id = spawned_skeleton_ids.get(si).copied();
                        } else if sub_is_skinned && !spawned_skeleton_ids.is_empty() {
                            mnode.mesh.skin_index = Some(0);
                            mnode.mesh.skeleton_id = spawned_skeleton_ids.first().copied();
                        }
                        mnode.collider.shape = ColliderShapeKind::Model;
                        mnode.collider.enabled = false;
                    }
                    if let Some(sub) = import.scene.submeshes.get(sub_idx) {
                        if let Some(mi) = sub.material_index {
                            if let Some(mat) = import.scene.materials.get(mi) {
                                self.apply_imported_material_to_node(
                                    mid,
                                    mat,
                                    &import.rel_path,
                                    &import.extracted_tex_rels,
                                    &mut materials_applied,
                                    &mut textures_applied,
                                    &mut custom_props_imported,
                                );
                            }
                        }
                    }
                    node_id_map[idx] = Some(group_id);
                    if first_spawned_id.is_none() {
                        first_spawned_id = Some(group_id);
                    }
                    nodes_created += 2;
                    meshes_created += 1;
                } else {
                    let final_pos = if has_pivot {
                        let rot_yxz = euler_yxz_deg_to_quat(imp_node.rotation_deg);
                        let delta = rot_yxz
                            * Vec3::new(
                                spawn_scale[0] * pivot[0],
                                spawn_scale[1] * pivot[1],
                                spawn_scale[2] * pivot[2],
                            );
                        [
                            spawn_pos[0] + delta.x,
                            spawn_pos[1] + delta.y,
                            spawn_pos[2] + delta.z,
                        ]
                    } else {
                        spawn_pos
                    };
                    let nid = self.ui.scene.add_node(NodeKind::Mesh3D, parent_id);
                    if let Some(node) = self.ui.scene.node_by_id_mut(nid) {
                        node.name = node_name;
                        node.transform.position = final_pos;
                        node.transform.rotation_deg = imp_node.rotation_deg;
                        node.transform.scale = spawn_scale;
                        node.mesh.mesh_path = Some(format!("{}#sub={sub_idx}", import.rel_path));
                        let sub_is_skinned = import
                            .scene
                            .submeshes
                            .get(sub_idx)
                            .is_some_and(|s| {
                                !s.mesh.skin_joints.is_empty() && !s.mesh.skin_weights.is_empty()
                            });
                        if let Some(si) = imp_node.skin_index {
                            node.mesh.skin_index = Some(si);
                            node.mesh.skeleton_id = spawned_skeleton_ids.get(si).copied();
                        } else if sub_is_skinned && !spawned_skeleton_ids.is_empty() {
                            node.mesh.skin_index = Some(0);
                            node.mesh.skeleton_id = spawned_skeleton_ids.first().copied();
                        }
                        node.collider.shape = ColliderShapeKind::Model;
                        node.collider.enabled = !needs_root;
                        for (k, v) in &imp_node.custom_properties {
                            node.custom_properties.insert(k.clone(), v.clone());
                            custom_props_imported += 1;
                        }
                    }
                    if let Some(sub) = import.scene.submeshes.get(sub_idx) {
                        if let Some(mi) = sub.material_index {
                            if let Some(mat) = import.scene.materials.get(mi) {
                                self.apply_imported_material_to_node(
                                    nid,
                                    mat,
                                    &import.rel_path,
                                    &import.extracted_tex_rels,
                                    &mut materials_applied,
                                    &mut textures_applied,
                                    &mut custom_props_imported,
                                );
                            }
                        }
                    }
                    node_id_map[idx] = Some(nid);
                    if first_spawned_id.is_none() {
                        first_spawned_id = Some(nid);
                    }
                    nodes_created += 1;
                    meshes_created += 1;
                }
            } else if imp_node.submesh_indices.is_empty() && imp_node.light_index.is_some() {
                let li = imp_node.light_index.unwrap();
                if let Some(light) = import.scene.lights.get(li) {
                    let lkind = match light.kind {
                        ImportedLightKind::Point => NodeKind::PointLight,
                        ImportedLightKind::Spot => NodeKind::SpotLight,
                        ImportedLightKind::Directional => NodeKind::DirectionalLight,
                    };
                    let nid = self.ui.scene.add_node(lkind, parent_id);
                    if let Some(node) = self.ui.scene.node_by_id_mut(nid) {
                        node.name = if light.name.trim().is_empty() {
                            node_name
                        } else {
                            light.name.clone()
                        };
                        node.transform.position = spawn_pos;
                        node.transform.rotation_deg = imp_node.rotation_deg;
                        node.transform.scale = spawn_scale;
                        for (k, v) in &imp_node.custom_properties {
                            node.custom_properties.insert(k.clone(), v.clone());
                            custom_props_imported += 1;
                        }
                    }
                    self.apply_imported_light_to_node(nid, light);
                    node_id_map[idx] = Some(nid);
                    if first_spawned_id.is_none() {
                        first_spawned_id = Some(nid);
                    }
                    nodes_created += 1;
                    lights_converted += 1;
                }
            } else {
                let group_id = self.ui.scene.add_node(NodeKind::Node3D, parent_id);
                if let Some(node) = self.ui.scene.node_by_id_mut(group_id) {
                    node.name = node_name;
                    node.transform.position = spawn_pos;
                    node.transform.rotation_deg = imp_node.rotation_deg;
                    node.transform.scale = spawn_scale;
                    for (k, v) in &imp_node.custom_properties {
                        node.custom_properties.insert(k.clone(), v.clone());
                        custom_props_imported += 1;
                    }
                }
                node_id_map[idx] = Some(group_id);
                if first_spawned_id.is_none() {
                    first_spawned_id = Some(group_id);
                }
                nodes_created += 1;

                for &sub_idx in &imp_node.submesh_indices {
                    let sub_name = import
                        .scene
                        .submeshes
                        .get(sub_idx)
                        .map(|s| s.name.clone())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or_else(|| format!("SubMesh_{sub_idx}"));
                    let sub_pivot = import
                        .scene
                        .submeshes
                        .get(sub_idx)
                        .map(|s| s.pivot_offset)
                        .unwrap_or([0.0, 0.0, 0.0]);
                    let mid = self.ui.scene.add_node(NodeKind::Mesh3D, Some(group_id));
                    let sub_is_skinned = import
                        .scene
                        .submeshes
                        .get(sub_idx)
                        .map(|s| !s.mesh.skin_joints.is_empty() && !s.mesh.skin_weights.is_empty())
                        .unwrap_or(false);
                    if let Some(mnode) = self.ui.scene.node_by_id_mut(mid) {
                        mnode.name = sub_name;
                        mnode.transform.position = sub_pivot;
                        mnode.transform.rotation_deg = [0.0, 0.0, 0.0];
                        mnode.transform.scale = [1.0, 1.0, 1.0];
                        mnode.mesh.mesh_path = Some(format!("{}#sub={sub_idx}", import.rel_path));
                        if let Some(si) = imp_node.skin_index.or_else(|| {
                            if sub_is_skinned && !spawned_skeleton_ids.is_empty() {
                                Some(0)
                            } else {
                                None
                            }
                        }) {
                            mnode.mesh.skin_index = Some(si);
                            mnode.mesh.skeleton_id = spawned_skeleton_ids.get(si).copied();
                        }
                        mnode.collider.shape = ColliderShapeKind::Model;
                        mnode.collider.enabled = false;
                    }
                    if let Some(sub) = import.scene.submeshes.get(sub_idx) {
                        if let Some(mi) = sub.material_index {
                            if let Some(mat) = import.scene.materials.get(mi) {
                                self.apply_imported_material_to_node(
                                    mid,
                                    mat,
                                    &import.rel_path,
                                    &import.extracted_tex_rels,
                                    &mut materials_applied,
                                    &mut textures_applied,
                                    &mut custom_props_imported,
                                );
                            }
                        }
                    }
                    nodes_created += 1;
                    meshes_created += 1;
                }

                if let Some(li) = imp_node.light_index {
                    if let Some(light) = import.scene.lights.get(li) {
                        let lkind = match light.kind {
                            ImportedLightKind::Point => NodeKind::PointLight,
                            ImportedLightKind::Spot => NodeKind::SpotLight,
                            ImportedLightKind::Directional => NodeKind::DirectionalLight,
                        };
                        let lid = self.ui.scene.add_node(lkind, Some(group_id));
                        if let Some(lnode) = self.ui.scene.node_by_id_mut(lid) {
                            lnode.name = if light.name.trim().is_empty() {
                                format!("Light_{li}")
                            } else {
                                light.name.clone()
                            };
                            lnode.transform.position = [0.0, 0.0, 0.0];
                            lnode.transform.rotation_deg = [0.0, 0.0, 0.0];
                            lnode.transform.scale = [1.0, 1.0, 1.0];
                        }
                        self.apply_imported_light_to_node(lid, light);
                        nodes_created += 1;
                        lights_converted += 1;
                    }
                }
            }
        }

        if import.scene.nodes.is_empty() && !import.scene.submeshes.is_empty() {
            for (sub_idx, sub) in import.scene.submeshes.iter().enumerate() {
                let mid = self.ui.scene.add_node(NodeKind::Mesh3D, root_id_opt);
                if let Some(mnode) = self.ui.scene.node_by_id_mut(mid) {
                    mnode.name = if sub.name.trim().is_empty() {
                        import.scene.root_name.clone()
                    } else {
                        sub.name.clone()
                    };
                    if !needs_root {
                        let rs = import.scene.root_scale;
                        mnode.transform.position = [
                            import.scene.root_offset[0] + rs * sub.pivot_offset[0],
                            import.scene.root_offset[1] + rs * sub.pivot_offset[1],
                            import.scene.root_offset[2] + rs * sub.pivot_offset[2],
                        ];
                        mnode.transform.scale = [rs; 3];
                    } else {
                        mnode.transform.position = sub.pivot_offset;
                        mnode.transform.scale = [1.0, 1.0, 1.0];
                    }
                    mnode.transform.rotation_deg = [0.0, 0.0, 0.0];
                    mnode.mesh.mesh_path = Some(format!("{}#sub={sub_idx}", import.rel_path));
                    let has_skin = import
                        .submesh_meshes
                        .get(sub_idx)
                        .map(|m| !m.skin_joints.is_empty() && !m.skin_weights.is_empty())
                        .unwrap_or(false);
                    if has_skin
                        && !spawned_skeleton_ids.is_empty()
                    {
                        mnode.mesh.skin_index = Some(0);
                        mnode.mesh.skeleton_id = spawned_skeleton_ids.first().copied();
                    }
                    mnode.collider.shape = ColliderShapeKind::Model;
                    mnode.collider.enabled = !needs_root;
                }
                if let Some(mi) = sub.material_index {
                    if let Some(mat) = import.scene.materials.get(mi) {
                        self.apply_imported_material_to_node(
                            mid,
                            mat,
                            &import.rel_path,
                            &import.extracted_tex_rels,
                            &mut materials_applied,
                            &mut textures_applied,
                            &mut custom_props_imported,
                        );
                    }
                }
                if first_spawned_id.is_none() {
                    first_spawned_id = Some(mid);
                }
                nodes_created += 1;
                meshes_created += 1;
            }
        }

        let mut skeleton_reparented = vec![false; import.scene.skeletons.len()];
        for (si, skel) in import.scene.skeletons.iter().enumerate() {
            let Some(p_src) = skel.parent_source_node else {
                continue;
            };
            let Some(p_nid) = import
                .scene
                .nodes
                .iter()
                .enumerate()
                .find(|(_, n)| n.source_node_index == Some(p_src))
                .and_then(|(idx, _)| node_id_map.get(idx).copied().flatten())
            else {
                continue;
            };
            let Some(&sid) = spawned_skeleton_ids.get(si) else {
                continue;
            };
            if let Some(snode) = self.ui.scene.node_by_id_mut(sid) {
                snode.parent_id = Some(p_nid);
                skeleton_reparented[si] = true;
            }
            if let Some(bone_ids) = spawned_bone_ids.get(si) {
                for (bi, bone) in skel.bones.iter().enumerate() {
                    if bone.parent_bone.is_some() {
                        continue;
                    }
                    let Some(bid) = bone_ids.get(bi).copied().flatten() else {
                        continue;
                    };
                    let prefix = bbe_core::Mat4::from_cols_array(&bone.parent_prefix_matrix);
                    let raw_rest = prefix.inverse()
                        * bbe_core::Mat4::from_cols_array(&bone.rest_local_matrix);
                    if let Some(bnode) = self.ui.scene.node_by_id_mut(bid) {
                        bnode.transform.position = bone.raw_local_translation;
                        bnode.transform.rotation_deg = bone.raw_local_rotation_deg;
                        bnode.transform.scale = bone.raw_local_scale;
                        bnode.bone.bind_position = bone.raw_local_translation;
                        bnode.bone.bind_rotation_deg = bone.raw_local_rotation_deg;
                        bnode.bone.bind_scale = bone.raw_local_scale;
                        bnode.bone.rest_local_matrix = Some(raw_rest.to_cols_array());
                    }
                }
            }
        }

        let anim_clips_count = import.scene.animations.len();
        if anim_clips_count > 0 {
            let owner_id = root_id_opt.or(first_spawned_id);
            if let Some(oid) = owner_id {
                struct AnimBoneTarget {
                    node_index: usize,
                    scene_node_id: u32,
                    name: String,
                    baked_pos: [f32; 3],
                    baked_rot: [f32; 3],
                    baked_scl: [f32; 3],
                    raw_pos: [f32; 3],
                    raw_rot: [f32; 3],
                    raw_scl: [f32; 3],
                    prefix: bbe_core::Mat4,
                }
                let mut bone_targets: Vec<AnimBoneTarget> = Vec::new();
                for (si, skel) in import.scene.skeletons.iter().enumerate() {
                    let Some(bone_ids) = spawned_bone_ids.get(si) else {
                        continue;
                    };
                    for (bi, bone) in skel.bones.iter().enumerate() {
                        let Some(bid) = bone_ids.get(bi).copied().flatten() else {
                            continue;
                        };
                        let stripped_root =
                            skeleton_reparented.get(si).copied().unwrap_or(false)
                                && bone.parent_bone.is_none();
                        let prefix = if stripped_root {
                            bbe_core::Mat4::IDENTITY
                        } else {
                            bbe_core::Mat4::from_cols_array(&bone.parent_prefix_matrix)
                        };
                        bone_targets.push(AnimBoneTarget {
                            node_index: bone.node_index,
                            scene_node_id: bid,
                            name: bone.name.clone(),
                            baked_pos: if stripped_root {
                                bone.raw_local_translation
                            } else {
                                bone.translation
                            },
                            baked_rot: if stripped_root {
                                bone.raw_local_rotation_deg
                            } else {
                                bone.rotation_deg
                            },
                            baked_scl: if stripped_root {
                                bone.raw_local_scale
                            } else {
                                bone.scale
                            },
                            raw_pos: bone.raw_local_translation,
                            raw_rot: bone.raw_local_rotation_deg,
                            raw_scl: bone.raw_local_scale,
                            prefix,
                        });
                    }
                }

                let sample_channel_vec3 =
                    |ch: &bbe_assets::mesh_import::ImportedAnimChannel, time_secs: f32, fallback: [f32; 3]| -> [f32; 3] {
                        let n = ch.times.len().min(ch.values.len());
                        if n == 0 {
                            return fallback;
                        }
                        if n == 1 || time_secs <= ch.times[0] {
                            return ch.values[0];
                        }
                        if time_secs >= ch.times[n - 1] {
                            return ch.values[n - 1];
                        }
                        for i in 0..(n - 1) {
                            let t0 = ch.times[i];
                            let t1 = ch.times[i + 1];
                            if time_secs >= t0 && time_secs < t1 {
                                let dt = t1 - t0;
                                if ch.interpolation == bbe_assets::mesh_import::ImportedAnimInterpolation::Step
                                    || dt.abs() < 1e-6
                                {
                                    return ch.values[i];
                                }
                                let s = ((time_secs - t0) / dt).clamp(0.0, 1.0);
                                let a = ch.values[i];
                                let b = ch.values[i + 1];
                                if ch.interpolation == bbe_assets::mesh_import::ImportedAnimInterpolation::CubicSpline
                                    && i < ch.out_tangents.len()
                                    && (i + 1) < ch.in_tangents.len()
                                {
                                    let s2 = s * s;
                                    let s3 = s2 * s;
                                    let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
                                    let h10 = (s3 - 2.0 * s2 + s) * dt;
                                    let h01 = -2.0 * s3 + 3.0 * s2;
                                    let h11 = (s3 - s2) * dt;
                                    let ot = ch.out_tangents[i];
                                    let it = ch.in_tangents[i + 1];
                                    return [
                                        h00 * a[0] + h10 * ot[0] + h01 * b[0] + h11 * it[0],
                                        h00 * a[1] + h10 * ot[1] + h01 * b[1] + h11 * it[1],
                                        h00 * a[2] + h10 * ot[2] + h01 * b[2] + h11 * it[2],
                                    ];
                                }
                                return [
                                    a[0] + (b[0] - a[0]) * s,
                                    a[1] + (b[1] - a[1]) * s,
                                    a[2] + (b[2] - a[2]) * s,
                                ];
                            }
                        }
                        ch.values[n - 1]
                    };

                let sample_channel_quat =
                    |ch: &bbe_assets::mesh_import::ImportedAnimChannel, time_secs: f32, fallback: bbe_core::Quat| -> bbe_core::Quat {
                        if !ch.rotations.is_empty() {
                            let n = ch.times.len().min(ch.rotations.len());
                            if n == 0 {
                                return fallback;
                            }
                            let to_q = |arr: [f32; 4]| {
                                bbe_core::Quat::from_xyzw(arr[0], arr[1], arr[2], arr[3]).normalize()
                            };
                            if n == 1 || time_secs <= ch.times[0] {
                                return to_q(ch.rotations[0]);
                            }
                            if time_secs >= ch.times[n - 1] {
                                return to_q(ch.rotations[n - 1]);
                            }
                            for i in 0..(n - 1) {
                                let t0 = ch.times[i];
                                let t1 = ch.times[i + 1];
                                if time_secs >= t0 && time_secs < t1 {
                                    let dt = t1 - t0;
                                    if ch.interpolation == bbe_assets::mesh_import::ImportedAnimInterpolation::Step
                                        || dt.abs() < 1e-6
                                    {
                                        return to_q(ch.rotations[i]);
                                    }
                                    let s = ((time_secs - t0) / dt).clamp(0.0, 1.0);
                                    if ch.interpolation == bbe_assets::mesh_import::ImportedAnimInterpolation::CubicSpline
                                        && i < ch.out_tangents.len()
                                        && (i + 1) < ch.in_tangents.len()
                                    {
                                        let a = ch.rotations[i];
                                        let mut b = ch.rotations[i + 1];
                                        let ot = ch.out_tangents[i];
                                        let mut it = ch.in_tangents[i + 1];
                                        let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
                                        if dot < 0.0 {
                                            b = [-b[0], -b[1], -b[2], -b[3]];
                                            it = [-it[0], -it[1], -it[2], -it[3]];
                                        }
                                        let s2 = s * s;
                                        let s3 = s2 * s;
                                        let h00 = 2.0 * s3 - 3.0 * s2 + 1.0;
                                        let h10 = (s3 - 2.0 * s2 + s) * dt;
                                        let h01 = -2.0 * s3 + 3.0 * s2;
                                        let h11 = (s3 - s2) * dt;
                                        return bbe_core::Quat::from_xyzw(
                                            h00 * a[0] + h10 * ot[0] + h01 * b[0] + h11 * it[0],
                                            h00 * a[1] + h10 * ot[1] + h01 * b[1] + h11 * it[1],
                                            h00 * a[2] + h10 * ot[2] + h01 * b[2] + h11 * it[2],
                                            h00 * a[3] + h10 * ot[3] + h01 * b[3] + h11 * it[3],
                                        )
                                        .normalize();
                                    }
                                    let qa = to_q(ch.rotations[i]);
                                    let qb = to_q(ch.rotations[i + 1]);
                                    return qa.slerp(qb, s);
                                }
                            }
                            return to_q(ch.rotations[n - 1]);
                        }
                        let n = ch.times.len().min(ch.values.len());
                        if n == 0 {
                            return fallback;
                        }
                        if n == 1 || time_secs <= ch.times[0] {
                            return euler_yxz_deg_to_quat(ch.values[0]);
                        }
                        if time_secs >= ch.times[n - 1] {
                            return euler_yxz_deg_to_quat(ch.values[n - 1]);
                        }
                        for i in 0..(n - 1) {
                            let t0 = ch.times[i];
                            let t1 = ch.times[i + 1];
                            if time_secs >= t0 && time_secs < t1 {
                                let dt = t1 - t0;
                                if ch.interpolation == bbe_assets::mesh_import::ImportedAnimInterpolation::Step
                                    || dt.abs() < 1e-6
                                {
                                    return euler_yxz_deg_to_quat(ch.values[i]);
                                }
                                let s = ((time_secs - t0) / dt).clamp(0.0, 1.0);
                                return euler_yxz_deg_to_quat(ch.values[i])
                                    .slerp(euler_yxz_deg_to_quat(ch.values[i + 1]), s);
                            }
                        }
                        euler_yxz_deg_to_quat(ch.values[n - 1])
                    };

                let mut built_clips = Vec::with_capacity(import.scene.animations.len());
                for clip in &import.scene.animations {
                    let clip_id = self.ui.scene.generate_unique_anim_id();
                    let fps = 30u32;
                    let frame_count = ((clip.duration_secs.max(0.2) * fps as f32).round() as u32).max(15);

                    let mut target_order: Vec<(
                        Option<u32>,
                        String,
                        [f32; 3],
                        [f32; 3],
                        [f32; 3],
                        bbe_core::Mat4,
                    )> = Vec::new();
                    let mut target_channels: std::collections::HashMap<
                        (Option<u32>, String),
                        Vec<&bbe_assets::mesh_import::ImportedAnimChannel>,
                    > = std::collections::HashMap::new();

                    for ch in &clip.channels {
                        let Some(resolved) = bone_targets
                            .iter()
                            .find(|bt| bt.node_index == ch.target_node)
                            .or_else(|| {
                                bone_targets.iter().find(|bt| bt.name == ch.target_name)
                            })
                            .map(|bt| {
                                (
                                    Some(bt.scene_node_id),
                                    bt.name.clone(),
                                    bt.raw_pos,
                                    bt.raw_rot,
                                    bt.raw_scl,
                                    bt.prefix,
                                )
                            })
                            .or_else(|| {
                                import
                                    .scene
                                    .nodes
                                    .iter()
                                    .enumerate()
                                    .find(|(_, imp)| imp.source_node_index == Some(ch.target_node))
                                    .and_then(|(idx, _)| node_id_map.get(idx).copied().flatten())
                                    .and_then(|sid| self.ui.scene.node_by_id(sid))
                                    .or_else(|| {
                                        node_id_map
                                            .iter()
                                            .copied()
                                            .flatten()
                                            .filter_map(|sid| self.ui.scene.node_by_id(sid))
                                            .find(|sn| sn.name == ch.target_name)
                                    })
                                    .map(|sn| {
                                        (
                                            Some(sn.id),
                                            sn.name.clone(),
                                            sn.transform.position,
                                            sn.transform.rotation_deg,
                                            sn.transform.scale,
                                            bbe_core::Mat4::IDENTITY,
                                        )
                                    })
                            })
                        else {
                            continue;
                        };
                        let key = (resolved.0, resolved.1.clone());
                        if !target_channels.contains_key(&key) {
                            target_order.push(resolved);
                        }
                        target_channels.entry(key).or_default().push(ch);
                    }

                    let mut tracks: Vec<bbe_editor_ui::model::AnimTrackData> = Vec::new();
                    let mut covered_ids: std::collections::HashSet<u32> =
                        std::collections::HashSet::new();
                    for (tid, tname, rest_pos, rest_rot, rest_scl, prefix) in target_order {
                        if let Some(id) = tid {
                            covered_ids.insert(id);
                        }
                        let chs = target_channels
                            .get(&(tid, tname.clone()))
                            .map(|v| v.as_slice())
                            .unwrap_or(&[]);
                        let mut time_map: std::collections::BTreeMap<i64, f32> =
                            std::collections::BTreeMap::new();
                        for ch in chs {
                            for &t in &ch.times {
                                if t.is_finite() && t >= 0.0 {
                                    let key = (t as f64 * 1_000_000.0).round() as i64;
                                    time_map.entry(key).or_insert(t);
                                }
                            }
                        }
                        if time_map.is_empty() {
                            time_map.insert(0, 0.0);
                        }
                        let has_prefix = prefix != bbe_core::Mat4::IDENTITY;
                        let rest_quat = euler_yxz_deg_to_quat(rest_rot);
                        let keyframes: Vec<bbe_editor_ui::model::AnimKeyframeData> = time_map
                            .into_values()
                            .map(|t_sec| {
                                let frame = (t_sec * fps as f32).round() as u32;
                                let mut pos = rest_pos;
                                let mut rot_q = rest_quat;
                                let mut scl = rest_scl;
                                let mut easing = bbe_editor_ui::model::AnimEasing::Linear;
                                let mut in_tangent_pos = None;
                                let mut out_tangent_pos = None;
                                let mut in_tangent_rot = None;
                                let mut out_tangent_rot = None;
                                let mut in_tangent_scale = None;
                                let mut out_tangent_scale = None;
                                for ch in chs {
                                    match ch.interpolation {
                                        bbe_assets::mesh_import::ImportedAnimInterpolation::Step => {
                                            easing = bbe_editor_ui::model::AnimEasing::Step;
                                        }
                                        bbe_assets::mesh_import::ImportedAnimInterpolation::CubicSpline => {
                                            if easing != bbe_editor_ui::model::AnimEasing::Step {
                                                easing = bbe_editor_ui::model::AnimEasing::CubicSpline;
                                            }
                                        }
                                        bbe_assets::mesh_import::ImportedAnimInterpolation::Linear => {}
                                    }
                                    let exact_idx = if ch.interpolation
                                        == bbe_assets::mesh_import::ImportedAnimInterpolation::CubicSpline
                                        && !has_prefix
                                    {
                                        ch.times.iter().position(|&ct| (ct - t_sec).abs() < 1e-5)
                                    } else {
                                        None
                                    };
                                    match ch.property.as_str() {
                                        "translation" => {
                                            pos = sample_channel_vec3(ch, t_sec, pos);
                                            if let Some(ki) = exact_idx {
                                                if let Some(t) = ch.in_tangents.get(ki) {
                                                    in_tangent_pos = Some([t[0], t[1], t[2]]);
                                                }
                                                if let Some(t) = ch.out_tangents.get(ki) {
                                                    out_tangent_pos = Some([t[0], t[1], t[2]]);
                                                }
                                            }
                                        }
                                        "rotation" => {
                                            rot_q = sample_channel_quat(ch, t_sec, rot_q);
                                            if let Some(ki) = exact_idx {
                                                if let Some(&t) = ch.in_tangents.get(ki) {
                                                    in_tangent_rot = Some(t);
                                                }
                                                if let Some(&t) = ch.out_tangents.get(ki) {
                                                    out_tangent_rot = Some(t);
                                                }
                                            }
                                        }
                                        "scale" => {
                                            scl = sample_channel_vec3(ch, t_sec, scl);
                                            if let Some(ki) = exact_idx {
                                                if let Some(t) = ch.in_tangents.get(ki) {
                                                    in_tangent_scale = Some([t[0], t[1], t[2]]);
                                                }
                                                if let Some(t) = ch.out_tangents.get(ki) {
                                                    out_tangent_scale = Some([t[0], t[1], t[2]]);
                                                }
                                            }
                                        }
                                        _ => {}
                                    }
                                }
                                let (out_pos, out_rot, out_quat, out_scl) = if has_prefix {
                                    let l_mat = bbe_core::Mat4::from_scale_rotation_translation(
                                        bbe_core::Vec3::from_array(scl),
                                        rot_q,
                                        bbe_core::Vec3::from_array(pos),
                                    );
                                    let combined = prefix * l_mat;
                                    let (p, r_deg, s) =
                                        bbe_core::math::decompose_mat4_trs_yxz_deg(combined);
                                    let (_, q, _) = combined.to_scale_rotation_translation();
                                    let q_arr = if q.is_finite() {
                                        let qn = q.normalize();
                                        [qn.x, qn.y, qn.z, qn.w]
                                    } else {
                                        let qn = euler_yxz_deg_to_quat(r_deg);
                                        [qn.x, qn.y, qn.z, qn.w]
                                    };
                                    (p, r_deg, q_arr, s)
                                } else {
                                    let qn = rot_q.normalize();
                                    let r_deg = bbe_assets::mesh_import::quat_to_euler_yxz_deg(qn);
                                    (pos, r_deg, [qn.x, qn.y, qn.z, qn.w], scl)
                                };
                                bbe_editor_ui::model::AnimKeyframeData {
                                    frame,
                                    position: out_pos,
                                    rotation_deg: out_rot,
                                    scale: out_scl,
                                    easing,
                                    time_secs: Some(t_sec),
                                    rotation_quat: Some(out_quat),
                                    in_tangent_pos,
                                    out_tangent_pos,
                                    in_tangent_rot,
                                    out_tangent_rot,
                                    in_tangent_scale,
                                    out_tangent_scale,
                                }
                            })
                            .collect();
                        tracks.push(bbe_editor_ui::model::AnimTrackData {
                            target_node_id: tid,
                            target_name: tname,
                            keyframes,
                            expanded: true,
                        });
                    }

                    for bt in &bone_targets {
                        if !covered_ids.contains(&bt.scene_node_id) {
                            tracks.push(bbe_editor_ui::model::AnimTrackData {
                                target_node_id: Some(bt.scene_node_id),
                                target_name: bt.name.clone(),
                                keyframes: vec![bbe_editor_ui::model::AnimKeyframeData {
                                    frame: 0,
                                    position: bt.baked_pos,
                                    rotation_deg: bt.baked_rot,
                                    scale: bt.baked_scl,
                                    easing: bbe_editor_ui::model::AnimEasing::Linear,
                                    ..Default::default()
                                }],
                                expanded: true,
                            });
                        }
                    }

                    built_clips.push(bbe_editor_ui::model::AnimationClipEntry {
                        id: clip_id,
                        name: clip.name.clone(),
                        duration_secs: clip.duration_secs.max(0.2),
                        fps,
                        frame_count,
                        channel_count: clip.channels.len() as u32,
                        looping: true,
                        file_path: None,
                        is_temp: true,
                        tracks,
                    });
                }
                if let Some(owner) = self.ui.scene.node_by_id_mut(oid) {
                    owner.has_animation_player = true;
                    owner.animation_player.target_skeleton_id = spawned_skeleton_ids.first().copied();
                    owner.animation_player.autoplay = true;
                    owner.animation_player.looping = true;
                    owner.animation_player.clips = built_clips;
                    if let Some(first) = owner.animation_player.clips.first() {
                        owner.animation_player.active_clip = first.name.clone();
                    }
                }
            }
        }

        if let Some(sel_id) = first_spawned_id {
            self.ui.selected_node_id = Some(sel_id);
            self.ui.scene.select_node(Some(sel_id));
        }
        self.ui.dirty = true;
        self.ui.bump_scene_revision();

        let now = self.elapsed_secs();
        let done_state = ImportProgressState {
            active: false,
            filename: import.display_name.clone(),
            stage: "Import complete".to_string(),
            progress: 1.0,
            detail: format!("{nodes_created} nodes, {meshes_created} meshes"),
            completed: true,
            error: None,
            finished_at: Some(now),
            nodes_created,
            meshes_created,
            materials_applied,
            textures_applied,
            textures_total: import.scene.textures.len(),
            lights_converted,
            custom_props_imported,
        };
        super::set_import_progress_bridge(done_state.clone());
        self.last_import_progress_version = super::import_progress_version();
        self.ui.import_progress = Some(done_state);

        let toast_exp = now + 3.5;
        self.ui.file_browser.set_status_toast(
            format!(
                "Imported {} ({nodes_created} nodes, {meshes_created} meshes)",
                import.display_name
            ),
            toast_exp,
        );
        self.ui.log_info(format!(
            "Imported 3D model '{}': {} nodes, {} meshes, {} skeletons ({} bones), {} animations, {} materials, {}/{} textures, {} lights, {} custom props",
            import.rel_path,
            nodes_created,
            meshes_created,
            spawned_skeleton_ids.len(),
            bones_created,
            anim_clips_count,
            materials_applied,
            textures_applied,
            import.scene.textures.len(),
            lights_converted,
            custom_props_imported
        ));
        for warn in &import.scene.warnings {
            self.ui
                .log_warn(format!("Model import warning '{}': {warn}", import.display_name));
        }
    }

    fn poll_pending_model_imports(&mut self) -> bool {
        let mut any = false;
        while let Ok(job_res) = self.model_import_rx.try_recv() {
            any = true;
            match job_res {
                Ok(import) => self.finalize_model_import(import),
                Err((rel_path, display_name, err)) => {
                    self.failed_mesh_paths.insert(rel_path.clone());
                    let now = self.elapsed_secs();
                    let err_state = ImportProgressState {
                        active: false,
                        filename: display_name.clone(),
                        stage: "Import failed".to_string(),
                        progress: 0.0,
                        detail: String::new(),
                        completed: true,
                        error: Some(err.clone()),
                        finished_at: Some(now),
                        ..ImportProgressState::default()
                    };
                    super::set_import_progress_bridge(err_state.clone());
                    self.last_import_progress_version = super::import_progress_version();
                    self.ui.import_progress = Some(err_state);
                    self.ui.file_browser.set_status_toast(
                        format!("Model load failed ({display_name}): {err}"),
                        now + 4.0,
                    );
                    self.ui
                        .log_error(format!("Failed to load model '{rel_path}': {err}"));
                }
            }
        }
        any
    }

    fn extract_and_apply_model_material(
        &mut self,
        dst_rel: &str,
        imported: &ImportedMesh,
        node_id: u32,
    ) {
        let mut extracted_paths: Vec<String> = Vec::with_capacity(imported.embedded_textures.len());
        if !imported.embedded_textures.is_empty() {
            if let Some(fm) = self.file_manager.as_ref() {
                let tex_dir = fm.root().join("textures");
                let _ = std::fs::create_dir_all(&tex_dir);
                let model_stem = Path::new(dst_rel)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .map(sanitize_filename_token)
                    .unwrap_or_else(|| "model".to_string());
                for (idx, tex) in imported.embedded_textures.iter().enumerate() {
                    let raw_name = if tex.name.trim().is_empty() {
                        format!("tex{idx}")
                    } else {
                        sanitize_filename_token(&tex.name)
                    };
                    let ext = tex.extension.trim().trim_start_matches('.');
                    let ext = if ext.is_empty() { "png" } else { ext };
                    let rel = format!("textures/{model_stem}_{raw_name}_{idx}.{ext}");
                    let abs = fm.root().join(&rel);
                    if let Err(err) = bbe_engine::write_atomic_bytes(&abs, &tex.bytes) {
                        self.ui
                            .log_error(format!("Failed to extract texture '{rel}': {err}"));
                        extracted_paths.push(String::new());
                    } else {
                        extracted_paths.push(rel);
                    }
                }
            }
        }
        if !extracted_paths.is_empty() {
            self.sync_file_browser();
        }
        if let Some(mat) = imported.material.as_ref() {
            if let Some(node) = self.ui.scene.node_by_id_mut(node_id) {
                let _ = apply_imported_material_fields(node, mat, dst_rel, &extracted_paths);
            }
        }
    }

    fn unpack_archive_bytes(&mut self, rel_or_name: &str, data: &[u8], toast_exp: f64) -> bool {
        let ext = Path::new(rel_or_name)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let res = self
            .file_manager
            .as_ref()
            .ok_or_else(|| "No active project".to_string())
            .and_then(|fm| {
                let target_dir = fm.current_rel().to_string();
                if ext == "bbpak" {
                    fm.unpack_bbpak(data, &target_dir)
                } else {
                    fm.unpack_zip(data, &target_dir)
                }
            });
        match res {
            Ok(extracted) => {
                for path in &extracted {
                    self.invalidate_mesh_cache(path);
                }
                self.ui.bump_scene_revision();
                let count = extracted.len();
                self.sync_file_browser();
                self.ui.file_browser.set_status_toast(
                    format!("Unpacked {count} files from {rel_or_name}"),
                    toast_exp,
                );
                self.ui
                    .log_info(format!("Unpacked {count} files from '{rel_or_name}'"));
                true
            }
            Err(err) => {
                self.ui
                    .file_browser
                    .set_status_toast(format!("Unpack failed: {err}"), toast_exp);
                self.ui
                    .log_error(format!("Unpack failed for '{rel_or_name}': {err}"));
                false
            }
        }
    }

    fn sync_file_browser(&mut self) {
        let Some(fm) = self.file_manager.as_ref() else {
            self.ui.file_browser.current_rel.clear();
            self.ui.file_browser.breadcrumbs.clear();
            self.ui.file_browser.entries.clear();
            self.ui.file_browser.clear_clipboard();
            self.ui.available_textures.clear();
            self.ui.available_meshes.clear();
            self.ui.available_audio.clear();
            return;
        };
        self.ui.file_browser.current_rel = fm.current_rel().to_string();
        self.ui.file_browser.breadcrumbs = fm.breadcrumbs();
        if let Ok(entries) = fm.list_current() {
            self.ui.file_browser.entries =
                entries.into_iter().map(entry_to_browser_entry).collect();
        }
        if let Some(clip) = fm.clipboard() {
            self.ui.file_browser.clipboard_label = Some(clip.display_name.clone());
            self.ui.file_browser.clipboard_is_cut = clip.mode == ClipboardMode::Cut;
        } else {
            self.ui.file_browser.clear_clipboard();
        }
        self.ui.project_root_dir = Some(fm.root().to_path_buf());
        self.ui.available_textures = fm.list_all_textures();
        self.ui.available_meshes = fm.list_all_meshes();
        self.ui.available_audio = fm.list_all_audio();
    }

    fn process_file_browser_actions(&mut self) {
        if self.ui.take_project_import_request() {
            PROJECT_IMPORT_REQUESTED.store(true, Ordering::Release);
        }
        if let Some(kind) = self.ui.take_import_request_kind() {
            self.pending_import_kind_host = Some(kind);
            IMPORT_REQUESTED.store(true, Ordering::Release);
        }
        let actions = self.ui.drain_file_actions();
        if actions.is_empty() {
            return;
        }
        self.ensure_file_manager();
        let toast_exp = self.elapsed_secs() + 3.0;
        for action in actions {
            match action {
                FileBrowserAction::RequestImport => {
                    IMPORT_REQUESTED.store(true, Ordering::Release);
                }
                FileBrowserAction::Navigate(rel) => {
                    let res = self
                        .file_manager
                        .as_mut()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.navigate_into(&rel));
                    match res {
                        Ok(()) => self.sync_file_browser(),
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::NavigateUp => {
                    if let Some(fm) = self.file_manager.as_mut() {
                        if fm.navigate_up() {
                            self.sync_file_browser();
                        }
                    }
                }
                FileBrowserAction::Refresh => {
                    self.sync_file_browser();
                    self.ui.file_browser.set_status_toast("Refreshed", toast_exp);
                }
                FileBrowserAction::CreateFolder(name) => {
                    let res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.create_folder(&name));
                    match res {
                        Ok(_) => {
                            self.sync_file_browser();
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Created '{name}'"), toast_exp);
                        }
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::RenameEntry { rel_path, new_name } => {
                    let res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.rename_entry(&rel_path, &new_name));
                    match res {
                        Ok(dst_rel) => {
                            self.invalidate_mesh_cache(&rel_path);
                            self.invalidate_mesh_cache(&dst_rel);
                            self.ui.bump_scene_revision();
                            if self.ui.file_browser.selected_rel.as_deref()
                                == Some(rel_path.as_str())
                            {
                                self.ui.file_browser.selected_rel = Some(dst_rel);
                            }
                            self.sync_file_browser();
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Renamed to '{new_name}'"), toast_exp);
                        }
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::DuplicateEntry(rel_path) => {
                    let res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.duplicate_entry(&rel_path));
                    match res {
                        Ok(dst_rel) => {
                            let label = dst_rel.rsplit('/').next().unwrap_or(&dst_rel);
                            self.sync_file_browser();
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Duplicated '{label}'"), toast_exp);
                        }
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::CopyEntry {
                    rel_path,
                    display_name,
                    ..
                } => {
                    let res = self
                        .file_manager
                        .as_mut()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.set_clipboard(ClipboardMode::Copy, &rel_path));
                    match res {
                        Ok(()) => {
                            self.ui.file_browser.clipboard_label = Some(display_name.clone());
                            self.ui.file_browser.clipboard_is_cut = false;
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Copied '{display_name}'"), toast_exp);
                        }
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::CutEntry {
                    rel_path,
                    display_name,
                    ..
                } => {
                    let res = self
                        .file_manager
                        .as_mut()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.set_clipboard(ClipboardMode::Cut, &rel_path));
                    match res {
                        Ok(()) => {
                            self.ui.file_browser.clipboard_label = Some(display_name.clone());
                            self.ui.file_browser.clipboard_is_cut = true;
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Cut '{display_name}'"), toast_exp);
                        }
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::PasteIntoCurrent => {
                    let src_rel = self
                        .file_manager
                        .as_ref()
                        .and_then(|fm| fm.clipboard())
                        .map(|c| c.source_rel_path.clone());
                    let res = self
                        .file_manager
                        .as_mut()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.paste_into_current());
                    match res {
                        Ok(dst_rel) => {
                            if let Some(src) = src_rel.as_deref() {
                                self.invalidate_mesh_cache(src);
                            }
                            self.invalidate_mesh_cache(&dst_rel);
                            self.ui.bump_scene_revision();
                            let label = dst_rel.rsplit('/').next().unwrap_or(&dst_rel);
                            self.sync_file_browser();
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Pasted '{label}'"), toast_exp);
                        }
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::DeleteEntry(rel_path) => {
                    let res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.delete_entry(&rel_path));
                    match res {
                        Ok(()) => {
                            self.invalidate_mesh_cache(&rel_path);
                            self.ui.bump_scene_revision();
                            if self.ui.file_browser.selected_rel.as_deref()
                                == Some(rel_path.as_str())
                            {
                                self.ui.file_browser.selected_rel = None;
                            }
                            let label = rel_path.rsplit('/').next().unwrap_or(&rel_path);
                            self.sync_file_browser();
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Deleted '{label}'"), toast_exp);
                        }
                        Err(err) => self.ui.file_browser.set_status_toast(err, toast_exp),
                    }
                }
                FileBrowserAction::OpenFile(rel_path) => {
                    let label = rel_path.rsplit('/').next().unwrap_or(&rel_path);
                    if let Some(scene_file) = rel_path.strip_prefix("scenes/") {
                        if let Some(stem) = scene_file.strip_suffix(".json") {
                            if !stem.contains('/') {
                                self.ui.switch_scene(stem);
                                self.ui
                                    .file_browser
                                    .set_status_toast(format!("Opened scene '{stem}'"), toast_exp);
                                continue;
                            }
                        }
                    }
                    if rel_path.to_ascii_lowercase().ends_with(".bb") {
                        let abs_res = self
                            .file_manager
                            .as_ref()
                            .ok_or_else(|| "No active project".to_string())
                            .and_then(|fm| fm.resolve_safe(&rel_path));
                        match abs_res.and_then(|p| {
                            std::fs::read_to_string(&p).map_err(|e| e.to_string())
                        }) {
                            Ok(_contents) => {
                                self.ui.open_script_file(&rel_path);
                                self.ui.script_mode_active = true;
                                self.ui.top_ribbon_tab = 3;
                                self.ui
                                    .file_browser
                                    .set_status_toast(format!("Opened script '{label}'"), toast_exp);
                                self.ui.log_info(format!("Opened script '{rel_path}'"));
                            }
                            Err(err) => {
                                self.ui
                                    .file_browser
                                    .set_status_toast(format!("Script open failed: {err}"), toast_exp);
                                self.ui
                                    .log_error(format!("Failed to open script '{rel_path}': {err}"));
                            }
                        }
                        continue;
                    }
                    self.ui
                        .file_browser
                        .set_status_toast(format!("Opened '{label}'"), toast_exp);
                    self.ui.log_info(format!("Opened file '{rel_path}'"));
                }
                FileBrowserAction::SpawnModelInScene(rel_path) => {
                    let abs_res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.resolve_safe(&rel_path));
                    let abs_path = match abs_res {
                        Ok(p) => p,
                        Err(err) => {
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Invalid model path: {err}"), toast_exp);
                            self.ui
                                .log_error(format!("Rejected model path '{rel_path}': {err}"));
                            continue;
                        }
                    };
                    self.spawn_background_model_import(rel_path, abs_path);
                }
                FileBrowserAction::AssignMeshToSelected(rel_path) => {
                    let mesh_selected: Vec<u32> = self
                        .ui
                        .scene
                        .effective_selected_ids()
                        .into_iter()
                        .filter(|&id| {
                            self.ui
                                .scene
                                .node_by_id(id)
                                .is_some_and(|n| n.kind.is_3d_mesh())
                        })
                        .collect();
                    if mesh_selected.is_empty() {
                        self.ui
                            .file_browser
                            .set_status_toast("Select a 3D node first", toast_exp);
                        continue;
                    }
                    let target_ids: Vec<u32> = mesh_selected
                        .into_iter()
                        .filter(|&id| !self.ui.scene.is_effectively_locked(id))
                        .collect();
                    if target_ids.is_empty() {
                        self.ui
                            .file_browser
                            .set_status_toast("Selected node is locked", toast_exp);
                        self.ui
                            .log_warn("Cannot assign mesh: selected node is locked");
                        continue;
                    }
                    let abs_res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.resolve_safe(&rel_path));
                    let abs_path = match abs_res {
                        Ok(p) => p,
                        Err(err) => {
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Invalid mesh path: {err}"), toast_exp);
                            self.ui
                                .log_error(format!("Rejected mesh path '{rel_path}': {err}"));
                            continue;
                        }
                    };
                    match load_model_file(&abs_path) {
                        Ok(imported) => {
                            let collider = Arc::new(build_cached_model_collider(
                                &imported.positions,
                                &imported.indices,
                            ));
                            self.insert_cached_mesh(
                                rel_path.clone(),
                                Arc::new(CpuMesh {
                                    positions: imported.positions.clone(),
                                    normals: imported.normals.clone(),
                                    uvs: imported.uvs.clone(),
                                    colors: imported.colors.clone(),
                                    indices: imported.indices.clone(),
                                    skin_joints: imported.skin_joints.clone(),
                                    skin_weights: imported.skin_weights.clone(),
                                    bind_positions: imported.bind_positions.clone(),
                                    bind_normals: imported.bind_normals.clone(),
                                    ..CpuMesh::default()
                                }),
                                imported.bounds_min,
                                imported.bounds_max,
                                Some(collider),
                            );
                            self.ui.push_undo();
                            for sel_id in target_ids {
                                if let Some(node) = self.ui.scene.node_by_id_mut(sel_id) {
                                    node.mesh.mesh_path = Some(rel_path.clone());
                                }
                                self.extract_and_apply_model_material(&rel_path, &imported, sel_id);
                            }
                            self.ui.dirty = true;
                            self.ui.bump_scene_revision();
                            let label = rel_path.rsplit('/').next().unwrap_or(&rel_path);
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Assigned mesh '{label}'"), toast_exp);
                        }
                        Err(err) => {
                            self.failed_mesh_paths.insert(rel_path.clone());
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Mesh load failed: {err}"), toast_exp);
                            self.ui
                                .log_error(format!("Failed to load mesh '{rel_path}': {err}"));
                        }
                    }
                }
                FileBrowserAction::UnpackArchive(rel_path) => {
                    let abs_res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.resolve_safe(&rel_path));
                    let abs_path = match abs_res {
                        Ok(p) => p,
                        Err(err) => {
                            self.ui
                                .file_browser
                                .set_status_toast(format!("Invalid archive path: {err}"), toast_exp);
                            self.ui
                                .log_error(format!("Rejected archive path '{rel_path}': {err}"));
                            continue;
                        }
                    };
                    {
                        match std::fs::read(&abs_path) {
                            Ok(bytes) => {
                                self.unpack_archive_bytes(&rel_path, &bytes, toast_exp);
                            }
                            Err(err) => {
                                self.ui
                                    .file_browser
                                    .set_status_toast(format!("Read failed: {err}"), toast_exp);
                                self.ui
                                    .log_error(format!("Failed to read archive '{rel_path}': {err}"));
                            }
                        }
                    }
                }
                FileBrowserAction::InspectMetadata(rel_path) => {
                    let res = self
                        .file_manager
                        .as_ref()
                        .ok_or_else(|| "No active project".to_string())
                        .and_then(|fm| fm.inspect_metadata(&rel_path));
                    match res {
                        Ok(meta) => {
                            self.ui.file_browser.set_status_toast(meta.clone(), toast_exp);
                            self.ui.log_info(meta);
                        }
                        Err(err) => {
                            self.ui.file_browser.set_status_toast(err.clone(), toast_exp);
                            self.ui.log_error(err);
                        }
                    }
                }
                FileBrowserAction::AssignAsAlbedo(_) | FileBrowserAction::AssignAsEmission(_) => {}
            }
        }
    }

    fn deliver_imported_file(&mut self, filename: &str, data: &[u8]) -> bool {
        self.ensure_file_manager();
        let toast_exp = self.elapsed_secs() + 3.0;
        let requested_kind = self.pending_import_kind_host.take();
        let ext_lower = Path::new(filename)
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if requested_kind == Some(ImportRequestKind::AssetPack)
            || ext_lower == "bbpak"
            || ext_lower == "zip"
        {
            return self.unpack_archive_bytes(filename, data, toast_exp);
        }
        let res = self
            .file_manager
            .as_ref()
            .ok_or_else(|| "No active project".to_string())
            .and_then(|fm| fm.import_bytes_into_current(filename, data));
        match res {
            Ok(dst_rel) => {
                let display = dst_rel.rsplit('/').next().unwrap_or(filename);
                self.sync_file_browser();
                let ext = Path::new(display)
                    .extension()
                    .and_then(|e| e.to_str())
                    .unwrap_or("");
                if is_supported_model_extension(ext) {
                    let abs_opt = self
                        .file_manager
                        .as_ref()
                        .map(|fm| fm.root().join(&dst_rel));
                    if let Some(abs_path) = abs_opt {
                        self.spawn_background_model_import(dst_rel, abs_path);
                        return true;
                    }
                }
                self.ui
                    .file_browser
                    .set_status_toast(format!("Imported {display}"), toast_exp);
                self.ui.log_info(format!("Imported '{dst_rel}'"));
                true
            }
            Err(err) => {
                self.ui
                    .file_browser
                    .set_status_toast(format!("Import failed: {err}"), toast_exp);
                self.ui.log_error(format!("Import failed: {err}"));
                false
            }
        }
    }

    fn sync_object_materials(&self, params: &mut LiveSceneParams) {
        params.object_materials.clear();
        params.object_overlay_materials.clear();
        let project_root = self
            .file_manager
            .as_ref()
            .map(|fm| fm.root().to_path_buf())
            .or_else(|| {
                self.ui
                    .active_project
                    .as_deref()
                    .map(|p| self.ui.storage.project_dir(p))
            });
        let resolve_tex = |raw: &str| -> Option<String> {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return None;
            }
            let p = Path::new(trimmed);
            if p.is_absolute() {
                return Some(trimmed.to_string());
            }
            if let Some(root) = project_root.as_ref() {
                Some(root.join(trimmed).to_string_lossy().into_owned())
            } else {
                Some(trimmed.to_string())
            }
        };
        let build_mat = |mat: &bbe_editor_ui::MaterialProps,
                         mesh: &bbe_editor_ui::MeshProps,
                         transparency: f32,
                         lod_bias: f32,
                         is_overlay: bool|
         -> (SceneObjectMaterial, bool) {
            let albedo_tex_path = mat.albedo_texture.as_deref().and_then(resolve_tex);
            let emission_tex_path = mat.emission_texture.as_deref().and_then(resolve_tex);
            let normal_path = mat.normal_texture.as_deref().and_then(resolve_tex);
            let orm_path = mat.orm_texture.as_deref().and_then(resolve_tex);
            let ao_path = mat.ao_map.as_deref().and_then(resolve_tex);
            let metallic_path = mat.metallic_map.as_deref().and_then(resolve_tex);
            let roughness_path = mat.roughness_map.as_deref().and_then(resolve_tex);
            let ao_strength = mat.ao_strength.clamp(0.0, 1.0);
            let emission_strength = mat.emission_strength.max(0.0);
            let cull_mode = editor_cull_to_renderer(mat.cull_mode, !is_overlay && mesh.double_sided);
            let normal_scale = mat.normal_scale.clamp(0.0, 4.0);
            let specular = mat.specular.clamp(0.0, 1.0);
            let unshaded = mat.shading_mode == ShadingMode::Unshaded;
            let metallic_channel = mat.metallic_channel.index();
            let roughness_channel = mat.roughness_channel.index();
            let base_alpha_mode = if is_overlay && mat.alpha_mode == 0 {
                2
            } else {
                mat.alpha_mode.min(2) as u32
            };
            let (eff_opacity, eff_alpha_mode) =
                bbe_renderer::vulkan_live::effective_alpha_and_opacity(
                    mat.opacity,
                    base_alpha_mode,
                    transparency,
                );
            let clamped_lod_bias = lod_bias.clamp(0.001, 128.0);
            let needs_insert = is_overlay
                || albedo_tex_path.is_some()
                || emission_tex_path.is_some()
                || normal_path.is_some()
                || orm_path.is_some()
                || ao_path.is_some()
                || metallic_path.is_some()
                || roughness_path.is_some()
                || metallic_channel != 2
                || roughness_channel != 1
                || (ao_strength - 1.0).abs() > 1e-4
                || emission_strength > 0.0
                || cull_mode != MaterialCullMode::Back
                || !mesh.cast_shadow
                || !mesh.receive_shadows
                || mat.has_packed_ao
                || eff_alpha_mode != 0
                || eff_opacity < 0.999
                || mat.texture_wrap_u != TextureWrapMode::Repeat
                || mat.texture_wrap_v != TextureWrapMode::Repeat
                || mat.texture_filter != TextureFilterMode::Linear
                || (mat.uv_scale[0] - 1.0).abs() > 1e-4
                || (mat.uv_scale[1] - 1.0).abs() > 1e-4
                || mat.uv_offset[0].abs() > 1e-4
                || mat.uv_offset[1].abs() > 1e-4
                || (normal_scale - 1.0).abs() > 1e-4
                || (specular - 0.5).abs() > 1e-4
                || unshaded
                || mat.vertex_color_use_as_albedo
                || (clamped_lod_bias - 1.0).abs() > 1e-4
                || mat.clearcoat > 1e-4
                || mat.subsurface > 1e-4
                || mat.transmission > 1e-4
                || mat.anisotropy.abs() > 1e-4
                || mat.foliage_wind_sway > 1e-4
                || mat.detail_strength > 1e-4;
            let built = SceneObjectMaterial {
                emission_color: mat.emission_color,
                emission_strength,
                albedo_tex_path,
                emission_tex_path,
                normal_path,
                orm_path,
                ao_path,
                ao_strength,
                metallic_path,
                metallic_channel,
                roughness_path,
                roughness_channel,
                opacity: eff_opacity,
                alpha_mode: eff_alpha_mode,
                alpha_cutoff: mat.alpha_cutoff.clamp(0.0, 1.0),
                cull_mode,
                double_sided: cull_mode == MaterialCullMode::Disabled,
                cast_shadows: mesh.cast_shadow,
                receive_shadows: mesh.receive_shadows,
                has_packed_ao: mat.has_packed_ao,
                texture_wrap_u: editor_wrap_to_sampler(mat.texture_wrap_u),
                texture_wrap_v: editor_wrap_to_sampler(mat.texture_wrap_v),
                texture_filter: editor_filter_to_sampler(mat.texture_filter),
                uv_scale: mat.uv_scale,
                uv_offset: mat.uv_offset,
                normal_scale,
                specular,
                unshaded,
                vertex_color_use_as_albedo: mat.vertex_color_use_as_albedo,
                base_color: mat.base_color,
                metallic: mat.metallic,
                roughness: mat.roughness,
                lod_bias: clamped_lod_bias,
                clearcoat: mat.clearcoat.clamp(0.0, 1.0),
                clearcoat_roughness: mat.clearcoat_roughness.clamp(0.04, 1.0),
                subsurface: mat.subsurface.clamp(0.0, 1.0),
                transmission: mat.transmission.clamp(0.0, 1.0),
                anisotropy: mat.anisotropy.clamp(-1.0, 1.0),
                foliage_wind_sway: bbe_editor_ui::foliage::effective_scene_wind_sway(
                    &self.ui.scene,
                    mat.foliage_wind_sway,
                ),
                detail_scale: mat.detail_scale.clamp(1.0, 64.0),
                detail_strength: mat.detail_strength.clamp(0.0, 1.0),
            };
            (built, needs_insert)
        };
        for node in &self.ui.scene.nodes {
            if !self.ui.scene.is_effectively_visible(node.id) {
                continue;
            }
            if node.kind.primitive_shape().is_none() {
                continue;
            }
            let eff_mat = node
                .geometry
                .material_override
                .as_ref()
                .unwrap_or(&node.material);
            let (base_som, needs_base) = build_mat(
                eff_mat,
                &node.mesh,
                node.geometry.transparency,
                node.geometry.lod_bias,
                false,
            );
            if needs_base {
                params.object_materials.insert(node.id as u64, base_som);
            }
            if let Some(ref ov_mat) = node.geometry.material_overlay {
                let (ov_som, _) = build_mat(
                    ov_mat,
                    &node.mesh,
                    node.geometry.transparency,
                    node.geometry.lod_bias,
                    true,
                );
                params.object_overlay_materials.insert(node.id as u64, ov_som);
            }
        }
        params.particle_flipbook_texture = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| {
                n.kind == NodeKind::ParticleEmitter && self.ui.scene.is_effectively_visible(n.id)
            })
            .find_map(|n| {
                n.particles
                    .flipbook_texture
                    .as_deref()
                    .and_then(&resolve_tex)
            });
    }

    fn sync_custom_meshes(&mut self, params: &mut LiveSceneParams) {
        let project_root = self
            .file_manager
            .as_ref()
            .map(|fm| fm.root().to_path_buf())
            .or_else(|| {
                self.ui
                    .active_project
                    .as_deref()
                    .map(|p| self.ui.storage.project_dir(p))
            });
        let mut needed: Vec<String> = Vec::new();
        let mut seen_needed: HashSet<String> = HashSet::new();
        for n in &self.ui.scene.nodes {
            if !self.ui.scene.is_effectively_visible(n.id) {
                continue;
            }
            if n.kind == NodeKind::WaterVolume3D {
                let key = bbe_editor_ui::water::water_mesh_key(n.id, &n.water_volume);
                if seen_needed.insert(key.clone()) {
                    needed.push(key);
                }
            } else if n.kind == NodeKind::Spline3D {
                let key = bbe_editor_ui::spline::spline_mesh_key(n.id, &n.spline);
                if seen_needed.insert(key.clone()) {
                    needed.push(key);
                }
            }
            if let Some(mp) = n.mesh.mesh_path.as_ref() {
                if seen_needed.insert(mp.clone()) {
                    needed.push(mp.clone());
                }
            }
        }

        let mut missing_by_base: HashMap<String, Vec<String>> = HashMap::new();
        for key in &needed {
            if !self.loaded_custom_meshes.contains_key(key) && !self.failed_mesh_paths.contains(key)
            {
                if let Some(rest) = key.strip_prefix("procedural://water/") {
                    if let Some(id_str) = rest.split('#').next() {
                        if let Ok(nid) = id_str.parse::<u32>() {
                            let prefix = format!("procedural://water/{nid}#");
                            self.loaded_custom_meshes
                                .retain(|k, _| !k.starts_with(&prefix) || k == key);
                            if let Some(node) = self.ui.scene.node_by_id(nid) {
                                let (mesh, bmin, bmax) =
                                    bbe_editor_ui::water::build_water_cpu_mesh(&node.water_volume);
                                self.insert_cached_mesh(
                                    key.clone(),
                                    Arc::new(mesh),
                                    bmin,
                                    bmax,
                                    None,
                                );
                            }
                        }
                    }
                    continue;
                }
                if let Some(rest) = key.strip_prefix("procedural://spline/") {
                    if let Some(id_str) = rest.split('#').next() {
                        if let Ok(nid) = id_str.parse::<u32>() {
                            let prefix = format!("procedural://spline/{nid}#");
                            self.loaded_custom_meshes
                                .retain(|k, _| !k.starts_with(&prefix) || k == key);
                            if let Some(node) = self.ui.scene.node_by_id(nid) {
                                let (mesh, bmin, bmax) =
                                    bbe_editor_ui::spline::build_spline_cpu_mesh(&node.spline);
                                self.insert_cached_mesh(
                                    key.clone(),
                                    Arc::new(mesh),
                                    bmin,
                                    bmax,
                                    None,
                                );
                            }
                        }
                    }
                    continue;
                }
                if let Some(rest) = key.strip_prefix("procedural://navmesh/") {
                    if let Some(id_str) = rest.split('#').next() {
                        if let Ok(nid) = id_str.parse::<u32>() {
                            let prefix = format!("procedural://navmesh/{nid}#");
                            self.loaded_custom_meshes
                                .retain(|k, _| !k.starts_with(&prefix) || k == key);
                            if self.ui.scene.node_by_id(nid).is_some() {
                                let (mesh, bmin, bmax) =
                                    bbe_editor_ui::navmesh_ui::build_navmesh_overlay_mesh(
                                        &self.ui.scene,
                                        nid,
                                    );
                                self.insert_cached_mesh(
                                    key.clone(),
                                    Arc::new(mesh),
                                    bmin,
                                    bmax,
                                    None,
                                );
                            }
                        }
                    }
                    continue;
                }
                let (base, _) = split_mesh_subkey(key);
                missing_by_base
                    .entry(base.to_string())
                    .or_default()
                    .push(key.clone());
            }
        }

        for (base_path, req_keys) in missing_by_base {
            let p = Path::new(&base_path);
            let abs = if p.is_absolute() {
                p.to_path_buf()
            } else if let Some(root) = project_root.as_ref() {
                root.join(p)
            } else {
                p.to_path_buf()
            };
            match load_model_scene(&abs) {
                Ok(scene) => {
                    let sub_count = scene.submeshes.len();
                    let mut single_arc: Option<(Arc<CpuMesh>, [f32; 3], [f32; 3])> = None;
                    for (sub_idx, sub) in scene.submeshes.into_iter().enumerate() {
                        let mesh_arc = Arc::new(CpuMesh {
                            positions: sub.mesh.positions,
                            normals: sub.mesh.normals,
                            uvs: sub.mesh.uvs,
                            colors: sub.mesh.colors,
                            indices: sub.mesh.indices,
                            skin_joints: sub.mesh.skin_joints,
                            skin_weights: sub.mesh.skin_weights,
                            bind_positions: sub.mesh.bind_positions,
                            bind_normals: sub.mesh.bind_normals,
                            ..CpuMesh::default()
                        });
                        let bmin = sub.mesh.bounds_min;
                        let bmax = sub.mesh.bounds_max;
                        if sub_count == 1 && sub_idx == 0 {
                            single_arc = Some((Arc::clone(&mesh_arc), bmin, bmax));
                        }
                        self.insert_cached_mesh(
                            format!("{base_path}#sub={sub_idx}"),
                            mesh_arc,
                            bmin,
                            bmax,
                            None,
                        );
                    }
                    if req_keys.iter().any(|k| k == &base_path) {
                        if let Some((mesh_arc, bmin, bmax)) = single_arc {
                            self.insert_cached_mesh(base_path.clone(), mesh_arc, bmin, bmax, None);
                        } else if let Ok(merged) = load_model_file(&abs) {
                            self.insert_cached_mesh(
                                base_path.clone(),
                                Arc::new(CpuMesh {
                                    positions: merged.positions,
                                    normals: merged.normals,
                                    uvs: merged.uvs,
                                    colors: merged.colors,
                                    indices: merged.indices,
                                    skin_joints: merged.skin_joints,
                                    skin_weights: merged.skin_weights,
                                    bind_positions: merged.bind_positions,
                                    bind_normals: merged.bind_normals,
                                    ..CpuMesh::default()
                                }),
                                merged.bounds_min,
                                merged.bounds_max,
                                None,
                            );
                        }
                    }
                    for rk in &req_keys {
                        if !self.loaded_custom_meshes.contains_key(rk) {
                            self.failed_mesh_paths.insert(rk.clone());
                        }
                    }
                }
                Err(err) => {
                    for rk in req_keys {
                        self.failed_mesh_paths.insert(rk);
                    }
                    let toast_exp = self.elapsed_secs() + 3.0;
                    self.ui
                        .file_browser
                        .set_status_toast(format!("Mesh load failed: {base_path}"), toast_exp);
                    self.ui
                        .log_error(format!("Failed to load custom mesh '{base_path}': {err}"));
                }
            }
        }

        let mut next_meshes: HashMap<String, Arc<CpuMesh>> = HashMap::with_capacity(needed.len());
        for key in needed {
            if let Some(entry) = self.loaded_custom_meshes.get_mut(&key) {
                self.mesh_cache_tick = self.mesh_cache_tick.wrapping_add(1);
                entry.last_used = self.mesh_cache_tick;
                next_meshes.insert(key, Arc::clone(&entry.mesh));
            }
        }
        let changed = next_meshes.len() != params.custom_meshes.len()
            || next_meshes.iter().any(|(k, v)| {
                params
                    .custom_meshes
                    .get(k)
                    .map_or(true, |old| !Arc::ptr_eq(old, v))
            });
        if changed {
            params.custom_meshes = next_meshes;
            params.custom_meshes_version = params.custom_meshes_version.wrapping_add(1);
        }
    }

    fn sync_custom_mesh_bounds(&self, bounds_out: &mut HashMap<String, ([f32; 3], [f32; 3])>) {
        bounds_out.clear();
        for (k, entry) in &self.loaded_custom_meshes {
            bounds_out.insert(k.clone(), (entry.bounds_min, entry.bounds_max));
        }
    }

    fn has_ancestor_with_enabled_model_collider(&self, node_id: u32) -> bool {
        let mut cur = self.ui.scene.node_by_id(node_id).and_then(|n| n.parent_id);
        let mut depth = 0usize;
        while let Some(pid) = cur {
            if depth >= 32 {
                break;
            }
            if let Some(pnode) = self.ui.scene.node_by_id(pid) {
                if pnode.collider.enabled && pnode.collider.shape == ColliderShapeKind::Model {
                    return true;
                }
                cur = pnode.parent_id;
            } else {
                break;
            }
            depth += 1;
        }
        false
    }

    fn has_character_body_ancestor(&self, node_id: u32) -> bool {
        let mut cur = self.ui.scene.node_by_id(node_id).and_then(|n| n.parent_id);
        let mut depth = 0usize;
        while let Some(pid) = cur {
            if depth >= 32 {
                break;
            }
            if let Some(pnode) = self.ui.scene.node_by_id(pid) {
                if pnode.is_character_body() {
                    return true;
                }
                cur = pnode.parent_id;
            } else {
                break;
            }
            depth += 1;
        }
        false
    }

    fn update_volumetric_wind_and_phases(&mut self, params: &mut LiveSceneParams) {
        let now_vol = Instant::now();
        let dt_vol = now_vol
            .saturating_duration_since(self.last_vol_phase_time)
            .as_secs_f32()
            .clamp(0.0, 0.1);
        self.last_vol_phase_time = now_vol;

        if let Some(replay_id) = self.ui.smoke_replay_form_id.take() {
            self.smoke_form_age.insert(replay_id, 0.0);
        }

        let cloud_wind_dir = [0.96_f32, 0.28_f32];
        let mut wind_jet_pos_force = [0.0_f32; 4];
        let mut wind_jet_dir_carve = [1.0_f32, 0.0, 0.0, 1.0];
        let mut wind_jet_box_extents = [4.0_f32, 4.0, 4.0, 1.0];
        let mut wind_jet_inv_rot = [0.0_f32, 0.0, 0.0, 1.0];
        let mut wind_jet_gust_mod = 1.0_f32;

        let ref_pos = params
            .volumetric_cloud_volumes
            .first()
            .map(|v| v.position)
            .unwrap_or(params.camera_target);
        if let Some(wz) = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| {
                n.kind == NodeKind::WindZone3D
                    && n.wind_zone.affects_smoke
                    && self.ui.scene.is_effectively_visible(n.id)
                    && n.wind_zone.strength.abs() > 1e-4
            })
            .min_by(|a, b| {
                let pa = self.ui.scene.world_transform(a.id).position;
                let pb = self.ui.scene.world_transform(b.id).position;
                let da = (pa[0] - ref_pos[0]).powi(2) + (pa[1] - ref_pos[1]).powi(2) + (pa[2] - ref_pos[2]).powi(2);
                let db = (pb[0] - ref_pos[0]).powi(2) + (pb[1] - ref_pos[1]).powi(2) + (pb[2] - ref_pos[2]).powi(2);
                da.total_cmp(&db)
            })
        {
            let wt = self.ui.scene.world_transform(wz.id);
            let rot = euler_yxz_deg_to_quat(wt.rotation_deg);
            let inv_rot = rot.inverse();
            let wd = bbe_editor_ui::model::rotate_vec_by_euler_deg(wt.rotation_deg, wz.wind_zone.direction);
            let len3 = (wd[0] * wd[0] + wd[1] * wd[1] + wd[2] * wd[2]).sqrt();
            let sign = if wz.wind_zone.strength < 0.0 { -1.0 } else { 1.0 };
            let force = wz.wind_zone.strength.abs().clamp(0.0, 80.0);
            if len3 > 1e-4 {
                let nx = wd[0] / len3 * sign;
                let ny = wd[1] / len3 * sign;
                let nz = wd[2] / len3 * sign;
                wind_jet_pos_force = [wt.position[0], wt.position[1], wt.position[2], force];
                wind_jet_dir_carve = [nx, ny, nz, wz.wind_zone.carve_strength.clamp(0.0, 2.5)];
                if wz.wind_zone.box_range {
                    wind_jet_box_extents = [
                        (wt.scale[0].abs() * 3.0).max(0.25),
                        (wt.scale[1].abs() * 3.0).max(0.25),
                        (wt.scale[2].abs() * 3.0).max(0.25),
                        1.0,
                    ];
                } else {
                    let r = wz.wind_zone.radius.max(0.5);
                    wind_jet_box_extents = [r, r, r, 0.0];
                }
                wind_jet_inv_rot = [inv_rot.x, inv_rot.y, inv_rot.z, inv_rot.w];
                self.wind_gust_phase = (self.wind_gust_phase
                    + dt_vol * wz.wind_zone.gust_frequency.clamp(0.0, 10.0) * std::f32::consts::TAU)
                    .rem_euclid(std::f32::consts::TAU * 64.0);
                wind_jet_gust_mod = 1.0 + 0.25 * self.wind_gust_phase.sin();
                self.wind_zone_flow_phase =
                    (self.wind_zone_flow_phase + force * dt_vol).rem_euclid(4096.0);
            }
        }

        if wind_jet_pos_force[3] > 0.01 {
            self.wind_carve_envelope = (self.wind_carve_envelope + dt_vol * 4.5).min(1.0);
            self.last_wind_jet_pos_force = wind_jet_pos_force;
            self.last_wind_jet_dir_carve = wind_jet_dir_carve;
            self.last_wind_jet_box_extents = wind_jet_box_extents;
            self.last_wind_jet_inv_rot = wind_jet_inv_rot;
            wind_jet_pos_force[3] *= self.wind_carve_envelope;
            wind_jet_dir_carve[3] *= self.wind_carve_envelope;
        } else if self.wind_carve_envelope > 0.002 {
            self.wind_carve_envelope = (self.wind_carve_envelope - dt_vol * 0.36).max(0.0);
            let env_w = self.wind_carve_envelope;
            wind_jet_pos_force = [
                self.last_wind_jet_pos_force[0],
                self.last_wind_jet_pos_force[1],
                self.last_wind_jet_pos_force[2],
                self.last_wind_jet_pos_force[3] * env_w,
            ];
            wind_jet_dir_carve = [
                self.last_wind_jet_dir_carve[0],
                self.last_wind_jet_dir_carve[1],
                self.last_wind_jet_dir_carve[2],
                self.last_wind_jet_dir_carve[3] * env_w,
            ];
            wind_jet_box_extents = self.last_wind_jet_box_extents;
            wind_jet_inv_rot = self.last_wind_jet_inv_rot;
            self.wind_zone_flow_phase = (self.wind_zone_flow_phase
                + self.last_wind_jet_pos_force[3] * env_w * 0.45 * dt_vol)
                .rem_euclid(4096.0);
        }

        let base_cloud_spd = self.ui.scene.environment.volumetric_clouds.wind_speed.clamp(0.0, 20.0);
        self.cloud_drift_phase[0] =
            (self.cloud_drift_phase[0] + cloud_wind_dir[0] * base_cloud_spd * dt_vol)
                .rem_euclid(65536.0);
        self.cloud_drift_phase[1] =
            (self.cloud_drift_phase[1] + base_cloud_spd * 0.03 * dt_vol).rem_euclid(4096.0);
        self.cloud_drift_phase[2] =
            (self.cloud_drift_phase[2] + cloud_wind_dir[1] * base_cloud_spd * dt_vol)
                .rem_euclid(65536.0);

        params.cloud_wind_dir = cloud_wind_dir;
        params.cloud_wind_vertical_speed = [0.0, self.wind_zone_flow_phase];
        params.cloud_drift_phase = [
            self.cloud_drift_phase[0],
            self.cloud_drift_phase[1],
            self.cloud_drift_phase[2],
            self.wind_gust_phase,
        ];
        params.wind_jet_pos_force = wind_jet_pos_force;
        params.wind_jet_dir_carve = wind_jet_dir_carve;
        params.wind_jet_box_extents = wind_jet_box_extents;
        params.wind_jet_inv_rot = wind_jet_inv_rot;
        params.wind_jet_gust_mod = wind_jet_gust_mod;

        let active_wind_zones: Vec<([f32; 3], bbe_core::Quat, [f32; 3], f32, bool, [f32; 3], f32)> = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| {
                n.kind == NodeKind::WindZone3D
                    && n.wind_zone.affects_smoke
                    && self.ui.scene.is_effectively_visible(n.id)
                    && n.wind_zone.strength.abs() > 1e-4
            })
            .filter_map(|wz| {
                let wt = self.ui.scene.world_transform(wz.id);
                let rot = euler_yxz_deg_to_quat(wt.rotation_deg);
                let inv_rot = rot.inverse();
                let wd = bbe_editor_ui::model::rotate_vec_by_euler_deg(wt.rotation_deg, wz.wind_zone.direction);
                let len3 = (wd[0] * wd[0] + wd[1] * wd[1] + wd[2] * wd[2]).sqrt();
                if len3 <= 1e-4 {
                    return None;
                }
                let sign = if wz.wind_zone.strength < 0.0 { -1.0 } else { 1.0 };
                let dir = [wd[0] / len3 * sign, wd[1] / len3 * sign, wd[2] / len3 * sign];
                let force = wz.wind_zone.strength.abs().clamp(0.0, 80.0);
                let extents = if wz.wind_zone.box_range {
                    [
                        (wt.scale[0].abs() * 3.0).max(0.25),
                        (wt.scale[1].abs() * 3.0).max(0.25),
                        (wt.scale[2].abs() * 3.0).max(0.25),
                    ]
                } else {
                    let r = wz.wind_zone.radius.max(0.5);
                    [r, r, r]
                };
                Some((wt.position, inv_rot, dir, force, wz.wind_zone.box_range, extents, wind_jet_gust_mod))
            })
            .collect();

        let mut active_smoke_ids: HashSet<u32> = HashSet::new();
        for vol in &mut params.volumetric_cloud_volumes {
            let nid = vol.id as u32;
            active_smoke_ids.insert(nid);
            let sw_spd = vol.swirl_speed.clamp(0.0, 10.0);
            let sp = self.smoke_swirl_phase.entry(nid).or_insert(0.0);
            *sp = (*sp + sw_spd * dt_vol).rem_euclid(1024.0);
            let age = self.smoke_form_age.entry(nid).or_insert(0.0);
            *age = (*age + dt_vol).min(120.0);
            let form_dur = self
                .ui
                .scene
                .node_by_id(nid)
                .map(|n| n.volumetric_cloud.form_duration.clamp(0.0, 6.0))
                .unwrap_or(1.6);
            vol.swirl_phase = *sp;
            vol.form_progress = if form_dur <= 0.01 {
                1.0
            } else {
                (*age / form_dur).clamp(0.0, 1.0)
            };

            let rest_pos = self
                .ui
                .scene
                .node_by_id(nid)
                .map(|n| self.ui.scene.world_transform(n.id).position)
                .unwrap_or(vol.position);
            let rest_ext = self
                .ui
                .scene
                .node_by_id(nid)
                .map(|n| {
                    let wt = self.ui.scene.world_transform(n.id);
                    [
                        (wt.scale[0].abs() * 3.6).clamp(0.25, 100.0),
                        (wt.scale[1].abs() * 2.6).clamp(0.25, 100.0),
                        (wt.scale[2].abs() * 3.6).clamp(0.25, 100.0),
                    ]
                })
                .unwrap_or(vol.extents);
            let rest_dens = self
                .ui
                .scene
                .node_by_id(nid)
                .map(|n| n.volumetric_cloud.density.clamp(0.0, 6.0))
                .unwrap_or(vol.density);

            let mut net_wind = [0.0f32; 3];
            let mut max_force = 0.0f32;
            let vol_rad = (rest_ext[0] * rest_ext[0] + rest_ext[1] * rest_ext[1] + rest_ext[2] * rest_ext[2]).sqrt();
            for (wpos, inv_rot, wdir, wforce, is_box, wext, gust) in &active_wind_zones {
                let rel = bbe_core::Vec3::new(
                    rest_pos[0] - wpos[0],
                    rest_pos[1] - wpos[1],
                    rest_pos[2] - wpos[2],
                );
                let infl = if *is_box {
                    let loc = *inv_rot * rel;
                    let pad = vol_rad * 0.5;
                    let bx = (loc.x.abs() / (wext[0] + pad)).min(2.0);
                    let by = (loc.y.abs() / (wext[1] + pad)).min(2.0);
                    let bz = (loc.z.abs() / (wext[2] + pad)).min(2.0);
                    let bm = bx.max(by).max(bz);
                    if bm < 1.0 { (1.0 - bm * bm).clamp(0.0, 1.0) } else { 0.0 }
                } else {
                    let reach = wext[0] + vol_rad * 0.5;
                    let dist = rel.length();
                    if dist < reach { (1.0 - (dist / reach).powi(2)).clamp(0.0, 1.0) } else { 0.0 }
                };
                if infl > 0.005 {
                    let eff = (*wforce) * infl * (*gust);
                    net_wind[0] += wdir[0] * eff;
                    net_wind[1] += wdir[1] * eff;
                    net_wind[2] += wdir[2] * eff;
                    max_force = max_force.max(eff);
                }
            }

            let state = self
                .smoke_advect_state
                .entry(nid)
                .or_insert(([0.0; 3], [0.0; 3], 0.0));
            let max_drift = (vol_rad * 1.15).clamp(1.2, 7.5);
            let net_mag = (net_wind[0] * net_wind[0] + net_wind[1] * net_wind[1] + net_wind[2] * net_wind[2]).sqrt();
            if net_mag > 0.05 {
                let target_off = [
                    (net_wind[0] / net_mag) * (net_mag * 0.24).min(max_drift),
                    (net_wind[1] / net_mag) * (net_mag * 0.24).min(max_drift),
                    (net_wind[2] / net_mag) * (net_mag * 0.24).min(max_drift),
                ];
                let stiffness = 2.4;
                let damping = 2.8;
                for k in 0..3 {
                    let acc = (target_off[k] - state.0[k]) * stiffness - state.1[k] * damping;
                    state.1[k] += acc * dt_vol;
                    state.0[k] += state.1[k] * dt_vol;
                }
                let target_disp = (max_force / 20.0).clamp(0.0, 0.85);
                state.2 += (target_disp - state.2) * (dt_vol * 2.2).min(1.0);
            } else {
                let restore_k = 0.75;
                let restore_d = 1.65;
                for k in 0..3 {
                    let acc = -state.0[k] * restore_k - state.1[k] * restore_d;
                    state.1[k] += acc * dt_vol;
                    state.0[k] += state.1[k] * dt_vol;
                    if state.0[k].abs() < 1e-4 && state.1[k].abs() < 1e-4 {
                        state.0[k] = 0.0;
                        state.1[k] = 0.0;
                    }
                }
                state.2 = (state.2 - dt_vol * 0.35).max(0.0);
            }

            let off_mag = (state.0[0] * state.0[0] + state.0[1] * state.0[1] + state.0[2] * state.0[2]).sqrt();
            vol.position = [
                rest_pos[0] + state.0[0],
                rest_pos[1] + state.0[1],
                rest_pos[2] + state.0[2],
            ];
            if off_mag > 1e-3 || state.2 > 1e-3 {
                let dir_abs = if off_mag > 1e-3 {
                    [
                        (state.0[0] / off_mag).abs(),
                        (state.0[1] / off_mag).abs(),
                        (state.0[2] / off_mag).abs(),
                    ]
                } else {
                    [0.577, 0.577, 0.577]
                };
                let stretch = state.2 * 0.68;
                vol.extents = [
                    (rest_ext[0] * (1.0 + dir_abs[0] * stretch)).clamp(0.25, 100.0),
                    (rest_ext[1] * (1.0 + dir_abs[1] * stretch)).clamp(0.25, 100.0),
                    (rest_ext[2] * (1.0 + dir_abs[2] * stretch)).clamp(0.25, 100.0),
                ];
                vol.density = (rest_dens / (1.0 + state.2 * 0.55)).clamp(0.0, 6.0);
            } else {
                vol.extents = rest_ext;
                vol.density = rest_dens;
            }
        }
        self.smoke_swirl_phase.retain(|id, _| active_smoke_ids.contains(id));
        self.smoke_form_age.retain(|id, _| active_smoke_ids.contains(id));
        self.smoke_advect_state.retain(|id, _| active_smoke_ids.contains(id));
    }

    fn append_wind_scale_box_wireframe(&self, params: &mut LiveSceneParams) {
        const WIND_BOX_COL: [f32; 4] = [0.30, 0.88, 0.96, 0.95];
        const WIND_ARROW_COL: [f32; 4] = [0.98, 0.85, 0.25, 0.98];
        params
            .collider_wireframes
            .retain(|w| w.color != WIND_BOX_COL && w.color != WIND_ARROW_COL);
        if self.ui.playtest_running || self.ui.game_mode_active {
            return;
        }
        let Some(sel_id) = self.ui.selected_node_id else {
            return;
        };
        let Some(node) = self.ui.scene.node_by_id(sel_id) else {
            return;
        };
        if node.kind != NodeKind::WindZone3D {
            return;
        }
        let wt = self.ui.scene.world_transform(sel_id);
        if node.wind_zone.box_range {
            params.collider_wireframes.push(DebugWireframeCollider {
                position: wt.position,
                rotation_deg: wt.rotation_deg,
                scale: [
                    (wt.scale[0].abs() * 6.0).max(0.5),
                    (wt.scale[1].abs() * 6.0).max(0.5),
                    (wt.scale[2].abs() * 6.0).max(0.5),
                ],
                shape: 0,
                color: WIND_BOX_COL,
                custom_edges: None,
            });
        } else {
            let diam = (node.wind_zone.radius.max(0.25) * 2.0).max(0.5);
            params.collider_wireframes.push(DebugWireframeCollider {
                position: wt.position,
                rotation_deg: [0.0, 0.0, 0.0],
                scale: [diam, diam, diam],
                shape: 1,
                color: WIND_BOX_COL,
                custom_edges: None,
            });
        }
        let local_dir = Vec3::from_array(node.wind_zone.direction)
            .try_normalize()
            .unwrap_or(Vec3::X);
        let arrow_len = 2.4_f32;
        let tip = local_dir * arrow_len;
        let up_ref = if local_dir.y.abs() < 0.9 { Vec3::Y } else { Vec3::Z };
        let side_a = local_dir.cross(up_ref).normalize_or_zero() * 0.35;
        let side_b = local_dir.cross(side_a).normalize_or_zero() * 0.35;
        let head_base = local_dir * (arrow_len - 0.55);
        let arrow_edges = std::sync::Arc::new(vec![
            ([0.0, 0.0, 0.0], tip.to_array()),
            (tip.to_array(), (head_base + side_a).to_array()),
            (tip.to_array(), (head_base - side_a).to_array()),
            (tip.to_array(), (head_base + side_b).to_array()),
            (tip.to_array(), (head_base - side_b).to_array()),
        ]);
        params.collider_wireframes.push(DebugWireframeCollider {
            position: wt.position,
            rotation_deg: wt.rotation_deg,
            scale: [1.0, 1.0, 1.0],
            shape: 5,
            color: WIND_ARROW_COL,
            custom_edges: Some(arrow_edges),
        });
    }

    fn sync_collider_wireframes(&mut self, params: &mut LiveSceneParams) {
        if !params.show_collider_wireframes {
            self.append_wind_scale_box_wireframe(params);
            return;
        }
        params.collider_wireframes.retain(|w| w.shape != 4);
        let model_nodes: Vec<(
            u32,
            NodeKind,
            Option<String>,
            [f32; 3],
            bool,
            bool,
        )> = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| {
                self.ui.scene.is_effectively_visible(n.id)
                    && n.collider.enabled
                    && n.collider.shape == ColliderShapeKind::Model
            })
            .map(|n| {
                let is_static = !n.physics.enabled
                    || matches!(n.physics.body_type, BodyType3D::Static)
                    || (matches!(n.physics.body_type, BodyType3D::Dynamic) && n.physics.is_static);
                (
                    n.id,
                    n.kind,
                    n.mesh.mesh_path.clone(),
                    n.collider.offset,
                    is_static,
                    n.collider.is_trigger,
                )
            })
            .collect();

        for (nid, kind, mesh_path, offset, is_static, is_trigger) in model_nodes {
            let color = if is_trigger {
                [0.96, 0.72, 0.18, 0.9]
            } else {
                [0.20, 0.95, 0.45, 0.9]
            };
            if kind == NodeKind::Node3D {
                let desc_meshes: Vec<(u32, String)> = self
                    .ui
                    .scene
                    .descendant_mesh_ids(nid)
                    .into_iter()
                    .filter(|&mid| self.ui.scene.is_effectively_visible(mid))
                    .filter_map(|mid| {
                        self.ui
                            .scene
                            .node_by_id(mid)
                            .and_then(|m| m.mesh.mesh_path.clone())
                            .map(|mp| (mid, mp))
                    })
                    .collect();
                for (mid, mp) in desc_meshes {
                    if let Some(cc) = self.ensure_collider_cache(&mp) {
                        let edges = if is_static {
                            Arc::clone(&cc.static_wireframe_edges)
                        } else {
                            Arc::clone(&cc.dynamic_wireframe_edges)
                        };
                        let cwt = self.ui.scene.world_transform(mid);
                        params.collider_wireframes.push(DebugWireframeCollider {
                            position: cwt.position,
                            rotation_deg: cwt.rotation_deg,
                            scale: cwt.scale,
                            shape: 4,
                            color,
                            custom_edges: Some(edges),
                        });
                    }
                }
            } else if kind.is_3d_mesh() {
                if let Some(mp) = mesh_path.as_deref() {
                    if let Some(cc) = self.ensure_collider_cache(mp) {
                        let edges = if is_static {
                            Arc::clone(&cc.static_wireframe_edges)
                        } else {
                            Arc::clone(&cc.dynamic_wireframe_edges)
                        };
                        let wt = self.ui.scene.world_transform(nid);
                        let rot_off = euler_yxz_deg_to_quat(wt.rotation_deg)
                            * Vec3::from_array(offset);
                        params.collider_wireframes.push(DebugWireframeCollider {
                            position: [
                                wt.position[0] + rot_off.x,
                                wt.position[1] + rot_off.y,
                                wt.position[2] + rot_off.z,
                            ],
                            rotation_deg: wt.rotation_deg,
                            scale: wt.scale,
                            shape: 4,
                            color,
                            custom_edges: Some(edges),
                        });
                    }
                }
            }
        }
        self.append_wind_scale_box_wireframe(params);
    }

    fn top_level_selected_movable_ids(&self) -> Vec<u32> {
        let selected: HashSet<u32> = self.ui.scene.effective_selected_ids().into_iter().collect();
        let mut out = Vec::new();
        for &id in &selected {
            let Some(node) = self.ui.scene.node_by_id(id) else {
                continue;
            };
            if node.locked
                || matches!(
                    node.kind,
                    NodeKind::Environment | NodeKind::Script
                )
                || node.kind.is_2d()
            {
                continue;
            }
            let mut ancestor_selected = false;
            let mut cur = node.parent_id;
            let mut depth = 0usize;
            while let Some(pid) = cur {
                if depth >= 32 {
                    break;
                }
                if selected.contains(&pid) {
                    if let Some(pnode) = self.ui.scene.node_by_id(pid) {
                        if !pnode.locked
                            && !matches!(
                                pnode.kind,
                                NodeKind::Environment | NodeKind::Script
                            )
                        {
                            ancestor_selected = true;
                            break;
                        }
                    }
                }
                cur = self.ui.scene.node_by_id(pid).and_then(|n| n.parent_id);
                depth += 1;
            }
            if !ancestor_selected {
                out.push(id);
            }
        }
        out.sort_unstable();
        out
    }

    fn selection_fingerprint(&self) -> (Option<u32>, Option<u32>, bool, u64) {
        let mut h: u64 = 0xcbf29ce484222325;
        let mix = |h: &mut u64, v: u64| {
            *h ^= v;
            *h = h.wrapping_mul(0x100000001b3);
        };
        mix(&mut h, self.ui.scene.selected_ids.len() as u64);
        for &id in &self.ui.scene.selected_ids {
            mix(&mut h, id as u64);
        }
        let mut xor_multi = 0u64;
        let mut sum_multi = 0u64;
        for &id in &self.ui.explorer_state.multi_selected_ids {
            let v = (id as u64).wrapping_mul(0x9e3779b97f4a7c15);
            xor_multi ^= v;
            sum_multi = sum_multi.wrapping_add(v);
        }
        mix(&mut h, self.ui.explorer_state.multi_selected_ids.len() as u64);
        mix(&mut h, xor_multi);
        mix(&mut h, sum_multi);
        mix(&mut h, self.ui.is_animator_active() as u64);
        (
            self.ui.selected_node_id,
            self.ui.scene.selected_id,
            self.ui.explorer_state.multi_select_mode,
            h,
        )
    }

    fn sync_selection_highlight(&mut self, params: &mut LiveSceneParams) {
        self.ui.sync_selection_with_explorer();
        params.selected_ids.clear();
        if !self.ui.playtest_running {
            for id in self.ui.scene.effective_selected_ids() {
                if self
                    .ui
                    .scene
                    .node_by_id(id)
                    .is_some_and(|n| n.kind == NodeKind::Environment)
                {
                    continue;
                }
                let uid = id as u64;
                if !params.selected_ids.contains(&uid) {
                    params.selected_ids.push(uid);
                }
                for mid in self.ui.scene.descendant_mesh_ids(id) {
                    let umid = mid as u64;
                    if !params.selected_ids.contains(&umid) {
                        params.selected_ids.push(umid);
                    }
                }
            }
        }
        params.highlight_selected = !self.ui.playtest_running
            && !self.ui.game_mode_active
            && !self.ui.is_animator_active()
            && self.ui.settings.highlight_selected_outline;
        params.selected_has_collider = self
            .ui
            .selected_node_id
            .and_then(|id| self.ui.scene.node_by_id(id))
            .is_some_and(|n| n.collider.enabled || n.is_character_body());
        self.last_selection_fingerprint = self.selection_fingerprint();
    }

    fn is_descendant_of(&self, node_id: u32, ancestor_id: u32) -> bool {
        let mut cur = self.ui.scene.node_by_id(node_id).and_then(|n| n.parent_id);
        let mut guard = 0usize;
        while let Some(pid) = cur {
            if pid == ancestor_id {
                return true;
            }
            guard += 1;
            if guard >= 128 {
                break;
            }
            cur = self.ui.scene.node_by_id(pid).and_then(|n| n.parent_id);
        }
        false
    }

    fn sync_skin_palettes(&mut self, params: &mut LiveSceneParams) {
        if !self
            .ui
            .scene
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Skeleton3D)
        {
            if self.rig_cache.retain_skeletons(&[]) {
                let ver = self.rig_cache.version();
                if ver != params.skin_palettes_version {
                    params.skin_palettes = self.rig_cache.clone_palettes();
                    params.skin_palettes_version = ver;
                }
            }
            return;
        }
        let active_sids: Vec<u32> = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Skeleton3D)
            .map(|n| n.id)
            .collect();
        for &sid in &active_sids {
            let skel_inv_raw = self.ui.scene.world_matrix(sid).inverse();
            let skel_inv = if skel_inv_raw.is_finite() {
                skel_inv_raw
            } else {
                Mat4::IDENTITY
            };
            let mut bones: Vec<RigBoneInput> = Vec::new();
            for n in &self.ui.scene.nodes {
                if n.kind == NodeKind::Bone3D && self.is_descendant_of(n.id, sid) {
                    bones.push(RigBoneInput {
                        bone_index: n.bone.bone_index,
                        world_matrix: self.ui.scene.world_matrix(n.id),
                        inverse_bind_matrix: n.bone.inverse_bind_matrix,
                    });
                }
            }
            let _ = self.rig_cache.update_skeleton(sid, skel_inv, &bones);
        }
        let _ = self.rig_cache.retain_skeletons(&active_sids);
        let ver = self.rig_cache.version();
        if ver != params.skin_palettes_version {
            params.skin_palettes = self.rig_cache.clone_palettes();
            params.skin_palettes_version = ver;
        }
    }

    fn has_bone_ancestor(&self, node_id: u32) -> bool {
        let mut cursor = self.ui.scene.node_by_id(node_id).and_then(|n| n.parent_id);
        let mut guard = 0usize;
        while let Some(pid) = cursor {
            guard += 1;
            if guard > 128 {
                break;
            }
            let Some(pnode) = self.ui.scene.node_by_id(pid) else {
                break;
            };
            if pnode.kind == NodeKind::Bone3D {
                return true;
            }
            cursor = pnode.parent_id;
        }
        false
    }

    fn sync_bone_attached_mesh_transforms(&self, params: &mut LiveSceneParams) -> bool {
        if !self
            .ui
            .scene
            .nodes
            .iter()
            .any(|n| n.kind == NodeKind::Bone3D)
        {
            return false;
        }
        let mut any_changed = false;
        for obj in params.objects.iter_mut() {
            if obj.skeleton_id.is_some() {
                continue;
            }
            let nid = obj.id as u32;
            if !self.has_bone_ancestor(nid) {
                continue;
            }
            let wm = Some(self.ui.scene.world_matrix(nid).to_cols_array_2d());
            if obj.world_matrix != wm {
                let wt = self.ui.scene.world_transform(nid);
                obj.world_matrix = wm;
                obj.position = wt.position;
                obj.rotation_deg = wt.rotation_deg;
                obj.scale = wt.scale;
                any_changed = true;
            }
        }
        any_changed
    }

    fn include_aabb_point(bounds: &mut Option<(Vec3, Vec3)>, p: Vec3) {
        match bounds {
            Some((bmin, bmax)) => {
                *bmin = bmin.min(p);
                *bmax = bmax.max(p);
            }
            None => {
                *bounds = Some((p, p));
            }
        }
    }

    fn include_local_aabb(
        bounds: &mut Option<(Vec3, Vec3)>,
        mat: Mat4,
        local_min: Vec3,
        local_max: Vec3,
    ) {
        for mask in 0u8..8u8 {
            let corner = Vec3::new(
                if mask & 1 == 0 { local_min.x } else { local_max.x },
                if mask & 2 == 0 { local_min.y } else { local_max.y },
                if mask & 4 == 0 { local_min.z } else { local_max.z },
            );
            Self::include_aabb_point(bounds, mat.transform_point3(corner));
        }
    }

    fn accumulate_leaf_node_bounds(
        &self,
        node_id: u32,
        custom_mesh_bounds: &HashMap<String, ([f32; 3], [f32; 3])>,
        bounds: &mut Option<(Vec3, Vec3)>,
    ) -> bool {
        let Some(node) = self.ui.scene.node_by_id(node_id) else {
            return false;
        };
        if node.kind == NodeKind::Environment {
            return false;
        }
        if let Some(mesh_path) = node.mesh.mesh_path.as_deref() {
            let mesh_bounds = custom_mesh_bounds.get(mesh_path).copied().or_else(|| {
                self.loaded_custom_meshes
                    .get(mesh_path)
                    .map(|c| (c.bounds_min, c.bounds_max))
            });
            if let Some((bmin, bmax)) = mesh_bounds {
                let mat = self.ui.scene.world_matrix(node.id);
                Self::include_local_aabb(
                    bounds,
                    mat,
                    Vec3::from_array(bmin),
                    Vec3::from_array(bmax),
                );
                return true;
            }
        }
        if node.kind == NodeKind::Bone3D {
            let mat = self.ui.scene.world_matrix(node.id);
            let origin = mat.transform_point3(Vec3::ZERO);
            let tip = mat.transform_point3(Vec3::new(0.0, node.bone.length.max(0.1), 0.0));
            Self::include_aabb_point(bounds, origin);
            Self::include_aabb_point(bounds, tip);
            return true;
        }
        if node.kind.is_light() || node.kind == NodeKind::Camera {
            let mat = self.ui.scene.world_matrix(node.id);
            let origin = mat.transform_point3(Vec3::ZERO);
            let ext = Vec3::splat(0.5 / 3.0_f32.sqrt());
            Self::include_aabb_point(bounds, origin - ext);
            Self::include_aabb_point(bounds, origin + ext);
            return true;
        }
        let mat = self.ui.scene.world_matrix(node.id);
        Self::include_local_aabb(bounds, mat, Vec3::splat(-0.5), Vec3::splat(0.5));
        true
    }

    fn accumulate_2d_node_bounds(node: &SceneNode, bounds: &mut Option<([f32; 2], [f32; 2])>) {
        if !node.kind.is_2d() {
            return;
        }
        let mut include = |x: f32, y: f32| match bounds {
            Some((bmin, bmax)) => {
                bmin[0] = bmin[0].min(x);
                bmin[1] = bmin[1].min(y);
                bmax[0] = bmax[0].max(x);
                bmax[1] = bmax[1].max(y);
            }
            None => {
                *bounds = Some(([x, y], [x, y]));
            }
        };
        if node.kind == NodeKind::Tilemap2D {
            let ts = node.tilemap_2d.tile_size.abs().max(0.5);
            let ox = node.tilemap_2d.origin[0];
            let oy = node.tilemap_2d.origin[1];
            if node.tilemap_2d.cells.is_empty() {
                let half = ts * 0.5;
                include(ox - half, oy - half);
                include(ox + half, oy + half);
            } else {
                for &(cx, cy) in &node.tilemap_2d.cells {
                    let x0 = ox + (cx as f32) * ts;
                    let y0 = oy + (cy as f32) * ts;
                    include(x0, y0);
                    include(x0 + ts, y0 + ts);
                }
            }
        } else {
            let px = node.node_2d.position[0];
            let py = node.node_2d.position[1];
            let hx = (node.node_2d.size[0].abs() * 0.5).max(0.25);
            let hy = (node.node_2d.size[1].abs() * 0.5).max(0.25);
            include(px - hx, py - hy);
            include(px + hx, py + hy);
        }
    }

    fn apply_2d_focus_bounds(&mut self, bounds: Option<([f32; 2], [f32; 2])>) {
        let Some((bmin, bmax)) = bounds else {
            self.ui.canvas_2d_zoom = 1.0;
            self.ui.canvas_2d_pan = egui::Vec2::ZERO;
            return;
        };
        if !bmin[0].is_finite()
            || !bmin[1].is_finite()
            || !bmax[0].is_finite()
            || !bmax[1].is_finite()
        {
            return;
        }
        let bw = (bmax[0] - bmin[0]).max(1.0);
        let bh = (bmax[1] - bmin[1]).max(1.0);
        let zoom = if self.last_viewport_rect_logical.is_finite()
            && self.last_viewport_rect_logical.width() > 1.0
            && self.last_viewport_rect_logical.height() > 1.0
        {
            let vp_w = self.last_viewport_rect_logical.width() * 0.8;
            let vp_h = self.last_viewport_rect_logical.height() * 0.8;
            (vp_w / bw).min(vp_h / bh).clamp(0.25, 4.0)
        } else {
            self.ui.canvas_2d_zoom.clamp(0.25, 4.0)
        };
        let cx = (bmin[0] + bmax[0]) * 0.5;
        let cy = (bmin[1] + bmax[1]) * 0.5;
        if cx.is_finite() && cy.is_finite() && zoom.is_finite() {
            self.ui.canvas_2d_zoom = zoom;
            self.ui.canvas_2d_pan = egui::vec2(-cx * zoom, -cy * zoom);
        }
    }

    /// Frame the editor camera on the opened scene so elevated template meshes
    /// (the 3D physics crate and sphere) are inside the view, not only their shadows.
    fn maybe_frame_opened_scene(&mut self, scene: &mut super::SharedEditorScene) {
        if self.ui.playtest_running
            || self.ui.standalone_game_mode
            || self.ui.is_project_loading()
            || self.ui.workspace_mode == WorkspaceMode::Mode2D
        {
            return;
        }
        let Some(project) = self.ui.active_project.clone() else {
            return;
        };
        let key = (project, self.ui.active_scene_name.clone());
        if self.framed_scene_key.as_ref() == Some(&key) {
            return;
        }
        self.framed_scene_key = Some(key);

        let has_subject = self.ui.scene.nodes.iter().any(|node| {
            node.kind.is_3d_mesh()
                && node.kind != NodeKind::Plane
                && self.ui.scene.is_effectively_visible(node.id)
        });
        let mut bounds: Option<(Vec3, Vec3)> = None;
        for node in &self.ui.scene.nodes {
            if !self.ui.scene.is_effectively_visible(node.id) || !node.kind.is_3d_mesh() {
                continue;
            }
            if has_subject && node.kind == NodeKind::Plane {
                continue;
            }
            self.accumulate_leaf_node_bounds(node.id, &scene.custom_mesh_bounds, &mut bounds);
        }
        let Some((bmin, bmax)) = bounds else {
            return;
        };
        if !bmin.is_finite() || !bmax.is_finite() {
            return;
        }
        let center = (bmin + bmax) * 0.5;
        let radius = ((bmax - bmin).length() * 0.5).max(0.25);
        if !center.is_finite() || !radius.is_finite() {
            return;
        }
        let dist = scene
            .params
            .framing_distance_for_radius(radius, self.viewport_aspect());
        scene.params.camera_target = center.to_array();
        scene.params.camera_dist = dist;
        scene.params.focus_target_goal = None;
        scene.params.focus_distance_goal = None;
        self.ui.camera_dist = dist;
        self.ui.viewport_camera_target = scene.params.camera_target;
    }

    fn viewport_aspect(&self) -> f32 {
        if self.last_viewport_rect_logical.is_finite()
            && self.last_viewport_rect_logical.width() > 1.0
            && self.last_viewport_rect_logical.height() > 1.0
        {
            self.last_viewport_rect_logical.width() / self.last_viewport_rect_logical.height()
        } else {
            1.0
        }
    }

    fn sync_camera_lock_and_tick(&self, scene: &mut super::SharedEditorScene, dt: f32) {
        let dragging_object = scene.drag.is_some() || self.ui.surface_drag_active;
        if !self.ui.playtest_running && self.ui.camera_locked_to_selection {
            if dragging_object {
                scene.params.focus_target_goal = None;
                scene.params.camera_locked_to_selection = true;
            } else {
                let single_selection = self.ui.explorer_state.multi_selected_ids.len() <= 1;
                let world_pos = self.ui.selected_node_id.and_then(|id| {
                    let bounds_center = if single_selection {
                        self.ui
                            .compute_focus_bounds(Some(id), &scene.custom_mesh_bounds)
                            .map(|(c, _)| c)
                    } else {
                        None
                    };
                    bounds_center
                        .or_else(|| scene.selected_world_origin(id as u64))
                        .or_else(|| {
                            self.ui
                                .scene
                                .node_by_id(id)
                                .map(|_| self.ui.scene.world_transform(id).position)
                        })
                });
                if let Some(pos) = world_pos {
                    scene.params.set_camera_lock(true, Some(pos));
                } else {
                    scene.params.set_camera_lock(false, None);
                }
            }
        } else {
            scene.params.set_camera_lock(false, None);
        }
        scene.params.focus_lerp_speed = self.ui.settings.focus_lerp_speed;
        if !dragging_object {
            scene.params.tick_camera_smooth(dt);
        }
    }

    fn update_cached_render_params_fast(
        &mut self,
        src: &LiveSceneParams,
        viewport_rect_px: Option<[f32; 4]>,
    ) {
        let dst = &mut self.cached_render_params;
        dst.camera_yaw = src.camera_yaw;
        dst.camera_pitch = src.camera_pitch;
        dst.camera_dist = src.camera_dist;
        dst.camera_target = src.camera_target;
        dst.camera_fov_deg = src.camera_fov_deg;
        dst.camera_near = src.camera_near;
        dst.camera_far = src.camera_far;
        dst.is_ortho = src.is_ortho;
        dst.focus_target_goal = src.focus_target_goal;
        dst.focus_distance_goal = src.focus_distance_goal;
        dst.focus_yaw_goal = src.focus_yaw_goal;
        dst.focus_pitch_goal = src.focus_pitch_goal;
        dst.camera_locked_to_selection = src.camera_locked_to_selection;
        dst.focus_lerp_speed = src.focus_lerp_speed;
        dst.gizmo_mode = src.gizmo_mode;
        dst.gizmo_rotation_deg = src.gizmo_rotation_deg;
        dst.active_gizmo_axis = src.active_gizmo_axis;
        dst.snap_enabled = src.snap_enabled;
        dst.shadow_resolution = src.shadow_resolution;
        dst.soft_shadows = src.soft_shadows;
        dst.selected_node_id = src.selected_node_id;
        dst.selected_origin = src.selected_origin;
        if dst.selected_ids != src.selected_ids {
            dst.selected_ids.clone_from(&src.selected_ids);
        }
        dst.highlight_selected = src.highlight_selected;
        dst.selected_has_collider = src.selected_has_collider;
        if !src.particles.is_empty() || !dst.particles.is_empty() {
            dst.particles.clear();
            dst.particles.extend_from_slice(&src.particles);
        }
        dst.active_camera_override = src.active_camera_override;
        dst.viewport_rect_px = viewport_rect_px;
        dst.ui_pixels_per_point = src.ui_pixels_per_point;
        dst.gpu_profiler_enabled = src.gpu_profiler_enabled;
        dst.lights.clone_from(&src.lights);
        dst.env_gi = src.env_gi;
        dst.fog_enabled = src.fog_enabled;
        dst.fog_density = src.fog_density;
        dst.fog_color = src.fog_color;
        dst.exposure = src.exposure;
        dst.volumetric_fog = src.volumetric_fog.clone();
        dst.volumetric_clouds = src.volumetric_clouds.clone();
        if !src.volumetric_cloud_volumes.is_empty() || !dst.volumetric_cloud_volumes.is_empty() {
            dst.volumetric_cloud_volumes.clear();
            dst.volumetric_cloud_volumes.extend_from_slice(&src.volumetric_cloud_volumes);
        }
        dst.cloud_wind_dir = src.cloud_wind_dir;
        dst.cloud_wind_vertical_speed = src.cloud_wind_vertical_speed;
        dst.cloud_drift_phase = src.cloud_drift_phase;
        dst.wind_jet_pos_force = src.wind_jet_pos_force;
        dst.wind_jet_dir_carve = src.wind_jet_dir_carve;
        dst.wind_jet_box_extents = src.wind_jet_box_extents;
        dst.wind_jet_inv_rot = src.wind_jet_inv_rot;
        dst.wind_jet_gust_mod = src.wind_jet_gust_mod;
        if (!src.collider_wireframes.is_empty() || !dst.collider_wireframes.is_empty())
            && dst.collider_wireframes != src.collider_wireframes
        {
            dst.collider_wireframes.clone_from(&src.collider_wireframes);
        }
        dst.scene_revision = src.scene_revision;
        dst.playtest_foreground = src.playtest_foreground;
        if dst.skin_palettes_version != src.skin_palettes_version {
            dst.skin_palettes = src.skin_palettes.clone();
            dst.skin_palettes_version = src.skin_palettes_version;
        }
    }

    fn apply_pending_storage_root_if_idle(&mut self) {
        if self.ui.active_project.is_none() {
            if let Some(root_path) = self.pending_storage_root.take() {
                let _ = std::fs::create_dir_all(root_path.join("projects"));
                crate::crash_guard::set_storage_root(&root_path);
                self.ui.set_storage_root(root_path);
            }
        }
    }

    fn sync_playtest_live_edits(&mut self, scene: &mut super::SharedEditorScene) {
        let params = &mut scene.params;
        let env = &self.ui.scene.environment;
        params.sky_mode = env.sky_mode;
        params.time_of_day_hours = env.time_of_day;
        params.turbidity = env.turbidity;
        params.atmosphere_density = env.atmosphere;
        params.sun_angle_deg = env.sun_angle;
        params.exposure = env.exposure;
        params.fog_enabled = env.fog_enabled;
        params.fog_color = env.fog_color;
        params.fog_density = env.fog_density;
        params.volumetric_fog = bbe_renderer::LiveVolumetricFogParams {
            enabled: env.volumetric_fog.enabled,
            preset: env.volumetric_fog.preset,
            density: env.volumetric_fog.density.clamp(0.0, 0.5),
            anisotropy: env.volumetric_fog.anisotropy.clamp(-0.85, 0.92),
            shaft_intensity: env.volumetric_fog.shaft_intensity.clamp(0.0, 5.0),
            max_distance: env.volumetric_fog.max_distance.clamp(4.0, 200.0),
            height_falloff: env.volumetric_fog.height_falloff.clamp(0.0, 2.0),
            color: env.volumetric_fog.color,
            cloud_god_rays: env.volumetric_fog.cloud_god_rays,
            cloud_god_ray_strength: env.volumetric_fog.cloud_god_ray_strength.clamp(0.0, 2.5),
        };
        let cloud_wind_boost = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::WindZone3D && self.ui.scene.is_effectively_visible(n.id))
            .map(|n| (n.wind_zone.strength.abs() * 0.25).min(12.0))
            .fold(0.0_f32, f32::max);
        params.fog_volumes.clear();
        for node in &self.ui.scene.nodes {
            if node.kind == NodeKind::FogVolume3D && self.ui.scene.is_effectively_visible(node.id) {
                let wt = self.ui.scene.world_transform(node.id);
                params.fog_volumes.push(bbe_renderer::LiveFogVolume {
                    id: node.id as u64,
                    position: wt.position,
                    extents: [
                        (node.fog_volume.extents[0].abs() * wt.scale[0].abs()).max(0.1),
                        (node.fog_volume.extents[1].abs() * wt.scale[1].abs()).max(0.1),
                        (node.fog_volume.extents[2].abs() * wt.scale[2].abs()).max(0.1),
                    ],
                    albedo: node.fog_volume.albedo,
                    emission: node.fog_volume.emission,
                    density: node.fog_volume.density.max(0.0),
                    edge_fade: node.fog_volume.edge_fade.clamp(0.02, 1.0),
                });
            }
        }
        params.volumetric_clouds = bbe_renderer::LiveVolumetricCloudsParams {
            enabled: env.volumetric_clouds.enabled,
            preset: env.volumetric_clouds.preset,
            coverage: env.volumetric_clouds.coverage.clamp(0.05, 0.98),
            density: env.volumetric_clouds.density.clamp(0.0, 3.0),
            base_altitude: env.volumetric_clouds.base_altitude.clamp(-20.0, 120.0),
            thickness: env.volumetric_clouds.thickness.clamp(2.0, 80.0),
            scale: env.volumetric_clouds.scale.clamp(0.01, 0.25),
            wind_speed: (env.volumetric_clouds.wind_speed + cloud_wind_boost).clamp(0.0, 20.0),
            object_interaction: env.volumetric_clouds.object_interaction.clamp(0.0, 2.0),
            silver_lining: env.volumetric_clouds.silver_lining.clamp(0.0, 1.5),
            color: env.volumetric_clouds.color,
        };
        params.volumetric_cloud_volumes.clear();
        for node in &self.ui.scene.nodes {
            if node.kind == NodeKind::VolumetricCloud3D && self.ui.scene.is_effectively_visible(node.id) {
                let wt = self.ui.scene.world_transform(node.id);
                let ex = [
                    (node.volumetric_cloud.extents[0].abs() * wt.scale[0].abs()).max(0.25),
                    (node.volumetric_cloud.extents[1].abs() * wt.scale[1].abs()).max(0.25),
                    (node.volumetric_cloud.extents[2].abs() * wt.scale[2].abs()).max(0.25),
                ];
                params.volumetric_cloud_volumes.push(bbe_renderer::LiveVolumetricCloudVolume {
                    id: node.id as u64,
                    position: wt.position,
                    extents: ex,
                    shape: node.volumetric_cloud.shape,
                    density: node.volumetric_cloud.density.clamp(0.0, 6.0),
                    coverage: node.volumetric_cloud.coverage.clamp(0.05, 0.98),
                    scale: node.volumetric_cloud.scale.clamp(0.02, 2.0),
                    edge_softness: node.volumetric_cloud.edge_softness.clamp(0.05, 0.95),
                    swirl_speed: node.volumetric_cloud.swirl_speed.clamp(0.0, 10.0),
                    swirl_phase: 0.0,
                    form_progress: 1.0,
                    object_interaction: node.volumetric_cloud.object_interaction.clamp(0.0, 2.0),
                    color: node.volumetric_cloud.color,
                });
            }
        }
        self.update_volumetric_wind_and_phases(params);
        scene.wind_zones.clear();
        for node in &self.ui.scene.nodes {
            if node.kind == NodeKind::WindZone3D
                && node.wind_zone.affects_physics
                && self.ui.scene.is_effectively_visible(node.id)
            {
                let wt = self.ui.scene.world_transform(node.id);
                let rot = euler_yxz_deg_to_quat(wt.rotation_deg);
                let inv_rot = rot.inverse();
                let local_dir = Vec3::from_array(node.wind_zone.direction)
                    .try_normalize()
                    .unwrap_or(Vec3::X);
                let world_dir = (rot * local_dir).try_normalize().unwrap_or(Vec3::X);
                scene.wind_zones.push(bbe_engine::playtest::WindZoneConfig {
                    node_id: u64::from(node.id),
                    position: wt.position,
                    direction: world_dir.to_array(),
                    inv_rotation: [inv_rot.x, inv_rot.y, inv_rot.z, inv_rot.w],
                    box_half_extents: [
                        (wt.scale[0].abs() * node.wind_zone.radius.clamp(3.0, 32.0) * 0.5).max(3.0),
                        (wt.scale[1].abs() * node.wind_zone.radius.clamp(3.0, 32.0) * 0.5).max(3.0),
                        (wt.scale[2].abs() * node.wind_zone.radius.clamp(3.0, 32.0) * 0.5).max(3.0),
                    ],
                    box_range: node.wind_zone.box_range,
                    strength: node.wind_zone.strength,
                    turbulence: node.wind_zone.turbulence.clamp(0.0, 5.0),
                    gust_frequency: node.wind_zone.gust_frequency.clamp(0.0, 10.0),
                    radius: node.wind_zone.radius.max(0.1),
                    is_radial: !node.wind_zone.directional,
                });
            }
        }
        if let Some(session) = scene.playtest.as_mut() {
            session.set_wind_zones(scene.wind_zones.clone());
        }

        if let Some(sun) = self
            .ui
            .scene
            .nodes
            .iter()
            .find(|n| {
                matches!(n.kind, NodeKind::SunLight | NodeKind::DirectionalLight)
                    && self.ui.scene.is_effectively_visible(n.id)
                    && n.light.enabled
            })
            .or_else(|| {
                self.ui
                    .scene
                    .nodes
                    .iter()
                    .find(|n| matches!(n.kind, NodeKind::SunLight | NodeKind::DirectionalLight))
            })
        {
            let sun_vis = self.ui.scene.is_effectively_visible(sun.id) && sun.light.enabled;
            params.sun_enabled = sun_vis;
            params.sun_intensity = sun.light.intensity;
            params.sun_color = if sun_vis {
                sun.light.color
            } else {
                [1.0, 0.96, 0.90]
            };
            if sun.kind == NodeKind::DirectionalLight {
                let wt = self.ui.scene.world_transform(sun.id);
                let ray = spot_direction_from_euler(wt.rotation_deg);
                let to_sun = [-ray[0], -ray[1], -ray[2]];
                let az_deg = to_sun[2].atan2(to_sun[0]).to_degrees().rem_euclid(360.0);
                let elev = to_sun[1].clamp(-1.0, 1.0).asin();
                let tod = ((elev / std::f32::consts::TAU + 0.25) * 24.0).rem_euclid(24.0);
                params.sun_angle_deg = az_deg;
                params.time_of_day_hours = tod;
            }
            params.cast_shadows = sun.light.cast_shadows
                && self.ui.settings.shadow_enabled
                && self.ui.project_settings.shadows_enabled;
            params.shadow_bias = sun.light.shadow_bias.clamp(0.00005, 0.05);
            params.shadow_distance = sun.light.shadow_distance.clamp(4.0, 500.0);
        } else {
            params.sun_enabled = true;
            params.sun_intensity = 1.0;
            params.sun_color = [1.0, 0.96, 0.90];
            params.cast_shadows =
                self.ui.settings.shadow_enabled && self.ui.project_settings.shadows_enabled;
            params.shadow_bias = self.ui.project_settings.shadow_bias.clamp(0.0001, 0.02);
            params.shadow_distance = self.ui.project_settings.shadow_distance.clamp(4.0, 500.0);
        }
        params.shadow_resolution = self.ui.project_settings.shadow_resolution.clamp(256, 4096);
        params.soft_shadows = self.ui.project_settings.soft_shadows;

        let pp = &self.ui.scene.post_process;
        params.tonemap_mode = pp.tonemap_mode.min(4);
        params.pp_exposure = pp.exposure;
        params.contrast = pp.contrast;
        params.saturation = pp.saturation;
        params.bloom_intensity = if pp.bloom_enabled { pp.bloom_intensity } else { 0.0 };
        params.bloom_threshold = pp.bloom_threshold;
        params.bloom_quality = pp.bloom_quality.min(2);
        params.bloom_radius = pp.bloom_radius.clamp(0.5, 2.5);
        params.auto_exposure_enabled = pp.auto_exposure_enabled;
        params.auto_exposure_min_ev = pp.auto_exposure_min_ev.clamp(-4.0, 0.0);
        params.auto_exposure_max_ev = pp.auto_exposure_max_ev.clamp(0.0, 4.0);
        params.auto_exposure_speed = pp.auto_exposure_speed.clamp(0.2, 8.0);
        params.vignette_intensity = if pp.vignette_enabled {
            pp.vignette_intensity
        } else {
            0.0
        };
        params.vignette_smoothness = pp.vignette_smoothness;
        params.ao_intensity = if pp.ao_enabled { pp.ao_intensity } else { 0.0 };
        params.ao_radius = pp.ao_radius.clamp(0.1, 3.0);
        params.ao_bias = pp.ao_bias.clamp(0.0, 0.25);
        params.ao_power = pp.ao_power.clamp(0.25, 4.0);
        params.chromatic_intensity = if pp.chroma_enabled {
            pp.chroma_intensity
        } else {
            0.0
        };
        params.grain_intensity = if pp.grain_enabled { pp.grain_intensity } else { 0.0 };
        params.dof_focus_dist = pp.dof_focus_dist;
        params.dof_aperture = if pp.dof_enabled { pp.dof_aperture } else { 0.0 };
        params.temperature = if pp.color_grading_enabled {
            pp.temperature
        } else {
            0.0
        };
        params.tint = if pp.color_grading_enabled { pp.tint } else { 0.0 };
        params.motion_blur_intensity = if pp.motion_blur_enabled {
            pp.motion_blur_intensity
        } else {
            0.0
        };
        params.motion_blur_shutter = pp.motion_blur_shutter;
        params.sharpen_strength = if pp.sharpen_enabled {
            pp.sharpen_strength
        } else {
            0.0
        };
        params.gi_intensity = 0.0;
        params.gi_specular_intensity = 0.0;
        let egi = &self.ui.scene.environment.global_illumination;
        params.env_gi = bbe_renderer::LiveGlobalIlluminationParams {
            enabled: egi.enabled,
            intensity: egi.intensity.clamp(0.0, 3.0),
            bounce_strength: egi.bounce_strength.clamp(0.0, 2.0),
            multi_bounce: egi.multi_bounce,
            sky_strength: egi.sky_strength.clamp(0.0, 2.5),
            sun_bounce: egi.sun_bounce.clamp(0.0, 2.5),
            ground_factor: egi.ground_factor.clamp(0.0, 1.5),
            bounce_albedo: egi.bounce_albedo.clamp(0.0, 1.0),
            ambient: egi.ambient.clamp(0.0, 1.5),
            ambient_color: egi.ambient_color,
            probe_range: egi.probe_range.clamp(6.0, 64.0),
        };
        params.render_scale = self.ui.settings.render_scale.clamp(0.5, 1.0);
        if egi.performance_mode {
            params.dynamic_resolution_enabled = true;
            params.dynamic_resolution_target_fps = 55;
            params.sharpen_strength = params.sharpen_strength.max(0.22);
        } else {
            params.dynamic_resolution_enabled = false;
        }
        params.lens_distortion = if pp.lens_distortion_enabled {
            pp.lens_distortion.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.chroma_start_offset = pp.chroma_start_offset.clamp(0.0, 0.95);
        params.vignette_roundness = pp.vignette_roundness.clamp(0.05, 2.0);
        params.vignette_color = pp.vignette_color;
        params.grain_size = pp.grain_size.clamp(0.5, 4.0);
        params.dof_max_blur = pp.dof_max_blur.clamp(0.1, 3.0);
        params.flare_intensity = if pp.flare_enabled {
            pp.flare_intensity.clamp(0.0, 4.0)
        } else {
            0.0
        };
        params.flare_threshold = pp.flare_threshold.clamp(0.1, 8.0);
        params.vibrance = if pp.color_grading_enabled {
            pp.vibrance.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.grade_gamma = if pp.color_grading_enabled {
            pp.grade_gamma
        } else {
            [1.0, 1.0, 1.0]
        };
        params.grade_gain = if pp.color_grading_enabled {
            pp.grade_gain
        } else {
            [1.0, 1.0, 1.0]
        };
        params.grade_offset = if pp.color_grading_enabled {
            pp.grade_offset
        } else {
            [0.0, 0.0, 0.0]
        };
        params.grade_shadows = if pp.color_grading_enabled {
            pp.grade_shadows.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.grade_midtones = if pp.color_grading_enabled {
            pp.grade_midtones.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.grade_highlights = if pp.color_grading_enabled {
            pp.grade_highlights.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        params.aces_slope = pp.aces_slope.clamp(0.2, 2.0);
        params.aces_toe = pp.aces_toe.clamp(0.05, 1.5);
        params.aces_shoulder = pp.aces_shoulder.clamp(0.05, 1.5);
        params.aces_black_clip = pp.aces_black_clip.clamp(0.0, 0.5);
        params.aces_white_clip = pp.aces_white_clip.clamp(0.0, 0.5);
        let mut synced_custom = self.ui.custom_postfx.clone();
        for pass in &pp.custom_passes {
            let wgsl = if !pass.wgsl_code.trim().is_empty() {
                pass.wgsl_code.clone()
            } else if !pass.shader_path.trim().is_empty() {
                std::fs::read_to_string(&pass.shader_path).unwrap_or_default()
            } else {
                String::new()
            };
            synced_custom.push(bbe_renderer::CustomPostFxPassSpec {
                name: pass.name.clone(),
                wgsl,
                enabled: pass.enabled,
                params: pass.params,
            });
        }
        params.custom_postfx = synced_custom;

        params.lights.clear();
        for node in &self.ui.scene.nodes {
            if !self.ui.scene.is_effectively_visible(node.id) {
                continue;
            }
            if matches!(
                node.kind,
                NodeKind::PointLight
                    | NodeKind::SpotLight
                    | NodeKind::PointLightLite
                    | NodeKind::SpotLightLite
            ) && node.light.enabled
            {
                let wt = self.ui.scene.world_transform(node.id);
                let (direction, spot_angle_deg, inner_cone_cos) =
                    if node.kind.is_spot_light() {
                        let outer_deg = node.light.spot_angle_deg.clamp(5.0, 85.0);
                        let inner_cos = (outer_deg * 0.75).to_radians().cos();
                        (spot_direction_from_euler(wt.rotation_deg), outer_deg, inner_cos)
                    } else {
                        ([0.0, -1.0, 0.0], 0.0, 0.0)
                    };
                params.lights.push(LiveLight {
                    id: node.id as u64,
                    position: wt.position,
                    color: node.light.color,
                    intensity: node.light.intensity,
                    range: node.light.range,
                    direction,
                    spot_angle_deg,
                    inner_cone_cos,
                    is_lite: node.light.is_lite || node.kind.is_lite_light(),
                    cast_shadows: node.light.cast_shadows
                        && self.ui.settings.shadow_enabled
                        && self.ui.project_settings.shadows_enabled,
                    shadow_bias: node.light.shadow_bias,
                    shadow_range: node.light.shadow_distance.min(node.light.range),
                    shadow_resolution: node.light.shadow_resolution,
                    ..LiveLight::default()
                });
            } else if node.kind == NodeKind::AreaLight && node.light.enabled {
                let wt = self.ui.scene.world_transform(node.id);
                let direction = spot_direction_from_euler(wt.rotation_deg);
                let area_right = bbe_editor_ui::model::rotate_vec_by_euler_deg(wt.rotation_deg, [1.0, 0.0, 0.0]);
                let area_shape: u8 = match node.area_light.shape {
                    bbe_editor_ui::model::AreaLightShape::Rectangle => 1,
                    bbe_editor_ui::model::AreaLightShape::Disk => 2,
                    bbe_editor_ui::model::AreaLightShape::Tube => 3,
                };
                params.lights.push(LiveLight {
                    id: node.id as u64,
                    position: wt.position,
                    color: node.light.color,
                    intensity: node.light.intensity.max(0.0),
                    range: node.light.range.max(0.5),
                    direction,
                    spot_angle_deg: 0.0,
                    inner_cone_cos: 0.0,
                    is_lite: false,
                    cast_shadows: node.light.cast_shadows
                        && self.ui.settings.shadow_enabled
                        && self.ui.project_settings.shadows_enabled,
                    shadow_bias: node.light.shadow_bias,
                    shadow_range: node.light.shadow_distance.min(node.light.range),
                    shadow_resolution: node.light.shadow_resolution,
                    area_shape,
                    area_width: (node.area_light.width.abs() * wt.scale[0].abs()).max(0.1),
                    area_height: (node.area_light.height.abs() * wt.scale[2].abs()).max(0.05),
                    area_two_sided: node.area_light.two_sided,
                    area_specular_scale: node.area_light.specular_scale.clamp(0.0, 3.98),
                    area_right,
                });
            }
        }
    }

    fn push_pointer_event(&mut self, action: i32, x_px: f32, y_px: f32) {
        if !x_px.is_finite() || !y_px.is_finite() {
            return;
        }
        let pointer_down = self.egui_ctx.input(|i| i.pointer.any_down());
        let desired_scale = self.ui.settings.ui_scale.clamp(0.80, 1.25);
        if !pointer_down && (self.applied_ui_scale - desired_scale).abs() > 1e-4 {
            self.applied_ui_scale = desired_scale;
        }
        let ppp = self.effective_ppp();
        self.egui_ctx.set_pixels_per_point(ppp);
        let pos = egui::pos2(x_px / ppp, y_px / ppp);
        match action {
            0 => {
                self.pinch_in_viewport = None;
                self.suppress_next_tap_pick = false;
                self.fps_look_drag_active = self.ui.editor_joystick_active
                    || self.editor_joystick_state.0;
                self.pending_events.push(egui::Event::Touch {
                    device_id: egui::TouchDeviceId(0),
                    id: egui::TouchId(0),
                    phase: egui::TouchPhase::Start,
                    pos,
                    force: None,
                });
                self.pending_events.push(egui::Event::PointerMoved(pos));
                self.pending_events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            4 => {
                self.suppress_next_tap_pick = true;
                self.pending_events.push(egui::Event::Touch {
                    device_id: egui::TouchDeviceId(0),
                    id: egui::TouchId(0),
                    phase: egui::TouchPhase::Start,
                    pos,
                    force: None,
                });
                self.pending_events.push(egui::Event::PointerMoved(pos));
                self.pending_events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            2 => {
                self.pending_events.push(egui::Event::Touch {
                    device_id: egui::TouchDeviceId(0),
                    id: egui::TouchId(0),
                    phase: egui::TouchPhase::Move,
                    pos,
                    force: None,
                });
                self.pending_events.push(egui::Event::PointerMoved(pos));
            }
            1 => {
                self.fps_look_drag_active = false;
                self.pending_events.push(egui::Event::Touch {
                    device_id: egui::TouchDeviceId(0),
                    id: egui::TouchId(0),
                    phase: egui::TouchPhase::End,
                    pos,
                    force: None,
                });
                self.pending_events.push(egui::Event::PointerMoved(pos));
                self.pending_events.push(egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                self.pending_events.push(egui::Event::PointerGone);
            }
            3 => {
                self.fps_look_drag_active = false;
                self.pinch_in_viewport = None;
                self.suppress_next_tap_pick = true;
                let offscreen = egui::pos2(-10_000.0, -10_000.0);
                self.pending_events.push(egui::Event::Touch {
                    device_id: egui::TouchDeviceId(0),
                    id: egui::TouchId(0),
                    phase: egui::TouchPhase::Cancel,
                    pos: offscreen,
                    force: None,
                });
                self.pending_events.push(egui::Event::PointerButton {
                    pos: offscreen,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: egui::Modifiers::NONE,
                });
                self.pending_events.push(egui::Event::PointerGone);
                self.ui.gizmo_drag_start = None;
                self.ui.ui_drag_state = None;
                self.ui.panel_layout.active_splitter = None;
                self.ui.surface_drag_active = false;
                self.ui.surface_hold_start_time = None;
                self.ui.surface_hold_origin = None;
                self.ui.surface_hold_aborted = false;
                self.surface_drag_node_id = None;
                self.surface_drag_undo_pushed = false;
                self.surface_drag_half_extents = bbe_core::Vec3::ZERO;
                self.surface_drag_center_offset = bbe_core::Vec3::ZERO;
            }
            _ => {}
        }
    }

    fn map_android_key(android_key_code: i32) -> Option<egui::Key> {
        match android_key_code {
            29 => Some(egui::Key::A),
            30 => Some(egui::Key::B),
            31 => Some(egui::Key::C),
            32 => Some(egui::Key::D),
            33 => Some(egui::Key::E),
            34 => Some(egui::Key::F),
            35 => Some(egui::Key::G),
            36 => Some(egui::Key::H),
            37 => Some(egui::Key::I),
            38 => Some(egui::Key::J),
            39 => Some(egui::Key::K),
            40 => Some(egui::Key::L),
            41 => Some(egui::Key::M),
            42 => Some(egui::Key::N),
            43 => Some(egui::Key::O),
            44 => Some(egui::Key::P),
            45 => Some(egui::Key::Q),
            46 => Some(egui::Key::R),
            47 => Some(egui::Key::S),
            48 => Some(egui::Key::T),
            49 => Some(egui::Key::U),
            50 => Some(egui::Key::V),
            51 => Some(egui::Key::W),
            52 => Some(egui::Key::X),
            53 => Some(egui::Key::Y),
            54 => Some(egui::Key::Z),
            7 => Some(egui::Key::Num0),
            8 => Some(egui::Key::Num1),
            9 => Some(egui::Key::Num2),
            10 => Some(egui::Key::Num3),
            11 => Some(egui::Key::Num4),
            12 => Some(egui::Key::Num5),
            13 => Some(egui::Key::Num6),
            14 => Some(egui::Key::Num7),
            15 => Some(egui::Key::Num8),
            16 => Some(egui::Key::Num9),
            131 => Some(egui::Key::F1),
            132 => Some(egui::Key::F2),
            133 => Some(egui::Key::F3),
            134 => Some(egui::Key::F4),
            135 => Some(egui::Key::F5),
            136 => Some(egui::Key::F6),
            137 => Some(egui::Key::F7),
            138 => Some(egui::Key::F8),
            139 => Some(egui::Key::F9),
            140 => Some(egui::Key::F10),
            141 => Some(egui::Key::F11),
            142 => Some(egui::Key::F12),
            62 => Some(egui::Key::Space),
            67 => Some(egui::Key::Backspace),
            66 | 160 => Some(egui::Key::Enter),
            112 => Some(egui::Key::Delete),
            61 => Some(egui::Key::Tab),
            111 => Some(egui::Key::Escape),
            19 => Some(egui::Key::ArrowUp),
            20 => Some(egui::Key::ArrowDown),
            21 => Some(egui::Key::ArrowLeft),
            22 => Some(egui::Key::ArrowRight),
            122 => Some(egui::Key::Home),
            123 => Some(egui::Key::End),
            92 => Some(egui::Key::PageUp),
            93 => Some(egui::Key::PageDown),
            55 => Some(egui::Key::Comma),
            56 => Some(egui::Key::Period),
            68 => Some(egui::Key::Backtick),
            69 => Some(egui::Key::Minus),
            70 => Some(egui::Key::Equals),
            71 => Some(egui::Key::OpenBracket),
            72 => Some(egui::Key::CloseBracket),
            73 => Some(egui::Key::Backslash),
            74 => Some(egui::Key::Semicolon),
            75 => Some(egui::Key::Quote),
            76 => Some(egui::Key::Slash),
            _ => None,
        }
    }

    fn push_key_event(&mut self, android_key_code: i32, pressed: bool) {
        self.push_key_event_with_meta(android_key_code, pressed, 0);
    }

    pub fn apply_move_cursor(&mut self, delta: i32) {
        if delta == 0 {
            return;
        }
        if let Some(focused_id) = self.egui_ctx.memory(|m| m.focused()) {
            if let Some(mut state) = egui::text_edit::TextEditState::load(&self.egui_ctx, focused_id) {
                if let Some(range) = state.cursor.char_range() {
                    let max_chars = if self.ui.script_editor_focused {
                        self.ui.active_script_str().chars().count()
                    } else {
                        usize::MAX
                    };
                    let next = (range.primary.index as isize + delta as isize)
                        .clamp(0, max_chars as isize) as usize;
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(
                            egui::text::CCursor::new(next),
                        )));
                    state.store(&self.egui_ctx, focused_id);
                    return;
                }
            }
        }
        let key_code = if delta < 0 { 21 } else { 22 };
        let steps = delta.unsigned_abs().min(64);
        for _ in 0..steps {
            self.push_key_event_with_meta(key_code, true, 0);
            self.push_key_event_with_meta(key_code, false, 0);
        }
    }

    fn push_key_event_with_meta(&mut self, android_key_code: i32, pressed: bool, meta_state: i32) {
        let alt = (meta_state & 0x32) != 0;
        let shift = (meta_state & 0xc1) != 0;
        let ctrl = (meta_state & 0x7000) != 0;
        let command = ctrl || (meta_state & 0x70000) != 0;
        let modifiers = egui::Modifiers {
            alt,
            ctrl,
            shift,
            mac_cmd: false,
            command,
        };
        if let Some(key) = Self::map_android_key(android_key_code) {
            self.pending_events.push(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers,
            });
        }
        if !Self::android_keycode_to_input_names(android_key_code).is_empty() {
            if !pressed {
                self.playtest_keys_held.remove(&android_key_code);
            } else if self.ui.playtest_running && !self.ui.playtest_paused && !self.wants_keyboard {
                self.playtest_keys_held.insert(android_key_code);
            }
        }
    }

    fn android_keycode_to_input_names(code: i32) -> &'static [&'static str] {
        match code {
            7 => &["0"],
            8 => &["1"],
            9 => &["2"],
            10 => &["3"],
            11 => &["4"],
            12 => &["5"],
            13 => &["6"],
            14 => &["7"],
            15 => &["8"],
            16 => &["9"],
            19 => &["ArrowUp", "DPadUp"],
            20 => &["ArrowDown", "DPadDown"],
            21 => &["ArrowLeft", "DPadLeft"],
            22 => &["ArrowRight", "DPadRight"],
            29 => &["A"],
            31 => &["C"],
            32 => &["D"],
            33 => &["E"],
            34 => &["F"],
            45 => &["Q"],
            46 => &["R"],
            47 => &["S"],
            51 => &["W"],
            59 | 60 => &["Shift"],
            61 => &["Tab"],
            62 => &["Space"],
            66 => &["Enter"],
            96 => &["South"],
            97 => &["East"],
            99 => &["West"],
            100 => &["North"],
            102 => &["LB"],
            103 => &["RB"],
            104 => &["LT"],
            105 => &["RT"],
            106 => &["LeftStick"],
            107 => &["RightStick"],
            108 => &["Start"],
            109 => &["Select"],
            111 => &["Escape"],
            113 | 114 => &["Ctrl"],
            _ => &[],
        }
    }

    fn apply_playtest_keyboard_input(&self, scene: &mut super::SharedEditorScene) {
        let mut named_keys = std::collections::HashSet::new();
        for &code in &self.playtest_keys_held {
            for &name in Self::android_keycode_to_input_names(code) {
                named_keys.insert(name.to_string());
            }
        }
        scene.set_playtest_keys_down(named_keys);

        if self.playtest_keys_held.is_empty() {
            return;
        }
        let mut kx = 0.0_f32;
        let mut ky = 0.0_f32;
        if self.playtest_keys_held.contains(&29) || self.playtest_keys_held.contains(&21) {
            kx -= 1.0;
        }
        if self.playtest_keys_held.contains(&32) || self.playtest_keys_held.contains(&22) {
            kx += 1.0;
        }
        if self.playtest_keys_held.contains(&51) || self.playtest_keys_held.contains(&19) {
            ky -= 1.0;
        }
        if self.playtest_keys_held.contains(&47) || self.playtest_keys_held.contains(&20) {
            ky += 1.0;
        }
        if kx.abs() > 0.0 || ky.abs() > 0.0 {
            let len = (kx * kx + ky * ky).sqrt().max(1.0);
            scene.input_x = (kx / len).clamp(-1.0, 1.0);
            scene.input_y = (ky / len).clamp(-1.0, 1.0);
        }
        if self.playtest_keys_held.contains(&62) {
            scene.input_pressed_mask |= 1u64;
        }
    }

    fn node_gizmo_world_origin(&self, node_id: u32) -> [f32; 3] {
        let wt = self.ui.scene.world_transform(node_id);
        if let Some(node) = self.ui.scene.node_by_id(node_id) {
            if node.kind == NodeKind::Mesh3D {
                if let Some(mp) = node.mesh.mesh_path.as_deref() {
                    if let Some(cached) = self.loaded_custom_meshes.get(mp) {
                        let cx = (cached.bounds_min[0] + cached.bounds_max[0]) * 0.5;
                        let cy = (cached.bounds_min[1] + cached.bounds_max[1]) * 0.5;
                        let cz = (cached.bounds_min[2] + cached.bounds_max[2]) * 0.5;
                        if (cx * cx + cy * cy + cz * cz).sqrt() > 1e-3 {
                            let rot = euler_yxz_deg_to_quat(wt.rotation_deg);
                            let offset = rot
                                * Vec3::new(wt.scale[0] * cx, wt.scale[1] * cy, wt.scale[2] * cz);
                            return [
                                wt.position[0] + offset.x,
                                wt.position[1] + offset.y,
                                wt.position[2] + offset.z,
                            ];
                        }
                    }
                }
            }
        }
        wt.position
    }

    fn collect_subtree_ids(&self, root_id: u32) -> HashSet<u64> {
        let mut out = HashSet::new();
        let mut stack = vec![root_id];
        while let Some(nid) = stack.pop() {
            if !out.insert(u64::from(nid)) {
                continue;
            }
            for child in &self.ui.scene.nodes {
                if child.parent_id == Some(nid) {
                    stack.push(child.id);
                }
            }
        }
        out
    }

    fn is_ancestor_of(&self, ancestor_id: u32, node_id: u32) -> bool {
        let mut cur = Some(node_id);
        for _ in 0..128 {
            let Some(cid) = cur else {
                return false;
            };
            if cid == ancestor_id {
                return true;
            }
            cur = self.ui.scene.node_by_id(cid).and_then(|n| n.parent_id);
        }
        false
    }

    fn ray_intersect_obb_with_normal(
        ray_origin: Vec3,
        ray_dir: Vec3,
        wp: [f32; 3],
        wr: [f32; 3],
        ws: [f32; 3],
        bmin: [f32; 3],
        bmax: [f32; 3],
    ) -> Option<(f32, Vec3)> {
        let rot = euler_yxz_deg_to_quat(wr);
        let inv_rot = rot.conjugate();
        let pos = Vec3::from_array(wp);
        let safe_s = Vec3::new(
            if ws[0].abs() < 1e-6 { 1e-6 } else { ws[0] },
            if ws[1].abs() < 1e-6 { 1e-6 } else { ws[1] },
            if ws[2].abs() < 1e-6 { 1e-6 } else { ws[2] },
        );
        let ro_l = (inv_rot * (ray_origin - pos)) / safe_s;
        let rd_l = (inv_rot * ray_dir) / safe_s;

        let mut tmin = 0.0_f32;
        let mut tmax = f32::INFINITY;
        let mut hit_axis = 1usize;
        let mut hit_sign = 1.0_f32;

        for axis in 0..3 {
            let o = ro_l[axis];
            let d = rd_l[axis];
            let lo = bmin[axis].min(bmax[axis]);
            let hi = bmin[axis].max(bmax[axis]);
            if d.abs() < 1e-8 {
                if o < lo || o > hi {
                    return None;
                }
            } else {
                let inv_d = 1.0 / d;
                let mut t1 = (lo - o) * inv_d;
                let mut t2 = (hi - o) * inv_d;
                let mut s1 = -1.0_f32;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                    s1 = 1.0_f32;
                }
                if t1 > tmin {
                    tmin = t1;
                    hit_axis = axis;
                    hit_sign = s1;
                }
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return None;
                }
            }
        }
        if tmin <= 1e-4 {
            return None;
        }
        let mut local_n = [0.0_f32; 3];
        local_n[hit_axis] = hit_sign;
        let wn_scaled = Vec3::new(
            local_n[0] / safe_s.x,
            local_n[1] / safe_s.y,
            local_n[2] / safe_s.z,
        );
        let mut world_n = (rot * wn_scaled).normalize_or_zero();
        if world_n.length_squared() < 1e-6 {
            world_n = Vec3::Y;
        } else if world_n.dot(ray_dir) > 0.0 {
            world_n = -world_n;
        }
        Some((tmin, world_n))
    }

    fn ray_intersect_mesh_with_normal(
        ray_origin: Vec3,
        ray_dir: Vec3,
        wp: [f32; 3],
        wr: [f32; 3],
        ws: [f32; 3],
        positions: &[[f32; 3]],
        indices: &[u32],
        bmin: [f32; 3],
        bmax: [f32; 3],
    ) -> Option<(f32, Vec3)> {
        let rot = euler_yxz_deg_to_quat(wr);
        let inv_rot = rot.conjugate();
        let pos = Vec3::from_array(wp);
        let safe_s = Vec3::new(
            if ws[0].abs() < 1e-6 { 1e-6 } else { ws[0] },
            if ws[1].abs() < 1e-6 { 1e-6 } else { ws[1] },
            if ws[2].abs() < 1e-6 { 1e-6 } else { ws[2] },
        );
        let ro_l = (inv_rot * (ray_origin - pos)) / safe_s;
        let rd_l = (inv_rot * ray_dir) / safe_s;

        let mut tmin = 0.0_f32;
        let mut tmax = f32::INFINITY;
        for axis in 0..3 {
            let o = ro_l[axis];
            let d = rd_l[axis];
            let lo = bmin[axis].min(bmax[axis]);
            let hi = bmin[axis].max(bmax[axis]);
            if d.abs() < 1e-8 {
                if o < lo || o > hi {
                    return None;
                }
            } else {
                let inv_d = 1.0 / d;
                let mut t1 = (lo - o) * inv_d;
                let mut t2 = (hi - o) * inv_d;
                if t1 > t2 {
                    std::mem::swap(&mut t1, &mut t2);
                }
                tmin = tmin.max(t1);
                tmax = tmax.min(t2);
                if tmin > tmax {
                    return None;
                }
            }
        }

        let mut best_t = f32::INFINITY;
        let mut best_local_n = Vec3::Y;
        for tri in indices.chunks_exact(3) {
            let (Some(&p0), Some(&p1), Some(&p2)) = (
                positions.get(tri[0] as usize),
                positions.get(tri[1] as usize),
                positions.get(tri[2] as usize),
            ) else {
                continue;
            };
            let v0 = Vec3::from_array(p0);
            let v1 = Vec3::from_array(p1);
            let v2 = Vec3::from_array(p2);
            let e1 = v1 - v0;
            let e2 = v2 - v0;
            let pvec = rd_l.cross(e2);
            let det = e1.dot(pvec);
            if det.abs() < 1e-8 {
                continue;
            }
            let inv_det = 1.0 / det;
            let tvec = ro_l - v0;
            let u = tvec.dot(pvec) * inv_det;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let qvec = tvec.cross(e1);
            let v = rd_l.dot(qvec) * inv_det;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = e2.dot(qvec) * inv_det;
            if t > 1e-4 && t < best_t {
                best_t = t;
                best_local_n = e1.cross(e2);
            }
        }
        if !best_t.is_finite() {
            return None;
        }
        let wn_scaled = Vec3::new(
            best_local_n.x / safe_s.x,
            best_local_n.y / safe_s.y,
            best_local_n.z / safe_s.z,
        );
        let mut world_n = (rot * wn_scaled).normalize_or_zero();
        if world_n.length_squared() < 1e-6 {
            world_n = Vec3::Y;
        } else if world_n.dot(ray_dir) > 0.0 {
            world_n = -world_n;
        }
        Some((best_t, world_n))
    }

    fn raycast_surface_for_drag(
        &self,
        scene: &super::SharedEditorScene,
        nx: f32,
        ny: f32,
        excluded: &HashSet<u64>,
    ) -> Option<(Vec3, Vec3)> {
        let ray = scene.cast_ray(nx, ny);
        let ro = Vec3::from_array(ray.origin);
        let rd = Vec3::from_array(ray.dir).normalize_or_zero();
        if rd.length_squared() < 1e-6 {
            return None;
        }

        let mut best: Option<(f32, Vec3)> = None;

        for obj in &scene.params.objects {
            if obj.id == 0
                || excluded.contains(&obj.id)
                || scene.environment_id == Some(obj.id)
            {
                continue;
            }
            let hit = if let Some((mesh_path, mesh)) = obj
                .mesh_path
                .as_ref()
                .and_then(|mp| scene.params.custom_meshes.get(mp).map(|m| (mp, m)))
            {
                let (bmin, bmax) = if let Some(&bounds) = scene.custom_mesh_bounds.get(mesh_path) {
                    bounds
                } else {
                    let mut bmin = [f32::INFINITY; 3];
                    let mut bmax = [f32::NEG_INFINITY; 3];
                    for pt in &mesh.positions {
                        for k in 0..3 {
                            bmin[k] = bmin[k].min(pt[k]);
                            bmax[k] = bmax[k].max(pt[k]);
                        }
                    }
                    (bmin, bmax)
                };
                if bmin[0].is_finite() && bmax[0].is_finite() {
                    Self::ray_intersect_mesh_with_normal(
                        ro,
                        rd,
                        obj.position,
                        obj.rotation_deg,
                        obj.scale,
                        &mesh.positions,
                        &mesh.indices,
                        bmin,
                        bmax,
                    )
                } else {
                    None
                }
            } else if obj.shape == bbe_renderer::PrimitiveShape::Plane {
                let hx = (obj.scale[0].abs() * 0.5).max(0.05);
                let hy = 0.02_f32;
                let hz = (obj.scale[2].abs() * 0.5).max(0.05);
                Self::ray_intersect_obb_with_normal(
                    ro,
                    rd,
                    obj.position,
                    obj.rotation_deg,
                    [1.0, 1.0, 1.0],
                    [-hx, -hy, -hz],
                    [hx, hy, hz],
                )
            } else {
                let hx = (obj.scale[0].abs() * 0.5).max(0.05);
                let hy = (obj.scale[1].abs() * 0.5).max(0.05);
                let hz = (obj.scale[2].abs() * 0.5).max(0.05);
                Self::ray_intersect_obb_with_normal(
                    ro,
                    rd,
                    obj.position,
                    obj.rotation_deg,
                    [1.0, 1.0, 1.0],
                    [-hx, -hy, -hz],
                    [hx, hy, hz],
                )
            };

            if let Some((t, n)) = hit {
                if best.is_none_or(|(bt, _)| t < bt) {
                    best = Some((t, n));
                }
            }
        }

        if rd.y < -1e-4 {
            let t_ground = -ro.y / rd.y;
            if t_ground > 1e-4 && t_ground < 500.0 && best.is_none_or(|(bt, _)| t_ground < bt) {
                best = Some((t_ground, Vec3::Y));
            }
        }

        best.map(|(t, n)| (ro + rd * t, n))
    }

    fn handle_surface_drag(
        &mut self,
        scene: &mut super::SharedEditorScene,
        nx: f32,
        ny: f32,
        dx: f32,
        dy: f32,
        phase: u8,
    ) {
        if phase == 2 {
            self.surface_drag_node_id = None;
            self.surface_drag_undo_pushed = false;
            return;
        }
        if phase == 0 {
            self.surface_drag_node_id = None;
            self.surface_drag_undo_pushed = false;
            let Some(hit_u64) = scene.pick_node(nx, ny) else {
                return;
            };
            let hit_id = hit_u64 as u32;
            let is_movable_3d = |nid: u32| -> bool {
                self.ui.scene.node_by_id(nid).is_some_and(|n| {
                    !n.locked
                        && !matches!(
                            n.kind,
                            NodeKind::Environment
                                | NodeKind::SunLight
                                | NodeKind::DirectionalLight
                                | NodeKind::Script
                        )
                        && !n.kind.is_2d()
                })
            };
            let drag_id = if let Some(sel_id) = self.ui.selected_node_id {
                if is_movable_3d(sel_id) && self.is_ancestor_of(sel_id, hit_id) {
                    sel_id
                } else {
                    hit_id
                }
            } else {
                hit_id
            };
            if !is_movable_3d(drag_id) {
                return;
            }

            if self.ui.selected_node_id != Some(drag_id) {
                self.ui.selected_node_id = Some(drag_id);
                self.ui.scene.select_node(Some(drag_id));
                scene.params.selected_node_id = Some(u64::from(drag_id));
                self.ui.bump_scene_revision();
            }
            let wt = self.ui.scene.world_transform(drag_id);
            let origin = Vec3::from_array(wt.position);
            let (half_extents, center_offset) =
                if let Some((bmin, bmax)) = self.compute_node_subtree_world_aabb(drag_id) {
                    let bmin_v = Vec3::from_array(bmin);
                    let bmax_v = Vec3::from_array(bmax);
                    ((bmax_v - bmin_v) * 0.5, (bmin_v + bmax_v) * 0.5 - origin)
                } else {
                    (Vec3::splat(0.5), Vec3::ZERO)
                };
            self.surface_drag_node_id = Some(drag_id);
            self.surface_drag_half_extents = half_extents;
            self.surface_drag_center_offset = center_offset;
            return;
        }
        if phase == 1 {
            let Some(drag_id) = self.surface_drag_node_id else {
                let sens = self.ui.settings.orbit_sensitivity.clamp(0.25, 4.0);
                let y_sign = if self.ui.settings.invert_orbit_y {
                    -1.0
                } else {
                    1.0
                };
                Self::rotate_editor_camera(
                    &mut scene.params,
                    dx * sens,
                    dy * sens * y_sign,
                    self.ui.camera_locked_to_selection,
                );
                return;
            };
            let excluded = self.collect_subtree_ids(drag_id);
            let Some((hit_pos, hit_normal)) = self.raycast_surface_for_drag(scene, nx, ny, &excluded)
            else {
                return;
            };
            let he = self.surface_drag_half_extents;
            let push_out = he.x * hit_normal.x.abs()
                + he.y * hit_normal.y.abs()
                + he.z * hit_normal.z.abs();
            let mut target_world = hit_pos + hit_normal * push_out - self.surface_drag_center_offset;
            if scene.params.snap_enabled {
                let step = self.ui.settings.translate_snap.max(1e-3);
                target_world.x = (target_world.x / step).round() * step;
                target_world.z = (target_world.z / step).round() * step;
                if hit_normal.y.abs() <= 0.7 {
                    target_world.y = (target_world.y / step).round() * step;
                }
            }
            let parent_id = self.ui.scene.node_by_id(drag_id).and_then(|n| n.parent_id);
            let new_local = if let Some(pid) = parent_id {
                let pmat = self.ui.scene.world_matrix(pid);
                if pmat.determinant().abs() > 1e-12 {
                    pmat.inverse().transform_point3(target_world)
                } else {
                    target_world
                }
            } else {
                target_world
            };
            let new_pos = new_local.to_array();
            let pos_changed = self.ui.scene.node_by_id(drag_id).is_some_and(|n| {
                (n.transform.position[0] - new_pos[0]).abs() > 1e-6
                    || (n.transform.position[1] - new_pos[1]).abs() > 1e-6
                    || (n.transform.position[2] - new_pos[2]).abs() > 1e-6
            });
            if pos_changed {
                if !self.surface_drag_undo_pushed {
                    self.ui.push_undo();
                    self.surface_drag_undo_pushed = true;
                }
                if let Some(node) = self.ui.scene.node_by_id_mut(drag_id) {
                    node.transform.position = new_pos;
                    self.ui.dirty = true;
                    self.ui.bump_scene_revision();
                }
            }
            let updated_wt = self.ui.scene.world_transform(drag_id);
            if let Some(obj) = scene.params.objects.iter_mut().find(|o| o.id == u64::from(drag_id)) {
                let wm_id = obj.skeleton_id.unwrap_or(drag_id);
                obj.position = updated_wt.position;
                obj.world_matrix = Some(self.ui.scene.world_matrix(wm_id).to_cols_array_2d());
            }
        }
    }

    fn compute_node_subtree_world_aabb(&self, root_id: u32) -> Option<([f32; 3], [f32; 3])> {
        self.ui.scene.node_by_id(root_id)?;
        let mut stack = vec![root_id];
        let mut visited = HashSet::new();
        let mut bmin = Vec3::splat(f32::INFINITY);
        let mut bmax = Vec3::splat(f32::NEG_INFINITY);

        while let Some(nid) = stack.pop() {
            if !visited.insert(nid) {
                continue;
            }
            for child in &self.ui.scene.nodes {
                if child.parent_id == Some(nid) {
                    stack.push(child.id);
                }
            }
            let Some(node) = self.ui.scene.node_by_id(nid) else {
                continue;
            };
            let is_visual = matches!(
                node.kind,
                NodeKind::Cube
                    | NodeKind::Sphere
                    | NodeKind::Plane
                    | NodeKind::Cylinder
                    | NodeKind::Capsule
                    | NodeKind::Mesh3D
            );
            if !is_visual {
                continue;
            }
            let wt = self.ui.scene.world_transform(nid);
            let (lmin, lmax) = if let Some(cached) = node
                .mesh
                .mesh_path
                .as_deref()
                .and_then(|mp| self.loaded_custom_meshes.get(mp))
            {
                (cached.bounds_min, cached.bounds_max)
            } else if node.kind == NodeKind::Plane {
                ([-0.5, -0.02, -0.5], [0.5, 0.02, 0.5])
            } else {
                ([-0.5, -0.5, -0.5], [0.5, 0.5, 0.5])
            };
            let rot = euler_yxz_deg_to_quat(wt.rotation_deg);
            let pos = Vec3::from_array(wt.position);
            let sc = Vec3::from_array(wt.scale);
            for &x in &[lmin[0], lmax[0]] {
                for &y in &[lmin[1], lmax[1]] {
                    for &z in &[lmin[2], lmax[2]] {
                        let corner = pos + rot * (sc * Vec3::new(x, y, z));
                        bmin = bmin.min(corner);
                        bmax = bmax.max(corner);
                    }
                }
            }
        }

        if bmin.x.is_finite() && bmax.x.is_finite() {
            return Some((bmin.to_array(), bmax.to_array()));
        }

        let wt = self.ui.scene.world_transform(root_id);
        let p = Vec3::from_array(wt.position);
        let half = Vec3::new(
            (wt.scale[0].abs() * 0.5).max(0.5),
            (wt.scale[1].abs() * 0.5).max(0.5),
            (wt.scale[2].abs() * 0.5).max(0.5),
        );
        Some(((p - half).to_array(), (p + half).to_array()))
    }

    fn sync_gizmo_selection_state(&self, params: &mut LiveSceneParams) {
        let hide_gizmo = self.ui.playtest_running || self.ui.game_mode_active;
        let movable_ids = if hide_gizmo {
            Vec::new()
        } else {
            self.top_level_selected_movable_ids()
        };
        params.gizmo_mode = if hide_gizmo || movable_ids.is_empty() {
            0
        } else {
            self.ui.gizmo_mode.as_u32()
        };
        params.snap_enabled = self.ui.snap_enabled;
        params.selected_node_id = if hide_gizmo || movable_ids.is_empty() {
            None
        } else {
            movable_ids.first().map(|&id| id as u64)
        };
        params.selected_origin = if movable_ids.is_empty() {
            None
        } else {
            let mut sum = [0.0_f32; 3];
            for &id in &movable_ids {
                let wp = self.node_gizmo_world_origin(id);
                sum[0] += wp[0];
                sum[1] += wp[1];
                sum[2] += wp[2];
            }
            let inv = 1.0 / movable_ids.len() as f32;
            Some([sum[0] * inv, sum[1] * inv, sum[2] * inv])
        };
        params.gizmo_rotation_deg = if self.ui.gizmo_space_local && movable_ids.len() == 1 {
            self.ui.scene.world_transform(movable_ids[0]).rotation_deg
        } else {
            [0.0, 0.0, 0.0]
        };
    }

    fn clear_playtest_runtime_state(&mut self, scene: &mut super::SharedEditorScene) {
        self.stop_audio_requested = true;
        self.playtest_pointers.clear();
        self.playtest_keys_held.clear();
        self.playtest_anim_player_id = None;
        self.ui.animator.playing = false;
        self.particle_sim.clear();
        self.ui.joystick_axis = [0.0, 0.0];
        self.ui.pressed_ui_buttons.clear();
        self.ui.runtime_joystick_axes.clear();
        self.ui.runtime_button_states.clear();
        self.ui.playtest_touches.clear();
        self.ui.playtest_touch_events.clear();
        self.ui.playtest_touch_captures.clear();
        self.ui.playtest_touch_prev_pos.clear();
        self.ui.playtest_2d_elapsed = 0.0;
        scene.parent_map.clear();
        scene.params.particles.clear();
        scene.input_x = 0.0;
        scene.input_y = 0.0;
        scene.input_pressed_mask = 0;
        scene.audio_listener_pose = None;
    }

    fn sync_scene_metadata_for_playtest(&mut self, scene: &mut super::SharedEditorScene) {
        self.ui.water_time_secs = self.elapsed_secs() as f32;
        self.ui.sync_to_live_params(&mut scene.params);
        self.sync_object_materials(&mut scene.params);
        self.sync_custom_meshes(&mut scene.params);
        self.sync_custom_mesh_bounds(&mut scene.custom_mesh_bounds);
        self.sync_collider_wireframes(&mut scene.params);
        scene.objects_in_world_space = true;
        scene.physics_gravity_y = self.ui.project_settings.gravity_y;
        scene.physics_solver_iterations = self.ui.project_settings.solver_iterations.max(1);
        scene.physics_fixed_timestep_hz = self.ui.project_settings.fixed_timestep_hz.max(15);
        scene.project_app_name = self.ui.project_settings.app_name.clone();
        scene.project_version_name = self.ui.project_settings.version_name.clone();
        scene.project_target_fps = self.ui.project_settings.target_fps.max(1);
        scene.project_window_width = self.ui.project_settings.window_width.max(320);
        scene.project_window_height = self.ui.project_settings.window_height.max(240);
        scene.project_vsync = self.ui.project_settings.vsync;
        scene.project_gi_quality = self.ui.project_settings.gi_quality.clone();
        for bus in &self.ui.project_settings.audio_buses {
            let key = bus.name.trim().to_ascii_lowercase();
            if !key.is_empty() {
                let vol = if bus.muted { 0.0 } else { bus.volume.clamp(0.0, 2.0) };
                scene.audio_bus_volumes.insert(key, vol);
            }
        }
        scene.physics_configs.clear();
        scene.non_mesh_physics_transforms.clear();
        scene.parent_map.clear();
        scene.camera_nodes.clear();
        scene.trigger_zones.clear();
        scene.audio_sources.clear();
        scene.node_scripts.clear();
        scene.node_metadata.clear();
        scene.joints.clear();
        scene.water_volumes.clear();
        scene.navmeshes.clear();
        scene.project_action_bindings = self
            .ui
            .project_settings
            .input_map
            .iter()
            .map(|b| bbe_engine::playtest::ProjectActionBinding {
                name: b.name.clone(),
                keys: b.keys.clone(),
                gamepad_buttons: b.gamepad_buttons.clone(),
            })
            .collect();
        scene.wind_zones.clear();
        scene.nodes_2d.clear();
        scene.tilemaps_2d.clear();

        let model_mesh_paths: Vec<String> = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| self.ui.scene.is_effectively_visible(n.id))
            .filter_map(|n| n.mesh.mesh_path.clone())
            .collect();
        for mp in model_mesh_paths {
            let _ = self.ensure_collider_cache(&mp);
        }

        let active_proj_for_scripts = self.ui.active_project.clone();
        for node in &self.ui.scene.nodes {
            let nid = node.id as u64;
            scene.node_metadata.push((nid, node.name.clone(), node.parent_id.map(u64::from)));
            if let Some(pid) = node.parent_id {
                scene.set_node_parent(nid, Some(pid as u64));
            }
            let resolved_script = if !node.script_source.trim().is_empty() {
                Some(node.script_source.clone())
            } else if let (Some(proj), Some(rel)) = (active_proj_for_scripts.as_deref(), node.script_path.as_deref()) {
                self.ui.storage.read_project_script(proj, rel).filter(|s| !s.trim().is_empty())
            } else {
                None
            };
            if let Some(src_raw) = resolved_script {
                let prop_pairs: Vec<(String, String)> = node
                    .custom_properties
                    .iter()
                    .map(|(k, v)| (k.clone(), v.clone()))
                    .collect();
                let src = bbe_bb::apply_editable_script_var_overrides(&src_raw, &prop_pairs);
                if node.kind == NodeKind::Script {
                    if self.ui.scene.is_effectively_visible(node.id) {
                        let target_id = node.parent_id.map(u64::from).unwrap_or(nid);
                        scene.node_scripts.push((target_id, src));
                    }
                } else {
                    scene.node_scripts.push((nid, src));
                }
            }
            if (node.has_character_body || node.kind == NodeKind::CharacterBody3D)
                && self.ui.scene.is_effectively_visible(node.id)
            {
                let wt = self.ui.scene.world_transform(node.id);
                if !node.kind.is_3d_mesh() {
                    scene.non_mesh_physics_transforms.insert(
                        nid,
                        (wt.position, wt.rotation_deg, wt.scale),
                    );
                }
                let cb_shape = match node.character_body.collider_shape {
                    bbe_editor_ui::CharacterColliderShape::Capsule => 0u8,
                    bbe_editor_ui::CharacterColliderShape::Sphere => 1u8,
                    bbe_editor_ui::CharacterColliderShape::Cylinder => 2u8,
                };
                scene.set_node_physics_config(
                    nid,
                    bbe_engine::playtest::PhysicsBodyConfig {
                        enabled: true,
                        is_static: false,
                        body_type: 2,
                        mass: 70.0,
                        gravity_scale: node.character_body.gravity_scale,
                        collision_layer: node.collider.collision_layer,
                        collision_mask: node.collider.collision_mask
                            & self
                                .ui
                                .project_settings
                                .collision_matrix_mask_for_layer(node.collider.collision_layer),
                        is_character_body: true,
                        character_shape: cb_shape,
                        character_radius: node.character_body.capsule_radius,
                        character_height: node.character_body.capsule_height,
                        character_offset: node.character_body.collider_offset,
                        character_slope_limit_deg: node.character_body.max_slope_deg,
                        character_step_height: node.character_body.step_height,
                        character_snap_distance: if node.character_body.ground_snap { 0.25 } else { 0.0 },
                        character_skin_width: 0.02,
                        character_push_force: node.character_body.push_force,
                        ..Default::default()
                    },
                );
            } else if !node.kind.is_3d_mesh()
                && !node.kind.is_2d()
                && !node.kind.is_ui_node()
                && node.kind != NodeKind::TriggerZone
                && (node.physics.enabled || node.collider.enabled)
                && self.ui.scene.is_effectively_visible(node.id)
                && !self.has_ancestor_with_enabled_model_collider(node.id)
                && !self.has_character_body_ancestor(node.id)
            {
                let body_type = if !node.physics.enabled {
                    1u8
                } else {
                    match node.physics.body_type {
                        BodyType3D::Dynamic => {
                            if node.physics.is_static {
                                1u8
                            } else {
                                0u8
                            }
                        }
                        BodyType3D::Static => 1u8,
                        BodyType3D::Kinematic => 2u8,
                    }
                };
                let is_static = body_type == 1;
                let root_wt = self.ui.scene.world_transform(node.id);
                let (collider_shape, model_collider) = if node.collider.enabled
                    && node.collider.shape == ColliderShapeKind::Model
                {
                    let root_q = euler_yxz_deg_to_quat(root_wt.rotation_deg);
                    let inv_root_q = root_q.conjugate();
                    let rsx = if root_wt.scale[0].abs() > 1e-5 { root_wt.scale[0] } else { 1.0 };
                    let rsy = if root_wt.scale[1].abs() > 1e-5 { root_wt.scale[1] } else { 1.0 };
                    let rsz = if root_wt.scale[2].abs() > 1e-5 { root_wt.scale[2] } else { 1.0 };
                    let mut children = Vec::new();
                    for mid in self.ui.scene.descendant_mesh_ids(node.id) {
                        if !self.ui.scene.is_effectively_visible(mid) {
                            continue;
                        }
                        let Some(mnode) = self.ui.scene.node_by_id(mid) else {
                            continue;
                        };
                        let Some(mp) = mnode.mesh.mesh_path.as_deref() else {
                            continue;
                        };
                        let Some(cc) = self
                            .loaded_custom_meshes
                            .get(mp)
                            .and_then(|c| c.collider_cache.as_ref())
                        else {
                            continue;
                        };
                        let cwt = self.ui.scene.world_transform(mid);
                        let world_diff =
                            Vec3::from_array(cwt.position) - Vec3::from_array(root_wt.position);
                        let unrot = inv_root_q * world_diff;
                        let local_pos = [unrot.x / rsx, unrot.y / rsy, unrot.z / rsz];
                        let local_q =
                            (inv_root_q * euler_yxz_deg_to_quat(cwt.rotation_deg)).normalize();
                        let local_rot_deg = quat_to_euler_yxz_deg(local_q);
                        let local_scale = [
                            cwt.scale[0] / rsx,
                            cwt.scale[1] / rsy,
                            cwt.scale[2] / rsz,
                        ];
                        children.push(ChildColliderPayload {
                            local_pos,
                            local_rot_deg,
                            local_scale,
                            static_trimesh: Some(Arc::clone(&cc.static_trimesh)),
                            dynamic_hull: Some(Arc::clone(&cc.dynamic_hull)),
                        });
                    }
                    if children.is_empty() {
                        (1u8, None)
                    } else {
                        (8u8, Some(ModelColliderPayload::Compound(children)))
                    }
                } else {
                    let shape = match node.collider.shape {
                        ColliderShapeKind::None => {
                            if !node.collider.enabled { 255u8 } else { 0u8 }
                        }
                        ColliderShapeKind::Box => 1u8,
                        ColliderShapeKind::Sphere => 2u8,
                        ColliderShapeKind::Capsule => 3u8,
                        ColliderShapeKind::Cylinder => 4u8,
                        ColliderShapeKind::Plane => 7u8,
                        ColliderShapeKind::Model => 8u8,
                    };
                    (shape, None)
                };
                scene.non_mesh_physics_transforms.insert(
                    nid,
                    (root_wt.position, root_wt.rotation_deg, root_wt.scale),
                );
                scene.set_node_physics_config(
                    nid,
                    bbe_engine::playtest::PhysicsBodyConfig {
                        shape_kind: 0,
                        enabled: true,
                        is_static,
                        body_type,
                        mass: node.physics.mass,
                        restitution: node.physics.restitution,
                        gravity_scale: node.physics.gravity_scale,
                        friction: node.collider.friction,
                        linear_damping: node.physics.linear_damping,
                        angular_damping: node.physics.angular_damping,
                        ccd_enabled: node.physics.ccd_enabled || self.ui.project_settings.ccd_default,
                        lock_rotation: node.physics.lock_rotation,
                        freeze_position: node.physics.freeze_position,
                        freeze_rotation: node.physics.freeze_rotation,
                        can_sleep: node.physics.can_sleep,
                        dominance_group: node.physics.dominance_group,
                        initial_linear_velocity: node.physics.initial_linear_velocity,
                        initial_angular_velocity: node.physics.initial_angular_velocity,
                        collider_enabled: node.collider.enabled,
                        collider_shape,
                        collider_size: node.collider.size,
                        collider_radius: node.collider.radius,
                        collider_height: node.collider.height,
                        collider_offset: node.collider.offset,
                        collision_layer: node.collider.collision_layer,
                        collision_mask: node.collider.collision_mask
                            & self
                                .ui
                                .project_settings
                                .collision_matrix_mask_for_layer(node.collider.collision_layer),
                        trimesh_data: None,
                        model_collider,
                        is_sensor: node.collider.is_trigger,
                        ..Default::default()
                    },
                );
            } else if node.kind.is_3d_mesh()
                && self.ui.scene.is_effectively_visible(node.id)
                && (node.physics.enabled || node.collider.enabled)
                && !self.has_ancestor_with_enabled_model_collider(node.id)
                && !self.has_character_body_ancestor(node.id)
            {
                let body_type = if !node.physics.enabled {
                    1u8
                } else {
                    match node.physics.body_type {
                        BodyType3D::Dynamic => {
                            if node.physics.is_static {
                                1u8
                            } else {
                                0u8
                            }
                        }
                        BodyType3D::Static => 1u8,
                        BodyType3D::Kinematic => 2u8,
                    }
                };
                let is_static = body_type == 1;
                let (collider_shape, model_collider) = match node.collider.shape {
                    ColliderShapeKind::None => {
                        let s = if !node.collider.enabled { 255u8 } else { 0u8 };
                        (s, None)
                    }
                    ColliderShapeKind::Box => (1u8, None),
                    ColliderShapeKind::Sphere => (2u8, None),
                    ColliderShapeKind::Capsule => (3u8, None),
                    ColliderShapeKind::Cylinder => (4u8, None),
                    ColliderShapeKind::Plane => (7u8, None),
                    ColliderShapeKind::Model => {
                        let payload = node
                            .mesh
                            .mesh_path
                            .as_deref()
                            .and_then(|p| self.loaded_custom_meshes.get(p))
                            .and_then(|c| c.collider_cache.as_ref())
                            .map(|cc| {
                                if is_static {
                                    ModelColliderPayload::TriMesh(Arc::clone(&cc.static_trimesh))
                                } else {
                                    ModelColliderPayload::ConvexHull(Arc::clone(&cc.dynamic_hull))
                                }
                            });
                        (8u8, payload)
                    }
                };
                scene.set_node_physics_config(
                    nid,
                    bbe_engine::playtest::PhysicsBodyConfig {
                        shape_kind: 0,
                        enabled: true,
                        is_static,
                        body_type,
                        mass: node.physics.mass,
                        restitution: node.physics.restitution,
                        gravity_scale: node.physics.gravity_scale,
                        friction: node.collider.friction,
                        linear_damping: node.physics.linear_damping,
                        angular_damping: node.physics.angular_damping,
                        ccd_enabled: node.physics.ccd_enabled || self.ui.project_settings.ccd_default,
                        lock_rotation: node.physics.lock_rotation,
                        freeze_position: node.physics.freeze_position,
                        freeze_rotation: node.physics.freeze_rotation,
                        can_sleep: node.physics.can_sleep,
                        dominance_group: node.physics.dominance_group,
                        initial_linear_velocity: node.physics.initial_linear_velocity,
                        initial_angular_velocity: node.physics.initial_angular_velocity,
                        collider_enabled: node.collider.enabled,
                        collider_shape,
                        collider_size: node.collider.size,
                        collider_radius: node.collider.radius,
                        collider_height: node.collider.height,
                        collider_offset: node.collider.offset,
                        collision_layer: node.collider.collision_layer,
                        collision_mask: node.collider.collision_mask
                            & self
                                .ui
                                .project_settings
                                .collision_matrix_mask_for_layer(node.collider.collision_layer),
                        trimesh_data: None,
                        model_collider,
                        is_sensor: node.collider.is_trigger,
                        ..Default::default()
                    },
                );
            }
            match node.kind {
                NodeKind::Camera => {
                    let wt = self.ui.scene.world_transform(node.id);
                    scene.upsert_camera_node(super::CameraNodeConfig {
                        node_id: nid,
                        position: wt.position,
                        rotation_deg: wt.rotation_deg,
                        fov_deg: node.camera.fov_deg,
                        near_clip: node.camera.near_clip,
                        far_clip: node.camera.far_clip,
                        cull_mask: node.camera.cull_mask,
                        orthographic: node.camera.orthographic,
                        ortho_size: node.camera.ortho_size,
                        clear_color: node.camera.clear_color,
                        priority: node.camera.priority,
                        is_main: node.camera.is_active,
                        enabled: self.ui.scene.is_effectively_visible(node.id),
                    });
                }
                NodeKind::TriggerZone => {
                    let wt = self.ui.scene.world_transform(node.id);
                    scene.upsert_trigger_zone(TriggerZoneConfig {
                        node_id: nid,
                        position: wt.position,
                        rotation_deg: wt.rotation_deg,
                        scale: wt.scale,
                        half_extents: node.trigger.half_extents,
                        one_shot: node.trigger.one_shot,
                        enabled: self.ui.scene.is_effectively_visible(node.id)
                            && node.trigger.enabled,
                        collision_layer: node.collider.collision_layer,
                        collision_mask: node.collider.collision_mask
                            & self
                                .ui
                                .project_settings
                                .collision_matrix_mask_for_layer(node.collider.collision_layer),
                        ..TriggerZoneConfig::default()
                    });
                }
                NodeKind::Joint3D => {
                    if self.ui.scene.is_effectively_visible(node.id) {
                        if let (Some(pid), Some(cid)) = (node.parent_id, node.joint.connected_node_id) {
                            let kind_code = match node.joint.joint_kind {
                                bbe_editor_ui::Joint3DKind::Fixed => 0u8,
                                bbe_editor_ui::Joint3DKind::Hinge => 1u8,
                                bbe_editor_ui::Joint3DKind::Ball => 2u8,
                                bbe_editor_ui::Joint3DKind::Slider => 3u8,
                                bbe_editor_ui::Joint3DKind::Spring => 4u8,
                            };
                            scene.joints.push(bbe_engine::playtest::JointSceneConfig {
                                node_a: u64::from(pid),
                                node_b: u64::from(cid),
                                kind: kind_code,
                                anchor_a: node.transform.position,
                                anchor_b: [0.0, 0.0, 0.0],
                                axis: node.joint.axis,
                                limits_enabled: node.joint.use_limits,
                                min_limit: node.joint.lower_limit,
                                max_limit: node.joint.upper_limit,
                                stiffness: node.joint.stiffness,
                                damping: node.joint.damping,
                                rest_length: 1.0,
                                breakable: node.joint.breakable,
                                break_force: node.joint.break_force,
                            });
                        }
                    }
                }
                NodeKind::Spline3D => {
                    if self.ui.scene.is_effectively_visible(node.id)
                        && node.spline.generate_collider
                    {
                        let (mesh, _, _) =
                            bbe_editor_ui::spline::build_spline_cpu_mesh(&node.spline);
                        if !mesh.positions.is_empty() && mesh.indices.len() >= 3 {
                            let tris: Vec<[u32; 3]> = mesh
                                .indices
                                .chunks_exact(3)
                                .map(|c| [c[0], c[1], c[2]])
                                .collect();
                            scene.set_node_physics_config(
                                nid,
                                bbe_engine::playtest::PhysicsBodyConfig {
                                    shape_kind: 0,
                                    enabled: true,
                                    is_static: true,
                                    body_type: 1,
                                    friction: 0.72,
                                    restitution: 0.08,
                                    collider_enabled: true,
                                    collider_shape: 8,
                                    collision_layer: 1,
                                    collision_mask: u32::MAX,
                                    model_collider: Some(ModelColliderPayload::TriMesh(Arc::new((
                                        mesh.positions,
                                        tris,
                                    )))),
                                    ..Default::default()
                                },
                            );
                        }
                    }
                }
                NodeKind::NavigationRegion3D => {
                    if node.visible {
                        if let Some(nm) = bbe_editor_ui::navmesh_ui::bake_scene_navmesh(&self.ui.scene, node.id) {
                            scene.navmeshes.push(nm);
                        }
                    }
                }
                NodeKind::WaterVolume3D => {
                    if self.ui.scene.is_effectively_visible(node.id) {
                        let wt = self.ui.scene.world_transform(node.id);
                        scene.water_volumes.push(bbe_engine::playtest::WaterVolumeConfig {
                            node_id: nid,
                            position: wt.position,
                            half_extents: [
                                (node.water_volume.size[0] * wt.scale[0] * 0.5).abs().max(0.1),
                                (node.water_volume.size[1] * wt.scale[1] * 0.5).abs().max(0.1),
                                (node.water_volume.size[2] * wt.scale[2] * 0.5).abs().max(0.1),
                            ],
                            density: node.water_volume.buoyancy_density.max(0.1),
                            drag: node.water_volume.drag.max(0.0),
                        });
                    }
                }
                NodeKind::WindZone3D => {
                    if node.wind_zone.affects_physics && self.ui.scene.is_effectively_visible(node.id) {
                        let wt = self.ui.scene.world_transform(node.id);
                        let rot = euler_yxz_deg_to_quat(wt.rotation_deg);
                        let inv_rot = rot.inverse();
                        let local_dir = Vec3::from_array(node.wind_zone.direction)
                            .try_normalize()
                            .unwrap_or(Vec3::X);
                        let world_dir = (rot * local_dir).try_normalize().unwrap_or(Vec3::X);
                        scene.wind_zones.push(bbe_engine::playtest::WindZoneConfig {
                            node_id: nid,
                            position: wt.position,
                            direction: world_dir.to_array(),
                            inv_rotation: [inv_rot.x, inv_rot.y, inv_rot.z, inv_rot.w],
                            box_half_extents: [
                                (wt.scale[0].abs() * node.wind_zone.radius.clamp(3.0, 32.0) * 0.5).max(3.0),
                                (wt.scale[1].abs() * node.wind_zone.radius.clamp(3.0, 32.0) * 0.5).max(3.0),
                                (wt.scale[2].abs() * node.wind_zone.radius.clamp(3.0, 32.0) * 0.5).max(3.0),
                            ],
                            box_range: node.wind_zone.box_range,
                            strength: node.wind_zone.strength,
                            turbulence: node.wind_zone.turbulence.clamp(0.0, 5.0),
                            gust_frequency: node.wind_zone.gust_frequency.clamp(0.0, 10.0),
                            radius: node.wind_zone.radius.max(0.1),
                            is_radial: !node.wind_zone.directional,
                        });
                    }
                }
                NodeKind::AudioListener3D => {
                    if node.audio_listener.active && self.ui.scene.is_effectively_visible(node.id) {
                        let wt = self.ui.scene.world_transform(node.id);
                        let q = euler_yxz_deg_to_quat(wt.rotation_deg);
                        let fwd = (q * Vec3::NEG_Z).try_normalize().unwrap_or(Vec3::NEG_Z);
                        scene.audio_listener_pose = Some((wt.position, fwd.to_array()));
                    }
                }
                NodeKind::AudioSource => {
                    let wt = self.ui.scene.world_transform(node.id);
                    let mut has_native_clip = false;
                    let clip_trim = node.audio.clip_name.trim();
                    if !clip_trim.is_empty() {
                        let mut candidates: Vec<std::path::PathBuf> = Vec::new();
                        if let Some(proj_name) = self.ui.active_project.as_deref() {
                            let proj_root = self.ui.storage.project_dir(proj_name);
                            candidates.push(proj_root.join(clip_trim));
                            candidates.push(proj_root.join("assets").join(clip_trim));
                            candidates.push(proj_root.join("audio").join(clip_trim));
                        }
                        let direct = std::path::PathBuf::from(clip_trim);
                        if direct.is_absolute() {
                            candidates.push(direct);
                        }
                        for cand in candidates {
                            if let Ok(bytes) = std::fs::read(&cand) {
                                let is_ogg = cand
                                    .extension()
                                    .and_then(|e| e.to_str())
                                    .map(|e| e.eq_ignore_ascii_case("ogg"))
                                    .unwrap_or(false);
                                if crate::audio_bridge::load_native_clip(nid as u32, &bytes, is_ogg) {
                                    has_native_clip = true;
                                    break;
                                }
                            }
                        }
                    }
                    scene.upsert_audio_source(
                        nid,
                        super::AudioSourceConfig {
                            volume: node.audio.volume,
                            pitch: node.audio.pitch,
                            looping: node.audio.looping,
                            play_on_start: node.audio.play_on_start,
                            enabled: self.ui.scene.is_effectively_visible(node.id),
                            position: wt.position,
                            spatial: node.audio.spatial,
                            min_distance: node.audio.min_distance,
                            max_distance: node.audio.max_distance,
                            rolloff_mode: node.audio.rolloff_mode,
                            spatial_blend: node.audio.spatial_blend,
                            has_native_clip,
                        },
                    );
                }
                NodeKind::Sprite2D | NodeKind::Camera2D => {
                    scene.upsert_node_2d(
                        nid,
                        node.node_2d.position[0],
                        node.node_2d.position[1],
                        node.node_2d.rotation_deg,
                        node.visible,
                        node.node_2d.size[0] * 0.5,
                        node.node_2d.size[1] * 0.5,
                    );
                    scene.set_node_2d_physics(
                        nid,
                        node.node_2d.physics_enabled,
                        node.node_2d.is_static,
                        node.node_2d.gravity_scale,
                        0.2,
                        false,
                    );
                }
                NodeKind::Tilemap2D => {
                    let mut flat = Vec::with_capacity(node.tilemap_2d.cells.len() * 2);
                    for &(c, r) in &node.tilemap_2d.cells {
                        flat.push(c);
                        flat.push(r);
                    }
                    scene.upsert_tilemap_2d(
                        nid,
                        node.tilemap_2d.origin[0],
                        node.tilemap_2d.origin[1],
                        node.tilemap_2d.tile_size,
                        node.tilemap_2d.collision_enabled,
                        &flat,
                    );
                }
                _ => {}
            }
        }
    }

    fn apply_studio_actions(
        &mut self,
        scene: &mut super::SharedEditorScene,
        actions: Vec<StudioAction>,
    ) {
        if self.ui.gizmo_drag_start.is_none() {
            let ended_targets: Vec<u32> = if scene.drag.is_some() {
                self.multi_drag_targets.iter().map(|t| t.node_id).collect()
            } else {
                Vec::new()
            };
            self.gizmo_drag_tried = false;
            self.gizmo_drag_undo_pushed = false;
            self.multi_drag_targets.clear();
            if scene.drag.is_some() {
                scene.end_drag();
                for nid in ended_targets {
                    if self.ui.animator.ik_enabled {
                        if let Some((root_id, mid_id)) = self.resolve_bone_ik_chain(nid) {
                            let _ = bbe_editor_ui::capture_auto_keyframe_for_node(&mut self.ui, root_id);
                            let _ = bbe_editor_ui::capture_auto_keyframe_for_node(&mut self.ui, mid_id);
                        }
                    }
                    let _ = bbe_editor_ui::capture_auto_keyframe_for_node(&mut self.ui, nid);
                }
            }
        }

        for action in actions {
            match action {
                StudioAction::OrbitCamera(dx, dy) => {
                    let sens = self.ui.settings.orbit_sensitivity.clamp(0.25, 4.0);
                    let y_sign = if self.ui.settings.invert_orbit_y { -1.0 } else { 1.0 };
                    if self.ui.editor_joystick_active {
                        self.fps_look_drag_active = true;
                    }
                    Self::rotate_editor_camera(
                        &mut scene.params,
                        dx * sens,
                        dy * sens * y_sign,
                        self.ui.camera_locked_to_selection,
                    );
                }
                StudioAction::PanCamera(dx, dy) => {
                    let sens = self.ui.settings.pan_sensitivity.clamp(0.25, 4.0);
                    if self.ui.camera_locked_to_selection {
                        self.ui.camera_locked_to_selection = false;
                        scene.params.set_camera_lock(false, None);
                        bbe_editor_ui::viewport::set_camera_focus_lock(&self.egui_ctx, false);
                    }
                    scene.params.pan_camera(dx * sens, dy * sens);
                }
                StudioAction::ZoomCamera(dz) => {
                    let sens = self.ui.settings.zoom_sensitivity.clamp(0.25, 4.0);
                    let adjusted_sf = (-dz * sens * 0.25).exp().clamp(0.1, 10.0);
                    scene.params.zoom_infinite(adjusted_sf);
                }
                StudioAction::SnapCameraView(yaw, pitch) => {
                    let clamped_pitch = pitch.clamp(-1.553, 1.553);
                    if self.ui.settings.smooth_camera_focus {
                        scene.params.focus_yaw_goal = Some(yaw);
                        scene.params.focus_pitch_goal = Some(clamped_pitch);
                    } else {
                        scene.params.camera_yaw = yaw;
                        scene.params.camera_pitch = clamped_pitch;
                        scene.params.focus_yaw_goal = None;
                        scene.params.focus_pitch_goal = None;
                    }
                }
                StudioAction::FocusNode(node_id) => {
                    if self.ui.playtest_running {
                        continue;
                    }
                    if self.ui.workspace_mode == WorkspaceMode::Mode2D {
                        let selected = self.ui.scene.effective_selected_ids();
                        let target_ids: Vec<u32> = if selected.len() > 1 {
                            selected
                        } else {
                            vec![node_id]
                        };
                        let mut bounds: Option<([f32; 2], [f32; 2])> = None;
                        for id in target_ids {
                            if let Some(node) = self.ui.scene.node_by_id(id) {
                                Self::accumulate_2d_node_bounds(node, &mut bounds);
                            }
                        }
                        if bounds.is_some() {
                            self.apply_2d_focus_bounds(bounds);
                        }
                        continue;
                    }
                    if let Some((center, radius)) = self
                        .ui
                        .compute_focus_bounds(Some(node_id), &scene.custom_mesh_bounds)
                    {
                        let center_v = Vec3::from_array(center);
                        if !center_v.is_finite() || !radius.is_finite() {
                            continue;
                        }
                        let radius = radius.max(0.1);
                        let aspect = self.viewport_aspect();
                        let dist = scene.params.framing_distance_for_radius(radius, aspect);
                        if self.ui.settings.smooth_camera_focus {
                            scene.params.focus_target_goal = Some(center);
                            scene.params.focus_distance_goal = Some(dist);
                        } else {
                            scene.params.camera_target = center;
                            scene.params.camera_dist = dist;
                            scene.params.focus_target_goal = None;
                            scene.params.focus_distance_goal = None;
                        }
                    }
                }
                StudioAction::FrameAll => {
                    if self.ui.playtest_running {
                        continue;
                    }
                    if self.ui.workspace_mode == WorkspaceMode::Mode2D {
                        let mut bounds: Option<([f32; 2], [f32; 2])> = None;
                        for node in &self.ui.scene.nodes {
                            if self.ui.scene.is_effectively_visible(node.id) && node.kind.is_2d() {
                                Self::accumulate_2d_node_bounds(node, &mut bounds);
                            }
                        }
                        self.apply_2d_focus_bounds(bounds);
                        continue;
                    }
                    let mut bounds: Option<(Vec3, Vec3)> = None;
                    for node in &self.ui.scene.nodes {
                        if !self.ui.scene.is_effectively_visible(node.id)
                            || matches!(
                                node.kind,
                                NodeKind::Environment
                                    | NodeKind::Script
                                        | NodeKind::SunLight
                                    | NodeKind::DirectionalLight
                                    | NodeKind::AnimationPlayer
                            )
                                        || node.kind.is_2d()
                        {
                            continue;
                        }
                        self.accumulate_leaf_node_bounds(
                            node.id,
                            &scene.custom_mesh_bounds,
                            &mut bounds,
                        );
                    }
                    let aspect = self.viewport_aspect();
                    let (center, dist) = match bounds {
                        Some((bmin, bmax)) if bmin.is_finite() && bmax.is_finite() => {
                            let c = (bmin + bmax) * 0.5;
                            let radius = ((bmax - bmin).length() * 0.5).max(0.25);
                            if c.is_finite() && radius.is_finite() {
                                (
                                    c.to_array(),
                                    scene.params.framing_distance_for_radius(radius, aspect),
                                )
                            } else {
                                (
                                    [0.0, 0.75, 0.0],
                                    scene.params.framing_distance_for_radius(2.5, aspect),
                                )
                            }
                        }
                        _ => (
                            [0.0, 0.75, 0.0],
                            scene.params.framing_distance_for_radius(2.5, aspect),
                        ),
                    };
                    if self.ui.settings.smooth_camera_focus {
                        scene.params.focus_target_goal = Some(center);
                        scene.params.focus_distance_goal = Some(dist);
                    } else {
                        scene.params.camera_target = center;
                        scene.params.camera_dist = dist;
                        scene.params.focus_target_goal = None;
                        scene.params.focus_distance_goal = None;
                    }
                }
                StudioAction::ElevateCamera(dy) => {
                    let sens = self.ui.settings.pan_sensitivity.clamp(0.25, 4.0);
                    scene.params.camera_target[1] += dy * sens;
                    scene.params.focus_target_goal = None;
                    if self.ui.camera_locked_to_selection {
                        self.ui.camera_locked_to_selection = false;
                        scene.params.set_camera_lock(false, None);
                        bbe_editor_ui::viewport::set_camera_focus_lock(&self.egui_ctx, false);
                    }
                }
                StudioAction::StepPlaytestFrame => {
                    if self.ui.playtest_running && self.ui.playtest_paused {
                        let step_dt = 1.0 / (self.ui.project_settings.fixed_timestep_hz.max(15) as f32);
                        self.step_playtest_with_anim(scene, step_dt, true);
                        self.apply_playtest_outputs(scene);
                    }
                }
                StudioAction::TapPick3D(nx, ny) => {
                    if self.suppress_next_tap_pick {
                        continue;
                    }
                    let hit = scene.pick_node(nx, ny);
                    let new_sel = hit.map(|id| id as u32);
                    if self.ui.selected_node_id != new_sel {
                        self.ui.selected_node_id = new_sel;
                        self.ui.scene.select_node(new_sel);
                        self.ui.bump_scene_revision();
                    }
                    scene.params.selected_node_id = hit;
                }
                StudioAction::SurfaceDrag3D {
                    nx,
                    ny,
                    dx,
                    dy,
                    phase,
                } => {
                    self.handle_surface_drag(scene, nx, ny, dx, dy, phase);
                }
                StudioAction::DragGizmo3D {
                    start_nx,
                    start_ny,
                    end_nx,
                    end_ny,
                } => {
                    if scene.drag.is_none() && !self.gizmo_drag_tried {
                        self.gizmo_drag_tried = true;
                        self.gizmo_drag_undo_pushed = false;
                        let movable = self.top_level_selected_movable_ids();
                        if !movable.is_empty() && scene.start_drag(start_nx, start_ny) != 0 {
                            self.multi_drag_targets.clear();
                            for nid in &movable {
                                if let Some(node) = self.ui.scene.node_by_id(*nid) {
                                    let (p_rot, p_scale) = node
                                        .parent_id
                                        .map(|pid| {
                                            let pwt = self.ui.scene.world_transform(pid);
                                            (pwt.rotation_deg, pwt.scale)
                                        })
                                        .unwrap_or(([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
                                    self.multi_drag_targets.push(MultiDragTarget {
                                        node_id: *nid,
                                        start_local_pos: node.transform.position,
                                        start_local_rot: node.transform.rotation_deg,
                                        start_local_scale: node.transform.scale,
                                        parent_world_rot: p_rot,
                                        parent_world_scale: p_scale,
                                    });
                                }
                            }
                            if let (Some(first), Some(drag)) =
                                (self.multi_drag_targets.first(), scene.drag.as_mut())
                            {
                                drag.start_pos = first.start_local_pos;
                                drag.start_rot = first.start_local_rot;
                                drag.start_scale = first.start_local_scale;
                            }
                        }
                    }
                    if let Some(drag_ref) = scene.drag.as_ref() {
                        let axis = drag_ref.axis;
                        let mode = drag_ref.mode;
                        let start_ray = drag_ref.start_ray;
                        let start_origin = drag_ref.start_origin;
                        let gizmo_rot_deg = drag_ref.gizmo_rot_deg;
                        let curr_ray = scene.cast_ray(end_nx, end_ny);
                        let (new_world_pos, delta_rot_ref, scale_factor_ref) = drag_gizmo_oriented(
                            axis,
                            mode,
                            start_ray,
                            curr_ray,
                            start_origin,
                            start_origin,
                            [0.0, 0.0, 0.0],
                            [1.0, 1.0, 1.0],
                            gizmo_rot_deg,
                        );
                        let world_delta = [
                            new_world_pos[0] - start_origin[0],
                            new_world_pos[1] - start_origin[1],
                            new_world_pos[2] - start_origin[2],
                        ];
                        let snap_on = scene.params.snap_enabled;
                        let t_snap = self.ui.settings.translate_snap;
                        let r_snap = self.ui.settings.rotate_snap_deg;
                        let s_snap = self.ui.settings.scale_snap;
                        let mut pending_updates: Vec<(u32, [f32; 3], [f32; 3], [f32; 3])> =
                            Vec::with_capacity(self.multi_drag_targets.len());
                        for target in &self.multi_drag_targets {
                            let (target_world_delta, mut sc) =
                                if mode == GizmoMode::Scale && axis != bbe_engine::GizmoAxis::All {
                                    // Per-side independent scaling (Roblox Studio style):
                                    // evaluate against each target's start_local_scale so only the
                                    // dragged face moves and the opposite face remains locked.
                                    let (side_world_pos, _, side_scale) = drag_gizmo_oriented(
                                        axis,
                                        mode,
                                        start_ray,
                                        curr_ray,
                                        start_origin,
                                        start_origin,
                                        [0.0, 0.0, 0.0],
                                        target.start_local_scale,
                                        gizmo_rot_deg,
                                    );
                                    (
                                        [
                                            side_world_pos[0] - start_origin[0],
                                            side_world_pos[1] - start_origin[1],
                                            side_world_pos[2] - start_origin[2],
                                        ],
                                        side_scale,
                                    )
                                } else {
                                    (
                                        world_delta,
                                        [
                                            (target.start_local_scale[0] * scale_factor_ref[0])
                                                .max(0.05),
                                            (target.start_local_scale[1] * scale_factor_ref[1])
                                                .max(0.05),
                                            (target.start_local_scale[2] * scale_factor_ref[2])
                                                .max(0.05),
                                        ],
                                    )
                                };
                            let local_delta = world_delta_to_local(
                                target_world_delta,
                                target.parent_world_rot,
                                target.parent_world_scale,
                            );
                            let mut pos = [
                                target.start_local_pos[0] + local_delta[0],
                                target.start_local_pos[1] + local_delta[1],
                                target.start_local_pos[2] + local_delta[2],
                            ];
                            let mut rot = if mode == GizmoMode::Rotate {
                                let parent_world_q = euler_yxz_deg_to_quat(target.parent_world_rot);
                                let start_world_q = (parent_world_q
                                    * euler_yxz_deg_to_quat(target.start_local_rot))
                                .normalize();
                                let delta_q = euler_yxz_deg_to_quat(delta_rot_ref);
                                let new_local_q =
                                    (parent_world_q.conjugate() * delta_q * start_world_q)
                                        .normalize();
                                quat_to_euler_yxz_deg(new_local_q)
                            } else {
                                target.start_local_rot
                            };
                            if snap_on {
                                super::snap_active_component(
                                    mode,
                                    axis,
                                    &mut pos,
                                    &mut rot,
                                    &mut sc,
                                    t_snap,
                                    r_snap,
                                    s_snap,
                                );
                            }
                            let changed = self.ui.scene.node_by_id(target.node_id).is_some_and(|n| {
                                (n.transform.position[0] - pos[0]).abs() > 1e-6
                                    || (n.transform.position[1] - pos[1]).abs() > 1e-6
                                    || (n.transform.position[2] - pos[2]).abs() > 1e-6
                                    || (n.transform.rotation_deg[0] - rot[0]).abs() > 1e-6
                                    || (n.transform.rotation_deg[1] - rot[1]).abs() > 1e-6
                                    || (n.transform.rotation_deg[2] - rot[2]).abs() > 1e-6
                                    || (n.transform.scale[0] - sc[0]).abs() > 1e-6
                                    || (n.transform.scale[1] - sc[1]).abs() > 1e-6
                                    || (n.transform.scale[2] - sc[2]).abs() > 1e-6
                            });
                            if changed {
                                pending_updates.push((target.node_id, pos, rot, sc));
                            }
                        }
                        if !pending_updates.is_empty() {
                            if !self.gizmo_drag_undo_pushed {
                                self.ui.push_undo();
                                self.gizmo_drag_undo_pushed = true;
                            }
                            let ik_handled = mode == GizmoMode::Translate
                                && self.ui.animator.ik_enabled
                                && pending_updates.len() == 1
                                && self.apply_editor_two_bone_ik(
                                    pending_updates[0].0,
                                    bbe_core::Vec3::from_array(new_world_pos),
                                );
                            if !ik_handled {
                                for (nid, pos, rot, sc) in pending_updates {
                                    if let Some(node) = self.ui.scene.node_by_id_mut(nid) {
                                        node.transform.position = pos;
                                        node.transform.rotation_deg = rot;
                                        node.transform.scale = sc;
                                    }
                                }
                            }
                            self.ui.dirty = true;
                            self.ui.bump_scene_revision();
                        }
                    } else {
                        let sens = self.ui.settings.orbit_sensitivity.clamp(0.25, 4.0);
                        let y_sign = if self.ui.settings.invert_orbit_y { -1.0 } else { 1.0 };
                        let dx = -(end_nx - start_nx) * 3.0 * sens;
                        let dy = -(end_ny - start_ny) * 2.2 * sens * y_sign;
                        Self::rotate_editor_camera(
                            &mut scene.params,
                            dx,
                            dy,
                            self.ui.camera_locked_to_selection,
                        );
                    }
                }
                StudioAction::StartPlaytest => {
                    if !self.ui.scene.ui_only
                        && self.ui.workspace_mode == WorkspaceMode::Mode3D
                        && self.ui.scene.active_camera_3d().is_none()
                    {
                        self.ui.missing_camera_modal = true;
                        self.ui
                            .log_warn("Playtest requires a Camera3D node in the scene.");
                        self.ui.playtest_running = false;
                        self.ui.playtest_paused = false;
                        continue;
                    }
                    if let Some(focused_id) = self.egui_ctx.memory(|m| m.focused()) {
                        self.egui_ctx.memory_mut(|m| m.surrender_focus(focused_id));
                    }
                    self.wants_keyboard = false;
                    self.ui.script_editor_focused = false;
                    self.ui.shader_editor_focused = false;
                    self.clear_playtest_runtime_state(scene);
                    self.snapshot_playtest_editor_state();
                    self.sync_scene_metadata_for_playtest(scene);
                    let script = self.ui.scene.main_script.clone();
                    let msg = scene.set_playtest_mode(true, &script);
                    if !msg.starts_with("OK:") {
                        self.ui.log_error(msg);
                        self.ui.playtest_running = false;
                        self.ui.playtest_paused = false;
                        self.cached_render_params_valid = false;
                        self.clear_playtest_runtime_state(scene);
                        self.restore_playtest_editor_state();
                    } else {
                        if let (Some(proj), Some(session)) = (
                            self.ui.active_project.as_deref(),
                            scene.playtest.as_mut(),
                        ) {
                            session.set_user_data_dir(
                                self.ui.storage.project_dir(proj).join("user_data"),
                            );
                        }
                        for node in &self.ui.scene.nodes {
                            if node.kind.is_ui_node() {
                                scene.sync_ui_control_state(
                                    u64::from(node.id),
                                    node.ui.progress,
                                    node.ui.checked,
                                );
                            }
                        }
                        scene.params.active_camera_override = self.ui.active_camera_3d().map(|cam| {
                            let wt = self.ui.scene.world_transform(cam.id);
                            let clear_color = if cam.camera.clear_color != [0.08, 0.10, 0.14] {
                                Some(cam.camera.clear_color)
                            } else {
                                None
                            };
                            bbe_renderer::PlaytestCameraOverride {
                                position: wt.position,
                                rotation_deg: wt.rotation_deg,
                                fov_deg: cam.camera.fov_deg,
                                near_clip: cam.camera.near_clip,
                                far_clip: cam.camera.far_clip,
                                cull_mask: cam.camera.cull_mask,
                                orthographic: cam.camera.orthographic,
                                ortho_size: cam.camera.ortho_size,
                                clear_color,
                            }
                        });
                        self.cached_render_params_valid = false;
                        self.last_synced_revision = self.ui.scene_revision;
                        self.last_frame = Instant::now();
                        self.last_frame_time_nanos = 0;
                    }
                }
                StudioAction::PausePlaytest => {
                    scene.set_playtest_paused(self.ui.playtest_paused);
                }
                StudioAction::StopPlaytest => {
                    let _ = scene.set_playtest_mode(false, "");
                    self.clear_playtest_runtime_state(scene);
                    self.restore_playtest_editor_state();
                    self.cached_render_params_valid = false;
                    self.last_synced_revision = self.ui.scene_revision;
                }
                StudioAction::UiJoystick { node_id, x, y } => {
                    scene.dispatch_ui_joystick(u64::from(node_id), x, y);
                }
                StudioAction::UiButton { node_id, pressed, clicked } => {
                    scene.dispatch_ui_button(u64::from(node_id), pressed, clicked);
                }
                StudioAction::UiSliderChanged { node_id, value } => {
                    scene.dispatch_ui_slider(u64::from(node_id), value);
                }
                StudioAction::UiToggleChanged { node_id, checked } => {
                    scene.dispatch_ui_toggle(u64::from(node_id), checked);
                }
                StudioAction::UiTouch { node_id, phase, x, y, dx, dy } => {
                    scene.dispatch_ui_touch(u64::from(node_id), phase, x, y, dx, dy);
                }
                StudioAction::DismissImportProgress => {
                    self.ui.import_progress = None;
                    super::clear_import_progress_bridge();
                    self.last_import_progress_version = super::import_progress_version();
                }
                StudioAction::ExportBbpak {
                    app_name,
                    package_id,
                    out_path,
                } => {
                    if let Some(parent) = out_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let export_proj_name = self.ui.active_project.clone().or_else(|| {
                        out_path
                            .parent()
                            .and_then(|p| p.file_name())
                            .and_then(|n| n.to_str())
                            .map(|s| s.to_string())
                    });
                    let saved_scene = if self.ui.active_project.is_none() {
                        export_proj_name.as_deref().and_then(|proj| {
                            let scenes = self.ui.storage.list_scenes(proj);
                            let first_scene = scenes
                                .first()
                                .cloned()
                                .unwrap_or_else(|| "MainScene".to_owned());
                            self.ui
                                .storage
                                .load_scene(proj, &first_scene)
                                .ok()
                                .map(|doc| std::mem::replace(&mut self.ui.scene, doc))
                        })
                    } else {
                        None
                    };
                    self.ui.water_time_secs = self.elapsed_secs() as f32;
        self.ui.sync_to_live_params(&mut scene.params);
                    self.sync_object_materials(&mut scene.params);
                    let full_scene_json = self.ui.scene.to_json_pretty()
                        .unwrap_or_else(|_| scene.serialize_scene_json());
                    let mut extra_assets: Vec<ExtraPakAsset> = Vec::new();
                    if let Some(proj_name) = export_proj_name.as_deref() {
                        let proj_root = self.ui.storage.project_dir(proj_name);
                        if let Ok(fm) = ProjectFileManager::new(proj_root.clone()) {
                            for rel in fm.list_all_meshes() {
                                if let Ok(bytes) = std::fs::read(proj_root.join(&rel)) {
                                    extra_assets.push(ExtraPakAsset {
                                        path: rel,
                                        kind: AssetKind::Mesh,
                                        bytes,
                                    });
                                }
                            }
                            for rel in fm.list_all_textures() {
                                if let Ok(bytes) = std::fs::read(proj_root.join(&rel)) {
                                    extra_assets.push(ExtraPakAsset {
                                        path: rel,
                                        kind: AssetKind::Texture,
                                        bytes,
                                    });
                                }
                            }
                            for rel in fm.list_all_audio() {
                                if let Ok(bytes) = std::fs::read(proj_root.join(&rel)) {
                                    extra_assets.push(ExtraPakAsset {
                                        path: rel,
                                        kind: AssetKind::Audio,
                                        bytes,
                                    });
                                }
                            }
                        }
                        for scene_name in self.ui.storage.list_scenes(proj_name) {
                            let spath = proj_root.join("scenes").join(format!("{scene_name}.json"));
                            if let Ok(bytes) = std::fs::read(&spath) {
                                extra_assets.push(ExtraPakAsset {
                                    path: format!("scenes/{scene_name}.json"),
                                    kind: AssetKind::Script,
                                    bytes,
                                });
                            }
                        }
                    }
                    self.ui.sync_active_script_to_disk_and_nodes();
                    let active_proj = self.ui.active_project.clone();
                    for node in &self.ui.scene.nodes {
                        let resolved_src = if !node.script_source.trim().is_empty() {
                            Some(node.script_source.clone())
                        } else if let (Some(proj), Some(rel)) = (active_proj.as_deref(), node.script_path.as_deref()) {
                            self.ui.storage.read_project_script(proj, rel)
                        } else {
                            None
                        };
                        if let Some(src) = resolved_src {
                            if !src.trim().is_empty() {
                                extra_assets.push(ExtraPakAsset {
                                    path: format!("scripts/node_{}.bb", node.id),
                                    kind: AssetKind::Script,
                                    bytes: src.into_bytes(),
                                });
                            }
                        }
                    }
                    if let Ok(settings_json) = serde_json::to_vec_pretty(&self.ui.project_settings) {
                        extra_assets.push(ExtraPakAsset {
                            path: "project.json".to_string(),
                            kind: AssetKind::Script,
                            bytes: settings_json,
                        });
                    }
                    if let Some(proj_name) = self.ui.active_project.as_deref() {
                        let proj_root = self.ui.storage.project_dir(proj_name);
                        collect_project_scripts_into_extra_assets(&proj_root, &mut extra_assets);
                    }
                    let out_str = out_path.to_string_lossy().to_string();
                    let options = ExportManifestOptions {
                        orientation: Some(self.ui.project_settings.orientation.clone()),
                        renderer_preference: Some(
                            self.ui.project_settings.renderer_preference.clone(),
                        ),
                        target_fps: Some(self.ui.project_settings.target_fps),
                    };
                    let msg = scene.export_project_pak_with_options(
                        &app_name,
                        &package_id,
                        &out_str,
                        &full_scene_json,
                        &self.ui.scene.main_script,
                        &extra_assets,
                        &options,
                    );
                    if let Some(orig_scene) = saved_scene {
                        self.ui.scene = orig_scene;
                    }
                    if msg.starts_with("OK:") {
                        self.ui.log_info(format!("Exported {out_str}: {msg}"));
                    } else {
                        self.ui.log_error(msg);
                    }
                }
                StudioAction::ExportGame {
                    target,
                    app_name,
                    package_id,
                    version_code,
                    version_name,
                    permissions,
                    use_gradle,
                    template_path,
                    out_path,
                } => {
                    // 1. Pack the active project into a temporary .bbpak (or direct output for BbpakArchive)
                    if let Some(parent) = out_path.parent() {
                        let _ = std::fs::create_dir_all(parent);
                    }
                    let pak_tmp_path = if target == bbe_editor_ui::ExportGameTarget::BbpakArchive {
                        out_path.clone()
                    } else {
                        out_path.with_extension("bbpak.tmp")
                    };
                    let pak_tmp_str = pak_tmp_path.to_string_lossy().to_string();
                    self.ui.water_time_secs = self.elapsed_secs() as f32;
                    self.ui.sync_to_live_params(&mut scene.params);
                    self.sync_object_materials(&mut scene.params);
                    let full_scene_json = self
                        .ui
                        .scene
                        .to_json_pretty()
                        .unwrap_or_else(|_| scene.serialize_scene_json());
                    let mut extra_assets: Vec<ExtraPakAsset> = Vec::new();
                    let active_proj = self.ui.active_project.clone();
                    if let Some(proj_name) = active_proj.as_deref() {
                        let proj_root = self.ui.storage.project_dir(proj_name);
                        if let Ok(fm) = ProjectFileManager::new(proj_root.clone()) {
                            for rel in fm.list_all_meshes() {
                                if let Ok(bytes) = std::fs::read(proj_root.join(&rel)) {
                                    extra_assets.push(ExtraPakAsset {
                                        path: rel,
                                        kind: AssetKind::Mesh,
                                        bytes,
                                    });
                                }
                            }
                            for rel in fm.list_all_textures() {
                                if let Ok(bytes) = std::fs::read(proj_root.join(&rel)) {
                                    extra_assets.push(ExtraPakAsset {
                                        path: rel,
                                        kind: AssetKind::Texture,
                                        bytes,
                                    });
                                }
                            }
                            for rel in fm.list_all_audio() {
                                if let Ok(bytes) = std::fs::read(proj_root.join(&rel)) {
                                    extra_assets.push(ExtraPakAsset {
                                        path: rel,
                                        kind: AssetKind::Audio,
                                        bytes,
                                    });
                                }
                            }
                        }
                        for scene_name in self.ui.storage.list_scenes(proj_name) {
                            let spath = proj_root
                                .join("scenes")
                                .join(format!("{scene_name}.json"));
                            if let Ok(bytes) = std::fs::read(&spath) {
                                extra_assets.push(ExtraPakAsset {
                                    path: format!("scenes/{scene_name}.json"),
                                    kind: AssetKind::Script,
                                    bytes,
                                });
                            }
                        }
                    }
                    self.ui.sync_active_script_to_disk_and_nodes();
                    for node in &self.ui.scene.nodes {
                        let resolved = if !node.script_source.trim().is_empty() {
                            Some(node.script_source.clone())
                        } else if let (Some(proj), Some(rel)) =
                            (active_proj.as_deref(), node.script_path.as_deref())
                        {
                            self.ui
                                .storage
                                .read_project_script(proj, rel)
                                .filter(|src| !src.trim().is_empty())
                        } else {
                            None
                        };
                        if let Some(src) = resolved {
                            extra_assets.push(ExtraPakAsset {
                                path: format!("scripts/node_{}.bb", node.id),
                                kind: bbe_assets::AssetKind::Script,
                                bytes: src.into_bytes(),
                            });
                        }
                    }
                    if let Ok(settings_json) = serde_json::to_vec_pretty(&self.ui.project_settings) {
                        extra_assets.push(ExtraPakAsset {
                            path: "project.json".to_string(),
                            kind: AssetKind::Script,
                            bytes: settings_json,
                        });
                    }
                    if let Some(proj_name) = active_proj.as_deref() {
                        let proj_root = self.ui.storage.project_dir(proj_name);
                        collect_project_scripts_into_extra_assets(&proj_root, &mut extra_assets);
                    }
                    let options = ExportManifestOptions {
                        orientation: Some(self.ui.project_settings.orientation.clone()),
                        renderer_preference: Some(
                            self.ui.project_settings.renderer_preference.clone(),
                        ),
                        target_fps: Some(self.ui.project_settings.target_fps),
                    };
                    let pak_msg = scene.export_project_pak_with_options(
                        &app_name,
                        &package_id,
                        &pak_tmp_str,
                        &full_scene_json,
                        &self.ui.scene.main_script,
                        &extra_assets,
                        &options,
                    );
                    if !pak_msg.starts_with("OK:") {
                        self.ui.export_in_progress = false;
                        self.ui.export_last_status = Some(Err(pak_msg.clone()));
                        self.ui.log_error(pak_msg);
                        continue;
                    }

                    if target == bbe_editor_ui::ExportGameTarget::BbpakArchive {
                        let ok = format!("Exported .bbpak to {}", out_path.display());
                        self.ui.export_in_progress = false;
                        self.ui.export_last_status = Some(Ok(ok.clone()));
                        self.ui.export_last_apk_path = None;
                        self.ui.log_info(ok);
                        continue;
                    }

                    let pak_bytes = match std::fs::read(&pak_tmp_path) {
                        Ok(b) => b,
                        Err(e) => {
                            let err = format!("failed to read packed .bbpak: {e}");
                            self.ui.export_last_status = Some(Err(err.clone()));
                            self.ui.log_error(err);
                            continue;
                        }
                    };
                    let _ = std::fs::remove_file(&pak_tmp_path);

                    let resolved_custom_icon = {
                        let proj_root = active_proj
                            .as_deref()
                            .map(|n| self.ui.storage.project_dir(n));
                        let raw = self.ui.project_settings.custom_icon_path.trim();
                        if !raw.is_empty() {
                            let p = std::path::PathBuf::from(raw);
                            let full = if p.is_absolute() {
                                p
                            } else if let Some(ref root) = proj_root {
                                root.join(p)
                            } else {
                                p
                            };
                            Some(full.to_string_lossy().into_owned())
                        } else {
                            proj_root
                                .map(|root| root.join("icon.png"))
                                .filter(|p| p.is_file())
                                .map(|p| p.to_string_lossy().into_owned())
                        }
                    };
                    let spec = ExportBuildSpec {
                        app_name: app_name.clone(),
                        package_id: package_id.clone(),
                        version_code,
                        version_name: version_name.clone(),
                        permissions,
                        orientation: self.ui.project_settings.orientation.clone(),
                        renderer_preference: self.ui.project_settings.renderer_preference.clone(),
                        target_fps: self.ui.project_settings.target_fps,
                        use_gradle,
                        custom_icon_path: resolved_custom_icon,
                    };

                    let vault_dir = scene
                        .signing_key_vault_dir
                        .clone()
                        .unwrap_or_else(default_external_key_vault_dir);
                    self.ui.signing_key_vault_dir = Some(vault_dir.clone());

                    let res = match target {
                        bbe_editor_ui::ExportGameTarget::AndroidApk => {
                            if use_gradle {
                                export_android_gradle_project(&pak_bytes, &spec, &out_path)
                            } else {
                                let templates_dir = self.ui.storage.templates_dir();
                                let _ = bbe_engine::game_export::install_bundled_templates(&templates_dir);
                                if let Some(self_apk) = &scene.android_template_apk_path {
                                    let _ = bbe_engine::game_export::extract_android_assets_from_apk(
                                        self_apk,
                                        &templates_dir,
                                    );
                                }
                                let effective_tpl = if template_path.is_file() {
                                    template_path.clone()
                                } else if templates_dir.join("bbe-android-template.apk").is_file() {
                                    templates_dir.join("bbe-android-template.apk")
                                } else if let Some(self_apk) = &scene.android_template_apk_path {
                                    self_apk.clone()
                                } else {
                                    template_path.clone()
                                };
                                let signing = self.ui.project_settings.export_signing.trim();
                                if signing.eq_ignore_ascii_case("keystore") {
                                    let keystore = {
                                        let p = self.ui.project_settings.keystore_path.trim();
                                        if p.is_empty() {
                                            None
                                        } else {
                                            Some(std::path::PathBuf::from(p))
                                        }
                                    };
                                    let alias = {
                                        let a = self.ui.project_settings.keystore_alias.trim();
                                        if a.is_empty() {
                                            None
                                        } else {
                                            Some(a.to_string())
                                        }
                                    };
                                    bbe_engine::game_export::sign_with_user_keystore(
                                        &effective_tpl,
                                        &pak_bytes,
                                        &spec,
                                        &out_path,
                                        keystore.as_deref(),
                                        alias.as_deref(),
                                    )
                                } else if signing.eq_ignore_ascii_case("project") {
                                    export_android_apk_from_template_signed(
                                        &effective_tpl,
                                        &pak_bytes,
                                        &spec,
                                        &out_path,
                                        &vault_dir,
                                        true,
                                    )
                                } else {
                                    let debug_vault = vault_dir.join("debug");
                                    export_android_apk_from_template_signed_as(
                                        &effective_tpl,
                                        &pak_bytes,
                                        &spec,
                                        &out_path,
                                        &debug_vault,
                                        true,
                                        "com.bludosdev.bbe.debug",
                                        "BBE Debug",
                                        Some("bbe-debug-export"),
                                    )
                                }
                            }
                        }
                        bbe_editor_ui::ExportGameTarget::WindowsExe => {
                            let staging = if out_path
                                .extension()
                                .and_then(|e| e.to_str())
                                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                            {
                                out_path.with_extension("win64")
                            } else {
                                out_path.clone()
                            };
                            match export_windows_bundle_from_template(
                                &template_path,
                                &pak_bytes,
                                &spec,
                                &staging,
                            ) {
                                Ok(mut report) => {
                                    let zip_path = if out_path
                                        .extension()
                                        .and_then(|e| e.to_str())
                                        .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
                                    {
                                        out_path.clone()
                                    } else {
                                        std::path::PathBuf::from(format!("{}.zip", staging.display()))
                                    };
                                    match zip_directory(&staging, &zip_path) {
                                        Ok(()) => {
                                            report.output_path = zip_path;
                                            Ok(report)
                                        }
                                        Err(err) => Err(err),
                                    }
                                }
                                Err(err) => Err(err),
                            }
                        }
                        bbe_editor_ui::ExportGameTarget::LinuxTarGz => {
                            let staging = if out_path.to_string_lossy().ends_with(".tar.gz") {
                                let stem = out_path
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .unwrap_or("game.tar.gz")
                                    .trim_end_matches(".tar.gz");
                                out_path
                                    .parent()
                                    .unwrap_or_else(|| std::path::Path::new("."))
                                    .join(stem)
                            } else {
                                out_path.clone()
                            };
                            match export_linux_bundle_from_template(
                                &template_path,
                                &pak_bytes,
                                &spec,
                                &staging,
                            ) {
                                Ok(mut report) => {
                                    let tar_path = if out_path.to_string_lossy().ends_with(".tar.gz") {
                                        out_path.clone()
                                    } else {
                                        std::path::PathBuf::from(format!("{}.tar.gz", staging.display()))
                                    };
                                    match tar_gz_directory(&staging, &tar_path) {
                                        Ok(()) => {
                                            report.output_path = tar_path;
                                            Ok(report)
                                        }
                                        Err(err) => Err(err),
                                    }
                                }
                                Err(err) => Err(err),
                            }
                        }
                        bbe_editor_ui::ExportGameTarget::BbpakArchive => unreachable!(),
                    };

                    self.ui.export_in_progress = false;
                    match res {
                        Ok(rep) => {
                            let kb = (rep.total_bytes + 1023) / 1024;
                            let ok = if let Some(fp) = &rep.signing_fingerprint {
                                format!(
                                    "Signed APK export complete ({kb} KB · APK Sig v2 verified · SHA-256 {}) -> {}",
                                    &fp[..fp.len().min(23)],
                                    rep.output_path.display()
                                )
                            } else {
                                format!(
                                    "Export complete ({kb} KB) -> {}",
                                    rep.output_path.display()
                                )
                            };
                            if target == bbe_editor_ui::ExportGameTarget::AndroidApk && !use_gradle {
                                self.ui.export_last_apk_path = Some(rep.output_path.clone());
                                if let Some(vault_file) = &rep.signing_key_vault_path {
                                    scene.pending_key_mirror_path = Some(vault_file.clone());
                                }
                                self.ui.signing_key_checked_pkg = spec.package_id.clone();
                                self.ui.signing_key_info =
                                    inspect_project_key(&vault_dir, &spec.package_id);
                            } else {
                                self.ui.export_last_apk_path = None;
                            }
                            self.ui.export_last_status = Some(Ok(ok.clone()));
                            self.ui.log_info(ok);
                        }
                        Err(err) => {
                            self.ui.export_last_apk_path = None;
                            self.ui.export_last_status = Some(Err(err.clone()));
                            self.ui.log_error(format!("Export failed: {err}"));
                        }
                    }
                }
                StudioAction::RotateSigningKey { package_id, app_name } => {
                    let vault_dir = scene
                        .signing_key_vault_dir
                        .clone()
                        .unwrap_or_else(default_external_key_vault_dir);
                    self.ui.signing_key_vault_dir = Some(vault_dir.clone());
                    match rotate_project_signing_key(&vault_dir, &package_id, &app_name, None, true) {
                        Ok(key) => {
                            scene.pending_key_mirror_path =
                                Some(key.info.vault_file_path.clone());
                            let msg = format!(
                                "Generated unique encrypted signing key for {} (SHA-256 {}) saved outside app data at {}",
                                key.info.package_id,
                                &key.info.sha256_fingerprint[..key.info.sha256_fingerprint.len().min(23)],
                                key.info.vault_file_path
                            );
                            self.ui.signing_key_checked_pkg = package_id;
                            self.ui.signing_key_info = Some(key.info.clone());
                            self.ui.export_last_status = Some(Ok(msg.clone()));
                            self.ui.log_info(msg);
                        }
                        Err(err) => {
                            self.ui.export_last_status = Some(Err(err.clone()));
                            self.ui.log_error(format!("Signing key generation failed: {err}"));
                        }
                    }
                }
                StudioAction::InstallExportedApk { apk_path } => {
                    let path_str = apk_path.to_string_lossy().to_string();
                    scene.pending_apk_install_path = Some(path_str.clone());
                    self.ui.log_info(format!("Launching Android APK installer for {path_str}"));
                }
                StudioAction::McpSetEnabled(enabled) => {
                    let vault_dir = scene
                        .signing_key_vault_dir
                        .clone()
                        .unwrap_or_else(default_external_key_vault_dir);
                    if let Some(mut id) = self.mcp_identity.clone() {
                        id.enabled = enabled;
                        if let Ok(path) = bbe_engine::mcp::save_device_identity(&vault_dir, &id) {
                            id.vault_file_path = path.to_string_lossy().to_string();
                            scene.pending_key_mirror_path = Some(id.vault_file_path.clone());
                        }
                        self.mcp_identity = Some(id.clone());
                        self.ui.mcp_identity = Some(id.clone());
                        if enabled {
                            if self.mcp_server.is_none() {
                                match bbe_engine::mcp::McpServerHandle::start(id.clone()) {
                                    Ok(handle) => {
                                        self.ui.mcp_stats = handle.stats();
                                        self.mcp_server = Some(handle);
                                        self.ui.mcp_status_notice =
                                            Some("MCP server started.".to_string());
                                    }
                                    Err(err) => {
                                        self.ui.mcp_stats.last_error = Some(err);
                                    }
                                }
                            }
                        } else {
                            if let Some(srv) = self.mcp_server.take() {
                                srv.stop();
                            }
                            self.ui.mcp_stats.running = false;
                            self.ui.mcp_stats.relay_connected = false;
                            self.ui.mcp_status_notice = Some("MCP server stopped.".to_string());
                        }
                    }
                }
                StudioAction::McpSavePublicUrl(public_url) => {
                    let vault_dir = scene
                        .signing_key_vault_dir
                        .clone()
                        .unwrap_or_else(default_external_key_vault_dir);
                    if let Some(mut id) = self.mcp_identity.clone() {
                        let normalized = bbe_engine::mcp::normalize_public_base_url(&public_url);
                        id.public_url = normalized.clone();
                        if let Ok(path) = bbe_engine::mcp::save_device_identity(&vault_dir, &id) {
                            id.vault_file_path = path.to_string_lossy().to_string();
                            scene.pending_key_mirror_path = Some(id.vault_file_path.clone());
                        }
                        if let Some(srv) = &self.mcp_server {
                            srv.update_identity(id.clone());
                        }
                        self.ui.mcp_public_url_buf = normalized.clone();
                        self.mcp_identity = Some(id.clone());
                        self.ui.mcp_identity = Some(id);
                        self.ui.mcp_status_notice = Some(if normalized.is_empty() {
                            "Cleared public HTTPS link.".to_string()
                        } else {
                            format!("Attached {normalized}")
                        });
                    }
                }
                StudioAction::McpSaveRelayUrl(relay_url) => {
                    let vault_dir = scene
                        .signing_key_vault_dir
                        .clone()
                        .unwrap_or_else(default_external_key_vault_dir);
                    if let Some(mut id) = self.mcp_identity.clone() {
                        id.relay_base_url = bbe_engine::mcp::normalize_public_base_url(&relay_url);
                        if let Ok(path) = bbe_engine::mcp::save_device_identity(&vault_dir, &id) {
                            id.vault_file_path = path.to_string_lossy().to_string();
                            scene.pending_key_mirror_path = Some(id.vault_file_path.clone());
                        }
                        if let Some(srv) = &self.mcp_server {
                            srv.update_identity(id.clone());
                        }
                        self.mcp_identity = Some(id.clone());
                        self.ui.mcp_identity = Some(id);
                        self.ui.mcp_status_notice = Some(if relay_url.trim().is_empty() {
                            "Cleared relay URL — using direct local/LAN MCP link.".to_string()
                        } else {
                            "Saved self-hosted relay URL (zero Cloudflare).".to_string()
                        });
                    }
                }
                StudioAction::McpRotateToken => {
                    let vault_dir = scene
                        .signing_key_vault_dir
                        .clone()
                        .unwrap_or_else(default_external_key_vault_dir);
                    if let Some(mut id) = self.mcp_identity.clone() {
                        match bbe_engine::mcp::rotate_device_token(&vault_dir, &mut id) {
                            Ok(path) => {
                                id.vault_file_path = path.to_string_lossy().to_string();
                                scene.pending_key_mirror_path = Some(id.vault_file_path.clone());
                                if let Some(srv) = &self.mcp_server {
                                    srv.update_identity(id.clone());
                                }
                                self.mcp_identity = Some(id.clone());
                                self.ui.mcp_identity = Some(id);
                                self.ui.mcp_status_notice = Some(
                                    "Rotated secret token (permanent Device ID preserved)."
                                        .to_string(),
                                );
                            }
                            Err(err) => {
                                self.ui.mcp_stats.last_error = Some(err);
                            }
                        }
                    }
                }
            }
        }
    }

    fn boot_standalone_game_from_bbpak(
        &mut self,
        scene: &mut super::SharedEditorScene,
        pak_path: &std::path::Path,
    ) -> Result<(), String> {
        let bytes = std::fs::read(pak_path)
            .map_err(|e| format!("Failed to read standalone game.bbpak: {e}"))?;
        let archive = bbe_assets::BbpakArchive::from_bytes(&bytes)
            .map_err(|e| format!("Invalid game.bbpak archive: {e}"))?;

        let runtime_proj_name = "_StandaloneGame";
        let proj_dir = self.ui.storage.project_dir(runtime_proj_name);
        std::fs::create_dir_all(&proj_dir)
            .map_err(|e| format!("Failed to create standalone runtime dir: {e}"))?;

        let mut scene_json_opt: Option<String> = None;
        let mut main_script_opt: Option<String> = None;
        let mut project_settings_opt: Option<bbe_editor_ui::ProjectSettings> = None;
        for entry in archive.entries() {
            let clean = entry.name.trim_start_matches('/');
            if clean.is_empty() || clean.contains("..") {
                continue;
            }
            let dest = proj_dir.join(clean);
            if let Some(parent) = dest.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&dest, entry.data);
            if clean == "scenes/main.bbscene" {
                scene_json_opt = std::str::from_utf8(entry.data).ok().map(|s| s.to_string());
            } else if clean == "scripts/main.bb" {
                main_script_opt = std::str::from_utf8(entry.data).ok().map(|s| s.to_string());
            } else if clean == "project.json" {
                if let Ok(text) = std::str::from_utf8(entry.data) {
                    if let Ok(ps) = serde_json::from_str::<bbe_editor_ui::ProjectSettings>(text) {
                        project_settings_opt = Some(ps);
                    }
                }
            }
        }

        if let Some(ps) = project_settings_opt {
            self.ui.project_settings = ps;
        }

        let scene_json = scene_json_opt
            .ok_or_else(|| "game.bbpak missing scenes/main.bbscene".to_string())?;
        let mut main_doc: bbe_editor_ui::SceneDocument = serde_json::from_str(&scene_json)
            .map_err(|e| format!("Failed to parse scenes/main.bbscene: {e}"))?;
        if let Some(script) = main_script_opt {
            if !script.trim().is_empty() {
                main_doc.main_script = script;
            }
        }
        // Ensure the main scene is also addressable by name (e.g. from a splash scene calling load_scene_name).
        let main_named_path = proj_dir
            .join("scenes")
            .join(format!("{}.json", main_doc.name));
        if !main_named_path.is_file() {
            if let Some(parent) = main_named_path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            if let Ok(pretty) = main_doc.to_json_pretty() {
                let _ = std::fs::write(&main_named_path, pretty);
            }
        }

        let mut doc = main_doc;
        let splash_raw = self
            .ui
            .project_settings
            .splash_scene
            .trim()
            .trim_end_matches(".json")
            .trim_end_matches(".scene")
            .to_string();
        if !splash_raw.is_empty() {
            let splash_path = proj_dir.join("scenes").join(format!("{splash_raw}.json"));
            if let Ok(splash_text) = std::fs::read_to_string(&splash_path) {
                if let Ok(mut splash_doc) =
                    serde_json::from_str::<bbe_editor_ui::SceneDocument>(&splash_text)
                {
                    // Developer-managed splash scenes always run UI + .bb scripts only (no 3D pass).
                    splash_doc.ui_only = true;
                    doc = splash_doc;
                }
            }
        }

        if !doc.ui_only && doc.active_camera_3d().is_none() {
            let cam_id = doc.add_node(NodeKind::Camera, None);
            if let Some(cam) = doc.node_by_id_mut(cam_id) {
                cam.transform.position = [0.0, 2.5, 7.0];
                cam.camera.is_active = true;
            }
        }
        self.ui.active_project = Some(runtime_proj_name.to_string());
        self.ensure_file_manager();
        self.ui.active_scene_name = doc.name.clone();
        self.ui.scene = doc;
        self.ui.standalone_game_mode = true;
        self.ui.workspace_mode = WorkspaceMode::Mode3D;
        self.ui.game_mode_active = true;
        self.ui.playtest_window_mode = bbe_editor_ui::PlaytestWindowMode::Fullscreen;
        self.ui.playtest_running = true;
        self.ui.playtest_paused = false;
        self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
        self.apply_studio_actions(scene, vec![StudioAction::StartPlaytest]);
        Ok(())
    }

    fn ensure_mcp_initialized(&mut self, scene: &mut super::SharedEditorScene) {
        if self.mcp_initialized {
            if let Some(srv) = &self.mcp_server {
                self.ui.mcp_stats = srv.stats();
            }
            return;
        }
        self.mcp_initialized = true;
        let vault_dir = scene
            .signing_key_vault_dir
            .clone()
            .unwrap_or_else(default_external_key_vault_dir);
        match bbe_engine::mcp::load_or_create_device_identity(&vault_dir) {
            Ok(id) => {
                if !id.vault_file_path.is_empty() {
                    scene.pending_key_mirror_path = Some(id.vault_file_path.clone());
                }
                self.ui.mcp_public_url_buf = id.public_url.clone();
                self.ui.mcp_relay_url_buf = id.relay_base_url.clone();
                self.ui.mcp_identity = Some(id.clone());
                self.mcp_identity = Some(id.clone());
                if id.enabled {
                    match bbe_engine::mcp::McpServerHandle::start(id) {
                        Ok(handle) => {
                            self.ui.mcp_stats = handle.stats();
                            self.mcp_server = Some(handle);
                        }
                        Err(err) => {
                            self.ui.mcp_stats.last_error = Some(err);
                        }
                    }
                }
            }
            Err(err) => {
                self.ui.mcp_stats.last_error = Some(err);
            }
        }
    }

    fn drain_mcp_requests(&mut self, scene: &mut super::SharedEditorScene) {
        const MAX_MCP_TOOLS_PER_FRAME: usize = 2;
        const MAX_MCP_BUDGET: std::time::Duration = std::time::Duration::from_millis(6);

        let mut pending = Vec::new();
        if let Some(srv) = &self.mcp_server {
            while pending.len() < MAX_MCP_TOOLS_PER_FRAME {
                match srv.rx.try_recv() {
                    Ok(req) => pending.push(req),
                    Err(_) => break,
                }
            }
            let key = srv.stats_snapshot_key();
            if !pending.is_empty() || key != self.mcp_last_stats_key || self.ui.mcp_modal_open {
                self.ui.mcp_stats = srv.stats();
                self.mcp_last_stats_key = key;
            }
        }
        if pending.is_empty() {
            return;
        }
        let started = std::time::Instant::now();
        for (idx, req) in pending.into_iter().enumerate() {
            let result = self.execute_mcp_tool(scene, &req.tool_name, &req.arguments);
            let _ = req.reply_tx.send(result);
            if idx + 1 < MAX_MCP_TOOLS_PER_FRAME && started.elapsed() >= MAX_MCP_BUDGET {
                break;
            }
        }
        if let Some(srv) = &self.mcp_server {
            self.ui.mcp_stats = srv.stats();
            self.mcp_last_stats_key = srv.stats_snapshot_key();
        }
    }

    fn active_project_root(&self) -> Result<PathBuf, String> {
        let project = self
            .ui
            .active_project
            .as_deref()
            .ok_or_else(|| "No active project is currently open.".to_string())?;
        Ok(self.ui.storage.project_dir(project))
    }

    fn safe_project_file_path(&self, rel: &str) -> Result<PathBuf, String> {
        let root = self.active_project_root()?;
        let trimmed = rel.trim().trim_start_matches('/');
        if trimmed.is_empty() {
            return Err("Path must not be empty.".to_string());
        }
        let rel_path = std::path::Path::new(trimmed);
        for comp in rel_path.components() {
            if matches!(
                comp,
                std::path::Component::ParentDir
                    | std::path::Component::RootDir
                    | std::path::Component::Prefix(_)
            ) {
                return Err(format!("Unsafe relative path rejected: {rel}"));
            }
        }
        Ok(root.join(rel_path))
    }

    fn execute_mcp_tool(
        &mut self,
        scene: &mut super::SharedEditorScene,
        tool_name: &str,
        args: &serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        use serde_json::json;

        match tool_name {
            "get_engine_status" => {
                let lan_ip = if self.ui.mcp_stats.lan_ip.is_empty() {
                    "127.0.0.1".to_string()
                } else {
                    self.ui.mcp_stats.lan_ip.clone()
                };
                let permanent_url = self.mcp_identity.as_ref().map(|id| {
                    let mut eff = id.clone();
                    if self.ui.mcp_stats.bound_port != 0 {
                        eff.port = self.ui.mcp_stats.bound_port;
                    }
                    eff.primary_permanent_url(&lan_ip)
                });
                let device_id = self.mcp_identity.as_ref().map(|i| i.device_id.clone());
                Ok(json!({
                    "engine": "BludosBittenEngine",
                    "backend": super::active_backend_label(),
                    "fps": self.displayed_fps,
                    "active_project": self.ui.active_project,
                    "active_scene": self.ui.active_scene_name,
                    "dirty": self.ui.dirty,
                    "node_count": self.ui.scene.nodes.len(),
                    "selected_node_id": self.ui.selected_node_id,
                    "workspace_mode": format!("{:?}", self.ui.workspace_mode),
                    "game_mode_active": self.ui.game_mode_active,
                    "playtest_running": self.ui.playtest_running,
                    "playtest_paused": self.ui.playtest_paused,
                    "scene_revision": self.ui.scene_revision,
                    "mcp_device_id": device_id,
                    "mcp_permanent_url": permanent_url,
                }))
            }
            "list_projects" => {
                let projects = self.ui.storage.list_projects();
                Ok(json!({
                    "projects": projects,
                    "active_project": self.ui.active_project,
                }))
            }
            "list_project_files" => {
                let root = self.active_project_root()?;
                let mut files = Vec::new();
                collect_project_files_recursive(&root, &root, &mut files);
                Ok(json!({
                    "project": self.ui.active_project,
                    "root": root.to_string_lossy(),
                    "files": files,
                }))
            }
            "read_project_file" => {
                let rel = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required argument `path`".to_string())?;
                let full = self.safe_project_file_path(rel)?;
                let content = std::fs::read_to_string(&full)
                    .map_err(|e| format!("Failed to read `{rel}`: {e}"))?;
                Ok(json!({
                    "path": rel,
                    "bytes": content.len(),
                    "content": content,
                }))
            }
            "write_project_file" => {
                let rel = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required argument `path`".to_string())?;
                let content = args
                    .get("content")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required argument `content`".to_string())?;
                let full = self.safe_project_file_path(rel)?;
                if let Some(parent) = full.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Failed to create parent dir for `{rel}`: {e}"))?;
                }
                std::fs::write(&full, content.as_bytes())
                    .map_err(|e| format!("Failed to write `{rel}`: {e}"))?;
                if rel == "scripts/main.bb" || rel == "main.bb" {
                    self.ui.scene.main_script = content.to_string();
                }
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({
                    "written": true,
                    "path": rel,
                    "bytes": content.len(),
                }))
            }
            "delete_project_file" => {
                let rel = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required argument `path`".to_string())?;
                let full = self.safe_project_file_path(rel)?;
                std::fs::remove_file(&full)
                    .map_err(|e| format!("Failed to delete `{rel}`: {e}"))?;
                Ok(json!({ "deleted": true, "path": rel }))
            }
            "verify_project_files" => {
                let root = self.active_project_root()?;
                let mut files = Vec::new();
                collect_project_files_recursive(&root, &root, &mut files);
                let mut script_reports = Vec::new();
                let mut total_errors = 0usize;

                // 1. Compile & typecheck every .bb file on disk
                for f in &files {
                    let rel = f["path"].as_str().unwrap_or("");
                    if rel.ends_with(".bb") {
                        let full = root.join(rel);
                        if let Ok(src) = std::fs::read_to_string(&full) {
                            let diags = compile_bb_diagnostics_json(&src);
                            let err_count = diags
                                .iter()
                                .filter(|d| d["severity"].as_str() != Some("warning"))
                                .count();
                            total_errors += err_count;
                            script_reports.push(json!({
                                "path": rel,
                                "ok": err_count == 0,
                                "diagnostics": diags,
                            }));
                        }
                    }
                }
                // 2. Also compile inline main_script and inline node scripts
                if !self.ui.scene.main_script.trim().is_empty() {
                    let diags = compile_bb_diagnostics_json(&self.ui.scene.main_script);
                    let err_count = diags
                        .iter()
                        .filter(|d| d["severity"].as_str() != Some("warning"))
                        .count();
                    total_errors += err_count;
                    script_reports.push(json!({
                        "path": "<scene.main_script>",
                        "ok": err_count == 0,
                        "diagnostics": diags,
                    }));
                }
                for n in &self.ui.scene.nodes {
                    if !n.script_source.trim().is_empty() {
                        let diags = compile_bb_diagnostics_json(&n.script_source);
                        let err_count = diags
                            .iter()
                            .filter(|d| d["severity"].as_str() != Some("warning"))
                            .count();
                        total_errors += err_count;
                        script_reports.push(json!({
                            "path": format!("<node:{}:{}>", n.id, n.name),
                            "ok": err_count == 0,
                            "diagnostics": diags,
                        }));
                    }
                }

                // 3. Check all referenced asset paths on scene nodes exist
                let mut missing_assets = Vec::new();
                for n in &self.ui.scene.nodes {
                    let mut check_asset = |field: &str, path_opt: Option<&str>| {
                        if let Some(p_str) = path_opt {
                            let trimmed = p_str.trim();
                            if !trimmed.is_empty() && !root.join(trimmed).exists() && !std::path::Path::new(trimmed).exists() {
                                missing_assets.push(json!({
                                    "node_id": n.id,
                                    "node_name": n.name,
                                    "field": field,
                                    "path": trimmed,
                                }));
                            }
                        }
                    };
                    check_asset("material.albedo_texture", n.material.albedo_texture.as_deref());
                    check_asset("ui.image_path", n.ui.image_path.as_deref());
                    check_asset("script_path", n.script_path.as_deref());
                }

                Ok(json!({
                    "ok": total_errors == 0 && missing_assets.is_empty(),
                    "file_count": files.len(),
                    "script_error_count": total_errors,
                    "scripts": script_reports,
                    "missing_assets": missing_assets,
                }))
            }
            "get_scene_tree" => {
                let nodes: Vec<serde_json::Value> = self
                    .ui
                    .scene
                    .nodes
                    .iter()
                    .map(|n| {
                        json!({
                            "id": n.id,
                            "parent_id": n.parent_id,
                            "name": n.name,
                            "kind": format!("{:?}", n.kind),
                            "visible": n.visible,
                            "position": n.transform.position,
                            "rotation_deg": n.transform.rotation_deg,
                            "scale": n.transform.scale,
                            "script_path": n.script_path,
                            "has_inline_script": !n.script_source.trim().is_empty(),
                        })
                    })
                    .collect();
                Ok(json!({
                    "scene_name": self.ui.active_scene_name,
                    "selected_node_id": self.ui.selected_node_id,
                    "node_count": nodes.len(),
                    "nodes": nodes,
                }))
            }
            "get_node" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                serde_json::to_value(node)
                    .map_err(|e| format!("Failed to serialize node {node_id}: {e}"))
            }
            "create_node" => {
                let kind_str = args
                    .get("kind")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `kind`".to_string())?;
                let kind = parse_node_kind_str(kind_str)?;
                let parent_id = args
                    .get("parent_id")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
                let new_id = self.ui.scene.add_node(kind, parent_id);
                if let Some(node) = self.ui.scene.node_by_id_mut(new_id) {
                    if let Some(name) = args.get("name").and_then(|v| v.as_str()) {
                        if !name.trim().is_empty() {
                            node.name = name.trim().to_string();
                        }
                    }
                    if let Some(pos) = parse_vec3(args.get("position")) {
                        node.transform.position = pos;
                    }
                }
                self.ui.selected_node_id = Some(new_id);
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({ "created": true, "node_id": new_id, "kind": format!("{kind:?}") }))
            }
            "delete_node" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let removed = self.ui.scene.remove_node(node_id);
                if !removed {
                    return Err(format!("Node {node_id} not found"));
                }
                if self.ui.selected_node_id == Some(node_id) {
                    self.ui.selected_node_id = None;
                }
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({ "deleted": true, "node_id": node_id }))
            }
            "duplicate_node" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let new_id = self
                    .ui
                    .scene
                    .duplicate_node(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                self.ui.selected_node_id = Some(new_id);
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({ "duplicated": true, "source_node_id": node_id, "new_node_id": new_id }))
            }
            "select_node" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                if self.ui.scene.node_by_id(node_id).is_none() {
                    return Err(format!("Node {node_id} not found"));
                }
                self.ui.selected_node_id = Some(node_id);
                Ok(json!({ "selected_node_id": node_id }))
            }
            "set_node_transform" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                if let Some(name) = args.get("name").and_then(|v| v.as_str()) {
                    node.name = name.to_string();
                }
                if let Some(vis) = args.get("visible").and_then(|v| v.as_bool()) {
                    node.visible = vis;
                }
                if let Some(pos) = parse_vec3(args.get("position")) {
                    node.transform.position = pos;
                }
                if let Some(rot) = parse_vec3(args.get("rotation_deg")) {
                    node.transform.rotation_deg = rot;
                }
                if let Some(sc) = parse_vec3(args.get("scale")) {
                    node.transform.scale = sc;
                }
                let out = json!({
                    "node_id": node_id,
                    "name": node.name,
                    "visible": node.visible,
                    "position": node.transform.position,
                    "rotation_deg": node.transform.rotation_deg,
                    "scale": node.transform.scale,
                });
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(out)
            }
            "set_camera_properties" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                if let Some(v) = args.get("fov_deg").and_then(|v| v.as_f64()) {
                    node.camera.fov_deg = (v as f32).clamp(15.0, 140.0);
                }
                if let Some(v) = args.get("near_clip").and_then(|v| v.as_f64()) {
                    node.camera.near_clip = (v as f32).max(0.001);
                }
                if let Some(v) = args.get("far_clip").and_then(|v| v.as_f64()) {
                    node.camera.far_clip = (v as f32).max(node.camera.near_clip + 0.1);
                }
                if let Some(v) = args.get("orthographic").and_then(|v| v.as_bool()) {
                    node.camera.orthographic = v;
                }
                if let Some(v) = args.get("ortho_size").and_then(|v| v.as_f64()) {
                    node.camera.ortho_size = (v as f32).max(0.1);
                }
                if let Some(v) = args.get("is_active").and_then(|v| v.as_bool()) {
                    node.camera.is_active = v;
                }
                if let Some(v) = args.get("priority").and_then(|v| v.as_i64()) {
                    node.camera.priority = v as i32;
                }
                if let Some(col) = parse_vec3(args.get("clear_color")) {
                    node.camera.clear_color = col;
                }
                let out = serde_json::to_value(&node.camera).unwrap_or_else(|_| json!({}));
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({ "node_id": node_id, "camera": out }))
            }
            "set_material_properties" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                if let Some(col) = parse_vec3(args.get("color")) {
                    node.material.base_color = col;
                }
                if let Some(v) = args.get("metallic").and_then(|v| v.as_f64()) {
                    node.material.metallic = (v as f32).clamp(0.0, 1.0);
                }
                if let Some(v) = args.get("roughness").and_then(|v| v.as_f64()) {
                    node.material.roughness = (v as f32).clamp(0.02, 1.0);
                }
                if let Some(col) = parse_vec3(args.get("emissive_color")) {
                    node.material.emission_color = col;
                }
                if let Some(v) = args.get("emissive_strength").and_then(|v| v.as_f64()) {
                    node.material.emission_strength = (v as f32).max(0.0);
                    node.material.emissive = node.material.emission_strength;
                }
                if let Some(tex) = args.get("albedo_texture").and_then(|v| v.as_str()) {
                    node.material.albedo_texture = if tex.trim().is_empty() {
                        None
                    } else {
                        Some(tex.trim().to_string())
                    };
                }
                let out = serde_json::to_value(&node.material).unwrap_or_else(|_| json!({}));
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({ "node_id": node_id, "material": out }))
            }
            "set_ui_properties" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                if let Some(v) = args.get("text").and_then(|v| v.as_str()) {
                    node.ui.text = v.to_string();
                }
                if let Some(v) = args.get("image_path").and_then(|v| v.as_str()) {
                    node.ui.image_path = if v.trim().is_empty() {
                        None
                    } else {
                        Some(v.trim().to_string())
                    };
                }
                if let Some(v) = args.get("progress").and_then(|v| v.as_f64()) {
                    node.ui.progress = (v as f32).clamp(0.0, 1.0);
                }
                if let Some(v) = args.get("checked").and_then(|v| v.as_bool()) {
                    node.ui.checked = v;
                }
                if let Some(v) = args.get("pos_x").and_then(|v| v.as_f64()) {
                    node.ui.pos_x = v as f32;
                }
                if let Some(v) = args.get("pos_y").and_then(|v| v.as_f64()) {
                    node.ui.pos_y = v as f32;
                }
                if let Some(v) = args.get("width").and_then(|v| v.as_f64()) {
                    node.ui.width = (v as f32).max(1.0);
                }
                if let Some(v) = args.get("height").and_then(|v| v.as_f64()) {
                    node.ui.height = (v as f32).max(1.0);
                }
                if let Some(col) = parse_vec4(args.get("bg_color")) {
                    node.ui.bg_color = col;
                }
                if let Some(col) = parse_vec4(args.get("text_color")) {
                    node.ui.text_color = col;
                }
                if let Some(kind_s) = args.get("anim_kind").and_then(|v| v.as_str()) {
                    if let Ok(parsed) = serde_json::from_value::<bbe_editor_ui::UiAnimKind>(
                        serde_json::Value::String(kind_s.to_string()),
                    ) {
                        node.ui.animation.kind = parsed;
                    }
                }
                if let Some(v) = args.get("anim_duration").and_then(|v| v.as_f64()) {
                    node.ui.animation.duration = (v as f32).max(0.05);
                }
                if let Some(v) = args.get("anim_looping").and_then(|v| v.as_bool()) {
                    node.ui.animation.looping = v;
                }
                if let Some(v) = args.get("anim_auto_play").and_then(|v| v.as_bool()) {
                    node.ui.animation.auto_play = v;
                }
                let out = serde_json::to_value(&node.ui).unwrap_or_else(|_| json!({}));
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({ "node_id": node_id, "ui": out }))
            }
            "patch_node_json" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let patch = args
                    .get("patch")
                    .ok_or_else(|| "Missing required object `patch`".to_string())?;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                let mut current = serde_json::to_value(&*node)
                    .map_err(|e| format!("Failed to serialize node {node_id}: {e}"))?;
                bbe_engine::mcp::deep_merge_json(&mut current, patch);
                let mut updated: bbe_editor_ui::SceneNode = serde_json::from_value(current)
                    .map_err(|e| format!("Invalid patch for node {node_id}: {e}"))?;
                updated.id = node_id;
                *node = updated;
                let out = serde_json::to_value(&*node).unwrap_or_else(|_| json!({}));
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(out)
            }
            "validate_bb_script" => {
                let src = if let Some(s) = args.get("source").and_then(|v| v.as_str()) {
                    s.to_string()
                } else if let Some(rel) = args.get("path").and_then(|v| v.as_str()) {
                    let full = self.safe_project_file_path(rel)?;
                    std::fs::read_to_string(&full)
                        .map_err(|e| format!("Failed to read `{rel}`: {e}"))?
                } else {
                    return Err("Provide either `source` or `path`".to_string());
                };
                let diags = compile_bb_diagnostics_json(&src);
                let err_count = diags
                    .iter()
                    .filter(|d| d["severity"].as_str() != Some("warning"))
                    .count();
                Ok(json!({
                    "ok": err_count == 0,
                    "error_count": err_count,
                    "diagnostics": diags,
                }))
            }
            "attach_script_to_node" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                if let Some(sp) = args.get("script_path").and_then(|v| v.as_str()) {
                    node.script_path = if sp.trim().is_empty() {
                        None
                    } else {
                        Some(sp.trim().to_string())
                    };
                }
                if let Some(src) = args.get("script_source").and_then(|v| v.as_str()) {
                    node.script_source = src.to_string();
                }
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({
                    "node_id": node_id,
                    "script_path": node.script_path,
                    "inline_bytes": node.script_source.len(),
                }))
            }
            "set_workspace_mode" => {
                let mode = args
                    .get("tab")
                    .or_else(|| args.get("mode"))
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `tab`".to_string())?
                    .to_ascii_lowercase();
                match mode.as_str() {
                    "3d" | "home" => {
                        self.ui.workspace_mode = WorkspaceMode::Mode3D;
                        self.ui.game_mode_active = false;
                        self.ui.shader_editor_focused = false;
                        self.ui.script_editor_focused = false;
                    }
                    "2d" | "ui" => {
                        self.ui.workspace_mode = WorkspaceMode::Mode2D;
                        self.ui.game_mode_active = false;
                        self.ui.shader_editor_focused = false;
                        self.ui.script_editor_focused = false;
                    }
                    "game" => {
                        self.ui.workspace_mode = WorkspaceMode::Mode3D;
                        self.ui.game_mode_active = true;
                        self.ui.shader_editor_focused = false;
                        self.ui.script_editor_focused = false;
                    }
                    "shader" => {
                        self.ui.game_mode_active = false;
                        self.ui.shader_editor_focused = true;
                        self.ui.script_editor_focused = false;
                    }
                    "script" => {
                        self.ui.game_mode_active = false;
                        self.ui.shader_editor_focused = false;
                        self.ui.script_editor_focused = true;
                    }
                    other => return Err(format!("Unsupported workspace mode `{other}`")),
                }
                Ok(json!({
                    "mode": mode,
                    "workspace_mode": format!("{:?}", self.ui.workspace_mode),
                    "game_mode_active": self.ui.game_mode_active,
                }))
            }
            "control_playtest" => {
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `action`".to_string())?
                    .to_ascii_lowercase();
                let studio_action = match action.as_str() {
                    "start" | "play" => StudioAction::StartPlaytest,
                    "pause" => StudioAction::PausePlaytest,
                    "stop" => StudioAction::StopPlaytest,
                    "step" => StudioAction::StepPlaytestFrame,
                    other => return Err(format!("Unsupported playtest action `{other}`")),
                };
                self.apply_studio_actions(scene, vec![studio_action]);
                Ok(json!({
                    "action": action,
                    "playtest_running": self.ui.playtest_running,
                    "playtest_paused": self.ui.playtest_paused,
                }))
            }
            "get_console_logs" => {
                let limit = args
                    .get("limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(50)
                    .min(200) as usize;
                let total = self.ui.console_logs.len();
                let start = total.saturating_sub(limit);
                let entries: Vec<serde_json::Value> = self.ui.console_logs[start..]
                    .iter()
                    .map(|e| {
                        json!({
                            "level": format!("{:?}", e.level),
                            "message": e.message,
                        })
                    })
                    .collect();
                Ok(json!({ "total": total, "entries": entries }))
            }
            "get_signing_key_info" => {
                let vault_dir = scene
                    .signing_key_vault_dir
                    .clone()
                    .unwrap_or_else(default_external_key_vault_dir);
                let pkg = args
                    .get("package_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or(self.ui.project_settings.package_id.as_str());
                let info = inspect_project_key(&vault_dir, pkg);
                Ok(json!({
                    "vault_dir": vault_dir.to_string_lossy(),
                    "package_id": pkg,
                    "key": info,
                }))
            }
            "save_scene" => {
                self.ui.save_active_scene();
                Ok(json!({
                    "saved": !self.ui.dirty,
                    "scene_name": self.ui.active_scene_name,
                }))
            }
            "get_engine_docs" => {
                let topic = args.get("topic").and_then(|v| v.as_str()).unwrap_or("all");
                let (resolved, markdown) = bbe_engine::mcp_docs::get_doc_by_topic(topic);
                Ok(json!({
                    "topic": resolved,
                    "markdown": markdown,
                }))
            }
            "import_asset_base64" => {
                let rel = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `path`".to_string())?;
                let b64 = args
                    .get("base64_data")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `base64_data`".to_string())?;
                let auto_import = args
                    .get("auto_import_model")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false);
                let bytes = bbe_engine::mcp::decode_base64(b64)?;
                let full = self.safe_project_file_path(rel)?;
                if let Some(parent) = full.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| format!("Failed to create parent dir for `{rel}`: {e}"))?;
                }
                std::fs::write(&full, &bytes)
                    .map_err(|e| format!("Failed to write binary asset `{rel}`: {e}"))?;
                let lower = rel.to_ascii_lowercase();
                let is_model = lower.ends_with(".glb")
                    || lower.ends_with(".gltf")
                    || lower.ends_with(".obj")
                    || lower.ends_with(".fbx");
                let mut import_started = false;
                if auto_import && is_model {
                    self.spawn_background_model_import(rel.to_string(), full.clone());
                    import_started = true;
                }
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({
                    "imported": true,
                    "path": rel,
                    "bytes": bytes.len(),
                    "model_import_started": import_started,
                }))
            }
            "import_3d_model" => {
                let raw_path = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `path`".to_string())?;
                let root = self.active_project_root()?;
                let p = std::path::Path::new(raw_path);
                let (rel_path, abs_path) = if p.is_absolute() {
                    if !p.is_file() {
                        return Err(format!("Model file not found: {raw_path}"));
                    }
                    let fname = p
                        .file_name()
                        .and_then(|n| n.to_str())
                        .ok_or_else(|| "Invalid model filename".to_string())?;
                    let dest_rel = format!("models/{fname}");
                    let dest_abs = root.join(&dest_rel);
                    if let Some(parent) = dest_abs.parent() {
                        std::fs::create_dir_all(parent)
                            .map_err(|e| format!("Failed to create models dir: {e}"))?;
                    }
                    if dest_abs != p {
                        std::fs::copy(p, &dest_abs)
                            .map_err(|e| format!("Failed to copy model into project: {e}"))?;
                    }
                    (dest_rel, dest_abs)
                } else {
                    let abs = self.safe_project_file_path(raw_path)?;
                    if !abs.is_file() {
                        return Err(format!("Project model file not found: {raw_path}"));
                    }
                    (raw_path.trim().trim_start_matches('/').to_string(), abs)
                };
                self.spawn_background_model_import(rel_path.clone(), abs_path);
                Ok(json!({
                    "started": true,
                    "path": rel_path,
                    "hint": "Poll get_import_status() or get_scene_tree() to inspect spawned model nodes, textures, skeleton, and animations."
                }))
            }
            "get_import_status" => {
                if let Some(st) = &self.ui.import_progress {
                    Ok(json!({
                        "active": st.active,
                        "completed": st.completed,
                        "filename": st.filename,
                        "stage": st.stage,
                        "progress": st.progress,
                        "detail": st.detail,
                        "error": st.error,
                    }))
                } else {
                    Ok(json!({
                        "active": false,
                        "completed": false,
                    }))
                }
            }
            "create_animation_clip" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let clip_name = args
                    .get("clip_name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `clip_name`".to_string())?
                    .trim()
                    .to_string();
                if clip_name.is_empty() {
                    return Err("`clip_name` must not be empty".to_string());
                }
                let duration_secs = args
                    .get("duration_secs")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(2.0)
                    .max(0.05) as f32;
                let fps = args
                    .get("fps")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(30)
                    .clamp(1, 240) as u32;
                let looping = args
                    .get("looping")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(true);
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                node.has_animation_player = true;
                node.animation_player.looping = looping;
                node.animation_player.active_clip = clip_name.clone();
                let frame_count = ((duration_secs * fps as f32).round() as u32).max(1);
                if let Some(existing) = node
                    .animation_player
                    .clips
                    .iter_mut()
                    .find(|c| c.name == clip_name)
                {
                    existing.duration_secs = duration_secs;
                    existing.fps = fps;
                    existing.frame_count = frame_count;
                    existing.looping = looping;
                } else {
                    let clip_id = format!("clip_{}_{}", node_id, node.animation_player.clips.len() + 1);
                    let mut clip = bbe_editor_ui::AnimationClipEntry::new_empty(clip_id, clip_name.clone());
                    clip.duration_secs = duration_secs;
                    clip.fps = fps;
                    clip.frame_count = frame_count;
                    clip.looping = looping;
                    node.animation_player.clips.push(clip);
                }
                self.ui.selected_node_id = Some(node_id);
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({
                    "node_id": node_id,
                    "clip_name": clip_name,
                    "duration_secs": duration_secs,
                    "fps": fps,
                    "frame_count": frame_count,
                    "looping": looping,
                }))
            }
            "add_animation_keyframe" => {
                let player_id = args
                    .get("player_node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `player_node_id`".to_string())?
                    as u32;
                let clip_name = args
                    .get("clip_name")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `clip_name`".to_string())?;
                let target_id = args
                    .get("target_node_id")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
                    .unwrap_or(player_id);
                let frame = args
                    .get("frame")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `frame`".to_string())?
                    as u32;
                let (target_name, default_pos, default_rot, default_scale) = self
                    .ui
                    .scene
                    .node_by_id(target_id)
                    .map(|n| {
                        (
                            n.name.clone(),
                            n.transform.position,
                            n.transform.rotation_deg,
                            n.transform.scale,
                        )
                    })
                    .ok_or_else(|| format!("Target node {target_id} not found"))?;
                let position = parse_vec3(args.get("position")).unwrap_or(default_pos);
                let rotation_deg = parse_vec3(args.get("rotation_deg")).unwrap_or(default_rot);
                let scale = parse_vec3(args.get("scale")).unwrap_or(default_scale);
                let easing = match args
                    .get("easing")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Linear")
                {
                    "EaseIn" => bbe_editor_ui::AnimEasing::EaseIn,
                    "EaseOut" => bbe_editor_ui::AnimEasing::EaseOut,
                    "EaseInOut" => bbe_editor_ui::AnimEasing::EaseInOut,
                    "Step" => bbe_editor_ui::AnimEasing::Step,
                    "Bounce" => bbe_editor_ui::AnimEasing::Bounce,
                    "Elastic" => bbe_editor_ui::AnimEasing::Elastic,
                    _ => bbe_editor_ui::AnimEasing::Linear,
                };
                let player = self
                    .ui
                    .scene
                    .node_by_id_mut(player_id)
                    .ok_or_else(|| format!("Player node {player_id} not found"))?;
                player.has_animation_player = true;
                let clip = player
                    .animation_player
                    .clips
                    .iter_mut()
                    .find(|c| c.name == clip_name)
                    .ok_or_else(|| format!("Clip `{clip_name}` not found on node {player_id}"))?;
                let track = if let Some(t) = clip
                    .tracks
                    .iter_mut()
                    .find(|t| t.target_node_id == Some(target_id))
                {
                    t
                } else {
                    clip.tracks.push(bbe_editor_ui::AnimTrackData {
                        target_node_id: Some(target_id),
                        target_name: target_name.clone(),
                        keyframes: Vec::new(),
                        expanded: true,
                    });
                    clip.tracks.last_mut().unwrap()
                };
                track.upsert_keyframe(bbe_editor_ui::AnimKeyframeData {
                    frame,
                    position,
                    rotation_deg,
                    scale,
                    easing,
                    ..Default::default()
                });
                if frame > clip.frame_count {
                    clip.frame_count = frame;
                    clip.duration_secs = frame as f32 / clip.fps.max(1) as f32;
                }
                let kf_count = track.keyframes.len();
                clip.channel_count = clip.tracks.len() as u32;
                self.ui.selected_node_id = Some(player_id);
                self.ui.animator.pose_dirty = true;
                let _ = bbe_editor_ui::apply_animator_pose_to_scene(&mut self.ui);
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({
                    "player_node_id": player_id,
                    "clip_name": clip_name,
                    "target_node_id": target_id,
                    "frame": frame,
                    "keyframe_count": kf_count,
                }))
            }
            "play_animation" => {
                let player_id = args
                    .get("player_node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `player_node_id`".to_string())?
                    as u32;
                let clip_opt = args.get("clip_name").and_then(|v| v.as_str()).map(|s| s.to_string());
                let speed = args.get("speed").and_then(|v| v.as_f64()).map(|v| v as f32);
                let looping = args.get("looping").and_then(|v| v.as_bool());
                let player = self
                    .ui
                    .scene
                    .node_by_id_mut(player_id)
                    .ok_or_else(|| format!("Player node {player_id} not found"))?;
                if !player.has_animation_player {
                    return Err(format!("Node {player_id} does not have an AnimationPlayer"));
                }
                if let Some(c) = clip_opt {
                    player.animation_player.active_clip = c;
                } else if player.animation_player.active_clip.is_empty() {
                    if let Some(first) = player.animation_player.clips.first() {
                        player.animation_player.active_clip = first.name.clone();
                    }
                }
                if let Some(sp) = speed {
                    player.animation_player.speed_scale = sp.clamp(0.05, 8.0);
                    self.ui.animator.speed = player.animation_player.speed_scale;
                }
                if let Some(lp) = looping {
                    player.animation_player.looping = lp;
                    self.ui.animator.looping = lp;
                }
                let active_clip = player.animation_player.active_clip.clone();
                self.ui.selected_node_id = Some(player_id);
                self.ui.animator.playing = true;
                self.ui.animator.pose_dirty = true;
                let _ = bbe_editor_ui::apply_animator_pose_to_scene(&mut self.ui);
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({
                    "playing": true,
                    "player_node_id": player_id,
                    "active_clip": active_clip,
                    "current_frame": self.ui.animator.current_frame,
                    "speed": self.ui.animator.speed,
                    "looping": self.ui.animator.looping,
                }))
            }
            "stop_animation" => {
                self.ui.animator.playing = false;
                Ok(json!({
                    "playing": false,
                    "current_frame": self.ui.animator.current_frame,
                }))
            }
            "scrub_animation" => {
                let player_id = args
                    .get("player_node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `player_node_id`".to_string())?
                    as u32;
                let clip_opt = args.get("clip_name").and_then(|v| v.as_str()).map(|s| s.to_string());
                let (fps, target_ids): (u32, Vec<u32>) = {
                    let player = self
                        .ui
                        .scene
                        .node_by_id_mut(player_id)
                        .ok_or_else(|| format!("Player node {player_id} not found"))?;
                    if let Some(c) = clip_opt {
                        player.animation_player.active_clip = c;
                    }
                    let clip = player
                        .animation_player
                        .clips
                        .iter()
                        .find(|c| c.name == player.animation_player.active_clip)
                        .or_else(|| player.animation_player.clips.first())
                        .ok_or_else(|| format!("No animation clips on node {player_id}"))?;
                    let ids = clip
                        .tracks
                        .iter()
                        .filter_map(|t| t.target_node_id)
                        .collect();
                    (clip.fps.max(1), ids)
                };
                let target_frame = if let Some(f) = args.get("frame").and_then(|v| v.as_f64()) {
                    f.max(0.0) as f32
                } else if let Some(t) = args.get("time_secs").and_then(|v| v.as_f64()) {
                    (t.max(0.0) as f32) * fps as f32
                } else {
                    0.0
                };
                self.ui.selected_node_id = Some(player_id);
                self.ui.animator.current_frame = target_frame;
                self.ui.animator.pose_dirty = true;
                let applied = bbe_editor_ui::apply_animator_pose_to_scene(&mut self.ui);
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                let poses: Vec<serde_json::Value> = target_ids
                    .into_iter()
                    .filter_map(|tid| self.ui.scene.node_by_id(tid))
                    .map(|n| {
                        json!({
                            "node_id": n.id,
                            "name": n.name,
                            "position": n.transform.position,
                            "rotation_deg": n.transform.rotation_deg,
                            "scale": n.transform.scale,
                        })
                    })
                    .collect();
                Ok(json!({
                    "player_node_id": player_id,
                    "frame": target_frame,
                    "time_secs": target_frame / fps as f32,
                    "pose_applied": applied,
                    "node_poses": poses,
                }))
            }
            "get_animation_state" => {
                let player_id = args
                    .get("player_node_id")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32)
                    .or(self.ui.selected_node_id)
                    .ok_or_else(|| "Provide `player_node_id` or select an AnimationPlayer node".to_string())?;
                let player = self
                    .ui
                    .scene
                    .node_by_id(player_id)
                    .ok_or_else(|| format!("Node {player_id} not found"))?;
                let clips: Vec<serde_json::Value> = player
                    .animation_player
                    .clips
                    .iter()
                    .map(|c| {
                        let tracks: Vec<serde_json::Value> = c
                            .tracks
                            .iter()
                            .map(|t| {
                                json!({
                                    "target_node_id": t.target_node_id,
                                    "target_name": t.target_name,
                                    "keyframe_count": t.keyframes.len(),
                                })
                            })
                            .collect();
                        json!({
                            "name": c.name,
                            "duration_secs": c.duration_secs,
                            "fps": c.fps,
                            "frame_count": c.frame_count,
                            "looping": c.looping,
                            "tracks": tracks,
                        })
                    })
                    .collect();
                Ok(json!({
                    "player_node_id": player_id,
                    "has_animation_player": player.has_animation_player,
                    "active_clip": player.animation_player.active_clip,
                    "playing": self.ui.animator.playing,
                    "current_frame": self.ui.animator.current_frame,
                    "speed": self.ui.animator.speed,
                    "looping": self.ui.animator.looping,
                    "clips": clips,
                }))
            }
            "observe_live_scene" => {
                let log_limit = args
                    .get("log_limit")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(20)
                    .min(100) as usize;
                let nodes: Vec<serde_json::Value> = self
                    .ui
                    .scene
                    .nodes
                    .iter()
                    .map(|n| {
                        let mut obj = json!({
                            "id": n.id,
                            "name": n.name,
                            "kind": format!("{:?}", n.kind),
                            "visible": n.visible,
                            "position": n.transform.position,
                            "rotation_deg": n.transform.rotation_deg,
                            "scale": n.transform.scale,
                        });
                        if n.kind.is_ui_node() {
                            obj["ui"] = json!({
                                "text": n.ui.text,
                                "progress": n.ui.progress,
                                "checked": n.ui.checked,
                                "image_path": n.ui.image_path,
                                "anim_kind": format!("{:?}", n.ui.animation.kind),
                            });
                        }
                        if n.kind == NodeKind::Camera {
                            obj["camera"] = json!({
                                "fov_deg": n.camera.fov_deg,
                                "is_active": n.camera.is_active,
                                "orthographic": n.camera.orthographic,
                            });
                        }
                        obj
                    })
                    .collect();
                let total_logs = self.ui.console_logs.len();
                let start = total_logs.saturating_sub(log_limit);
                let recent_logs: Vec<serde_json::Value> = self.ui.console_logs[start..]
                    .iter()
                    .map(|e| json!({ "level": format!("{:?}", e.level), "message": e.message }))
                    .collect();
                Ok(json!({
                    "fps": self.displayed_fps,
                    "scene_revision": self.ui.scene_revision,
                    "workspace_mode": format!("{:?}", self.ui.workspace_mode),
                    "game_mode_active": self.ui.game_mode_active,
                    "playtest_running": self.ui.playtest_running,
                    "playtest_paused": self.ui.playtest_paused,
                    "animator": {
                        "playing": self.ui.animator.playing,
                        "current_frame": self.ui.animator.current_frame,
                        "speed": self.ui.animator.speed,
                    },
                    "active_camera_override": scene.params.active_camera_override.as_ref().map(|c| json!({
                        "position": c.position,
                        "rotation_deg": c.rotation_deg,
                        "fov_deg": c.fov_deg,
                    })),
                    "nodes": nodes,
                    "recent_logs": recent_logs,
                }))
            }
            "step_and_observe" => {
                let mode = args
                    .get("mode")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `mode` (`animation` or `playtest`)".to_string())?
                    .to_ascii_lowercase();
                let frames = args
                    .get("frames")
                    .and_then(|v| v.as_u64())
                    .unwrap_or(10)
                    .clamp(1, 120) as u32;
                let watch_ids: Vec<u32> = args
                    .get("watch_node_ids")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|x| x.as_u64().map(|n| n as u32))
                            .collect()
                    })
                    .unwrap_or_default();
                let log_start = self.ui.console_logs.len();
                let mut samples = Vec::new();

                if mode == "animation" {
                    if let Some(pid) = args.get("player_node_id").and_then(|v| v.as_u64()) {
                        self.ui.selected_node_id = Some(pid as u32);
                    }
                    for _ in 0..frames {
                        self.ui.animator.current_frame += 1.0 * self.ui.animator.speed.max(0.05);
                        self.ui.animator.pose_dirty = true;
                        let _ = bbe_editor_ui::apply_animator_pose_to_scene(&mut self.ui);
                        let tracked: Vec<serde_json::Value> = self
                            .ui
                            .scene
                            .nodes
                            .iter()
                            .filter(|n| watch_ids.is_empty() || watch_ids.contains(&n.id))
                            .take(24)
                            .map(|n| {
                                json!({
                                    "id": n.id,
                                    "name": n.name,
                                    "position": n.transform.position,
                                    "rotation_deg": n.transform.rotation_deg,
                                    "scale": n.transform.scale,
                                })
                            })
                            .collect();
                        samples.push(json!({
                            "frame": self.ui.animator.current_frame,
                            "nodes": tracked,
                        }));
                    }
                    self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                } else if mode == "playtest" {
                    if !self.ui.playtest_running {
                        self.apply_studio_actions(scene, vec![StudioAction::StartPlaytest]);
                    }
                    for step_idx in 0..frames {
                        self.apply_studio_actions(scene, vec![StudioAction::StepPlaytestFrame]);
                        if step_idx + 1 == frames || step_idx % (frames.max(5) / 5).max(1) == 0 {
                            let tracked: Vec<serde_json::Value> = self
                                .ui
                                .scene
                                .nodes
                                .iter()
                                .filter(|n| watch_ids.is_empty() || watch_ids.contains(&n.id))
                                .take(24)
                                .map(|n| {
                                    json!({
                                        "id": n.id,
                                        "name": n.name,
                                        "position": n.transform.position,
                                        "rotation_deg": n.transform.rotation_deg,
                                    })
                                })
                                .collect();
                            samples.push(json!({
                                "step": step_idx + 1,
                                "nodes": tracked,
                            }));
                        }
                    }
                } else {
                    return Err(format!("Unsupported mode `{mode}` (expected `animation` or `playtest`)"));
                }

                let new_logs: Vec<serde_json::Value> = self.ui.console_logs[log_start..]
                    .iter()
                    .map(|e| json!({ "level": format!("{:?}", e.level), "message": e.message }))
                    .collect();
                Ok(json!({
                    "mode": mode,
                    "frames_stepped": frames,
                    "samples": samples,
                    "new_logs": new_logs,
                }))
            }
            "manage_project_scene" => {
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `action`".to_string())?;
                match action {
                    "create_project" => {
                        let name = args
                            .get("name")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| "Missing `name`".to_string())?;
                        let template = args.get("template").and_then(|v| v.as_str()).unwrap_or("3d");
                        let _ = self.ui.storage.create_project(name, template)?;
                        self.ui.open_project(name);
                        self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                        Ok(json!({ "created": true, "active_project": self.ui.active_project }))
                    }
                    "open_project" => {
                        let name = args
                            .get("name")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| "Missing `name`".to_string())?;
                        self.ui.open_project(name);
                        self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                        Ok(json!({ "opened": true, "active_project": self.ui.active_project }))
                    }
                    "list_scenes" => {
                        let proj = self
                            .ui
                            .active_project
                            .as_deref()
                            .ok_or_else(|| "No active project".to_string())?;
                        let scenes = self.ui.storage.list_scenes(proj);
                        Ok(json!({ "active_scene": self.ui.active_scene_name, "scenes": scenes }))
                    }
                    "switch_scene" => {
                        let name = args
                            .get("name")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| "Missing `name`".to_string())?;
                        self.ui.switch_scene(name);
                        self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                        Ok(json!({ "active_scene": self.ui.active_scene_name }))
                    }
                    other => Err(format!("Unknown manage_project_scene action `{other}`")),
                }
            }
            "set_light_and_environment" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                if let Some(col) = parse_vec3(args.get("color")) {
                    node.light.color = col;
                }
                if let Some(v) = args.get("intensity").and_then(|v| v.as_f64()) {
                    node.light.intensity = (v as f32).max(0.0);
                }
                if let Some(v) = args.get("range").and_then(|v| v.as_f64()) {
                    node.light.range = (v as f32).max(0.1);
                }
                if let Some(v) = args.get("cast_shadows").and_then(|v| v.as_bool()) {
                    node.light.cast_shadows = v;
                }
                let out = serde_json::to_value(&node.light).unwrap_or_else(|_| json!({}));
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(json!({ "node_id": node_id, "light": out }))
            }
            "set_environment_world" => {
                if let Some(env_patch) = args.get("environment_patch") {
                    let mut cur = serde_json::to_value(&self.ui.scene.environment)
                        .map_err(|e| format!("Failed to serialize environment: {e}"))?;
                    bbe_engine::mcp::deep_merge_json(&mut cur, env_patch);
                    self.ui.scene.environment = serde_json::from_value(cur)
                        .map_err(|e| format!("Invalid environment_patch: {e}"))?;
                    self.ui.dirty = true;
                    self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                }
                if let Some(pp_patch) = args.get("post_process_patch") {
                    let mut cur = serde_json::to_value(&self.ui.scene.post_process)
                        .map_err(|e| format!("Failed to serialize post_process: {e}"))?;
                    bbe_engine::mcp::deep_merge_json(&mut cur, pp_patch);
                    self.ui.scene.post_process = serde_json::from_value(cur)
                        .map_err(|e| format!("Invalid post_process_patch: {e}"))?;
                    self.ui.dirty = true;
                    self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                }
                Ok(json!({
                    "environment": serde_json::to_value(&self.ui.scene.environment).unwrap_or_else(|_| json!({})),
                    "post_process": serde_json::to_value(&self.ui.scene.post_process).unwrap_or_else(|_| json!({})),
                }))
            }
            "set_physics_and_collider" => {
                let node_id = args
                    .get("node_id")
                    .and_then(|v| v.as_u64())
                    .ok_or_else(|| "Missing required integer `node_id`".to_string())?
                    as u32;
                let node = self
                    .ui
                    .scene
                    .node_by_id_mut(node_id)
                    .ok_or_else(|| format!("Node {node_id} not found"))?;
                if let Some(phys_patch) = args.get("physics_patch") {
                    let mut cur = serde_json::to_value(&node.physics)
                        .map_err(|e| format!("Serialize physics failed: {e}"))?;
                    bbe_engine::mcp::deep_merge_json(&mut cur, phys_patch);
                    node.physics = serde_json::from_value(cur)
                        .map_err(|e| format!("Invalid physics_patch: {e}"))?;
                }
                if let Some(col_patch) = args.get("collider_patch") {
                    let mut cur = serde_json::to_value(&node.collider)
                        .map_err(|e| format!("Serialize collider failed: {e}"))?;
                    bbe_engine::mcp::deep_merge_json(&mut cur, col_patch);
                    node.collider = serde_json::from_value(cur)
                        .map_err(|e| format!("Invalid collider_patch: {e}"))?;
                }
                if let Some(has_cb) = args.get("has_character_body").and_then(|v| v.as_bool()) {
                    node.has_character_body = has_cb;
                }
                if let Some(cb_patch) = args.get("character_body_patch") {
                    node.has_character_body = true;
                    let mut cur = serde_json::to_value(&node.character_body)
                        .map_err(|e| format!("Serialize character_body failed: {e}"))?;
                    bbe_engine::mcp::deep_merge_json(&mut cur, cb_patch);
                    node.character_body = serde_json::from_value(cur)
                        .map_err(|e| format!("Invalid character_body_patch: {e}"))?;
                }
                let out = json!({
                    "node_id": node_id,
                    "physics": serde_json::to_value(&node.physics).unwrap_or_else(|_| json!({})),
                    "collider": serde_json::to_value(&node.collider).unwrap_or_else(|_| json!({})),
                    "has_character_body": node.has_character_body,
                    "character_body": serde_json::to_value(&node.character_body).unwrap_or_else(|_| json!({})),
                });
                self.ui.dirty = true;
                self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                Ok(out)
            }
            "shader_code" => {
                let action = args
                    .get("action")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `action` (`read` or `write`)".to_string())?;
                let rel = args
                    .get("path")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| "Missing required string `path`".to_string())?;
                let full = self.safe_project_file_path(rel)?;
                match action {
                    "read" => {
                        let source = std::fs::read_to_string(&full)
                            .map_err(|e| format!("Failed to read shader `{rel}`: {e}"))?;
                        Ok(json!({ "path": rel, "source": source }))
                    }
                    "write" => {
                        let source = args
                            .get("source")
                            .and_then(|v| v.as_str())
                            .ok_or_else(|| "Missing required string `source`".to_string())?;
                        if let Some(parent) = full.parent() {
                            std::fs::create_dir_all(parent)
                                .map_err(|e| format!("Failed to create shader dir: {e}"))?;
                        }
                        std::fs::write(&full, source.as_bytes())
                            .map_err(|e| format!("Failed to write shader `{rel}`: {e}"))?;
                        self.ui.scene_revision = self.ui.scene_revision.wrapping_add(1);
                        Ok(json!({ "written": true, "path": rel, "bytes": source.len() }))
                    }
                    other => Err(format!("Unsupported shader_code action `{other}`")),
                }
            }
            "export_project_apk" => {
                let fmt = args
                    .get("format")
                    .and_then(|v| v.as_str())
                    .unwrap_or("bbpak")
                    .to_ascii_lowercase();
                let proj = self
                    .ui
                    .active_project
                    .clone()
                    .ok_or_else(|| "No active project open".to_string())?;
                let exports_dir = self.ui.storage.exports_dir(&proj);
                let _ = std::fs::create_dir_all(&exports_dir);
                let app_name = self.ui.project_settings.app_name.clone();
                let pkg = self.ui.project_settings.package_id.clone();
                if fmt == "bbpak" {
                    let out_path = exports_dir.join(format!("{proj}.bbpak"));
                    self.apply_studio_actions(
                        scene,
                        vec![StudioAction::ExportBbpak {
                            app_name,
                            package_id: pkg,
                            out_path: out_path.clone(),
                        }],
                    );
                    let status = self.ui.export_last_status.clone();
                    match status {
                        Some(Ok(msg)) => Ok(json!({
                            "exported": true,
                            "format": "bbpak",
                            "output_path": out_path.to_string_lossy(),
                            "message": msg,
                        })),
                        Some(Err(err)) => Err(err),
                        None => Ok(json!({ "exported": true, "output_path": out_path.to_string_lossy() })),
                    }
                } else if fmt == "android_apk" {
                    let out_path = exports_dir.join(format!("{proj}.apk"));
                    let tpl_path = self.ui.storage.templates_dir().join("bbe-android-template.apk");
                    self.apply_studio_actions(
                        scene,
                        vec![StudioAction::ExportGame {
                            target: bbe_editor_ui::ExportGameTarget::AndroidApk,
                            app_name,
                            package_id: pkg,
                            version_code: self.ui.project_settings.version_code,
                            version_name: self.ui.project_settings.version_name.clone(),
                            permissions: Vec::new(),
                            use_gradle: false,
                            template_path: tpl_path,
                            out_path: out_path.clone(),
                        }],
                    );
                    match self.ui.export_last_status.clone() {
                        Some(Ok(msg)) => Ok(json!({
                            "exported": true,
                            "format": "android_apk",
                            "output_path": out_path.to_string_lossy(),
                            "signing_key": self.ui.signing_key_info,
                            "message": msg,
                        })),
                        Some(Err(err)) => Err(err),
                        None => Ok(json!({ "exported": true, "output_path": out_path.to_string_lossy() })),
                    }
                } else {
                    Err(format!("Unsupported export format `{fmt}` (expected `bbpak` or `android_apk`)"))
                }
            }
            other => Err(format!("Unknown MCP tool `{other}`")),
        }
    }

    fn apply_animator_pose_for_player(&mut self, player_id: u32) {
        let prev_sel = self.ui.selected_node_id;
        self.ui.selected_node_id = Some(player_id);
        let _ = bbe_editor_ui::apply_animator_pose_to_scene(&mut self.ui);
        self.ui.selected_node_id = prev_sel;
    }

    fn resolve_bone_ik_chain(&self, tip_id: u32) -> Option<(u32, u32)> {
        let tip = self.ui.scene.node_by_id(tip_id)?;
        if tip.kind != NodeKind::Bone3D {
            return None;
        }
        let mid_id = tip.parent_id?;
        let mid = self.ui.scene.node_by_id(mid_id)?;
        if mid.kind != NodeKind::Bone3D {
            return None;
        }
        let root_id = mid.parent_id?;
        let root = self.ui.scene.node_by_id(root_id)?;
        if root.kind != NodeKind::Bone3D {
            return None;
        }
        Some((root_id, mid_id))
    }

    fn apply_editor_two_bone_ik(&mut self, tip_id: u32, target_world: bbe_core::Vec3) -> bool {
        let Some((root_id, mid_id)) = self.resolve_bone_ik_chain(tip_id) else {
            return false;
        };
        let root_parent_world = self
            .ui
            .scene
            .node_by_id(root_id)
            .and_then(|n| n.parent_id)
            .map(|pid| self.ui.scene.world_matrix(pid))
            .unwrap_or(bbe_core::Mat4::IDENTITY);
        let root_world = self.ui.scene.world_matrix(root_id);
        let mid_world = self.ui.scene.world_matrix(mid_id);
        let tip_world = self.ui.scene.world_matrix(tip_id);

        let p_root = bbe_core::Vec3::from_array(root_world.w_axis.truncate().to_array());
        let p_mid = bbe_core::Vec3::from_array(mid_world.w_axis.truncate().to_array());
        let p_tip = bbe_core::Vec3::from_array(tip_world.w_axis.truncate().to_array());
        let mid_offset = (p_mid - (p_root + p_tip) * 0.5).normalize_or_zero();
        let pole_world = if mid_offset.length_squared() > 0.25 {
            p_mid + mid_offset * 0.5
        } else {
            p_mid + bbe_core::Vec3::new(0.0, 0.0, 0.5)
        };

        let Some((new_root_q, new_mid_q)) = bbe_engine::solve_two_bone_ik_world_chain(
            root_world,
            mid_world,
            tip_world,
            root_parent_world,
            target_world,
            pole_world,
        ) else {
            return false;
        };

        if let Some(root_node) = self.ui.scene.node_by_id_mut(root_id) {
            root_node.transform.rotation_deg =
                quat_to_euler_yxz_deg(new_root_q);
            root_node.transform.runtime_rotation_quat = None;
        }
        if let Some(mid_node) = self.ui.scene.node_by_id_mut(mid_id) {
            mid_node.transform.rotation_deg =
                quat_to_euler_yxz_deg(new_mid_q);
            mid_node.transform.runtime_rotation_quat = None;
        }
        true
    }

    fn apply_playtest_anim_requests(&mut self, requests: &[PlaytestAnimRequest]) {
        for req in requests {
            match req {
                PlaytestAnimRequest::Play {
                    node_id,
                    clip_name,
                    looping,
                } => {
                    let mut target_player = self
                        .ui
                        .scene
                        .resolve_animation_player_node(Some(*node_id))
                        .filter(|&pid| {
                            clip_name.is_empty()
                                || self.ui.scene.node_by_id(pid).is_some_and(|p| {
                                    p.animation_player
                                        .clips
                                        .iter()
                                        .any(|c| c.name == *clip_name || c.id == *clip_name)
                                })
                        });
                    if target_player.is_none() && !clip_name.is_empty() {
                        target_player = self
                            .ui
                            .scene
                            .nodes
                            .iter()
                            .find(|n| {
                                (n.has_animation_player || n.kind == NodeKind::AnimationPlayer)
                                    && n.animation_player
                                        .clips
                                        .iter()
                                        .any(|c| c.name == *clip_name || c.id == *clip_name)
                            })
                            .map(|n| n.id);
                    }
                    if target_player.is_none() {
                        target_player = self.ui.scene.resolve_animation_player_node(Some(*node_id));
                    }
                    if let Some(pid) = target_player {
                        let matched_name = self.ui.scene.node_by_id(pid).and_then(|p| {
                            if clip_name.is_empty() {
                                p.animation_player.clips.first().map(|c| c.name.clone())
                            } else {
                                p.animation_player
                                    .clips
                                    .iter()
                                    .find(|c| c.name == *clip_name || c.id == *clip_name)
                                    .map(|c| c.name.clone())
                            }
                        });
                        if let Some(cname) = matched_name {
                            let prev_clip_and_blend = self.ui.scene.node_by_id(pid).map(|p| {
                                (
                                    p.animation_player.active_clip.clone(),
                                    p.animation_player.blend_time,
                                )
                            });
                            let was_playing = self.ui.animator.playing
                                && self.playtest_anim_player_id == Some(pid);
                            let prev_frame = self.ui.animator.current_frame;
                            if let Some((prev_clip, blend_time)) = prev_clip_and_blend {
                                if was_playing && prev_clip != cname && blend_time > 1e-4 {
                                    self.ui.animator.start_crossfade(
                                        prev_clip,
                                        prev_frame,
                                        blend_time,
                                    );
                                } else if prev_clip != cname {
                                    self.ui.animator.clear_crossfade();
                                }
                            }
                            if let Some(p) = self.ui.scene.node_by_id_mut(pid) {
                                p.animation_player.active_clip = cname;
                                p.animation_player.looping = *looping;
                                self.ui.animator.speed =
                                    p.animation_player.speed_scale.clamp(0.05, 4.0);
                            }
                            self.playtest_anim_player_id = Some(pid);
                            self.ui.animator.playing = true;
                            self.ui.animator.looping = *looping;
                            self.ui.animator.current_frame = 0.0;
                            self.apply_animator_pose_for_player(pid);
                        }
                    }
                }
                PlaytestAnimRequest::Stop { node_id } => {
                    let resolved = self.ui.scene.resolve_animation_player_node(Some(*node_id));
                    if *node_id == 0
                        || resolved.is_none()
                        || self.playtest_anim_player_id == resolved
                    {
                        self.ui.animator.playing = false;
                        self.playtest_anim_player_id = None;
                    }
                }
                PlaytestAnimRequest::SetSpeed { node_id, speed } => {
                    let clamped = if speed.is_finite() {
                        speed.clamp(0.05, 4.0)
                    } else {
                        1.0
                    };
                    if let Some(pid) = self.ui.scene.resolve_animation_player_node(Some(*node_id)) {
                        if let Some(p) = self.ui.scene.node_by_id_mut(pid) {
                            p.animation_player.speed_scale = clamped;
                        }
                    }
                    self.ui.animator.speed = clamped;
                }
            }
        }
    }

    fn tick_playtest_animation(&mut self, dt: f32) {
        if !self.ui.animator.playing {
            return;
        }
        let Some(player_id) = self
            .playtest_anim_player_id
            .or_else(|| self.ui.scene.resolve_animation_player_node(self.ui.selected_node_id))
        else {
            return;
        };
        let (fps, frame_count) = self
            .ui
            .scene
            .node_by_id(player_id)
            .and_then(|p| {
                p.animation_player
                    .clips
                    .iter()
                    .find(|c| c.name == p.animation_player.active_clip)
                    .or_else(|| p.animation_player.clips.first())
                    .map(|c| (c.fps, c.frame_count))
            })
            .unwrap_or((30, 60));
        if self.ui.animator.tick(dt, fps, frame_count) {
            self.apply_animator_pose_for_player(player_id);
        }
    }

    fn step_playtest_with_anim(
        &mut self,
        scene: &mut super::SharedEditorScene,
        dt: f32,
        single_frame: bool,
    ) {
        let _ = super::SharedEditorScene::step_playtest_single_frame;
        let was_paused = if single_frame {
            let p = scene.playtest.as_ref().is_some_and(|s| s.is_paused());
            if p {
                if let Some(s) = scene.playtest.as_mut() {
                    s.set_paused(false);
                }
            }
            p
        } else {
            false
        };
        let input_x = scene.input_x;
        let input_y = scene.input_y;
        let input_pressed_mask = scene.input_pressed_mask;
        let mut anim_requests: Vec<PlaytestAnimRequest> = Vec::new();
        if let Some(session) = scene.playtest.as_mut() {
            if !session.is_paused() {
                session.set_input(input_x, input_y, input_pressed_mask);
                session.set_mouse_delta(scene.playtest_mouse_dx, scene.playtest_mouse_dy);
                scene.playtest_mouse_dx = 0.0;
                scene.playtest_mouse_dy = 0.0;
                let clamped_step_dt = dt.clamp(1e-4, 0.05);
                match session.step(clamped_step_dt) {
                    Ok(tick) => {
                        for update in &tick.body_updates {
                            if let Some(obj) =
                                scene.params.objects.iter_mut().find(|o| o.id == update.id)
                            {
                                let pos_moved = (obj.position[0] - update.position[0]).abs() > 1e-5
                                    || (obj.position[1] - update.position[1]).abs() > 1e-5
                                    || (obj.position[2] - update.position[2]).abs() > 1e-5;
                                let rot_moved = (obj.rotation_deg[0] - update.rotation_deg[0]).abs() > 1e-4
                                    || (obj.rotation_deg[1] - update.rotation_deg[1]).abs() > 1e-4
                                    || (obj.rotation_deg[2] - update.rotation_deg[2]).abs() > 1e-4;
                                if pos_moved || rot_moved {
                                    obj.position = update.position;
                                    obj.rotation_deg = update.rotation_deg;
                                    obj.world_matrix = None;
                                }
                            } else if let Some(entry) =
                                scene.non_mesh_physics_transforms.get_mut(&update.id)
                            {
                                entry.0 = update.position;
                                entry.1 = update.rotation_deg;
                            }
                        }
                        scene.apply_host_commands(&tick.host_commands);
                        let triggers_2d = scene.step_2d_physics(dt);
                        let mut extra_anim_requests: Vec<PlaytestAnimRequest> = Vec::new();
                        if let Some(session) = scene.playtest.as_mut() {
                            for (&nid, n2) in &scene.nodes_2d {
                                if n2.enabled {
                                    session.sync_node_position(nid, [n2.pos_x, n2.pos_y, 0.0]);
                                }
                            }
                            if !triggers_2d.is_empty() {
                                if let Ok(extra_cmds) =
                                    session.fire_external_triggers(&triggers_2d)
                                {
                                    for cmd in &extra_cmds {
                                        match cmd {
                                            bbe_bb::HostCommand::PlayAnim {
                                                node_id,
                                                clip_name,
                                                looping,
                                            } => {
                                                extra_anim_requests.push(
                                                    PlaytestAnimRequest::Play {
                                                        node_id: *node_id,
                                                        clip_name: clip_name.clone(),
                                                        looping: *looping,
                                                    },
                                                );
                                            }
                                            bbe_bb::HostCommand::StopAnim { node_id } => {
                                                extra_anim_requests.push(
                                                    PlaytestAnimRequest::Stop {
                                                        node_id: *node_id,
                                                    },
                                                );
                                            }
                                            bbe_bb::HostCommand::SetAnimSpeed {
                                                node_id,
                                                speed,
                                            } => {
                                                extra_anim_requests.push(
                                                    PlaytestAnimRequest::SetSpeed {
                                                        node_id: *node_id,
                                                        speed: *speed,
                                                    },
                                                );
                                            }
                                            _ => {}
                                        }
                                    }
                                    scene.apply_host_commands(&extra_cmds);
                                }
                            }
                        }
                        for ev in tick.trigger_events.iter().chain(triggers_2d.iter()) {
                            scene.pending_console_logs.push(format!(
                                "[Trigger] Node #{} entered zone #{}",
                                ev.entered_node_id, ev.zone_node_id
                            ));
                        }
                        if tick.rotation_delta_y_deg.abs() > 1e-6 {
                            for obj in &mut scene.params.objects {
                                if obj.id != 0 {
                                    let has_phys = scene
                                        .physics_configs
                                        .get(&obj.id)
                                        .map(|p| p.enabled)
                                        .unwrap_or(false);
                                    if !has_phys {
                                        obj.rotation_deg[1] = (obj.rotation_deg[1]
                                            + tick.rotation_delta_y_deg)
                                            .rem_euclid(360.0);
                                        obj.world_matrix = None;
                                    }
                                }
                            }
                        }
                        anim_requests = tick.anim_requests;
                        anim_requests.extend(extra_anim_requests);
                    }
                    Err(e) => {
                        scene
                            .pending_console_logs
                            .push(format!("Playtest runtime error: {e}"));
                        let _ = scene.set_playtest_mode(false, "");
                        scene.input_x = 0.0;
                        scene.input_y = 0.0;
                        scene.input_pressed_mask = 0;
                    }
                }
            }
        }
        if single_frame && was_paused {
            if let Some(s) = scene.playtest.as_mut() {
                s.set_paused(true);
            }
        }
        if !anim_requests.is_empty() {
            self.apply_playtest_anim_requests(&anim_requests);
        }
        self.tick_playtest_animation(dt);
        self.sync_skin_palettes(&mut scene.params);
        let _ = self.sync_bone_attached_mesh_transforms(&mut scene.params);
    }

    fn apply_playtest_outputs(&mut self, scene: &mut super::SharedEditorScene) {
        for log in scene.drain_console_logs() {
            self.ui.log_info(log);
        }
        let ui_updates: Vec<_> = scene.pending_ui_updates.drain(..).collect();
        for ev in ui_updates {
            if let Some(node) = self.ui.scene.node_by_id_mut(ev.node_id as u32) {
                if ev.is_progress {
                    let pct = (ev.value.clamp(0.0, 1.0) * 100.0).round() as i32;
                    node.ui.text = format!("{pct}%");
                } else if (ev.value - ev.value.round()).abs() < 1e-4 {
                    node.ui.text = format!("{}", ev.value.round() as i64);
                } else {
                    node.ui.text = format!("{:.2}", ev.value);
                }
            }
        }
        for (nid, text) in scene.drain_ui_text_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.ui.text = text;
            }
        }
        for (nid, rgba) in scene.drain_ui_color_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.ui.bg_color = rgba;
            }
        }
        for (nid, pos) in scene.drain_ui_pos_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.ui.pos_x = pos[0];
                node.ui.pos_y = pos[1];
            }
        }
        for (nid, checked) in scene.drain_ui_checked_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.ui.checked = checked;
            }
        }
        for (nid, anim_opt) in scene.drain_ui_anim_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                match anim_opt {
                    Some(preset) => {
                        let kind = bbe_editor_ui::model::UiAnimKind::from_script_name(&preset);
                        node.ui.animation.kind = kind;
                        node.ui.animation.auto_play = kind != bbe_editor_ui::model::UiAnimKind::None;
                    }
                    None => {
                        node.ui.animation.kind = bbe_editor_ui::model::UiAnimKind::None;
                        node.ui.animation.auto_play = false;
                    }
                }
            }
        }
        if let Some(cam_id) = scene.take_pending_active_camera() {
            for node in &mut self.ui.scene.nodes {
                if node.kind == NodeKind::Camera {
                    node.camera.is_active = u64::from(node.id) == cam_id;
                }
            }
        }
        let bursts = scene.drain_particle_bursts();
        for (nid, count) in bursts {
            self.particle_sim
                .burst_node(&self.ui.scene, nid, (count as usize).clamp(1, 128));
        }
        for (nid, visible) in scene.drain_visibility_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid) {
                node.visible = visible;
            }
            if !visible {
                scene.params.objects.retain(|o| o.id != u64::from(nid));
            } else if !scene.params.objects.iter().any(|o| o.id == u64::from(nid)) {
                if let Some(node) = self.ui.scene.node_by_id(nid) {
                    if let Some(shape) = node.kind.primitive_shape() {
                        let eff_mat = node
                            .geometry
                            .material_override
                            .as_ref()
                            .unwrap_or(&node.material);
                        let emissive_scale = eff_mat.emissive.max(0.0);
                        let transparency = node.geometry.transparency.clamp(0.0, 1.0);
                        let (eff_opacity, eff_alpha_mode) =
                            bbe_renderer::vulkan_live::effective_alpha_and_opacity(
                                eff_mat.opacity,
                                eff_mat.alpha_mode as u32,
                                transparency,
                            );
                        let wt = self.ui.scene.world_transform(nid);
                        let wm_id = node.mesh.skeleton_id.unwrap_or(nid);
                        scene.params.objects.push(LiveSceneObject {
                            id: u64::from(nid),
                            shape,
                            position: wt.position,
                            rotation_deg: wt.rotation_deg,
                            scale: wt.scale,
                            world_matrix: Some(self.ui.scene.world_matrix(wm_id).to_cols_array_2d()),
                            base_color: eff_mat.base_color,
                            metallic: eff_mat.metallic,
                            roughness: eff_mat.roughness,
                            emissive: [
                                eff_mat.base_color[0] * emissive_scale,
                                eff_mat.base_color[1] * emissive_scale,
                                eff_mat.base_color[2] * emissive_scale,
                            ],
                            mesh_path: node.mesh.mesh_path.clone(),
                            opacity: eff_opacity,
                            alpha_mode: eff_alpha_mode,
                            alpha_cutoff: eff_mat.alpha_cutoff.clamp(0.0, 1.0),
                            cull_mode: editor_cull_to_renderer(
                                eff_mat.cull_mode,
                                node.mesh.double_sided,
                            ),
                            double_sided: eff_mat.cull_mode == CullMode::Disabled
                                || node.mesh.double_sided,
                            cast_shadows: node.mesh.cast_shadow,
                            receive_shadows: node.mesh.receive_shadows,
                            transparency,
                            visibility_range_begin: node.geometry.visibility_range_begin.max(0.0),
                            visibility_range_end: node.geometry.visibility_range_end.max(0.0),
                            lod_bias: node.geometry.lod_bias.clamp(0.001, 128.0),
                            extra_cull_margin: node.geometry.extra_cull_margin.max(0.0),
                            render_layers: node.geometry.render_layers,
                            skeleton_id: node.mesh.skeleton_id,
                            ..LiveSceneObject::default()
                        });
                    }
                }
            }
        }
        for ev in scene.drain_light_updates() {
            match ev {
                super::LightUpdateEvent::Enabled { node_id, enabled } => {
                    if let Some(node) = self.ui.scene.node_by_id_mut(node_id) {
                        node.light.enabled = enabled;
                    }
                    if !enabled {
                        scene.params.lights.retain(|l| l.id != u64::from(node_id));
                    }
                }
                super::LightUpdateEvent::Intensity { node_id, intensity } => {
                    if let Some(node) = self.ui.scene.node_by_id_mut(node_id) {
                        node.light.intensity = intensity.max(0.0);
                    }
                    if let Some(light) = scene.params.lights.iter_mut().find(|l| l.id == u64::from(node_id)) {
                        light.intensity = intensity.max(0.0);
                    }
                }
                super::LightUpdateEvent::Color { node_id, color } => {
                    if let Some(node) = self.ui.scene.node_by_id_mut(node_id) {
                        node.light.color = color;
                    }
                    if let Some(light) = scene.params.lights.iter_mut().find(|l| l.id == u64::from(node_id)) {
                        light.color = color;
                    }
                }
                super::LightUpdateEvent::Range { node_id, range } => {
                    if let Some(node) = self.ui.scene.node_by_id_mut(node_id) {
                        node.light.range = range.max(0.1);
                    }
                    if let Some(light) = scene.params.lights.iter_mut().find(|l| l.id == u64::from(node_id)) {
                        light.range = range.max(0.1);
                    }
                }
            }
        }
        if scene.take_pending_restart_scene() {
            if let Some(proj) = self.ui.active_project.clone() {
                let name = self.ui.active_scene_name.clone();
                if let Ok(doc) = self.ui.storage.load_scene(&proj, &name) {
                    self.ui.scene = doc;
                    self.revalidate_selected_node();
                }
            }
            let _ = scene.set_playtest_mode(false, "");
            self.sync_scene_metadata_for_playtest(scene);
            let script = self.ui.scene.main_script.clone();
            let msg = scene.set_playtest_mode(true, &script);
            if !msg.starts_with("OK:") {
                self.ui.log_error(msg);
            } else {
                if let (Some(proj), Some(session)) = (
                    self.ui.active_project.as_deref(),
                    scene.playtest.as_mut(),
                ) {
                    session.set_user_data_dir(
                        self.ui.storage.project_dir(proj).join("user_data"),
                    );
                }
                self.ui.log_info("Restarted current scene".to_string());
            }
            return;
        }
        for scene_idx in scene.drain_scene_loads() {
            if let Some(proj) = self.ui.active_project.clone() {
                let scenes = self.ui.storage.list_scenes(&proj);
                if let Some(name) = scenes.get(scene_idx as usize) {
                    if let Ok(doc) = self.ui.storage.load_scene(&proj, name) {
                        self.ui.scene = doc;
                        self.ui.active_scene_name = name.clone();
                        self.revalidate_selected_node();
                        self.ui.log_info(format!("Loaded scene '{name}'"));
                        let _ = scene.set_playtest_mode(false, "");
                        self.sync_scene_metadata_for_playtest(scene);
                        let script = self.ui.scene.main_script.clone();
                        let msg = scene.set_playtest_mode(true, &script);
                        if !msg.starts_with("OK:") {
                            self.ui.log_error(msg);
                        } else if let Some(session) = scene.playtest.as_mut() {
                            session.set_user_data_dir(
                                self.ui.storage.project_dir(&proj).join("user_data"),
                            );
                        }
                        return;
                    }
                }
            }
        }
        if let Some(raw_name) = scene.take_pending_scene_name() {
            let name = raw_name
                .trim()
                .trim_end_matches(".json")
                .trim_end_matches(".scene")
                .to_string();
            if let Some(proj) = self.ui.active_project.clone() {
                let loaded = self.ui.storage.load_scene(&proj, &name).or_else(|orig_err| {
                    let bbscene = self.ui.storage.project_dir(&proj).join("scenes/main.bbscene");
                    if name.eq_ignore_ascii_case("main") && bbscene.is_file() {
                        std::fs::read_to_string(&bbscene)
                            .map_err(|e| e.to_string())
                            .and_then(|s| {
                                serde_json::from_str::<bbe_editor_ui::SceneDocument>(&s)
                                    .map_err(|e| e.to_string())
                            })
                    } else {
                        Err(orig_err)
                    }
                });
                match loaded {
                    Ok(doc) => {
                        self.ui.scene = doc;
                        self.ui.active_scene_name = name.clone();
                        self.revalidate_selected_node();
                        self.ui.log_info(format!("Loaded scene '{name}'"));
                        let _ = scene.set_playtest_mode(false, "");
                        self.sync_scene_metadata_for_playtest(scene);
                        let script = self.ui.scene.main_script.clone();
                        let msg = scene.set_playtest_mode(true, &script);
                        if !msg.starts_with("OK:") {
                            self.ui.log_error(msg);
                        } else if let Some(session) = scene.playtest.as_mut() {
                            session.set_user_data_dir(
                                self.ui.storage.project_dir(&proj).join("user_data"),
                            );
                        }
                        return;
                    }
                    Err(err) => {
                        self.ui.log_error(format!("Failed to load scene '{name}': {err}"));
                    }
                }
            }
        }
        for (name, offset) in scene.drain_scene_instances() {
            if let Some(proj) = self.ui.active_project.clone() {
                match self.ui.storage.load_scene(&proj, &name) {
                    Ok(doc) => {
                        let mut id_map = std::collections::HashMap::new();
                        let mut next_id = self
                            .ui
                            .scene
                            .nodes
                            .iter()
                            .map(|n| n.id)
                            .max()
                            .unwrap_or(0)
                            + 1;
                        for n in &doc.nodes {
                            id_map.insert(n.id, next_id);
                            next_id += 1;
                        }
                        for mut n in doc.nodes {
                            let is_root = n.parent_id.is_none();
                            n.id = id_map[&n.id];
                            n.parent_id = n.parent_id.and_then(|pid| id_map.get(&pid).copied());
                            if is_root {
                                n.transform.position[0] += offset[0];
                                n.transform.position[1] += offset[1];
                                n.transform.position[2] += offset[2];
                            }
                            self.ui.scene.nodes.push(n);
                        }
                        self.ui.log_info(format!("Instanced scene '{name}'"));
                    }
                    Err(err) => {
                        self.ui.log_error(format!("Failed to instance scene '{name}': {err}"));
                    }
                }
            }
        }
        for (&nid, n2) in &scene.nodes_2d {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.node_2d.position = [n2.pos_x, n2.pos_y];
                node.node_2d.rotation_deg = n2.rot_deg;
                node.visible = n2.enabled;
            }
        }
        let mut updated_roots: Vec<u32> = Vec::new();
        for (&nid, &(pos, rot, scale)) in &scene.non_mesh_physics_transforms {
            let uid = nid as u32;
            let parent_id = self.ui.scene.node_by_id(uid).and_then(|n| n.parent_id);
            let (lpos, lrot, lscale) = if let Some(pid) = parent_id {
                let pwt = self.ui.scene.world_transform(pid);
                world_to_local_trs(pos, rot, scale, pwt.position, pwt.rotation_deg, pwt.scale)
            } else {
                (pos, rot, scale)
            };
            if let Some(node) = self.ui.scene.node_by_id_mut(uid) {
                node.transform.position = lpos;
                node.transform.rotation_deg = lrot;
                node.transform.scale = lscale;
                updated_roots.push(uid);
            }
        }
        for rid in updated_roots {
            for mid in self.ui.scene.descendant_mesh_ids(rid) {
                let cwt = self.ui.scene.world_transform(mid);
                if let Some(obj) = scene.params.objects.iter_mut().find(|o| o.id == mid as u64) {
                    let wm_id = obj.skeleton_id.unwrap_or(mid);
                    obj.position = cwt.position;
                    obj.rotation_deg = cwt.rotation_deg;
                    obj.scale = cwt.scale;
                    obj.world_matrix = Some(self.ui.scene.world_matrix(wm_id).to_cols_array_2d());
                }
            }
        }
        for obj in &scene.params.objects {
            let uid = obj.id as u32;
            if !self.has_ancestor_with_enabled_model_collider(uid)
                && !self.has_bone_ancestor(uid)
                && !self.has_character_body_ancestor(uid)
            {
                let parent_id = self.ui.scene.node_by_id(uid).and_then(|n| n.parent_id);
                let (lpos, lrot, lscale) = if let Some(pid) = parent_id {
                    let pwt = self.ui.scene.world_transform(pid);
                    world_to_local_trs(
                        obj.position,
                        obj.rotation_deg,
                        obj.scale,
                        pwt.position,
                        pwt.rotation_deg,
                        pwt.scale,
                    )
                } else {
                    (obj.position, obj.rotation_deg, obj.scale)
                };
                if let Some(node) = self.ui.scene.node_by_id_mut(uid) {
                    node.transform.position = lpos;
                    node.transform.rotation_deg = lrot;
                    node.transform.scale = lscale;
                }
            }
        }
        for (nid, pos) in scene.drain_camera_pos_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.transform.position = pos;
            }
        }
        for (nid, rot_deg) in scene.drain_camera_rot_updates() {
            if let Some(node) = self.ui.scene.node_by_id_mut(nid as u32) {
                node.transform.rotation_deg = rot_deg;
            }
        }
        let cam_ids: Vec<u32> = self
            .ui
            .scene
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Camera)
            .map(|n| n.id)
            .collect();
        for cid in cam_ids {
            let wt = self.ui.scene.world_transform(cid);
            if let Some(cam) = scene.camera_nodes.get_mut(&u64::from(cid)) {
                cam.position = wt.position;
                cam.rotation_deg = wt.rotation_deg;
                if let Some(node) = self.ui.scene.node_by_id(cid) {
                    cam.is_main = node.camera.is_active;
                    cam.enabled = self.ui.scene.is_effectively_visible(cid);
                    cam.near_clip = node.camera.near_clip;
                    cam.far_clip = node.camera.far_clip;
                    cam.orthographic = node.camera.orthographic;
                    cam.ortho_size = node.camera.ortho_size;
                    cam.cull_mask = node.camera.cull_mask;
                    cam.clear_color = node.camera.clear_color;
                    cam.priority = node.camera.priority;
                }
            }
        }
        scene.params.active_camera_override = self.ui.active_camera_3d().map(|cam| {
            let wt = self.ui.scene.world_transform(cam.id);
            let clear_color = if cam.camera.clear_color != [0.08, 0.10, 0.14] {
                Some(cam.camera.clear_color)
            } else {
                None
            };
            bbe_renderer::PlaytestCameraOverride {
                position: wt.position,
                rotation_deg: wt.rotation_deg,
                fov_deg: cam.camera.fov_deg,
                near_clip: cam.camera.near_clip,
                far_clip: cam.camera.far_clip,
                cull_mask: cam.camera.cull_mask,
                orthographic: cam.camera.orthographic,
                ortho_size: cam.camera.ortho_size,
                clear_color,
            }
        });
        self.ui.scene.environment.time_of_day = scene.params.time_of_day_hours;
    }

    fn snapshot_playtest_editor_state(&mut self) {
        self.saved_playtest_doc = Some(self.ui.scene.clone());
        self.saved_playtest_scene_name = Some(self.ui.active_scene_name.clone());
        self.saved_playtest_dirty = self.ui.dirty;
        self.saved_playtest_undo_stack = Some(std::mem::take(&mut self.ui.undo_stack));
        self.saved_playtest_multi_selected =
            Some(self.ui.explorer_state.multi_selected_ids.clone());
        self.saved_playtest_collapsed_nodes = Some(self.ui.collapsed_nodes.clone());
        self.saved_playtest_script_tab = Some(self.ui.active_script_tab);
    }

    fn restore_playtest_editor_state(&mut self) {
        if let Some(doc) = self.saved_playtest_doc.take() {
            self.ui.scene = doc;
        }
        if let Some(name) = self.saved_playtest_scene_name.take() {
            self.ui.active_scene_name = name;
        }
        if let Some(undo_stack) = self.saved_playtest_undo_stack.take() {
            self.ui.undo_stack = undo_stack;
        }
        if let Some(multi) = self.saved_playtest_multi_selected.take() {
            self.ui.explorer_state.multi_selected_ids = multi;
        }
        if let Some(collapsed) = self.saved_playtest_collapsed_nodes.take() {
            self.ui.collapsed_nodes = collapsed;
        }
        if let Some(tab) = self.saved_playtest_script_tab.take() {
            self.ui.active_script_tab = tab;
        }
        self.ui.dirty = self.saved_playtest_dirty;
        self.saved_playtest_dirty = false;
        self.revalidate_selected_node();
    }

    fn consume_stop_audio_requested(&mut self) -> bool {
        let requested = self.stop_audio_requested;
        self.stop_audio_requested = false;
        requested
    }

    fn rotate_editor_camera(
        params: &mut bbe_renderer::LiveSceneParams,
        dx: f32,
        dy: f32,
        locked_to_selection: bool,
    ) {
        if locked_to_selection {
            params.orbit(dx, dy, 0.0);
        } else {
            let eye = params.camera_position();
            let dist = params.camera_dist.max(0.15);
            params.orbit(dx, dy, 0.0);
            let new_offset = params.camera_position() - params.camera_target();
            let new_forward = (-new_offset).normalize_or_zero();
            if new_forward.length_squared() > 1e-6 {
                params.camera_target = (eye + new_forward * dist).to_array();
            }
            params.focus_target_goal = None;
        }
    }

    fn reanchor_camera_for_joystick(params: &mut bbe_renderer::LiveSceneParams) {
        if params.camera_dist > 12.0 {
            let eye = params.camera_position();
            let forward = (params.camera_target() - eye).normalize_or_zero();
            if forward.length_squared() > 1e-6 {
                params.camera_dist = 8.0;
                params.camera_target = (eye + forward * params.camera_dist).to_array();
                params.focus_distance_goal = None;
                params.focus_target_goal = None;
            }
        }
    }

    fn end_pinch_gesture(&mut self) {
        self.pinch_in_viewport = None;
    }

    fn resolve_pinch_zoom(
        &mut self,
        scale_factor: f32,
        pan_dx_px: f32,
        pan_dy_px: f32,
        focus_x_px: f32,
        focus_y_px: f32,
    ) -> Option<(f32, [f32; 2], f32, f32)> {
        self.suppress_next_tap_pick = true;
        if !focus_x_px.is_finite() || !focus_y_px.is_finite() {
            return None;
        }
        if self.ui.active_project.is_none()
            || self.ui.playtest_running
            || self.ui.any_modal_open()
        {
            return None;
        }
        let ppp = self.effective_ppp();
        let vp_rect = self.last_viewport_rect_logical;
        let vp_valid = vp_rect.is_finite() && vp_rect.width() > 1.0 && vp_rect.height() > 1.0;
        let pos = egui::pos2(focus_x_px / ppp, focus_y_px / ppp);
        if self.pinch_in_viewport.is_none() {
            let in_vp = vp_valid && vp_rect.contains(pos);
            self.pinch_in_viewport = Some(in_vp);
        }
        if self.pinch_in_viewport != Some(true) {
            return None;
        }
        if self.ui.workspace_mode == WorkspaceMode::Mode2D {
            if scale_factor.is_finite() && scale_factor > 0.0 {
                self.ui.canvas_2d_zoom = (self.ui.canvas_2d_zoom * scale_factor).clamp(0.25, 4.0);
            }
            if pan_dx_px.is_finite() && pan_dy_px.is_finite() {
                self.ui.canvas_2d_pan += egui::vec2(pan_dx_px / ppp, pan_dy_px / ppp);
            }
            return None;
        }
        let focus_offset = if vp_valid {
            let fx = ((pos.x - vp_rect.center().x) / (vp_rect.width() * 0.5)).clamp(-1.0, 1.0);
            let fy = ((vp_rect.center().y - pos.y) / (vp_rect.height() * 0.5)).clamp(-1.0, 1.0);
            [fx, fy]
        } else {
            [0.0, 0.0]
        };
        let zs = self.ui.settings.zoom_sensitivity.clamp(0.25, 4.0);
        let ps = self.ui.settings.pan_sensitivity.clamp(0.25, 4.0);
        Some((ppp, focus_offset, zs, ps))
    }

    fn apply_pinch_to_scene(
        scene: &mut super::SharedEditorScene,
        scale_factor: f32,
        pan_dx_px: f32,
        pan_dy_px: f32,
        ppp: f32,
        focus_offset: [f32; 2],
        zoom_sens: f32,
        pan_sens: f32,
    ) {
        scene.params.focus_yaw_goal = None;
        scene.params.focus_pitch_goal = None;
        let locked = scene.params.camera_locked_to_selection;
        if scale_factor.is_finite() && scale_factor > 0.0 {
            let sf = scale_factor.clamp(0.5, 2.0);
            if (sf - 1.0).abs() > 1e-4 {
                let adjusted_sf = sf.powf(zoom_sens).clamp(0.5, 2.0);
                let old_dist = scene.params.camera_dist;
                scene.params.zoom_infinite(adjusted_sf);
                scene.params.camera_far = scene
                    .params
                    .camera_far
                    .max((scene.params.camera_dist * 2.0).min(5000.0));
                if !locked {
                    let new_dist = scene.params.camera_dist;
                    let fov_half_tan =
                        (scene.params.camera_fov_deg.clamp(20.0, 110.0).to_radians() * 0.5).tan();
                    let shift_factor = ((old_dist - new_dist) * fov_half_tan)
                        .clamp(-old_dist * 0.35, old_dist * 0.35);
                    if shift_factor.abs() > 1e-5
                        && (focus_offset[0].abs() > 1e-3 || focus_offset[1].abs() > 1e-3)
                    {
                        let aspect = scene.aspect.max(0.2);
                        scene.params.pan_camera(
                            focus_offset[0] * shift_factor * aspect,
                            focus_offset[1] * shift_factor,
                        );
                    }
                }
            }
        }
        if !locked && pan_dx_px.is_finite() && pan_dy_px.is_finite() {
            let pan_scale = (scene.params.camera_dist * 0.0018).clamp(0.0005, 5.0) * pan_sens;
            let dx = -(pan_dx_px / ppp) * pan_scale;
            let dy = (pan_dy_px / ppp) * pan_scale;
            if dx.abs() > 1e-5 || dy.abs() > 1e-5 {
                scene.params.set_camera_lock(false, None);
                scene.params.pan_camera(dx, dy);
            }
        }
    }

    fn evaluate_playtest_pointers(&mut self, scene: &mut super::SharedEditorScene) {
        self.ui.pressed_ui_buttons.clear();
        scene.input_x = 0.0;
        scene.input_y = 0.0;
        self.ui.joystick_axis = [0.0, 0.0];
        scene.input_pressed_mask = 0;
    }

    fn handle_multi_touch(
        &mut self,
        scene: &mut super::SharedEditorScene,
        pointer_id: i32,
        action: i32,
        x_px: f32,
        y_px: f32,
    ) {
        if !self.ui.playtest_running {
            return;
        }
        let ppp = self.effective_ppp();
        match action {
            0 | 2 => {
                if x_px.is_finite() && y_px.is_finite() {
                    let lx = x_px / ppp;
                    let ly = y_px / ppp;
                    self.playtest_pointers.insert(pointer_id, (lx, ly));
                    self.ui.playtest_touches.insert(pointer_id, [lx, ly]);
                    self.ui
                        .playtest_touch_events
                        .push((pointer_id, action as u8, [lx, ly]));
                }
            }
            1 | 3 => {
                let lx = if x_px.is_finite() { x_px / ppp } else { 0.0 };
                let ly = if y_px.is_finite() { y_px / ppp } else { 0.0 };
                self.playtest_pointers.remove(&pointer_id);
                self.ui.playtest_touches.remove(&pointer_id);
                self.ui
                    .playtest_touch_events
                    .push((pointer_id, action as u8, [lx, ly]));
            }
            _ => return,
        }
        if self.ui.playtest_paused {
            return;
        }
        self.evaluate_playtest_pointers(scene);
    }

    fn clamp_cursor_px(&self, x_px: f32, y_px: f32) -> [f32; 2] {
        let max_x = self.screen_px[0].max(1) as f32;
        let max_y = self.screen_px[1].max(1) as f32;
        [x_px.clamp(0.0, max_x), y_px.clamp(0.0, max_y)]
    }

    fn map_android_mouse_button(button: i32) -> Option<egui::PointerButton> {
        match button {
            1 => Some(egui::PointerButton::Primary),
            2 => Some(egui::PointerButton::Secondary),
            4 => Some(egui::PointerButton::Middle),
            8 => Some(egui::PointerButton::Extra1),
            16 => Some(egui::PointerButton::Extra2),
            _ => None,
        }
    }

    fn handle_mouse_relative(&mut self, dx: f32, dy: f32, button_state: i32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        if self.ui.playtest_running && !self.ui.playtest_paused {
            if let Ok(mut scene) = super::scene_state().lock() {
                scene.playtest_mouse_dx += dx;
                scene.playtest_mouse_dy += dy;
            }
            return;
        }
        if (button_state & 2) != 0 {
            let sens = self.ui.settings.orbit_sensitivity.clamp(0.25, 4.0) * 0.005;
            let y_sign = if self.ui.settings.invert_orbit_y { -1.0 } else { 1.0 };
            if let Ok(mut scene) = super::scene_state().lock() {
                let locked = self.ui.camera_locked_to_selection;
                Self::rotate_editor_camera(
                    &mut scene.params,
                    dx * sens,
                    dy * sens * y_sign,
                    locked,
                );
            }
            return;
        }
        if (button_state & 4) != 0 {
            let ppp = self.effective_ppp();
            let pan_sens = self.ui.settings.pan_sensitivity.clamp(0.25, 4.0);
            if let Ok(mut scene) = super::scene_state().lock() {
                if !scene.params.camera_locked_to_selection {
                    let pan_scale =
                        (scene.params.camera_dist * 0.0018).clamp(0.0005, 5.0) * pan_sens;
                    let pdx = -(dx / ppp) * pan_scale;
                    let pdy = (dy / ppp) * pan_scale;
                    if pdx.abs() > 1e-5 || pdy.abs() > 1e-5 {
                        scene.params.set_camera_lock(false, None);
                        scene.params.pan_camera(pdx, pdy);
                    }
                }
            }
            return;
        }
        let base = self.mouse_cursor_px.unwrap_or([
            self.screen_px[0].max(1) as f32 * 0.5,
            self.screen_px[1].max(1) as f32 * 0.5,
        ]);
        let next = self.clamp_cursor_px(base[0] + dx, base[1] + dy);
        self.mouse_cursor_px = Some(next);
        let ppp = self.effective_ppp();
        self.egui_ctx.set_pixels_per_point(ppp);
        self.pending_events
            .push(egui::Event::PointerMoved(egui::pos2(next[0] / ppp, next[1] / ppp)));
    }

    fn handle_mouse_scroll(&mut self, hscroll: f32, vscroll: f32, x_px: f32, y_px: f32) {
        if !hscroll.is_finite() || !vscroll.is_finite() {
            return;
        }
        let cursor_px = if x_px.is_finite() && y_px.is_finite() {
            Some([x_px, y_px])
        } else {
            self.mouse_cursor_px
        };
        let ppp = self.effective_ppp();
        self.egui_ctx.set_pixels_per_point(ppp);
        let over_3d_viewport = cursor_px.is_some_and(|[cx, cy]| {
            !self.ui.playtest_running
                && !self.ui.any_modal_open()
                && self.ui.active_project.is_some()
                && self.ui.workspace_mode == WorkspaceMode::Mode3D
                && self.last_viewport_rect_logical.is_finite()
                && self.last_viewport_rect_logical.width() > 1.0
                && self.last_viewport_rect_logical.height() > 1.0
                && self
                    .last_viewport_rect_logical
                    .contains(egui::pos2(cx / ppp, cy / ppp))
        });
        if over_3d_viewport && vscroll.abs() > 1e-4 {
            let zoom_sens = self.ui.settings.zoom_sensitivity.clamp(0.25, 4.0);
            let sf = (vscroll * zoom_sens * 0.12).exp().clamp(0.5, 2.0);
            if let Ok(mut scene) = super::scene_state().lock() {
                scene.params.zoom_infinite(sf);
                scene.params.camera_far = scene
                    .params
                    .camera_far
                    .max((scene.params.camera_dist * 2.0).min(5000.0));
            }
            return;
        }
        self.pending_events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(hscroll, vscroll),
            modifiers: egui::Modifiers::NONE,
        });
    }

    fn handle_mouse_hover(&mut self, x_px: f32, y_px: f32, _button_state: i32) {
        if !x_px.is_finite() || !y_px.is_finite() {
            return;
        }
        let next = self.clamp_cursor_px(x_px, y_px);
        self.mouse_cursor_px = Some(next);
        let ppp = self.effective_ppp();
        self.egui_ctx.set_pixels_per_point(ppp);
        self.pending_events
            .push(egui::Event::PointerMoved(egui::pos2(next[0] / ppp, next[1] / ppp)));
    }

    fn handle_mouse_button(
        &mut self,
        x_px: f32,
        y_px: f32,
        button: i32,
        pressed: bool,
        _button_state: i32,
    ) {
        let next = if x_px.is_finite() && y_px.is_finite() {
            let clamped = self.clamp_cursor_px(x_px, y_px);
            self.mouse_cursor_px = Some(clamped);
            clamped
        } else {
            self.mouse_cursor_px.unwrap_or([
                self.screen_px[0].max(1) as f32 * 0.5,
                self.screen_px[1].max(1) as f32 * 0.5,
            ])
        };
        let ppp = self.effective_ppp();
        self.egui_ctx.set_pixels_per_point(ppp);
        let pos = egui::pos2(next[0] / ppp, next[1] / ppp);
        self.pending_events.push(egui::Event::PointerMoved(pos));
        if let Some(egui_button) = Self::map_android_mouse_button(button) {
            self.pending_events.push(egui::Event::PointerButton {
                pos,
                button: egui_button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
    }

    fn handle_stylus_event(
        &mut self,
        action: i32,
        x_px: f32,
        y_px: f32,
        pressure: f32,
        tilt: f32,
        _pointer_id: i32,
    ) {
        if action == 10 {
            self.pending_events.push(egui::Event::PointerGone);
            return;
        }
        if !x_px.is_finite() || !y_px.is_finite() {
            return;
        }
        let _ = (
            if pressure.is_finite() {
                pressure.clamp(0.0, 1.0)
            } else {
                0.0
            },
            if tilt.is_finite() {
                tilt.clamp(-1.5708, 1.5708)
            } else {
                0.0
            },
        );
        match action {
            0 | 1 | 2 | 3 => {
                self.push_pointer_event(action, x_px, y_px);
            }
            7 | 9 => {
                let next = self.clamp_cursor_px(x_px, y_px);
                self.mouse_cursor_px = Some(next);
                let ppp = self.effective_ppp();
                self.egui_ctx.set_pixels_per_point(ppp);
                self.pending_events
                    .push(egui::Event::PointerMoved(egui::pos2(next[0] / ppp, next[1] / ppp)));
            }
            _ => {}
        }
    }

    fn dispatch_queued_input_event(&mut self, ev: crate::input_queue::QueuedInputEvent) {
        match ev {
            crate::input_queue::QueuedInputEvent::Pointer {
                action,
                x_px,
                y_px,
                pointer_id: _,
            } => {
                self.push_pointer_event(action, x_px, y_px);
            }
            crate::input_queue::QueuedInputEvent::PinchZoom {
                scale_factor,
                pan_dx,
                pan_dy,
                focus_x,
                focus_y,
            } => {
                if let Some((ppp, focus_offset, zoom_sens, pan_sens)) =
                    self.resolve_pinch_zoom(scale_factor, pan_dx, pan_dy, focus_x, focus_y)
                {
                    if let Ok(mut scene) = super::scene_state().lock() {
                        StudioHost::apply_pinch_to_scene(
                            &mut scene,
                            scale_factor,
                            pan_dx,
                            pan_dy,
                            ppp,
                            focus_offset,
                            zoom_sens,
                            pan_sens,
                        );
                    }
                }
            }
            crate::input_queue::QueuedInputEvent::PinchEnd => {
                self.end_pinch_gesture();
            }
            crate::input_queue::QueuedInputEvent::MultiTouch {
                pointer_id,
                action,
                x,
                y,
            } => {
                if let Ok(mut scene) = super::scene_state().lock() {
                    self.handle_multi_touch(&mut scene, pointer_id, action, x, y);
                }
            }
            crate::input_queue::QueuedInputEvent::TextInput(text) => {
                self.push_text_input(&text);
            }
            crate::input_queue::QueuedInputEvent::KeyEvent { key_code, pressed } => {
                self.push_key_event(key_code, pressed);
            }
            crate::input_queue::QueuedInputEvent::KeyWithMeta {
                key_code,
                is_down,
                meta_state,
            } => {
                self.push_key_event_with_meta(key_code, is_down, meta_state);
            }
            crate::input_queue::QueuedInputEvent::ClearTextFocus => {
                if let Some(focused_id) = self.egui_ctx.memory(|m| m.focused()) {
                    self.egui_ctx.memory_mut(|m| m.surrender_focus(focused_id));
                }
                self.ui.script_editor_focused = false;
                self.ui.shader_editor_focused = false;
                self.wants_keyboard = false;
            }
            crate::input_queue::QueuedInputEvent::MoveCursor { delta } => {
                self.apply_move_cursor(delta);
            }
            crate::input_queue::QueuedInputEvent::MouseRelative {
                dx,
                dy,
                button_state,
            } => {
                self.handle_mouse_relative(dx, dy, button_state);
            }
            crate::input_queue::QueuedInputEvent::MouseScroll {
                hscroll,
                vscroll,
                x_px,
                y_px,
            } => {
                self.handle_mouse_scroll(hscroll, vscroll, x_px, y_px);
            }
            crate::input_queue::QueuedInputEvent::MouseHover {
                x_px,
                y_px,
                button_state,
            } => {
                self.handle_mouse_hover(x_px, y_px, button_state);
            }
            crate::input_queue::QueuedInputEvent::MouseButton {
                x_px,
                y_px,
                button,
                pressed,
                button_state,
            } => {
                self.handle_mouse_button(x_px, y_px, button, pressed, button_state);
            }
            crate::input_queue::QueuedInputEvent::Stylus {
                action,
                x_px,
                y_px,
                pressure,
                tilt,
                pointer_id,
            } => {
                self.handle_stylus_event(action, x_px, y_px, pressure, tilt, pointer_id);
            }
        }
    }

    #[cfg(test)]
    pub fn render_frame(&mut self) -> bool {
        (self.render_frame_packed(0) & crate::frame_status::FRAME_STATUS_WANTS_KEYBOARD) != 0
    }

    pub fn render_frame_packed(&mut self, frame_time_nanos: i64) -> i32 {
        let now = Instant::now();
        let mut scratch = std::mem::take(&mut self.input_scratch);
        scratch.clear();
        crate::input_queue::global_input_queue().drain_into(&mut scratch);
        for ev in scratch.drain(..) {
            self.dispatch_queued_input_event(ev);
        }
        self.input_scratch = scratch;
        self.poll_pending_model_imports();
        self.sync_import_progress_from_bridge();
        let dt = if frame_time_nanos > 0 {
            let computed = if self.last_frame_time_nanos > 0
                && frame_time_nanos > self.last_frame_time_nanos
            {
                ((frame_time_nanos - self.last_frame_time_nanos) as f64 * 1e-9) as f32
            } else {
                (now - self.last_frame).as_secs_f32()
            };
            self.last_frame_time_nanos = frame_time_nanos;
            computed.clamp(1e-4, 0.1)
        } else {
            (now - self.last_frame).as_secs_f32().clamp(1e-4, 0.1)
        };
        self.last_frame = now;
        let ppp_joy = self.effective_ppp();
        let insets = crate::input_queue::atomic_insets();
        self.ime_bottom_px = insets.ime_bottom_px();
        self.ui.ime_inset_px = (self.ime_bottom_px.max(0) as f32) / ppp_joy;
        if let Some((active, ox, oy, dx, dy)) = insets.take_editor_joystick_update() {
            let (resolved_ox, resolved_oy, resolved_dx, resolved_dy) =
                if active && dx == 0.0 && dy == 0.0 {
                    if let Some([left, top, right, bottom]) = self.viewport_rect_px {
                        let vw = right - left;
                        let vh = bottom - top;
                        if vw > 150.0 * ppp_joy && vh > 120.0 * ppp_joy {
                            let cx = left + 86.0 * ppp_joy;
                            let cy = bottom - 52.0 * ppp_joy;
                            let max_r = (34.0 * ppp_joy).max(1.0);
                            let rx = ox - cx;
                            let ry = oy - cy;
                            let dist = (rx * rx + ry * ry).sqrt();
                            let (nx, ny) = if dist > max_r && dist > 1e-4 {
                                (rx / dist, ry / dist)
                            } else {
                                (rx / max_r, ry / max_r)
                            };
                            (cx, cy, nx.clamp(-1.0, 1.0), ny.clamp(-1.0, 1.0))
                        } else {
                            (ox, oy, 0.0, 0.0)
                        }
                    } else {
                        (ox, oy, 0.0, 0.0)
                    }
                } else if active {
                    (ox, oy, dx.clamp(-1.0, 1.0), dy.clamp(-1.0, 1.0))
                } else {
                    (ox, oy, 0.0, 0.0)
                };
            self.editor_joystick_state =
                (active, resolved_ox, resolved_oy, resolved_dx, resolved_dy);
        }
        let (joy_active, joy_ox, joy_oy, joy_dx, joy_dy) = self.editor_joystick_state;
        let joy_allowed_now =
            joy_active && !self.ui.playtest_running && self.ui.workspace_mode == WorkspaceMode::Mode3D;
        if joy_allowed_now {
            self.ui.editor_joystick_active = true;
            self.ui.editor_joystick_origin_logical = [joy_ox / ppp_joy, joy_oy / ppp_joy];
            self.ui.editor_joystick_axis = [joy_dx, joy_dy];
            if let Ok(mut scene) = super::scene_state().lock() {
                Self::reanchor_camera_for_joystick(&mut scene.params);
                let mag = (joy_dx * joy_dx + joy_dy * joy_dy).sqrt().min(1.0);
                if mag > 0.03 {
                    let yaw = scene.params.camera_yaw;
                    let pitch = scene.params.camera_pitch.clamp(-1.553, 1.553);
                    let cp = pitch.cos();
                    let sp = pitch.sin();
                    let forward = Vec3::new(-cp * yaw.sin(), -sp, -cp * yaw.cos()).normalize_or_zero();
                    let right = Vec3::new(yaw.cos(), 0.0, -yaw.sin());
                    let speed = 9.0 * (0.25 + 0.75 * mag);
                    let move_dir = forward * (-joy_dy) + right * joy_dx;
                    let delta = move_dir * (speed * dt);
                    scene.params.camera_target[0] += delta.x;
                    scene.params.camera_target[1] += delta.y;
                    scene.params.camera_target[2] += delta.z;
                    scene.params.focus_target_goal = None;
                    scene.params.camera_locked_to_selection = false;
                }
            }
            let mag = (joy_dx * joy_dx + joy_dy * joy_dy).sqrt().min(1.0);
            if mag > 0.03 && self.ui.camera_locked_to_selection {
                self.ui.camera_locked_to_selection = false;
                bbe_editor_ui::viewport::set_camera_focus_lock(&self.egui_ctx, false);
            }
        } else {
            self.ui.editor_joystick_active = false;
            self.ui.editor_joystick_axis = [0.0, 0.0];
        }
        self.was_editor_joystick_active = joy_allowed_now;
        let inst_fps = (1.0 / dt).clamp(1.0, 240.0);
        self.smoothed_fps = self.smoothed_fps * 0.9 + inst_fps * 0.1;
        if now.duration_since(self.last_fps_display_update).as_secs_f32() >= 0.25 {
            self.displayed_fps = self.smoothed_fps;
            self.last_fps_display_update = now;
        }

        let ppp = self.effective_ppp();
        let screen_w = self.screen_px[0].max(1);
        let screen_h = self.screen_px[1].max(1);
        let logical_size = egui::vec2(screen_w as f32 / ppp, screen_h as f32 / ppp);

        let mut raw_input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, logical_size)),
            time: Some((now - self.start_time).as_secs_f64()),
            predicted_dt: dt,
            max_texture_side: Some(2048),
            events: std::mem::take(&mut self.pending_events),
            ..Default::default()
        };
        raw_input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);

        let (yaw, pitch, camera_dist) = if let Ok(scene) = super::scene_state().lock() {
            if self.ui.signing_key_vault_dir.is_none() {
                self.ui.signing_key_vault_dir = scene.signing_key_vault_dir.clone();
            }
            if self.ui.android_template_apk_path.is_none() {
                self.ui.android_template_apk_path = scene.android_template_apk_path.clone();
            }
            (
                scene.params.camera_yaw,
                scene.params.camera_pitch,
                scene.params.camera_dist,
            )
        } else {
            (0.0, 0.14, self.ui.camera_dist)
        };
        self.ui.camera_dist = camera_dist;
        let backend_label = super::active_backend_label();

        let mut frame_out = StudioFrameOutput {
            viewport_rect_px: None,
            wants_keyboard: false,
            actions: Vec::new(),
        };
        if !self.ui.playtest_paused {
            self.particle_sim.step(
                &self.ui.scene,
                self.ui.selected_node_id,
                self.ui.particle_burst_timer,
                dt,
            );
        }
        let ui_ref = &mut self.ui;
        let displayed_fps = self.displayed_fps;
        let mut base_shape_count: Option<usize> = None;
        let full_output = self.egui_ctx.run(raw_input, |ctx| {
            frame_out = ui_ref.update_frame(
                ctx,
                [screen_w, screen_h],
                ppp,
                displayed_fps,
                backend_label,
                yaw,
                pitch,
            );
            if ui_ref.is_playtest_foreground() {
                let layers: Vec<egui::LayerId> = ctx.memory(|m| m.layer_ids().collect());
                let count = ctx.graphics(|g| {
                    layers
                        .iter()
                        .filter(|lid| lid.order < egui::Order::Foreground)
                        .filter_map(|lid| g.get(*lid))
                        .map(|pl| pl.all_entries().len())
                        .sum::<usize>()
                });
                base_shape_count = Some(count);
            }
        });

        self.ensure_file_manager();
        self.process_file_browser_actions();
        self.autosave_settings_if_dirty();
        if self.ui.settings.autosave_enabled
            && self.ui.active_project.is_some()
            && !self.ui.playtest_running
            && !self.ui.scene_load_failed
            && self.ui.dirty
            && now.duration_since(self.last_autosave_time).as_secs()
                >= self.ui.settings.autosave_interval_secs.max(10) as u64
        {
            self.ui.save_active_scene();
            self.last_autosave_time = now;
        }

        let mut has_audio_cues = false;
        if let Ok(mut scene) = super::scene_state().lock() {
            for cmd in &full_output.platform_output.commands {
                if let egui::OutputCommand::CopyText(text) = cmd {
                    if !text.is_empty() {
                        scene.pending_clipboard_text = Some(text.clone());
                    }
                }
            }
            if !self.standalone_booted {
                if let Some(pak_path) = scene.standalone_game_pak_path.clone() {
                    self.standalone_booted = true;
                    if let Err(err) = self.boot_standalone_game_from_bbpak(&mut scene, &pak_path) {
                        self.ui.log_error(format!("Standalone game boot failed: {err}"));
                    }
                }
            }
            if !self.ui.standalone_game_mode {
                self.ensure_mcp_initialized(&mut scene);
                self.drain_mcp_requests(&mut scene);
            }
            if let Some([vx, vy, vw, vh]) = frame_out.viewport_rect_px {
                if vw > 1.0 && vh > 1.0 {
                    self.last_viewport_rect_logical = egui::Rect::from_min_size(
                        egui::pos2(vx / ppp, vy / ppp),
                        egui::vec2(vw / ppp, vh / ppp),
                    );
                    self.viewport_rect_px = Some([vx, vy, vx + vw, vy + vh]);
                    scene.aspect = vw / vh;
                } else {
                    self.last_viewport_rect_logical = egui::Rect::NOTHING;
                    self.viewport_rect_px = None;
                    scene.aspect = screen_w as f32 / screen_h as f32;
                }
            } else {
                self.last_viewport_rect_logical = egui::Rect::NOTHING;
                self.viewport_rect_px = None;
                scene.aspect = screen_w as f32 / screen_h as f32;
            }
            self.maybe_frame_opened_scene(&mut scene);
            PLAYTEST_RUNNING_ATOMIC.store(
                self.ui.playtest_running,
                std::sync::atomic::Ordering::Relaxed,
            );
            WANTS_MULTILINE_IME_ATOMIC.store(
                self.ui.wants_multiline_ime(),
                std::sync::atomic::Ordering::Relaxed,
            );

            scene.objects_in_world_space = true;
            scene.translate_snap = self.ui.settings.translate_snap;
            scene.rotate_snap_deg = self.ui.settings.rotate_snap_deg;
            scene.scale_snap = self.ui.settings.scale_snap;
            scene.params.camera_fov_deg = self.ui.settings.fov_deg;
            scene.params.camera_near = self.ui.settings.near_clip;
            scene.params.camera_far = self
                .ui
                .settings
                .far_clip
                .max((scene.params.camera_dist * 2.0).min(5000.0));
            scene.environment_id = self.ui.scene.environment_id().map(|id| id as u64);
            if self.last_locked_sync_revision != self.ui.scene_revision {
                self.ui
                    .scene
                    .collect_effectively_locked_ids(&mut scene.locked_ids);
                self.last_locked_sync_revision = self.ui.scene_revision;
            }

            self.sync_gizmo_selection_state(&mut scene.params);

            self.apply_studio_actions(&mut scene, frame_out.actions);
            self.apply_pending_storage_root_if_idle();
            self.sync_camera_lock_and_tick(&mut scene, dt);
            self.ui.camera_dist = scene.params.camera_dist;
            self.ui.viewport_camera_target = scene.params.camera_target;
            self.ui.viewport_camera_is_ortho = scene.params.is_ortho;
            self.ui.viewport_camera_fov_deg = scene.params.camera_fov_deg;
            scene.params.camera_far = self
                .ui
                .settings
                .far_clip
                .max((scene.params.camera_dist * 2.0).min(5000.0));
            self.particle_sim.fill_live_particles(&mut scene.params.particles);

            if self.ui.playtest_running {
                if !scene.params.selected_ids.is_empty() || scene.params.highlight_selected {
                    self.sync_selection_highlight(&mut scene.params);
                }
                self.last_synced_playtest = true;
                if !self.ui.playtest_paused {
                    if !self.playtest_pointers.is_empty() {
                        self.evaluate_playtest_pointers(&mut scene);
                    } else if !self.playtest_keys_held.is_empty() {
                        scene.input_x = 0.0;
                        scene.input_y = 0.0;
                        scene.input_pressed_mask = 0;
                    }
                    self.apply_playtest_keyboard_input(&mut scene);
                }
                if self.ui.dirty && self.last_synced_revision != self.ui.scene_revision {
                    self.sync_playtest_live_edits(&mut scene);
                    self.last_synced_revision = self.ui.scene_revision;
                    self.cached_render_params_valid = false;
                }
                if !self.ui.playtest_paused {
                    self.step_playtest_with_anim(&mut scene, dt, false);
                    self.apply_playtest_outputs(&mut scene);
                }
                if scene.playtest.is_none() {
                    let _ = scene.set_playtest_mode(false, "");
                    scene.input_x = 0.0;
                    scene.input_y = 0.0;
                    scene.input_pressed_mask = 0;
                    self.ui.playtest_running = false;
                    self.ui.playtest_paused = false;
                    self.clear_playtest_runtime_state(&mut scene);
                    self.restore_playtest_editor_state();
                    self.ui.bump_scene_revision();
                    self.ui.water_time_secs = self.elapsed_secs() as f32;
        self.ui.sync_to_live_params(&mut scene.params);
                    self.sync_gizmo_selection_state(&mut scene.params);
                    self.sync_object_materials(&mut scene.params);
                    self.sync_custom_meshes(&mut scene.params);
                    self.sync_custom_mesh_bounds(&mut scene.custom_mesh_bounds);
                    self.sync_collider_wireframes(&mut scene.params);
                    self.update_volumetric_wind_and_phases(&mut scene.params);
                    self.sync_skin_palettes(&mut scene.params);
                    self.sync_selection_highlight(&mut scene.params);
                    self.last_synced_revision = self.ui.scene_revision;
                    self.last_synced_playtest = false;
                }
                if self.ui.playtest_paused && self.ui.dirty {
                    self.sync_skin_palettes(&mut scene.params);
                    let _ = self.sync_bone_attached_mesh_transforms(&mut scene.params);
                }
                if !self.ui.playtest_paused {
                    self.update_volumetric_wind_and_phases(&mut scene.params);
                }
                scene.params.ui_pixels_per_point = ppp;
                scene.params.gpu_profiler_enabled = self.ui.show_stats;
                let playtest_geo_changed = !self.cached_render_params_valid
                    || self.cached_render_params.custom_meshes_version
                        != scene.params.custom_meshes_version
                    || self.cached_render_params.objects != scene.params.objects
                    || self.cached_render_params.object_materials != scene.params.object_materials
                    || self.cached_render_params.object_overlay_materials
                        != scene.params.object_overlay_materials;
                if self.ui.playtest_running && playtest_geo_changed {
                    self.playtest_scene_revision =
                        self.playtest_scene_revision.wrapping_add(1).max(1);
                }
                scene.params.scene_revision = if self.ui.playtest_running {
                    self.playtest_scene_revision.max(1)
                } else {
                    self.ui.scene_revision
                };
                scene.params.playtest_foreground = self.ui.is_playtest_foreground();
                scene.params.viewport_rect_px = frame_out.viewport_rect_px;
                if scene.objects_in_world_space {
                    if self.cached_render_params_valid
                        && self.cached_render_params.custom_meshes_version
                            == scene.params.custom_meshes_version
                        && self.cached_render_params.object_materials.len()
                            == scene.params.object_materials.len()
                        && self.cached_render_params.lights.len() == scene.params.lights.len()
                        && self.cached_render_params.fog_volumes.len()
                            == scene.params.fog_volumes.len()
                        && self.cached_render_params.volumetric_cloud_volumes.len()
                            == scene.params.volumetric_cloud_volumes.len()
                    {
                        self.update_cached_render_params_fast(&scene.params, frame_out.viewport_rect_px);
                        if playtest_geo_changed {
                            self.cached_render_params.objects.clone_from(&scene.params.objects);
                            if self.cached_render_params.object_materials != scene.params.object_materials {
                                self.cached_render_params
                                    .object_materials
                                    .clone_from(&scene.params.object_materials);
                            }
                            if self.cached_render_params.object_overlay_materials
                                != scene.params.object_overlay_materials
                            {
                                self.cached_render_params
                                    .object_overlay_materials
                                    .clone_from(&scene.params.object_overlay_materials);
                            }
                        }
                        self.cached_render_params.scene_revision = scene.params.scene_revision;
                        self.cached_render_params.playtest_foreground = scene.params.playtest_foreground;
                    } else {
                        self.cached_render_params.clone_from(&scene.params);
                    }
                } else {
                    self.cached_render_params = scene.render_params();
                }
                self.cached_render_params.viewport_rect_px = frame_out.viewport_rect_px;
                self.cached_render_params_valid = true;
            } else {
                if self.ui.animator.playing {
                    if let Some(player_id) = self
                        .ui
                        .scene
                        .resolve_animation_player_node(self.ui.selected_node_id)
                    {
                        let (fps, frame_count) = self
                            .ui
                            .scene
                            .node_by_id(player_id)
                            .and_then(|p| {
                                p.animation_player
                                    .clips
                                    .iter()
                                    .find(|c| c.name == p.animation_player.active_clip)
                                    .or_else(|| p.animation_player.clips.first())
                                    .map(|c| (c.fps, c.frame_count))
                            })
                            .unwrap_or((30, 60));
                        if self.ui.animator.tick(dt, fps, frame_count) {
                            let _ = bbe_editor_ui::apply_animator_pose_to_scene(&mut self.ui);
                        }
                    }
                }
                let needs_full_sync = self.last_synced_revision != self.ui.scene_revision
                    || self.last_synced_playtest
                    || !self.cached_render_params_valid;
                if needs_full_sync {
                    if !self.cached_render_params_valid {
                        if let Some(hero) = self
                            .ui
                            .scene
                            .nodes
                            .iter()
                            .find(|n| n.name == "HeroCube")
                        {
                            scene.params.camera_target = hero.transform.position;
                            scene.params.camera_yaw = 2.22;
                            scene.params.camera_pitch = 0.48;
                            scene.params.camera_dist = 4.6;
                            scene.params.focus_target_goal = None;
                            scene.params.focus_distance_goal = None;
                        }
                        scene.params.auto_exposure_reset_seq =
                            scene.params.auto_exposure_reset_seq.wrapping_add(1);
                    }
                    self.ui.water_time_secs = self.elapsed_secs() as f32;
        self.ui.sync_to_live_params(&mut scene.params);
                    self.sync_gizmo_selection_state(&mut scene.params);
                    self.sync_object_materials(&mut scene.params);
                    self.sync_custom_meshes(&mut scene.params);
                    self.sync_custom_mesh_bounds(&mut scene.custom_mesh_bounds);
                    self.sync_collider_wireframes(&mut scene.params);
                    self.update_volumetric_wind_and_phases(&mut scene.params);
                    self.sync_skin_palettes(&mut scene.params);
                    if self.last_locked_sync_revision != self.ui.scene_revision {
                        self.ui
                            .scene
                            .collect_effectively_locked_ids(&mut scene.locked_ids);
                        self.last_locked_sync_revision = self.ui.scene_revision;
                    }
                    self.sync_selection_highlight(&mut scene.params);
                    scene.parent_map.clear();
                    self.last_synced_revision = self.ui.scene_revision;
                    self.last_synced_playtest = false;
                    scene.params.ui_pixels_per_point = ppp;
                    scene.params.gpu_profiler_enabled = self.ui.show_stats;
                    scene.params.scene_revision = self.ui.scene_revision;
                    scene.params.playtest_foreground = self.ui.is_playtest_foreground();
                    if !self.ui.playtest_running {
                        scene.params.active_camera_override = if self.ui.game_mode_active {
                            self.ui.active_camera_3d().map(|cam| {
                                let wt = self.ui.scene.world_transform(cam.id);
                                let clear_color = if cam.camera.clear_color != [0.08, 0.10, 0.14] {
                                    Some(cam.camera.clear_color)
                                } else {
                                    None
                                };
                                bbe_renderer::PlaytestCameraOverride {
                                    position: wt.position,
                                    rotation_deg: wt.rotation_deg,
                                    fov_deg: cam.camera.fov_deg,
                                    near_clip: cam.camera.near_clip,
                                    far_clip: cam.camera.far_clip,
                                    cull_mask: cam.camera.cull_mask,
                                    orthographic: cam.camera.orthographic,
                                    ortho_size: cam.camera.ortho_size,
                                    clear_color,
                                }
                            })
                        } else {
                            None
                        };
                    }
                    scene.params.viewport_rect_px = frame_out.viewport_rect_px;
                    let mut rp = scene.render_params();
                    rp.viewport_rect_px = frame_out.viewport_rect_px;
                    self.cached_render_params = rp;
                    self.cached_render_params_valid = true;
                    self.ui.notify_first_frame_rendered();
                } else {
                    if self.selection_fingerprint() != self.last_selection_fingerprint {
                        self.sync_selection_highlight(&mut scene.params);
                    } else {
                        scene.params.highlight_selected = !self.ui.playtest_running
                            && !self.ui.game_mode_active
                            && !self.ui.is_animator_active()
                            && self.ui.settings.highlight_selected_outline;
                    }
                    let mut bone_attached_moved = false;
                    let pose_dirty = self.ui.animator.take_pose_dirty();
                    if self.ui.animator.playing || pose_dirty {
                        self.sync_skin_palettes(&mut scene.params);
                        bone_attached_moved =
                            self.sync_bone_attached_mesh_transforms(&mut scene.params);
                        if bone_attached_moved {
                            self.ui.bump_scene_revision();
                            self.last_synced_revision = self.ui.scene_revision;
                        }
                    }
                    scene.params.ui_pixels_per_point = ppp;
                    scene.params.gpu_profiler_enabled = self.ui.show_stats;
                    scene.params.scene_revision = self.ui.scene_revision;
                    scene.params.playtest_foreground = self.ui.is_playtest_foreground();
                    self.append_wind_scale_box_wireframe(&mut scene.params);
                    self.update_volumetric_wind_and_phases(&mut scene.params);
                    if !self.ui.playtest_running {
                        scene.params.active_camera_override = if self.ui.game_mode_active {
                            self.ui.active_camera_3d().map(|cam| {
                                let wt = self.ui.scene.world_transform(cam.id);
                                let clear_color = if cam.camera.clear_color != [0.08, 0.10, 0.14] {
                                    Some(cam.camera.clear_color)
                                } else {
                                    None
                                };
                                bbe_renderer::PlaytestCameraOverride {
                                    position: wt.position,
                                    rotation_deg: wt.rotation_deg,
                                    fov_deg: cam.camera.fov_deg,
                                    near_clip: cam.camera.near_clip,
                                    far_clip: cam.camera.far_clip,
                                    cull_mask: cam.camera.cull_mask,
                                    orthographic: cam.camera.orthographic,
                                    ortho_size: cam.camera.ortho_size,
                                    clear_color,
                                }
                            })
                        } else {
                            None
                        };
                    }
                    scene.params.viewport_rect_px = frame_out.viewport_rect_px;
                    self.update_cached_render_params_fast(&scene.params, frame_out.viewport_rect_px);
                    if bone_attached_moved {
                        self.cached_render_params
                            .objects
                            .clone_from(&scene.params.objects);
                    }
                }
            }
            has_audio_cues = !scene.pending_audio_cues.is_empty();
        } else {
            self.cached_render_params = LiveSceneParams::default();
            self.cached_render_params_valid = false;
            self.last_locked_sync_revision = u64::MAX;
            self.last_selection_fingerprint = (None, None, false, u64::MAX);
        }

        let (primitives, fg_split) = if self.ui.is_playtest_foreground() {
            let split_at = base_shape_count
                .unwrap_or(full_output.shapes.len())
                .min(full_output.shapes.len());
            let mut base_shapes = full_output.shapes;
            let fg_shapes = base_shapes.split_off(split_at);
            let mut prims = self.egui_ctx.tessellate(base_shapes, ppp);
            let split = prims.len();
            if !fg_shapes.is_empty() {
                let fg_prims = self.egui_ctx.tessellate(fg_shapes, ppp);
                prims.extend(fg_prims);
            }
            (prims, Some(split))
        } else {
            (self.egui_ctx.tessellate(full_output.shapes, ppp), None)
        };

        let frame_rendered: bool;
        {
            let mut rendered = self.renderer.is_none();
            let mut mat_diag_logs = Vec::new();
            if let Some(backend) = self.renderer.as_mut() {
                match &mut backend.0 {
                    super::LiveBackend::Vulkan(v) => {
                        match v.render_frame_with_egui_layered(
                            &self.cached_render_params,
                            ppp,
                            &full_output.textures_delta,
                            &primitives,
                            fg_split,
                        ) {
                            Ok(()) => {
                                rendered = true;
                            }
                            Err(err) => {
                                self.ui.log_error(format!("Vulkan render error: {err}"));
                            }
                        }
                        self.ui.frame_timings = v.last_frame_timings();
                        mat_diag_logs = v.take_material_diag_logs();
                    }
                    #[cfg(target_os = "android")]
                    super::LiveBackend::Gles(g) => {
                        use bbe_renderer::RenderBackend;
                        match g.render_frame() {
                            Ok(()) => {
                                rendered = true;
                            }
                            Err(err) => {
                                self.ui.log_error(format!("GLES render error: {err:?}"));
                            }
                        }
                    }
                }
            }
            for line in mat_diag_logs {
                crate::crash_guard::push_log("MAT_DIAG", &line);
                #[cfg(target_os = "android")]
                if let Ok(c_msg) = std::ffi::CString::new(line.as_str()) {
                    unsafe {
                        ndk_sys::__android_log_write(
                            ndk_sys::android_LogPriority::ANDROID_LOG_INFO.0 as i32,
                            c"BBE_MAT".as_ptr(),
                            c_msg.as_ptr(),
                        );
                    }
                }
                self.ui.log_info(line);
            }
            let fps_x10 = (self.smoothed_fps * 10.0).round().clamp(0.0, 2400.0) as u32;
            super::RENDER_FPS_X10.store(fps_x10, Ordering::Relaxed);
            frame_rendered = rendered;
        }

        let joy_allowed = !self.ui.playtest_running
            && self.ui.workspace_mode == WorkspaceMode::Mode3D
            && !self.ui.any_modal_open()
            && self.ui.active_project.is_some();
        let post_insets = crate::input_queue::atomic_insets();
        post_insets.set_viewport_rect_with_ppp(
            if joy_allowed {
                self.viewport_rect_px
            } else {
                None
            },
            ppp,
        );
        post_insets.set_playtest_running(self.ui.playtest_running);

        let wants_kb = full_output.platform_output.ime.is_some()
            || (self.wants_keyboard && self.egui_ctx.wants_keyboard_input());
        self.wants_keyboard = wants_kb;
        let active_project_changed = self.ui.active_project != self.last_reported_project_name;
        if active_project_changed {
            self.last_reported_project_name = self.ui.active_project.clone();
        }
        let mut flags = crate::frame_status::FrameStatusFlags::new();
        flags.set(crate::frame_status::FRAME_STATUS_WANTS_KEYBOARD, wants_kb);
        let multiline_ime = wants_kb && self.ui.wants_multiline_ime();
        WANTS_MULTILINE_IME_ATOMIC.store(multiline_ime, Ordering::Release);
        flags.set(
            crate::frame_status::FRAME_STATUS_WANTS_MULTILINE_IME,
            multiline_ime,
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_HAS_PENDING_CRASH,
            peek_has_pending_crash_report(),
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_SHOULD_STOP_AUDIO,
            self.stop_audio_requested,
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_HAS_AUDIO_CUES,
            has_audio_cues,
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_IMPORT_REQUESTED,
            IMPORT_REQUESTED.load(Ordering::Acquire),
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_PROJECT_IMPORT_REQUESTED,
            PROJECT_IMPORT_REQUESTED.load(Ordering::Acquire),
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_STORAGE_ACCESS_REQUESTED,
            self.ui.pending_storage_access_request,
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_PLAYTEST_RUNNING,
            self.ui.playtest_running,
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_ACTIVE_PROJECT_CHANGED,
            active_project_changed,
        );
        flags.set(
            crate::frame_status::FRAME_STATUS_WANTS_POINTER_CAPTURE,
            (self.ui.playtest_running && !self.ui.playtest_paused) || self.pointer_captured,
        );
        flags.set(crate::frame_status::FRAME_STATUS_FRAME_RENDERED, frame_rendered);
        flags.bits()
    }
}

static STUDIO_HOST: OnceLock<Mutex<StudioHost>> = OnceLock::new();

fn studio_host() -> &'static Mutex<StudioHost> {
    STUDIO_HOST.get_or_init(|| Mutex::new(StudioHost::new()))
}

static PLAYTEST_RUNNING_ATOMIC: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static WANTS_MULTILINE_IME_ATOMIC: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);
static STASHED_CRASH_REPORT: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static HAS_PENDING_CRASH_REPORT: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn stashed_crash_report() -> &'static Mutex<Option<String>> {
    STASHED_CRASH_REPORT.get_or_init(|| Mutex::new(None))
}

fn peek_has_pending_crash_report() -> bool {
    if HAS_PENDING_CRASH_REPORT.load(Ordering::Relaxed) {
        return true;
    }
    if !crate::crash_guard::has_pending_crash_report() {
        return false;
    }
    let mut guard = stashed_crash_report()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if guard.is_some() {
        HAS_PENDING_CRASH_REPORT.store(true, Ordering::Release);
        return true;
    }
    if let Some(report) = crate::crash_guard::take_pending_crash_report() {
        *guard = Some(report);
        HAS_PENDING_CRASH_REPORT.store(true, Ordering::Release);
        return true;
    }
    false
}

fn take_stashed_or_guard_crash_report() -> Option<String> {
    let mut guard = stashed_crash_report()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some(report) = guard.take() {
        HAS_PENDING_CRASH_REPORT.store(false, Ordering::Release);
        return Some(report);
    }
    HAS_PENDING_CRASH_REPORT.store(false, Ordering::Release);
    drop(guard);
    crate::crash_guard::take_pending_crash_report()
}

pub(crate) fn studio_set_config_dir(dir: PathBuf) {
    if let Ok(mut host) = studio_host().lock() {
        host.set_config_dir(dir);
    }
}

pub(crate) fn studio_poll_import_request() -> bool {
    IMPORT_REQUESTED.swap(false, Ordering::AcqRel)
}

pub(crate) fn studio_deliver_imported_file(filename: &str, data: &[u8]) -> bool {
    if let Ok(mut host) = studio_host().lock() {
        return host.deliver_imported_file(filename, data);
    }
    false
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioSetStorageRoot<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    crate::crash_guard::run_guarded("studioSetStorageRoot", (), || {
        crate::crash_guard::install_panic_hook();
        let root = unowned_env
            .with_env(|env| path.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if root.is_empty() {
            return;
        }
        let root_path = PathBuf::from(root);
        crate::crash_guard::set_storage_root(&root_path);
        if let Ok(mut host) = studio_host().lock() {
            if host.ui.active_project.is_none() {
                let _ = std::fs::create_dir_all(root_path.join("projects"));
                host.ui.set_storage_root(root_path);
                host.pending_storage_root = None;
            } else {
                host.pending_storage_root = Some(root_path);
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnSurfaceCreated<'local>(
    unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    surface: JObject<'local>,
    width: jint,
    height: jint,
    density: jfloat,
) {
    crate::crash_guard::run_guarded("studioOnSurfaceCreated", (), || {
        crate::crash_guard::install_panic_hook();
        #[cfg(target_os = "android")]
        let window_addr = unsafe {
            let win = ndk_sys::ANativeWindow_fromSurface(
                unowned_env.as_raw() as *mut _,
                surface.as_raw() as _,
            );
            win as usize
        };
        #[cfg(not(target_os = "android"))]
        let window_addr = {
            let _ = (unowned_env, surface);
            0usize
        };

        let w = width.max(1) as u32;
        let h = height.max(1) as u32;
        let initial_params = if let Ok(mut scene) = super::scene_state().lock() {
            scene.aspect = w as f32 / h as f32;
            scene.params.clone()
        } else {
            LiveSceneParams::default()
        };

        if let Ok(mut host) = studio_host().lock() {
            host.screen_px = [w, h];
            host.update_density(density);

            #[cfg(target_os = "android")]
            {
                if host.active_window != 0 {
                    unsafe {
                        ndk_sys::ANativeWindow_release(host.active_window as *mut ndk_sys::ANativeWindow);
                    }
                }
                host.active_window = window_addr;
                if host.active_window != 0 {
                    let win_ptr = host.active_window as *mut std::ffi::c_void;
                    let mut reattached = false;
                    if let Some(SendBackend(super::LiveBackend::Vulkan(vk_r))) =
                        host.renderer.as_mut()
                    {
                        let attach_res = unsafe { vk_r.attach_android_surface(win_ptr, w, h) };
                        if attach_res.is_ok() {
                            super::ACTIVE_BACKEND.store(super::BACKEND_VULKAN, Ordering::Relaxed);
                            reattached = true;
                        }
                    }
                    if !reattached {
                        host.renderer = None;
                        super::ACTIVE_BACKEND.store(super::BACKEND_NONE, Ordering::Relaxed);
                        let vk_res = unsafe {
                            bbe_renderer::VulkanLiveRenderer::new_android(win_ptr, w, h, initial_params)
                        };
                        match vk_res {
                            Ok(vk_r) => {
                                super::ACTIVE_BACKEND.store(super::BACKEND_VULKAN, Ordering::Relaxed);
                                host.renderer = Some(SendBackend(super::LiveBackend::Vulkan(Box::new(vk_r))));
                                host.reset_egui_context();
                            }
                            Err(vk_err) => {
                            let msg = format!("Vulkan init failed, falling back to GLES3: {vk_err:?}");
                            crate::crash_guard::push_log("ERROR", &msg);
                            host.ui.log_error(msg);
                            if let Ok(shader) = bbe_renderer::compile_wgsl(
                                bbe_renderer::shader::TRIANGLE_WGSL,
                                "vs_main",
                                "fs_main",
                            ) {
                                let gl_res = unsafe {
                                    bbe_renderer::gles::GlesFallbackRenderer::new_android(
                                        win_ptr,
                                        w,
                                        h,
                                        &shader.glsl_vs,
                                        &shader.glsl_fs,
                                    )
                                };
                                if let Ok(gl_r) = gl_res {
                                    super::ACTIVE_BACKEND
                                        .store(super::BACKEND_GLES3, Ordering::Relaxed);
                                    host.renderer =
                                        Some(SendBackend(super::LiveBackend::Gles(Box::new(gl_r))));
                                    host.reset_egui_context();
                                }
                            }
                        }
                        }
                    }
                }
            }
            #[cfg(not(target_os = "android"))]
            {
                let _ = (window_addr, initial_params);
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnSurfaceChanged<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    width: jint,
    height: jint,
    density: jfloat,
) {
    crate::crash_guard::run_guarded("studioOnSurfaceChanged", (), || {
        let w = width.max(1) as u32;
        let h = height.max(1) as u32;
        if let Ok(mut scene) = super::scene_state().lock() {
            scene.aspect = w as f32 / h as f32;
        }
        if let Ok(mut host) = studio_host().lock() {
            host.screen_px = [w, h];
            host.update_density(density);
            if let Some(backend) = host.renderer.as_mut() {
                backend.0.resize(w, h);
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnSurfaceDestroyed<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("studioOnSurfaceDestroyed", (), || {
        #[cfg(target_os = "android")]
        if let Ok(mut host) = studio_host().lock() {
            let mut keep_vulkan = false;
            if let Some(SendBackend(super::LiveBackend::Vulkan(vk_r))) = host.renderer.as_mut() {
                vk_r.detach_surface();
                keep_vulkan = true;
            }
            if !keep_vulkan {
                host.renderer = None;
                super::ACTIVE_BACKEND.store(super::BACKEND_NONE, Ordering::Relaxed);
            }
            if host.active_window != 0 {
                unsafe {
                    ndk_sys::ANativeWindow_release(host.active_window as *mut ndk_sys::ANativeWindow);
                }
                host.active_window = 0;
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnPointerEvent<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    action: jint,
    x_px: jfloat,
    y_px: jfloat,
    pointer_id: jint,
) {
    crate::crash_guard::run_guarded("studioOnPointerEvent", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::Pointer {
                action,
                x_px,
                y_px,
                pointer_id,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnPinchZoom<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    scale_factor: jfloat,
    pan_dx_px: jfloat,
    pan_dy_px: jfloat,
    focus_x_px: jfloat,
    focus_y_px: jfloat,
) {
    crate::crash_guard::run_guarded("studioOnPinchZoom", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::PinchZoom {
                scale_factor,
                pan_dx: pan_dx_px,
                pan_dy: pan_dy_px,
                focus_x: focus_x_px,
                focus_y: focus_y_px,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnPinchEnd<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("studioOnPinchEnd", (), || {
        crate::input_queue::global_input_queue()
            .push(crate::input_queue::QueuedInputEvent::PinchEnd);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioTakePendingCrashReport<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("studioTakePendingCrashReport", JString::default(), || {
        let report = take_stashed_or_guard_crash_report().unwrap_or_default();
        unowned_env
            .with_env(|env| env.new_string(&report))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioGetActiveProjectName<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded("studioGetActiveProjectName", JString::default(), || {
        let name = crate::crash_guard::get_active_project();
        unowned_env
            .with_env(|env| env.new_string(&name))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnBackPressed<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioOnBackPressed", false, || {
        if let Ok(mut host) = studio_host().lock() {
            let mut actions = Vec::new();
            let ctx = host.egui_ctx.clone();
            let consumed = host.ui.handle_back_pressed(&ctx, &mut actions);
            if !actions.is_empty() {
                if let Ok(mut scene) = super::scene_state().lock() {
                    host.apply_studio_actions(&mut scene, actions);
                }
            }
            crate::crash_guard::set_active_project(host.ui.active_project.as_deref());
            host.apply_pending_storage_root_if_idle();
            return consumed;
        }
        false
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioClearTextFocus<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("studioClearTextFocus", (), || {
        crate::input_queue::global_input_queue()
            .push(crate::input_queue::QueuedInputEvent::ClearTextFocus);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioPollProjectImportRequest<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioPollProjectImportRequest", false, || {
        PROJECT_IMPORT_REQUESTED.swap(false, Ordering::AcqRel)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioImportProjectFromStaging<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    staging_dir: JString<'local>,
    suggested_name: JString<'local>,
) -> JString<'local> {
    crate::crash_guard::run_guarded(
        "studioImportProjectFromStaging",
        JString::default(),
        || {
            let err_msg = {
                let staging = unowned_env
                    .with_env(|env| staging_dir.try_to_string(env))
                    .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
                let name = unowned_env
                    .with_env(|env| suggested_name.try_to_string(env))
                    .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
                if staging.is_empty() {
                    "Empty staging directory".to_string()
                } else if let Ok(mut host) = studio_host().lock() {
                    let now = host.elapsed_secs();
                    match host
                        .ui
                        .storage
                        .import_project_from_dir(std::path::Path::new(&staging), &name)
                    {
                        Ok(imported_name) => {
                            host.ui.refresh_projects_cache();
                            host.ui.hub_status_toast = Some((
                                format!("Imported project '{imported_name}'"),
                                false,
                                now + 4.5,
                            ));
                            String::new()
                        }
                        Err(err) => {
                            host.ui.hub_status_toast = Some((err.clone(), true, now + 5.5));
                            err
                        }
                    }
                } else {
                    "Studio host busy".to_string()
                }
            };
            unowned_env
                .with_env(|env| env.new_string(&err_msg))
                .resolve::<jni::errors::ThrowRuntimeExAndDefault>()
        },
    )
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioNotifyProjectImportError<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    reason: JString<'local>,
) {
    crate::crash_guard::run_guarded("studioNotifyProjectImportError", (), || {
        let msg = unowned_env
            .with_env(|env| reason.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if let Ok(mut host) = studio_host().lock() {
            let now = host.elapsed_secs();
            host.ui.hub_status_toast = Some((msg, true, now + 5.5));
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnTextInput<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    text: JString<'local>,
) {
    crate::crash_guard::run_guarded("studioOnTextInput", (), || {
        let s = unowned_env
            .with_env(|env| text.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if s.is_empty() {
            return;
        }
        crate::input_queue::global_input_queue()
            .push(crate::input_queue::QueuedInputEvent::TextInput(s));
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnKeyEvent<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    android_key_code: jint,
    pressed: jboolean,
) {
    crate::crash_guard::run_guarded("studioOnKeyEvent", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::KeyEvent {
                key_code: android_key_code,
                pressed,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnTrimMemory<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    level: jint,
) {
    crate::crash_guard::run_guarded("studioOnTrimMemory", (), || {
        if let Ok(mut host) = studio_host().lock() {
            host.on_trim_memory(level);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioAutoSave<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) {
    crate::crash_guard::run_guarded("studioAutoSave", (), || {
        if let Ok(mut host) = studio_host().lock() {
            host.autosave_settings_if_dirty();
            if !host.ui.settings.autosave_enabled || host.ui.scene_load_failed {
                return;
            }
            if host.ui.playtest_running {
                if host.saved_playtest_dirty || host.ui.dirty {
                    if let (Some(proj), Some(mut doc)) = (
                        host.ui.active_project.clone(),
                        host.saved_playtest_doc.clone(),
                    ) {
                        let scene_name = host
                            .saved_playtest_scene_name
                            .clone()
                            .unwrap_or_else(|| host.ui.active_scene_name.clone());
                        doc.name = scene_name.clone();
                        if host.ui.storage.save_scene(&proj, &scene_name, &doc).is_ok() {
                            host.saved_playtest_dirty = false;
                            host.ui.dirty = false;
                            host.ui.undo_stack.mark_saved();
                            if let Some(saved_undo) = host.saved_playtest_undo_stack.as_mut() {
                                saved_undo.mark_saved();
                            }
                        }
                    }
                }
            } else if host.ui.dirty {
                host.ui.save_active_scene();
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioIsPlaytestRunning<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioIsPlaytestRunning", false, || {
        PLAYTEST_RUNNING_ATOMIC.load(std::sync::atomic::Ordering::Relaxed)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioIsPointInEditorJoystickZone<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    x_px: jfloat,
    y_px: jfloat,
) -> jboolean {
    crate::crash_guard::run_guarded("studioIsPointInEditorJoystickZone", false, || {
        crate::input_queue::atomic_insets().is_point_in_editor_joystick_zone(x_px, y_px)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioSetEditorJoystick<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    active: jboolean,
    origin_x_px: jfloat,
    origin_y_px: jfloat,
    dx: jfloat,
    dy: jfloat,
) {
    crate::crash_guard::run_guarded("studioSetEditorJoystick", (), || {
        crate::input_queue::atomic_insets().set_editor_joystick(
            active,
            origin_x_px,
            origin_y_px,
            dx,
            dy,
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioShouldStopAudio<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioShouldStopAudio", false, || {
        if let Ok(mut host) = studio_host().lock() {
            return host.consume_stop_audio_requested();
        }
        false
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnMultiTouch<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    pointer_id: jint,
    action: jint,
    x_px: jfloat,
    y_px: jfloat,
) {
    crate::crash_guard::run_guarded("studioOnMultiTouch", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::MultiTouch {
                pointer_id,
                action,
                x: x_px,
                y: y_px,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioSetImeInset<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    bottom_px: jint,
) {
    crate::crash_guard::run_guarded("studioSetImeInset", (), || {
        crate::input_queue::atomic_insets().set_ime_bottom_px(bottom_px);
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioWantsMultilineIme<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioWantsMultilineIme", false, || {
        WANTS_MULTILINE_IME_ATOMIC.load(std::sync::atomic::Ordering::Relaxed)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnMoveCursor<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    delta: jint,
) {
    crate::crash_guard::run_guarded("studioOnMoveCursor", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::MoveCursor { delta },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnKeyWithMeta<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    key_code: jint,
    is_down: jboolean,
    meta_state: jint,
) {
    crate::crash_guard::run_guarded("studioOnKeyWithMeta", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::KeyWithMeta {
                key_code,
                is_down,
                meta_state,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioNotifyImportError<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    filename: JString<'local>,
    reason: JString<'local>,
) {
    crate::crash_guard::run_guarded("studioNotifyImportError", (), || {
        let (fname, err_reason) = unowned_env
            .with_env(|env| {
                let f = filename.try_to_string(env)?;
                let r = reason.try_to_string(env)?;
                Ok::<_, jni::errors::Error>((f, r))
            })
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if let Ok(mut host) = studio_host().lock() {
            let now = host.elapsed_secs();
            let toast_exp = now + 4.0;
            let msg = if fname.is_empty() {
                format!("Import error: {err_reason}")
            } else {
                format!("Import failed for '{fname}': {err_reason}")
            };
            let err_state = ImportProgressState {
                active: false,
                filename: fname.clone(),
                stage: "Import failed".to_string(),
                progress: 0.0,
                detail: String::new(),
                completed: true,
                error: Some(err_reason.clone()),
                finished_at: Some(now),
                ..ImportProgressState::default()
            };
            super::set_import_progress_bridge(err_state.clone());
            host.last_import_progress_version = super::import_progress_version();
            host.ui.import_progress = Some(err_state);
            host.ui.file_browser.set_status_toast(msg.clone(), toast_exp);
            crate::crash_guard::push_log("ERROR", &msg);
            host.ui.log_error(msg);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioSetStorageAccessGranted<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    granted: jboolean,
) {
    crate::crash_guard::run_guarded("studioSetStorageAccessGranted", (), || {
        if let Ok(mut host) = studio_host().lock() {
            host.ui.storage_access_granted = granted;
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioPollStorageAccessRequest<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
) -> jboolean {
    crate::crash_guard::run_guarded("studioPollStorageAccessRequest", false, || {
        if let Ok(mut host) = studio_host().lock() {
            return host.ui.take_storage_access_request();
        }
        false
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnMouseRelative<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    dx: jfloat,
    dy: jfloat,
    button_state: jint,
) {
    crate::crash_guard::run_guarded("studioOnMouseRelative", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::MouseRelative {
                dx,
                dy,
                button_state,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnMouseScroll<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    hscroll: jfloat,
    vscroll: jfloat,
    x_px: jfloat,
    y_px: jfloat,
) {
    crate::crash_guard::run_guarded("studioOnMouseScroll", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::MouseScroll {
                hscroll,
                vscroll,
                x_px,
                y_px,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnMouseHover<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    x_px: jfloat,
    y_px: jfloat,
    button_state: jint,
) {
    crate::crash_guard::run_guarded("studioOnMouseHover", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::MouseHover {
                x_px,
                y_px,
                button_state,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnMouseButton<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    x_px: jfloat,
    y_px: jfloat,
    button: jint,
    pressed: jboolean,
    button_state: jint,
) {
    crate::crash_guard::run_guarded("studioOnMouseButton", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::MouseButton {
                x_px,
                y_px,
                button,
                pressed,
                button_state,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioOnStylusEvent<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    action: jint,
    x_px: jfloat,
    y_px: jfloat,
    pressure: jfloat,
    tilt: jfloat,
    pointer_id: jint,
) {
    crate::crash_guard::run_guarded("studioOnStylusEvent", (), || {
        crate::input_queue::global_input_queue().push(
            crate::input_queue::QueuedInputEvent::Stylus {
                action,
                x_px,
                y_px,
                pressure,
                tilt,
                pointer_id,
            },
        );
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioSetPendingCrashDir<'local>(
    mut unowned_env: EnvUnowned<'local>,
    _class: JClass<'local>,
    path: JString<'local>,
) {
    crate::crash_guard::run_guarded("studioSetPendingCrashDir", (), || {
        let path_str = unowned_env
            .with_env(|env| path.try_to_string(env))
            .resolve::<jni::errors::ThrowRuntimeExAndDefault>();
        if !path_str.is_empty() {
            crate::crash_guard::set_pending_crash_dir(&path_str);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_bludosdev_bbe_BbeNativeBridge_studioRenderFrame<'local>(
    _env: EnvUnowned<'local>,
    _class: JClass<'local>,
    frame_time_nanos: jlong,
) -> jint {
    thread_local! {
        static RENDER_ALT_STACK_INSTALLED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    let res = crate::crash_guard::run_guarded("studioRenderFrame", -1, || {
        RENDER_ALT_STACK_INSTALLED.with(|installed| {
            if !installed.get() {
                crate::crash_guard::ensure_thread_alt_stack();
                installed.set(true);
            }
        });
        if let Ok(mut host) = studio_host().lock() {
            return host.render_frame_packed(frame_time_nanos);
        }
        -1
    });
    if res < 0 {
        if peek_has_pending_crash_report() {
            return crate::frame_status::FRAME_STATUS_HAS_PENDING_CRASH;
        }
        return -1;
    }
    res
}

fn collect_project_files_recursive(
    root: &std::path::Path,
    dir: &std::path::Path,
    out: &mut Vec<serde_json::Value>,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<std::fs::DirEntry> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect_project_files_recursive(root, &path, out);
        } else if path.is_file() {
            if let Ok(rel) = path.strip_prefix(root) {
                let bytes = entry.metadata().map(|m| m.len()).unwrap_or(0);
                out.push(serde_json::json!({
                    "path": rel.to_string_lossy().replace('\\', "/"),
                    "bytes": bytes,
                }));
            }
        }
    }
}

fn compile_bb_diagnostics_json(src: &str) -> Vec<serde_json::Value> {
    match bbe_bb::compile_source(src) {
        Ok(_) => Vec::new(),
        Err(diags) => {
            let lines = bbe_bb::LineIndex::new(src);
            diags
                .into_iter()
                .map(|d| {
                    let (line, col) = lines.line_col(d.span.start);
                    serde_json::json!({
                        "line": line,
                        "col": col,
                        "severity": if d.severity == bbe_bb::Severity::Warning { "warning" } else { "error" },
                        "message": d.message,
                        "help": d.help,
                    })
                })
                .collect()
        }
    }
}

fn parse_vec3(v: Option<&serde_json::Value>) -> Option<[f32; 3]> {
    let arr = v?.as_array()?;
    if arr.len() != 3 {
        return None;
    }
    Some([
        arr[0].as_f64()? as f32,
        arr[1].as_f64()? as f32,
        arr[2].as_f64()? as f32,
    ])
}

fn parse_vec4(v: Option<&serde_json::Value>) -> Option<[f32; 4]> {
    let arr = v?.as_array()?;
    if arr.len() != 4 {
        return None;
    }
    Some([
        arr[0].as_f64()? as f32,
        arr[1].as_f64()? as f32,
        arr[2].as_f64()? as f32,
        arr[3].as_f64()? as f32,
    ])
}

fn parse_node_kind_str(kind: &str) -> Result<NodeKind, String> {
    if let Ok(parsed) = serde_json::from_value::<NodeKind>(serde_json::Value::String(kind.to_string())) {
        return Ok(parsed);
    }
    match kind.trim().to_ascii_lowercase().as_str() {
        "cube" | "box" => Ok(NodeKind::Cube),
        "sphere" => Ok(NodeKind::Sphere),
        "plane" => Ok(NodeKind::Plane),
        "cylinder" => Ok(NodeKind::Cylinder),
        "capsule" => Ok(NodeKind::Capsule),
        "camera" | "camera3d" => Ok(NodeKind::Camera),
        "pointlight" | "point_light" => Ok(NodeKind::PointLight),
        "spotlight" | "spot_light" => Ok(NodeKind::SpotLight),
        "sunlight" | "sun_light" | "directionallight" => Ok(NodeKind::SunLight),
        "uitextview" | "text" => Ok(NodeKind::UiTextView),
        "uitextbutton" | "button" => Ok(NodeKind::UiTextButton),
        "uiimageview" | "image" => Ok(NodeKind::UiImageView),
        "uiimagebutton" => Ok(NodeKind::UiImageButton),
        "uiprogressbar" | "progressbar" => Ok(NodeKind::UiProgressBar),
        "uislider" | "slider" => Ok(NodeKind::UiSlider),
        "uitoggle" | "toggle" => Ok(NodeKind::UiToggle),
        "uipanel" | "panel" => Ok(NodeKind::UiPanel),
        "uijoystick" | "joystick" => Ok(NodeKind::UiJoyStick),
        _ => Err(format!("Unknown NodeKind `{kind}`")),
    }
}


#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_boot(storage_root: PathBuf, config_dir: PathBuf, crash_dir: PathBuf) {
    crate::crash_guard::install_panic_hook();
    crate::crash_guard::set_pending_crash_dir(&crash_dir.to_string_lossy());
    crate::crash_guard::set_storage_root(&storage_root);
    let _ = std::fs::create_dir_all(storage_root.join("projects"));
    let _ = std::fs::create_dir_all(&config_dir);
    let _ = std::fs::create_dir_all(&crash_dir);
    studio_set_config_dir(config_dir);
    if let Ok(mut host) = studio_host().lock() {
        host.ui.storage_access_granted = true;
        host.ui.set_storage_root(storage_root);
        host.pending_storage_root = None;
        if host.ui.active_project.is_none() {
            let projects = host.ui.storage.list_projects();
            if projects.is_empty() {
                if host
                    .ui
                    .storage
                    .create_project("BludosBittenStudio", "empty_3d")
                    .is_ok()
                {
                    host.ui.open_project("BludosBittenStudio");
                }
            } else if let Some(first) = projects.first() {
                host.ui.open_project(first);
            }
        }
        host.ui.refresh_projects_cache();
    }
    crate::audio_bridge::init_native_audio(48_000);
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_open_project(name: &str) -> bool {
    if let Ok(mut host) = studio_host().lock() {
        host.ui.open_project(name);
        return host.ui.active_project.as_deref() == Some(name);
    }
    false
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_start_playtest() -> bool {
    if let Ok(mut host) = studio_host().lock()
        && let Ok(mut scene) = super::scene_state().lock()
    {
        host.ui.playtest_running = true;
        host.apply_studio_actions(&mut scene, vec![StudioAction::StartPlaytest]);
        return host.ui.playtest_running;
    }
    false
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_attach_window(
    display_handle: bbe_renderer::RawDisplayHandle,
    window_handle: bbe_renderer::RawWindowHandle,
    width: u32,
    height: u32,
    scale: f32,
) -> Result<(), String> {
    let w = width.max(1);
    let h = height.max(1);
    let initial_params = if let Ok(mut scene) = super::scene_state().lock() {
        scene.aspect = w as f32 / h as f32;
        scene.params.clone()
    } else {
        LiveSceneParams::default()
    };
    let vk = bbe_renderer::VulkanLiveRenderer::new_windowed(
        display_handle,
        window_handle,
        w,
        h,
        initial_params,
    )
    .map_err(|err| format!("{err:?}"))?;
    if let Ok(mut host) = studio_host().lock() {
        host.screen_px = [w, h];
        host.update_desktop_scale(scale);
        host.renderer = Some(SendBackend(super::LiveBackend::Vulkan(Box::new(vk))));
        host.reset_egui_context();
        super::ACTIVE_BACKEND.store(super::BACKEND_VULKAN, Ordering::Relaxed);
        return Ok(());
    }
    Err("studio host lock poisoned".to_string())
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_resize(width: u32, height: u32, scale: f32) {
    let w = width.max(1);
    let h = height.max(1);
    if let Ok(mut scene) = super::scene_state().lock() {
        scene.aspect = w as f32 / h as f32;
    }
    if let Ok(mut host) = studio_host().lock() {
        host.screen_px = [w, h];
        host.update_desktop_scale(scale);
        if let Some(backend) = host.renderer.as_mut() {
            backend.0.resize(w, h);
        }
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_detach() {
    if let Ok(mut host) = studio_host().lock() {
        if let Some(SendBackend(super::LiveBackend::Vulkan(vk_r))) = host.renderer.as_mut() {
            vk_r.detach_surface();
        }
        host.renderer = None;
        super::ACTIVE_BACKEND.store(super::BACKEND_NONE, Ordering::Relaxed);
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_render(frame_time_nanos: i64) -> i32 {
    if let Ok(mut host) = studio_host().lock() {
        return host.render_frame_packed(frame_time_nanos);
    }
    -1
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_push_mouse_hover(x_px: f32, y_px: f32, button_state: i32) {
    crate::input_queue::global_input_queue().push(crate::input_queue::QueuedInputEvent::MouseHover {
        x_px,
        y_px,
        button_state,
    });
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_push_mouse_button(
    x_px: f32,
    y_px: f32,
    button: i32,
    pressed: bool,
    button_state: i32,
) {
    crate::input_queue::global_input_queue().push(
        crate::input_queue::QueuedInputEvent::MouseButton {
            x_px,
            y_px,
            button,
            pressed,
            button_state,
        },
    );
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_push_mouse_relative(dx: f32, dy: f32, button_state: i32) {
    crate::input_queue::global_input_queue().push(
        crate::input_queue::QueuedInputEvent::MouseRelative {
            dx,
            dy,
            button_state,
        },
    );
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_push_mouse_scroll(hscroll: f32, vscroll: f32, x_px: f32, y_px: f32) {
    crate::input_queue::global_input_queue().push(
        crate::input_queue::QueuedInputEvent::MouseScroll {
            hscroll,
            vscroll,
            x_px,
            y_px,
        },
    );
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_push_key(android_key_code: i32, pressed: bool, meta_state: i32) {
    crate::input_queue::global_input_queue().push(crate::input_queue::QueuedInputEvent::KeyWithMeta {
        key_code: android_key_code,
        is_down: pressed,
        meta_state,
    });
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_push_text(text: String) {
    if !text.is_empty() {
        crate::input_queue::global_input_queue()
            .push(crate::input_queue::QueuedInputEvent::TextInput(text));
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_focus_lost() {
    crate::input_queue::global_input_queue()
        .push(crate::input_queue::QueuedInputEvent::ClearTextFocus);
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_cursor_left() {
    if let Ok(mut host) = studio_host().lock() {
        host.mouse_cursor_px = None;
        host.pending_events.push(egui::Event::PointerGone);
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_set_standalone_pak(pak_path: PathBuf) {
    if let Ok(mut scene) = super::scene_state().lock() {
        scene.standalone_game_pak_path = Some(pak_path);
    }
    if let Ok(mut host) = studio_host().lock() {
        host.standalone_booted = false;
    }
}

#[cfg(not(target_os = "android"))]
pub(crate) fn desktop_back() -> bool {
    if let Ok(mut host) = studio_host().lock() {
        let mut actions = Vec::new();
        let ctx = host.egui_ctx.clone();
        let consumed = host.ui.handle_back_pressed(&ctx, &mut actions);
        if !actions.is_empty()
            && let Ok(mut scene) = super::scene_state().lock()
        {
            host.apply_studio_actions(&mut scene, actions);
        }
        return consumed;
    }
    false
}


fn collect_project_scripts_into_extra_assets(
    proj_root: &std::path::Path,
    extra_assets: &mut Vec<ExtraPakAsset>,
) {
    let scripts_root = proj_root.join("scripts");
    if !scripts_root.is_dir() {
        return;
    }
    let mut stack = vec![scripts_root];
    let mut existing: std::collections::HashSet<String> = extra_assets
        .iter()
        .map(|a| a.path.clone())
        .collect();
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("bb"))
                .unwrap_or(false)
            {
                if let Ok(rel) = path.strip_prefix(proj_root) {
                    let rel_str = rel.to_string_lossy().replace('\\', "/");
                    if existing.insert(rel_str.clone()) {
                        if let Ok(bytes) = std::fs::read(&path) {
                            extra_assets.push(ExtraPakAsset {
                                path: rel_str,
                                kind: AssetKind::Script,
                                bytes,
                            });
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::StudioHost;
    use crate::SharedEditorScene;
    use bbe_editor_ui::{NodeKind, SceneDocument, StudioAction};

    #[test]
    fn studio_host_handles_events_and_renders_frame() {
        let mut host = StudioHost::new();
        host.screen_px = [1920, 1080];
        host.update_density(2.5);
        assert!(host.pixels_per_point >= 1.25 && host.pixels_per_point <= 3.0);

        host.push_pointer_event(0, 100.0, 200.0);
        host.push_pointer_event(2, 120.0, 210.0);
        host.push_pointer_event(1, 120.0, 210.0);
        host.push_key_event(67, true);
        host.push_key_event(66, false);
        assert_eq!(host.pending_events.len(), 11);

        let _wants_kb = host.render_frame();
        assert!(host.pending_events.is_empty());
    }

    #[test]
    fn action_cancel_releases_offscreen() {
        let mut host = StudioHost::new();
        host.ui.gizmo_drag_start = Some([0.5, 0.5]);
        host.push_pointer_event(3, 100.0, 200.0);
        assert_eq!(host.pending_events.len(), 3);
        let expected = egui::pos2(-10_000.0, -10_000.0);
        assert!(matches!(
            host.pending_events[0],
            egui::Event::Touch { phase: egui::TouchPhase::Cancel, .. }
        ));
        assert_eq!(
            host.pending_events[1],
            egui::Event::PointerButton {
                pos: expected,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }
        );
        assert_eq!(host.pending_events[2], egui::Event::PointerGone);
        assert!(host.ui.gizmo_drag_start.is_none());
        assert!(host.ui.ui_drag_state.is_none());
        assert!(host.ui.panel_layout.active_splitter.is_none());
    }

    #[test]
    fn visibility_toggle_reconstructs_3d_object() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        host.sync_scene_metadata_for_playtest(&mut scene);
        assert!(scene.params.objects.iter().any(|o| o.id == u64::from(cube_id)));

        scene.pending_visibility_updates.push((cube_id, false));
        host.apply_playtest_outputs(&mut scene);
        assert!(!scene.params.objects.iter().any(|o| o.id == u64::from(cube_id)));

        scene.pending_visibility_updates.push((cube_id, true));
        host.apply_playtest_outputs(&mut scene);
        assert!(scene.params.objects.iter().any(|o| o.id == u64::from(cube_id)));
    }

    #[test]
    fn sync_metadata_uses_actual_sprite_half_extents() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let sprite_id = host.ui.scene.add_node(NodeKind::Sprite2D, None);
        if let Some(node) = host.ui.scene.node_by_id_mut(sprite_id) {
            node.node_2d.size = [120.0, 60.0];
        }
        host.sync_scene_metadata_for_playtest(&mut scene);
        let n2 = scene.nodes_2d.get(&u64::from(sprite_id)).expect("sprite2d");
        assert!((n2.half_w - 60.0).abs() < 1e-4);
        assert!((n2.half_h - 30.0).abs() < 1e-4);
    }

    #[test]
    fn tap_pick_empty_sky_clears_selection() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        host.ui.selected_node_id = Some(cube_id);
        scene.params.selected_node_id = Some(u64::from(cube_id));
        scene.params.objects.clear();

        host.apply_studio_actions(&mut scene, vec![StudioAction::TapPick3D(0.0, 0.0)]);
        assert_eq!(host.ui.selected_node_id, None);
        assert_eq!(scene.params.selected_node_id, None);
    }

    #[test]
    fn stop_audio_requested_set_on_stop_and_consumed_once() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        assert!(!host.consume_stop_audio_requested());

        host.playtest_pointers.insert(0, (50.0, 50.0));
        host.apply_studio_actions(&mut scene, vec![StudioAction::StopPlaytest]);
        assert!(host.playtest_pointers.is_empty());
        assert!(host.consume_stop_audio_requested());
        assert!(!host.consume_stop_audio_requested());
    }

    #[test]
    fn reset_egui_context_reemits_font_atlas_on_next_frame() {
        let mut host = StudioHost::new();
        let mut raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 360.0),
            )),
            max_texture_side: Some(2048),
            ..Default::default()
        };
        let first = host.egui_ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("first");
            });
        });
        assert!(
            first
                .textures_delta
                .set
                .iter()
                .any(|(id, delta)| *id == egui::TextureId::Managed(0) && delta.pos.is_none())
        );

        let second = host.egui_ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("first");
            });
        });
        assert!(
            !second
                .textures_delta
                .set
                .iter()
                .any(|(id, delta)| *id == egui::TextureId::Managed(0) && delta.pos.is_none())
        );

        host.reset_egui_context();
        raw.time = Some(1.0);
        let after_reset = host.egui_ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.label("after reset");
            });
        });
        assert!(
            after_reset
                .textures_delta
                .set
                .iter()
                .any(|(id, delta)| *id == egui::TextureId::Managed(0) && delta.pos.is_none())
        );
    }

    #[test]
    fn wants_keyboard_only_true_for_focused_text_edit() {
        let mut host = StudioHost::new();
        host.screen_px = [1280, 720];
        host.update_density(2.0);
        assert!(!host.render_frame());

        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(640.0, 360.0),
            )),
            max_texture_side: Some(2048),
            ..Default::default()
        };

        let mut slider_val = 0.5_f32;
        let btn_output = host.egui_ctx.run(raw.clone(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let btn = ui.button("Click");
                btn.request_focus();
                ui.add(egui::Slider::new(&mut slider_val, 0.0..=1.0));
            });
        });
        assert!(btn_output.platform_output.ime.is_none());

        let mut text = String::from("hello");
        let text_output = host.egui_ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let resp = ui.text_edit_singleline(&mut text);
                resp.request_focus();
            });
        });
        assert!(text_output.platform_output.ime.is_some());
    }

    #[test]
    fn opening_physics_scene_frames_elevated_meshes() {
        let mut host = StudioHost::new();
        host.ui.active_project = Some("PhysicsDemo".to_string());
        host.ui.active_scene_name = "Main".to_string();
        host.ui.scene = SceneDocument::from_template("Main", "3d_physics");
        let mut scene = SharedEditorScene::default();
        assert!((scene.params.camera_target[1] - 0.5).abs() < 1e-4);
        host.maybe_frame_opened_scene(&mut scene);
        assert!(
            scene.params.camera_target[1] > 2.0,
            "physics crate and sphere sit above the default camera target, got {:?}",
            scene.params.camera_target
        );
        assert!(scene.params.camera_dist > 4.6);
    }

    #[test]
    fn focus_node_and_child_script_binding_work() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(cube_id) {
            n.transform.position = [4.0, 2.0, -3.0];
            n.transform.scale = [2.0, 4.0, 1.0];
        }
        let script_id = host.ui.scene.add_node(NodeKind::Script, Some(cube_id));
        if let Some(s) = host.ui.scene.node_by_id_mut(script_id) {
            s.script_source = "on once { log(1) }".to_owned();
        }
        let hidden_script_id = host.ui.scene.add_node(NodeKind::Script, None);
        if let Some(s) = host.ui.scene.node_by_id_mut(hidden_script_id) {
            s.visible = false;
            s.script_source = "on once { log(2) }".to_owned();
        }

        let expected_radius = (1.0_f32 + 4.0 + 0.25).sqrt();
        let expected_dist = scene.params.framing_distance_for_radius(expected_radius, 1.0);

        host.ui.settings.smooth_camera_focus = true;
        host.apply_studio_actions(&mut scene, vec![StudioAction::FocusNode(cube_id)]);
        assert_eq!(scene.params.focus_target_goal, Some([4.0, 2.0, -3.0]));
        assert!((scene.params.focus_distance_goal.unwrap() - expected_dist).abs() < 1e-4);
        for _ in 0..120 {
            scene.params.tick_camera_smooth(0.016);
        }
        assert!((scene.params.camera_target[0] - 4.0).abs() < 1e-2);
        assert!((scene.params.camera_target[1] - 2.0).abs() < 1e-2);
        assert!((scene.params.camera_target[2] + 3.0).abs() < 1e-2);
        assert!((scene.params.camera_dist - expected_dist).abs() < 1e-2);

        host.ui.settings.smooth_camera_focus = false;
        scene.params.camera_target = [0.0, 0.0, 0.0];
        scene.params.camera_dist = 5.0;
        host.apply_studio_actions(&mut scene, vec![StudioAction::FocusNode(cube_id)]);
        assert_eq!(scene.params.camera_target, [4.0, 2.0, -3.0]);
        assert!((scene.params.camera_dist - expected_dist).abs() < 1e-4);
        assert!(scene.params.focus_target_goal.is_none());

        host.sync_scene_metadata_for_playtest(&mut scene);
        assert!(scene.node_scripts.iter().any(|(nid, _)| *nid == u64::from(cube_id)));
        assert!(!scene.node_scripts.iter().any(|(nid, _)| *nid == u64::from(script_id)));
        assert!(!scene.node_scripts.iter().any(|(nid, _)| *nid == u64::from(hidden_script_id)));
    }

    #[test]
    fn config_dir_loads_and_autosaves_studio_settings() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_studio_host_cfg_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut host = StudioHost::new();
        host.set_config_dir(dir.clone());
        host.ui.settings.show_grid = false;
        host.ui.settings.focus_lerp_speed = 18.0;
        host.ui.settings.highlight_selected_outline = false;
        host.ui.settings_dirty = true;
        host.autosave_settings_if_dirty();
        assert!(!host.ui.settings_dirty);
        assert!(dir.join("studio_settings.json").exists());

        let mut host2 = StudioHost::new();
        host2.set_config_dir(dir.clone());
        assert!(!host2.ui.settings.show_grid);
        assert!(!host2.ui.show_grid);
        assert!((host2.ui.settings.focus_lerp_speed - 18.0).abs() < 1e-5);
        assert!(!host2.ui.settings.highlight_selected_outline);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_browser_actions_and_import_flow_work_end_to_end() {
        use bbe_editor_ui::file_browser::FileBrowserAction;

        let dir = std::env::temp_dir().join(format!(
            "bbe_studio_host_fb_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut host = StudioHost::new();
        host.ui.set_storage_root(dir.clone());
        host.ui
            .storage
            .create_project("TestProj", "empty_3d")
            .unwrap();
        host.ui.open_project("TestProj");
        host.ensure_file_manager();
        assert!(host.file_manager.is_some());

        host.ui.pending_import_request = true;
        host.process_file_browser_actions();
        assert!(super::studio_poll_import_request());
        assert!(!super::studio_poll_import_request());

        host.ui
            .pending_file_actions
            .push(FileBrowserAction::CreateFolder("textures".to_string()));
        host.ui
            .pending_file_actions
            .push(FileBrowserAction::Navigate("textures".to_string()));
        host.process_file_browser_actions();
        assert_eq!(host.ui.file_browser.current_rel, "textures");

        let ok = host.deliver_imported_file("brick.png", &[137, 80, 78, 71]);
        assert!(ok);
        assert!(host
            .ui
            .available_textures
            .contains(&"textures/brick.png".to_string()));
        assert!(host
            .ui
            .file_browser
            .entries
            .iter()
            .any(|e| e.name == "brick.png" && e.kind_tag == "texture"));
        assert!(host
            .ui
            .file_browser
            .status_toast
            .as_ref()
            .is_some_and(|(m, _)| m.contains("Imported brick.png")));

        host.ui
            .pending_file_actions
            .push(FileBrowserAction::DuplicateEntry(
                "textures/brick.png".to_string(),
            ));
        host.ui.pending_file_actions.push(FileBrowserAction::CopyEntry {
            rel_path: "textures/brick.png".to_string(),
            display_name: "brick.png".to_string(),
            is_dir: false,
        });
        host.ui.pending_file_actions.push(FileBrowserAction::NavigateUp);
        host.ui
            .pending_file_actions
            .push(FileBrowserAction::PasteIntoCurrent);
        host.process_file_browser_actions();
        assert_eq!(host.ui.file_browser.current_rel, "");
        assert!(host
            .ui
            .file_browser
            .entries
            .iter()
            .any(|e| e.name == "brick.png"));

        host.ui
            .pending_file_actions
            .push(FileBrowserAction::DeleteEntry("brick.png".to_string()));
        host.process_file_browser_actions();
        assert!(!host
            .ui
            .file_browser
            .entries
            .iter()
            .any(|e| e.name == "brick.png"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn object_materials_selection_highlight_and_camera_lock_sync() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_studio_host_mat_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut host = StudioHost::new();
        host.ui.set_storage_root(dir.clone());
        host.ui
            .storage
            .create_project("MatProj", "empty_3d")
            .unwrap();
        host.ui.open_project("MatProj");
        host.ensure_file_manager();

        let cube_a = host.ui.scene.add_node(NodeKind::Cube, None);
        let cube_b = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(cube_a) {
            n.transform.position = [3.0, 1.5, -2.0];
            n.material.albedo_texture = Some("textures/albedo.png".to_string());
            n.material.emission_texture = Some("textures/emit.png".to_string());
            n.material.emission_color = [1.0, 0.5, 0.2];
            n.material.emission_strength = 2.5;
        }
        host.ui.selected_node_id = Some(cube_a);
        host.ui.explorer_state.multi_select_mode = true;
        host.ui.explorer_state.multi_selected_ids.insert(cube_a);
        host.ui.explorer_state.multi_selected_ids.insert(cube_b);
        host.ui.settings.highlight_selected_outline = true;
        host.ui.camera_locked_to_selection = true;

        let mut scene = SharedEditorScene::default();
        host.ui.sync_to_live_params(&mut scene.params);
        host.sync_object_materials(&mut scene.params);
        host.sync_selection_highlight(&mut scene.params);
        host.sync_camera_lock_and_tick(&mut scene, 0.016);

        let mat = scene
            .params
            .object_materials
            .get(&(cube_a as u64))
            .expect("material entry");
        assert!(mat
            .albedo_tex_path
            .as_deref()
            .is_some_and(|p| p.ends_with("textures/albedo.png")));
        assert!(mat
            .emission_tex_path
            .as_deref()
            .is_some_and(|p| p.ends_with("textures/emit.png")));
        assert_eq!(mat.emission_color, [1.0, 0.5, 0.2]);
        assert!((mat.emission_strength - 2.5).abs() < 1e-5);

        assert!(scene.params.highlight_selected);
        assert!(scene.params.selected_ids.contains(&(cube_a as u64)));
        assert!(scene.params.selected_ids.contains(&(cube_b as u64)));
        assert!(scene.params.camera_locked_to_selection);
        assert_eq!(scene.params.focus_target_goal, Some([3.0, 1.5, -2.0]));

        host.ui.camera_locked_to_selection = false;
        host.sync_camera_lock_and_tick(&mut scene, 0.016);
        assert!(!scene.params.camera_locked_to_selection);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn group_move_propagates_to_children_and_highlights_descendants() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let group_id = host.ui.scene.add_node(NodeKind::Node3D, None);
        if let Some(g) = host.ui.scene.node_by_id_mut(group_id) {
            g.name = "leg left".to_string();
        }
        let child_id = host.ui.scene.add_node(NodeKind::Cube, Some(group_id));
        if let Some(c) = host.ui.scene.node_by_id_mut(child_id) {
            c.name = "shin".to_string();
            c.parent_id = Some(group_id);
        }
        if let Some(c) = host.ui.scene.node_by_id_mut(child_id) {
            c.transform.position = [1.0, 2.0, 3.0];
        }
        if let Some(g) = host.ui.scene.node_by_id_mut(group_id) {
            g.transform.position = [10.0, 0.0, -5.0];
        }
        host.ui.selected_node_id = Some(group_id);
        host.ui.scene.select_node(Some(group_id));
        host.ui.sync_to_live_params(&mut scene.params);
        host.sync_selection_highlight(&mut scene.params);
        let child_obj = scene
            .params
            .objects
            .iter()
            .find(|o| o.id == child_id as u64)
            .expect("child mesh synced");
        assert!((child_obj.position[0] - 11.0).abs() < 1e-4);
        assert!((child_obj.position[1] - 2.0).abs() < 1e-4);
        assert!((child_obj.position[2] - (-2.0)).abs() < 1e-4);
        assert!(scene.params.selected_ids.contains(&(child_id as u64)));
    }

    #[test]
    fn two_finger_cancel_suppresses_accidental_tap_deselect() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        host.ui.selected_node_id = Some(cube_id);
        host.ui.scene.select_node(Some(cube_id));
        host.push_pointer_event(3, 100.0, 100.0);
        host.apply_studio_actions(&mut scene, vec![StudioAction::TapPick3D(0.99, 0.99)]);
        assert_eq!(host.ui.selected_node_id, Some(cube_id));
    }

    #[test]
    fn particle_burst_spawns_live_particles() {
        let mut host = StudioHost::new();
        let em_id = host.ui.scene.add_node(NodeKind::ParticleEmitter, None);
        host.ui.selected_node_id = Some(em_id);
        host.ui.particle_burst_timer = 1.0;
        host.particle_sim
            .step(&host.ui.scene, host.ui.selected_node_id, host.ui.particle_burst_timer, 0.016);
        assert!(!host.particle_sim.particles.is_empty());
    }

    #[test]
    fn importing_obj_spawns_custom_mesh_node() {
        let mut host = StudioHost::new();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_obj_import_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(tmp.join("projects"));
        host.ui.set_storage_root(tmp.clone());
        host.ui.storage.create_project("ModelProj", "empty_3d").unwrap();
        host.ui.open_project("ModelProj");
        host.ensure_file_manager();
        let obj = b"v 0 0 0
v 1 0 0
v 0 1 0
f 1 2 3
";
        assert!(host.deliver_imported_file("tri.obj", obj));
        for _ in 0..200 {
            if host.poll_pending_model_imports() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let sel = host.ui.selected_node_id.expect("spawned node selected");
        let node = host.ui.scene.node_by_id(sel).unwrap();
        assert_eq!(node.name, "tri");
        assert!(
            node.mesh
                .mesh_path
                .as_deref()
                .unwrap_or("")
                .ends_with("tri.obj#sub=0")
        );
        let mut params = bbe_renderer::LiveSceneParams::default();
        host.sync_custom_meshes(&mut params);
        assert_eq!(params.custom_meshes.len(), 1);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn key_with_meta_maps_modifiers_and_wasd_playtest_inputs() {
        let mut host = StudioHost::new();
        host.push_key_event_with_meta(29, true, 0x1000);
        assert!(host.pending_events.iter().any(|ev| matches!(
            ev,
            egui::Event::Key {
                key: egui::Key::A,
                pressed: true,
                modifiers,
                ..
            } if modifiers.ctrl && modifiers.command
        )));
        host.ui.playtest_running = true;
        host.push_key_event_with_meta(51, true, 0);
        host.push_key_event_with_meta(32, true, 0);
        host.push_key_event_with_meta(62, true, 0);
        let mut scene = crate::SharedEditorScene::default();
        host.apply_playtest_keyboard_input(&mut scene);
        assert!(scene.input_x > 0.5);
        assert!(scene.input_y < -0.5);
        assert_ne!(scene.input_pressed_mask & 1, 0);
        host.push_key_event_with_meta(51, false, 0);
        host.push_key_event_with_meta(32, false, 0);
        host.push_key_event_with_meta(62, false, 0);
        assert!(host.playtest_keys_held.is_empty());
    }

    #[test]
    fn environment_never_highlighted_and_locked_nodes_skipped_in_pick() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let env_id = host.ui.scene.environment_id().expect("env");
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(c) = host.ui.scene.node_by_id_mut(cube_id) {
            c.transform.position = [0.0, 0.75, 0.0];
            c.locked = true;
        }
        host.ui.selected_node_id = Some(env_id);
        host.ui.scene.select_node(Some(env_id));
        host.ui.sync_to_live_params(&mut scene.params);
        host.sync_selection_highlight(&mut scene.params);
        assert!(scene.params.selected_ids.is_empty());
        assert_eq!(scene.params.selected_node_id, None);
        scene.locked_ids.insert(cube_id as u64);
        scene.environment_id = Some(env_id as u64);
        let picked = scene.pick_node(0.5, 0.5);
        assert_ne!(picked, Some(cube_id as u64));
        assert_ne!(picked, Some(env_id as u64));
    }

    #[test]
    fn gpu_particles_emit_flipbook_uvs_and_forward_bursts() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let em_id = host.ui.scene.add_node(NodeKind::ParticleEmitter, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(em_id) {
            n.transform.position = [1.0, 2.0, 3.0];
            n.particles.flipbook_enabled = true;
            n.particles.flipbook_columns = 2;
            n.particles.flipbook_rows = 2;
            n.particles.gravity = -4.0;
        }
        host.particle_sim.burst_node(&host.ui.scene, em_id, 6);
        assert_eq!(host.particle_sim.particles.len(), 6);
        host.particle_sim.step(&host.ui.scene, Some(em_id), 0.0, 0.1);
        let mut live = Vec::new();
        host.particle_sim.fill_live_particles(&mut live);
        assert!(!live.is_empty());
        assert!(((live[0].uv_rect[2] - live[0].uv_rect[0]) - 0.5).abs() < 1e-4);
        assert!(((live[0].uv_rect[3] - live[0].uv_rect[1]) - 0.5).abs() < 1e-4);
        scene.pending_particle_bursts.push((em_id, 4));
        let before = host.particle_sim.particles.len();
        host.apply_playtest_outputs(&mut scene);
        assert_eq!(host.particle_sim.particles.len(), before + 4);
    }

    #[test]
    fn full_asset_export_packs_scene_json_meshes_textures_and_scripts() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_full_export_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(tmp.join("projects"));
        host.ui.set_storage_root(tmp.clone());
        host.ui.storage.create_project("FullExportProj", "empty_3d").unwrap();
        host.ui.open_project("FullExportProj");
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(cube_id) {
            n.script_source = "on repeat(dt) { rotate(0, 0.0, 45.0 * dt, 0.0) }".to_string();
        }
        let proj_root = host.ui.storage.project_dir("FullExportProj");
        let _ = std::fs::create_dir_all(proj_root.join("models"));
        let _ = std::fs::write(proj_root.join("models").join("hero.obj"), b"v 0 0 0
v 1 0 0
v 0 1 0
f 1 2 3
");
        let out_pak = tmp.join("full_game.bbpak");
        host.apply_studio_actions(
            &mut scene,
            vec![StudioAction::ExportBbpak {
                app_name: "FullGame".to_string(),
                package_id: "com.test.fullgame".to_string(),
                out_path: out_pak.clone(),
            }],
        );
        assert!(out_pak.exists());
        let bytes = std::fs::read(&out_pak).expect("read bbpak");
        let pak = bbe_assets::BbpakArchive::from_bytes(&bytes).expect("valid bbpak");
        assert!(pak.get_asset("scenes/main.bbscene").is_some());
        assert!(pak.get_asset("models/hero.obj").is_some());
        assert!(pak.get_asset(&format!("scripts/node_{cube_id}.bb")).is_some());
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wave4_batch_c_dual_thumb_pinch_guard_and_gizmo_centroid() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        host.ui.active_project = Some("TestProj".to_string());
        host.pixels_per_point = 1.0;
        host.last_viewport_rect_logical = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1000.0, 600.0));

        host.push_pointer_event(3, 500.0, 300.0);
        assert!(host.suppress_next_tap_pick);
        host.push_pointer_event(4, 500.0, 300.0);
        assert!(host.suppress_next_tap_pick);
        host.push_pointer_event(1, 500.0, 300.0);
        assert!(host.suppress_next_tap_pick);
        host.push_pointer_event(0, 100.0, 500.0);
        assert!(!host.suppress_next_tap_pick);

        host.handle_multi_touch(&mut scene, 1, 0, 122.0, 500.0);
        assert!(host.playtest_pointers.is_empty());

        let a = host.ui.scene.add_node(NodeKind::Cube, None);
        let b = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(na) = host.ui.scene.node_by_id_mut(a) {
            na.transform.position = [0.0, 0.0, 0.0];
            na.transform.rotation_deg = [0.0, 45.0, 0.0];
        }
        if let Some(nb) = host.ui.scene.node_by_id_mut(b) {
            nb.transform.position = [4.0, 2.0, 0.0];
        }
        host.ui.gizmo_space_local = true;
        host.ui.selected_node_id = Some(a);
        host.ui.scene.select_node(Some(a));
        host.ui.scene.selected_ids = vec![a, b];
        host.ui.sync_to_live_params(&mut scene.params);
        host.sync_gizmo_selection_state(&mut scene.params);
        assert_eq!(scene.params.selected_origin, Some([2.0, 1.0, 0.0]));
        assert_eq!(scene.params.gizmo_rotation_deg, [0.0, 0.0, 0.0]);
    }

    #[test]
    fn wave4_batch_c_directional_light_tonemap_and_safe_paths() {
        let mut host = StudioHost::new();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_wave4c_safe_path_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(tmp.join("projects"));
        host.ui.set_storage_root(tmp.clone());
        host.ui.storage.create_project("SafeProj", "empty_3d").unwrap();
        host.ui.open_project("SafeProj");

        host.ui.scene.nodes.retain(|n| n.kind != NodeKind::SunLight);
        let dl_id = host.ui.scene.add_node(NodeKind::DirectionalLight, None);
        if let Some(dl) = host.ui.scene.node_by_id_mut(dl_id) {
            dl.light.intensity = 2.2;
            dl.light.shadow_bias = 0.003;
            dl.light.shadow_distance = 72.0;
        }
        host.ui.scene.post_process.tonemap_mode = 4;
        let mut scene = crate::SharedEditorScene::default();
        host.sync_playtest_live_edits(&mut scene);
        assert!((scene.params.sun_intensity - 2.2).abs() < 1e-5);
        assert!((scene.params.shadow_bias - 0.003).abs() < 1e-6);
        assert!((scene.params.shadow_distance - 72.0).abs() < 1e-4);
        assert_eq!(scene.params.tonemap_mode, 4);

        host.ui
            .pending_file_actions
            .push(bbe_editor_ui::file_browser::FileBrowserAction::SpawnModelInScene(
                "../escape.obj".to_string(),
            ));
        host.ui
            .pending_file_actions
            .push(bbe_editor_ui::file_browser::FileBrowserAction::UnpackArchive(
                "../escape.zip".to_string(),
            ));
        let before_count = host.ui.scene.nodes.len();
        host.process_file_browser_actions();
        assert_eq!(host.ui.scene.nodes.len(), before_count);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wave2_arc_submesh_cache_version_and_model_collider_wireframes() {
        let mut host = StudioHost::new();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_wave2_multi_obj_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(tmp.join("projects"));
        host.ui.set_storage_root(tmp.clone());
        host.ui.storage.create_project("Wave2Proj", "empty_3d").unwrap();
        host.ui.open_project("Wave2Proj");
        host.ensure_file_manager();

        let obj = b"o PartA
v 0 0 0
v 1 0 0
v 0 1 0
v 0 0 1
f 1 2 3
f 1 2 4
f 2 3 4
f 1 3 4
o PartB
v 2 0 0
v 3 0 0
v 2 1 0
v 2 0 1
f 5 6 7
f 5 6 8
f 6 7 8
f 5 7 8
";
        assert!(host.deliver_imported_file("robot.obj", obj));
        for _ in 0..200 {
            if host.poll_pending_model_imports() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }

        let prog = host.ui.import_progress.as_ref().expect("import progress");
        assert!(prog.completed);
        assert!(prog.error.is_none());
        assert!(prog.meshes_created >= 2);

        let root_id = host.ui.selected_node_id.expect("root selected");
        let root_node = host.ui.scene.node_by_id(root_id).unwrap();
        assert_eq!(root_node.kind, NodeKind::Node3D);
        assert!(root_node.collider.enabled);
        assert_eq!(root_node.collider.shape, bbe_editor_ui::ColliderShapeKind::Model);

        let mut scene = crate::SharedEditorScene::default();
        host.ui.settings.show_collider_wireframes = true;
        host.ui.sync_to_live_params(&mut scene.params);
        host.sync_custom_meshes(&mut scene.params);
        let v1 = scene.params.custom_meshes_version;
        assert!(v1 >= 1);
        host.sync_custom_meshes(&mut scene.params);
        assert_eq!(scene.params.custom_meshes_version, v1);

        host.sync_collider_wireframes(&mut scene.params);
        let model_wires: Vec<_> = scene
            .params
            .collider_wireframes
            .iter()
            .filter(|w| w.shape == 4)
            .collect();
        assert!(model_wires.len() >= 2);
        assert!(model_wires.iter().all(|w| w.custom_edges.is_some()));

        host.sync_scene_metadata_for_playtest(&mut scene);
        let root_phys = scene
            .physics_configs
            .get(&(root_id as u64))
            .expect("root compound physics");
        assert_eq!(root_phys.collider_shape, 8);
        assert!(matches!(
            root_phys.model_collider,
            Some(bbe_engine::playtest::ModelColliderPayload::Compound(_))
        ));
        assert!(root_phys.trimesh_data.is_none());
        for mid in host.ui.scene.descendant_mesh_ids(root_id) {
            assert!(!scene.physics_configs.contains_key(&(mid as u64)));
        }

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wave2_gap_fills_script_open_particle_flipbook_and_export_options() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_wave2_gaps_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        let _ = std::fs::create_dir_all(tmp.join("projects"));
        host.ui.set_storage_root(tmp.clone());
        host.ui.storage.create_project("GapProj", "empty_3d").unwrap();
        host.ui.open_project("GapProj");
        host.ensure_file_manager();

        let proj_root = host.ui.storage.project_dir("GapProj");
        let _ = std::fs::create_dir_all(proj_root.join("scripts"));
        let _ = std::fs::write(
            proj_root.join("scripts/hero.bb"),
            "on once {\n    let init = 1\n}\n",
        );

        host.ui
            .pending_file_actions
            .push(bbe_editor_ui::file_browser::FileBrowserAction::OpenFile(
                "scripts/hero.bb".to_string(),
            ));
        host.process_file_browser_actions();
        assert!(host.ui.script_mode_active);
        assert_eq!(host.ui.active_script_tab, bbe_editor_ui::ScriptTab::File);
        assert_eq!(host.ui.active_script_file_path.as_deref(), Some("scripts/hero.bb"));
        assert_eq!(host.ui.active_script_str(), "on once {\n    let init = 1\n}\n");

        let em_id = host.ui.scene.add_node(NodeKind::ParticleEmitter, None);
        if let Some(em) = host.ui.scene.node_by_id_mut(em_id) {
            em.particles.flipbook_texture = Some("textures/fire.png".to_string());
        }
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(c) = host.ui.scene.node_by_id_mut(cube_id) {
            c.material.has_packed_ao = true;
        }
        host.sync_object_materials(&mut scene.params);
        assert!(scene
            .params
            .particle_flipbook_texture
            .as_deref()
            .is_some_and(|p| p.ends_with("textures/fire.png")));
        assert!(scene
            .params
            .object_materials
            .get(&(cube_id as u64))
            .is_some_and(|m| m.has_packed_ao));

        host.ui.project_settings.orientation = "Portrait".to_string();
        host.ui.project_settings.renderer_preference = "GLES3".to_string();
        host.ui.project_settings.target_fps = 90;
        let out_pak = tmp.join("opts.bbpak");
        host.apply_studio_actions(
            &mut scene,
            vec![StudioAction::ExportBbpak {
                app_name: "OptsGame".to_string(),
                package_id: "com.test.opts".to_string(),
                out_path: out_pak.clone(),
            }],
        );
        let bytes = std::fs::read(&out_pak).expect("read opts.bbpak");
        let pak = bbe_assets::BbpakArchive::from_bytes(&bytes).expect("valid bbpak");
        let manifest_rec = pak.get_asset("manifest.json").expect("manifest.json");
        let manifest = std::str::from_utf8(manifest_rec.data).expect("utf8 manifest");
        assert!(manifest.contains("Portrait"));
        assert!(manifest.contains("GLES3"));
        assert!(manifest.contains("90"));

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn wave2_android_host_text_input_effective_ppp_focus_zoom_and_camera3d() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();

        host.pending_events.clear();
        host.push_text_input("line1\r\nline2\r\n");
        let text_chunks: Vec<String> = host
            .pending_events
            .iter()
            .filter_map(|ev| match ev {
                egui::Event::Text(s) => Some(s.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(text_chunks, vec!["line1".to_string(), "line2".to_string()]);
        let enter_events: Vec<bool> = host
            .pending_events
            .iter()
            .filter_map(|ev| match ev {
                egui::Event::Key {
                    key: egui::Key::Enter,
                    pressed,
                    ..
                } => Some(*pressed),
                _ => None,
            })
            .collect();
        assert_eq!(enter_events, vec![true, false, true, false]);

        host.pixels_per_point = 2.0;
        host.ui.settings.ui_scale = 1.25;
        assert!((host.effective_ppp() - 2.5).abs() < 1e-5);
        host.pending_events.clear();
        host.push_pointer_event(0, 250.0, 500.0);
        assert!(host.pending_events.iter().any(|ev| matches!(
            ev,
            egui::Event::PointerMoved(p) if (p.x - 100.0).abs() < 1e-3 && (p.y - 200.0).abs() < 1e-3
        )));

        let group_id = host.ui.scene.add_node(NodeKind::Node3D, None);
        if let Some(g) = host.ui.scene.node_by_id_mut(group_id) {
            g.transform.position = [0.0, 0.0, 0.0];
        }
        let mesh_id = host.ui.scene.add_node(NodeKind::Mesh3D, Some(group_id));
        if let Some(m) = host.ui.scene.node_by_id_mut(mesh_id) {
            m.transform.position = [10.0, 0.0, 0.0];
            m.mesh.mesh_path = Some("models/offcenter.glb#sub=0".to_string());
        }
        let dummy_mesh = super::Arc::new(super::CpuMesh {
            positions: vec![[4.0, 0.0, 0.0], [6.0, 2.0, 2.0], [4.0, 2.0, 0.0]],
            normals: vec![[0.0, 1.0, 0.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            colors: Vec::new(),
            indices: vec![0, 1, 2],
            ..super::CpuMesh::default()
        });
        host.insert_cached_mesh(
            "models/offcenter.glb#sub=0".to_string(),
            dummy_mesh,
            [4.0, 0.0, 0.0],
            [6.0, 2.0, 2.0],
            None,
        );
        host.ui.selected_node_id = Some(mesh_id);
        host.ui.scene.select_node(Some(mesh_id));
        host.sync_gizmo_selection_state(&mut scene.params);
        assert_eq!(scene.params.selected_origin, Some([15.0, 1.0, 1.0]));

        host.ui.sync_to_live_params(&mut scene.params);
        host.sync_custom_mesh_bounds(&mut scene.custom_mesh_bounds);
        scene.objects_in_world_space = true;
        assert_eq!(
            scene.selected_world_origin(mesh_id as u64),
            Some([15.0, 1.0, 1.0])
        );

        host.ui.settings.smooth_camera_focus = false;
        host.apply_studio_actions(&mut scene, vec![StudioAction::FocusNode(group_id)]);
        assert_eq!(scene.params.camera_target, [15.0, 1.0, 1.0]);
        assert!(scene.params.camera_dist >= 0.35 && scene.params.camera_dist <= 2500.0);

        scene.params.camera_dist = 0.35;
        let before_target = scene.params.camera_target;
        host.apply_studio_actions(&mut scene, vec![StudioAction::ZoomCamera(-4.0)]);
        assert!((scene.params.camera_dist - 0.35).abs() < 1e-4);
        let moved = (super::Vec3::from_array(scene.params.camera_target)
            - super::Vec3::from_array(before_target))
            .length();
        assert!(moved > 0.01);

        host.ui.scene.nodes.retain(|n| n.kind != NodeKind::Camera);
        host.ui.workspace_mode = super::WorkspaceMode::Mode3D;
        host.ui.playtest_running = true;
        host.apply_studio_actions(&mut scene, vec![StudioAction::StartPlaytest]);
        assert!(!host.ui.playtest_running);
        assert!(host.ui.missing_camera_modal);
        assert!(scene.playtest.is_none());

        host.render_frame();
        assert!((host.cached_render_params.ui_pixels_per_point - 2.5).abs() < 1e-4);
        assert_eq!(
            host.cached_render_params.scene_revision,
            host.ui.scene_revision
        );
    }

    #[test]
    fn wave1c_pinch_latch_touch_cancel_and_viewport_reset() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        host.ui.active_project = Some("PinchProj".to_string());
        host.pixels_per_point = 1.0;
        host.ui.settings.ui_scale = 1.0;
        host.last_viewport_rect_logical =
            egui::Rect::from_min_size(egui::pos2(200.0, 100.0), egui::vec2(600.0, 400.0));

        assert!(host.pinch_in_viewport.is_none());
        let outside = host.resolve_pinch_zoom(1.2, 5.0, 5.0, 50.0, 50.0);
        assert!(outside.is_none());
        assert_eq!(host.pinch_in_viewport, Some(false));
        let still_blocked = host.resolve_pinch_zoom(1.2, 5.0, 5.0, 400.0, 250.0);
        assert!(still_blocked.is_none());

        host.end_pinch_gesture();
        assert!(host.pinch_in_viewport.is_none());

        let inside = host.resolve_pinch_zoom(1.25, 10.0, 0.0, 400.0, 250.0);
        assert!(inside.is_some());
        assert_eq!(host.pinch_in_viewport, Some(true));
        let (ppp, focus_offset, zs, ps) = inside.unwrap();
        let before_dist = scene.params.camera_dist;
        StudioHost::apply_pinch_to_scene(&mut scene, 1.25, 10.0, 0.0, ppp, focus_offset, zs, ps);
        assert!(scene.params.camera_dist < before_dist);

        let drifted = host.resolve_pinch_zoom(1.2, 8.0, -4.0, 10.0, 10.0);
        assert!(drifted.is_some());
        assert_eq!(host.pinch_in_viewport, Some(true));
        let (ppp2, fo2, zs2, ps2) = drifted.unwrap();
        let mid_dist = scene.params.camera_dist;
        StudioHost::apply_pinch_to_scene(&mut scene, 1.2, 8.0, -4.0, ppp2, fo2, zs2, ps2);
        assert!(scene.params.camera_dist < mid_dist);

        host.push_pointer_event(0, 400.0, 250.0);
        assert!(host.pinch_in_viewport.is_none());

        let re_latched = host.resolve_pinch_zoom(1.1, 0.0, 0.0, 400.0, 250.0);
        assert!(re_latched.is_some());
        assert_eq!(host.pinch_in_viewport, Some(true));

        host.pending_events.clear();
        host.push_pointer_event(3, 400.0, 250.0);
        assert!(host.pinch_in_viewport.is_none());
        assert_eq!(host.pending_events.len(), 3);
        assert!(matches!(
            host.pending_events[0],
            egui::Event::Touch { phase: egui::TouchPhase::Cancel, .. }
        ));
        assert!(matches!(
            host.pending_events[1],
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed: false,
                ..
            } if pos.x == -10_000.0 && pos.y == -10_000.0
        ));
        assert!(matches!(host.pending_events[2], egui::Event::PointerGone));

        host.ui.active_project = None;
        host.last_viewport_rect_logical =
            egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(500.0, 300.0));
        let _ = host.render_frame();
        assert_eq!(host.last_viewport_rect_logical, egui::Rect::NOTHING);
        assert!(host.egui_ctx.pointer_latest_pos().is_none());
    }

    #[test]
    fn unified_material_application_and_sampler_ao_sync_match_across_import_paths() {
        use super::{
            ImportedFilterMode, ImportedMaterial, ImportedMesh, ImportedWrapMode,
            ProjectFileManager, SamplerFilter, SamplerWrap, TextureFilterMode, TextureWrapMode,
        };
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_task3_mat_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let _ = std::fs::create_dir_all(&tmp);
        host.file_manager = Some(ProjectFileManager::new(&tmp).expect("fm"));

        let mut mat = ImportedMaterial {
            name: "UnifiedMat".to_string(),
            base_color: [0.4, 0.6, 0.8, 0.7],
            opacity: 0.7,
            alpha_mode: 2,
            alpha_cutoff: 0.35,
            metallic: 0.25,
            roughness: 0.55,
            emissive: [0.1, 0.5, 0.9],
            emissive_strength: 2.5,
            double_sided: true,
            normal_scale: 2.25,
            unlit: true,
            albedo_rel_path: Some("albedo.png".to_string()),
            normal_rel_path: Some("normal.png".to_string()),
            orm_rel_path: Some("orm.png".to_string()),
            occlusion_rel_path: Some("ao.png".to_string()),
            emissive_rel_path: Some("emit.png".to_string()),
            occlusion_strength: 0.65,
            has_packed_ao: false,
            wrap_u: ImportedWrapMode::ClampToEdge,
            wrap_v: ImportedWrapMode::MirroredRepeat,
            filter: ImportedFilterMode::Nearest,
            ..ImportedMaterial::default()
        };
        mat.custom_properties
            .insert("khr_specular_factor".to_string(), "0.200,0.200,0.200".to_string());

        let node_a = host.ui.scene.add_node(NodeKind::Mesh3D, None);
        let node_b = host.ui.scene.add_node(NodeKind::Mesh3D, None);

        let mut mats_applied = 0usize;
        let mut tex_applied = 0usize;
        let mut props_imported = 0usize;
        host.apply_imported_material_to_node(
            node_a,
            &mat,
            "models/prop.glb",
            &[],
            &mut mats_applied,
            &mut tex_applied,
            &mut props_imported,
        );
        assert_eq!(mats_applied, 1);
        assert_eq!(tex_applied, 5);
        assert_eq!(props_imported, 1);

        let imported_mesh = ImportedMesh {
            positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
            normals: vec![[0.0, 0.0, 1.0]; 3],
            uvs: vec![[0.0, 0.0]; 3],
            colors: Vec::new(),
            indices: vec![0, 1, 2],
            bounds_min: [0.0; 3],
            bounds_max: [1.0, 1.0, 0.0],
            material: Some(mat),
            embedded_textures: Vec::new(),
            ..ImportedMesh::default()
        };
        host.extract_and_apply_model_material("models/prop.glb", &imported_mesh, node_b);

        let na = host.ui.scene.node_by_id(node_a).unwrap().clone();
        let nb = host.ui.scene.node_by_id(node_b).unwrap().clone();
        assert_eq!(na.material, nb.material);
        assert_eq!(na.mesh.double_sided, nb.mesh.double_sided);
        assert_eq!(na.custom_properties, nb.custom_properties);
        assert_eq!(na.material.ao_map.as_deref(), Some("models/ao.png"));
        assert!((na.material.ao_strength - 0.65).abs() < 1e-6);
        assert_eq!(na.material.texture_wrap_u, TextureWrapMode::ClampToEdge);
        assert_eq!(na.material.texture_wrap_v, TextureWrapMode::MirroredRepeat);
        assert_eq!(na.material.texture_filter, TextureFilterMode::Nearest);

        host.sync_object_materials(&mut scene.params);
        let synced = scene
            .params
            .object_materials
            .get(&(node_a as u64))
            .expect("synced object material");
        assert!(synced.ao_path.as_deref().is_some_and(|p| p.ends_with("models/ao.png")));
        assert!((synced.ao_strength - 0.65).abs() < 1e-6);
        assert_eq!(synced.texture_wrap_u, SamplerWrap::ClampToEdge);
        assert_eq!(synced.texture_wrap_v, SamplerWrap::MirroredRepeat);
        assert_eq!(synced.texture_filter, SamplerFilter::Nearest);
        assert_eq!(synced.cull_mode, super::MaterialCullMode::Disabled);
        assert!((synced.normal_scale - 2.25).abs() < 1e-6);
        assert!(synced.unshaded);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn task5_studio_host_syncs_material_override_overlay_transparency_and_lod_bias() {
        let tmp = std::env::temp_dir().join("bbe_task5_host_geom");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();
        let mut host = StudioHost::new();
        let cube_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(node) = host.ui.scene.node_by_id_mut(cube_id) {
            let mut ov = bbe_editor_ui::MaterialProps::default();
            ov.base_color = [0.2, 0.5, 0.9];
            ov.emission_strength = 1.2;
            ov.shading_mode = bbe_editor_ui::ShadingMode::Unshaded;
            let mut ol = bbe_editor_ui::MaterialProps::default();
            ol.alpha_mode = 2;
            ol.opacity = 0.4;
            ol.shading_mode = bbe_editor_ui::ShadingMode::Unshaded;
            ol.emission_strength = 0.5;
            node.geometry.material_override = Some(ov);
            node.geometry.material_overlay = Some(ol);
            node.geometry.transparency = 0.5;
            node.geometry.lod_bias = 2.0;
        }
        let mut params = super::LiveSceneParams::default();
        host.sync_object_materials(&mut params);
        let base_mat = params
            .object_materials
            .get(&(cube_id as u64))
            .expect("base override material synced");
        assert!(base_mat.unshaded);
        assert!((base_mat.emission_strength - 1.2).abs() < 1e-6);
        assert_eq!(base_mat.alpha_mode, 2);
        assert!((base_mat.opacity - 0.5).abs() < 1e-6);
        assert!((base_mat.lod_bias - 2.0).abs() < 1e-6);

        let ol_mat = params
            .object_overlay_materials
            .get(&(cube_id as u64))
            .expect("overlay material synced");
        assert!(ol_mat.unshaded);
        assert_eq!(ol_mat.alpha_mode, 2);
        assert!((ol_mat.opacity - 0.2).abs() < 1e-6);
        assert!((ol_mat.emission_strength - 0.5).abs() < 1e-6);
        assert!((ol_mat.lod_bias - 2.0).abs() < 1e-6);

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn select_mode_surface_drag_rests_on_objects_and_ground_and_orbits_sky() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        scene.params.camera_target = [0.0, 0.5, 0.0];
        scene.params.camera_dist = 10.0;
        scene.params.camera_yaw = 0.0;
        scene.params.camera_pitch = 0.95;
        scene.params.snap_enabled = false;

        let platform_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(node) = host.ui.scene.node_by_id_mut(platform_id) {
            node.transform.position = [0.0, 0.5, 0.0];
            node.transform.scale = [4.0, 1.0, 4.0];
        }
        let mover_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(node) = host.ui.scene.node_by_id_mut(mover_id) {
            node.transform.position = [3.0, 0.5, 0.0];
            node.transform.scale = [1.0, 1.0, 1.0];
        }
        scene.params.objects.clear();
        for &nid in &[platform_id, mover_id] {
            let wt = host.ui.scene.world_transform(nid);
            let mut obj = super::LiveSceneObject::default();
            obj.id = u64::from(nid);
            obj.shape = bbe_renderer::PrimitiveShape::Cube;
            obj.position = wt.position;
            obj.rotation_deg = wt.rotation_deg;
            obj.scale = wt.scale;
            scene.params.objects.push(obj);
        }

        let mut hit_mover_uv = None;
        for ix in 0..=40 {
            for iy in 0..=40 {
                let nx = ix as f32 / 40.0;
                let ny = iy as f32 / 40.0;
                if scene.pick_node(nx, ny) == Some(u64::from(mover_id)) {
                    hit_mover_uv = Some((nx, ny));
                    break;
                }
            }
            if hit_mover_uv.is_some() {
                break;
            }
        }
        let (start_nx, start_ny) = hit_mover_uv.expect("mover cube should be pickable");

        host.handle_surface_drag(&mut scene, start_nx, start_ny, 0.0, 0.0, 0);
        assert_eq!(host.surface_drag_node_id, Some(mover_id));
        assert_eq!(host.ui.selected_node_id, Some(mover_id));

        host.handle_surface_drag(&mut scene, 0.5, 0.45, 0.0, 0.0, 1);
        let pos_on_platform = host
            .ui
            .scene
            .node_by_id(mover_id)
            .unwrap()
            .transform
            .position;
        assert!(
            (pos_on_platform[1] - 1.5).abs() < 0.08,
            "cube dragged onto 1m-tall platform should rest at Y=1.5, got {:?}",
            pos_on_platform
        );

        host.handle_surface_drag(&mut scene, 0.12, 0.65, 0.0, 0.0, 1);
        let pos_on_ground = host
            .ui
            .scene
            .node_by_id(mover_id)
            .unwrap()
            .transform
            .position;
        assert!(
            (pos_on_ground[1] - 0.5).abs() < 0.05,
            "cube dragged onto ground should rest at Y=0.5, got {:?}",
            pos_on_ground
        );

        host.handle_surface_drag(&mut scene, 0.0, 0.0, 0.0, 0.0, 2);
        assert_eq!(host.surface_drag_node_id, None);

        let yaw_before = scene.params.camera_yaw;
        host.handle_surface_drag(&mut scene, 0.05, 0.05, 0.0, 0.0, 0);
        assert_eq!(host.surface_drag_node_id, None);
        host.handle_surface_drag(&mut scene, 0.15, 0.05, -0.2, 0.0, 1);
        assert!(
            (scene.params.camera_yaw - yaw_before).abs() > 1e-3,
            "dragging empty sky in Select mode should orbit camera"
        );
        host.handle_surface_drag(&mut scene, 0.0, 0.0, 0.0, 0.0, 2);
    }

    #[test]
    fn imported_american_backyard_deck_glb_loads_all_nodes_and_materials() {
        let glb = std::path::Path::new("/working_dir/c_faf722887b3feb68/user_uploaded_files/ttl=63d/user_uploaded/american_backyard_deck.glb");
        if !glb.exists() {
            return;
        }
        let scene = super::load_model_scene(glb).expect("american_backyard_deck.glb must import cleanly");
        assert_eq!(scene.nodes.len(), 26);
        assert!(scene.materials.len() >= 9);
        assert!(scene.textures.len() >= 12);
        assert!(scene.root_scale > 0.5 && scene.root_scale <= 2.0);
    }

    #[test]
    fn wave2a_freeze_camera_undo_restore_local_writeback_and_locks() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();

        let parent_id = host.ui.scene.add_node(NodeKind::Node3D, None);
        if let Some(p) = host.ui.scene.node_by_id_mut(parent_id) {
            p.transform.position = [10.0, 0.0, 0.0];
            p.transform.scale = [2.0, 2.0, 2.0];
            p.locked = true;
        }
        let child_id = host.ui.scene.add_node(NodeKind::Cube, Some(parent_id));
        if let Some(c) = host.ui.scene.node_by_id_mut(child_id) {
            c.physics.enabled = true;
            c.physics.freeze_position = [true, false, true];
            c.physics.freeze_rotation = [false, true, false];
        }
        let s1 = host.ui.scene.add_node(NodeKind::Script, Some(child_id));
        if let Some(n) = host.ui.scene.node_by_id_mut(s1) {
            n.script_source = "on once { set_ui_value(1, 1.0) }".to_string();
        }
        let s2 = host.ui.scene.add_node(NodeKind::Script, Some(child_id));
        if let Some(n) = host.ui.scene.node_by_id_mut(s2) {
            n.script_source = "on once { set_ui_value(2, 2.0) }".to_string();
        }
        let cam_id = host.ui.scene.add_node(NodeKind::Camera, None);
        if let Some(cam) = host.ui.scene.node_by_id_mut(cam_id) {
            cam.camera.orthographic = true;
            cam.camera.ortho_size = 7.5;
            cam.camera.clear_color = [0.1, 0.2, 0.3];
            cam.camera.priority = 5;
        }

        host.sync_scene_metadata_for_playtest(&mut scene);
        let phys = scene.physics_configs.get(&(child_id as u64)).expect("physics config");
        assert_eq!(phys.freeze_position, [true, false, true]);
        assert_eq!(phys.freeze_rotation, [false, true, false]);
        let child_scripts: Vec<&String> = scene
            .node_scripts
            .iter()
            .filter(|(nid, _)| *nid == child_id as u64)
            .map(|(_, s)| s)
            .collect();
        assert_eq!(child_scripts.len(), 2);
        let cam_cfg = scene.camera_nodes.get(&(cam_id as u64)).expect("camera config");
        assert!(cam_cfg.orthographic);
        assert!((cam_cfg.ortho_size - 7.5).abs() < 1e-5);
        assert_eq!(cam_cfg.clear_color, [0.1, 0.2, 0.3]);
        assert_eq!(cam_cfg.priority, 5);

        let mut obj = super::LiveSceneObject::default();
        obj.id = child_id as u64;
        obj.position = [14.0, 2.0, 0.0];
        obj.rotation_deg = [0.0, 0.0, 0.0];
        obj.scale = [4.0, 2.0, 2.0];
        scene.params.objects = vec![obj];
        host.apply_playtest_outputs(&mut scene);
        let child_local = host.ui.scene.node_by_id(child_id).unwrap().transform.clone();
        assert!((child_local.position[0] - 2.0).abs() < 1e-4);
        assert!((child_local.position[1] - 1.0).abs() < 1e-4);
        assert!((child_local.scale[0] - 2.0).abs() < 1e-4);

        host.ui.push_undo();
        host.ui.explorer_state.multi_selected_ids.insert(child_id);
        host.ui.collapsed_nodes.insert(parent_id);
        host.ui.active_script_tab = super::ScriptTab::Node(s1);
        host.snapshot_playtest_editor_state();
        host.ui.undo_stack.clear();
        host.ui.explorer_state.multi_selected_ids.clear();
        host.ui.collapsed_nodes.clear();
        host.ui.active_script_tab = super::ScriptTab::Main;
        host.restore_playtest_editor_state();
        assert!(host.ui.undo_stack.can_undo());
        assert!(host.ui.explorer_state.multi_selected_ids.contains(&child_id));
        assert!(host.ui.collapsed_nodes.contains(&parent_id));
        assert_eq!(host.ui.active_script_tab, super::ScriptTab::Node(s1));

        host.ui.selected_node_id = Some(child_id);
        host.ui.scene.selected_id = Some(child_id);
        host.ui
            .pending_file_actions
            .push(super::FileBrowserAction::AssignMeshToSelected("models/locked.glb".to_string()));
        host.process_file_browser_actions();
        assert!(host.ui.scene.node_by_id(child_id).unwrap().mesh.mesh_path.is_none());

        host.ui.scene.nodes.retain(|n| n.kind != NodeKind::SunLight);
        let dl_id = host.ui.scene.add_node(NodeKind::DirectionalLight, None);
        if let Some(dl) = host.ui.scene.node_by_id_mut(dl_id) {
            dl.transform.rotation_deg = [35.0, 45.0, 0.0];
            dl.light.cast_shadows = true;
        }
        host.ui.settings.shadow_enabled = false;
        host.ui.project_settings.shadows_enabled = true;
        host.sync_playtest_live_edits(&mut scene);
        assert!(!scene.params.cast_shadows);
        host.ui.settings.shadow_enabled = true;
        host.sync_playtest_live_edits(&mut scene);
        assert!(scene.params.cast_shadows);
    }

    #[test]
    fn wave2_pinch_zoom_out_and_action_cancel_cleanup() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        scene.params.camera_dist = 8.0;
        scene.params.camera_yaw = 0.75;
        scene.params.camera_pitch = 0.35;
        scene.params.camera_far = 5000.0;

        let initial_yaw = scene.params.camera_yaw;
        let initial_pitch = scene.params.camera_pitch;
        let mut prev_dist = scene.params.camera_dist;
        for _ in 0..16 {
            StudioHost::apply_pinch_to_scene(
                &mut scene,
                0.5,
                0.0,
                0.0,
                1.0,
                [0.2, -0.15],
                1.0,
                1.0,
            );
            assert!(scene.params.camera_dist.is_finite());
            assert!(scene.params.camera_dist >= prev_dist);
            assert!(scene.params.camera_dist <= 2500.0);
            assert!(scene.params.camera_yaw.is_finite());
            assert!(scene.params.camera_pitch.is_finite());
            assert!((scene.params.camera_yaw - initial_yaw).abs() < 1e-6);
            assert!((scene.params.camera_pitch - initial_pitch).abs() < 1e-6);
            assert!(scene.params.camera_target.iter().all(|v| v.is_finite()));
            assert!(scene.params.camera_far >= 5000.0);
            prev_dist = scene.params.camera_dist;
        }
        assert!((scene.params.camera_dist - 2500.0).abs() < 1e-4);
        assert!(scene.params.camera_far >= 5000.0);

        scene.params.focus_yaw_goal = Some(1.25);
        scene.params.focus_pitch_goal = Some(0.45);
        StudioHost::apply_pinch_to_scene(
            &mut scene,
            1.0,
            12.0,
            -8.0,
            1.0,
            [0.0, 0.0],
            1.0,
            1.0,
        );
        assert!(scene.params.focus_yaw_goal.is_none());
        assert!(scene.params.focus_pitch_goal.is_none());
        assert!((scene.params.camera_yaw - initial_yaw).abs() < 1e-6);
        assert!((scene.params.camera_pitch - initial_pitch).abs() < 1e-6);
        assert!(scene.params.camera_target.iter().all(|v| v.is_finite()));

        host.ui.settings.far_clip = 5000.0;
        host.ui.is_ortho = true;
        host.ui.sync_to_live_params(&mut scene.params);
        assert!(scene.params.is_ortho);
        assert!(scene.params.camera_far >= 5000.0);
        host.ui.is_ortho = false;
        host.ui.sync_to_live_params(&mut scene.params);
        assert!(!scene.params.is_ortho);
        assert!(scene.params.camera_far >= 5000.0);
        host.update_cached_render_params_fast(&scene.params, None);
        assert!(host.cached_render_params.camera_far >= 5000.0);

        host.ui.surface_drag_active = true;
        host.surface_drag_node_id = Some(42);
        let mut fp = bbe_renderer::LiveSceneParams::default();
        fp.camera_target = [3.0, 1.0, -2.0];
        fp.camera_dist = 9.0;
        fp.camera_yaw = 0.5;
        fp.camera_pitch = 0.3;
        let eye_before = fp.camera_position();
        StudioHost::rotate_editor_camera(&mut fp, 0.45, -0.2, false);
        let eye_after = fp.camera_position();
        assert!(
            (eye_after - eye_before).length() < 1e-3,
            "floating editor camera must rotate in place without shifting eye position"
        );
        let target_before_locked = fp.camera_target;
        StudioHost::rotate_editor_camera(&mut fp, 0.45, 0.15, true);
        assert_eq!(fp.camera_target, target_before_locked);
        assert!(
            (fp.camera_position() - eye_after).length() > 0.5,
            "locked focus camera should orbit around selected target"
        );
        host.surface_drag_half_extents = super::Vec3::new(1.0, 2.0, 3.0);
        host.surface_drag_center_offset = super::Vec3::new(0.25, 0.5, 0.75);
        host.push_pointer_event(3, 300.0, 200.0);
        assert!(!host.ui.surface_drag_active);
        assert!(host.surface_drag_node_id.is_none());
        assert_eq!(host.surface_drag_half_extents, super::Vec3::ZERO);
        assert_eq!(host.surface_drag_center_offset, super::Vec3::ZERO);
    }

    #[test]
    fn joystick_reanchor_prevents_post_zoom_orbit_swing_and_preserves_fps_look() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        scene.params.camera_dist = 150.0;
        let eye_before = scene.params.camera_position();
        let fwd_before = (scene.params.camera_target() - eye_before).normalize_or_zero();

        StudioHost::reanchor_camera_for_joystick(&mut scene.params);
        let eye_after = scene.params.camera_position();
        let fwd_after = (scene.params.camera_target() - eye_after).normalize_or_zero();
        assert!((scene.params.camera_dist - 8.0).abs() < 1e-5);
        assert!((eye_after - eye_before).length() < 1e-3);
        assert!((fwd_after - fwd_before).length() < 1e-4);

        host.ui.editor_joystick_active = true;
        host.apply_studio_actions(&mut scene, vec![StudioAction::OrbitCamera(10.0, -5.0)]);
        assert!(host.fps_look_drag_active);
        let eye_fps = scene.params.camera_position();
        assert!((eye_fps - eye_after).length() < 1e-3);

        host.ui.editor_joystick_active = false;
        host.apply_studio_actions(&mut scene, vec![StudioAction::OrbitCamera(10.0, 5.0)]);
        assert!(host.fps_look_drag_active);
        let eye_still_fps = scene.params.camera_position();
        assert!((eye_still_fps - eye_fps).length() < 1e-3);

        host.push_pointer_event(1, 300.0, 200.0);
        assert!(!host.fps_look_drag_active);
        let eye_before_orbit = scene.params.camera_position();
        host.apply_studio_actions(&mut scene, vec![StudioAction::OrbitCamera(20.0, 0.0)]);
        let eye_after_orbit = scene.params.camera_position();
        assert!((eye_after_orbit - eye_before_orbit).length() < 4.0);
    }

    #[test]
    fn animated_gltf_import_extracts_real_keyframes_and_drives_animator_pose() {
        let mut host = StudioHost::new();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_anim_import_e2e_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();


        let mut bin: Vec<u8> = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let times_off = bin.len();
        for f in [0.0f32, 1.0f32] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let trans_off = bin.len();
        for f in [0.0f32, 0.0, 0.0, 0.0, 4.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let gltf_path = tmp.join("bouncing.gltf");
        let bin_path = tmp.join("bouncing.bin");
        std::fs::write(&bin_path, &bin).unwrap();
        let gltf_json = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "scene": 0,
                "scenes": [{{"nodes": [0]}}],
                "nodes": [{{"name": "Bouncer", "mesh": 0}}],
                "meshes": [{{"name": "Tri", "primitives": [{{"attributes": {{"POSITION": 0}}}}]}}],
                "animations": [{{
                    "name": "Bounce",
                    "samplers": [{{"input": 1, "output": 2, "interpolation": "LINEAR"}}],
                    "channels": [{{"sampler": 0, "target": {{"node": 0, "path": "translation"}}}}]
                }}],
                "buffers": [{{"uri": "bouncing.bin", "byteLength": {}}}],
                "bufferViews": [
                    {{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
                    {{"buffer": 0, "byteOffset": {}, "byteLength": 8}},
                    {{"buffer": 0, "byteOffset": {}, "byteLength": 24}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0]}},
                    {{"bufferView": 1, "componentType": 5126, "count": 2, "type": "SCALAR", "min": [0], "max": [1]}},
                    {{"bufferView": 2, "componentType": 5126, "count": 2, "type": "VEC3"}}
                ]
            }}"#,
            bin.len(),
            times_off,
            trans_off
        );
        std::fs::write(&gltf_path, gltf_json).unwrap();

        let imported = super::load_model_scene(&gltf_path).unwrap();
        assert_eq!(imported.animations.len(), 1);
        assert_eq!(imported.animations[0].channels[0].times, vec![0.0, 1.0]);
        assert_eq!(imported.animations[0].channels[0].values.len(), 2);

        let result = super::PendingModelImport {
            rel_path: "bouncing.gltf".to_string(),
            display_name: "bouncing.gltf".to_string(),
            scene: imported,
            extracted_tex_rels: Vec::new(),
            newly_written_tex_abs: Vec::new(),
            submesh_meshes: Vec::new(),
            submesh_colliders: Vec::new(),
            textures_extracted_count: 0,
        };
        host.finalize_model_import(result);

        let player_id = host
            .ui
            .scene
            .resolve_animation_player_node(host.ui.selected_node_id)
            .expect("imported animated model must have AnimationPlayer");
        let player = host.ui.scene.node_by_id(player_id).unwrap();
        assert!(player.has_animation_player);
        assert_eq!(player.animation_player.clips.len(), 1);
        let clip = &player.animation_player.clips[0];
        assert!(clip.id.starts_with("anm_"));
        assert_eq!(clip.name, "Bounce");
        assert!(!clip.tracks.is_empty());
        assert_eq!(clip.tracks[0].keyframes.len(), 2);
        let target_id = clip.tracks[0].target_node_id.unwrap();

        host.ui.animator.current_frame = 15.0;
        assert!(bbe_editor_ui::apply_animator_pose_to_scene(&mut host.ui));
        let mid_y = host.ui.scene.node_by_id(target_id).unwrap().transform.position[1];
        assert!((mid_y - 2.0).abs() < 0.05, "expected mid_y ~2.0, got {mid_y}");

        host.ui.animator.current_frame = 30.0;
        assert!(bbe_editor_ui::apply_animator_pose_to_scene(&mut host.ui));
        let end_y = host.ui.scene.node_by_id(target_id).unwrap().transform.position[1];
        assert!((end_y - 4.0).abs() < 0.05, "expected end_y ~4.0, got {end_y}");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn emissive_strength_below_one_is_preserved_without_clamping() {
        let mut host = StudioHost::new();
        let node_id = host.ui.scene.add_node(NodeKind::Mesh3D, None);

        use bbe_assets::mesh_import::ImportedMaterial;
        let mat_quarter = ImportedMaterial {
            name: "SoftGlow".to_string(),
            emissive: [1.0, 0.5, 0.25],
            emissive_strength: 0.25,
            ..ImportedMaterial::default()
        };
        let mut mats = 0usize;
        let mut tex = 0usize;
        let mut props = 0usize;
        host.apply_imported_material_to_node(
            node_id,
            &mat_quarter,
            "models/glow.glb",
            &[],
            &mut mats,
            &mut tex,
            &mut props,
        );
        let s1 = host.ui.scene.node_by_id(node_id).unwrap().material.emission_strength;
        assert!((s1 - 0.25).abs() < 1e-6, "expected 0.25, got {s1}");

        let mat_zero = ImportedMaterial {
            name: "ZeroGlow".to_string(),
            emissive: [0.8, 0.8, 0.8],
            emissive_strength: 0.0,
            ..ImportedMaterial::default()
        };
        host.apply_imported_material_to_node(
            node_id,
            &mat_zero,
            "models/glow.glb",
            &[],
            &mut mats,
            &mut tex,
            &mut props,
        );
        let s2 = host.ui.scene.node_by_id(node_id).unwrap().material.emission_strength;
        assert!((s2 - 0.0).abs() < 1e-6, "expected 0.0, got {s2}");

        let mat_neg = ImportedMaterial {
            name: "NegGlow".to_string(),
            emissive: [0.8, 0.8, 0.8],
            emissive_strength: -1.5,
            ..ImportedMaterial::default()
        };
        host.apply_imported_material_to_node(
            node_id,
            &mat_neg,
            "models/glow.glb",
            &[],
            &mut mats,
            &mut tex,
            &mut props,
        );
        let s3 = host.ui.scene.node_by_id(node_id).unwrap().material.emission_strength;
        assert!((s3 - 0.0).abs() < 1e-6, "expected clamped 0.0, got {s3}");
    }

    #[test]
    fn gltf_rig_import_populates_inverse_bind_matrix_and_syncs_skin_palettes() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let tmp = std::env::temp_dir().join(format!(
            "bbe_rig_ibm_sync_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let mut bin: Vec<u8> = Vec::new();
        for f in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0] {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let ibm_off = bin.len();
        let ibm0: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, -1.0, 0.0, 1.0,
        ];
        let ibm1: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, -2.5, 0.0, 1.0,
        ];
        for f in ibm0.iter().chain(ibm1.iter()) {
            bin.extend_from_slice(&f.to_le_bytes());
        }
        let gltf_path = tmp.join("rigged.gltf");
        let bin_path = tmp.join("rigged.bin");
        std::fs::write(&bin_path, &bin).unwrap();
        let gltf_json = format!(
            r#"{{
                "asset": {{"version": "2.0"}},
                "scene": 0,
                "scenes": [{{"nodes": [0, 1]}}],
                "nodes": [
                    {{"name": "SkinnedMesh", "mesh": 0, "skin": 0}},
                    {{"name": "RootBone", "translation": [0.0, 1.0, 0.0], "children": [2]}},
                    {{"name": "ChildBone", "translation": [0.0, 1.5, 0.0]}}
                ],
                "skins": [{{
                    "name": "Armature",
                    "inverseBindMatrices": 1,
                    "joints": [1, 2]
                }}],
                "meshes": [{{"name": "Tri", "primitives": [{{"attributes": {{"POSITION": 0}}}}]}}],
                "buffers": [{{"uri": "rigged.bin", "byteLength": {}}}],
                "bufferViews": [
                    {{"buffer": 0, "byteOffset": 0, "byteLength": 36}},
                    {{"buffer": 0, "byteOffset": {}, "byteLength": 128}}
                ],
                "accessors": [
                    {{"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0,0,0], "max": [1,1,0]}},
                    {{"bufferView": 1, "componentType": 5126, "count": 2, "type": "MAT4"}}
                ]
            }}"#,
            bin.len(),
            ibm_off
        );
        std::fs::write(&gltf_path, gltf_json).unwrap();

        let imported = super::load_model_scene(&gltf_path).unwrap();
        assert_eq!(imported.skeletons.len(), 1);
        assert_eq!(imported.skeletons[0].bones.len(), 2);

        let result = super::PendingModelImport {
            rel_path: "rigged.gltf".to_string(),
            display_name: "rigged.gltf".to_string(),
            scene: imported,
            extracted_tex_rels: Vec::new(),
            newly_written_tex_abs: Vec::new(),
            submesh_meshes: Vec::new(),
            submesh_colliders: Vec::new(),
            textures_extracted_count: 0,
        };
        host.finalize_model_import(result);

        let skel_id = host
            .ui
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Skeleton3D)
            .map(|n| n.id)
            .expect("Skeleton3D must be spawned");
        let root_bone = host
            .ui
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Bone3D && n.bone.bone_index == 0)
            .expect("RootBone must be spawned");
        let child_bone_id = host
            .ui
            .scene
            .nodes
            .iter()
            .find(|n| n.kind == NodeKind::Bone3D && n.bone.bone_index == 1)
            .map(|n| n.id)
            .expect("ChildBone must be spawned");

        assert_eq!(root_bone.bone.inverse_bind_matrix, ibm0);
        let child_ibm = host
            .ui
            .scene
            .node_by_id(child_bone_id)
            .unwrap()
            .bone
            .inverse_bind_matrix;
        assert_eq!(child_ibm, ibm1);

        assert_eq!(scene.params.skin_palettes_version, 0);
        host.sync_skin_palettes(&mut scene.params);
        let v1 = scene.params.skin_palettes_version;
        assert!(v1 > 0, "skin_palettes_version must increment after first sync");
        let pal = scene
            .params
            .skin_palettes
            .get(&skel_id)
            .expect("palette for skeleton must exist");
        assert!(!pal.is_empty());

        host.update_cached_render_params_fast(&scene.params, None);
        assert_eq!(host.cached_render_params.skin_palettes_version, v1);
        assert!(host.cached_render_params.skin_palettes.contains_key(&skel_id));

        host.ui
            .scene
            .node_by_id_mut(child_bone_id)
            .unwrap()
            .transform
            .position[0] += 1.25;
        host.sync_skin_palettes(&mut scene.params);
        let v2 = scene.params.skin_palettes_version;
        assert!(v2 > v1, "moving a bone must increment skin_palettes_version");

        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn animator_mode_suppresses_selection_highlight_and_restores_on_close() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let mesh_id = host.ui.scene.add_node(NodeKind::Mesh3D, None);
        host.ui.selected_node_id = Some(mesh_id);
        host.ui.scene.select_node(Some(mesh_id));
        host.ui.settings.highlight_selected_outline = true;
        host.ui.playtest_running = false;
        host.ui.animator_split_mode = false;
        host.ui.animator_fullscreen = false;
        host.ui.bottom_expanded = false;

        assert!(!host.ui.is_animator_active());
        host.sync_selection_highlight(&mut scene.params);
        assert!(scene.params.highlight_selected);

        host.ui.animator_split_mode = true;
        assert!(host.ui.is_animator_active());
        assert_ne!(host.selection_fingerprint(), host.last_selection_fingerprint);
        host.sync_selection_highlight(&mut scene.params);
        assert!(!scene.params.highlight_selected);

        host.ui.animator_split_mode = false;
        assert!(!host.ui.is_animator_active());
        assert_ne!(host.selection_fingerprint(), host.last_selection_fingerprint);
        host.sync_selection_highlight(&mut scene.params);
        assert!(scene.params.highlight_selected);
    }

    #[test]
    fn autosave_settings_if_dirty_writes_on_hub_screen_without_active_project() {
        let dir = std::env::temp_dir().join(format!(
            "bbe_studio_host_hub_autosave_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mut host = StudioHost::new();
        host.set_config_dir(dir.clone());
        assert!(host.ui.active_project.is_none());
        assert!(!host.ui.dirty);

        host.ui.settings.autosave_enabled = false;
        host.ui.settings.show_grid = false;
        host.ui.settings.orbit_sensitivity = 1.75;
        host.ui.settings_dirty = true;

        host.autosave_settings_if_dirty();
        assert!(!host.ui.settings_dirty);
        let settings_path = dir.join("studio_settings.json");
        assert!(settings_path.exists());

        let mut reloaded = StudioHost::new();
        reloaded.set_config_dir(dir.clone());
        assert!(!reloaded.ui.settings.autosave_enabled);
        assert!(!reloaded.ui.settings.show_grid);
        assert!((reloaded.ui.settings.orbit_sensitivity - 1.75).abs() < 1e-5);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn focus_node_frames_skeleton_bones_and_multi_selected_nodes() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();

        let skel_id = host.ui.scene.add_node(NodeKind::Skeleton3D, None);
        let bone_a = host.ui.scene.add_node(NodeKind::Bone3D, Some(skel_id));
        if let Some(b) = host.ui.scene.node_by_id_mut(bone_a) {
            b.transform.position = [0.0, 0.0, 0.0];
        }
        let bone_b = host.ui.scene.add_node(NodeKind::Bone3D, Some(skel_id));
        if let Some(b) = host.ui.scene.node_by_id_mut(bone_b) {
            b.transform.position = [0.0, 4.0, 0.0];
        }
        host.ui.selected_node_id = Some(skel_id);
        host.ui.scene.select_node(Some(skel_id));
        host.ui.settings.smooth_camera_focus = true;

        host.apply_studio_actions(&mut scene, vec![StudioAction::FocusNode(skel_id)]);
        let skel_target = scene
            .params
            .focus_target_goal
            .expect("FocusNode on Skeleton3D must set focus_target_goal");
        let skel_dist = scene
            .params
            .focus_distance_goal
            .expect("FocusNode on Skeleton3D must set focus_distance_goal");
        assert!(skel_target[0].abs() < 1e-3);
        assert!((skel_target[1] - 2.125).abs() < 1e-3);
        assert!(skel_target[2].abs() < 1e-3);
        assert!(skel_dist >= 2.0 && skel_dist <= 2500.0);

        let cube_a = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(cube_a) {
            n.transform.position = [-4.0, 1.0, 0.0];
            n.transform.scale = [1.0, 1.0, 1.0];
        }
        let cube_b = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(cube_b) {
            n.transform.position = [6.0, 1.0, 0.0];
            n.transform.scale = [1.0, 1.0, 1.0];
        }
        host.ui.scene.select_node(Some(cube_a));
        host.ui.scene.toggle_multi_select(cube_b);
        host.ui.selected_node_id = Some(cube_a);
        host.ui.explorer_state.multi_select_mode = true;
        host.ui.explorer_state.multi_selected_ids.insert(cube_a);
        host.ui.explorer_state.multi_selected_ids.insert(cube_b);
        host.ui.settings.smooth_camera_focus = false;

        host.apply_studio_actions(&mut scene, vec![StudioAction::FocusNode(cube_a)]);
        assert!((scene.params.camera_target[0] - 1.0).abs() < 1e-3);
        assert!((scene.params.camera_target[1] - 1.0).abs() < 1e-3);
        assert!(scene.params.camera_target[2].abs() < 1e-3);
        assert!(scene.params.camera_dist > 10.0 && scene.params.camera_dist <= 2500.0);
        assert!(scene.params.focus_target_goal.is_none());
    }

    #[test]
    fn surface_drag_defers_push_undo_until_first_actual_mutation() {
        let mut host = StudioHost::new();
        let mut scene = SharedEditorScene::default();
        scene.params.camera_target = [0.0, 0.5, 0.0];
        scene.params.camera_dist = 8.0;
        scene.params.camera_yaw = 0.0;
        scene.params.camera_pitch = 0.45;
        scene.params.viewport_rect_px = Some([0.0, 0.0, 1280.0, 720.0]);

        let mover_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(n) = host.ui.scene.node_by_id_mut(mover_id) {
            n.transform.position = [-2.0, 0.5, 0.0];
            n.transform.scale = [1.0, 1.0, 1.0];
        }
        host.ui.sync_to_live_params(&mut scene.params);
        let mut pick_uv = None;
        for ix in 0..=40 {
            for iy in 0..=40 {
                let nx = ix as f32 / 40.0;
                let ny = iy as f32 / 40.0;
                if scene.pick_node(nx, ny) == Some(u64::from(mover_id)) {
                    pick_uv = Some((nx, ny));
                    break;
                }
            }
            if pick_uv.is_some() {
                break;
            }
        }
        let (start_nx, start_ny) = pick_uv.expect("mover cube should be pickable");
        host.ui.undo_stack.clear();

        host.handle_surface_drag(&mut scene, start_nx, start_ny, 0.0, 0.0, 0);
        assert_eq!(host.surface_drag_node_id, Some(mover_id));
        assert!(!host.ui.undo_stack.can_undo());
        host.handle_surface_drag(&mut scene, start_nx, start_ny, 0.0, 0.0, 2);
        assert!(!host.ui.undo_stack.can_undo());

        host.handle_surface_drag(&mut scene, start_nx, start_ny, 0.0, 0.0, 0);
        host.handle_surface_drag(&mut scene, 0.65, 0.55, 0.0, 0.0, 1);
        assert!(host.ui.undo_stack.can_undo());
        assert!(host.surface_drag_undo_pushed);
        host.handle_surface_drag(&mut scene, 0.72, 0.55, 0.0, 0.0, 1);
        host.handle_surface_drag(&mut scene, 0.0, 0.0, 0.0, 0.0, 2);
        assert!(!host.surface_drag_undo_pushed);
    }

    #[test]
    fn render_frame_packed_sets_expected_status_bits() {
        let mut host = StudioHost::new();
        host.stop_audio_requested = true;
        host.ui.pending_storage_access_request = true;
        host.ui.active_project = Some("PackedTestProj".to_string());
        host.pointer_captured = true;

        let bits_first = host.render_frame_packed(1_000_000_000);
        let flags_first = crate::frame_status::FrameStatusFlags::from_bits(bits_first);
        assert!(flags_first.frame_rendered());
        assert!(flags_first.should_stop_audio());
        assert!(flags_first.storage_access_requested());
        assert!(flags_first.active_project_changed());
        assert!(flags_first.wants_pointer_capture());
        assert!(!flags_first.playtest_running());

        assert!(host.consume_stop_audio_requested());
        assert!(host.ui.take_storage_access_request());
        host.pointer_captured = false;
        if let Ok(mut scene) = crate::scene_state().lock() {
            let _ = scene.set_playtest_mode(true, "");
        }
        host.ui.playtest_running = true;

        let bits_second = host.render_frame_packed(1_016_666_667);
        if let Ok(mut scene) = crate::scene_state().lock() {
            let _ = scene.set_playtest_mode(false, "");
        }
        let flags_second = crate::frame_status::FrameStatusFlags::from_bits(bits_second);
        assert!(flags_second.frame_rendered());
        assert!(!flags_second.should_stop_audio());
        assert!(!flags_second.storage_access_requested());
        assert!(!flags_second.active_project_changed());
        assert!(flags_second.playtest_running());
        assert!(flags_second.wants_pointer_capture());
    }

    #[test]
    fn mouse_and_stylus_events_dispatch_cleanly() {
        let mut host = StudioHost::new();
        host.screen_px = [1280, 720];

        host.handle_mouse_hover(640.0, 360.0, 0);
        assert_eq!(host.mouse_cursor_px, Some([640.0, 360.0]));
        assert!(host
            .pending_events
            .iter()
            .any(|ev| matches!(ev, egui::Event::PointerMoved(_))));

        host.pending_events.clear();
        host.handle_mouse_relative(25.0, -15.0, 0);
        assert_eq!(host.mouse_cursor_px, Some([665.0, 345.0]));
        assert!(host
            .pending_events
            .iter()
            .any(|ev| matches!(ev, egui::Event::PointerMoved(_))));

        host.pending_events.clear();
        host.handle_mouse_scroll(1.5, -2.0, 100.0, 100.0);
        assert!(host.pending_events.iter().any(|ev| matches!(
            ev,
            egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Line,
                delta,
                ..
            } if (delta.x - 1.5).abs() < 1e-4 && (delta.y + 2.0).abs() < 1e-4
        )));

        host.pending_events.clear();
        for (android_btn, expected_btn) in [
            (1, egui::PointerButton::Primary),
            (2, egui::PointerButton::Secondary),
            (4, egui::PointerButton::Middle),
        ] {
            host.handle_mouse_button(300.0, 200.0, android_btn, true, android_btn);
            assert!(host.pending_events.iter().any(|ev| matches!(
                ev,
                egui::Event::PointerButton {
                    button,
                    pressed: true,
                    ..
                } if *button == expected_btn
            )));
        }

        host.pending_events.clear();
        host.handle_stylus_event(0, 400.0, 300.0, 0.75, 0.2, 5);
        host.handle_stylus_event(2, 420.0, 310.0, 0.85, 0.25, 5);
        host.handle_stylus_event(1, 420.0, 310.0, 0.0, 0.0, 5);
        assert!(host
            .pending_events
            .iter()
            .any(|ev| matches!(ev, egui::Event::PointerButton { pressed: true, .. })));
        assert!(host
            .pending_events
            .iter()
            .any(|ev| matches!(ev, egui::Event::PointerButton { pressed: false, .. })));

        host.pending_events.clear();
        host.handle_stylus_event(0, f32::NAN, 100.0, f32::INFINITY, f32::NAN, 6);
        assert!(host.pending_events.is_empty());
    }

    #[test]
    fn render_frame_packed_drains_global_input_queue() {
        let mut host = StudioHost::new();
        host.screen_px = [1280, 720];

        let q = crate::input_queue::global_input_queue();
        q.clear();
        q.push(crate::input_queue::QueuedInputEvent::Pointer {
            action: 0,
            x_px: 200.0,
            y_px: 150.0,
            pointer_id: 0,
        });
        q.push(crate::input_queue::QueuedInputEvent::KeyEvent {
            key_code: 51,
            pressed: true,
        });
        q.push(crate::input_queue::QueuedInputEvent::MouseHover {
            x_px: 500.0,
            y_px: 250.0,
            button_state: 0,
        });
        q.push(crate::input_queue::QueuedInputEvent::MouseRelative {
            dx: 10.0,
            dy: 20.0,
            button_state: 0,
        });
        q.push(crate::input_queue::QueuedInputEvent::MouseScroll {
            hscroll: 0.0,
            vscroll: 1.0,
            x_px: 510.0,
            y_px: 270.0,
        });
        q.push(crate::input_queue::QueuedInputEvent::MouseButton {
            x_px: 510.0,
            y_px: 270.0,
            button: 1,
            pressed: true,
            button_state: 1,
        });
        assert!(!q.is_empty());

        let bits = host.render_frame_packed(2_000_000_000);
        assert!(crate::frame_status::FrameStatusFlags::from_bits(bits).frame_rendered());
        assert!(q.is_empty());
        assert_eq!(host.mouse_cursor_px, Some([510.0, 270.0]));
    }

    #[test]
    fn fpp_character_child_mesh_follows_zero_roll_camera_and_shared_vars_work() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        host.ui.scene = bbe_editor_ui::SceneDocument::default_3d();
        let env_id = host.ui.scene.nodes.iter().find(|n| n.kind == NodeKind::Environment).unwrap().id;
        let floor_id = host.ui.scene.add_node(NodeKind::Plane, Some(env_id));
        if let Some(f) = host.ui.scene.node_by_id_mut(floor_id) {
            f.transform.position = [0.0, 0.0, 0.0];
            f.transform.scale = [40.0, 1.0, 40.0];
            f.physics.enabled = true;
            f.physics.is_static = true;
            f.physics.body_type = bbe_editor_ui::BodyType3D::Static;
            f.collider.enabled = true;
            f.collider.shape = bbe_editor_ui::ColliderShapeKind::Plane;
        }
        let player_id = host.ui.scene.add_node(NodeKind::CharacterBody3D, Some(env_id));
        if let Some(p) = host.ui.scene.node_by_id_mut(player_id) {
            p.transform.position = [0.0, 1.2, 2.0];
        }
        let body_id = host.ui.scene.add_node(NodeKind::Capsule, Some(player_id));
        if let Some(b) = host.ui.scene.node_by_id_mut(body_id) {
            b.parent_id = Some(player_id);
            b.transform.position = [0.0, 0.0, 0.0];
            b.collider.enabled = true;
        }
        let cam_id = host.ui.scene.add_node(NodeKind::Camera, Some(player_id));
        if let Some(c) = host.ui.scene.node_by_id_mut(cam_id) {
            c.parent_id = Some(player_id);
            c.transform.position = [0.0, 0.65, 0.0];
            c.camera.is_active = true;
            c.camera.fov_deg = 70.0;
        }
        let gui_id = host.ui.scene.add_node(NodeKind::Gui, None);
        let look_id = host.ui.scene.add_node(NodeKind::UiFrame, Some(gui_id));
        let joy_id = host.ui.scene.add_node(NodeKind::UiJoyStick, Some(gui_id));

        if let Some(l) = host.ui.scene.node_by_id_mut(look_id) {
            l.script_source = format!(
                "on touch_drag(dx: num, dy: num) {{\n                    let yaw = get_var(\"yaw\") - dx * 0.35;\n                    let pitch = clamp(get_var(\"pitch\") - dy * 0.25, -80.0, 80.0);\n                    set_var(\"yaw\", yaw);\n                    set_var(\"pitch\", pitch);\n                    set_rot({player_id}, 0.0, yaw, 0.0);\n                    set_rot({cam_id}, pitch, 0.0, 0.0);\n                    set_fov({cam_id}, 82.0);\n                }}"
            );
        }
        if let Some(p) = host.ui.scene.node_by_id_mut(player_id) {
            p.script_source = format!(
                "on repeat(dt: num) {{\n                    let jx = get_joystick_x({joy_id});\n                    let jy = get_joystick_y({joy_id});\n                    let fx = get_forward_x({player_id});\n                    let fz = get_forward_z({player_id});\n                    let rx = get_right_x({player_id});\n                    let rz = get_right_z({player_id});\n                    let vx = (rx * jx + fx * jy) * 6.0;\n                    let vz = (rz * jx + fz * jy) * 6.0;\n                    let d = dist_3d(0.0, 0.0, 0.0, 3.0, 4.0, 0.0);\n                    set_var(\"dist_check\", d + get_up_y({player_id}));\n                    move_and_slide({player_id}, vx * dt, -9.8 * dt, vz * dt);\n                }}"
            );
        }

        host.ui.sync_to_live_params(&mut scene.params);
        host.apply_studio_actions(&mut scene, vec![StudioAction::StartPlaytest]);
        host.apply_studio_actions(
            &mut scene,
            vec![
                StudioAction::UiTouch {
                    node_id: look_id,
                    phase: 1,
                    x: 200.0,
                    y: 150.0,
                    dx: 120.0,
                    dy: 80.0,
                },
                StudioAction::UiJoystick {
                    node_id: joy_id,
                    x: 0.0,
                    y: 1.0,
                },
            ],
        );
        for _ in 0..20 {
            host.step_playtest_with_anim(&mut scene, 1.0 / 60.0, false);
            host.apply_playtest_outputs(&mut scene);
        }

        let player_pos = host.ui.scene.world_transform(player_id).position;
        let body_obj = scene.params.objects.iter().find(|o| o.id == u64::from(body_id)).unwrap();
        let dx = (body_obj.position[0] - player_pos[0]).abs();
        let dy = (body_obj.position[1] - player_pos[1]).abs();
        let dz = (body_obj.position[2] - player_pos[2]).abs();
        assert!(dx < 0.05 && dy < 0.05 && dz < 0.05, "Child visual mesh must follow CharacterBody3D: player={:?}, body={:?}", player_pos, body_obj.position);
        assert!((player_pos[0].powi(2) + (player_pos[2] - 2.0).powi(2)).sqrt() > 1.2, "Player must move freely without colliding with child mesh: {:?}", player_pos);

        let cam_ov = scene.render_params().active_camera_override.expect("active camera override");
        assert!(cam_ov.rotation_deg[0].abs() > 5.0, "Pitch must be applied: {:?}", cam_ov.rotation_deg);
        assert!(cam_ov.rotation_deg[1].abs() > 10.0, "Yaw must be applied: {:?}", cam_ov.rotation_deg);
        assert!(cam_ov.rotation_deg[2].abs() < 1e-3, "FPP camera must have strict zero roll: {:?}", cam_ov.rotation_deg);
        assert!((cam_ov.fov_deg - 82.0).abs() < 0.1, "set_fov must update camera FOV: {}", cam_ov.fov_deg);
    }

    #[test]
    fn end_to_end_zero_magic_character_controller_joystick_look_frame_jump_and_hud() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();

        let floor_id = host.ui.scene.add_node(NodeKind::Plane, None);
        if let Some(f) = host.ui.scene.node_by_id_mut(floor_id) {
            f.name = "Floor".to_string();
            f.transform.position = [0.0, 0.0, 0.0];
            f.transform.scale = [20.0, 1.0, 20.0];
            f.physics.enabled = true;
            f.physics.is_static = true;
            f.physics.body_type = bbe_editor_ui::BodyType3D::Static;
            f.collider.enabled = true;
            f.collider.shape = bbe_editor_ui::ColliderShapeKind::Plane;
        }

        let player_id = host.ui.scene.add_node(NodeKind::CharacterBody3D, None);
        if let Some(p) = host.ui.scene.node_by_id_mut(player_id) {
            p.name = "Player".to_string();
            p.transform.position = [0.0, 1.5, 0.0];
            p.set_character_body_enabled(true);
            p.character_body.capsule_radius = 0.4;
            p.character_body.capsule_height = 1.6;
        }

        let cam_id = host.ui.scene.add_node(NodeKind::Camera, Some(player_id));
        if let Some(c) = host.ui.scene.node_by_id_mut(cam_id) {
            c.name = "PlayerCam".to_string();
            c.transform.position = [0.0, 1.6, 4.0];
            c.camera.is_active = true;
        }

        let gui_id = host.ui.scene.add_node(NodeKind::Gui, None);
        let joy_id = host.ui.scene.add_node(NodeKind::UiJoyStick, Some(gui_id));
        if let Some(j) = host.ui.scene.node_by_id_mut(joy_id) {
            j.name = "MoveStick".to_string();
        }
        let look_id = host.ui.scene.add_node(NodeKind::UiFrame, Some(gui_id));
        if let Some(l) = host.ui.scene.node_by_id_mut(look_id) {
            l.name = "LookPad".to_string();
        }
        let jump_id = host.ui.scene.add_node(NodeKind::UiTextButton, Some(gui_id));
        if let Some(b) = host.ui.scene.node_by_id_mut(jump_id) {
            b.name = "JumpBtn".to_string();
            b.ui.text = "JUMP".to_string();
        }
        let hud_id = host.ui.scene.add_node(NodeKind::UiTextView, Some(gui_id));
        if let Some(h) = host.ui.scene.node_by_id_mut(hud_id) {
            h.name = "HudStatus".to_string();
            h.ui.text = "READY".to_string();
        }

        let player_script = format!(
            "on repeat(dt: num) {{\n    let jx = get_joystick_x({joy_id});\n    let jy = get_joystick_y({joy_id});\n    let jump = is_button_pressed({jump_id});\n    var vy = 0.0;\n    if is_on_floor({player_id}) > 0.5 {{\n        if jump > 0.5 {{\n            vy = 7.5;\n        }}\n    }} else {{\n        vy = -9.8;\n    }}\n    let vx = jx * 6.0;\n    let vz = -jy * 6.0;\n    move_and_slide({player_id}, vx * dt, vy * dt, vz * dt);\n    if jy > 0.5 {{\n        set_ui_text({hud_id}, \"MOVING\");\n    }}\n}}\n"
        );
        if let Some(p) = host.ui.scene.node_by_id_mut(player_id) {
            p.script_source = player_script;
        }

        let look_script = format!(
            "on touch_drag(dx: num, dy: num) {{\n    let yaw = get_rot_y({player_id}) - dx * 0.25;\n    set_rot({player_id}, 0.0, yaw, 0.0);\n}}\n"
        );
        if let Some(l) = host.ui.scene.node_by_id_mut(look_id) {
            l.script_source = look_script;
        }

        host.ui.playtest_running = true;
        host.apply_studio_actions(&mut scene, vec![StudioAction::StartPlaytest]);
        assert!(scene.playtest.is_some(), "Playtest must start cleanly");

        for _ in 0..10 {
            host.step_playtest_with_anim(&mut scene, 1.0 / 60.0, false);
            host.apply_playtest_outputs(&mut scene);
        }
        let pos_idle = host.ui.scene.node_by_id(player_id).unwrap().transform.position;
        assert!(
            pos_idle[2].abs() < 0.05,
            "Zero-magic: player must not move horizontally without joystick input, got {:?}",
            pos_idle
        );

        host.apply_studio_actions(
            &mut scene,
            vec![StudioAction::UiJoystick {
                node_id: joy_id,
                x: 0.0,
                y: 1.0,
            }],
        );
        for _ in 0..20 {
            host.step_playtest_with_anim(&mut scene, 1.0 / 60.0, false);
            host.apply_playtest_outputs(&mut scene);
        }
        let pos_moved = host.ui.scene.node_by_id(player_id).unwrap().transform.position;
        assert!(
            pos_moved[2] < pos_idle[2] - 1.5 && pos_moved[2] > pos_idle[2] - 2.5,
            "Joystick forward must move CharacterBody3D ~2.0m along -Z: before={:?}, after={:?}",
            pos_idle,
            pos_moved
        );
        assert!(
            pos_moved[1] > 0.1 && pos_moved[1] < 2.0,
            "CharacterBody3D must stay grounded on Floor: {:?}",
            pos_moved
        );
        host.apply_studio_actions(
            &mut scene,
            vec![StudioAction::UiButton {
                node_id: jump_id,
                pressed: true,
                clicked: true,
            }],
        );
        host.step_playtest_with_anim(&mut scene, 1.0 / 60.0, false);
        host.apply_playtest_outputs(&mut scene);
        let pos_jumped = host.ui.scene.node_by_id(player_id).unwrap().transform.position;
        assert!(
            pos_jumped[1] > pos_moved[1] + 0.05,
            "JumpBtn must lift CharacterBody3D upward: before={:?}, after={:?}",
            pos_moved,
            pos_jumped
        );
        assert_eq!(host.ui.scene.node_by_id(hud_id).unwrap().ui.text, "MOVING");

        host.apply_studio_actions(
            &mut scene,
            vec![StudioAction::UiTouch {
                node_id: look_id,
                phase: 1,
                x: 120.0,
                y: 100.0,
                dx: 40.0,
                dy: 0.0,
            }],
        );
        host.step_playtest_with_anim(&mut scene, 1.0 / 60.0, false);
        host.apply_playtest_outputs(&mut scene);
        let rot_after_look = host.ui.scene.node_by_id(player_id).unwrap().transform.rotation_deg;
        assert!(
            rot_after_look[1].abs() > 1.0,
            "LookPad on_touch_drag must rotate player yaw: {:?}",
            rot_after_look
        );
        let cam_ov = scene
            .render_params()
            .active_camera_override
            .expect("active playtest camera override");
        assert!(
            cam_ov.position[2] < 3.0,
            "Child PlayerCam world position must follow moved Player: {:?}",
            cam_ov.position
        );
        assert!(
            cam_ov.rotation_deg[1].abs() > 1.0,
            "Child PlayerCam world yaw must follow rotated Player: {:?}",
            cam_ov.rotation_deg
        );

        host.apply_studio_actions(&mut scene, vec![StudioAction::StopPlaytest]);
        assert!(scene.playtest.is_none());
        assert_eq!(host.ui.scene.node_by_id(hud_id).unwrap().ui.text, "READY");
        assert_eq!(
            host.ui.scene.node_by_id(player_id).unwrap().transform.position,
            [0.0, 1.5, 0.0]
        );
    }

    #[test]
    fn particle_sim_supports_shapes_wind_forces_and_ground_bounce() {
        let mut scene = bbe_editor_ui::model::SceneDocument::default_3d();
        let em_id = scene.add_node(NodeKind::ParticleEmitter, None);
        if let Some(em) = scene.node_by_id_mut(em_id) {
            em.transform.position = [0.0, 0.4, 0.0];
            em.particles.apply_preset(bbe_editor_ui::model::ParticlePreset::Sparks);
            em.particles.emitter_shape = 4;
            em.particles.shape_radius = 1.5;
            em.particles.speed = 0.0;
            em.particles.gravity = -12.0;
            em.particles.collision_bounce = 0.75;
            em.particles.wind_influence = 1.5;
            em.particles.playing = false;
        }
        let wz_id = scene.add_node(NodeKind::WindZone3D, None);
        if let Some(wz) = scene.node_by_id_mut(wz_id) {
            wz.wind_zone.direction = [1.0, 0.0, 0.0];
            wz.wind_zone.strength = 8.0;
            wz.wind_zone.directional = true;
        }

        let mut sim = super::EditorParticleSim::new();
        sim.burst_node(&scene, em_id, 16);
        assert_eq!(sim.particles.len(), 16);
        for pt in &sim.particles {
            let radial = (pt.pos[0] * pt.pos[0] + pt.pos[2] * pt.pos[2]).sqrt();
            assert!((radial - 1.5).abs() < 0.05);
        }

        for _ in 0..30 {
            sim.step(&scene, None, 0.0, 1.0 / 60.0);
        }
        assert!(!sim.particles.is_empty());
        let avg_vx: f32 = sim.particles.iter().map(|p| p.vel[0]).sum::<f32>() / sim.particles.len() as f32;
        assert!(avg_vx > 1.5);
        for pt in &sim.particles {
            assert!(pt.pos[1] >= 0.0);
        }
    }

    #[test]
    fn playtest_clears_stale_world_matrix_and_updates_camera_override() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let cam_id = host.ui.scene.add_node(NodeKind::Camera, None);
        if let Some(c) = host.ui.scene.node_by_id_mut(cam_id) {
            c.camera.is_active = true;
            c.transform.position = [0.0, 2.0, 6.0];
        }
        let box_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(b) = host.ui.scene.node_by_id_mut(box_id) {
            b.transform.position = [0.0, 5.0, 0.0];
            b.physics.enabled = true;
            b.physics.body_type = bbe_editor_ui::BodyType3D::Dynamic;
        }
        host.ui.scene.main_script = format!(
            "on repeat(dt) {{ set_pos({}, 3.0, 4.0, 9.0) }}",
            cam_id
        );
        host.ui.playtest_running = true;
        host.apply_studio_actions(&mut scene, vec![StudioAction::StartPlaytest]);
        assert!(host.ui.playtest_running);

        for _ in 0..10 {
            host.step_playtest_with_anim(&mut scene, 1.0 / 60.0, false);
            host.apply_playtest_outputs(&mut scene);
        }

        let moved_box = scene
            .params
            .objects
            .iter()
            .find(|o| o.id == box_id as u64)
            .expect("box object");
        assert!(moved_box.position[1] < 4.95);
        assert!(moved_box.world_matrix.is_none());

        let cam_ov = scene
            .params
            .active_camera_override
            .expect("updated camera override");
        assert!((cam_ov.position[0] - 3.0).abs() < 0.05);
        assert!((cam_ov.position[1] - 4.0).abs() < 0.05);
        assert!((cam_ov.position[2] - 9.0).abs() < 0.05);
    }

    #[test]
    fn wind_zone_rotates_with_node_respects_radius_and_stops_at_zero_strength() {
        let mut scene = bbe_editor_ui::SceneDocument::default();
        let em_id = scene.add_node(NodeKind::ParticleEmitter, None);
        if let Some(em) = scene.node_by_id_mut(em_id) {
            em.transform.position = [0.0, 1.0, 0.0];
            em.particles.speed = 0.0;
            em.particles.gravity = 0.0;
            em.particles.turbulence = 0.0;
            em.particles.wind_influence = 1.0;
            em.particles.playing = false;
        }
        let wz_id = scene.add_node(NodeKind::WindZone3D, None);
        if let Some(wz) = scene.node_by_id_mut(wz_id) {
            wz.transform.position = [0.0, 1.0, 0.0];
            wz.transform.rotation_deg = [0.0, 90.0, 0.0];
            wz.wind_zone.direction = [1.0, 0.0, 0.0];
            wz.wind_zone.strength = 10.0;
            wz.wind_zone.turbulence = 0.0;
            wz.wind_zone.radius = 6.0;
            wz.wind_zone.directional = true;
        }

        let mut sim = super::EditorParticleSim::new();
        sim.burst_node(&scene, em_id, 8);
        for _ in 0..10 {
            sim.step(&scene, None, 0.0, 1.0 / 60.0);
        }
        let avg_vx: f32 = sim.particles.iter().map(|p| p.vel[0]).sum::<f32>() / sim.particles.len() as f32;
        let avg_vz: f32 = sim.particles.iter().map(|p| p.vel[2]).sum::<f32>() / sim.particles.len() as f32;
        assert!(avg_vx.abs() < 0.25);
        assert!(avg_vz < -1.0);

        if let Some(wz) = scene.node_by_id_mut(wz_id) {
            wz.transform.position = [50.0, 1.0, 0.0];
            wz.wind_zone.turbulence = 5.0;
        }
        let mut sim_far = super::EditorParticleSim::new();
        sim_far.burst_node(&scene, em_id, 8);
        for _ in 0..10 {
            sim_far.step(&scene, None, 0.0, 1.0 / 60.0);
        }
        for pt in &sim_far.particles {
            assert!(pt.vel[0].abs() < 1e-5 && pt.vel[1].abs() < 1e-5 && pt.vel[2].abs() < 1e-5);
        }

        if let Some(wz) = scene.node_by_id_mut(wz_id) {
            wz.transform.position = [0.0, 1.0, 0.0];
            wz.wind_zone.strength = 0.0;
            wz.wind_zone.turbulence = 5.0;
        }
        let mut sim_zero = super::EditorParticleSim::new();
        sim_zero.burst_node(&scene, em_id, 8);
        for _ in 0..10 {
            sim_zero.step(&scene, None, 0.0, 1.0 / 60.0);
        }
        for pt in &sim_zero.particles {
            assert!(pt.vel[0].abs() < 1e-5 && pt.vel[1].abs() < 1e-5 && pt.vel[2].abs() < 1e-5);
        }
    }

    #[test]
    fn dismiss_import_progress_clears_ui_and_bridge() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();
        let st = bbe_editor_ui::ImportProgressState {
            active: true,
            filename: "hero.glb".to_string(),
            stage: "Importing".to_string(),
            ..bbe_editor_ui::ImportProgressState::default()
        };
        crate::set_import_progress_bridge(st.clone());
        host.ui.import_progress = Some(st);
        host.apply_studio_actions(&mut scene, vec![StudioAction::DismissImportProgress]);
        assert!(host.ui.import_progress.is_none());
        assert!(crate::clone_import_progress_bridge().is_none());
    }

    #[test]
    fn playtest_dynamic_capsule_drops_and_clears_scene_revision_for_renderer() {
        let mut host = StudioHost::new();
        host.ui.active_project = Some("DropTest".to_string());
        host.ui.workspace_mode = super::WorkspaceMode::Mode3D;
        let floor_id = host.ui.scene.add_node(NodeKind::Plane, None);
        if let Some(f) = host.ui.scene.node_by_id_mut(floor_id) {
            f.transform.position = [0.0, 0.0, 0.0];
            f.transform.scale = [20.0, 1.0, 20.0];
            f.physics.enabled = true;
            f.physics.is_static = true;
            f.physics.body_type = bbe_editor_ui::BodyType3D::Static;
        }
        let cap_id = host.ui.scene.add_node(NodeKind::Capsule, None);
        if let Some(c) = host.ui.scene.node_by_id_mut(cap_id) {
            c.transform.position = [0.0, 5.0, 0.0];
            c.physics.enabled = true;
            c.physics.body_type = bbe_editor_ui::BodyType3D::Dynamic;
            c.physics.is_static = false;
            c.collider.enabled = true;
            c.collider.shape = bbe_editor_ui::ColliderShapeKind::Capsule;
        }
        let cam_id = host.ui.scene.add_node(NodeKind::Camera, None);
        if let Some(cam) = host.ui.scene.node_by_id_mut(cam_id) {
            cam.transform.position = [0.0, 4.0, 10.0];
            cam.camera.is_active = true;
        }
        host.ui.bump_scene_revision();

        let start_y = {
            let mut scene = crate::scene_state().lock().unwrap();
            host.ui.playtest_running = true;
            host.apply_studio_actions(&mut scene, vec![StudioAction::StartPlaytest]);
            assert!(host.ui.playtest_running);
            assert!(scene.playtest.is_some());
            scene
                .params
                .objects
                .iter()
                .find(|o| o.id == cap_id as u64)
                .expect("capsule object in scene")
                .position[1]
        };

        for _ in 0..20 {
            let mut scene = crate::scene_state().lock().unwrap();
            host.step_playtest_with_anim(&mut scene, 1.0 / 60.0, false);
            host.apply_playtest_outputs(&mut scene);
        }
        host.render_frame();

        let end_y = host
            .cached_render_params
            .objects
            .iter()
            .find(|o| o.id == cap_id as u64)
            .expect("capsule object in cached_render_params")
            .position[1];
        assert!(
            end_y < start_y - 0.15,
            "dynamic capsule must fall under gravity: start_y={start_y}, end_y={end_y}"
        );
        let rev_after_fall = host.cached_render_params.scene_revision;
        assert!(
            rev_after_fall > 1,
            "playtest frames must bump non-zero scene_revision when bodies move so Vulkan updates transforms without disabling static batching/shadow caching (rev={rev_after_fall})"
        );
        host.ui.playtest_paused = true;
        host.render_frame();
        assert_eq!(
            host.cached_render_params.scene_revision, rev_after_fall,
            "static/paused playtest frames must keep scene_revision stable so BVH, shadows, and static batches stay cached"
        );
        host.ui.playtest_paused = false;

        {
            let mut scene = crate::scene_state().lock().unwrap();
            host.ui.playtest_running = false;
            host.apply_studio_actions(&mut scene, vec![StudioAction::StopPlaytest]);
        }
    }

    #[test]
    fn on_trim_memory_trims_undo_history_and_preserves_scene() {
        let mut host = StudioHost::new();
        for i in 0..20 {
            let id = host.ui.scene.add_node(NodeKind::Cube, None);
            if let Some(n) = host.ui.scene.node_by_id_mut(id) {
                n.transform.position = [i as f32, 0.0, 0.0];
            }
            host.ui.undo_stack.push(host.ui.scene.clone());
        }
        let count_before = host.ui.scene.nodes.len();
        host.on_trim_memory(15);
        assert_eq!(host.ui.scene.nodes.len(), count_before);
        let mut undo_steps = 0usize;
        while host.ui.undo_stack.can_undo() {
            if let Some(prev) = host.ui.undo_stack.undo(host.ui.scene.clone()) {
                host.ui.scene = prev;
                undo_steps += 1;
            } else {
                break;
            }
        }
        assert!(undo_steps <= 4, "aggressive trim must cap undo stack to <= 4, got {undo_steps}");
    }
    #[test]
    fn tier_b_playtest_camera_frame0_and_all_physics_node_kinds_sync() {
        let mut host = StudioHost::new();
        let mut scene = crate::SharedEditorScene::default();

        // 1. Add a Camera3D with custom FOV & position
        let cam_id = host.ui.scene.add_node(NodeKind::Camera, None);
        if let Some(cam) = host.ui.scene.node_by_id_mut(cam_id) {
            cam.transform.position = [1.5, 2.2, 4.0];
            cam.camera.fov_deg = 78.0;
            cam.camera.is_active = true;
        }

        // 2. Add a Node3D with BOTH has_character_body=true AND collider.enabled=true
        let player_id = host.ui.scene.add_node(NodeKind::Node3D, None);
        if let Some(p) = host.ui.scene.node_by_id_mut(player_id) {
            p.has_character_body = true;
            p.collider.enabled = true;
        }

        // 3. Add a physics-enabled PointLight (non-Node3D, non-mesh 3D node)
        let lantern_id = host.ui.scene.add_node(NodeKind::PointLight, None);
        if let Some(l) = host.ui.scene.node_by_id_mut(lantern_id) {
            l.physics.enabled = true;
            l.collider.enabled = true;
        }

        // 4. Add a hidden Cube with physics enabled (must NOT spawn ghost Rapier body)
        let hidden_id = host.ui.scene.add_node(NodeKind::Cube, None);
        if let Some(h) = host.ui.scene.node_by_id_mut(hidden_id) {
            h.visible = false;
            h.physics.enabled = true;
            h.collider.enabled = true;
        }

        host.sync_scene_metadata_for_playtest(&mut scene);

        // Player must be registered as a CharacterBody, NOT swallowed by Node3D rigidbody branch
        let player_cfg = scene
            .physics_configs
            .get(&u64::from(player_id))
            .expect("player physics config");
        assert!(player_cfg.is_character_body, "Node3D with has_character_body must register as CharacterBody");

        // Physics-enabled PointLight must be registered
        assert!(
            scene.physics_configs.contains_key(&u64::from(lantern_id)),
            "physics-enabled non-mesh 3D node (PointLight) must register"
        );

        // Hidden cube must NOT register a ghost physics body
        assert!(
            !scene.physics_configs.contains_key(&u64::from(hidden_id)),
            "hidden mesh must not register invisible ghost physics body"
        );

        // Camera FOV sync on apply_playtest_outputs
        let msg = scene.set_playtest_mode(true, "");
        assert!(msg.starts_with("OK:"), "playtest failed to start: {msg}");
        let rp = scene.render_params();
        let cam_ov = rp.active_camera_override.expect("active camera override");
        assert!((cam_ov.fov_deg - 78.0).abs() < 0.01, "initial camera FOV must reach render_params on frame 0");
        assert!((cam_ov.position[0] - 1.5).abs() < 0.01);
        let _ = scene.set_playtest_mode(false, "");
    }

    #[test]
    fn game_tab_camera_override_survives_render_params_without_flicker() {
        let mut scene = crate::SharedEditorScene::default();
        assert!(scene.playtest.is_none());
        scene.params.active_camera_override = Some(bbe_renderer::PlaytestCameraOverride {
            position: [0.0, 2.5, 7.0],
            rotation_deg: [-2.5, 0.0, 0.0],
            fov_deg: 72.0,
            near_clip: 0.1,
            far_clip: 500.0,
            cull_mask: u32::MAX,
            orthographic: false,
            ortho_size: 10.0,
            clear_color: Some([0.08, 0.09, 0.12]),
        });
        let rp = scene.render_params();
        let ov = rp
            .active_camera_override
            .expect("Game tab camera override must be preserved across scene_revision syncs");
        assert!((ov.fov_deg - 72.0).abs() < 0.001);
        assert!((ov.position[2] - 7.0).abs() < 0.001);
    }

    #[test]
    fn mcp_realtime_tools_create_patch_verify_and_validate_scripts() {
        let mut host = StudioHost::new();
        let tmp_root = std::env::temp_dir().join(format!(
            "bbe_mcp_host_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        host.ui = bbe_editor_ui::BbeStudioUi::new(tmp_root.clone());
        let _ = host.ui.storage.create_project("McpTestGame", "3d").expect("create project");
        host.ui.active_project = Some("McpTestGame".to_string());
        let mut scene = crate::SharedEditorScene::default();

        // 1. Create a Camera3D and update its properties in real time
        let created = host
            .execute_mcp_tool(
                &mut scene,
                "create_node",
                &serde_json::json!({ "kind": "Camera", "name": "McpCam", "position": [1.0, 2.0, 3.0] }),
            )
            .expect("create_node");
        let cam_id = created["node_id"].as_u64().unwrap() as u32;

        let cam_res = host
            .execute_mcp_tool(
                &mut scene,
                "set_camera_properties",
                &serde_json::json!({ "node_id": cam_id, "fov_deg": 84.0, "is_active": true }),
            )
            .expect("set_camera_properties");
        assert!((cam_res["camera"]["fov_deg"].as_f64().unwrap() - 84.0).abs() < 0.01);

        // 2. Create a UI button and patch it with both set_ui_properties and generic patch_node_json
        let ui_created = host
            .execute_mcp_tool(
                &mut scene,
                "create_node",
                &serde_json::json!({ "kind": "UiImageButton", "name": "PlayBtn" }),
            )
            .expect("create ui button");
        let ui_id = ui_created["node_id"].as_u64().unwrap() as u32;
        let ui_res = host
            .execute_mcp_tool(
                &mut scene,
                "set_ui_properties",
                &serde_json::json!({ "node_id": ui_id, "text": "START", "progress": 0.75, "anim_kind": "Pulse" }),
            )
            .expect("set_ui_properties");
        assert_eq!(ui_res["ui"]["text"], "START");
        assert_eq!(ui_res["ui"]["animation"]["kind"], "Pulse");

        let patched = host
            .execute_mcp_tool(
                &mut scene,
                "patch_node_json",
                &serde_json::json!({ "node_id": ui_id, "patch": { "custom_properties": { "role": "cta" } } }),
            )
            .expect("patch_node_json");
        assert_eq!(patched["custom_properties"]["role"], "cta");

        // 3. Write a valid .bb script and verify full project passes
        host.execute_mcp_tool(
            &mut scene,
            "write_project_file",
            &serde_json::json!({
                "path": "scripts/helper.bb",
                "content": "fn on_start() {
    let x = 1.0;
}
"
            }),
        )
        .expect("write_project_file");

        let verify_ok = host
            .execute_mcp_tool(&mut scene, "verify_project_files", &serde_json::json!({}))
            .expect("verify_project_files");
        assert_eq!(verify_ok["ok"], true);

        // 4. Validate a broken .bb script and confirm exact diagnostics are returned
        let bad_script = host
            .execute_mcp_tool(
                &mut scene,
                "validate_bb_script",
                &serde_json::json!({ "source": "fn broken( {
" }),
            )
            .expect("validate_bb_script");
        assert_eq!(bad_script["ok"], false);
        assert!(bad_script["error_count"].as_u64().unwrap() >= 1);

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn mcp_docs_base64_import_keyframe_animation_and_live_observation() {
        let mut host = StudioHost::new();
        let tmp_root = std::env::temp_dir().join(format!(
            "bbe_mcp_anim_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        host.ui = bbe_editor_ui::BbeStudioUi::new(tmp_root.clone());
        let _ = host.ui.storage.create_project("AnimGame", "3d").expect("create project");
        host.ui.active_project = Some("AnimGame".to_string());
        let mut scene = crate::SharedEditorScene::default();

        // 1. Docs available immediately via get_engine_docs and initialize instructions
        assert!(bbe_engine::mcp_docs::MCP_INITIALIZE_INSTRUCTIONS.contains("on_update"));
        let docs = host
            .execute_mcp_tool(
                &mut scene,
                "get_engine_docs",
                &serde_json::json!({ "topic": "bb_script" }),
            )
            .expect("get_engine_docs");
        assert!(docs["markdown"].as_str().unwrap().contains("play_ui_anim"));

        // 2. Import an OBJ 3D model via base64
        // Minimal OBJ triangle mesh
        let obj_b64 = "diAwIDAgMAp2IDEgMCAwCnYgMCAxIDAKZiAxIDIgMwo=";
        let imp = host
            .execute_mcp_tool(
                &mut scene,
                "import_asset_base64",
                &serde_json::json!({
                    "path": "models/tri.obj",
                    "base64_data": obj_b64,
                    "auto_import_model": false
                }),
            )
            .expect("import_asset_base64");
        assert_eq!(imp["imported"], true);
        assert!(imp["bytes"].as_u64().unwrap() > 10);

        // 3. Create a cube, animate it with 2 keyframes, scrub to midpoint, and watch live transforms!
        let cube = host
            .execute_mcp_tool(
                &mut scene,
                "create_node",
                &serde_json::json!({ "kind": "Cube", "name": "AnimCube", "position": [0.0, 0.0, 0.0] }),
            )
            .expect("create cube");
        let cube_id = cube["node_id"].as_u64().unwrap() as u32;

        host.execute_mcp_tool(
            &mut scene,
            "create_animation_clip",
            &serde_json::json!({ "node_id": cube_id, "clip_name": "Rise", "duration_secs": 1.0, "fps": 30, "looping": true }),
        )
        .expect("create_animation_clip");

        host.execute_mcp_tool(
            &mut scene,
            "add_animation_keyframe",
            &serde_json::json!({ "player_node_id": cube_id, "clip_name": "Rise", "target_node_id": cube_id, "frame": 0, "position": [0.0, 0.0, 0.0] }),
        )
        .expect("kf 0");

        host.execute_mcp_tool(
            &mut scene,
            "add_animation_keyframe",
            &serde_json::json!({ "player_node_id": cube_id, "clip_name": "Rise", "target_node_id": cube_id, "frame": 30, "position": [0.0, 10.0, 0.0] }),
        )
        .expect("kf 30");

        let scrubbed = host
            .execute_mcp_tool(
                &mut scene,
                "scrub_animation",
                &serde_json::json!({ "player_node_id": cube_id, "clip_name": "Rise", "frame": 15.0 }),
            )
            .expect("scrub_animation");
        let y_mid = scrubbed["node_poses"][0]["position"][1].as_f64().unwrap();
        assert!((y_mid - 5.0).abs() < 0.2, "midpoint Y should be ~5.0, got {y_mid}");

        let stepped = host
            .execute_mcp_tool(
                &mut scene,
                "step_and_observe",
                &serde_json::json!({ "mode": "animation", "frames": 5, "player_node_id": cube_id, "watch_node_ids": [cube_id] }),
            )
            .expect("step_and_observe");
        assert_eq!(stepped["samples"].as_array().unwrap().len(), 5);

        let obs = host
            .execute_mcp_tool(&mut scene, "observe_live_scene", &serde_json::json!({}))
            .expect("observe_live_scene");
        assert!(obs["nodes"].as_array().unwrap().iter().any(|n| n["name"] == "AnimCube"));

        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn standalone_game_apk_boots_directly_from_bbpak_in_fullscreen() {
        let mut host = StudioHost::new();
        let tmp_root = std::env::temp_dir().join(format!(
            "bbe_standalone_boot_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        host.ui = bbe_editor_ui::BbeStudioUi::new(tmp_root.clone());
        let _ = host.ui.storage.create_project("ShipGame", "3d").expect("create project");
        host.ui.active_project = Some("ShipGame".to_string());
        let mut scene = crate::SharedEditorScene::default();

        // Export project to .bbpak via MCP tool
        let exp = host
            .execute_mcp_tool(
                &mut scene,
                "export_project_apk",
                &serde_json::json!({ "format": "bbpak" }),
            )
            .expect("export bbpak");
        let pak_path = std::path::PathBuf::from(exp["output_path"].as_str().unwrap());
        assert!(pak_path.is_file(), "exported .bbpak must exist");

        // Boot a brand-new host directly in standalone game mode from the exported .bbpak
        let mut player_host = StudioHost::new();
        player_host.ui = bbe_editor_ui::BbeStudioUi::new(tmp_root.join("player_runtime"));
        let mut player_scene = crate::SharedEditorScene::default();
        player_host
            .boot_standalone_game_from_bbpak(&mut player_scene, &pak_path)
            .expect("standalone boot");
        assert!(player_host.ui.standalone_game_mode);
        assert!(player_host.ui.playtest_running);
        assert_eq!(
            player_host.ui.playtest_window_mode,
            bbe_editor_ui::PlaytestWindowMode::Fullscreen
        );
        let _ = std::fs::remove_dir_all(&tmp_root);
    }

    #[test]
    fn mcp_environment_physics_and_shader_tools_update_live_scene() {
        let mut host = StudioHost::new();
        let tmp_root = std::env::temp_dir().join(format!(
            "bbe_mcp_env_phys_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        host.ui = bbe_editor_ui::BbeStudioUi::new(tmp_root.clone());
        let _ = host.ui.storage.create_project("EnvPhysGame", "3d").expect("create project");
        host.ui.active_project = Some("EnvPhysGame".to_string());
        let mut scene = crate::SharedEditorScene::default();

        // Environment + PostProcess
        let env_res = host
            .execute_mcp_tool(
                &mut scene,
                "set_environment_world",
                &serde_json::json!({
                    "post_process_patch": { "bloom_intensity": 0.85 }
                }),
            )
            .expect("set_environment_world");
        assert!((env_res["post_process"]["bloom_intensity"].as_f64().unwrap() - 0.85).abs() < 0.01);

        // Physics + Collider + CharacterBody
        let cube = host
            .execute_mcp_tool(
                &mut scene,
                "create_node",
                &serde_json::json!({ "kind": "Cube", "name": "PlayerBox" }),
            )
            .expect("create cube");
        let cid = cube["node_id"].as_u64().unwrap() as u32;
        let phys = host
            .execute_mcp_tool(
                &mut scene,
                "set_physics_and_collider",
                &serde_json::json!({
                    "node_id": cid,
                    "physics_patch": { "enabled": true, "mass": 4.5 },
                    "collider_patch": { "enabled": true, "is_trigger": true },
                    "has_character_body": true,
                    "character_body_patch": { "move_speed": 9.5 }
                }),
            )
            .expect("set_physics_and_collider");
        assert_eq!(phys["physics"]["enabled"], true);
        assert_eq!(phys["collider"]["is_trigger"], true);
        assert_eq!(phys["has_character_body"], true);
        assert!((phys["character_body"]["move_speed"].as_f64().unwrap() - 9.5).abs() < 0.01);

        // Shader write & read
        host.execute_mcp_tool(
            &mut scene,
            "shader_code",
            &serde_json::json!({ "action": "write", "path": "shaders/glow.wgsl", "source": "// glow shader" }),
        )
        .expect("write shader");
        let sh = host
            .execute_mcp_tool(
                &mut scene,
                "shader_code",
                &serde_json::json!({ "action": "read", "path": "shaders/glow.wgsl" }),
            )
            .expect("read shader");
        assert_eq!(sh["source"], "// glow shader");

        let _ = std::fs::remove_dir_all(&tmp_root);
    }


    #[test]
    fn standalone_game_apk_restores_project_settings_scripts_and_ui_splash_scene() {
        let mut host = StudioHost::new();
        let tmp_root = std::env::temp_dir().join(format!(
            "bbe_standalone_settings_splash_test_{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        host.ui = bbe_editor_ui::BbeStudioUi::new(tmp_root.clone());
        let _ = host
            .ui
            .storage
            .create_project("SplashSettingsGame", "3d")
            .expect("create project");
        host.ui.active_project = Some("SplashSettingsGame".to_string());
        host.ui.project_settings.gravity_y = -24.5;
        host.ui.project_settings.solver_iterations = 14;
        host.ui.project_settings.fixed_timestep_hz = 120;
        host.ui.project_settings.ccd_default = true;
        host.ui.project_settings.shadows_enabled = false;
        host.ui.project_settings.splash_scene = "Splash".to_string();
        host.ui.project_settings.audio_buses = vec![bbe_editor_ui::AudioBusSetting {
            name: "SFX".to_string(),
            volume: 0.42,
            muted: false,
        }];
        host.ui
            .storage
            .save_project_settings("SplashSettingsGame", &host.ui.project_settings)
            .expect("save project.json");

        // Save a UI+Script-only splash scene and an external .bb script
        let splash_doc = bbe_editor_ui::SceneDocument::new_ui_splash_scene("Splash", "Main");
        assert!(splash_doc.ui_only);
        host.ui
            .storage
            .save_scene("SplashSettingsGame", "Splash", &splash_doc)
            .expect("save Splash scene");
        let scripts_dir = host
            .ui
            .storage
            .project_dir("SplashSettingsGame")
            .join("scripts");
        std::fs::create_dir_all(&scripts_dir).unwrap();
        std::fs::write(scripts_dir.join("player.bb"), "let speed = 9.0
").unwrap();

        let mut scene = crate::SharedEditorScene::default();
        let exp = host
            .execute_mcp_tool(
                &mut scene,
                "export_project_apk",
                &serde_json::json!({ "format": "bbpak" }),
            )
            .expect("export bbpak");
        let pak_path = std::path::PathBuf::from(exp["output_path"].as_str().unwrap());
        assert!(pak_path.is_file(), "exported .bbpak must exist");

        // Boot a brand-new standalone host from the .bbpak
        let mut player_host = StudioHost::new();
        player_host.ui = bbe_editor_ui::BbeStudioUi::new(tmp_root.join("player_runtime"));
        let mut player_scene = crate::SharedEditorScene::default();
        player_host
            .boot_standalone_game_from_bbpak(&mut player_scene, &pak_path)
            .expect("standalone boot");

        // Verify ALL ProjectSettings were restored and applied to physics + audio
        assert!((player_host.ui.project_settings.gravity_y - (-24.5)).abs() < 0.01);
        assert_eq!(player_host.ui.project_settings.solver_iterations, 14);
        assert_eq!(player_host.ui.project_settings.fixed_timestep_hz, 120);
        assert!(player_host.ui.project_settings.ccd_default);
        assert!(!player_host.ui.project_settings.shadows_enabled);
        assert!((player_scene.physics_gravity_y - (-24.5)).abs() < 0.01);
        assert_eq!(player_scene.physics_solver_iterations, 14);
        assert_eq!(player_scene.physics_fixed_timestep_hz, 120);
        assert!(
            (player_scene
                .audio_bus_volumes
                .get("sfx")
                .copied()
                .unwrap_or(-1.0)
                - 0.42)
                .abs()
                < 0.01
        );

        // Verify the standalone runtime booted into the UI-only splash scene first with no auto 3D camera
        assert_eq!(player_host.ui.scene.name, "Splash");
        assert!(player_host.ui.scene.ui_only);
        assert!(player_host.ui.scene.active_camera_3d().is_none());

        // Verify external project script was unpacked into standalone runtime dir
        let unpacked_script = player_host
            .ui
            .storage
            .project_dir("_StandaloneGame")
            .join("scripts/player.bb");
        assert!(unpacked_script.is_file(), "external scripts/player.bb must be packed and unpacked");

        let _ = std::fs::remove_dir_all(&tmp_root);
    }
}
